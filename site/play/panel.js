import { closeButton, element, failure, text } from "./dom.js";
import { mapShown, onDraw, registerLayer, revealParts } from "./map.js";
import { openAgents, spotlitParts } from "./map-agents.js";
import { closeSheet, refreshHere, sheetPlate } from "./map-sheet.js";
import { leaveTimeline } from "./timeline.js";
import { panelSession, pressClosesPanel, withPanel, withSheet } from "./map-model.js";
import { writersIn } from "./writers.js";
import { holdsFocus, overlayFocus } from "./overlay-focus.js";
let deps;
let shown = null;
export const panelShown = () => (mapShown() ? shown : null);
const rail = () => {
    const node = document.querySelector(".rail");
    if (!node)
        throw new Error(".rail is not on the page");
    return node;
};
function placeRail(inPanel) {
    const node = rail();
    if (inPanel && node.parentElement !== element("panel-body"))
        element("panel-body").replaceChildren(node);
    if (!inPanel && node.parentElement === element("panel-body"))
        element("map").before(node);
}
function draw() {
    const panel = element("map-panel");
    const content = mapShown() ? shown : null;
    placeRail(content?.kind === "story");
    if (content?.kind !== "story")
        leaveTimeline();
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
    }
    else if (content?.kind === "diff") {
        const box = text("div", "", "panel-view");
        body.replaceChildren(box);
        deps.diff(box, content.session, content.turn);
    }
    else if (content?.kind === "settings") {
        const box = text("div", "", "panel-view settings");
        body.replaceChildren(text("h2", "Settings", "panel-title"), box);
        writersIn(box);
    }
    else if (content?.kind === "log") {
        const box = text("div", "", "panel-view log");
        body.replaceChildren(box);
        deps.log(box, content.session, content.agent, false).catch(failure("subagent log"));
    }
    else if (content?.kind === "pr") {
        const box = text("div", "", "panel-view pr-panel");
        body.replaceChildren(box);
        deps.pr(box, content.project, content.number, content.landed);
    }
    else if (content === null) {
        body.replaceChildren();
    }
    overlayFocus("panel", panel, content && JSON.stringify(content), () => null);
    refreshHere();
    openAgents(panelSession(content));
}
export function followPanelLog() {
    const place = element("panel-body").querySelector(".panel-view.log");
    if (shown?.kind === "log" && place)
        deps.log(place, shown.session, shown.agent, true).catch(failure("subagent log"));
}
function reveal() {
    const sheet = sheetPlate();
    revealParts([...(sheet === null ? [] : [sheet]), ...spotlitParts()]);
}
export function showPanel(content, keepSelection = false) {
    const before = shown;
    const next = withPanel({ panel: shown, sheet: sheetPlate() }, content, window.innerWidth);
    if (next.sheet === null && sheetPlate() !== null)
        closeSheet();
    shown = next.panel;
    draw();
    if (shown)
        requestAnimationFrame(reveal);
    if (!keepSelection && panelSession(before) !== null && shown === null)
        deps.deselect();
}
export const closePanel = () => showPanel(null);
export const showHistory = () => showPanel({ kind: "history" });
export function besideSheet(plate) {
    if (shown && withSheet({ panel: shown, sheet: sheetPlate() }, plate, window.innerWidth).panel === null)
        closePanel();
}
export function followSelection(session) {
    const own = panelSession(shown);
    if (own === null || own === session)
        return;
    shown = session === null ? null : { kind: "story", session };
    draw();
}
export function redrawPanel() {
    if (!mapShown() || shown?.kind !== "history")
        return;
    const place = element("panel-body").querySelector(".panel-view");
    if (place)
        deps.history(place);
}
export function startPanel(given) {
    deps = given;
    const close = closeButton("Close the panel", closePanel, "panel-close");
    close.id = "panel-close";
    element("map-panel").prepend(close);
    let press = null;
    const went = (event) => (press ? Math.max(press.far, Math.hypot(event.clientX - press.x, event.clientY - press.y)) : 0);
    document.addEventListener("pointerdown", (event) => {
        const within = event.composedPath().filter((node) => node instanceof Element);
        press = { within, x: event.clientX, y: event.clientY, far: 0 };
    });
    document.addEventListener("pointermove", (event) => {
        if (press)
            press.far = went(event);
    });
    document.addEventListener("pointercancel", () => {
        press = null;
    });
    document.addEventListener("pointerup", (event) => {
        const began = press;
        const moved = went(event);
        press = null;
        if (began && pressClosesPanel(panelShown(), (selector) => began.within.some((node) => node.matches(selector)), moved))
            closePanel();
    });
    onDraw(() => openAgents(panelSession(panelShown())));
    registerLayer("panel", { open: () => panelShown() !== null, close: closePanel, holdsFocus: () => holdsFocus(element("map-panel")) });
}
