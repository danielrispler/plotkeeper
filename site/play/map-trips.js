import { place, text } from "./dom.js";
const TRIP = { pace: 0.46, least: 780, most: 1250, bend: 22, sink: 18, squeeze: 0.22 };
const DOT = { fold: 170, early: 20, pace: 0.62, least: 420, most: 720, unfold: 260 };
const TAIL = { length: 170, share: 0.62, width: 3.8, closes: 420, steps: 26 };
const LIT = { width: 1.5, fades: 700 };
const FAINT = 0.45;
const STEPS = 72;
const SINKING = 0.03;
const clamp = (value, least, most) => Math.min(most, Math.max(least, value));
const to = (at) => `translate(${at.x.toFixed(2)}px, ${at.y.toFixed(2)}px)`;
let layer = null;
const worldOf = (surface) => surface.canvas.querySelector(".map-world");
export const underWay = () => (layer?.childElementCount ?? 0) > 0;
export function keepTrips(surface) {
    const [world, links] = [worldOf(surface), surface.canvas.querySelector(".map-links")];
    if (!world || !links)
        return;
    if (!layer) {
        layer = text("div", "", "crew-trips");
        layer.inert = true;
    }
    if (links.nextSibling !== layer)
        place(world, layer, links.nextSibling);
}
export const clearTrips = () => layer?.replaceChildren();
export const isLaidOut = (surface) => (worldOf(surface)?.offsetWidth ?? 0) > 0;
function measure(world) {
    const frame = world.getBoundingClientRect();
    const inv = world.offsetWidth / frame.width;
    const box = (node) => {
        const { left, top, width, height } = node.getBoundingClientRect();
        return { x: (left - frame.left) * inv, y: (top - frame.top) * inv, w: width * inv, h: height * inv };
    };
    const seat = ({ plate, seat: at }) => {
        const empty = text("span", "", "btn avatar");
        empty.style.setProperty("--seat", String(at));
        plate.querySelector(".plate-chips")?.append(empty);
        const { x, y, w, h } = box(empty);
        empty.remove();
        return { x: x + w / 2, y: y + h / 2 };
    };
    return { inv, box, seat };
}
const apart = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);
function lineBetween({ surface, from, to: goal }, start, end) {
    const between = (a, b) => from.parts.includes(a) && goal.parts.includes(b);
    const ids = new Set(surface.doc.links.flatMap((link) => (between(link.from, link.to) || between(link.to, link.from) ? [link.id] : [])));
    if (!ids.size)
        return null;
    const line = [...surface.canvas.querySelectorAll(".map-links line[data-link]")].find((one) => (one.getAttribute("data-link") ?? "").split(" ").some((id) => ids.has(id)));
    if (!line)
        return null;
    const [x1, y1, x2, y2] = ["x1", "y1", "x2", "y2"].map((name) => Number(line.getAttribute(name)));
    const [a, b] = [{ x: x1, y: y1 }, { x: x2, y: y2 }];
    return apart(a, start) + apart(b, end) <= apart(b, start) + apart(a, end) ? [a, b] : [b, a];
}
const bezier = (u, a, b, c, d) => (1 - u) ** 3 * a + 3 * (1 - u) ** 2 * u * b + 3 * (1 - u) * u * u * c + u ** 3 * d;
const curve = (a, b, c, d) => Array.from({ length: 25 }, (_, i) => ({ x: bezier(i / 24, a.x, b.x, c.x, d.x), y: bezier(i / 24, a.y, b.y, c.y, d.y) }));
function glide(p) {
    let [low, high] = [0, 1];
    for (let i = 0; i < 24; i++) {
        const u = (low + high) / 2;
        if (bezier(u, 0, 0.42, 0.3, 1) < p)
            low = u;
        else
            high = u;
    }
    return bezier(low, 0, 0, 1, 1);
}
function wayAlong(start, goal, [a, b], sinks, inv) {
    const long = apart(a, b) || 1;
    const dir = { x: (b.x - a.x) / long, y: (b.y - a.y) / long };
    const bend = Math.min(TRIP.bend * inv, long / 3);
    const out = curve(start, { x: start.x, y: start.y + sinks[0] }, { x: a.x - dir.x * bend, y: a.y - dir.y * bend }, a);
    const back = curve(b, { x: b.x + dir.x * bend, y: b.y + dir.y * bend }, { x: goal.x, y: goal.y + sinks[1] }, goal);
    const points = [...out, ...back];
    const sums = [0];
    for (const [i, point] of points.slice(1).entries())
        sums.push((sums[i] ?? 0) + apart(point, points[i] ?? point));
    const all = sums.at(-1) ?? 0;
    const gone = Array.from({ length: STEPS + 1 }, (_, i) => all * glide(i / STEPS));
    const path = gone.map((sum) => {
        const next = Math.max(1, sums.findIndex((one) => one >= sum));
        const [p, q, from, till] = [points[next - 1] ?? start, points[next] ?? goal, sums[next - 1] ?? 0, sums[next] ?? all];
        const share = till > from ? clamp((sum - from) / (till - from), 0, 1) : 1;
        return { x: p.x + (q.x - p.x) * share, y: p.y + (q.y - p.y) * share };
    });
    return { long, dir, path, gone, all, heads: gone.map((sum) => clamp(sum - (sums[out.length - 1] ?? 0), 0, long)), ms: clamp(all / inv / TRIP.pace, TRIP.least, TRIP.most) };
}
const drawnAs = (box, looks, style) => {
    const node = text("i", "", looks);
    Object.assign(node.style, style);
    box.append(node);
    return node;
};
function trail(box, { long, dir, heads, ms }, from, inv, level) {
    const turn = `rotate(${Math.atan2(dir.y, dir.x).toFixed(4)}rad)`;
    const [width, tall] = [LIT.width * inv, TAIL.width * inv];
    const lit = drawnAs(box, "trip-line", { width: `${long}px`, height: `${width}px`, marginTop: `${-width / 2}px`, transform: `${to(from)} ${turn}` });
    const most = Math.min(long * TAIL.share, TAIL.length * inv);
    const tail = drawnAs(box, "trip-tail", { width: `${most}px`, height: `${tall}px`, margin: `${-tall / 2}px 0 0 ${-most}px` });
    const all = ms + TAIL.closes;
    const shape = (head, length, opacity, offset) => ({ transform: `${to({ x: from.x + dir.x * head, y: from.y + dir.y * head })} ${turn} scaleX(${Math.max(0.001, length / most).toFixed(4)})`, opacity, offset });
    const strong = 0.85 * level;
    const frames = heads.map((head, i) => shape(head, Math.min(most, head), head > 0 ? strong : 0, ((i / STEPS) * ms) / all));
    for (let i = 1; i <= TAIL.steps; i++) {
        const left = 1 - i / TAIL.steps;
        frames.push(shape(long, most * left ** 2, strong * left, (ms + (1 - left) * TAIL.closes) / all));
    }
    tail.animate(frames, { duration: all }).onfinish = () => tail.remove();
    const glow = 0.5 * level;
    lit.animate([{ opacity: 0 }, { opacity: glow, offset: 0.3 }, { opacity: glow, offset: ms / (ms + LIT.fades) }, { opacity: 0 }], { duration: ms + LIT.fades }).onfinish = () => box.remove();
}
const squeezed = (p) => 1 - TRIP.squeeze * Math.min(1, clamp(p / 0.3, 0, 1), clamp((1 - p) / 0.38, 0, 1));
function alongLine(box, given, way, line, inv) {
    const { path, gone, all, ms } = way;
    trail(box, way, line, inv, given.faint ? FAINT : 1);
    const when = (sum) => clamp(gone.findIndex((one) => one >= sum) / STEPS, 0.02 + SINKING, 0.98 - SINKING);
    const [sunk, rises] = [when(1.5 * inv) + SINKING, when(all - 2.5 * inv) - SINKING];
    box.append(given.picture);
    const main = given.picture.animate(path.map((at, i) => {
        const p = i / STEPS;
        return { transform: `${to(at)} scale(${(inv * squeezed(p)).toFixed(4)})`, opacity: Math.min(1, p / sunk, (1 - p) / (1 - rises)) };
    }), { duration: ms });
    const comes = given.arrives?.animate([{ opacity: 0 }, {}], { delay: rises * ms, duration: (1 - rises) * ms, fill: "backwards" });
    const leaves = given.leaves?.animate([{}, { opacity: 0 }], { duration: sunk * ms });
    return { main, comes, leaves };
}
const shrunk = (scale) => `translate(-50%, 50%) scale(${scale}) translate(50%, -50%)`;
function asDot(box, given, start, goal, inv) {
    const dot = drawnAs(box, "trip-dot", {});
    const goes = clamp(apart(start, goal) / inv / DOT.pace, DOT.least, DOT.most);
    const at = (point, opacity, offset) => ({ transform: `${to(point)} scale(${inv.toFixed(4)})`, opacity, ...(offset === undefined ? {} : { offset }) });
    const between = (share) => ({ x: start.x + (goal.x - start.x) * share, y: start.y + (goal.y - start.y) * share });
    const main = dot.animate([at(start, 0), at(between(0.2), 0.9, 0.2), at(between(0.8), 0.9, 0.8), at(goal, 0)], { delay: DOT.fold - DOT.early, duration: goes, endDelay: DOT.early + DOT.unfold, easing: "cubic-bezier(.5, 0, .2, 1)", fill: "both" });
    const comes = given.arrives?.animate([{ transform: shrunk(0.7), opacity: 0 }, { transform: shrunk(1) }], { delay: DOT.fold + goes, duration: DOT.unfold, easing: "cubic-bezier(.2, .7, .2, 1)", fill: "backwards" });
    const leaves = given.leaves?.animate([{ transform: shrunk(1) }, { transform: shrunk(0.45), opacity: 0 }], { duration: DOT.fold, easing: "ease-in" });
    return { main, comes, leaves };
}
export function travel(given) {
    keepTrips(given.surface);
    const box = text("div", "", "crew-trip");
    layer?.append(box);
    const { inv, box: boxOf, seat } = measure(worldOf(given.surface) ?? given.surface.canvas);
    const [start, goal] = [seat(given.from), seat(given.to)];
    const line = lineBetween(given, start, goal);
    const sink = ({ plate }, end) => (end.y < boxOf(plate).y + 4 * inv ? 0 : TRIP.sink * inv);
    const { main, comes, leaves } = line ? alongLine(box, given, wayAlong(start, goal, line, [sink(given.from, line[0]), sink(given.to, line[1])], inv), line[0], inv) : asDot(box, given, start, goal, inv);
    if (leaves)
        leaves.onfinish = () => given.leaves?.remove();
    main.onfinish = () => {
        if (line)
            given.picture.remove();
        else
            box.remove();
        given.land();
    };
    return {
        box,
        stop() {
            main.onfinish = null;
            box.remove();
            given.leaves?.remove();
            comes?.cancel();
        },
    };
}
