// The Map view (spec danielrispler/plotkeeper#306, ticket #309): a project's system map as plates on a quiet chart (Treatment C). Since #386
// it is the page's base: the page opens on the last viewed project's map, and the session list's headers switch it. The server reads the map from
// `origin`'s default branch, else the checkout, else a pending PR (#753), and keeps Daniel's positions (`server/src/map.rs`); `map-model.ts` holds the pure logic.
//
// Where the next tickets plug in, so they add to this file rather than reshape it:
// - `onPlate(fn)`: runs for each plate each time it is drawn, with the plate's slots: `fog` behind the name, `marks` at the
//   right of its foot (law marks sit there; a broken-law mark joins them), `chips` over it (the agents' avatars, light and file pixels, #1563).
//   A ticket fills a slot. What stands on a plate of the sessions carries `data-on-plate`, and that is all this file knows of it (#1561):
//   a button that has it keeps its own press, and a drag that starts on it moves the plate; who draws it keeps its focus across a redraw.
// - `onPlateClick(fn)`: a click on a plate that was not a drag, such as one that opens the part's sheet. A click on the empty map closes
//   the `drawer` and `sheet` layers (#445).
// - `onZone(fn)` and `onZoneClick(fn)` (spec #834): the same for a zone's closed plate, with its parts and the same slots, so a zone's
//   sheet and marks fill it from their own files. A part in a closed zone gets no plate, so no `onPlate`. `onZoneClick` runs too for a
//   press on an open zone's header, its frame carrying no slots. `openZone(id)` and `openZones()` (ticket #840) open a zone from elsewhere
//   and say which are open; a part in an open zone is a plate like any other.
// - `onDraw(fn)`: runs after each draw with the whole `MapView`, for what is not on a plate: the side area (`slots.notPlaced`,
//   `slots.sheet`, `slots.drawer`, `slots.runs`, shown by `syncSide`), the tray (`slots.tray`) and the banner (`slots.banner`).
// - `onLinks(fn)`: runs each time the links' lines are drawn or the focus redraws its own (a draw, a drag, a plate pointed at), with
//   their layer, so a light on lines (the plan's, #900) is put back on the new ones.
// - `registerLayer(name, layer)`: Esc's layers, `badges` (the list of a part's agents, #562), `drawer`, `popover` (#491), `brief`, `scrubbed`, `timeline` (#1087), `sheet` and `panel` (#385), peeled in that order; on the bare map Esc does nothing.
// - `setTimelineView(on)`: Timeline mode (spec #1085) shows one session's moment, so the view drops what is not that session's: fog, law
//   marks and a broken law's mark here, and, reading `view.timeline`, the tray, the runs and the agents. Open zones stay open.
// - `onCamera(fn)`: runs when the camera moves (a pan, a zoom, a reveal, or a brief borrowing it), so what floats over the map can close.
// - The left panel (`panel.ts`, #385) floats over the map's left; `revealParts` pans the camera so the parts in focus clear it and the sheet.
// - `MapState` (`types.ts`, `map.rs`) is the one payload; `currentMap()` gives the view as drawn. What stands on the free map and the draft
//   too reads `currentSurface()` and `onSurface(fn)` instead (`map-surface.ts`, #1562), which this file tells of each draw, move and zoom.
// - The camera (#383): the map area pans and zooms the world rather than scrolling it. Daniel's view is saved per project (`map_save_view`);
//   a PR brief borrows the camera with `lendCamera` and `giveCameraBack` shows Daniel's view again (`cameraRig` in `map-camera.ts`).

import { holdsFocus } from "./overlay-focus.js";
import { forgetWeek, hideMapRow, readWeek, refreshWeek } from "./map-week.js";
import { primary } from "./keys.js";
import { clearIntroductions, introduce } from "./introduce.js";
import { hasWords } from "./map-progress.js";
import { logStop, markMap } from "./stop-rules.js";
import { availability, confirmed, element, failure, held, hint, invoke, isUnavailable, keyed, listen, mark, messageOf, newest, pageStore, patch, pressable, statusLine, svg, text } from "./dom.js";
import { cameraRig, type CameraRig, type CanvasArea, firstCamera, fitCamera, offsetManualView, panTo, revealPan, zoomAt, zoomBand } from "./map-camera.js";
import { type Box, brokenParts, clickSlop, brokenText, counted, draftPrompt, dragMove, dragStart, effectiveTier, escapeMap, arrangeInside, resizeInside, drawnAs, flights, focusLines, frameSize, insideSpots, openSpots, openAt, own, points, plateSize, put, putAll, type Law, type Layer, type LayerName, type MapDoc, type MapLink, addressedSession, askedAddress, type Asked, startProject, switchProject, wasRemoved, parseMap, type Part, type Point, organicLayout, placement, plateTitle, type Size, type Sizes, actorSize, sizeOf, lineTag, markPoints, readingOrder, rimPoint, rolledLines, type Scrub, tagWord, type Tier, type Zone, zoneOf, type BriefNeeds, briefZones } from "./map-model.js";
import { copyButton } from "./copy-button.js";
import { askKeep, drawKeep, startKeep } from "./map-keep.js";
import { type DraftField, drawDraft, finishBuild, keepDraftEditor, startBuildStrip, forgetBar, startBuildBar, openingWords, replaceAsked } from "./map-draft.js";
import { askGit, checkoutWords, drawCommit } from "./map-finish.js";
import { BuildEdits, drawUnsaved } from "./map-unsaved.js";
import { drawEdits } from "./map-edits.js";
import { drawNewFiles } from "./map-place.js";
import { lawMap, mapLawDraft } from "./law-draft.js";
import { drawUpdate, updateLanded } from "./map-update.js";
import { currentSurface, firstShowsNow, showSurface, surfaceMoved, surfaceZoomed } from "./map-surface.js";
import { drawScan, mapCanvas, openScanDrawer, scanSpots, type PlacedRow, placedRows, replayScan, restorePlacements } from "./map-scan.js";
import { recheckSeen } from "./seen.js";
import { knownProjects, listedProjects, projectGone } from "./projects.js";
import { studio } from "./state.js";
import { showErrorToast, unsaved } from "./toast.js";
import type { Camera, MapDiff, MapDraft, MapScan, MapLayout, MapState, MapWeek, MapTag, ScanEdit, UserMap } from "./types.js";

export type LoadedMap = Extract<MapDoc, { ok: true }>;
// A plate with a height Daniel set (spec #1498) also has how many caption lines that height holds.
type PlateSize = Size & { lines?: number };
type PlateSizes = Readonly<Record<string, PlateSize>>;
/** What the view holds once a map loaded: its payload, the map as parsed, and every id's centre in the world. */
export type MapView = {
  project: string;
  state: MapState;
  week: MapWeek | null;
  doc: LoadedMap;
  positions: Record<string, Point>;
  sizes: PlateSizes;
  // The past commit this view shows read-only (no fog, no live agents, no CI), null when it shows now (ticket #313).
  scrub: Scrub | null;
  // Timeline mode is on (spec #1085): the view shows one session's moment, with no fog, laws, tray, runs or other sessions.
  timeline: boolean;
  // The Map diff drawn on today's map while a PR brief plays (#640), null when the map shows only now.
  diff: MapDiff | null;
  // Each part in a zone, by the zone's id (spec #834); a part in a closed zone is drawn as its zone, which holds its place in `positions`.
  zoneOf: Record<string, string>;
  // The zones drawn open (ticket #840), each a frame holding its parts, and each zone's parts' spots relative to its open frame's corner.
  open: Set<string>;
  inside: Record<string, Record<string, Point>>;
  // The links a playing PR brief draws exactly between their parts (spec #834, "PR briefs and the Map diff", `briefZones`).
  exact: ReadonlySet<string>;
  slots: { canvas: HTMLElement; side: HTMLElement; notPlaced: HTMLElement; tray: HTMLElement; runs: HTMLElement; sheet: HTMLElement; drawer: HTMLElement; banner: HTMLElement };
};
/**
 * Whether the view shows now (spec #1085): neither a past commit (`scrub`) nor Timeline mode's moment. Now's own layers (fog, a broken
 * law's mark, staleness bands, the plan's light, the tray, the runs, the other sessions) draw only then; a next mode joins here.
 */
export const showsNow = (view: Pick<MapView, "scrub" | "timeline">): boolean => !view.scrub && !view.timeline;
export type PlateContext = { view: MapView; part: Part; tier: Tier; plate: HTMLElement; fog: HTMLElement; marks: HTMLElement; chips: HTMLElement };
/** A zone's closed plate (spec #834), with the parts it holds and a part plate's slots. */
export type ZoneContext = { view: MapView; zone: Zone; parts: Part[]; plate: HTMLElement; fog: HTMLElement; marks: HTMLElement; chips: HTMLElement };
/** A press on a zone: on its closed plate, or on its open frame's header (`plate` is then the frame). */
export type ZonePress = { view: MapView; zone: Zone; parts: Part[]; plate: HTMLElement; open: boolean };

const plateHooks: ((context: PlateContext) => void)[] = [];
const clickHooks: ((context: PlateContext) => void)[] = [];
const drawHooks: ((view: MapView) => void)[] = [];
const layers: Partial<Record<LayerName, Layer>> = {};
// The free map's own: a press on a part, and its week as it is read or read again (`map-here.ts`).
const freePressHooks: ((part: string) => void)[] = [];
export const onFreePress = (hook: (part: string) => void) => void freePressHooks.push(hook);
const freeWeekHooks: (() => void)[] = [];
export const onFreeWeek = (hook: () => void) => void freeWeekHooks.push(hook);
export const onPlate = (hook: (context: PlateContext) => void) => void plateHooks.push(hook);
export const onPlateClick = (hook: (context: PlateContext) => void) => void clickHooks.push(hook);
const zoneHooks: ((context: ZoneContext) => void)[] = [];
const zoneClickHooks: ((press: ZonePress) => void)[] = [];
export const onZone = (hook: (context: ZoneContext) => void) => void zoneHooks.push(hook);
export const onZoneClick = (hook: (press: ZonePress) => void) => void zoneClickHooks.push(hook);
const landedHooks: ((project: string) => void)[] = [];
export const onMapLanded = (hook: (project: string) => void) => void landedHooks.push(hook);
const weekHooks: ((view: MapView) => void)[] = [];
export const onWeek = (hook: (view: MapView) => void) => void weekHooks.push(hook);
export const onDraw = (hook: (view: MapView) => void) => void drawHooks.push(hook);
// Runs once when a build goes live while the person reads part or zone `id` in its panel: the live sheet takes the panel's place, and the
// focus when the panel had it (`take`). The camera stays.
const readHooks: ((view: MapView, id: string, take: boolean) => void)[] = [];
export const onBuildRead = (hook: (view: MapView, id: string, take: boolean) => void) => void readHooks.push(hook);
const linkHooks: ((layer: Element, view: MapView) => void)[] = [];
export const onLinks = (hook: (layer: Element, view: MapView) => void) => void linkHooks.push(hook);
// Runs when a draw has no map to show (none yet, or a past commit's cannot be read), with the banner and the scrub still set.
const unreadHooks: ((banner: HTMLElement, scrub: Scrub | null) => void)[] = [];
export const onUnread = (hook: (banner: HTMLElement, scrub: Scrub | null) => void) => void unreadHooks.push(hook);
export const registerLayer = (name: LayerName, layer: Layer) => {
  layers[name] = layer;
};
const cameraHooks: (() => void)[] = [];
export const onCamera = (hook: () => void) => void cameraHooks.push(hook);

/** What `startMap` is given by `main.ts`, which owns what the Map view may not import. */
export type MapDeps = {
  // The project of the selected session, null with none.
  selectedProject: () => string | null;
  // Remove project (#381): takes a project off the saved list.
  removeProject: (path: string) => void;
  // Another project's map shows (#386): the list marks its header.
  shown: () => void;
  // The address's session (#879) is selected as a press on its row selects it, and the line for an ended one links to History.
  select: (id: string) => unknown;
  history: () => void;
};
let deps: MapDeps;
let project: string | null = null;
let loaded: MapState | null = null;
// Whether the first read of the shown project's map failed: the map's place then says so, with Try again, in place of "Reading the map…".
let unread = false;
let view: MapView | null = null;
let drawn = "";
// The same of what its parts show (`shownByParts`).
let drawnParts = "";
// The past commit shown instead of the default branch's map, in `project`; `openMap` of another project drops it.
let scrub: Scrub | null = null;
// Timeline mode is on (`setTimelineView`), read by each draw into `MapView.timeline`.
let timeline = false;
// The camera of `project`, made by the first draw of its map from its saved view; `openMap` of another project drops it.
let rig: CameraRig | null = null;
let surface: HTMLElement | null = null;
let scaleShown = 1;
let area: (CanvasArea & { panelHeight: number; lineHeight: number; headHeight: number }) | null = null;
let observing: ResizeObserver | null = null;
// The sheet's plate the camera last revealed, so a later draw does not pan Daniel's view back to it.
let revealed: string | null = null;
// The Map diff drawn on today's map (#640): set by a PR brief whose PR changed the map, for the whole brief; a scrub's past map draws without it.
let diff: MapDiff | null = null;
// What the playing brief lights (`setBrief`), null while none plays.
let lit: BriefNeeds | null = null;
// The plate pointed at (spec #834, "Focus"), whose own links are drawn exactly: kept across draws, so a draw under a still pointer keeps them.
let hovered: string | null = null;
// Selection lasts across redraws of one project. An undefined scope is the top level.
let selectionScope: string | undefined;
let selection = new Set<string>();
// The free scan of `project` while it has no map (#760): asked once per `openMap`, "asking" until it answers, null when it failed. Its
// skeleton is the one the person edited (#761), each edit's answer replacing it; `note` is why the last edit did not apply, and `edits`
// chains the edits, so each is sent with the skeleton the one before it left. Draft the map (#763) starts the drafting run (#762) from
// `scan.map` as the edits leave it; `refused` is why the server refused the last start. `draft` is the project's Map draft, asked with the
// scan and again on each `map-landed`, "asking" until it answers, null when there is none; `draftNote` is why the last press on it failed.
// `base` is the scan as it came, `placed` its loose files as placed for the person (#1092, "Placement") and `own` the person's own edits of
// the skeleton: a changed row replays all three in order (`replayScan`), so a placement and a merge or split each survive the other.
type Scanned = {
  project: string;
  base: MapScan | null;
  placed: PlacedRow[];
  own: ScanEdit[];
  scan: MapScan | "asking" | null | undefined;
  note: string | null;
  edits: Promise<void>;
  refused: string | null;
  starting: boolean;
  draft: MapDraft | "asking" | null;
  buildEdits: BuildEdits;
  draftNote: string | null;
  stopping: boolean;
  saving: boolean;
};
let scanned: Scanned | null = null;
const scanState = (project: string): Scanned => ({
  project, base: null, placed: [], own: [], scan: undefined, note: null, edits: Promise.resolve(), refused: null,
  starting: false, draft: "asking", buildEdits: new BuildEdits(), draftNote: null, stopping: false, saving: false,
});
let excludeFailed = false;
// The map a Restore wrote without its exclude entry, by project: the head says so, as after such a save.
const restoredUnexcluded = new Map<string, string>();
// The Map draft's answers, of which only the newest lands, so a slow read never draws over a later press's answer.
const latestDraft = newest();

/** The map is the page's base (#386): the body carries `map-open` from the start and never loses it. */
export const mapShown = () => document.body?.classList.contains("map-open") === true;
/** The project whose map shows; null before the saved list arrives, and on a fresh install. */
export const shownProject = () => project;
export const currentMap = (): MapView | null => view;
/** Whether a first map's scan or build screen shows, or the wait for the scan; null while the project, or its map, is still being read. */
export const firstMapShows = (): boolean | null => {
  if (project === null ? !started : loaded === null && !unread && !projectGone(project)) return null;
  return element("map-body").querySelector(".map-scan, .map-empty > .status-loading") !== null;
};
/** The shown project and its answer to automatic PR explanations (#1488), null while its map is being read; null with no project. */
export const shownAnswer = () => (project === null ? null : { project, name: name(project), consent: loaded?.pr_consent ?? null });
/** The name of part or actor `id` on `view`'s map: the id itself when neither has it, or with no map. */
export const nameIn = (view: MapView | null, id: string): string =>
  view?.doc.parts.find((part) => part.id === id)?.name ?? view?.doc.actors.find((actor) => actor.id === id)?.name ?? id;
export const currentScrub = (): Scrub | null => scrub;

/** Shows the map as of `to` read-only, or now again with null (the one setter of a scrub: `scrubTo` in `map-history.ts` calls it). */
export function setScrub(to: Scrub | null) {
  scrub = to;
  draw();
}

/** Timeline mode on or off (spec #1085, `timeline.ts`): the map drawn again with or without what is not the mode's session's moment. */
export function setTimelineView(on: boolean) {
  if (on === timeline) return;
  timeline = on;
  draw();
}

/**
 * What a playing PR brief draws on today's map (`map-brief.ts` sets it while the brief plays): its PR's Map diff, and what it lights, whose
 * zones open for it, unsaved, and whose links are drawn exactly (`briefZones`, spec #834). Null and null draw now alone again, with the
 * open set the brief found.
 */
export function setBrief(to: MapDiff | null, needs: BriefNeeds | null) {
  if (to === diff && JSON.stringify(needs) === JSON.stringify(lit)) return;
  [diff, lit] = [to, needs];
  draw();
}

// How many reads of a map were asked for, which tells the newest from one that is still on its way.
let asks = 0;

