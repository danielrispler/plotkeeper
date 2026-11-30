// The planning view (spec #967, "The rail (page)"; ticket #978): the round of questions a planning or triage turn's reply asks Daniel,
// extracted by the server (`rounds`), opens in the plan view's place (#899) and reuses its parts: "Back to the story", the stepper with one
// number per question (the agent's label, or its position), the step, one D2 block per question, and the bar, whose buttons answer the
// whole round from any step. It opens as a waiting plan does (Q35): at once when the rail is in Decision mode or the round was there when
// the session was selected, else under the hold as the dock's row "N questions waiting: open the planning view". While the round is being
// read the step is the agent's message folded by its own headings; a failed read shows the message and why. The reply is the server's
// (`round_reply`), asked again with each change of the form, so the clipboard write happens inside the click, on the copy button's path.

import { releaseMode, shownHold } from "./banner.js";
import { copyText } from "./copy-button.js";
import { availability, element, failure, glyphOnly, hint, invoke, isUnavailable, keyed, pressable, prose, text } from "./dom.js";
import { jump, jumpLabel, jumpReason } from "./jump.js";
import { rendered, renderedInline } from "./markdown.js";
import { studio } from "./state.js";
import type { Hold } from "./banner.js";
import type { Round, RoundPick, RoundQuestion, SendGuard, Selection, Session } from "./types.js";

// Each session's rounds the server last gave, oldest first; asked again whenever the store changed. `fresh` holds the sessions whose
// rounds the server gave since they were last selected: the rounds kept from an earlier visit may be stale.
const rounds = new Map<string, Round[]>();
const fresh = new Set<string>();

/** Asks for `session`'s rounds again: the store changed, or Daniel `selected` it, which makes the rounds kept from before stale until the
 * answer. The answer runs `arrived`. */
export function askRounds(session: string, arrived: () => void, selected = false) {
  if (selected) fresh.delete(session);
  invoke("rounds", { session })
    .then((given) => {
      const known = fresh.has(session);
      fresh.add(session);
      if (known && JSON.stringify(given) === JSON.stringify(rounds.get(session))) return;
      rounds.set(session, given);
      carryJoins(given);
      arrived();
    })
    .catch(failure("rounds"));
}
/** `session`'s rounds as last given, none before the first answer. */
export const roundsOf = (session: string): Round[] => rounds.get(session) ?? [];
/** Whether the server has given `session`'s rounds since it was selected. */
const roundsKnown = (session: string): boolean => fresh.has(session);

/** A question's label as the agent wrote it, or its position when it gave none. */
export const labelOf = (question: RoundQuestion, i: number): string => question.label?.trim() || `${i + 1}.`;

/** What `pick` answered `question` with: an option by its name, the recommendation by the name of the option it names or else in the
 * agent's words, Daniel's own text; null when skipped or empty. */
export function pickWords(question: RoundQuestion, pick: RoundPick | null | undefined): string | null {
  if (!pick || pick.kind === "skipped") return null;
  if (pick.kind === "own") return pick.text.trim() ? pick.text : null;
  const option = pick.kind === "recommended" ? question.recommended : pick.option;
  const name = option === null ? undefined : question.options[option]?.name;
  if (pick.kind === "recommended") return name ?? question.recommendation ?? "Your recommendation";
  return name ?? null;
}

/** A round the view can show, keyed by its session and turn. */
const keyOf = (round: Pick<Round, "session_id" | "turn">) => `${round.session_id}\n${round.turn}`;

// Each round's form while Daniel answers it, by key: per question the pick he made (null while it is the untouched default), the
// option whose trade-off is open, whether "write my own" is open and what it holds; the step on screen; whether "why?" is open; the
// reply the server made of the picks last asked, and those picks.
type Answer = { pick: RoundPick | null; open: number | null; writing: boolean; text: string };
type Form = { answers: Answer[]; step: number; why: boolean; reply: string | null; asked: string; sending: boolean; copied: boolean; guard: SendGuard | null };
const forms = new Map<string, Form>();
// The rounds Daniel went back to the story from, the one the dock's row opened last, the ones the page sent, and the one the view shows.
const back = new Set<string>();
let preferred = "";
const sent = new Set<string>();
let showing: string | null = null;
// The hold the view last saw, and the live round there was when it was decided: that round opens at once (Q35, "when he comes back").
let seenHold: Hold | null = null;
let atSelection: string | null = null;
let heldWithRounds = false;
// What the view drew last, so a draw that changes nothing keeps its nodes, the focus and a typed answer.
let drawn = "";
let redraw = () => {};

