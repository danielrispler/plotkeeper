// The story rail, on the window's left (danielrispler/Falinks#574). A header of two lines (#444): the agent's logo, the
// session's name and a "⋯" menu, then the verdict, the mode and the phase, with the times and the model on hover. Then "now": the open question, docked, or else the
// newest summary; the current intention, boxed; the latest turn's summary. Below, a feed of turns,
// newest first, each with its prompt, summary, questions, subagents,
// checks and folded response. "Ask" sits on a file, a failed check, a subagent line and the Headline. A subagent's view shows its own line,
// questions and brief in one block.

import { modelLine, reports } from "./capabilities.js";
import { logo, logoKey, noContextNote } from "./logos.js";
import { age, availability, code, cut, element, failure, glyphOnly, hint, invoke, isUnavailable, keepOnly, keepsFold, keyed, patch, pressable, prose, revealsOnOpen, stamp, text, unhint, unseenWords } from "./dom.js";
import { askAnchor, asked, openAsk } from "./ask.js";
import { askFor, openDecisions, permissionInTerminal, timedOut, timedOutPlans } from "./answer.js";
import { rendered, renderedInline } from "./markdown.js";
import { drawSidebar } from "./list.js";
import { agentState, sessionName, showsLanded } from "./list-model.js";
import { forgetMode, railMode, type Mode } from "./banner.js";
import { chipOf, contextNodes, contextOf, issueTitle } from "./context.js";
import { evidenceElement, hasEvidence } from "./evidence.js";
import { railBriefRow } from "./rail-brief.js";
import { showCleared, showDecisions, startDecisions } from "./decisions.js";
import { decisionElement, questionElement } from "./questions.js";
import { drawPlanView, openAnswered, planRow } from "./plan-view.js";
import { askRounds, liveRoundOf, roundRows, roundRowState, roundsOf, startRounds } from "./rounds.js";
import { shortPaths } from "./paths.js";
import { checkTime, counts, estimateText, times } from "./times.js";
import { setCards, studio } from "./state.js";
import { jump, jumpLabel } from "./jump.js";
import { keysOf, titled } from "./keys.js";
import { currentMap, nameIn } from "./map.js";
import { lightTurn, revealTurn, turnLit } from "./map-agents.js";
import { OLD_TURN, oldTurn } from "./map-live.js";
import { refreshHere } from "./map-sheet.js";
import { watchSeen } from "./seen.js";
import { turnCardOf } from "./session-panel-model.js";
import { askPartLines, forgetPanel, panelElement, sessionDetails, unfoldTurn } from "./session-panel.js";
import { leaveTimeline, timelineOn } from "./timeline.js";
import { stretches, tipStore, tipText } from "./tips.js";
import {
  askKind,
  stateLabels,
  type Anchor,
  type Ask,
  type AskKind,
  type ListedCheck,
  type Question,
  type Selection,
  type SessionCards,
  type SessionState,
  type Session,
  type Subagent,
  type Turn,
  type SummaryLine,
  type TurnSummary,
} from "./types.js";
import { endedOn, shownState, withoutAgentSays, removedNodes } from "./words.js";

// What a press on a subagent's history line does: select it (`selection.ts`, given by `main.ts`).
let select: (id: string, agent: string | null) => unknown = () => {};
/** Wires the story to the selection, which it may not import. */
export function startStory(selectSession: (id: string, agent: string | null) => unknown) {
  select = selectSession;
  const details = element("session-details");
  hint(details, "Show or hide the session facts and other turns since you looked", "end");
  details.addEventListener("click", () => {
    const story = element("story");
    const scroll = story.scrollTop;
    sessionDetails.set(!sessionDetails.get());
    drawFeed();
    details.focus({ preventScroll: true });
    story.scrollTop = scroll;
  });
  // The planning view draws the selected session again when its form or the server's answers change (ticket #978).
  startRounds(() => redrawSelected());
  // Decisions sits at the panel's foot, so it opens into view (spec #661, Q33).
  revealsOnOpen(element("decisions"));
  // An earlier plan in the history opens in the plan view, read-only (#901).
  startDecisions((decision) => {
    const session = studio.selection?.session.id;
    if (session !== undefined) openAnswered(session, decision);
  });
  // The jump's hint, before a header shows it.
  hintJump();
  // A keymap read or saved after the header was drawn (on load `keymap.json` can come after the selection) moves the jump's key at once.
  window.addEventListener("settings", () => {
    const shown = studio.selection;
    if (shown) showJump(shown.session);
    else hintJump();
  });
}

// The rail with no session selected: its header empty, its dock and its cleared decisions too.
function clearView() {
  showSessionDetails(false);
  for (const id of ["chip", "issue", "state", "block", "mode", "mark", "session-name", "phase"]) element(id).textContent = "";
  element("jump").hidden = true;
  showQuestions([]);
  drawPlanView(null);
  showCleared([]);
  shownSession = null;
  forgetMode();
  forgetPanel();
}

// The header's two lines. Line 1: the agent's mark and the session's name, whole: CSS ends it in "…" when it is too long, and the full
// name is its hover text (#444). Line 2: the verdict, the kind of block when the session needs Daniel, the permission mode and, only
// while it runs, the estimate. The hover gives the estimate in full, then the times and the model, counted at the hover.
function showHeader(session: Session, agent: Subagent | null) {
  const [label, state] = agent === null ? [stateLabels[shownState(session)], session.state] : agentState(session, agent);
  const stepSpan = (agent ?? session).step_span;
  // A landed task's session at your turn, idle or ended says so in words (#53, Landed).
  element("state").textContent = agent === null && showsLanded(state, session.landed) ? "Landed" : label;
  element("state").dataset.state = state;
  const open = session.questions.filter((question) => question.agent === (agent?.id ?? null));
  cut(element("block"), (state === "needs_you" ? blockKind(open, openDecisions()) : null) ?? "");
  // A subagent runs in its session's mode.
  element("mode").textContent = reports(session, "permission_mode") ? modeText(session.permission_mode) : "";
  // The agent's logo, titled with its model line when it has one (#158); agy's keeps its note that it has no context size.
  const key = logoKey(session);
  const title = [agent === null ? modelLine(session) : "", noContextNote(session)].filter(Boolean).join("\n");
  element("mark").replaceChildren(logo(key, title || undefined, "story"));
  // The chip and the linked issue (spec #967, Q23, Q41): the planning or triage state over the kind of work, and the issue as a link to
  // its page once the server has it.
  element("chip").textContent = agent === null ? (chipOf(session.work) ?? "") : "";
  // The issue shows once (spec #998): in the title when the name leads with "#N · ", as its link there, else on line 2. The name, the
  // block's kind and the estimate may be cut at a narrow rail: each scrolls in place on hover.
  const issue = agent === null ? session.identity.issue : null;
  const lead = `#${issue} · `;
  const whole = sessionName(session);
  const titled = issue !== null && whole.startsWith(lead);
  const slot = element("issue");
  const named = element("session-name");
  if (issue !== null && titled) {
    slot.replaceChildren();
    named.replaceChildren(issueNode(session, issue), text("span", ` · ${whole.slice(lead.length)}`));
    cut(named);
  } else {
    slot.replaceChildren(...(issue === null ? [] : [issueNode(session, issue)]));
    cut(named, whole);
  }
  const estimate = agent === null && shownState(session) === "running" ? estimateText(session.work) : "";
  cut(element("phase"), estimate);
  // The model and effort the session runs at (danielrispler/Falinks#517, decision 8); none for a subagent, whose transcript the studio does not read.
  const effort = session.transcript.effort;
  const runsAt = agent === null ? [modelLine(session), effort && `effort ${effort}`].filter(Boolean).join(" · ") : "";
  // The phase and estimate in full, which a narrow rail may cut (spec #658), then the times and the model, counted when the header is drawn
  // (spec #582); #headline is no button, so its hint opens once #586's pointer path is in.
  const now = Date.now();
  hint(element("headline"), [estimate, ...times(session, stepSpan).map(([, draw]) => draw(now)), runsAt].filter(Boolean).join(" · "));
  showJump(session);
}

