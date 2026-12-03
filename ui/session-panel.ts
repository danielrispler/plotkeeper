// The session panel (spec #1019, ticket #1023): the rail's Context mode as D3, a session card, then a "since you looked" timeline, drawn
// from the panel's model (`session-panel-model.ts`). The card says what the session is for, its state, the parts it changed and Show on
// map; the timeline is one row per group of turns since the read point, newest first, each opening in place to a compact detail, then
// the earlier turns, grouped the same way. Hover tints a row and lights its parts on the map, and never inserts content. The snapshot's
// base is kept for the panel's life, so a redraw never recomputes it: a new turn is added at the top, and nothing shown loses its ◆ until
// Daniel leaves or marks the session unseen. An agent that reports no turn trees has no part rows, ◆, `why?`, Show on map or ▶ replay.
//
// ▶ replay (#1026) steps the map through the since rows that changed parts, oldest first, with the turn lighting (#560), not the PR brief
// player: each step holds its group's light and pans its parts clear of the panel. Its steps are fixed at the press, its controls sit in
// the "since you looked" header and ← → step only while it is on. Esc stops it through its own layer (`replay`, before `panel`), and so does
// leaving the session or its panel (the left panel turning to other content, or closing). Reaching the last step sends `see_session`; Stop
// leaves the read point where it was.

import { askAnchor, whyAnswer } from "./ask.js";
import { copyText } from "./copy-button.js";
import { age, availability, code, cut, failure as failed, glyphOnly, held as heldNode, hint, invoke, isUnavailable, keepOnly, keyed, messageOf, onEnter, pressable, stamp, text, unseenWords } from "./dom.js";
import { inHerdr, jump, jumpLabel, jumpReason } from "./jump.js";
import { registerLayer } from "./map.js";
import { drawStrip, enterTimeline, stripPicks, timelineOn, timelinePanel } from "./timeline.prototype.js";
import { shortPaths } from "./paths.js";
import { cameBack, groupLit, groupsOf, litOf, partAnchor, partRows, replaySteps, rowLine, snapshotOf, type Group, type Lit, type PartAnchor, type PartRows, type PartsOf, type ReplayStep, type TurnCard } from "./session-panel-model.js";
import { stateLabels, type PartLine, type ReplyPrompt, type SendGuard, type Session, type Subagent, type SummaryLine, type Turn } from "./types.js";
import { plural, withoutAgentSays } from "./words.js";

