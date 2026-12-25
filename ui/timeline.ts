// Timeline mode (spec #1085, ticket #1087): the Map view's mode that shows one session at a moment of its past, entered from the session
// panel's ▶ and left with Esc or Exit. While it is on, the panel shows only the current turn's card, the turn before as a "↑ N · title" row
// above it and the turn after as "↓ N · title" below; a banner over the map says where Daniel is; a strip along the map's foot lays the
// session out on a clock; and the map shows only this session's moment (`setTimelineView`), the turn's parts marked ✓ or ✗ (`markMoment`).
// ← →, a neighbour row, a turn on the strip and a firm wheel push past the panel's edge move turns. Reaching the last turn sends
// `see_session` once; earlier turns never move the read point. The rules that need no DOM are `timeline-model.ts`'s.
//
//
// Steps inside a turn (#1088): the card's foot, "What it did", lists the turn's calls as steps by map part (`stepsOf`), each folded to one
// line. ← → walk one sequence, a turn, its steps, the next turn; a press on a step goes to it, and a press on the current step lists its
// calls or folds them. At a step the map marks its part solid, the turn's earlier edits dashed and reads faint, and the subagents running
// then by name (`stepMarks`), and pans to its part; a failed step shows its output's last 2 lines, its kept lines one press away.

import { failure, glyphOnly, hint, invoke, keyed, patch, pressable, text, unseenWords, element } from "./dom.js";
import { currentMap, registerLayer, revealParts, setTimelineView } from "./map.js";
import { markMoment } from "./map-agents.js";
import { recheckSeen } from "./seen.js";
import { cameBack } from "./session-panel-model.js";
import type { PanelInput } from "./session-panel.js";
import { AGAIN_MS, callsOf, cleanReply, commandLabel, entryTurn, ledgerAsk, pushed, relPath, stepMarks, stepsCount, stepsOf, stripOf, turnMarks, turnTitle, type LedgerRead, type Mark, type Push, type TurnStep } from "./timeline-model.js";
import type { CheckOutput, Session, SessionCall } from "./types.js";
import { plural, withoutAgentSays } from "./words.js";

// Where the mode is: its session, turn and step (null at the turn itself) with the step's key (`TurnStep.key`), which holds it when the
// steps change under it, and whether reaching the last turn has sent `see_session`.
type Moment = { session: string; turn: number; step: number | null; key: string | null; saw: boolean };
let on: Moment | null = null;
// The latest draw's input: the handlers read it at the press, as a node `patch` keeps keeps the handler of the draw that made it.
let input: PanelInput | null = null;

/** Whether Timeline mode is on: for `session`, or for any session without one. */
export const timelineOn = (session?: string): boolean => on !== null && (session === undefined || on.session === session);

// History's ▶ (#1089) and a ruled-out note's Open turn (spec #1134): the session whose next panel draw enters the mode, as the selection
// it asks for makes that draw, and the turn (its id) Open turn asked for.
let wanted: { session: string; turn: string | null } | null = null;
/** Asks for Timeline mode on the next draw of `session`'s panel, at its turn whose id is `turn` when given. */
export function wantTimeline(session: string, turn: string | null = null) {
  wanted = { session, turn };
}
/** Drops `session`'s ask, once its selection is done; a later ▶'s ask for another session stays. */
export function unwantTimeline(session: string) {
  if (wanted?.session === session) wanted = null;
}

/** Called by the panel's draw: enters the mode, with no redraw (the draw in hand shows it), when ▶ or Open turn asked for this session. */
export function enterWanted(given: PanelInput) {
  if (wanted?.session !== given.session.id) return;
  const { turn } = wanted;
  wanted = null;
  enterTimeline(given, false, turn);
}

/**
 * ▶: the mode opens on `given.session` at its first unseen turn, else its latest; Open turn at turn `at` (its id) when the session has it.
 * A session with no turn has nothing to show.
 */