// A quiet writer may send no map-landed for minutes (#1264). Give a failed read one more
// chance within the same request, so a newer read still supersedes both attempts.
const readAgainOnFailure = <T>(read: () => Promise<T>) => read().catch(() => read());
const readDraft = (project: string) => readAgainOnFailure(() => invoke("map_draft", { project }));
// A map that appeared during the build ended it: the server says so once, on whichever read comes first. Only the project on screen hears it.
const appearedNotice = (path: string, draft: MapDraft | null | undefined) => {
  if (draft?.save?.state === "appeared" && path === project && mapShown()) showErrorToast("A map appeared in this project, so yours was not saved");
};

// Each project whose map is being read: how many reads are on their way, and whether something landed since they were asked.
const reads = new Map<string, { count: number; landed: boolean }>();
// Something landed in the project shown: its map is read again, once the reads on their way have answered. The last of several such events
// is the one that counts, and each read costs the server many gits (#1683).
function readLanded(path: string) {
  const now = reads.get(path);
  if (now) now.landed = true;
  else load(path, false).catch(failure("map"));
}
async function load(path: string, fetch: boolean): Promise<void> {
  const mine = reads.get(path) ?? { count: 0, landed: false };
  mine.count++;
  reads.set(path, mine);
  try {
    await read(path, fetch);
  } finally {
    if (!--mine.count) {
      reads.delete(path);
      if (mine.landed && path === project && mapShown() && !projectGone(path)) readLanded(path);
    }
  }
}

// What of a map's state no part shows: the check of what landed, in the map's row, and the open PRs, in the tray and the panels.
const shownByParts = ({ landed_check, ready, ...parts }: MapState) => parts;

// Reads the project's map; `fetch` asks `origin` first, within the server's cooldown. A reply for a project no longer shown is dropped, and so
// is one older than the newest, unless it holds a map and nothing of the project is on screen yet (#1685): the map then shows with the first
// answer, "No map yet" still waits for the newest, and no older answer undoes a press. A reply that changes nothing draws nothing.
async function read(path: string, fetch: boolean): Promise<void> {
  const pending = pendingViews.get(path);
  const writes = layoutWrites.get(path);
  const ask = ++asks;
  const { state, build } = await (writes ?? Promise.resolve()).then(async () => {
    const state = await readAgainOnFailure(() => invoke("map_state", { project: path, fetch }));
    // A checkout file can exist before the server has verified and backed up the build; a build on screen hears that a map appeared.
    const build = state.from === "checkout" || (scanned?.project === path && state.status !== "none") ? await readDraft(path) : null;
    appearedNotice(path, build);
    return { state, build };
  }).catch((e: unknown) => {
    // Only a map not yet shown has its place to say it; one on the screen stays, and the failure is logged.
    if (path === project && loaded === null) {
      unread = true;
      draw();
    }
    throw e;
  });
  const first = loaded === null && state.status === "loaded";
  if ((ask !== asks && !first) || path !== project || !mapShown()) return;
  if (writes !== layoutWrites.get(path)) return read(path, fetch);
  excludeFailed = (build?.save?.state === "saved" && state.source === build.map && build.save.exclude_failed) || (!!state.source && restoredUnexcluded.get(path) === state.source);
  if (state.from === "checkout" && (scanned?.project === path || build?.save?.state === "failed" || build?.save?.state === "saving")) {
    const asked = scanned?.project === path ? scanned : scanState(path);
    asked.buildEdits.receipt(build);
    asked.draft = build;
    scanned = asked;
  }
  // Where a checkout map stands in git (#1101) is asked with each read, so a commit made in a terminal shows on the next focus.
  if (state.status === "loaded" && state.from === "checkout" && !state.personal) askGit(path, draw);
  // The read can overlap a debounced save, including one acknowledged before this reply arrives.
  const recent = pendingViews.get(path) ?? pending;
  if (recent) state.user.view = recent;
  const key = JSON.stringify([state, build]);
  // A scan screen is kept too, so a focus that changes nothing never resets its panel's scroll (#760).
  if (key === drawn && (view || element("map-body").querySelector(".map-scan"))) return;
  drawn = key;
  const parts = JSON.stringify([shownByParts(state), build]);
  const sameParts = parts === drawnParts && view !== null && view.state === loaded && showsNow(view) && !view.diff;
  drawnParts = parts;
  if (sameParts && view) {
    // The parts stay as they are, with what the person did to them since; only what is drawn beside them is drawn again.
    const { landed_check: _, ...kept } = view.state;
    view.state = loaded = { ...kept, ready: state.ready, ...(state.landed_check && { landed_check: state.landed_check }) };
    runDrawHooks(view);
    weekHooks.forEach((hook) => view && hook(view));
    return;
  }
  loaded = state;
  draw();
}

// The last viewed project, which the page opens on (#386): a per-browser convenience, so a store that throws only loses it.
const lastViewed = pageStore("project");
// The page's address (#756, #879): `#project=<path>` and `#session=<id>`, read on load and on each `hashchange`; the fragment then leaves the
// address, so a reload opens on the last viewed project. The project waits for the saved list's first arrival, the session for the session
// list and the selection read on load (`listRead`), so that selection never draws over it.
let asked: Asked = { project: null, session: null };
let listed = false;
function takeAddress() {
  const now = askedAddress(location.hash);
  if (now.project === null && now.session === null) return;
  history.replaceState(null, "", location.pathname + location.search);
  asked = now;
  showEnded(false);
  applyAddress();
}
// A project the saved list holds opens; a live session is selected, its project's map with it, and any other shows the ended line.
function applyAddress() {
  if (started && asked.project !== null) {
    const path = asked.project;
    asked = { ...asked, project: null };
    if (knownProjects().includes(path)) openMap(path);
  }
  if (listed && asked.session !== null) {
    const session = addressedSession(asked.session, studio.listed);
    asked = { ...asked, session: null };
    if (session) deps.select(session.id);
    showEnded(session === null);
  }
}
/** The session list and the selection have been read on load (`main.ts`): the address's session is chosen now. */
export function listRead() {
  listed = true;
  applyAddress();
}
// "That session has ended", with History's link, in the map's head: an address's session that no live row matches.
function showEnded(shown: boolean) {
  const line = element("map-address");
  line.hidden = !shown;
  if (!shown) return line.replaceChildren();
  const history = pressable(text("button", "History", "quiet small"), null, () => deps.history());
  line.replaceChildren("That session has ended. ", hint(history, "Show the ended and cleared sessions"));
}

/** Shows `path`'s map. */
export function openMap(path: string | null) {
  const field = document.activeElement;
  if (field?.classList.contains("map-drafting-in") && field instanceof HTMLElement) field.blur();
  if (path !== project) {
    element("map-ready").hidden = true;
    // A PR brief and the pre-flight belong to the project they opened on; the next may have no map to draw, so they close here, not by a draw.
    clearIntroductions();
    switchProject(layers);
    selection.clear();
    area = null;
    [scrub, rig, revealed, diff, lit, hovered] = [null, null, null, null, null, null];
    // The ended line goes with a move from a shown project to another, not with the load's first project, which the saved list can
    // open after the address's session was read.
    if (project !== null) showEnded(false);
  }
  forgetWeek();
  project = path;
  loaded = null;
  unread = false;
  view = null;
  drawn = "";
  drawnParts = "";
  scanned = null;
  excludeFailed = false;
  pendingPress = null;
  // A store that throws keeps nothing: the page opens on the first project instead.
  if (path !== null) lastViewed.set(path);
  // The top bar names the project shown; Treatment C's large title on the map is not drawn, so the name is said once.
  element("bar-project").textContent = path === null ? "plotkeeper" : name(path);
  hint(element("bar-project"), path ?? "plotkeeper");
  deps.shown();
  recheckSeen();
  draw();
  // A gone folder has no map to read: its empty state says so, and nothing asks the server about it (#381).
  if (path !== null && !projectGone(path)) {
    logStop("map-open", path);
    load(path, true).catch(failure("map"));
  }
}

// The saved project list changed (#381): its first arrival opens the project the address asks for (#756), else the last viewed one, else
// the first the list shows (`startProject`),
// unless a selected session's already shows (#386); a fresh install's first project opens when it is added; a shown project that was
// removed gives way the same way, and one whose folder went or came back is drawn again. `saved` is the list before this change.
let started = false;
let saved: string[] = [];
export function projectsChanged() {
  const first = !started;
  started = true;
  const wanted = first ? asked.project : null;
  if (first) asked = { ...asked, project: null };
  const [before, now] = [saved, knownProjects()];
  saved = now;
  // A session selected before the list arrived has already shown its project's map.
  if (project === null) {
    const opening = startProject([wanted, lastViewed.get()], now, listedProjects());
    if (first || opening !== null) openMap(opening);
    return;
  }
  if (wasRemoved(project, before, now)) return openMap(startProject([], now, listedProjects()));
  if (projectGone(project) !== (element("map-body").querySelector(".map-gone") !== null)) openMap(project);
}

/** Reads the map again, for a change the view itself made (a tier, Clear fog); the payload decides whether it draws. */
export const reloadMap = () => (project === null ? Promise.resolve() : load(project, false));

/** Reads the shown map again and has a failed check of what landed run once more (#1685). */
export function checkLanded() {
  if (project !== null) load(project, true).catch(failure("map"));
}

export function resumeRuns() {
  void invoke("runs_resume").then(reloadMap).catch(failure("runs_resume", "error"));
}

// The gutter around the plates when the camera reveals or fits them: `--map-gutter` in tokens.css.
const mapGutter = 32;
// The room over the topmost plate, for the agents that stand on its edge (`--lift` in map-crew.css): at most 33 px of avatar with its "!"
// bubble, over a plate that grew for a second name line (#1591).
const mapHeadroom = 52;
// An empty map has no bounds to frame.
const unmoved: Camera = { scale: 1, x: 0, y: 0 };

// Puts the world where the camera shows it; `glide` eases there (a brief's framing, a fit, a reveal), a drag or a zoom follows at once.
function applyCamera(glide: boolean) {
  const world = surface?.firstElementChild as HTMLElement | null;
  if (!surface || !rig || !world) return;
  const { scale, x, y } = rig.shown();
  const band = zoomBand(scale, world.querySelector(".zone-frame") !== null);
  const previousBand = world.dataset.zoomBand;
  if (previousBand !== band) {
    world.dataset.zoomBand = band;
    const focused = document.activeElement as HTMLElement | null;
    if (focused && world.contains(focused) && !focused.checkVisibility()) {
      focused.closest(".plate, .zone-frame")?.querySelector<HTMLElement>(".plate-open")?.focus({ preventScroll: true });
    }
  }
  // Scaling across a threshold must reveal the text at its final size immediately.
  world.classList.toggle("glide", glide && previousBand === band && !matchMedia("(prefers-reduced-motion: reduce)").matches);
  world.style.transformOrigin = "0 0";
  world.style.transform = `translate(${x}px, ${y}px) scale(${scale})`;
  // The dot grid lies on the area and moves with the world.
  surface.style.setProperty("--cam-x", `${x}px`);
  surface.style.setProperty("--cam-y", `${y}px`);
  surface.style.setProperty("--cam-scale", String(scale));
  if (scale !== scaleShown) surfaceZoomed(surface);
  scaleShown = scale;
}

// Each project's view waiting to be saved, so a move on another project never cancels it.
const saving = new Map<string, ReturnType<typeof setTimeout>>();
// A quick switch back can read the old saved view while the new one is still being written.
const pendingViews = new Map<string, Camera>();
function saveCamera(path: string, to: Camera) {
  queueLayout(path, () => invoke("map_save_view", { project: path, view: to }).catch(failure("map_save_view")).finally(() => {
    if (pendingViews.get(path) === to) pendingViews.delete(path);
  }));
}
// Moves Daniel's view, unless a brief holds the camera, and saves it a moment after the last move (never for a past commit's map).
function moveCamera(to: Camera, glide: boolean, mode: "fitted" | "yours" = "yours") {
  if (!rig?.move(to, mode)) return;
  applyCamera(glide);
  cameraHooks.forEach((hook) => hook());
  rememberCamera(offsetManualView(rig.user(), area?.headHeight ?? 0));
}

function rememberCamera(to: Camera) {
  const path = project;
  if (path === null || view?.scrub) return;
  pendingViews.set(path, to);
  clearTimeout(saving.get(path));
  saving.set(path, setTimeout(() => {
    saving.delete(path);
    saveCamera(path, to);
  }, 400));
}

/** A PR brief's camera, shown while it plays (`map-brief.ts`); Daniel's view is kept as it was. */
export function lendCamera(camera: Camera) {
  rig?.lend(camera);
  arrangementControls();
  applyCamera(true);
  cameraHooks.forEach((hook) => hook());
}
/** Shows Daniel's view again, as the brief found it. */
export function giveCameraBack() {
  rig?.giveBack();
  arrangementControls();
  applyCamera(true);
}

/** The size drawn for `id` in `current`: an open zone's frame (ticket #840), else a plate's or an actor's (`sizeOf`). */
const drawnSize = (current: Pick<MapView, "sizes" | "open" | "inside">, id: string): Size => {
  const inside = current.open.has(id) ? current.inside[id] : undefined;
  return inside ? frameSize(inside, current.sizes) : sizeOf(current.sizes, id);
};

type Drawn = { slots: { canvas: HTMLElement } } & Pick<MapView, "positions" | "sizes" | "open" | "inside">;
// The scan and the build as drawn: standard plates, every zone open.
function drawnScan(canvas: HTMLElement): Drawn {
  const { at, inside } = scanSpots(canvas) ?? { at: {}, inside: {} };
  return { slots: { canvas }, positions: at, sizes: {}, open: new Set(Object.keys(inside)), inside };
}

// Use the drawn nodes, so a deleted part's saved spot and the children of a closed zone cannot enlarge Fit. Their sizes are the layout's:
// a plate's drawn height follows the zoom, which would make a second Fit differ from the first.
export function drawnBounds(current: Drawn, ids?: ReadonlySet<string>) {
  const nodes = current.slots.canvas.querySelectorAll<HTMLElement>(".plate, .zone-frame, .actor");
  const boxes = [...nodes].flatMap((node) => {
    const id = node.dataset.id;
    const at = id && own(current.positions, id);
    return at && (!ids || ids.has(id)) ? [{ ...at, ...drawnSize(current, id) }] : [];
  });
  return boxes.length ? boundsOf(boxes) : null;
}

function boundsOf(boxes: (Point & Size)[]) {
  return {
    x0: Math.min(...boxes.map((b) => b.x - b.w / 2)), y0: Math.min(...boxes.map((b) => b.y - b.h / 2)),
    x1: Math.max(...boxes.map((b) => b.x + b.w / 2)), y1: Math.max(...boxes.map((b) => b.y + b.h / 2)),
  };
}

// `box` in `canvas`, `over` px from its top, with room for the agents on its topmost part.
function framed(frame: typeof fitCamera, box: ReturnType<typeof boundsOf>, canvas: { w: number; h: number }, over = 0): Camera {
  const top = over + mapHeadroom - mapGutter;
  const fit = frame(box, { w: canvas.w, h: canvas.h - top }, mapGutter);
  return { ...fit, y: fit.y + top };
}

// How far the scan's box reaches down over `canvas`.
function scanBoxOver(canvas: HTMLElement) {
  const box = canvas.parentElement?.querySelector(".map-scan-box");
  return box ? box.getBoundingClientRect().bottom - canvas.getBoundingClientRect().top : 0;
}

function fittedCamera(current = view, first = false) {
  const canvas = current?.slots.canvas ?? surface;
  if (!canvas?.clientWidth || !canvas.clientHeight) return null;
  const box = drawnBounds(current ?? drawnScan(canvas));
  if (!box) return unmoved;
  return framed(first ? firstCamera : fitCamera, box, canvasSize(canvas), scanBoxOver(canvas));
}

/** `0` and the palette's Fit map: the whole map in the area. */
export function fitMap() {
  const fitted = mapShown() && fittedCamera();
  if (fitted) moveCamera(fitted, true, "fitted");
}

type Arrangement = NonNullable<MapDraft["layout"]> & { view: Camera };
const canvasSize = (canvas: HTMLElement) => ({ w: canvas.clientWidth, h: canvas.clientHeight });
const insidePairs = (inside: MapView["inside"]) => Object.fromEntries(Object.entries(inside).map(([id, spots]) => [id, pairs(spots)]));
const undoArrangements = new Map<string, { before: Arrangement; structure: string }>();
const arranging = new Set<string>();

// Membership and item identity determine whether a previous set of world positions can still be restored.
const structureOf = (current: MapView) => JSON.stringify([
  current.doc.parts.map(part => [part.id, own(current.zoneOf, part.id)]).sort(),
  current.doc.zones.map(zone => zone.id).sort(), current.doc.actors.map(actor => actor.id).sort(),
]);

function arrangementControls() {
  const current = view;
  const editable = current !== null && showsNow(current) && !diff && !lit && !rig?.lent();
  const undo = editable && undoArrangements.get(current.project);
  if (undo && undo.structure !== structureOf(current)) undoArrangements.delete(current.project);
  element("arrange-map-button").hidden = !editable;
  element("undo-arrangement-button").hidden = !editable || !undoArrangements.has(current.project);
}

