import { availability, closeButton, element, failure, hint, invoke, pressable, promptBox, sayAction, text } from "./dom.js";
import { onDraw, registerLayer, reloadMap, shownProject } from "./map.js";
import { copyOverturn, overturnReport } from "./ratify.js";
import { logStop } from "./stop-rules.js";
import { holdsFocus, overlayFocus } from "./overlay-focus.js";
import { estimateLine, spentLine } from "./run-cost.js";
const staleWords = "This may be out of date: a part on it changed since it was built";
export function exploreOffers(worlds, key) {
    const world = worlds?.worlds[key];
    const open = world?.page ? [{ label: "Open", title: "Open the micro-world", act: "open" }] : [];
    if (!worlds?.on)
        return open.length ? open : [{ label: "Copy prompt", title: "Copy a prompt that builds this micro-world, to paste into your own agent", act: "explore" }];
    if (!world)
        return [{ label: "Explore this", title: "Build a small simulator of this mechanism from the real code", act: "explore" }];
    switch (world.phase) {
        case "building":
            return [...open, { label: "Building…", title: "A background run is building it", act: null }];
        case "ready":
            return world.stale ? [...open, { label: "Rebuild", title: "Build it again from the code as it is now", act: "explore" }] : open;
        case "failed":
            return [
                ...open,
                { label: "Copy prompt", title: "Copy a prompt that builds it, to paste into your own agent", act: "copy" },
                { label: "Try again", title: "Start another run", act: "explore" },
            ];
    }
}
const button = (words, title, click) => {
    const node = pressable(text("button", words, "btn quiet"), null);
    if (click) {
        hint(node, title);
        node.addEventListener("click", click);
    }
    else
        availability(node, title, title);
    return node;
};
export function exploreNode(worlds, key, act) {
    const node = text("div", "", "micro-world-row");
    node.dataset.world = key;
    const world = worlds?.worlds[key];
    const click = (offer) => {
        if (offer.act === "copy")
            return () => act.copy(world?.prompt ?? "");
        return offer.act ? act[offer.act] : null;
    };
    const offers = exploreOffers(worlds, key);
    node.append(...offers.map((offer) => button(offer.label, offer.title, click(offer))));
    const costs = worlds?.on && offers.some((offer) => offer.act === "explore") ? estimateLine(worlds.estimate, "micro-world-cost", "span") : null;
    if (costs)
        node.append(costs);
    const took = spentLine(world?.cost, "micro-world-cost", "span");
    if (took)
        node.append(took);
    if (world?.page && world.stale)
        node.append(text("span", staleWords, "micro-world-stale"));
    if (world?.phase === "failed" && world.line)
        node.append(text("p", world.line, "micro-world-why"));
    return node;
}
export function frameNode(html) {
    const frame = document.createElement("iframe");
    frame.className = "micro-world-frame";
    frame.setAttribute("sandbox", "allow-scripts");
    frame.setAttribute("referrerpolicy", "no-referrer");
    frame.setAttribute("aria-label", "Micro-world");
    frame.setAttribute("srcdoc", html);
    return frame;
}
export function worldNodes(name, html, world, act, estimate) {
    const head = text("div", "", "micro-world-head");
    head.append(text("h2", name, "micro-world-title"));
    if (world?.stale)
        head.append(text("span", staleWords, "micro-world-stale"), button("Rebuild", "Build it again from the code as it is now", act.rebuild));
    const costs = world?.stale ? estimateLine(estimate, "micro-world-cost", "span") : null;
    if (costs)
        head.append(costs);
    head.append(closeButton("Close the micro-world", act.close));
    return [head, frameNode(html)];
}
let shown = null;
const overlay = () => element("map-micro-world");
export function paintWorld(box, name, html, world, act, estimate) {
    const [head, frame] = worldNodes(name, html, world, act, estimate);
    const [shownHead, shownFrame] = box.children;
    if (shownHead && shownFrame?.getAttribute("srcdoc") === html)
        box.replaceChild(head, shownHead);
    else
        box.replaceChildren(head, frame);
}
function paint(worlds) {
    const box = overlay();
    if (!shown) {
        box.hidden = true;
        box.replaceChildren();
        overlayFocus("micro-world", box, null);
        return;
    }
    const now = shown;
    paintWorld(box, now.name, now.html, worlds?.worlds[now.key], {
        rebuild: () => {
            close();
            now.explore();
        },
        close,
    }, worlds?.estimate);
    box.hidden = false;
    overlayFocus("micro-world", box, `${now.project} ${now.key}`);
}
function close() {
    shown = null;
    paint();
}
async function openMicroWorld(project, key, name, worlds, explore) {
    try {
        const html = await invoke("micro_world_page", { project, key });
        if (shownProject() !== project)
            return;
        shown = { project, key, name, html, explore };
        logStop("micro-world-opened", project);
        paint(worlds);
    }
    catch (e) {
        failure("micro_world_page", "error")(e);
    }
}
const copied = new Map();
function noteNodes(key) {
    const note = copied.get(key);
    if (!note)
        return [];
    const line = text("p", note.line, "run-copied");
    if (note.manual === null)
        return [line];
    const area = promptBox(note.manual);
    return [line, area];
}
async function copyPrompt(key, prompt, row) {
    const note = overturnReport(await copyOverturn(prompt, navigator.clipboard?.writeText?.bind(navigator.clipboard)), prompt);
    copied.set(key, note);
    for (const child of [...row.children])
        if (child.className === "run-copied" || child.className === "ratify-prompt")
            row.removeChild(child);
    row.append(...noteNodes(key));
    sayAction(note.line);
}
export function exploreSubject(project, key, subject, row) {
    invoke("micro_world_explore", { project, subject })
        .then((explored) => (explored.started || !explored.prompt ? reloadMap() : copyPrompt(key, explored.prompt, row)))
        .catch(failure("micro_world_explore", "error"));
}
export function exploreRow(project, worlds, key, name, subject) {
    const explore = () => exploreSubject(project, key, subject, node);
    const node = exploreNode(worlds, key, {
        explore,
        open: () => void openMicroWorld(project, key, name, worlds, explore),
        copy: (prompt) => void copyPrompt(key, prompt, node),
    });
    node.append(...noteNodes(key));
    return node;
}
export function startMicroWorld() {
    registerLayer("micro-world", { open: () => shown !== null, close, holdsFocus: () => holdsFocus(overlay()) });
    onDraw((view) => {
        if (shown && (view.project !== shown.project || view.scrub))
            shown = null;
        paint(view.state.micro_worlds);
    });
}
