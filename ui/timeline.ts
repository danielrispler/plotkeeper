// Timeline mode (spec #1085, ticket #1087): the Map view's mode that shows one session at a moment of its past, entered from the session
// panel's ▶ and left with Esc or Exit. While it is on, the panel shows only the current turn's card, the turn before as a "↑ N · title" row
// above it and the turn after as "↓ N · title" below; a banner over the map says where Daniel is; a strip along the map's foot lays the
// session out on a clock; and the map shows only this session's moment (`setTimelineView`), the turn's parts marked ✓ or ✗ (`markMoment`).
// ← →, a neighbour row, a turn on the strip and a firm wheel push past the panel's edge move turns. Reaching the last turn sends
// `see_session` once; earlier turns never move the read point. The rules that need no DOM are `timeline-model.ts`'s.
//
// Steps inside a turn (#1088) plug in at `Moment` (a step beside the turn), the card's foot ("What it did"), `marksNow` (the step's marks),
// `bannerWhere` ("· step k of m") and `move` (the sequence ← → walk); the calls already arrive (`ledgerOf`) and are placed on entry.

import { failure, glyphOnly, hint, invoke, keyed, patch, pressable, text, unseenWords, element } from "./dom.js";
import { currentMap, registerLayer, revealParts, setTimelineView } from "./map.js";
import { markMoment } from "./map-agents.js";
import { recheckSeen } from "./seen.js";
import { cameBack } from "./session-panel-model.js";
import type { PanelInput } from "./session-panel.js";
import { callsOf, cleanReply, entryTurn, pushed, relPath, stripOf, turnMarks, turnTitle, type Push, type TurnMark } from "./timeline-model.js";
import type { Session, SessionCall } from "./types.js";
import { plural, withoutAgentSays } from "./words.js";

// Where the mode is: its session and turn, and whether reaching the last turn has sent `see_session`.
type Moment = { session: string; turn: number; saw: boolean };
let on: Moment | null = null;
// The latest draw's input: the handlers read it at the press, as a node `patch` keeps keeps the handler of the draw that made it.
let input: PanelInput | null = null;

/** Whether Timeline mode is on: for `session`, or for any session without one. */
export const timelineOn = (session?: string): boolean => on !== null && (session === undefined || on.session === session);

/** ▶: the mode opens on `given.session` at its first unseen turn, else its latest. A session with no turn has nothing to show. */
export function enterTimeline(given: PanelInput) {
  const turn = entryTurn(given.session.turns.length, given.session.seen);
  if (turn === null) return;
  if (!on) {
    window.addEventListener("keydown", onKey);
    window.addEventListener("wheel", onWheel, { passive: true });
  }
  on = { session: given.session.id, turn, saw: false };
  input = given;
  focusCard = true;
  document.body.classList.add("timeline-on");
  setTimelineView(true);
  arrive();
}

/**
 * Esc, Exit, or Daniel leaving the session or its panel: the map draws all it had (open zones never closed), the strip and the banner go,
 * and the read point stays where reaching the end put it. `redraw` false when the leave comes from inside the panel's own draw.
 */
export function leaveTimeline(redraw = true) {
  if (!on) return;
  on = null;
  wheel = undefined;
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

// The turn the mode is at becomes `turn`, held between the first and the last.
function move(turn: number) {
  if (!on || !input) return;
  const next = Math.max(0, Math.min(input.session.turns.length - 1, turn));
  if (next === on.turn) return;
  on.turn = next;
  arrive();
}

// The mode reached its turn: the last turn sends `see_session` once, and the panel draws it.
function arrive() {
  if (!on || !input) return;
  if (on.turn === input.session.turns.length - 1 && !on.saw) {
    on.saw = true;
    invoke("see_session", { id: on.session }).catch(failure("see_session"));
  }
  input.redraw();
}

// ← → while the mode is on, unless a field or a control of its own takes the arrows (a text field, the sheet's resize handle).
function onKey(event: KeyboardEvent) {
  const by = event.key === "ArrowLeft" ? -1 : event.key === "ArrowRight" ? 1 : 0;
  if (!on || by === 0 || event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  const target = event.target as HTMLElement | null;
  if (target?.isContentEditable || target?.matches?.("input, textarea, select") === true) return;
  event.preventDefault();
  move(on.turn + by);
}

// A firm wheel push past the top of the panel goes to the turn before, past its foot to the turn after (`pushed`).
let wheel: Push | undefined;
const LINE = 16;
function onWheel(event: WheelEvent) {
  const target = event.target as Element | null;
  if (!on || !target?.closest?.("#session-panel")) return;
  const scroller = target.closest<HTMLElement>(".panel-body");
  const top = !scroller || scroller.scrollTop <= 0;
  const end = !scroller || scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 1;
  const dy = event.deltaMode === 1 ? event.deltaY * LINE : event.deltaY;
  const got = pushed(wheel, { dy, top, end, t: event.timeStamp });
  wheel = got.state;
  if (got.by) move(on.turn + got.by);
}

// ---- What the mode reads: the session's ledger calls and where the map places their files

// Each session's calls (`session_calls`) as last read, and the turns they were read for, asked again as turns come or end.
const ledgers = new Map<string, { key: string; calls: SessionCall[] }>();
const asking = new Set<string>();
function ledgerOf(session: Session): SessionCall[] {
  const key = `${session.turns.length} ${session.turns.at(-1)?.ended_at ?? "live"}`;
  const got = ledgers.get(session.id);
  if (got?.key !== key && !asking.has(session.id)) {
    asking.add(session.id);
    invoke("session_calls", { id: session.id })
      .catch((e: unknown) => {
        failure("session_calls")(e);
        return [] as SessionCall[];
      })
      .then((calls) => {
        asking.delete(session.id);
        ledgers.set(session.id, { key, calls });
        if (on?.session === session.id) input?.redraw();
      });
  }
  return got?.calls ?? [];
}

// Where the map places the mode's session's paths: every turn's changed files and every call's file, whatever their age, since the map's own
// placement asks only about the last 7 days' changed files. Asked when the paths change.
let placed: { key: string; found: Record<string, string[]> } = { key: "", found: {} };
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
        placed = { key, found };
        input?.redraw();
      })
      .catch(failure("map_place"));
  }
  return placed.key === key ? placed.found : {};
}

