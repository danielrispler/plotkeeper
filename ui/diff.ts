// The diff pane (danielrispler/plotkeeper#131): a turn's whole diff in the centre column's place, as the subagent log
// is. Each file the agent or its workers changed is a fold with its line counts, its hunk between the turn's two trees read
// whole from git (`turn_file_hunk`, `all`), added and removed lines marked by a sign and a tint. The other changes in the
// worktree are one folded line at the end. The pane is drawn once when it opens, so folding a file moves nothing else.

import { code, hint, invoke, keepsFold, messageOf, pressable, statusLine, text } from "./dom.js";
import type { Capabilities, Session, Turn, TurnFile } from "./types.js";
import { NOT_KEPT, NOT_SHOWN } from "./words.js";

type DiffLineKind = "add" | "del" | "hunk" | "meta" | "ctx";
export type DiffLine = { kind: DiffLineKind; text: string };

/** A hunk's lines classified for the tint; the sign stays in the text. */
export function diffLines(hunk: string): DiffLine[] {
  const kind = (line: string): DiffLineKind =>
    /^(diff |index |--- |\+\+\+ |rename |similarity |new file|deleted file|old mode|new mode)/.test(line)
      ? "meta"
      : line.startsWith("@@")
        ? "hunk"
        : line.startsWith("+")
          ? "add"
          : line.startsWith("-")
            ? "del"
            : "ctx";
  return hunk
    .replace(/\n$/, "")
    .split("\n")
    .map((line) => ({ kind: kind(line), text: line }));
}

const diffLine = ({ kind, text: line }: DiffLine) => text("pre", line || " ", `diff-line ${kind}`);

function appendChangedLines(body: HTMLElement, value: string, kind: "add" | "del") {
  if (value === "") return;
  const sign = kind === "add" ? "+" : "-";
  for (const line of value.replace(/\n$/, "").split("\n")) {
    body.append(diffLine({ kind, text: sign + line }));
  }
}

type Replacement = { old_string: string; new_string: string; replace_all?: unknown };

function isReplacement(value: unknown): value is Replacement {
  return typeof value === "object" && value !== null
    && "old_string" in value && typeof value.old_string === "string"
    && "new_string" in value && typeof value.new_string === "string";
}

// A patch's line that names a file.
const PATCHED = /^\s*\*\*\* (?:[^\n]* File|Move to): (.+?)\s*$/gm;

// Every string left in an input whose contents are not kept is a file's path, or the lines of a patch that name its files.
function pathsIn(value: unknown): string[] {
  if (typeof value === "string") {
    const patched = [...value.matchAll(PATCHED)].map((match) => match[1] ?? "");
    return patched.length ? patched : [value];
  }
  return typeof value === "object" && value !== null ? Object.values(value).flatMap(pathsIn) : [];
}

/**
 * A call whose input is not kept (`studio_not_kept`, which may be 0): its paths, then that its contents are not shown. Null for any other
 * call.
 */
export function notShown(input: Record<string, unknown>): HTMLElement[] | null {
  if (typeof input.studio_not_kept !== "number") return null;
  const paths = [...new Set(pathsIn(input))];
  return [...(paths.length ? [code(paths.join("\n"))] : []), text("p", NOT_SHOWN, "not-shown")];
}

/** Preview the file content carried by a permission request. */
export function permissionDiff(tool: string, input: Record<string, unknown>): HTMLElement | null {
  if (typeof input.file_path !== "string") return null;
  const body = text("div", "", "diff-body permission-diff");
  body.dir = "ltr";
  body.translate = false;
  if (tool === "Write" && typeof input.content === "string") {
    body.append(text("p", "Whole file: replaces it if it exists", "diff-note"));
    appendChangedLines(body, input.content, "add");
    return body;
  }
  const edits = tool === "Edit" ? [input] : tool === "MultiEdit" ? input.edits : null;
  if (!Array.isArray(edits) || !edits.length || !edits.every(isReplacement)) return null;
  for (const edit of edits) {
    const replacement = text("div", "", "diff-replacement");
    if (edit.replace_all === true) replacement.append(text("p", "Replace every match", "diff-note"));
    appendChangedLines(replacement, edit.old_string, "del");
    appendChangedLines(replacement, edit.new_string, "add");
    body.append(replacement);
  }
  return body;
}

/** The turn whose diff the palette opens: `index` of the newest turn that has files, none for an agent without trees. */
export function newestDiff(turns: Pick<Turn, "files">[], capabilities: Pick<Capabilities, "turn_trees">): number | null {
  if (!capabilities.turn_trees) return null;
  for (let at = turns.length - 1; at >= 0; at--) if ((turns[at]?.files?.files.length ?? 0) > 0) return at;
  return null;
}

/** What the evidence line calls for the pane: set by the panes (which import this), so the line never imports them. */
export const diffRequest = { open: (_session: string, _turn: number) => {} };

const counts = (f: TurnFile) => (f.added === null || f.removed === null ? "" : ` +${f.added} −${f.removed}`);
const folded = new Set<string>();

function fileFold(session: string, index: number, file: TurnFile): HTMLElement {
  const key = `${session} ${index} ${file.root} ${file.path}`;
  const fold = document.createElement("details");
  fold.className = "diff-file";
  const summary = text("summary", `${file.from ? `${file.from} → ` : ""}${file.path}${counts(file)}`);
  keepsFold(fold, summary, () => !folded.has(key), (open) => (open ? folded.delete(key) : folded.add(key)));
  const body = text("div", "", "diff-body");
  fold.append(hint(summary, `Show or hide this file's change: ${file.path}`), body);
  if (file.not_kept) {
    body.append(statusLine("empty", NOT_KEPT));
    return fold;
  }
  body.append(statusLine("loading", "Reading the hunk…"));
  invoke("turn_file_hunk", { session, turn: index, root: file.root, path: file.path, from: file.from, all: true })
    .then((hunk) => {
      if (hunk?.not_kept) return void body.replaceChildren(statusLine("empty", NOT_KEPT));
      if (!hunk || hunk.binary) return void body.replaceChildren(statusLine(hunk ? "empty" : "error", hunk ? "Binary file: no lines to show." : "The hunk could not be read."));
      body.replaceChildren(...diffLines(hunk.text).map(diffLine));
    })
    .catch((e) => body.replaceChildren(statusLine("error", `The hunk could not be read: ${messageOf(e)}`)));
  return fold;
}

/** Draws turn `index` of `session`'s diff in `place`; `back` returns to the session. */
export function drawDiff(place: HTMLElement, session: Pick<Session, "id" | "turns">, index: number, back: () => void) {
  place.className = "pane turn-diff";
  const turn = session.turns[index];
  const files = turn?.files?.files ?? [];
  const head = document.createElement("header");
  head.append(
    text("span", "Full diff", "log-title"),
    text("span", `${files.length} ${files.length === 1 ? "file" : "files"}${turn?.files?.merged ? ` · +${turn.files.merged} merged` : ""}`, "log-type"),
    hint(pressable(text("button", "Back to the session"), null, back), "Close the diff and show the session's story"),
  );
  place.replaceChildren(head, ...(files.length ? files.map((f) => fileFold(session.id, index, f)) : [statusLine("empty", "This turn changed no files")]));
}
