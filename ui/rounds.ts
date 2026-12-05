// The planning view (spec #967, "The rail (page)"; ticket #978): the round of questions a planning or triage turn's reply asks Daniel,
// extracted by the server (`rounds`), shows in the plan view's place (#899). It shows as a waiting plan does (Q35): at once when the rail
// is in Decision mode or the round was there when the session was selected, else under the hold as the dock's row "N questions waiting:
// open the planning view". There it is the minimized view (spec #998, ticket #1005): one line per question with its current answer, and the
// footer, which answers the whole round. Only Daniel opens it full size, a modal dialog over the map (⤢, a line, the dock's row, a press
// on its session: its row or Needs you, the top bar's Needs you), which reuses the plan view's parts: the stepper with one number per
// question (the agent's label, or its position), the step, card B per question, and the footer; Esc or a click outside closes it to the
// minimized view. While the round is being read the panel shows the agent's message folded by its own headings; a failed read shows the
// message and why. The reply is the server's (`round_reply`), asked again with each change of the form, so the clipboard write happens
// inside the click, on the copy button's path.

import { releaseMode, shownHold } from "./banner.js";
import { copyText } from "./copy-button.js";
import { availability, cut, element, failure, glyphOnly, hint, invoke, isUnavailable, keyed, logLine, messageOf, pressable, prose, statusLine, text } from "./dom.js";
import { inHerdr, jump, jumpLabel, jumpReason } from "./jump.js";
import { sessionName } from "./list-model.js";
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
// `context`: whether the question's quoted context is shown whole, not folded to two lines.
type Answer = { pick: RoundPick | null; open: number | null; writing: boolean; text: string; context?: boolean };
// `error`: the last failed send, copy or reply, shown on the footer's status line until the next one is tried. `followUps`: the prompt that
// asks for a recommendation, by question, held before its click (#1054); `followed`: what the last one did, on the same line.
type Form = { answers: Answer[]; step: number; why: boolean; scroll: boolean; notes: string; reply: string | null; asked: string; sending: boolean; copied: boolean; guard: SendGuard | null; error: string | null; followUps: Record<number, string>; followed: string | null };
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
// The round open full size, by key: only Daniel opens it, and it stays open through every redraw until he closes it, sends, or the round
// leaves the view. `wanted`: the session Daniel pressed (its row, its Needs you, the top bar's Needs you), whose open round opens full size
// once its rounds are known; settled then, or dropped once another session shows with no press waiting.
let full: string | null = null;
let wanted: string | null = null;
// What the panel and the full-size view drew last, so a draw that changes nothing keeps their nodes, the focus and a typed answer.
let drawn = "";
let drawnFull = "";
let redraw = () => {};
// A pointer press is down. A row selects on `pointerdown`, so the round can open under the press, and its release, outside the dialog,
// would light-dismiss (`closedby="any"`) the dialog it just opened: the dialog waits for the release (`opensAfterPress`).
let pressed = false;
let opensAfterPress = false;

// The full-size view's `<dialog>` (`index.html`), modal over the map.
const dialogOf = () => element("round-full") as HTMLDialogElement;

/** Starts the planning view: `again` draws the selected session again (the story, its dock and this view). The full-size view's close,
 * by Esc, a click outside or ⤡, is bound here once, so no redraw binds it again. */
export function startRounds(again: () => void) {
  redraw = again;
  const dialog = dialogOf();
  dialog.addEventListener("close", closed);
  lightDismiss(dialog);
  document.addEventListener(
    "pointerdown",
    () => {
      pressed = true;
    },
    true,
  );
  const released = () => {
    pressed = false;
    // After the `click` that follows the release, which the same task dispatches.
    if (opensAfterPress) setTimeout(() => redraw(), 0);
  };
  document.addEventListener("pointerup", released, true);
  document.addEventListener("pointercancel", released, true);
}

// Daniel closed the full-size view: the minimized view is back, the focus on the line of the question it showed, since the control that
// opened it may have been drawn again since. A close the view made itself (`shut`) has already let go of it.
function closed() {
  const dialog = dialogOf();
  if (dialog.open || full === null) return;
  const step = forms.get(full)?.step ?? 0;
  full = null;
  drawnFull = "";
  dialog.replaceChildren();
  redraw();
  const away = document.activeElement === null || document.activeElement === document.body;
  if (away) element("plan-view").querySelector<HTMLElement>(`[data-key="round-line-${step}"]`)?.focus({ preventScroll: true });
}

