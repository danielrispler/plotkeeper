// The Map view's background runs (spec danielrispler/plotkeeper#378, ticket #390): the project's queue beside the map, a running run and Cancel,
// how an ended run ended, and one indicator while a login or limit failure pauses every queue. A run is a headless agent the server starts
// on Daniel's click (`server/src/runner.rs`), never a session; no module starts one yet. A run that failed, or finished with tool calls
// denied, offers its prompt to copy into his own agent, as an overturn does (`ratify.ts`). A run on a Claude Code the sandbox gate has not
// passed on shows that warning under its note in every state (#774); one it failed never makes a row, as the server refuses the run (#1291).

import { confirmed, drawWithStatus, failure, hint, invoke, pressable, promptBox, sayAction, text, type Confirm } from "./dom.js";
import { currentMap, onDraw, reloadMap, resumeRuns, showsNow, syncSide, type MapView } from "./map.js";
import { resumeWords } from "./map-model.js";
import { costHover, spentLine } from "./run-cost.js";
import { copyOverturn, overturnReport } from "./ratify.js";
import type { Figure, RunView, Runs } from "./types.js";
import { removedLine } from "./words.js";

export type RunRow = { id: string; state: RunView["state"]; title: string; note: string; warning: string | null; removed?: string | null; action: "Cancel" | "Dismiss"; denials: string[]; prompt: string | null; cost: Figure | null };
/** What a copy left to show under its run's row: the line, and for a clipboard that refused, the prompt to copy by hand. */
export type CopyNote = { id: string; line: string; manual: string | null };
/**
 * What the rows' buttons do: `cancel` stops a queued or running run and removes an ended one, and settles when the server has answered;
 * `confirm` asks before a running run's Cancel (#459) and resolves true when confirmed; `noted` is told what a copy left to show, to keep
 * it across a redraw.
 */
export type RunActs = {
  cancel: (id: string) => unknown;
  confirm: (ask: Confirm) => Promise<boolean>;
  resume: () => void;
  copy: (prompt: string) => Promise<"copied" | "manual">;
  noted?: (note: CopyNote) => void;
  /** The area's ×: dismisses the ended runs and hides the area until a run it did not show arrives. Gets every row shown. */
  close?: (rows: RunRow[]) => void;
};
// The question before a running run's Cancel: a queued run made nothing yet and an ended one was cleaned up, so they leave at once.
const cancelRunning: Confirm = { heading: "Cancel this run?", lost: "The run stops, and its worktree and the changes it made there are removed.", verb: "Cancel run" };

const kindWords: Record<RunView["kind"], string> = { "back-law": "Back a law", "micro-world": "Micro-world", "map-review": "Map text review", "first-map": "First map", "law-draft": "Law draft" };
const clock = (at: number) => {
  const time = new Date(at);
  return `${String(time.getHours()).padStart(2, "0")}:${String(time.getMinutes()).padStart(2, "0")}`;
};

/** The project's runs as rows, in the order the server lists them, which is the order they were asked for. */
export function runRows(runs: Runs | null | undefined): RunRow[] {
  const list = runs?.runs ?? [];
  const next = list.find((run) => run.state === "queued")?.id;
  return list.map((run) => {
    const waits = runs?.paused && run.held !== false ? "Queued, paused" : run.id === next ? "Queued, next" : "Queued";
    const note = run.state === "ended" ? (run.line ?? "Ended") : run.state === "running" ? `Running since ${clock(run.at)}` : waits;
    return { id: run.id, state: run.state, title: kindWords[run.kind] ?? run.kind, note, warning: run.warning ?? null, ...(run.removed?.length && { removed: removedLine(run.removed) }), action: run.state === "ended" ? "Dismiss" : "Cancel", denials: run.denials ?? [], prompt: run.prompt ?? null, cost: run.state === "ended" ? (run.cost ?? null) : null };
  });
}

const button = (words: string, title: string, click: () => unknown) => {
  const node = pressable(text("button", words, "btn quiet"), null);
  hint(node, title);
  node.addEventListener("click", click);
  return node;
};

// The note of a copy: its line, and the prompt in a box when it has to be copied by hand. The line is drawn again with the runs, so it is
// not live: the click says it (`sayAction`, #465).
function noteNodes(note: Pick<CopyNote, "line" | "manual">): HTMLElement[] {
  const line = text("p", note.line, "run-copied");
  if (note.manual === null) return [line];
  const area = promptBox(note.manual);
  return [line, area];
}