/** Starts the planning view: `again` draws the selected session again (the story, its dock and this view). */
export function startRounds(again: () => void) {
  redraw = again;
}

// The round's form, made when the view first draws the round; a round drawn while it was read gains its questions' answers once they come.
const formOf = (round: Round): Form => {
  const key = keyOf(round);
  let form = forms.get(key);
  if (!form) {
    form = { answers: [], step: 0, why: false, reply: null, asked: "", sending: false, copied: false, guard: null };
    forms.set(key, form);
  }
  while (form.answers.length < round.questions.length) form.answers.push({ pick: null, open: null, writing: false, text: "" });
  return form;
};

// The round being answered: the session's newest while it is read, open or failed, from its newest turn (a later prompt of Daniel's ends
// it). An open one stays live through the turns wake-ups opened after it, whose questions join it (spec #998).
function liveRound(session: Session): Round | null {
  const round = roundsOf(session.id).at(-1);
  if (!round || sent.has(keyOf(round)) || !["extracting", "open", "failed"].includes(round.status)) return null;
  const at = session.turns.map((turn) => turn.id).lastIndexOf(round.turn);
  if (at < 0) return null;
  const later = session.turns.slice(at + 1);
  return later.length === 0 || (round.status === "open" && later.every((turn) => turn.wake_up === true)) ? round : null;
}

// A wake-up's turn joined a round into the next one (spec #998): the newer round takes the older's form and its place in the view.
function carryJoins(given: Round[]) {
  given.forEach((older, i) => {
    const newer = given[i + 1];
    if (!older.joined || newer === undefined) return;
    const [from, to] = [keyOf(older), keyOf(newer)];
    const form = forms.get(from);
    if (form && !forms.has(to)) forms.set(to, carried(form, older, newer));
    if (showing === from) showing = to;
    if (preferred === from) preferred = to;
    if (atSelection === from) atSelection = to;
    if (back.has(from)) back.add(to);
  });
}

// Whether two questions are one: the same label, or the same text, as the server joins them.
const labelKey = (question: RoundQuestion) => (question.label ?? "").trim().replace(/[.:]+$/, "").toLowerCase();
const sameQuestion = (a: RoundQuestion, b: RoundQuestion) =>
  (labelKey(a) !== "" && labelKey(a) === labelKey(b)) || a.question.trim().toLowerCase() === b.question.trim().toLowerCase();

// `form` of round `older` as `newer`'s: each question's answer by its label or text, an option pick by the option's name, which back to
// untouched when the question no longer has it; the send guard is asked again.
function carried(form: Form, older: Round, newer: Round): Form {
  const answers = newer.questions.map((question): Answer => {
    const at = older.questions.findIndex((was) => sameQuestion(was, question));
    const answer = form.answers[at];
    const was = older.questions[at];
    if (answer === undefined || was === undefined) return { pick: null, open: null, writing: false, text: "" };
    if (answer.pick?.kind !== "option") return { ...answer, open: null };
    const name = was.options[answer.pick.option]?.name;
    const option = question.options.findIndex((one) => one.name === name);
    const pick: RoundPick | null = option < 0 ? null : option === question.recommended ? { kind: "recommended" } : { kind: "option", option };
    return { ...answer, open: null, pick };
  });
  return { ...form, answers, reply: null, asked: "", sending: false, guard: null };
}

// The round the view shows for `selected`: the live one, unless Daniel went back to the story from it, or the rail's Context mode is held
// over it (it waits in the dock until he opens it); else a round the view showed that has since been answered or closed, read-only.
function shownRound(selected: Selection | null): Round | null {
  if (selected === null || selected.agent !== null) return null;
  const session = selected.session;
  const live = liveRound(session);
  const hold = shownHold();
  // Decided when the hold is, or when the session's rounds first arrive under it.
  const known = roundsKnown(session.id);
  if (hold !== seenHold || (known && !heldWithRounds)) {
    seenHold = hold;
    heldWithRounds = known;
    atSelection = live && keyOf(live);
  }
  if (live) {
    const key = keyOf(live);
    const opens = hold?.mode === "decision" || key === atSelection || key === preferred || key === showing;
    if (!back.has(key) && opens) {
      showing = key;
      return live;
    }
  }
  const kept = showing === null ? null : (roundsOf(session.id).find((round) => keyOf(round) === showing) ?? null);
  // A round that asks nothing has no step to show: the story is back.
  const asks = kept !== null && kept.questions.length > 0;
  if (kept && asks && !sent.has(showing ?? "") && !back.has(showing ?? "") && (kept.status === "answered" || kept.status === "closed")) return kept;
  showing = null;
  return null;
}

