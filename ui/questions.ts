// An agent's question, laid out as its choices, the one Daniel chose marked. While the answer hook
// waits for it (danielrispler/Falinks#461, decision 16), its choices are buttons, chosen by click or Enter; otherwise answering
// stays in the terminal, whose dialog stays open meanwhile (#892). A permission the hook waits on gets the same card with
// allow and deny (danielrispler/Falinks#478). A plan has the plan view (#899), whose bar holds the terminal's three answers made
// here (#892). A plan or a question whose wait ended says it timed out, with the Jump to the session's terminal.

import { askFor, sendAnswer, timedOut } from "./answer.js";
import { notShown, permissionDiff } from "./diff.js";
import { availability, code, hint, isUnavailable, pressable, text } from "./dom.js";
import { jump, jumpLabel } from "./jump.js";
import { studio } from "./state.js";
import type { Ask, Question } from "./types.js";

// Whether a question is open, answered in the terminal, or not answered: its call failed, or its turn
// or its agent ended first. An open one needs Daniel, so only it takes the colour.
const answerLabels = { open: "Needs you", not_answered: "Not answered", answered: "Answered" };

// The labels picked on the card so far, by question text, for the open request `nonce`. They outlast
// the view's redraws; a new request, once this one is answered, starts afresh.
let picks = { nonce: "", picked: new Map<string, string[]>() };
const pickedFor = (nonce: string) => {
  if (picks.nonce !== nonce) picks = { nonce, picked: new Map() };
  return picks.picked;
};

// biome-ignore lint/complexity/noExcessiveLinesPerFunction: ratcheted at #554; split it rather than grow it
export function questionElement(question: Question): HTMLElement {
  const { questions, answer } = question;
  const ask = answer === "open" ? askFor(question) : null;
  const picked = ask === null ? new Map<string, string[]>() : pickedFor(ask.nonce);
  const block = document.createElement("article");
  block.className = "question";
  const status = typeof answer === "string" ? answer : "answered";
  const state = text("p", answerLabels[status], "state");
  if (status === "open") state.dataset.state = "needs_you";
  block.append(state);
  const send = () => {
    if (ask === null || picked.size < questions.length) return;
    const answers = Object.fromEntries(
      questions.map((asked) => {
        const chosen = picked.get(asked.question) ?? [];
        return [asked.question, asked.multiSelect ? chosen : (chosen[0] ?? "")];
      }),
    );
    void sendAnswer(ask, { answers });
  };
  // One single-choice question is sent by its click; anything more by "Send".
  const sendButton = ask !== null && (questions.length > 1 || questions.some((asked) => asked.multiSelect));
  for (const asked of questions) {
    const chosen = typeof answer === "string" ? null : (answer.answered[asked.question] ?? null);
    const choices = document.createElement("ul");
    choices.className = "choices";
    choices.append(
      ...asked.options.map((choice) => {
        const item = document.createElement("li");
        const content = [text("span", choice.label, "label"), text("span", choice.description ?? "", "description")];
        const pickedNow = picked.get(asked.question)?.includes(choice.label) ?? false;
        if (ask !== null) {
          // A button, so Tab and Enter choose as a click does.
          const button = pressable(document.createElement("button"), pickedNow, () => {
            const labels = picked.get(asked.question) ?? [];
            const on = !labels.includes(choice.label);
            const next = asked.multiSelect ? labels.filter((l) => l !== choice.label) : [];
            if (on) next.push(choice.label);
            if (next.length) picked.set(asked.question, next);
            else picked.delete(asked.question);
            for (const other of choices.querySelectorAll("li")) {
              const label = other.querySelector(".label")?.textContent ?? "";
              other.classList.toggle("chosen", next.includes(label));
              other.querySelector("button")?.setAttribute("aria-pressed", String(next.includes(label)));
            }
            const ready = picked.size === questions.length;
            readySend(block, ready);
            if (!sendButton) send();
          });
          button.append(...content);
          hint(button, asked.multiSelect ? "Tick or untick this choice" : "Choose this answer");
          item.append(button);
        } else item.append(...content);
        // A label may hold a comma, so only a multi-select answer is split (danielrispler/Falinks#434, decision 41).
        const labels = asked.multiSelect ? chosen?.split(", ") : [chosen];
        item.classList.toggle("chosen", pickedNow || (labels?.includes(choice.label) ?? false));
        return item;
      }),
    );
    block.append(text("p", asked.header ?? "", "header"), text("p", asked.question, "asked"), choices);
    if (chosen !== null) block.append(text("p", `Your answer: ${chosen}`));
  }
  if (ask !== null && sendButton) block.append(answerButtons([["Send", send, "send"]]));
  if (ask === null && answer === "open" && timedOut(question)) block.append(timedOutLine());
  readySend(block, picked.size === questions.length);
  return block;
}

