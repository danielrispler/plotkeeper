// Context mode (spec #967, "The rail (page)"; ticket #977): what the story rail shows of a session that isn't waiting on Daniel, in
// place of "Where we were" and the folded Brief, which it absorbs. The Goal, one "Now:" line, Daniel's last decision and, when he comes
// back, "since you looked"; then one fold, "N decided · N facts · #issue", with the issue's title, Decisions, Open, Design so far and the
// facts, each checked (the evidence line's) or the agent's claim (a `reported` Body line). The header's chip is here too.

import { sinceText } from "./banner.js";
import { briefNodes } from "./cards.js";
import { copyButton } from "./copy-button.js";
import { age, failure, hint, invoke, keyed, prose, text } from "./dom.js";
import { answerText, planLine, sourceText } from "./decisions.js";
import { evidenceLine, hasEvidence } from "./evidence.js";
import { askKind, type IssueTitle, type Round, type RoundPick, type Session, type SessionCards, type Since, type SummaryLine, type Turn, type Work } from "./types.js";

// Kinds of work named by more than one command or skill, by the start of the name past any plugin's prefix (Q41).
const kinds: [string, string][] = [
  ["implement", "implement"],
  ["diagnos", "diagnose"],
  ["research", "research"],
];

/** The header's chip: the planning or triage state while the session is in one, else its kind of work, mapped; null with neither. */
export function chipOf({ kind, planning }: Pick<Work, "kind" | "planning">): string | null {
  if (planning) return planning;
  if (!kind) return null;
  const name = kind.slice(kind.lastIndexOf(":") + 1);
  return kinds.find(([start]) => name.startsWith(start))?.[1] ?? kind;
}

/** A decision as Context mode lists it: what was asked, what Daniel answered, where, and when (the round's, for a round). */
export type Decided = { question: string; answer: string; where: string; at: number };
type Fact = { kind: "checked" | "claim"; text: string; source: string };
/** What Context mode shows; `now` is null for a session with no turn and no Intention. */
export type ContextFacts = {
  goal: string | null;
  now: { text: string; age: string | null } | null;
  last: Decided | null;
  decisions: Decided[];
  open: string[];
  facts: Fact[];
  fold: string;
};
/** A turn's Headline and Body as the rail reads them (`headlineOf` in `story.ts`). */
type Read = (turn: Turn) => { headline: string | null; body: SummaryLine[] };
type Input = {
  session: Pick<Session, "state" | "capabilities" | "transcript" | "turns" | "identity">;
  cards: SessionCards;
  rounds: Round[];
  read: Read;
  now: number;
};

