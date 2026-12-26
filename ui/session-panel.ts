// The session panel (specs #1019 and #1151): the rail's Context mode. At Your turn and Idle the turn card leads: what the agent did, what is
// Daniel's next, and the reply box. Then the session card (what the session is for, its state, the parts it changed and Show on map) and the
// "since you looked" timeline, drawn from the panel's model (`session-panel-model.ts`): a row per group of turns since the read point,
// newest first, each opening in place to a compact detail, then the earlier turns. Until Details is open only the latest, failed and opened
// groups have a row. Hover tints a row and lights its parts on the map, and never inserts content. The snapshot's
// base is kept for the panel's life, so a redraw never recomputes it: a new turn is added at the top, and nothing shown loses its ◆ until
// Daniel leaves or marks the session unseen. An agent that reports no turn trees has no part rows, ◆, `why?` or Show on map.
//
// ▶ in the "since you looked" header enters Timeline mode (spec #1085, `timeline.ts`), for any session with a turn: while it is on, the
// panel shows only the mode's turn card in place of the cards and the rows. Leaving the session leaves the mode (`forgetPanel`).

import { askAnchor, whyAnswer } from "./ask.js";
import { copyText } from "./copy-button.js";
import { age, availability, code, cut, failure as failed, glyphOnly, held as heldNode, hint, invoke, isUnavailable, keepOnly, keyed, messageOf, onEnter, pressable, stamp, storedDisclosure, text } from "./dom.js";
import { inHerdr, jump, jumpLabel, jumpReason } from "./jump.js";
import { shortPaths } from "./paths.js";
import { cameBack, groupLit, groupsOf, litOf, partAnchor, partRows, rowLine, snapshotOf, type Group, type Lit, type PartAnchor, type PartRows, type PartsOf, type TurnCard } from "./session-panel-model.js";
import { enterTimeline, enterWanted, leaveTimeline, timelineNodes, timelineOn } from "./timeline.js";
import { LIMIT_WAIT, stateLabels, type PartLine, type Removed, type ReplyPrompt, type SendGuard, type Session, type Subagent, type SummaryLine, type Turn } from "./types.js";
import { endedOn, plural, shownState, stoppedOn, removedNodes, withoutAgentSays } from "./words.js";

/** What the story gives the panel to draw `session`, the server's own, its state not the held mode's. */
export type PanelInput = {
  session: Session;
  // Turn `index`'s writer's Headline and Body lines, the Headline null while it has none: never the reply's first line.
  read: (index: number) => { headline: string | null; body: SummaryLine[] };
  // What the secret check took out of turn `index`'s summary request.
  removed?: (index: number) => Removed[] | undefined;
  // "#N · the issue's title", else the Goal.
  purpose: string;
  // What the purpose's press opens: the Goal, the last decision and the facts' fold.
  opened: HTMLElement[];
  // Needs you's questions, null when there is no count to give, and ↑'s press, the round line's own act.
  up: { questions: number | null; open: () => void };
  // The parts a turn lights by the map's placement, cut at 7 days (`turnLit`), and a part's name on the map.
  lit: PartsOf;
  name: (part: string) => string;
  // Hovering or focusing `node` lights `lit`'s parts on the map; leaving clears them (the story's turn lighting, #560).
  lights: (node: HTMLElement, lit: Lit) => void;
  // Pans `lit`'s parts clear of the panel.
  reveal: (lit: Lit) => void;
  // Opens subagent `agent`'s own view.
  select: (agent: string) => void;
  // The card's last rows, such as "PR brief ready".
  foot: HTMLElement[];
  // The newest turn's turn card (#1068): its content and its Full reply fold, null when the session has no turn. Drawn at Your turn and Idle only.
  turn: { card: TurnCard; fold: HTMLElement | null } | null;
  // The turn whose row flashes once, as "This session here"'s press asks (#561).
  flash: number | null;
  redraw: () => void;
  now: number;
};

// What the panel holds for the session it shows, for its life: the snapshot's base, the `seen_at_selection` it was taken from (`from`),
// and what Daniel opened, `why` the anchor of the part whose `[why?]` is open, as it was at the press. Another session drawn, or
// `forgetPanel` at a selection, starts afresh.
type Held = { session: string; base: number; from: number | undefined; purpose: boolean; why: PartAnchor | null; earlier: boolean; rows: Set<number> };
let held: Held | null = null;
export const sessionDetails = storedDisclosure("session-panel-details");

/** Daniel selected a session, or none: the next draw takes the snapshot's base from the selection again, with nothing open, and Timeline mode leaves. */
export function forgetPanel() {
  held = null;
  leaveTimeline(false);
}

