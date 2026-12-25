import { element, failure, invoke } from "./dom.js";
import { currentMap, currentScrub } from "./map.js";
import { scrubTo } from "./map-history.js";
import { watchSeen } from "./seen.js";
import { logStop } from "./stop-rules.js";
import { briefRatify, stillTrueRows } from "./ratify.js";
import { briefPlayer, chapterGate, playlist, prTarget, RATIFY_ALONE, storySteps } from "./map-brief-model.js";
import { catchUpIds, streamSettled } from "./map-catch-up.js";
export const player = briefPlayer({ scrubbed: () => currentScrub() !== null, backToNow: () => void scrubTo(null).catch(failure("map_at")) });
let playing = null;
let catchUp = null;
let ratifying = [];
let review = null;
let decidedHere = new Map();
export const playingBrief = () => playing;
export const playingCatchUp = () => catchUp;
export const ratifyRows = (pr) => ratifying && [...ratifying, ...stillTrueRows(review, pr, decidedHere)];
export function readingRatify(project, brief) {
    const now = player.current();
    if (brief?.landed && brief.landed === brief.brief.head && playing?.landed === brief.landed && playing.brief.written_at === brief.brief.written_at && now?.project === project && now.pr === brief.brief.pr)
        return ratifying;
    return undefined;
}
export const decidedStillTrue = (id, state) => void decidedHere.set(id, state);
export const mapReview = () => review;
export function setReview(got) {
    review = got;
}
export function setPlaying(brief, caught, rows) {
    playing = brief;
    catchUp = caught;
    ratifying = rows;
    decidedHere = new Map();
}
export function clearPlaying() {
    playing = null;
    catchUp = null;
    ratifying = [];
    review = null;
    decidedHere = new Map();
}
export const catchUpId = catchUpIds();
export const streams = new Map();
export const streamNow = () => streams.get(player.current()?.pr ?? 0);
export const nextToCome = () => {
    const stream = streamNow();
    return !!stream && stream.state !== "complete" && player.current()?.step === stream.steps.length - 1;
};
export const endCounts = () => {
    const stream = streamNow();
    return !stream || streamSettled(stream);
};
export const prOf = (pr) => (pr < 0 ? null : pr);
export const panel = () => element("map-brief");
export const briefOpen = () => player.current() !== null;
export const steps = () => {
    const now = player.current();
    if (!playing || !now)
        return [];
    const stored = playing.brief;
    const brief = stored.brief;
    const ratify = (list) => briefRatify(stored, ratifyRows(now.pr), review, [...new Set(list.flatMap((step) => step.on))], currentMap()?.state);
    if (now.chapter === RATIFY_ALONE) {
        const alone = ratify([...brief.overview, ...brief.chapters.flatMap((chapter) => chapter.steps)]);
        return alone ? [alone] : [];
    }
    const list = playlist(brief, now.chapter, now.overview);
    const end = now.chapter >= Math.max(0, brief.chapters.length - 1) ? ratify(list) : null;
    return end ? [...list, end] : list;
};
export const chapterParts = () => {
    const now = player.current();
    return playing && now ? (playing.brief.brief.chapters[now.chapter]?.parts ?? []) : [];
};
const gates = new Map();
const storyDone = new Map();
let watching = null;
export const stopWatching = () => {
    watching?.();
    watching = null;
};
export function gateOf() {
    const now = player.current();
    if (!now || !playing || now.chapter === RATIFY_ALONE)
        return null;
    const story = `${now.project}|${now.pr}|${playing.brief.head}|${now.story}|${now.version}`;
    const key = `${story}|${now.chapter}`;
    let gate = gates.get(key);
    if (!gate) {
        const { project, pr, chapter } = now;
        const { head, written_at: writtenAt } = playing.brief;
        const target = prTarget(project, pr, playing.landed);
        const caught = catchUp;
        const chapters = playing.since ? playing.brief.brief.chapters.length : 0;
        gate = chapterGate(storySteps(steps()), () => {
            if (chapters) {
                const done = storyDone.get(story) ?? new Set();
                storyDone.set(story, done.add(chapter));
                if (done.size < chapters)
                    return;
                logStop("chapter-done", project, pr);
                void invoke("brief_since_done", { project, number: pr, head }).catch(failure("brief_since_done"));
                return;
            }
            if (caught) {
                logStop("catch-up-done", project);
                void invoke("part_catch_up_done", { project, part: caught.part, fog: caught.fog }).catch(failure("part_catch_up_done"));
                return;
            }
            logStop("chapter-done", project, pr);
            void invoke("brief_chapter_done", { ...target, chapter, head, writtenAt }).catch(failure("brief_chapter_done"));
        });
        gates.set(key, gate);
    }
    return gate;
}
export function watchLast(node, index) {
    stopWatching();
    if (!endCounts())
        return;
    const gate = gateOf();
    if (!gate || gate.done() || index !== storySteps(steps()).length - 1)
        return;
    watching = watchSeen(node, { active: () => player.current()?.step === index && panel().classList.contains("open"), onSeen: () => gate.sawLast() });
}