// Commit before displaying the new layout. A refused command leaves both the previous camera and its Undo available.
function arrangeMap(undo: boolean) {
  const current = view;
  if (!current || !rig || !showsNow(current) || diff || lit || rig.lent() || arranging.has(current.project)
    || current.slots.canvas.matches(".moving, .resizing, .panning")) return;
  const path = current.project, { doc, sizes } = current;
  if (pendingEdits.has(path)) {
    arranging.add(path);
    void layoutWrites.get(path)?.then(() => {
      arranging.delete(path);
      if (view?.project === path) arrangeMap(undo);
    });
    return;
  }
  const structure = structureOf(current);
  const zones = doc.zones.map(({ id }) => ({ id, parts: zoneParts(current, id).map(part => part.id) }));
  const items = [...doc.parts, ...doc.actors];
  const ids = new Set([...items.filter(item => own(current.zoneOf, item.id) === undefined), ...zones].map(item => item.id));
  if (!ids.size) return;
  const previous = rig.user();
  const prior = { positions: pairs(Object.fromEntries(Object.entries(current.positions).filter(([id]) => ids.has(id)))), inside: insidePairs(current.inside), view: offsetManualView(previous, area?.headHeight ?? 0) };
  let next = undo ? undoArrangements.get(path)?.before : undefined;
  if (!undo) {
    const area = canvasSize(current.slots.canvas);
    if (!area.w || !area.h) return;
    const { save, inside } = organicLayout(items, doc.links, zones, current.open, area, sizes);
    // Fit the new frames, whose dimensions may differ from the ones still on screen.
    const boxes = Object.entries(save).map(([id, at]) => ({ ...at, ...drawnSize({ ...current, inside }, id) }));
    const fitted = framed(fitCamera, boundsOf(boxes), area);
    next = { positions: pairs(save), inside: insidePairs(inside), view: { ...fitted, mode: "fitted" } };
  }
  if (!next) return;
  const layout = next;
  // The batch supersedes a debounced camera. An already-sent camera write finishes first on the shared queue.
  const pending = saving.has(path) ? pendingViews.get(path) : undefined;
  clearTimeout(saving.get(path));
  saving.delete(path);
  pendingViews.delete(path);
  arranging.add(path);
  queueLayout(path, () => invoke("map_save_layout", { project: path, layout }).then(() => {
    if (undo) undoArrangements.delete(path);
    else undoArrangements.set(path, { before: prior, structure });
    if (project !== path || !loaded) return;
    applyLayout(loaded.user, layout);
    loaded.user.view = layout.view;
    if (rig?.user() === previous) rig.setUser(offsetManualView(layout.view, -(area?.headHeight ?? 0)));
    const restoreFocus = undo && document.activeElement === element("undo-arrangement-button");
    draw();
    cameraHooks.forEach(hook => hook());
    if (restoreFocus && !element("arrange-map-button").hidden) element("arrange-map-button").focus({ preventScroll: true });
  }).catch((e: unknown) => {
    unsaved("map_save_layout", "The new map layout was not saved.")(e);
    if (pending && !pendingViews.has(path)) {
      pendingViews.set(path, pending);
      saveCamera(path, pending);
    }
  }).finally(() => arranging.delete(path)));
}

/**
 * Esc in the Map view: the first open layer (a drawer, a brief, a scrubbed commit, Timeline mode, the sheet, the left panel); on the bare map, nothing.
 */
export const mapEscape = () => void escapeMap(layers);

const sideSlots = () => ({ side: element("map-side"), notPlaced: element("map-not-placed"), tray: element("map-tray"), runs: element("map-runs"), sheet: element("map-sheet"), drawer: element("map-drawer"), banner: element("map-banner") });

/** The side area shows while any of its slots holds something; the tray floats on its own (#385). */
export const syncSide = (slots: Omit<MapView["slots"], "canvas"> = view?.slots ?? sideSlots()) => {
  slots.side.hidden = ![slots.notPlaced, slots.runs, slots.sheet, slots.drawer].some((slot) => slot.childElementCount > 0);
  // When a part's or a zone's sheet opens, the camera pans just enough to show its plate whole beside it, once per plate, so a later draw
  // never pans Daniel's view back; positions are never written here.
  const shown = view && view.slots === slots ? view : null;
  // A sheet opened or closed: the lines show the selected plate's own (spec #834, "Focus").
  const lines = shown?.slots.canvas.querySelector(".map-links");
  if (shown && lines) refocus(lines, shown);
  const focus = shown ? sheetOn(slots.sheet) : null;
  if (focus === revealed) return;
  revealed = focus;
  if (focus !== null) revealParts([focus]);
};

// The band of the map area no card covers, in the area's coordinates: from the left panel's right edge to the sheet's (or the drawer's) left edge.
function clearBand(canvas: HTMLElement) {
  const area = canvas.getBoundingClientRect();
  const panel = element("map-panel");
  const card = canvas.parentElement?.querySelector(".map-drafting-panel:not([hidden])")
    ?? [element("map-sheet"), element("map-drawer")].find((slot) => slot.childElementCount > 0);
  const left = panel.hidden ? 0 : Math.max(0, panel.getBoundingClientRect().right - area.left);
  const right = card ? Math.min(area.width, card.getBoundingClientRect().left - area.left) : area.width;
  return { left, right };
}

/**
 * Pans just enough to show the parts `ids` whole in the band the left panel and the sheet leave (#383, #385). Only the camera moves: no position
 * is written, and a brief's camera is never moved.
 */
export function revealParts(ids: string[]) {
  if (view) revealOnCanvas(ids);
}

function revealOnCanvas(ids: string[]) {
  const shown = view;
  const canvas = shown?.slots.canvas ?? surface;
  if (!canvas?.clientWidth || !rig || rig.lent()) return;
  const bounds = shown
    ? drawnBounds(shown, new Set(ids.map((id) => drawnAs(shown.zoneOf, id, shown.open))))
    : drawnBounds(drawnScan(canvas), new Set(ids));
  if (!bounds) return;
  const to = revealPan(rig.user(), bounds.x0, bounds.x1, clearBand(canvas), mapGutter);
  if (to !== rig.user()) moveCamera(to, true);
}

const name = (path: string) => path.split("/").filter(Boolean).pop() ?? path;

// What the head says of a map not read from the default branch (#753), with its hint; null for the default branch's.
function fromWords(state: MapState): [string, string] | null {
  // A checkout map says where it stands in git (#1092, "After writing").
  if (state.status === "loaded" && state.from === "checkout") return checkoutWords(state, excludeFailed);
  if (state.from !== "pending-pr" || !state.pending) return null;
  const pr = `PR #${state.pending.number}`;
  return state.pending.closed
    ? ["Map not in the repo", `${pr} closed without merging, so this map is plotkeeper's copy only`]
    : [`Map waiting on ${pr}`, `The map you accepted, shown from plotkeeper's copy until ${pr} merges`];
}

// The head: where the map was read from, the ref for the default branch; the project's name is in the top bar (#386). Then a checkout map's
// Commit map (#1101), the free check's chip with its Place rows (#1102) and the check's problems (#753).
function drawHead(state: MapState | null) {
  drawUnsaved(project, reloadMap);
  const ref = element("map-ref");
  const from = state ? fromWords(state) : null;
  if (from) {
    [ref.textContent] = from;
    hint(ref, from[1]);
  } else {
    ref.textContent = state?.reference ? `${state.reference}${state.commit ? ` · ${state.commit.slice(0, 7)}` : ""}` : "";
    hint(ref, state?.note ?? "The branch this map was read from, as last fetched");
  }
  // An empty label still takes the head's gap (#1350).
  ref.hidden = !ref.textContent;
  const editableState = scrub ? null : state;
  drawCommit(element("map-commit"), editableState, draw, (committed) => {
    if (committed === project) load(committed, false).catch(failure("map"));
  });
  // The free check's chip and Place (#1102), while the map shows now; once Place them is done the map is read again.
  drawNewFiles(element("map-new-files"), element("map-place"), state, !scrub && !timeline, (placed) => {
    if (placed === project) load(placed, false).catch(failure("map"));
  });
  // Drifted parts and Update map (#1106): the chip, and the estimate or the run under the head.
  drawUpdate(element("map-drifted"), element("map-update"), state, !scrub && !timeline, (updated) => {
    if (updated === project) load(updated, false).catch(failure("map"));
  });
  drawProblems(state?.status === "loaded" ? state.problems : []);
  drawPending(editableState);
  // The edits kept over a default-branch map (#1103); once a press is over the map is read again.
  drawEdits(element("map-edits"), editableState, (done) => {
    if (done === project) load(done, false).catch(failure("map"));
  });
}

// The ⋯ menu's actions: the live map's while it shows now, the free map's (#1566), or none and no menu. An open menu whose actions become
// another map's closes.
let menuOf: "live" | "free" | null = null;
function drawMenu(state: MapState | null, free: boolean) {
  const menu = element("map-actions");
  const kind = free ? "free" : state?.status === "loaded" && !scrub && !timeline ? "live" : null;
  if (menuOf !== kind && menu.matches(":popover-open")) menu.hidePopover();
  menuOf = kind;
  element("map-more").hidden = kind === null;
  for (const id of ["map-adjust", "map-own-agent"]) element(id).hidden = kind !== "free";
  element("map-restore").hidden = kind !== "free" || state?.backup !== "set-aside";
  for (const id of ["keep-current-button", "map-start-over"]) element(id).hidden = kind !== "live";
  element("map-track").hidden = kind !== "live" || !state?.personal || !!state.ignored_by;
  const ignored = element("map-ignored");
  ignored.hidden = kind !== "live" || !state?.ignored_by;
  ignored.textContent = state?.ignored_by ? `Ignored by ${state.ignored_by}` : "";
  availability(element("map-start-over"), "Remove the checkout map and return to the scan",
    state?.from === "checkout" ? null : state?.from === "default-branch" ? "Your map is in Git: use Update map" : "Only a checkout map can start over");
  drawKeep(element("map-keep"), element("keep-current-button"), state?.project ?? project, kind === "live", state?.personal);
}

// The check's problems over a checkout map (#753): the count, the first three and a copy of them all. A draw with the same problems keeps the
// banner as it is, so its status is not announced again.
const problemsShown = 3;
function drawProblems(problems: string[]) {
  const box = element("map-problems");
  const key = JSON.stringify(problems);
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  box.hidden = problems.length === 0;
  if (!problems.length) return box.replaceChildren();
  const count = `system-map check found ${problems.length} ${problems.length === 1 ? "problem" : "problems"}`;
  const list = text("ul", "", "map-problems-list");
  list.append(...problems.slice(0, problemsShown).map((problem) => text("li", problem)));
  const more = problems.length > problemsShown ? [text("p", `and ${problems.length - problemsShown} more`, "map-problems-more")] : [];
  const copy = copyButton("Copy all the problems", "Copy every problem the check found, to give to your agent", () => `${count} in system-map.json:\n${problems.map((p) => `- ${p}`).join("\n")}`);
  const head = text("div", "", "map-problems-head");
  head.append(text("p", `${count}; the map is drawn as it reads`, "map-problems-title"), copy);
  box.replaceChildren(head, list, ...more);
}

// A press on a closed PR's map (#765): which is on its way, its words, and why the last one did not go through.
type PendingPress = { project: string; busy: "write" | "pr" | "discard" | null; note: string | null };
let pendingPress: PendingPress | null = null;

// The ways forward of a map whose draft PR closed unmerged (#753, story 28), under the head that says "Map not in the repo": Write to
// `<path>`, Open a draft PR again and Discard, each answered by reading the map again. A draw with nothing changed keeps the box as it is.
function drawPending(state: MapState | null) {
  const box = element("map-pending");
  const closed = state?.status === "loaded" && state.from === "pending-pr" && state.pending?.closed ? state.pending : null;
  const press = pendingPress?.project === state?.project ? pendingPress : null;
  const key = closed ? JSON.stringify([state?.project, closed, press]) : "";
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  box.hidden = !closed;
  if (!closed || !state) return box.replaceChildren();
  const asked = state.project;
  const busy = press?.busy ?? null;
  box.setAttribute("aria-busy", String(busy !== null));
  const waiting = busy ? "Wait until the press on its way is done" : null;
  const folder = closed.path.slice(0, closed.path.lastIndexOf("/")) || closed.path;
  const write = text("button", "", "btn small primary");
  write.append("Write system-map.json to ", Object.assign(text("span", folder, "map-drafting-path"), { translate: false }));
  pressable(write, null, () => {
    if (!isUnavailable(write)) pressPending(asked, "write", () => writeFile(asked));
  });
  write.dataset.key = "pending write";
  availability(write, `Write ${closed.path} into your checkout, uncommitted, and drop plotkeeper's copy`, waiting);
  const pr = pressable(text("button", busy === "pr" ? openingWords : "Open a draft PR", "btn small"), null, () => {
    if (!isUnavailable(pr)) pressPending(asked, "pr", () => invoke("map_pending_pr", { project: asked }));
  });
  pr.dataset.key = "pending pr";
  availability(pr, "Open a new draft PR with this map on a new branch, writing nothing to your checkout", waiting ?? closed.pr_muted);
  const discard = pressable(text("button", "Discard", "btn small"), null, async () => {
    if (isUnavailable(discard)) return;
    const lost = "plotkeeper's copy of the map is deleted, and this repository has no map again: the scan returns, to draft one anew. The closed PR stays on GitHub.";
    if (await confirmed({ heading: "Discard the accepted map?", lost, verb: "Discard map" })) pressPending(asked, "discard", () => invoke("map_pending_discard", { project: asked }));
  });
  discard.dataset.key = "pending discard";
  availability(discard, "Delete plotkeeper's copy of this map", waiting);
  const line = text("p", `PR #${closed.number} closed without merging, so this map is only plotkeeper's copy. Keep it in your checkout, open a new draft PR, or discard it.`, "map-pending-line");
  const actions = text("div", "", "map-pending-actions");
  actions.setAttribute("role", "group");
  actions.setAttribute("aria-label", "What to do with the map");
  actions.dataset.key = "pending actions";
  actions.append(write, pr, discard);
  const shown: HTMLElement[] = [line, actions];
  if (press?.note) {
    const note = text("p", `That did not go through: ${press.note}. Try it again.`, "map-scan-why");
    note.setAttribute("role", "status");
    shown.push(note);
  }
  // The box is patched, so the button pressed keeps the focus through its press; another project's box starts anew, as its presses do.
  if (box.dataset.project !== asked) box.replaceChildren();
  box.dataset.project = asked;
  patch(box, shown);
}

// Runs one press on a closed PR's map, one at a time; once it is done the map is read again, which draws what it left.
function pressPending(asked: string, busy: NonNullable<PendingPress["busy"]>, run: () => Promise<unknown>) {
  if (pendingPress?.project === asked && pendingPress.busy) return;
  const press: PendingPress = { project: asked, busy, note: null };
  pendingPress = press;
  draw();
  void run().then(
    (done) => {
      press.busy = null;
      // A closed PR's Write or new draft PR puts the map in place as Accept does (#766); Discard does not, nor a Write whose replace
      // question got a no (`writeFile` says false).
      if (busy !== "discard" && done !== false) askKeep(asked);
    },
    (why: unknown) => {
      failure(`map_pending_${busy}`)(why);
      [press.busy, press.note] = [null, messageOf(why)];
    },
  ).then(() => {
    if (pendingPress !== press || asked !== project) return;
    draw();
    load(asked, false).catch(failure("map"));
  });
}

const lawWords = (law: Law) => `${law.backing === "check" ? "Backed by a check" : "On trust"}: ${law.text}`;

/** A law's mark: a swatch by its backing, named and hinted by what it says; `key` tells this one from the same law's mark elsewhere. */
export const lawMark = (law: Law, key: string) => mark(keyed(text("span", "", `law-mark ${law.backing}`), key), lawWords(law));

/** A law's row in a sheet's Laws, the part's or the zone's: its mark, keyed by `key`, and its text. */
export function sheetLawRow(law: Law, key: string): HTMLElement {
  const row = text("li", "", "sheet-law");
  row.dataset.law = law.id;
  row.append(lawMark(law, key), text("span", law.text, "sheet-law-text"));
  return row;
}

/** The one coarse mark of a part whose backing test failed on main; it names no law. */
export const brokenMark = (part: string) => mark(keyed(text("span", "", "law-broken"), `broken-${part}`), brokenText);

/** A link's law mark, a diamond at `at` on the line of `ids`, named and hinted as a law's mark is. */
export function linkMark(ids: string[], law: Law, at: Point): SVGElement {
  const diamond = svg("rect", { class: `link-mark ${law.backing}`, width: "7", height: "7", x: "-3.5", y: "-3.5", transform: `translate(${at.x} ${at.y}) rotate(45)` });
  diamond.setAttribute("data-key", `link-mark-${ids.join(" ")}-${law.id}`);
  return mark(diamond, lawWords(law));
}

// Only an empty checkout gets a scan. An unreadable file is shown directly unless a failed build is already being shown.
function scanFor(state: MapState | null): MapScan | "asking" | null {
  if (state?.status !== "none" || project === null || projectGone(project)) return null;
  const asked = scanned?.project === project ? scanned : scanState(project);
  scanned = asked;
  if (asked.scan === undefined) {
    asked.scan = "asking";
    settleDraft(asked, "map_draft", readDraft(asked.project));
    const done = (scan: MapScan | null) => {
      asked.scan = scan;
      // Every loose folder is placed at once by the scan's rule, so the skeleton has no loose file left to ask about.
      if (scan) {
        asked.base = scan;
        asked.placed = placedRows(scan.placements);
        asked.own = scan.choices.own;
        const dropped = restorePlacements(asked.placed, scan.choices.placed, placedTargets(asked));
        if (asked.placed.length || asked.own.length || dropped) replay(asked, dropped);
      }
      if (scanned === asked && mapShown()) draw();
    };
    readAgainOnFailure(() => invoke("map_scan", { project: asked.project })).then(done, (why: unknown) => {
      failure("map_scan")(why);
      done(null);
    });
  }
  return asked.scan;
}