// The agent's reply to turn `index`: the newest turn's from the transcript, an older one asked once (`turn_reply`).
const replies = new Map<string, string | null>();
function replyOf(session: Session, index: number): string | null {
  if (index === session.turns.length - 1) {
    const newest = session.transcript.responses.filter((one) => one.trim()).join("\n\n");
    if (newest) return newest;
  }
  const key = `${session.id} ${index}`;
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
// The turn the map last panned to.
let panned = "";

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
  const marks = turnMarks(session, turn, mine, found);
  markMoment(marks);
  const where = `${session.id} ${index}`;
  if (marks.length && panned !== where) {
    panned = where;
    revealParts(marks.map((mark) => mark.part));
  }
  const failed = new Set(calls.filter((call) => call.failed && call.turn !== null).map((call) => call.turn as number));
  drawBanner(index, session.turns.length);
  drawStrip(given, failed);
  const nodes = [near(given, index - 1, "prev"), card(given, index, mine, marks), near(given, index + 1, "next")];
  requestAnimationFrame(() => settle(where));
  return nodes;
}

// After the draw: a new turn opens at the top of the panel, ▶'s press puts the focus on the card, and the reply is measured.
function settle(where: string) {
  const panel = document.getElementById("session-panel");
  if (!panel || !on) return;
  if (topOf !== where) {
    topOf = where;
    const scroller = panel.closest<HTMLElement>(".panel-body");
    if (scroller) scroller.scrollTop = 0;
  }
  if (focusCard) {
    focusCard = false;
    panel.querySelector<HTMLElement>(".tl-card")?.focus({ preventScroll: true });
  }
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
function card(given: PanelInput, index: number, calls: SessionCall[], marks: TurnMark[]): HTMLElement {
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
  if (marks.length) node.append(unseenWords(`Marked on the map: ${plural(marks.length, "part")}`));
  return node;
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

function drawBanner(index: number, count: number) {
  const bar = element("map-timeline-banner");
  bar.hidden = false;
  const badge = text("span", "Timeline", "tl-badge");
  const where = keyed(text("span", `Turn ${index + 1} of ${count}`, "tl-banner-where"), "tl-banner-where");
  where.setAttribute("role", "status");
  const keys = keyed(text("span", "", "tl-keys"), "tl-keys");
  keys.append(text("kbd", "←"), text("kbd", "→"), unseenWords(" move between turns"));
  const exit = keyed(pressable(text("button", "", "btn small tl-exit"), null, () => leaveTimeline()), "tl-exit");
  exit.append("Exit ", text("kbd", "Esc"));
  exit.setAttribute("aria-label", "Exit Timeline mode (Esc)");
  patch(bar, [badge, where, keys, hint(exit, "Leave Timeline mode: the map shows now again (Esc)")]);
}

// The strip along the map's foot: a lane for the agent and up to 5 subagents, then "+N more", the turns on a clock with long idle gaps
// folded, and the playhead at the current turn. A press on a turn goes to it.
function drawStrip(given: PanelInput, failed: ReadonlySet<number>) {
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
  play.style.insetInlineStart = `${strip.at}%`;
  tracks.append(play);
  const axis = text("div", "", "tl-axis");
  axis.append(text("span", clock(strip.from, now), "tl-axis-from"), text("span", strip.live ? "now" : clock(strip.to, now), "tl-axis-to"));
  grid.append(names, tracks, axis);
  patch(box, [grid]);
}
