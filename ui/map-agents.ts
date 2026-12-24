// Live sessions on the Map view (spec danielrispler/plotkeeper#306, ticket #311; spec #549): since #562 one count badge per part that marked
// sessions' latest turns touch (`sessionBadges`, `map-live.ts`), whose press opens one kept list of those sessions; one line
// beside the map for the marked sessions no part holds that need Daniel (#694), whose press opens the next one's story; and, while a session is spotlit, its footprint as corner brackets (#559), its chip on
// its latest turn's parts with its line on the home part, and the other badges dimmed. The pure rules are `map-live.ts`'s; this file draws
// them from the sessions the window already has, and `map_place` (the server, `studio-system-map`) says which part owns each path.

import { element, failure, glyphOnly, hint, invoke, keyed, newest, patch, pressable, text, unseenWords } from "./dom.js";
import { currentMap, onCamera, onOverview, onDraw, onWeek, registerLayer, revealParts, showsNow, syncSide } from "./map.js";
import { introduce } from "./introduce.js";
import { logStop } from "./stop-rules.js";
import { logo, logoKey } from "./logos.js";
import { samePath } from "./paths.js";
import { sidebarOrder } from "./projects.js";
import { type Badge, type BadgeRow, footprint, rollBadge, footprintNote, spotlightView, nowParts, askingOf, notPlacedLine, notPlacedTarget, placeGroups, type Placement, sessionBadges, spotlit, turnLight } from "./map-live.js";
import { liveWeekParts } from "./map-week.js";
import type { Mark } from "./timeline-model.js";
import { stateLabels, type Session, type Subagent, type Turn } from "./types.js";

// What the drawing needs of the window, given by `main.ts`: the sessions, the jump to a session or a Worker's log,
// whether a PR brief plays (no spotlight then), a session's name and second line as the session list shows them, and what follows a new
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
let hidden = false;
// The last answer of `map_place` for the paths asked, by path, so a refresh that changes none asks nothing.
let asked = "";
let placed: Placement = {};
// The last placement, for the story's turn rules (`turnParts`): a path asked for no part is not in it yet.
export const currentPlacement = (): Placement => placed;
const latest = newest();

// The session whose row the pointer is on (a session list or History row, a badge list's), which is spotlit
// (#559, #562), and that row: a hover ends when the row leaves the page (a session moving to History, a redraw, the panel closing) or its
// list closes (`endHoverIn`), which `pointerleave` never reports.
let hovered: string | null = null;
let hoveredRow: Element | null = null;
const rowGone = () => hoveredRow !== null && !hoveredRow.isConnected;
// A list closed: a hover on one of its rows ends.
const endHoverIn = (list: Element) => {
  if (hoveredRow && list.contains(hoveredRow)) hoverAgents(null);
};
export function hoverAgents(session: string | null, row: Element | null = null) {
  hoveredRow = row;
  if (session === hovered) return;
  hovered = session;
  paint();
}

// The session open in the left panel (#385), spotlit while no row is hovered.
let opened: string | null = null;
export function openAgents(session: string | null) {
  if (session === opened && !rowGone()) return;
  opened = session;
  paint();
}

// Hides every badge, chip and the not placed line, or shows them again: for a view of a past commit, where nothing is live.
export function hideAgents(hide: boolean) {
  hidden = hide;
  paint();
}

// The shown project's sessions, whose turns are placed: none on a past commit's map. A Windows folder's are its whichever case they spell it in.
const shownSessions = (project: string) => (hidden ? [] : deps.sessions().filter((session) => samePath(session.project, project)));
// The sessions the map draws: none in Timeline mode (spec #1085), which shows only its own session's moment, and no badge, chip, footprint
// or not placed line for it either; their placement is still read, so leaving the mode draws them at once.
const drawnSessions = (view: View) => (showsNow(view) ? shownSessions(view.project) : []);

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
  const spot = spotOf(view, drawnSessions(view));
  return spot ? nowParts(spot, placed, Date.now()) : [];
}