// The base moves only with `seen_at_selection`, which only Daniel's acts move: a selection, or his marking the session unseen (#1019, "The
// read point"). The read point (`seen`, `see_session`) never moves it, so what is on screen stays put while he reads.
function heldFor(session: Pick<Session, "id" | "seen" | "seen_at_selection">): Held {
  const from = session.seen_at_selection;
  if (held?.session !== session.id) held = { session: session.id, base: from ?? session.seen, from, purpose: false, why: null, earlier: false, rows: new Set() };
  else if (from !== undefined && from !== held.from) Object.assign(held, { base: from, from });
  return held;
}

// A press's change to what the panel holds for `session`, read at the press: a draw keeps the pressed node, and its listener, across a
// selection that starts the panel afresh.
function change(session: string, redraw: () => void, act: (kept: Held) => void) {
  if (held?.session !== session) return;
  act(held);
  redraw();
}

// Each session's behaviour lines as the server last gave them (`part_lines`), asked again whenever the store changed.
const partLines = new Map<string, PartLine[]>();

/** Asks for `session`'s behaviour lines again: it was selected, or the store changed. `arrived` runs when they changed. */
export function askPartLines(session: string, arrived: () => void) {
  invoke("part_lines", { id: session })
    .then((given) => {
      if (JSON.stringify(given) === JSON.stringify(partLines.get(session) ?? [])) return;
      partLines.set(session, given);
      arrived();
    })
    .catch(failed("part_lines"));
}

const membersOf = (group: Group) => [group.lead, ...group.wakes];
const turnsOf = (session: Session, indexes: number[]) => indexes.map((i) => session.turns[i]).filter((turn): turn is Turn => turn !== undefined);
// A failure as it reads: ✗ for the eye, hidden from assistive tech, which hears "failed" once (#456).
function failure(tag: "span" | "p", words: string): HTMLElement {
  const node = text(tag, "", "since-fail");
  const mark = text("span", "✗ ");
  mark.setAttribute("aria-hidden", "true");
  node.append(mark, words);
  return node;
}
const failedIn = (turns: Turn[]) => turns.flatMap((turn) => turn.checks.filter((check) => check.status === "failed"));

/**
 * Opens turn `index`'s row in place, among the earlier turns too, for "This session here"'s press and Ask about; says the row's lead turn,
 * whose `.since-turn[data-turn]` it is, null for a turn the panel doesn't have.
 */
export function unfoldTurn(session: Session, index: number): number | null {
  const kept = heldFor(session);
  const { shown, earlier } = snapshotOf(session.turns.length, kept.base);
  const before = earlier.includes(index);
  const group = groupsOf(session.turns, before ? earlier : shown).find((one) => membersOf(one).includes(index));
  if (!group) return null;
  kept.rows.add(group.lead);
  if (before) kept.earlier = true;
  return group.lead;
}

/** The panel for `input.session`, keyed by it, so the rail's `patch` keeps its nodes, and what Daniel opened, across draws. */
export function panelElement(input: PanelInput): HTMLElement {
  const { session } = input;
  const kept = heldFor(session);
  const snapshot = snapshotOf(session.turns.length, kept.base);
  if (timelineOn() && !timelineOn(session.id)) leaveTimeline(false);
  enterWanted(input);
  const node = keyed(document.createElement("section"), `session-panel ${session.id}`);
  node.id = "session-panel";
  node.className = "session-panel";
  node.setAttribute("aria-label", "Where the session stands");
  if (timelineOn(session.id)) node.append(...timelineNodes(input));
  else node.append(...turnCard(input), card(input, kept, snapshot.recent ? 0 : kept.base), ...timeline(input, kept, snapshot));
  return node;
}

// ---- The turn card