// The view lets go of the full-size view: the round left, or another took it.
function shut(dialog: HTMLDialogElement) {
  full = null;
  opensAfterPress = false;
  drawnFull = "";
  if (dialog.open) dialog.close();
  dialog.replaceChildren();
}

// A press and a release both outside the dialog close it, where the browser lacks `closedby` (Safari); `closedby="any"` does it elsewhere.
function lightDismiss(dialog: HTMLDialogElement) {
  if (typeof HTMLDialogElement === "undefined" || "closedBy" in HTMLDialogElement.prototype) return;
  const outside = (event: PointerEvent) => {
    const box = dialog.getBoundingClientRect();
    return event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom;
  };
  let pressed = false;
  dialog.addEventListener("pointerdown", (event) => {
    pressed = outside(event);
  });
  dialog.addEventListener("pointerup", (event) => {
    if (pressed && outside(event)) dialog.close();
    pressed = false;
  });
}

/** Daniel pressed session `id` (its row, its Needs you, the top bar's Needs you): its open round opens full size once its rounds are known,
 * even under the rail's Context mode, as the dock's row opens it. With no open round the press asks nothing more. */
export function wantRoundFull(id: string) {
  wanted = id;
}

// Settles Daniel's press on `wanted` on the first draw of that session once its rounds are known: its open round opens full size, else
// nothing does. A draw of another session with no press waiting drops it, so no round opens full size later by itself (user story 16).
function settleWanted(selected: Selection | null) {
  if (wanted === null) return;
  const session = selected?.agent === null ? selected.session : null;
  if (session?.id !== wanted) {
    if (studio.pending === null) wanted = null;
    return;
  }
  if (!roundsKnown(session.id)) return;
  wanted = null;
  const live = liveRound(session);
  if (live?.status === "open" && live.questions.length > 0) openFromSession(live);
}

// Opens `round` full size from its session (the dock's row, a press on the session): shown in the panel though Daniel went back to the
// story from it or Context mode holds it, which the act releases.
function openFromSession(round: Round) {
  const key = keyOf(round);
  back.delete(key);
  preferred = key;
  if (round.questions.length > 0) full = key;
  releaseMode();
}

// Opens `round` full size at question `step`.
function openFull(round: Round, form: Form, step: number) {
  form.step = step;
  full = keyOf(round);
  redraw();
}

// The round's form, made when the view first draws the round; a round drawn while it was read gains its questions' answers once they come.
const formOf = (round: Round): Form => {
  const key = keyOf(round);
  let form = forms.get(key);
  if (!form) {
    form = { answers: [], step: 0, why: false, scroll: false, notes: "", reply: null, asked: "", sending: false, copied: false, guard: null, error: null, followUps: {}, followed: null };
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
    if (full === from) full = to;
    if (preferred === from) preferred = to;
    if (atSelection === from) atSelection = to;
    if (back.has(from)) back.add(to);
  });
}

// Whether two questions are one, as the server joins them (`repeats`): the same label, or the same text with case and markdown set aside.
const labelKey = (question: RoundQuestion) => (question.label ?? "").trim().replace(/[.:]+$/, "").toLowerCase();
const sameQuestion = (a: RoundQuestion, b: RoundQuestion) => (labelKey(a) !== "" && labelKey(a) === labelKey(b)) || bare(a.question) === bare(b.question);