// In Context mode the disclosure and its facts follow the first line's actions, in tab and reading order.
function showSessionDetails(context: boolean) {
  const disclosure = element("session-disclosure");
  disclosure.hidden = !context;
  const meta = element("session-meta");
  const parent = context ? disclosure : element("headline");
  if (meta.parentNode !== parent) parent.append(meta);
  const expanded = sessionDetails.get();
  element("session-details").setAttribute("aria-expanded", String(expanded));
  const folded = context && !expanded;
  for (const id of ["chip", "issue", "phase"]) element(id).hidden = folded;
  const state = element("state");
  state.hidden = folded && state.dataset.state !== "needs_you";
  element("block").hidden = state.hidden;
}

// The session's linked issue in the header: "#935", a link to its page once `gh` gave it, with its title in its hint.
function issueNode(session: Session, issue: number): HTMLElement {
  const title = issueTitle(session.project, issue, redrawSelected);
  if (title === null) return text("span", `#${issue}`);
  const link = text("a", `#${issue}`, "issue-link");
  link.setAttribute("href", title.url);
  link.setAttribute("target", "_blank");
  link.setAttribute("rel", "noreferrer");
  hint(link, `#${issue} ${title.title}, on GitHub`);
  return link;
}

// Draws the selected session again, as an answer it waited on arrived.
const redrawSelected = () => showView(studio.selection);

// The jump's hint, with the key the keymap binds it to now.
const hintJump = () => hint(element("jump"), titled(studio.files.keymap, "Bring this session's terminal to the front", "studio::JumpToTerminal"));

// Jump (spec #873, ticket #880): "Open in <app>" with its key, as the keymap binds it now, drawn at each draw of the header, so it comes,
// renames and goes as the session's terminal changes; none for a terminal whose app the core doesn't know, or off macOS.
function showJump(session: Session) {
  const button = element("jump");
  const label = jumpLabel(session.terminal);
  button.hidden = label === null;
  if (label === null) return;
  const keymap = studio.files.keymap;
  const key = keysOf(keymap, "studio::JumpToTerminal")[0];
  const kbd = key === undefined ? null : text("kbd", key);
  // The key is in the hint too, so a screen reader hears the label alone.
  kbd?.setAttribute("aria-hidden", "true");
  button.replaceChildren(...(kbd ? [label, kbd] : [label]));
  hintJump();
  button.onclick = () => jump(session.id);
}

// The "⋯" menu's actions, for a session's own view.
function showActions(session: Session, agent: Subagent | null) {
  const own = agent === null;
  // Rename and Hide give the focus back to ⋯ when their dialog closes (spec #1035): it is focused before the dialog opens, and a
  // closing modal dialog puts the focus back where it was.
  const fromMenu = (ask: () => unknown) => () => {
    element("rail-more").focus();
    return ask();
  };
  element("rename").hidden = !own;
  element("rename").onclick = fromMenu(() => askName(session));
  element("mark-unseen").hidden = !own || session.state !== "your_turn" || session.unseen === true;
  element("mark-unseen").onclick = () => void invoke("mark_unseen", { id: session.id }).catch(failure("mark_unseen", "error"));
  element("hide").hidden = !own;
  element("hide").onclick = fromMenu(() => askHide({ id: session.id, name: sessionName(session) }).catch(report));
}

// The step the agent is on: its tool, its detail with long paths shortened, and its full command, folded.
function showStep(session: Session, agent: Subagent | null) {
  const step = (agent ?? session).last_step;
  element("tool").textContent = step?.tool ?? (agent === null ? session.returned : null) ?? "No step yet";
  const [detail, fullDetail] = shortPaths(step?.detail ?? "");
  element("detail").textContent = detail;
  // A shortened path says itself whole in a hint; a detail that is not shortened has none, and drops one left from the last draw.
  if (fullDetail) hint(element("detail"), fullDetail);
  else unhint(element("detail"));
  element("command").textContent = step?.command ?? "";
  element("step").classList.toggle("has-command", Boolean(step?.command));
  // Without a command the step has nothing to unfold, but its line keeps its hover, the full path among it (#220).
  const stepLine = element("step-line");
  hint(stepLine, step?.command ? "Show or hide the step's full command" : "The step the agent is on");
  stepLine.onclick = (event) => void (step?.command || event.preventDefault());
}

export function showView(selected: Selection | null) {
  hint(element("step-line"), "The step the agent is on");
  hint(element("unavailable-summary"), "Why only the steps are shown");
  element("empty").hidden = selected !== null;
  element("view").hidden = selected === null;
  element("rail-more").hidden = selected === null;
  watchReading(selected?.session ?? null);
  if (selected === null) return clearView();
  const session = selected.session;
  const agent = session.agents.find((a) => a.id === selected.agent) ?? null;
  // The mode, decided when the session is selected and held while Daniel reads (ticket #977), before the plan view reads it.
  railMode(session);
  showHeader(session, agent);
  element("view").toggleAttribute("data-agent", agent !== null);
  showActions(session, agent);
  showStep(session, agent);
  showIntention(storyOf(session, agent));
  showTip(session);
  // Opening another session retries its turns whose summary write failed, and asks for its rounds, before the planning view decides,
  // from rounds it knows are fresh, which round was there at the selection.
  if (session.id !== shownSession) {
    shownSession = session.id;
    failedTurns.clear();
    askRounds(session.id, redrawSelected, true);
    askPartLines(session.id, drawFeed);
  }
  drawDock(selected);
  drawPlanView(selected);
  showCleared(agent === null ? session.cleared : []);
  // A subagent's view has no intention of its own: its written summary takes that line (danielrispler/Falinks#535).
  if ((agent?.id ?? null) !== shownAgent) {
    shownAgent = agent?.id ?? null;
    failed.clear();
  }
  if (agent !== null) {
    element("intention-text").textContent = agentSummaries.get(agent.id) ?? "";
    if (agent.ended_at !== null) summarize(agent.id);
  }
  drawFeed();
}

// The read point (#1019, "The read point"): a session whose turns ended past its read point, in any state (an answer from the dock while it
// needs Daniel included), is seen once its story has been on screen about 5 s while Daniel pointed at, pressed, scrolled, typed in or
// focused it (`seen.ts`), never on a glance. One watch per session, so the rail's redraws keep it; it ends when nothing ended is unseen or
// another is selected. A watch fires once: when its see has settled and a draw still shows ended turns past the read point (the studio
// refused it, or Daniel marked the session unseen and selected it again), a new watch starts.
const readAfter = 5000;
let reading: { session: string; stop: () => void; settled: boolean } | null = null;
// How many of the session's turns have ended: those before the first still running.
const endedTurns = (turns: Turn[]) => {
  const running = turns.findIndex((turn) => turn.ended_at === null);
  return running < 0 ? turns.length : running;
};
function watchReading(session: Session | null) {
  const id = session !== null && endedTurns(session.turns) > session.seen ? session.id : null;
  if (reading !== null && reading.session === id && !reading.settled) return;
  reading?.stop();
  reading = null;
  if (id === null) return;
  // Timeline mode moves the read point only on reaching its last turn (spec #1085): the watch waits while it is on.
  const active = () => document.body.dataset.panel === "story" && studio.selection?.session.id === id && !timelineOn();
  const watch = { session: id, stop: () => {}, settled: false };
  const onSeen = () =>
    void invoke("see_session", { id })
      .catch(failure("see_session"))
      .finally(() => {
        watch.settled = true;
      });
  watch.stop = watchSeen(element("story"), { active, onSeen, interaction: true, after: readAfter });
  reading = watch;
}