// At Your turn and Idle the card reads down to the reply box. The work line and Full reply open independently.
function turnCard(input: PanelInput): HTMLElement[] {
  const { session, turn } = input;
  if (!turn || (session.state !== "your_turn" && session.state !== "idle")) return [];
  const { card: said, fold } = turn;
  const error = stoppedOn(session.turns.at(-1));
  const reply = replyOf(input);
  const turnNumber = session.turns.length;
  const key = `turn-card ${session.id} ${turnNumber} ${stamp(JSON.stringify([said, error, input.removed?.(turnNumber - 1)]))}`;
  const node = keyed(document.createElement("section"), key);
  node.className = "turn-card";
  node.setAttribute("aria-label", "This turn");
  // Once the focus leaves the card, the empty box's controls fold (style.css). When a press elsewhere takes it, they wait for the click: a
  // fold before it would move what was pressed from under the pointer.
  node.addEventListener("focusout", () => {
    if (!document.documentElement.matches(":active")) return;
    node.classList.add("pressed");
    window.addEventListener("pointerup", () => setTimeout(() => node.classList.remove("pressed")), { once: true });
  });
  if (error) node.append(text("p", error, "turn-card-line turn-failed"));
  if (said.headline) node.append(text("p", said.headline, "turn-card-line"));
  node.append(...removedNodes(input.removed?.(turnNumber - 1)));
  if (said.next !== null) {
    node.append(text("h3", "You next", "turn-card-label"));
    if (said.next.length > 1) node.append(turnList(said.next, "turn-card-next"));
    else if (said.next[0] !== undefined) node.append(text("p", said.next[0], "turn-card-next"));
    else node.append(text("p", "Nothing waiting on you", "turn-card-nothing"));
  }
  if (said.workLine) {
    // One native fold for the turn: it owns its open state even between a press and its queued toggle event, and a revised summary
    // only fills it again, so its line stays open and focused.
    if (reply.work?.key !== key) {
      const work = reply.work?.fold ?? workFold(`${session.id} ${turnNumber}`);
      const [line, ...lists] = work.children;
      if (line) line.textContent = said.workLine;
      for (const list of lists) list.remove();
      if (said.did?.length) work.append(text("h3", "Agent did", "turn-card-label"), turnList(said.did, "turn-card-did"));
      for (const open of said.notDone) work.append(text("p", `Not done: ${open}`, "turn-card-open"));
      reply.work = { key, fold: work };
    }
    node.append(heldNode(reply.work.fold));
  }
  if (fold) node.append(fold);
  node.append(...replyNodes(reply, said.prompts ?? []));
  return [node];
}

function workFold(turn: string): HTMLDetailsElement {
  const work = document.createElement("details");
  work.className = "fold turn-card-work";
  work.append(hint(keyed(document.createElement("summary"), `turn-work-summary ${turn}`), "Show or hide what the agent finished and what remains", "end"));
  return work;
}

function turnList(items: string[], className: string): HTMLElement {
  const list = text("ol", "", className);
  list.append(...items.map((item) => text("li", item)));
  return list;
}

// ---- The turn card's reply (ticket #1069)

// What the turn card holds for a session, for the page's life: this turn's work fold and the reply box, both kept as they are by every draw
// (`held`), so the fold's open state, a draft, its caret and the focus stay while the card is drawn anew (a summary arriving); Send's guard, asked once per ended turn (`turns`); whether a send is under
// way; the line under the box, once an act said something (a failed send, a copy); and the latest draw's input, which the box's and the
// buttons' handlers read at the press, as a kept node keeps the handler of the draw that made it.
type HeldCard = { work: { key: string; fold: HTMLDetailsElement } | null; field: HTMLTextAreaElement; turns: number; guard: SendGuard | null; sending: boolean; said: string | null; input: PanelInput };
const replies = new Map<string, HeldCard>();

/** Drops the reply boxes of sessions no longer listed. */
export function forgetReplies(listed: ReadonlySet<string>) {
  keepOnly(replies, (id) => listed.has(id));
}

const sendable = (reply: HeldCard) => inHerdr(reply.input.session) && reply.guard?.passes === true;
// Why Send can't type, in one line: the guard's reason in Herdr.app, else that the session runs elsewhere.
const offReason = (reply: HeldCard) => (inHerdr(reply.input.session) ? (reply.guard?.reason ?? "Checking the terminal…") : "This session doesn't run in Herdr.app");
const copyLabel = (session: Session) => (jumpLabel(session.terminal) === null ? "Copy reply" : "Copy & Jump");

function replyOf(input: PanelInput): HeldCard {
  const { session } = input;
  const reply: HeldCard = replies.get(session.id) ?? { work: null, field: replyField(session.id), turns: session.turns.length, guard: null, sending: false, said: null, input };
  if (reply.turns !== session.turns.length) Object.assign(reply, { turns: session.turns.length, work: null, guard: null, said: null });
  reply.input = input;
  replies.set(session.id, reply);
  return reply;
}

// The box: one line that grows (`field-sizing`), Enter sending and Shift+Enter adding a line, except the Enter that confirms an input
// method's word (Safari's out-of-order one reports keyCode 229).
function replyField(id: string): HTMLTextAreaElement {
  const field = keyed(document.createElement("textarea"), `turn-reply ${id}`);
  field.className = "field turn-reply";
  field.rows = 1;
  field.name = "turn-reply";
  field.autocomplete = "off";
  field.placeholder = "Write my own…";
  field.setAttribute("aria-label", "Your reply to the agent");
  onEnter(field, () => submit(id), true);
  // Typing again clears what the last act said.
  field.addEventListener("input", () => {
    const reply = replies.get(id);
    if (reply?.said == null) return;
    reply.said = null;
    reply.input.redraw();
  });
  return field;
}

