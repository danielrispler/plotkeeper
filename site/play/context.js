import { briefNodes } from "./cards.js";
import { copyButton } from "./copy-button.js";
import { failure, hint, invoke, keyed, prose, text } from "./dom.js";
import { answerText, planLine, sourceText } from "./decisions.js";
import { evidenceRows, hasEvidence } from "./evidence.js";
import { labelOf, pickWords } from "./rounds.js";
import { askKind } from "./types.js";
import { plural, withoutAgentSays } from "./words.js";
const kinds = [
    ["implement", "implement"],
    ["diagnos", "diagnose"],
    ["research", "research"],
];
export function chipOf({ kind, planning }) {
    if (planning)
        return planning;
    if (!kind)
        return null;
    const name = kind.slice(kind.lastIndexOf(":") + 1);
    return kinds.find(([start]) => name.startsWith(start))?.[1] ?? kind;
}
const planTitle = (plan) => (String(plan ?? "").split("\n")[0] ?? "").replace(/^#+\s*/, "").trim() || "the plan";
function fromHistory(cards) {
    return cards.decisions.flatMap((decision) => {
        const where = sourceText(decision);
        const kind = askKind(decision.tool);
        if (kind === "plan")
            return [{ question: `Plan: ${planTitle(decision.input.plan)}`, answer: planLine(decision), where, at: decision.at }];
        const answers = decision.answer;
        if (kind !== "question" || typeof answers !== "object")
            return [];
        const asked = decision.input.questions ?? [];
        if (!asked.length)
            return [{ question: "Question", answer: answerText(decision), where, at: decision.at }];
        return asked.map(({ question }) => ({ question, answer: answers[question] ?? "", where, at: decision.at }));
    });
}
function fromRounds(rounds) {
    return rounds.flatMap((round) => {
        const answer = round.answer;
        if (answer === null)
            return [];
        const where = answer.source === "form" ? "on the page" : "in the terminal";
        if (answer.raw !== null)
            return [{ question: `The round's ${round.questions.length} ${round.questions.length === 1 ? "question" : "questions"}`, answer: answer.raw, where, at: round.added_at }];
        return round.questions.flatMap((question, i) => {
            const said = pickWords(question, answer.picks[i]);
            return said === null ? [] : [{ question: `${labelOf(question, i)} ${question.question}`, answer: said, where, at: round.added_at }];
        });
    });
}
function factsOf(session, read) {
    return [...session.turns].reverse().flatMap((turn) => {
        const source = turn.prompt.split("\n").map((line) => line.trim()).find(Boolean) ?? "No prompt";
        const checked = hasEvidence(turn, session.capabilities) ? evidenceRows(turn).map((row) => ({ kind: "checked", text: row.label, source })) : [];
        const claims = read(turn).body.filter((line) => line.kind === "reported").map((line) => ({ kind: "claim", text: withoutAgentSays(line.text), source }));
        return [...checked, ...claims];
    });
}
export function contextOf({ session, cards, rounds, read }) {
    const decisions = [...fromHistory(cards), ...fromRounds(rounds)].sort((a, b) => a.at - b.at);
    const facts = factsOf(session, read);
    const issue = session.identity.issue;
    return {
        goal: cards.goal ?? cards.brief,
        last: decisions.at(-1) ?? null,
        decisions,
        open: cards.open.map((item) => item.text),
        facts,
        fold: [`${decisions.length} decided`, plural(facts.length, "fact"), ...(issue === null ? [] : [`#${issue}`])].join(" · "),
    };
}
export const decisionsMarkdown = (decisions) => `## Decisions\n\n${decisions.map(({ question, answer, where }) => `- ${question}: **${answer.replace(/\n+/g, " ")}** (${where})\n`).join("")}`;
const titles = new Map();
export function issueTitle(project, issue, arrived) {
    const key = `${project}#${issue}`;
    if (titles.has(key))
        return titles.get(key) ?? null;
    titles.set(key, null);
    invoke("issue_title", { project, issue })
        .then((title) => {
        titles.set(key, title.url ? title : null);
        arrived();
    })
        .catch(failure("issue_title"));
    return null;
}
const foldOpen = new Set();
const line = (cls, label, ...content) => {
    const node = text("p", "", cls);
    node.append(text("span", label, "label"), " ", ...content);
    return node;
};
export function contextNodes({ session, facts, issue, cards, cite }) {
    const { goal, last } = facts;
    const nodes = [];
    if (goal)
        nodes.push(line("context-goal", "Goal", prose("span", goal)));
    if (last)
        nodes.push(line("context-decided", "You decided:", text("span", last.answer, "answer"), text("span", ` · ${last.question}`, "asked")));
    const body = foldBody(facts, issue, cards, cite);
    if (body.length) {
        const fold = keyed(document.createElement("details"), `context-fold ${session}`);
        fold.className = "context-fold";
        fold.open = foldOpen.has(session);
        fold.addEventListener("toggle", () => (fold.open ? foldOpen.add(session) : foldOpen.delete(session)));
        const content = document.createElement("div");
        content.append(...body);
        fold.append(hint(text("summary", facts.fold), "Show or hide the issue, the decisions, what is open and the facts"), content);
        nodes.push(fold);
    }
    return nodes;
}
const slotTitle = (title, ...after) => {
    const node = text("p", title, "slot-title");
    node.append(...after);
    return node;
};
function foldBody(facts, issue, cards, cite) {
    const nodes = [];
    if (issue?.title)
        nodes.push(slotTitle(`#${issue.number}`), prose("p", issue.title.title));
    if (facts.decisions.length) {
        const copy = copyButton("Copy the decisions as Markdown", "Copy as Markdown: every decision, with its answer and where it was given", () => decisionsMarkdown(facts.decisions));
        const list = text("ol", "", "context-decisions");
        list.append(...facts.decisions.map(({ question, answer, where }) => {
            const item = document.createElement("li");
            const asked = prose("span", question);
            asked.className = "asked";
            item.append(asked, " ", text("span", answer, "answer"), text("span", ` · ${where}`, "where"));
            return item;
        }));
        nodes.push(slotTitle("Decisions", copy), list);
    }
    nodes.push(...briefNodes(cards, cite));
    if (facts.facts.length) {
        const list = text("ul", "", "context-facts");
        list.append(...facts.facts.map(({ kind, text: said, source }) => {
            const item = text("li", "", `fact ${kind}`);
            item.append(text("span", kind === "checked" ? "Checked" : "Agent's claim", "fact-kind"), " ", prose("span", said), text("span", ` · ${source}`, "where"));
            return item;
        }));
        nodes.push(slotTitle("Facts"), list);
    }
    return nodes;
}
