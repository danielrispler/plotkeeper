// The agents on whichever map shows (spec #1556, ticket #1562): the live map, the free map or the Map draft (`map-surface.ts`). `standing`
// (`map-live.ts`) says who stands on which part, from the sessions the window already has and `map_place` (the server, `studio-system-map`),
// which says which part of the map on screen owns each path. `agentsHere(parts)` gives a plate's agents and `onAgents(hook)` says when
// they change. `drawCrew` (`map-crew.ts`) draws them, each an avatar on its part (#1563); this file says which session is found, by the pointer or
// the keyboard on an avatar or a list's row, and keeps the one list a part's count opens and one line beside the map for the sessions on no
// part that need Daniel (#694), whose press opens the next one's story. On the live map alone, a spotlit session has its footprint as corner
// brackets (#559).

import { element, failure, glyphOnly, hint, invoke, keyed, patch, pressable, text, unseenWords } from "./dom.js";
import { countOn, drawCrew, fitCrew, startCrew } from "./map-crew.js";
import { currentMap, onCamera, onWeek, registerLayer, revealParts, showsNow, syncSide } from "./map.js";
import { currentSurface, type MapSurface, onSurface } from "./map-surface.js";
import { introduce } from "./introduce.js";
import { logStop } from "./stop-rules.js";
import { agentColours, logoKey, logoMark } from "./logos.js";
import { samePath } from "./paths.js";
import { sidebarOrder } from "./projects.js";
import { type AgentHere, agentsOn, footprint, footprintNote, type Kept, nowParts, notPlacedLine, notPlacedTarget, placeGroups, type Placement, type Standing, standing, spotlit, turnLight } from "./map-live.js";
import { lookWords } from "./words.js";
import { liveWeekParts } from "./map-week.js";
import type { Mark } from "./timeline-model.js";
import type { Session, Turn } from "./types.js";

// What the drawing needs of the window, given by `main.ts`: the sessions, the jump to a session or a Worker's log,
// whether a PR brief plays (no spotlight, no light then), a session's name and second line as the session list shows them, and what follows a new
// placement (the story, whose feed redraw also refreshes the sheet's "This session here").
export type AgentDeps = {
  sessions: () => Session[];
  select: (session: string, agent: string | null) => void;
  briefOpen: () => boolean;
  name: (session: Session) => string;
  line: (session: Session) => string | null;
  placed: () => void;
};
let deps: AgentDeps;
// `map_place`'s answers by path, and what they rest on (`ownership`). Until another map of the project is answered for, the old one's stand in,
// path by path: `old`, those that still do.
let placed: Placement = {};
let placedFor: { project: string; rests: string; old: ReadonlySet<string> } | null = null;
const answeredFor = (rests: string) => placedFor?.rests === rests && !placedFor.old.size;
// The paths asked about for the map that shows with no answer yet: `going`, on their way; `failed`, whose last ask had none.
let asked = { rests: "", going: new Set<string>(), failed: new Set<string>() };
// The last placement, for the story's turn rules (`turnParts`): a path asked for no part is not in it yet.
export const currentPlacement = (): Placement => placed;

// Which part owns a path rests on the parts' paths, in the map's order (the last match owns it), and the ignored ones: a draft whose words
// landed is answered for already. A past commit's map places nothing, so it shares no answer with now's.
const rested = new WeakMap<MapSurface, string>();
function ownership(surface: MapSurface): string {
  const known = rested.get(surface);
  if (known !== undefined) return known;
  const { parts, ignored } = JSON.parse(surface.text) as { parts: { id: string; paths: string[] }[]; ignored?: string[] };
  const rests = JSON.stringify([surface.project, pastShows(), parts.map(({ id, paths }) => [id, paths]), ignored ?? []]);
  rested.set(surface, rests);
  return rests;
}
const pastShows = () => (currentMap()?.scrub ?? null) !== null;

// Who stands where on the map that shows, as last painted, and the paths that placed them, kept while their session is listed: a session
// off the map comes back where it stood, and another map places the same path anew.
let agents: Standing[] = [];
let kept: Kept = {};
let agentsTold = "[]";
const agentHooks: (() => void)[] = [];
/** The agents on `parts` of the map that shows: a part's, or all of a closed zone's (`standsFor`), those that need the user first. */
export const agentsHere = (parts: string[]): AgentHere[] => agentsOn(agents, parts);
/** Runs `hook` after an agent came, left, or changed its part, its look or its files; no other change, a redraw included, runs it. */
export const onAgents = (hook: () => void) => void agentHooks.push(hook);

