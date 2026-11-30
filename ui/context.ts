// Context mode (spec #967, "The rail (page)"; ticket #977): what the story rail shows of a session that isn't waiting on Daniel, in
// place of "Where we were" and the folded Brief, which it absorbs. The Goal, one "Now:" line, Daniel's last decision and, when he comes
// back, "since you looked"; then one fold, "N decided · N facts · #issue", with the issue's title, Decisions, Open, Design so far and the
// facts, each checked (the evidence line's) or the agent's claim (a `reported` Body line). The header's chip is here too.

import { age } from "./dom.js";
import { answerText, planLine, sourceText } from "./decisions.js";
import { evidenceLine, hasEvidence } from "./evidence.js";
import { askKind, type Round, type RoundPick, type Session, type SessionCards, type SummaryLine, type Turn, type Work } from "./types.js";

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
export type Fact = { kind: "checked" | "claim"; text: string; source: string };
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
  const headline = last ? read(last).headline : null;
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
