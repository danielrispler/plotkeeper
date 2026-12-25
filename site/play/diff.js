import { hint, invoke, messageOf, pressable, statusLine, text } from "./dom.js";
export function diffLines(hunk) {
    const kind = (line) => /^(diff |index |--- |\+\+\+ |rename |similarity |new file|deleted file|old mode|new mode)/.test(line)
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
const diffLine = ({ kind, text: line }) => text("pre", line || " ", `diff-line ${kind}`);
function appendChangedLines(body, value, kind) {
    if (value === "")
        return;
    const sign = kind === "add" ? "+" : "-";
    for (const line of value.replace(/\n$/, "").split("\n")) {
        body.append(diffLine({ kind, text: sign + line }));
    }
}
function isReplacement(value) {
    return typeof value === "object" && value !== null
        && "old_string" in value && typeof value.old_string === "string"
        && "new_string" in value && typeof value.new_string === "string";
}
export function permissionDiff(tool, input) {
    if (typeof input.file_path !== "string")
        return null;
    const body = text("div", "", "diff-body permission-diff");
    body.dir = "ltr";
    body.translate = false;
    if (tool === "Write" && typeof input.content === "string") {
        body.append(text("p", "Whole file: replaces it if it exists", "diff-note"));
        appendChangedLines(body, input.content, "add");
        return body;
    }
    const edits = tool === "Edit" ? [input] : tool === "MultiEdit" ? input.edits : null;
    if (!Array.isArray(edits) || !edits.length || !edits.every(isReplacement))
        return null;
    for (const edit of edits) {
        const replacement = text("div", "", "diff-replacement");
        if (edit.replace_all === true)
            replacement.append(text("p", "Replace every match", "diff-note"));
        appendChangedLines(replacement, edit.old_string, "del");
        appendChangedLines(replacement, edit.new_string, "add");
        body.append(replacement);
    }
    return body;
}
export function newestDiff(turns, capabilities) {
    if (!capabilities.turn_trees)
        return null;
    for (let at = turns.length - 1; at >= 0; at--)
        if ((turns[at]?.files?.files.length ?? 0) > 0)
            return at;
    return null;
}
export const diffRequest = { open: (_session, _turn) => { } };
const counts = (f) => (f.added === null || f.removed === null ? "" : ` +${f.added} −${f.removed}`);
const folded = new Set();
function fileFold(session, index, file) {
    const key = `${session} ${index} ${file.root} ${file.path}`;
    const fold = document.createElement("details");
    fold.className = "diff-file";
    fold.open = !folded.has(key);
    fold.addEventListener("toggle", () => {
        if (fold.open)
            folded.delete(key);
        else
            folded.add(key);
    });
    const body = text("div", "", "diff-body");
    body.append(statusLine("loading", "Reading the hunk…"));
    fold.append(hint(text("summary", `${file.from ? `${file.from} → ` : ""}${file.path}${counts(file)}`), `Show or hide this file's change: ${file.path}`), body);
    invoke("turn_file_hunk", { session, turn: index, root: file.root, path: file.path, from: file.from, all: true })
        .then((hunk) => {
        if (!hunk || hunk.binary)
            return void body.replaceChildren(statusLine(hunk ? "empty" : "error", hunk ? "Binary file: no lines to show." : "The hunk could not be read."));
        body.replaceChildren(...diffLines(hunk.text).map(diffLine));
    })
        .catch((e) => body.replaceChildren(statusLine("error", `The hunk could not be read: ${messageOf(e)}`)));
    return fold;
}
export function drawDiff(place, session, index, back) {
    place.className = "pane turn-diff";
    const turn = session.turns[index];
    const files = turn?.files?.files ?? [];
    const head = document.createElement("header");
    head.append(text("span", "Full diff", "log-title"), text("span", `${files.length} ${files.length === 1 ? "file" : "files"}${turn?.files?.merged ? ` · +${turn.files.merged} merged` : ""}`, "log-type"), hint(pressable(text("button", "Back to the session"), null, back), "Close the diff and show the session's story"));
    place.replaceChildren(head, ...(files.length ? files.map((f) => fileFold(session.id, index, f)) : [statusLine("empty", "This turn changed no files")]));
}