export function enterTimeline(given: PanelInput, redraw = true, at: string | null = null) {
  const turn = entryTurn(given.session.turns, given.session.seen, at);
  if (turn === null) return;
  if (!on) {
    window.addEventListener("keydown", onKey);
    window.addEventListener("wheel", onWheel, { passive: true });
  }
  on = { session: given.session.id, turn, step: null, key: null, saw: false };
  input = given;
  focusCard = true;
  document.body.classList.add("timeline-on");
  setTimelineView(true);
  arrive(redraw);
}

/**
 * Esc, Exit, or Daniel leaving the session or its panel: the map draws all it had (open zones never closed), the strip and the banner go,
 * and the read point stays where reaching the end put it. `redraw` false when the leave comes from inside the panel's own draw.
 */
export function leaveTimeline(redraw = true) {
  if (!on) return;
  on = null;
  wheel = undefined;
  // A later ▶, even at the same turn, opens the panel at its top and pans the map again.
  panned = "";
  topOf = "";
  shownStep = "";
  window.removeEventListener("keydown", onKey);
  window.removeEventListener("wheel", onWheel);
  markMoment(null);
  document.body.classList.remove("timeline-on");
  for (const id of ["map-timeline", "map-timeline-banner"]) {
    const node = document.getElementById(id);
    if (!node) continue;
    node.hidden = true;
    node.replaceChildren();
  }
  setTimelineView(false);
  // The panel's own read point watch looks again: it waits while the mode is on.
  recheckSeen();
  if (!redraw) return;
  // The focus inside the mode's controls, or nowhere, goes to ▶.
  const active = document.activeElement;
  const lost = !active || active === document.body || !active.isConnected || (active.closest?.("#map-panel, #map-timeline, #map-timeline-banner") ?? null) !== null;
  input?.redraw();
  if (lost) document.querySelector<HTMLElement>("#session-panel .since-timeline")?.focus();
}

registerLayer("timeline", { open: () => on !== null, close: () => leaveTimeline() });

// The mode goes to turn `turn`, held between the first and the last, at its step `step` (null: the turn itself).
function go(turn: number, step: number | null = null) {
  if (!on || !input) return;
  const next = Math.max(0, Math.min(input.session.turns.length - 1, turn));
  if (next === on.turn && step === on.step) return;
  on.turn = next;
  on.step = step;
  on.key = step === null ? null : (stepsAt(input, next)[step]?.key ?? null);
  arrive();
}
// A neighbour row, the strip and the wheel go to a turn itself.
const move = (turn: number) => go(turn);

// ← →: one step along the sequence a turn, its steps, the next turn; ← from a turn goes to the last step of the turn before.
function walk(by: -1 | 1) {
  if (!on || !input) return;
  const { turn, step } = on;
  const count = stepsAt(input, turn).length;
  if (by > 0) {
    if (step === null ? count > 0 : step < count - 1) return go(turn, step === null ? 0 : step + 1);
    return go(turn + 1);
  }
  if (step !== null) return go(turn, step === 0 ? null : step - 1);
  if (turn === 0) return;
  const before = stepsAt(input, turn - 1).length;
  go(turn - 1, before ? before - 1 : null);
}

// The mode reached its turn: the last turn sends `see_session` once, and the panel draws it.
function arrive(redraw = true) {
  if (!on || !input) return;
  if (on.turn === input.session.turns.length - 1 && !on.saw) {
    on.saw = true;
    invoke("see_session", { id: on.session }).catch(failure("see_session"));
  }
  if (redraw) input.redraw();
}