// The session's permission mode on the rail's line (danielrispler/Falinks#541), never only on hover, as it is a safety
// fact; nothing for the default mode, or before an event names one.
const modes: Record<string, string> = { auto: "auto mode", plan: "plan mode", acceptEdits: "accept edits", bypassPermissions: "bypass permissions" };
const modeText = (mode: string | null) => (!mode || mode === "default" ? "" : (modes[mode] ?? mode));

// The subagent summaries the writer gave (danielrispler/Falinks#535), by subagent id, those being written, and those
// whose call failed while the subagent stays open, so a redraw does not ask again.
const agentSummaries = new Map<string, string>();
const writing = new Set<string>();
const failed = new Set<string>();
let shownAgent: string | null = null;
let shownSession: string | null = null;

// Asks the server for subagent `id`'s summary: the store's, or one writer call now. A failed call
// leaves its name and first line, and the next opening asks again.
function summarize(id: string) {
  if (agentSummaries.has(id) || writing.has(id) || failed.has(id)) return;
  writing.add(id);
  invoke("agent_summary", { agentId: id })
    .then((summary) => {
      if (summary === null) return void failed.add(id);
      agentSummaries.set(id, summary);
      if (studio.selection?.agent === id) element("intention-text").textContent = summary;
      else drawFeed();
    })
    .catch((e) => {
      failed.add(id);
      failure("subagent summary")(e);
    })
    .finally(() => writing.delete(id));
}

export type HistoryEntry = { agent: string; purpose: string; asked: string; result: string; details: string };

/**
 * A session's subagent history (danielrispler/Falinks#535): every subagent it ran, newest first, faded ones too. Each
 * entry's purpose is its name and its prompt's first line; its result is its written summary, else
 * its last message's first line, or its status when it failed or has none yet.
 */
export function subagentHistory(session: Pick<Session, "agents" | "capabilities">, summaries: Map<string, string>, now = Date.now()): HistoryEntry[] {
  return [...session.agents]
    .sort((a, b) => b.started_at - a.started_at)
    .map((a) => ({
      agent: a.id,
      purpose: a.name,
      asked: a.asked ?? "",
      result: summaries.get(a.id) ?? ((a.failed || !reports(session, "replies") ? null : a.result) || a.status),
      details: [a.agent_type, age(a.started_at, a.ended_at ?? now), a.kind].filter(Boolean).join(" · "),
    }));
}

// A subagent's entry in the turn that ran it, its chip; its click opens that subagent.
export function historyElement(session: string, entry: HistoryEntry): HTMLElement {
  const button = pressable(document.createElement("button"), null, () => void select(session, entry.agent));
  button.classList.add("subagent");
  // The purpose, the asked line and the kind line are cut text that scrolls in place (#825); the status keeps its width.
  const lines = [cut(text("span", entry.purpose, "asked")), ...(entry.asked ? [cut(prose("span", entry.asked))] : [])];
  button.append(...lines, prose("span", entry.result), cut(text("span", entry.details, "kind")));
  button.setAttribute("data-key", `subagent-${session}-${entry.agent}`);
  hint(button, [entry.purpose, entry.asked, entry.result, entry.details].filter(Boolean).join(" · "));
  const item = keyed(document.createElement("li"), `subagent-item ${session} ${entry.agent}`);
  item.append(button, askAnchor(session, { kind: "subagent", agent: entry.agent }, `the subagent ${entry.purpose}`));
  return item;
}

/**
 * The kind of block a session needs Daniel for: the first open plan or permission request by its tool, else a question;
 * null when none is open.
 */
export function blockKind(questions: Pick<Question, "answer">[], decisions: Pick<Ask, "tool_name">[]): AskKind | null {
  const [decision] = decisions;
  if (decision) return askKind(decision.tool_name);
  return questions.some((question) => question.answer === "open") ? "question" : null;
}

/**
 * A turn's Headline and Body lines (danielrispler/plotkeeper#115, #116): the writer's, when the summary has them; a summary
 * stored before them is adapted, its first line the Headline and the rest `reported` lines. Until the summary arrives, for a
 * turn with none, and when the guards stripped its Headline (empty), the Headline is the first line of the final response.
 */
export type BodyLine = SummaryLine;
/** A `reported` line's text with one "Agent says:" prefix, whether or not the writer wrote the phrase into the line. */
export const reportedText = (text: string) => `Agent says: ${withoutAgentSays(text)}`;
export function headlineOf(summary: TurnSummary | null, message: string | null): { headline: string | null; body: BodyLine[] } {
  const stored = summary?.summary;
  if (stored && stored.headline != null) {
    return { headline: stored.headline.trim() || message?.trim() || null, body: stored.lines ?? [] };
  }
  const lines = (summary?.summary.summary ?? "").split("\n").map((line) => line.trim()).filter(Boolean);
  if (lines[0]) return { headline: lines[0], body: lines.slice(1).map((text) => ({ kind: "reported", text })) };
  return { headline: message?.trim() || null, body: [] };
}

/**
 * A folded turn's line (danielrispler/plotkeeper#117): Daniel's prompt (its first line, which the style cuts to fit) and the
 * Headline, with one mark: a check that ended failed. A check's status is its last run's, so a failure the agent fixed leaves no mark.
 */
export type FoldedLine = { prompt: string; headline: string | null; failed: boolean };
export function foldedLine(turn: Pick<Turn, "prompt" | "checks">, headline: string | null): FoldedLine {
  const prompt = turn.prompt.split("\n").map((line) => line.trim()).find(Boolean) ?? "No prompt";
  return { prompt, headline, failed: turn.checks.some((check) => check.status === "failed") };
}

// What a turn's prompt is labelled: a wake-up's returning task, never Daniel's prompt (#675).
export function askedLabel(turn: Pick<Turn, "wake_up">): "Woken by" | "You asked" {
  return turn.wake_up ? "Woken by" : "You asked";
}

/**
 * What "now" holds in each state: one thing per state. While running, what Daniel asked and the intention, boxed.
 * At your turn (and idle or ended), what he asked, the Headline, the Body lines and the full response, with no
 * intention box. When the session needs him, the intention small as "why it asks", and the turn's facts so far.
 */
export type Now = { asked: string | null; intention: "box" | "why" | null; headline: string | null; body: BodyLine[]; soFar: boolean; fullResponse: boolean };
export function nowOf(
  state: SessionState,
  turn: { prompt: string; message: string | null },
  summary: TurnSummary | null,
): Now {
  if (state === "running") return { asked: turn.prompt, intention: "box", headline: null, body: [], soFar: false, fullResponse: false };
  if (state === "needs_you") return { asked: null, intention: "why", headline: null, body: [], soFar: true, fullResponse: false };
  return { asked: turn.prompt, intention: null, ...headlineOf(summary, turn.message), soFar: false, fullResponse: true };
}

