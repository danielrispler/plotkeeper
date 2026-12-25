import { blockedWaits, stateLabels } from "./types.js";
import { times } from "./times.js";
import { shortPaths } from "./paths.js";
import { NO_FOOTPRINT } from "./map-live.js";
function stripLabel(folder) {
    return /^issue-(\d+)/.exec(folder)?.[1] ?? folder.slice(0, 4);
}
function firstWords(turns = []) {
    const prompt = turns.find((turn) => turn.prompt && !turn.wake_up)?.prompt.trim().replace(/\s+/g, " ") ?? "";
    return (/^.{1,40}(?= |$)/u.exec(prompt) ?? /^.{1,40}/u.exec(prompt))?.[0] ?? "";
}
export function sessionName(session) {
    if (session.name)
        return session.name;
    const about = session.prompt_name || firstWords(session.turns);
    if (about)
        return session.identity.issue === null ? about : `#${session.identity.issue} · ${about}`;
    return session.identity.name || session.folder_name;
}
const thousands = (n) => `${Math.round(n / 1000).toLocaleString("en-US")}k`;
export function contextText(context) {
    return context ? thousands(context.tokens) : "";
}
export function contextTitle(context) {
    return context ? `${thousands(context.tokens)} tokens used` : "";
}
export function rowMark(session) {
    return contextText(session.transcript.context);
}
export function agentState(session, agent) {
    return session.asker?.agent === agent.id ? [stateLabels.needs_you, "needs_you"] : [agent.status, agent.status];
}
export const landedWord = "Landed — safe to delete";
export const showsLanded = (state, landed) => landed && ["your_turn", "idle", "ended"].includes(state);
export function status(state, unseen = false, landed = false, unwatched = false) {
    const label = (stateLabels[state] ?? state) + (state === "idle" && unwatched ? "?" : "");
    if (showsLanded(state, landed))
        return ["check", landedWord];
    if (state === "needs_you")
        return ["bubble", label];
    if (state === "running")
        return ["spinner", label];
    if (unseen)
        return ["filled", `${label}, not seen`];
    if (state === "your_turn")
        return ["dot", label];
    return ["ring", label];
}
export function secondLine(session, headline = () => null) {
    const open = session.questions.filter((question) => question.answer === "open").at(-1);
    const waiting = (session.blocked_commands ?? []).filter((card) => blockedWaits(card.status)).length;
    if (waiting > 0 && session.state !== "ended" && !(session.state === "needs_you" && open)) {
        return `${waiting} blocked ${waiting === 1 ? "command" : "commands"} waiting`;
    }
    if (session.state === "running")
        return session.transcript?.intention || (session.line ?? "");
    if (session.unseen && !showsLanded(session.state, !!session.landed) && (session.state === "your_turn" || session.state === "idle"))
        return headline(session);
    if (session.state !== "needs_you")
        return null;
    return open?.questions[0]?.question?.split("\n")[0] ?? session.line ?? "";
}
export function chipText(sessions) {
    const count = sessions.filter((session) => session.state === "needs_you").length;
    return count ? `${count} ${count === 1 ? "needs" : "need"} you` : "";
}
const parentId = (agent) => (typeof agent.parent === "string" ? agent.parent : agent.parent.agent);
export function childrenOf(session) {
    const children = new Map();
    for (const agent of session.agents) {
        const parent = parentId(agent);
        const siblings = children.get(parent) ?? [];
        siblings.push(agent);
        children.set(parent, siblings);
    }
    return children;
}
export function hidden(children, agent) {
    return agent.faded && (children.get(agent.id) ?? []).every((child) => hidden(children, child));
}
export const doneCount = (all, children = []) => children.filter((agent) => hidden(all, agent)).length;
const standsOut = (session, agent) => session.asker?.agent === agent.id || (agent.failed && !agent.opened);
export function heldAgents(session, known) {
    const byId = new Map(session.agents.map((agent) => [agent.id, agent]));
    const kept = new Set(session.agents.filter(known));
    for (const agent of session.agents.filter((agent) => standsOut(session, agent))) {
        for (let at = agent; at && !kept.has(at); at = byId.get(parentId(at)))
            kept.add(at);
    }
    return session.agents.filter((agent) => kept.has(agent));
}
export function drawn(session, children, parent, depth, shut, under = false) {
    return (children.get(parent) ?? []).flatMap((agent) => {
        const below = drawn(session, children, agent.id, depth + 1, shut, under || shut.has(agent.id));
        const shown = !hidden(children, agent) && (!under || standsOut(session, agent));
        return [...(shown ? [{ agent, depth }] : []), ...below];
    });
}
export function folds(session, children, parents, shut) {
    const count = (under) => parents.flatMap((parent) => drawn(session, children, parent, 0, shut, under)).length;
    const all = count(false);
    if (!all)
        return null;
    const open = !parents[0] || !shut.has(parents[0]);
    return { open, hiding: open ? 0 : all - count(true) };
}
export function rowTime(session, selected) {
    return (selected && session.turn_span && times(session, null)[1]) || null;
}
export function plain(line) {
    return line
        .split("`")
        .map((part, i) => (i % 2 ? part : part.replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(i ? /\*\*|__/g : /\*\*|__|^#{1,6}\s+/g, "")))
        .join("`");
}
export function rowText(line) {
    const [shown, full] = shortPaths(plain(line));
    return [shown, full || /\]\([^)]*\)/.test(line) ? line : ""];
}
export function agentLine(state, details) {
    return state === "running" || state === "needs_you" ? details.filter(Boolean).join(" · ") : null;
}
export function stripLabels(sessions) {
    const base = sessions.map((session) => session.identity.issue === null ? stripLabel(sessionName(session)) : String(session.identity.issue));
    const nth = new Map();
    return base.map((label) => {
        if (base.indexOf(label) === base.lastIndexOf(label))
            return label;
        nth.set(label, (nth.get(label) ?? 0) + 1);
        return `${label}·${nth.get(label)}`;
    });
}
export const CLEAR_WINDOW_MS = 8000;
function commitDue({ hidden, pending, committed, tell }, deps) {
    const due = [...pending.keys()].map((id) => ({ id, session: deps.landed(id) }));
    pending.clear();
    tell();
    for (const { id, session } of due) {
        if (!session) {
            hidden.delete(id);
            continue;
        }
        committed.set(id, session.last_event_at);
        void Promise.resolve(deps.commit(session)).catch(() => {
            hidden.delete(id);
            tell();
        });
    }
}
export function clearing(time, deps, hidden = new Set()) {
    const state = { hidden, pending: new Map(), committed: new Map(), tell: () => deps.changed([...state.pending.values()]) };
    const { pending, committed, tell } = state;
    let timer = null;
    const stop = () => {
        if (timer !== null)
            time.clear(timer);
        timer = null;
    };
    return {
        hidden,
        clear(sessions) {
            for (const s of sessions) {
                pending.set(s.id, s);
                hidden.add(s.id);
            }
            stop();
            timer = time.set(() => {
                timer = null;
                commitDue(state, deps);
            }, CLEAR_WINDOW_MS);
            tell();
        },
        undo() {
            stop();
            for (const id of pending.keys())
                hidden.delete(id);
            pending.clear();
            tell();
        },
        sync() {
            let dropped = false;
            for (const id of [...hidden]) {
                const session = deps.landed(id);
                if (session && (pending.has(id) || session.last_event_at === committed.get(id)))
                    continue;
                hidden.delete(id);
                dropped = pending.delete(id) || dropped;
            }
            if (!dropped)
                return;
            if (pending.size === 0)
                stop();
            tell();
        },
    };
}
export function listSpace(target) {
    return ![".item", "summary", ".project-head", "button"].some((selector) => target.closest(selector));
}
export const inHistory = (session) => session.state === "ended" || !!session.off_list;
export const sidebarSessions = (sessions, hidden = new Set()) => sessions.filter((session) => !inHistory(session) && !hidden.has(session.id));
export const landedToClear = (sessions, hidden = new Set()) => sidebarSessions(sessions, hidden).filter((session) => showsLanded(session.state, session.landed));
export function withNote(title, note) {
    const base = title.split("\n").filter((line) => line !== NO_FOOTPRINT).join("\n");
    return note ? `${base}\n${note}` : base;
}