// ← → while the mode is on, unless a field or a control of its own takes the arrows (a text field, the sheet's resize handle).
function onKey(event: KeyboardEvent) {
  const by = event.key === "ArrowLeft" ? -1 : event.key === "ArrowRight" ? 1 : 0;
  if (!on || by === 0 || event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  const target = event.target as HTMLElement | null;
  if (target?.isContentEditable || target?.matches?.("input, textarea, select") === true) return;
  event.preventDefault();
  walk(by);
}

// What scrolls the panel: the session's story (the rail's `#story`), which fills the panel's body.
const scrollerOf = (node: Element) => node.closest<HTMLElement>("#story");

// A firm wheel push past the top of the panel goes to the turn before, past its foot to the turn after (`pushed`).
let wheel: Push | undefined;
const LINE = 16;
function onWheel(event: WheelEvent) {
  const target = event.target as Element | null;
  if (!on || !target?.closest?.("#session-panel")) return;
  const scroller = scrollerOf(target);
  const top = !scroller || scroller.scrollTop <= 0;
  const end = !scroller || scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 1;
  const dy = event.deltaMode === 1 ? event.deltaY * LINE : event.deltaY;
  const got = pushed(wheel, { dy, top, end, t: event.timeStamp });
  wheel = got.state;
  if (got.by) move(on.turn + got.by);
}

// ---- What the mode reads: the session's ledger calls and where the map places their files

// Each session's calls (`session_calls`) as last read, asked again by `ledgerAsk`'s rule.
const ledgers = new Map<string, LedgerRead & { calls: SessionCall[] }>();
const asking = new Set<string>();
function ledgerOf(session: Session): SessionCall[] {
  const got = ledgers.get(session.id);
  const key = ledgerAsk(session, got, Date.now());
  if (key !== null && !asking.has(session.id)) {
    asking.add(session.id);
    invoke("session_calls", { id: session.id })
      .then(
        (calls) => ledgers.set(session.id, { key, calls, at: Date.now(), failed: false }),
        (e: unknown) => {
          failure("session_calls")(e);
          ledgers.set(session.id, { key, calls: got?.calls ?? [], at: Date.now(), failed: true });
        },
      )
      .then(() => {
        asking.delete(session.id);
        if (on?.session === session.id) input?.redraw();
      });
  }
  return got?.calls ?? [];
}

// Where the map places the mode's session's paths: every turn's changed files and every call's file, whatever their age, since the map's own
// placement asks only about the last 7 days' changed files. Asked when the paths change; until the new answer lands, the last one of the
// project stands, since its answers are per path, so a new path never sends the paths placed before off the map (and the current step with
// them).
let placed: { key: string; project: string; found: Record<string, string[]> } = { key: "", project: "", found: {} };
let placing = "";
function placementOf(session: Session, calls: SessionCall[]): Record<string, string[]> {
  const project = currentMap()?.project;
  if (!project) return {};
  const paths = new Set<string>();
  for (const turn of session.turns) for (const file of turn.files?.files ?? []) paths.add(file.path);
  for (const call of calls) {
    const path = relPath(call.file, session);
    if (path) paths.add(path);
  }
  const key = JSON.stringify([project, [...paths].sort()]);
  if (placed.key !== key && placing !== key && paths.size) {
    placing = key;
    invoke("map_place", { project, groups: Object.fromEntries([...paths].map((path) => [path, [path]])) })
      .then((found) => {
        if (placing !== key) return;
        placed = { key, project, found };
        input?.redraw();
      })
      .catch((e: unknown) => {
        failure("map_place")(e);
        // Not an answer: the next draw asks again.
        if (placing === key) placing = "";
      });
  }
  return placed.project === project ? placed.found : {};
}

// Turn `index`'s steps by map part, from the session's ledger and its placement as read so far.
function stepsAt(given: PanelInput, index: number): TurnStep[] {
  const calls = ledgerOf(given.session);
  return stepsOf(callsOf(calls, index), given.session, placementOf(given.session, calls), given.name);
}

// A failed call's kept output (`check_output`), asked once it shows: undefined while it comes, null when it is no longer kept, and
// "unread" when the ask failed, which is no answer: a draw `AGAIN_MS` after asks again.
const outputs = new Map<string, CheckOutput | null | undefined>();
const unread = new Map<string, number>();
function outputOf(session: string, call: SessionCall): CheckOutput | null | undefined | "unread" {
  const key = `${session} ${call.agent ?? ""} ${call.call}`;
  const failedAt = unread.get(key);
  if (!outputs.has(key) && (failedAt === undefined || Date.now() - failedAt >= AGAIN_MS)) {
    outputs.set(key, undefined);
    invoke("check_output", { session, agent: call.agent, call: call.call })
      .then(
        (got) => {
          unread.delete(key);
          outputs.set(key, got);
        },
        (e: unknown) => {
          failure("check_output")(e);
          outputs.delete(key);
          unread.set(key, Date.now());
        },
      )
      .then(() => {
        if (on?.session === session) input?.redraw();
      });
  }
  return outputs.has(key) ? outputs.get(key) : "unread";
}

// The agent's reply to turn `index`: the newest turn's from the transcript, an older one asked once (`turn_reply`). A turn still running has
// no reply yet, so its answer is kept only until the turn ends.
const replies = new Map<string, string | null>();
function replyOf(session: Session, index: number): string | null {
  if (index === session.turns.length - 1) {
    const newest = session.transcript.responses.filter((one) => one.trim()).join("\n\n");
    if (newest) return newest;
  }
  const key = `${session.id} ${index} ${session.turns[index]?.ended_at ?? "live"}`;
  if (!replies.has(key)) {
    replies.set(key, null);
    invoke("turn_reply", { id: session.id, index })
      .then((said) => {
        replies.set(key, said);
        if (on?.session === session.id) input?.redraw();
      })
      .catch(failure("turn_reply"));
  }
  return replies.get(key) ?? null;
}

// ---- The panel

// What the reply shows: those opened with Read all, and those whose cut text runs past 4 lines, measured once drawn.
const readAll = new Set<string>();
const long = new Map<string, boolean>();
// The turn whose top the panel last scrolled to, so a new turn opens at its top and a redraw of the same turn keeps the scroll.
let topOf = "";
// ▶ entered the mode: the next draw puts the focus on the card.
let focusCard = false;
// The moment the map last panned for.
let panned = "";
// The steps opened to their calls, and the failed calls whose kept output is unfolded, by session, turn and step or call: kept across draws.
const openSteps = new Set<string>();
const openOutputs = new Set<string>();
// The step the panel last brought into view.
let shownStep = "";

const clock = (ms: number, now: number) => {
  const at = new Date(ms);
  const time = at.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  return at.toDateString() === new Date(now).toDateString() ? time : `${at.toLocaleDateString([], { month: "short", day: "numeric" })}, ${time}`;
};

const titleOf = (given: PanelInput, index: number): string => {
  const turn = given.session.turns[index];
  if (!turn) return "";
  return turnTitle({ headline: given.read(index).headline, prompt: turn.prompt, wake: turn.wake_up === true, back: turn.wake_up ? cameBack(given.session.agents, [turn]) : [] });
};

/** The panel's children while the mode is on for `given.session`: the turn before, the current turn's card, the turn after. */
export function timelineNodes(given: PanelInput): HTMLElement[] {
  input = given;
  const { session } = given;
  if (!on || on.session !== session.id) return [];
  on.turn = Math.min(on.turn, session.turns.length - 1);
  const index = on.turn;
  const turn = session.turns[index];
  if (!turn) return [];
  const calls = ledgerOf(session);
  const found = placementOf(session, calls);
  const mine = callsOf(calls, index);
  const steps = stepsOf(mine, session, found, given.name);
  // The step is held by its key, since a ledger read again or a placement that lands can move it; a step the steps no longer hold is the
  // turn itself.
  if (on.step !== null) {
    const at = steps.findIndex((one) => one.key === on?.key);
    on.step = at < 0 ? null : at;
  }
  const step = on.step;
  const marks = step === null ? turnMarks(session, turn, mine, found) : stepMarks({ where: session, steps, at: step, calls, agents: session.agents, placed: found, now: given.now });
  markMoment(marks);
  // The map pans to the turn's parts, or to the step's part; a step on no part leaves it where it is.
  const where = `${session.id} ${index}`;
  const moment = `${where} ${step ?? ""}`;
  const toward = step === null ? marks.map((mark) => mark.part) : [steps[step]?.part ?? null].filter((part): part is string => part !== null);
  if (toward.length && panned !== moment) {
    panned = moment;
    revealParts(toward);
  }
  const failed = new Set(calls.filter((call) => call.failed && call.turn !== null).map((call) => call.turn as number));
  drawBanner(index, session.turns.length, step, steps.length);
  drawStrip(given, failed, step === null ? null : (steps[step]?.calls[0]?.at ?? null));
  const nodes = [near(given, index - 1, "prev"), card(given, index, mine, marks, steps), near(given, index + 1, "next")];
  // The draw is synchronous, so the card is in place once it ends: the focus goes there then, not in the frame `settle` waits for, which a
  // page that draws no frame (a hidden or a headless one) holds back.
  if (focusCard) queueMicrotask(focusOnCard);
  requestAnimationFrame(() => settle(where, moment));
  return nodes;
}

// ▶'s press puts the focus on the card.
function focusOnCard() {
  const node = on && focusCard ? document.querySelector<HTMLElement>("#session-panel .tl-card") : null;
  if (!node) return;
  focusCard = false;
  node.focus({ preventScroll: true });
}

// After the draw: a new turn opens at the top of the panel, a new step scrolls only as far as it needs to show it, and the reply is
// measured.
function settle(where: string, moment: string) {
  const panel = document.getElementById("session-panel");
  if (!panel || !on) return;
  if (topOf !== where) {
    topOf = where;
    const scroller = scrollerOf(panel);
    if (scroller) scroller.scrollTop = 0;
  } else if (shownStep !== moment) panel.querySelector('.tl-step[aria-current="step"]')?.scrollIntoView({ block: "nearest" });
  shownStep = moment;
  const said = panel.querySelector<HTMLElement>(".tl-said-text");
  if (!said || readAll.has(where)) return;
  const over = said.scrollHeight > said.clientHeight + 1;
  if (long.get(where) === over) return;
  long.set(where, over);
  input?.redraw();
}

// The turn before (↑) or after (↓) as one row; at either end a row that says so and does nothing, so a focus on it stays.
function near(given: PanelInput, index: number, side: "prev" | "next"): HTMLElement {
  const { session } = given;
  const button = keyed(pressable(text("button", "", `tl-near ${side}`), null, () => {
    if (button.getAttribute("aria-disabled") === "true" || !button.dataset.turn) return;
    move(Number(button.dataset.turn));
  }), `tl-near ${side} ${session.id}`);
  const turn = session.turns[index];
  if (!turn) {
    button.setAttribute("aria-disabled", "true");
    button.append(text("span", side === "prev" ? "First turn" : session.state === "running" ? "Latest turn, still running" : "Latest turn", "tl-near-end"));
    return hint(button, side === "prev" ? "No turn came before this one" : "No turn came after this one yet", "end");
  }
  const title = titleOf(given, index);
  button.dataset.turn = String(index);
  button.setAttribute("aria-label", `${side === "prev" ? "Earlier" : "Later"}: turn ${index + 1}, ${title}`);
  button.append(glyphOnly(side === "prev" ? "↑" : "↓", "tl-arrow"), text("span", String(index + 1), "tl-n"), text("span", title, "tl-near-line"));
  return hint(button, `${side === "prev" ? "Go to the turn before (←)" : "Go to the turn after (→)"}\nTurn ${index + 1}: ${title}`, "end");
}

// The turn's card: "Turn X of N · time" and a failure count, the title, the writer's lines, "You" when the prompt says more than the
// title, and "Agent", the reply cut to 4 lines with Read all.
function card(given: PanelInput, index: number, calls: SessionCall[], marks: Mark[], steps: TurnStep[]): HTMLElement {
  const { session } = given;
  const turn = session.turns[index];
  const node = keyed(document.createElement("article"), `tl-card ${session.id}`);
  node.className = "tl-card";
  node.tabIndex = -1;
  node.setAttribute("aria-labelledby", "tl-card-title");
  if (!turn) return node;
  const title = titleOf(given, index);
  const head = text("header", "", "tl-card-head");
  const where = text("p", `Turn ${index + 1} of ${session.turns.length} · ${clock(turn.started_at, given.now)}`, "tl-where");
  const fails = calls.filter((call) => call.failed).length;
  if (fails) {
    const mark = text("span", "", "tl-fail");
    mark.append(" · ", glyphOnly("✗ "), `${fails} failed`);
    where.append(mark);
  }
  const heading = text("h3", title, "tl-title");
  heading.id = "tl-card-title";
  head.append(where, heading);
  node.append(head);
  const body = given.read(index).body;
  if (body.length) {
    const list = text("ul", "", "tl-body");
    list.append(...body.map((line) => text("li", withoutAgentSays(line.text))));
    node.append(list);
  }
  const asked = turn.prompt.trim();
  const said = cleanReply(replyOf(session, index) ?? "");
  const talk = [...(!turn.wake_up && asked && asked !== title ? [text("dt", "You"), text("dd", asked, "tl-you")] : []), ...(said ? [text("dt", "Agent"), reply(session.id, index, said)] : [])];
  if (talk.length) {
    const list = text("dl", "", "tl-talk");
    list.append(...talk);
    node.append(list);
  }
  if (steps.length) node.append(didSection(given, index, calls, steps));
  if (marks.length) node.append(unseenWords(`Marked on the map: ${plural(marks.length, "part")}`));
  return node;
}

// "What it did": the turn's steps, each folded to its title and one line, the current one marked; a press on another step goes to it, a
// press on the current one lists its calls or folds them. The current failed step shows its output's last lines.
function didSection(given: PanelInput, index: number, calls: SessionCall[], steps: TurnStep[]): HTMLElement {
  const { session } = given;
  const box = keyed(text("section", "", "tl-did"), `tl-did ${session.id}`);
  box.setAttribute("aria-labelledby", "tl-did-head");
  const head = text("h4", "What it did ", "tl-did-head");
  head.id = "tl-did-head";
  head.append(text("span", stepsCount(steps.length, calls.length), "tl-did-count"));
  const list = text("ol", "", "tl-steps");
  list.append(...steps.map((step, k) => stepItem(given, index, step, k)));
  box.append(head, list);
  return box;
}

function stepItem(given: PanelInput, index: number, step: TurnStep, k: number): HTMLElement {
  const { session } = given;
  const current = on?.step === k;
  const open = openSteps.has(`${session.id} ${index} ${step.key}`);
  const item = keyed(text("li", "", `tl-step-item${current ? " on" : ""}${step.failed ? " failed" : ""}`), `tl-step-item ${session.id} ${index} ${step.key}`);
  // Keyed by its turn and step; the press reads the step it shows now.
  const button = keyed(pressable(text("button", "", "tl-step"), null, () => {
    if (!on || !button.dataset.step) return;
    const at = Number(button.dataset.step);
    if (on.step !== at) return go(on.turn, at);
    const key = `${on.session} ${on.turn} ${button.dataset.group}`;
    if (!openSteps.delete(key)) openSteps.add(key);
    input?.redraw();
  }), `tl-step ${session.id} ${index} ${step.key}`);
  button.dataset.step = String(k);
  // The step's group, beside the key `keyed` gave the button, which its hint and the patch go by.
  button.dataset.group = step.key;
  button.setAttribute("aria-expanded", String(open));
  if (current) button.setAttribute("aria-current", "step");
  const title = text("span", step.title, "tl-step-title");
  if (step.failed) {
    const fail = text("span", "", "tl-fail");
    fail.append(" ", glyphOnly("✗ "), "failed");
    title.append(fail);
  }
  button.append(glyphOnly(open ? "▾" : "▸", "tl-caret"), title, ...(step.sub ? [Object.assign(text("span", step.sub, "tl-step-sub"), { translate: false })] : []), ...(step.calls.length > 1 ? [text("span", String(step.calls.length), "tl-step-n")] : []));
  // The hint holds the step's whole line, which the button may cut.
  item.append(hint(button, [step.sub, current ? (open ? "Fold this step's calls" : "List this step's calls") : "Go to this step"].filter(Boolean).join("\n")));
  const failedCall = step.calls.filter((call) => call.failed).at(-1);
  if (current && failedCall) item.append(outputBox(session.id, failedCall));
  if (open) {
    const calls = text("ol", "", "tl-calls");
    calls.append(...step.calls.map((call) => callRow(session, call)));
    item.append(calls);
  }
  return item;
}

// A call in an opened step: what it did, its file or command, the subagent that made it, ✗ when it failed.
function callRow(session: Session, call: SessionCall): HTMLElement {
  const verb = call.kind === "Edit" ? "Edited" : call.command ? "Ran" : call.kind === "Spawn" ? "Started" : call.file ? "Read" : call.tool;
  const what = call.command ? commandLabel(call.command) : (relPath(call.file, session) ?? call.file ?? "");
  const row = text("li", "", `tl-call${call.failed ? " failed" : ""}`);
  row.append(text("span", verb, "tl-call-verb"), Object.assign(text("code", what, "tl-call-what"), { translate: false }));
  const agent = call.agent === null ? null : (session.agents.find((one) => one.id === call.agent)?.name ?? "a subagent");
  if (agent) row.append(text("span", agent, "tl-call-agent"));
  if (call.failed) {
    const fail = text("span", "", "tl-fail");
    fail.append(glyphOnly("✗"), unseenWords("failed"));
    row.append(fail);
  }
  return row;
}

// A failed call's output: its last 2 lines, and its kept lines (the last 40, `check_output`) one press away, the fold kept across draws;
// "Output no longer kept" once its day's events were pruned.
function outputBox(session: string, call: SessionCall): HTMLElement {
  const key = `${session} ${call.agent ?? ""} ${call.call}`;
  const box = keyed(text("div", "", "tl-out"), `tl-out ${key}`);
  const got = outputOf(session, call);
  const lines = got === "unread" ? [] : (got?.tail ?? "").split("\n").filter((line) => line.trim());
  if (got === undefined) box.append(text("p", "Reading its output…", "tl-out-note"));
  else if (got === "unread") box.append(text("p", "Could not read its output", "tl-out-note"));
  else if (!lines.length) box.append(text("p", "Output no longer kept", "tl-out-note"));
  else {
    box.append(Object.assign(text("pre", lines.slice(-2).join("\n"), "tl-out-tail"), { translate: false }));
    if (lines.length > 2) {
      const fold = keyed(document.createElement("details"), `tl-out-full ${key}`);
      fold.className = "tl-out-full";
      fold.dataset.out = key;
      fold.open = openOutputs.has(key);
      // The listeners of the first draw stay with the node a draw keeps: they read the key from the node.
      const keep = (open: boolean) => {
        const at = fold.dataset.out ?? "";
        if (open) openOutputs.add(at);
        else openOutputs.delete(at);
      };
      const summary = text("summary", `Kept output · ${plural(lines.length, "line")}`);
      // A press is kept at once: `toggle` comes a moment later, and a draw before it would undo the press (#1616). The browser opens the
      // fold without a press when it finds a searched word in it, and then only `toggle` says so. A fold built open fires one too, though
      // the page keeps the old node and never shows this one: that one says nothing.
      summary.addEventListener("click", () => keep(!fold.open));
      fold.addEventListener("toggle", () => fold.isConnected && keep(fold.open));
      fold.append(summary, Object.assign(text("pre", lines.join("\n"), "tl-out-all"), { translate: false }));
      box.append(fold);
    }
  }
  return box;
}

// The reply cut to 4 lines, faded at its foot, with Read all after it (not inside the faded part) once it runs past them.
function reply(id: string, index: number, said: string): HTMLElement {
  const key = `${id} ${index}`;
  const open = readAll.has(key);
  const box = text("dd", "", "tl-said");
  const words = text("div", "", `tl-said-text${open ? " open" : ""}${long.get(key) ? " long" : ""}`);
  words.append(...said.split(/\n{2,}/).map((part) => text("p", part)));
  box.append(words);
  if (!long.get(key)) return box;
  const more = keyed(pressable(text("button", open ? "Show less" : "Read all", "btn quiet small tl-more"), null, () => {
    const turn = on?.turn;
    if (turn === undefined || !on) return;
    const now = `${on.session} ${turn}`;
    if (!readAll.delete(now)) readAll.add(now);
    input?.redraw();
  }), `tl-more ${id}`);
  more.setAttribute("aria-expanded", String(open));
  box.append(hint(more, open ? "Cut the reply back to its first 4 lines" : "Show the agent's whole reply here"));
  return box;
}

// ---- The banner and the strip

function drawBanner(index: number, count: number, step: number | null, steps: number) {
  const bar = element("map-timeline-banner");
  bar.hidden = false;
  const badge = text("span", "Timeline", "tl-badge");
  const where = keyed(text("span", `Turn ${index + 1} of ${count}${step === null ? "" : ` · step ${step + 1} of ${steps}`}`, "tl-banner-where"), "tl-banner-where");
  where.setAttribute("role", "status");
  const keys = keyed(text("span", "", "tl-keys"), "tl-keys");
  keys.append(text("kbd", "←"), text("kbd", "→"), unseenWords(" move through the steps and turns"));
  const exit = keyed(pressable(text("button", "", "btn small tl-exit"), null, () => leaveTimeline()), "tl-exit");
  exit.append("Exit ", text("kbd", "Esc"));
  exit.setAttribute("aria-label", "Exit Timeline mode (Esc)");
  patch(bar, [badge, where, keys, hint(exit, "Leave Timeline mode: the map shows now again (Esc)")]);
}

// The strip along the map's foot: a lane for the agent and up to 5 subagents, then "+N more", the turns on a clock with long idle gaps
// folded, and the playhead at the current turn's middle, or at a step's start (`at`). A press on a turn goes to it.
function drawStrip(given: PanelInput, failed: ReadonlySet<number>, at: number | null) {
  if (!on) return;
  const { session, now } = given;
  const strip = stripOf({ turns: session.turns, agents: session.agents, current: on.turn, now, failed });
  const box = element("map-timeline");
  box.hidden = false;
  const grid = keyed(text("div", "", "tl-lanes"), `tl-lanes ${session.id}`);
  const names = keyed(text("div", "", "tl-names"), "tl-names");
  const tracks = keyed(text("div", "", "tl-tracks"), "tl-tracks");
  strip.lanes.forEach((lane, row) => {
    names.append(hint(keyed(text("span", lane.name, "tl-lane-name"), `tl-lane-name ${session.id} ${row}`), lane.title));
    const track = text("div", "", "tl-lane");
    track.setAttribute("role", "group");
    track.setAttribute("aria-label", lane.title);
    lane.segs.forEach((seg, i) => {
      const turn = seg.turn;
      const words = row === 0 && turn !== null ? `Turn ${turn + 1}: ${titleOf(given, turn)}` : `${lane.name}${turn === null ? "" : `, from turn ${turn + 1}`}`;
      // Keyed by its place, so a press from the keyboard keeps the focus; the press reads the turn it shows now.
      const button = keyed(pressable(text("button", "", `tl-seg${seg.on ? " on" : ""}${seg.live ? " live" : ""}${seg.failed ? " failed" : ""}`), null, () => {
        if (button.dataset.turn) move(Number(button.dataset.turn));
      }), `tl-seg ${session.id} ${row} ${i}`);
      if (turn !== null) button.dataset.turn = String(turn);
      button.style.insetInlineStart = `${seg.x}%`;
      button.style.inlineSize = `${seg.w}%`;
      button.setAttribute("aria-label", `${words}${seg.failed ? ", a call failed" : ""}`);
      if (seg.on) button.setAttribute("aria-current", row === 0 ? "step" : "true");
      if (turn === null) button.setAttribute("aria-disabled", "true");
      track.append(hint(button, words));
    });
    if (row === 0)
      for (const gap of strip.gaps) {
        const fold = hint(keyed(text("span", gap.label, "tl-gap"), `tl-gap ${session.id} ${gap.x}`), `${gap.label} idle`);
        fold.append(unseenWords(" idle"));
        fold.style.insetInlineStart = `${gap.x}%`;
        fold.style.inlineSize = `${gap.w}%`;
        track.append(fold);
      }
    tracks.append(track);
  });
  if (strip.more) names.append(text("span", `+${strip.more} more`, "tl-more-lanes"));
  // The playhead runs down the lanes, over them, taking no pointer.
  const play = text("i", "", "tl-play");
  play.setAttribute("aria-hidden", "true");
  play.style.insetInlineStart = `${at === null ? strip.at : strip.x(at)}%`;
  tracks.append(play);
  const axis = text("div", "", "tl-axis");
  axis.append(text("span", clock(strip.from, now), "tl-axis-from"), text("span", strip.live ? "now" : clock(strip.to, now), "tl-axis-to"));
  grid.append(names, tracks, axis);
  patch(box, [grid]);
}