/** A permission the answer hook waits on (danielrispler/Falinks#478): what it asks, then allow or deny. A plan has the plan view (#899). */
export function decisionElement(ask: Ask): HTMLElement {
  const block = document.createElement("article");
  block.className = "question decision";
  const state = text("p", answerLabels.open, "state");
  state.dataset.state = "needs_you";
  block.append(state);
  const decide = (decision: "allow" | "deny") => () => sendAnswer(ask, { decision });
  const input = ask.tool_input;
  // What the call does: a command, a path or a link; otherwise its whole input.
  const detail = input.command ?? input.file_path ?? input.url ?? JSON.stringify(input);
  block.append(text("p", "Permission", "header"), text("p", `Allow ${ask.tool_name}?`, "asked"));
  // The command whole, as a block (#1049); what the agent says it is for follows on its own line.
  const left = notShown(input);
  block.append(...(left ?? [code(String(detail))]));
  const change = left ? null : permissionDiff(ask.tool_name, input);
  if (change) {
    change.tabIndex = 0;
    change.setAttribute("role", "region");
    change.setAttribute("aria-label", "Requested file change");
    block.append(change);
  }
  if (typeof input.description === "string") block.append(text("p", input.description, "description"));
  block.append(answerButtons([["Allow", decide("allow")], ["Deny", decide("deny")]]));
  return block;
}

/**
 * A plan's three answers, as the terminal's (#892): Approve · auto mode, Approve · I review edits and Change…, which opens the box
 * under them. The row is `.answer-buttons`, in a `.decision`, so the answer keys press them in order (`answerKey`).
 */
export function planAnswers(ask: Ask): HTMLElement[] {
  const change = changeBox(ask);
  const approve = (mode: "auto" | "review") => () => sendAnswer(ask, { decision: "allow", mode });
  const row = answerButtons([
    ["Approve · auto mode", approve("auto"), "primary"],
    ["Approve · I review edits", approve("review")],
    ["Change…", change.open],
  ]);
  const changeButton = row.querySelectorAll("button")[2];
  if (changeButton) change.toggledBy(changeButton);
  return [row, change.box];
}

// What Daniel typed to send plan `nonce` back, and whether its box is open: they outlast the dock's redraws.
let draft = { nonce: "", open: false, text: "" };
const draftFor = (nonce: string) => {
  if (draft.nonce !== nonce) draft = { nonce, open: false, text: "" };
  return draft;
};

// The plan's Change box (#892): what to change, typed, then "Send to Claude", which sends the plan back with it, or Cancel.
function changeBox(ask: Ask) {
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
    if (isUnavailable(send)) return;
    void sendAnswer(ask, { decision: "deny", message: field.value.trim() });
  });
  // The Change… button, which says whether the box is open and takes the focus back when it closes.
  let trigger: HTMLElement | null = null;
  const toggledBy = (button: HTMLElement) => {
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
  // Esc in the box is the box's (spec #1035): it collapses, what was typed kept, and goes no further, so no layer of the map closes.
  box.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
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

/** "Timed out" (#892), and the Jump to the shown session's terminal where it has one (#880): a question's card's, and the plan view's bar. */
export function timedOutLine(): HTMLElement {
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

/**
 * Answer key `n` on the dock (#892, `studio::Answer`): choice `n` of the first question not yet chosen, else the `n`th
 * answer of the first plan or permission with answers. Once every question has a choice, "Send" takes focus, for Enter.
 */
// shortcut: a multi-select takes one choice by key; more by Tab and Enter.
export function answerKey(dock: HTMLElement, n: number) {
  const open = [...dock.querySelectorAll("ul.choices")].find((list) => list.querySelector("button") && !list.querySelector('[aria-pressed="true"]'));
  const decided = [...dock.querySelectorAll(".decision")].map((card) => card.querySelector(".answer-buttons")).find((row) => row !== null);
  const buttons = (open ?? decided)?.querySelectorAll<HTMLButtonElement>("button");
  buttons?.[n - 1]?.click();
  focusSend(dock);
}

/** The card's "Send", in `dock`, takes focus for Enter once it is available, every question having a choice. */
export function focusSend(dock: HTMLElement) {
  dock.querySelector<HTMLButtonElement>('.send:not([aria-disabled="true"])')?.focus();
}

// "Send" is enabled once every question has a choice; disabled, its hover says so.
function readySend(block: HTMLElement, ready: boolean) {
  const send = block.querySelector<HTMLButtonElement>(".send");
  if (send) availability(send, answerHovers.Send, ready ? null : "Choose an answer to every question first");
}

// What each of the card's buttons does, on its hover: a label without one does not compile.
type AnswerButton = "Send" | "Approve · auto mode" | "Approve · I review edits" | "Change…" | "Send to Claude" | "Allow" | "Deny";
const answerHovers: Record<AnswerButton, string> = {
  Send: "Send your answers to the agent",
  "Approve · auto mode": "Approve the plan; Claude goes on in auto mode",
  "Approve · I review edits": "Approve the plan; Claude asks before each edit",
  "Change…": "Tell Claude what to change; it plans again",
  "Send to Claude": "Send the plan back with what to change",
  Allow: "Let the agent make this call",
  Deny: "Refuse this call; the agent is told",
};

// The card's own buttons, each a label, its click and a class. "Send" starts disabled, until every question has a choice.
function answerButtons(buttons: [AnswerButton, () => void, string?][]): HTMLElement {
  const row = document.createElement("p");
  row.className = "answer-buttons";
  const button = (label: string, hover: string, click: () => void, className = "") => {
    const node = pressable(text("button", label, `btn ${className}`.trim()), null);
    // Send is aria-disabled until every question has a choice and says why (`readySend`, #586).
    hint(node, hover);
    node.addEventListener("click", click);
    return node;
  };
  row.append(...buttons.map(([label, click, className]) => button(label, answerHovers[label], click, className)));
  readySend(row, false);
  return row;
}