// Only overrides are saved. A new scan supplies today's defaults and files for each folder.
function saveChoices(asked: Scanned, own = asked.own) {
  const placed = Object.fromEntries(asked.placed.filter((row) => row.choice !== row.place).map((row) => [row.folder, row.choice]));
  return invoke("map_scan_save", { project: asked.project, choices: { placed, own } });
}

// Sends `edit` of the held skeleton to the server, after any edit still on its way, and draws its answer: the plates and lines again, the
// panel kept (#761). An edit that fails keeps the skeleton and says why; one that applies is kept among the person's own, for a replay.
function editScan(edit: ScanEdit) {
  const asked = scanned;
  if (!asked) return;
  asked.edits = asked.edits.then(async () => {
    const now = asked.scan;
    if (!now || now === "asking") return;
    // While the server works the edit out, the screen says it is busy.
    const busy = element("map-body").querySelector(".map-scan");
    busy?.setAttribute("aria-busy", "true");
    try {
      const scan = await invoke("map_scan_edit", { project: asked.project, map: now.map, edit });
      const own = [...asked.own, edit];
      await saveChoices(asked, own);
      [asked.scan, asked.own] = [scan, own];
      asked.note = null;
    } catch (why) {
      failure("map_scan_edit")(why);
      asked.note = messageOf(why);
    }
    busy?.removeAttribute("aria-busy");
    if (scanned === asked && mapShown()) draw();
  });
}

// The skeleton again from the scan as it came, after any edit still on its way: the rows as placed, then the person's own edits; one of
// theirs that no longer applies is dropped, and the first edit that failed says why.
function replay(asked: Scanned, dropped: string | null, change?: { rows: PlacedRow[]; choice: string }) {
  asked.edits = asked.edits.then(async () => {
    const base = asked.base;
    if (!base) return;
    const busy = element("map-body").querySelector(".map-scan");
    busy?.setAttribute("aria-busy", "true");
    try {
      // Persist the choice before the potentially long sequence of edits it triggers.
      if (change) {
        const before = change.rows.map((row) => row.choice);
        for (const row of change.rows) row.choice = change.choice;
        try {
          await saveChoices(asked);
        } catch (why) {
          change.rows.forEach((row, i) => (row.choice = before[i] ?? row.choice));
          throw why;
        }
      }
      // The replay edits only a supplied skeleton in memory, so a lost reply is safe to retry.
      const { scan, kept, failed } = await replayScan(base, asked.placed, asked.own, (map, edit) =>
        readAgainOnFailure(() => invoke("map_scan_edit", { project: asked.project, map, edit })));
      if (failed) failure("map_scan_edit")(failed);
      const pruned = dropped || kept.length !== asked.own.length;
      [asked.scan, asked.own, asked.note] = [scan, kept, dropped ?? failed];
      if (pruned) await saveChoices(asked).catch(failure("map_scan_save", "error"));
    } catch (why) {
      asked.note = messageOf(why);
    } finally {
      busy?.removeAttribute("aria-busy");
      if (scanned === asked && mapShown()) draw();
    }
  });
}

// A placed row of loose files, by its folder, moved to `choice` ("off", "new", a part's id, or a copy's "keep"): the skeleton is replayed.
function choosePlaced(folder: string, choice: string) {
  const asked = scanned;
  const row = asked?.placed.find((each) => each.folder === folder);
  if (asked && row) replay(asked, null, { rows: [row], choice });
}

// Make parts from these folders (#1403): the rows of the folders the scan did not recognise go to Its own part together, so one replay from
// the scan as it came makes the parts before anything ignores the folders, and the choices saved bring them back after a reload.
function makeParts() {
  const asked = scanned;
  const folders = new Set(asked?.base?.unrecognised.map((each) => each.folder));
  const rows = asked?.placed.filter((row) => folders.has(row.folder)) ?? [];
  if (asked && rows.length) replay(asked, null, { rows, choice: "new" });
}

// The parts a placed row may go into: the scan's own, which stand when the placements replay, before the person's edits.
const placedTargets = (asked: Scanned | null): string[] => {
  const doc = asked?.base ? parseMap(asked.base.map) : null;
  return doc?.ok ? doc.parts.map((part) => part.id) : [];
};

// The week of the free map that shows, null until it is read.
let freeWeek: MapWeek | null = null;
/** What the free map knows of its parts beside their text: each one's number of files, the week, and the languages with no reader; null while no scan is held. */
export const freeFacts = () => (scanned?.scan && scanned.scan !== "asking" ? { files: scanned.scan.files, week: freeWeek, unread: scanned.scan.unread_languages } : null);
// The press's part is brought clear of the panel its hook opened over the map's right.
const freeActs = {
  open: (part: string) => {
    freePressHooks.forEach((hook) => hook(part));
    revealOnCanvas([part]);
  },
  week: (answer: MapWeek | null) => {
    freeWeek = answer;
    freeWeekHooks.forEach((hook) => hook());
  },
};

// The Map draft of a project that may hold one, once `scanFor` asked it.
function draftFor(state: MapState | null) {
  const draft = scanned?.project === project ? scanned.draft : null;
  if (!draft || draft === "asking") return state?.status === "none" ? draft : null;
  if (draft.save?.state === "saved" || draft.save?.state === "appeared") return null;
  if (state?.status === "none" || (state?.from === "checkout" && (draft.save?.state === "failed" || draft.save?.state === "saving"))) return draft;
  return null;
}

// Draws `request`'s Map draft when it is the newest asked and its project still shows; a first read that failed leaves the scan. Why a press
// failed shows beside the buttons until a press goes through: a read the page makes on its own, after a group lands, neither sets nor
// clears it, and a press that goes through clears it even when such a read, asked after it, is the answer drawn (the server tells of the
// change before it answers).
function settleDraft(asked: Scanned, command: string, request: Promise<MapDraft | null | undefined>) {
  const pressed = command !== "map_draft";
  const drawn = () => {
    if (scanned === asked && mapShown()) draw();
  };
  if (pressed) {
    request.then(
      () => {
        if (asked.draftNote === null) return;
        asked.draftNote = null;
        drawn();
      },
      () => {},
    );
  }
  latestDraft(request).then(
    (draft) => {
      // A newer read answered first; Stop's and Retry's busy words still go now that their press is over.
      if (draft === undefined) {
        if (pressed) drawn();
        return;
      }
      asked.buildEdits.receipt(draft);
      asked.draft = draft;
      appearedNotice(asked.project, draft);
      if ((draft?.save?.state === "saved" || draft?.save?.state === "appeared") && scanned === asked && mapShown()) {
        load(asked.project, false).catch(failure("map"));
      } else drawn();
    },
    (why: unknown) => {
      if (command === "map_draft_edit") return; // Held locally, never sent to the log.
      failure(command)(why);
      if (asked.draft === "asking") asked.draft = null;
      else if (pressed) asked.draftNote = messageOf(why);
      drawn();
    },
  );
}

// Draft the map (#763): after any edit still on its way, the drafting run starts from the skeleton it left; the answer is the Map draft.
function startDraft() {
  const asked = scanned;
  if (!asked || asked.starting) return;
  asked.starting = true;
  const start = performance.now();
  markMap("build", asked.project, start);
  startBuildBar(asked.project, start);
  asked.edits = asked.edits.then(async () => {
    const now = asked.scan;
    if (now && now !== "asking") {
      const busy = element("map-body").querySelector(".map-scan");
      busy?.setAttribute("aria-busy", "true");
      try {
        const canvas = scanned === asked && busy?.querySelector<HTMLElement>(".map-canvas");
        const spots = canvas && scanSpots(canvas);
        const layout = spots ? { positions: pairs(spots.save), inside: insidePairs(spots.inside) } : undefined;
        const draft = await latestDraft(invoke("map_draft_start", { project: asked.project, skeleton: now.map, ...(layout && { layout }) }));
        if (draft !== undefined) asked.draft = draft;
        asked.refused = null;
      } catch (why) {
        markMap("cancel", asked.project);
        failure("map_draft_start")(why);
        asked.refused = messageOf(why);
      }
      busy?.removeAttribute("aria-busy");
    }
    asked.starting = false;
    if (scanned === asked && mapShown()) draw();
  });
}

// The Map draft's presses (#763), each answered with the Map draft as it then stands; Stop before the first group returns to the scan.
function draftActs(asked: Scanned) {
  const { project } = asked;
  return {
    reveal: (id: string) => revealOnCanvas([id]),
    edit: (target: Part | Zone, field: DraftField, value: string, before: string) => {
      const { buildEdits } = asked;
      const part = target.id;
      const edit = { project, part, name: target.name, paths: "paths" in target ? target.paths : null, field, value, before };
      // Register draft requests in order with the other reads. Late writes
      // never settle as a new draft or displace a newer map-landed event.
      const request = asked.edits.then(async () => {
        if (!buildEdits.finished) {
          try {
            return await invoke("map_draft_edit", { project, part, [field]: value });
          } catch (why) {
            if (messageOf(why) !== "There is no Map draft") throw why;
          }
        }
        await buildEdits.late(edit, reloadMap);
        return undefined;
      });
      asked.edits = request.then(() => {}, why => buildEdits.hold(edit, messageOf(why)));
      if (!buildEdits.finished) settleDraft(asked, "map_draft_edit", request);
    },
    retrySave: () => {
      if (asked.saving) return;
      asked.saving = true;
      draw();
      const request = invoke("map_draft_retry_save", { project }).finally(() => {
        asked.saving = false;
      });
      settleDraft(asked, "map_draft_retry_save", request);
    },
    saving: asked.saving,
    retry: (group: number) => settleDraft(asked, "map_draft_retry", invoke("map_draft_retry", { project, group })),
    undo: (part: string) => settleDraft(asked, "map_draft_undo", invoke("map_draft_undo", { project, part })),
    keep: (part: string) => settleDraft(asked, "map_draft_keep", invoke("map_draft_keep", { project, part })),
    stopping: asked.stopping,
    stop: async () => {
      if (asked.stopping) return;
      asked.stopping = true;
      draw();
      await asked.edits;
      const request = invoke("map_draft_stop", { project }).then((draft) => {
        if (!draft) markMap("cancel", project);
        forgetBar(`draft ${project}`);
        return draft;
      }).finally(() => {
        asked.stopping = false;
      });
      settleDraft(asked, "map_draft_stop", request);
    },
    note: asked.draftNote,
  };
}

// A closed PR can still write its map after confirming replacement of an unreadable file.
async function writeFile(project: string): Promise<boolean> {
  const send = (replace?: string) => invoke("map_pending_write", { project, ...(replace ? { replace } : {}) });
  let reply = await send();
  while (reply.kind === "replace") {
    if (!(await replaceAsked(reply.problem))) return false;
    reply = await send(reply.seen);
  }
  return true;
}

// Where `plotkeeper install` is explained.
const installDocs = "https://github.com/danielrispler/plotkeeper/blob/main/docs/studio/plugin.md";

// The empty states: a fresh install, a gone folder, a folder in no git repository, a project with no map, one whose file does not read, and the
// wait for the first read.
function drawEmpty(body: HTMLElement, state: MapState | null) {
  const box = text("div", "", "map-empty");
  if (project !== null && projectGone(project)) {
    // A saved project whose folder was moved or deleted (#381): never an error, and Remove project is here.
    const gone = project;
    box.classList.add("map-gone");
    const remove = pressable(text("button", "Remove project", "btn"), null, () => deps.removeProject(gone));
    hint(remove, "Take this project off the list; its sessions stay in History");
    box.append(text("p", "This folder is gone", "map-empty-title"), statusLine("empty", `${gone} was moved or deleted. Its ended sessions stay in History`), remove);
  } else if (project === null) {
    // A fresh install (#386): one calm line, and the way to record the agents started in a terminal.
    const install = text("a", "How to install plotkeeper", "map-install");
    install.setAttribute("href", installDocs);
    install.setAttribute("target", "_blank");
    install.setAttribute("rel", "noreferrer");
    hint(install, "How to record the agents you start in your terminals: plotkeeper install");
    box.classList.add("map-fresh");
    // Each empty screen says what will appear there (#526), whatever the Explanations switch says.
    box.append(
      text("p", "Run your agent in a repository; it appears here", "map-empty-title"),
      statusLine("empty", "plotkeeper follows each agent session and maps what it changes. Folders under /tmp aren't projects"),
      install,
    );
  } else if (state === null) {
    const again = () => {
      unread = false;
      draw();
      if (project !== null) load(project, true).catch(failure("map"));
    };
    box.append(unread ? statusLine("error", "The map could not be read.", again) : statusLine("loading", "Reading the map…"));
  } else if (scanFor(state) === "asking" || (state.status === "none" && draftFor(state) === "asking")) {
    box.append(statusLine("loading", "Scanning this repository's folders…"));
  } else if (state.status === "not-git") {
    // Nothing to read or draft (#753): no prompt and no button.
    box.append(text("p", "Not a git repository: no map", "map-empty-title"), statusLine("empty", `${state.project} is not in a git repository, so it has no map to read or draft`));
  } else if (state.status === "unreadable") {
    box.append(text("p", "This map does not read", "map-empty-title"), statusLine("empty", state.note ?? ""));
  } else {
    const where = state.reference ?? "the default branch";
    box.append(
      text("p", "No map yet", "map-empty-title"),
      statusLine("empty", `${name(state.project)} has no system-map.json on ${where}`),
      statusLine("empty", "A map names your parts and their rules; changes light them up"),
    );
    // The page starts no session: the prompt is shown to give to one in the project, with the brief's copy icon beside it (#669).
    const draft = text("div", "", "map-draft-row");
    draft.append(text("pre", draftPrompt, "map-draft"), copyButton("Copy the prompt", "Copy this prompt, to paste into a session in the project", () => draftPrompt));
    box.append(statusLine("empty", "To draft one, give this to a session in the project:"), draft);
  }
  body.replaceChildren(box);
}


// The plate whose sheet is in `slot`: a part's, or a zone's (whose card holds its parts' buttons, each with its `data-part`).
function sheetOn(slot: HTMLElement): string | null {
  const card = slot.querySelector<HTMLElement>("[data-part], [data-zone]");
  return card?.dataset.part ?? card?.dataset.zone ?? null;
}

// The plate whose own links are drawn exactly: the one pointed at, else the selected one, whose sheet is open.
const focusOf = (current: MapView): string | null => hovered ?? sheetOn(current.slots.sheet);

/**
 * The links as lines from rim to rim (spec #473), every part end drawn as its zone (spec #834, "Lines"): one line per pair of ends drawn,
 * holding all its links' ids in `data-link`, space-separated, and the laws on any of them as marks about its middle, 10px apart. `data-from`
 * is the end it is drawn from, and `data-mark` its ends as a Ratify row names a line (#643). While a plate is in `focus` its own links are
 * drawn too, each alone and brighter, its `data-from` and `data-mark` its parts', and every other line dims. A playing brief's links are drawn
 * exactly as well (`exactNodes`). A law on a link inside one zone, which has no line at rest, is marked on that link's focus or exact line.
 * The marks go over every line.
 */
export function drawLinks(layer: Element, view: MapView, focus: string | null = focusOf(view)) {
  const lines: Element[] = [];
  const marks: Element[] = [];
  for (const line of rolledLines(view.doc.links, view.zoneOf)) {
    const at = rims(view, line.from, line.to);
    if (!at) continue;
    // A Map diff's new line is bright and thick, its removed one dashed (#640); a line on both sides keeps the plain stroke.
    const tag = lineTag(view.diff, line.from, line.to);
    const looks = `link${tag ? ` d-${tag}` : ""}${focus === null ? "" : " dim"}`;
    lines.push(svg("line", { class: looks, "data-link": line.ids.join(" "), "data-mark": markOf(line.from, line.to), "data-from": line.from, ...ends(at) }));
    marks.push(...lawMarks(view, line.ids, view.doc.laws.filter((law) => line.ids.includes(law.on)), at));
  }
  const [exact, focused] = [exactNodes(view), focusNodes(view, focus)];
  layer.setAttribute("data-focus", focus ?? "");
  layer.replaceChildren(...lines, ...exact.lines, ...focused.lines, ...marks, ...exact.marks, ...focused.marks);
  focusLinkLaws(layer, focused.lines);
  linkHooks.forEach((hook) => hook(layer, view));
}

// The diamonds of `laws` about the middle of the line `at` holding links `ids`, 10px apart, each with an added law's ring under it, in
// class `extra` too when one is given.
function lawMarks(view: MapView, ids: string[], laws: Law[], at: { a: Point; b: Point }, extra?: string): Element[] {
  const points = markPoints(at.a, at.b, laws.length);
  return laws.flatMap((law, i) => {
    const point = points[i];
    if (!point) return [];
    const lawTag = own(view.diff?.laws, law.id);
    const ring = lawTag === "added" ? [svg("rect", { class: `link-ring${extra ? ` ${extra}` : ""}`, width: "13", height: "13", x: "-6.5", y: "-6.5", transform: `translate(${point.x} ${point.y}) rotate(45)` })] : [];
    const diamond = linkMark(ids, law, point);
    diamond.setAttribute("data-mark", `law:${law.id}`);
    diamond.setAttribute("data-law-link", law.on);
    if (lawTag) diamond.classList.add(`d-${lawTag}`);
    if (extra) diamond.classList.add(extra);
    return [...ring, diamond];
  });
}