// The session the pointer or the keyboard found, on a list's row (the session list's, a History row, the open list of a part's agents) or on
// an avatar: its avatars stay bright, its row is lit and its footprint shows (#559, #562, #1563); and that row or avatar. A row's hover
// ends when it leaves the page (a session moving to History, a redraw, the panel closing) or its list closes (`endHoverIn`), which
// `pointerleave` never reports; an avatar out of the page is one the map's redraw puts back (`map-crew.ts`).
let hovered: string | null = null;
let hoveredRow: Element | null = null;
const rowGone = () => hoveredRow !== null && !hoveredRow.isConnected && !hoveredRow.matches("[data-on-plate]");
// A list closed: a hover on one of its rows ends.
const endHoverIn = (list: Element) => {
  if (hoveredRow && list.contains(hoveredRow)) hoverAgents(null);
};
export function hoverAgents(session: string | null, row: Element | null = null) {
  if (session === hovered && row === hoveredRow) return;
  [hovered, hoveredRow] = [session, row];
  paint();
}
/** Whether session `id` was found on the map or in a list: its row in the session list is lit, by `list.ts` when it draws the row and here since. */
export const isFound = (id: string) => hovered === id;
function lightRow() {
  for (const row of element("groups").querySelectorAll<HTMLElement>(".session-row")) row.classList.toggle("found", hovered !== null && row.dataset.key === `${hovered} `);
}

// The session open in the left panel (#385), spotlit while no session is found.
let opened: string | null = null;
export function openAgents(session: string | null) {
  if (session === opened && !rowGone()) return;
  opened = session;
  paint();
}

// The shown project's sessions, whose turns are placed: none on a past commit's map. A Windows folder's are its whichever case they spell it in.
const shownSessions = (project: string) => (pastShows() ? [] : deps.sessions().filter((session) => samePath(session.project, project)));
// The sessions the map draws: none in Timeline mode (spec #1085), which shows only its own session's moment, and no agent, footprint
// or not placed line for it either; their placement is still read, so leaving the mode draws them at once.
const drawnSessions = (shown: { project: string }, now: boolean) => (now ? shownSessions(shown.project) : []);

// The added hover text of a session's row (#559): "Touched no part in the last 7 days" once the placement says so; null otherwise, and for
// a session the map does not show.
export function rowNote(id: string): string | null {
  const view = currentMap();
  const session = view ? shownSessions(view.project).find((one) => one.id === id) : undefined;
  return session ? footprintNote(session, placed, Date.now()) : null;
}

type View = NonNullable<ReturnType<typeof currentMap>>;

// The spotlit session of the map shown: the hovered row's, else the open one's; none while a brief plays or a past commit shows.
function spotOf(view: View, sessions: Session[]): Session | null {
  if (rowGone()) [hovered, hoveredRow] = [null, null];
  const id = spotlit({ hovered, open: opened, brief: deps.briefOpen(), past: view.scrub !== null, shown: sessions.map((session) => session.id) });
  return sessions.find((one) => one.id === id) ?? null;
}

// The parts the spotlit session's now touches, which the left panel keeps clear of itself when it opens (#385).
export function spotlitParts(): string[] {
  const view = currentMap();
  if (!view) return [];
  const spot = spotOf(view, drawnSessions(view, showsNow(view)));
  return spot ? nowParts(spot, placed, Date.now()) : [];
}

const logMapAction = () => {
  const view = currentMap();
  if (view) logStop("map-action", view.project);
};