// The Wait tip (#523): one per Running stretch of the session, at the foot of its Intention box; gone at any other state.
const tipFor = stretches(tipStore);
function showTip(session: Session) {
  const map = currentMap();
  const context = { map: map !== null, brief: (map?.state.ready ?? []).length > 0, trees: reports(session, "turn_trees") };
  const tip = tipFor(session, studio.listed, context, studio.files.settings.tips);
  const line = tip ? tipText(tip, studio.files.keymap) : "";
  Object.assign(cut(element("tip"), line), { hidden: tip === null });
}

// After this many steps the intention dims, as it may no longer say what the agent does (danielrispler/Falinks#472).
const FRESH_STEPS = 5;

// The intention, boxed as the anchor of "now" (mockup C), its age, and the mark when the transcript is
// unreadable.
function showIntention(story: Session["transcript"] | null) {
  const steps = story?.steps_ago ?? 0;
  element("intention-text").textContent = story?.intention ?? "";
  element("intention-age").textContent = steps === 0 ? "" : `· ${steps} ${steps === 1 ? "step" : "steps"} ago`;
  element("intention").classList.toggle("old", steps > FRESH_STEPS);
  element("unavailable").hidden = !story?.unavailable;
  element("unavailable-why").textContent = story?.unavailable ? `The transcript cannot be read: ${story.unavailable}.` : "";
}

/** The transcript the rail tells: none for a subagent's, which the studio does not read. */
const storyOf = (session: Session, agent: unknown) => (agent === null ? session.transcript : null);

/** What the rail draws for `selected`: its latest turn, which "now" tells, and the feed. */
function railOf({ session, agent }: Selection) {
  const own = agent === null;
  const turns = own ? session.turns : [];
  const blocks = feedTurns(turns, {
    // A subagent's view: its session's subagents are not its own.
    agents: own ? session.agents : [],
    questions: session.questions.filter((question) => question.agent === agent),
  });
  return { latest: own ? (turns.at(-1) ?? null) : null, blocks };
}

/**
 * When the event `id` was written at: the part after its `@`, in Unix ms (the core's `card_time`). A design line's citation may name a
 * card stored before cards were retired.
 */
export const cardTime = (id: string) => Number(id.slice(id.lastIndexOf("@") + 1)) || 0;

/** The index of the turn that runs at `at`: the latest that started at or before it, else null. */
export function turnAt(turns: Pick<Turn, "started_at">[], at: number): number | null {
  let index = turns.length - 1;
  while (index >= 0 && (turns[index]?.started_at ?? 0) > at) index--;
  return index < 0 ? null : index;
}

/**
 * A block of the feed: turn `index` and what started in it, newest first. `index` is null for the
 * block of what started in no turn, such as a subagent's view, whose session's turns are not its own.
 */
export type FeedTurn = {
  index: number | null;
  turn: Turn | null;
  agents: Subagent[];
  questions: Question[];
};

/**
 * The feed (danielrispler/Falinks#574): one block per turn, newest first, each holding the subagents and questions the core put in it.
 * What has no turn goes in one last block, so nothing is lost.
 */
export function feedTurns(
  turns: Turn[],
  { agents, questions }: Pick<FeedTurn, "agents" | "questions">,
): FeedTurn[] {
  const blocks: FeedTurn[] = [...turns.map((turn, index) => ({ index, turn })), { index: null, turn: null }].map((b) => ({
    ...b,
    agents: [],
    questions: [],
  }));
  const rest = blocks[turns.length] ?? { index: null, turn: null, agents: [], questions: [] };
  const at = (index: number | null) => (index !== null && blocks[index]) || rest;
  // Each list is oldest first; the blocks show the newest first.
  for (const agent of [...agents].sort((a, b) => b.started_at - a.started_at)) at(agent.turn).agents.push(agent);
  for (const question of [...questions].reverse()) at(question.turn).questions.push(question);
  blocks.pop();
  const empty = !rest.agents.length && !rest.questions.length;
  return [...blocks.reverse(), ...(empty ? [] : [rest])];
}

// The turn summaries the store gave (danielrispler/Falinks#526), by turn id, null for a turn with none yet, and those
// being asked for. With summaries written on open, asking writes a waiting turn's summary, a
// `claude -p` call, so the asks go one at a time (danielrispler/Falinks#574). Those whose write failed wait for the next
// opening of their session, not the next redraw.
const summaries = new Map<string, TurnSummary | null>();
const asking = new Set<string>();
const failedTurns = new Set<string>();

/** A queue that runs `run` on each pushed id in order, one in flight at a time. */
export function oneAtATime(run: (id: string) => Promise<void>): (id: string) => void {
  const queue: string[] = [];
  let busy = false;
  const next = () => {
    const id = busy ? undefined : queue.shift();
    if (id === undefined) return;
    busy = true;
    run(id)
      .catch(failure("queued run"))
      .finally(() => {
        busy = false;
        next();
      });
  };
  return (id) => {
    queue.push(id);
    next();
  };
}

const askSummary = oneAtATime((id) =>
  invoke("turn_summary", { id })
    .then((summary) => {
      summaries.set(id, summary);
    })
    .catch((e) => {
      failedTurns.add(id);
      failure("turn summary")(e);
    })
    .finally(() => {
      asking.delete(id);
      drawFeed();
      // The list's unseen rows show this Headline (#382).
      drawSidebar();
    }),
);

// Turn `id`'s summary, asked for once; the answer draws the feed again. The feed asks for the newest
// turn first, so its summary is written first.
function summaryOf(id: string): TurnSummary | null {
  if (summaries.has(id) || asking.has(id) || failedTurns.has(id)) return summaries.get(id) ?? null;
  asking.add(id);
  askSummary(id);
  return null;
}

/** The Headline of a session's latest turn, or the error it ended on (#1672), for the list's unseen rows; null when it has no turn. */
export function lastHeadline(session: Pick<Session, "state" | "turns" | "transcript">): string | null {
  return turnHeadline(session, session.turns.length - 1);
}

// A new card store revision may hold a summary that was missing: ask again for those.
function forgetMissingSummaries() {
  for (const [id, summary] of summaries) if (summary === null) summaries.delete(id);
}

// The folded blocks Daniel opened, by key, which outlast the feed's redraws, and the older turns'
// replies, fetched at their first opening.
const opened = new Set<string>();
// The past rows drawn so far, by key: the first draw of one unfolds it when its Headline's Ask box is open or answered (spec #661, Q29).
const drawnPast = new Set<string>();
const replies = new Map<string, string>();

/**
 * Drops what the story kept of sessions no longer listed: their turns' summaries and failed writes, their subagents' summaries and
 * failed writes, and their opened blocks and fetched replies. What is being asked for now is left to finish.
 */
export function forgetStories(sessions: Session[]) {
  const turns = new Set(sessions.flatMap((session) => session.turns.flatMap((turn) => turn.id ?? [])));
  const agents = new Set(sessions.flatMap((session) => session.agents.map((agent) => agent.id)));
  const listed = (key: string) => sessions.some((session) => key.startsWith(`${session.id} `));
  for (const cache of [summaries, failedTurns]) keepOnly(cache, (id) => turns.has(id));
  for (const cache of [agentSummaries, failed]) keepOnly(cache, (id) => agents.has(id));
  for (const cache of [opened, drawnPast, replies]) keepOnly(cache, listed);
}