function rowNode(row: RunRow, act: RunActs, note: CopyNote | null): HTMLElement {
  const node = text("div", "", "run-row");
  node.dataset.run = row.id;
  node.dataset.state = row.state;
  const actions = text("span", "", "run-actions");
  node.append(text("span", row.title, "run-title"), text("span", row.note, "run-note"));
  const spent = spentLine(row.cost);
  if (spent) node.append(spent);
  if (row.removed) node.append(text("p", row.removed, "removed-line"));
  // A warning is part of the row in every state, drawn anew with it, so it is plain text and never live (#774).
  if (row.warning !== null) node.append(text("p", row.warning, "run-warning"));
  if (row.denials.length) {
    const denied = text("ul", "", "run-denials");
    denied.append(...row.denials.map((denial) => text("li", denial)));
    node.append(denied);
  }
  // What the last copy left under this row; a new copy replaces it.
  let shown: HTMLElement[] = [];
  const show = (made: Pick<CopyNote, "line" | "manual">) => {
    shown.forEach((each) => node.removeChild(each));
    shown = noteNodes(made);
    node.append(...shown);
  };
  const prompt = row.prompt;
  if (prompt !== null) {
    // The copy starts inside the click, so the browser lets it reach the clipboard. The button waits for it, so two clicks leave one note.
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
  // The button waits for the server's answer: a second click asks nothing twice, and a Cancel the server refused can be tried again.
  const cancel = button(row.action, title, async () => {
    if (row.state === "running" && !(await act.confirm(cancelRunning))) return;
    cancel.disabled = true;
    await act.cancel(row.id);
    cancel.disabled = false;
  });
  actions.append(cancel);
  node.append(actions);
  if (note?.id === row.id) show(note);
  return node;
}

// What the runs area's status region says, and its indicator shows: the pause, if any (#465).
const pauseWords = (runs: Runs | null | undefined) => (runs?.paused == null ? "" : `Background runs are paused. ${runs.paused}.`);

/** The 7-day total as a quiet "7-day cost" in the title's line, its figure in the hover: there to look up, not pushed at Daniel. */
function totalHint(total: Figure | null | undefined): HTMLElement | null {
  if (!total) return null;
  const node = text("span", "7-day cost", "run-cost runs-total");
  node.setAttribute("tabindex", "0");
  return hint(node, `Last 7 days, all projects: ${total.text}. ${costHover(total)}`);
}

/**
 * What the runs area holds: nothing with no run and no pause, whatever the 7-day total, and nothing after its × while every run was shown
 * before it (`closed`); else its head (title, the total's hint, the ×), the pause's one indicator with Resume, and a row per run. `note`
 * is what the last copy left, drawn under its run's row.
 */
export function runsNodes(runs: Runs | null | undefined, act: RunActs, note: CopyNote | null = null, closed: ReadonlySet<string> = new Set()): HTMLElement[] {
  const rows = runRows(runs);
  const paused = runs?.paused ?? null;
  if (paused === null && rows.every((row) => closed.has(row.id))) return [];
  const head = text("div", "", "runs-head");
  head.append(text("h3", "Background runs", "side-title"));
  const total = totalHint(runs?.total);
  if (total) head.append(total);
  // The × leaves the area to Esc's layers alone, so its hint names no key. A pause keeps the area open, so it has no × then.
  if (act.close && paused === null) {
    const close = act.close;
    const x = button("×", "Close: dismisses the ended runs; it comes back with the next run", () => close(rows));
    x.classList.add("runs-close");
    x.setAttribute("aria-label", "Close");
    head.append(x);
  }
  const nodes: HTMLElement[] = [head];
  if (paused !== null) {
    const indicator = text("p", "", "runs-paused");
    indicator.append(text("span", pauseWords(runs)), button(resumeWords(runs), "Resume background runs in all projects", act.resume));
    nodes.push(indicator);
  }
  return [...nodes, ...rows.map((row) => rowNode(row, act, note))];
}

/**
 * Draws the runs area into `box`. While it holds anything, its one status region stays in it across draws, so the pause is said when it
 * starts and not again at each draw (#465); with nothing to show the box is empty, so the side area can hide, and the region comes back
 * empty with the next runs.
 */
export function paintRuns(box: HTMLElement, runs: Runs | null | undefined, act: RunActs, note: CopyNote | null = null, closed: ReadonlySet<string> = new Set()) {
  const nodes = runsNodes(runs, act, note, closed);
  if (nodes.length) drawWithStatus(box, nodes, pauseWords(runs));
  else box.replaceChildren();
}

// What the last copy left, kept so the row shows it again when the map is drawn anew; a run's id is never reused, so it shows only there.
let copied: CopyNote | null = null;
// The runs shown at each press of the area's ×: it stays hidden until a run not among them arrives. In memory, so a reload shows it again.
let closed: ReadonlySet<string> = new Set();

// The server tells the page when a run starts or ends (`map-landed`); a click's own change is read back at once. A Cancel the server
// refuses is an action Daniel asked for that failed, so it shows in the notice line.
const acts: RunActs = {
  cancel: (id) => invoke("run_cancel", { id }).then(reloadMap).catch(failure("run_cancel", "error")),
  confirm: confirmed,
  resume: resumeRuns,
  copy: (prompt) => copyOverturn(prompt, navigator.clipboard?.writeText?.bind(navigator.clipboard)),
  noted: (note) => (copied = note),
  // The × hides the area at once: a map state the cancels leave unchanged is not drawn again, and a refused cancel still closes it.
  close: (rows) => {
    closed = new Set([...closed, ...rows.map((row) => row.id)]);
    const view = currentMap();
    if (view) paint(view);
    const ended = rows.filter((row) => row.state === "ended");
    void Promise.all(ended.map((row) => invoke("run_cancel", { id: row.id }))).then(reloadMap).catch(failure("run_cancel", "error"));
  },
};

function paint(view: MapView) {
  // A past commit's map is read-only and shows no runs; Timeline mode shows only its session's moment (#1087).
  paintRuns(view.slots.runs, showsNow(view) ? view.state.runs : null, acts, copied, closed);
  syncSide(view.slots);
}

/** Hooks the runs list into the map's draws. */
export const startMapRuns = () => onDraw(paint);