// An agent's row in the list of a part's agents: its avatar's disc in its look, its name, its look in words and its line. Hovering it finds
// its session, and pressing it opens the session's story, or a subagent's log. Each row is keyed by its agent, and its listeners read only
// what the key pins, so a row `patch` keeps acts for the agent it shows.
function agentRow({ key, session, subagent, look }: AgentHere): HTMLElement {
  const name = deps.name(session);
  const below = subagent ? `Subagent of ${name}` : deps.line(session);
  const row = pressable(keyed(text("button", "", "agent-pick"), `pick ${key}`), null, () => {
    logMapAction();
    closeAgentList();
    deps.select(session.id, subagent?.id ?? null);
  });
  const face = text("span", "", "avatar-face");
  const colours = agentColours(logoKey(session));
  face.style.setProperty("--disc", colours.disc);
  face.style.setProperty("--ink", colours.logo);
  face.append(logoMark(logoKey(session)));
  row.dataset.look = look;
  row.dataset.session = session.id;
  row.append(face, text("span", subagent?.name ?? name, "agent-pick-name"), text("span", lookWords[look], "agent-pick-look"), ...(below ? [text("span", below, "agent-pick-line")] : []));
  hint(row, [subagent?.name ?? name, lookWords[look], ...(below ? [below] : []), subagent ? "Read this subagent's log" : "Open its story"].join("\n"));
  row.addEventListener("pointerenter", () => hoverAgents(session.id, row));
  row.addEventListener("pointerleave", () => hoverAgents(null));
  return row;
}

// Fills the list with `rows` (spec #1035). While the same agents are listed, a change in what they show (a running step's
// line, a look) is patched into the rows in place, so the row under the pointer keeps its session found and a focused row its focus; an agent
// joining or leaving draws the rows afresh. Nothing is drawn when nothing they show changed.
const listed = new WeakMap<HTMLElement, { members: string; shows: string }>();
function fillRows(box: HTMLElement, rows: AgentHere[]) {
  const members = JSON.stringify(rows.map((row) => row.key).sort());
  const shows = JSON.stringify(rows.map(({ key, session, subagent, look }) => [key, look, deps.name(session), deps.line(session), subagent?.name ?? null]));
  const was = listed.get(box);
  if (was?.members === members && was.shows === shows) return;
  if (was?.members === members) patch(box, rows.map(agentRow));
  else box.replaceChildren(...rows.map(agentRow));
  listed.set(box, { members, shows });
}

// The list of everybody on a part (#562), those that need the user first, which its count opens: one element, kept outside the transformed
// map world, a native popover in the top layer, closed by any camera move. The browser places it (spec #1035) under the
// part whose count is open (`map-crew.css`); the count is one button through every redraw, so the list stays with it and closes with it.
let listPart: string | null = null;
let listProject: string | null = null;
// The part whose list was open at the last pointerdown.
let pressedOver: string | null = null;
const agentList = () => element("map-badge-list");
const listOpen = () => listPart !== null && agentList().matches(":popover-open");
const plateOf = (part: string) => [...(currentSurface()?.canvas.querySelectorAll<HTMLElement>(".plate[data-id]") ?? [])].find((plate) => plate.dataset.id === part) ?? null;
// A plate's open button: the part's, or the closed zone's sheet button.
const openOn = (part: string) => plateOf(part)?.querySelector<HTMLElement>(".plate-open") ?? null;

function closeAgentList() {
  if (agentList().matches(":popover-open")) agentList().hidePopover();
}

// The list closed, by a press outside, Esc or any of the cases above: its count says so, and a focus inside it goes back to the count. A
// count gone with the draw that closed the list gives that focus to the plate's open button instead. After a project switch the focus is
// left alone: the map shown is another's.
function listClosed() {
  endHoverIn(agentList());
  const [part, project] = [listPart, listProject];
  listPart = null;
  listProject = null;
  if (part === null) return;
  const count = countOn(part);
  count?.setAttribute("aria-expanded", "false");
  if (project !== currentSurface()?.project || (document.activeElement !== document.body && !agentList().contains(document.activeElement))) return;
  (count ?? openOn(part))?.focus({ preventScroll: true });
}

function openList(part: string, count: HTMLElement, byKeyboard: boolean) {
  const [list, surface] = [agentList(), currentSurface()];
  if (!surface) return;
  // Showing the list again at once folds the close's queued `toggle` into this opening's, so the list it replaces is closed here.
  if (listOpen()) {
    closeAgentList();
    listClosed();
  }
  listPart = part;
  listProject = surface.project;
  listed.delete(list);
  fillRows(list, agentsHere(standsFor(surface, part)));
  count.setAttribute("aria-expanded", "true");
  list.showPopover({ source: count });
  if (byKeyboard) list.querySelector<HTMLElement>("button")?.focus();
}

// A press on a part's count opens the part's list, or closes it.
function pressCount(part: string, count: HTMLElement, event: MouseEvent) {
  // A pointer's press reads whose list was open at its pointerdown, before light dismiss closed it; a keyboard press (no pointerdown,
  // `detail` 0) reads it now.
  const close = (event.detail !== 0 && pressedOver === part) || (listOpen() && listPart === part);
  logMapAction();
  if (close) return closeAgentList();
  openList(part, count, event.detail === 0);
}