/** The dock's row for `session`'s live round while the view doesn't show it: it opens the planning view on it (Q35). */
export function roundRows(session: Session): HTMLElement[] {
  const round = liveRound(session);
  if (round === null) return [];
  const key = keyOf(round);
  const n = round.questions.length;
  const words =
    round.status === "open" ? `${n} ${n === 1 ? "question" : "questions"} waiting: open the planning view` : round.status === "extracting" ? "Reading the questions: open the planning view" : "The questions couldn't be read: open the planning view";
  const row = pressable(text("button", words, "plan-row round-row"), null, () => {
    back.delete(key);
    preferred = key;
    // Opening it is an act in the view: the rail's mode is decided again.
    releaseMode();
    redraw();
  });
  row.dataset.plan = key;
  return [hint(row, "Answer the agent's questions one by one")];
}

/** What the dock's round row shows for `session`, so the dock is drawn again when it changes. */
export const roundRowState = (session: Session): string => {
  const round = liveRound(session);
  return round === null ? "" : `${keyOf(round)} ${round.status} ${round.questions.length}`;
};

/** The view forgets what it drew: the plan view took it. */
export function leaveRoundView() {
  drawn = "";
}

// ---- The form's answers

// A question's step number: the agent's label without its "Q" and closing mark, or its position when it has none or it is long.
function numberOf(question: RoundQuestion, i: number): string {
  const label = (question.label ?? "").trim().replace(/^Q/i, "").replace(/[.:)]+$/, "");
  return label && label.length <= 3 ? label : String(i + 1);
}

/** An option column: its name, what it does, what happens in the example, the agent's words it quotes, the pick it makes, and whether it is
 * the agent's recommendation. */
type Row = { name: string; hint: string; outcome: string; quote: string; pick: RoundPick; recommended: boolean };
/** The question's rows: one per option, the recommended one marked. A recommendation no option holds is no row (see `unmatched`). */
function rowsOf(question: RoundQuestion): Row[] {
  const recommended = question.recommended ?? -1;
  return question.options.map(
    (option, i): Row => ({ ...option, outcome: option.outcome ?? "", pick: i === recommended ? { kind: "recommended" } : { kind: "option", option: i }, recommended: i === recommended }),
  );
}
/** The agent's recommendation when no option holds it: shown as one line of its own, with its own Pick. */
const unmatched = (question: RoundQuestion): string | null => (question.recommended === null || question.recommended < 0 ? question.recommendation : null);

// What question `i` answers as the form stands: the terminal's own (skipped here), Daniel's pick, else the default: the recommendation,
// or skipped when there is none. "Write my own" with nothing written is skipped.
function pickOf(question: RoundQuestion, answer: Answer): RoundPick {
  if (question.terminal) return { kind: "skipped" };
  const pick = answer.pick ?? (question.recommendation === null ? { kind: "skipped" } : { kind: "recommended" });
  return pick.kind === "own" && !pick.text.trim() ? { kind: "skipped" } : pick;
}
const picksOf = (round: Round, form: Form) => round.questions.map((question, i) => pickOf(question, form.answers[i] ?? { pick: null, open: null, writing: false, text: "" }));
const samePick = (a: RoundPick, b: RoundPick) => JSON.stringify(a) === JSON.stringify(b);
// Whether question `i`'s answer is still the untouched default.
const untouched = (form: Form, i: number) => (form.answers[i]?.pick ?? null) === null;

// Asks the server for the reply the picks make, when they changed since it last asked; the answer is kept for the next click.
function askReply(round: Round, form: Form) {
  const picks = picksOf(round, form);
  const asked = JSON.stringify(picks);
  if (asked === form.asked) return;
  form.asked = asked;
  form.reply = null;
  invoke("round_reply", { session: round.session_id, turn: round.turn, picks, note: null })
    .then((reply) => {
      if (form.asked === asked) form.reply = reply;
    })
    .catch(failure("round_reply"));
}

// Asks the switchboard's guard once for a Herdr.app session's round, to show Send enabled or why not (spec #967, "When the guard runs").
function askGuard(round: Round, form: Form, session: Session) {
  if (!inHerdr(session) || form.guard !== null) return;
  form.guard = { passes: false, reason: "Checking the terminal…" };
  invoke("send_guard", { session: session.id })
    .then((guard) => {
      form.guard = guard;
    })
    .catch((e: unknown) => {
      form.guard = { passes: false, reason: String(e) };
    })
    .then(() => {
      if (showing === keyOf(round)) redraw();
    });
}
// A session that runs directly in a Herdr.app terminal: the only one Send can type into.
const inHerdr = (session: Session) => Boolean(session.terminal?.herdr);

