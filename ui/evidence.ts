// The evidence line (danielrispler/plotkeeper#113): under a turn's Headline, what the hooks and git recorded for the turn, with
// no model in it. The top level counts the turn's files and each check's final result; a click opens it, in place, to the
// files with their line counts, and each check with its status. A failed check's row opens its exit code
// and the tail of its output. Opening changes only the nodes it opens: the open state is kept by key, so a redraw of the rail
// draws the line open again.

import { code, failure, glyphOnly, hint, invoke, keyed, messageOf, pressable, scrollingPre, statusRegion, text } from "./dom.js";
import { askAnchor, hunkText } from "./ask.js";
import { diffRequest } from "./diff.js";
import type { Capabilities, CheckOutput, Hunk, Session, Turn, TurnCheck, TurnFile } from "./types.js";
import { HOVERS } from "./hovers.js";
import { pathLink } from "./editor-link.js";
import { samePath } from "./paths.js";
import { studio } from "./state.js";
import { NOT_KEPT, plural } from "./words.js";

type Facts = Pick<Turn, "files" | "checks">;
// The session a line is drawn for: its id, and its project, whose checkout a file opens from.
type At = Pick<Session, "id" | "project">;
type Ended = { ended_at: Turn["ended_at"] };
export type EvidenceRow = { kind: "file" | "check" | "merged"; label: string; call?: string; agent?: string | null; file?: TurnFile };

const mergedLabel = (n: number) => `+${n} merged`;

// A check's name: its suite, and its worktree's folder name when it ran outside the session's own worktree.
const named = (c: TurnCheck) => {
  const tree = c.worktree.replace(/\/+$/, "").split("/").pop();
  return c.foreign && tree ? `${c.suite} in ${tree}` : c.suite;
};

// A check is listed once it has ended: a running one is not passed, failed or ran.
const ended = (c: TurnCheck) => c.status !== "running";

/**
 * The top level: "3 files · +2 merged · 2 checks passed". A check's status is its last run's, so only one that ended failed is named;
 * one that only "ran" is counted apart.
 * `words` gives a failed check's name in plain words once it is known (`failed_check_name`); until then, and for a check it does
 * not know, the check is named by its suite.
 */
export function evidenceLine({ files, checks: all }: Facts, words: (check: TurnCheck) => string | undefined = () => undefined): string {
  const checks = all.filter(ended);
  const count = (status: TurnCheck["status"]) => checks.filter((c) => c.status === status).length;
  const [passed, ran] = [count("passed"), count("ran")];
  return [
    ...(files?.files.length ? [plural(files.files.length, "file")] : []),
    ...(files?.merged ? [mergedLabel(files.merged)] : []),
    ...(passed ? [`${plural(passed, "check")} passed`] : []),
    ...(ran ? [`${plural(ran, "check")} ran`] : []),
    ...checks.filter((c) => c.status === "failed").map((c) => `✗ ${words(c) ?? `${named(c)} failed`}`),
  ].join(" · ");
}

/** Whether the turn has an evidence line: its agent reports trees (agy's does not), and it has files or checks. */
export const hasEvidence = (turn: Facts, capabilities: Pick<Capabilities, "turn_trees">): boolean =>
  capabilities.turn_trees && (turn.files?.files.length ?? 0) + (turn.files?.merged ?? 0) + turn.checks.filter(ended).length > 0;

/** The opened list: each file with its agent, and each check with its status. */
export function evidenceRows({ files, checks: all }: Facts): EvidenceRow[] {
  const checks = all.filter(ended);
  const counts = (added: number | null, removed: number | null) => (added === null || removed === null ? "" : ` +${added} −${removed}`);
  return [
    ...(files?.files ?? []).map((f): EvidenceRow => ({ kind: "file", label: `${f.from ? `${f.from} → ` : ""}${f.path}${counts(f.added, f.removed)}`, agent: f.agent, file: f })),
    ...(files?.merged ? [{ kind: "merged", label: mergedLabel(files.merged) } as EvidenceRow] : []),
    ...checks.map((c): EvidenceRow => {
      const after = c.retries ? ` after ${`${c.retries} ${c.retries === 1 ? "retry" : "retries"}`}` : "";
      const last = c.runs.at(-1);
      return {
        kind: "check",
        label: `${named(c)} ${c.status}${c.status === "ran" ? "" : after}`,
        // The worker that made the last run, named as a file's agent is; a failed run's call reads its output.
        ...(last?.agent ? { agent: last.agent } : {}),
        ...(c.status === "failed" && last ? { call: last.call, agent: last.agent } : {}),
      };
    }),
  ];
}