// One link drawn alone between the ends drawn `from` and `to`, with its own id, its first end's `data-from` and its part-keyed `data-mark`,
// in class `looks`; a link inside one zone carries its laws' diamonds, in class `marks` too, as it has no line at rest that would.
function linkAlone(view: MapView, link: MapLink, from: string, to: string, looks: string, marks?: string): { lines: Element[]; marks: Element[] } {
  const at = from === to ? null : rims(view, from, to);
  if (!at) return { lines: [], marks: [] };
  const zone = view.zoneOf[link.from];
  const laws = zone !== undefined && zone === view.zoneOf[link.to] ? view.doc.laws.filter((law) => law.on === link.id) : [];
  return {
    lines: [svg("line", { class: looks, "data-link": link.id, "data-mark": markOf(link.from, link.to), "data-from": link.from, ...ends(at) })],
    marks: lawMarks(view, [link.id], laws, at, marks),
  };
}
const gathered = (each: { lines: Element[]; marks: Element[] }[]) => ({ lines: each.flatMap((one) => one.lines), marks: each.flatMap((one) => one.marks) });

// The links a playing brief draws exactly, each a line of its own between its parts with its own id, its first end's `data-from`, the Map
// diff's tag and its part-keyed `data-mark`, so the brief's light, the diff's line marks and Ratify's rows find it. A link with no end in a
// zone is its line at rest already; a part in a zone still closed is drawn as its zone. Like a focus line it stays bright (`style.css`).
function exactNodes(view: MapView) {
  return gathered(view.doc.links.flatMap((link) => {
    if (!drawnExactly(view, link)) return [];
    const tag = lineTag(view.diff, link.from, link.to);
    return [linkAlone(view, link, drawnAs(view.zoneOf, link.from, view.open), drawnAs(view.zoneOf, link.to, view.open), `link exact${tag ? ` d-${tag}` : ""}`, "exact")];
  }));
}

const drawnExactly = (view: MapView, link: MapLink) => view.exact.has(link.id) && (link.from in view.zoneOf || link.to in view.zoneOf);

// Where a line between the plates of `from` and `to` runs, rim to rim; null while either has no spot.
function rims(view: MapView, from: string, to: string) {
  const [p, q] = [view.positions[from], view.positions[to]];
  return p && q ? { a: rimPoint(p, drawnSize(view, from), q), b: rimPoint(q, drawnSize(view, to), p) } : null;
}
const ends = ({ a, b }: { a: Point; b: Point }) => ({ x1: String(a.x), y1: String(a.y), x2: String(b.x), y2: String(b.y) });
const markOf = (from: string, to: string) => `line:${[from, to].sort().join("|")}`;

// The focused plate's own links, each a line of its own; its marks are in class `focus` too, so a refocus takes them with the lines. A link
// a playing brief draws exactly keeps its laws' diamonds on that line only.
function focusNodes(view: MapView, focus: string | null) {
  return gathered(focusLines(view.doc.links, view.zoneOf, focus, view.open).map(({ link, from, to }) => {
    const drawn = linkAlone(view, link, from, to, "link focus", "focus");
    return drawnExactly(view, link) ? { lines: drawn.lines, marks: [] } : drawn;
  }));
}

// A link's rolled diamond stays in place while a plate's hover or focus draws its link at full strength.
function focusLinkLaws(layer: Element, lines: Element[]) {
  const links = new Set(lines.map((line) => line.getAttribute("data-link")));
  for (const mark of layer.querySelectorAll(".link-mark")) {
    mark.classList.toggle("link-law-focus", links.has(mark.getAttribute("data-law-link")));
  }
}

// The focus moved (a plate pointed at or left, a sheet opened or closed): only the focus lines and their marks are drawn again and the rest
// dim or brighten, so the other lines and law marks stay the same nodes and a mark's open hint stays with it.
function refocus(layer: Element, view: MapView) {
  const focus = focusOf(view);
  if (layer.getAttribute("data-focus") === (focus ?? "")) return;
  layer.querySelectorAll(".focus").forEach((node) => node.remove());
  layer.querySelectorAll(".link:not(.exact)").forEach((line) => line.classList.toggle("dim", focus !== null));
  const focused = focusNodes(view, focus);
  const marks = layer.querySelector(".link-mark, .link-ring");
  for (const line of focused.lines) layer.insertBefore(line, marks);
  layer.append(...focused.marks);
  focusLinkLaws(layer, focused.lines);
  layer.setAttribute("data-focus", focus ?? "");
  linkHooks.forEach((hook) => hook(layer, view));
}

// Pointing at a plate, or the keyboard on it, draws its own links exactly (spec #834, "Focus"); leaving it draws the lines at rest.
function pointable(node: HTMLElement, id: string, current: MapView, links: Element) {
  const point = (to: string | null) => {
    if (hovered === to) return;
    hovered = to;
    refocus(links, current);
  };
  const leave = () => {
    if (hovered === id) point(null);
  };
  node.addEventListener("pointerenter", () => point(id));
  node.addEventListener("pointerleave", leave);
  node.addEventListener("focusin", () => point(id));
  node.addEventListener("focusout", leave);
}

const place = (node: HTMLElement, at: Point) => {
  node.style.left = `${at.x}px`;
  node.style.top = `${at.y}px`;
};

const pairs = (spots: Record<string, Point>) => Object.fromEntries(Object.entries(spots).map(([id, spot]) => [id, [spot.x, spot.y] as [number, number]]));

type Shown = Pick<MapView, "state" | "doc" | "zoneOf" | "scrub" | "timeline" | "diff">;
type Saved = Pick<UserMap, "widths" | "heights">;
const isBroken = (current: Shown, parts: string[]) => showsNow(current) && parts.some((id) => brokenParts(current.state.ci).has(id));
// A Map diff's word takes the place of Not verified.
const isUnverified = (current: Shown, part: string) => !own(current.diff?.parts, part) && showsNow(current) && own(current.state.not_verified, part) !== undefined;

/**
 * The plates of `items` at 100%, measured off the map, so a size is the same at every zoom (spec #1498, "The size model"). One with nothing in
 * `saved` rests. One with only a width follows its wrapped caption, as an earlier build drew it. One with both keeps its height, raised to hold
 * its name, one caption line and what stands at its foot. `resting` measures the foot's marks and Not verified on the first two as well; the
 * layout never counted them.
 */
function measure(current: Shown, items: (Part | Zone)[], saved: Saved, resting: boolean): Record<string, PlateSize> {
  const sizes: Record<string, PlateSize> = {};
  const world = text("div", "", "map-world");
  world.dataset.zoomBand = "detail";
  // Out of the page's flow, so measuring never moves or scrolls the page.
  world.style.cssText = "position: absolute; height: 0; visibility: hidden";
  const zones = new Set(current.doc.zones.map((zone) => zone.id));
  const plates = items.map((item) => {
    const width = own(saved.widths, item.id);
    const height = width === undefined ? undefined : own(saved.heights, item.id);
    const parts = zones.has(item.id) ? zoneParts(current, item.id).map((part) => part.id) : null;
    const plate = text("div", "", parts ? "plate zone" : "plate");
    const button = text("button", "", "btn plate-open");
    if (resting || height !== undefined) {
      plate.classList.toggle("broken", isBroken(current, parts ?? [item.id]));
      if (!parts && isUnverified(current, item.id)) button.append(text("span", "Not verified", "plate-unverified"));
    }
    const [name, caption] = plateWords(item);
    button.append(name, caption);
    if (parts) button.append(text("span", counted(parts.length, "part", "parts"), "plate-count"));
    plate.append(button);
    // Any mark keeps the foot's room; a zone's Part count has it already.
    if (!parts && (resting || height !== undefined) && (isBroken(current, [item.id]) || (!current.timeline && current.doc.laws.some((law) => law.on === item.id)))) {
      const marks = text("div", "", "plate-marks");
      marks.append(text("span", "", "law-mark"));
      plate.append(marks);
    }
    // With no height of its own and one caption line, a set plate is as small as it can be.
    if (width !== undefined) showSize(plate, { w: width, h: 0, ...(height !== undefined && { lines: 1 }) });
    world.append(plate);
    return { id: item.id, plate, caption, height };
  });
  if (!plates.length) return sizes;
  document.body.append(world);
  for (const { id, plate, caption, height } of plates) {
    const w = plate.offsetWidth, words = plate.getBoundingClientRect().height;
    if (height === undefined) {
      // A resize starts from a whole pixel that still holds every line.
      put(sizes, id, { w, h: resting ? Math.ceil(words) : plate.offsetHeight });
      continue;
    }
    const h = Math.max(height, plateSize.h, Math.ceil(words));
    // The hundredth covers the browser's rounding of a line.
    put(sizes, id, { w, h, lines: 1 + Math.floor((h - words) / parseFloat(getComputedStyle(caption).lineHeight) + 0.01) });
  }
  world.remove();
  return sizes;
}

// The sizes the layout uses: the actors' and the resized plates'. A closed zone reserves its parts' heights, even while they are not drawn.
const measuredSizes = (current: Shown, saved: Saved): Record<string, PlateSize> => ({
  ...Object.fromEntries(current.doc.actors.map((actor) => [actor.id, actorSize])),
  ...measure(current, [...current.doc.parts, ...current.doc.zones].filter((item) => own(saved.widths, item.id) !== undefined), saved, false),
});

// The positions of the parts, actors and zones: the saved ones, and the rest placed once. A past commit's map is read-only: what it places
// is not saved. In a Map diff (#640) an added part's spot is saved too, so it stays put once the PR lands; a ghost, a gone zone's too, keeps
// the spot it had, or gets one that is not saved. Each zone's parts keep their spots inside it, a part with none placed on its grid and
// saved (ticket #840); a part in an open zone is drawn in its frame, one in a closed zone as its zone.
function placeAll(body: HTMLElement, state: MapState, doc: LoadedMap, past: Scrub | null, shown: MapDiff | null, of: Record<string, string>, open: Set<string>, built?: ReturnType<typeof organicLayout>) {
  const saved = points(state.user.positions);
  const sizes = measuredSizes({ state, doc, zoneOf: of, scrub: past, timeline, diff: shown }, state.user);
  const items = [...doc.parts, ...doc.actors];
  const ghosts = shown ? [...Object.entries(shown.parts), ...Object.entries(shown.zones), ...Object.entries(shown.actors)].flatMap(([id, tag]) => (tag === "removed" ? [id] : [])) : [];
  const membership = doc.zones.map(({ id }) => ({ id, parts: doc.parts.flatMap(part => of[part.id] === id ? [part.id] : []) }));
  const first = built ?? (!Object.keys(saved).length && !Object.values(state.user.inside ?? {}).some(spots => Object.keys(spots).length)
    ? organicLayout(items, doc.links, membership, open, canvasSize(body), sizes) : null);
  const grown: Record<string, Point> = {};
  const added: NonNullable<MapLayout["inside"]> = {};
  const zones = membership.map(({ id, parts }) => {
    const kept = points(own(state.user.inside, id));
    const grid = Object.keys(kept).length ? undefined : own(first?.inside, id);
    const { at, added: fresh } = grid ? { at: grid, added: grid } : insideSpots(parts, kept, sizes);
    const durable = Object.fromEntries(Object.entries(fresh).filter(([part]) => !past && !ghosts.includes(id) && !ghosts.includes(part)));
    if (Object.keys(durable).length) put(added, id, pairs(durable));
    const prior = Object.fromEntries(Object.entries(at).filter(([part]) => Object.hasOwn(kept, part)));
    const center = own(saved, id);
    if (center && Object.keys(prior).length && Object.keys(fresh).length) {
      const before = frameSize(prior, sizes);
      const anchored = (after: Size) => ({ x: center.x + (after.w - before.w) / 2, y: center.y + (after.h - before.h) / 2 });
      put(saved, id, anchored(frameSize(at, sizes)));
      if (Object.keys(durable).length) put(grown, id, anchored(frameSize({ ...prior, ...durable }, sizes)));
    }
    return { id, parts, inside: at };
  });
  // An older draft can reach Ready without persisted positions. Adopt
  // its on-screen geometry for the parts of this map that still need it.
  if (first) {
    for (const { id } of [...items, ...zones]) {
      const spot = own(first.save, id);
      if (!spot || own(of, id) || own(saved, id)) continue;
      put(saved, id, spot);
      if (!past && !ghosts.includes(id)) put(grown, id, spot);
    }
  }
  const { at, save } = placement(items, doc.links, saved, past ? [...items, ...zones].map((item) => item.id) : ghosts, zones, sizes);
  const positions = pairs({ ...save, ...grown });
  applyLayout(state.user, { positions, inside: added });
  const path = state.project;
  if (Object.keys(grown).length) {
    // The new offsets and their frame centre must survive reload together.
    queueLayout(path, () => invoke("map_save_layout", { project: path, layout: { positions, inside: added } }).catch(failure("map_save_layout")));
  } else {
    if (Object.keys(positions).length) queueLayout(path, () => invoke("map_save_positions", { project: path, positions }).catch(failure("map_save_positions")));
    if (Object.keys(added).length) queueLayout(path, () => invoke("map_save_inside", { project: path, inside: added }).catch(failure("map_save_inside")));
  }
  const inside = Object.fromEntries(zones.map((zone) => [zone.id, zone.inside]));
  openAt(at, open, inside, sizes);
  return { at, inside, sizes };
}

// A part's plate: its tier and fog, its laws' marks and a broken law's, and its button. A past commit's parts get no fog or broken-law
// mark.
function plateNode(part: Part, current: MapView, links: SVGElement): HTMLElement {
  const { state, doc } = current;
  const tier = effectiveTier(part, state.user.tiers);
  // Fog under Daniel's effective tier, as the server worked it out (`fog.rs`); a part not listed is clear. Timeline mode shows none.
  const mist = showsNow(current) ? own(state.fog, part.id) : undefined;
  // A Map diff's tag (#640): a class for the plate's outline and a word over its top edge.
  const tag = own(current.diff?.parts, part.id);
  const plate = text("div", "", `plate tier-${tier}${mist ? ` fog-${mist}` : ""}${tag ? ` d-${tag}` : ""}`);
  if (current.scrub?.parts.includes(part.id)) plate.classList.add("commit-bracket");
  plate.dataset.id = part.id;
  // The mark's id a Ratify row lights (#643), as a law's and a line's are.
  plate.dataset.mark = `part:${part.id}`;
  const [fog, marks, chips] = [text("div", "", "plate-fog"), text("div", "", "plate-marks"), text("div", "", "plate-chips")];
  // Timeline mode's marks take the slot: its laws are not the moment's.
  marks.append(...(current.timeline ? [] : doc.laws).filter((law) => law.on === part.id).map((law) => {
    const node = lawMark(law, `plate-${part.id}-${law.id}`);
    node.dataset.mark = `law:${law.id}`;
    const lawTag = own(current.diff?.laws, law.id);
    if (lawTag) node.classList.add(`d-${lawTag}`);
    return node;
  }));
  // A test that backs a law failed on main: one coarse mark, never naming the law. Red, beside Needs you the only loud colour.
  if (isBroken(current, [part.id])) {
    marks.append(brokenMark(part.id));
    plate.classList.add("broken");
  }
  // The keyboard's way in (#460): a real button over the text area, named by the name and caption, beside the chips rather than around
  // them. Its click reaches the plate's own, so Enter and Space open the sheet, or answer a brief's order question, as a tap does.
  const open = pressable(text("button", "", "btn plate-open"), null);
  // The tag's word is the button's first, so the part's name reads after it ("New Install").
  if (tag) open.append(text("span", tagWord(tag), "plate-tag"));
  if (isUnverified(current, part.id)) {
    open.append(text("span", "Not verified", "plate-unverified"));
  }
  open.append(...plateWords(part));
  plate.append(fog, open, marks, chips);
  open.dataset.key = `plate ${part.id}`;
  hint(open, plateTitle(part));
  const context: PlateContext = { view: current, part, tier, plate, fog, marks, chips };
  plateHooks.forEach((hook) => hook(context));
  plate.addEventListener("click", () => clickHooks.forEach((hook) => hook(context)));
  resizeHandle(plate, part, current, links);
  pointable(plate, part.id, current, links);
  return plate;
}

/** The parts of `zone`, in the map file's order. */
export const zoneParts = (current: Pick<MapView, "doc" | "zoneOf">, zone: string): Part[] => current.doc.parts.filter((part) => current.zoneOf[part.id] === zone);

// A zone's closed plate (spec #834): a part's size with a stacked edge, its name, caption and part count, its parts not drawn, and the +
// that opens it (none on a past commit's map, which is read-only). It has no tier, laws or fog of its own; `onZone`'s hooks fill its slots,
// and a press that is not a drag runs `onZoneClick`'s.
function zoneNode(zone: Zone, current: MapView, links: SVGElement): HTMLElement {
  const parts = zoneParts(current, zone.id);
  // Its parts' fog and broken laws roll up (#843): the thickest mist and one dot; none on a past commit's map.
  const mists = showsNow(current) ? parts.flatMap((part) => own(current.state.fog, part.id) ?? []) : [];
  const mist = mists.includes("thick") ? "thick" : mists[0];
  // A Map diff's tag (spec #834), as a part's: a class for its outline and a word over its top edge.
  const tag = own(current.diff?.zones, zone.id);
  const plate = text("div", "", `plate zone${mist ? ` fog-${mist}` : ""}${tag ? ` d-${tag}` : ""}`);
  plate.dataset.id = zone.id;
  plate.dataset.mark = `zone:${zone.id}`;
  const [fog, marks, chips] = [text("div", "", "plate-fog"), text("div", "", "plate-marks"), text("div", "", "plate-chips")];
  if (isBroken(current, parts.map((part) => part.id))) {
    marks.append(brokenMark(zone.id));
    plate.classList.add("broken");
  }
  const open = sheetButton(zone, parts.length, tag);
  // A gone zone in a Map diff is a ghost: there is nothing to open.
  plate.append(fog, open, ...(current.scrub || tag === "removed" ? [] : [zoneToggle(zone, true)]), marks, chips);
  const context: ZoneContext = { view: current, zone, parts, plate, fog, marks, chips };
  zoneHooks.forEach((hook) => hook(context));
  plate.addEventListener("click", () => zoneClickHooks.forEach((hook) => hook({ view: current, zone, parts, plate, open: false })));
  resizeHandle(plate, zone, current, links);
  pointable(plate, zone.id, current, links);
  return plate;
}