// A folded block keyed `key`, open while Daniel keeps it open; `onOpen` runs at each opening. `hover` says what it holds.
function folded(key: string, title: string, hover: string, body: HTMLElement[], onOpen?: () => void): HTMLElement {
  const node = keyed(document.createElement("details"), `fold ${key}`);
  node.className = "fold";
  const summary = text("summary", title);
  keepsFold(node, summary, () => opened.has(key), (open) => (open ? opened.add(key) : opened.delete(key)));
  summary.setAttribute("data-key", `fold-${key}`);
  node.append(hint(summary, hover), ...body);
  node.addEventListener("toggle", () => {
    if (node.open) onOpen?.();
  });
  return node;
}

// "Now" (danielrispler/plotkeeper#116): what the latest turn's state puts above the feed. While running, what Daniel asked;
// the intention's box shows while running, small as "why it asks" when the session needs him, and not at all once
// the turn ended. A subagent's view and a turn-less session keep the box. In Context mode the session panel's live row holds the
// intention and the step (#1023): the box keeps only a Wait tip or the note that only the steps are shown. `state` is the session's own,
// which Decision mode's hold may outlast: a request already answered is no longer why it asks, and a turn over has no step (#1463).
function drawNow(session: Session | null, latest: Turn | null, context: boolean | null, state: SessionState | null = null): Now | null {
  const now = session && latest && !context ? nowOf(session.state, latest, latest.id ? summaryOf(latest.id) : null) : null;
  element("intention-line").hidden = context === true;
  const over = now?.intention === "why" && state !== "needs_you" && state !== "running";
  element("step").hidden = context === true || over;
  const prompted = now && latest && session?.state === "running" ? [text("p", askedLabel(latest), "label"), text("p", latest.prompt || "No prompt", "prompt")] : [];
  patch(element("now-asked"), prompted);
  element("intention").hidden = context || (over && !session?.transcript.intention) ? element("tip").hidden && element("unavailable").hidden : now !== null && now.intention === null;
  element("intention-label").hidden = now?.intention !== "why";
  element("intention-label").textContent = state === "needs_you" ? "Why it asks" : "Latest from the agent";
  return now;
}

/**
 * A check line: its outcome, its command, and how long it took or, while it runs, its time against
 * its typical time. No colour, as colour is only for "needs you".
 */
export function checkElement(line: ListedCheck): HTMLElement {
  const item = document.createElement("li");
  const label = line.status === "running" ? "Running" : "Failed";
  const time = counts(text("span", "", "check-time"), (now) => checkTime(line, now), `check ${line.statement} ${line.started_at}`);
  item.append(text("span", label, "outcome"), cut(code(line.statement)), time);
  return item;
}

// A block's subagents, in the latest turn each one line: its name, result and times.
function subagentsOf(session: Session, block: FeedTurn, now: Now | null): HTMLElement[] {
  if (!block.agents.length) return [];
  const list = document.createElement("ol");
  list.className = "subagents";
  const entries = subagentHistory({ agents: block.agents, capabilities: session.capabilities }, agentSummaries).map((e) =>
    now ? { ...e, asked: "" } : e,
  );
  list.append(...entries.map((entry) => historyElement(session.id, entry)));
  return [list];
}

// A turn's checks, as its list names them.
function checksOf(turn: Turn | null): HTMLElement[] {
  const checksShown = turn?.listed ?? [];
  if (!checksShown.length) return [];
  const list = document.createElement("ul");
  list.className = "checks";
  list.append(...checksShown.map(checkElement));
  return [list];
}

/**
 * The reply as Full response shows it (spec #661, Q32): when the turn's Headline is its message, the reply's first line, that line is
 * left out, so the fold never opens on the sentence the Headline already shows. A stored Headline leaves the reply whole.
 */
function belowHeadline(reply: string, summary: TurnSummary | null, message: string | null): string {
  const stored = summary?.summary;
  const own = stored?.headline != null ? stored.headline.trim() : (stored?.summary ?? "").trim();
  const headline = message?.trim();
  if (own || !headline) return reply;
  const lines = reply.split("\n");
  const first = lines.findIndex((line) => line.trim() !== "");
  if (first < 0 || lines[first]?.trim() !== headline) return reply;
  return lines.slice(first + 1).join("\n").trim();
}

// The full response, folded: the latest turn's from the transcript, an older one's fetched at its first opening. None for a turn with
// neither, nor for the latest turn when its reply was only its Headline; an older turn's fold says so once its reply is fetched. `title` is
// the fold's name and `part` ends its key, so the panel's fold opens and closes apart from the feed's.
function responseFold(session: Session, turn: Turn, index: number | null, key: string, title = "Full response", part = "response"): HTMLElement | null {
  const latest = index !== null && index === session.turns.length - 1;
  const summary = turn.id ? summaryOf(turn.id) : null;
  const below = (reply: string) => belowHeadline(reply, summary, turn.message);
  // The Headline is the final reply's first line, so only the last of the newest turn's texts can hold it.
  const all = latest ? session.transcript.responses : [];
  const responses = all.map((t, i) => (i === all.length - 1 ? below(t) : t)).filter((t) => t.trim() !== "");
  if (!(latest ? responses.length : turn.id)) return null;
  const body = document.createElement("div");
  const fill = (texts: string[]) => body.replaceChildren(...texts.map((t) => rendered("div", t, "response")));
  const fillReply = (reply: string) => {
    const left = below(reply);
    if (left || !reply.trim()) fill([left]);
    else body.replaceChildren(text("p", "The reply was only its Headline.", "response-only"));
  };
  const fetched = replies.get(key);
  if (latest) fill(responses);
  else if (fetched !== undefined) fillReply(fetched);
  const fetchReply = () => {
    if (latest || index === null || replies.has(key)) return;
    invoke("turn_reply", { id: session.id, index })
      .then((reply) => {
        replies.set(key, reply ?? "");
        fillReply(reply ?? "");
      })
      .catch(failure("turn_reply"));
  };
  const fold = folded(`${key} ${part}`, title, "Show or hide the agent's whole reply", [body], fetchReply);
  if (fold.hasAttribute("open")) fetchReply();
  return fold;
}

// One block of the feed. The newest turn's summary is at the top, so its block leaves it out.
function turnContent(session: Session, block: FeedTurn, now: Now | null): HTMLElement {
  const { turn, index } = block;
  const node = document.createElement("li");
  node.className = now ? "turn now-turn" : "turn";
  const key = `${session.id} ${index ?? "rest"}`;
  // While running, "now" holds what Daniel asked.
  if (turn && !(now && session.state === "running")) {
    // A prompt can be a whole question: a hint holds it, not a scroll.
    const prompt = text("p", turn.prompt || "No prompt", "prompt");
    prompt.setAttribute("data-key", `prompt-${key}`);
    hint(prompt, turn.prompt || "No prompt");
    node.append(...(now?.asked ? [text("p", askedLabel(turn), "label")] : []), prompt);
  }
  if (now?.soFar) node.append(text("p", "So far this turn", "label"));
  const summary = turn?.id ? summaryOf(turn.id) : null;
  const bodyLine = (line: BodyLine) =>
    // A `reported` line is the agent's claim, which no recorded fact shows.
    rendered("li", line.kind === "reported" ? reportedText(line.text) : line.text, line.kind);
  // An earlier turn's Body is derived as the folded line's Headline is, which that line already shows.
  const lines = (now ?? (turn ? headlineOf(summary, turn.message) : null))?.body ?? [];
  // The error a turn ended on comes before its Headline (#1672); a past row says it on its line.
  const error = now && endedOn(session, index);
  if (error) node.append(text("p", error.line, `headline-text${error.failed ? " turn-failed" : ""}`));
  if (now) {
    if (now.headline) {
      node.append(rendered("p", now.headline, "headline-text"));
      if (index !== null) node.append(headlineAsk(session, index));
    }
  } else if (turn && index !== null) {
    // A past row's Headline is on its line; its Ask box is the one made while the turn was newest, answer and all (spec #661, Q7).
    node.append(headlineAsk(session, index));
  }
  // The evidence line, under the Headline: a running turn shows only a check that ended failed.
  if (turn && index !== null && hasEvidence(turn, session.capabilities)) {
    const line = evidenceElement(session, index, turn, { only: session.state === "running" && now ? "failed" : "all" });
    if (line) node.append(line);
  }
  if (turn) node.append(...turnMapNodes(session, turn, now !== null && index !== null));
  // A PR brief waiting for this session's PR: one quiet row in the newest turn, which opens it on the Map view.
  if (now && index !== null) {
    const row = railBriefRow(session, drawFeed);
    if (row) node.append(row);
  }
  // The Body shows whole.
  if (lines.length) {
    const list = document.createElement("ul");
    list.className = "body-lines";
    list.append(...lines.map(bodyLine));
    node.append(list);
  }
  node.append(...removedNodes(summary?.removed));
  node.append(...block.questions.filter((q) => q.answer === "not_answered").map((q) => keyed(questionElement(q), `question ${q.tool_use_id}`)));
  node.append(...subagentsOf(session, block, now), ...checksOf(turn));
  const response = turn ? responseFold(session, turn, index, key) : null;
  if (response) node.append(response);
  return node;
}

