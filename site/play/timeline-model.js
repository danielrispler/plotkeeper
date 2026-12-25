import { absolutePath, pathUnder } from "./paths.js";
import { rowLine } from "./session-panel-model.js";
import { plural } from "./words.js";
export function entryTurn(turns, seen, at = null) {
    const asked = at === null ? -1 : turns.findIndex((turn) => turn.id === at);
    if (asked >= 0)
        return asked;
    const count = turns.length;
    if (count <= 0)
        return null;
    return seen < count ? Math.max(0, seen) : count - 1;
}
const NOISE = /^\s*(([-*_]\s*){3,}|…|\.{3})\s*$/;
export const cleanReply = (said) => said
    .split("\n")
    .filter((line) => !NOISE.test(line))
    .join("\n")
    .replace(/\n\s*\n(\s*\n)+/g, "\n\n")
    .trim();
export function relPath(file, where) {
    if (!file)
        return null;
    const tree = /\/\.claude\/worktrees\/[^/]+\/(.+)$/.exec(file);
    if (tree?.[1])
        return tree[1];
    for (const root of [where.project, where.cwd]) {
        const relative = root ? pathUnder(file, root) : null;
        if (relative !== null)
            return relative;
    }
    return absolutePath(file) ? null : file;
}
export const AGAIN_MS = 3_000;
export function ledgerAsk(session, last, now) {
    const ends = session.agents.filter((agent) => agent.ended_at !== null).length;
    const key = `${session.turns.length} ${session.turns.at(-1)?.ended_at ?? "live"} ${ends}/${session.agents.length}`;
    const live = session.turns.at(-1)?.ended_at === null || session.agents.some((agent) => agent.ended_at === null);
    return last?.key !== key || ((live || last.failed) && now - last.at >= AGAIN_MS) ? key : null;
}
export const callsOf = (calls, turn) => calls.filter((call) => call.turn === turn).sort((a, b) => a.at - b.at);
export function turnMarks(where, turn, calls, placed) {
    const marks = new Map();
    const touch = (path, failed) => {
        for (const part of path === null ? [] : (placed[path] ?? []))
            marks.set(part, (marks.get(part) ?? false) || failed);
    };
    for (const file of turn.files?.files ?? [])
        touch(file.path, false);
    for (const call of calls)
        if (call.kind === "Edit")
            touch(relPath(call.file, where), call.failed);
    return [...marks].map(([part, failed]) => ({ part, look: "turn", failed, agents: [] }));
}
const LANES = 5;
const GAP = 5 * 60_000;
const FOLD = 3;
const FOLDS = 30;
const THINNEST = 0.6;
export function gapLabel(ms) {
    const minutes = Math.round(ms / 60_000);
    if (minutes < 60)
        return `${minutes}m`;
    const hours = Math.round(minutes / 60);
    return hours < 24 ? `${hours}h` : `${Math.round(hours / 24)}d`;
}
export function stripOf(given) {
    const { turns, agents, current, now, failed } = given;
    const end = (span) => Math.max(span.started_at, span.ended_at ?? now);
    const spans = [...turns, ...agents].map((span) => [span.started_at, end(span)]).sort((a, b) => a[0] - b[0]);
    const from = spans[0]?.[0] ?? now;
    const to = Math.max(from, ...spans.map(([, b]) => b));
    const live = [...turns, ...agents].some((span) => span.ended_at === null);
    const gaps = [];
    let reach = from;
    for (const [a, b] of spans) {
        if (a - reach > GAP)
            gaps.push([reach, a]);
        reach = Math.max(reach, b);
    }
    const fold = gaps.length ? Math.min(FOLD, FOLDS / gaps.length) : 0;
    const busy = to - from - gaps.reduce((sum, [a, b]) => sum + (b - a), 0) || 1;
    const usable = 100 - fold * gaps.length;
    const x = (ms) => {
        let at = 0;
        let start = from;
        for (const [a, b] of gaps) {
            if (ms <= a)
                break;
            if (ms < b)
                return at + ((a - start) / busy) * usable + ((ms - a) / (b - a)) * fold;
            at += ((a - start) / busy) * usable + fold;
            start = b;
        }
        return Math.min(100, at + ((Math.max(ms, start) - start) / busy) * usable);
    };
    const seg = (span, turn, on, isFailed) => ({ x: x(span.started_at), w: Math.max(x(end(span)) - x(span.started_at), THINNEST), turn, on, live: span.ended_at === null, failed: isFailed });
    const shown = [...agents].sort((a, b) => a.started_at - b.started_at).slice(-LANES);
    const lanes = [
        { name: "Agent", title: "The agent's turns", segs: turns.map((turn, i) => seg(turn, i, i === current, failed.has(i))) },
        ...shown.map((agent) => ({ name: agent.name, title: `Subagent: ${agent.name}`, segs: [seg(agent, agent.turn, agent.turn === current, false)] })),
    ];
    const turn = turns[current];
    return {
        lanes,
        more: agents.length - shown.length,
        gaps: gaps.map(([a, b]) => ({ x: x(a), w: fold, label: gapLabel(b - a) })),
        from,
        to,
        live,
        at: turn ? (x(turn.started_at) + x(end(turn))) / 2 : 0,
        x,
    };
}
export function turnTitle(given) {
    const line = rowLine({ ...given, parts: [], files: 0 });
    if (!line.made || given.wake)
        return line.words;
    return given.prompt.trim().split("\n")[0]?.trim() || "No prompt";
}
const PUSH = 220;
const GESTURE = 300;
const PAUSE = 700;
export function pushed(state, event) {
    const was = state ?? { sum: 0, last: Number.NEGATIVE_INFINITY, moved: null };
    const gap = event.t - was.last;
    if (was.moved !== null && (event.t - was.moved < PAUSE || gap < GESTURE))
        return { state: { ...was, sum: 0, last: event.t }, by: 0 };
    const by = event.dy < 0 && event.top ? -1 : event.dy > 0 && event.end ? 1 : 0;
    if (by === 0)
        return { state: { sum: 0, last: event.t, moved: null }, by: 0 };
    const sum = (gap >= GESTURE || Math.sign(was.sum) !== by ? 0 : was.sum) + event.dy;
    if (Math.abs(sum) >= PUSH)
        return { state: { sum: 0, last: event.t, moved: event.t }, by };
    return { state: { sum, last: event.t, moved: null }, by: 0 };
}
const LEAD = /^\s*(cd\s+[^;&\n]+(&&|;)\s*|[A-Za-z_][A-Za-z0-9_]*=\S*\s+)*/;
const HEREDOC = /<<-?\s*['"]?\w+/;
export function commandLabel(command) {
    const lines = (command ?? "").replace(LEAD, "").split("\n");
    const first = lines[0] ?? "";
    if (!HEREDOC.test(first))
        return first;
    return `${first.split(/\s+/)[0] || "shell"} script · ${plural(Math.max(0, lines.length - 2), "line")}`;
}
const OUTSIDE = "~outside";
const COMMANDS = "~commands";
const FAILED = "~failed ";
const shownPath = (call, where) => relPath(call.file, where) ?? call.file;
function filesLine(paths) {
    const unique = [...new Set(paths)];
    if (unique.length <= 1)
        return unique[0] ?? "";
    const folders = unique.map((path) => path.split("/").slice(0, -1));
    const common = [];
    for (let i = 0; folders.every((folder) => folder[i] !== undefined && folder[i] === folders[0]?.[i]); i++)
        common.push(folders[0]?.[i] ?? "");
    const folder = common.join("/");
    return folder ? `${unique.length} files in ${folder}/` : `${unique.length} files`;
}
const callLine = (call) => (call.command ? commandLabel(call.command) : call.tool);
export function stepsOf(calls, where, placed, name) {
    const groups = new Map();
    for (const call of calls) {
        const path = relPath(call.file, where);
        const group = call.file ? ((path === null ? undefined : placed[path]?.[0]) ?? OUTSIDE) : call.failed ? `${FAILED}${call.agent ?? ""} ${call.call}` : COMMANDS;
        groups.set(group, [...(groups.get(group) ?? []), call]);
    }
    return [...groups].map(([group, list]) => {
        const failed = list.some((call) => call.failed);
        const step = (part, title, sub) => ({ key: group, part, title, sub, calls: list, failed });
        if (group === COMMANDS) {
            const words = [...new Set(list.map((call) => callLine(call).split(/\s+/)[0] ?? ""))].slice(0, 4).join(", ");
            const one = list.length === 1 && list[0];
            return step(null, one ? "Ran" : "Commands", one ? callLine(one) : `${plural(list.length, list.every((call) => call.command) ? "command" : "call")}: ${words}`);
        }
        const first = list[0];
        if (group.startsWith(FAILED) && first)
            return step(null, first.command ? "Command" : first.tool, first.command ? commandLabel(first.command) : "");
        const edits = list.filter((call) => call.kind === "Edit").length;
        const reads = list.length - edits;
        const counts = [reads ? `read ${reads}` : "", edits ? `edited ${edits}` : ""].filter(Boolean).join(", ");
        const files = filesLine(list.map((call) => shownPath(call, where) ?? ""));
        const sub = [counts, files].filter(Boolean).join(" · ");
        return group === OUTSIDE ? step(null, "Files outside the map", sub) : step(group, name(group), sub);
    });
}
export const stepsCount = (steps, calls) => (steps === calls ? plural(calls, "call") : `${plural(steps, "step")} · ${plural(calls, "call")}`);
export function stepMarks(given) {
    const { where, steps, at, calls, agents, placed, now } = given;
    const step = steps[at];
    const start = step?.calls[0]?.at;
    if (!step || start === undefined)
        return [];
    const marks = new Map();
    if (step.part !== null)
        marks.set(step.part, { part: step.part, look: "now", failed: step.failed, agents: [] });
    for (const before of steps.slice(0, at))
        if (before.part !== null)
            marks.set(before.part, { part: before.part, look: before.calls.some((call) => call.kind === "Edit" && call.at < start) ? "edited" : "read", failed: false, agents: [] });
    const partOf = (call) => {
        const path = relPath(call.file, where);
        return path === null ? undefined : placed[path]?.[0];
    };
    for (const agent of agents) {
        if (agent.started_at > start || (agent.ended_at ?? now) < start)
            continue;
        const part = calls.filter((call) => call.agent === agent.id && call.at <= start && partOf(call) !== undefined).sort((a, b) => a.at - b.at).map(partOf).at(-1);
        if (part === undefined)
            continue;
        const mark = marks.get(part) ?? { part, look: null, failed: false, agents: [] };
        mark.agents.push(agent.name);
        marks.set(part, mark);
    }
    return [...marks.values()];
}