// ---- Drawing

/**
 * Draws the planning view into the plan view's element for `selected`, when it has a round to show, and says which (its key, which the
 * dock hides the row of); null leaves the element to the caller. It is drawn again only when what it shows changed.
 */
export function drawRoundView(selected: Selection | null): string | null {
  const round = shownRound(selected);
  if (round === null || selected === null) {
    drawn = "";
    return null;
  }
  const session = selected.session;
  const form = formOf(round);
  const key = keyOf(round);
  if (round.status === "open") {
    askReply(round, form);
    askGuard(round, form, session);
  }
  const message = session.transcript.responses.at(-1) ?? "";
  const copied = form.copied || round.copied !== null;
  const signature = JSON.stringify([key, round, form.answers, form.step, form.why, form.sending, copied, form.guard, message, session.terminal, round.status === "open" ? null : message]);
  const view = element("plan-view");
  view.setAttribute("aria-label", "Questions");
  if (signature === drawn) return key;
  drawn = signature;
  const toStory = pressable(text("button", "Back to the story", "plan-back small quiet"), null, () => {
    back.add(key);
    showing = null;
    redraw();
  });
  hint(toStory, round.status === "answered" || round.status === "closed" ? "Show the session's story" : "Show the session's story; the questions wait in the dock");
  // The focus, and a typed answer's caret, stay on the control that had them.
  const active = view.contains(document.activeElement) ? (document.activeElement as HTMLElement | null) : null;
  const focused = active?.getAttribute("data-key") ?? null;
  const field = active?.tagName === "TEXTAREA" ? (active as HTMLTextAreaElement) : null;
  const caret = field ? ([field.selectionStart, field.selectionEnd] as const) : null;
  view.replaceChildren(toStory, bodyOf(round, form, session, message), barOf(round, form, session, copied));
  const again = focused === null ? null : ([...view.querySelectorAll<HTMLElement>("[data-key]")].find((node) => node.getAttribute("data-key") === focused) ?? null);
  again?.focus({ preventScroll: true });
  if (caret && again?.tagName === "TEXTAREA") (again as HTMLTextAreaElement).setSelectionRange(caret[0], caret[1]);
  return key;
}

// The view's body: the stepper and the step for a round with questions; the message, by its headings, while it is read or once it failed.
function bodyOf(round: Round, form: Form, session: Session, message: string): HTMLElement {
  const body = text("div", "", "plan-body round-body");
  if (round.status === "extracting" || round.status === "failed") {
    const step = text("article", "", "plan-step");
    if (round.status === "failed") step.append(text("p", `The questions couldn't be read: ${round.reason}`, "round-notice"));
    step.append(...sectionsElement(message));
    body.classList.add("solo");
    body.append(step);
    return body;
  }
  form.step = Math.min(form.step, Math.max(0, round.questions.length - 1));
  body.append(stepperOf(round, form), stepOf(round, form, session, message));
  return body;
}

// The stepper: one number per question, the current one filled, ringed once its answer is no longer the untouched default.
function stepperOf(round: Round, form: Form): HTMLElement {
  const rail = document.createElement("nav");
  rail.className = "plan-steps";
  rail.setAttribute("aria-label", "Questions");
  rail.append(
    ...round.questions.map((question, i) => {
      const touched = !untouched(form, i) && round.status === "open";
      const button = keyed(pressable(text("button", numberOf(question, i), touched ? "answered" : ""), null, () => goTo(form, i)), `round-step-${i}`);
      button.setAttribute("aria-label", `${labelOf(question, i)} ${question.question}${touched ? " (answered)" : ""}`);
      if (i === form.step) button.setAttribute("aria-current", "step");
      hint(button, `${labelOf(question, i)} ${question.question}`);
      return button;
    }),
  );
  return rail;
}

function goTo(form: Form, step: number) {
  form.step = step;
  redraw();
}

// What an answered round's question was answered with, for its read-only step.
function answeredPick(round: Round, i: number): RoundPick | null {
  return round.answer?.picks[i] ?? null;
}