// The pills (the agent's first, then the suggested one), the box and its foot.
function replyNodes(reply: HeldCard, prompts: ReplyPrompt[]): HTMLElement[] {
  askGuard(reply);
  reply.field.readOnly = reply.sending;
  const nodes: HTMLElement[] = [];
  const ordered = [...prompts.filter((one) => one.from === "agent"), ...prompts.filter((one) => one.from === "suggested")];
  if (ordered.length) {
    const row = text("div", "", "turn-pills");
    row.append(...ordered.map((prompt) => pill(reply.input.session.id, prompt)));
    nodes.push(row);
  }
  nodes.push(heldNode(reply.field), replyFoot(reply));
  return nodes;
}

// One pill: one line, cut with an ellipsis, its hover naming who wrote it and holding its whole text. A press puts it in the box.
function pill(id: string, prompt: ReplyPrompt): HTMLElement {
  const suggested = prompt.from === "suggested";
  const node = keyed(pressable(text("button", "", `turn-pill${suggested ? " suggested" : ""}`), null, () => fill(id, prompt.text)), `turn-pill ${id} ${prompt.from} ${stamp(prompt.text)}`);
  if (suggested) node.append(glyphOnly("✦ "));
  node.append(prompt.text);
  return hint(node, `${suggested ? "Suggested by plotkeeper, not in the agent's reply" : "Proposed in the agent's reply"}: ${prompt.text}`);
}

function fill(id: string, words: string) {
  const reply = replies.get(id);
  if (!reply || reply.sending) return;
  reply.field.value = words;
  reply.field.focus();
  if (reply.said === null) return;
  reply.said = null;
  reply.input.redraw();
}

// Asks the switchboard's guard once per ended turn for a Herdr.app session, to offer Send or say why not (spec #967, "When the guard runs").
// An answer that lands once the guard was asked again (a later turn ended, or a send failed) is dropped, so it never stands for the newer ask.
function askGuard(reply: HeldCard) {
  const { session } = reply.input;
  if (!inHerdr(session) || reply.guard !== null) return;
  const asking: SendGuard = { passes: false, reason: "Checking the terminal…" };
  reply.guard = asking;
  invoke("send_guard", { session: session.id })
    .catch((e: unknown): SendGuard => ({ passes: false, reason: messageOf(e) }))
    .then((guard) => {
      if (reply.guard !== asking) return;
      reply.guard = guard;
      reply.input.redraw();
    });
}

// The line under the box, then Copy & Jump (Copy reply where the Jump knows no terminal) and, in Herdr.app, Send in Herdr, the main one
// past the guard, else unavailable with its reason.
function replyFoot(reply: HeldCard): HTMLElement {
  const { session } = reply.input;
  const id = session.id;
  const can = sendable(reply);
  const foot = text("div", "", "turn-reply-foot");
  if (reply.sending || reply.said !== null) foot.classList.add("has-status");
  const words = reply.said ?? (reply.sending ? "Sending…" : can ? "Enter sends · Shift+Enter new line" : !inHerdr(session) && jumpLabel(session.terminal) === null ? `No jump: ${jumpReason()}` : `Send is off: ${offReason(reply)}`);
  const status = text("span", words, "turn-reply-status");
  status.setAttribute("role", "status");
  const buttons = text("span", "", "turn-reply-buttons");
  const button = (words: string, primary: boolean, hover: string, why: string | null, click: () => void) => {
    const node = keyed(pressable(text("button", words, primary ? "btn small primary" : "btn small"), null), `turn-reply-${words} ${id}`);
    availability(node, hover, reply.sending ? "Sending the reply…" : why);
    // Safari blurs the field without focusing a pressed button. Keep the empty box's controls visible until click.
    node.addEventListener("mousedown", (event) => {
      if (event.button === 0 && !replies.get(id)?.field.value) event.preventDefault();
    });
    node.addEventListener("click", () => {
      if (!isUnavailable(node)) click();
    });
    return node;
  };
  const jumps = jumpLabel(session.terminal) !== null;
  buttons.append(button(copyLabel(session), !can, jumps ? "Copy the reply and bring the session's terminal to the front" : "Copy the reply to paste in the session's terminal", null, () => copy(id)));
  if (inHerdr(session)) buttons.append(button("Send in Herdr", can, "Type the reply into the session's terminal in Herdr (Enter)", can ? null : offReason(reply), () => submit(id)));
  foot.append(status, buttons);
  return foot;
}

// Copy & Jump, or Copy reply: the box's text on the clipboard inside the press, and the Jump brings the terminal forward.
function copy(id: string) {
  const reply = replies.get(id);
  if (!reply) return;
  const { session, redraw } = reply.input;
  const words = reply.field.value;
  if (!words.trim()) {
    reply.said = "Nothing to copy: write a reply, or press a pill";
    return redraw();
  }
  copyText(words);
  reply.said = "Copied: paste it in the terminal";
  if (jumpLabel(session.terminal) !== null) {
    jump(id, (e) => {
      reply.said = `No jump: ${messageOf(e)}`;
      reply.input.redraw();
    });
  }
  redraw();
}