/** What the story gives the panel to draw `session`, the server's own, its state not the held mode's. */
export type PanelInput = {
  session: Session;
  // Turn `index`'s writer's Headline and Body lines, the Headline null while it has none: never the reply's first line.
  read: (index: number) => { headline: string | null; body: SummaryLine[] };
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
  // Lights `lit`'s parts while no row is hovered, or none with null: ▶ replay's step.
  hold: (lit: Lit | null) => void;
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

/** Daniel selected a session, or none: the next draw takes the snapshot's base from the selection again, with nothing open, and replay stops. */
export function forgetPanel() {
  held = null;
  stopReplay(false);
}

// ---- ▶ replay

// The replay on, for `session`: its steps as they were at the press, the step on the map, whether the last was reached (and `see_session`
// sent), and the draw's `hold` and `redraw`, the latest draw's.
type Replay = { session: string; steps: ReplayStep[]; at: number; ended: boolean; input: Pick<PanelInput, "hold" | "reveal" | "redraw"> };
let replay: Replay | null = null;

function startReplay(input: PanelInput, steps: ReplayStep[]) {
  stopReplay(false);
  replay = { session: input.session.id, steps, at: -1, ended: false, input };
  window.addEventListener("keydown", replayKey);
  stepTo(0);
}

// Step `at`, held between the first and the last: its group's light held and its parts revealed. The last step sends `see_session` once.
function stepTo(at: number) {
  if (!replay) return;
  const next = Math.max(0, Math.min(replay.steps.length - 1, at));
  const step = replay.steps[next];
  if (next === replay.at || !step) return;
  replay.at = next;
  replay.input.hold(step.lit);
  replay.input.reveal(step.lit);
  if (next === replay.steps.length - 1 && !replay.ended) {
    replay.ended = true;
    invoke("see_session", { id: replay.session }).catch(failed("see_session"));
  }
  replay.input.redraw();
}

/** Replay stops: Stop, Esc, or Daniel leaving the session or its panel. Its keys unbind, its light goes and the read point stays. */
export function stopReplay(redraw = true) {
  if (!replay) return;
  const { input } = replay;
  replay = null;
  window.removeEventListener("keydown", replayKey);
  input.hold(null);
  if (redraw) input.redraw();
}

// ← → while replay is on, unless a field or a control of its own takes the arrows (a text field, the sheet's resize handle).
function replayKey(event: KeyboardEvent) {
  const by = event.key === "ArrowLeft" ? -1 : event.key === "ArrowRight" ? 1 : 0;
  if (!replay || by === 0 || event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  const target = event.target as HTMLElement | null;
  if (target?.isContentEditable || target?.matches?.("input, textarea, select") === true) return;
  event.preventDefault();
  stepTo(replay.at + by);
}

registerLayer("replay", { open: () => replay !== null, close: () => stopReplay() });

// The press's button left with the draw (▶ for the controls, ■ for ▶): the focus goes to the control that took its place.
const focusOn = (selector: string) => document.getElementById("session-panel")?.querySelector<HTMLElement>(selector)?.focus();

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
  if (replay && replay.session !== session.id) stopReplay(false);
  if (replay) replay.input = input;
  const node = keyed(document.createElement("section"), `session-panel ${session.id}`);
  node.id = "session-panel";
  node.className = "session-panel";
  node.setAttribute("aria-label", "Where the session stands");
  drawStrip(input);
  if (timelineOn(session.id)) node.append(...timelinePanel(input));
  else node.append(...turnCard(input), card(input, kept, snapshot.recent ? 0 : kept.base), ...timeline(input, kept, snapshot));
  return node;
}

// ---- The turn card

// The newest turn's card (spec #1062, ticket #1068), above the session card at Your turn and Idle: the Headline, "You next" and "Agent did"
// numbered, the Body's open lines as "Not done: …", and the Full reply fold. Read-only. A summary stored before the lists has the Headline and
// the fold only; a turn with no summary has its reply's first line (the story gives it as the Headline) and the fold. Keyed by what it
// shows, so a summary arriving, or the turn changing, draws it anew and anything else keeps the node.
function turnCard(input: PanelInput): HTMLElement[] {
  const { session, turn } = input;
  if (!turn || (session.state !== "your_turn" && session.state !== "idle")) return [];
  const { card: said, fold } = turn;
  const node = keyed(document.createElement("section"), `turn-card ${session.id} ${session.turns.length} ${stamp(JSON.stringify(said))}`);
  node.className = "turn-card";
  node.setAttribute("aria-label", "This turn");
  if (said.headline) node.append(text("p", said.headline, "turn-card-line"));
  const list = (label: string, className: string, items: string[]) => {
    node.append(text("h3", label, "turn-card-label"));
    const ordered = text("ol", "", className);
    ordered.append(...items.map((item) => text("li", item)));
    node.append(ordered);
  };
  if (said.next !== null) {
    if (said.next.length) list("You next", "turn-card-next", said.next);
    else node.append(text("h3", "You next", "turn-card-label"), text("p", "Nothing waiting on you", "turn-card-nothing"));
  }
  if (said.did?.length) list("Agent did", "turn-card-did", said.did);
  if (said.notDone.length) node.append(...said.notDone.map((line) => text("p", `Not done: ${line}`, "turn-card-open")));
  node.append(...replyNodes(input, said.prompts ?? []));
  if (fold) node.append(fold);
  return [node];
}

// ---- The turn card's reply (ticket #1069)

// What the reply holds for a session, for the page's life: its box, kept as it is by every draw (`held`), so a draft, its caret and the
// focus stay while the card is drawn anew (a summary arriving); Send's guard, asked once per ended turn (`turns`); whether a send is under
// way; the line under the box, once an act said something (a failed send, a copy); and the latest draw's input, which the box's and the
// buttons' handlers read at the press, as a kept node keeps the handler of the draw that made it.
type Reply = { field: HTMLTextAreaElement; turns: number; guard: SendGuard | null; sending: boolean; said: string | null; input: PanelInput };
const replies = new Map<string, Reply>();

/** Drops the reply boxes of sessions no longer listed. */
export function forgetReplies(listed: ReadonlySet<string>) {
  keepOnly(replies, (id) => listed.has(id));
}

const sendable = (reply: Reply) => inHerdr(reply.input.session) && reply.guard?.passes === true;
// Why Send can't type, in one line: the guard's reason in Herdr.app, else that the session runs elsewhere.
const offReason = (reply: Reply) => (inHerdr(reply.input.session) ? (reply.guard?.reason ?? "Checking the terminal…") : "This session doesn't run in Herdr.app");
const copyLabel = (session: Session) => (jumpLabel(session.terminal) === null ? "Copy reply" : "Copy & Jump");

function replyOf(input: PanelInput): Reply {
  const { session } = input;
  const reply = replies.get(session.id) ?? { field: replyField(session.id), turns: session.turns.length, guard: null, sending: false, said: null, input };
  if (reply.turns !== session.turns.length) Object.assign(reply, { turns: session.turns.length, guard: null, said: null });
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

// The "Reply" label, the pills (the agent's first, then the suggested one), the box and its foot.
function replyNodes(input: PanelInput, prompts: ReplyPrompt[]): HTMLElement[] {
  const reply = replyOf(input);
  askGuard(reply);
  reply.field.readOnly = reply.sending;
  const nodes: HTMLElement[] = [text("h3", "Reply", "turn-card-label")];
  const ordered = [...prompts.filter((one) => one.from === "agent"), ...prompts.filter((one) => one.from === "suggested")];
  if (ordered.length) {
    const row = text("div", "", "turn-pills");
    row.append(...ordered.map((prompt) => pill(input.session.id, prompt)));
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
function askGuard(reply: Reply) {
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
function replyFoot(reply: Reply): HTMLElement {
  const { session } = reply.input;
  const id = session.id;
  const can = sendable(reply);
  const foot = text("div", "", "turn-reply-foot");
  const words = reply.said ?? (reply.sending ? "Sending…" : can ? "Enter sends · Shift+Enter new line" : !inHerdr(session) && jumpLabel(session.terminal) === null ? `No jump: ${jumpReason()}` : `Send is off: ${offReason(reply)}`);
  const status = text("span", words, "turn-reply-status");
  status.setAttribute("role", "status");
  const buttons = text("span", "", "turn-reply-buttons");
  const button = (words: string, primary: boolean, hover: string, why: string | null, click: () => void) => {
    const node = keyed(pressable(text("button", words, primary ? "btn small primary" : "btn small"), null), `turn-reply-${words} ${id}`);
    availability(node, hover, reply.sending ? "Sending the reply…" : why);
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

// "Running · 4m · 2 subagents", "Your turn · 3m ago" or "Needs you · 2 questions ↑", from the session's own state.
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
  const head = text("div", "", "since-head");
  head.append(text("h3", snapshot.recent ? "Recent" : `Since you looked · ${groups.length}`, "since-lead"), ...replayControls(input, snapshot));
  const nodes: HTMLElement[] = [head];
  if (groups.length) nodes.push(rowsOf(input, kept, groups, "since-turns"));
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
    if (kept.earlier) nodes.push(rowsOf(input, kept, earlier, "since-turns earlier"));
  }
  return nodes;
}

// ▶ while there are 2 steps or more, read at the draw and keyed by them, so a press starts with the steps on screen; while replay is on,
// `‹ 2/4 › ■`. ‹ and › are unavailable at the ends, and still focusable.
function replayControls(input: PanelInput, snapshot: ReturnType<typeof snapshotOf>): HTMLElement[] {
  const { session } = input;
  if (replay?.session === session.id) {
    const { at, steps } = replay;
    const group = text("div", "", "since-replayer");
    group.setAttribute("role", "group");
    group.setAttribute("aria-label", "Replay");
    const control = (name: string, glyph: string, words: string, act: () => void, off = false) => {
      const button = keyed(pressable(text("button", "", `${name} quiet small`), null, () => {
        if (!isUnavailable(button)) act();
      }), `${name} ${session.id}`);
      button.append(glyphOnly(glyph));
      button.setAttribute("aria-label", words);
      if (off) button.setAttribute("aria-disabled", "true");
      return hint(button, words, "end");
    };
    // "2/4" for the eye; a status says "Step 2 of 4" as a step changes it.
    const where = text("span", "", "replay-at");
    where.setAttribute("role", "status");
    where.append(glyphOnly(`${at + 1}/${steps.length}`, "replay-n"), unseenWords(`Step ${at + 1} of ${steps.length}`));
    group.append(
      control("replay-back", "‹", "Previous step (←)", () => stepTo((replay?.at ?? 0) - 1), at === 0),
      where,
      control("replay-next", "›", "Next step (→)", () => stepTo((replay?.at ?? 0) + 1), at === steps.length - 1),
      control("replay-stop", "■", "Stop replaying (Esc)", () => {
        stopReplay();
        focusOn(".since-replay");
      }),
    );
    return [group];
  }
  // PROTOTYPE (#990): ▶ timeline in place of ▶ replay.
  void snapshot;
  void replaySteps;
  void startReplay;
  if (!session.turns.length || timelineOn(session.id)) return [];
  const start = keyed(pressable(text("button", "", "since-replay quiet small"), null, () => enterTimeline(input)), `since-replay ${session.id}`);
  start.append(glyphOnly("▶ "), "timeline");
  return [hint(start, "Step through this session on the map; ← → step, Esc leaves", "end")];
}

function rowsOf(input: PanelInput, kept: Held, groups: Group[], className: string): HTMLElement {
  const list = text("ol", "", className);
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

// One group's row: its number, its line and a failed check, `✗ N failed`. The live turn shows its step and its running subagents under it.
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
  const line = live && !group.wakes.length
    ? { words: session.transcript.intention ?? "Working…", made: false }
    : rowLine({ headline: said.headline, prompt: lead.prompt, wake: lead.wake_up === true, back, parts: parts.map(input.name), files: new Set(files.map((f) => f.path)).size });
  const failed = failedIn(turns).length;
  const open = kept.rows.has(group.lead);
  const replaying = replay?.session === session.id && replay.steps[replay.at]?.lead === group.lead;
  const stamped = stamp(JSON.stringify([members, turns.map((turn) => [turn.files, turn.ended_at]), line, failed, live]));
  const item = keyed(document.createElement("li"), `since-turn ${session.id} ${group.lead} ${stamped}`);
  item.className = `since-turn${live ? " live" : ""}${open ? " open" : ""}${replaying || stripPicks(session.id, members) ? " replayed" : ""}${input.flash !== null && members.includes(input.flash) ? " flash" : ""}`;
  item.dataset.turn = String(group.lead);
  const button = keyed(pressable(text("button", "", "since-line"), null, () =>
    change(session.id, input.redraw, (now) => {
      if (!now.rows.delete(group.lead)) now.rows.add(group.lead);
    }),
  ), `since-line ${session.id} ${group.lead}`);
  button.setAttribute("aria-expanded", String(open));
  if (replaying) button.setAttribute("aria-current", "step");
  button.append(text("span", String(group.lead + 1), "since-n"), text("span", line.words, `since-h${line.made ? " made" : ""}`));
  if (failed) button.append(failure("span", `${failed} failed`));
  item.append(hint(button, open ? "Hide this turn's detail" : "Show what was asked, said and changed in this turn", "end"));
  if (live) {
    const step = session.last_step;
    // The step is one line that scrolls in place on hover when cut (`cut`).
    if (step) item.append(cut(text("p", "", "since-step"), stepWords(step.tool, step.detail)));
    const running = session.agents.filter((agent) => agent.ended_at === null && agent.turn !== null && members.includes(agent.turn));
    if (running.length) item.append(subagents(input, running));
  }
  if (open) item.append(detail(input, group, turns, line));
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

// The compact detail, once each: what Daniel asked (unless the line says it), the writer's lines, the files, failed checks, what came
// back (unless the line says it), the subagents, then one Ask.
function detail(input: PanelInput, group: Group, turns: Turn[], line: { words: string; made: boolean }): HTMLElement {
  const { session } = input;
  const lead = turns[0] as Turn;
  const box = text("div", "", "since-detail");
  const asked = lead.prompt.trim();
  if (!lead.wake_up && asked && !(line.made && line.words.startsWith("You: "))) {
    const said = text("p", "", "since-asked");
    said.append(text("span", "You asked ", "panel-k"), asked);
    box.append(said);
  }
  const lines = input.read(group.lead).body;
  if (lines.length) {
    const list = text("ul", "", "since-said");
    list.append(...lines.map((one) => text("li", withoutAgentSays(one.text))));
    box.append(list);
  }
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
