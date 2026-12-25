import { logStop } from "./stop-rules.js";
import { closeButton, hint, scrollingPre, text } from "./dom.js";
import { currentMap, onDraw, registerLayer, syncSide } from "./map.js";
import { holdsFocus, keepFocusIn, overlayFocus } from "./overlay-focus.js";
let open = null;
let openings = 0;
export function openDrawer(drawer) {
    const view = currentMap();
    if (!view)
        return;
    open = { project: view.project, drawer, opened: ++openings };
    logStop("proof", view.project);
    drawDrawer(view);
}
export function closeDrawer() {
    const view = currentMap();
    open = null;
    if (view)
        drawDrawer(view);
}
const drawerOpen = () => open !== null && currentMap()?.project === open.project;
export function jumpLink(jump) {
    const link = text("a", jump.label, "btn quiet drawer-jump");
    if (jump.to.url.startsWith("https://"))
        link.setAttribute("href", jump.to.url);
    link.setAttribute("target", "_blank");
    link.setAttribute("rel", "noopener");
    hint(link, jump.title);
    return link;
}
function numberedPre(code, first, mark, name) {
    const pre = scrollingPre("", "drawer-code drawer-lines", name);
    pre.setAttribute("role", "region");
    const body = document.createElement("code");
    body.translate = false;
    code.split("\n").forEach((words, i) => {
        const n = first + i;
        const line = text(n === mark ? "mark" : "span", "", "drawer-line");
        line.append(text("span", String(n), "drawer-n"), words);
        body.append(line, "\n");
    });
    pre.append(body);
    return pre;
}
function drawDrawer(view) {
    const slot = view.slots.drawer;
    if (!open || open.project !== view.project) {
        open = null;
        slot.replaceChildren();
        overlayFocus("drawer", slot, null);
        return syncSide(view.slots);
    }
    const { drawer } = open;
    const refocus = keepFocusIn("drawer", slot, String(open.opened));
    const closer = closeButton("Close the drawer", closeDrawer, "sheet-close");
    const card = text("div", "", "drawer");
    card.append(closer, text("h2", drawer.title, "drawer-title"));
    if (drawer.note)
        card.append(text("p", drawer.note, "drawer-note"));
    for (const block of drawer.blocks) {
        const part = text("div", "", "drawer-block");
        if (block.label)
            part.append(text("p", block.label, "drawer-label"));
        const name = block.label ?? drawer.title;
        part.append(block.first ? numberedPre(block.code, block.first, block.mark, name) : scrollingPre(block.code, "drawer-code", name));
        if (block.jumps.length)
            part.append(...block.jumps.map(jumpLink));
        card.append(part);
    }
    if (drawer.picks?.length) {
        const list = text("ul", "", "drawer-picks");
        list.setAttribute("role", "list");
        for (const pick of drawer.picks) {
            const button = text("button", pick.label, "btn quiet drawer-pick");
            button.setAttribute("type", "button");
            button.translate = false;
            hint(button, pick.title);
            button.addEventListener("click", pick.open);
            const item = text("li", "");
            item.append(button);
            list.append(item);
        }
        card.append(list);
    }
    if (drawer.jumps.length)
        card.append(...drawer.jumps.map(jumpLink));
    slot.replaceChildren(card);
    refocus();
    syncSide(view.slots);
    overlayFocus("drawer", slot, String(open.opened));
}
onDraw(drawDrawer);
registerLayer("drawer", { open: drawerOpen, close: closeDrawer, holdsFocus: () => holdsFocus(currentMap()?.slots.drawer ?? null) });