const openLines = new Set<string>();
const openOutputs = new Set<string>();
const outputs = new Map<string, string>();

// A failed check's plain words by its last run (session, agent, call), kept once read: the failing tests and their part, or the
// step that failed (danielrispler/plotkeeper#345).
const failedWords = new Map<string, string>();
const wordsKey = (session: string, c: TurnCheck) => {
  const last = c.runs.at(-1);
  return last ? `${session} ${last.agent ?? ""} ${last.call}` : null;
};

// A row's read in flight or failed, by its key: what the row says meanwhile, and each draw of the row since the read began, which takes
// its end. The rail's `patch` keeps the row the page has and drops a redraw's nodes, so the end reaches every draw, the one in the page
// among them (spec #661). A redraw does not read again; opening the row again reads a failed read again.
type Read = { words: string; failed: boolean; draws: (() => void)[] };
const reads = new Map<string, Read>();
function readRow(key: string, reading: string, start: () => Promise<unknown>, failed: string, draw: () => void, again: boolean) {
  const was = reads.get(key);
  if (was && !(again && was.failed)) {
    if (!was.failed) was.draws.push(draw);
    return;
  }
  const read: Read = { words: reading, failed: false, draws: [draw] };
  reads.set(key, read);
  draw();
  start()
    .then(() => reads.delete(key))
    .catch((e) => {
      read.words = `${failed}${messageOf(e)}`;
      read.failed = true;
    })
    .finally(() => {
      for (const each of read.draws.splice(0)) each();
    });
}

const outputText = (output: CheckOutput) => `${output.exit_code === null ? "No exit code" : `exit code ${output.exit_code}`}\n${output.tail}`;

// A failed check's row: its label, which opens its exit code and the output's tail under it. Only this row changes. It is keyed by its
// run, which its listeners read, so the rail's `patch` keeps it only for the same run (spec #661).
function checkRow(session: string, row: EvidenceRow): HTMLElement {
  const item = document.createElement("li");
  item.className = "evidence-check";
  if (row.call === undefined) {
    item.append(text("span", row.label), ...(row.agent ? [text("span", row.agent, "evidence-agent")] : []));
    return item;
  }
  const call = row.call;
  const key = `${session} ${row.agent ?? ""} ${call}`;
  keyed(item, `check-row ${key}`);
  const readKey = `output ${key}`;
  const pre = scrollingPre(outputs.get(key) ?? reads.get(readKey)?.words ?? "", "evidence-output", `Output of ${row.label}`);
  // Why the output could not be read is said aloud, in a region the row holds before the read (#456); the output itself is not.
  const live = statusRegion();
  const draw = () => {
    const read = reads.get(readKey);
    pre.textContent = outputs.get(key) ?? read?.words ?? "";
    live.textContent = read?.failed ? read.words : "";
  };
  if (reads.get(readKey)?.failed) live.textContent = reads.get(readKey)?.words ?? "";
  const show = () => (openOutputs.has(key) ? pre.removeAttribute("hidden") : pre.setAttribute("hidden", ""));
  const fetch = (again = false) => {
    if (outputs.has(key)) return;
    const start = () =>
      invoke("check_output", { session, agent: row.agent ?? null, call }).then((output) => outputs.set(key, output ? outputText(output) : "No output was recorded."));
    readRow(readKey, "Reading the output…", start, "The output could not be read: ", draw, again);
  };
  const button = pressable(document.createElement("button"), null, () => {
    if (openOutputs.has(key)) openOutputs.delete(key);
    else openOutputs.add(key);
    button.setAttribute("aria-expanded", String(openOutputs.has(key)));
    show();
    if (openOutputs.has(key)) fetch(true);
  });
  button.classList.add("evidence-fail");
  hint(button, `Show or hide the output of ${row.label}`);
  button.setAttribute("aria-expanded", String(openOutputs.has(key)));
  // The label already says "failed": the ✗ is for the eye alone (#456).
  button.append(glyphOnly("✗", "mark"), code(row.label), ...(row.agent ? [text("span", row.agent, "evidence-agent")] : []));
  show();
  if (openOutputs.has(key)) fetch();
  item.append(button, pre, live, askAnchor(session, { kind: "check", agent: row.agent ?? null, call: row.call }, "this failed check"));
  return item;
}

const openHunks = new Set<string>();
// A hunk read once its turn ended is final. One read of a turn still open is kept for the redraws of that opening only, while the
// file's line counts stay as they were at the read, and a turn that ended since is read again.
const hunks = new Map<string, { hunk: Hunk | null; ended: boolean; added: number | null; removed: number | null }>();

