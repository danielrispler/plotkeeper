import { cut, hint, invoke, pressable, scrollingPre, statusLine, text } from "./dom.js";
export function logRows(entries) {
    const rows = [];
    const calls = new Map();
    for (const entry of entries) {
        if (entry.kind === "call") {
            const row = { kind: "call", id: entry.id, tool: entry.tool, detail: entry.detail, result: null };
            calls.set(entry.id, row);
            rows.push(row);
        }
        else if (entry.kind === "result") {
            const call = calls.get(entry.id);
            if (call)
                call.result = { text: entry.text, failed: entry.failed, cut: entry.cut };
        }
        else
            rows.push(entry);
    }
    return rows;
}
export const logNote = (log, status) => log && log.entries.length > 0 ? null : status === "running" ? "Starting…" : "The log isn't on disk.";
export const stateLabel = (status) => (status === "completed" ? "done" : status);
let shownLog = { session: "", agent: "", log: null };
export function readOn(shown, read) {
    if (!read)
        return shown;
    return { ...shown, log: { entries: [...(shown.log?.entries ?? []), ...read.entries], offset: read.offset } };
}
export const followsBottom = (v) => v.scrollHeight - v.scrollTop - v.clientHeight <= 4;
export const opensAtBottom = (status) => status === "running";
export const scrollAfter = (before, height) => followsBottom(before) ? height : before.scrollTop;
const expanded = new Set();
export function showMissing(place, parent) {
    shownLog = { session: "", agent: "", log: null };
    drawLog(place, null, null, parent);
}
export async function showLog(place, session, agent, parent) {
    expanded.clear();
    shownLog = { session, agent: agent.id, log: null };
    const log = await invoke("subagent_log", { session, agentId: agent.id, offset: 0 });
    if (shownLog.session !== session || shownLog.agent !== agent.id || shownLog.log)
        return;
    shownLog = { ...shownLog, log };
    drawLog(place, agent, shownLog.log, parent);
    place.scrollTop = opensAtBottom(agent.status) ? place.scrollHeight : 0;
}
export async function followLog(place, session, agent, parent) {
    if (shownLog.session !== session || shownLog.agent !== agent.id)
        return;
    const from = shownLog.log?.offset ?? 0;
    const read = await invoke("subagent_log", { session, agentId: agent.id, offset: from });
    if (shownLog.session !== session || shownLog.agent !== agent.id || (shownLog.log?.offset ?? 0) !== from)
        return;
    if (!read || read.entries.length === 0)
        return;
    const before = { scrollTop: place.scrollTop, clientHeight: place.clientHeight, scrollHeight: place.scrollHeight };
    shownLog = readOn(shownLog, read);
    drawLog(place, agent, shownLog.log, parent);
    place.scrollTop = scrollAfter(before, place.scrollHeight);
}
export const callTitle = (call) => (call.detail ? `${call.tool} · ${call.detail}` : call.tool);
function drawLog(place, agent, log, parent) {
    place.className = "pane subagent-log";
    const head = document.createElement("header");
    const back = hint(pressable(cut(text("button", parent.name, "small quiet log-parent")), null, parent.open), `Back to the terminal of ${parent.name}, the session that started this subagent`);
    const crumb = document.createElement("nav");
    crumb.className = "log-crumb";
    crumb.setAttribute("aria-label", "Breadcrumb");
    crumb.append(back, text("span", "/", "log-crumb-sep"), text("span", "subagent"));
    crumb.lastElementChild?.setAttribute("aria-current", "page");
    crumb.children[1]?.setAttribute("aria-hidden", "true");
    const title = text("div", "", "log-title-row");
    const glyph = text("span", "", "glyph");
    glyph.dataset.glyph = agent?.status === "running" ? "spinner" : "ring";
    glyph.setAttribute("aria-hidden", "true");
    title.append(...(agent ? [glyph] : []), text("h2", agent?.name ?? "Subagent", "log-title"));
    const meta = [agent?.agent_type, agent ? stateLabel(agent.status) : null].filter(Boolean).join(" · ");
    head.append(crumb, title, ...(meta ? [text("p", meta, "log-meta")] : []));
    const note = logNote(log, agent?.status ?? "");
    const body = note || !log ? [statusLine("empty", note ?? "")] : logRows(log.entries).map(drawRow);
    place.replaceChildren(head, ...body);
}
function drawRow(row) {
    if (row.kind === "prompt")
        return text("pre", row.text, "log-prompt");
    if (row.kind === "reply")
        return text("p", row.text, "log-reply");
    if (!row.result)
        return text("div", callTitle(row), "log-call running");
    const { failed, text: out, cut } = row.result;
    const fold = document.createElement("details");
    fold.open = expanded.has(row.id);
    fold.addEventListener("toggle", () => (fold.open ? expanded.add(row.id) : expanded.delete(row.id)));
    fold.className = failed ? "log-call failed" : "log-call";
    const summary = hint(text("summary", callTitle(row)), `Show or hide this call's result: ${callTitle(row)}`);
    if (failed)
        summary.append(text("span", "error", "log-error"));
    const result = scrollingPre(out + (cut ? "\n… cut" : ""), "log-result", `Result of ${callTitle(row)}`);
    fold.append(summary, result);
    return fold;
}