// Enter, or Send in Herdr: the box's text typed into the session's terminal (`send`), the session seen first, as the planning view's Send
// is (#1019, "The read point"). Where Send can't type, Enter only says why: it never copies or jumps on its own. A sent reply empties the
// box; a failed one keeps it and says why, and the guard is asked again.
function submit(id: string) {
  const reply = replies.get(id);
  if (!reply || reply.sending) return;
  const words = reply.field.value;
  if (!words.trim()) return;
  if (!sendable(reply)) {
    reply.said = `Not sent: ${offReason(reply)}; use ${copyLabel(reply.input.session)}`;
    return reply.input.redraw();
  }
  reply.sending = true;
  reply.said = null;
  reply.input.redraw();
  invoke("see_session", { id }).catch(failed("see_session"));
  invoke("send", { session: id, text: words })
    .then(() => {
      reply.field.value = "";
      reply.said = "Sent";
    })
    .catch((e: unknown) => {
      reply.guard = null;
      reply.said = `Not sent: ${messageOf(e)}`;
    })
    .finally(() => {
      reply.sending = false;
      reply.input.redraw();
    });
}

// ---- The card

function card(input: PanelInput, kept: Held, base: number): HTMLElement {
  const { session } = input;
  const node = keyed(document.createElement("div"), `session-card ${session.id}`);
  node.className = "session-card";
  const purpose = keyed(pressable(text("button", "", "card-purpose"), null, () => change(session.id, input.redraw, (now) => {
    now.purpose = !now.purpose;
  })), `card-purpose ${session.id}`);
  purpose.setAttribute("aria-expanded", String(kept.purpose));
  const caret = text("span", kept.purpose ? "▾" : "▸", "card-caret");
  caret.setAttribute("aria-hidden", "true");
  purpose.append(text("span", input.purpose, "card-purpose-text"), caret);
  // The panel's hints open beside it, at the row's inline end, so none covers the rows above (#1023).
  hint(purpose, kept.purpose ? "Hide the Goal, your last decision and the facts" : "Show the Goal, your last decision and the facts", "end");
  node.append(purpose);
  if (kept.purpose && input.opened.length) {
    const opened = text("div", "", "card-goal");
    opened.append(...input.opened);
    node.append(opened);
  }
  node.append(stateLine(input));
  if (session.capabilities.turn_trees) node.append(...partNodes(input, kept, base));
  if (input.foot.length) {
    const foot = text("div", "", "card-foot");
    foot.append(...input.foot);
    node.append(foot);
  }
  return node;
}

// "Running · 4m · 2 subagents", "Waiting for the limit to reset", "Your turn · 3m ago" or "Needs you · 2 questions ↑", from the session's own state.
function stateLine(input: PanelInput): HTMLElement {
  const { session, now } = input;
  const line = text("p", "", "card-state");
  line.dataset.state = session.state;
  const last = session.turns.at(-1);
  if (session.state === "needs_you") {
    const n = input.up.questions;
    const up = keyed(pressable(text("button", "↑", "card-up quiet small"), null, input.up.open), `card-up ${session.id}`);
    up.setAttribute("aria-label", "Go to the questions");
    line.append(`Needs you${n ? ` · ${plural(n, "question")}` : ""} `, hint(up, "Open what the agent asks you, as its line in the dock does"));
    return line;
  }
  if (shownState(session) === LIMIT_WAIT) {
    line.textContent = stateLabels[LIMIT_WAIT];
    return line;
  }
  if (session.state === "running") {
    const running = session.agents.filter((agent) => agent.ended_at === null).length;
    line.textContent = [stateLabels.running, ...(last ? [age(last.started_at, now)] : []), ...(running ? [plural(running, "subagent")] : [])].join(" · ");
    return line;
  }
  const ago = last ? age(last.ended_at ?? last.started_at, now) : null;
  line.textContent = [stateLabels[session.state], ...(ago === null ? [] : [ago === "0m" ? "just now" : `${ago} ago`])].join(" · ");
  return line;
}

