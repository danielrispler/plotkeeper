import { failure, hint, hintOf, invoke, pressable, promptBox, sayAction, text } from "./dom.js";
import { currentMap } from "./map.js";
import { openDrawer } from "./map-drawer.js";
import { copyOverturn, decideWith, detailLines, evidenceLine, mapCheckLine, mapLooseningLine, noteFor, overturnPrompt, overturnReport, reviewLine, rowLoosenings, siteDrawer, sitesDrawer } from "./ratify.js";
import { estimateLine, spentLine } from "./run-cost.js";
import { logStop } from "./stop-rules.js";
export const branchOf = (pr) => currentMap()?.state.ready?.find((ready) => ready.number === pr)?.branch || null;
let last = null;
async function overturnOut(project, item) {
    const prompt = overturnPrompt(item, branchOf(item.pr));
    const outcome = await copyOverturn(prompt, navigator.clipboard?.writeText?.bind(navigator.clipboard));
    return { project, pr: item.pr, kind: item.kind, id: item.id, ...overturnReport(outcome, prompt) };
}
export function overturnNote(project, holds) {
    const shown = noteFor(last, project, holds);
    if (!shown)
        return null;
    const note = text("div", "", "ratify-note");
    note.append(text("p", shown.line, "ratify-copied"));
    const manual = shown.manual;
    if (manual === null)
        return note;
    const area = promptBox(manual);
    const copy = pressable(text("button", "Copy", "btn quiet ratify-copy"), null);
    hint(copy, "Copy the prompt to paste into your agent");
    copy.addEventListener("click", () => {
        area.select();
        if (document.execCommand("copy"))
            copy.textContent = "Copied";
    });
    note.append(area, copy);
    return note;
}
export function ratifyDetail(row) {
    const lines = detailLines(row.detail);
    if (!lines.length)
        return null;
    const list = text("dl", "", "ratify-detail");
    for (const line of lines) {
        const said = text("dd", "");
        if (line.code)
            said.translate = false;
        const side = (label, words, tag) => {
            const each = text("p", "", `ratify-${tag === "del" ? "was" : "now"}`);
            each.append(text("span", label, "ratify-side"), text(tag, words || "none"));
            said.append(each);
        };
        if (line.before !== null)
            side("Was", line.before, "del");
        if (line.after !== null)
            side("Now", line.after, "ins");
        list.append(text("dt", line.label), said);
    }
    return list;
}
export function ratifyEvidence(project, row) {
    const said = evidenceLine(row.evidence);
    const evidence = row.evidence;
    const first = evidence?.sites[0];
    if (!said || !evidence || !first)
        return null;
    const openSite = (site) => invoke("ratify_site", { project, head: evidence.head, file: site.file, line: site.line ?? null })
        .then((found) => openDrawer(siteDrawer(found, evidence.head)))
        .catch(failure("ratify_site"));
    const line = text("p", "", "ratify-evidence");
    const site = pressable(text("button", said.site, "btn quiet ratify-site"), null, () => void openSite(first));
    site.translate = false;
    hint(site, "Show this import's code as the PR's head holds it");
    line.append(text("span", "Import", "ratify-side"), site);
    if (said.more) {
        const more = pressable(text("button", said.more, "btn quiet ratify-more"), null, () => openDrawer(sitesDrawer(row, openSite)));
        hint(more, "List every import behind this link");
        line.append(more);
    }
    return line;
}
export function ratifyActions(project, item, done) {
    const box = text("span", "", "ratify-actions");
    const decide = (state) => {
        box.querySelectorAll("button").forEach((button) => (button.disabled = true));
        decideWith(state === "overturned", () => overturnOut(project, item), async () => void (await invoke("ratify_set", { project, pr: item.pr, kind: item.kind, id: item.id, state, text: item.text })))
            .then((overturned) => {
            logStop("ratify", project, item.pr);
            if (overturned) {
                last = overturned;
                sayAction(overturned.line);
            }
            done(state);
        })
            .catch((e) => {
            box.querySelectorAll("button").forEach((button) => (button.disabled = false));
            failure("ratify_set")(e);
        });
    };
    const accept = pressable(text("button", "Accept", "btn quiet ratify-accept"), null);
    hint(accept, "Record that you have looked at this and it stands; nothing waits on it");
    accept.addEventListener("click", () => decide("accepted"));
    const overturn = pressable(text("button", "Overturn", "btn quiet ratify-overturn"), null);
    hint(overturn, "Undo it: copies a prompt that quotes it, to paste into your agent");
    overturn.addEventListener("click", () => decide("overturned"));
    box.append(accept, overturn);
    return box;
}
export function ratifyHead(lines, loosenings) {
    const line = mapLooseningLine(loosenings);
    if (!lines.length && !line)
        return null;
    const head = text("div", "", "ratify-head");
    head.append(...lines);
    if (line) {
        const note = text("p", line, "ratify-loosening");
        note.translate = false;
        head.append(note);
    }
    return head;
}
export function looseningMark(loosenings, row) {
    const problems = rowLoosenings(loosenings, row);
    if (!problems.length)
        return null;
    const wrap = text("p", "", "brief-quiet brief-unconfirmed");
    const mark = pressable(text("button", "made the check pass", "btn quiet brief-why-mark"), null);
    mark.dataset.key = `loosening:${row.pr}:${row.kind}:${row.id}`;
    hint(mark, problems.join("\n"));
    const tip = hintOf(mark);
    if (tip) {
        tip.translate = false;
        mark.popoverTargetElement = tip;
        mark.popoverTargetAction = "show";
    }
    wrap.append(mark);
    return wrap;
}
const openChecks = new Set();
export function mapCheckNode(key, problems) {
    const line = mapCheckLine(problems);
    if (!line)
        return null;
    const node = text("details", "", "ratify-check");
    node.open = openChecks.has(key);
    node.addEventListener("toggle", () => (node.open ? openChecks.add(key) : openChecks.delete(key)));
    const list = text("ul", "", "ratify-problems");
    for (const problem of problems) {
        const each = text("li", problem);
        each.translate = false;
        list.append(each);
    }
    const summary = text("summary", line);
    hint(summary, "List what system-map check finds wrong at this PR's head");
    node.append(summary, list);
    return node;
}
let lit = null;
export const unlightMarks = () => {
    for (const node of lit?.marks ?? [])
        node.classList.remove("ratify-lit");
    lit = null;
};
export function lightsMark(row, mark, canvas) {
    row.dataset.mark = mark;
    const on = () => {
        unlightMarks();
        const marks = [...(canvas()?.querySelectorAll(`[data-mark="${mark.replaceAll('"', '\\"')}"]`) ?? [])];
        for (const node of marks)
            node.classList.add("ratify-lit");
        lit = { row, marks };
    };
    const off = () => {
        if (lit?.row === row)
            unlightMarks();
    };
    row.addEventListener("pointerenter", on);
    row.addEventListener("focusin", on);
    row.addEventListener("pointerleave", off);
    row.addEventListener("focusout", off);
}
export function mapReviewNode(review, start) {
    const said = reviewLine(review);
    if (!said)
        return null;
    const node = text("p", "", "ratify-review");
    if (said.line)
        node.append(text("span", said.line));
    const took = spentLine(review?.cost, "ratify-review-cost", "span");
    if (took)
        node.append(took);
    if (said.start) {
        const button = pressable(text("button", said.start, "btn quiet ratify-review-start"), null);
        hint(button, "Check this PR's changed map text against its code, reading only; nothing waits on it");
        button.addEventListener("click", () => {
            button.disabled = true;
            start().catch((e) => {
                button.disabled = false;
                failure("map_review_start")(e);
            });
        });
        node.append(button);
        const costs = estimateLine(review?.estimate, "ratify-review-cost", "span");
        if (costs)
            node.append(costs);
    }
    return node;
}
