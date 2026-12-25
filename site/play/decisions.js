import { permissionDiff } from "./diff.js";
import { code, element, hint, pressable, text } from "./dom.js";
import { askKind, riskLevels } from "./types.js";
let decisions = [];
let cleared = [];
let notes = [];
let openPlan = () => { };
export function startDecisions(open) {
    openPlan = open;
}
export function showDecisions(list, noted) {
    decisions = list;
    notes = noted;
    draw();
}
export function showCleared(times) {
    cleared = times;
    draw();
}
export function answerText(decision) {
    const { tool, answer } = decision;
    if (typeof answer !== "string")
        return Object.values(answer).join(" · ");
    if (askKind(tool) === "plan")
        return answer === "allow" ? "Approved" : "Sent back";
    return answer === "allow" ? "Allowed" : "Denied";
}
export function kindText(decision) {
    const kind = askKind(decision.tool);
    if (kind === "question")
        return "Question";
    return kind === "plan" ? "Plan" : `Permission · ${decision.tool}`;
}
export function planLine(decision) {
    const { answer, mode, message, source } = decision;
    if (answer === "allow") {
        if (mode === "auto")
            return "Approved · auto mode";
        if (mode === "review")
            return "Approved · you review edits";
        return source === "terminal" ? "Approved in the terminal" : "Approved";
    }
    const note = (message ?? "").split("\n").map((line) => line.trim()).find(Boolean);
    if (note)
        return `Sent back: ${note}`;
    return source === "terminal" ? "Sent back in the terminal" : "Sent back";
}
export const sourceText = (decision) => (decision.source === "card" ? "on the card" : "in the terminal");
export function riskText(decision, notes) {
    const note = notes.find((n) => n.call === decision.call);
    if (!note)
        return null;
    if (note.state !== "arrived")
        return "no risk note";
    if (note.at === undefined || note.at >= decision.at)
        return "answered before the risk note arrived";
    return `Risk: ${riskLevels[note.level]} · ${note.line}`;
}
const when = (at) => new Date(at).toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
let drawn = "";
function draw() {
    const shown = JSON.stringify([decisions, cleared, notes]);
    if (shown === drawn)
        return;
    const plans = decisions.filter((d) => askKind(d.tool) === "plan").sort((a, b) => b.at - a.at);
    const others = decisions.filter((d) => askKind(d.tool) !== "plan");
    const earlier = plans.slice(1);
    const entries = [
        ...others.map((d) => [d.at, entry(d)]),
        ...cleared.map((at) => [at, marker(at)]),
    ];
    entries.sort(([a], [b]) => b - a);
    element("decisions-list").replaceChildren(...entries.map(([, node]) => node));
    element("earlier-plans-list").replaceChildren(...earlier.map(earlierPlan));
    element("earlier-plans").hidden = earlier.length === 0;
    element("decisions-title").textContent = `Decisions (${others.length + earlier.length})`;
    hint(element("decisions-title"), "Show or hide the decisions made in this session");
    element("decisions").hidden = entries.length + earlier.length === 0;
    drawn = shown;
}
const planTitle = (decision) => (String(decision.input.plan ?? "").split("\n")[0] ?? "").replace(/^#+\s*/, "").trim() || "Plan";
function earlierPlan(decision) {
    const item = document.createElement("li");
    const open = pressable(text("button", planTitle(decision), "small quiet"), null, () => openPlan(decision));
    hint(open, "Read this plan, as it was answered");
    item.append(open, text("p", `${when(decision.at)} · ${planLine(decision)}`, "kind"));
    return item;
}
function marker(at) {
    const item = document.createElement("li");
    item.className = "cleared";
    item.append(text("span", "Cleared", "kind"), text("span", ` · ${when(at)}`, "when"));
    return item;
}
function entry(decision) {
    const item = document.createElement("li");
    item.append(text("p", `${kindText(decision)} · ${when(decision.at)} · ${sourceText(decision)}`, "kind"));
    const input = decision.input;
    const kind = askKind(decision.tool);
    if (kind === "question") {
        const answers = typeof decision.answer === "string" ? {} : decision.answer;
        for (const asked of input.questions ?? []) {
            item.append(text("p", asked.question, "asked"));
            if (asked.options)
                item.append(text("p", asked.options.map((o) => o.label).join(" / "), "options"));
            item.append(text("p", `Answer: ${answers[asked.question] ?? "none"}`, "answer"));
        }
        return item;
    }
    const detail = input.command ?? input.file_path ?? input.url ?? JSON.stringify(input);
    item.append(code(String(detail)));
    const change = permissionDiff(decision.tool, input);
    if (change)
        item.append(change);
    item.append(text("p", `Answer: ${answerText(decision)}`, "answer"));
    const risk = riskText(decision, notes);
    if (risk !== null)
        item.append(text("p", risk, "risk"));
    return item;
}