// The not placed line (#694): one button, made at the first paint and kept, that opens the story of the next unplaced session that needs
// Daniel. `lineTarget` is that session as the last paint found it.
let line: HTMLButtonElement | undefined;
let lineTarget: string | null = null;
const notPlacedButton = () =>
  (line ??= pressable(text("button", "", "not-placed-line"), null, () => {
    logMapAction();
    if (lineTarget !== null) deps.select(lineTarget, null);
  }));

// The line in its slot, for the sessions that need Daniel while they stand on no part (`unplaced`).
function paintNotPlaced(unplaced: Session[]) {
  // One line at most (#694), so a session joining or leaving changes its text and not its height. The same button is kept from paint to
  // paint, so its focus survives while sessions come and go.
  const slot = element("map-not-placed");
  const words = notPlacedLine(unplaced);
  if (words !== null) {
    const button = notPlacedButton();
    lineTarget = notPlacedTarget(unplaced, opened);
    if (button.textContent !== words) button.textContent = words;
    // Drawn each time: the kept line's hint is dropped while the line is off the page.
    hint(keyed(button, "not-placed"), [...unplaced.map((session) => deps.name(session)), "A press opens the next one's story"].join("\n"));
    if (button.parentElement !== slot) slot.replaceChildren(button);
  } else {
    lineTarget = null;
    slot.replaceChildren();
  }
}

/** The parts a plate stands for: a closed zone's, or the part's own (an open zone has a frame, which is no plate and carries no mark). */
export const standsFor = (view: Pick<MapSurface, "doc" | "zoneOf">, id: string): string[] =>
  view.doc.zones.some((zone) => zone.id === id) ? view.doc.parts.flatMap((part) => (view.zoneOf[part.id] === id ? [part.id] : [])) : [id];

// Corner brackets around the spotlit session's plates (#559): firm on its latest turn's parts, faint on the rest within the cut.
function paintFootprint(view: View, spot: Session | null) {
  const week = !spot && !view.scrub && !deps.briefOpen() ? liveWeekParts(view.state, view.week) : [];
  const { firm, faint } = footprint(spot, placed, Date.now(), week);
  for (const plate of view.slots.canvas.querySelectorAll<HTMLElement>(".plate[data-id]")) {
    const held = standsFor(view, plate.dataset.id ?? "");
    const hard = held.some((part) => firm.includes(part));
    plate.classList.toggle("foot-firm", hard);
    const soft = !hard && held.some((part) => faint.includes(part));
    plate.classList.toggle("foot-faint", spot !== null && soft);
    plate.classList.toggle("week-bracket", spot === null && soft);
  }
  paintTurn(view);
}

// Turn lighting (#560): the story's turn under the pointer or the focus lights its parts with `turn-lit`; nothing dims and the camera
// stays. Unfolding a past turn, or "Show on map" on the newest, pans its parts clear of the panel and the sheet (`revealParts`).
type LitTurn = Pick<Turn, "files" | "started_at" | "ended_at">;
let litTurn: LitTurn | null = null;

// The parts `turn` lights and reveals now: none past the cut, without files, or while a brief plays (unless `briefing` says otherwise).
export const turnLit = (turn: LitTurn, briefing = deps?.briefOpen() ?? false) => turnLight(turn, placed, Date.now(), briefing);

// `turn` is hovered or focused (`on`), or no longer is; a feed draw that drops or swaps the node that lit it lights none (`lightTurn(null)`).
export function lightTurn(turn: LitTurn | null, on = true) {
  const next = on ? turn : litTurn === turn ? null : litTurn;
  if (next === litTurn) return;
  litTurn = next;
  const view = currentMap();
  if (view) paintTurn(view);
}

function paintTurn(view: View) {
  const parts = litTurn ? turnLit(litTurn) : [];
  for (const plate of view.slots.canvas.querySelectorAll<HTMLElement>(".plate[data-id]")) {
    const lit = standsFor(view, plate.dataset.id ?? "").some((part) => parts.includes(part));
    plate.classList.toggle("turn-lit", lit);
    if (lit) introduce("turn");
  }
  paintMoment(view);
}

