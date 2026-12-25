import { buildWeekLine, drawWeekHead, paintBuildWeek, readWeek, weekList } from "./map-week.js";
import { availability, closeButton, confirmed, element, held, hint, isUnavailable, patch, pressable, text } from "./dom.js";
import { progressRun, stepsRun } from "./map-progress.js";
import { described, draftProgress, draftWords, resumeWords, stripWords, talksTo, own, parseMap, partStage, zoneOf } from "./map-model.js";
import { plateCanvas, showWorld } from "./map-scan.js";
import { firstSurface, showSurface } from "./map-surface.js";
import { costHover, estimateLine, spentLine } from "./run-cost.js";
export const openingWords = "Opening the draft PR…";
const tiers = [["core", "Core"], ["interface", "Interface"], ["black-box", "Black box"]];
const writing = (stage) => stage === "waiting" || stage === "writing" || stage === "redrafting";
const unsettled = ["checking", "redrafting", "rechecking", "unchecked"];
const listed = (items) => (items.length < 2 ? items.join("") : `${items.slice(0, -1).join(", ")} and ${items.at(-1)}`);
function shownDraft(draft, { runs }) {
    if (!runs?.paused)
        return draft;
    const held = draft.groups.filter(group => !group.undone && runs.runs.some(run => run.id === group.run && run.held));
    if (!held.length)
        return draft;
    return { ...draft, pause: runs.paused, held: new Set(held.flatMap(group => [...group.parts, ...group.zones])) };
}
function stageWords(draft, item) {
    const said = draftWords(draft, item.id, described(item));
    return draft.held?.has(item.id) && said[0] !== "reviewed" ? ["paused", "Paused"] : said;
}
const lookOf = (draft, id, state) => (state === "undescribed" ? state : partStage(draft, id));
function stateOf([state, words], item) {
    const marks = unsettled.includes(state) || (state === "paused" && described(item));
    return text("span", words, `plate-state${state === "checked" ? " visually-hidden" : marks ? " unsettled" : ""}`);
}
const fieldId = (id, field) => `map-drafting-${id}-${field}`;
function plateOf(part, draft) {
    const said = stageWords(draft, part);
    const stage = lookOf(draft, part.id, said[0]);
    const landed = described(part);
    const plate = text("div", "", `plate draft ${stage}${landed ? ` described tier-${part.tier}` : ""}`);
    plate.dataset.id = part.id;
    plate.dataset.key = `draft plate ${part.id}`;
    const open = pressable(text("button", "", "btn plate-open"), null, () => toCard(part.id));
    open.dataset.key = `draft plate open ${part.id}`;
    const caption = stage === "writing" ? (part.paths.join(", ") || part.caption) : part.caption;
    open.append(text("span", part.name, "plate-name"), text("span", caption, "plate-caption"), stateOf(said, part));
    hint(open, `${part.name}: ${said[1]}\nRead it in the panel`);
    plate.append(open, text("div", "", "plate-chips"));
    return plate;
}
function toCard(id) {
    if (last)
        pressed(`draft ${last.state.project}`, id, true);
    showPanel(true);
    open(id, true);
    last?.acts.reveal(id);
    const head = document.querySelector(`.map-drafting-part[data-id="${CSS.escape(id)}"] > details > summary`);
    head?.scrollIntoView({ block: "nearest" });
    head?.focus({ preventScroll: true });
}
function frameHead(zone, draft) {
    const said = stageWords(draft, zone);
    const head = text("div", "", `zone-head ${lookOf(draft, zone.id, said[0])}`);
    const open = pressable(text("button", "", "btn plate-open"), null, () => toCard(zone.id));
    open.dataset.key = `draft frame open ${zone.id}`;
    open.append(text("span", zone.name, "plate-name"), stateOf(said, zone));
    hint(open, `${zone.name}: ${said[1]}\nRead it in the panel`);
    head.append(open);
    return head;
}
const opened = new Map();
const reading = new Map();
function pressed(key, id, on) {
    const rows = reading.get(key) ?? new Set();
    reading.set(key, rows);
    rows.delete(id);
    if (on)
        rows.add(id);
}
function forgetRows(key) {
    opened.delete(key);
    reading.delete(key);
    editing.delete(key);
    firstOpened.delete(key);
}
const leftOut = "left out";
const editing = new Map();
const firstOpened = new Set();
let last = null;
const actsNow = (acts) => last?.acts ?? acts;
const redraw = () => {
    if (last)
        showSurface(drawDraft(last.body, last.state, last.draft, last.acts, last.files));
};
const open = (id, on) => {
    if (!last)
        return;
    const key = `draft ${last.state.project}`;
    const set = opened.get(key) ?? new Set();
    opened.set(key, set);
    if (on)
        set.add(id);
    else
        set.delete(id);
    redraw();
};
const bars = new Map();
export function startBuildBar(project, now) {
    started.set(project, now);
    problems.delete(project);
    invited.delete(project);
    forgetRows(`draft ${project}`);
    bars.set(`draft ${project}`, progressRun(true, now));
}
export function barOf(key, retry = true) {
    const bar = bars.get(key) ?? progressRun(retry);
    bars.set(key, bar);
    return bar;
}
export const forgetBar = (key) => bars.delete(key);
let tick = null;
const phases = ["Writing", "Checking", "Fixing flags", "Ready"];
function stopBar() {
    if (tick !== null)
        clearInterval(tick);
    tick = null;
}
export function paintMeter(meter, bar) {
    meter.querySelector(".map-drafting-bar")?.setAttribute("value", (bar.fill * 100).toFixed(1));
    const at = phases.indexOf(bar.phase);
    meter.querySelectorAll("li").forEach((step, i) => {
        step.className = i < at ? "done" : i === at ? "now" : "";
        if (i === at)
            step.setAttribute("aria-current", "step");
        else
            step.removeAttribute("aria-current");
    });
    const left = meter.querySelector(".map-drafting-time");
    const words = meter.querySelector(".map-drafting-phases") ? bar.said : [bar.phase, bar.said].filter(Boolean).join(" · ");
    if (left && left.textContent !== words)
        left.textContent = words;
}
export function meterOf(bar, first = false) {
    const meter = text("div", "", "map-drafting-meter");
    meter.dataset.key = "draft meter";
    const track = text("progress", "", "map-drafting-bar");
    track.setAttribute("max", "100");
    track.setAttribute("aria-label", "Map draft progress");
    const row = text("div", "", "map-drafting-meter-row");
    if (!first) {
        const steps = text("ol", "", "map-drafting-phases");
        steps.setAttribute("aria-label", "Phase");
        steps.append(...phases.map((phase) => text("li", phase)));
        row.append(steps);
    }
    row.append(text("span", "", "map-drafting-time"));
    meter.append(track, row);
    paintMeter(meter, bar);
    return meter;
}
function moveBar() {
    const meter = last?.body.querySelector(".map-drafting-meter");
    if (!last || !meter?.isConnected)
        return stopBar();
    const bar = barOf(`draft ${last.state.project}`)(last.draft.groups, last.files, performance.now(), last.draft.ms_per_part);
    paintMeter(meter, bar);
    paintStrip(bar);
    if (!bar.running)
        stopBar();
}
function currentTarget(part) {
    const doc = last && parseMap(last.draft.map);
    return doc?.ok ? [...doc.parts, ...doc.zones].find(item => item.id === part.id) ?? part : part;
}
function fieldOf(part, field, words, readOnly, acts) {
    const label = text("label", words, "visually-hidden");
    const input = field === "purpose" ? text("textarea", part.purpose) : text("input", "");
    if (field === "purpose")
        input.maxLength = 240;
    input.id = fieldId(part.id, field);
    input.name = field;
    input.className = `field ghost map-drafting-in ${field}`;
    input.setAttribute("autocomplete", "off");
    if (input instanceof HTMLInputElement)
        input.setAttribute("value", part[field]);
    input.spellcheck = false;
    input.readOnly = readOnly;
    label.htmlFor = input.id;
    let target = part;
    let before = part[field];
    input.addEventListener("focus", () => {
        target = currentTarget(part);
        before = input.value;
    });
    const commit = () => {
        if (input.value === before)
            return;
        acts.edit(target, field, input.value, before);
        before = input.value;
    };
    input.addEventListener("change", commit);
    input.addEventListener("blur", commit);
    const row = text("div", "", "map-drafting-field");
    row.append(label, input);
    return row;
}
const needsReview = (draft, id) => partStage(draft, id) === "flagged" && !draft.settled.includes(id);
function boxOf(kind, label, why, clamp, ...rest) {
    const box = text("div", "", `map-drafting-box ${kind}`);
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", label);
    const line = text("p", "", `map-drafting-why${clamp ? " clamp" : ""}`);
    line.append(text("strong", "Why: "), why);
    box.append(line, ...rest);
    return box;
}
function rewrittenOf(part, rewritten, acts) {
    const before = text("p", "", "map-drafting-before");
    before.append(text("strong", "Before: "), text("s", rewritten.before));
    const undo = pressable(text("button", "Undo", "btn small"), null, () => actsNow(acts).undo(part.id));
    undo.dataset.key = `draft undo ${part.id}`;
    undo.setAttribute("aria-label", `Undo the rewrite of ${part.name}`);
    hint(undo, "Put the text from before back, with its flag");
    return boxOf("rewritten", `How ${part.name} was rewritten`, rewritten.summary ?? rewritten.why, !rewritten.summary, before, undo);
}
function bodyOf(part, stage, draft, doc, acts, key, zone) {
    const body = text("div", "", "map-drafting-body");
    const wait = writing(stage);
    const review = needsReview(draft, part.id);
    const edit = (on) => () => {
        if (on) {
            editing.set(key, part.id);
            opened.get(key)?.add(part.id);
        }
        else
            editing.delete(key);
        redraw();
        if (on)
            document.getElementById(fieldId(part.id, "purpose"))?.focus();
    };
    if (editing.get(key) === part.id) {
        const done = pressable(text("button", "Done", "btn small"), null, edit(false));
        done.dataset.key = `draft done ${part.id}`;
        hint(done, "Close the fields: each edit is kept as you leave its field");
        body.append(fieldOf(part, "name", "Name", wait, acts), fieldOf(part, "caption", "Caption", wait, acts), fieldOf(part, "purpose", "Purpose", wait, acts), done);
    }
    else {
        const purpose = text("p", "", "map-drafting-purpose");
        purpose.append(text("span", !zone && !described(part) && wait && !draft.held?.has(part.id) ? "Description being written…" : part.purpose));
        if (!review && !wait) {
            const open = pressable(text("button", "Edit", "link map-drafting-edit"), null, edit(true));
            open.dataset.key = `draft edit ${part.id}`;
            open.setAttribute("aria-label", `Edit ${part.name}`);
            hint(open, `Edit ${part.name}'s name, caption and purpose`);
            purpose.append(" ", open);
        }
        body.append(purpose);
    }
    const item = own(draft.verdicts, part.id);
    if (review && item && editing.get(key) !== part.id) {
        const fix = pressable(text("button", "Edit", "btn small primary"), null, edit(true));
        fix.dataset.key = `draft fix ${part.id}`;
        fix.setAttribute("aria-label", `Edit ${part.name}`);
        hint(fix, "Write the purpose yourself: your words settle the flag, with no new check");
        const keep = pressable(text("button", "Keep this text", "btn small quiet"), null, () => actsNow(acts).keep(part.id));
        keep.dataset.key = `draft keep ${part.id}`;
        hint(keep, "Keep the purpose shown above, flag and all: the panel stops asking about it");
        const row = text("div", "", "map-drafting-choices");
        row.append(fix, keep);
        const rewrite = draft.groups.some((group) => group.redraft && !group.undone && group.state === "done" && group.parts.includes(part.id));
        const again = rewrite ? [text("p", "This is the rewritten text: the reviewer flagged the first one, then this.", "map-drafting-again")] : [];
        body.append(boxOf("review", `${part.name} needs review`, item.summary ?? item.why, !item.summary, ...again, row));
    }
    if (correcting(draft, part.id) && item?.flagged)
        body.append(boxOf("correcting", `Why ${part.name} is being corrected`, item.summary ?? item.why, !item.summary));
    const rewritten = own(draft.rewritten, part.id);
    if (rewritten && editing.get(key) !== part.id)
        body.append(rewrittenOf(part, rewritten, acts));
    if (!zone)
        body.append(tiersOf(part, acts), ...talksOf(part.id, doc));
    return body;
}
const correcting = (draft, id) => ["redrafting", "rechecking"].includes(partStage(draft, id)) && !draft.settled.includes(id);
function talksOf(id, doc) {
    const talks = talksTo(id, doc.links, (other) => [...doc.parts, ...doc.actors].find((each) => each.id === other)?.name ?? other);
    if (!talks.length)
        return [];
    const list = text("ul", "", "pr-list map-drafting-talks");
    list.append(...talks.map((talk) => {
        const row = text("li", "", "sheet-link");
        const line = text("div", "", "sheet-link-line");
        const arrow = text("span", talk.out ? "→" : "←", "sheet-link-dir");
        arrow.setAttribute("role", "img");
        arrow.setAttribute("aria-label", talk.out ? "to" : "from");
        line.append(arrow, text("span", talk.other, "sheet-link-text"));
        if (talk.kind)
            line.append(Object.assign(text("span", talk.kind, "sheet-link-kind"), { translate: false }));
        row.append(line);
        return row;
    }));
    return [text("h4", "Talks to", "sheet-fold-title"), list];
}
function tiersOf(part, acts) {
    const pick = text("div", "", "map-drafting-tiers");
    pick.setAttribute("role", "group");
    pick.setAttribute("aria-label", "Tier");
    pick.id = fieldId(part.id, "tier");
    for (const [tier, words] of tiers) {
        const choice = pressable(text("button", words, "btn small"), null, () => {
            const target = currentTarget(part);
            if ("tier" in target)
                acts.edit(target, "tier", tier, target.tier);
        });
        choice.setAttribute("aria-pressed", String(tier === part.tier));
        choice.dataset.tier = tier;
        hint(choice, tier === "core" ? "Core parts tell you when they change" : `Mark ${part.name} as ${words.toLowerCase()}`);
        pick.append(choice);
    }
    return pick;
}
export function failedOf(draft, doc, acts) {
    const nameOf = (id) => [...doc.parts, ...doc.zones].find((each) => each.id === id)?.name ?? id;
    return draft.groups.flatMap((group, at) => {
        if (group.undone || (group.state !== "writer-failed" && group.state !== "reviewer-failed"))
            return [];
        const row = text("div", "", "map-drafting-failed");
        row.dataset.key = `draft failed ${at}`;
        const what = group.state === "writer-failed" ? "Writing" : "Checking";
        const zones = group.zones.length ? `the ${group.zones.length === 1 ? "zone" : "zones"} ${listed(group.zones.map(nameOf))}` : null;
        const line = text("p", `${what} ${zones ?? listed(group.parts.map(nameOf))} failed: ${group.why ?? "no reason was given"}`, "map-scan-why");
        const retry = pressable(text("button", "Retry", "btn small"), null, () => actsNow(acts).retry(at));
        retry.dataset.key = `draft retry ${at}`;
        const again = group.state === "writer-failed" ? "Run the zones' writer again; the parts stay as they are" : "Check the zones again; their text stays as it is";
        hint(retry, zones ? again : "Run this group again; the other parts stay as they are");
        row.append(line, retry);
        const costs = estimateLine(group.estimate);
        if (costs)
            row.append(costs);
        return [row];
    });
}
function sectionOf(title, count, ...content) {
    const section = text("section", "", "pr-section");
    section.dataset.key = `draft section ${title}`;
    const head = text("div", "", "pr-section-head");
    head.append(text("h3", title, "pr-section-title"), text("span", count, "pr-count"));
    section.append(head, ...content);
    return section;
}
export function headOf(draft, doc, key, now, files = {}, bar = barOf(key)(draft.groups, files, now, draft.ms_per_part)) {
    const folder = draft.path.slice(0, draft.path.lastIndexOf("/")) || draft.path;
    const head = text("div", "", "pr-head");
    const status = text("p", "", "pr-meta");
    status.dataset.key = "draft status";
    const progress = text("span", draft.pause ?? draftProgress(draft, doc.parts.map((part) => part.id)), "map-drafting-progress");
    progress.dataset.key = "draft progress";
    status.append(progress);
    const took = draft.ready ? spentLine(draft.cost, "map-drafting-cost", "span") : null;
    if (took)
        status.append(took);
    const title = text("h2", folder.slice(folder.lastIndexOf("/") + 1) || folder, "pr-title");
    title.setAttribute("translate", "no");
    head.append(text("p", "Map draft", "pr-eyebrow"), title, status);
    if (draft.ready)
        bars.delete(key);
    return draft.pause ? [head] : [head, meterOf(bar, true)];
}
function headerOf(part, caption, where, draft) {
    const head = text("summary", "", "map-drafting-head");
    const line = text("span", "", "map-drafting-line");
    const title = where ? text("code", where, "map-drafting-name") : text("span", part.name, "map-drafting-name");
    title.setAttribute("translate", "no");
    line.append(title);
    if (needsReview(draft, part.id)) {
        const dot = text("span", "", "map-drafting-dot");
        dot.append(text("span", "●", "map-drafting-dot-mark"), text("span", "Needs review", "map-drafting-dot-words"));
        line.append(dot);
    }
    else if (own(draft.rewritten, part.id))
        line.append(text("span", "Rewritten after check", "map-drafting-tag"));
    const [state, words] = stageWords(draft, part);
    const inPlace = state !== "checked" && state !== "flagged";
    head.append(line, text("span", inPlace ? words : caption, "map-drafting-caption"), text("span", words, "visually-hidden map-drafting-state"));
    const item = own(draft.verdicts, part.id);
    const rewritten = own(draft.rewritten, part.id);
    const cut = (needsReview(draft, part.id) || correcting(draft, part.id)) && item?.flagged && !item.summary ? item.why : rewritten && !rewritten.summary ? rewritten.why : null;
    const why = cut ? `\n${cut}` : "";
    hint(head, `${part.name}: ${words}${why}\nOpen or close its purpose`);
    return head;
}
function partsOf(draft, doc, acts, key) {
    const of = zoneOf(doc);
    const shown = new Set();
    const at = opened.get(key) ?? new Set();
    opened.set(key, at);
    const first = [...doc.zones, ...doc.parts].find((each) => needsReview(draft, each.id));
    if (first && !firstOpened.has(key)) {
        firstOpened.add(key);
        at.add(first.id);
    }
    const item = (part, caption, where, zone) => {
        const each = text("li", "", `map-drafting-part${zone ? " map-drafting-zone" : ""}`);
        each.dataset.id = part.id;
        each.dataset.key = `draft ${zone ? "zone" : "part"} ${part.id}`;
        const details = text("details", "", "map-drafting-item");
        details.dataset.key = `draft item ${part.id}`;
        details.open = at.has(part.id);
        const body = bodyOf(part, partStage(draft, part.id), draft, doc, acts, key, zone);
        const fill = (target) => {
            if (zone || !last || target.querySelector(".week-list"))
                return;
            const commits = own(last.week?.parts, part.id)?.commits;
            if (commits?.length)
                target.append(text("h4", "This week", "sheet-fold-title"), weekList(last.state.project, commits));
        };
        if (details.open)
            fill(body);
        details.addEventListener("toggle", () => {
            if (details.open) {
                at.add(part.id);
                fill(body);
            }
            else
                at.delete(part.id);
        });
        const head = headerOf(part, caption, where, draft);
        head.addEventListener("click", () => pressed(key, part.id, !details.open));
        details.append(head, body);
        each.append(details);
        return each;
    };
    const partItem = (part) => {
        const stage = partStage(draft, part.id);
        const where = stage === "waiting" || stage === "writing" ? part.paths.join(", ") || part.id : null;
        return item(part, part.caption, where, false);
    };
    const items = doc.parts.flatMap((part) => {
        const zone = doc.zones.find((each) => each.id === of[part.id]);
        if (!zone)
            return [partItem(part)];
        if (shown.has(zone.id))
            return [];
        shown.add(zone.id);
        const inside = doc.parts.filter((each) => of[each.id] === zone.id);
        return [item(zone, `A zone of ${listed(inside.map((each) => each.name))}`, null, true), ...inside.map(partItem)];
    });
    const list = text("ul", "", "pr-list map-drafting-list");
    list.append(...items);
    const all = [...doc.zones, ...doc.parts];
    const review = all.filter((each) => needsReview(draft, each.id)).length;
    const rewritten = doc.parts.filter((part) => own(draft.rewritten, part.id)).length;
    const done = doc.parts.filter((part) => ["checked", "flagged"].includes(partStage(draft, part.id))).length;
    const count = [rewritten ? `${rewritten} rewritten` : "", review ? `${review} to review` : ""].filter(Boolean).join(" · ");
    return sectionOf("Parts", count || `${done} / ${doc.parts.length}`, list);
}
const problems = new Map();
const STOP_HINT = "Keep the written parts, or return to the scan if none are written";
export function startBuildStrip(resumeRuns) {
    const resume = element("build-resume");
    hint(resume, "Resume background runs in all projects");
    resume.onclick = resumeRuns;
    const chip = element("build-attention");
    hint(chip, "Show what needs your attention");
    chip.onclick = () => {
        showPanel(true)?.querySelector(".map-drafting-failed button")?.focus();
    };
    const details = element("build-details");
    details.onclick = () => showPanel(details.getAttribute("aria-expanded") === "false");
    hint(details, "Show or hide the progress");
    hint(element("build-stop"), STOP_HINT);
}
const started = new Map();
const invited = new Map();
const spendInvitation = (project) => {
    if (invited.has(project))
        invited.set(project, null);
};
export function finishBuild(project, saved) {
    stopBar();
    const read = document.getElementById("map-drafting-panel")?.hidden === false ? [...(reading.get(`draft ${project}`) ?? [])].at(-1) : undefined;
    forgetRows(`draft ${project}`);
    forgetBar(`draft ${project}`);
    problems.delete(project);
    invited.delete(project);
    const start = started.get(project);
    started.delete(project);
    if (saved?.save?.state === "appeared")
        return null;
    const ready = element("map-ready");
    const seconds = start === undefined ? null : Math.max(1, Math.round((performance.now() - start) / 1000));
    const duration = seconds === null ? "" : seconds < 60 ? ` · took ${seconds} s` : ` · took ${Math.round(seconds / 60)} min`;
    const cost = saved?.cost ?? last?.draft.cost;
    const line = text("span", `Map ready${duration}${cost ? " · " + cost.text : ""}`);
    line.setAttribute("role", "status");
    line.tabIndex = 0;
    hint(line, `${line.textContent}. ${cost ? costHover(cost) : "Your map is saved on this machine."}`);
    const dismiss = pressable(text("button", "×", "btn quiet small"), null, () => {
        ready.hidden = true;
        document.querySelector("#map-body .map-canvas")?.focus({ preventScroll: true });
    });
    dismiss.setAttribute("aria-label", "Dismiss map ready");
    ready.replaceChildren(line, hint(dismiss, "Dismiss the summary"));
    ready.hidden = false;
    return read ?? null;
}
export function keepDraftEditor(body) {
    const editor = body.querySelector(".map-ready-editor");
    if (editor)
        return true;
    const field = document.activeElement;
    const screen = body.querySelector(".map-drafting");
    if (!screen || !field?.matches("input, textarea") || !screen.contains(field))
        return false;
    const panel = field.closest(".map-drafting-panel");
    if (!panel)
        return false;
    screen.className = "map-ready-editor";
    panel.onkeydown = event => {
        if (event.key !== "Escape")
            return;
        event.stopPropagation();
        body.querySelector(".map-canvas")?.focus({ preventScroll: true });
    };
    panel.querySelector(".map-drafting-actions")?.remove();
    field.addEventListener("blur", () => screen.remove(), { once: true });
    return true;
}
function showPanel(open) {
    const panel = document.getElementById("map-drafting-panel");
    if (!panel)
        return null;
    panel.hidden = !open;
    element("build-details").setAttribute("aria-expanded", String(open));
    return panel;
}
function closePanel() {
    showPanel(false);
    element("build-details").focus({ preventScroll: true });
}
function paintStrip(bar) {
    const track = element("build-bar");
    track.setAttribute("value", (bar.fill * 100).toFixed(1));
    hint(track, bar.phase);
    const time = element("build-time");
    if (time.textContent !== bar.said)
        time.textContent = bar.said;
}
function statusWords(project, draft, doc) {
    const progress = draft.pause ?? draftProgress(draft, doc.parts.map(part => part.id));
    if (draft.pause || !stepsRun(draft.groups)) {
        spendInvitation(project);
        return progress;
    }
    if (!doc.parts.some(described))
        return progress;
    const at = invited.get(project);
    invited.set(project, at === undefined || at === progress ? progress : null);
    return invited.get(project) === null ? progress : "You can explore the map while the rest is written and checked";
}
function drawStrip({ project, runs }, draft, doc, acts, bar) {
    const strip = element("map-build");
    strip.hidden = false;
    const [full, short] = stripWords(draft, doc.parts);
    const progress = statusWords(project, draft, doc);
    const resume = element("build-resume");
    resume.hidden = !draft.pause;
    if (draft.pause)
        resume.textContent = resumeWords(runs);
    const status = element("build-status");
    status.classList.toggle("visually-hidden", !draft.pause);
    if (status.textContent !== progress)
        status.textContent = progress;
    element("build-count").textContent = full;
    element("build-short").textContent = short;
    paintStrip(bar);
    const failed = draft.groups.flatMap((g, i) => !g.undone && (g.state === "writer-failed" || g.state === "reviewer-failed") ? [i] : []);
    const save = draft.save?.state === "failed";
    const key = [...failed, ...(save ? ["save"] : [])].join(",");
    const stalled = !!key && !bar.running && !acts.saving;
    strip.classList.toggle("stalled", stalled || !!draft.pause);
    const chip = element("build-attention");
    chip.hidden = !key;
    const why = save ? "your map was not saved" : `${failed.length} group${failed.length === 1 ? "" : "s"} failed`;
    const count = failed.length + Number(save);
    const message = stalled ? `Waiting for you · ${why}` : `${count} ${count === 1 ? "needs" : "need"} you`;
    if (chip.textContent !== message) {
        chip.textContent = message;
        hint(chip, `${message}. Show what needs your attention`);
    }
    const notice = element("build-notice");
    const seen = problems.get(project) ?? { announced: new Set(), opened: new Set() };
    problems.set(project, seen);
    if (!key)
        notice.textContent = "";
    else if (!seen.announced.has(key)) {
        seen.announced.add(key);
        notice.replaceChildren(message);
    }
    if (stalled && !seen.opened.has(key)) {
        seen.opened.add(key);
        if (element("build-details").getAttribute("aria-expanded") === "false") {
            showPanel(true)?.querySelector(".map-drafting-failed")?.scrollIntoView({ block: "nearest" });
        }
    }
    const stop = element("build-stop");
    stop.textContent = acts.stopping ? "Stopping…" : "Stop";
    stop.onclick = () => {
        if (!isUnavailable(stop))
            acts.stop();
    };
    const reason = draft.save ? "It has ended. Only the save remains." : acts.stopping ? STOP_HINT : null;
    availability(stop, STOP_HINT, reason);
}
function saveStatus(draft, acts) {
    const save = draft.save;
    const saveBox = text("div", "", "map-drafting-save");
    saveBox.dataset.key = "draft save";
    const status = text("p", "", "map-scan-why");
    status.dataset.key = "draft save status";
    status.setAttribute("role", "status");
    const saving = acts.saving || save?.state === "saving";
    if (saving)
        status.textContent = "Saving your map…";
    else if (save?.state === "failed")
        status.textContent = `Could not save your map. ${save.why}`;
    saveBox.append(status);
    if (save?.state === "failed") {
        const retry = pressable(text("button", "Retry", "btn small"), null, () => {
            if (!isUnavailable(retry))
                actsNow(acts).retrySave();
        });
        retry.type = "button";
        retry.dataset.key = "draft retry save";
        availability(retry, "Try saving your map again", saving ? "Saving your map…" : null);
        saveBox.classList.add("map-drafting-failed");
        saveBox.append(retry);
    }
    return saveBox;
}
function panelOf(draft, doc, acts, project, now, files, bar) {
    const key = `draft ${project}`;
    const panel = text("aside", "", "map-scan-panel map-drafting-panel glass");
    panel.id = "map-drafting-panel";
    panel.hidden = true;
    panel.onkeydown = event => {
        if (event.key !== "Escape")
            return;
        event.stopPropagation();
        event.preventDefault();
        closePanel();
    };
    panel.append(closeButton("Close the progress", closePanel, "small build-close"));
    panel.setAttribute("aria-label", "Map draft");
    panel.append(...headOf(draft, doc, key, now, files, bar), buildWeekLine());
    const save = draft.save;
    panel.append(saveStatus(draft, acts));
    const failed = failedOf(draft, doc, acts);
    if (failed.length)
        panel.append(sectionOf("Needs you", String(failed.length), ...failed));
    panel.append(partsOf(draft, doc, acts, key));
    if (draft.not_written.length) {
        const at = opened.get(key) ?? new Set();
        opened.set(key, at);
        const left = text("details", "", "map-drafting-left");
        left.dataset.key = "draft left out";
        left.open = at.has(leftOut);
        left.addEventListener("toggle", () => (left.open ? at.add(leftOut) : at.delete(leftOut)));
        const head = text("summary", "", "map-drafting-head");
        head.append(text("span", `Left out rather than guessed · ${draft.not_written.length}`, "map-drafting-line"));
        hint(head, "What the writers did not write because they could not ground it in the code they read");
        const list = text("ul", "", "map-drafting-cites");
        list.append(...draft.not_written.map((item) => text("li", `${item.what}: ${item.why}`)));
        left.append(head, list);
        panel.append(left);
    }
    if (!save || acts.note)
        panel.append(actionsOf(acts, !save));
    return panel;
}
function actionsOf(acts, building) {
    const actions = text("div", "", "map-drafting-actions");
    actions.dataset.key = "draft actions";
    actions.setAttribute("role", "group");
    actions.setAttribute("aria-label", "Map draft actions");
    if (building) {
        const stop = pressable(text("button", acts.stopping ? "Stopping…" : "Stop", "btn"), null, () => {
            if (!isUnavailable(stop))
                actsNow(acts).stop();
        });
        stop.dataset.key = "draft stop";
        availability(stop, STOP_HINT, acts.stopping ? STOP_HINT : null);
        actions.append(stop);
    }
    if (acts.note) {
        const note = text("p", `That did not go through: ${acts.note}`, "map-scan-why map-drafting-note");
        note.id = "map-drafting-note";
        note.dataset.key = "draft note";
        note.setAttribute("role", "status");
        actions.append(note);
    }
    return actions;
}
export const replaceAsked = (problem) => confirmed({
    heading: "Replace system-map.json?",
    lost: `The system-map.json in your checkout does not read: ${problem}. Writing the map replaces it, and what it holds now is lost unless git has it.`,
    verb: "Replace it",
});
function sayDraft(screen) {
    for (const field of screen.querySelectorAll(".map-drafting-part :is(input, textarea)")) {
        if (field !== document.activeElement)
            field.value = field.defaultValue;
    }
}
export function drawDraft(body, state, source, acts, files) {
    const draft = shownDraft(source, state);
    const doc = parseMap(draft.map);
    if (!doc.ok)
        return null;
    const key = `draft ${state.project}`;
    const drawn = body.firstElementChild;
    const kept = drawn?.querySelector(".map-canvas") ?? null;
    const canvas = plateCanvas(body, doc, kept, (part) => plateOf(part, draft), (zone) => frameHead(zone, draft), draft.layout);
    const week = readWeek(state, draft.map, () => {
        if (body.firstElementChild?.getAttribute("data-key") === key)
            redraw();
    });
    last = { body, state, draft: source, acts, files, week };
    const now = performance.now();
    const bar = barOf(key)(draft.groups, files, now, draft.ms_per_part);
    if (draft.save?.state === "failed" && !acts.saving)
        bar.phase = "Not saved";
    const panel = panelOf(draft, doc, acts, state.project, now, files, bar);
    if (drawn instanceof HTMLElement && drawn.classList.contains("map-drafting") && drawn.dataset.key === key && body.childElementCount === 1) {
        const [world, next] = [kept?.querySelector(".map-world"), canvas.querySelector(".map-world")];
        if (kept && kept.dataset.parts === canvas.dataset.parts && world && next) {
            const slots = world.querySelectorAll(".plate-chips");
            next.querySelectorAll(".plate-chips").forEach((slot, i) => slots[i] && slot.replaceWith(held(slots[i])));
            patch(world, [...next.childNodes]);
        }
        else if (kept)
            showWorld(kept, canvas);
        const side = drawn.querySelector(".map-drafting-panel");
        if (side)
            patch(side, [...panel.childNodes]);
    }
    else {
        spendInvitation(state.project);
        const screen = text("div", "", "map-scan map-drafting");
        screen.dataset.key = key;
        if (kept)
            showWorld(kept, canvas);
        element("build-details").setAttribute("aria-expanded", "false");
        screen.append(kept ?? canvas, panel);
        body.replaceChildren(screen);
    }
    drawStrip(state, draft, doc, acts, bar);
    drawWeekHead(doc.parts, week, state.next, () => "Read it in the panel", (part) => toCard(part.id));
    if (week)
        paintBuildWeek(body, week);
    sayDraft(body);
    if (!draft.pause && stepsRun(draft.groups))
        tick ??= setInterval(moveBar, 500);
    else
        stopBar();
    return firstSurface("draft", state.project, draft.map, doc, kept ?? canvas);
}
