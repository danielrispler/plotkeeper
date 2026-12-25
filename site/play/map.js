import { holdsFocus } from "./overlay-focus.js";
import { forgetWeek, readWeek, refreshWeek } from "./map-week.js";
import { primary } from "./keys.js";
import { clearIntroductions, introduce } from "./introduce.js";
import { hasWords } from "./map-progress.js";
import { logStop, markMap } from "./stop-rules.js";
import { availability, confirmed, element, failure, held, hint, invoke, isUnavailable, keyed, listen, mark, messageOf, newest, pageStore, patch, pressable, statusLine, svg, text } from "./dom.js";
import { cameraRig, firstCamera, fitCamera, offsetManualView, panTo, revealPan, zoomAt, zoomBand } from "./map-camera.js";
import { brokenParts, clickSlop, brokenText, counted, draftPrompt, dragMove, dragStart, effectiveTier, escapeMap, arrangeInside, resizeInside, drawnAs, flights, focusLines, frameSize, insideSpots, openSpots, openAt, own, points, plateSize, put, putAll, addressedSession, askedAddress, startProject, switchProject, wasRemoved, parseMap, organicLayout, placement, plateTitle, actorSize, sizeOf, lineTag, markPoints, readingOrder, rimPoint, rolledLines, tagWord, zoneOf, briefZones } from "./map-model.js";
import { copyButton } from "./copy-button.js";
import { askKeep, drawKeep, startKeep } from "./map-keep.js";
import { drawDraft, finishBuild, keepDraftEditor, startBuildStrip, forgetBar, startBuildBar, openingWords, replaceAsked } from "./map-draft.js";
import { askGit, checkoutWords, drawCommit } from "./map-finish.js";
import { BuildEdits, drawUnsaved } from "./map-unsaved.js";
import { drawEdits } from "./map-edits.js";
import { drawNewFiles } from "./map-place.js";
import { mapLawDraft } from "./law-draft.js";
import { drawUpdate, updateLanded } from "./map-update.js";
import { currentSurface, firstShowsNow, showSurface, surfaceMoved, surfaceZoomed } from "./map-surface.js";
import { drawScan, mapCanvas, openScanDrawer, scanSpots, placedRows, replayScan, restorePlacements } from "./map-scan.js";
import { recheckSeen } from "./seen.js";
import { knownProjects, listedProjects, projectGone } from "./projects.js";
import { studio } from "./state.js";
import { showErrorToast, unsaved } from "./toast.js";
export const showsNow = (view) => !view.scrub && !view.timeline;
const plateHooks = [];
const clickHooks = [];
const drawHooks = [];
const layers = {};
const freePressHooks = [];
export const onFreePress = (hook) => void freePressHooks.push(hook);
const freeWeekHooks = [];
export const onFreeWeek = (hook) => void freeWeekHooks.push(hook);
export const onPlate = (hook) => void plateHooks.push(hook);
export const onPlateClick = (hook) => void clickHooks.push(hook);
const zoneHooks = [];
const zoneClickHooks = [];
export const onZone = (hook) => void zoneHooks.push(hook);
export const onZoneClick = (hook) => void zoneClickHooks.push(hook);
const landedHooks = [];
export const onMapLanded = (hook) => void landedHooks.push(hook);
const weekHooks = [];
export const onWeek = (hook) => void weekHooks.push(hook);
export const onDraw = (hook) => void drawHooks.push(hook);
const readHooks = [];
export const onBuildRead = (hook) => void readHooks.push(hook);
const linkHooks = [];
export const onLinks = (hook) => void linkHooks.push(hook);
const unreadHooks = [];
export const onUnread = (hook) => void unreadHooks.push(hook);
export const registerLayer = (name, layer) => {
    layers[name] = layer;
};
const cameraHooks = [];
export const onCamera = (hook) => void cameraHooks.push(hook);
let deps;
let project = null;
let loaded = null;
let unread = false;
let view = null;
let drawn = "";
let scrub = null;
let timeline = false;
let rig = null;
let surface = null;
let scaleShown = 1;
let area = null;
let observing = null;
let revealed = null;
let diff = null;
let lit = null;
let hovered = null;
let selectionScope;
let selection = new Set();
let scanned = null;
const scanState = (project) => ({
    project, base: null, placed: [], own: [], scan: undefined, note: null, edits: Promise.resolve(), refused: null,
    starting: false, draft: "asking", buildEdits: new BuildEdits(), draftNote: null, stopping: false, saving: false,
});
let excludeFailed = false;
const restoredUnexcluded = new Map();
const latestDraft = newest();
export const mapShown = () => document.body?.classList.contains("map-open") === true;
export const shownProject = () => project;
export const currentMap = () => view;
export const firstMapShows = () => {
    if (project === null ? !started : loaded === null && !unread && !projectGone(project))
        return null;
    return element("map-body").querySelector(".map-scan, .map-empty > .status-loading") !== null;
};
export const shownAnswer = () => (project === null ? null : { project, name: name(project), consent: loaded?.pr_consent ?? null });
export const nameIn = (view, id) => view?.doc.parts.find((part) => part.id === id)?.name ?? view?.doc.actors.find((actor) => actor.id === id)?.name ?? id;
export const currentScrub = () => scrub;
export function setScrub(to) {
    scrub = to;
    draw();
}
export function setTimelineView(on) {
    if (on === timeline)
        return;
    timeline = on;
    draw();
}
export function setBrief(to, needs) {
    if (to === diff && JSON.stringify(needs) === JSON.stringify(lit))
        return;
    [diff, lit] = [to, needs];
    draw();
}
const latest = newest();
const readAgainOnFailure = (read) => read().catch(() => read());
const readDraft = (project) => readAgainOnFailure(() => invoke("map_draft", { project }));
const appearedNotice = (path, draft) => {
    if (draft?.save?.state === "appeared" && path === project && mapShown())
        showErrorToast("A map appeared in this project, so yours was not saved");
};
async function load(path, fetch) {
    const pending = pendingViews.get(path);
    const writes = layoutWrites.get(path);
    const reply = await latest((writes ?? Promise.resolve()).then(async () => {
        const state = await readAgainOnFailure(() => invoke("map_state", { project: path, fetch }));
        const build = state.from === "checkout" || (scanned?.project === path && state.status !== "none") ? await readDraft(path) : null;
        appearedNotice(path, build);
        return { state, build };
    })).catch((e) => {
        if (path === project && loaded === null) {
            unread = true;
            draw();
        }
        throw e;
    });
    if (!reply || path !== project || !mapShown())
        return;
    const { state, build } = reply;
    if (writes !== layoutWrites.get(path))
        return load(path, fetch);
    excludeFailed = (build?.save?.state === "saved" && state.source === build.map && build.save.exclude_failed) || (!!state.source && restoredUnexcluded.get(path) === state.source);
    if (state.from === "checkout" && (scanned?.project === path || build?.save?.state === "failed" || build?.save?.state === "saving")) {
        const asked = scanned?.project === path ? scanned : scanState(path);
        asked.buildEdits.receipt(build);
        asked.draft = build;
        scanned = asked;
    }
    if (state.status === "loaded" && state.from === "checkout" && !state.personal)
        askGit(path, draw);
    const recent = pendingViews.get(path) ?? pending;
    if (recent)
        state.user.view = recent;
    const key = JSON.stringify([state, build]);
    if (key === drawn && (view || element("map-body").querySelector(".map-scan")))
        return;
    drawn = key;
    loaded = state;
    draw();
}
const lastViewed = pageStore("project");
let asked = { project: null, session: null };
let listed = false;
function takeAddress() {
    const now = askedAddress(location.hash);
    if (now.project === null && now.session === null)
        return;
    history.replaceState(null, "", location.pathname + location.search);
    asked = now;
    showEnded(false);
    applyAddress();
}
function applyAddress() {
    if (started && asked.project !== null) {
        const path = asked.project;
        asked = { ...asked, project: null };
        if (knownProjects().includes(path))
            openMap(path);
    }
    if (listed && asked.session !== null) {
        const session = addressedSession(asked.session, studio.listed);
        asked = { ...asked, session: null };
        if (session)
            deps.select(session.id);
        showEnded(session === null);
    }
}
export function listRead() {
    listed = true;
    applyAddress();
}
function showEnded(shown) {
    const line = element("map-address");
    line.hidden = !shown;
    if (!shown)
        return line.replaceChildren();
    const history = pressable(text("button", "History", "quiet small"), null, () => deps.history());
    line.replaceChildren("That session has ended. ", hint(history, "Show the ended and cleared sessions"));
}
export function openMap(path) {
    const field = document.activeElement;
    if (field?.classList.contains("map-drafting-in") && field instanceof HTMLElement)
        field.blur();
    if (path !== project) {
        element("map-ready").hidden = true;
        clearIntroductions();
        switchProject(layers);
        selection.clear();
        area = null;
        [scrub, rig, revealed, diff, lit, hovered] = [null, null, null, null, null, null];
        if (project !== null)
            showEnded(false);
    }
    forgetWeek();
    project = path;
    loaded = null;
    unread = false;
    view = null;
    drawn = "";
    scanned = null;
    excludeFailed = false;
    pendingPress = null;
    if (path !== null)
        lastViewed.set(path);
    element("bar-project").textContent = path === null ? "plotkeeper" : name(path);
    hint(element("bar-project"), path ?? "plotkeeper");
    deps.shown();
    recheckSeen();
    draw();
    if (path !== null && !projectGone(path)) {
        logStop("map-open", path);
        load(path, true).catch(failure("map"));
    }
}
let started = false;
let saved = [];
export function projectsChanged() {
    const first = !started;
    started = true;
    const wanted = first ? asked.project : null;
    if (first)
        asked = { ...asked, project: null };
    const [before, now] = [saved, knownProjects()];
    saved = now;
    if (project === null) {
        const opening = startProject([wanted, lastViewed.get()], now, listedProjects());
        if (first || opening !== null)
            openMap(opening);
        return;
    }
    if (wasRemoved(project, before, now))
        return openMap(startProject([], now, listedProjects()));
    if (projectGone(project) !== (element("map-body").querySelector(".map-gone") !== null))
        openMap(project);
}
export const reloadMap = () => (project === null ? Promise.resolve() : load(project, false));
export function resumeRuns() {
    void invoke("runs_resume").then(reloadMap).catch(failure("runs_resume", "error"));
}
const mapGutter = 32;
const mapHeadroom = 52;
const unmoved = { scale: 1, x: 0, y: 0 };
function applyCamera(glide) {
    const world = surface?.firstElementChild;
    if (!surface || !rig || !world)
        return;
    const { scale, x, y } = rig.shown();
    const band = zoomBand(scale, world.querySelector(".zone-frame") !== null);
    const previousBand = world.dataset.zoomBand;
    if (previousBand !== band) {
        world.dataset.zoomBand = band;
        const focused = document.activeElement;
        if (focused && world.contains(focused) && !focused.checkVisibility()) {
            focused.closest(".plate, .zone-frame")?.querySelector(".plate-open")?.focus({ preventScroll: true });
        }
    }
    world.classList.toggle("glide", glide && previousBand === band && !matchMedia("(prefers-reduced-motion: reduce)").matches);
    world.style.transformOrigin = "0 0";
    world.style.transform = `translate(${x}px, ${y}px) scale(${scale})`;
    surface.style.setProperty("--cam-x", `${x}px`);
    surface.style.setProperty("--cam-y", `${y}px`);
    surface.style.setProperty("--cam-scale", String(scale));
    if (scale !== scaleShown)
        surfaceZoomed(surface);
    scaleShown = scale;
}
const saving = new Map();
const pendingViews = new Map();
function saveCamera(path, to) {
    queueLayout(path, () => invoke("map_save_view", { project: path, view: to }).catch(failure("map_save_view")).finally(() => {
        if (pendingViews.get(path) === to)
            pendingViews.delete(path);
    }));
}
function moveCamera(to, glide, mode = "yours") {
    if (!rig?.move(to, mode))
        return;
    applyCamera(glide);
    cameraHooks.forEach((hook) => hook());
    rememberCamera(offsetManualView(rig.user(), area?.headHeight ?? 0));
}
function rememberCamera(to) {
    const path = project;
    if (path === null || view?.scrub)
        return;
    pendingViews.set(path, to);
    clearTimeout(saving.get(path));
    saving.set(path, setTimeout(() => {
        saving.delete(path);
        saveCamera(path, to);
    }, 400));
}
export function lendCamera(camera) {
    rig?.lend(camera);
    arrangementControls();
    applyCamera(true);
    cameraHooks.forEach((hook) => hook());
}
export function giveCameraBack() {
    rig?.giveBack();
    arrangementControls();
    applyCamera(true);
}
const drawnSize = (current, id) => {
    const inside = current.open.has(id) ? current.inside[id] : undefined;
    return inside ? frameSize(inside, current.sizes) : sizeOf(current.sizes, id);
};
function drawnScan(canvas) {
    const { at, inside } = scanSpots(canvas) ?? { at: {}, inside: {} };
    return { slots: { canvas }, positions: at, sizes: {}, open: new Set(Object.keys(inside)), inside };
}
export function drawnBounds(current, ids) {
    const nodes = current.slots.canvas.querySelectorAll(".plate, .zone-frame, .actor");
    const boxes = [...nodes].flatMap((node) => {
        const id = node.dataset.id;
        const at = id && own(current.positions, id);
        return at && (!ids || ids.has(id)) ? [{ ...at, ...drawnSize(current, id) }] : [];
    });
    return boxes.length ? boundsOf(boxes) : null;
}
function boundsOf(boxes) {
    return {
        x0: Math.min(...boxes.map((b) => b.x - b.w / 2)), y0: Math.min(...boxes.map((b) => b.y - b.h / 2)),
        x1: Math.max(...boxes.map((b) => b.x + b.w / 2)), y1: Math.max(...boxes.map((b) => b.y + b.h / 2)),
    };
}
function framed(frame, box, canvas, over = 0) {
    const top = over + mapHeadroom - mapGutter;
    const fit = frame(box, { w: canvas.w, h: canvas.h - top }, mapGutter);
    return { ...fit, y: fit.y + top };
}
function scanBoxOver(canvas) {
    const box = canvas.parentElement?.querySelector(".map-scan-box");
    return box ? box.getBoundingClientRect().bottom - canvas.getBoundingClientRect().top : 0;
}
function fittedCamera(current = view, first = false) {
    const canvas = current?.slots.canvas ?? surface;
    if (!canvas?.clientWidth || !canvas.clientHeight)
        return null;
    const box = drawnBounds(current ?? drawnScan(canvas));
    if (!box)
        return unmoved;
    return framed(first ? firstCamera : fitCamera, box, canvasSize(canvas), scanBoxOver(canvas));
}
export function fitMap() {
    const fitted = mapShown() && fittedCamera();
    if (fitted)
        moveCamera(fitted, true, "fitted");
}
const canvasSize = (canvas) => ({ w: canvas.clientWidth, h: canvas.clientHeight });
const insidePairs = (inside) => Object.fromEntries(Object.entries(inside).map(([id, spots]) => [id, pairs(spots)]));
const undoArrangements = new Map();
const arranging = new Set();
const structureOf = (current) => JSON.stringify([
    current.doc.parts.map(part => [part.id, own(current.zoneOf, part.id)]).sort(),
    current.doc.zones.map(zone => zone.id).sort(), current.doc.actors.map(actor => actor.id).sort(),
]);
function arrangementControls() {
    const current = view;
    const editable = current !== null && showsNow(current) && !diff && !lit && !rig?.lent();
    const undo = editable && undoArrangements.get(current.project);
    if (undo && undo.structure !== structureOf(current))
        undoArrangements.delete(current.project);
    element("arrange-map-button").hidden = !editable;
    element("undo-arrangement-button").hidden = !editable || !undoArrangements.has(current.project);
}
function arrangeMap(undo) {
    const current = view;
    if (!current || !rig || !showsNow(current) || diff || lit || rig.lent() || arranging.has(current.project)
        || current.slots.canvas.matches(".moving, .resizing, .panning"))
        return;
    const path = current.project, { doc, sizes } = current;
    if (pendingEdits.has(path)) {
        arranging.add(path);
        void layoutWrites.get(path)?.then(() => {
            arranging.delete(path);
            if (view?.project === path)
                arrangeMap(undo);
        });
        return;
    }
    const structure = structureOf(current);
    const zones = doc.zones.map(({ id }) => ({ id, parts: zoneParts(current, id).map(part => part.id) }));
    const items = [...doc.parts, ...doc.actors];
    const ids = new Set([...items.filter(item => own(current.zoneOf, item.id) === undefined), ...zones].map(item => item.id));
    if (!ids.size)
        return;
    const previous = rig.user();
    const prior = { positions: pairs(Object.fromEntries(Object.entries(current.positions).filter(([id]) => ids.has(id)))), inside: insidePairs(current.inside), view: offsetManualView(previous, area?.headHeight ?? 0) };
    let next = undo ? undoArrangements.get(path)?.before : undefined;
    if (!undo) {
        const area = canvasSize(current.slots.canvas);
        if (!area.w || !area.h)
            return;
        const { save, inside } = organicLayout(items, doc.links, zones, current.open, area, sizes);
        const boxes = Object.entries(save).map(([id, at]) => ({ ...at, ...drawnSize({ ...current, inside }, id) }));
        const fitted = framed(fitCamera, boundsOf(boxes), area);
        next = { positions: pairs(save), inside: insidePairs(inside), view: { ...fitted, mode: "fitted" } };
    }
    if (!next)
        return;
    const layout = next;
    const pending = saving.has(path) ? pendingViews.get(path) : undefined;
    clearTimeout(saving.get(path));
    saving.delete(path);
    pendingViews.delete(path);
    arranging.add(path);
    queueLayout(path, () => invoke("map_save_layout", { project: path, layout }).then(() => {
        if (undo)
            undoArrangements.delete(path);
        else
            undoArrangements.set(path, { before: prior, structure });
        if (project !== path || !loaded)
            return;
        applyLayout(loaded.user, layout);
        loaded.user.view = layout.view;
        if (rig?.user() === previous)
            rig.setUser(offsetManualView(layout.view, -(area?.headHeight ?? 0)));
        const restoreFocus = undo && document.activeElement === element("undo-arrangement-button");
        draw();
        cameraHooks.forEach(hook => hook());
        if (restoreFocus && !element("arrange-map-button").hidden)
            element("arrange-map-button").focus({ preventScroll: true });
    }).catch((e) => {
        unsaved("map_save_layout", "The new map layout was not saved.")(e);
        if (pending && !pendingViews.has(path)) {
            pendingViews.set(path, pending);
            saveCamera(path, pending);
        }
    }).finally(() => arranging.delete(path)));
}
export const mapEscape = () => void escapeMap(layers);
const sideSlots = () => ({ side: element("map-side"), notPlaced: element("map-not-placed"), tray: element("map-tray"), runs: element("map-runs"), sheet: element("map-sheet"), drawer: element("map-drawer"), banner: element("map-banner") });
export const syncSide = (slots = view?.slots ?? sideSlots()) => {
    slots.side.hidden = ![slots.notPlaced, slots.runs, slots.sheet, slots.drawer].some((slot) => slot.childElementCount > 0);
    const shown = view && view.slots === slots ? view : null;
    const lines = shown?.slots.canvas.querySelector(".map-links");
    if (shown && lines)
        refocus(lines, shown);
    const focus = shown ? sheetOn(slots.sheet) : null;
    if (focus === revealed)
        return;
    revealed = focus;
    if (focus !== null)
        revealParts([focus]);
};
function clearBand(canvas) {
    const area = canvas.getBoundingClientRect();
    const panel = element("map-panel");
    const card = canvas.parentElement?.querySelector(".map-drafting-panel:not([hidden])")
        ?? [element("map-sheet"), element("map-drawer")].find((slot) => slot.childElementCount > 0);
    const left = panel.hidden ? 0 : Math.max(0, panel.getBoundingClientRect().right - area.left);
    const right = card ? Math.min(area.width, card.getBoundingClientRect().left - area.left) : area.width;
    return { left, right };
}
export function revealParts(ids) {
    if (view)
        revealOnCanvas(ids);
}
function revealOnCanvas(ids) {
    const shown = view;
    const canvas = shown?.slots.canvas ?? surface;
    if (!canvas?.clientWidth || !rig || rig.lent())
        return;
    const bounds = shown
        ? drawnBounds(shown, new Set(ids.map((id) => drawnAs(shown.zoneOf, id, shown.open))))
        : drawnBounds(drawnScan(canvas), new Set(ids));
    if (!bounds)
        return;
    const to = revealPan(rig.user(), bounds.x0, bounds.x1, clearBand(canvas), mapGutter);
    if (to !== rig.user())
        moveCamera(to, true);
}
const name = (path) => path.split("/").filter(Boolean).pop() ?? path;
function fromWords(state) {
    if (state.status === "loaded" && state.from === "checkout")
        return checkoutWords(state, excludeFailed);
    if (state.from !== "pending-pr" || !state.pending)
        return null;
    const pr = `PR #${state.pending.number}`;
    return state.pending.closed
        ? ["Map not in the repo", `${pr} closed without merging, so this map is plotkeeper's copy only`]
        : [`Map waiting on ${pr}`, `The map you accepted, shown from plotkeeper's copy until ${pr} merges`];
}
function drawHead(state) {
    drawUnsaved(project, reloadMap);
    const ref = element("map-ref");
    const from = state ? fromWords(state) : null;
    if (from) {
        [ref.textContent] = from;
        hint(ref, from[1]);
    }
    else {
        ref.textContent = state?.reference ? `${state.reference}${state.commit ? ` · ${state.commit.slice(0, 7)}` : ""}` : "";
        hint(ref, state?.note ?? "The branch this map was read from, as last fetched");
    }
    ref.hidden = !ref.textContent;
    const editableState = scrub ? null : state;
    drawCommit(element("map-commit"), editableState, draw);
    drawNewFiles(element("map-new-files"), element("map-place"), state, !scrub && !timeline, (placed) => {
        if (placed === project)
            load(placed, false).catch(failure("map"));
    });
    drawUpdate(element("map-drifted"), element("map-update"), state, !scrub && !timeline, (updated) => {
        if (updated === project)
            load(updated, false).catch(failure("map"));
    });
    drawProblems(state?.status === "loaded" ? state.problems : []);
    drawPending(editableState);
    drawEdits(element("map-edits"), editableState, (done) => {
        if (done === project)
            load(done, false).catch(failure("map"));
    });
}
let menuOf = null;
function drawMenu(state, free) {
    const menu = element("map-actions");
    const kind = free ? "free" : state?.status === "loaded" && !scrub && !timeline ? "live" : null;
    if (menuOf !== kind && menu.matches(":popover-open"))
        menu.hidePopover();
    menuOf = kind;
    element("map-more").hidden = kind === null;
    for (const id of ["map-adjust", "map-own-agent"])
        element(id).hidden = kind !== "free";
    element("map-restore").hidden = kind !== "free" || state?.backup !== "set-aside";
    for (const id of ["keep-current-button", "map-start-over"])
        element(id).hidden = kind !== "live";
    element("map-track").hidden = kind !== "live" || !state?.personal || !!state.ignored_by;
    const ignored = element("map-ignored");
    ignored.hidden = kind !== "live" || !state?.ignored_by;
    ignored.textContent = state?.ignored_by ? `Ignored by ${state.ignored_by}` : "";
    availability(element("map-start-over"), "Remove the checkout map and return to the scan", state?.from === "checkout" ? null : state?.from === "default-branch" ? "Your map is in Git: use Update map" : "Only a checkout map can start over");
    drawKeep(element("map-keep"), element("keep-current-button"), state?.project ?? project, kind === "live", state?.personal);
}
const problemsShown = 3;
function drawProblems(problems) {
    const box = element("map-problems");
    const key = JSON.stringify(problems);
    if (box.dataset.key === key)
        return;
    box.dataset.key = key;
    box.hidden = problems.length === 0;
    if (!problems.length)
        return box.replaceChildren();
    const count = `system-map check found ${problems.length} ${problems.length === 1 ? "problem" : "problems"}`;
    const list = text("ul", "", "map-problems-list");
    list.append(...problems.slice(0, problemsShown).map((problem) => text("li", problem)));
    const more = problems.length > problemsShown ? [text("p", `and ${problems.length - problemsShown} more`, "map-problems-more")] : [];
    const copy = copyButton("Copy all the problems", "Copy every problem the check found, to give to your agent", () => `${count} in system-map.json:\n${problems.map((p) => `- ${p}`).join("\n")}`);
    const head = text("div", "", "map-problems-head");
    head.append(text("p", `${count}; the map is drawn as it reads`, "map-problems-title"), copy);
    box.replaceChildren(head, list, ...more);
}
let pendingPress = null;
function drawPending(state) {
    const box = element("map-pending");
    const closed = state?.status === "loaded" && state.from === "pending-pr" && state.pending?.closed ? state.pending : null;
    const press = pendingPress?.project === state?.project ? pendingPress : null;
    const key = closed ? JSON.stringify([state?.project, closed, press]) : "";
    if (box.dataset.key === key)
        return;
    box.dataset.key = key;
    box.hidden = !closed;
    if (!closed || !state)
        return box.replaceChildren();
    const asked = state.project;
    const busy = press?.busy ?? null;
    box.setAttribute("aria-busy", String(busy !== null));
    const waiting = busy ? "Wait until the press on its way is done" : null;
    const folder = closed.path.slice(0, closed.path.lastIndexOf("/")) || closed.path;
    const write = text("button", "", "btn small primary");
    write.append("Write system-map.json to ", Object.assign(text("span", folder, "map-drafting-path"), { translate: false }));
    pressable(write, null, () => {
        if (!isUnavailable(write))
            pressPending(asked, "write", () => writeFile(asked));
    });
    write.dataset.key = "pending write";
    availability(write, `Write ${closed.path} into your checkout, uncommitted, and drop plotkeeper's copy`, waiting);
    const pr = pressable(text("button", busy === "pr" ? openingWords : "Open a draft PR", "btn small"), null, () => {
        if (!isUnavailable(pr))
            pressPending(asked, "pr", () => invoke("map_pending_pr", { project: asked }));
    });
    pr.dataset.key = "pending pr";
    availability(pr, "Open a new draft PR with this map on a new branch, writing nothing to your checkout", waiting ?? closed.pr_muted);
    const discard = pressable(text("button", "Discard", "btn small"), null, async () => {
        if (isUnavailable(discard))
            return;
        const lost = "plotkeeper's copy of the map is deleted, and this repository has no map again: the scan returns, to draft one anew. The closed PR stays on GitHub.";
        if (await confirmed({ heading: "Discard the accepted map?", lost, verb: "Discard map" }))
            pressPending(asked, "discard", () => invoke("map_pending_discard", { project: asked }));
    });
    discard.dataset.key = "pending discard";
    availability(discard, "Delete plotkeeper's copy of this map", waiting);
    const line = text("p", `PR #${closed.number} closed without merging, so this map is only plotkeeper's copy. Keep it in your checkout, open a new draft PR, or discard it.`, "map-pending-line");
    const actions = text("div", "", "map-pending-actions");
    actions.setAttribute("role", "group");
    actions.setAttribute("aria-label", "What to do with the map");
    actions.dataset.key = "pending actions";
    actions.append(write, pr, discard);
    const shown = [line, actions];
    if (press?.note) {
        const note = text("p", `That did not go through: ${press.note}. Try it again.`, "map-scan-why");
        note.setAttribute("role", "status");
        shown.push(note);
    }
    if (box.dataset.project !== asked)
        box.replaceChildren();
    box.dataset.project = asked;
    patch(box, shown);
}
function pressPending(asked, busy, run) {
    if (pendingPress?.project === asked && pendingPress.busy)
        return;
    const press = { project: asked, busy, note: null };
    pendingPress = press;
    draw();
    void run().then((done) => {
        press.busy = null;
        if (busy !== "discard" && done !== false)
            askKeep(asked);
    }, (why) => {
        failure(`map_pending_${busy}`)(why);
        [press.busy, press.note] = [null, messageOf(why)];
    }).then(() => {
        if (pendingPress !== press || asked !== project)
            return;
        draw();
        load(asked, false).catch(failure("map"));
    });
}
const lawWords = (law) => `${law.backing === "check" ? "Backed by a check" : "On trust"}: ${law.text}`;
export const lawMark = (law, key) => mark(keyed(text("span", "", `law-mark ${law.backing}`), key), lawWords(law));
export function sheetLawRow(law, key) {
    const row = text("li", "", "sheet-law");
    row.dataset.law = law.id;
    row.append(lawMark(law, key), text("span", law.text, "sheet-law-text"));
    return row;
}
export const brokenMark = (part) => mark(keyed(text("span", "", "law-broken"), `broken-${part}`), brokenText);
export function linkMark(ids, law, at) {
    const diamond = svg("rect", { class: `link-mark ${law.backing}`, width: "7", height: "7", x: "-3.5", y: "-3.5", transform: `translate(${at.x} ${at.y}) rotate(45)` });
    diamond.setAttribute("data-key", `link-mark-${ids.join(" ")}-${law.id}`);
    return mark(diamond, lawWords(law));
}
function scanFor(state) {
    if (state?.status !== "none" || project === null || projectGone(project))
        return null;
    const asked = scanned?.project === project ? scanned : scanState(project);
    scanned = asked;
    if (asked.scan === undefined) {
        asked.scan = "asking";
        settleDraft(asked, "map_draft", readDraft(asked.project));
        const done = (scan) => {
            asked.scan = scan;
            if (scan) {
                asked.base = scan;
                asked.placed = placedRows(scan.placements);
                asked.own = scan.choices.own;
                const dropped = restorePlacements(asked.placed, scan.choices.placed, placedTargets(asked));
                if (asked.placed.length || asked.own.length || dropped)
                    replay(asked, dropped);
            }
            if (scanned === asked && mapShown())
                draw();
        };
        readAgainOnFailure(() => invoke("map_scan", { project: asked.project })).then(done, (why) => {
            failure("map_scan")(why);
            done(null);
        });
    }
    return asked.scan;
}
function saveChoices(asked, own = asked.own) {
    const placed = Object.fromEntries(asked.placed.filter((row) => row.choice !== row.place).map((row) => [row.folder, row.choice]));
    return invoke("map_scan_save", { project: asked.project, choices: { placed, own } });
}
function editScan(edit) {
    const asked = scanned;
    if (!asked)
        return;
    asked.edits = asked.edits.then(async () => {
        const now = asked.scan;
        if (!now || now === "asking")
            return;
        const busy = element("map-body").querySelector(".map-scan");
        busy?.setAttribute("aria-busy", "true");
        try {
            const scan = await invoke("map_scan_edit", { project: asked.project, map: now.map, edit });
            const own = [...asked.own, edit];
            await saveChoices(asked, own);
            [asked.scan, asked.own] = [scan, own];
            asked.note = null;
        }
        catch (why) {
            failure("map_scan_edit")(why);
            asked.note = messageOf(why);
        }
        busy?.removeAttribute("aria-busy");
        if (scanned === asked && mapShown())
            draw();
    });
}
function replay(asked, dropped, change) {
    asked.edits = asked.edits.then(async () => {
        const base = asked.base;
        if (!base)
            return;
        const busy = element("map-body").querySelector(".map-scan");
        busy?.setAttribute("aria-busy", "true");
        try {
            if (change) {
                const before = change.rows.map((row) => row.choice);
                for (const row of change.rows)
                    row.choice = change.choice;
                try {
                    await saveChoices(asked);
                }
                catch (why) {
                    change.rows.forEach((row, i) => (row.choice = before[i] ?? row.choice));
                    throw why;
                }
            }
            const { scan, kept, failed } = await replayScan(base, asked.placed, asked.own, (map, edit) => readAgainOnFailure(() => invoke("map_scan_edit", { project: asked.project, map, edit })));
            if (failed)
                failure("map_scan_edit")(failed);
            const pruned = dropped || kept.length !== asked.own.length;
            [asked.scan, asked.own, asked.note] = [scan, kept, dropped ?? failed];
            if (pruned)
                await saveChoices(asked).catch(failure("map_scan_save", "error"));
        }
        catch (why) {
            asked.note = messageOf(why);
        }
        finally {
            busy?.removeAttribute("aria-busy");
            if (scanned === asked && mapShown())
                draw();
        }
    });
}
function choosePlaced(folder, choice) {
    const asked = scanned;
    const row = asked?.placed.find((each) => each.folder === folder);
    if (asked && row)
        replay(asked, null, { rows: [row], choice });
}
function makeParts() {
    const asked = scanned;
    const folders = new Set(asked?.base?.unrecognised.map((each) => each.folder));
    const rows = asked?.placed.filter((row) => folders.has(row.folder)) ?? [];
    if (asked && rows.length)
        replay(asked, null, { rows, choice: "new" });
}
const placedTargets = (asked) => {
    const doc = asked?.base ? parseMap(asked.base.map) : null;
    return doc?.ok ? doc.parts.map((part) => part.id) : [];
};
let freeWeek = null;
export const freeFacts = () => (scanned?.scan && scanned.scan !== "asking" ? { files: scanned.scan.files, week: freeWeek, unread: scanned.scan.unread_languages } : null);
const freeActs = {
    open: (part) => {
        freePressHooks.forEach((hook) => hook(part));
        revealOnCanvas([part]);
    },
    week: (answer) => {
        freeWeek = answer;
        freeWeekHooks.forEach((hook) => hook());
    },
};
function draftFor(state) {
    const draft = scanned?.project === project ? scanned.draft : null;
    if (!draft || draft === "asking")
        return state?.status === "none" ? draft : null;
    if (draft.save?.state === "saved" || draft.save?.state === "appeared")
        return null;
    if (state?.status === "none" || (state?.from === "checkout" && (draft.save?.state === "failed" || draft.save?.state === "saving")))
        return draft;
    return null;
}
function settleDraft(asked, command, request) {
    const pressed = command !== "map_draft";
    const drawn = () => {
        if (scanned === asked && mapShown())
            draw();
    };
    if (pressed) {
        request.then(() => {
            if (asked.draftNote === null)
                return;
            asked.draftNote = null;
            drawn();
        }, () => { });
    }
    latestDraft(request).then((draft) => {
        if (draft === undefined) {
            if (pressed)
                drawn();
            return;
        }
        asked.buildEdits.receipt(draft);
        asked.draft = draft;
        appearedNotice(asked.project, draft);
        if ((draft?.save?.state === "saved" || draft?.save?.state === "appeared") && scanned === asked && mapShown()) {
            load(asked.project, false).catch(failure("map"));
        }
        else
            drawn();
    }, (why) => {
        if (command === "map_draft_edit")
            return;
        failure(command)(why);
        if (asked.draft === "asking")
            asked.draft = null;
        else if (pressed)
            asked.draftNote = messageOf(why);
        drawn();
    });
}
function startDraft() {
    const asked = scanned;
    if (!asked || asked.starting)
        return;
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
                const canvas = scanned === asked && busy?.querySelector(".map-canvas");
                const spots = canvas && scanSpots(canvas);
                const layout = spots ? { positions: pairs(spots.save), inside: insidePairs(spots.inside) } : undefined;
                const draft = await latestDraft(invoke("map_draft_start", { project: asked.project, skeleton: now.map, ...(layout && { layout }) }));
                if (draft !== undefined)
                    asked.draft = draft;
                asked.refused = null;
            }
            catch (why) {
                markMap("cancel", asked.project);
                failure("map_draft_start")(why);
                asked.refused = messageOf(why);
            }
            busy?.removeAttribute("aria-busy");
        }
        asked.starting = false;
        if (scanned === asked && mapShown())
            draw();
    });
}
function draftActs(asked) {
    const { project } = asked;
    return {
        reveal: (id) => revealOnCanvas([id]),
        edit: (target, field, value, before) => {
            const { buildEdits } = asked;
            const part = target.id;
            const edit = { project, part, name: target.name, paths: "paths" in target ? target.paths : null, field, value, before };
            const request = asked.edits.then(async () => {
                if (!buildEdits.finished) {
                    try {
                        return await invoke("map_draft_edit", { project, part, [field]: value });
                    }
                    catch (why) {
                        if (messageOf(why) !== "There is no Map draft")
                            throw why;
                    }
                }
                await buildEdits.late(edit, reloadMap);
                return undefined;
            });
            asked.edits = request.then(() => { }, why => buildEdits.hold(edit, messageOf(why)));
            if (!buildEdits.finished)
                settleDraft(asked, "map_draft_edit", request);
        },
        retrySave: () => {
            if (asked.saving)
                return;
            asked.saving = true;
            draw();
            const request = invoke("map_draft_retry_save", { project }).finally(() => {
                asked.saving = false;
            });
            settleDraft(asked, "map_draft_retry_save", request);
        },
        saving: asked.saving,
        retry: (group) => settleDraft(asked, "map_draft_retry", invoke("map_draft_retry", { project, group })),
        undo: (part) => settleDraft(asked, "map_draft_undo", invoke("map_draft_undo", { project, part })),
        keep: (part) => settleDraft(asked, "map_draft_keep", invoke("map_draft_keep", { project, part })),
        stopping: asked.stopping,
        stop: async () => {
            if (asked.stopping)
                return;
            asked.stopping = true;
            draw();
            await asked.edits;
            const request = invoke("map_draft_stop", { project }).then((draft) => {
                if (!draft)
                    markMap("cancel", project);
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
async function writeFile(project) {
    const send = (replace) => invoke("map_pending_write", { project, ...(replace ? { replace } : {}) });
    let reply = await send();
    while (reply.kind === "replace") {
        if (!(await replaceAsked(reply.problem)))
            return false;
        reply = await send(reply.seen);
    }
    return true;
}
const installDocs = "https://github.com/danielrispler/plotkeeper/blob/main/docs/studio/plugin.md";
function drawEmpty(body, state) {
    const box = text("div", "", "map-empty");
    if (project !== null && projectGone(project)) {
        const gone = project;
        box.classList.add("map-gone");
        const remove = pressable(text("button", "Remove project", "btn"), null, () => deps.removeProject(gone));
        hint(remove, "Take this project off the list; its sessions stay in History");
        box.append(text("p", "This folder is gone", "map-empty-title"), statusLine("empty", `${gone} was moved or deleted. Its ended sessions stay in History`), remove);
    }
    else if (project === null) {
        const install = text("a", "How to install plotkeeper", "map-install");
        install.setAttribute("href", installDocs);
        install.setAttribute("target", "_blank");
        install.setAttribute("rel", "noreferrer");
        hint(install, "How to record the agents you start in your terminals: plotkeeper install");
        box.classList.add("map-fresh");
        box.append(text("p", "Run your agent in a repository; it appears here", "map-empty-title"), statusLine("empty", "plotkeeper follows each agent session and maps what it changes. Folders under /tmp aren't projects"), install);
    }
    else if (state === null) {
        const again = () => {
            unread = false;
            draw();
            if (project !== null)
                load(project, true).catch(failure("map"));
        };
        box.append(unread ? statusLine("error", "The map could not be read.", again) : statusLine("loading", "Reading the map…"));
    }
    else if (scanFor(state) === "asking" || (state.status === "none" && draftFor(state) === "asking")) {
        box.append(statusLine("loading", "Scanning this repository's folders…"));
    }
    else if (state.status === "not-git") {
        box.append(text("p", "Not a git repository: no map", "map-empty-title"), statusLine("empty", `${state.project} is not in a git repository, so it has no map to read or draft`));
    }
    else if (state.status === "unreadable") {
        box.append(text("p", "This map does not read", "map-empty-title"), statusLine("empty", state.note ?? ""));
    }
    else {
        const where = state.reference ?? "the default branch";
        box.append(text("p", "No map yet", "map-empty-title"), statusLine("empty", `${name(state.project)} has no system-map.json on ${where}`), statusLine("empty", "A map names your parts and their rules; changes light them up"));
        const draft = text("div", "", "map-draft-row");
        draft.append(text("pre", draftPrompt, "map-draft"), copyButton("Copy the prompt", "Copy this prompt, to paste into a session in the project", () => draftPrompt));
        box.append(statusLine("empty", "To draft one, give this to a session in the project:"), draft);
    }
    body.replaceChildren(box);
}
function sheetOn(slot) {
    const card = slot.querySelector("[data-part], [data-zone]");
    return card?.dataset.part ?? card?.dataset.zone ?? null;
}
const focusOf = (current) => hovered ?? sheetOn(current.slots.sheet);
export function drawLinks(layer, view, focus = focusOf(view)) {
    const lines = [];
    const marks = [];
    for (const line of rolledLines(view.doc.links, view.zoneOf)) {
        const at = rims(view, line.from, line.to);
        if (!at)
            continue;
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
function lawMarks(view, ids, laws, at, extra) {
    const points = markPoints(at.a, at.b, laws.length);
    return laws.flatMap((law, i) => {
        const point = points[i];
        if (!point)
            return [];
        const lawTag = own(view.diff?.laws, law.id);
        const ring = lawTag === "added" ? [svg("rect", { class: `link-ring${extra ? ` ${extra}` : ""}`, width: "13", height: "13", x: "-6.5", y: "-6.5", transform: `translate(${point.x} ${point.y}) rotate(45)` })] : [];
        const diamond = linkMark(ids, law, point);
        diamond.setAttribute("data-mark", `law:${law.id}`);
        diamond.setAttribute("data-law-link", law.on);
        if (lawTag)
            diamond.classList.add(`d-${lawTag}`);
        if (extra)
            diamond.classList.add(extra);
        return [...ring, diamond];
    });
}
function linkAlone(view, link, from, to, looks, marks) {
    const at = from === to ? null : rims(view, from, to);
    if (!at)
        return { lines: [], marks: [] };
    const zone = view.zoneOf[link.from];
    const laws = zone !== undefined && zone === view.zoneOf[link.to] ? view.doc.laws.filter((law) => law.on === link.id) : [];
    return {
        lines: [svg("line", { class: looks, "data-link": link.id, "data-mark": markOf(link.from, link.to), "data-from": link.from, ...ends(at) })],
        marks: lawMarks(view, [link.id], laws, at, marks),
    };
}
const gathered = (each) => ({ lines: each.flatMap((one) => one.lines), marks: each.flatMap((one) => one.marks) });
function exactNodes(view) {
    return gathered(view.doc.links.flatMap((link) => {
        if (!drawnExactly(view, link))
            return [];
        const tag = lineTag(view.diff, link.from, link.to);
        return [linkAlone(view, link, drawnAs(view.zoneOf, link.from, view.open), drawnAs(view.zoneOf, link.to, view.open), `link exact${tag ? ` d-${tag}` : ""}`, "exact")];
    }));
}
const drawnExactly = (view, link) => view.exact.has(link.id) && (link.from in view.zoneOf || link.to in view.zoneOf);
function rims(view, from, to) {
    const [p, q] = [view.positions[from], view.positions[to]];
    return p && q ? { a: rimPoint(p, drawnSize(view, from), q), b: rimPoint(q, drawnSize(view, to), p) } : null;
}
const ends = ({ a, b }) => ({ x1: String(a.x), y1: String(a.y), x2: String(b.x), y2: String(b.y) });
const markOf = (from, to) => `line:${[from, to].sort().join("|")}`;
function focusNodes(view, focus) {
    return gathered(focusLines(view.doc.links, view.zoneOf, focus, view.open).map(({ link, from, to }) => {
        const drawn = linkAlone(view, link, from, to, "link focus", "focus");
        return drawnExactly(view, link) ? { lines: drawn.lines, marks: [] } : drawn;
    }));
}
function focusLinkLaws(layer, lines) {
    const links = new Set(lines.map((line) => line.getAttribute("data-link")));
    for (const mark of layer.querySelectorAll(".link-mark")) {
        mark.classList.toggle("link-law-focus", links.has(mark.getAttribute("data-law-link")));
    }
}
function refocus(layer, view) {
    const focus = focusOf(view);
    if (layer.getAttribute("data-focus") === (focus ?? ""))
        return;
    layer.querySelectorAll(".focus").forEach((node) => node.remove());
    layer.querySelectorAll(".link:not(.exact)").forEach((line) => line.classList.toggle("dim", focus !== null));
    const focused = focusNodes(view, focus);
    const marks = layer.querySelector(".link-mark, .link-ring");
    for (const line of focused.lines)
        layer.insertBefore(line, marks);
    layer.append(...focused.marks);
    focusLinkLaws(layer, focused.lines);
    layer.setAttribute("data-focus", focus ?? "");
    linkHooks.forEach((hook) => hook(layer, view));
}
function pointable(node, id, current, links) {
    const point = (to) => {
        if (hovered === to)
            return;
        hovered = to;
        refocus(links, current);
    };
    const leave = () => {
        if (hovered === id)
            point(null);
    };
    node.addEventListener("pointerenter", () => point(id));
    node.addEventListener("pointerleave", leave);
    node.addEventListener("focusin", () => point(id));
    node.addEventListener("focusout", leave);
}
const place = (node, at) => {
    node.style.left = `${at.x}px`;
    node.style.top = `${at.y}px`;
};
const pairs = (spots) => Object.fromEntries(Object.entries(spots).map(([id, spot]) => [id, [spot.x, spot.y]]));
const isBroken = (current, parts) => showsNow(current) && parts.some((id) => brokenParts(current.state.ci).has(id));
const isUnverified = (current, part) => !own(current.diff?.parts, part) && showsNow(current) && own(current.state.not_verified, part) !== undefined;
function measure(current, items, saved, resting) {
    const sizes = {};
    const world = text("div", "", "map-world");
    world.dataset.zoomBand = "detail";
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
            if (!parts && isUnverified(current, item.id))
                button.append(text("span", "Not verified", "plate-unverified"));
        }
        const [name, caption] = plateWords(item);
        button.append(name, caption);
        if (parts)
            button.append(text("span", counted(parts.length, "part", "parts"), "plate-count"));
        plate.append(button);
        if (!parts && (resting || height !== undefined) && (isBroken(current, [item.id]) || (!current.timeline && current.doc.laws.some((law) => law.on === item.id)))) {
            const marks = text("div", "", "plate-marks");
            marks.append(text("span", "", "law-mark"));
            plate.append(marks);
        }
        if (width !== undefined)
            showSize(plate, { w: width, h: 0, ...(height !== undefined && { lines: 1 }) });
        world.append(plate);
        return { id: item.id, plate, caption, height };
    });
    if (!plates.length)
        return sizes;
    document.body.append(world);
    for (const { id, plate, caption, height } of plates) {
        const w = plate.offsetWidth, words = plate.getBoundingClientRect().height;
        if (height === undefined) {
            put(sizes, id, { w, h: resting ? Math.ceil(words) : plate.offsetHeight });
            continue;
        }
        const h = Math.max(height, plateSize.h, Math.ceil(words));
        put(sizes, id, { w, h, lines: 1 + Math.floor((h - words) / parseFloat(getComputedStyle(caption).lineHeight) + 0.01) });
    }
    world.remove();
    return sizes;
}
const measuredSizes = (current, saved) => ({
    ...Object.fromEntries(current.doc.actors.map((actor) => [actor.id, actorSize])),
    ...measure(current, [...current.doc.parts, ...current.doc.zones].filter((item) => own(saved.widths, item.id) !== undefined), saved, false),
});
function placeAll(body, state, doc, past, shown, of, open, built) {
    const saved = points(state.user.positions);
    const sizes = measuredSizes({ state, doc, zoneOf: of, scrub: past, timeline, diff: shown }, state.user);
    const items = [...doc.parts, ...doc.actors];
    const ghosts = shown ? [...Object.entries(shown.parts), ...Object.entries(shown.zones), ...Object.entries(shown.actors)].flatMap(([id, tag]) => (tag === "removed" ? [id] : [])) : [];
    const membership = doc.zones.map(({ id }) => ({ id, parts: doc.parts.flatMap(part => of[part.id] === id ? [part.id] : []) }));
    const first = built ?? (!Object.keys(saved).length && !Object.values(state.user.inside ?? {}).some(spots => Object.keys(spots).length)
        ? organicLayout(items, doc.links, membership, open, canvasSize(body), sizes) : null);
    const grown = {};
    const added = {};
    const zones = membership.map(({ id, parts }) => {
        const kept = points(own(state.user.inside, id));
        const grid = Object.keys(kept).length ? undefined : own(first?.inside, id);
        const { at, added: fresh } = grid ? { at: grid, added: grid } : insideSpots(parts, kept, sizes);
        const durable = Object.fromEntries(Object.entries(fresh).filter(([part]) => !past && !ghosts.includes(id) && !ghosts.includes(part)));
        if (Object.keys(durable).length)
            put(added, id, pairs(durable));
        const prior = Object.fromEntries(Object.entries(at).filter(([part]) => Object.hasOwn(kept, part)));
        const center = own(saved, id);
        if (center && Object.keys(prior).length && Object.keys(fresh).length) {
            const before = frameSize(prior, sizes);
            const anchored = (after) => ({ x: center.x + (after.w - before.w) / 2, y: center.y + (after.h - before.h) / 2 });
            put(saved, id, anchored(frameSize(at, sizes)));
            if (Object.keys(durable).length)
                put(grown, id, anchored(frameSize({ ...prior, ...durable }, sizes)));
        }
        return { id, parts, inside: at };
    });
    if (first) {
        for (const { id } of [...items, ...zones]) {
            const spot = own(first.save, id);
            if (!spot || own(of, id) || own(saved, id))
                continue;
            put(saved, id, spot);
            if (!past && !ghosts.includes(id))
                put(grown, id, spot);
        }
    }
    const { at, save } = placement(items, doc.links, saved, past ? [...items, ...zones].map((item) => item.id) : ghosts, zones, sizes);
    const positions = pairs({ ...save, ...grown });
    applyLayout(state.user, { positions, inside: added });
    const path = state.project;
    if (Object.keys(grown).length) {
        queueLayout(path, () => invoke("map_save_layout", { project: path, layout: { positions, inside: added } }).catch(failure("map_save_layout")));
    }
    else {
        if (Object.keys(positions).length)
            queueLayout(path, () => invoke("map_save_positions", { project: path, positions }).catch(failure("map_save_positions")));
        if (Object.keys(added).length)
            queueLayout(path, () => invoke("map_save_inside", { project: path, inside: added }).catch(failure("map_save_inside")));
    }
    const inside = Object.fromEntries(zones.map((zone) => [zone.id, zone.inside]));
    openAt(at, open, inside, sizes);
    return { at, inside, sizes };
}
function plateNode(part, current, links) {
    const { state, doc } = current;
    const tier = effectiveTier(part, state.user.tiers);
    const mist = showsNow(current) ? own(state.fog, part.id) : undefined;
    const tag = own(current.diff?.parts, part.id);
    const plate = text("div", "", `plate tier-${tier}${mist ? ` fog-${mist}` : ""}${tag ? ` d-${tag}` : ""}`);
    if (current.scrub?.parts.includes(part.id))
        plate.classList.add("commit-bracket");
    plate.dataset.id = part.id;
    plate.dataset.mark = `part:${part.id}`;
    const [fog, marks, chips] = [text("div", "", "plate-fog"), text("div", "", "plate-marks"), text("div", "", "plate-chips")];
    marks.append(...(current.timeline ? [] : doc.laws).filter((law) => law.on === part.id).map((law) => {
        const node = lawMark(law, `plate-${part.id}-${law.id}`);
        node.dataset.mark = `law:${law.id}`;
        const lawTag = own(current.diff?.laws, law.id);
        if (lawTag)
            node.classList.add(`d-${lawTag}`);
        return node;
    }));
    if (isBroken(current, [part.id])) {
        marks.append(brokenMark(part.id));
        plate.classList.add("broken");
    }
    const open = pressable(text("button", "", "btn plate-open"), null);
    if (tag)
        open.append(text("span", tagWord(tag), "plate-tag"));
    if (isUnverified(current, part.id)) {
        open.append(text("span", "Not verified", "plate-unverified"));
    }
    open.append(...plateWords(part));
    plate.append(fog, open, marks, chips);
    open.dataset.key = `plate ${part.id}`;
    hint(open, plateTitle(part));
    const context = { view: current, part, tier, plate, fog, marks, chips };
    plateHooks.forEach((hook) => hook(context));
    plate.addEventListener("click", () => clickHooks.forEach((hook) => hook(context)));
    resizeHandle(plate, part, current, links);
    pointable(plate, part.id, current, links);
    return plate;
}
export const zoneParts = (current, zone) => current.doc.parts.filter((part) => current.zoneOf[part.id] === zone);
function zoneNode(zone, current, links) {
    const parts = zoneParts(current, zone.id);
    const mists = showsNow(current) ? parts.flatMap((part) => own(current.state.fog, part.id) ?? []) : [];
    const mist = mists.includes("thick") ? "thick" : mists[0];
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
    plate.append(fog, open, ...(current.scrub || tag === "removed" ? [] : [zoneToggle(zone, true)]), marks, chips);
    const context = { view: current, zone, parts, plate, fog, marks, chips };
    zoneHooks.forEach((hook) => hook(context));
    plate.addEventListener("click", () => zoneClickHooks.forEach((hook) => hook({ view: current, zone, parts, plate, open: false })));
    resizeHandle(plate, zone, current, links);
    pointable(plate, zone.id, current, links);
    return plate;
}
const plateWords = (item) => [text("span", item.name, "plate-name"), text("span", item.caption, "plate-caption")];
function showSize(plate, size) {
    plate.classList.toggle("resized", !!size);
    plate.classList.toggle("set", size?.lines !== undefined);
    if (!size) {
        plate.style.removeProperty("width");
        return;
    }
    const { w, h, lines } = size;
    plate.style.width = `${w}px`;
    plate.style.setProperty("--resized-h", `${h}px`);
    if (lines !== undefined)
        plate.style.setProperty("--caption-lines", String(lines));
}
const layoutWrites = new Map();
function queueLayout(path, write) {
    layoutWrites.set(path, (layoutWrites.get(path) ?? Promise.resolve()).then(write));
}
const mergedSizes = (saved, sizes) => Object.fromEntries(Object.entries({ ...saved, ...sizes }).flatMap(([id, size]) => (size === null ? [] : [[id, size]])));
function applyLayout(user, layout) {
    if (layout.positions)
        user.positions = { ...user.positions, ...layout.positions };
    if (layout.widths)
        user.widths = mergedSizes(user.widths, layout.widths);
    if (layout.heights)
        user.heights = mergedSizes(user.heights, layout.heights);
    if (layout.inside)
        user.inside = { ...user.inside, ...Object.fromEntries(Object.entries(layout.inside).map(([id, spots]) => [id, { ...own(user.inside, id), ...spots }])) };
}
const pendingEdits = new Map();
function saveEdit(current, redraw, edit) {
    const path = current.project, user = current.state.user;
    const batch = pendingEdits.get(path) ?? { count: 0, redraw: false };
    pendingEdits.set(path, batch);
    batch.count++;
    batch.redraw ||= redraw;
    queueLayout(path, async () => {
        try {
            const layout = edit(user);
            if (!layout)
                return;
            await invoke("map_save_layout", { project: path, layout });
            applyLayout(user, layout);
            batch.redraw ||= view !== current;
            undoArrangements.delete(path);
        }
        catch (e) {
            batch.redraw = true;
            unsaved("map_save_layout", "The new map layout was not saved.")(e);
        }
        finally {
            if (--batch.count === 0) {
                pendingEdits.delete(path);
                if (loaded === current.state && batch.redraw)
                    draw();
            }
            arrangementControls();
        }
    });
}
function storedZone(current, user, id) {
    const saved = own(user.inside, id);
    return Object.fromEntries(zoneParts(current, id).flatMap(part => {
        const at = own(saved, part.id);
        return at ? [[part.id, { x: at[0], y: at[1] }]] : [];
    }));
}
function sizeFrame(current, zone, spot) {
    const frame = current.slots.canvas.querySelector(`.zone-frame[data-id="${CSS.escape(zone)}"]`);
    if (!frame)
        return;
    const size = drawnSize(current, zone);
    frame.style.width = `${size.w}px`;
    frame.style.height = `${size.h}px`;
    place(frame, spot);
}
const within = (least, most, size) => Math.max(least, Math.min(most, Math.round(size)));
const sameSize = (a, b) => a.w === b.w && a.h === b.h;
const startSize = (current, item, sizes, saved) => {
    const set = own(sizes, item.id);
    return set?.lines ? set : own(measure(current, [item], set ? saved : {}, true), item.id) ?? plateSize;
};
function resizeTo(current, item, from, want, still, at) {
    const { id } = item, zone = own(current.zoneOf, id);
    const wanted = want ? { widths: { [id]: within(200, 528, want.w) }, heights: { [id]: within(plateSize.h, 304, want.h) } } : {};
    const size = own(measure(current, [item], wanted, true), id) ?? from;
    const sizes = { ...at.sizes, [id]: size };
    if (!want)
        delete sizes[id];
    const shift = { x: (still.x === "left" ? 1 : -1) * (size.w - from.w) / 2, y: (still.y === "top" ? 1 : -1) * (size.h - from.h) / 2 };
    const spot = own(at.positions, zone ?? id);
    if (!spot)
        throw Error("The resized item is no longer on the map.");
    if (!zone)
        return { size, sizes, positions: { [id]: { x: spot.x + shift.x, y: spot.y + shift.y } }, inside: {} };
    const moved = resizeInside(spot, own(at.inside, zone) ?? {}, id, shift, at.sizes, sizes);
    return { size, sizes, positions: { [zone]: moved.spot }, inside: { [zone]: moved.inside } };
}
function startResize(plate, item, current, links, still) {
    const { id } = item, zone = own(current.zoneOf, id);
    const start = { sizes: current.sizes, positions: { ...current.positions }, inside: { ...current.inside } };
    const from = startSize(current, item, current.sizes, current.state.user);
    let size = from, previewed = false, automatic = false;
    return {
        from,
        to(want) {
            const next = resizeTo(current, item, from, want, still, start);
            if (want && sameSize(next.size, size))
                return;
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
            if (spot)
                place(plate, spot);
            drawLinks(links, current);
            surfaceMoved();
        },
        end(keep) {
            if (current !== view)
                return;
            if (!keep || (!automatic && sameSize(size, from))) {
                if (previewed)
                    draw();
                return;
            }
            const grown = { w: size.w - from.w, h: size.h - from.h };
            saveEdit(current, true, (user) => {
                const at = { sizes: measuredSizes(current, user), positions: points(user.positions), inside: zone ? { [zone]: storedZone(current, user, zone) } : {} };
                if (automatic && !own(at.sizes, id))
                    return null;
                const was = startSize(current, item, at.sizes, user);
                const next = resizeTo(current, item, was, automatic ? null : { w: was.w + grown.w, h: was.h + grown.h }, still, at);
                return { widths: { [id]: automatic ? null : next.size.w }, heights: { [id]: automatic ? null : next.size.h }, positions: pairs(next.positions), inside: insidePairs(next.inside) };
            });
        },
    };
}
const resizeSteps = { ArrowLeft: { w: -16, h: 0 }, ArrowRight: { w: 16, h: 0 }, ArrowUp: { w: 0, h: -16 }, ArrowDown: { w: 0, h: 16 } };
const movable = ".plate, .actor, .zone-head";
function pressed(event) {
    const target = event.target;
    if (!target.matches(".plate-edge"))
        return target;
    const under = document.elementsFromPoint(event.clientX, event.clientY).find((node) => node.closest(movable) && !node.closest(".plate-resize"));
    const [plate, next] = [target.closest(".plate"), under?.closest(movable)];
    if (!under || !plate || !next || next === plate)
        return target;
    const [a, b] = [plate.getBoundingClientRect(), next.getBoundingClientRect()];
    return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom ? target : under;
}
function focusPressed(event) {
    const under = pressed(event);
    if (under === event.target)
        return;
    event.preventDefault();
    under.closest("button, [tabindex]")?.focus({ preventScroll: true, focusVisible: false });
}
const plateEdges = ["north", "south", "west", "east", "north west", "north east", "south west", "south east"];
const gestureBlocked = (current) => arranging.has(current.project) || rig?.lent() || current.slots.canvas.matches(".resizing, .moving");
function resizeHandle(plate, item, current, links) {
    const id = item.id;
    const saved = own(current.state.user.widths, id) !== undefined && own(current.sizes, id);
    if (saved)
        showSize(plate, saved);
    if (current.scrub || lit || current.diff)
        return;
    const handle = pressable(text("button", "", "btn plate-resize"), null);
    handle.dataset.key = `resize ${id}`;
    handle.setAttribute("aria-label", `Resize ${item.name} with the arrow keys; Enter restores its automatic size`);
    hint(handle, `Drag an edge or a corner to resize ${item.name}, or use the arrow keys; double-click or press Enter for its automatic size`);
    handle.append(...plateEdges.map((side) => text("span", "", `plate-edge ${side}`)));
    handle.addEventListener("click", (event) => {
        event.stopPropagation();
        const under = pressed(event);
        if (under !== event.target)
            under.closest("button")?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail: event.detail }));
        else if (!event.detail)
            reset();
    });
    handle.addEventListener("dblclick", (event) => pressed(event) === event.target && reset());
    plate.append(handle);
    const reset = () => {
        if (gestureBlocked(current) || !own(current.sizes, id))
            return;
        const resize = startResize(plate, item, current, links, { x: "left", y: "top" });
        resize.to(null);
        resize.end(true);
    };
    handle.addEventListener("keydown", (event) => {
        const step = resizeSteps[event.key];
        if (!step || gestureBlocked(current))
            return;
        event.preventDefault();
        event.stopPropagation();
        const resize = startResize(plate, item, current, links, { x: "left", y: "top" });
        resize.to({ w: resize.from.w + step.w, h: resize.from.h + step.h });
        resize.end(true);
    });
}
function sheetButton(zone, count, tag) {
    const open = pressable(text("button", "", "btn plate-open"), null);
    if (tag)
        open.append(text("span", tagWord(tag), "plate-tag"));
    open.append(...plateWords(zone), text("span", counted(count, "part", "parts"), "plate-count"));
    open.dataset.key = `zone ${zone.id}`;
    hint(open, plateTitle(zone));
    return open;
}
function zoneToggle(zone, opening) {
    const words = `${opening ? "Open" : "Fold"} ${zone.name}`;
    const key = `zone-toggle ${zone.id}`;
    const button = pressable(text("button", opening ? "+" : "−", "btn zone-toggle"), null, (event) => {
        event.stopPropagation();
        setOpen(zone.id, opening);
        element("map-body").querySelector(`.zone-toggle[data-key="${key}"]`)?.focus({ preventScroll: true });
    });
    button.dataset.key = key;
    button.setAttribute("aria-label", words);
    hint(button, words);
    return button;
}
function frameNode(zone, current, links) {
    const parts = zoneParts(current, zone.id);
    const tag = own(current.diff?.zones, zone.id);
    const frame = text("div", "", `zone-frame${tag ? ` d-${tag}` : ""}`);
    frame.dataset.id = zone.id;
    frame.dataset.mark = `zone:${zone.id}`;
    const size = drawnSize(current, zone.id);
    frame.style.width = `${size.w}px`;
    frame.style.height = `${size.h}px`;
    const head = text("div", "", "zone-head");
    head.append(sheetButton(zone, parts.length, tag), ...(!current.scrub && savedOpen(current, zone.id) ? [zoneToggle(zone, false)] : []));
    frame.append(head);
    head.addEventListener("click", () => zoneClickHooks.forEach((hook) => hook({ view: current, zone, parts, plate: frame, open: true })));
    pointable(head, zone.id, current, links);
    return frame;
}
function drawnNodes(current, links) {
    const { doc, positions, zoneOf: of, diff: shown } = current;
    const nodes = new Map();
    for (const part of doc.parts) {
        const zone = own(of, part.id);
        if (!zone || current.open.has(zone))
            nodes.set(part.id, plateNode(part, current, links));
    }
    for (const zone of doc.zones)
        nodes.set(zone.id, current.open.has(zone.id) ? frameNode(zone, current, links) : zoneNode(zone, current, links));
    for (const actor of doc.actors) {
        const actorTag = shown?.actors[actor.id];
        const label = text("div", actor.name, `actor${actorTag ? ` d-${actorTag}` : ""}`);
        Object.assign(label.dataset, { id: actor.id, mark: `actor:${actor.id}` });
        label.tabIndex = -1;
        nodes.set(actor.id, label);
    }
    for (const [id, node] of nodes) {
        const at = positions[id];
        if (at)
            place(node, at);
    }
    return nodes;
}
function orderedNodes(current, nodes) {
    const { doc, positions } = current;
    const ordered = (ids, sizes) => readingOrder(Object.fromEntries(ids.flatMap(id => {
        const at = own(positions, id);
        return at ? [[id, at]] : [];
    })), sizes);
    const top = [...doc.zones, ...doc.parts.filter(part => !own(current.zoneOf, part.id))].map(item => item.id);
    const sizes = Object.fromEntries(top.map(id => [id, drawnSize(current, id)]));
    return [...ordered(top, sizes).flatMap(id => [id, ...(current.open.has(id)
                ? ordered(zoneParts(current, id).map(part => part.id), current.sizes) : [])]), ...doc.actors.map(actor => actor.id)]
        .flatMap(id => nodes.get(id) ?? []);
}
function drawLiveWeek(current) {
    const { state } = current;
    const show = (week) => {
        if (view !== current)
            return;
        current.week = week;
        weekHooks.forEach((hook) => hook(current));
        measureCanvas();
    };
    show(showsNow(current) && !current.diff && state.source ? readWeek(state, state.source, show) : null);
}
function keepBuildZonesOpen(state, doc) {
    state.user.open ??= [];
    for (const { id } of doc.zones) {
        if (state.user.open.includes(id))
            continue;
        state.user.open.push(id);
        invoke("map_set_open", { project: state.project, zone: id, open: true }).catch(unsaved("map_set_open", "The zone's open state was not saved."));
    }
}
function revealUnderHead(grown) {
    if (!view || !rig || rig.lent())
        return;
    const box = drawnBounds(view);
    const camera = rig.user();
    if (!box || box.y0 * camera.scale + camera.y >= 0)
        return;
    const band = { left: 0, right: view.slots.canvas.clientHeight };
    const to = revealPan({ ...camera, x: camera.y }, box.y0, box.y0, band, mapHeadroom);
    rig.setUser({ ...camera, y: Math.min(camera.y + grown, to.x) });
}
function underHead() {
    if (!surface || !rig || rig.lent() || lit || surface.matches(".resizing, .moving") || (view && (!showsNow(view) || view.diff)))
        return false;
    const box = drawnBounds(view ?? drawnScan(surface));
    const camera = rig.user();
    return !!box && box.y0 * camera.scale + camera.y < scanBoxOver(surface) + mapHeadroom - 0.5;
}
function measureCanvas(partsChanged = false) {
    if (!surface)
        return;
    const { x, top: y } = surface.getBoundingClientRect();
    const headHeight = y - element("map").getBoundingClientRect().top;
    const saved = savedCamera();
    if (!rig && saved && (!saved.mode || saved.mode === "yours"))
        rig = cameraRig(offsetManualView(saved, -headHeight));
    if (!surface.clientWidth || !surface.clientHeight)
        return;
    const panels = document.querySelectorAll(".map-head > .map-place:not([hidden])");
    const panelHeight = [...panels].reduce((sum, panel) => sum + panel.offsetHeight, 0);
    const lineHeight = element("map-introduction").offsetHeight + element("map-week").offsetHeight;
    const next = { x, y, w: surface.clientWidth, h: surface.clientHeight, windowWidth: innerWidth, windowHeight: innerHeight, panelHeight, lineHeight, headHeight };
    const before = rig?.user();
    const mode = before?.mode ?? saved?.mode ?? "following";
    const fit = () => fittedCamera(view, mode === "following") ?? unmoved;
    if (!rig) {
        rig = cameraRig({ ...fit(), mode });
    }
    else if (partsChanged && rig.user().mode === "following") {
        rig.setUser({ ...fit(), mode: "following" });
    }
    else if (area) {
        rig.resize(area, next, fit);
        if (panelHeight > area.panelHeight && y > area.y)
            revealUnderHead(y - area.y);
        else if (lineHeight > area.lineHeight && y > area.y && mode !== "yours" && underHead())
            rig.setUser({ ...fit(), mode });
    }
    area = next;
    if (before !== rig.user()) {
        applyCamera(false);
    }
}
function savedCamera() {
    if (view)
        return view.state.user.view;
    return surface?.parentElement?.classList.contains("map-drafting") ? loaded?.user.view : null;
}
function startCamera(canvas, partsChanged = false) {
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
function runDrawHooks(current) {
    const { project, state, scrub: past, doc, zoneOf: of, open, slots } = current;
    showSurface({ kind: "live", project, text: past?.source ?? state.source ?? "", doc, zoneOf: of, open, canvas: slots.canvas, now: showsNow(current) });
    drawHooks.forEach((hook) => view === current && hook(current));
}
function drawMap(body, state, doc, past, shown, built) {
    const reading = built && finishBuild(state.project, scanned?.draft && scanned.draft !== "asking" ? scanned.draft : null);
    const of = zoneOf(doc);
    const opening = past ? { parts: past.parts, links: [], marks: [] } : lit;
    const needs = opening ? briefZones(doc, of, shown, opening) : { open: [], exact: [] };
    if (built)
        keepBuildZonesOpen(state, doc);
    const saved = past ? [] : (state.user.open ?? []);
    const open = new Set([...saved, ...needs.open].filter((id) => doc.zones.some((zone) => zone.id === id)));
    const { at: positions, inside, sizes } = placeAll(body, state, doc, past, shown, of, open, built ? scanSpots(built) : undefined);
    const canvas = built ?? mapCanvas();
    const world = text("div", "", "map-world");
    const links = svg("svg", { class: "map-links", "aria-hidden": "true", width: "100%", height: "100%" });
    world.append(links);
    const slots = { canvas, ...sideSlots() };
    const current = { week: null, project: state.project, state, doc, positions, sizes, scrub: past, timeline, diff: shown, zoneOf: of, open, inside, exact: new Set(needs.exact), slots };
    const nodes = drawnNodes(current, links);
    const next = showsNow(current) ? state.next?.part : undefined;
    if (next !== undefined)
        nodes.get(drawnAs(of, next, open))?.classList.add("fog-next");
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
        if (built)
            body.prepend(canvas);
        else
            body.firstElementChild?.replaceWith(canvas);
    }
    else
        body.replaceChildren(canvas);
    if (onCanvas)
        canvas.focus({ preventScroll: true });
    const focusPart = () => kept && nodes.get(kept)?.querySelector(control)?.focus({ preventScroll: true });
    if (!onAgent)
        focusPart();
    drawLinks(links, current);
    if (flying && current.open.has(flying.zone) === flying.opening)
        fly(flying.zone, flying.opening, current, nodes);
    flying = null;
    view = current;
    arrangementControls();
    startCamera(canvas);
    grab(current, nodes, links);
    runDrawHooks(current);
    drawLiveWeek(current);
    if (onAgent && !canvas.contains(document.activeElement))
        focusPart();
    if (read !== null) {
        revealed = read;
        readHooks.forEach((hook) => hook(current, read, fromPanel));
    }
    syncSide(slots);
}
function focusedPart(body) {
    const focused = document.activeElement;
    const kept = focused?.matches(".plate-open, button[data-on-plate], .plate-resize") && body.contains(focused) ? focused.closest(".plate, .zone-frame")?.dataset.id : undefined;
    return { kept, onAgent: focused?.matches("button[data-on-plate]") === true, control: focused?.matches(".plate-resize") ? ".plate-resize" : ".plate-open" };
}
function pan(canvas) {
    canvas.addEventListener("pointerdown", (event) => {
        if (event.button !== 0 || !event.isPrimary || canvas.matches(".resizing, .moving") || !rig || rig.lent() || event.target.closest(".plate, .actor, .zone-head"))
            return;
        const [start, from] = [rig.user(), { x: event.clientX, y: event.clientY }];
        const current = view;
        const boxing = current && event.shiftKey && !current.scrub && !lit && !current.diff;
        const box = boxing ? text("div", "", "map-selection-box") : null;
        const scope = event.target.closest(".zone-frame")?.dataset.id;
        const canvasRect = canvas.getBoundingClientRect();
        const bounds = (at) => ({
            left: Math.min(from.x, at.clientX), right: Math.max(from.x, at.clientX),
            top: Math.min(from.y, at.clientY), bottom: Math.max(from.y, at.clientY),
        });
        if (box)
            canvas.append(box);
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
            if (ended.type !== "pointerup" || current !== view)
                return;
            if (box && current) {
                const r = bounds(ended);
                const nodes = new Map([...canvas.querySelectorAll(".plate, .zone-frame, .actor")].flatMap(node => node.dataset.id ? [[node.dataset.id, node]] : []));
                const hit = [...nodes].filter(([id, node]) => {
                    if (own(current.zoneOf, id) !== scope)
                        return false;
                    const b = node.getBoundingClientRect();
                    return b.left <= r.right && b.right >= r.left && b.top <= r.bottom && b.bottom >= r.top;
                });
                selectLayout(nodes, scope, hit.map(([id]) => id));
                return;
            }
            if (Math.max(far, Math.hypot(ended.clientX - from.x, ended.clientY - from.y)) > clickSlop)
                return;
            for (const name of ["drawer", "sheet"]) {
                const layer = layers[name];
                if (layer?.open())
                    layer.close();
            }
        });
    });
    canvas.addEventListener("wheel", (event) => {
        event.preventDefault();
        if (!rig || rig.lent())
            return;
        const box = canvas.getBoundingClientRect();
        const pixels = event.deltaY * (event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 : event.deltaMode === WheelEvent.DOM_DELTA_PAGE ? box.height : 1);
        const factor = event.ctrlKey ? Math.exp(-event.deltaY * 0.012) : Math.min(1.25, Math.max(0.8, Math.exp(-pixels * 0.0015)));
        moveCamera(zoomAt(rig.user(), factor, event.clientX - box.left, event.clientY - box.top), false);
    }, { passive: false });
}
function selectionKeys(current, nodes) {
    const canvas = current.slots.canvas;
    if (current.scrub || lit || current.diff)
        selection.clear();
    for (const id of selection)
        if (!nodes.has(id) || own(current.zoneOf, id) !== selectionScope)
            selection.delete(id);
    selectLayout(nodes, selectionScope, selection);
    canvas.addEventListener("keydown", (event) => {
        if (!primary(event) || event.key.toLowerCase() !== "a" || event.altKey || event.shiftKey || current.scrub || lit || current.diff || rig?.lent())
            return;
        const target = event.target;
        if (target !== canvas && (!target.closest("[data-id]") || target.matches("input, textarea, select, [contenteditable]")))
            return;
        event.preventDefault();
        const id = target.closest("[data-id]")?.dataset.id;
        const scope = id === undefined ? undefined : own(current.zoneOf, id);
        selectLayout(nodes, scope, [...nodes.keys()].filter((each) => own(current.zoneOf, each) === scope));
    });
}
function selectLayout(nodes, scope, ids) {
    selectionScope = scope;
    selection = new Set(ids);
    for (const [id, node] of nodes) {
        const selected = selection.has(id);
        if (node.classList.contains("layout-selected") === selected)
            continue;
        node.classList.toggle("layout-selected", selected);
        if (selected)
            node.append(text("span", "", "layout-selection-ring"));
        else
            node.querySelector(".layout-selection-ring")?.remove();
        const control = node.querySelector(".plate-open") ?? node;
        if (selected)
            control.setAttribute("aria-description", "Selected for moving");
        else
            control.removeAttribute("aria-description");
    }
}
function captureGesture(node, pointer, move, end) {
    const listeners = new AbortController();
    const options = { signal: listeners.signal };
    node.setPointerCapture(pointer);
    node.addEventListener("pointermove", (e) => {
        if (e.pointerId === pointer)
            move(e);
    }, options);
    const finish = (e) => {
        if (e.pointerId !== pointer)
            return;
        listeners.abort();
        end(e);
    };
    node.addEventListener("pointerup", finish, options);
    node.addEventListener("pointercancel", finish, options);
    node.addEventListener("lostpointercapture", finish, options);
}
function moveGroup(current, id, scope, ids, nodes) {
    const starts = Object.entries(current.positions).filter(([each]) => ids.has(each));
    const origin = own(current.positions, id);
    const inside = scope && own(current.inside, scope), frame = scope && own(current.positions, scope);
    return (dx, dy) => {
        if (scope && frame && inside && origin) {
            const moved = arrangeInside(frame, inside, id, { x: origin.x + dx, y: origin.y + dy }, current.sizes, [...ids]);
            put(current.inside, scope, moved.inside);
            put(current.positions, scope, moved.spot);
            openAt(current.positions, [scope], current.inside, current.sizes);
            sizeFrame(current, scope, moved.spot);
        }
        else {
            for (const [each, start] of starts) {
                const to = { x: start.x + dx, y: start.y + dy };
                put(current.positions, each, to);
                if (current.open.has(each))
                    openAt(current.positions, [each], current.inside, current.sizes);
                else
                    for (const child of Object.keys(own(current.inside, each) ?? {}))
                        put(current.positions, child, to);
            }
        }
        for (const [each, node] of nodes) {
            const at = own(current.positions, each);
            if (at && (ids.has(each) || ids.has(own(current.zoneOf, each) ?? "")))
                place(node, at);
        }
    };
}
function saveMove(current, id, scope, ids, dx, dy) {
    saveEdit(current, false, user => {
        const positions = points(user.positions);
        if (scope) {
            const center = own(positions, scope);
            const sizes = measuredSizes(current, user);
            const inside = storedZone(current, user, scope);
            const at = center && own(openSpots(center, inside, sizes), id);
            if (!center || !at)
                throw Error("The moved part is no longer in its zone.");
            const moved = arrangeInside(center, inside, id, { x: at.x + dx, y: at.y + dy }, sizes, [...ids]);
            const changed = Object.fromEntries(Object.entries(moved.inside).filter(([each]) => ids.has(each)));
            return { positions: pairs({ [scope]: moved.spot }), inside: { [scope]: pairs(changed) } };
        }
        const moved = Object.entries(positions).filter(([each]) => ids.has(each)).map(([each, at]) => [each, { x: at.x + dx, y: at.y + dy }]);
        return { positions: pairs(Object.fromEntries(moved)) };
    });
}
function resizeDrags(current, links) {
    const canvas = current.slots.canvas;
    canvas.addEventListener("pointerdown", (event) => {
        const edge = pressed(event).closest(".plate-edge");
        const plate = edge?.closest(".plate");
        const item = [...current.doc.parts, ...current.doc.zones].find(({ id }) => id === plate?.dataset.id);
        if (event.button !== 0 || !event.isPrimary || !edge || !plate || !item || gestureBlocked(current))
            return;
        const side = edge.classList;
        const across = side.contains("west") ? -1 : side.contains("east") ? 1 : 0, down = side.contains("north") ? -1 : side.contains("south") ? 1 : 0;
        const resize = startResize(plate, item, current, links, { x: across < 0 ? "right" : "left", y: down < 0 ? "bottom" : "top" });
        const scale = rig?.shown().scale ?? 1;
        let drag = dragStart(item.id, { x: event.clientX, y: event.clientY }, { x: 0, y: 0 });
        canvas.classList.add("resizing");
        captureGesture(edge, event.pointerId, (next) => {
            if (current !== view)
                return;
            if (rig?.lent())
                return edge.releasePointerCapture(event.pointerId);
            const step = dragMove(drag, { x: next.clientX, y: next.clientY });
            drag = step.drag;
            if (step.to)
                resize.to({ w: resize.from.w + across * step.to.x / scale, h: resize.from.h + down * step.to.y / scale });
        }, (end) => {
            canvas.classList.remove("resizing");
            swallow = true;
            resize.end(end.type === "pointerup" && !rig?.lent());
        });
    });
}
function whenDragged(event, begin) {
    const press = new AbortController();
    const drag = dragStart("", { x: event.clientX, y: event.clientY }, { x: 0, y: 0 });
    const follow = (next) => {
        if (next.pointerId !== event.pointerId)
            return;
        const moves = next.type === "pointermove" && !!(next.buttons & 1);
        if (moves && !dragMove(drag, { x: next.clientX, y: next.clientY }).to)
            return;
        press.abort();
        if (!moves)
            return;
        layers.badges?.close();
        begin(next);
    };
    for (const type of ["pointermove", "pointerup", "pointercancel"])
        window.addEventListener(type, follow, { signal: press.signal });
}
let swallow = false;
function grab(current, nodes, links) {
    resizeDrags(current, links);
    const canvas = current.slots.canvas;
    canvas.addEventListener("click", (event) => {
        if (swallow && event.detail)
            event.stopPropagation();
        swallow = false;
    }, true);
    canvas.addEventListener("mousedown", focusPressed);
    canvas.addEventListener("pointerdown", (event) => grabItem(event, current, nodes, links));
}
function togglePicked(nodes, scope, id) {
    const picked = selectionScope === scope ? new Set(selection) : new Set();
    if (!picked.delete(id))
        picked.add(id);
    selectLayout(nodes, scope, picked);
}
function grabItem(event, current, nodes, links) {
    swallow = false;
    if (event.button !== 0 || !event.isPrimary || gestureBlocked(current) || current.scrub || current.diff || lit)
        return;
    const target = pressed(event);
    const handle = target.closest(movable);
    if (!handle || target.closest("button:not(.plate-open, [data-on-plate])"))
        return;
    const item = handle.closest("[data-id]");
    const id = item?.dataset.id;
    if (!item || id === undefined)
        return;
    const scope = own(current.zoneOf, id);
    const ids = selection.has(id) ? new Set(selection) : new Set([id]);
    const preview = moveGroup(current, id, scope, ids, nodes);
    const scale = rig?.shown().scale ?? 1;
    const toggle = primary(event);
    const from = { x: event.clientX, y: event.clientY };
    let delta = { x: 0, y: 0 };
    let drag = dragStart(id, from, delta);
    const move = (next) => {
        if (current !== view)
            return;
        const step = dragMove(drag, { x: next.clientX, y: next.clientY });
        drag = step.drag;
        if (!step.to)
            return;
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
    const end = (next) => {
        current.slots.canvas.classList.remove("moving");
        item.classList.remove("dragging");
        if (current !== view)
            return;
        if (next.type !== "pointerup") {
            if (drag.moved)
                draw();
            return;
        }
        swallow = drag.moved || toggle;
        if (drag.moved) {
            saveMove(current, id, scope, ids, delta.x, delta.y);
            if (links.parentNode)
                patch(links.parentNode, [held(links), ...orderedNodes(current, nodes).map(held)]);
        }
        else if (toggle)
            togglePicked(nodes, scope, id);
        else if (target !== event.target)
            item.querySelector(".plate-open")?.click();
    };
    if (!target.closest("[data-on-plate]"))
        return hold();
    whenDragged(event, (next) => {
        if (current !== view || gestureBlocked(current))
            return;
        hold();
        move(next);
    });
}
let flying = null;
const flightTime = 200;
const flightEase = "cubic-bezier(.2, .8, .2, 1)";
const savedOpen = (current, zone) => current.state.user.open?.includes(zone) ?? false;
function setOpen(zone, opening) {
    const current = view;
    if (!current || current.scrub || !current.doc.zones.some((each) => each.id === zone) || current.open.has(zone) === opening)
        return;
    if (!opening && !savedOpen(current, zone))
        return;
    const user = current.state.user;
    user.open = opening ? [...new Set([...(user.open ?? []), zone])] : (user.open ?? []).filter((id) => id !== zone);
    invoke("map_set_open", { project: current.project, zone, open: opening }).catch(unsaved("map_set_open", "The zone's open or closed state was not saved."));
    flying = { zone, opening };
    draw();
}
export const openZone = (id) => setOpen(id, true);
export const openZones = () => view?.open ?? new Set();
function fly(zone, opening, current, nodes) {
    const spot = current.positions[zone];
    if (!spot || matchMedia("(prefers-reduced-motion: reduce)").matches)
        return;
    for (const { id, from, to } of flights(zone, spot, current.inside[zone] ?? {}, opening, current.sizes))
        nodes.get(id)?.animate(flightFrames(from, to), { duration: flightTime, easing: flightEase });
}
const flightFrames = (from, to) => [
    { translate: `${from.x - to.x}px ${from.y - to.y}px`, scale: `${from.w / to.w} ${from.h / to.h}`, opacity: 0, transformOrigin: "0 0" },
    { translate: "0px 0px", scale: "1 1", opacity: 1, transformOrigin: "0 0" },
];
let lawDraftPanel = null;
function draw() {
    const focused = document.activeElement;
    const boxes = [...["map-build", "map-explain", "map-more", "map-actions"].map((id) => element(id)), element("map-body").querySelector(".map-scan")];
    const passing = !!focused && boxes.some((box) => box?.contains(focused));
    drawShown();
    if (!passing)
        return;
    const now = document.activeElement;
    if (now === focused ? !focused.checkVisibility() : !now || now === document.body)
        (view?.slots.canvas ?? surface ?? element("map")).focus({ preventScroll: true });
}
function drawShown() {
    const build = draftFor(loaded);
    if (!build || build === "asking")
        element("map-build").hidden = true;
    const unverifiedSave = !!build && build !== "asking" && (build.save?.state === "saving" || build.save?.state === "failed");
    const body = element("map-body");
    const built = !unverifiedSave && loaded?.from === "checkout" ? body.querySelector(".map-drafting .map-canvas") : null;
    drawHead(unverifiedSave ? null : loaded);
    const past = loaded?.status === "loaded" ? scrub : null;
    const shown = loaded?.status === "loaded" && !past && diff?.source ? diff : null;
    const doc = !unverifiedSave && loaded?.status === "loaded" && loaded.source !== null ? parseMap(past?.source ?? shown?.source ?? loaded.source) : null;
    element("pre-flight-button").hidden = !doc?.ok;
    const misted = doc?.ok && !past && !timeline && doc.parts.some((part) => own(loaded?.fog, part.id));
    const laws = element("map-law-draft");
    if ((loaded?.from === "checkout" || loaded?.from === "default-branch") && doc?.ok && !past && !shown && !timeline) {
        if (lawDraftPanel?.project !== loaded.project)
            lawDraftPanel = mapLawDraft(laws, loaded.project, doc);
        lawDraftPanel.show(doc);
    }
    else if (lawDraftPanel) {
        lawDraftPanel = null;
        laws.hidden = true;
        laws.replaceChildren();
    }
    if (!doc?.ok || loaded?.from !== "checkout")
        element("map-ready").hidden = true;
    if (loaded && doc?.ok) {
        const firstFrame = !rig;
        element("map-explain").replaceChildren();
        drawMenu(loaded, false);
        drawMap(body, loaded, doc, past, shown, built);
        if (misted) {
            introduce("mist");
            if (firstFrame)
                measureCanvas(true);
        }
        if (!past && !shown && loaded.from === "checkout" && doc.parts.length)
            markMap("live", loaded.project);
        return;
    }
    view = null;
    arrangementControls();
    selection.clear();
    const unreadable = loaded && doc && !doc.ok ? { ...loaded, status: "unreadable", note: doc.why } : loaded;
    drawFirstMap(body, unreadable);
}
function drawFirstMap(body, unreadable) {
    const previousParts = surface?.dataset.parts;
    const wasBuilding = surface?.parentElement?.classList.contains("map-drafting");
    const scan = scanFor(unreadable);
    const draft = draftFor(unreadable);
    firstShowsNow(showsNow({ scrub, timeline }));
    const files = scanned?.scan && scanned.scan !== "asking" ? scanned.scan.files : {};
    const drafted = unreadable && scanned && draft && draft !== "asking" && drawDraft(body, unreadable, draft, draftActs(scanned), files);
    const acts = { ...freeActs, edit: editScan, redraw: draw, note: scanned?.note ?? null, draft: startDraft, restore: restoreMap, refused: scanned?.refused ?? null, placed: scanned?.placed ?? [], targets: placedTargets(scanned), choose: choosePlaced, makeParts };
    if (!drafted)
        element("map-week").hidden = true;
    const free = !drafted && unreadable && scan && scan !== "asking" && draft !== "asking" && drawScan(body, unreadable, scan, acts);
    if (drafted) {
        if (hasWords(draft.groups))
            markMap("words", unreadable.project);
    }
    else if (free) {
        if (wasBuilding)
            rig = null;
        if (body.querySelector(".plate-open"))
            markMap("scan", unreadable.project);
    }
    else
        drawEmpty(body, unreadable);
    if (!free)
        element("map-explain").replaceChildren();
    drawMenu(drafted ? null : loaded, !!free);
    const canvas = body.querySelector(".map-scan .map-canvas");
    const wasFree = currentSurface()?.kind === "scan";
    if (canvas) {
        if (!wasFree)
            layers.sheet?.close();
        startCamera(canvas, !drafted && previousParts !== canvas.dataset.parts);
    }
    else {
        observing?.disconnect();
        surface = null;
        if (unreadable?.status === "none")
            rig = null;
    }
    const slots = sideSlots();
    [...(drafted || free ? [] : [slots.notPlaced]), slots.tray, slots.runs, ...(wasFree ? [] : [slots.sheet]), slots.drawer].forEach((slot) => slot.replaceChildren());
    syncSide(slots);
    unreadHooks.forEach((hook) => hook(slots.banner, scrub));
    showSurface(drafted || free || null);
}
async function restoreMap() {
    if (!project || !loaded?.backup)
        return;
    const path = project;
    try {
        const restored = await invoke("map_restore", { project: path });
        if (path !== project)
            return;
        await reloadMap();
        if (restored.exclude_failed && path === project && loaded?.source) {
            restoredUnexcluded.set(path, loaded.source);
            drawn = "";
            await reloadMap();
        }
    }
    catch (why) {
        unsaved("map_restore", `Could not restore the map. ${messageOf(why)}`)(why);
    }
}
async function trackMap(path) {
    try {
        await invoke("map_track", { project: path });
        if (path === project)
            await reloadMap();
    }
    catch (why) {
        unsaved("map_track", `Could not track the map. ${messageOf(why)}`)(why);
    }
}
function startMapMenu() {
    const more = element("map-more");
    const menu = element("map-actions");
    hint(more, "Map actions");
    hint(element("map-track"), "Let Git see system-map.json so you can commit it", "end");
    if (!("commandForElement" in more))
        more.setAttribute("popovertarget", menu.id);
    menu.addEventListener("toggle", () => {
        if (menu.matches(":popover-open"))
            menu.querySelector("button:not([hidden])")?.focus();
    });
    element("map-track").addEventListener("click", () => {
        menu.hidePopover();
        if (project)
            void trackMap(project);
    });
    for (const [id, drawer, tip] of [
        ["map-adjust", "adjust", "See where the loose files went, and what is left out; you can explain your map without it"],
        ["map-own-agent", "own", "Show a prompt to paste into your own agent in the project, instead of Explain my map"],
    ]) {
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
        if (isUnavailable(start) || loaded?.from !== "checkout" || !loaded.source)
            return;
        const { project: path, source } = loaded;
        menu.hidePopover();
        const lost = "This removes system-map.json from your checkout and returns to the scan. Your scan choices and any backup are kept.";
        if (!(await confirmed({ heading: "Start over?", lost, verb: "Start over" })))
            return;
        try {
            await invoke("map_start_over", { project: path, source });
            if (path === project) {
                scanned = null;
                rig = null;
                await reloadMap();
            }
        }
        catch (why) {
            unsaved("map_start_over", `Could not start over. ${messageOf(why)}`)(why);
        }
    });
    const setup = element("keep-current-button");
    hint(setup, "Review the agent instructions and map check");
    setup.addEventListener("click", () => menu.hidePopover());
    startKeep(setup, () => project, draw);
    setup.addEventListener("click", () => element("map-keep").querySelector("button")?.focus());
}
export function startMap(given) {
    deps = given;
    startBuildStrip(resumeRuns);
    window.addEventListener("resize", () => measureCanvas());
    hint(element("arrange-map-button"), "Arrange the whole map and fit it in view").addEventListener("click", () => arrangeMap(false));
    hint(element("undo-arrangement-button"), "Restore the prior positions and camera").addEventListener("click", () => arrangeMap(true));
    takeAddress();
    window.addEventListener("hashchange", takeAddress);
    startMapMenu();
    window.addEventListener("focus", () => {
        if (mapShown() && project !== null && !projectGone(project)) {
            refreshWeek();
            load(project, true).catch(failure("map"));
        }
    });
    listen("map-landed", (landed) => {
        if (!mapShown() || landed !== project)
            return;
        load(landed, false).catch(failure("map"));
        updateLanded(landed);
        if (lawDraftPanel?.project === landed)
            void lawDraftPanel.refresh();
        landedHooks.forEach((hook) => hook(landed));
        if (loaded?.status === "none" && scanned?.project === landed)
            settleDraft(scanned, "map_draft", readDraft(landed));
    });
}