// The current step, one D2 block: the question, its option rows, "write my own", "skip" and "why?", then Back and Next.
function stepOf(round: Round, form: Form, session: Session, message: string): HTMLElement {
  const i = form.step;
  const question = round.questions[i] as RoundQuestion;
  const answer = form.answers[i] as Answer;
  const open = round.status === "open";
  const node = text("article", "", "plan-step round-step");
  const tags = text("p", "", "plan-tags");
  tags.append(text("span", `Question ${i + 1} of ${round.questions.length}`), ...(session.work.planning ? [text("span", session.work.planning, "tag")] : []));
  if (question.label) tags.append(text("span", question.label, "tag"));
  if (question.kind) tags.append(text("span", kinds[question.kind] ?? question.kind, "tag kind"));
  if (question.added) tags.append(text("span", "new", "tag new"));
  node.append(tags, renderedInline("h2", question.title?.trim() || question.question, "plan-title"));
  if (open && question.dilemma) node.append(text("p", question.dilemma, "round-dilemma"));
  if (open && question.example) {
    const example = text("p", "", "round-example");
    example.append(text("b", "Example:"), ` ${question.example}`);
    node.append(example);
  }
  if (round.status === "answered" || round.status === "closed") {
    node.append(answeredElement(round, i));
    node.append(movesOf(round, form));
    return node;
  }
  const notice = noticeOf(round);
  if (notice) node.prepend(notice);
  if (question.terminal) {
    node.append(text("p", "plotkeeper couldn't check this question against the agent's message: answer it in the terminal. The reply leaves it out.", "plan-lead"));
  } else {
    const pick = pickOf(question, answer);
    const rows = rowsOf(question);
    if (rows.length) node.append(rowsElement(form, i, rows, pick));
    const said = unmatched(question);
    if (said !== null) node.append(unmatchedElement(form, i, said, pick));
    const reason = whyLine(question);
    if (reason) node.append(reason);
    if (question.dropped) node.append(text("p", `${question.dropped} ${question.dropped === 1 ? "option" : "options"} couldn't be checked against the message and ${question.dropped === 1 ? "is" : "are"} left out.`, "plan-lead"));
    if (answer.writing || answer.pick?.kind === "own") node.append(ownField(form, i, labelOf(question, i)));
    if (answer.pick?.kind === "skipped") node.append(text("p", "Skipped: left out of the reply, so the agent asks again.", "plan-lead"));
    if (!rows.length && question.recommendation === null && answer.pick === null && !answer.writing) node.append(text("p", "The agent gave no options: write your own, or it is left out.", "plan-lead"));
    node.append(linksOf(form, i, answer, open));
  }
  if (form.why) node.append(whyElement(message));
  node.append(movesOf(round, form));
  return node;
}

// The partial notice (B1): what of the round couldn't be read, that those parts are answered in the terminal, and that Accept all is off
// when it is.
function noticeOf(round: Round): HTMLElement | null {
  const terminal = round.questions.filter((question) => question.terminal).length;
  const dropped = round.questions.reduce((n, question) => n + question.dropped, 0);
  if (!terminal && !dropped && round.accept_all) return null;
  const parts = [
    ...(terminal ? [`${terminal} ${terminal === 1 ? "question" : "questions"} couldn't be checked against the message: answer ${terminal === 1 ? "it" : "them"} in the terminal`] : []),
    ...(dropped ? [`${dropped} ${dropped === 1 ? "option was" : "options were"} left out`] : []),
  ];
  const off = round.accept_all ? "" : " Accept all is off.";
  return text("p", `${parts.join("; ") || "Part of the round couldn't be checked"}.${off}`.replace(/^./, (c) => c.toUpperCase()), "round-notice");
}

const kinds: Record<string, string> = { product: "Product", ux: "UX/UI", workflow: "Workflow", technical: "Technical", docs: "Docs", scope: "Scope" };