// Timeline mode's marks (spec #1085, `timeline.ts`). At a turn, each part it touched lit, with ✓, or ✗ where an edit on it failed. At a
// step (#1088), its part lit (`moment-now`, ✗ when the step failed), the parts the turn edited before it dashed (`moment-edited`) and those
// it only read faint (`moment-read`), and each running subagent's name on the part it was in. A closed zone shows its parts' strongest
// look and all their names. Kept here and painted with every paint, so a map draw keeps them; null when the mode is off.
let moment: Mark[] | null = null;
export function markMoment(marks: Mark[] | null) {
  if (JSON.stringify(marks) === JSON.stringify(moment)) return;
  moment = marks;
  const view = currentMap();
  if (view) paintMoment(view);
}

// The looks, strongest first: a closed zone whose parts have several shows the first.
const LOOKS = ["turn", "now", "edited", "read"] as const;

function paintMoment(view: View) {
  for (const plate of view.slots.canvas.querySelectorAll<HTMLElement>(".plate[data-id]")) {
    const held = standsFor(view, plate.dataset.id ?? "");
    const marks = (moment ?? []).filter((mark) => held.includes(mark.part));
    const look = LOOKS.find((one) => marks.some((mark) => mark.look === one)) ?? null;
    const failed = marks.some((mark) => mark.failed);
    plate.classList.toggle("moment-lit", look === "turn");
    plate.classList.toggle("moment-now", look === "now");
    plate.classList.toggle("moment-edited", look === "edited");
    plate.classList.toggle("moment-read", look === "read");
    plate.classList.toggle("moment-failed", failed);
    for (const old of plate.querySelectorAll(".moment-mark, .moment-agent")) old.remove();
    const slot = plate.querySelector(".plate-marks");
    const agents = marks.flatMap((mark) => mark.agents);
    if (agents.length) {
      const chip = keyed(text("span", "", "moment-agent"), `moment-agent ${plate.dataset.id ?? ""}`);
      chip.append(glyphOnly("● "), unseenWords("Running here: "), agents.join(", "));
      slot?.append(hint(chip, `Running here at this step: ${agents.join(", ")}`));
    }
    // ✓ or ✗ on a turn's parts; at a step, ✗ on its part when it failed.
    if (look !== "turn" && !(look === "now" && failed)) continue;
    const mark = text("span", failed ? "✗" : "✓", `moment-mark${failed ? " failed" : ""}`);
    mark.setAttribute("role", "img");
    mark.setAttribute("aria-label", look === "now" ? "This step failed here" : failed ? "Failed in this turn" : "Changed in this turn");
    slot?.append(mark);
  }
}

// Pans `turn`'s parts clear of the panel and the sheet, by `revealParts`'s limits; nothing while a brief plays.
export function revealTurn(turn: LitTurn) {
  const parts = turnLit(turn);
  if (parts.length) revealParts(parts);
}

// The open list after a paint: its rows, or closed when its part has no count any more or the project changed.
function keepList(surface: MapSurface) {
  if (listPart === null) return;
  if (!countOn(listPart) || listProject !== surface.project) return closeAgentList();
  fillRows(agentList(), agentsHere(standsFor(surface, listPart)));
}

// Says where every agent stands now. While an answer is still another map's, who stood stays, and no path that placed one is kept.
function stand(surface: MapSurface) {
  const parts = surface.doc.parts.map((part) => part.id);
  const found = standing(sidebarOrder(drawnSessions(surface, surface.now)), placed, kept, Date.now(), parts, () => true, asked.failed);
  if (surface.now && answeredFor(ownership(surface))) {
    const listed = new Set(deps.sessions().map((session) => session.id));
    kept = Object.fromEntries(Object.entries(found.kept).filter(([key]) => listed.has(key.split(" ")[0] ?? "")));
  }
  agents = found.agents;
  return found.unplaced;
}

// Tells of the agents when one came, left, or changed its place, its look or its files.
function tellAgents() {
  const now = JSON.stringify(agents.map(({ key, part, look, files }) => [key, part, look, files]));
  if (now === agentsTold) return;
  agentsTold = now;
  agentHooks.forEach((hook) => hook());
}