const logMapAction = () => {
  const view = currentMap();
  if (view) logStop("map-action", view.project);
};

// A session's state as its row in a list says it, an unseen one's included.
const stateWord = (session: Session) => `${stateLabels[session.state]}${session.unseen && session.state !== "needs_you" && session.state !== "running" ? ", not seen" : ""}`;

// The Needs-you pill, in the session list's colours.
const needsYouPill = () => {
  const pill = text("span", "Needs you", "glyph");
  pill.dataset.glyph = "pill";
  return pill;
};

// A session's row in a badge's list: its agent's logo, its full name, its state and its line; hovering it spotlights
// the session, pressing it opens its story. A badge's list follows it with the session's running subagents on the part, Workers and
// Helpers, each opening its log. Each row is keyed by its session (and subagent), and its listeners read only what the key pins, so a
// row `patch` keeps acts for the session it shows.
function sessionRows(session: Session, subagents: Subagent[], close: () => void): HTMLElement[] {
  const line = deps.line(session);
  const row = pressable(keyed(text("button", "", "session-pick"), `pick ${session.id}`), null, () => {
    logMapAction();
    close();
    deps.select(session.id, null);
  });
  const state = text("span", stateWord(session), `session-pick-state${session.state === "needs_you" ? " needs-you" : ""}`);
  row.append(logo(logoKey(session), undefined, `pick-${session.id}`), text("span", deps.name(session), "session-pick-name"), state, ...(line ? [text("span", line, "session-pick-line")] : []));
  hint(row, [deps.name(session), stateWord(session), ...(line ? [line] : []), "Open its story"].join("\n"));
  row.dataset.session = session.id;
  row.addEventListener("pointerenter", () => hoverAgents(session.id, row));
  row.addEventListener("pointerleave", () => hoverAgents(null));
  return [row, ...subagents.map((subagent) => {
    const asks = session.asker?.agent === subagent.id || session.asker?.agent === subagent.name;
    const button = pressable(keyed(text("button", "", "session-pick worker"), `pick ${session.id} ${subagent.id}`), null, () => {
      logMapAction();
      close();
      deps.select(session.id, subagent.id);
    });
    button.append(text("span", subagent.name, "session-pick-name"), ...(asks ? [text("span", "Needs you", "session-pick-state needs-you")] : []));
    hint(button, `${subagent.name}${asks ? " needs you" : ""}\nRead this subagent's log`);
    return button;
  })];
}

// Fills the list with `rows` (spec #1035, "The badge list"). While the same sessions and subagents are listed, a change in what they show
// (a running step's line, a state) is patched into the rows in place, so the row under the pointer keeps its spotlight and a focused row
// its focus; a session or subagent joining or leaving draws the rows afresh. Nothing is drawn when nothing they show changed.
const listed = new WeakMap<HTMLElement, { members: string; shows: string }>();
function fillRows(box: HTMLElement, rows: BadgeRow[]) {
  const members = JSON.stringify(rows.map(({ session, subagents }) => [session.id, subagents.map((subagent) => subagent.id)]));
  const shows = JSON.stringify(rows.map(({ session, subagents }) => [session.state, session.unseen, deps.name(session), deps.line(session), session.asker?.agent ?? null, subagents.map((subagent) => subagent.name)]));
  const was = listed.get(box);
  if (was?.members === members && was.shows === shows) return;
  const drawn = rows.flatMap((row) => sessionRows(row.session, row.subagents, closeBadgeList));
  if (was?.members === members) patch(box, drawn);
  else box.replaceChildren(...drawn);
  listed.set(box, { members, shows });
}