// The options, side by side (prototype card B): each a column with its name and the "recommended" pill, what it does, "In the example" with
// its outcome, Pick, and a + that opens its trade-off, quoted from the agent, under the column. The pick the form answers with is on; the
// untouched default reads apart from a column Daniel picked or confirmed (Q5).
function rowsElement(form: Form, i: number, rows: Row[], pick: RoundPick): HTMLElement {
  const answer = form.answers[i] as Answer;
  const list = text("ul", "", "round-rows");
  list.setAttribute("aria-label", "Options");
  list.append(
    ...rows.map((row, n) => {
      const on = samePick(row.pick, pick);
      const mine = on && answer.pick !== null;
      const item = text("li", "", ["round-option", on ? "on" : "", mine ? "mine" : on ? "default" : ""].filter(Boolean).join(" "));
      const name = text("span", "", "round-name");
      name.append(text("span", row.name, "nm"), ...(row.recommended ? [text("span", "recommended", "round-pill")] : []));
      item.append(name);
      if (row.hint) item.append(text("span", row.hint, "round-hint"));
      if (row.outcome) {
        const outcome = text("span", "", "round-outcome");
        outcome.append(text("span", "In the example", "round-lead"), row.outcome);
        item.append(outcome);
      }
      const foot = text("span", "", "round-foot");
      foot.append(pickButton(form, i, `round-pick-${i}-${n}`, row.pick, on, mine, `Answer with ${row.name}`));
      const more = keyed(pressable(text("button", answer.open === n ? "−" : "+", "round-more"), null, () => {
        form.answers[i] = { ...answer, open: answer.open === n ? null : n };
        redraw();
      }), `round-more-${i}-${n}`);
      more.setAttribute("aria-expanded", String(answer.open === n));
      more.setAttribute("aria-label", `The trade-off of ${row.name}`);
      hint(more, "Read this option in the agent's words");
      foot.append(more);
      item.append(foot);
      if (answer.open === n) item.append(rendered("blockquote", row.quote, "round-quote"));
      return item;
    }),
  );
  return list;
}

// A Pick button: it answers with `pick`, and reads "Picked" once it is Daniel's own answer.
function pickButton(form: Form, i: number, key: string, pick: RoundPick, on: boolean, mine: boolean, hover: string): HTMLElement {
  const button = keyed(pressable(text("button", mine ? "Picked" : "Pick", "round-pick"), on, () => {
    form.answers[i] = { ...(form.answers[i] as Answer), pick, writing: false, text: "" };
    redraw();
  }), key);
  // Each Pick says whose it is to a screen reader, which hears the columns' buttons one after another.
  button.setAttribute("aria-label", `${mine ? "Picked" : "Pick"}: ${hover.replace(/^Answer with /, "")}`);
  return hint(button, hover);
}

// A recommendation no option holds: "Agent recommends: …" in full on one line, with its own Pick (decisions comment on #998, 3).
function unmatchedElement(form: Form, i: number, said: string, pick: RoundPick): HTMLElement {
  const on = pick.kind === "recommended";
  const mine = on && (form.answers[i] as Answer).pick !== null;
  const line = text("p", "", ["round-agent-says", on ? "on" : "", mine ? "mine" : on ? "default" : ""].filter(Boolean).join(" "));
  const words = renderedInline("span", said, "round-said");
  words.prepend(text("b", "Agent recommends: "));
  line.append(words, pickButton(form, i, `round-pick-${i}-agent`, { kind: "recommended" }, on, mine, "Answer with the agent's recommendation"));
  return line;
}

// "Why <option>: <why>", the agent's reason for its recommendation, when the writer gave one.
function whyLine(question: RoundQuestion): HTMLElement | null {
  if (!question.why) return null;
  const named = question.options[question.recommended ?? -1]?.name;
  return text("p", `${named ? `Why ${named}` : "Why"}: ${question.why}`, "round-why-line");
}

// "Write my own": a box whose text is the answer, newlines kept.
function ownField(form: Form, i: number, label: string): HTMLElement {
  const answer = form.answers[i] as Answer;
  const field = keyed(document.createElement("textarea"), `round-own-${i}`);
  field.className = "round-own";
  field.name = `round-own-${i}`;
  field.autocomplete = "off";
  field.placeholder = "Write your own answer…";
  field.setAttribute("aria-label", `Your own answer to ${label}`);
  field.value = answer.text;
  field.addEventListener("input", () => {
    const now = form.answers[i] as Answer;
    form.answers[i] = { ...now, text: field.value, writing: true, pick: field.value.trim() ? { kind: "own", text: field.value } : null };
    // The stepper's ring follows without drawing the box again, which keeps the caret; the reply is asked for again.
    element("plan-view").querySelector(".plan-steps")?.children[i]?.classList.toggle("answered", field.value.trim() !== "");
    const round = roundsOf(studio.selection?.session.id ?? "").find((one) => forms.get(keyOf(one)) === form);
    if (round) askReply(round, form);
  });
  return field;
}

