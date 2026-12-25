import { failure, invoke } from "./dom.js";
export const localDay = (at = new Date()) => {
    const two = (n) => String(n).padStart(2, "0");
    return `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`;
};
const dayKinds = new Set(["session", "map-open", "map-action"]);
const prKinds = new Set(["brief-offered", "unconfirmed-seen", "guard-offered"]);
const told = new Set();
export function logStop(kind, project = null, pr = null, ms) {
    const day = localDay();
    const key = dayKinds.has(kind) ? `${day}|${kind}|${project}` : prKinds.has(kind) ? `${kind}|${project}|${pr}` : null;
    if (key !== null) {
        if (told.has(key))
            return;
        told.add(key);
    }
    invoke("stop_log", { kind, project, day, pr, ...(ms === undefined ? {} : { ms }) }).catch(failure("stop_log"));
}
let scanned = false;
const builds = new Map();
export function markMap(mark, project, now = performance.now()) {
    if (mark === "scan") {
        if (!scanned)
            logStop("map-scan-clickable", project, null, Math.round(now));
        scanned = true;
        return;
    }
    if (mark === "build") {
        builds.set(project, { start: now, words: false });
        return;
    }
    const run = builds.get(project);
    if (!run)
        return;
    if (mark === "cancel") {
        builds.delete(project);
    }
    else if (mark === "interact") {
        if (run.live === undefined)
            return;
        logStop("map-first-interaction", project, null, Math.round(now - run.live));
        builds.delete(project);
    }
    else if (run.live === undefined) {
        const ms = Math.round(now - run.start);
        if (!run.words)
            logStop("map-first-words", project, null, ms);
        run.words = true;
        if (mark === "live") {
            logStop("map-live-clickable", project, null, ms);
            run.live = now;
        }
    }
}
