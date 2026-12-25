import { buildRange } from "./map-model.js";
const writerSeconds = (parts, files) => 3.0 + 3.8 * parts + 6.8 * Math.log10(1 + files);
const reviewerSeconds = (parts) => 16 + 2.9 * parts;
const unknownFiles = 20;
const ratioOf = (seen) => (seen.length ? Math.min(Math.max(seen.reduce((a, b) => a + b, 0) / seen.length, 0.6), 2.5) : 1);
const words = (seconds) => (seconds < 10 ? "a few seconds left" : seconds < 60 ? `about ${Math.round(seconds / 5) * 5} s left` : `about ${Math.round(seconds / 60)} min left`);
const live = (group) => !group.undone;
const runs = (group) => group.state === "waiting" || group.state === "writing" || group.state === "checking";
const failed = (group) => group.state === "writer-failed" || group.state === "reviewer-failed";
export const stepsRun = (groups) => groups.some((group) => live(group) && runs(group));
const zoneGroup = (group) => group.zones.length > 0 && group.parts.length === 0;
function estimates(group, files) {
    const zone = zoneGroup(group);
    const size = zone ? group.zones.length : group.parts.length;
    const held = group.parts.reduce((sum, id) => sum + (files[id] ?? unknownFiles), 0);
    return [group.check ? 0 : writerSeconds(size, zone ? 0 : held), reviewerSeconds(size)];
}
function covered(groups, files) {
    const spent = groups.filter((group) => live(group) && group.parts.length > 0).map((group) => {
        const [w, r] = estimates(group, files);
        return group.state === "done" ? w + r : group.state === "checking" || group.state === "reviewer-failed" ? w : 0;
    });
    return Math.max(0, ...spent);
}
function phaseOf(groups, ready) {
    if (ready)
        return "Ready";
    const now = groups.filter(live);
    if (now.some((group) => group.redraft && (group.state === "writing" || group.state === "checking")))
        return "Fixing flags";
    if (now.some((group) => !group.redraft && group.parts.length && group.state === "writing"))
        return "Writing";
    if (!stepsRun(groups) && now.some((group) => group.state === "writer-failed"))
        return "Writing";
    return "Checking";
}
function secondsLeft(run, groups, files, now) {
    let [writersLeft, zoneLeft, over] = [0, 0, false];
    groups.forEach((group, i) => {
        const [w0, r0] = estimates(group, files);
        const before = run.at.get(i);
        if (before?.[0] !== group.state) {
            if (before?.[0] === "writing" && group.state === "checking")
                run.writes.push((now - before[1]) / 1000 / w0);
            if (before?.[0] === "checking" && group.state === "done")
                run.checks.push((now - before[1]) / 1000 / r0);
            run.at.set(i, [group.state, now]);
        }
        if (!live(group))
            return;
        const elapsed = (now - (run.at.get(i)?.[1] ?? now)) / 1000;
        const [w, r] = [w0 * ratioOf(run.writes), r0 * ratioOf(run.checks)];
        const rest = (estimate) => {
            if (elapsed > estimate * 0.9)
                over = true;
            return Math.max(estimate - elapsed, 0.35 * elapsed, 2);
        };
        const left = group.state === "writing" ? rest(w) + r : group.state === "checking" ? rest(r) : group.state === "waiting" ? w + r : 0;
        if (zoneGroup(group))
            zoneLeft = left;
        else
            writersLeft = Math.max(writersLeft, left);
    });
    const zoneWaits = groups.some((group) => zoneGroup(group) && group.state === "waiting");
    return { left: zoneWaits ? writersLeft + zoneLeft : Math.max(writersLeft, zoneLeft), over };
}
function runningFill(run, raw, top, left, now) {
    let next = raw;
    if (raw >= run.shown)
        run.anchor = null;
    else {
        run.anchor ??= { from: run.shown, at: now };
        const since = (now - run.anchor.at) / 1000;
        next = run.anchor.from + Math.max(top - run.anchor.from, 0) * 0.95 * (since / (since + left));
    }
    const dt = Math.min((now - (run.last ?? now)) / 1000, 2);
    return Math.min(Math.max(next, run.shown + (1 - run.shown) * Math.min(dt / (4 * (left + 10)), 0.05)), 0.97);
}
const written = (group) => group.state === "checking" || group.state === "done" || group.state === "reviewer-failed";
const original = (group) => live(group) && !group.redraft && group.parts.length > 0;
export const hasWords = (groups) => groups.some((group) => original(group) && written(group));
function firstMap(start) {
    let shown = 0;
    let completed = 0;
    return (groups, _files, now, msPerPart) => {
        const [, total] = buildRange(groups.filter(original).reduce((n, group) => n + group.parts.length, 0), msPerPart);
        const active = groups.filter(live);
        const done = active.length > 0 && active.every((group) => group.state === "done");
        const running = stepsRun(active);
        const phase = done ? "Saving your map" : !hasWords(active) ? "Reading your code"
            : active.some((group) => original(group) && group.state === "writing") ? "Writing" : "Double-checking";
        const landed = active.reduce((n, group) => n + Number(written(group)) + Number(group.state === "done"), 0);
        start ??= now - total * landed / Math.max(1, 2 * active.length);
        const elapsed = now - start;
        if (landed > completed) {
            shown = Math.max(shown, Math.min(0.97, elapsed / total));
            completed = landed;
        }
        const said = !running ? "" : elapsed >= total ? "taking a little longer than usual" : words((total - elapsed) / 1000);
        return { fill: done ? 1 : shown, phase, said, running };
    };
}
export function progressRun(retry = true, start) {
    if (retry)
        return firstMap(start);
    const run = { start: null, at: new Map(), writes: [], checks: [], shown: 0, last: null, anchor: null };
    return (groups, files, now) => {
        run.start ??= now - covered(groups, files) * 1000;
        const { left, over } = secondsLeft(run, groups, files, now);
        const ready = groups.length > 0 && groups.filter(live).every((group) => group.state === "done" || failed(group));
        const running = stepsRun(groups);
        const elapsed = (now - run.start) / 1000;
        const flagsMayCome = groups.some((group) => live(group) && !group.redraft && group.parts.length > 0 && runs(group));
        const top = flagsMayCome ? 0.85 : 1;
        const raw = elapsed + left > 0 ? Math.min(elapsed / (elapsed + left), 0.99) * top : 0;
        const next = ready ? 1 : running ? runningFill(run, raw, top, left, now) : run.shown;
        run.shown = Math.max(run.shown, next);
        run.last = now;
        const said = ready || !running ? "" : over ? "taking a little longer than usual" : words(left);
        return { fill: run.shown, phase: phaseOf(groups, ready), said, running };
    };
}