// The badge's list (#562): one element, kept outside the transformed map world, a native popover in the top layer, closed by any camera
// move. The browser places it (spec #1035): its anchor is its part's chip row (`.list-anchor`, `style.css`), the badge's place at the
// plate's foot, whose end and foot are the badge's, so the list sits under the badge and flips over it or to its other side when there is
// no room. A paint replaces the badge but not the row, and a spotlit chip standing in the badge's place (a row of the list hovered) leaves
// the list where it is; a map redraw replaces the row, and the list moves to the new one, or closes when its part has none.
let listPart: string | null = null;
let listProject: string | null = null;
// The part whose list was open at the last pointerdown. Heard on the page, since a neighbour plate's resize band can lie over the badge.
let pressedOver: string | null = null;
const badgeList = () => element("map-badge-list");
const listOpen = () => listPart !== null && badgeList().matches(":popover-open");
const plateOf = (part: string) => [...(currentMap()?.slots.canvas.querySelectorAll<HTMLElement>(".plate[data-id]") ?? [])].find((plate) => plate.dataset.id === part) ?? null;
const badgeOn = (part: string) => plateOf(part)?.querySelector<HTMLElement>(".session-badge") ?? null;
// A plate's open button: the part's, or the closed zone's sheet button.
const openOn = (part: string) => plateOf(part)?.querySelector<HTMLElement>(".plate-open") ?? null;
const chipRowOf = (part: string) => plateOf(part)?.querySelector<HTMLElement>(".plate-chips") ?? null;
let anchor: HTMLElement | null = null;
function anchorList(row: HTMLElement | null) {
  if (row === anchor) return;
  anchor?.classList.remove("list-anchor");
  row?.classList.add("list-anchor");
  anchor = row;
}

function closeBadgeList() {
  if (badgeList().matches(":popover-open")) badgeList().hidePopover();
  anchorList(null);
}

// The list closed, by a press outside, Esc or any of the cases above: its badge says so, and a focus inside it goes back to the badge. A
// badge gone with the redraw that closed the list (its sessions' turns left the part) gives that focus to the plate's open button instead,
// as `paint` does for a focused badge that a chip replaced. After a project switch the focus is left alone: the map shown is another's.
function listClosed() {
  endHoverIn(badgeList());
  const [part, project] = [listPart, listProject];
  listPart = null;
  listProject = null;
  anchorList(null);
  if (part === null) return;
  const badge = badgeOn(part);
  badge?.setAttribute("aria-expanded", "false");
  if (project !== currentMap()?.project || (document.activeElement !== document.body && !badgeList().contains(document.activeElement))) return;
  (badge ?? openOn(part))?.focus({ preventScroll: true });
}

function openList(part: string, badge: HTMLElement, rows: Badge["rows"], byKeyboard: boolean) {
  const list = badgeList();
  // Showing the list again at once folds the close's queued `toggle` into this opening's, so the list it replaces is closed here.
  if (listOpen()) {
    closeBadgeList();
    listClosed();
  }
  listPart = part;
  listProject = currentMap()?.project ?? null;
  listed.delete(list);
  fillRows(list, rows);
  anchorList(chipRowOf(part));
  list.showPopover({ source: badge });
  badge.setAttribute("aria-expanded", "true");
  if (byKeyboard) list.querySelector<HTMLElement>("button")?.focus();
}

// A part's badge: the count of its sessions, accented when one needs you, dimmed while another session is spotlit. Its press opens its list
// (a badge of one too, never the story directly) and stops there, so the plate's sheet does not open; hovering it spotlights nothing.
function badgeButton(part: string, badge: Badge, dim: boolean, what = "part"): HTMLElement {
  const count = badge.rows.length;
  const asking = badge.rows.filter((row) => row.session.state === "needs_you").length;
  const button = pressable(text("button", String(count), `session-badge${badge.accent ? " needs-you" : ""}${dim ? " dim" : ""}`), null, (event) => {
    // A pointer's press reads whose list was open at its pointerdown, before light dismiss closed it; a keyboard press (no pointerdown,
    // `detail` 0) reads it now.
    const close = (event.detail !== 0 && pressedOver === part) || (listOpen() && listPart === part);
    logMapAction();
    if (close) return closeBadgeList();
    openList(part, button, badge.rows, event.detail === 0);
  });
  button.addEventListener("click", (event) => event.stopPropagation());
  button.dataset.part = part;
  button.dataset.onPlate = "";
  button.setAttribute("aria-label", `${count} ${count === 1 ? "session" : "sessions"} on this ${what}${asking ? `, ${asking} ${asking === 1 ? "needs" : "need"} you` : ""}`);
  button.setAttribute("aria-expanded", String(listOpen() && listPart === part));
  hint(button, [...badge.rows.map((row) => `${deps.name(row.session)} · ${stateWord(row.session)}`), "Show these sessions"].join("\n"));
  return button;
}