// `text` lower-cased as the server's `bare` makes it: each line's list, heading or quote marker removed, then every markdown mark (`*`, `_`,
// a backtick, a table's `|`) and all whitespace.
function bare(text: string): string {
  const marker = (line: string) => {
    const head = line.trimStart().replace(/^[#>]+/, "").trimStart();
    const rest = /^(?:[-*+]|\d+[.)])(\s[\s\S]*)$/.exec(head)?.[1];
    return rest ?? head;
  };
  return text.split("\n").map(marker).join("").replace(/[\s*_`|]/g, "").toLowerCase();
}

// `form` of round `older` as `newer`'s: each question's answer by its label or text; an option pick, or a pick of the recommendation, by
// the name of the option it answered, and a pick of a recommendation no option held while the agent's words are the same; back to
// untouched when they are gone (the server's `carried` is the same). The send guard is asked again.
function carried(form: Form, older: Round, newer: Round): Form {
  const answers = newer.questions.map((question): Answer => {
    const at = older.questions.findIndex((was) => sameQuestion(was, question));
    const answer = form.answers[at];
    const was = older.questions[at];
    if (answer === undefined || was === undefined) return { pick: null, open: null, writing: false, text: "" };
    const picked = answer.pick;
    if (picked?.kind !== "option" && picked?.kind !== "recommended") return { ...answer, open: null };
    const words = pickWords(was, picked);
    const option = question.options.findIndex((one) => one.name === words);
    const same = picked.kind === "recommended" && option < 0 && pickWords(question, picked) === words;
    const pick: RoundPick | null = same ? picked : option < 0 ? null : option === question.recommended ? { kind: "recommended" } : { kind: "option", option };
    return { ...answer, open: null, pick };
  });
  return { ...form, answers, reply: null, asked: "", sending: false, guard: null, error: null, followUps: {}, followed: null };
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
    round.status === "open" ? `${n} ${n === 1 ? "question" : "questions"} waiting: open the planning view` : round.status === "extracting" ? "Reading the questions: open the planning view" : "The questions could not be read: open the planning view";
  const row = pressable(text("button", words, "plan-row round-row"), null, () => openLive(round));
  row.dataset.plan = key;
  return [hint(row, "Answer the agent's questions one by one")];
}

// The round opens full size; one still read shows in the panel. Opening it is an act in the view: the rail's mode is decided again.
function openLive(round: Round) {
  openFromSession(round);
  redraw();
}

/**
 * `session`'s live round as the session panel's "Needs you · N questions ↑" reads it (#1023): its questions, and the press that opens it,
 * the dock's row's own; null with none.
 */
export function liveRoundOf(session: Session): { questions: number; open: () => void } | null {
  const round = liveRound(session);
  return round === null ? null : { questions: round.questions.length, open: () => openLive(round) };
}

/** What the dock's round row shows for `session`, so the dock is drawn again when it changes. */
export const roundRowState = (session: Session): string => {
  const round = liveRound(session);
  return round === null ? "" : `${keyOf(round)} ${round.status} ${round.questions.length}`;
};

/** The view forgets what it drew, and the minimized view's layout: the plan view took it, which answers a press on the session it shows. */
export function leaveRoundView(selected: Selection | null) {
  drawn = "";
  element("plan-view").classList.remove("round-mini");
  shut(dialogOf());
  if (wanted !== null && wanted === selected?.session.id) wanted = null;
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
// The round's extra notes as the reply takes them: none when empty.
const noteOf = (form: Form): string | null => (form.notes.trim() === "" ? null : form.notes);
const askedOf = (picks: RoundPick[], form: Form) => JSON.stringify([picks, noteOf(form)]);
// Whether question `i`'s answer is still the untouched default.
const untouched = (form: Form, i: number) => (form.answers[i]?.pick ?? null) === null;

// Asks the server for the reply the picks make, when they changed since it last asked; the answer is kept for the next click.
function askReply(round: Round, form: Form) {
  const picks = picksOf(round, form);
  const asked = askedOf(picks, form);
  if (asked === form.asked) return;
  form.asked = asked;
  form.reply = null;
  invoke("round_reply", { session: round.session_id, turn: round.turn, picks, note: noteOf(form) })
    .then((reply) => {
      if (form.asked === asked) form.reply = reply;
    })
    .catch(failure("round_reply"));
}

// Asks the server once for the prompt that asks for a recommendation on each question with none, so its click copies inside the gesture.
function askFollowUps(round: Round, form: Form) {
  round.questions.forEach((question, i) => {
    if (question.terminal || question.recommendation !== null || form.followUps[i] !== undefined) return;
    form.followUps[i] = "";
    invoke("round_follow_up", { session: round.session_id, turn: round.turn, question: i })
      .then((prompt) => {
        form.followUps[i] = prompt;
      })
      .catch(failure("round_follow_up"));
  });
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

// ---- Drawing

/**
 * Draws the planning view into the plan view's element for `selected`, when it has a round to show, and says which (its key, which the
 * dock hides the row of); null leaves the element to the caller. The panel shows the minimized view of a round with questions, else the
 * message while it is read; the full-size view shows over the map while Daniel has it open. Each is drawn again only when what it shows
 * changed, and a redraw never closes the full-size view.
 */
export function drawRoundView(selected: Selection | null): string | null {
  settleWanted(selected);
  const round = shownRound(selected);
  const dialog = dialogOf();
  if (round === null || selected === null) {
    drawn = "";
    shut(dialog);
    return null;
  }
  const session = selected.session;
  const form = formOf(round);
  const key = keyOf(round);
  if (round.status === "open") {
    askReply(round, form);
    askGuard(round, form, session);
    askFollowUps(round, form);
  }
  const asks = round.questions.length > 0;
  if (full !== null && (full !== key || !asks)) shut(dialog);
  const message = session.transcript.responses.at(-1) ?? "";
  const copied = form.copied || round.copied !== null;
  const state = JSON.stringify([key, round, form.answers, form.step, form.why, form.notes, form.sending, form.error, form.followed, copied, form.guard, message, session.terminal, sessionName(session), session.work.planning]);
  const view = element("plan-view");
  view.setAttribute("aria-label", "Questions");
  view.classList.toggle("round-mini", asks);
  if (state !== drawn) {
    drawn = state;
    swap(view, asks ? miniOf(round, form, session, copied) : [toStoryOf(key, round), bodyOf(round, form, session, message), barOf(round, form, session, copied)]);
  }
  if (full === key) {
    if (state !== drawnFull) {
      drawnFull = state;
      swap(dialog, [fullHeadOf(round, session), bodyOf(round, form, session, message), barOf(round, form, session, copied)]);
    }
    if (!dialog.open) {
      opensAfterPress = pressed;
      if (!pressed) dialog.showModal();
    }
  }
  return key;
}

// Puts `nodes` in `host` in place of what it held; the focus, and a typed answer's caret, stay on the control that had them.
function swap(host: HTMLElement, nodes: HTMLElement[]) {
  const active = host.contains(document.activeElement) ? (document.activeElement as HTMLElement | null) : null;
  const focused = active?.getAttribute("data-key") ?? null;
  const field = active?.tagName === "TEXTAREA" ? (active as HTMLTextAreaElement) : null;
  const caret = field ? ([field.selectionStart, field.selectionEnd] as const) : null;
  host.replaceChildren(...nodes);
  const again = focused === null ? null : ([...host.querySelectorAll<HTMLElement>("[data-key]")].find((node) => node.getAttribute("data-key") === focused) ?? null);
  again?.focus({ preventScroll: true });
  if (caret && again?.tagName === "TEXTAREA") (again as HTMLTextAreaElement).setSelectionRange(caret[0], caret[1]);
}

// "Back to the story": the round waits in the dock.
function backToStory(key: string) {
  back.add(key);
  showing = null;
  redraw();
  const row = element("dock").querySelector<HTMLElement>(".round-row");
  if (row?.dataset.plan === key) row.focus({ preventScroll: true });
}

function toStoryOf(key: string, round: Round): HTMLElement {
  const toStory = pressable(text("button", "Back to the story", "plan-back small quiet"), null, () => backToStory(key));
  return hint(toStory, round.status === "answered" || round.status === "closed" ? "Show the session's story" : "Show the session's story; the questions wait in the dock");
}

// The minimized view (prototype panel 3): "Back to the story" and ⤢ on one line, then one line per question (its number, its title, its
// current answer, ★ on a recommendation Daniel hasn't touched), each opening the round full size at its question, then the footer. It is as
// tall as what it holds, so it never scrolls.
function miniOf(round: Round, form: Form, session: Session, copied: boolean): HTMLElement[] {
  const key = keyOf(round);
  const open = round.status === "open";
  const n = round.questions.length;
  const head = text("div", "", "round-mini-head");
  const expand = keyed(pressable(text("button", "⤢", "round-expand quiet"), null, () => openFull(round, form, form.step)), "round-expand");
  expand.setAttribute("aria-label", "Open the questions full size");
  head.append(toStoryOf(key, round), text("p", `${n} ${n === 1 ? "question" : "questions"}${open ? " · ★ the agent's pick" : ""}`, "round-mini-count"), hint(expand, "Answer the questions in a large view over the map (Esc goes back)"));
  const list = text("ol", "", "round-lines");
  list.setAttribute("aria-label", "Questions");
  list.append(
    ...round.questions.map((question, i) => {
      const [answer, star, mine] = lineAnswer(round, form, question, i);
      const title = question.title?.trim() || question.question;
      const line = keyed(pressable(text("button", "", `round-line${mine ? " mine" : ""}`), null, () => openFull(round, form, i)), `round-line-${i}`);
      const said = text("span", "", "round-line-answer");
      said.append(cut(text("span", answer, "round-line-said")), ...(star ? [glyphOnly(" ★", "round-star")] : []));
      line.append(text("span", numberOf(question, i), "round-line-n"), cut(renderedInline("span", title, "round-line-title")), said);
      line.setAttribute("aria-label", `${labelOf(question, i)} ${title}: ${answer}${star ? " (the agent's pick)" : ""}`);
      const item = document.createElement("li");
      item.append(hint(line, "Open this question full size"));
      return item;
    }),
  );
  return [head, list, barOf(round, form, session, copied)];
}

// A minimized line's answer: its words, whether it is a recommendation Daniel hasn't touched (★), and whether it is his own.
function lineAnswer(round: Round, form: Form, question: RoundQuestion, i: number): [string, boolean, boolean] {
  if (round.status !== "open") return [round.answer?.raw != null ? "Typed in the terminal" : (pickWords(question, answeredPick(round, i)) ?? "Not answered"), false, false];
  if (question.terminal) return ["In the terminal", false, false];
  const answer = form.answers[i] ?? { pick: null, open: null, writing: false, text: "" };
  const pick = pickOf(question, answer);
  if (pick.kind === "skipped") return [answer.pick?.kind === "skipped" ? "Skipped" : "No answer", false, answer.pick !== null];
  const words = (pickWords(question, pick) ?? "").split("\n")[0] ?? "";
  return [words, answer.pick === null && pick.kind === "recommended", answer.pick !== null];
}

// The full-size view's head: the session's name, which holds its issue once, its planning state and how many questions, and ⤡, which
// closes it to the minimized view.
function fullHeadOf(round: Round, session: Session): HTMLElement {
  const head = text("header", "", "round-full-head");
  const titles = text("div", "", "round-full-titles");
  const title = cut(text("h2", sessionName(session), "round-full-title"));
  const n = round.questions.length;
  titles.append(title, text("p", [session.work.planning, `${n} ${n === 1 ? "question" : "questions"}`].filter(Boolean).join(" · "), "round-full-meta"));
  const shrink = keyed(pressable(text("button", "⤡", "round-shrink quiet"), null, () => dialogOf().close()), "round-shrink");
  shrink.setAttribute("aria-label", "Minimize the questions");
  head.append(titles, hint(shrink, "Back to one line per question in the panel (Esc, or a click outside)"));
  return head;
}

// The view's body: the stepper and the step for a round with questions; the message, by its headings, while it is read or once it failed.
function bodyOf(round: Round, form: Form, session: Session, message: string): HTMLElement {
  const body = text("div", "", "plan-body round-body");
  if (round.status === "extracting" || round.status === "failed") {
    const step = text("article", "", "plan-step");
    if (round.status === "failed") step.append(text("p", `The questions could not be read: ${round.reason}`, "round-notice"));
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
  form.scroll = form.why;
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
  const node = keyed(text("article", "", "plan-step round-step"), "round-step");
  // The full-size view opens with the focus on the question, which reads it, not on a control whose hint would cover the head.
  node.tabIndex = -1;
  node.autofocus = true;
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
  if (!question.terminal && question.context) node.append(contextElement(form, i, question.context));
  if (question.terminal) {
    node.append(text("p", "plotkeeper could not check this question against the agent's message: answer it in the terminal. The reply leaves it out.", "plan-lead"));
  } else {
    const pick = pickOf(question, answer);
    const rows = rowsOf(question);
    if (rows.length) node.append(rowsElement(form, i, rows, pick));
    const said = unmatched(question);
    if (said !== null) node.append(unmatchedElement(form, i, said, pick));
    const reason = whyLine(question);
    if (reason) node.append(reason);
    if (question.recommendation === null) node.append(noRecommendation(round, form, session, i));
    if (question.dropped) node.append(text("p", `${question.dropped} ${question.dropped === 1 ? "option" : "options"} could not be checked against the message and ${question.dropped === 1 ? "is" : "are"} left out.`, "plan-lead"));
    if (answer.writing || answer.pick?.kind === "own") node.append(ownField(form, i, labelOf(question, i)));
    if (answer.pick?.kind === "skipped") node.append(text("p", "Skipped: left out of the reply, so the agent asks again.", "plan-lead"));
    if (!rows.length && question.recommendation === null && answer.pick === null && !answer.writing) node.append(text("p", "The agent gave no options: write your own, or it is left out.", "plan-lead"));
    node.append(linksOf(form, i, answer, open, sectionFor(message, question) >= 0));
  }
  if (form.why) node.append(whyElement(form, message, question));
  node.append(movesOf(round, form));
  return node;
}

// The partial notice (B1): what of the round could not be read, that those parts are answered in the terminal, and that Accept all is off
// when it is.
function noticeOf(round: Round): HTMLElement | null {
  const terminal = round.questions.filter((question) => question.terminal).length;
  const dropped = round.questions.reduce((n, question) => n + question.dropped, 0);
  if (!terminal && !dropped && round.accept_all) return null;
  const parts = [
    ...(terminal ? [`${terminal} ${terminal === 1 ? "question" : "questions"} could not be checked against the message: answer ${terminal === 1 ? "it" : "them"} in the terminal`] : []),
    ...(dropped ? [`${dropped} ${dropped === 1 ? "option was" : "options were"} left out`] : []),
  ];
  const off = round.accept_all ? "" : " Accept all is off.";
  return text("p", `${parts.join("; ") || "Part of the round could not be checked"}.${off}`.replace(/^./, (c) => c.toUpperCase()), "round-notice");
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

// "Why <option>: <why>", the agent's reason for its recommendation, when the writer gave one and the question recommends something: an
// option, or a recommendation no option holds ("Why: <why>").
function whyLine(question: RoundQuestion): HTMLElement | null {
  const named = question.options[question.recommended ?? -1]?.name;
  if (!question.why || (named === undefined && unmatched(question) === null)) return null;
  return text("p", `${named ? `Why ${named}` : "Why"}: ${question.why}`, "round-why-line");
}

// What the agent quoted of its message that the question builds on, folded to two lines; a long one has a toggle that shows it whole.
function contextElement(form: Form, i: number, context: string): HTMLElement {
  const answer = form.answers[i] as Answer;
  const node = text("div", "", "round-context-box");
  const quote = rendered("blockquote", context, "round-context");
  quote.classList.toggle("whole", answer.context === true);
  node.append(quote);
  if (context.length > FOLD) {
    const more = keyed(pressable(text("button", answer.context ? "Show less" : "Show more", "link"), null, () => {
      // Read now: text typed since the last draw is in the form, not in the `answer` this draw held.
      const now = form.answers[i] as Answer;
      form.answers[i] = { ...now, context: !now.context };
      redraw();
    }), `round-context-${i}`);
    more.setAttribute("aria-expanded", String(answer.context === true));
    node.append(more);
  }
  return node;
}
// About two lines of a narrow step: a context longer than this gets the toggle.
const FOLD = 90;

// "The agent gave no recommendation", and the one click that asks for it (#1054): the follow-up prompt goes the way the reply goes, Send in
// Herdr past the guard, else Copy & Jump or Copy. The round stays open: the agent's next turn makes a new round, which closes this one.
function noRecommendation(round: Round, form: Form, session: Session, i: number): HTMLElement {
  const line = text("p", "", "round-no-recommendation");
  line.append(text("span", "The agent gave no recommendation"));
  const question = round.questions[i] as RoundQuestion;
  const sendable = inHerdr(session) && form.guard?.passes === true;
  const canJump = jumpLabel(session.terminal) !== null;
  const named = labelOf(question, i).replace(/[:.]$/, "");
  const ask = keyed(pressable(text("button", "Ask for a recommendation", "link"), null, () => {
    if (form.sending) return;
    const deliver = (prompt: string) => {
      form.error = null;
      if (sendable) {
        form.sending = true;
        redraw();
        invoke("see_session", { id: session.id }).catch(failure("see_session"));
        invoke("send", { session: session.id, text: prompt })
          .then(() => {
            form.followed = `Asked the agent for a recommendation on ${named}`;
          })
          .catch((e: unknown) => {
            // The guard may have changed: it is asked again.
            form.guard = null;
            failedOn(form, "send")(e);
          })
          .finally(() => {
            form.sending = false;
            redraw();
          });
        return;
      }
      copyText(prompt);
      form.followed = `Copied the request for a recommendation on ${named}: paste it in the terminal`;
      if (canJump) jump(session.id, failedOn(form, "jump"));
      redraw();
    };
    const held = form.followUps[i];
    if (held) deliver(held);
    else void invoke("round_follow_up", { session: round.session_id, turn: round.turn, question: i }).then(deliver).catch(failedOn(form, "round_follow_up"));
  }), `round-ask-${i}`);
  line.append(hint(ask, sendable ? "Send the agent a short request for its recommendation" : "Copy a short request for the agent's recommendation to paste in its terminal"));
  return line;
}

// "Write my own": a box whose text is the answer, newlines kept.
function ownField(form: Form, i: number, label: string): HTMLElement {
  const answer = form.answers[i] as Answer;
  const field = keyed(document.createElement("textarea"), `round-own-${i}`);
  field.className = "field round-own";
  field.name = `round-own-${i}`;
  field.autocomplete = "off";
  field.placeholder = "Write your own answer…";
  field.setAttribute("aria-label", `Your own answer to ${label}`);
  field.value = answer.text;
  field.addEventListener("input", () => {
    const now = form.answers[i] as Answer;
    form.answers[i] = { ...now, text: field.value, writing: true, pick: field.value.trim() ? { kind: "own", text: field.value } : null };
    // The stepper's ring follows without drawing the box again, which keeps the caret; the reply is asked for again.
    dialogOf().querySelector(".plan-steps")?.children[i]?.classList.toggle("answered", field.value.trim() !== "");
    const round = roundsOf(studio.selection?.session.id ?? "").find((one) => forms.get(keyOf(one)) === form);
    if (round) askReply(round, form);
  });
  return field;
}

// The step's links: "write my own", "skip" (or "undo skip") and "why?", which opens this question's part of the agent's message, or "full reply"
// (its whole message) when no heading is the question's.
function linksOf(form: Form, i: number, answer: Answer, open: boolean, part: boolean): HTMLElement {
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
  const why = link(part ? "why?" : "full reply", part ? "Read this question's part of the agent's message" : "Read the agent's whole message", () => {
    form.why = !form.why;
    form.scroll = form.why;
    redraw();
  }, `round-why-${i}`);
  why.setAttribute("aria-expanded", String(form.why));
  links.append(why);
  return links;
}

// The index of the section of `message` that is `question`'s: its heading holds the question's label (`Q8`, as a whole word) or its title;
// -1 when none does, or the message has no headings.
function sectionFor(message: string, question: RoundQuestion): number {
  const { sections } = sectionsOf(message);
  const label = labelKey(question);
  const title = (question.title ?? "").trim().toLowerCase();
  const found = (own: (heading: string) => boolean) => sections.findIndex((section) => own(section.title.toLowerCase()));
  const byLabel = label === "" ? -1 : found((heading) => new RegExp(`(^|[^a-z0-9])${label.replace(/[^a-z0-9]/g, "\\$&")}([^a-z0-9]|$)`).test(heading));
  return byLabel >= 0 || title === "" ? byLabel : found((heading) => heading.includes(title));
}

// "why?": the agent's message, rendered: by its headings with the question's section unfolded and scrolled into view, or whole when no
// heading is the question's.
function whyElement(form: Form, message: string, question: RoundQuestion): HTMLElement {
  const node = text("section", "", "round-why-text");
  node.setAttribute("aria-label", "The agent's message");
  const at = sectionFor(message, question);
  if (at < 0) {
    node.append(rendered("div", message, "response"));
    return node;
  }
  const parts = sectionsElement(message, at);
  node.append(...parts);
  const part = parts.find((one) => (one as HTMLDetailsElement).open && one.classList.contains("round-section"));
  // Once, as "why?" opens or the step moves: a later redraw keeps where Daniel scrolled.
  if (form.scroll && typeof requestAnimationFrame === "function") requestAnimationFrame(() => part?.scrollIntoView?.({ block: "nearest" }));
  form.scroll = false;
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
    const notes = round.answer?.note?.trim();
    if (notes) {
      const said = prose("p", `Notes: ${notes}`);
      said.className = "plan-notes";
      bar.append(said);
    }
    bar.append(text("p", said, "plan-answered"));
    return bar;
  }
  if (round.status === "extracting") {
    bar.append(statusLine("loading", "Reading the questions…"));
    return bar;
  }
  if (round.status === "failed") {
    bar.append(statusOf("Answer in the terminal"), ...jumpButtons(session));
    return bar;
  }
  bar.append(notesField(round, form), statusOf(statusWords(round, form, session, copied)), answersOf(round, form, session));
  return bar;
}

// The optional notes for the agent, after the answers: the reply ends with them under their own line.
function notesField(round: Round, form: Form): HTMLElement {
  const field = keyed(document.createElement("textarea"), "round-notes");
  field.className = "field round-notes";
  field.name = "round-notes";
  field.autocomplete = "off";
  field.rows = 1;
  field.placeholder = "Notes for the agent (optional)…";
  field.setAttribute("aria-label", "Notes for the agent, sent after your answers");
  field.value = form.notes;
  field.addEventListener("input", () => {
    form.notes = field.value;
    askReply(round, form);
  });
  return field;
}

// The footer's one status line: the last failed send, copy or reply, then what is under way, why Send is off or why there is no Jump,
// else how many questions Daniel answered himself.
function statusWords(round: Round, form: Form, session: Session, copied: boolean): string {
  if (form.error !== null) return form.error;
  if (form.sending) return "Sending…";
  if (form.followed !== null) return form.followed;
  if (copied) return "Copied: paste it in the terminal";
  if (inHerdr(session) && form.guard?.passes !== true) return `Send is off: ${form.guard?.reason ?? "the terminal isn't checked yet"}`;
  if (!inHerdr(session) && jumpLabel(session.terminal) === null) return `No jump: ${jumpReason()}`;
  const picked = round.questions.filter((_, i) => !untouched(form, i)).length;
  return picked === 0 ? "Waiting for your answers" : `${picked} of ${round.questions.length} answered`;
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

// The bar's answers, by where the session runs (spec #967, "Which buttons show"): in Herdr.app, Copy & Jump and Send (disabled with the
// guard's reason, which the status line says too); in another terminal the Jump knows, Copy & Jump; elsewhere Copy reply. Then Accept all,
// which confirms every untouched recommendation and answers as the bar's main button does; off when part of the round could not be read.
function answersOf(round: Round, form: Form, session: Session): HTMLElement {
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
  row.append(button(canJump ? "Copy & Jump" : "Copy reply", !sendable, canJump ? "Copy the reply and bring the session's terminal to the front" : "Copy the reply to paste in the session's terminal", null, copy));
  if (herdr) row.append(button("Send in Herdr", sendable, "Type the reply into the session's terminal in Herdr", sendable ? null : (guard?.reason ?? "Checking the terminal…"), () => send(round, form, session)));
  row.append(
    button("Accept all", false, "Take every recommendation you haven't changed, then answer", round.accept_all ? null : "Part of the round could not be read: answer it in the terminal", () => {
      round.questions.forEach((question, i) => {
        const answer = form.answers[i];
        if (answer && answer.pick === null && question.recommendation !== null && !question.terminal) answer.pick = { kind: "recommended" };
      });
      if (sendable) send(round, form, session);
      else copyReply(round, form, session, canJump, true);
    }),
  );
  return row;
}

// A failed send, copy or reply: on the status line while the full-size view is open, as the notice line is inert behind it (still logged),
// else on the notice line.
const failedOn = (form: Form, command: string) => (e: unknown) => {
  if (full === null) return failure(command, "error")(e);
  const reason = messageOf(e);
  form.error = `${failedWords[command] ?? "Failed"}: ${reason}`;
  logLine("error", `${command}: ${reason}`, false);
  redraw();
};
const failedWords: Record<string, string> = { round_send: "Not sent", send: "Not sent", round_follow_up: "Not asked", round_reply: "Not copied", round_copied: "Not kept as copied", jump: "No jump" };

// Copy & Jump, or Copy reply: the reply held from the server goes on the clipboard inside the click, on the copy button's path, is kept
// as the copied one (`round_copied`), and the Jump brings the terminal forward. Accept all returns to the story for the terminal handoff.
function copyReply(round: Round, form: Form, session: Session, andJump: boolean, returnToStory = false) {
  const picks = picksOf(round, form);
  const held = form.asked === askedOf(picks, form) ? form.reply : null;
  const args = { session: round.session_id, turn: round.turn, picks, note: noteOf(form) };
  form.error = null;
  form.followed = null;
  const deliver = (reply: string) => {
    copyText(reply);
    invoke("round_copied", args).catch(failedOn(form, "round_copied"));
    form.copied = true;
    const key = keyOf(round);
    if (showing === key) {
      releaseMode();
      if (returnToStory) backToStory(key);
      else redraw();
    }
    if (andJump) jump(session.id, failedOn(form, "jump"));
  };
  if (held === null) void invoke("round_reply", args).then(deliver).catch(failedOn(form, "round_reply"));
  else deliver(held);
}

// Send: types the reply into the session's terminal (`round_send`); once it is sent the view closes and the rail decides its mode again.
// The answer is Daniel's act on the session, so it is seen (#1019, "The read point"), before the reply starts its next turn.
function send(round: Round, form: Form, session: Session) {
  const picks = picksOf(round, form);
  form.sending = true;
  form.error = null;
  form.followed = null;
  redraw();
  invoke("see_session", { id: session.id }).catch(failure("see_session"));
  invoke("round_send", { session: session.id, turn: round.turn, picks, note: noteOf(form) })
    .then(() => {
      sent.add(keyOf(round));
      showing = null;
      releaseMode();
    })
    .catch((e: unknown) => {
      // The guard may have changed: it is asked again.
      form.guard = null;
      failedOn(form, "round_send")(e);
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
function sectionsElement(message: string, unfolded?: number): HTMLElement[] {
  const { lead, sections } = sectionsOf(message);
  if (!sections.length) return [rendered("div", message, "response round-message")];
  const asking = sections.map((section) => `${section.title}\n${section.body}`.includes("?")).lastIndexOf(true);
  const open = unfolded ?? (asking >= 0 ? asking : sections.length - 1);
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
