import { counted, own } from "./map-model.js";
export function fogActions(fog, offer) {
    if (!fog)
        return { main: null, second: null };
    if (!offer)
        return { main: null, second: "Mark as caught up" };
    const main = offer.kind === "chapter"
        ? { label: `Read #${offer.pr}'s brief`, title: "Open the chapter of this PR's brief that covers this part", note: null, disabled: false, open: { kind: "chapter", pr: offer.pr, chapter: offer.chapter } }
        : {
            label: offer.outline ? `Catch up · ${counted(offer.outline.steps.length, "step", "steps")}` : "Catch up",
            title: "One story of what changed here since you caught up. Reading it to the end takes the mist off.",
            note: offer.writing ? stageLabel(offer.stage)
                : offer.failed ? "The last write failed; press to try again"
                    : !offer.ready && !offer.older ? "the story starts in a few seconds" : null,
            disabled: false,
            open: { kind: "catch-up" },
        };
    return { main, second: "Mark as caught up" };
}
export function awaitedCatchUp(offer) {
    if (offer?.kind !== "catch-up")
        return "stop";
    if (offer.writing)
        return "wait";
    return offer.ready ? "open" : "stop";
}
export const changesLine = (n) => `${counted(n, "change", "changes")} since you caught up`;
export const unreadCommits = (state, part) => own(state.unread, part)?.commits ?? [];
export function olderLine(older, entries) {
    const names = older.fog.map((commit) => {
        const pr = entries.find((e) => e.commit === commit)?.pr;
        return pr == null ? commit.slice(0, 7) : `#${pr}`;
    });
    return `Covers ${older.fog.length} of ${counted(entries.length, "change", "changes")}: ${names.join(", ")}`;
}
export function stageLabel(stage) {
    if (stage?.kind === "checking")
        return "Checking claims…";
    if (stage?.kind === "fixing")
        return `Fixing ${stage.claims} ${stage.claims === 1 ? "problem" : "problems"}…`;
    return "Writing…";
}
export function catchUpIds() {
    const ids = new Map();
    return (project, part, fog) => {
        const key = `${project}|${part}|${fog.join(",")}`;
        const id = ids.get(key) ?? -(ids.size + 1);
        ids.set(key, id);
        return id;
    };
}
export function fogListLines(entries) {
    return entries.map((e) => (e.pr === null ? `${e.title} (${e.commit.slice(0, 7)}, no PR)` : `#${e.pr} ${e.title}`));
}
const CODE_PAGES = new Set(["What landed", "Where", "Also changed"]);
const addStep = (stream, step, state) => {
    stream.steps.push(step);
    if (!CODE_PAGES.has(step.k))
        stream.marks.set(step, { state, seen: false, news: false });
};
export function streamOf(draft) {
    const stream = { started: draft.started, steps: [], marks: new Map(), stage: draft.stage, state: "writing" };
    growStream(stream, draft);
    return stream;
}
export function growStream(stream, draft) {
    for (const step of (draft.catch_up.brief.chapters[0]?.steps ?? []).slice(stream.steps.length))
        addStep(stream, step, "checking");
    stream.stage = draft.stage;
    stream.state = "writing";
    if (draft.stage.kind !== "fixing")
        return;
    stream.steps.forEach((step, i) => {
        const mark = stream.marks.get(step);
        if (mark)
            mark.state = draft.fixing.includes(i) ? "fixing" : "checked";
    });
}
export function finishStream(stream, stored) {
    const said = (step) => JSON.stringify({ ...step, flags: [], cites: [] });
    (stored.brief.chapters[0]?.steps ?? []).forEach((step, i) => {
        const old = stream.steps[i];
        const state = step.flags.length ? "unconfirmed" : "checked";
        if (!old)
            return addStep(stream, step, state);
        const mark = stream.marks.get(old);
        if (!mark)
            return;
        if (said(old) === said(step)) {
            old.flags = step.flags;
            Object.assign(mark, { state, news: mark.seen && state === "unconfirmed" });
        }
        else if (mark.seen)
            Object.assign(mark, { state: "corrected", news: true, better: step });
        else
            replaceStep(stream, old, step);
    });
    stream.state = "complete";
}
function replaceStep(stream, old, step) {
    const seen = stream.marks.get(old)?.seen ?? false;
    stream.steps.splice(stream.steps.indexOf(old), 1, step);
    stream.marks.delete(old);
    stream.marks.set(step, { state: step.flags.length ? "unconfirmed" : "corrected", seen, news: false });
}
export function takeBetter(stream, step) {
    const better = stream.marks.get(step)?.better;
    if (better)
        replaceStep(stream, step, better);
}
export function sawStep(stream, step) {
    const mark = stream.marks.get(step);
    if (mark)
        Object.assign(mark, { seen: true, news: !!mark.better });
}
export const streamSettled = (stream) => stream.state === "complete" && ![...stream.marks.values()].some((mark) => mark.news);
export function markWords(mark) {
    if (mark.better)
        return "Corrected: show it";
    return { checking: "Checking…", checked: "Checked", fixing: "Correcting a claim…", corrected: "Corrected", unconfirmed: null }[mark.state];
}
export function streamLine(stream, at) {
    const go = stream.steps.findIndex((step, i) => i !== at && stream.marks.get(step)?.news);
    const step = stream.steps[go];
    if (step)
        return { words: `“${step.k}” ${stream.marks.get(step)?.better ? "was corrected" : "was not confirmed"}`, go };
    if (stream.state === "stopped")
        return { words: "The writing stopped" };
    if (stream.state === "complete")
        return { words: "" };
    if (stream.stage.kind === "checking")
        return { words: "Checking claims…" };
    if (stream.stage.kind === "fixing")
        return { words: "Correcting a claim…" };
    return { words: at === stream.steps.length - 1 ? "Writing the next step…" : "Writing the story…" };
}
export function endWords(stream, at) {
    const step = stream.steps[at];
    const mark = step && stream.marks.get(step);
    if (mark?.news)
        return mark.better ? "This step was corrected; the button by its title shows it" : "This step was not confirmed";
    const { words } = streamLine(stream, at);
    if (words)
        return words;
    return [...stream.marks.values()].some((each) => each.state === "unconfirmed") ? "The story is complete; a step was not confirmed" : "Every claim is checked";
}
