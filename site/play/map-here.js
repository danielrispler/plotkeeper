import { agentsHere, onAgents } from "./map-agents.js";
import { onFreePress, onFreeWeek, syncSide } from "./map.js";
import { currentSurface, onSurface } from "./map-surface.js";
import { closeButton, element, keyed, patch, text } from "./dom.js";
import { inAgentColours, logo, logoKey } from "./logos.js";
import { overlayFocus } from "./overlay-focus.js";
import { sessionName } from "./list-model.js";
import { lookWords, plural } from "./words.js";
import { own } from "./map-model.js";
import { weekList } from "./map-week.js";
let deps;
let open = null;
const slot = () => element("map-sheet");
const list = (rows, className = "here-list") => {
    const node = text("ul", "", className);
    node.setAttribute("role", "list");
    node.append(...rows);
    return node;
};
const path = (words) => Object.assign(text("code", words), { translate: false });
function section(heading, body) {
    const node = keyed(text("section", "", "here-section"), heading);
    node.append(text("h3", heading, "sheet-heading here-heading"), body);
    return node;
}
function agentRow({ key, session, subagent, look, files }) {
    const [kind, name] = [logoKey(session), sessionName(session)];
    const row = inAgentColours(keyed(text("li", "", "here-line here-agent"), `here ${key}`), kind);
    const disc = text("span", "", "here-disc");
    disc.append(logo(kind, undefined, `here-${key}`));
    const what = text("div", "", "here-what");
    what.append(text("span", subagent ? subagent.name : name, "here-name"), " ", ...(subagent ? [text("span", `in ${name}`, "here-of"), " "] : []), text("span", lookWords[look], `here-look${look === "needs-you" ? " needs-you" : ""}`), ...(files.length ? [" ", list(files.map((file) => {
            const item = keyed(text("li", "", "here-file"), file);
            item.append(path(file));
            return item;
        }), "here-files")] : []));
    row.append(disc, what);
    return row;
}
function hereNow(part) {
    const agents = agentsHere([part]);
    return agents.length ? [section("Here now", list(agents.map(agentRow)))] : [];
}
export function hereSlot(part) {
    const node = text("div", "", "here-slot");
    node.dataset.part = part;
    node.append(...hereNow(part));
    return node;
}
function connected(surface, part) {
    const names = (ids) => surface.doc.parts.filter((each) => ids.includes(each.id)).map((each) => each.name).join(", ");
    const uses = names(surface.doc.links.flatMap((link) => (link.from === part ? [link.to] : [])));
    const usedBy = names(surface.doc.links.flatMap((link) => (link.to === part ? [link.from] : [])));
    const line = (says, of) => (of ? [keyed(text("li", `${says} ${of}`, "here-line"), says)] : []);
    const rows = [...line("Uses", uses), ...line("Used by", usedBy)];
    return rows.length ? [section("Connected to", list(rows))] : [];
}
function panelOf(surface, part) {
    const { files, week } = deps.facts() ?? { files: {}, week: null };
    const panel = keyed(text("div", "", "sheet free-part"), `free part ${surface.project} ${part.id}`);
    panel.dataset.part = part.id;
    const header = text("div", "", "sheet-header");
    header.append(text("h2", part.name, "sheet-name"), keyed(closeButton("Close the panel", closeFreePart, "sheet-close"), "close free part"));
    const where = text("p", "", "here-where");
    where.append(...part.paths.flatMap((each, i) => (i ? [", ", path(each)] : [path(each)])), ` · ${plural(own(files, part.id) ?? 0, "file")}`);
    const here = hereNow(part.id);
    const commits = own(week?.parts, part.id)?.commits ?? [];
    panel.append(header, where, ...here, ...(commits.length ? [section("This week", weekList(surface.project, commits))] : []), ...(here.length ? [] : connected(surface, part.id)));
    return panel;
}
function markPlate(part) {
    for (const plate of currentSurface()?.canvas.querySelectorAll(".plate[data-id]") ?? [])
        plate.classList.toggle("open", plate.dataset.id === part);
}
export function refreshHereNow() {
    const surface = currentSurface();
    if (!open) {
        for (const node of slot().querySelectorAll(".here-slot"))
            patch(node, hereNow(node.dataset.part ?? ""));
        return;
    }
    const free = surface?.kind === "scan" && surface.project === open.project ? surface : null;
    const part = free?.doc.parts.find((each) => each.id === open?.part);
    if (!free || !part)
        return leave();
    const focused = slot().contains(document.activeElement);
    patch(slot(), [panelOf(free, part)]);
    if (focused && !slot().contains(document.activeElement))
        slot().querySelector(".sheet-close")?.focus({ preventScroll: true });
    markPlate(part.id);
}
function leave() {
    const inside = slot().contains(document.activeElement);
    close(false);
    if (inside)
        currentSurface()?.canvas.focus({ preventScroll: true });
    syncSide();
}
function close(giveBack) {
    if (!open)
        return;
    open = null;
    slot().querySelector(".free-part")?.remove();
    overlayFocus("free part", slot(), null, undefined, giveBack);
}
export const freePart = () => open?.part ?? null;
export function closeFreePart() {
    if (!open)
        return;
    close(true);
    markPlate(null);
    syncSide();
}
export function openFreePart(part) {
    const surface = currentSurface();
    if (surface?.kind !== "scan")
        return;
    deps.besideSheet(part);
    const side = element("map-side");
    if (open?.part !== part)
        side.scrollTop = 0;
    open = { project: surface.project, part };
    refreshHereNow();
    syncSide();
    overlayFocus("free part", slot(), part);
}
export function startMapHere(given) {
    deps = given;
    onFreePress(openFreePart);
    onFreeWeek(refreshHereNow);
    onAgents(refreshHereNow);
    onSurface((change) => {
        if (change === "drawn" || change === "swapped")
            refreshHereNow();
    });
}