// The touched parts, at most 3 calm rows, then "+ N more parts" and Show on map. A row's line is its behaviour line, muted after
// "(earlier)" once a later turn changed the part, else its files, in italics. A press opens `[why?]` under it (#1025): the writer's short
// answer to why the session went there, then the part's files. The answer is asked with the anchor of the press, so a turn that changes
// the part while it is open asks nothing and says the answer is earlier; the next press asks afresh.
function partNodes(input: PanelInput, kept: Held, base: number): HTMLElement[] {
  const { session } = input;
  const { rows, more } = partRows(session.turns, base, input.lit, partLines.get(session.id) ?? []);
  if (!rows.length) return [];
  const list = text("ul", "", "card-parts");
  list.setAttribute("aria-label", "Parts this session changed");
  for (const row of rows) {
    const open = kept.why?.part === row.part;
    const name = input.name(row.part);
    // The press's anchor is the row's at the draw, so the key pins it: a later turn that changes the part gives a new row and listener.
    const key = `${session.id} ${row.part} ${row.from} ${row.to} ${stamp(JSON.stringify(row.files))}`;
    const item = keyed(document.createElement("li"), `card-part-item ${key}`);
    const button = keyed(pressable(text("button", "", `card-part${row.recent ? " recent" : ""}`), null, () => change(session.id, input.redraw, (now) => {
      now.why = now.why?.part === row.part ? null : partAnchor(row);
    })), `card-part ${key}`);
    button.setAttribute("aria-expanded", String(open));
    const since = row.mark === "◆" ? ", new since you looked" : row.recent ? ", changed since you looked" : "";
    button.setAttribute("aria-label", `${name}${since}: ${row.stale ? "(earlier) " : ""}${row.line}`);
    const dot = text("span", row.mark, `part-dot${row.mark === "◆" ? " new" : ""}`);
    dot.setAttribute("aria-hidden", "true");
    const why = text("span", open ? "close" : "why?", "part-why");
    why.setAttribute("aria-hidden", "true");
    const does = text("span", row.line, `part-does${row.made ? " made" : ""}${row.stale ? " stale" : ""}`);
    // A line a later turn made stale says so in words, not by its muted colour alone, and first, so a line cut at 2 lines keeps it.
    if (row.stale) does.prepend(text("span", "(earlier)", "part-earlier"), " ");
    button.append(dot, text("span", name, "part-name"), why, does);
    // Beside the panel, to the row's right, so the hint covers none of the rows above.
    hint(button, open ? `Hide why the session went into ${name}` : `Ask why the session went into ${name}, and show its files`, "end");
    item.append(button);
    if (open && kept.why) item.append(whyOf(session.id, kept.why, row, name));
    // The part's files across the turns that changed it, so its hover lights the part, dated by the last of them.
    input.lights(item, litOf(session.turns.filter((turn) => turn.files?.files.some((file) => row.files.includes(file.path))), (path) => row.files.includes(path)));
    list.append(item);
  }
  const nodes: HTMLElement[] = [list];
  const foot = text("div", "", "card-parts-foot");
  if (more) foot.append(text("p", `+ ${plural(more, "more part")}`, "card-more"));
  const lit = litOf(session.turns.filter((turn) => input.lit(turn).length > 0));
  const show = keyed(pressable(text("button", "Show on map", "quiet small card-show"), null, () => input.reveal(lit)), `card-show ${session.id} ${stamp(JSON.stringify(lit))}`);
  foot.append(hint(show, "Pan the map so the parts this session changed show beside the story"));
  nodes.push(foot);
  return nodes;
}

// `[why?]` open under a part row: the answer to `asked`, the anchor of the press, said to be earlier once a later turn changed the part, then
// the part's files.
function whyOf(session: string, asked: PartAnchor, row: PartRows["rows"][number], name: string): HTMLElement {
  const box = filesOf(row.files, "part-files");
  const later = row.to !== asked.to ? [text("p", "(earlier) The part changed since this answer: close and open it for a fresh one.", "why-earlier")] : [];
  box.prepend(whyAnswer(session, asked, name), ...later);
  return box;
}

// A list of changed files, 8, then "+ N more".
function filesOf(paths: string[], className: string): HTMLElement {
  const box = text("div", "", className);
  const list = text("ul", "", "panel-files");
  list.append(...paths.slice(0, 8).map((path) => {
    const item = document.createElement("li");
    item.append(code(shortPaths(path)[0]));
    return item;
  }));
  box.append(list);
  if (paths.length > 8) box.append(text("p", `+ ${paths.length - 8} more`, "panel-k"));
  return box;
}

// ---- The timeline

