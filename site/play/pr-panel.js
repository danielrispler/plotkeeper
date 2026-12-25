import { availability, code, failure, held, hint, invoke, isUnavailable, keyed, listen, messageOf, patch, pressable, statusLine, text } from "./dom.js";
import { pathLink } from "./editor-link.js";
import { explained, explanationsOn, explainToggle, onExplanations, PR_PANEL, pressToggle, settingsSaved } from "./explanations.js";
import { currentMap, nameIn, onDraw, reloadMap, shownProject } from "./map.js";
import { openBriefOf, playStoredBrief, waitingCard } from "./map-brief.js";
import { latestRequest, prTarget, RATIFY_ALONE, unconfirmedReasons } from "./map-brief-model.js";
import { player, playingBrief, readingRatify } from "./map-brief-player.js";
import { openDrawer } from "./map-drawer.js";
import { commitDrawer, draftTime } from "./map-model.js";
import { panelShown, showPanel } from "./panel.js";
import { briefInfoOf, prPanelView, standsIn, writesOnOpen } from "./pr-panel-model.js";
import { sessionProjectName } from "./projects.js";
import { buildUsage, withHover } from "./run-cost.js";
import { studio } from "./state.js";
import { briefsWritten } from "./writers.js";
let shown = null;
const latest = latestRequest();
const presses = new Map();
function pressedOf(at) {
    const key = `${at.number} ${at.project}`;
    const found = presses.get(key) ?? { write: null, unsaved: null, unwritten: null };
    presses.set(key, found);
    return found;
}
const saving = new Set();
const answered = new Map();
const landedOf = (at) => at.landed ?? (at.got?.panel.merged ? at.got.panel.head : undefined);
const isShown = (at) => {
    const now = panelShown();
    return shown === at && now?.kind === "pr" && now.project === at.project && now.number === at.number && now.landed === at.landed;
};
export function prPanelIn(box, project, number, landed) {
    const same = shown?.project === project && shown.number === number && landedOf(shown) === landed ? shown : null;
    shown = { box, project, number, landed, got: same?.got ?? null, problem: null, said: "", toggle: same?.toggle ?? explainToggle(explanationsOn()), opening: false, asking: false, played: same?.played ?? false, gh: same?.gh ?? null, ghAsking: false };
    hear();
    if (consentOf(shown) === "on" && !pressedOf(shown).write) {
        if (writesOnOpen(infoOf(shown), briefsWritten(), "on", null))
            void write(shown, false);
        else
            shown.opening = true;
    }
    draw();
    void read();
}
function infoOf(at) {
    const view = currentMap();
    return !landedOf(at) && view?.project === at.project ? briefInfoOf(view.state.ready ?? [], at.number) : null;
}
function consentOf({ project }) {
    const view = currentMap();
    const now = view?.project === project ? view.state.pr_consent : "ask";
    if (now !== "ask")
        answered.delete(project);
    return saving.has(project) ? "ask" : (answered.get(project) ?? now);
}
async function write(at, press) {
    const pressed = pressedOf(at);
    if (pressed.write?.press)
        return;
    const mine = { press };
    pressed.write = mine;
    pressed.unwritten = null;
    draw();
    try {
        const got = await invoke("pr_brief", { project: at.project, number: at.number, full: true, ...(press && { press }) });
        if (got && !("writing" in got))
            void read();
        await reloadMap().catch(failure("map"));
    }
    catch (e) {
        failure("pr_brief")(e);
        pressed.unwritten = `The brief could not be written: ${messageOf(e)}`;
    }
    if (pressed.write === mine)
        pressed.write = null;
    draw();
}
async function answer(at, on) {
    const { project } = at;
    const pressed = pressedOf(at);
    pressed.unsaved = null;
    saving.add(project);
    draw();
    const text = await invoke("set_pr_briefs_auto", { project, on, expected: studio.texts.settings }).catch((e) => {
        failure("set_pr_briefs_auto")(e);
        pressed.unsaved = `Your answer could not be saved: ${messageOf(e)}`;
        return null;
    });
    saving.delete(project);
    if (text === null)
        return draw();
    answered.set(project, on ? "on" : "off");
    settingsSaved(text);
    if (on)
        return write(at, true);
    draw();
}
async function read() {
    const at = shown;
    if (!at)
        return;
    const wanted = latest.begin();
    const { project, number } = at;
    const landed = landedOf(at);
    const target = prTarget(project, number, landed);
    try {
        const [panel, brief, rows, review] = await Promise.all([
            invoke("pr_panel", target),
            invoke("pr_brief_stored", target).catch((e) => {
                failure("pr_brief_stored")(e);
                return null;
            }),
            invoke("pr_ratify", target).catch((e) => {
                failure("pr_ratify")(e);
                return undefined;
            }),
            landed ? null : invoke("pr_map_review", { project, number }).catch((e) => {
                failure("pr_map_review")(e);
                return null;
            }),
        ]);
        if (!wanted() || shown !== at)
            return;
        const offer = rows === undefined ? (panel.merged && brief?.brief.head === panel.head ? null : []) : rows;
        at.got = { panel, brief: brief && panel.merged ? { ...brief, landed: panel.head } : brief, rows: offer, review };
        at.problem = null;
        if (at.opening && writesOnOpen(infoOf(at), briefsWritten(), consentOf(at), brief))
            void write(at, false);
        at.opening = false;
    }
    catch (e) {
        if (!wanted() || shown !== at)
            return;
        at.problem = messageOf(e);
    }
    draw();
    void askGh(at);
}
async function askGh(at) {
    const past = at.got?.panel.past;
    if (at.ghAsking || !past || !at.got?.panel.merged || !(((past.state === "ready" || past.state === "failed") && !past.reason) || (past.state === "stored" && past.rewrite_with_gh)))
        return;
    at.ghAsking = true;
    at.gh = await invoke("past_story_gh", { project: at.project }).catch((e) => {
        failure("past_story_gh")(e);
        return "failed";
    });
    at.ghAsking = false;
    draw();
}
async function writeStory(at) {
    at.asking = true;
    draw();
    at.box.querySelector(".pr-chapters")?.querySelector(".pr-section-title")?.focus();
    try {
        await invoke("write_past_story", { project: at.project, number: at.number, landed: landedOf(at) ?? "" });
    }
    catch (e) {
        failure("write_past_story")(e);
    }
    await read();
    at.asking = false;
    draw();
}
function playingOf(at) {
    const now = player.current();
    if (!now || now.project !== at.project || now.pr !== at.number || playingBrief()?.landed !== at.got?.brief?.landed)
        return null;
    return { chapter: now.chapter, since: now.story !== "" };
}
function draw() {
    const at = shown;
    if (!at || !isShown(at))
        return;
    const view = currentMap();
    const nameOf = (id) => nameIn(view, id);
    pressToggle(at.toggle, explanationsOn());
    const head = text("div", "", "pr-head");
    head.append(held(at.toggle));
    if (!at.got) {
        head.append(text("p", `PR #${at.number}`, "pr-eyebrow"), text("h2", at.problem ? `PR #${at.number} could not be read` : `Reading PR #${at.number}…`, "pr-title"));
        const nodes = [head, ...(at.problem ? [text("p", at.problem, "pr-quiet")] : [])];
        return patch(at.box, nodes);
    }
    const got = at.got;
    const reading = readingRatify(at.project, got.brief);
    const consent = consentOf(at);
    const { write: asked } = pressedOf(at);
    const asking = at.asking || (!!asked && (asked.press || consent === "on"));
    const sections = prPanelView({ ...got, rows: reading === undefined ? got.rows : reading, playing: playingOf(at), nameOf, info: infoOf(at), briefs: briefsWritten(), consent, asking, gh: at.gh, map: view?.state ?? null });
    head.append(...headerNodes(sections));
    const ratify = got.brief ? () => void (at.got?.brief && playStoredBrief(at.project, at.number, RATIFY_ALONE, at.got.brief)) : null;
    const chapters = at.box.querySelector(".pr-chapters");
    const focused = chapters?.contains(document.activeElement) ? chapters : null;
    patch(at.box, [head, ...whatsNewNodes(at, sections), chaptersNode(at, sections, got), mapNode(sections, ratify), ...decisionsNodes(sections, ratify), ...alsoNodes(at, sections, got.panel), filesNode(at, sections, got.panel), saidNode(at)]);
    if (focused && !focused.contains(document.activeElement))
        (focused.querySelector(".pr-story-button") ?? focused.querySelector(".pr-section-title"))?.focus();
}
function headerNodes(sections) {
    const { number, title, line, merged, note } = sections.header;
    const meta = text("p", "", "pr-meta");
    const where = text("span", line);
    where.translate = false;
    meta.append(where, text("span", merged ? "Merged" : "Open", "tag"));
    return [text("p", `PR #${number}`, "pr-eyebrow"), text("h2", title || `PR #${number}`, "pr-title"), ...(note ? [text("p", note, "pr-quiet pr-source")] : []), meta];
}
function section(name, title, line, note = "") {
    const box = text("div", "", `pr-section pr-${name}`);
    box.dataset.key = `section-${name}`;
    const top = text("div", "", "pr-section-head");
    top.append(text("h3", title, "pr-section-title"));
    if (note)
        top.append(text("span", note, "pr-count"));
    box.append(...explained(top, line, explanationsOn()));
    return box;
}
const listOf = () => {
    const list = text("ul", "", "pr-list");
    list.setAttribute("role", "list");
    return list;
};
function playRow({ key, title, note, playing, play, words, mark, read = false }) {
    const item = text("li", "");
    const button = keyed(pressable(text("button", "", "quiet pr-row"), null, play), key);
    hint(button, words);
    if (playing)
        button.setAttribute("aria-current", "true");
    if (mark !== undefined) {
        const glyph = text("span", mark, "pr-mark");
        glyph.setAttribute("aria-hidden", "true");
        button.append(glyph);
    }
    const shown = text("span", "", "pr-row-words");
    shown.append(text("span", title, "pr-row-title"), text("span", note, "pr-row-note"));
    if (read)
        shown.append(text("span", ", read", "visually-hidden"));
    button.append(shown);
    item.append(button);
    return item;
}
function whatsNewNodes(at, sections) {
    if (!sections.whatsNew.length)
        return [];
    const box = section("new", "What's new since you read", PR_PANEL.whatsNew);
    const list = listOf();
    const of = sections.whatsNew.length;
    for (const entry of sections.whatsNew) {
        const note = of > 1 ? `since you read · ${entry.index + 1} of ${of}` : "since you read";
        const play = () => void openBriefOf(at.project, at.number, entry.index, false);
        list.append(playRow({ key: `new-${entry.index}`, title: entry.title, note, playing: entry.playing, play, words: "Play what changed since you read, on the map" }));
    }
    box.append(list);
    return [box];
}
function waitNodes(sections) {
    const wait = sections.wait;
    if (!wait)
        return [];
    if (wait.kind === "writing") {
        const host = keyed(text("div", "", "pr-wait"), "wait");
        waitingCard(host, wait.line);
        return explained(host, PR_PANEL.writing, explanationsOn());
    }
    return [keyed(text("p", wait.line, "pr-quiet"), `wait-${wait.kind}`)];
}
function usageOf(cost) {
    if (!cost)
        return { lines: [], share: null };
    const { line, share } = buildUsage(cost.figure, draftTime(cost.ms));
    const node = text("p", line, "run-cost pr-story-cost");
    node.id = "pr-usage";
    return { lines: [withHover(node, share)], share };
}
function sentLine(words) {
    const node = keyed(text("p", words, "pr-quiet"), "sent");
    node.id = "pr-sent";
    return node;
}
function askNodes(at, sections) {
    const ask = sections.ask;
    const pressed = pressedOf(at);
    if (!ask) {
        pressed.unsaved = pressed.unwritten = null;
        return [];
    }
    const { unsaved, unwritten } = pressed;
    const choice = (words, look, says, describedBy, run) => {
        const button = keyed(pressable(text("button", words, look), null, () => {
            button.focus();
            if (!isUnavailable(button))
                run();
        }), `${look}-${at.number}`);
        if (describedBy)
            button.setAttribute("aria-describedby", describedBy);
        availability(button, says, saving.has(at.project) ? "Saving your answer…" : null);
        return button;
    };
    const block = keyed(text("div", "", "pr-story pr-ask"), "ask");
    if (ask.lead)
        block.append(...explained(keyed(text("p", ask.lead, "pr-line"), "lead"), PR_PANEL.failed, ask.failed && explanationsOn()));
    if (unwritten)
        block.append(keyed(statusLine("error", unwritten), "unwritten"));
    const { lines: usage, share } = usageOf(ask.cost);
    const sent = sentLine(ask.sent);
    const explain = choice(ask.label, "primary pr-story-button", share ?? "Write this PR's brief with Claude Code", [...usage, sent].map((line) => line.id).join(" "), () => void write(at, true));
    if (!ask.question) {
        block.append(explain, ...usage, sent);
        return [block];
    }
    const title = keyed(text("h4", "Explain this PR?", "pr-ask-title"), "title");
    title.id = "pr-ask-title";
    block.setAttribute("role", "group");
    block.setAttribute("aria-labelledby", title.id);
    const project = text("b", sessionProjectName(at));
    project.translate = false;
    const auto = keyed(text("p", "", "pr-quiet"), "auto");
    auto.id = "pr-auto";
    auto.append("New PRs in ", project, ", whoever wrote them, and again after each push. Each explanation uses about the same. When your own PR changes the map's text, Claude Code also gets a read-only copy of the project's files to check it. Change this in Settings.");
    block.append(title, sent, explain, ...usage, choice("Explain PRs automatically", "pr-ask-auto", "Write this one now, and this project's new PRs from here on", auto.id, () => void answer(at, true)), auto, choice("Not now", "pr-ask-no", "Don't ask again in this project; you can still explain a PR", null, () => void answer(at, false)));
    if (unsaved)
        block.append(keyed(statusLine("error", unsaved), "unsaved"));
    return [block];
}
function storyNodes(at, sections) {
    const story = sections.story;
    if (!story)
        return [];
    if (story.kind === "writing") {
        const host = keyed(text("div", "", "pr-wait"), "wait");
        waitingCard(host, story.line, "Writing the story");
        return explained(host, PR_PANEL.writing, explanationsOn());
    }
    const press = () => {
        if (!isUnavailable(again))
            void writeStory(at);
    };
    const why = story.why ? [text("p", story.why, "pr-quiet pr-story-why")] : [];
    const again = keyed(pressable(text("button", story.kind === "failed" ? "Try again" : story.label, "primary pr-story-button"), null, press), "story-button");
    const { lines, share } = usageOf(story.cost);
    if (story.sent) {
        lines.push(sentLine(story.sent));
        again.setAttribute("aria-describedby", lines.map((line) => line.id).join(" "));
    }
    if (story.kind === "failed") {
        const row = keyed(text("div", "", "pr-story pr-failed"), "failed");
        availability(again, "Write this PR's story again", story.why);
        row.append(text("p", story.line, "pr-line"), again, ...why, ...lines);
        return explained(row, PR_PANEL.failed, explanationsOn());
    }
    const block = keyed(text("div", "", "pr-story"), "story");
    availability(again, share ?? "Write this PR's story with Claude Code", story.why);
    block.append(again, ...why, ...lines);
    if (story.note)
        block.append(text("p", story.note, "pr-quiet pr-story-note"));
    return [block];
}
function chaptersNode(at, sections, got) {
    const box = section("chapters", "Chapters", PR_PANEL.chapters, sections.read ?? "");
    box.querySelector(".pr-section-title")?.setAttribute("tabindex", "-1");
    box.append(...waitNodes(sections), ...askNodes(at, sections));
    const story = storyNodes(at, sections);
    if (!got.brief || !sections.chapters.length) {
        box.append(...story);
        return box;
    }
    const play = (chapter) => playChapter(at.project, at.number, chapter, at.got?.brief ?? null);
    const list = listOf();
    for (const chapter of sections.chapters) {
        const note = chapter.lights ? `${chapter.steps} · lights ${chapter.lights}` : chapter.steps;
        const row = { key: `chapter-${chapter.index}`, title: chapter.title, note, playing: chapter.playing, play: () => void play(chapter.index) };
        list.append(playRow({ ...row, words: "Play this chapter on the map", mark: chapter.read ? "✓" : "○", read: chapter.read }));
    }
    box.append(list);
    const next = sections.next;
    if (next) {
        const title = sections.chapters[next.chapter]?.title ?? "";
        const button = keyed(pressable(text("button", next.label, "primary light pr-continue"), null, () => void play(next.chapter)), `continue-${next.chapter}`);
        button.setAttribute("aria-label", `${next.label}: ${title}`);
        hint(button, next.label === "Read again" ? "Play the brief again from its first chapter" : "Play the first chapter you haven't read");
        box.append(button);
    }
    box.append(...story);
    return box;
}
function mapNode(sections, ratify) {
    const box = section("map", "Map changes", PR_PANEL.map);
    if (ratify && sections.ratify.offered) {
        const button = keyed(pressable(text("button", "Ratify", "quiet pr-ratify"), null, ratify), "ratify");
        button.setAttribute("aria-label", "Ratify: accept or overturn this PR's changes");
        hint(button, "Play the Ratify step on the map: accept or overturn what this PR changed or decided");
        if (sections.ratify.playing)
            button.setAttribute("aria-current", "true");
        box.querySelector(".pr-section-head")?.append(button);
    }
    box.append(text("p", sections.map, "pr-line"));
    return box;
}
function decisionsNodes(sections, ratify) {
    if (!sections.decisions.length)
        return [];
    const box = section("decisions", "Decisions", PR_PANEL.decisions);
    const list = listOf();
    sections.decisions.forEach((decision, i) => {
        const item = text("li", "", "pr-decision");
        const open = ratify && decision.ratify;
        const line = text(open ? "span" : "p", decision.text, "pr-decision-text");
        if (decision.status)
            line.append(" ", text("span", decision.status, "tag"));
        if (open) {
            const button = keyed(pressable(text("button", "", "quiet pr-row pr-decision-open"), null, ratify), `decision-${i}`);
            hint(button, "Accept or overturn it in Ratify, on the map");
            button.append(line);
            item.append(button);
        }
        else
            item.append(line);
        if (decision.flags.length) {
            item.append(text("p", "not confirmed from the facts", "pr-quiet pr-unconfirmed"));
            const reasons = unconfirmedReasons(decision.flags);
            if (reasons.length) {
                const why = text("ul", "", "pr-why");
                why.append(...reasons.map((reason) => text("li", reason)));
                item.append(why);
            }
        }
        list.append(item);
    });
    box.append(list);
    return [box];
}
function fileLink(at, panel, path, kind) {
    const said = (line) => {
        at.said = line ?? "";
        draw();
    };
    const head = panel.merged || panel.branch === null ? {} : { head: { branch: panel.branch, commit: panel.head }, said };
    return keyed(pathLink(at.project, path, head), `${kind}:${panel.head}:${path}`);
}
const saidNode = (at) => keyed(text("p", at.said, "pr-quiet pr-said"), "said");
function alsoNodes(at, sections, panel) {
    const { groups, lines } = sections.also;
    if (!groups.length && !lines.length)
        return [];
    const box = section("also", "Also touched", PR_PANEL.also);
    for (const group of groups) {
        const head = text("div", "", "pr-group-head");
        head.append(text("h4", group.name, "pr-group-name"), text("span", group.counts, "pr-count"));
        const list = listOf();
        for (const file of group.files) {
            const item = text("li", "");
            item.append(fileLink(at, panel, file.path, "also"));
            if (file.laws.length)
                item.append(" ", text("span", `@law: ${file.laws.join(", ")}`, "pr-quiet"));
            if (file.ignored)
                item.append(" ", text("span", "ignored", "tag"));
            list.append(item);
        }
        box.append(head, list);
    }
    for (const line of lines)
        box.append(text("p", line, "pr-line"));
    return [box];
}
function diffOf(at, panel) {
    const ask = { project: at.project, number: panel.number, head: panel.head, title: panel.title };
    return panel.merged ? { ...ask, landed: panel.head } : ask;
}
function filesNode(at, sections, panel) {
    const box = section("files", "All files", PR_PANEL.files, sections.files.total);
    const head = box.querySelector(".pr-section-head");
    const button = keyed(pressable(text("button", "See the code", "quiet pr-code"), null), `code-${panel.head}`);
    hint(button, "Open every changed file's diff, beside the map");
    button.setAttribute("aria-label", "See the code: all files");
    button.addEventListener("click", () => {
        invoke("pr_diff", diffOf(at, at.got?.panel ?? panel))
            .then((found) => openDrawer(commitDrawer(found)))
            .catch(failure("pr_diff"));
    });
    head?.append(button);
    const list = listOf();
    list.classList.add("pr-files");
    for (const file of sections.files.rows) {
        const item = text("li", "", "pr-file");
        const lines = code(file.lines);
        lines.className = "pr-lines";
        item.append(fileLink(at, panel, file.path, "file"), lines);
        list.append(item);
    }
    box.append(list);
    return box;
}
let hearing = false;
function hear() {
    if (hearing)
        return;
    hearing = true;
    void listen("map-landed", (landed) => {
        if (shown?.project === landed && isShown(shown))
            void read();
    });
}
onDraw(() => {
    if (shown) {
        const played = playingOf(shown) !== null;
        if (shown.played && !played && isShown(shown))
            void read();
        shown.played = played;
    }
    draw();
});
onExplanations(() => draw());
let pending = null;
export function openPrPanel(project, number, chapter, landed) {
    const here = landed && chapter === undefined ? shownProject() : currentMap()?.project;
    if (here !== project) {
        pending = { project, number, chapter, landed };
        return;
    }
    pending = null;
    showPanel({ kind: "pr", ...prTarget(project, number, landed) });
    if (chapter !== undefined)
        void playChapter(project, number, chapter, null, landed);
}
async function playChapter(project, number, chapter, stored = null, landed = stored?.landed) {
    const view = currentMap();
    const info = view?.project === project ? briefInfoOf(view.state.ready ?? [], number) : null;
    if (!landed && !info?.stale && !standsIn(stored, briefsWritten()))
        return openBriefOf(project, number, chapter, true);
    const brief = stored ??
        (await invoke("pr_brief_stored", prTarget(project, number, landed)).catch((e) => {
            failure("pr_brief_stored")(e);
            return null;
        }));
    if (brief)
        await playStoredBrief(project, number, chapter, landed ? { ...brief, landed } : brief);
}
onDraw((view) => {
    if (!pending || pending.project !== view.project || view.scrub)
        return;
    const { project, number, chapter, landed } = pending;
    openPrPanel(project, number, chapter, landed);
});
export function followProject(project) {
    if (pending && pending.project !== project)
        pending = null;
    const now = panelShown();
    if (now?.kind === "pr" && now.project !== project)
        showPanel(null);
}
