import { narrowBelow } from "./map-model.js";
const list = 252;
const strip = 56;
export function arrange(window, { focus = false, folded = false } = {}) {
    if (focus)
        return { mode: "focus", list: 0 };
    return window >= narrowBelow && !folded ? { mode: "full", list } : { mode: "strip", list: strip };
}
export function listOverlaid(classes, mode) {
    return mode !== "full" && [...classes].some((name) => name === "list-open" || name === "list-peek");
}