// A plan's title: its first line, without the heading's marks.
const planTitle = (plan: unknown) => (String(plan ?? "").split("\n")[0] ?? "").replace(/^#+\s*/, "").trim() || "the plan";

// The decision history's questions and plans: a permission's answer is in the history, not here.
function fromHistory(cards: SessionCards): Decided[] {
  return cards.decisions.flatMap((decision): Decided[] => {
    const where = sourceText(decision);
    const kind = askKind(decision.tool);
    if (kind === "plan") return [{ question: `Plan: ${planTitle(decision.input.plan)}`, answer: planLine(decision), where, at: decision.at }];
    const answers = decision.answer;
    if (kind !== "question" || typeof answers !== "object") return [];
    const asked = decision.input.questions ?? [];
    if (!asked.length) return [{ question: "Question", answer: answerText(decision), where, at: decision.at }];
    return asked.map(({ question }) => ({ question, answer: answers[question] ?? "", where, at: decision.at }));
  });
}

// What a pick answered: an option by its name, the recommendation in the agent's words, Daniel's own text; null when skipped.
function picked(question: Round["questions"][number], pick: RoundPick | undefined): string | null {
  if (pick === undefined || pick.kind === "skipped") return null;
  if (pick.kind === "own") return pick.text.trim() || null;
  if (pick.kind === "recommended") return question.recommendation ?? "Your recommendation";
  return question.options[pick.option]?.name ?? null;
}

// A round answered on the page or in the terminal: each question it answered, or, kept raw, the reply as typed.
function fromRounds(rounds: Round[]): Decided[] {
  return rounds.flatMap((round): Decided[] => {
    const answer = round.answer;
    if (answer === null) return [];
    const where = answer.source === "form" ? "on the page" : "in the terminal";
    if (answer.raw !== null) return [{ question: `The round's ${round.questions.length} ${round.questions.length === 1 ? "question" : "questions"}`, answer: answer.raw, where, at: round.added_at }];
    return round.questions.flatMap((question, i) => {
      const said = picked(question, answer.picks[i]);
      return said === null ? [] : [{ question: `${question.label ?? `${i + 1}.`} ${question.question}`, answer: said, where, at: round.added_at }];
    });
  });
}

// The session's facts, newest turn first: each turn's evidence line, checked, then its `reported` Body lines, the agent's claim.
function factsOf(session: Input["session"], read: Read): Fact[] {
  return [...session.turns].reverse().flatMap((turn): Fact[] => {
    const source = turn.prompt.split("\n").map((line) => line.trim()).find(Boolean) ?? "No prompt";
    const checked: Fact[] = hasEvidence(turn, session.capabilities) ? [{ kind: "checked", text: evidenceLine(turn), source }] : [];
    const claims = read(turn).body.filter((line) => line.kind === "reported").map((line): Fact => ({ kind: "claim", text: line.text.replace(/^agent says\b:?\s*/i, ""), source }));
    return [...checked, ...claims];
  });
}

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/** Context mode's lines for `session`, from its cards (the Brief and the decision history), its rounds and its turns as `read` reads them. */
export function contextOf({ session, cards, rounds, read, now }: Input): ContextFacts {
  const last = session.turns.at(-1);
  const intention = session.state === "running" ? session.transcript.intention : null;
  // The Headline as one line: a turn's message, before its summary, may hold more.
  const headline = last ? (read(last).headline?.split("\n")[0] ?? null) : null;
  const nowLine = intention ? { text: intention, age: null } : headline && last ? { text: headline, age: last.ended_at === null ? null : age(last.ended_at, now) } : null;
  const decisions = [...fromHistory(cards), ...fromRounds(rounds)].sort((a, b) => a.at - b.at);
  const facts = factsOf(session, read);
  const issue = session.identity.issue;
  return {
    goal: cards.goal ?? cards.brief,
    now: nowLine,
    last: decisions.at(-1) ?? null,
    decisions,
    open: cards.open.map((item) => item.text),
    facts,
    fold: [`${decisions.length} decided`, plural(facts.length, "fact"), ...(issue === null ? [] : [`#${issue}`])].join(" · "),
  };
}

/** The decisions as Markdown, for "Copy as Markdown": a heading, then one line per decision with its answer and where it was given. */
export const decisionsMarkdown = (decisions: Decided[]): string =>
  `## Decisions\n\n${decisions.map(({ question, answer, where }) => `- ${question}: **${answer.replace(/\n+/g, " ")}** (${where})\n`).join("")}`;

// The issue titles the server gave, by project and issue; null for one it could not give, so it is asked once a page.
const titles = new Map<string, IssueTitle | null>();

/** Issue `issue`'s title and page in `project`, null until the server answers; the answer runs `arrived`. */
export function issueTitle(project: string, issue: number, arrived: () => void): IssueTitle | null {
  const key = `${project}#${issue}`;
  if (titles.has(key)) return titles.get(key) ?? null;
  titles.set(key, null);
  invoke("issue_title", { project, issue })
    .then((title) => {
      titles.set(key, title.url ? title : null);
      arrived();
    })
    .catch(failure("issue_title"));
  return null;
}

// Each session's rounds the server last gave, oldest first; asked again whenever the store changed.
const rounds = new Map<string, Round[]>();

/** Asks for `session`'s rounds again (the store changed); the answer runs `arrived`. */
export function askRounds(session: string, arrived: () => void) {
  invoke("rounds", { session })
    .then((given) => {
      if (JSON.stringify(given) === JSON.stringify(rounds.get(session))) return;
      rounds.set(session, given);
      arrived();
    })
    .catch(failure("rounds"));
}
/** `session`'s rounds as last given, none before the first answer. */
export const roundsOf = (session: string): Round[] => rounds.get(session) ?? [];
/** Whether the server has given `session`'s rounds yet. */
export const roundsKnown = (session: string): boolean => rounds.has(session);

// The sessions whose fold Daniel left open, so each draw of the rail draws it open again (spec #661).
const foldOpen = new Set<string>();

const line = (cls: string, label: string, ...content: (HTMLElement | string)[]) => {
  const node = text("p", "", cls);
  node.append(text("span", label, "label"), " ", ...content);
  return node;
};

type Shown = { session: string; facts: ContextFacts; since: Since | null; issue: { number: number; title: IssueTitle | null } | null; cards: SessionCards; cite: (id: string) => void };

/** Context mode's block for `session`, keyed by it, so the rail's `patch` keeps it, and its fold's state, across draws. */
export function contextElement({ session, facts, since, issue, cards, cite }: Shown): HTMLElement {
  const node = keyed(document.createElement("section"), `context ${session}`);
  node.id = "context";
  node.className = "context";
  node.setAttribute("aria-label", "Where the session stands");
  const { goal, now, last } = facts;
  if (goal) node.append(line("context-goal", "Goal", prose("span", goal)));
  if (now) node.append(line("context-now", "Now:", prose("span", now.text), ...(now.age === null ? [] : [text("span", ` · ${now.age} ago`, "age")])));
  if (last) node.append(line("context-decided", "You decided:", text("span", last.answer, "answer"), text("span", ` · ${last.question}`, "asked")));
  if (since) node.append(line("context-since", "Since you looked", sinceText(since)));
  const body = foldBody(facts, issue, cards, cite);
  if (body.length) {
    const fold = keyed(document.createElement("details"), `context-fold ${session}`);
    fold.className = "context-fold";
    fold.open = foldOpen.has(session);
    fold.addEventListener("toggle", () => (fold.open ? foldOpen.add(session) : foldOpen.delete(session)));
    const content = document.createElement("div");
    content.append(...body);
    fold.append(hint(text("summary", facts.fold), "Show or hide the issue, the decisions, what is open and the facts"), content);
    node.append(fold);
  }
  return node;
}

const slotTitle = (title: string, ...after: HTMLElement[]) => {
  const node = text("p", title, "slot-title");
  node.append(...after);
  return node;
};

// The fold: the issue's title, Decisions with "Copy as Markdown", the Brief's Open and Design so far, then the facts.
function foldBody(facts: ContextFacts, issue: Shown["issue"], cards: SessionCards, cite: (id: string) => void): HTMLElement[] {
  const nodes: HTMLElement[] = [];
  if (issue?.title) nodes.push(slotTitle(`#${issue.number}`), prose("p", issue.title.title));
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