const plateWords = (item: Part | Zone): [HTMLElement, HTMLElement] => [text("span", item.name, "plate-name"), text("span", item.caption, "plate-caption")];

// The overview hides the caption, so the plate is told the height it keeps, and a set one how many caption lines that holds (`style.css`).
// With no size it is automatic.
function showSize(plate: HTMLElement, size: PlateSize | undefined) {
  plate.classList.toggle("resized", !!size);
  plate.classList.toggle("set", size?.lines !== undefined);
  if (!size) {
    plate.style.removeProperty("width");
    return;
  }
  const { w, h, lines } = size;
  plate.style.width = `${w}px`;
  plate.style.setProperty("--resized-h", `${h}px`);
  if (lines !== undefined) plate.style.setProperty("--caption-lines", String(lines));
}

// Keep each project’s camera, automatic placements and manual layout edits in the order they were made.
const layoutWrites = new Map<string, Promise<unknown>>();
function queueLayout(path: string, write: () => Promise<unknown>) {
  layoutWrites.set(path, (layoutWrites.get(path) ?? Promise.resolve()).then(write));
}
const mergedSizes = (saved: UserMap["widths"], sizes: MapLayout["widths"]) =>
  Object.fromEntries(Object.entries({ ...saved, ...sizes }).flatMap(([id, size]) => (size === null ? [] : [[id, size]])));
function applyLayout(user: UserMap, layout: MapLayout) {
  if (layout.positions) user.positions = { ...user.positions, ...layout.positions };
  if (layout.widths) user.widths = mergedSizes(user.widths, layout.widths);
  if (layout.heights) user.heights = mergedSizes(user.heights, layout.heights);
  if (layout.inside) user.inside = { ...user.inside, ...Object.fromEntries(Object.entries(layout.inside).map(([id, spots]) => [id, { ...own(user.inside, id), ...spots }])) };
}

const pendingEdits = new Map<string, { count: number; redraw: boolean }>();

// Gestures preview on the canvas. Resolve each delta against acknowledged geometry when its turn to write comes; one with nothing left to
// save by then resolves to null.
function saveEdit(current: MapView, redraw: boolean, edit: (user: UserMap) => MapLayout | null) {
  const path = current.project, user = current.state.user;
  const batch = pendingEdits.get(path) ?? { count: 0, redraw: false };
  pendingEdits.set(path, batch);
  batch.count++;
  batch.redraw ||= redraw;
  queueLayout(path, async () => {
    try {
      const layout = edit(user);
      if (!layout) return;
      await invoke("map_save_layout", { project: path, layout });
      applyLayout(user, layout);
      batch.redraw ||= view !== current;
      undoArrangements.delete(path);
    } catch (e) {
      batch.redraw = true;
      unsaved("map_save_layout", "The new map layout was not saved.")(e);
    } finally {
      if (--batch.count === 0) {
        pendingEdits.delete(path);
        if (loaded === current.state && batch.redraw) draw();
      }
      arrangementControls();
    }
  });
}

function storedZone(current: MapView, user: UserMap, id: string) {
  const saved = own(user.inside, id);
  return Object.fromEntries(zoneParts(current, id).flatMap(part => {
    const at = own(saved, part.id);
    return at ? [[part.id, { x: at[0], y: at[1] }]] : [];
  }));
}

function sizeFrame(current: MapView, zone: string, spot: Point) {
  const frame = current.slots.canvas.querySelector<HTMLElement>(`.zone-frame[data-id="${CSS.escape(zone)}"]`);
  if (!frame) return;
  const size = drawnSize(current, zone);
  frame.style.width = `${size.w}px`;
  frame.style.height = `${size.h}px`;
  place(frame, spot);
}

/** What stays where it is while a plate is resized: the side or corner opposite the one dragged, and the top or left on an axis not dragged. */
type Still = { x: "left" | "right"; y: "top" | "bottom" };
const within = (least: number, most: number, size: number) => Math.max(least, Math.min(most, Math.round(size)));
const sameSize = (a: Size, b: Size) => a.w === b.w && a.h === b.h;

// The box a resize starts from: the size the plate was set to, else the one it draws at 100%, a second name line included. A plate not in
// `sizes` is automatic, also while the reset that made it so is not saved yet.
const startSize = (current: MapView, item: Part | Zone, sizes: PlateSizes, saved: Saved): Size => {
  const set = own(sizes, item.id);
  return set?.lines ? set : own(measure(current, [item], set ? saved : {}, true), item.id) ?? plateSize;
};

// `item` taken from the size `from` to the nearest to `want` it may have, or to its automatic size with none, in the layout `at`. Its centre moves
// by half the change, away from `still`; in an open zone the frame follows, and the zone's spot and every offset in it change with it.
function resizeTo(current: MapView, item: Part | Zone, from: Size, want: Size | null, still: Still, at: Pick<MapView, "sizes" | "positions" | "inside">) {
  const { id } = item, zone = own(current.zoneOf, id);
  const wanted = want ? { widths: { [id]: within(200, 528, want.w) }, heights: { [id]: within(plateSize.h, 304, want.h) } } : {};
  const size = own(measure(current, [item], wanted, true), id) ?? from;
  const sizes = { ...at.sizes, [id]: size };
  if (!want) delete sizes[id];
  const shift = { x: (still.x === "left" ? 1 : -1) * (size.w - from.w) / 2, y: (still.y === "top" ? 1 : -1) * (size.h - from.h) / 2 };
  const spot = own(at.positions, zone ?? id);
  if (!spot) throw Error("The resized item is no longer on the map.");
  if (!zone) return { size, sizes, positions: { [id]: { x: spot.x + shift.x, y: spot.y + shift.y } }, inside: {} };
  const moved = resizeInside(spot, own(at.inside, zone) ?? {}, id, shift, at.sizes, sizes);
  return { size, sizes, positions: { [zone]: moved.spot }, inside: { [zone]: moved.inside } };
}

/**
 * Starts a resize of `item`'s plate with `still` staying where it is (spec #1498); every gesture goes through it. `to` previews the size wanted,
 * within the limits, or the automatic one for null, with the place it leads to. `end` saves both in one batch, or puts the plate back when the
 * gesture is not kept.
 */
function startResize(plate: HTMLElement, item: Part | Zone, current: MapView, links: Element, still: Still) {
  const { id } = item, zone = own(current.zoneOf, id);
  const start = { sizes: current.sizes, positions: { ...current.positions }, inside: { ...current.inside } };
  const from = startSize(current, item, current.sizes, current.state.user);
  let size = from, previewed = false, automatic = false;
  return {
    from,
    to(want: Size | null) {
      const next = resizeTo(current, item, from, want, still, start);
      if (want && sameSize(next.size, size)) return;
      size = next.size;
      automatic = !want;
      previewed = true;
      current.sizes = next.sizes;
      putAll(current.positions, next.positions);
      putAll(current.inside, next.inside);
      showSize(plate, own(next.sizes, id));
      const frame = zone && own(current.positions, zone);
      if (frame) {
        openAt(current.positions, [zone], current.inside, current.sizes);
        sizeFrame(current, zone, frame);
      }
      const spot = own(current.positions, id);
      if (spot) place(plate, spot);
      drawLinks(links, current);
      surfaceMoved();
    },
    end(keep: boolean) {
      if (current !== view) return;
      if (!keep || (!automatic && sameSize(size, from))) {
        if (previewed) draw();
        return;
      }
      const grown = { w: size.w - from.w, h: size.h - from.h };
      saveEdit(current, true, (user) => {
        const at = { sizes: measuredSizes(current, user), positions: points(user.positions), inside: zone ? { [zone]: storedZone(current, user, zone) } : {} };
        // The resize this reset followed was refused, so the plate is automatic already.
        if (automatic && !own(at.sizes, id)) return null;
        const was = startSize(current, item, at.sizes, user);
        const next = resizeTo(current, item, was, automatic ? null : { w: was.w + grown.w, h: was.h + grown.h }, still, at);
        return { widths: { [id]: automatic ? null : next.size.w }, heights: { [id]: automatic ? null : next.size.h }, positions: pairs(next.positions), inside: insidePairs(next.inside) };
      });
    },
  };
}

// The arrow keys' change of a plate's width and height, in world pixels.
const resizeSteps: Partial<Record<string, Size>> = { ArrowLeft: { w: -16, h: 0 }, ArrowRight: { w: 16, h: 0 }, ArrowUp: { w: 0, h: -16 }, ArrowDown: { w: 0, h: 16 } };

const movable = ".plate, .actor, .zone-head";

// What a press on the map is for. Zoomed out, a plate's resize band reaches over the next item: a press there is that item's, unless the two
// overlap, where the band is the only way to make the upper plate smaller again.
function pressed(event: MouseEvent): Element {
  const target = event.target as Element;
  if (!target.matches(".plate-edge")) return target;
  const under = document.elementsFromPoint(event.clientX, event.clientY).find((node) => node.closest(movable) && !node.closest(".plate-resize"));
  const [plate, next] = [target.closest(".plate"), under?.closest(movable)];
  if (!under || !plate || !next || next === plate) return target;
  const [a, b] = [plate.getBoundingClientRect(), next.getBoundingClientRect()];
  return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom ? target : under;
}

// The browser focuses the control of the band it pressed; a press meant for the item under it focuses what that item's own press would.
function focusPressed(event: MouseEvent) {
  const under = pressed(event);
  if (under === event.target) return;
  event.preventDefault();
  under.closest<HTMLElement>("button, [tabindex]")?.focus({ preventScroll: true, focusVisible: false });
}

// The band along a plate's border, corners last so that they win (`style.css`).
const plateEdges = ["north", "south", "west", "east", "north west", "north east", "south west", "south east"];

const gestureBlocked = (current: MapView) => arranging.has(current.project) || rig?.lent() || current.slots.canvas.matches(".resizing, .moving");

// A plate's one resize control: the keyboard's button, around the pointer's edges and corners, which are neither in the Tab order nor named
// (`resizeDrags` takes their press).
function resizeHandle(plate: HTMLElement, item: Part | Zone, current: MapView, links: SVGElement) {
  const id = item.id;
  const saved = own(current.state.user.widths, id) !== undefined && own(current.sizes, id);
  if (saved) showSize(plate, saved);
  if (current.scrub || lit || current.diff) return;
  const handle = pressable(text("button", "", "btn plate-resize"), null);
  handle.dataset.key = `resize ${id}`;
  handle.setAttribute("aria-label", `Resize ${item.name} with the arrow keys; Enter restores its automatic size`);
  hint(handle, `Drag an edge or a corner to resize ${item.name}, or use the arrow keys; double-click or press Enter for its automatic size`);
  handle.append(...plateEdges.map((side) => text("span", "", `plate-edge ${side}`)));
  handle.addEventListener("click", (event) => {
    event.stopPropagation();
    // `grab` clicks a plate or a header under the band; an avatar or a zone's + there is pressed here, as the pointer's own press.
    const under = pressed(event);
    if (under !== event.target) under.closest("button")?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail: event.detail }));
    // Enter's click, or a screen reader's press; a pointer's has a `detail`.
    else if (!event.detail) reset();
  });
  handle.addEventListener("dblclick", (event) => pressed(event) === event.target && reset());
  plate.append(handle);

  const reset = () => {
    // An automatic plate has no size of its own here.
    if (gestureBlocked(current) || !own(current.sizes, id)) return;
    const resize = startResize(plate, item, current, links, { x: "left", y: "top" });
    resize.to(null);
    resize.end(true);
  };
  handle.addEventListener("keydown", (event) => {
    const step = resizeSteps[event.key];
    if (!step || gestureBlocked(current)) return;
    event.preventDefault();
    event.stopPropagation();
    const resize = startResize(plate, item, current, links, { x: "left", y: "top" });
    resize.to({ w: resize.from.w + step.w, h: resize.from.h + step.h });
    resize.end(true);
  });
}

// A zone's sheet button: its name, caption and part count, the closed plate's text or the open frame's header, after a Map diff's word.
function sheetButton(zone: Zone, count: number, tag: MapTag | undefined): HTMLElement {
  const open = pressable(text("button", "", "btn plate-open"), null);
  if (tag) open.append(text("span", tagWord(tag), "plate-tag"));
  open.append(...plateWords(zone), text("span", counted(count, "part", "parts"), "plate-count"));
  open.dataset.key = `zone ${zone.id}`;
  hint(open, plateTitle(zone));
  return open;
}

// A zone's + (on its closed plate) or − (on its open frame's header), a button of its own whose press stops there: it opens or folds the
// zone and keeps the keyboard on the zone, on the frame's − once it opened, on the plate's + once it folded.
function zoneToggle(zone: Zone, opening: boolean): HTMLElement {
  const words = `${opening ? "Open" : "Fold"} ${zone.name}`;
  const key = `zone-toggle ${zone.id}`;
  const button = pressable(text("button", opening ? "+" : "−", "btn zone-toggle"), null, (event) => {
    event.stopPropagation();
    setOpen(zone.id, opening);
    element("map-body").querySelector<HTMLElement>(`.zone-toggle[data-key="${key}"]`)?.focus({ preventScroll: true });
  });
  button.dataset.key = key;
  button.setAttribute("aria-label", words);
  hint(button, words);
  return button;
}

// A zone's open frame (ticket #840), centred on the zone's spot in the space it keeps: its header, the zone's sheet button and its −; its
// parts are plates of their own, drawn after it. A press on the header that is not a drag runs `onZoneClick`'s hooks, and a drag of it
// moves the zone with its parts. The frame carries none of a closed zone's marks: its parts carry their own.
function frameNode(zone: Zone, current: MapView, links: SVGElement): HTMLElement {
  const parts = zoneParts(current, zone.id);
  const tag = own(current.diff?.zones, zone.id);
  const frame = text("div", "", `zone-frame${tag ? ` d-${tag}` : ""}`);
  frame.dataset.id = zone.id;
  frame.dataset.mark = `zone:${zone.id}`;
  const size = drawnSize(current, zone.id);
  frame.style.width = `${size.w}px`;
  frame.style.height = `${size.h}px`;
  const head = text("div", "", "zone-head");
  // The fold button is for zones the user opened on the live map.
  head.append(sheetButton(zone, parts.length, tag), ...(!current.scrub && savedOpen(current, zone.id) ? [zoneToggle(zone, false)] : []));
  frame.append(head);
  head.addEventListener("click", () => zoneClickHooks.forEach((hook) => hook({ view: current, zone, parts, plate: frame, open: true })));
  pointable(head, zone.id, current, links);
  return frame;
}

// The plates and labels of `current`, by id, each at its spot: the parts outside a zone and the zones, closed or open, in reading order, so
// Tab walks them top to bottom, then left to right, then the actors; an open zone's frame is followed by its parts.
function drawnNodes(current: MapView, links: SVGElement): Map<string, HTMLElement> {
  const { doc, positions, zoneOf: of, diff: shown } = current;
  const nodes = new Map<string, HTMLElement>();
  for (const part of doc.parts) {
    const zone = own(of, part.id);
    if (!zone || current.open.has(zone)) nodes.set(part.id, plateNode(part, current, links));
  }
  for (const zone of doc.zones) nodes.set(zone.id, current.open.has(zone.id) ? frameNode(zone, current, links) : zoneNode(zone, current, links));
  for (const actor of doc.actors) {
    const actorTag = shown?.actors[actor.id];
    const label = text("div", actor.name, `actor${actorTag ? ` d-${actorTag}` : ""}`);
    Object.assign(label.dataset, { id: actor.id, mark: `actor:${actor.id}` }); // the mark a Ratify row lights (#643)
    label.tabIndex = -1;
    nodes.set(actor.id, label);
  }
  for (const [id, node] of nodes) {
    const at = positions[id];
    if (at) place(node, at);
  }
  return nodes;
}

// An open frame is followed by its own children. Actors follow all the keyboard-reachable plates.
function orderedNodes(current: MapView, nodes: Map<string, HTMLElement>) {
  const { doc, positions } = current;
  const ordered = (ids: string[], sizes: Sizes) => readingOrder(Object.fromEntries(ids.flatMap(id => {
    const at = own(positions, id);
    return at ? [[id, at]] : [];
  })), sizes);
  const top = [...doc.zones, ...doc.parts.filter(part => !own(current.zoneOf, part.id))].map(item => item.id);
  const sizes = Object.fromEntries(top.map(id => [id, drawnSize(current, id)]));
  return [...ordered(top, sizes).flatMap(id => [id, ...(current.open.has(id)
    ? ordered(zoneParts(current, id).map(part => part.id), current.sizes) : [])]), ...doc.actors.map(actor => actor.id)]
    .flatMap(id => nodes.get(id) ?? []);
}

function drawLiveWeek(current: MapView) {
  const { state } = current;
  const show = (week: MapWeek | null) => {
    if (view !== current) return;
    current.week = week;
    weekHooks.forEach((hook) => hook(current));
    measureCanvas();
  };
  show(showsNow(current) && !current.diff && state.source ? readWeek(state, state.source, show) : null);
}

// A zone was open throughout the build. Keep it open and foldable at Ready.
function keepBuildZonesOpen(state: MapState, doc: LoadedMap) {
  state.user.open ??= [];
  for (const { id } of doc.zones) {
    if (state.user.open.includes(id)) continue;
    state.user.open.push(id);
    invoke("map_set_open", { project: state.project, zone: id, open: true }).catch(unsaved("map_set_open", "The zone's open state was not saved."));
  }
}

