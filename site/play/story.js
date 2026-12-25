import { modelLine, reports } from "./capabilities.js";
import { logo, logoKey, noContextNote } from "./logos.js";
import { age, availability, code, cut, element, failure, glyphOnly, hint, invoke, isUnavailable, keepOnly, keyed, patch, pressable, prose, revealsOnOpen, stamp, text, unhint, unseenWords } from "./dom.js";
import { askAnchor, asked, openAsk } from "./ask.js";
import { askFor, openDecisions, permissionInTerminal, timedOut, timedOutPlans } from "./answer.js";
import { rendered, renderedInline } from "./markdown.js";
import { drawSidebar } from "./list.js";
import { agentState, sessionName, showsLanded } from "./list-model.js";
import { forgetMode, railMode } from "./banner.js";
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
import { askKind, stateLabels, } from "./types.js";
import { withoutAgentSays } from "./words.js";
let select = () => { };
export function startStory(selectSession) {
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
    startRounds(() => redrawSelected());
    revealsOnOpen(element("decisions"));
    startDecisions((decision) => {
        const session = studio.selection?.session.id;
        if (session !== undefined)
            openAnswered(session, decision);
    });
    hintJump();
    window.addEventListener("settings", () => {
        const shown = studio.selection;
        if (shown)
            showJump(shown.session);
        else
            hintJump();
    });
}
function clearView() {
    showSessionDetails(false);
    for (const id of ["chip", "issue", "state", "block", "mode", "mark", "session-name", "phase"])
        element(id).textContent = "";
    element("jump").hidden = true;
    showQuestions([]);
    drawPlanView(null);
    showCleared([]);
    shownSession = null;
    forgetMode();
    forgetPanel();
}
function showHeader(session, agent) {
    const [label, state] = agent === null ? [stateLabels[session.state], session.state] : agentState(session, agent);
    const stepSpan = (agent ?? session).step_span;
    element("state").textContent = agent === null && showsLanded(state, session.landed) ? "Landed" : label;
    element("state").dataset.state = state;
    const open = session.questions.filter((question) => question.agent === (agent?.id ?? null));
    cut(element("block"), (state === "needs_you" ? blockKind(open, openDecisions()) : null) ?? "");
    element("mode").textContent = reports(session, "permission_mode") ? modeText(session.permission_mode) : "";
    const key = logoKey(session);
    const title = [agent === null ? modelLine(session) : "", noContextNote(session)].filter(Boolean).join("\n");
    element("mark").replaceChildren(logo(key, title || undefined, "story"));
    element("chip").textContent = agent === null ? (chipOf(session.work) ?? "") : "";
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
    }
    else {
        slot.replaceChildren(...(issue === null ? [] : [issueNode(session, issue)]));
        cut(named, whole);
    }
    const estimate = agent === null && state === "running" ? estimateText(session.work) : "";
    cut(element("phase"), estimate);
    const effort = session.transcript.effort;
    const runsAt = agent === null ? [modelLine(session), effort && `effort ${effort}`].filter(Boolean).join(" · ") : "";
    const now = Date.now();
    hint(element("headline"), [estimate, ...times(session, stepSpan).map(([, draw]) => draw(now)), runsAt].filter(Boolean).join(" · "));
    showJump(session);
}
function showSessionDetails(context) {
    const disclosure = element("session-disclosure");
    disclosure.hidden = !context;
    const meta = element("session-meta");
    const parent = context ? disclosure : element("headline");
    if (meta.parentNode !== parent)
        parent.append(meta);
    const expanded = sessionDetails.get();
    element("session-details").setAttribute("aria-expanded", String(expanded));
    const folded = context && !expanded;
    for (const id of ["chip", "issue", "phase"])
        element(id).hidden = folded;
    const state = element("state");
    state.hidden = folded && state.dataset.state !== "needs_you";
    element("block").hidden = state.hidden;
}
function issueNode(session, issue) {
    const title = issueTitle(session.project, issue, redrawSelected);
    if (title === null)
        return text("span", `#${issue}`);
    const link = text("a", `#${issue}`, "issue-link");
    link.setAttribute("href", title.url);
    link.setAttribute("target", "_blank");
    link.setAttribute("rel", "noreferrer");
    hint(link, `#${issue} ${title.title}, on GitHub`);
    return link;
}
const redrawSelected = () => showView(studio.selection);
const hintJump = () => hint(element("jump"), titled(studio.files.keymap, "Bring this session's terminal to the front", "studio::JumpToTerminal"));
function showJump(session) {
    const button = element("jump");
    const label = jumpLabel(session.terminal);
    button.hidden = label === null;
    if (label === null)
        return;
    const keymap = studio.files.keymap;
    const key = keysOf(keymap, "studio::JumpToTerminal")[0];
    const kbd = key === undefined ? null : text("kbd", key);
    kbd?.setAttribute("aria-hidden", "true");
    button.replaceChildren(...(kbd ? [label, kbd] : [label]));
    hintJump();
    button.onclick = () => jump(session.id);
}
function showActions(session, agent) {
    const own = agent === null;
    const fromMenu = (ask) => () => {
        element("rail-more").focus();
        return ask();
    };
    element("rename").hidden = !own;
    element("rename").onclick = fromMenu(() => askName(session));
    element("mark-unseen").hidden = !own || session.state !== "your_turn" || session.unseen === true;
    element("mark-unseen").onclick = () => void invoke("mark_unseen", { id: session.id }).catch(failure("mark_unseen", "error"));
    element("hide").hidden = !own;
    element("hide").onclick = fromMenu(() => askHide(session).catch(report));
}
function showStep(session, agent) {
    const step = (agent ?? session).last_step;
    element("tool").textContent = step?.tool ?? (agent === null ? session.returned : null) ?? "No step yet";
    const [detail, fullDetail] = shortPaths(step?.detail ?? "");
    element("detail").textContent = detail;
    if (fullDetail)
        hint(element("detail"), fullDetail);
    else
        unhint(element("detail"));
    element("command").textContent = step?.command ?? "";
    element("step").classList.toggle("has-command", Boolean(step?.command));
    const stepLine = element("step-line");
    hint(stepLine, step?.command ? "Show or hide the step's full command" : "The step the agent is on");
    stepLine.onclick = (event) => void (step?.command || event.preventDefault());
}
export function showView(selected) {
    hint(element("step-line"), "The step the agent is on");
    hint(element("unavailable-summary"), "Why only the steps are shown");
    element("empty").hidden = selected !== null;
    element("view").hidden = selected === null;
    element("rail-more").hidden = selected === null;
    watchReading(selected?.session ?? null);
    if (selected === null)
        return clearView();
    const session = selected.session;
    const agent = session.agents.find((a) => a.id === selected.agent) ?? null;
    railMode(session);
    showHeader(session, agent);
    element("view").toggleAttribute("data-agent", agent !== null);
    showActions(session, agent);
    showStep(session, agent);
    showIntention(storyOf(session, agent));
    showTip(session);
    if (session.id !== shownSession) {
        shownSession = session.id;
        failedTurns.clear();
        askRounds(session.id, redrawSelected, true);
        askPartLines(session.id, drawFeed);
    }
    drawDock(selected);
    drawPlanView(selected);
    showCleared(agent === null ? session.cleared : []);
    if ((agent?.id ?? null) !== shownAgent) {
        shownAgent = agent?.id ?? null;
        failed.clear();
    }
    if (agent !== null) {
        element("intention-text").textContent = agentSummaries.get(agent.id) ?? "";
        if (agent.ended_at !== null)
            summarize(agent.id);
    }
    drawFeed();
}
const readAfter = 5000;
let reading = null;
const endedTurns = (turns) => {
    const running = turns.findIndex((turn) => turn.ended_at === null);
    return running < 0 ? turns.length : running;
};
function watchReading(session) {
    const id = session !== null && endedTurns(session.turns) > session.seen ? session.id : null;
    if (reading !== null && reading.session === id && !reading.settled)
        return;
    reading?.stop();
    reading = null;
    if (id === null)
        return;
    const active = () => document.body.dataset.panel === "story" && studio.selection?.session.id === id && !timelineOn();
    const watch = { session: id, stop: () => { }, settled: false };
    const onSeen = () => void invoke("see_session", { id })
        .catch(failure("see_session"))
        .finally(() => {
        watch.settled = true;
    });
    watch.stop = watchSeen(element("story"), { active, onSeen, interaction: true, after: readAfter });
    reading = watch;
}
const modes = { auto: "auto mode", plan: "plan mode", acceptEdits: "accept edits", bypassPermissions: "bypass permissions" };
const modeText = (mode) => (!mode || mode === "default" ? "" : (modes[mode] ?? mode));
const agentSummaries = new Map();
const writing = new Set();
const failed = new Set();
let shownAgent = null;
let shownSession = null;
function summarize(id) {
    if (agentSummaries.has(id) || writing.has(id) || failed.has(id))
        return;
    writing.add(id);
    invoke("agent_summary", { agentId: id })
        .then((summary) => {
        if (summary === null)
            return void failed.add(id);
        agentSummaries.set(id, summary);
        if (studio.selection?.agent === id)
            element("intention-text").textContent = summary;
        else
            drawFeed();
    })
        .catch((e) => {
        failed.add(id);
        failure("subagent summary")(e);
    })
        .finally(() => writing.delete(id));
}
export function subagentHistory(session, summaries, now = Date.now()) {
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
export function historyElement(session, entry) {
    const button = pressable(document.createElement("button"), null, () => void select(session, entry.agent));
    button.classList.add("subagent");
    const lines = [cut(text("span", entry.purpose, "asked")), ...(entry.asked ? [cut(prose("span", entry.asked))] : [])];
    button.append(...lines, prose("span", entry.result), cut(text("span", entry.details, "kind")));
    button.setAttribute("data-key", `subagent-${session}-${entry.agent}`);
    hint(button, [entry.purpose, entry.asked, entry.result, entry.details].filter(Boolean).join(" · "));
    const item = keyed(document.createElement("li"), `subagent-item ${session} ${entry.agent}`);
    item.append(button, askAnchor(session, { kind: "subagent", agent: entry.agent }, `the subagent ${entry.purpose}`));
    return item;
}
export function blockKind(questions, decisions) {
    const [decision] = decisions;
    if (decision)
        return askKind(decision.tool_name);
    return questions.some((question) => question.answer === "open") ? "question" : null;
}
export const reportedText = (text) => `Agent says: ${withoutAgentSays(text)}`;
export function headlineOf(summary, message) {
    const stored = summary?.summary;
    if (stored && stored.headline != null) {
        return { headline: stored.headline.trim() || message?.trim() || null, body: stored.lines ?? [] };
    }
    const lines = (summary?.summary.summary ?? "").split("\n").map((line) => line.trim()).filter(Boolean);
    if (lines[0])
        return { headline: lines[0], body: lines.slice(1).map((text) => ({ kind: "reported", text })) };
    return { headline: message?.trim() || null, body: [] };
}
export function foldedLine(turn, headline) {
    const prompt = turn.prompt.split("\n").map((line) => line.trim()).find(Boolean) ?? "No prompt";
    return { prompt, headline, failed: turn.checks.some((check) => check.status === "failed") };
}
export function askedLabel(turn) {
    return turn.wake_up ? "Woken by" : "You asked";
}
export function nowOf(state, turn, summary) {
    if (state === "running")
        return { asked: turn.prompt, intention: "box", headline: null, body: [], soFar: false, fullResponse: false };
    if (state === "needs_you")
        return { asked: null, intention: "why", headline: null, body: [], soFar: true, fullResponse: false };
    return { asked: turn.prompt, intention: null, ...headlineOf(summary, turn.message), soFar: false, fullResponse: true };
}
const tipFor = stretches(tipStore);
function showTip(session) {
    const map = currentMap();
    const context = { map: map !== null, brief: (map?.state.ready ?? []).length > 0, trees: reports(session, "turn_trees") };
    const tip = tipFor(session, studio.listed, context, studio.files.settings.tips);
    const line = tip ? tipText(tip, studio.files.keymap) : "";
    Object.assign(cut(element("tip"), line), { hidden: tip === null });
}
const FRESH_STEPS = 5;
function showIntention(story) {
    const steps = story?.steps_ago ?? 0;
    element("intention-text").textContent = story?.intention ?? "";
    element("intention-age").textContent = steps === 0 ? "" : `· ${steps} ${steps === 1 ? "step" : "steps"} ago`;
    element("intention").classList.toggle("old", steps > FRESH_STEPS);
    element("unavailable").hidden = !story?.unavailable;
    element("unavailable-why").textContent = story?.unavailable ? `The transcript cannot be read: ${story.unavailable}.` : "";
}
const storyOf = (session, agent) => (agent === null ? session.transcript : null);
function railOf({ session, agent }) {
    const own = agent === null;
    const turns = own ? session.turns : [];
    const blocks = feedTurns(turns, {
        agents: own ? session.agents : [],
        questions: session.questions.filter((question) => question.agent === agent),
    });
    return { latest: own ? (turns.at(-1) ?? null) : null, blocks };
}
export const cardTime = (id) => Number(id.slice(id.lastIndexOf("@") + 1)) || 0;
export function turnAt(turns, at) {
    let index = turns.length - 1;
    while (index >= 0 && (turns[index]?.started_at ?? 0) > at)
        index--;
    return index < 0 ? null : index;
}
export function feedTurns(turns, { agents, questions }) {
    const blocks = [...turns.map((turn, index) => ({ index, turn })), { index: null, turn: null }].map((b) => ({
        ...b,
        agents: [],
        questions: [],
    }));
    const rest = blocks[turns.length] ?? { index: null, turn: null, agents: [], questions: [] };
    const at = (index) => (index !== null && blocks[index]) || rest;
    for (const agent of [...agents].sort((a, b) => b.started_at - a.started_at))
        at(agent.turn).agents.push(agent);
    for (const question of [...questions].reverse())
        at(question.turn).questions.push(question);
    blocks.pop();
    const empty = !rest.agents.length && !rest.questions.length;
    return [...blocks.reverse(), ...(empty ? [] : [rest])];
}
const summaries = new Map();
const asking = new Set();
const failedTurns = new Set();
export function oneAtATime(run) {
    const queue = [];
    let busy = false;
    const next = () => {
        const id = busy ? undefined : queue.shift();
        if (id === undefined)
            return;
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
const askSummary = oneAtATime((id) => invoke("turn_summary", { id })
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
    drawSidebar();
}));
function summaryOf(id) {
    if (summaries.has(id) || asking.has(id) || failedTurns.has(id))
        return summaries.get(id) ?? null;
    asking.add(id);
    askSummary(id);
    return null;
}
export function lastHeadline(session) {
    const turn = session.turns.at(-1);
    return turn ? headlineOf(turn.id ? summaryOf(turn.id) : null, turn.message).headline : null;
}
function forgetMissingSummaries() {
    for (const [id, summary] of summaries)
        if (summary === null)
            summaries.delete(id);
}
const opened = new Set();
const drawnPast = new Set();
const replies = new Map();
export function forgetStories(sessions) {
    const turns = new Set(sessions.flatMap((session) => session.turns.flatMap((turn) => turn.id ?? [])));
    const agents = new Set(sessions.flatMap((session) => session.agents.map((agent) => agent.id)));
    const listed = (key) => sessions.some((session) => key.startsWith(`${session.id} `));
    for (const cache of [summaries, failedTurns])
        keepOnly(cache, (id) => turns.has(id));
    for (const cache of [agentSummaries, failed])
        keepOnly(cache, (id) => agents.has(id));
    for (const cache of [opened, drawnPast, replies])
        keepOnly(cache, listed);
}
function folded(key, title, hover, body, onOpen) {
    const node = keyed(document.createElement("details"), `fold ${key}`);
    node.className = "fold";
    node.open = opened.has(key);
    const summary = text("summary", title);
    summary.setAttribute("data-key", `fold-${key}`);
    node.append(hint(summary, hover), ...body);
    node.addEventListener("toggle", () => {
        if (node.open)
            opened.add(key);
        else
            opened.delete(key);
        if (node.open)
            onOpen?.();
    });
    return node;
}
function drawNow(session, latest, context, state = null) {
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
export function checkElement(line) {
    const item = document.createElement("li");
    const label = line.status === "running" ? "Running" : "Failed";
    const time = counts(text("span", "", "check-time"), (now) => checkTime(line, now), `check ${line.statement} ${line.started_at}`);
    item.append(text("span", label, "outcome"), cut(code(line.statement)), time);
    return item;
}
function subagentsOf(session, block, now) {
    if (!block.agents.length)
        return [];
    const list = document.createElement("ol");
    list.className = "subagents";
    const entries = subagentHistory({ agents: block.agents, capabilities: session.capabilities }, agentSummaries).map((e) => now ? { ...e, asked: "" } : e);
    list.append(...entries.map((entry) => historyElement(session.id, entry)));
    return [list];
}
function checksOf(turn) {
    const checksShown = turn?.listed ?? [];
    if (!checksShown.length)
        return [];
    const list = document.createElement("ul");
    list.className = "checks";
    list.append(...checksShown.map(checkElement));
    return [list];
}
function belowHeadline(reply, summary, message) {
    const stored = summary?.summary;
    const own = stored?.headline != null ? stored.headline.trim() : (stored?.summary ?? "").trim();
    const headline = message?.trim();
    if (own || !headline)
        return reply;
    const lines = reply.split("\n");
    const first = lines.findIndex((line) => line.trim() !== "");
    if (first < 0 || lines[first]?.trim() !== headline)
        return reply;
    return lines.slice(first + 1).join("\n").trim();
}
function responseFold(session, turn, index, key, title = "Full response", part = "response") {
    const latest = index !== null && index === session.turns.length - 1;
    const summary = turn.id ? summaryOf(turn.id) : null;
    const below = (reply) => belowHeadline(reply, summary, turn.message);
    const all = latest ? session.transcript.responses : [];
    const responses = all.map((t, i) => (i === all.length - 1 ? below(t) : t)).filter((t) => t.trim() !== "");
    if (!(latest ? responses.length : turn.id))
        return null;
    const body = document.createElement("div");
    const fill = (texts) => body.replaceChildren(...texts.map((t) => rendered("div", t, "response")));
    const fillReply = (reply) => {
        const left = below(reply);
        if (left || !reply.trim())
            fill([left]);
        else
            body.replaceChildren(text("p", "The reply was only its Headline.", "response-only"));
    };
    const fetched = replies.get(key);
    if (latest)
        fill(responses);
    else if (fetched !== undefined)
        fillReply(fetched);
    const fetchReply = () => {
        if (latest || index === null || replies.has(key))
            return;
        invoke("turn_reply", { id: session.id, index })
            .then((reply) => {
            replies.set(key, reply ?? "");
            fillReply(reply ?? "");
        })
            .catch(failure("turn_reply"));
    };
    const fold = folded(`${key} ${part}`, title, "Show or hide the agent's whole reply", [body], fetchReply);
    if (fold.hasAttribute("open"))
        fetchReply();
    return fold;
}
function turnContent(session, block, now) {
    const { turn, index } = block;
    const node = document.createElement("li");
    node.className = now ? "turn now-turn" : "turn";
    const key = `${session.id} ${index ?? "rest"}`;
    if (turn && !(now && session.state === "running")) {
        const prompt = text("p", turn.prompt || "No prompt", "prompt");
        prompt.setAttribute("data-key", `prompt-${key}`);
        hint(prompt, turn.prompt || "No prompt");
        node.append(...(now?.asked ? [text("p", askedLabel(turn), "label")] : []), prompt);
    }
    if (now?.soFar)
        node.append(text("p", "So far this turn", "label"));
    const summary = turn?.id ? summaryOf(turn.id) : null;
    const bodyLine = (line) => rendered("li", line.kind === "reported" ? reportedText(line.text) : line.text, line.kind);
    const lines = (now ?? (turn ? headlineOf(summary, turn.message) : null))?.body ?? [];
    if (now) {
        if (now.headline) {
            node.append(rendered("p", now.headline, "headline-text"));
            if (index !== null)
                node.append(headlineAsk(session, index));
        }
    }
    else if (turn && index !== null) {
        node.append(headlineAsk(session, index));
    }
    if (turn && index !== null && hasEvidence(turn, session.capabilities)) {
        const line = evidenceElement(session, index, turn, { only: session.state === "running" && now ? "failed" : "all" });
        if (line)
            node.append(line);
    }
    if (turn)
        node.append(...turnMapNodes(session, turn, now !== null && index !== null));
    if (now && index !== null) {
        const row = railBriefRow(session, drawFeed);
        if (row)
            node.append(row);
    }
    if (lines.length) {
        const list = document.createElement("ul");
        list.className = "body-lines";
        list.append(...lines.map(bodyLine));
        node.append(list);
    }
    node.append(...block.questions.filter((q) => q.answer === "not_answered").map((q) => keyed(questionElement(q), `question ${q.tool_use_id}`)));
    node.append(...subagentsOf(session, block, now), ...checksOf(turn));
    const response = turn ? responseFold(session, turn, index, key) : null;
    if (response)
        node.append(response);
    return node;
}
export function foldedTurn(session, block) {
    const node = document.createElement("li");
    node.className = "turn past";
    const key = `${session.id} ${block.index} turn`;
    const turn = block.turn;
    if (!turn)
        return node;
    const summary = turn.id ? summaryOf(turn.id) : null;
    const { headline } = headlineOf(summary, turn.message);
    if (!drawnPast.has(key) && block.index !== null && asked(session.id, headlineAnchor(block.index)))
        opened.add(key);
    drawnPast.add(key);
    const open = opened.has(key);
    const line = foldedLine(turn, headline);
    const button = pressable(keyed(document.createElement("button"), `turn-line ${key}`), null, () => {
        if (opened.has(key))
            opened.delete(key);
        else
            opened.add(key);
        drawFeed();
        if (opened.has(key))
            revealTurn(turn);
    });
    button.classList.add("turn-line");
    hint(button, "Fold or unfold this turn");
    button.setAttribute("aria-expanded", String(open));
    const first = text("span", turn.wake_up ? "" : line.prompt, "prompt");
    if (turn.wake_up)
        first.append(text("span", askedLabel(turn), "woken"), ` ${line.prompt}`);
    first.setAttribute("data-key", `turn-${key}`);
    button.append(hint(first, turn.prompt.trim() || line.prompt), cut(renderedInline("span", line.headline ?? "", "headline-text")), ...(line.failed ? [hint(keyed(glyphOnly("✕", "mark check-failed"), `failed-${key}`), "A check ended failed"), unseenWords("failed")] : []));
    node.append(button, ...(open ? [...turnContent(session, block, null).children] : []));
    return node;
}
export function citedTurn(turns, id) {
    const own = turns.findIndex((turn) => turn.id === id);
    return own >= 0 ? own : turnAt(turns, cardTime(id));
}
function openCitation(id) {
    const selected = studio.selection;
    if (selected === null || selected.agent !== null)
        return;
    const { session } = selected;
    const index = citedTurn(session.turns, id);
    if (index === null)
        return;
    if (panelShown()) {
        const lead = unfoldTurn(session, index);
        drawFeed();
        return void panelRow(lead)?.scrollIntoView?.({ block: "start" });
    }
    opened.add(`${session.id} ${index} turn`);
    drawFeed();
    const node = element("feed").children[session.turns.length - 1 - index];
    node?.scrollIntoView?.({ block: "start" });
}
const panelShown = () => element("context-slot").querySelector(".session-panel") !== null;
const panelRow = (lead) => (lead === null ? null : element("context-slot").querySelector(`.since-turn[data-turn="${lead}"]`));
export function askAboutNewest() {
    const selected = studio.selection;
    const index = (selected?.session.turns.length ?? 0) - 1;
    if (selected === null || index < 0)
        return;
    const lead = panelShown() && selected.agent === null ? unfoldTurn(selected.session, index) : index;
    if (lead === null)
        return;
    drawFeed();
    openAsk(selected.session.id, { kind: "headline", turn: lead });
}
function headlineAnchor(turn) {
    return { kind: "headline", turn };
}
function headlineAsk(session, turn) {
    return askAnchor(session.id, headlineAnchor(turn), "this turn's Headline");
}
function turnElement(session, block, now) {
    const node = now || block.index === null ? turnContent(session, block, now) : foldedTurn(session, block);
    keyed(node, turnKey(session, block, now ? "now" : "past"));
    if (block.turn)
        lightsTurn(node, block.turn);
    return flashing(session, block.index, node);
}
function turnKey(session, { index, turn }, place) {
    const read = turn ? [turn.id, turn.prompt, turn.message, turn.id ? summaryOf(turn.id) : null, turn.files] : [];
    return `turn ${session.id} ${index ?? "rest"} ${place} ${stamp(JSON.stringify(read))}`;
}
let litBy = null;
function lightsTurn(node, turn) {
    const light = (on) => {
        if (on)
            litBy = node;
        else if (litBy === node)
            litBy = null;
        lightTurn(turn, on);
    };
    node.addEventListener("pointerenter", () => light(true));
    node.addEventListener("pointerleave", () => light(false));
    node.addEventListener("focusin", () => light(true));
    node.addEventListener("focusout", (event) => {
        if (!(event.relatedTarget instanceof Node && node.contains(event.relatedTarget)))
            light(false);
    });
}
function unlightGone() {
    if (litBy?.isConnected)
        return;
    litBy = null;
    lightTurn(null);
}
function turnMapNodes(session, turn, newest) {
    if (oldTurn(turn, reports(session, "turn_trees"), Date.now()))
        return [text("p", OLD_TURN, "turn-old")];
    if (!newest || !turnLit(turn, false).length)
        return [];
    const button = keyed(pressable(text("button", "Show on map", "quiet show-on-map"), null, () => revealTurn(turn)), `show-on-map ${session.id} ${turn.started_at}`);
    hint(button, "Pan the map so this turn's parts show beside the story");
    return [button];
}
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
    const session = { ...selected.session, state: stateShown(selected.session.state, hold.mode) };
    const { latest, blocks } = railOf({ ...selected, session });
    const context = own && hold.mode === "context";
    element("view").toggleAttribute("data-session-panel", context);
    const now = drawNow(session, latest, context, selected.session.state);
    if (!context)
        leaveTimeline(false);
    patch(element("context-slot"), context ? [panelOf(selected.session)] : []);
    showSessionDetails(context && !timelineOn(selected.session.id));
    patch(element("feed"), context ? [] : blocks.map((block, i) => turnElement(session, block, own && i === 0 && block.index !== null ? now : null)));
    unlightGone();
    refreshHere();
}
function stateShown(state, mode) {
    if (mode === "decision")
        return "needs_you";
    return state === "needs_you" ? "running" : state;
}
function panelOf(session) {
    const cards = studio.cards;
    const read = (turn) => headlineOf(turn.id ? summaryOf(turn.id) : null, turn.message);
    const facts = contextOf({ session, cards, rounds: roundsOf(session.id), read });
    const number = session.identity.issue;
    const title = number === null ? null : issueTitle(session.project, number, redrawSelected);
    const named = sessionName(session);
    const purpose = number === null ? (facts.goal ?? named) : title ? `#${number} · ${title.title}` : named.startsWith(`#${number} · `) ? named : `#${number}`;
    const written = (index) => {
        const turn = session.turns[index];
        const summary = turn?.id ? summaryOf(turn.id) : null;
        return summary ? headlineOf(summary, null) : { headline: null, body: [] };
    };
    const round = liveRoundOf(session);
    const open = session.questions.filter((question) => question.answer === "open").length;
    const up = () => {
        const shown = studio.selection?.session;
        const live = shown ? liveRoundOf(shown) : null;
        if (live)
            live.open();
        else
            element("dock").querySelector("button")?.focus();
    };
    const brief = railBriefRow(session, drawFeed);
    const last = session.turns.at(-1);
    const lastSummary = last?.id ? summaryOf(last.id) : null;
    return panelElement({
        turn: last ? { card: turnCardOf(lastSummary, headlineOf(lastSummary, last.message)), fold: responseFold(session, last, session.turns.length - 1, `${session.id} ${session.turns.length - 1}`, "Full reply", "panel response") } : null,
        session,
        read: written,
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
const NAME_LIMIT = 200;
const trimmed = (name) => name.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, "");
function askName(session) {
    const dialog = element("rename-dialog", HTMLDialogElement);
    const field = element("rename-field", HTMLInputElement);
    const save = element("rename-dialog-save");
    const note = element("rename-note");
    const check = () => {
        const over = [...trimmed(field.value)].length > NAME_LIMIT;
        note.textContent = over ? `Names are at most ${NAME_LIMIT} characters.` : "";
        availability(save, "Save this name (↩)", over ? `Names are at most ${NAME_LIMIT} characters` : null);
    };
    field.oninput = check;
    const form = element("rename-form", HTMLFormElement);
    form.onsubmit = (event) => {
        if (isUnavailable(save) && (event.submitter === null || event.submitter === save))
            event.preventDefault();
    };
    field.value = session.name ?? "";
    check();
    dialog.onclose = async () => {
        if (dialog.returnValue !== "rename")
            return;
        await invoke("rename", { id: session.id, name: trimmed(field.value) }).catch(failure("rename", "error"));
    };
    dialog.returnValue = "";
    dialog.showModal();
}
function report(error) {
    failure("hide", "error")(error);
}
function choice(dialog) {
    return new Promise((resolve) => {
        dialog.onclose = () => resolve(dialog.returnValue);
        dialog.returnValue = "";
        dialog.showModal();
    });
}
export async function askHide(session) {
    const dialog = element("hide-dialog", HTMLDialogElement);
    element("hide-name").textContent = sessionName(session);
    if ((await choice(dialog)) !== "hide")
        return;
    await invoke("delete_session", { id: session.id });
}
function drawDock({ session, agent: id }) {
    const agent = session.agents.find((a) => a.id === id) ?? null;
    showQuestions(reports(session, "asks") ? session.questions.filter((question) => question.agent === (agent?.id ?? null)) : []);
}
function whereToAnswer(session) {
    if (session?.capabilities.agent === "codex" && session.asker?.on === "question")
        return [...(session.asker.text?.split("\n") ?? []), "Answer in Codex's terminal."];
    if (!session || !permissionInTerminal(session))
        return [];
    switch (session.capabilities.agent) {
        case "claude":
            return ["Answer in the terminal. Keep this session open to answer its next request here."];
        case "codex":
            return ["Answer in Codex's terminal."];
        default:
            return ["Answer in the agent's terminal."];
    }
}
let docked = "";
function showQuestions(questions) {
    const open = [...questions].reverse().filter((question) => question.answer === "open");
    const decisions = openDecisions();
    const stopped = timedOutPlans();
    const session = studio.selection?.session.id ?? "";
    const selected = studio.selection;
    const own = selected && selected.agent === null ? selected.session : null;
    const where = whereToAnswer(selected?.session);
    const shown = JSON.stringify([session, decisions, stopped, where, open.map((question) => [question, askFor(question), timedOut(question)]), own && roundRowState(own)]);
    if (shown === docked)
        return;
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
export function showCards(cards) {
    setCards(cards);
    const shown = studio.selection;
    if (shown?.agent === null) {
        askRounds(shown.session.id, redrawSelected);
        askPartLines(shown.session.id, drawFeed);
    }
    showDecisions(cards.decisions, cards.decision_notes);
    drawPlanView(studio.selection);
    forgetMissingSummaries();
    drawFeed();
    drawSidebar();
}
export function turnHeadline(session, index) {
    const turn = session.turns[index];
    return turn ? headlineOf(turn.id ? summaryOf(turn.id) : null, turn.message).headline : null;
}
const flashMs = 1000;
let flashed = null;
function flashing(session, index, node) {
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
export function showTurn(index) {
    const selected = studio.selection;
    if (selected === null || selected.agent !== null)
        return;
    const { session } = selected;
    const turn = session.turns[index];
    if (!turn)
        return;
    const lead = panelShown() ? unfoldTurn(session, index) : null;
    if (lead === null && index < session.turns.length - 1)
        opened.add(`${session.id} ${index} turn`);
    const flash = { session: session.id, index, until: Date.now() + flashMs, delays: new Map() };
    flashed = flash;
    drawFeed();
    const node = lead === null ? element("feed").children[session.turns.length - 1 - index] : panelRow(lead);
    node?.scrollIntoView?.({ block: "nearest" });
    node?.querySelector(".turn-line, .since-line")?.focus({ preventScroll: true });
    setTimeout(() => {
        if (flashed !== flash)
            return;
        flashed = null;
        for (const slot of ["feed", "context-slot"])
            element(slot).querySelectorAll(".turn.flash, .since-turn.flash").forEach((each) => each.classList.remove("flash"));
    }, flashMs);
    revealTurn(turn);
}