// Draws the agents on the map that shows, the not placed line in its slot and, on the live map, the spotlit session's footprint, from what the
// last refresh found; keeps the open list while its part still has a count. Also called when a brief opens or closes.
export function paint() {
  const surface = currentSurface();
  if (rowGone()) [hovered, hoveredRow] = [null, null];
  const parts = (plate: string) => (surface ? standsFor(surface, plate) : []);
  const unplaced = surface ? stand(surface) : [];
  if (!surface) agents = [];
  drawCrew(surface, { agents, parts, found: hovered, at: hoveredRow, placed: surface !== null && answeredFor(ownership(surface)), quiet: surface !== null && deps.briefOpen() });
  lightRow();
  if (!surface) {
    closeAgentList();
    return tellAgents();
  }
  const view = surface.kind === "live" ? currentMap() : null;
  keepList(surface);
  paintNotPlaced(unplaced);
  syncSide();
  if (view) paintFootprint(view, spotOf(view, drawnSessions(view, surface.now)));
  // The row hovered may leave the page in the same update that painted (the list and History are drawn after the sessions are read):
  // looked at again once that update is done.
  if (hoveredRow) queueMicrotask(() => rowGone() && paint());
  tellAgents();
}

// Draws the agents with the answers there are, asks which parts of the map that shows own the shown project's paths it has no answer for, and
// draws them again. Called when the sessions change and when a map draws.
export async function refreshAgents() {
  const surface = currentSurface();
  if (!surface) return paint();
  const { project, text: map } = surface;
  const rests = ownership(surface);
  if (placedFor?.project !== project) [placed, placedFor] = [{}, null];
  // One group per path (#559): every file of the shown project's turns within the cut, each Running session's in-flight edit, each agent's
  // last touch and the path that last placed it.
  const wanted = () => placeGroups(shownSessions(project), Date.now(), kept);
  const missing = Object.entries(wanted()).filter(([path]) => placedFor?.rests !== rests || placedFor.old.has(path) || !Object.hasOwn(placed, path));
  if (asked.rests !== rests) asked = { rests, going: new Set(), failed: new Set() };
  const { going, failed } = asked;
  const groups = missing.filter(([path]) => !going.has(path));
  paint();
  if (missing.length ? !groups.length : answeredFor(rests)) return;
  // Asked with the map on screen: a draft's or a scan's is no project's own. One the server cannot read places nobody new, and is asked
  // again with the next update or draw; it is never asked without the text, which would answer for the project's own map.
  for (const [path] of groups) going.add(path);
  const found = groups.length ? await invoke("map_place", { project, map, groups: Object.fromEntries(groups) }).catch(failure("map_place")) : {};
  for (const [path] of groups) {
    going.delete(path);
    if (!found) failed.add(path);
  }
  // Late: another map shows, whose parts the answer is not about.
  const shows = currentSurface();
  if (!shows || ownership(shows) !== rests) return;
  if (!found) return paint();
  // Only the answers for paths still asked about are kept: an agent reads files for as long as it works.
  const now = wanted();
  const old = placedFor?.rests === rests ? [...placedFor.old] : Object.keys(placed);
  placed = Object.fromEntries(Object.entries({ ...placed, ...found }).filter(([path]) => Object.hasOwn(now, path)));
  placedFor = { project, rests, old: new Set(old.filter((path) => Object.hasOwn(placed, path) && !Object.hasOwn(found, path))) };
  paint();
  // A new answer reaches what else reads the placement: the story's "Show on map" and the sheet's "This session here".
  deps.placed();
}

// Wires the drawing: a map that draws, whichever of the three, gets its agents, one that zooms or whose plates move has them sized and seated
// again, and `list.ts` calls `refreshAgents` as the sessions change. The list closes on any pan, zoom or drag of the map, and is Esc's
// layer of its own before the sheet.
export function startMapAgents(given: AgentDeps) {
  deps = given;
  startCrew({
    name: deps.name,
    find: hoverAgents,
    open: ({ session, subagent }) => {
      logMapAction();
      deps.select(session.id, subagent?.id ?? null);
    },
    list: pressCount,
  });
  onSurface((change) => {
    if (change === "moved" || change === "zoomed") fitCrew(change);
    else void refreshAgents();
  });
  document.addEventListener("pointerdown", () => (pressedOver = listOpen() ? listPart : null), true);
  onWeek((view) => paintFootprint(view, spotOf(view, drawnSessions(view, showsNow(view)))));
  onCamera(closeAgentList);
  agentList().addEventListener("toggle", (event) => {
    if ((event as ToggleEvent).newState === "closed") listClosed();
  });
  registerLayer("badges", { open: listOpen, close: closeAgentList });
}