// The step's links: "write my own", "skip" (or "undo skip") and "why?", which opens the agent's whole message.
function linksOf(form: Form, i: number, answer: Answer, open: boolean): HTMLElement {
  const links = text("p", "", "round-links");
  if (!open) return links;
  const link = (words: string, hover: string, click: () => void, key: string) => keyed(hint(pressable(text("button", words, "link"), null, click), hover), key);
  if (!answer.writing && answer.pick?.kind !== "own") {
    links.append(link("write my own", "Answer in your own words", () => {
      form.answers[i] = { ...answer, writing: true };
      redraw();
    }, `round-write-${i}`));
  }
  const skipped = answer.pick?.kind === "skipped";
  links.append(link(skipped ? "undo skip" : "skip", skipped ? "Answer this question after all" : "Leave this question out of the reply; the agent asks again", () => {
    form.answers[i] = { ...answer, pick: skipped ? null : { kind: "skipped" }, writing: false, text: "" };
    redraw();
  }, `round-skip-${i}`));
  const why = link("why?", "Read the agent's whole message", () => {
    form.why = !form.why;
    redraw();
  }, `round-why-${i}`);
  why.setAttribute("aria-expanded", String(form.why));
  links.append(why);
  return links;
}

// "why?": the agent's whole message, rendered.
function whyElement(message: string): HTMLElement {
  const node = text("section", "", "round-why-text");
  node.setAttribute("aria-label", "The agent's message");
  node.append(rendered("div", message, "response"));
  return node;
}

// Back and Next, which names the next question by its label.
function movesOf(round: Round, form: Form): HTMLElement {
  const moves = text("p", "", "plan-moves");
  const at = form.step;
  if (at > 0) moves.append(hint(pressable(text("button", "Back"), null, () => goTo(form, at - 1)), "The question before"));
  const next = round.questions[at + 1];
  if (next) moves.append(hint(pressable(text("button", `Next: ${labelOf(next, at + 1)}`, "next"), null, () => goTo(form, at + 1)), "The next question"));
  return moves;
}

// An answered or closed round's step, read-only: what it was answered with, or the reply as typed.
function answeredElement(round: Round, i: number): HTMLElement {
  const question = round.questions[i] as RoundQuestion;
  const raw = round.answer?.raw ?? null;
  if (raw !== null) {
    const node = text("div", "", "plan-callout");
    node.append(text("p", "Typed in the terminal", "ct"), prose("p", raw));
    return node;
  }
  return prose("p", pickWords(question, answeredPick(round, i)) ?? "Not answered");
}

// The bar (#892's): the round's status and its answers, which answer the whole round from any step (Q26).
function barOf(round: Round, form: Form, session: Session, copied: boolean): HTMLElement {
  const bar = text("div", "", "decision plan-bar");
  if (round.status === "answered" || round.status === "closed") {
    const source = round.answer?.source;
    const said = round.status === "closed" && round.answer === null ? "Closed: a later prompt or round came first" : source === "form" ? "Answered on the page" : "Answered in the terminal";
    bar.append(text("p", said, "plan-answered"));
    return bar;
  }
  if (round.status === "extracting") {
    bar.append(statusOf("Reading the questions…"));
    return bar;
  }
  if (round.status === "failed") {
    bar.append(statusOf("Answer in the terminal"), ...jumpButtons(session));
    return bar;
  }
  bar.append(statusOf(form.sending ? "Sending…" : copied ? "Copied: paste it in the terminal" : "Waiting for your answers"), ...answersOf(round, form, session));
  return bar;
}

const statusOf = (words: string) => {
  const status = text("span", words, "plan-status");
  status.setAttribute("role", "status");
  status.prepend(glyphOnly("", "live"));
  return status;
};

// A failed round's way on: the session's Jump, or why there is none.
function jumpButtons(session: Session): HTMLElement[] {
  const label = jumpLabel(session.terminal);
  if (label === null) return [text("p", jumpReason(), "round-why")];
  return [hint(pressable(text("button", label, "btn"), null, () => jump(session.id)), "Bring this session's terminal to the front")];
}

