import { code, failure, glyphOnly, hint, invoke, keyed, messageOf, pressable, scrollingPre, statusRegion, text } from "./dom.js";
import { askAnchor, hunkText } from "./ask.js";
import { diffRequest } from "./diff.js";
import { HOVERS } from "./hovers.js";
import { pathLink } from "./editor-link.js";
import { samePath } from "./paths.js";
import { studio } from "./state.js";
import { plural } from "./words.js";
const mergedLabel = (n) => `+${n} merged`;
const named = (c) => {
    const tree = c.worktree.replace(/\/+$/, "").split("/").pop();
    return c.foreign && tree ? `${c.suite} in ${tree}` : c.suite;
};
const ended = (c) => c.status !== "running";
export function evidenceLine({ files, checks: all }, words = () => undefined) {
    const checks = all.filter(ended);
    const count = (status) => checks.filter((c) => c.status === status).length;
    const [passed, ran] = [count("passed"), count("ran")];
    return [
        ...(files?.files.length ? [plural(files.files.length, "file")] : []),
        ...(files?.merged ? [mergedLabel(files.merged)] : []),
        ...(passed ? [`${plural(passed, "check")} passed`] : []),
        ...(ran ? [`${plural(ran, "check")} ran`] : []),
        ...checks.filter((c) => c.status === "failed").map((c) => `✗ ${words(c) ?? `${named(c)} failed`}`),
    ].join(" · ");
}
export const hasEvidence = (turn, capabilities) => capabilities.turn_trees && (turn.files?.files.length ?? 0) + (turn.files?.merged ?? 0) + turn.checks.filter(ended).length > 0;
export function evidenceRows({ files, checks: all }) {
    const checks = all.filter(ended);
    const counts = (added, removed) => (added === null || removed === null ? "" : ` +${added} −${removed}`);
    return [
        ...(files?.files ?? []).map((f) => ({ kind: "file", label: `${f.from ? `${f.from} → ` : ""}${f.path}${counts(f.added, f.removed)}`, agent: f.agent, file: f })),
        ...(files?.merged ? [{ kind: "merged", label: mergedLabel(files.merged) }] : []),
        ...checks.map((c) => {
            const after = c.retries ? ` after ${`${c.retries} ${c.retries === 1 ? "retry" : "retries"}`}` : "";
            const last = c.runs.at(-1);
            return {
                kind: "check",
                label: `${named(c)} ${c.status}${c.status === "ran" ? "" : after}`,
                ...(last?.agent ? { agent: last.agent } : {}),
                ...(c.status === "failed" && last ? { call: last.call, agent: last.agent } : {}),
            };
        }),
    ];
}
const openLines = new Set();
const openOutputs = new Set();
const outputs = new Map();
const failedWords = new Map();
const wordsKey = (session, c) => {
    const last = c.runs.at(-1);
    return last ? `${session} ${last.agent ?? ""} ${last.call}` : null;
};
const reads = new Map();
function readRow(key, reading, start, failed, draw, again) {
    const was = reads.get(key);
    if (was && !(again && was.failed)) {
        if (!was.failed)
            was.draws.push(draw);
        return;
    }
    const read = { words: reading, failed: false, draws: [draw] };
    reads.set(key, read);
    draw();
    start()
        .then(() => reads.delete(key))
        .catch((e) => {
        read.words = `${failed}${messageOf(e)}`;
        read.failed = true;
    })
        .finally(() => {
        for (const each of read.draws.splice(0))
            each();
    });
}
const outputText = (output) => `${output.exit_code === null ? "No exit code" : `exit code ${output.exit_code}`}\n${output.tail}`;
function checkRow(session, row) {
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
    const live = statusRegion();
    const draw = () => {
        const read = reads.get(readKey);
        pre.textContent = outputs.get(key) ?? read?.words ?? "";
        live.textContent = read?.failed ? read.words : "";
    };
    if (reads.get(readKey)?.failed)
        live.textContent = reads.get(readKey)?.words ?? "";
    const show = () => (openOutputs.has(key) ? pre.removeAttribute("hidden") : pre.setAttribute("hidden", ""));
    const fetch = (again = false) => {
        if (outputs.has(key))
            return;
        const start = () => invoke("check_output", { session, agent: row.agent ?? null, call }).then((output) => outputs.set(key, output ? outputText(output) : "No output was recorded."));
        readRow(readKey, "Reading the output…", start, "The output could not be read: ", draw, again);
    };
    const button = pressable(document.createElement("button"), null, () => {
        if (openOutputs.has(key))
            openOutputs.delete(key);
        else
            openOutputs.add(key);
        button.setAttribute("aria-expanded", String(openOutputs.has(key)));
        show();
        if (openOutputs.has(key))
            fetch(true);
    });
    button.classList.add("evidence-fail");
    hint(button, `Show or hide the output of ${row.label}`);
    button.setAttribute("aria-expanded", String(openOutputs.has(key)));
    button.append(glyphOnly("✗", "mark"), code(row.label), ...(row.agent ? [text("span", row.agent, "evidence-agent")] : []));
    show();
    if (openOutputs.has(key))
        fetch();
    item.append(button, pre, live, askAnchor(session, { kind: "check", agent: row.agent ?? null, call: row.call }, "this failed check"));
    return item;
}
const openHunks = new Set();
const hunks = new Map();
function hunkToggle(row, path, openKey, after) {
    const button = pressable(document.createElement("button"), null, () => {
        if (openHunks.has(openKey))
            openHunks.delete(openKey);
        else
            openHunks.add(openKey);
        button.setAttribute("aria-expanded", String(openHunks.has(openKey)));
        after();
    });
    button.classList.add("evidence-fail");
    hint(button, `Show or hide this file's change: ${path}`);
    button.setAttribute("aria-expanded", String(openHunks.has(openKey)));
    button.append(text("span", row.label), ...(row.agent ? [text("span", row.agent, "evidence-agent")] : []));
    return button;
}
function fileAsk(session, index, file, scope) {
    return askAnchor(session, { kind: "file", turn: index, root: file.root, path: file.path, from: file.from }, `the file ${file.path}`, scope);
}
export function fileRow(at, index, row, scope = "", ended = false) {
    const { file } = row;
    const session = at.id;
    const key = `${session} ${index} ${file.root} ${file.path}`;
    const openKey = `${scope}${key}`;
    const saved = studio.projects.some((project) => samePath(project.path, at.project));
    const item = keyed(document.createElement("li"), `file-row ${openKey} ${file.from ?? ""} ${file.added} ${file.removed} ${ended} ${saved}`);
    item.className = "evidence-file";
    const kept = () => {
        const entry = hunks.get(key);
        const same = entry && entry.added === file.added && entry.removed === file.removed;
        return entry && (entry.ended || (!ended && same)) ? entry : undefined;
    };
    const was = kept();
    const readKey = `hunk ${key} ${file.added} ${file.removed} ${ended}`;
    const pre = scrollingPre(was ? hunkText(was.hunk, false) : (reads.get(readKey)?.words ?? ""), "evidence-hunk", `Changes to ${file.path}`);
    const live = statusRegion();
    const draw = () => {
        const read = reads.get(readKey);
        const now = kept();
        pre.textContent = read?.words ?? (now ? hunkText(now.hunk, false) : "");
        live.textContent = read?.failed ? read.words : "";
        left(now?.hunk ?? null);
    };
    const left = (h) => {
        more.textContent = `${h?.left_out ?? 0} more lines`;
        if (openHunks.has(openKey) && h?.left_out)
            more.removeAttribute("hidden");
        else
            more.setAttribute("hidden", "");
    };
    const more = pressable(document.createElement("button"), null, () => diffRequest.open(session, index));
    more.classList.add("evidence-more");
    hint(more, HOVERS.wholeDiff);
    if (reads.get(readKey)?.failed)
        live.textContent = reads.get(readKey)?.words ?? "";
    const show = () => {
        const open = openHunks.has(openKey);
        for (const node of [pre])
            open ? node.removeAttribute("hidden") : node.setAttribute("hidden", "");
        left(kept()?.hunk ?? null);
    };
    const fetch = (again = false) => {
        if (kept())
            return;
        const start = () => invoke("turn_file_hunk", { session, turn: index, root: file.root, path: file.path, from: file.from }).then((h) => hunks.set(key, { hunk: h, ended, added: file.added, removed: file.removed }));
        readRow(readKey, "Reading the hunk…", start, "The hunk could not be read: ", draw, again);
    };
    const button = hunkToggle(row, file.path, openKey, () => {
        if (!ended)
            hunks.delete(key);
        show();
        if (openHunks.has(openKey))
            fetch(true);
    });
    show();
    if (openHunks.has(openKey))
        fetch();
    const line = () => {
        const hunk = kept()?.hunk;
        return hunk && !hunk.binary ? hunk.first_line : null;
    };
    const link = saved ? [pathLink(at.project, file.path, { root: file.root, line, words: "Open in editor" })] : [];
    item.append(button, pre, live, more, ...link, fileAsk(session, index, file, scope));
    return item;
}
function mergedRow(row) {
    return text("li", row.label, "evidence-merged");
}
function fullDiffRow(session, index) {
    const item = document.createElement("li");
    item.append(hint(pressable(text("button", "Open full diff", "evidence-edit"), null, () => diffRequest.open(session, index)), HOVERS.wholeDiff));
    return item;
}
function lineInto(node, line) {
    node.replaceChildren(...line.split("✗").flatMap((part, i) => (i ? [glyphOnly("✗"), part] : [part])));
}
export function evidenceElement(at, index, turn, { only }) {
    const session = at.id;
    const facts = only === "failed" ? { files: null, checks: turn.checks.filter((c) => c.status === "failed") } : turn;
    const words = (c) => {
        const key = wordsKey(session, c);
        return key ? failedWords.get(key) : undefined;
    };
    const line = evidenceLine(facts, words);
    if (!line)
        return null;
    const key = `${session} ${index} evidence`;
    const node = keyed(document.createElement("div"), `${key} ${only} ${evidenceRows(facts).map((row) => row.label).join("\n")}`);
    node.className = "evidence";
    const list = document.createElement("ul");
    list.className = "evidence-rows";
    list.append(...evidenceRows(facts).map((row) => row.kind === "check" ? checkRow(session, row) : row.kind === "merged" || !row.file ? mergedRow(row) : fileRow(at, index, { ...row, file: row.file }, "", turn.ended_at != null)), ...(facts.files?.files.length ? [fullDiffRow(session, index)] : []));
    const show = () => (openLines.has(key) ? list.removeAttribute("hidden") : list.setAttribute("hidden", ""));
    const button = pressable(document.createElement("button"), null, () => {
        if (openLines.has(key))
            openLines.delete(key);
        else
            openLines.add(key);
        button.setAttribute("aria-expanded", String(openLines.has(key)));
        show();
    });
    button.classList.add("evidence-toggle");
    hint(button, "Show or hide this turn's files and checks");
    button.setAttribute("aria-expanded", String(openLines.has(key)));
    const label = text("span", "");
    lineInto(label, line);
    button.append(label);
    for (const c of facts.checks.filter((c) => c.status === "failed")) {
        const key = wordsKey(session, c);
        const last = c.runs.at(-1);
        if (!key || !last || failedWords.has(key))
            continue;
        invoke("check_output", { session, agent: last.agent, call: last.call })
            .then((output) => (output ? invoke("failed_check_name", { tail: output.tail, suite: c.suite, worktree: c.worktree }) : null))
            .then((named) => {
            if (!named)
                return;
            failedWords.set(key, named);
            lineInto(label, evidenceLine(facts, words));
        })
            .catch(failure("failed_check_name"));
    }
    show();
    node.append(button, list);
    return node;
}
