import { alsoRows, commitOnlyLine, RATIFY_ALONE } from "./map-brief-model.js";
import { counted } from "./map-model.js";
import { briefRatify, statusWords, stillTrueRows } from "./ratify.js";
const sends = (what) => `Sends Claude Code ${what}, up to 64 KB of its diff, and your map. They go to the provider your Claude Code uses, normally Anthropic.`;
const SENDS_PR = sends("the PR's description, linked issue and check results");
const SENDS_COMMIT = sends("the commit's message");
const WHY = {
    "no-claude": "Stories need Claude Code",
    "no-part": "None of its files belong to a part on today's map",
    untracked: "It changed nothing you track",
    "map-only": "Only the map changed, see Map changes",
    moved: "Most files have moved since this PR",
};
const GH_NOTE = { missing: "From the commit and diff only: gh isn't installed", installed: "From the commit and diff only: gh isn't signed in" };
function storyOf(panel, brief, asking, gh) {
    const past = panel.past;
    if (!panel.merged || !past)
        return null;
    if (past.state === "writing")
        return { kind: "writing", line: past.stage.kind === "checking" ? "Checking claims…" : past.stage.kind === "fixing" ? `Fixing ${past.stage.claims} ${past.stage.claims === 1 ? "problem" : "problems"}…` : "Writing the story…" };
    if (asking)
        return { kind: "writing", line: "Writing the story…" };
    const why = past.reason && WHY[past.reason];
    const price = why ? { cost: null, sent: null } : { cost: { figure: past.estimate, ms: past.median_ms }, sent: gh === "missing" || gh === "installed" ? SENDS_COMMIT : SENDS_PR };
    if (past.state === "failed")
        return { kind: "failed", line: "The story could not be written.", why, ...price };
    if (past.state === "stored")
        return past.rewrite_with_gh && gh === "account" ? { kind: "button", label: "Write it again with the PR's description", why, note: null, again: true, ...price } : null;
    if (brief && !brief.brief.short)
        return null;
    return { kind: "button", label: "Write this PR's story", why, note: why || !gh || gh === "account" || gh === "failed" ? null : GH_NOTE[gh], again: false, ...price };
}
const short = (commit) => commit.slice(0, 7);
const linesOf = (added, removed) => (added === null || removed === null ? "binary" : `+${added} −${removed}`);
export function briefInfoOf(ready, number) {
    const pr = ready.find((each) => each.number === number);
    return pr ? (pr.brief ?? { stale: false, writing: false, chapters: [], quiet: false }) : null;
}
export const standsIn = (brief, briefs) => briefs && !!brief?.brief.short && !!brief.brief.loosenings?.length;
const untold = (info, briefs, brief) => briefs && !!info && !info.quiet && ((info.chapters.length === 0 && !brief) || info.stale || !!info.failed || standsIn(brief, briefs));
export const writesOnOpen = (info, briefs, consent, brief) => consent === "on" && untold(info, briefs, brief) && !info?.writing;
export const saysWriting = (info, consent) => !!info?.writing && (consent === "on" || !!info.asked);
const isWriting = ({ info, briefs, consent, asking }) => briefs && (asking || saysWriting(info, consent));
function askOf(input) {
    const { panel, brief, info, briefs, consent } = input;
    if (isWriting(input) || !untold(info, briefs, brief))
        return null;
    const stale = !!brief && !!info?.stale;
    const failed = !!info?.failed;
    const lead = failed ? (stale ? "The brief could not be written for the newest push; the one below is of an older push." : "The brief could not be written.") : stale ? "This brief is of an older push." : null;
    const cost = panel.usage ? { figure: panel.usage.estimate, ms: panel.usage.median_ms } : null;
    return { question: consent === "ask", lead, failed, label: failed ? "Try again" : stale ? "Explain it again" : "Explain this PR", cost, sent: SENDS_PR };
}
function waitOf(input) {
    const { info, briefs, brief } = input;
    const stale = !!brief && !!info?.stale;
    if (isWriting(input))
        return { kind: "writing", line: stale ? "Writing the brief again for the newest push…" : "Writing the brief…" };
    if (untold(info, briefs, brief))
        return null;
    if (stale && info?.quiet)
        return { kind: "none", line: "Nothing you track changed in this PR as of the newest push. The brief below is of an older push." };
    if (stale)
        return { kind: "behind", line: "This brief is of an older push; PR briefs need Claude to write it again." };
    if (brief)
        return null;
    if (info?.quiet)
        return { kind: "none", line: "Nothing you track changed in this PR, so it has no brief." };
    if (info && !briefs)
        return { kind: "needs-claude", line: "PR briefs need Claude: they are written by `claude`, which was not found." };
    return { kind: "none", line: "No brief is stored for this PR" };
}
export function prPanelView(input) {
    const { panel, brief, rows, review, playing, nameOf, asking, gh = null, map } = input;
    const commitOnly = brief?.brief.partial_facts?.commit_only;
    const story = storyOf(panel, brief, asking, gh);
    const header = { number: panel.number, title: panel.title, line: panel.merged ? `merged · ${short(panel.head)}` : `${panel.branch ?? ""} · head ${short(panel.head)}`, merged: panel.merged, note: commitOnly ? commitOnlyLine(commitOnly, panel.number) : null };
    const whatsNew = panel.since_chapters.map((title, index) => ({ index, title, playing: !!playing?.since && playing.chapter === index }));
    const read = new Set(brief && panel.brief_head === brief.brief.head ? panel.chapters_read : []);
    const chapters = (brief?.brief.brief.chapters ?? []).map((chapter, index) => ({
        index,
        title: chapter.title,
        steps: counted(chapter.steps.length, "step", "steps"),
        lights: [...new Set(chapter.steps.flatMap((step) => step.on))].map(nameOf).join(", "),
        read: read.has(index),
        playing: !!playing && !playing.since && playing.chapter === index,
    }));
    const unread = chapters.find((chapter) => !chapter.read);
    const next = !chapters.length ? null : unread ? { chapter: unread.index, label: "Continue reading" } : { chapter: 0, label: "Read again" };
    const offered = !!brief && briefRatify(brief.brief, rows && [...rows, ...stillTrueRows(review, panel.number)], review, [], map) !== null;
    const ratify = { offered, playing: playing?.chapter === RATIFY_ALONE };
    const decisions = (brief?.brief.brief.decisions ?? []).map((decision) => {
        const row = decision.id === null ? undefined : rows?.find((each) => each.kind === "decision" && each.id === decision.id);
        return { text: decision.text, status: row ? statusWords[row.status] : null, flags: decision.flags, ratify: offered && !!row && row.status !== "ratified" };
    });
    const also = { groups: alsoRows(brief?.brief.brief.also_groups ?? []), lines: (brief?.brief.brief.also ?? []).map((line) => line.line) };
    const sum = (pick) => panel.files.reduce((total, file) => total + (pick(file) ?? 0), 0);
    const files = {
        total: `${counted(panel.files.length, "file", "files")} · +${sum((file) => file.added)} −${sum((file) => file.removed)}`,
        rows: panel.files.map((file) => ({ path: file.path, lines: linesOf(file.added, file.removed) })),
    };
    return {
        header,
        story,
        whatsNew,
        chapters,
        read: brief ? `${chapters.filter((chapter) => chapter.read).length} of ${chapters.length} read` : null,
        next,
        map: panel.map_changes ?? "The map did not change.",
        ratify,
        decisions,
        also,
        files,
        wait: panel.merged && panel.past ? null : waitOf(input),
        ask: panel.merged ? null : askOf(input),
    };
}