/**
 * A turn before the newest (danielrispler/plotkeeper#117): one line, which opens the turn's block under it and folds it
 * again. The feed is drawn again, which changes only this node, so the others and the scroll position stay; the opened turns
 * outlast a redraw.
 */
export function foldedTurn(session: Session, block: FeedTurn): HTMLElement {
  const node = document.createElement("li");
  node.className = "turn past";
  const key = `${session.id} ${block.index} turn`;
  const turn = block.turn;
  if (!turn) return node;
  const summary = turn.id ? summaryOf(turn.id) : null;
  const { headline } = headlineOf(summary, turn.message);
  if (!drawnPast.has(key) && block.index !== null && asked(session.id, headlineAnchor(block.index))) opened.add(key);
  drawnPast.add(key);
  const open = opened.has(key);
  const line = foldedLine(turn, headline);
  const error = endedOn(session, block.index);
  const button = pressable(keyed(document.createElement("button"), `turn-line ${key}`), null, () => {
    if (opened.has(key)) opened.delete(key);
    else opened.add(key);
    drawFeed();
    if (opened.has(key)) revealTurn(turn);
  });
  button.classList.add("turn-line");
  // The line's prompt and Headline carry their own full text; the rest of the line says what a click does (#220).
  hint(button, "Fold or unfold this turn");
  button.setAttribute("aria-expanded", String(open));
  // The line's prompt is the turn's first words, so its hint holds the whole prompt; a span, which opens once #586's pointer path is in.
  // A wake-up's prompt is the returning task, marked as one in the DOM's own words (#675).
  const first = text("span", turn.wake_up ? "" : line.prompt, "prompt");
  if (turn.wake_up) first.append(text("span", askedLabel(turn), "woken"), ` ${line.prompt}`);
  first.setAttribute("data-key", `turn-${key}`);
  button.append(
    hint(first, turn.prompt.trim() || line.prompt),
    // The Headline's Markdown, inline and with no link, so a press on it only folds or unfolds (#820, item E).
    // A turn that ended on an error says that instead, as the agent wrote it (#1672).
    cut(error === null ? renderedInline("span", line.headline ?? "", "headline-text") : text("span", error.line, `headline-text${error.failed ? " turn-failed" : ""}`)),
    // The ✕ is for the eye; assistive tech hears "failed" once (#456).
    ...(line.failed ? [hint(keyed(glyphOnly("✕", "mark check-failed"), `failed-${key}`), "A check ended failed"), unseenWords("failed")] : []),
  );
  node.append(button, ...(open ? [...turnContent(session, block, null).children] : []));
  return node;
}

/**
 * The index of the turn a design line's citation `id` names (danielrispler/plotkeeper#123): the turn with that id, or else
 * the turn a card of that id was written in (an older line may cite one), null when neither is in `turns`.
 */
export function citedTurn(turns: Pick<Turn, "id" | "started_at">[], id: string): number | null {
  const own = turns.findIndex((turn) => turn.id === id);
  return own >= 0 ? own : turnAt(turns, cardTime(id));
}

// Opens the turn a citation names in the rail: a folded turn opens, and the feed scrolls to it. Only that node changes.
function openCitation(id: string) {
  const selected = studio.selection;
  if (selected === null || selected.agent !== null) return;
  const { session } = selected;
  const index = citedTurn(session.turns, id);
  if (index === null) return;
  if (panelShown()) {
    const lead = unfoldTurn(session, index);
    drawFeed();
    return void panelRow(lead)?.scrollIntoView?.({ block: "start" });
  }
  opened.add(`${session.id} ${index} turn`);
  drawFeed();
  const node = element("feed").children[session.turns.length - 1 - index];
  (node as HTMLElement | undefined)?.scrollIntoView?.({ block: "start" });
}

// Whether the session panel shows: the rail's Context mode for a session's own view (#1023).
const panelShown = () => element("context-slot").querySelector(".session-panel") !== null;
// The panel's row whose lead turn is `lead`.
const panelRow = (lead: number | null) => (lead === null ? null : element("context-slot").querySelector<HTMLElement>(`.since-turn[data-turn="${lead}"]`));

/**
 * Ask about (danielrispler/plotkeeper#125): the selected session's newest turn's Headline box, opened. In the session panel the box is
 * in its row's detail, under the row's lead turn, so the row opens first.
 */
export function askAboutNewest() {
  const selected = studio.selection;
  const index = (selected?.session.turns.length ?? 0) - 1;
  if (selected === null || index < 0) return;
  const lead = panelShown() && selected.agent === null ? unfoldTurn(selected.session, index) : index;
  if (lead === null) return;
  drawFeed();
  openAsk(selected.session.id, { kind: "headline", turn: lead });
}

// A turn's Headline as the anchor of a side question, and its Ask box.
function headlineAnchor(turn: number): Anchor {
  return { kind: "headline", turn };
}
function headlineAsk(session: Session, turn: number): HTMLDetailsElement {
  return askAnchor(session.id, headlineAnchor(turn), "this turn's Headline");
}

function turnElement(session: Session, block: FeedTurn, now: Now | null): HTMLElement {
  const node = now || block.index === null ? turnContent(session, block, now) : foldedTurn(session, block);
  keyed(node, turnKey(session, block, now ? "now" : "past"));
  if (block.turn) lightsTurn(node, block.turn);
  return flashing(session, block.index, node);
}

/**
 * A turn's key in the feed (spec #661): its session, its index, whether it is "now" or a past row, and a stamp of what its handlers
 * read, its id, prompt, message, summary and files. A draw keeps a turn whose key is the same, with its listeners, and swaps one whose
 * content its listeners read changed.
 */
function turnKey(session: Session, { index, turn }: FeedTurn, place: "now" | "past"): string {
  const read = turn ? [turn.id, turn.prompt, turn.message, turn.error, turn.id ? summaryOf(turn.id) : null, turn.files] : [];
  return `turn ${session.id} ${index ?? "rest"} ${place} ${stamp(JSON.stringify(read))}`;
}