// The spotlit session's chip on a part of its latest turn: its logo, full name and Needs-you pill, and on its home part its line.
function spotChip(session: Session, home: boolean, part: string): HTMLElement {
  const line = home ? deps.line(session) : null;
  const chip = text("span", "", `spot-chip${session.state === "needs_you" ? " needs-you" : ""}`);
  chip.append(logo(logoKey(session), undefined, `chip-${session.id}-${part}`), text("span", deps.name(session), "spot-chip-name"), ...(session.state === "needs_you" ? [needsYouPill()] : []), ...(line ? [text("span", line, "spot-chip-line")] : []));
  chip.setAttribute("data-key", `chip-${session.id}-${part}`);
  chip.dataset.onPlate = "";
  return hint(chip, [deps.name(session), stateWord(session), ...(line ? [line] : [])].join("\n"));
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

/** The parts a plate stands for: a closed zone's, or the part's own (an open zone has a frame, which is no plate and carries no mark). */
export const standsFor = (view: View, id: string): string[] =>
  view.doc.zones.some((zone) => zone.id === id) ? view.doc.parts.flatMap((part) => (view.zoneOf[part.id] === id ? [part.id] : [])) : [id];

// Corner brackets around the spotlit session's plates (#559): firm on its latest turn's parts, faint on the rest within the cut.
function paintFootprint(view: View, spot: Session | null) {
  const week = !spot && !hidden && !deps.briefOpen() ? liveWeekParts(view.state, view.week) : [];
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

// The open list after a paint: its rows (`rows`, none when its part has no badge) patched in, and its anchor its part's chip row, or closed
// when its part has none, the project changed or a brief plays.
function keepList(view: View, rows: BadgeRow[] | undefined) {
  const row = listPart === null ? null : chipRowOf(listPart);
  if (!rows || !row || listProject !== view.project || deps.briefOpen()) return closeBadgeList();
  fillRows(badgeList(), rows);
  anchorList(row);
}

// Puts the badges or the spotlit session's chips on the plates, the not placed line in its slot and the footprint, from what the last refresh
// found; keeps the open badge list while its part still has a badge, and the keyboard on a part's badge. Also called when a brief opens or closes.
export function paint() {
  const view = currentMap();
  if (!view) return;
  const sessions = drawnSessions(view);
  const now = Date.now();
  const { byPart, notPlaced } = sessionBadges(sidebarOrder(sessions), placed, now, (project) => samePath(project, view.project));
  const spot = spotOf(view, sessions);
  const plates = [...view.slots.canvas.querySelectorAll<HTMLElement>(".plate[data-id]")];
  // The plates are drawn in the map's reading order, a closed zone's parts at its place.
  const shown = spotlightView(byPart, spot, placed, now, plates.flatMap((plate) => standsFor(view, plate.dataset.id ?? "")));
  // A closed zone's badge rolls up its parts' (#843): one count of their distinct sessions.
  // No prototype, so a plate id such as `constructor` is never found through `Object.prototype` by a reader's `[]`.
  const byPlate: Record<string, Badge> = Object.create(null);
  for (const plate of plates) {
    const id = plate.dataset.id ?? "";
    const badge = rollBadge(standsFor(view, id).map((part) => byPart[part]));
    if (badge) byPlate[id] = badge;
  }
  // The keyboard on a badge stays on its part's new one; a part's button that held it for a badge still to come (`map.ts`) gives it back.
  const active = document.activeElement as HTMLElement | null;
  const focused = active?.matches(".session-badge") ? active.dataset.part : active?.matches(".plate-open[data-wants-badge]") ? active.closest<HTMLElement>(".plate")?.dataset.id : undefined;
  const overview = view.slots.canvas.firstElementChild?.getAttribute("data-zoom-band")?.startsWith("overview");
  for (const plate of plates) {
    const id = plate.dataset.id ?? "";
    const slot = plate.querySelector(".plate-chips");
    const held = standsFor(view, id);
    if (!overview && spot && held.some((part) => shown.chips.includes(part))) slot?.replaceChildren(spotChip(spot, shown.home !== null && held.includes(shown.home), id));
    else slot?.replaceChildren(...(byPlate[id] ? [badgeButton(id, byPlate[id], spot !== null && !byPlate[id].accent, held.length === 1 && held[0] === id ? "part" : "zone")] : []));
  }
  // A focused badge a spotlit chip replaced (its session's story opened from its list) leaves the keyboard on its part's button, as a redraw does.
  if (focused) (badgeOn(focused) ?? openOn(focused))?.focus({ preventScroll: true });
  if (listPart !== null) keepList(view, byPlate[listPart]?.rows);
  // One line at most (#694), so a session joining or leaving changes its text and not its height. The same button is kept from paint to
  // paint, so its focus survives while sessions come and go.
  const slot = view.slots.notPlaced;
  const words = notPlacedLine(notPlaced);
  if (words !== null) {
    const button = notPlacedButton();
    const asking = askingOf(notPlaced);
    lineTarget = notPlacedTarget(notPlaced, opened);
    if (button.textContent !== words) button.textContent = words;
    // Drawn each time: the kept line's hint is dropped while the line is off the page.
    hint(keyed(button, "not-placed"), [...asking.map((session) => deps.name(session)), "A press opens the next one's story"].join("\n"));
    if (button.parentElement !== slot) slot.replaceChildren(button);
  } else {
    lineTarget = null;
    slot.replaceChildren();
  }
  syncSide(view.slots);
  paintFootprint(view, spot);
  // The row hovered may leave the page in the same update that painted (the list and History are drawn after the sessions are read):
  // looked at again once that update is done.
  if (hoveredRow) queueMicrotask(() => rowGone() && paint());
}

// Reads which parts the shown project's paths touch (when they changed) and draws the badges and the footprint. Called when the sessions change and when the map draws.
export const refreshAgents = () => read().catch(failure("map_place"));
async function read() {
  const view = currentMap();
  if (!view) return;
  // One group per path (#559): every file of the shown project's turns within the cut, and each Running session's in-flight edit.
  const groups = placeGroups(shownSessions(view.project), Date.now());
  const key = JSON.stringify([view.project, view.state.commit, Object.keys(groups).sort()]);
  const fresh = key !== asked;
  if (fresh) {
    const found = await latest(invoke("map_place", { project: view.project, groups }));
    if (!found || currentMap() !== view) return;
    asked = key;
    placed = found;
  }
  paint();
  // A new answer reaches what else reads the placement: the story's "Show on map" and the sheet's "This session here".
  if (fresh) deps.placed();
}

// Wires the drawing: a map that draws gets its badges, and `list.ts` calls `refreshAgents` as the sessions change. The badge list closes
// on any pan, zoom or drag of the map, and is Esc's layer of its own before the sheet.
export function startMapAgents(given: AgentDeps) {
  deps = given;
  // A redraw replaces the plates: the open list moves to its part's new chip row at once, before the paint that follows.
  onDraw(() => {
    if (listOpen()) anchorList(chipRowOf(listPart ?? ""));
    void refreshAgents();
  });
  document.addEventListener("pointerdown", () => (pressedOver = listOpen() ? listPart : null), true);
  onWeek((view) => paintFootprint(view, spotOf(view, drawnSessions(view))));
  onCamera(closeBadgeList);
  onOverview(paint);
  badgeList().addEventListener("toggle", (event) => {
    if ((event as ToggleEvent).newState === "closed") listClosed();
  });
  registerLayer("badges", { open: listOpen, close: closeBadgeList });
}
