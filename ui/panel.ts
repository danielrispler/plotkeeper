// The left panel (spec #380, ticket #385): while the Map view shows, everything Daniel reads beside the map opens in one panel over the
// map's left side, so he never leaves the map to read. It holds a session's story (the rail itself, moved in), History, a turn's diff (widened
// to at most 780 px), Settings, which holds the writer section (#387), a worker's log, which had the centre column until the map became the
// page's base (#386), or a PR (the PR panel, spec #957), whose chapters play on the map beside it. It floats in the part sheet's glass (the `glass` class both share), never darkens the map, and slides in
// 12 px with a fade (at once under reduced motion). Esc closes it after the drawer, a scrubbed commit and the sheet (the `panel` layer).
//
// What opens where is `map-model.ts`'s (`withPanel`, `withSheet`, `pressRow`): below 1007 px only one overlay is open, and the widened diff
// closes the sheet. The camera pans the parts in focus clear of it (`revealParts`); no position is ever written.

import { closeButton, element, failure, text } from "./dom.js";
import { mapShown, onDraw, registerLayer, revealParts } from "./map.js";
import { openAgents, spotlitParts } from "./map-agents.js";
import { closeSheet, refreshHere, sheetPlate } from "./map-sheet.js";
import { leaveTimeline } from "./timeline.js";
import { panelSession, pressClosesPanel, type PanelContent, withPanel, withSheet } from "./map-model.js";
import { writersIn } from "./writers.js";
import { holdsFocus, overlayFocus } from "./overlay-focus.js";

export type { PanelContent };
/** What `startPanel` is given by `main.ts`: the content of each kind, and what closing a session's panel does (it selects no session). */
export type PanelDeps = {
  history: (box: HTMLElement) => void;
  diff: (box: HTMLElement, session: string, turn: number) => void;
  // A worker's or helper's log (#386); `follow` reads it on from where it was.
  log: (box: HTMLElement, session: string, agent: string, follow: boolean) => Promise<void>;
  // The PR panel (spec #957, `pr-panel.ts`): one PR, its chapters playing on the map beside it.
  pr: (box: HTMLElement, project: string, number: number, landed?: string) => void;
  deselect: () => void;
};
let deps: PanelDeps;
let shown: PanelContent | null = null;

export const panelShown = () => (mapShown() ? shown : null);

const rail = () => {
  const node = document.querySelector<HTMLElement>(".rail");
  if (!node) throw new Error(".rail is not on the page");
  return node;
};
// The story is the rail itself: it moves into the panel while the panel shows it, and back to its column otherwise.
function placeRail(inPanel: boolean) {
  const node = rail();
  if (inPanel && node.parentElement !== element("panel-body")) element("panel-body").replaceChildren(node);
  if (!inPanel && node.parentElement === element("panel-body")) element("map").before(node);
}

function draw() {
  const panel = element("map-panel");
  const content = mapShown() ? shown : null;
  placeRail(content?.kind === "story");
  // Timeline mode lives in the story's session panel (#1087): the panel turning to other content, or closing, leaves it.
  if (content?.kind !== "story") leaveTimeline();
  panel.hidden = content === null;
  panel.classList.toggle("wide", content?.kind === "diff");
  panel.dataset.kind = content?.kind ?? "";
  document.body.classList.toggle("panel-open", content !== null);
  document.body.dataset.panel = content?.kind ?? "";
  element("settings-button").ariaPressed = String(content?.kind === "settings");
  const body = element("panel-body");
  if (content?.kind === "history") {
    const box = text("div", "", "panel-view history");
    body.replaceChildren(text("h2", "History", "panel-title"), box);
    deps.history(box);
  } else if (content?.kind === "diff") {
    const box = text("div", "", "panel-view");
    body.replaceChildren(box);
    deps.diff(box, content.session, content.turn);
  } else if (content?.kind === "settings") {
    // The writer section (#363), moved here from the top bar (#387).
    const box = text("div", "", "panel-view settings");
    body.replaceChildren(text("h2", "Settings", "panel-title"), box);
    writersIn(box);
  } else if (content?.kind === "log") {
    const box = text("div", "", "pane subagent-log");
    body.replaceChildren(box);
    deps.log(box, content.session, content.agent, false).catch(failure("subagent log"));
  } else if (content?.kind === "pr") {
    const box = text("div", "", "panel-view pr-panel");
    body.replaceChildren(box);
    deps.pr(box, content.project, content.number, content.landed);
  } else if (content === null) {
    body.replaceChildren();
  }
  // Closing gives the focus back to what opened the panel (spec #1035). Opening never takes it: the list's ↑ and ↓ walk the sessions, and a
  // agent list's row leaves the keyboard on its part (`map-agents.ts`).
  overlayFocus("panel", panel, content && JSON.stringify(content), () => null);
  // The open sheet's "This session here" shows only beside a session's story (#561).
  refreshHere();
  // After the body changed, so a hovered History row it removed ends its hover.
  openAgents(panelSession(content));
}

