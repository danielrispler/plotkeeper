import { confirmed, drawWithStatus, failure, hint, invoke, pressable, promptBox, sayAction, text } from "./dom.js";
import { currentMap, onDraw, reloadMap, resumeRuns, showsNow, syncSide } from "./map.js";
import { resumeWords } from "./map-model.js";
import { costHover, spentLine } from "./run-cost.js";
import { copyOverturn, overturnReport } from "./ratify.js";
const cancelRunning = { heading: "Cancel this run?", lost: "The run stops, and its worktree and the changes it made there are removed.", verb: "Cancel run" };
const kindWords = { "back-law": "Back a law", "micro-world": "Micro-world", "map-review": "Map text review", "first-map": "First map", "law-draft": "Law draft" };
const clock = (at) => {
    const time = new Date(at);
    return `${String(time.getHours()).padStart(2, "0")}:${String(time.getMinutes()).padStart(2, "0")}`;
};
export function runRows(runs) {
    const list = runs?.runs ?? [];
    const next = list.find((run) => run.state === "queued")?.id;
    return list.map((run) => {
        const waits = runs?.paused && run.held !== false ? "Queued, paused" : run.id === next ? "Queued, next" : "Queued";
        const note = run.state === "ended" ? (run.line ?? "Ended") : run.state === "running" ? `Running since ${clock(run.at)}` : waits;
        return { id: run.id, state: run.state, title: kindWords[run.kind] ?? run.kind, note, warning: run.warning ?? null, action: run.state === "ended" ? "Dismiss" : "Cancel", denials: run.denials ?? [], prompt: run.prompt ?? null, cost: run.state === "ended" ? (run.cost ?? null) : null };
    });
}
const button = (words, title, click) => {
    const node = pressable(text("button", words, "btn quiet"), null);
    hint(node, title);
    node.addEventListener("click", click);
    return node;
};
function noteNodes(note) {
    const line = text("p", note.line, "run-copied");
    if (note.manual === null)
        return [line];
    const area = promptBox(note.manual);
    return [line, area];
}
function rowNode(row, act, note) {
    const node = text("div", "", "run-row");
    node.dataset.run = row.id;
    node.dataset.state = row.state;
    const actions = text("span", "", "run-actions");
    node.append(text("span", row.title, "run-title"), text("span", row.note, "run-note"));
    const spent = spentLine(row.cost);
    if (spent)
        node.append(spent);
    if (row.warning !== null)
        node.append(text("p", row.warning, "run-warning"));
    if (row.denials.length) {
        const denied = text("ul", "", "run-denials");
        denied.append(...row.denials.map((denial) => text("li", denial)));
        node.append(denied);
    }
    let shown = [];
    const show = (made) => {
        shown.forEach((each) => node.removeChild(each));
        shown = noteNodes(made);
        node.append(...shown);
    };
    const prompt = row.prompt;
    if (prompt !== null) {
        const copy = button("Copy prompt", "Copy this run's prompt, to paste into your own agent", async () => {
            copy.disabled = true;
            const made = { id: row.id, ...overturnReport(await act.copy(prompt), prompt) };
            copy.disabled = false;
            show(made);
            sayAction(made.line);
            act.noted?.(made);
        });
        actions.append(copy);
    }
    const title = row.state === "ended" ? "Remove this run from the list" : row.state === "running" ? "Stop this run and remove what it made" : "Take this run out of the queue";
    const cancel = button(row.action, title, async () => {
        if (row.state === "running" && !(await act.confirm(cancelRunning)))
            return;
        cancel.disabled = true;
        await act.cancel(row.id);
        cancel.disabled = false;
    });
    actions.append(cancel);
    node.append(actions);
    if (note?.id === row.id)
        show(note);
    return node;
}
const pauseWords = (runs) => (runs?.paused == null ? "" : `Background runs are paused. ${runs.paused}.`);
function totalHint(total) {
    if (!total)
        return null;
    const node = text("span", "7-day cost", "run-cost runs-total");
    node.setAttribute("tabindex", "0");
    return hint(node, `Last 7 days, all projects: ${total.text}. ${costHover(total)}`);
}
export function runsNodes(runs, act, note = null, closed = new Set()) {
    const rows = runRows(runs);
    const paused = runs?.paused ?? null;
    if (paused === null && rows.every((row) => closed.has(row.id)))
        return [];
    const head = text("div", "", "runs-head");
    head.append(text("h3", "Background runs", "side-title"));
    const total = totalHint(runs?.total);
    if (total)
        head.append(total);
    if (act.close && paused === null) {
        const close = act.close;
        const x = button("×", "Close: dismisses the ended runs; it comes back with the next run", () => close(rows));
        x.classList.add("runs-close");
        x.setAttribute("aria-label", "Close");
        head.append(x);
    }
    const nodes = [head];
    if (paused !== null) {
        const indicator = text("p", "", "runs-paused");
        indicator.append(text("span", pauseWords(runs)), button(resumeWords(runs), "Resume background runs in all projects", act.resume));
        nodes.push(indicator);
    }
    return [...nodes, ...rows.map((row) => rowNode(row, act, note))];
}
export function paintRuns(box, runs, act, note = null, closed = new Set()) {
    const nodes = runsNodes(runs, act, note, closed);
    if (nodes.length)
        drawWithStatus(box, nodes, pauseWords(runs));
    else
        box.replaceChildren();
}
let copied = null;
let closed = new Set();
const acts = {
    cancel: (id) => invoke("run_cancel", { id }).then(reloadMap).catch(failure("run_cancel", "error")),
    confirm: confirmed,
    resume: resumeRuns,
    copy: (prompt) => copyOverturn(prompt, navigator.clipboard?.writeText?.bind(navigator.clipboard)),
    noted: (note) => (copied = note),
    close: (rows) => {
        closed = new Set([...closed, ...rows.map((row) => row.id)]);
        const view = currentMap();
        if (view)
            paint(view);
        const ended = rows.filter((row) => row.state === "ended");
        void Promise.all(ended.map((row) => invoke("run_cancel", { id: row.id }))).then(reloadMap).catch(failure("run_cancel", "error"));
    },
};
function paint(view) {
    paintRuns(view.slots.runs, showsNow(view) ? view.state.runs : null, acts, copied, closed);
    syncSide(view.slots);
}
export const startMapRuns = () => onDraw(paint);