function timeline(input: PanelInput, kept: Held, snapshot: ReturnType<typeof snapshotOf>): HTMLElement[] {
  const { session } = input;
  const groups = groupsOf(session.turns, snapshot.shown);
  const alwaysShown = (group: Group) => kept.rows.has(group.lead) || membersOf(group).some((i) =>
    i === session.turns.length - 1 || stoppedOn(session.turns[i]) !== null || session.turns[i]?.checks.some((check) => check.status === "failed"));
  const head = text("div", "", "since-head");
  head.append(text("h3", `${snapshot.recent ? "Recent" : "Since you looked"} · ${groups.length}`, "since-lead"), ...timelineControl(input));
  const nodes: HTMLElement[] = [head];
  if (groups.length) nodes.push(rowsOf(input, kept, sessionDetails.get() ? groups : groups.filter(alwaysShown), "since-turns"));
  else if (!snapshot.recent) nodes.push(text("p", "Nothing new since you looked", "since-nothing"));
  if (snapshot.earlier.length) {
    const earlier = groupsOf(session.turns, snapshot.earlier);
    const toggle = keyed(pressable(text("button", "", "since-earlier quiet small"), null, () => change(session.id, input.redraw, (now) => {
      now.earlier = !now.earlier;
    })), `since-earlier ${session.id}`);
    toggle.setAttribute("aria-expanded", String(kept.earlier));
    const caret = text("span", kept.earlier ? "▾" : "▸", "card-caret");
    caret.setAttribute("aria-hidden", "true");
    toggle.append(caret, ` ${plural(earlier.length, "earlier turn")}`);
    nodes.push(hint(toggle, kept.earlier ? "Hide the turns before these" : "Show the turns before these, grouped the same way", "end"));
    const visible = kept.earlier ? earlier : earlier.filter(alwaysShown);
    if (visible.length) nodes.push(rowsOf(input, kept, visible, "since-turns earlier"));
  }
  return nodes;
}

// ▶, which enters Timeline mode at the first unseen turn, else the latest: for any session with a turn, an agent without a ledger or turn
// trees included, which gets its turns only.
function timelineControl(input: PanelInput): HTMLElement[] {
  const { session } = input;
  if (!session.turns.length) return [];
  const start = keyed(pressable(text("button", "", "since-timeline quiet small"), null, () => enterTimeline(input)), `since-timeline ${session.id}`);
  start.append(glyphOnly("▶ "), "timeline");
  return [hint(start, "Step through this session's turns on the map; ← → move, Esc leaves", "end")];
}

function rowsOf(input: PanelInput, kept: Held, groups: Group[], className: string): HTMLElement {
  const list = keyed(text("ol", "", className), className);
  list.append(...[...groups].reverse().map((group) => row(input, kept, group)));
  return list;
}

// A step as a person reads it: an MCP tool as its server and action, no leading variable assignments or `cd … &&`, its paths shortened.
function stepWords(tool: string, detail: string | null): string {
  const mcp = /^mcp__(.+?)__(.+)$/.exec(tool);
  const name = mcp ? `${mcp[1]}: ${mcp[2]}` : tool;
  const first = (detail ?? "").split("\n")[0]?.replace(/^(\s*\w+=\S+\s+)+/, "").replace(/^cd\s+\S+\s*(&&|;)\s*/, "") ?? "";
  return first ? `${name} · ${shortPaths(first)[0]}` : name;
}

// One group's row: its number, its line and a failed check, `✗ N failed`. When its last turn ended on an error, its line says that, or the
// agent's reason alone while the agent waits for its usage limit to reset (#1672). The live turn shows its step and its running subagents under it.
function row(input: PanelInput, kept: Held, group: Group): HTMLElement {
  const { session } = input;
  const members = membersOf(group);
  const turns = turnsOf(session, members);
  const lead = turns[0] as Turn;
  const last = turns.at(-1) as Turn;
  const live = session.state === "running" && members.includes(session.turns.length - 1) && last.ended_at === null;
  const lit = groupLit(session.turns, group);
  const files = lit.files?.files ?? [];
  const parts = session.capabilities.turn_trees ? input.lit(lit) : [];
  const said = input.read(group.lead);
  const back = cameBack(session.agents, lead.wake_up ? turns : []);
  const stopped = endedOn(session, members.at(-1) ?? null);
  const line = stopped !== null
    ? { words: stopped.line, made: false }
    : live && !group.wakes.length
    ? { words: session.transcript.intention ?? "Working…", made: false }
    : rowLine({ headline: said.headline, prompt: lead.prompt, wake: lead.wake_up === true, back, parts: parts.map(input.name), files: new Set(files.map((f) => f.path)).size });
  const failed = failedIn(turns).length;
  const open = kept.rows.has(group.lead);
  const stamped = stamp(JSON.stringify([members, turns.map((turn) => [turn.files, turn.ended_at]), line, stopped, failed, live]));
  const item = keyed(document.createElement("li"), `since-turn ${session.id} ${group.lead} ${stamped}`);
  item.className = `since-turn${live ? " live" : ""}${open ? " open" : ""}${input.flash !== null && members.includes(input.flash) ? " flash" : ""}`;
  item.dataset.turn = String(group.lead);
  const button = keyed(pressable(text("button", "", "since-line"), null, () => {
    const focused = document.activeElement === button;
    const slot = document.getElementById("context-slot");
    const earlier = slot?.querySelector(".earlier")?.contains(button);
    change(session.id, input.redraw, (now) => {
      if (!now.rows.delete(group.lead)) now.rows.add(group.lead);
    });
    if (focused && !button.isConnected) {
      const toggle = earlier ? slot?.querySelector<HTMLElement>(".since-earlier") : document.getElementById("session-details");
      toggle?.focus({ preventScroll: true });
    }
  }), `since-line ${session.id} ${group.lead}`);
  button.setAttribute("aria-expanded", String(open));
  const words = text("span", "", `since-h${line.made ? " made" : ""}`);
  words.append(stopped?.failed ? text("span", line.words, "turn-failed") : line.words);
  button.append(text("span", String(group.lead + 1), "since-n"), words);
  if (failed) button.append(failure("span", `${failed} failed`));
  item.append(hint(button, open ? "Hide this turn's detail" : "Show what was asked, said and changed in this turn", "end"));
  if (live) {
    const step = session.last_step;
    // The step is one line that scrolls in place on hover when cut (`cut`).
    if (step) item.append(cut(text("p", "", "since-step"), stepWords(step.tool, step.detail)));
    const running = session.agents.filter((agent) => agent.ended_at === null && agent.turn !== null && members.includes(agent.turn));
    if (running.length) item.append(subagents(input, running));
  }
  if (open) item.append(detail(input, group, turns, line, stopped === null ? null : said.headline));
  input.lights(item, lit);
  return item;
}