/** The selection was sent again while a log shows: the log reads on. */
export function followPanelLog() {
  const place = element("panel-body").querySelector<HTMLElement>(".subagent-log");
  if (shown?.kind === "log" && place) deps.log(place, shown.session, shown.agent, true).catch(failure("subagent log"));
}

// The parts the panel's content is about, kept clear of it and of the sheet: the sheet's plate, and the spotlit session's latest turn's parts
// (#562), the open session's while no row is hovered.
function reveal() {
  const sheet = sheetPlate();
  revealParts([...(sheet === null ? [] : [sheet]), ...spotlitParts()]);
}

/**
 * Opens `content` in the panel, or closes it with null; the sheet closes too when the window is narrow or the content is the widened diff.
 * Closing a panel that shows a session (`panelSession`: its story, a turn's diff or a worker's log) leaves the bare map with no session
 * selected, unless `keepSelection` (Toggle rail, `]`, which opens the story again).
 */
export function showPanel(content: PanelContent | null, keepSelection = false) {
  const before = shown;
  const next = withPanel({ panel: shown, sheet: sheetPlate() }, content, window.innerWidth);
  if (next.sheet === null && sheetPlate() !== null) closeSheet();
  shown = next.panel;
  draw();
  if (shown) requestAnimationFrame(reveal);
  if (!keepSelection && panelSession(before) !== null && shown === null) deps.deselect();
}

export const closePanel = () => showPanel(null);

/** History (`history.ts`), in the left panel: the ended and cleared sessions, searchable. Clicking a row selects the session. */
export const showHistory = () => showPanel({ kind: "history" });

/** A sheet is opening on plate `plate` (a part or a zone): below 1007 px, or over the widened diff, it takes the panel's place. */
export function besideSheet(plate: string) {
  if (shown && withSheet({ panel: shown, sheet: sheetPlate() }, plate, window.innerWidth).panel === null) closePanel();
}

/** The selection changed: a panel that shows a session follows it to the new session's story, and closes when none is selected. */
export function followSelection(session: string | null) {
  const own = panelSession(shown);
  if (own === null || own === session) return;
  shown = session === null ? null : { kind: "story", session };
  draw();
}

/** The list changed under History or the diff: drawn again in place. */
export function redrawPanel() {
  if (!mapShown() || shown?.kind !== "history") return;
  const place = element("panel-body").querySelector<HTMLElement>(".panel-view");
  if (place) deps.history(place);
}

export function startPanel(given: PanelDeps) {
  deps = given;
  const close = closeButton("Close the panel", closePanel, "panel-close");
  close.id = "panel-close";
  element("map-panel").prepend(close);
  // A click outside the panel closes it (light dismiss), read where the press began and how far it went before its release, as the map's
  // own click is (`map.ts`), so a drag of the map keeps it (spec #1035); the click that lands on a session's row or a part still does its
  // own work. Where it began is the event's path fixed at dispatch: a History row's press has drawn the story over the row before this
  // listener runs (#1044), and a redraw before the release (a live update) takes the node out of the page.
  let press: { within: Element[]; x: number; y: number; far: number } | null = null;
  const went = (event: PointerEvent) => (press ? Math.max(press.far, Math.hypot(event.clientX - press.x, event.clientY - press.y)) : 0);
  document.addEventListener("pointerdown", (event) => {
    const within = event.composedPath().filter((node): node is Element => node instanceof Element);
    press = { within, x: event.clientX, y: event.clientY, far: 0 };
  });
  document.addEventListener("pointermove", (event) => {
    if (press) press.far = went(event);
  });
  document.addEventListener("pointercancel", () => {
    press = null;
  });
  document.addEventListener("pointerup", (event) => {
    const began = press;
    const moved = went(event);
    press = null;
    if (began && pressClosesPanel(panelShown(), (selector) => began.within.some((node) => node.matches(selector)), moved)) closePanel();
  });
  // A redraw of the map draws its plates again: the open session stays spotlit.
  onDraw(() => openAgents(panelSession(panelShown())));
  registerLayer("panel", { open: () => panelShown() !== null, close: closePanel, holdsFocus: () => holdsFocus(element("map-panel")) });
}