// The bar's answers, by where the session runs (spec #967, "Which buttons show"): in Herdr.app, Send (disabled with the guard's reason)
// and Copy & Jump; in another terminal the Jump knows, Copy & Jump; elsewhere Copy reply, with why there is no Jump. Then Accept all,
// which confirms every untouched recommendation and answers as the bar's main button does; off when part of the round couldn't be read.
function answersOf(round: Round, form: Form, session: Session): HTMLElement[] {
  const row = text("p", "", "answer-buttons");
  const herdr = inHerdr(session);
  const canJump = jumpLabel(session.terminal) !== null;
  const guard = form.guard;
  const sendable = herdr && guard?.passes === true;
  const button = (words: string, primary: boolean, hover: string, why: string | null, click: () => void) => {
    const node = keyed(pressable(text("button", words, primary ? "btn primary" : "btn"), null), `round-bar-${words}`);
    availability(node, hover, form.sending ? "Sending the reply…" : why);
    node.addEventListener("click", () => {
      if (!isUnavailable(node)) click();
    });
    return node;
  };
  const copy = () => copyReply(round, form, session, canJump);
  const main = () => (sendable ? send(round, form, session) : copy());
  if (herdr) row.append(button("Send in Herdr", sendable, "Type the reply into the session's terminal in Herdr", sendable ? null : (guard?.reason ?? "Checking the terminal…"), () => send(round, form, session)));
  row.append(button(canJump ? "Copy & Jump" : "Copy reply", !sendable, canJump ? "Copy the reply and bring the session's terminal to the front" : "Copy the reply to paste in the session's terminal", null, copy));
  row.append(
    button("Accept all", false, "Take every recommendation you haven't changed, then answer", round.accept_all ? null : "Part of the round couldn't be read: answer it in the terminal", () => {
      round.questions.forEach((question, i) => {
        const answer = form.answers[i];
        if (answer && answer.pick === null && question.recommendation !== null && !question.terminal) answer.pick = { kind: "recommended" };
      });
      main();
    }),
  );
  const why = herdr && !sendable && guard ? [text("p", `Send is off: ${guard.reason ?? "the terminal isn't checked yet"}`, "round-why")] : canJump ? [] : [text("p", `No Jump: ${jumpReason()}`, "round-why")];
  return [row, ...why];
}

// Copy & Jump, or Copy reply: the reply held from the server goes on the clipboard inside the click, on the copy button's path, is kept
// as the copied one (`round_copied`), and the Jump brings the terminal forward.
function copyReply(round: Round, form: Form, session: Session, andJump: boolean) {
  const picks = picksOf(round, form);
  const held = form.asked === JSON.stringify(picks) ? form.reply : null;
  const copying = held === null ? invoke("round_reply", { session: round.session_id, turn: round.turn, picks, note: null }) : held;
  if (typeof copying === "string") copyText(copying);
  else void copying.then(copyText).catch(failure("round_reply", "error"));
  invoke("round_copied", { session: round.session_id, turn: round.turn, picks, note: null }).catch(failure("round_copied", "error"));
  form.copied = true;
  if (andJump) jump(session.id);
  releaseMode();
  redraw();
}

// Send: types the reply into the session's terminal (`round_send`); once it is sent the view closes and the rail decides its mode again.
function send(round: Round, form: Form, session: Session) {
  const picks = picksOf(round, form);
  form.sending = true;
  redraw();
  invoke("round_send", { session: session.id, turn: round.turn, picks, note: null })
    .then(() => {
      sent.add(keyOf(round));
      showing = null;
      releaseMode();
    })
    .catch((e: unknown) => {
      failure("round_send", "error")(e);
      // The guard may have changed: it is asked again.
      form.guard = null;
    })
    .finally(() => {
      form.sending = false;
      redraw();
    });
}

// ---- The message by its headings, while the round is read or once it failed (Q28)

/** The message split by its own Markdown headings: what comes before the first, then each heading's section; none outside code. */
function sectionsOf(message: string): { lead: string; sections: { title: string; body: string }[] } {
  const sections: { title: string; body: string[] }[] = [];
  const lead: string[] = [];
  let fence = false;
  for (const line of message.split("\n")) {
    if (/^\s*(```|~~~)/.test(line)) fence = !fence;
    const heading = fence ? null : /^#{1,6}\s+(.*?)\s*#*\s*$/.exec(line);
    if (heading) sections.push({ title: heading[1] ?? "", body: [] });
    else (sections.at(-1)?.body ?? lead).push(line);
  }
  return { lead: lead.join("\n").trim(), sections: sections.map(({ title, body }) => ({ title, body: body.join("\n").trim() })) };
}

// The message as folds, one per heading, the one holding the last question open; a message with no headings shows whole.
function sectionsElement(message: string): HTMLElement[] {
  const { lead, sections } = sectionsOf(message);
  if (!sections.length) return [rendered("div", message, "response round-message")];
  const asking = sections.map((section) => `${section.title}\n${section.body}`.includes("?")).lastIndexOf(true);
  const open = asking >= 0 ? asking : sections.length - 1;
  return [
    ...(lead ? [rendered("div", lead, "response round-message")] : []),
    ...sections.map((section, i) => {
      const fold = document.createElement("details");
      fold.className = "round-section";
      fold.open = i === open;
      fold.append(hint(text("summary", section.title), "Show or hide this part of the agent's message"), rendered("div", section.body, "response"));
      return fold;
    }),
  ];
}
