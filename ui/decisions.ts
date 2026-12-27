// The session's decision history (danielrispler/Falinks#479): its answered questions, plans and permissions, and its
// "cleared" markers (danielrispler/Falinks#474), newest first, in a collapsed section above the turns. The decisions come
// with the cards, from the store; the markers come with the selection. A plan is read in the plan view (#901): the latest through the
// header's "Plan" link, the earlier ones under "Earlier plans" here, so the list itself holds no plan.

import { notShown, permissionDiff } from "./diff.js";
import { code, element, hint, pressable, text } from "./dom.js";
import { askKind, riskLevels, type Decision, type RiskView } from "./types.js";

let decisions: Decision[] = [];
let cleared: number[] = [];
let notes: RiskView[] = [];
// What pressing an earlier plan does: open it in the plan view, read-only (`plan-view.ts`, given by `story.ts`).
let openPlan: (decision: Decision) => void = () => {};

/** Wires the history's earlier plans to the plan view, which this file may not import. */
export function startDecisions(open: (decision: Decision) => void) {
  openPlan = open;
}

export function showDecisions(list: Decision[], noted: RiskView[]) {
  decisions = list;
  notes = noted;
  draw();
}

export function showCleared(times: number[]) {
  cleared = times;
  draw();
}

/** What Daniel answered, in words: a question's choices, or a plan's or a permission's verdict. */
export function answerText(decision: Decision): string {
  const { tool, answer } = decision;
  if (typeof answer !== "string") return Object.values(answer).join(" · ");
  if (askKind(tool) === "plan") return answer === "allow" ? "Approved" : "Sent back";
  return answer === "allow" ? "Allowed" : "Denied";
}

/** What kind of decision it was. */
export function kindText(decision: Decision): string {
  const kind = askKind(decision.tool);
  if (kind === "question") return "Question";
  return kind === "plan" ? "Plan" : `Permission · ${decision.tool}`;
}

/**
 * An answered plan's one quiet line (#892, #901), in the plan view's bar and under "Earlier plans": how it was approved, from the card's
 * mode or the terminal, or the first line of the note it was sent back with. A card's approval stored before plans had modes is "Approved".
 */
export function planLine(decision: Pick<Decision, "answer" | "mode" | "message" | "source">): string {
  const { answer, mode, message, source } = decision;
  if (answer === "allow") {
    if (mode === "auto") return "Approved · auto mode";
    if (mode === "review") return "Approved · you review edits";
    return source === "terminal" ? "Approved in the terminal" : "Approved";
  }
  const note = (message ?? "").split("\n").map((line) => line.trim()).find(Boolean);
  if (note) return `Sent back: ${note}`;
  return source === "terminal" ? "Sent back in the terminal" : "Sent back";
}

export const sourceText = (decision: Decision) => (decision.source === "card" ? "on the card" : "in the terminal");

/**
 * What the history says of a blocked command's risk note beside its answer, or `null` for a decision with no entry: the server sends one for
 * each blocked command's decision, so an ordinary Bash permission has none. The note shows only when it arrived strictly before the answer;
 * with the same millisecond, or no time, Daniel is not claimed to have seen it.
 */
export function riskText(decision: Decision, notes: RiskView[]): string | null {
  const note = notes.find((n) => n.call === decision.call);
  if (!note) return null;
  if (note.state !== "arrived") return "no risk note";
  if (note.at === undefined || note.at >= decision.at) return "answered before the risk note arrived";
  return `Risk: ${riskLevels[note.level]} · ${note.line}`;
}

const when = (at: number) =>
  new Date(at).toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });

// What the list shows, so it is drawn again only when that changed (spec #661): a plan left open stays open.
let drawn = "";
function draw() {
  const shown = JSON.stringify([decisions, cleared, notes]);
  if (shown === drawn) return;
  const plans = decisions.filter((d) => askKind(d.tool) === "plan").sort((a, b) => b.at - a.at);
  const others = decisions.filter((d) => askKind(d.tool) !== "plan");
  const earlier = plans.slice(1);
  const entries: [number, HTMLElement][] = [
    ...others.map((d): [number, HTMLElement] => [d.at, entry(d)]),
    ...cleared.map((at): [number, HTMLElement] => [at, marker(at)]),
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

// A plan's title: its first line, without the heading's marks.
const planTitle = (decision: Decision) => (String(decision.input.plan ?? "").split("\n")[0] ?? "").replace(/^#+\s*/, "").trim() || "Plan";

// An earlier plan (#901): its title, which opens it in the plan view, then when and how it was answered.
function earlierPlan(decision: Decision): HTMLElement {
  const item = document.createElement("li");
  const open = pressable(text("button", planTitle(decision), "small quiet"), null, () => openPlan(decision));
  hint(open, "Read this plan, as it was answered");
  item.append(open, text("p", `${when(decision.at)} · ${planLine(decision)}`, "kind"));
  return item;
}

function marker(at: number): HTMLElement {
  const item = document.createElement("li");
  item.className = "cleared";
  item.append(text("span", "Cleared", "kind"), text("span", ` · ${when(at)}`, "when"));
  return item;
}

function entry(decision: Decision): HTMLElement {
  const item = document.createElement("li");
  item.append(text("p", `${kindText(decision)} · ${when(decision.at)} · ${sourceText(decision)}`, "kind"));
  const input = decision.input;
  const kind = askKind(decision.tool);
  if (kind === "question") {
    const answers = typeof decision.answer === "string" ? {} : decision.answer;
    for (const asked of input.questions ?? []) {
      item.append(text("p", asked.question, "asked"));
      if (asked.options) item.append(text("p", asked.options.map((o) => o.label).join(" / "), "options"));
      item.append(text("p", `Answer: ${answers[asked.question] ?? "none"}`, "answer"));
    }
    return item;
  }
  // What the call does: a command, a path or a link; otherwise its whole input.
  const detail = input.command ?? input.file_path ?? input.url ?? JSON.stringify(input);
  const left = notShown(input);
  item.append(...(left ?? [code(String(detail))]));
  const change = left ? null : permissionDiff(decision.tool, input);
  if (change) item.append(change);
  item.append(text("p", `Answer: ${answerText(decision)}`, "answer"));
  const risk = riskText(decision, notes);
  if (risk !== null) item.append(text("p", risk, "risk"));
  return item;
}