// Turn lighting (#560): hovering or focusing a turn lights the parts it changed on the map; leaving it clears it, and so does a draw
// that drops or swaps the node that lit it (spec #661). A draw that keeps it keeps the light.
let litBy: HTMLElement | null = null;
function lightsTurn(node: HTMLElement, turn: Pick<Turn, "files" | "started_at" | "ended_at">) {
  const light = (on: boolean) => {
    if (on) litBy = node;
    else if (litBy === node) litBy = null;
    lightTurn(turn, on);
  };
  node.addEventListener("pointerenter", () => light(true));
  node.addEventListener("pointerleave", () => light(false));
  node.addEventListener("focusin", () => light(true));
  node.addEventListener("focusout", (event) => {
    if (!(event.relatedTarget instanceof Node && node.contains(event.relatedTarget))) light(false);
  });
}
function unlightGone() {
  if (litBy?.isConnected) return;
  litBy = null;
  lightTurn(null);
}

// What a turn's block says of the map (#560): a turn past the cut, of an agent that records turn files, says its files aren't shown;
// the newest turn with parts has a quiet "Show on map", which pans them clear of the panel (nothing while a brief plays).
function turnMapNodes(session: Session, turn: Turn, newest: boolean): HTMLElement[] {
  if (oldTurn(turn, reports(session, "turn_trees"), Date.now())) return [text("p", OLD_TURN, "turn-old")];
  if (!newest || !turnLit(turn, false).length) return [];
  const button = keyed(pressable(text("button", "Show on map", "quiet show-on-map"), null, () => revealTurn(turn)), `show-on-map ${session.id} ${turn.started_at}`);
  hint(button, "Pan the map so this turn's parts show beside the story");
  return [button];
}

/**
 * Draws "now", the banner and the feed from the selection and the brief the server last sent, through `patch` (spec #661): a node
 * whose key is the same stays the node it was, so the scroll, the focus, an open fold and a press on its way stay with it.
 */
export function drawFeed() {
  const selected = studio.selection;
  if (selected === null) {
    drawNow(null, null, null);
    patch(element("context-slot"), []);
    patch(element("feed"), []);
    unlightGone();
    return;
  }
  const own = selected.agent === null;
  const hold = railMode(selected.session);
  // The feed tells the state of the mode on screen, so the layout waits while the mode is held (ticket #977).
  const session = { ...selected.session, state: stateShown(selected.session.state, hold.mode) };
  const { latest, blocks } = railOf({ ...selected, session });
  // Context mode is the session panel (#1023), in place of the feed and the Decisions fold; Decision mode keeps them.
  const context = own && hold.mode === "context";
  element("view").toggleAttribute("data-session-panel", context);
  const now = drawNow(session, latest, context, selected.session.state);
  // Timeline mode lives in the panel: the panel gone (Decision mode, a subagent's view) leaves it.
  if (!context) leaveTimeline(false);
  patch(element("context-slot"), context ? [panelOf(selected.session)] : []);
  showSessionDetails(context && !timelineOn(selected.session.id));
  patch(element("feed"), context ? [] : blocks.map((block, i) => turnElement(session, block, own && i === 0 && block.index !== null ? now : null)));
  unlightGone();
  // The open part sheet's "This session here" follows the story (#561).
  refreshHere();
}

/**
 * The state the feed tells in `mode`: Decision mode tells a session that needs Daniel, though it has moved on while the mode is held;
 * Context mode tells one that has come to need him as still running, its ask in the dock.
 */
function stateShown(state: SessionState, mode: Mode): SessionState {
  if (mode === "decision") return "needs_you";
  return state === "needs_you" ? "running" : state;
}

// The session panel for `session`, as the server sent it (its own state, not the held mode's): its purpose, the issue and its title, else
// the Goal, else its name, opening the Goal, the last decision and the facts; its rows' lines are the writer's Headlines, never a reply's
// first line.
function panelOf(session: Session): HTMLElement {
  const cards = studio.cards;
  const read = (turn: Turn) => headlineOf(turn.id ? summaryOf(turn.id) : null, turn.message);
  const facts = contextOf({ session, cards, rounds: roundsOf(session.id), read });
  const number = session.identity.issue;
  const title = number === null ? null : issueTitle(session.project, number, redrawSelected);
  const named = sessionName(session);
  // The issue and its title, else the Goal, else the session's name.
  const purpose = number === null ? (facts.goal ?? named) : title ? `#${number} · ${title.title}` : named.startsWith(`#${number} · `) ? named : `#${number}`;
  const written = (index: number) => {
    const turn = session.turns[index];
    const summary = turn?.id ? summaryOf(turn.id) : null;
    return summary ? headlineOf(summary, null) : { headline: null, body: [] };
  };
  const round = liveRoundOf(session);
  const open = session.questions.filter((question) => question.answer === "open").length;
  // ↑ is read at the press, as the panel's draws keep its node: the live round, else the dock's first ask.
  const up = () => {
    const shown = studio.selection?.session;
    const live = shown ? liveRoundOf(shown) : null;
    if (live) live.open();
    else element("dock").querySelector<HTMLElement>("button")?.focus();
  };
  const brief = railBriefRow(session, drawFeed);
  const last = session.turns.at(-1);
  const lastSummary = last?.id ? summaryOf(last.id) : null;
  return panelElement({
    turn: last ? { card: turnCardOf(lastSummary, headlineOf(lastSummary, last.message)), fold: responseFold(session, last, session.turns.length - 1, `${session.id} ${session.turns.length - 1}`, "Full reply", "panel response") } : null,
    session,
    read: written,
    removed: (index) => {
      const id = session.turns[index]?.id;
      return id ? summaryOf(id)?.removed : undefined;
    },
    purpose,
    opened: contextNodes({ session: session.id, facts, issue: number === null ? null : { number, title }, cards, cite: openCitation }),
    up: { questions: round?.questions ?? (open || null), open: up },
    lit: (turn) => turnLit(turn, false),
    name: (part) => nameIn(currentMap(), part),
    lights: lightsTurn,
    reveal: revealTurn,
    select: (agent) => void select(session.id, agent),
    foot: brief ? [brief] : [],
    flash: flashed && flashed.session === session.id && flashed.until > Date.now() ? flashed.index : null,
    redraw: drawFeed,
    now: Date.now(),
  });
}

/** The longest session name, in characters: the server's cap (`NAME_LIMIT`, #1048). */
const NAME_LIMIT = 200;
// `name` trimmed as the server's `str::trim` trims it, of Unicode White_Space: JavaScript's `trim` keeps U+0085 and drops U+FEFF, which
// the server does the other way round, so a name the server takes would be refused here, or one it refuses sent.
const trimmed = (name: string) => name.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, "");

// Rename (danielrispler/Falinks#469): the row's name, kept in the event log. An empty name gives the row its folder's again.
function askName(session: Session) {
  const dialog = element("rename-dialog", HTMLDialogElement);
  const field = element("rename-field", HTMLInputElement);
  const save = element("rename-dialog-save");
  const note = element("rename-note");
  // The cap counts characters as the server does, Unicode scalar values: the field has no `maxlength`, which counts UTF-16 units (#1049).
  const check = () => {
    const over = [...trimmed(field.value)].length > NAME_LIMIT;
    // Always on the page and filled or emptied, so its polite live region announces the limit as it is passed.
    note.textContent = over ? `Names are at most ${NAME_LIMIT} characters.` : "";
    availability(save, "Save this name (↩)", over ? `Names are at most ${NAME_LIMIT} characters` : null);
  };
  field.oninput = check;
  // Enter in the field and a press on Save both submit the form; an unavailable Save submits nothing.
  const form = element("rename-form", HTMLFormElement);
  form.onsubmit = (event) => {
    if (isUnavailable(save) && (event.submitter === null || event.submitter === save)) event.preventDefault();
  };
  field.value = session.name ?? "";
  check();
  dialog.onclose = async () => {
    if (dialog.returnValue !== "rename") return;
    await invoke("rename", { id: session.id, name: trimmed(field.value) }).catch(failure("rename", "error"));
  };
  dialog.returnValue = "";
  dialog.showModal();
}