// The row's head: its label (and agent), which shows or hides the file's hunk, then runs `after` with the new state.
function hunkToggle(row: EvidenceRow, path: string, openKey: string, after: () => void): HTMLButtonElement {
  const button = pressable(document.createElement("button"), null, () => {
    if (openHunks.has(openKey)) openHunks.delete(openKey);
    else openHunks.add(openKey);
    button.setAttribute("aria-expanded", String(openHunks.has(openKey)));
    after();
  });
  button.classList.add("evidence-fail");
  hint(button, `Show or hide this file's change: ${path}`);
  button.setAttribute("aria-expanded", String(openHunks.has(openKey)));
  button.append(text("span", row.label), ...(row.agent ? [text("span", row.agent, "evidence-agent")] : []));
  return button;
}

// The row's Ask anchor, about the file's change in this turn.
function fileAsk(session: string, index: number, file: TurnFile, scope: string) {
  return askAnchor(session, { kind: "file", turn: index, root: file.root, path: file.path, from: file.from }, `the file ${file.path}`, scope);
}

// A file's row: its label, which opens the real hunk between the turn's two trees under it, and "Open in editor ↗" (spec #873, S1), its
// own control beside the row's press, which opens the file from the checkout it changed in, at its first changed line once the hunk is
// read, and is drawn only for a saved project, the only kind the server opens. Only this row changes.
// biome-ignore lint/complexity/noExcessiveLinesPerFunction: ratcheted at #554; split it rather than grow it
export function fileRow(at: At, index: number, row: EvidenceRow & { file: TurnFile }, scope = "", ended = false): HTMLElement {
  const { file } = row;
  const session = at.id;
  const key = `${session} ${index} ${file.root} ${file.path}`;
  // Whether it is open is its own to each place that draws it; the hunk read is shared.
  const openKey = `${scope}${key}`;
  // Keyed by what its listeners read, so the rail's `patch` keeps it only while that holds (spec #661).
  const saved = studio.projects.some((project) => samePath(project.path, at.project));
  const item = keyed(document.createElement("li"), `file-row ${openKey} ${file.from ?? ""} ${file.added} ${file.removed} ${ended} ${saved} ${file.not_kept === true}`);
  item.className = "evidence-file";
  // The server opens files only of a saved project.
  const linked = (line: () => number | null) => (saved ? [pathLink(at.project, file.path, { root: file.root, line, words: "Open in editor" })] : []);
  // No lines are kept, so the row says so in place of a change to open.
  if (file.not_kept) {
    const head = [text("span", row.label), ...(row.agent ? [text("span", row.agent, "evidence-agent")] : [])];
    item.append(...head, text("p", NOT_KEPT, "evidence-not-kept"), ...linked(() => null), fileAsk(session, index, file, scope));
    return item;
  }
  // What is kept of its hunk: final, or the read of an open turn while the turn is still open.
  const kept = () => {
    const entry = hunks.get(key);
    const same = entry && entry.added === file.added && entry.removed === file.removed;
    return entry && (entry.ended || (!ended && same)) ? entry : undefined;
  };
  const was = kept();
  // A read is of the file's counts and the turn's end as they are, so a redraw with new ones reads again.
  const readKey = `hunk ${key} ${file.added} ${file.removed} ${ended}`;
  const pre = scrollingPre(was ? hunkText(was.hunk, false) : (reads.get(readKey)?.words ?? ""), "evidence-hunk", `Changes to ${file.path}`);
  // As a check's output: only why the hunk could not be read is said aloud.
  const live = statusRegion();
  const draw = () => {
    const read = reads.get(readKey);
    const now = kept();
    pre.textContent = read?.words ?? (now ? hunkText(now.hunk, false) : "");
    live.textContent = read?.failed ? read.words : "";
    left(now?.hunk ?? null);
  };
  const left = (h: Hunk | null) => {
    more.textContent = `${h?.left_out ?? 0} more lines`;
    if (openHunks.has(openKey) && h?.left_out) more.removeAttribute("hidden");
    else more.setAttribute("hidden", "");
  };
  const more = pressable(document.createElement("button"), null, () => diffRequest.open(session, index));
  more.classList.add("evidence-more");
  hint(more, HOVERS.wholeDiff);
  if (reads.get(readKey)?.failed) live.textContent = reads.get(readKey)?.words ?? "";
  const show = () => {
    const open = openHunks.has(openKey);
    for (const node of [pre]) open ? node.removeAttribute("hidden") : node.setAttribute("hidden", "");
    left(kept()?.hunk ?? null);
  };
  const fetch = (again = false) => {
    if (kept()) return;
    const start = () =>
      invoke("turn_file_hunk", { session, turn: index, root: file.root, path: file.path, from: file.from }).then((h) =>
        hunks.set(key, { hunk: h, ended, added: file.added, removed: file.removed }),
      );
    readRow(readKey, "Reading the hunk…", start, "The hunk could not be read: ", draw, again);
  };
  const button = hunkToggle(row, file.path, openKey, () => {
    // An open turn's hunk is read again at each opening.
    if (!ended) hunks.delete(key);
    show();
    if (openHunks.has(openKey)) fetch(true);
  });
  show();
  if (openHunks.has(openKey)) fetch();
  // A binary file's hunk has no line, nor has one that is not kept: it opens at the top.
  const line = () => {
    const hunk = kept()?.hunk;
    return hunk && !hunk.binary && !hunk.not_kept ? hunk.first_line : null;
  };
  item.append(button, pre, live, more, ...linked(line), fileAsk(session, index, file, scope));
  return item;
}