// Reveal the map's top edge on the vertical axis. Even a map taller than
// the canvas can show that edge. Don't undo a pan made before the panel grew.
function revealUnderHead(grown: number) {
  if (!view || !rig || rig.lent()) return;
  const box = drawnBounds(view);
  const camera = rig.user();
  if (!box || box.y0 * camera.scale + camera.y >= 0) return;
  const band = { left: 0, right: view.slots.canvas.clientHeight };
  const to = revealPan({ ...camera, x: camera.y }, box.y0, box.y0, band, mapHeadroom);
  rig.setUser({ ...camera, y: Math.min(camera.y + grown, to.x) });
}

// Whether a line that came into the head cuts off the topmost part's agents (#1591) on the map as it is now. A past commit, a Map diff, a brief
// and a drag keep the view they have.
function underHead() {
  if (!surface || !rig || rig.lent() || lit || surface.matches(".resizing, .moving") || (view && (!showsNow(view) || view.diff))) return false;
  const box = drawnBounds(view ?? drawnScan(surface));
  const camera = rig.user();
  return !!box && box.y0 * camera.scale + camera.y < scanBoxOver(surface) + mapHeadroom - 0.5;
}

// ResizeObserver reports the canvas after layout, including a new row in the
// head. Only a change of window dimensions asks the rig to resize the view.
function measureCanvas(partsChanged = false) {
  if (!surface) return;
  const { x, top: y } = surface.getBoundingClientRect();
  const headHeight = y - element("map").getBoundingClientRect().top;
  // A sheet may need the saved camera to reveal its part before the first resize.
  const saved = savedCamera();
  if (!rig && saved && (!saved.mode || saved.mode === "yours")) rig = cameraRig(offsetManualView(saved, -headHeight));
  if (!surface.clientWidth || !surface.clientHeight) return;
  // Update map can grow twice, first while reading the scope and then with
  // the estimate. The strip, ready and week lines never pan a view the user chose.
  const panels = document.querySelectorAll<HTMLElement>(".map-head > .map-place:not([hidden])");
  const panelHeight = [...panels].reduce((sum, panel) => sum + panel.offsetHeight, 0);
  // A build's week line comes by itself; what the user opens in the head closes again. The live map's row has its height from the start.
  const lineHeight = element("map-row").classList.contains("live") ? 0 : element("map-week").offsetHeight;
  const next = { x, y, w: surface.clientWidth, h: surface.clientHeight, windowWidth: innerWidth, windowHeight: innerHeight, panelHeight, lineHeight, headHeight };
  const before = rig?.user();
  const mode = before?.mode ?? saved?.mode ?? "following";
  const fit = () => fittedCamera(view, mode === "following") ?? unmoved;
  if (!rig) {
    rig = cameraRig({ ...fit(), mode });
  } else if (partsChanged && rig.user().mode === "following") {
    rig.setUser({ ...fit(), mode: "following" });
  } else if (area) {
    rig.resize(area, next, fit);
    if (panelHeight > area.panelHeight && y > area.y) revealUnderHead(y - area.y);
    else if (lineHeight > area.lineHeight && y > area.y && mode !== "yours" && underHead()) rig.setUser({ ...fit(), mode });
  }
  area = next;
  if (before !== rig.user()) {
    applyCamera(false);
  }
}

// A new scan starts whole. A build reopened in progress has its own saved view.
function savedCamera() {
  if (view) return view.state.user.view;
  return surface?.parentElement?.classList.contains("map-drafting") ? loaded?.user.view : null;
}

function startCamera(canvas: HTMLElement, partsChanged = false) {
  if (canvas !== surface) {
    observing?.disconnect();
    surface = canvas;
    pan(canvas);
    observing = new ResizeObserver(() => measureCanvas());
    observing.observe(canvas);
  }
  measureCanvas(partsChanged);
  applyCamera(false);
}

// A hook may draw the map again (a brief that closes). That draw ran every hook on the newer view, so the rest skip this one.
function runDrawHooks(current: MapView) {
  const { project, state, scrub: past, doc, zoneOf: of, open, slots } = current;
  // Before the hooks, which may read who stands on it.
  showSurface({ kind: "live", project, text: past?.source ?? state.source ?? "", doc, zoneOf: of, open, canvas: slots.canvas, now: showsNow(current) });
  drawHooks.forEach((hook) => view === current && hook(current));
}

// Draws the parts as plates, the actors as labels and the links between them, placing what has no saved position once.
function drawMap(body: HTMLElement, state: MapState, doc: LoadedMap, past: Scrub | null, shown: MapDiff | null, built: HTMLElement | null) {
  const reading = built && finishBuild(state.project, scanned?.draft && scanned.draft !== "asking" ? scanned.draft : null);
  const of = zoneOf(doc);
  // A brief or a past commit opens the zones it needs for this draw only.
  const opening = past ? { parts: past.parts, links: [], marks: [] } : lit;
  const needs = opening ? briefZones(doc, of, shown, opening) : { open: [], exact: [] };
  if (built) keepBuildZonesOpen(state, doc);
  const saved = past ? [] : (state.user.open ?? []);
  const open = new Set([...saved, ...needs.open].filter((id) => doc.zones.some((zone) => zone.id === id)));
  const { at: positions, inside, sizes } = placeAll(body, state, doc, past, shown, of, open, built ? scanSpots(built) : undefined);
  const canvas = built ?? mapCanvas();
  const world = text("div", "", "map-world");
  const links = svg("svg", { class: "map-links", "aria-hidden": "true", width: "100%", height: "100%" });
  world.append(links);
  const slots = { canvas, ...sideSlots() };
  const current: MapView = { week: null, project: state.project, state, doc, positions, sizes, scrub: past, timeline, diff: shown, zoneOf: of, open, inside, exact: new Set(needs.exact), slots };

  const nodes = drawnNodes(current, links);
  const next = showsNow(current) ? state.next?.part : undefined;
  if (next !== undefined) nodes.get(drawnAs(of, next, open))?.classList.add("fog-next");
  selectionKeys(current, nodes);
  world.append(...orderedNodes(current, nodes));
  const active = document.activeElement;
  const editing = keepDraftEditor(body);
  const read = editing ? null : reading;
  const fromPanel = read !== null && !!body.querySelector(".map-drafting-panel")?.contains(active);
  const onCanvas = active === view?.slots.canvas || holdsFocus(body.querySelector(".map-drafting"));
  const { kept, onAgent, control } = fromPanel ? { kept: read, onAgent: false, control: ".plate-open" } : focusedPart(body);
  canvas.replaceChildren(world);
  if (editing) {
    if (built) body.prepend(canvas);
    else body.firstElementChild?.replaceWith(canvas);
  } else body.replaceChildren(canvas);
  if (onCanvas) canvas.focus({ preventScroll: true });
  const focusPart = () => kept && nodes.get(kept)?.querySelector<HTMLElement>(control)?.focus({ preventScroll: true });
  if (!onAgent) focusPart();
  drawLinks(links, current);
  // A fold a playing brief still holds open flies nothing: the frame folds when the brief closes.
  if (flying && current.open.has(flying.zone) === flying.opening) fly(flying.zone, flying.opening, current, nodes);
  flying = null;
  view = current;
  arrangementControls();
  startCamera(canvas);
  grab(current, nodes, links);
  runDrawHooks(current);
  drawLiveWeek(current);
  if (onAgent && !canvas.contains(document.activeElement)) focusPart();
  if (read !== null) {
    // As if already revealed, so `syncSide` does not pan to it.
    revealed = read;
    readHooks.forEach((hook) => hook(current, read, fromPanel));
  }
  syncSide(slots);
}

// The keyboard on a part's button stays on that part's new button (#452's review): the part whose button, `control`, has the focus in `body`,
// or whose avatar or count has (`onAgent`), which the redraw puts back with its focus (`map-crew.ts`).
function focusedPart(body: HTMLElement): { kept: string | undefined; onAgent: boolean; control: string } {
  const focused = document.activeElement;
  const kept = focused?.matches(".plate-open, button[data-on-plate], .plate-resize") && body.contains(focused) ? focused.closest<HTMLElement>(".plate, .zone-frame")?.dataset.id : undefined;
  return { kept, onAgent: focused?.matches("button[data-on-plate]") === true, control: focused?.matches(".plate-resize") ? ".plate-resize" : ".plate-open" };
}

// The map area's own input: a drag of the empty background pans Daniel's view, and a wheel, a two-finger scroll or a pinch (a wheel
// with Ctrl held, as Chrome reports it) zooms around the pointer and never scrolls the page.
// A press that never moved past `clickSlop` before its release is a click on the empty map: it closes the part's sheet and its drawer (#445), or the free map's panel.
function pan(canvas: HTMLElement) {
  canvas.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || !event.isPrimary || canvas.matches(".resizing, .moving") || !rig || rig.lent() || (event.target as Element).closest(".plate, .actor, .zone-head")) return;
    const [start, from] = [rig.user(), { x: event.clientX, y: event.clientY }];
    const current = view;
    const boxing = current && event.shiftKey && !current.scrub && !lit && !current.diff;
    const box = boxing ? text("div", "", "map-selection-box") : null;
    const scope = (event.target as Element).closest<HTMLElement>(".zone-frame")?.dataset.id;
    const canvasRect = canvas.getBoundingClientRect();
    const bounds = (at: PointerEvent) => ({
      left: Math.min(from.x, at.clientX), right: Math.max(from.x, at.clientX),
      top: Math.min(from.y, at.clientY), bottom: Math.max(from.y, at.clientY),
    });
    if (box) canvas.append(box);
    let far = 0;
    canvas.classList.toggle("panning", !box);
    captureGesture(canvas, event.pointerId, (moved) => {
      if (box) {
        const r = bounds(moved);
        Object.assign(box.style, { left: `${r.left - canvasRect.left}px`, top: `${r.top - canvasRect.top}px`, width: `${r.right - r.left}px`, height: `${r.bottom - r.top}px` });
        return;
      }
      far = Math.max(far, Math.hypot(moved.clientX - from.x, moved.clientY - from.y));
      moveCamera(panTo(start, from, { x: moved.clientX, y: moved.clientY }), false);
    }, (ended) => {
      canvas.classList.remove("panning");
      box?.remove();
      if (ended.type !== "pointerup" || current !== view) return;
      if (box && current) {
        const r = bounds(ended);
        const nodes = new Map([...canvas.querySelectorAll<HTMLElement>(".plate, .zone-frame, .actor")].flatMap(node => node.dataset.id ? [[node.dataset.id, node] as const] : []));
        const hit = [...nodes].filter(([id, node]) => {
          if (own(current.zoneOf, id) !== scope) return false;
          const b = node.getBoundingClientRect();
          return b.left <= r.right && b.right >= r.left && b.top <= r.bottom && b.bottom >= r.top;
        });
        selectLayout(nodes, scope, hit.map(([id]) => id));
        return;
      }
      if (Math.max(far, Math.hypot(ended.clientX - from.x, ended.clientY - from.y)) > clickSlop) return;
      for (const name of ["drawer", "sheet"] as const) {
        const layer = layers[name];
        if (layer?.open()) layer.close();
      }
    });
  });
  canvas.addEventListener("wheel", (event) => {
    event.preventDefault();
    if (!rig || rig.lent()) return;
    const box = canvas.getBoundingClientRect();
    // A pinch (Ctrl held) sends small steps and keeps the prototype's rate on its delta as it comes. A mouse wheel's delta is read in
    // pixels, whether it reports pixels, lines (16 px) or pages (the map area's height), and zooms about ×1.16 per 100 px tick, each
    // event held between ×0.8 and ×1.25 (#669).
    const pixels = event.deltaY * (event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 : event.deltaMode === WheelEvent.DOM_DELTA_PAGE ? box.height : 1);
    const factor = event.ctrlKey ? Math.exp(-event.deltaY * 0.012) : Math.min(1.25, Math.max(0.8, Math.exp(-pixels * 0.0015)));
    moveCamera(zoomAt(rig.user(), factor, event.clientX - box.left, event.clientY - box.top), false);
  }, { passive: false });
}

function selectionKeys(current: MapView, nodes: Map<string, HTMLElement>) {
  const canvas = current.slots.canvas;
  if (current.scrub || lit || current.diff) selection.clear();
  for (const id of selection) if (!nodes.has(id) || own(current.zoneOf, id) !== selectionScope) selection.delete(id);
  selectLayout(nodes, selectionScope, selection);
  canvas.addEventListener("keydown", (event) => {
    if (!primary(event) || event.key.toLowerCase() !== "a" || event.altKey || event.shiftKey || current.scrub || lit || current.diff || rig?.lent()) return;
    const target = event.target as HTMLElement;
    // From the canvas or any control of a plate, a zone or an actor (its handle, avatar or toggle too); a text field keeps its own.
    if (target !== canvas && (!target.closest("[data-id]") || target.matches("input, textarea, select, [contenteditable]"))) return;
    event.preventDefault();
    const id = target.closest<HTMLElement>("[data-id]")?.dataset.id;
    const scope = id === undefined ? undefined : own(current.zoneOf, id);
    selectLayout(nodes, scope, [...nodes.keys()].filter((each) => own(current.zoneOf, each) === scope));
  });
}

function selectLayout(nodes: Map<string, HTMLElement>, scope: string | undefined, ids: Iterable<string>) {
  selectionScope = scope;
  selection = new Set(ids);
  for (const [id, node] of nodes) {
    const selected = selection.has(id);
    if (node.classList.contains("layout-selected") === selected) continue;
    node.classList.toggle("layout-selected", selected);
    if (selected) node.append(text("span", "", "layout-selection-ring"));
    else node.querySelector(".layout-selection-ring")?.remove();
    const control = node.querySelector(".plate-open") ?? node;
    if (selected) control.setAttribute("aria-description", "Selected for moving");
    else control.removeAttribute("aria-description");
  }
}

function captureGesture(node: HTMLElement, pointer: number, move: (event: PointerEvent) => void, end: (event: PointerEvent) => void) {
  const listeners = new AbortController();
  const options = { signal: listeners.signal };
  node.setPointerCapture(pointer);
  node.addEventListener("pointermove", (e) => { if (e.pointerId === pointer) move(e); }, options);
  const finish = (e: PointerEvent) => {
    if (e.pointerId !== pointer) return;
    listeners.abort();
    end(e);
  };
  node.addEventListener("pointerup", finish, options);
  node.addEventListener("pointercancel", finish, options);
  node.addEventListener("lostpointercapture", finish, options);
}

// Snapshot the original group, so crossing a zone boundary and then reversing the drag preserves the pointer offset.
function moveGroup(current: MapView, id: string, scope: string | undefined, ids: Set<string>, nodes: Map<string, HTMLElement>) {
  const starts = Object.entries(current.positions).filter(([each]) => ids.has(each));
  const origin = own(current.positions, id);
  const inside = scope && own(current.inside, scope), frame = scope && own(current.positions, scope);
  return (dx: number, dy: number) => {
    if (scope && frame && inside && origin) {
      const moved = arrangeInside(frame, inside, id, { x: origin.x + dx, y: origin.y + dy }, current.sizes, [...ids]);
      put(current.inside, scope, moved.inside);
      put(current.positions, scope, moved.spot);
      openAt(current.positions, [scope], current.inside, current.sizes);
      sizeFrame(current, scope, moved.spot);
    } else {
      for (const [each, start] of starts) {
        const to = { x: start.x + dx, y: start.y + dy };
        put(current.positions, each, to);
        if (current.open.has(each)) openAt(current.positions, [each], current.inside, current.sizes);
        else for (const child of Object.keys(own(current.inside, each) ?? {})) put(current.positions, child, to);
      }
    }
    for (const [each, node] of nodes) {
      const at = own(current.positions, each);
      if (at && (ids.has(each) || ids.has(own(current.zoneOf, each) ?? ""))) place(node, at);
    }
  };
}

function saveMove(current: MapView, id: string, scope: string | undefined, ids: Set<string>, dx: number, dy: number) {
  saveEdit(current, false, user => {
    const positions = points(user.positions);
    if (scope) {
      const center = own(positions, scope);
      const sizes = measuredSizes(current, user);
      const inside = storedZone(current, user, scope);
      const at = center && own(openSpots(center, inside, sizes), id);
      if (!center || !at) throw Error("The moved part is no longer in its zone.");
      const moved = arrangeInside(center, inside, id, { x: at.x + dx, y: at.y + dy }, sizes, [...ids]);
      const changed = Object.fromEntries(Object.entries(moved.inside).filter(([each]) => ids.has(each)));
      return { positions: pairs({ [scope]: moved.spot }), inside: { [scope]: pairs(changed) } };
    }
    const moved = Object.entries(positions).filter(([each]) => ids.has(each)).map(([each, at]) => [each, { x: at.x + dx, y: at.y + dy }]);
    return { positions: pairs(Object.fromEntries(moved)) };
  });
}

