import { currentSurface, onSurface } from "./map-surface.js";
import { element, hint, keyed, patch, text } from "./dom.js";
import { inAgentColours, logoMark } from "./logos.js";
import { languagesLine, own } from "./map-model.js";
import { mistIntroduction } from "./introduce.js";
import { lookWords } from "./words.js";
let deps;
function row(key, drawn, words) {
    const [item, at] = [keyed(text("li", "", "legend-row"), `legend ${key}`), text("span", "", "legend-mark")];
    drawn.setAttribute("aria-hidden", "true");
    at.append(drawn);
    item.append(at, text("span", words));
    return item;
}
function agentRows() {
    const avatar = (look, words = "") => {
        const [node, face] = [inAgentColours(text("span", "", "avatar"), "claude"), text("span", "", "avatar-face")];
        node.dataset.look = look;
        face.append(logoMark("claude"));
        node.append(face);
        return row(look, node, lookWords[look] + words);
    };
    const pixel = inAgentColours(text("span", "", "crew-pixel"), "claude");
    return [
        avatar("editing", ", on the part where it last changed a file"), avatar("reading", ", it has changed nothing this turn"),
        row("pixel", pixel, "A file it changed"), avatar("needs-you"), avatar("finished", ", and you haven't looked yet"),
    ];
}
function liveRows({ state, scrub }, parts) {
    const swatch = (strength) => text("span", "", `mist-swatch ${strength}`);
    const misted = !scrub && parts.some((part) => own(state.fog, part.id));
    return [
        row("check", text("span", "", "law-mark check"), "A law, backed by a check"),
        row("trust", text("span", "", "law-mark trust"), "A law, on trust"),
        row("broken", text("span", "", "law-broken"), "A test that backs a law failed on main"),
        ...(state.personal && !misted ? [] : [row("mist", hint(keyed(swatch("thin"), "legend mist swatch"), mistIntroduction), "Mist: changes you haven't caught up on")]),
        ...(state.personal ? [] : [row("thick", swatch("thick"), "Stronger mist: laws, links or flows changed")]),
    ];
}
function drawLegend() {
    const [button, legend, surface] = [element("map-legend-button"), element("map-legend"), currentSurface()];
    const live = surface?.kind === "live" ? deps.live() : null;
    if (!surface || surface.kind === "draft" || (live ? live.timeline : !surface.now)) {
        if (legend.matches(":popover-open"))
            legend.hidePopover();
        const focused = document.activeElement === button;
        button.hidden = true;
        if (focused)
            (surface?.canvas ?? element("map")).focus({ preventScroll: true });
        return;
    }
    button.hidden = false;
    if (!legend.matches(":popover-open"))
        return;
    fill();
}
function fill() {
    const surface = currentSurface();
    if (!surface)
        return;
    const live = surface.kind === "live" ? deps.live() : null;
    const languages = live ? null : languagesLine(deps.unread());
    const list = keyed(text("ul", "", "legend-list"), "legend list");
    list.setAttribute("role", "list");
    list.append(...(surface.now ? agentRows() : []), ...(live ? liveRows(live, surface.doc.parts) : []), ...(languages ? [text("li", languages, "legend-languages")] : []));
    patch(element("map-legend"), [list]);
}
export function startMapLegend(given) {
    deps = given;
    hint(element("map-legend-button"), "What the marks on the map mean", "start");
    const legend = element("map-legend");
    legend.addEventListener("beforetoggle", (event) => {
        if (event.newState === "open")
            fill();
        else
            legend.replaceChildren();
    });
    onSurface((change) => {
        if (change === "swapped" || change === "drawn")
            drawLegend();
    });
}