// A turn's subagents, each opening its own view: its name and its status.
function subagents(input: PanelInput, agents: Subagent[]): HTMLElement {
  const list = text("ul", "", "since-subs");
  list.setAttribute("aria-label", "Subagents");
  for (const agent of agents) {
    const status = agent.ended_at === null ? `running · ${age(agent.started_at, input.now)}` : agent.failed ? `✗ ${agent.status}` : "✓ done";
    const button = keyed(pressable(text("button", "", "since-sub"), null, () => input.select(agent.id)), `since-sub ${input.session.id} ${agent.id}`);
    button.append(text("span", agent.name, "since-sub-name"), text("span", status, agent.failed ? "panel-k failed" : "panel-k"));
    const item = document.createElement("li");
    item.append(hint(button, `Open ${agent.name}'s own view`, "end"));
    list.append(item);
  }
  return list;
}

// The compact detail, once each: what Daniel asked (unless the line says it), the writer's Headline where the line says an error instead
// (`headline`), the writer's lines, the files, failed checks, what came
// back (unless the line says it), the subagents, then one Ask.
function detail(input: PanelInput, group: Group, turns: Turn[], line: { words: string; made: boolean }, headline: string | null): HTMLElement {
  const { session } = input;
  const lead = turns[0] as Turn;
  const box = text("div", "", "since-detail");
  const asked = lead.prompt.trim();
  if (!lead.wake_up && asked && !(line.made && line.words.startsWith("You: "))) {
    const said = text("p", "", "since-asked");
    said.append(text("span", "You asked ", "panel-k"), asked);
    box.append(said);
  }
  if (headline) box.append(text("p", withoutAgentSays(headline), "since-asked"));
  const lines = input.read(group.lead).body;
  if (lines.length) {
    const list = text("ul", "", "since-said");
    list.append(...lines.map((one) => text("li", withoutAgentSays(one.text))));
    box.append(list);
  }
  box.append(...removedNodes(input.removed?.(group.lead)));
  const paths = [...new Set(turns.flatMap((turn) => (turn.files?.files ?? []).map((file) => file.path)))];
  if (paths.length) box.append(text("p", plural(paths.length, "file"), "panel-k"), filesOf(paths, "since-files"));
  for (const check of failedIn(turns)) box.append(failure("p", `${check.suite}${check.foreign ? ` in ${check.worktree}` : ""} failed`));
  const members = membersOf(group);
  const spawned = session.agents.filter((agent) => agent.turn !== null && members.includes(agent.turn));
  // A wake-up's row already names what came back; a subagent listed below is not named twice.
  const back = lead.wake_up && line.made ? [] : cameBack(session.agents, turns.filter((turn) => turn.wake_up)).filter((name) => !spawned.some((agent) => name === agent.name || name.startsWith(`${agent.name} ×`)));
  if (back.length) {
    const came = text("p", "", "since-back");
    came.append(text("span", "Came back ", "panel-k"), back.join(" · "));
    box.append(came);
  }
  if (spawned.length) box.append(subagents(input, spawned));
  box.append(askAnchor(session.id, { kind: "headline", turn: group.lead }, "this turn"));
  return box;
}
