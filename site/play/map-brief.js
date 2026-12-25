import { failure, hint, invoke, keyed, listen, messageOf, pressable, sayAction, svg, text, watchConnection } from "./dom.js";
import { currentMap, nameIn, onDraw, registerLayer, setBrief } from "./map.js";
import { saysWriting } from "./pr-panel-model.js";
import { closeDrawer, openDrawer } from "./map-drawer.js";
import { holdsFocus, overlayFocus } from "./overlay-focus.js";
import { paint as paintAgents } from "./map-agents.js";
import { pathLink } from "./editor-link.js";
import { watchSeen } from "./seen.js";
import { logStop, markMap } from "./stop-rules.js";
import { expectedLine } from "./map-pre-flight.js";
import { exploreRow } from "./micro-world.js";
import { guardRow } from "./patch-review.js";
import { branchOf, lightsMark, looseningMark, mapCheckNode, mapReviewNode, overturnNote, ratifyActions, ratifyDetail, ratifyEvidence, ratifyHead, unlightMarks } from "./map-ratify.js";
import { reviewFlags, reviewLine, shownGuard, statusWords, stillTrueFlags } from "./ratify.js";
import { copyButton } from "./copy-button.js";
import { explainsBack, storyBar } from "./story-bar.js";
import { agentPrompt, alsoAt, diffArgs, awaitedWrite, citeDrawer, figureMax, figureShapes, figureSize, latestReplies, latestRequest, partialFactsLines, prTarget, RATIFY_ALONE, riskLine, storySteps, stepCode, unconfirmed, unconfirmedReasons } from "./map-brief-model.js";
import { awaitedCatchUp, endWords, finishStream, fogListLines, growStream, markWords, sawStep, stageLabel, streamLine, streamOf, takeBetter } from "./map-catch-up.js";
import { effectiveTier, commitDrawer, own } from "./map-model.js";
import { BRIEF, explained, explainLine, explanationsOn, explainToggle, onExplanations, pressToggle, RATIFY, stepLine } from "./explanations.js";
import { briefOpen, catchUpId, clearPlaying, decidedStillTrue, endCounts, mapReview, nextToCome, panel, player, playingBrief, playingCatchUp, prOf, ratifyRows, readingRatify, setPlaying, setReview, steps, stopWatching, streamNow, streams, watchLast } from "./map-brief-player.js";
import { aim, light, reduced, stopLight, unlight } from "./map-brief-light.js";
import { checkNode, checkWaits, grade, paintOrder, runOf, syncNext, wireTaps } from "./map-brief-check.js";
const problems = new Map();
export function briefProblem(pr) {
    if (pr.brief?.writing || awaitedWrite(pr) === "open")
        problems.delete(pr.number);
    return problems.get(pr.number) ?? null;
}
export function setRowNote(row, number, words) {
    const [title, note] = [row.querySelector(".tray-title"), row.querySelector(".tray-note")];
    if (note)
        note.textContent = words;
    hint(row, `Open #${number}: ${title?.textContent ?? ""}\n${words}`);
}
const trayRow = (number) => document.querySelector(`#map-tray .tray-row[data-pr="${number}"]`);
const bars = new Map();
let marks = [];
const stopMarks = () => {
    for (const stop of marks)
        stop();
    marks = [];
};
let why = null;
let whyOf = null;
const popoverOpen = () => !!why?.isConnected && why.matches(":popover-open");
const markOf = (key) => panel().querySelector(`.brief-why-mark[data-why="${CSS.escape(key)}"]`);
function closePopover() {
    if (popoverOpen())
        why?.hidePopover();
    if (whyOf)
        markOf(whyOf)?.setAttribute("aria-expanded", "false");
    whyOf = null;
}
function openPopover(mark, reasons, copy) {
    if (!why) {
        why = text("div", "", "brief-why");
        why.id = "brief-why";
        why.setAttribute("popover", "manual");
    }
    if (why.parentElement !== panel())
        panel().append(why);
    const list = reasons.length ? text("ul", "", "brief-why-list") : text("p", "The checks gave no reason.", "brief-why-none");
    list.append(...reasons.map((reason) => text("li", reason)));
    why.replaceChildren(text("p", "Why it is not confirmed", "brief-why-title"), list);
    if (copy) {
        const row = text("div", "", "brief-why-copy");
        row.append(copyButton("Copy for your agent: why it is not confirmed", "Copy a prompt for your agent: the item and why it is not confirmed", copy));
        why.append(row);
    }
    if (popoverOpen())
        why.hidePopover();
    why.showPopover({ source: mark });
    whyOf = mark.dataset.why ?? null;
    mark.setAttribute("aria-expanded", "true");
}
function reanchorPopover() {
    if (!whyOf || !popoverOpen())
        return;
    const mark = markOf(whyOf);
    if (!mark)
        return closePopover();
    why?.hidePopover();
    why?.showPopover({ source: mark });
    mark.setAttribute("aria-expanded", "true");
}
function unconfirmedMark(view, pr, flags, key, copy) {
    const wrap = text("p", "", "brief-quiet brief-unconfirmed");
    const mark = pressable(text("button", "not confirmed from the facts", "btn quiet brief-why-mark"), null);
    hint(mark, "Show why the checks could not confirm this");
    mark.dataset.why = key;
    mark.setAttribute("aria-controls", "brief-why");
    mark.setAttribute("aria-expanded", String(whyOf === key && popoverOpen()));
    mark.addEventListener("click", () => (whyOf === key && popoverOpen() ? closePopover() : openPopover(mark, unconfirmedReasons(flags), copy)));
    marks.push(watchSeen(mark, { active: () => mark.isConnected && panel().classList.contains("open"), onSeen: () => logStop("unconfirmed-seen", view.project, prOf(pr)) }));
    wrap.append(mark);
    return wrap;
}
const litFiles = new Map();
function filesOf(view, step) {
    const playing = playingBrief();
    const parts = step.on.filter((id) => view.doc.parts.some((part) => part.id === id));
    if (!playing || !parts.length)
        return { done: [], wait: Promise.resolve([]) };
    const { pr, head } = playing.brief;
    const key = `${view.project}|${pr}|${playing.since ?? ""}|${playing.landed ?? head}|${parts.join(",")}`;
    let found = litFiles.get(key);
    if (!found) {
        const files = { done: null, wait: invoke("pr_diff", { ...diffArgs(view.project, playing), parts }).then((got) => got.files.map((file) => file.path), () => []) };
        void files.wait.then((paths) => (files.done = paths));
        found = files;
        litFiles.set(key, found);
    }
    return found;
}
function stepPrompt(view, step, pr) {
    const files = filesOf(view, step);
    const make = (paths) => agentPrompt(pr, branchOf(pr), { of: "step", step, files: paths });
    return () => (files.done ? make(files.done) : files.wait.then(make));
}
const latest = latestRequest();
let awaiting = null;
let awaitingCatchUp = null;
async function ask(request, slowly, failed) {
    awaiting = null;
    awaitingCatchUp = null;
    const wanted = latest.begin();
    const slow = window.setTimeout(() => wanted() && slowly(), WRITING_AFTER_MS);
    let got;
    try {
        got = await request();
    }
    catch (e) {
        if (wanted())
            failed(e);
        got = null;
    }
    clearTimeout(slow);
    return wanted() ? { got, wanted } : null;
}
function play(view, story, opened, at, diff = null, review = null) {
    if (briefOpen())
        closeBrief();
    markMap("interact", view.project);
    setPlaying(...story);
    setReview(review);
    hearReviews();
    opened();
    if (!resizing) {
        resizing = true;
        addEventListener("resize", onResize);
    }
    closeDrawer();
    player.open(at.project, at.pr, at.chapter, at.since, at.version);
    setBrief(diff, { ...litBy(steps()), marks: (story[2] ?? []).flatMap((row) => (row.mark ? [row.mark] : [])) });
    show(currentMap() ?? view, false);
}
const litBy = (list) => ({ parts: list.flatMap((each) => each.on), links: list.flatMap((each) => each.hops.map(([link]) => link)) });
export async function openBriefOf(project, number, chapter, full = false) {
    problems.delete(number);
    const asked = await ask(() => {
        panel().dataset.waiting = String(number);
        return invoke("pr_brief", { project, number, full });
    }, () => {
        const state = currentMap()?.state;
        if (state && (state.pr_consent === "on" || (state.ready ?? []).some((pr) => pr.number === number && saysWriting(pr.brief, state.pr_consent))))
            showWriting(number);
    }, (e) => problems.set(number, messageOf(e)));
    if (!asked)
        return;
    const { got, wanted } = asked;
    delete panel().dataset.waiting;
    if (got && "writing" in got) {
        awaiting = { project, number, chapter, full, wanted };
        showWriting(number);
        return;
    }
    if (!briefOpen())
        hideWriting();
    const view = currentMap();
    if (!got || !view || view.project !== project) {
        if (!got && !problems.has(number))
            problems.set(number, "the brief is not written yet");
        const row = trayRow(number);
        const problem = problems.get(number);
        if (row && problem)
            setRowNote(row, number, problem);
        return;
    }
    await playBrief(view, project, number, chapter, got, wanted);
}
export async function playStoredBrief(project, number, chapter, got) {
    awaiting = null;
    awaitingCatchUp = null;
    const wanted = latest.begin();
    const view = currentMap();
    if (!view || view.project !== project)
        return;
    await playBrief(view, project, number, chapter, got, wanted);
}
async function playBrief(view, project, number, chapter, got, wanted) {
    const target = prTarget(project, number, got.landed);
    const held = readingRatify(project, got);
    const [rows, diff, review] = await Promise.all([
        held !== undefined ? held : invoke("pr_ratify", target).catch((e) => {
            failure("pr_ratify")(e);
            return got.landed === got.brief.head ? null : [];
        }),
        invoke("pr_map_diff", target).catch((e) => {
            failure("pr_map_diff")(e);
            return null;
        }),
        got.landed ? null : readReview(project, number),
    ]);
    if (!wanted())
        return;
    if (chapter === RATIFY_ALONE && rows === null)
        return;
    play(view, [got, null, rows], () => logStop("brief-opened", project, number), { project, pr: number, chapter, since: got.since ?? "", version: `${got.landed ?? ""}@${got.brief.written_at}` }, diff, review);
}
export async function openCatchUpOf(project, part, older = false) {
    const writing = () => stageOf(own(currentMap()?.state.catch_ups, part));
    hearDrafts();
    const asked = await ask(() => invoke("part_catch_up", older ? { project, part, older } : { project, part }), () => showWriting(null, writing(), CATCH_UP_WAIT), failure("part_catch_up"));
    if (!asked)
        return;
    const { got, wanted } = asked;
    if (got && "writing" in got) {
        if (got.draft)
            return openDraft(project, got.draft);
        awaitingCatchUp = { project, part, fog: got.fog, wanted };
        showWriting(null, writing(), CATCH_UP_WAIT);
        return;
    }
    if (!briefOpen())
        hideWriting();
    if (!got)
        return;
    const id = catchUpId(project, part, got.fog);
    const stream = streams.get(id);
    if (stream?.state === "writing")
        finishStream(stream, got);
    else if (stream?.state === "stopped")
        forgetStream(project, id);
    playCatchUp(project, got);
}
function playCatchUp(project, got) {
    const { part } = got;
    const view = currentMap();
    if (!view || view.project !== project)
        return;
    const id = catchUpId(project, part, got.fog);
    const stream = streams.get(id);
    if (stream)
        got = { ...got, brief: withSteps(got.brief, stream) };
    const brief = { brief: { version: got.version, pr: id, head: got.fog.join(","), written_at: got.written_at, stale: false, model: got.model, brief: got.brief }, partial: got.partial };
    const opened = () => {
        logStop("catch-up-opened", project);
        if (own(view.state.stale, part))
            logStop("stale-entered", project);
    };
    play(view, [brief, { part, fog: got.fog, summary: got.summary }, []], opened, { project, pr: id, chapter: 0 });
}
const withSteps = (brief, stream) => ({ ...brief, chapters: brief.chapters.map((chapter) => ({ ...chapter, steps: stream.steps })) });
const forgetStream = (project, id) => {
    if (player.current()?.pr === id)
        closeBrief();
    streams.delete(id);
    player.forget(project, id);
};
function openDraft(project, draft) {
    const { part, fog } = draft.catch_up;
    const id = catchUpId(project, part, fog);
    const kept = streams.get(id);
    if (kept?.started !== draft.started) {
        forgetStream(project, id);
        streams.set(id, streamOf(draft));
    }
    else if (kept.state !== "complete")
        growStream(kept, draft);
    if (!briefOpen())
        hideWriting();
    playCatchUp(project, draft.catch_up);
    const end = ends.get(id);
    if (end)
        endStream(end);
}
let hearingDrafts = false;
function hearDrafts() {
    if (hearingDrafts)
        return;
    hearingDrafts = true;
    listen("catch-up-draft", ({ project, draft }) => {
        const { part, fog } = draft.catch_up;
        const id = catchUpId(project, part, fog);
        const stream = streams.get(id);
        if (stream?.started === draft.started) {
            const waited = nextToCome();
            growStream(stream, draft);
            if (player.current()?.pr === id)
                streamTick(waited && !nextToCome() ? "The next step is ready" : "");
            return;
        }
        if (stream?.state === "writing")
            stopStream(stream);
        if (awaitingCatchUp?.project === project && awaitingCatchUp.part === part && awaitingCatchUp.fog.join() === fog.join() && awaitingCatchUp.wanted()) {
            awaitingCatchUp = null;
            openDraft(project, draft);
        }
    });
    listen("catch-up-ended", (end) => {
        ends.set(catchUpId(end.project, end.part, end.fog), end);
        endStream(end);
    });
    watchConnection((state) => {
        if (state !== "reopened")
            return;
        for (const stream of streams.values())
            if (stream.state === "writing")
                stopStream(stream);
    });
}
const ends = new Map();
function endStream({ project, part, fog, started, stored }) {
    const id = catchUpId(project, part, fog);
    const stream = streams.get(id);
    if (stream?.started !== started || stream.state === "complete")
        return;
    if (!stored)
        return stopStream(stream);
    finishStream(stream, stored);
    const [now, view, playing] = [player.current(), currentMap(), playingBrief()];
    if (now?.pr !== id || !view || !playing)
        return;
    const said = endWords(stream, now.step);
    playing.brief.brief = withSteps(stored.brief, stream);
    show(view, true);
    streamTick(said);
}
function stopStream(stream) {
    stream.state = "stopped";
    if (streamNow() === stream)
        streamTick("The writing stopped");
}
onDraw((view) => {
    if (!awaitingCatchUp || view.scrub)
        return;
    if (!awaitingCatchUp.wanted() || view.project !== awaitingCatchUp.project) {
        awaitingCatchUp = null;
        if (!briefOpen())
            hideWriting();
        return;
    }
    const { project, part } = awaitingCatchUp;
    const next = awaitedCatchUp(own(view.state.catch_ups, part));
    if (next === "wait")
        return showWriting(null, stageOf(own(view.state.catch_ups, part)), CATCH_UP_WAIT);
    awaitingCatchUp = null;
    if (next === "open")
        void openCatchUpOf(project, part);
    else if (!briefOpen())
        hideWriting();
});
const WRITING_AFTER_MS = 300;
const CATCH_UP_WAIT = "Writing the part catch-up";
const stageOf = (offer) => stageLabel(offer?.kind === "catch-up" ? offer.stage : undefined);
export function waitingCard(host, words = "Writing the brief…", name = "Writing the brief") {
    const stage = host.querySelector(".brief-writing-stage");
    if (!stage || host.querySelector("progress")?.getAttribute("aria-label") !== name) {
        const wait = document.createElement("div");
        wait.className = "brief-writing";
        wait.setAttribute("role", "status");
        wait.setAttribute("aria-live", "polite");
        const bar = document.createElement("progress");
        bar.className = "brief-wait";
        bar.setAttribute("aria-label", name);
        wait.append(bar, text("p", words, "brief-writing-stage"));
        host.replaceChildren(wait);
    }
    else if (stage.textContent !== words)
        stage.textContent = words;
}
function showWriting(number, words = "Writing the brief…", name = "Writing the brief") {
    if (briefOpen())
        return;
    const box = panel();
    waitingCard(box, words, name);
    box.classList.add("open");
    box.hidden = false;
    const row = number === null ? null : trayRow(number);
    if (row && number !== null)
        setRowNote(row, number, `#${number} · writing the brief…`);
}
function hideWriting() {
    const box = panel();
    if (box.querySelector(".brief-writing")) {
        box.replaceChildren();
        box.classList.remove("open");
        box.hidden = true;
    }
}
onDraw((view) => {
    if (!awaiting || view.scrub)
        return;
    if (!awaiting.wanted() || view.project !== awaiting.project) {
        awaiting = null;
        if (!briefOpen())
            hideWriting();
        return;
    }
    const { project, number, chapter, full } = awaiting;
    const next = awaitedWrite((view.state.ready ?? []).find((pr) => pr.number === number), full, view.state.pr_consent);
    if (next === "wait")
        return;
    awaiting = null;
    if (next === "open")
        void openBriefOf(project, number, chapter, full);
    else if (!briefOpen())
        hideWriting();
});
function closeBrief() {
    latest.cancel();
    delete panel().dataset.waiting;
    hideWriting();
    stopWatching();
    stopMarks();
    closePopover();
    unlightMarks();
    litFiles.clear();
    player.close();
    clearPlaying();
    bars.clear();
    stopLight();
    setBrief(null, null);
    const view = currentMap();
    panel().hidden = true;
    panel().classList.remove("open");
    document.body.classList.remove("brief-open");
    if (view)
        unlight(view);
    closeDrawer();
    overlayFocus("brief", panel(), null);
    paintAgents();
}
function figureLabel(fig) {
    const labels = (items) => items.map((item) => item.label);
    if (fig.kind === "states")
        return `States${fig.frame ? ` of ${fig.frame}` : ""}: ${labels(fig.items.slice(0, figureMax.states)).join(", ")}`;
    if (fig.kind === "sequence")
        return `Sequence: ${labels(fig.items.slice(0, figureMax.sequence)).join(", then ")}`;
    return `Before: ${fig.before.slice(0, figureMax.compare).join(", ")}. After: ${fig.after.slice(0, figureMax.compare).join(", ")}`;
}
function figureNode(shapes, fig) {
    const box = svg("svg", { viewBox: `0 0 ${figureSize.w} ${figureSize.h}`, class: "brief-fig", role: "img", "aria-label": figureLabel(fig) });
    for (const s of shapes) {
        if (s.kind === "frame") {
            box.append(svg("rect", { class: "fig-frame", x: String(s.x), y: String(s.y), width: String(s.w), height: String(s.h), rx: "12" }));
            if (s.text)
                box.append(Object.assign(svg("text", { class: "fig-title", x: String(s.x + 12), y: String(s.y + 20) }), { textContent: s.text }));
        }
        else if (s.kind === "chip") {
            box.append(svg("rect", { class: `fig-chip ${s.tone}`, x: String(s.x), y: String(s.y), width: String(s.w), height: String(s.h), rx: String(s.h / 2) }));
            box.append(Object.assign(svg("text", { class: `fig-text ${s.tone}`, x: String(s.x + s.w / 2), y: String(s.y + s.h / 2 + 4), "text-anchor": "middle" }), { textContent: s.text }));
        }
        else if (s.kind === "arrow") {
            box.append(svg("line", { class: "fig-arrow", x1: String(s.x), y1: String(s.y), x2: String(s.x + s.w), y2: String(s.y + s.h) }));
        }
        else {
            box.append(Object.assign(svg("text", { class: "fig-title", x: String(s.x), y: String(s.y + 14) }), { textContent: s.text }));
        }
    }
    return box;
}
const lawTag = (view, step) => {
    const law = step.law ? view.doc.laws.find((l) => l.id === step.law) : undefined;
    return law ? text("span", law.backing === "check" ? "law · backed by a check" : "law · on trust", "tag") : null;
};
function bodyNode(body) {
    const node = text("p", "", "brief-body");
    const runs = body.split(/(<\/?b>)/);
    for (let i = 0; i < runs.length; i++) {
        const run = runs[i];
        if (run === "<b>" && runs[i + 2] === "</b>") {
            node.append(text("b", runs[i + 1] ?? ""));
            i += 2;
        }
        else if (run)
            node.append(run);
    }
    return node;
}
export function stepNode(view, step, pr, also = []) {
    const playing = playingBrief();
    stopMarks();
    const part = (id) => nameIn(view, id);
    const words = text("div", "", "brief-txt");
    const kick = text("div", "", "brief-kick");
    kick.append(text("span", pr < 0 ? "Part catch-up" : `#${pr}`), text("span", step.k));
    const tag = lawTag(view, step);
    if (tag)
        kick.append(tag);
    const mark = streamMark(step);
    if (mark)
        kick.append(mark);
    const line = explanationsOn() ? stepLine(step) : undefined;
    words.append(kick, ...explained(text("h3", step.h, "brief-title"), line ?? "", line !== undefined), bodyNode(step.b));
    if (step.list.length)
        words.append(listNode(step.list));
    if (step.risks.length)
        words.append(listNode(step.risks.map((r) => riskLine(r, part(r.part)))));
    if (step.covered_by)
        words.append(text("p", `Covered by the test ${step.covered_by}.`, "brief-quiet"));
    if (step.check)
        words.append(checkNode(view, step, step.check));
    if (step.k === "Ratify") {
        const review = pr > 0 && !view.scrub ? mapReviewNode(mapReview(), () => startReview(view.project, pr)) : null;
        const check = playing && pr > 0 ? mapCheckNode(`${view.project}|${pr}|${playing.brief.head}`, playing.brief.map_problems ?? []) : null;
        const head = ratifyHead([review, check].filter((line) => line !== null), playing?.brief.loosenings);
        if (head)
            words.append(head);
        words.append(ratifyNode(view, ratifyRows(pr) ?? []));
        const guard = playing && shownGuard(playing.brief, view.state);
        if (guard && pr > 0 && !view.scrub)
            words.append(guardRow(view, pr, guard, () => {
                const now = currentMap();
                if (now)
                    show(now, true);
            }, playing.landed));
    }
    if (unconfirmed(step))
        words.append(unconfirmedMark(view, pr, step.flags, "step", pr > 0 ? stepPrompt(view, step, pr) : null));
    if (also.length) {
        const lines = text("div", "", "brief-also");
        lines.append(text("p", "Also touched", "brief-quiet"));
        for (const item of also)
            lines.append(text("p", `${nameIn(view, item.part)}: ${item.line}${item.flags.length ? " (not confirmed from the facts)" : ""}`, "brief-quiet brief-also-line"));
        words.append(lines);
    }
    if (step.cites.length) {
        const cites = text("details", "", "brief-cites");
        const summary = text("summary", `What this rests on (${step.cites.length})`);
        hint(summary, "Show what the writer quoted for this step");
        cites.append(summary);
        for (const cite of step.cites)
            cites.append(text("p", `${cite.from}: “${cite.quote}”`, "brief-cite"));
        words.append(cites);
    }
    const cols = text("div", "", "brief-step");
    cols.append(words);
    const shapes = step.fig ? figureShapes(step.fig) : [];
    if (step.fig && shapes.length) {
        const figure = text("div", "", "brief-figure");
        figure.append(figureNode(shapes, step.fig));
        cols.append(figure);
    }
    return cols;
}
function figureExplore(view, node, step, pr, chapter) {
    const playing = playingBrief();
    const figure = node.querySelector(".brief-figure");
    const at = playing?.brief.brief.chapters[chapter]?.steps.indexOf(step) ?? -1;
    if (!figure || pr <= 0 || at < 0 || view.scrub)
        return;
    const name = step.on.map((id) => nameIn(view, id)).join(", ") || `#${pr}`;
    figure.append(exploreRow(view.project, view.state.micro_worlds, `figure:${pr}:${chapter}:${at}`, name, { kind: "figure", pr, chapter, step: at }));
}
function streamMark(step) {
    const stream = streamNow();
    const mark = stream?.marks.get(step);
    const words = mark && markWords(mark);
    if (!stream || !words)
        return null;
    if (!mark.better)
        return text("span", words, "stream-mark");
    const button = keyed(pressable(text("button", words, "btn quiet brief-why-mark stream-mark"), null), "stream-mark");
    hint(button, "A check found a claim the facts do not support; the step was rewritten");
    button.addEventListener("click", () => {
        takeBetter(stream, step);
        const view = currentMap();
        if (view)
            show(view, false);
        document.getElementById("brief-next")?.focus();
    });
    return button;
}
function streamFoot() {
    const said = panel().querySelector(".stream-said");
    const [now, stream] = [player.current(), streamNow()];
    const step = steps()[now?.step ?? 0];
    if (stream && step)
        sawStep(stream, step);
    if (!said || !now || !stream)
        return;
    panel().querySelector(".stream-bar")?.classList.toggle("still", stream.state !== "writing");
    const { words, go } = streamLine(stream, now.step);
    if (said.dataset.words === words)
        return;
    said.dataset.words = words;
    said.replaceChildren(words);
    const act = (label, why, click) => {
        const button = keyed(pressable(text("button", label, "btn quiet brief-why-mark"), null, click), "stream-act");
        hint(button, why);
        said.append(" · ", button);
    };
    if (go !== undefined)
        act("Read it", "Go to that step", () => move(go - (player.current()?.step ?? 0)));
    else if (stream.state === "stopped")
        act("Try again", "Write this catch-up again, from its first page", () => {
            const caught = playingCatchUp();
            forgetStream(now.project, now.pr);
            if (caught)
                void openCatchUpOf(now.project, caught.part);
        });
}
const syncFoot = (step) => {
    syncNext(step);
    streamFoot();
};
function streamTick(said = "") {
    const now = player.current();
    const step = steps()[now?.step ?? 0];
    if (!now || !step)
        return;
    markDots(panel(), now.step, steps().length);
    const kick = panel().querySelector(".brief-kick");
    const [old, mark] = [kick?.querySelector(".stream-mark"), streamMark(step)];
    if (mark?.textContent !== old?.textContent) {
        old?.remove();
        if (mark)
            kick?.append(mark);
    }
    syncFoot(step);
    if (said)
        sayAction(said);
}
function codeInto(view, node, list, index) {
    const playing = playingBrief();
    const catchUp = playingCatchUp();
    const step = list[index];
    const words = node.querySelector(".brief-txt");
    if (!playing || catchUp || !step || !words)
        return;
    const want = stepCode(list, index, new Set(view.doc.parts.map((part) => part.id)));
    const ask = diffArgs(view.project, playing);
    const diff = (parts) => invoke("pr_diff", parts ? { ...ask, parts } : ask);
    const unlit = (found) => {
        const drawer = commitDrawer(found);
        return { ...drawer, note: `This step lights no changed files · ${drawer.note}` };
    };
    const button = pressable(text("button", "See the code", "btn quiet brief-code"), null);
    hint(button, want === "all" ? "Open every file the PR changed, above the brief" : "Open the changed files of the parts this step lights, above the brief");
    button.addEventListener("click", () => {
        const drawer = want === "all" ? diff().then(commitDrawer) : want === "none" ? diff().then(unlit) : diff(want).then((found) => (found.files.length ? commitDrawer(found) : diff().then(unlit)));
        drawer.then(openDrawer).catch((e) => {
            failure("pr_diff")(e);
            openDrawer(citeDrawer(step));
        });
    });
    const row = text("div", "", "brief-step-code");
    row.append(button);
    if (step.k === "Could break")
        row.append(copyButton("Copy for your agent: this risk", "Copy a prompt for your agent: this step, its risks and its parts' changed files", stepPrompt(view, step, playing.brief.pr)));
    words.append(row);
}
function alsoInto(view, node, groups) {
    const playing = playingBrief();
    const catchUp = playingCatchUp();
    const words = node.querySelector(".brief-txt");
    if (!playing || catchUp || !groups.length || !words)
        return;
    const ask = diffArgs(view.project, playing);
    const box = text("section", "", "brief-also");
    box.setAttribute("aria-label", "Also touched");
    box.append(...explained(text("h4", "Also touched", "brief-quiet brief-also-title"), BRIEF.also, explanationsOn()));
    const copy = text("p", "", "brief-quiet brief-also-copy");
    const at = { branch: branchOf(playing.brief.pr) ?? "", commit: playing.brief.head };
    const said = (line) => (copy.textContent = line ?? "");
    for (const group of groups) {
        const row = text("div", "", "brief-also-group");
        const head = text("div", "", "brief-also-head");
        head.append(text("h5", group.name, "brief-also-name"), text("span", group.counts, "brief-quiet brief-also-counts"));
        const button = pressable(text("button", "See the code", "btn quiet brief-code"), null);
        hint(button, `Open the ${group.name} files, above the brief`);
        button.setAttribute("aria-label", `See the code: ${group.name}`);
        button.addEventListener("click", () => {
            invoke("pr_diff", { ...ask, paths: group.paths }).then((found) => openDrawer(commitDrawer(found))).catch(failure("pr_diff"));
        });
        head.append(button);
        if (group.kind === "no-part") {
            const pr = playing.brief.pr;
            head.append(copyButton("Copy for your agent: assign these files to a part, or ignore them", "Copy a prompt for your agent: assign these files to a part, or ignore them", () => agentPrompt(pr, branchOf(pr), { of: "no-part", files: group.paths })));
        }
        row.append(head);
        const files = text("ul", "", "brief-also-files");
        files.setAttribute("role", "list");
        for (const file of group.files) {
            const item = text("li", "");
            item.append(pathLink(view.project, file.path, { head: at, said }));
            if (file.laws.length)
                item.append(" ", text("span", `@law: ${file.laws.join(", ")}`, "brief-also-law"));
            if (file.ignored)
                item.append(" ", text("span", "ignored", "tag"));
            files.append(item);
        }
        row.append(files);
        box.append(row);
    }
    box.append(copy);
    words.append(box);
}
function summaryInto(node) {
    const catchUp = playingCatchUp();
    const summary = catchUp?.summary;
    const words = node.querySelector(".brief-txt");
    if (!summary || !words)
        return;
    const list = text("details", "", "brief-cites brief-fog-list");
    const open = text("summary", summary.line ? `All the changes (${summary.entries.length})` : `All ${summary.entries.length} changes`);
    hint(keyed(open, "fog-list"), "Show every PR and push this catch-up covers");
    list.append(open);
    for (const line of fogListLines(summary.entries))
        list.append(text("p", line, "brief-cite"));
    if (summary.line)
        words.append(text("p", summary.line, "brief-quiet brief-summarises"));
    words.append(list);
}
function ratifyNode(view, rows) {
    const playing = playingBrief();
    const list = text("ul", "", "brief-ratify");
    list.setAttribute("role", "list");
    let told = !explanationsOn();
    for (const row of rows.filter((each) => each.status !== "ratified")) {
        const item = text("li", "", "ratify-row");
        item.dataset.kind = row.kind;
        item.dataset.id = row.id;
        if (row.mark)
            lightsMark(item, row.mark, () => currentMap()?.slots.canvas ?? null);
        const still = row.kind === "still-true" ? mapReview()?.still_true.find((each) => each.ratify_id === row.id) : undefined;
        const kind = still ? "Still true?" : row.kind === "decision" ? "Decided" : `${row.change ? `${row.change.charAt(0).toUpperCase()}${row.change.slice(1)} ` : ""}${row.kind}`;
        item.append(text("span", kind, "ratify-kind"), text("span", still ? still.name : row.text || row.id, "ratify-text"));
        const flags = still ? stillTrueFlags(still) : reviewFlags(mapReview(), row);
        if (row.status === "not-yet") {
            item.append(ratifyActions(view.project, { ...row, flags, ...(still ? { item: still.id } : {}) }, (state) => {
                if (still)
                    decidedStillTrue(row.id, state);
                else
                    row.status = state;
                const now = currentMap();
                if (now)
                    show(now, true);
            }));
        }
        else {
            item.append(text("span", statusWords[row.status], "ratify-mark done"));
        }
        if (row.status === "not-yet" && !told && !still) {
            told = true;
            item.append(explainLine(RATIFY.notYet, "explain-link"));
        }
        const evidence = ratifyEvidence(view.project, row);
        if (evidence)
            item.append(evidence);
        const detail = ratifyDetail(row);
        if (detail)
            item.append(detail);
        const decided = row.kind === "decision" ? playing?.brief.brief.decisions.find((each) => each.id === row.id) : undefined;
        if (decided && unconfirmed(decided)) {
            const copy = () => agentPrompt(row.pr, branchOf(row.pr), { of: "decision", text: decided.text, flags: decided.flags });
            item.append(unconfirmedMark(view, row.pr, decided.flags, `decision:${row.id}`, copy));
        }
        if (flags.length) {
            const copy = () => agentPrompt(row.pr, branchOf(row.pr), still ? { of: "map-text", kind: "still-true item", id: still.id, flags } : { of: "map-text", kind: row.kind, id: row.id, flags });
            item.append(unconfirmedMark(view, row.pr, flags, `review:${row.kind}:${row.id}`, copy));
        }
        const loosening = looseningMark(playing?.brief.loosenings, row);
        if (loosening)
            item.append(loosening);
        list.append(item);
    }
    const note = overturnNote(view.project, (item) => rows.some((row) => row.pr === item.pr && row.kind === item.kind && row.id === item.id));
    if (note)
        list.append(note);
    return list;
}
function listNode(items) {
    const list = text("ul", "", "brief-pts");
    list.append(...items.map((item) => text("li", item)));
    return list;
}
function fillStep(cols, node, same) {
    const open = same ? [...cols.querySelectorAll("details")].map((list) => list.open) : [];
    cols.replaceChildren(node);
    cols.classList.remove("swap");
    cols.querySelectorAll("details").forEach((list, i) => {
        if (open[i])
            list.open = true;
    });
}
let swap = 0;
function show(view, same) {
    const playing = playingBrief();
    const list = steps();
    player.clamp(list.length);
    const now = player.current();
    const step = list[now?.step ?? 0];
    const box = panel();
    if (!now || !step || !playing)
        return closeBrief();
    const pr = now.pr;
    document.body.classList.add("brief-open");
    paintAgents();
    if (!box.classList.contains("open") || !box.firstElementChild)
        buildPanel(view, list);
    box.hidden = false;
    void box.offsetWidth;
    box.classList.add("open");
    const cols = box.querySelector(".brief-cols");
    if (!cols)
        return;
    const also = alsoAt(playing.brief.brief, now.chapter, now.step, storySteps(list).length);
    if (!same)
        closePopover();
    const kept = same && !cols.classList.contains("swap");
    const fill = () => {
        const node = stepNode(view, step, pr, also.lines);
        figureExplore(view, node, step, pr, now.chapter);
        codeInto(view, node, list, now.step);
        alsoInto(view, node, also.groups);
        if (now.step === 0)
            summaryInto(node);
        const bar = endBar(node, now.step, list.length);
        unlightMarks();
        fillStep(cols, node, kept);
        if (!kept)
            cols.scrollTop = 0;
        bar?.offer();
        watchLast(node, now.step);
        reanchorPopover();
        aim(view, step);
    };
    clearTimeout(swap);
    if (same || reduced()) {
        fill();
    }
    else {
        cols.classList.add("swap");
        swap = window.setTimeout(fill, 130);
    }
    markDots(box, now.step, list.length);
    box.querySelector(".brief-back").disabled = now.step === 0;
    if (step.check)
        runOf(view, step.check);
    syncFoot(step);
    wireTaps(view);
    light(view, step);
    paintOrder(view, step);
}
function markDots(box, at, count) {
    const dots = box.querySelector(".brief-dots");
    if (!dots)
        return;
    if (dots.childElementCount !== count)
        dots.replaceChildren(...Array.from({ length: count }, () => document.createElement("i")));
    dots.querySelectorAll("i").forEach((dot, i) => dot.classList.toggle("at", i === at));
    dots.setAttribute("aria-label", `Step ${at + 1} of ${count}`);
}
function endBar(node, index, count) {
    const catchUp = playingCatchUp();
    const now = player.current();
    if (!now || index !== count - 1 || now.chapter === RATIFY_ALONE || !endCounts())
        return null;
    const key = `${now.project}|${now.pr}|${now.story}|${now.chapter}`;
    let bar = bars.get(key);
    const about = catchUp ? { project: now.project, part: catchUp.part } : { project: now.project, pr: now.pr, chapter: now.chapter };
    if (!bar) {
        bar = storyBar(about, gistOf(now.chapter));
        bars.set(key, bar);
    }
    node.append(bar.node);
    return bar;
}
function gistOf(chapter) {
    const playing = playingBrief();
    const catchUp = playingCatchUp();
    const view = currentMap();
    const story = playing?.brief.brief.chapters[chapter];
    if (!view || !story)
        return undefined;
    const parts = catchUp ? [catchUp.part] : [...story.parts, ...story.steps.flatMap((step) => step.on)];
    const tierOf = (id) => {
        const part = view.doc.parts.find((each) => each.id === id);
        return part ? effectiveTier(part, view.state.user.tiers) : "";
    };
    return explainsBack(story.gist, parts, tierOf) ? story.gist : undefined;
}
function buildPanel(view, list) {
    const playing = playingBrief();
    const box = panel();
    overlayFocus("brief", box, String(player.current()?.pr ?? ""), () => null);
    const leave = pressable(text("button", "Leave", "btn quiet brief-leave"), null);
    hint(leave, "Close the brief; it opens again at this step");
    leave.addEventListener("click", closeBrief);
    const header = text("div", "", "brief-header");
    header.append(explainToggle(explanationsOn()), leave);
    const cols = text("div", "", "brief-cols");
    const dots = text("div", "", "brief-dots");
    dots.setAttribute("role", "img");
    dots.append(...list.map(() => document.createElement("i")));
    const live = text("p", "", "visually-hidden brief-live");
    live.setAttribute("aria-live", "polite");
    const back = pressable(text("button", "Back", "btn brief-back"), null);
    hint(back, "The step before");
    back.addEventListener("click", () => move(-1));
    const next = pressable(text("button", "Next", "btn primary light brief-next"), null);
    next.id = "brief-next";
    hint(next, "The next step");
    next.addEventListener("click", () => advance());
    const foot = text("div", "", "brief-foot");
    foot.append(dots, back, next);
    const line = expectedLine(playing?.expected, view.doc);
    const facts = factsChip();
    const stale = staleBaseLine(playing?.stale_base);
    const since = sinceLine();
    const bar = document.createElement("progress");
    bar.className = "brief-wait stream-bar";
    bar.setAttribute("aria-label", CATCH_UP_WAIT);
    const written = endCounts();
    if (!written)
        dots.after(text("p", "", "brief-quiet stream-said"));
    box.replaceChildren(header, ...(since ? [since] : []), ...(facts ? [facts] : []), ...(stale ? [stale] : []), ...(line ? [text("p", line, "brief-expected")] : []), cols, ...(written ? [] : [bar]), foot, live);
}
function sinceLine() {
    const playing = playingBrief();
    const now = player.current();
    if (!playing?.since || !now)
        return null;
    const line = text("p", "Since you read ", "brief-since");
    const from = text("code", playing.since.slice(0, 7), "brief-since-head");
    from.setAttribute("translate", "no");
    line.append(from, ": only what this push changed. ");
    const full = pressable(text("button", "Full brief", "btn quiet brief-since-full"), null);
    full.setAttribute("aria-label", `Full brief of PR #${now.pr}`);
    hint(full, "Open the whole PR's brief at this head");
    const { project, pr } = now;
    full.addEventListener("click", () => void openBriefOf(project, pr, 0, true));
    line.append(full);
    return line;
}
function staleBaseLine(stale) {
    if (!stale)
        return null;
    const groups = [
        ["law", "laws", stale.laws],
        ["link", "links", stale.links],
        ["flow", "flows", stale.flows],
        ["paths of", "paths of", stale.paths],
        ["file", "files", stale.files],
    ];
    const shown = groups.filter(([, , names]) => names.length);
    if (!shown.length)
        return null;
    const line = text("p", "Main moved since this PR's base: ", "brief-stale");
    shown.forEach(([one, many, names], n) => {
        if (n)
            line.append(" · ");
        line.append(`${names.length === 1 ? one : many} `);
        const list = text("span", names.slice(0, 3).join(", "), "brief-stale-names");
        list.setAttribute("translate", "no");
        line.append(list);
        if (names.length > 3)
            line.append(` +${names.length - 3} more`);
    });
    line.setAttribute("data-key", "brief-stale");
    return hint(line, "The brief compares against the merge base; check these against main");
}
function factsChip() {
    const playing = playingBrief();
    const lines = partialFactsLines(playing?.brief.partial_facts, playing?.partial ?? false, playing?.brief.pr);
    if (!lines.length)
        return null;
    const chip = text("details", "", "brief-facts");
    const summary = text("summary", `Partial facts · ${lines.length}`);
    hint(keyed(summary, "partial-facts"), "What this brief was written without");
    const list = text("ul", "", "brief-facts-list");
    for (const { line, files } of lines) {
        const item = text("li", line);
        if (files.length) {
            const paths = text("ul", "", "brief-facts-files");
            paths.setAttribute("translate", "no");
            paths.append(...files.map((path) => text("li", path)));
            item.append(paths);
        }
        list.append(item);
    }
    chip.append(summary, list);
    return chip;
}
function move(by) {
    if (by > 0 && nextToCome())
        return;
    if (streamNow())
        setBrief(null, { ...litBy(steps()), marks: [] });
    const view = currentMap();
    if (!view || !player.current())
        return;
    if (player.go(by, steps().length) === "done")
        return closeBrief();
    show(view, false);
    const live = panel().querySelector(".brief-live");
    if (live)
        live.textContent = steps()[player.current()?.step ?? 0]?.h ?? "";
}
function advance() {
    const view = currentMap();
    const step = steps()[player.current()?.step ?? 0];
    if (view && step && checkWaits(step))
        return grade(view, step);
    move(1);
}
const readReview = (project, number) => invoke("pr_map_review", { project, number }).catch((e) => {
    failure("pr_map_review")(e);
    return null;
});
const reviewReply = latestReplies();
const startReview = (project, pr) => reviewReply(invoke("map_review_start", { project, number: pr }), (got) => reviewed(project, pr, got));
function reviewed(project, pr, got) {
    const now = player.current();
    if (!now || now.project !== project || now.pr !== pr)
        return;
    const was = mapReview();
    setReview(got);
    if (was?.state === "reviewing" && got && got.state !== "reviewing")
        sayAction(reviewLine(got)?.line ?? "");
    const view = currentMap();
    if (view)
        show(view, true);
}
let hearing = false;
function hearReviews() {
    if (hearing)
        return;
    hearing = true;
    listen("map-landed", (landed) => {
        const now = player.current();
        if (!now || now.pr <= 0 || playingBrief()?.landed || now.project !== landed)
            return;
        const { project, pr } = now;
        void reviewReply(readReview(project, pr), (got) => reviewed(project, pr, got));
    });
}
onDraw((view) => {
    const now = player.current();
    if (!now)
        return;
    if (now.project !== view.project)
        return closeBrief();
    show(view, true);
});
let resizing = false;
const onResize = () => {
    const view = currentMap();
    if (view && player.current())
        show(view, true);
};
onExplanations(() => {
    const toggle = panel().querySelector(".brief-header .explain-toggle");
    if (toggle)
        pressToggle(toggle, explanationsOn());
    const view = currentMap();
    if (view && player.current())
        show(view, true);
});
registerLayer("popover", { open: popoverOpen, close: closePopover });
registerLayer("brief", { open: briefOpen, close: closeBrief, holdsFocus: () => holdsFocus(panel()) });