// The merged files' row: a count, with no hunk, as they are not the turn's change.
function mergedRow(row: EvidenceRow): HTMLElement {
  return text("li", row.label, "evidence-merged");
}

// "Open full diff": the turn's whole diff in the terminal column (`diff.ts`).
function fullDiffRow(session: string, index: number): HTMLElement {
  const item = document.createElement("li");
  item.append(hint(pressable(text("button", "Open full diff", "evidence-edit"), null, () => diffRequest.open(session, index)), HOVERS.wholeDiff));
  return item;
}

// The evidence line into `node`, each failed check's ✗ hidden from assistive tech, as its words already say "failed" (#456).
function lineInto(node: HTMLElement, line: string) {
  node.replaceChildren(...line.split("✗").flatMap((part, i) => (i ? [glyphOnly("✗"), part] : [part])));
}

/**
 * The line for turn `index` of the session `at`. `only: "failed"` is the running turn's: just the checks whose last run failed.
 * Null when there is nothing to show.
 */
export function evidenceElement(at: At, index: number, turn: Facts & Ended, { only }: { only: "all" | "failed" }): HTMLElement | null {
  const session = at.id;
  const facts: Facts = only === "failed" ? { files: null, checks: turn.checks.filter((c) => c.status === "failed") } : turn;
  const words = (c: TurnCheck) => {
    const key = wordsKey(session, c);
    return key ? failedWords.get(key) : undefined;
  };
  const line = evidenceLine(facts, words);
  if (!line) return null;
  const key = `${session} ${index} evidence`;
  // Its listeners read its rows, so a line whose rows changed is a new node (spec #661).
  const node = keyed(document.createElement("div"), `${key} ${only} ${evidenceRows(facts).map((row) => row.label).join("\n")}`);
  node.className = "evidence";
  const list = document.createElement("ul");
  list.className = "evidence-rows";
  list.append(
    ...evidenceRows(facts).map((row) =>
      row.kind === "check" ? checkRow(session, row) : row.kind === "merged" || !row.file ? mergedRow(row) : fileRow(at, index, { ...row, file: row.file }, "", turn.ended_at != null),
    ),
    ...(facts.files?.files.length ? [fullDiffRow(session, index)] : []),
  );
  const show = () => (openLines.has(key) ? list.removeAttribute("hidden") : list.setAttribute("hidden", ""));
  const button = pressable(document.createElement("button"), null, () => {
    if (openLines.has(key)) openLines.delete(key);
    else openLines.add(key);
    button.setAttribute("aria-expanded", String(openLines.has(key)));
    show();
  });
  button.classList.add("evidence-toggle");
  hint(button, "Show or hide this turn's files and checks");
  button.setAttribute("aria-expanded", String(openLines.has(key)));
  const label = text("span", "");
  lineInto(label, line);
  button.append(label);
  // A failed check's words come from its output: read it once, then say the line again.
  for (const c of facts.checks.filter((c) => c.status === "failed")) {
    const key = wordsKey(session, c);
    const last = c.runs.at(-1);
    if (!key || !last || failedWords.has(key)) continue;
    invoke("check_output", { session, agent: last.agent, call: last.call })
      .then((output) => (output ? invoke("failed_check_name", { tail: output.tail, suite: c.suite, worktree: c.worktree }) : null))
      .then((named) => {
        if (!named) return;
        failedWords.set(key, named);
        lineInto(label, evidenceLine(facts, words));
      })
      .catch(failure("failed_check_name"));
  }
  show();
  node.append(button, list);
  return node;
}
