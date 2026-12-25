export function duration(ms) {
    const seconds = Math.max(0, Math.floor(ms / 1000));
    if (seconds < 60)
        return `${seconds}s`;
    const minutes = Math.floor(seconds / 60);
    if (minutes < 60)
        return `${minutes}m`;
    return `${Math.floor(minutes / 60)}h ${String(minutes % 60).padStart(2, "0")}m`;
}
const clock = (label, span) => (now) => {
    const ms = (span.end ?? now) - span.start;
    return ms < 60_000 ? "" : `${label} ${duration(ms)}`;
};
export function times(session, step) {
    const end = session.state === "ended" ? session.last_event_at : null;
    const parts = [["Time since the session started", clock("Session", { start: session.started_at, end })]];
    const turn = session.turn_span;
    if (turn)
        parts.push(["Time on the current prompt", clock("Turn", turn)]);
    if (step)
        parts.push(["Time on the current step", clock("Step", step)]);
    return parts;
}
export function checkTime(line, now) {
    const took = duration((line.ended_at ?? now) - line.started_at);
    return line.status === "running" && line.typical_ms !== null ? `${took} of usually ${duration(line.typical_ms)}` : took;
}
const phaseNames = {
    orienting: "Orienting",
    designing: "Designing",
    implementing: "Implementing",
    checking: "Checking",
    reviewing: "Reviewing",
    opening_pr: "Opening the PR",
    waiting_on_ci: "Waiting on CI",
    merged: "Merged",
};
export function estimateText(work) {
    const phase = work.phases.at(-1)?.phase;
    if (phase === undefined)
        return "";
    if (phase === "merged")
        return phaseNames.merged;
    const range = work.estimate.range;
    if (work.estimate.depends_on_you)
        return `${phaseNames[phase]} · depends on you`;
    if (range === null)
        return phaseNames[phase];
    if (range[1] < 60_000)
        return `${phaseNames[phase]} · past its estimate`;
    if (range[0] < 60_000)
        return `${phaseNames[phase]} · est. up to ${duration(range[1])} left`;
    return `${phaseNames[phase]} · est. ${duration(range[0])}–${duration(range[1])} left`;
}
const counting = new Map();
const drawn = new Map();
export function counts(node, draw, key) {
    node.textContent = draw(Date.now());
    node.dataset.key = `count ${key}`;
    counting.set(node, key);
    drawn.set(key, draw);
    tickOn();
    return node;
}
let ticking = false;
function tickOn() {
    if (ticking || typeof setInterval !== "function")
        return;
    ticking = true;
    const timer = setInterval(() => {
        const now = Date.now();
        for (const [node, key] of counting) {
            const next = drawn.get(key)?.(now) ?? "";
            if (!node.isConnected)
                counting.delete(node);
            else if (node.textContent !== next)
                node.textContent = next;
        }
        const counted = new Set(counting.values());
        for (const key of [...drawn.keys()])
            if (!counted.has(key))
                drawn.delete(key);
    }, 1000);
    timer.unref?.();
}
