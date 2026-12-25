import { element, svg } from "./dom.js";
import { drawnBounds, giveCameraBack, lendCamera } from "./map.js";
import { briefCamera } from "./map-brief-model.js";
import { drawnAs } from "./map-model.js";
import { chapterParts, panel, steps } from "./map-brief-player.js";
export const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const SPEED = 420;
export const world = (view) => view.slots.canvas.firstElementChild;
export const plateOf = (view, id) => view.slots.canvas.querySelector(`[data-id="${CSS.escape(id)}"]`);
export function unlight(view) {
    const root = world(view);
    if (!root)
        return;
    root.classList.remove("briefing");
    giveCameraBack();
    view.slots.canvas.querySelectorAll(".lit, .arrive").forEach((node) => node.classList.remove("lit", "arrive"));
    clearOrder(view);
    root.querySelector(".map-light")?.remove();
}
const ends = (view, [link, backwards]) => {
    const found = view.doc.links.find((l) => l.id === link);
    return found ? (backwards ? [found.to, found.from] : [found.from, found.to]) : null;
};
function frameOf(view, list) {
    const ids = new Set([...list.flatMap((step) => [...step.on, ...step.hops.flatMap((hop) => ends(view, hop) ?? [])]), ...chapterParts()]);
    const box = drawnBounds(view, new Set([...ids].map((id) => drawnAs(view.zoneOf, id, view.open))));
    return box && { x0: box.x0 - 70, y0: box.y0 - 56, x1: box.x1 + 70, y1: box.y1 + 70 };
}
export function aim(view, step) {
    const root = world(view);
    if (!root)
        return;
    const canvas = view.slots.canvas;
    const area = { w: canvas.clientWidth, h: canvas.clientHeight };
    const left = document.body?.dataset?.panel === "pr" ? Math.max(0, element("map-panel").getBoundingClientRect().right - canvas.getBoundingClientRect().left) : 0;
    const room = { top: 26, bottom: panel().offsetHeight + 40, left: Math.min(left, area.w / 2) };
    const all = frameOf(view, steps());
    let box = all;
    let camera = box && briefCamera(box, area, room, 1.35);
    if (!camera || camera.scale < 0.7) {
        box = frameOf(view, [step]) ?? box;
        camera = box && briefCamera(box, area, room, 1.35);
    }
    if (camera)
        lendCamera(camera);
}
let run = 0;
export const stopLight = () => void run++;
function arrive(view, id) {
    const node = plateOf(view, id);
    if (!node)
        return;
    node.classList.add("lit");
    node.classList.remove("arrive");
    void node.offsetWidth;
    node.classList.add("arrive");
}
export async function runLight(view, hops) {
    const mine = ++run;
    const root = world(view);
    const links = root?.querySelector(".map-links");
    if (!root || !links)
        return;
    root.querySelector(".map-light")?.remove();
    const layer = svg("svg", { class: "map-light", "aria-hidden": "true", width: links.getAttribute("width") ?? "0", height: links.getAttribute("height") ?? "0" });
    root.append(layer);
    const legs = hops.flatMap((hop) => {
        const line = links.querySelector(`.exact[data-link="${CSS.escape(hop[0])}"]`) ?? links.querySelector(`[data-link~="${CSS.escape(hop[0])}"]`);
        const pair = ends(view, hop);
        if (!line || !pair)
            return [];
        const read = (name) => Number(line.getAttribute(name));
        const [p, q] = [{ x: read("x1"), y: read("y1") }, { x: read("x2"), y: read("y2") }];
        const [from, to] = line.getAttribute("data-from") === pair[0] ? [p, q] : [q, p];
        return [{ from, to, ids: pair, len: Math.hypot(to.x - from.x, to.y - from.y) }];
    });
    const lit = (leg) => svg("line", { class: "light-trail", x1: String(leg.from.x), y1: String(leg.from.y), x2: String(leg.to.x), y2: String(leg.to.y) });
    const first = legs[0];
    if (!first)
        return;
    if (reduced()) {
        for (const leg of legs) {
            layer.append(lit(leg));
            leg.ids.forEach((id) => plateOf(view, id)?.classList.add("lit"));
        }
        return;
    }
    const spark = svg("circle", { class: "light-spark", r: "5" });
    layer.append(spark);
    arrive(view, first.ids[0]);
    for (const leg of legs) {
        const trail = lit(leg);
        layer.insertBefore(trail, spark);
        const started = performance.now();
        const time = Math.max(160, (leg.len / SPEED) * 1000);
        await new Promise((done) => {
            const tick = (now) => {
                if (mine !== run)
                    return done();
                const k = Math.min(1, Math.max(0, now - started) / time);
                spark.setAttribute("cx", String(leg.from.x + (leg.to.x - leg.from.x) * k));
                spark.setAttribute("cy", String(leg.from.y + (leg.to.y - leg.from.y) * k));
                trail.setAttribute("x2", String(leg.from.x + (leg.to.x - leg.from.x) * k));
                trail.setAttribute("y2", String(leg.from.y + (leg.to.y - leg.from.y) * k));
                if (k < 1)
                    requestAnimationFrame(tick);
                else
                    done();
            };
            requestAnimationFrame(tick);
        });
        if (mine !== run)
            return;
        arrive(view, leg.ids[1]);
    }
    spark.remove();
}
export function light(view, step) {
    const root = world(view);
    if (!root)
        return;
    root.classList.add("briefing");
    stopLight();
    root.querySelector(".map-light")?.remove();
    const waiting = new Set(reduced() ? [] : step.hops.flatMap((hop) => ends(view, hop) ?? []));
    root.querySelectorAll(".plate, .actor").forEach((node) => {
        node.classList.remove("arrive");
        node.classList.toggle("lit", step.on.includes(node.dataset.id ?? "") && !waiting.has(node.dataset.id ?? ""));
    });
    if (step.hops.length)
        void runLight(view, step.hops);
}
export function clearOrder(view) {
    view.slots.canvas.querySelectorAll(".pick, .picked, .wrong").forEach((node) => node.classList.remove("pick", "picked", "wrong"));
    view.slots.canvas.querySelectorAll(".ord").forEach((node) => node.remove());
}