// Shows a failed hide's reason over the story.
function report(error: unknown) {
  failure("hide", "error")(error);
}

// Opens `dialog` and resolves to the button Daniel chose, "" for Esc.
function choice(dialog: HTMLDialogElement): Promise<string> {
  return new Promise((resolve) => {
    dialog.onclose = () => resolve(dialog.returnValue);
    dialog.returnValue = "";
    dialog.showModal();
  });
}

/** Hide: asks, then takes the session off the list and out of History; its data is kept. */
export async function askHide(session: { id: string; name: string }) {
  const dialog = element("hide-dialog", HTMLDialogElement);
  element("hide-name").textContent = session.name;
  if ((await choice(dialog)) !== "hide") return;
  await invoke("delete_session", { id: session.id });
}

// The dock of the viewed agent: its open questions.
function drawDock({ session, agent: id }: Selection) {
  const agent = session.agents.find((a) => a.id === id) ?? null;
  showQuestions(reports(session, "asks") ? session.questions.filter((question) => question.agent === (agent?.id ?? null)) : []);
}

// Where to answer what the page can't, line by line. A permission can precede its ask or outlast it (#1434). Codex's
// question shows its text too, as no card holds it (#1435).
function whereToAnswer(session: Session | undefined): string[] {
  if (session?.capabilities.agent === "codex" && session.asker?.on === "question") return [...(session.asker.text?.split("\n") ?? []), "Answer in Codex's terminal."];
  if (!session || !permissionInTerminal(session)) return [];
  switch (session.capabilities.agent) {
    case "claude":
      return ["Answer in the terminal. Keep this session open to answer its next request here."];
    case "codex":
      return ["Answer in Codex's terminal."];
    default:
      return ["Answer in the agent's terminal."];
  }
}

// The open question of the viewed agent, docked at the top of the rail, newest first; every plan or
// permission the answer hook waits on docks too, whichever agent asks (danielrispler/Falinks#478, #892). A plan, waiting or timed
// out, docks as one row that opens the plan view (D34). A question never answered shows in its turn; an answered one is in the
// decision history (danielrispler/Falinks#479). The dock is drawn again only when what it shows changed (spec #661), so a choice on
// its way stays under the pointer.
let docked = "";
function showQuestions(questions: Question[]) {
  const open = [...questions].reverse().filter((question) => question.answer === "open");
  const decisions = openDecisions();
  const stopped = timedOutPlans();
  const session = studio.selection?.session.id ?? "";
  const selected = studio.selection;
  const own = selected && selected.agent === null ? selected.session : null;
  const where = whereToAnswer(selected?.session);
  const shown = JSON.stringify([session, decisions, stopped, where, open.map((question) => [question, askFor(question), timedOut(question)]), own && roundRowState(own)]);
  if (shown === docked) return;
  const plans = [...decisions.filter((ask) => askKind(ask.tool_name) === "plan").map((ask) => ask.tool_input.plan), ...stopped.map((call) => call.input.plan)];
  const permissions = decisions.filter((ask) => askKind(ask.tool_name) !== "plan");
  const nodes = [...plans.map((plan) => planRow(session, String(plan ?? ""))), ...(own ? roundRows(own) : []), ...permissions.map(decisionElement), ...open.map(questionElement)];
  if (where.length) {
    const status = document.createElement("div");
    status.setAttribute("role", "status");
    status.replaceChildren(...where.map((line) => text("div", line)));
    nodes.push(status);
  }
  element("dock").replaceChildren(...nodes);
  element("dock").hidden = nodes.length === 0;
  docked = shown;
}

/** The server's session payload: the selected session's brief, cards and decisions, taken in and drawn. */
export function showCards(cards: SessionCards) {
  setCards(cards);
  // The store changed: the selected session's rounds and behaviour lines (#1024) may have too.
  const shown = studio.selection;
  if (shown?.agent === null) {
    askRounds(shown.session.id, redrawSelected);
    askPartLines(shown.session.id, drawFeed);
  }
  showDecisions(cards.decisions, cards.decision_notes);
  // A plan decision came or went: the Plan link, and an answered plan the view shows.
  drawPlanView(studio.selection);
  // The store changed: a summary missing before may be in it now.
  forgetMissingSummaries();
  drawFeed();
  // A summary was stored: the list's unseen rows show its Headline (#382).
  drawSidebar();
}

// "This session here" on a part's sheet (#561): a turn's Headline as the folded line shows it, and the press of a row, which scrolls the
// story to the turn, unfolds it, flashes its outline once and pans its parts clear of the panel, `openCitation`'s way.
export function turnHeadline(session: Pick<Session, "state" | "turns" | "transcript">, index: number): string | null {
  const turn = session.turns[index];
  return turn ? (endedOn(session, index)?.line ?? headlineOf(turn.id ? summaryOf(turn.id) : null, turn.message).headline) : null;
}

// The turn whose outline flashes, when its flash ends, and the delay each node drawn for it got, by its key: a redraw meanwhile carries
// the flash on from where it was. A node the draw keeps gets the delay it already has, so its running animation is left as it is; a
// node drawn anew starts as far into the flash as the flash is.
const flashMs = 1000;
let flashed: { session: string; index: number; until: number; delays: Map<string, string> } | null = null;
function flashing(session: Session, index: number | null, node: HTMLElement): HTMLElement {
  const left = flashed && flashed.session === session.id && flashed.index === index ? flashed.until - Date.now() : 0;
  if (flashed && left > 0) {
    const key = node.getAttribute("data-key") ?? "";
    const delay = flashed.delays.get(key) ?? `${left - flashMs}ms`;
    flashed.delays.set(key, delay);
    node.classList.add("flash");
    node.style.animationDelay = delay;
  }
  return node;
}

export function showTurn(index: number) {
  const selected = studio.selection;
  if (selected === null || selected.agent !== null) return;
  const { session } = selected;
  const turn = session.turns[index];
  if (!turn) return;
  // In the session panel the turn's row opens in place, among the earlier turns too (#1023).
  const lead = panelShown() ? unfoldTurn(session, index) : null;
  if (lead === null && index < session.turns.length - 1) opened.add(`${session.id} ${index} turn`);
  const flash = { session: session.id, index, until: Date.now() + flashMs, delays: new Map<string, string>() };
  flashed = flash;
  drawFeed();
  const node = lead === null ? (element("feed").children[session.turns.length - 1 - index] as HTMLElement | undefined) : panelRow(lead);
  node?.scrollIntoView?.({ block: "nearest" });
  // The focus follows to the turn's line, so the keyboard reads on from there.
  node?.querySelector<HTMLElement>(".turn-line, .since-line")?.focus({ preventScroll: true });
  // Under reduced motion the ring holds still until the flash ends.
  setTimeout(() => {
    if (flashed !== flash) return;
    flashed = null;
    for (const slot of ["feed", "context-slot"]) element(slot).querySelectorAll(".turn.flash, .since-turn.flash").forEach((each) => each.classList.remove("flash"));
  }, flashMs);
  revealTurn(turn);
}
