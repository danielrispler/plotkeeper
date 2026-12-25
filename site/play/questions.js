import { askFor, sendAnswer, timedOut } from "./answer.js";
import { permissionDiff } from "./diff.js";
import { availability, code, hint, isUnavailable, pressable, text } from "./dom.js";
import { jump, jumpLabel } from "./jump.js";
import { studio } from "./state.js";
const answerLabels = { open: "Needs you", not_answered: "Not answered", answered: "Answered" };
let picks = { nonce: "", picked: new Map() };
const pickedFor = (nonce) => {
    if (picks.nonce !== nonce)
        picks = { nonce, picked: new Map() };
    return picks.picked;
};
export function questionElement(question) {
    const { questions, answer } = question;
    const ask = answer === "open" ? askFor(question) : null;
    const picked = ask === null ? new Map() : pickedFor(ask.nonce);
    const block = document.createElement("article");
    block.className = "question";
    const status = typeof answer === "string" ? answer : "answered";
    const state = text("p", answerLabels[status], "state");
    if (status === "open")
        state.dataset.state = "needs_you";
    block.append(state);
    const send = () => {
        if (ask === null || picked.size < questions.length)
            return;
        const answers = Object.fromEntries(questions.map((asked) => {
            const chosen = picked.get(asked.question) ?? [];
            return [asked.question, asked.multiSelect ? chosen : (chosen[0] ?? "")];
        }));
        void sendAnswer(ask, { answers });
    };
    const sendButton = ask !== null && (questions.length > 1 || questions.some((asked) => asked.multiSelect));
    for (const asked of questions) {
        const chosen = typeof answer === "string" ? null : (answer.answered[asked.question] ?? null);
        const choices = document.createElement("ul");
        choices.className = "choices";
        choices.append(...asked.options.map((choice) => {
            const item = document.createElement("li");
            const content = [text("span", choice.label, "label"), text("span", choice.description ?? "", "description")];
            const pickedNow = picked.get(asked.question)?.includes(choice.label) ?? false;
            if (ask !== null) {
                const button = pressable(document.createElement("button"), pickedNow, () => {
                    const labels = picked.get(asked.question) ?? [];
                    const on = !labels.includes(choice.label);
                    const next = asked.multiSelect ? labels.filter((l) => l !== choice.label) : [];
                    if (on)
                        next.push(choice.label);
                    if (next.length)
                        picked.set(asked.question, next);
                    else
                        picked.delete(asked.question);
                    for (const other of choices.querySelectorAll("li")) {
                        const label = other.querySelector(".label")?.textContent ?? "";
                        other.classList.toggle("chosen", next.includes(label));
                        other.querySelector("button")?.setAttribute("aria-pressed", String(next.includes(label)));
                    }
                    const ready = picked.size === questions.length;
                    readySend(block, ready);
                    if (!sendButton)
                        send();
                });
                button.append(...content);
                hint(button, asked.multiSelect ? "Tick or untick this choice" : "Choose this answer");
                item.append(button);
            }
            else
                item.append(...content);
            const labels = asked.multiSelect ? chosen?.split(", ") : [chosen];
            item.classList.toggle("chosen", pickedNow || (labels?.includes(choice.label) ?? false));
            return item;
        }));
        block.append(text("p", asked.header ?? "", "header"), text("p", asked.question, "asked"), choices);
        if (chosen !== null)
            block.append(text("p", `Your answer: ${chosen}`));
    }
    if (ask !== null && sendButton)
        block.append(answerButtons([["Send", send, "send"]]));
    if (ask === null && answer === "open" && timedOut(question))
        block.append(timedOutLine());
    readySend(block, picked.size === questions.length);
    return block;
}
export function decisionElement(ask) {
    const block = document.createElement("article");
    block.className = "question decision";
    const state = text("p", answerLabels.open, "state");
    state.dataset.state = "needs_you";
    block.append(state);
    const decide = (decision) => () => sendAnswer(ask, { decision });
    const input = ask.tool_input;
    const detail = input.command ?? input.file_path ?? input.url ?? JSON.stringify(input);
    block.append(text("p", "Permission", "header"), text("p", `Allow ${ask.tool_name}?`, "asked"));
    block.append(code(String(detail)));
    const change = permissionDiff(ask.tool_name, input);
    if (change) {
        change.tabIndex = 0;
        change.setAttribute("role", "region");
        change.setAttribute("aria-label", "Requested file change");
        block.append(change);
    }
    if (typeof input.description === "string")
        block.append(text("p", input.description, "description"));
    block.append(answerButtons([["Allow", decide("allow")], ["Deny", decide("deny")]]));
    return block;
}
export function planAnswers(ask) {
    const change = changeBox(ask);
    const approve = (mode) => () => sendAnswer(ask, { decision: "allow", mode });
    const row = answerButtons([
        ["Approve · auto mode", approve("auto"), "primary"],
        ["Approve · I review edits", approve("review")],
        ["Change…", change.open],
    ]);
    const changeButton = row.querySelectorAll("button")[2];
    if (changeButton)
        change.toggledBy(changeButton);
    return [row, change.box];
}
let draft = { nonce: "", open: false, text: "" };
const draftFor = (nonce) => {
    if (draft.nonce !== nonce)
        draft = { nonce, open: false, text: "" };
    return draft;
};
function changeBox(ask) {
    const kept = draftFor(ask.nonce);
    const box = document.createElement("div");
    box.className = "change";
    box.hidden = !kept.open;
    const field = document.createElement("textarea");
    field.classList.add("field");
    field.name = "change";
    field.autocomplete = "off";
    field.setAttribute("aria-label", "What should Claude change?");
    field.placeholder = "Tell Claude what to change…";
    field.value = kept.text;
    const send = pressable(text("button", "Send to Claude", "send-change primary"), null);
    const ready = () => availability(send, answerHovers["Send to Claude"], field.value.trim() ? null : "Write what to change first");
    field.addEventListener("input", () => {
        kept.text = field.value;
        ready();
    });
    send.addEventListener("click", () => {
        if (isUnavailable(send))
            return;
        void sendAnswer(ask, { decision: "deny", message: field.value.trim() });
    });
    let trigger = null;
    const toggledBy = (button) => {
        trigger = button;
        trigger.setAttribute("aria-expanded", String(kept.open));
    };
    const collapse = () => {
        kept.open = false;
        box.hidden = true;
        trigger?.setAttribute("aria-expanded", "false");
        trigger?.focus();
    };
    const cancel = pressable(text("button", "Cancel"), null, collapse);
    box.addEventListener("keydown", (event) => {
        if (event.key !== "Escape")
            return;
        event.stopPropagation();
        event.preventDefault();
        collapse();
    });
    hint(cancel, "Close the box; the plan still waits");
    ready();
    const row = document.createElement("p");
    row.className = "change-buttons";
    row.append(send, cancel);
    box.append(field, row);
    const open = () => {
        kept.open = true;
        box.hidden = false;
        trigger?.setAttribute("aria-expanded", "true");
        field.focus();
    };
    return { box, open, toggledBy };
}
export function timedOutLine() {
    const line = document.createElement("p");
    line.className = "timed-out";
    line.append(text("span", "Timed out: plotkeeper stopped waiting. Answer in the terminal."));
    const session = studio.selection?.session;
    const label = session ? jumpLabel(session.terminal) : null;
    if (session && label !== null) {
        const button = pressable(text("button", label), null, () => jump(session.id));
        hint(button, "Bring this session's terminal to the front");
        line.append(" ", button);
    }
    return line;
}
export function answerKey(dock, n) {
    const open = [...dock.querySelectorAll("ul.choices")].find((list) => list.querySelector("button") && !list.querySelector('[aria-pressed="true"]'));
    const decided = [...dock.querySelectorAll(".decision")].map((card) => card.querySelector(".answer-buttons")).find((row) => row !== null);
    const buttons = (open ?? decided)?.querySelectorAll("button");
    buttons?.[n - 1]?.click();
    focusSend(dock);
}
export function focusSend(dock) {
    dock.querySelector('.send:not([aria-disabled="true"])')?.focus();
}
function readySend(block, ready) {
    const send = block.querySelector(".send");
    if (send)
        availability(send, answerHovers.Send, ready ? null : "Choose an answer to every question first");
}
const answerHovers = {
    Send: "Send your answers to the agent",
    "Approve · auto mode": "Approve the plan; Claude goes on in auto mode",
    "Approve · I review edits": "Approve the plan; Claude asks before each edit",
    "Change…": "Tell Claude what to change; it plans again",
    "Send to Claude": "Send the plan back with what to change",
    Allow: "Let the agent make this call",
    Deny: "Refuse this call; the agent is told",
};
function answerButtons(buttons) {
    const row = document.createElement("p");
    row.className = "answer-buttons";
    const button = (label, hover, click, className = "") => {
        const node = pressable(text("button", label, `btn ${className}`.trim()), null);
        hint(node, hover);
        node.addEventListener("click", click);
        return node;
    };
    row.append(...buttons.map(([label, click, className]) => button(label, answerHovers[label], click, className)));
    readySend(row, false);
    return row;
}
