import { zoneOf } from "./map-model.js";
let shown = null;
export const currentSurface = () => shown;
const hooks = [];
export const onSurface = (hook) => void hooks.push(hook);
const tell = (change) => {
    const told = shown;
    for (const hook of hooks)
        if (shown === told)
            hook(change, told);
};
let firstNow = true;
export const firstShowsNow = (now) => {
    firstNow = now;
};
export const firstSurface = (kind, project, text, doc, canvas) => ({ kind, project, text, doc, zoneOf: zoneOf(doc), open: new Set(doc.zones.map((zone) => zone.id)), canvas, now: firstNow });
export function showSurface(next) {
    const before = shown;
    if (!before && !next)
        return;
    shown = next;
    tell(before && next && before.kind === next.kind && before.project === next.project && before.now === next.now ? "drawn" : "swapped");
}
export const surfaceMoved = () => shown && tell("moved");
export const surfaceZoomed = (canvas) => shown?.canvas === canvas && tell("zoomed");
