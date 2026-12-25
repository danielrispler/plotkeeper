import { nextNeedsYou } from "./keys.js";
import { relPath } from "./timeline-model.js";
const CUT_MS = 7 * 24 * 60 * 60 * 1000;
const inCut = (turn, now) => (turn.ended_at ?? turn.started_at) + CUT_MS >= now;
const editing = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
function inFlight(session) {
    const step = session.last_step;
    const path = session.state === "running" && step && editing.includes(step.tool) ? step.detail : null;
    if (!path)
        return null;
    return relPath(path, session) ?? path;
}
const recentTurns = (session, now) => session.turns.flatMap((turn, index) => (inCut(turn, now) ? [{ turn, index }] : []));
const agentKey = (session, subagent = null) => (subagent ? `${session.id} ${subagent.id}` : session.id);
const touchedPath = (agent, session) => relPath(agent.last_touch?.path ?? null, session);
export function placeGroups(sessions, now, kept = {}) {
    const paths = new Set();
    for (const session of sessions) {
        for (const { turn } of recentTurns(session, now))
            for (const file of turn.files?.files ?? [])
                paths.add(file.path);
        const flight = inFlight(session);
        if (flight)
            paths.add(flight);
        for (const agent of [null, ...runningAgents(session, now)]) {
            for (const path of [touchedPath(agent ?? session, session), kept[agentKey(session, agent)]])
                if (path)
                    paths.add(path);
        }
    }
    return Object.fromEntries([...paths].map((path) => [path, [path]]));
}
export function footprint(session, placed, now, week = []) {
    if (!session)
        return { firm: [], faint: week };
    const nowTurns = nowIndexes(session, now);
    const firm = new Set();
    const all = new Set();
    for (const { turn, index } of recentTurns(session, now)) {
        for (const part of turnParts(turn, placed))
            (nowTurns.has(index) ? firm : all).add(part);
    }
    const flight = inFlight(session);
    if (flight)
        for (const part of placed[flight] ?? [])
            firm.add(part);
    return { firm: [...firm], faint: [...all].filter((part) => !firm.has(part)) };
}
const partsOf = (paths, placed) => [...new Set(paths.flatMap((path) => placed[path] ?? []))];
const turnParts = (turn, placed) => partsOf((turn.files?.files ?? []).map((file) => file.path), placed);
export function marked(session) {
    if (session.state === "running" || session.state === "needs_you")
        return true;
    return (session.state === "your_turn" || session.state === "idle") && session.unseen === true;
}
export function spotlit(given) {
    if (given.brief || given.past)
        return null;
    return [given.hovered, given.open].find((id) => id !== null && given.shown.includes(id)) ?? null;
}
export const NO_FOOTPRINT = "Touched no part in the last 7 days";
export function footprintNote(session, placed, now) {
    const paths = Object.keys(placeGroups([session], now));
    if (paths.some((path) => !(path in placed)))
        return null;
    const { firm, faint } = footprint(session, placed, now);
    return firm.length || faint.length ? null : NO_FOOTPRINT;
}
export function sessionHere(session, part, placed, now) {
    const recent = recentTurns(session, now);
    const rows = recent
        .filter(({ turn }) => turnParts(turn, placed).includes(part))
        .map(({ turn, index }) => ({ turn, index, number: index + 1 }))
        .reverse();
    const pending = recent.some(({ turn }) => (turn.files?.files ?? []).some((file) => !(file.path in placed)));
    return { rows, older: session.turns.some((turn) => !inCut(turn, now)), pending };
}
export function turnLight(turn, placed, now, brief) {
    return brief || !inCut(turn, now) ? [] : turnParts(turn, placed);
}
export const OLD_TURN = "Files older than 7 days aren't shown on the map";
export function oldTurn(turn, trees, now) {
    return trees && !inCut(turn, now);
}
const QUIET_MS = 2 * 60 * 60 * 1000;
const runningAgents = (session, now) => session.agents.filter((agent) => agent.status === "running" && now - (agent.last_event_at ?? agent.started_at) < QUIET_MS);
const agentFile = (agent, file) => file.agent === agent.id || file.agent === agent.name;
const ownFile = (session, file) => !session.agents.some((agent) => agentFile(agent, file));
function spawningTurns(session, now) {
    if (session.state === "ended")
        return new Set();
    const recent = new Set(recentTurns(session, now).map(({ index }) => index));
    return new Set(runningAgents(session, now).flatMap((agent) => (agent.turn !== null && recent.has(agent.turn) ? [agent.turn] : [])));
}
const nowIndexes = (session, now) => {
    const nowTurns = spawningTurns(session, now);
    const latest = session.turns.length - 1;
    const last = session.turns.at(-1);
    if (last && inCut(last, now))
        nowTurns.add(latest);
    return nowTurns;
};
function nowFiles(session, now) {
    const spawning = spawningTurns(session, now);
    const agents = runningAgents(session, now);
    return [...nowIndexes(session, now)].sort((a, b) => a - b).flatMap((index) => {
        const files = session.turns[index]?.files?.files ?? [];
        return spawning.has(index) ? files : files.filter((file) => ownFile(session, file) || agents.some((agent) => agentFile(agent, file)));
    });
}
export function nowParts(session, placed, now) {
    const flight = inFlight(session);
    return partsOf([...nowFiles(session, now).map((file) => file.path), ...(flight ? [flight] : [])], placed);
}
function mostOf(paths, partOf, order) {
    const held = new Map();
    for (const path of new Set(paths)) {
        const part = partOf(path);
        if (part !== undefined)
            held.set(part, [...(held.get(part) ?? []), path]);
    }
    const [most] = [...held].sort(([a, x], [b, y]) => y.length - x.length || order.indexOf(a) - order.indexOf(b));
    return most?.[1][0] ?? null;
}
export function standing(sessions, placed, kept, now, order, failed = new Set()) {
    const partOf = (path) => (Object.hasOwn(placed, path) ? placed[path]?.find((part) => order.includes(part)) : undefined);
    const waiting = (session) => Object.keys(placeGroups([session], now)).some((path) => !Object.hasOwn(placed, path) && !failed.has(path));
    const next = { ...kept };
    const agents = [];
    const unplaced = [];
    for (const session of sessions) {
        const stand = (subagent, turns) => {
            const key = agentKey(session, subagent);
            const touch = (subagent ?? session).last_touch ?? null;
            const touched = touchedPath(subagent ?? session, session);
            const before = kept[key] ?? null;
            const most = () => turns.map((paths) => mostOf(paths, partOf, order)).find((path) => path !== null) ?? null;
            const waits = touched !== null && !Object.hasOwn(placed, touched);
            const [path] = (waits ? [before] : touch ? [touched, before, most()] : [most(), before]).filter((one) => one !== null && partOf(one) !== undefined);
            const part = path ? partOf(path) : undefined;
            if (!path || part === undefined)
                return null;
            next[key] = path;
            const work = subagent ? turns.flat() : (turns[0] ?? []);
            const changed = touch ? touch.changed : work.length > 0;
            const files = [...new Set(changed ? [...work, ...(touched === null ? [] : [touched])] : [])].flatMap((file) => {
                const on = partOf(file);
                return on === undefined ? [] : [{ path: file, part: on }];
            });
            const look = subagent || session.state === "running" || session.state === "needs_you" ? (changed ? "editing" : "reading") : "finished";
            return { key, session, subagent, part, look, files };
        };
        const latest = recentTurns(session, now).reverse();
        const changedBy = (counts) => latest.map(({ turn }) => (turn.files?.files ?? []).filter(counts).map((file) => file.path));
        const own = stand(null, changedBy((file) => ownFile(session, file)));
        const subagents = session.state === "ended" ? [] : runningAgents(session, now).flatMap((agent) => stand(agent, changedBy((file) => agentFile(agent, file))) ?? []);
        const here = [...(own && marked(session) ? [own] : []), ...subagents];
        if (session.state === "needs_you") {
            const asker = session.asker?.agent ?? null;
            const carries = subagents.find(({ subagent }) => asker !== null && (subagent?.id === asker || subagent?.name === asker)) ?? own;
            if (carries)
                carries.look = "needs-you";
            else if (!waiting(session))
                unplaced.push(session);
        }
        agents.push(...here);
    }
    return { agents: [...agents.filter((one) => one.look === "needs-you"), ...agents.filter((one) => one.look !== "needs-you")], kept: next, unplaced };
}
export const agentsOn = (agents, parts) => agents.flatMap(({ key, session, subagent, look, part, files }) => parts.includes(part) ? [{ key, session, subagent, look, files: files.filter((file) => parts.includes(file.part)).map((file) => file.path) }] : []);
export function seated(before, here, room) {
    const on = new Set(here.map((one) => one.key));
    const asks = new Set(here.flatMap((one) => (one.look === "needs-you" ? [one.key] : [])));
    const kept = (before?.seats ?? []).map((key) => (on.has(key) ? key : null));
    const known = new Set([...(before?.seats ?? []), ...(before?.waiting ?? [])]);
    const seats = Array.from({ length: room }, (_, i) => kept[i] ?? null);
    const waiting = [...kept.slice(room).filter((key) => key !== null), ...(before?.waiting ?? []).filter((key) => on.has(key)), ...[...on].filter((key) => !known.has(key))];
    const sit = (key, seat) => {
        const from = seats[seat] ?? null;
        seats[seat] = key;
        waiting.splice(waiting.indexOf(key), 1);
        if (from !== null)
            waiting.unshift(from);
    };
    for (const key of waiting.filter((one) => asks.has(one))) {
        const free = seats.indexOf(null);
        const seat = free >= 0 ? free : seats.reduce((last, one, i) => (one !== null && !asks.has(one) ? i : last), -1);
        if (seat >= 0)
            sit(key, seat);
    }
    for (let seat = seats.indexOf(null); seat >= 0 && waiting[0] !== undefined; seat = seats.indexOf(null))
        sit(waiting[0], seat);
    return { seats: seats.filter((key) => key !== null), waiting };
}
const MOST_SEATS = 3;
export const SEAT_GAP = 3;
const COUNT_ROOM = 30;
const PAST_EDGES = 10;
export function seatRoom(width, size) {
    for (let seats = MOST_SEATS; seats > 1; seats--) {
        if (seats * (size + SEAT_GAP) - SEAT_GAP + COUNT_ROOM <= width + PAST_EDGES)
            return seats;
    }
    return 1;
}
export function lastChangers(agents, before = new Map()) {
    const has = new Map(agents.map((agent) => [agent.key, new Set(agent.files.map((file) => file.path))]));
    const by = new Map([...before].filter(([path, { key }]) => has.get(key)?.has(path)));
    for (const agent of agents) {
        const { last_touch: touch } = agent.subagent ?? agent.session;
        const touched = touchedPath(agent.subagent ?? agent.session, agent.session);
        for (const { path } of agent.files) {
            const at = touch && touched === path ? touch.at : 0;
            const known = by.get(path);
            if (!known || at > known.at)
                by.set(path, { key: agent.key, at });
        }
    }
    return by;
}
export function pixelsOn(agents, parts, before, changers) {
    const here = new Set(agents.flatMap(({ files }) => files.flatMap(({ path, part }) => (parts.includes(part) ? [path] : []))));
    const byKey = new Map(agents.map((agent) => [agent.key, agent]));
    return [...new Set([...before.filter((path) => here.has(path)), ...here])].flatMap((path) => {
        const agent = byKey.get(changers.get(path)?.key ?? "");
        return agent ? [{ path, agent, done: agent.look === "finished" }] : [];
    });
}
export function lastChange({ session, subagent }) {
    const touch = (subagent ?? session).last_touch;
    const path = touchedPath(subagent ?? session, session);
    return touch?.changed && path !== null ? { path, id: `${touch.at} ${path}` } : null;
}
const askingOf = (notPlaced) => notPlaced.filter((session) => session.state === "needs_you");
export function notPlacedLine(notPlaced) {
    const asking = askingOf(notPlaced).length;
    return asking ? `${asking} ${asking === 1 ? "needs" : "need"} you \u00B7 not on the map` : null;
}
export const notPlacedTarget = (notPlaced, open) => nextNeedsYou(askingOf(notPlaced), open);
