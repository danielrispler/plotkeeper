import { element, failure, glyphOnly, hint, invoke, keyed, patch, pressable, text, unseenWords } from "./dom.js";
import { countOn, drawCrew, fitCrew, startCrew } from "./map-crew.js";
import { currentMap, onCamera, onWeek, registerLayer, revealParts, showsNow, syncSide } from "./map.js";
import { currentSurface, onSurface } from "./map-surface.js";
import { introduce } from "./introduce.js";
import { logStop } from "./stop-rules.js";
import { inAgentColours, logoKey, logoMark } from "./logos.js";
import { samePath } from "./paths.js";
import { sidebarOrder } from "./projects.js";
import { agentsOn, footprint, footprintNote, nowParts, notPlacedLine, notPlacedTarget, placeGroups, standing, spotlit, turnLight } from "./map-live.js";
import { lookWords } from "./words.js";
import { liveWeekParts } from "./map-week.js";
let deps;
let placed = {};
let placedFor = null;
const answeredFor = (rests) => placedFor?.rests === rests && !placedFor.old.size;
let asked = { rests: "", going: new Set(), failed: new Set() };
export const currentPlacement = () => placed;
const rested = new WeakMap();
function ownership(surface) {
    const known = rested.get(surface);
    if (known !== undefined)
        return known;
    const { parts, ignored } = JSON.parse(surface.text);
    const rests = JSON.stringify([surface.project, pastShows(), parts.map(({ id, paths }) => [id, paths]), ignored ?? []]);
    rested.set(surface, rests);
    return rests;
}
const pastShows = () => (currentMap()?.scrub ?? null) !== null;
let agents = [];
let kept = {};
let agentsTold = "[]";
const agentHooks = [];
export const agentsHere = (parts) => agentsOn(agents, parts);
export const onAgents = (hook) => void agentHooks.push(hook);
let hovered = null;
let hoveredRow = null;
const rowGone = () => hoveredRow !== null && !hoveredRow.isConnected && !hoveredRow.matches("[data-on-plate]");
const endHoverIn = (list) => {
    if (hoveredRow && list.contains(hoveredRow))
        hoverAgents(null);
};
export function hoverAgents(session, row = null) {
    if (session === hovered && row === hoveredRow)
        return;
    [hovered, hoveredRow] = [session, row];
    paint();
}
export const isFound = (id) => hovered === id;
function lightRow() {
    for (const row of element("groups").querySelectorAll(".session-row"))
        row.classList.toggle("found", hovered !== null && row.dataset.key === `${hovered} `);
}
let opened = null;
export function openAgents(session) {
    if (session === opened && !rowGone())
        return;
    opened = session;
    paint();
}
const shownSessions = (project) => (pastShows() ? [] : deps.sessions().filter((session) => samePath(session.project, project)));
const drawnSessions = (shown, now) => (now ? shownSessions(shown.project) : []);
export function rowNote(id) {
    const view = currentMap();
    const session = view ? shownSessions(view.project).find((one) => one.id === id) : undefined;
    return session ? footprintNote(session, placed, Date.now()) : null;
}
function spotOf(view, sessions) {
    if (rowGone())
        [hovered, hoveredRow] = [null, null];
    const id = spotlit({ hovered, open: opened, brief: deps.briefOpen(), past: view.scrub !== null, shown: sessions.map((session) => session.id) });
    return sessions.find((one) => one.id === id) ?? null;
}
export function spotlitParts() {
    const view = currentMap();
    if (!view)
        return [];
    const spot = spotOf(view, drawnSessions(view, showsNow(view)));
    return spot ? nowParts(spot, placed, Date.now()) : [];
}
const logMapAction = () => {
    const view = currentMap();
    if (view)
        logStop("map-action", view.project);
};
function agentRow({ key, session, subagent, look }) {
    const name = deps.name(session);
    const below = subagent ? `Subagent of ${name}` : deps.line(session);
    const row = pressable(keyed(text("button", "", "agent-pick"), `pick ${key}`), null, () => {
        logMapAction();
        closeAgentList();
        deps.select(session.id, subagent?.id ?? null);
    });
    const face = inAgentColours(text("span", "", "avatar-face"), logoKey(session));
    face.append(logoMark(logoKey(session)));
    row.dataset.look = look;
    row.dataset.session = session.id;
    row.append(face, text("span", subagent?.name ?? name, "agent-pick-name"), text("span", lookWords[look], "agent-pick-look"), ...(below ? [text("span", below, "agent-pick-line")] : []));
    hint(row, [subagent?.name ?? name, lookWords[look], ...(below ? [below] : []), subagent ? "Read this subagent's log" : "Open its story"].join("\n"));
    row.addEventListener("pointerenter", () => hoverAgents(session.id, row));
    row.addEventListener("pointerleave", () => hoverAgents(null));
    return row;
}
const listed = new WeakMap();
function fillRows(box, rows) {
    const members = JSON.stringify(rows.map((row) => row.key).sort());
    const shows = JSON.stringify(rows.map(({ key, session, subagent, look }) => [key, look, deps.name(session), deps.line(session), subagent?.name ?? null]));
    const was = listed.get(box);
    if (was?.members === members && was.shows === shows)
        return;
    if (was?.members === members)
        patch(box, rows.map(agentRow));
    else
        box.replaceChildren(...rows.map(agentRow));
    listed.set(box, { members, shows });
}
let listPart = null;
let listProject = null;
let pressedOver = null;
const agentList = () => element("map-badge-list");
const listOpen = () => listPart !== null && agentList().matches(":popover-open");
const plateOf = (part) => [...(currentSurface()?.canvas.querySelectorAll(".plate[data-id]") ?? [])].find((plate) => plate.dataset.id === part) ?? null;
const openOn = (part) => plateOf(part)?.querySelector(".plate-open") ?? null;
function closeAgentList() {
    if (agentList().matches(":popover-open"))
        agentList().hidePopover();
}
function listClosed() {
    endHoverIn(agentList());
    const [part, project] = [listPart, listProject];
    listPart = null;
    listProject = null;
    if (part === null)
        return;
    const count = countOn(part);
    count?.setAttribute("aria-expanded", "false");
    if (project !== currentSurface()?.project || (document.activeElement !== document.body && !agentList().contains(document.activeElement)))
        return;
    (count ?? openOn(part))?.focus({ preventScroll: true });
}
function openList(part, count, byKeyboard) {
    const [list, surface] = [agentList(), currentSurface()];
    if (!surface)
        return;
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
    if (byKeyboard)
        list.querySelector("button")?.focus();
}
function pressCount(part, count, event) {
    const close = (event.detail !== 0 && pressedOver === part) || (listOpen() && listPart === part);
    logMapAction();
    if (close)
        return closeAgentList();
    openList(part, count, event.detail === 0);
}
let line;
let lineTarget = null;
const notPlacedButton = () => (line ??= pressable(text("button", "", "not-placed-line"), null, () => {
    logMapAction();
    if (lineTarget !== null)
        deps.select(lineTarget, null);
}));
function paintNotPlaced(unplaced) {
    const slot = element("map-not-placed");
    const words = notPlacedLine(unplaced);
    if (words !== null) {
        const button = notPlacedButton();
        lineTarget = notPlacedTarget(unplaced, opened);
        if (button.textContent !== words)
            button.textContent = words;
        hint(keyed(button, "not-placed"), [...unplaced.map((session) => deps.name(session)), "A press opens the next one's story"].join("\n"));
        if (button.parentElement !== slot)
            slot.replaceChildren(button);
    }
    else {
        lineTarget = null;
        slot.replaceChildren();
    }
}
export const standsFor = (view, id) => view.doc.zones.some((zone) => zone.id === id) ? view.doc.parts.flatMap((part) => (view.zoneOf[part.id] === id ? [part.id] : [])) : [id];
function paintFootprint(view, spot) {
    const week = !spot && !view.scrub && !deps.briefOpen() ? liveWeekParts(view.state, view.week) : [];
    const { firm, faint } = footprint(spot, placed, Date.now(), week);
    for (const plate of view.slots.canvas.querySelectorAll(".plate[data-id]")) {
        const held = standsFor(view, plate.dataset.id ?? "");
        const hard = held.some((part) => firm.includes(part));
        plate.classList.toggle("foot-firm", hard);
        const soft = !hard && held.some((part) => faint.includes(part));
        plate.classList.toggle("foot-faint", spot !== null && soft);
        plate.classList.toggle("week-bracket", spot === null && soft);
    }
    paintTurn(view);
}
let litTurn = null;
export const turnLit = (turn, briefing = deps?.briefOpen() ?? false) => turnLight(turn, placed, Date.now(), briefing);
export function lightTurn(turn, on = true) {
    const next = on ? turn : litTurn === turn ? null : litTurn;
    if (next === litTurn)
        return;
    litTurn = next;
    const view = currentMap();
    if (view)
        paintTurn(view);
}
function paintTurn(view) {
    const parts = litTurn ? turnLit(litTurn) : [];
    for (const plate of view.slots.canvas.querySelectorAll(".plate[data-id]")) {
        const lit = standsFor(view, plate.dataset.id ?? "").some((part) => parts.includes(part));
        plate.classList.toggle("turn-lit", lit);
        if (lit)
            introduce("turn");
    }
    paintMoment(view);
}
let moment = null;
export function markMoment(marks) {
    if (JSON.stringify(marks) === JSON.stringify(moment))
        return;
    moment = marks;
    const view = currentMap();
    if (view)
        paintMoment(view);
}
const LOOKS = ["turn", "now", "edited", "read"];
function paintMoment(view) {
    for (const plate of view.slots.canvas.querySelectorAll(".plate[data-id]")) {
        const held = standsFor(view, plate.dataset.id ?? "");
        const marks = (moment ?? []).filter((mark) => held.includes(mark.part));
        const look = LOOKS.find((one) => marks.some((mark) => mark.look === one)) ?? null;
        const failed = marks.some((mark) => mark.failed);
        plate.classList.toggle("moment-lit", look === "turn");
        plate.classList.toggle("moment-now", look === "now");
        plate.classList.toggle("moment-edited", look === "edited");
        plate.classList.toggle("moment-read", look === "read");
        plate.classList.toggle("moment-failed", failed);
        for (const old of plate.querySelectorAll(".moment-mark, .moment-agent"))
            old.remove();
        const slot = plate.querySelector(".plate-marks");
        const agents = marks.flatMap((mark) => mark.agents);
        if (agents.length) {
            const chip = keyed(text("span", "", "moment-agent"), `moment-agent ${plate.dataset.id ?? ""}`);
            chip.append(glyphOnly("● "), unseenWords("Running here: "), agents.join(", "));
            slot?.append(hint(chip, `Running here at this step: ${agents.join(", ")}`));
        }
        if (look !== "turn" && !(look === "now" && failed))
            continue;
        const mark = text("span", failed ? "✗" : "✓", `moment-mark${failed ? " failed" : ""}`);
        mark.setAttribute("role", "img");
        mark.setAttribute("aria-label", look === "now" ? "This step failed here" : failed ? "Failed in this turn" : "Changed in this turn");
        slot?.append(mark);
    }
}
export function revealTurn(turn) {
    const parts = turnLit(turn);
    if (parts.length)
        revealParts(parts);
}
function keepList(surface) {
    if (listPart === null)
        return;
    if (!countOn(listPart) || listProject !== surface.project)
        return closeAgentList();
    fillRows(agentList(), agentsHere(standsFor(surface, listPart)));
}
function stand(surface) {
    const parts = surface.doc.parts.map((part) => part.id);
    const found = standing(sidebarOrder(drawnSessions(surface, surface.now)), placed, kept, Date.now(), parts, asked.failed);
    if (surface.now && answeredFor(ownership(surface))) {
        const listed = new Set(deps.sessions().map((session) => session.id));
        kept = Object.fromEntries(Object.entries(found.kept).filter(([key]) => listed.has(key.split(" ")[0] ?? "")));
    }
    agents = found.agents;
    return found.unplaced;
}
function tellAgents() {
    const now = JSON.stringify(agents.map(({ key, part, look, files }) => [key, part, look, files]));
    if (now === agentsTold)
        return;
    agentsTold = now;
    agentHooks.forEach((hook) => hook());
}
export function paint() {
    const surface = currentSurface();
    if (rowGone())
        [hovered, hoveredRow] = [null, null];
    const parts = (plate) => (surface ? standsFor(surface, plate) : []);
    const unplaced = surface ? stand(surface) : [];
    if (!surface)
        agents = [];
    drawCrew(surface, { agents, parts, found: hovered, at: hoveredRow, placed: surface !== null && answeredFor(ownership(surface)) && !asked.going.size, quiet: surface !== null && deps.briefOpen() });
    lightRow();
    if (!surface) {
        closeAgentList();
        return tellAgents();
    }
    const view = surface.kind === "live" ? currentMap() : null;
    keepList(surface);
    paintNotPlaced(unplaced);
    syncSide();
    if (view)
        paintFootprint(view, spotOf(view, drawnSessions(view, surface.now)));
    if (hoveredRow)
        queueMicrotask(() => rowGone() && paint());
    tellAgents();
}
export async function refreshAgents() {
    const surface = currentSurface();
    if (!surface)
        return paint();
    const { project, text: map } = surface;
    const rests = ownership(surface);
    if (placedFor?.project !== project)
        [placed, placedFor] = [{}, null];
    const wanted = () => placeGroups(shownSessions(project), Date.now(), kept);
    const missing = Object.entries(wanted()).filter(([path]) => placedFor?.rests !== rests || placedFor.old.has(path) || !Object.hasOwn(placed, path));
    if (asked.rests !== rests)
        asked = { rests, going: new Set(), failed: new Set() };
    const { going, failed } = asked;
    const groups = missing.filter(([path]) => !going.has(path));
    for (const [path] of groups)
        going.add(path);
    paint();
    if (missing.length ? !groups.length : answeredFor(rests))
        return;
    const found = groups.length ? await invoke("map_place", { project, map, groups: Object.fromEntries(groups) }).catch(failure("map_place")) : {};
    for (const [path] of groups) {
        going.delete(path);
        if (found)
            failed.delete(path);
        else
            failed.add(path);
    }
    const shows = currentSurface();
    if (!shows || ownership(shows) !== rests)
        return;
    if (!found)
        return paint();
    const now = wanted();
    const old = placedFor?.rests === rests ? [...placedFor.old] : Object.keys(placed);
    placed = Object.fromEntries(Object.entries({ ...placed, ...found }).filter(([path]) => Object.hasOwn(now, path)));
    placedFor = { project, rests, old: new Set(old.filter((path) => Object.hasOwn(placed, path) && !Object.hasOwn(found, path))) };
    paint();
    deps.placed();
}
export function startMapAgents(given) {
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
        if (change === "moved" || change === "zoomed")
            fitCrew(change);
        else
            void refreshAgents();
    });
    document.addEventListener("pointerdown", () => (pressedOver = listOpen() ? listPart : null), true);
    onWeek((view) => paintFootprint(view, spotOf(view, drawnSessions(view, showsNow(view)))));
    onCamera(closeAgentList);
    agentList().addEventListener("toggle", (event) => {
        if (event.newState === "closed")
            listClosed();
    });
    registerLayer("badges", { open: listOpen, close: closeAgentList });
}
