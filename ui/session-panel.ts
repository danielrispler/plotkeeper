// The session panel (spec #1019, ticket #1023): the rail's Context mode as D3, a session card, then a "since you looked" timeline, drawn
// from the panel's model (`session-panel-model.ts`). The card says what the session is for, its state, the parts it changed and Show on
// map; the timeline is one row per group of turns since the read point, newest first, each opening in place to a compact detail, then
// the earlier turns, grouped the same way. Hover tints a row and lights its parts on the map, and never inserts content. The snapshot's
// base is kept for the panel's life, so a redraw never recomputes it: a new turn is added at the top, and nothing shown loses its ◆ until
// Daniel leaves. An agent that reports no turn trees has no part rows, ◆, `why?` or Show on map.

import { askAnchor, whyAnswer } from "./ask.js";
import { age, code, cut, failure as failed, hint, invoke, keyed, pressable, stamp, text } from "./dom.js";
import { shortPaths } from "./paths.js";
import { cameBack, groupsOf, partAnchor, partRows, rowLine, snapshotOf, type Group, type PartAnchor, type PartRows, type PartsOf } from "./session-panel-model.js";
import { stateLabels, type PartLine, type Session, type Subagent, type SummaryLine, type Turn, type TurnFile } from "./types.js";

type Lit = Pick<Turn, "files" | "started_at" | "ended_at">;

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
  // Opens subagent `agent`'s own view.
  select: (agent: string) => void;
  // The card's last rows, such as "PR brief ready".
  foot: HTMLElement[];
  // The turn whose row flashes once, as "This session here"'s press asks (#561).
  flash: number | null;
  redraw: () => void;
  now: number;
};

// What the panel holds for the session it shows, for its life: the snapshot's base and what Daniel opened, `why` the anchor of the part
// whose `[why?]` is open, as it was at the press. Another session drawn, or `forgetPanel` at a selection, starts afresh.
type Held = { session: string; base: number; purpose: boolean; why: PartAnchor | null; earlier: boolean; rows: Set<number> };
let held: Held | null = null;

/** Daniel selected a session, or none: the next draw takes the snapshot's base from the selection again, with nothing open. */
export function forgetPanel() {
  held = null;
}

function heldFor(session: Pick<Session, "id" | "seen" | "seen_at_selection">): Held {
  if (held?.session !== session.id) held = { session: session.id, base: session.seen_at_selection ?? session.seen, purpose: false, why: null, earlier: false, rows: new Set() };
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

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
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
  const node = keyed(document.createElement("section"), `session-panel ${session.id}`);
  node.id = "session-panel";
  node.className = "session-panel";
  node.setAttribute("aria-label", "Where the session stands");
  node.append(card(input, kept, snapshot.recent ? 0 : kept.base), ...timeline(input, kept, snapshot));
  return node;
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

// A part's files across the session's turns, as one lit turn, so its hover lights the part, dated by the last turn that changed it.
function partLit(turns: Turn[], paths: string[]): Lit {
  const files = new Map<string, TurnFile>();
  let last: Turn | undefined;
  for (const turn of turns)
    for (const file of turn.files?.files ?? [])
      if (paths.includes(file.path)) {
        files.set(file.path, file);
        last = turn;
      }
  return { files: { files: [...files.values()], merged: 0 }, started_at: last?.started_at ?? 0, ended_at: last?.ended_at ?? null };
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
    const key = `${session.id} ${row.part} ${stamp(JSON.stringify(row.files))}`;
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
    input.lights(item, partLit(session.turns, row.files));
    list.append(item);
  }
  const nodes: HTMLElement[] = [list];
  const foot = text("div", "", "card-parts-foot");
  if (more) foot.append(text("p", `+ ${plural(more, "more part")}`, "card-more"));
  const all = session.turns.filter((turn) => input.lit(turn).length > 0);
  const lit: Lit = { files: { files: all.flatMap((turn) => turn.files?.files ?? []), merged: 0 }, started_at: all.at(-1)?.started_at ?? 0, ended_at: all.at(-1)?.ended_at ?? null };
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
  head.append(text("h3", snapshot.recent ? "Recent" : `Since you looked · ${groups.length}`, "since-lead"));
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
  const files = turns.flatMap((turn) => turn.files?.files ?? []);
  const lit: Lit = { files: { files, merged: 0 }, started_at: lead.started_at, ended_at: last.ended_at };
  const parts = session.capabilities.turn_trees ? input.lit(lit) : [];
  const said = input.read(group.lead);
  const back = cameBack(session.agents, lead.wake_up ? turns : []);
  const line = live && !group.wakes.length
    ? { words: session.transcript.intention ?? "Working…", made: false }
    : rowLine({ headline: said.headline, prompt: lead.prompt, wake: lead.wake_up === true, back, parts: parts.map(input.name), files: new Set(files.map((f) => f.path)).size });
  const failed = failedIn(turns).length;
  const open = kept.rows.has(group.lead);
  const stamped = stamp(JSON.stringify([members, turns.map((turn) => [turn.files, turn.ended_at]), line, failed, live]));
  const item = keyed(document.createElement("li"), `since-turn ${session.id} ${group.lead} ${stamped}`);
  item.className = `since-turn${live ? " live" : ""}${open ? " open" : ""}${input.flash !== null && members.includes(input.flash) ? " flash" : ""}`;
  item.dataset.turn = String(group.lead);
  const button = keyed(pressable(text("button", "", "since-line"), null, () =>
    change(session.id, input.redraw, (now) => {
      if (!now.rows.delete(group.lead)) now.rows.add(group.lead);
    }),
  ), `since-line ${session.id} ${group.lead}`);
  button.setAttribute("aria-expanded", String(open));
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
    button.append(text("span", agent.name, "since-sub-name"), text("span", status, "panel-k"));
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
    list.append(...lines.map((one) => text("li", one.text.replace(/^agent says\b:?\s*/i, ""))));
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