// The pointer's resizes: a drag of a plate's edge or corner (spec #1498).
function resizeDrags(current: MapView, links: Element) {
  const canvas = current.slots.canvas;
  canvas.addEventListener("pointerdown", (event) => {
    const edge = pressed(event).closest<HTMLElement>(".plate-edge");
    const plate = edge?.closest<HTMLElement>(".plate");
    const item = [...current.doc.parts, ...current.doc.zones].find(({ id }) => id === plate?.dataset.id);
    if (event.button !== 0 || !event.isPrimary || !edge || !plate || !item || gestureBlocked(current)) return;
    const side = edge.classList;
    const across = side.contains("west") ? -1 : side.contains("east") ? 1 : 0, down = side.contains("north") ? -1 : side.contains("south") ? 1 : 0;
    const resize = startResize(plate, item, current, links, { x: across < 0 ? "right" : "left", y: down < 0 ? "bottom" : "top" });
    const scale = rig?.shown().scale ?? 1;
    let drag = dragStart(item.id, { x: event.clientX, y: event.clientY }, { x: 0, y: 0 });
    canvas.classList.add("resizing");
    captureGesture(edge, event.pointerId, (next) => {
      if (current !== view) return;
      if (rig?.lent()) return edge.releasePointerCapture(event.pointerId);
      const step = dragMove(drag, { x: next.clientX, y: next.clientY });
      drag = step.drag;
      if (step.to) resize.to({ w: resize.from.w + across * step.to.x / scale, h: resize.from.h + down * step.to.y / scale });
    }, (end) => {
      canvas.classList.remove("resizing");
      swallow = true;
      resize.end(end.type === "pointerup" && !rig?.lent());
    });
  });
}

// A press on an avatar or a count is its own click until it is a drag, which `begin` then takes, the list it may have opened closed.
function whenDragged(event: PointerEvent, begin: (next: PointerEvent) => void) {
  const press = new AbortController();
  const drag = dragStart("", { x: event.clientX, y: event.clientY }, { x: 0, y: 0 });
  const follow = (next: PointerEvent) => {
    if (next.pointerId !== event.pointerId) return;
    // A move without the button means the release never reached the page.
    const moves = next.type === "pointermove" && !!(next.buttons & 1);
    if (moves && !dragMove(drag, { x: next.clientX, y: next.clientY }).to) return;
    press.abort();
    if (!moves) return;
    layers.badges?.close();
    begin(next);
  };
  for (const type of ["pointermove", "pointerup", "pointercancel"] as const) window.addEventListener(type, follow, { signal: press.signal });
}

// Whether the click a browser may send after a finished gesture is that gesture's, and no press.
let swallow = false;

// Move the selection from its original positions on every preview. Only a release on this view changes personal state.
function grab(current: MapView, nodes: Map<string, HTMLElement>, links: Element) {
  resizeDrags(current, links);
  const canvas = current.slots.canvas;
  canvas.addEventListener("click", (event) => {
    if (swallow && event.detail) event.stopPropagation();
    swallow = false;
  }, true);
  canvas.addEventListener("mousedown", focusPressed);
  canvas.addEventListener("pointerdown", (event) => grabItem(event, current, nodes, links));
}

function togglePicked(nodes: Map<string, HTMLElement>, scope: string | undefined, id: string) {
  const picked = selectionScope === scope ? new Set(selection) : new Set<string>();
  if (!picked.delete(id)) picked.add(id);
  selectLayout(nodes, scope, picked);
}

// A press on a plate, a zone or an actor: a drag moves it, and with it the selection it is in.
function grabItem(event: PointerEvent, current: MapView, nodes: Map<string, HTMLElement>, links: Element) {
  swallow = false;
  if (event.button !== 0 || !event.isPrimary || gestureBlocked(current) || current.scrub || current.diff || lit) return;
  const target = pressed(event);
  const handle = target.closest<HTMLElement>(movable);
  if (!handle || target.closest("button:not(.plate-open, [data-on-plate])")) return;
  const item = handle.closest<HTMLElement>("[data-id]");
  const id = item?.dataset.id;
  if (!item || id === undefined) return;
  const scope = own(current.zoneOf, id);
  const ids = selection.has(id) ? new Set(selection) : new Set([id]);
  const preview = moveGroup(current, id, scope, ids, nodes);
  const scale = rig?.shown().scale ?? 1;
  const toggle = primary(event);
  const from = { x: event.clientX, y: event.clientY };
  let delta = { x: 0, y: 0 };
  let drag = dragStart(id, from, delta);
  const move = (next: PointerEvent) => {
    if (current !== view) return;
    const step = dragMove(drag, { x: next.clientX, y: next.clientY });
    drag = step.drag;
    if (!step.to) return;
    delta = { x: step.to.x / scale, y: step.to.y / scale };
    preview(delta.x, delta.y);
    item.classList.add("dragging");
    drawLinks(links, current);
    surfaceMoved();
  };
  const hold = () => {
    current.slots.canvas.classList.add("moving");
    captureGesture(handle, event.pointerId, move, end);
  };
  const end = (next: PointerEvent) => {
    current.slots.canvas.classList.remove("moving");
    item.classList.remove("dragging");
    if (current !== view) return;
    if (next.type !== "pointerup") {
      if (drag.moved) draw();
      return;
    }
    swallow = drag.moved || toggle;
    if (drag.moved) {
      saveMove(current, id, scope, ids, delta.x, delta.y);
      if (links.parentNode) patch(links.parentNode, [held(links), ...orderedNodes(current, nodes).map(held)]);
    }
    else if (toggle) togglePicked(nodes, scope, id);
    // Pressed through another plate's band, so the browser's own click goes to neither.
    else if (target !== event.target) item.querySelector<HTMLElement>(".plate-open")?.click();
  };
  if (!target.closest("[data-on-plate]")) return hold();
  whenDragged(event, (next) => {
    if (current !== view || gestureBlocked(current)) return;
    hold();
    move(next);
  });
}

// The zone opening or folding (ticket #840), whose move the next draw plays once.
let flying: { zone: string; opening: boolean } | null = null;
// How long an opening or a fold flies (spec #834, "Animation"), and its ease.
const flightTime = 200;
const flightEase = "cubic-bezier(.2, .8, .2, 1)";

// Whether Daniel saved `zone` open, rather than a playing brief opening it.
const savedOpen = (current: MapView, zone: string) => current.state.user.open?.includes(zone) ?? false;

// Opens or folds `zone` of the map shown, saved per project, and draws it with its move; a past commit's map, a zone the map lacks, one
// already so, or one only a playing brief holds open changes nothing.
function setOpen(zone: string, opening: boolean) {
  const current = view;
  if (!current || current.scrub || !current.doc.zones.some((each) => each.id === zone) || current.open.has(zone) === opening) return;
  if (!opening && !savedOpen(current, zone)) return;
  const user = current.state.user;
  user.open = opening ? [...new Set([...(user.open ?? []), zone])] : (user.open ?? []).filter((id) => id !== zone);
  invoke("map_set_open", { project: current.project, zone, open: opening }).catch(unsaved("map_set_open", "The zone's open or closed state was not saved."));
  flying = { zone, opening };
  draw();
}

/** Opens zone `id` in place, as its + does (for the zone's sheet and the PR brief). */
export const openZone = (id: string) => setOpen(id, true);
/** The zones the map shown draws open; none before a map is drawn. */
export const openZones = (): ReadonlySet<string> => view?.open ?? new Set();

// The move of an opening or a fold (`flights`), on the nodes just drawn: each flies from the box it came from to its own, fading in, scaled
// about its centre. None under reduced motion; the camera moves the world, so a pan or a zoom never plays it again.
function fly(zone: string, opening: boolean, current: MapView, nodes: Map<string, HTMLElement>) {
  const spot = current.positions[zone];
  if (!spot || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  for (const { id, from, to } of flights(zone, spot, current.inside[zone] ?? {}, opening, current.sizes)) nodes.get(id)?.animate(flightFrames(from, to), { duration: flightTime, easing: flightEase });
}
const flightFrames = (from: Box, to: Box): Keyframe[] => [
  { translate: `${from.x - to.x}px ${from.y - to.y}px`, scale: `${from.w / to.w} ${from.h / to.h}`, opacity: 0, transformOrigin: "0 0" },
  { translate: "0px 0px", scale: "1 1", opacity: 1, transformOrigin: "0 0" },
];

let lawDraftPanel: ReturnType<typeof mapLawDraft> | null = null;

// Draws the map that shows. The focus of a control that went with the draw, one of the head's, the ⋯ menu's or the free map's, goes to the
// map, never to another action (#1566).
function draw() {
  const focused = document.activeElement as HTMLElement | null;
  const boxes = [...["map-build", "map-explain", "map-more", "map-actions"].map((id) => element(id)), element("map-body").querySelector(".map-scan")];
  const passing = !!focused && boxes.some((box) => box?.contains(focused));
  drawShown();
  if (!passing) return;
  const now = document.activeElement;
  if (now === focused ? !focused.checkVisibility() : !now || now === document.body) (view?.slots.canvas ?? surface ?? element("map")).focus({ preventScroll: true });
}

function drawShown() {
  const build = draftFor(loaded);
  if (!build || build === "asking") element("map-build").hidden = true;
  const unverifiedSave = !!build && build !== "asking" && (build.save?.state === "saving" || build.save?.state === "failed");
  const body = element("map-body");
  const built = !unverifiedSave && loaded?.from === "checkout" ? body.querySelector<HTMLElement>(".map-drafting .map-canvas") : null;
  drawHead(unverifiedSave ? null : loaded);
  const past = loaded?.status === "loaded" ? scrub : null;
  // A Map diff draws its own copy of today's map, with the PR's added and removed items in it; a past commit draws without it.
  const shown = loaded?.status === "loaded" && !past && diff?.source ? diff : null;
  const doc = !unverifiedSave && loaded?.status === "loaded" && loaded.source !== null ? parseMap(past?.source ?? shown?.source ?? loaded.source) : null;
  element("pre-flight-button").hidden = !doc?.ok;
  // The live map's row has its place before the map is measured under it (#1685).
  element("map-row").classList.toggle("live", !!doc?.ok && !past && !timeline);
  const misted = doc?.ok && !past && !timeline && doc.parts.some((part) => own(loaded?.fog, part.id));
  const laws = element("map-law-draft");
  if ((loaded?.from === "checkout" || loaded?.from === "default-branch") && doc?.ok && !past && !shown && !timeline) {
    const map = lawMap(loaded);
    if (lawDraftPanel?.project !== loaded.project || lawDraftPanel.map !== map) lawDraftPanel = mapLawDraft(laws, loaded.project, map, doc);
    lawDraftPanel.show(doc);
  } else if (lawDraftPanel) {
    lawDraftPanel = null;
    laws.hidden = true;
    laws.replaceChildren();
  }
  if (!doc?.ok || loaded?.from !== "checkout") element("map-ready").hidden = true;
  if (loaded && doc?.ok) {
    element("map-explain").replaceChildren();
    drawMenu(loaded, false);
    drawMap(body, loaded, doc, past, shown, built);
    if (misted) introduce("mist");
    if (!past && !shown && loaded.from === "checkout" && doc.parts.length) markMap("live", loaded.project);
    return;
  }
  view = null;
  arrangementControls();
  selection.clear();
  const unreadable = loaded && doc && !doc.ok ? { ...loaded, status: "unreadable" as const, note: doc.why } : loaded;
  drawFirstMap(body, unreadable);
}

function drawFirstMap(body: HTMLElement, unreadable: MapState | null) {
  const previousParts = surface?.dataset.parts;
  const wasBuilding = surface?.parentElement?.classList.contains("map-drafting");
  const scan = scanFor(unreadable);
  const draft = draftFor(unreadable);
  firstShowsNow(showsNow({ scrub, timeline }));
  // The build stays until the server verifies the save or Stop returns to the scan.
  const files = scanned?.scan && scanned.scan !== "asking" ? scanned.scan.files : {};
  const drafted = unreadable && scanned && draft && draft !== "asking" && drawDraft(body, unreadable, draft, draftActs(scanned), files);
  // The empty view explains an unreadable map or offers a prompt when the scan could not run.
  const acts = { ...freeActs, edit: editScan, redraw: draw, note: scanned?.note ?? null, draft: startDraft, restore: restoreMap, refused: scanned?.refused ?? null, placed: scanned?.placed ?? [], targets: placedTargets(scanned), choose: choosePlaced, makeParts };
  // A build draws the live map's own week line, which Ready then keeps in sight.
  if (!drafted) hideMapRow();
  const free = !drafted && unreadable && scan && scan !== "asking" && draft !== "asking" && drawScan(body, unreadable, scan, acts);
  if (drafted) {
    if (hasWords(draft.groups)) markMap("words", unreadable.project);
  } else if (free) {
    // Stop without a writer discards the draft. Frame the new scan
    // even when its parts have the same ids but the gaps closed.
    if (wasBuilding) rig = null;
    if (body.querySelector(".plate-open")) markMap("scan", unreadable.project);
  } else drawEmpty(body, unreadable);
  if (!free) element("map-explain").replaceChildren();
  drawMenu(drafted ? null : loaded, !!free);
  const canvas = body.querySelector<HTMLElement>(".map-scan .map-canvas");
  // In the sheet's place the free map has its part's panel, which stays across its draws and goes by itself (`map-here.ts`).
  const wasFree = currentSurface()?.kind === "scan";
  if (canvas) {
    // The sheet open on the map this scan or build replaces must not come back at Ready.
    if (!wasFree) layers.sheet?.close();
    startCamera(canvas, !drafted && previousParts !== canvas.dataset.parts);
  } else {
    observing?.disconnect();
    surface = null;
    if (unreadable?.status === "none") rig = null;
  }
  const slots = sideSlots();
  // Clear the previous map’s overlays. The banner keeps its live region across draws, and the not placed line, which a map's agents draw, its focus.
  [...(drafted || free ? [] : [slots.notPlaced]), slots.tray, slots.runs, ...(wasFree ? [] : [slots.sheet]), slots.drawer].forEach((slot) => slot.replaceChildren());
  syncSide(slots);
  // A scrubbed commit whose map cannot be read still shows the way back to now.
  unreadHooks.forEach((hook) => hook(slots.banner, scrub));
  showSurface(drafted || free || null);
}

async function restoreMap() {
  if (!project || !loaded?.backup) return;
  const path = project;
  try {
    const restored = await invoke("map_restore", { project: path });
    if (path !== project) return;
    await reloadMap();
    if (restored.exclude_failed && path === project && loaded?.source) {
      restoredUnexcluded.set(path, loaded.source);
      drawn = drawnParts = "";
      await reloadMap();
    }
  } catch (why) {
    unsaved("map_restore", `Could not restore the map. ${messageOf(why)}`)(why);
  }
}

async function trackMap(path: string) {
  try {
    await invoke("map_track", { project: path });
    if (path === project) await reloadMap();
  } catch (why) {
    unsaved("map_track", `Could not track the map. ${messageOf(why)}`)(why);
  }
}

function startMapMenu() {
  const more = element("map-more");
  const menu = element("map-actions");
  hint(more, "Map actions");
  hint(element("map-track"), "Let Git see system-map.json so you can commit it", "end");
  if (!("commandForElement" in more)) more.setAttribute("popovertarget", menu.id);
  menu.addEventListener("toggle", () => {
    if (menu.matches(":popover-open")) menu.querySelector<HTMLElement>("button:not([hidden])")?.focus();
  });
  element("map-track").addEventListener("click", () => {
    menu.hidePopover();
    if (project) void trackMap(project);
  });
  // The drawer opens for the ⋯ button, which has the focus back once it closes.
  for (const [id, drawer, tip] of [
    ["map-adjust", "adjust", "See where the loose files went, and what is left out; you can explain your map without it"],
    ["map-own-agent", "own", "Show a prompt to paste into your own agent in the project, instead of Explain my map"],
  ] as const) {
    hint(element(id), tip, "end").addEventListener("click", () => {
      menu.hidePopover();
      openScanDrawer(drawer, more);
    });
  }
  hint(element("map-restore"), "Put the last saved copy of system-map.json back in this checkout", "end").addEventListener("click", () => {
    menu.hidePopover();
    void restoreMap();
  });
  const start = element("map-start-over");
  start.addEventListener("click", async () => {
    if (isUnavailable(start) || loaded?.from !== "checkout" || !loaded.source) return;
    const { project: path, source } = loaded;
    menu.hidePopover();
    const lost = "This removes system-map.json from your checkout and returns to the scan. Your scan choices and any backup are kept.";
    if (!(await confirmed({ heading: "Start over?", lost, verb: "Start over" }))) return;
    try {
      await invoke("map_start_over", { project: path, source });
      if (path === project) {
        scanned = null;
        rig = null;
        await reloadMap();
      }
    } catch (why) {
      unsaved("map_start_over", `Could not start over. ${messageOf(why)}`)(why);
    }
  });
  const setup = element("keep-current-button");
  hint(setup, "Review the agent instructions and map check");
  setup.addEventListener("click", () => menu.hidePopover());
  startKeep(setup, () => project, draw);
  setup.addEventListener("click", () => element("map-keep").querySelector("button")?.focus());
}

/** Wires the view: the project menu, the window's focus and a merge the server saw. */
export function startMap(given: MapDeps) {
  deps = given;
  startBuildStrip(resumeRuns);
  window.addEventListener("resize", () => measureCanvas());
  hint(element("arrange-map-button"), "Arrange the whole map and fit it in view").addEventListener("click", () => arrangeMap(false));
  hint(element("undo-arrangement-button"), "Restore the prior positions and camera").addEventListener("click", () => arrangeMap(true));
  takeAddress();
  window.addEventListener("hashchange", takeAddress);
  startMapMenu();
  // Never on a timer: the focus and a merge.
  window.addEventListener("focus", () => {
    if (mapShown() && project !== null && !projectGone(project)) {
      refreshWeek();
      load(project, true).catch(failure("map"));
    }
  });
  listen<string>("map-landed", (landed) => {
    if (!mapShown() || landed !== project) return;
    readLanded(landed);
    updateLanded(landed);
    if (lawDraftPanel?.project === landed) void lawDraftPanel.refresh();
    landedHooks.forEach((hook) => hook(landed));
    // Even the first read can already be stale when a group lands (#1264).
    if (loaded?.status === "none" && scanned?.project === landed) settleDraft(scanned, "map_draft", readDraft(landed));
  });
}
