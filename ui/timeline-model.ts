// Timeline mode's rules (spec #1085, ticket #1087): pure functions over a session's turns, subagents and ledger calls, with no DOM, so
// Node tests them. The mode's drawing (`timeline.ts`) reads them.

import { absolutePath, pathUnder } from "./paths.js";
import { rowLine } from "./session-panel-model.js";
import type { Session, SessionCall, Subagent, Turn } from "./types.js";
import { plural } from "./words.js";

/**
 * The turn entering starts at: the turn whose id is `at` (a ruled-out note's Open turn, spec #1134) when the session has it, else the first
 * unseen one (`seen` counts those seen), else the latest; null with no turn.
 */
export function entryTurn(turns: readonly Pick<Turn, "id">[], seen: number, at: string | null = null): number | null {
  const asked = at === null ? -1 : turns.findIndex((turn) => turn.id === at);
  if (asked >= 0) return asked;
  const count = turns.length;
  if (count <= 0) return null;
  return seen < count ? Math.max(0, seen) : count - 1;
}

// A line that is only a rule (`---`, `***`, `___`, `- - -`) or only an ellipsis.
const NOISE = /^\s*(([-*_]\s*){3,}|…|\.{3})\s*$/;

/** The agent's reply as prose: no rule lines, no lone ellipses, a run of blank lines folded to one, the ends trimmed. */
export const cleanReply = (said: string): string =>
  said
    .split("\n")
    .filter((line) => !NOISE.test(line))
    .join("\n")
    .replace(/\n\s*\n(\s*\n)+/g, "\n\n")
    .trim();
type Where = Pick<Session, "cwd" | "project">;

/**
 * A call's file as the map places it, relative to the repository: inside a worktree under `.claude/worktrees/<name>/`, else under the
 * project, else under the session's folder. A session folder inside the project counts as the project, since it follows the agent's `cd`
 * and map paths are the repository's. A relative path stays; a file outside them, or none, is null.
 */
export function relPath(file: string | null, where: Where): string | null {
  if (!file) return null;
  const tree = /\/\.claude\/worktrees\/[^/]+\/(.+)$/.exec(file);
  if (tree?.[1]) return tree[1];
  for (const root of [where.project, where.cwd]) {
    const relative = root ? pathUnder(file, root) : null;
    if (relative !== null) return relative;
  }
  return absolutePath(file) ? null : file;
}

/** How soon a draw asks again for what may have changed or failed: a live session's ledger, a failed call's output whose ask failed. */
export const AGAIN_MS = 3_000;

/** What the mode last read of a session's ledger: the key it was read under (`ledgerAsk`), when, and whether that ask failed. */
export type LedgerRead = { key: string; at: number; failed: boolean };

/**
 * Whether a draw asks for the session's ledger (`session_calls`) again, and under which key; null while the last read holds. Asked as turns
 * come or end, and, while a turn or a subagent still runs or after a failed ask, `AGAIN_MS` after the last ask: the session's own updates
 * draw the panel, so a running turn's calls come in as it goes, with no timer of the mode's own.
 */
export function ledgerAsk(session: { turns: Pick<Turn, "ended_at">[]; agents: Pick<Subagent, "ended_at">[] }, last: LedgerRead | undefined, now: number): string | null {
  // A subagent that ends after the last turn ended changes the key, so its last calls are read.
  const ends = session.agents.filter((agent) => agent.ended_at !== null).length;
  const key = `${session.turns.length} ${session.turns.at(-1)?.ended_at ?? "live"} ${ends}/${session.agents.length}`;
  const live = session.turns.at(-1)?.ended_at === null || session.agents.some((agent) => agent.ended_at === null);
  return last?.key !== key || ((live || last.failed) && now - last.at >= AGAIN_MS) ? key : null;
}

/** Turn `turn`'s calls in time order: its own agent's and its subagents' (a subagent's calls carry the turn that spawned it). */
export const callsOf = (calls: SessionCall[], turn: number): SessionCall[] => calls.filter((call) => call.turn === turn).sort((a, b) => a.at - b.at);

/**
 * A part's mark at the mode's moment. At a turn, each part it touched (`look` "turn"): ✓, or ✗ (`failed`) when an edit on it failed. At a
 * step (ticket #1088), its part solid ("now", ✗ when the step failed), the turn's earlier edits dashed ("edited") and its earlier reads
 * faint ("read"); `agents` names the subagents running on the part then, with no `look` on a part marked only for them.
 */
export type Mark = { part: string; look: "turn" | "now" | "edited" | "read" | null; failed: boolean; agents: string[] };

/**
 * The map's marks for a turn: each part its changed files (`turn.files`) or its edits touched, in the order first met, ✗ where an edit on
 * the part failed. Reads, commands and files the map doesn't place mark nothing. `placed` is `map_place`'s answer, by repo-relative path.
 */
export function turnMarks(where: Where, turn: Pick<Turn, "files">, calls: SessionCall[], placed: Record<string, string[]>): Mark[] {
  const marks = new Map<string, boolean>();
  const touch = (path: string | null, failed: boolean) => {
    for (const part of path === null ? [] : (placed[path] ?? [])) marks.set(part, (marks.get(part) ?? false) || failed);
  };
  for (const file of turn.files?.files ?? []) touch(file.path, false);
  for (const call of calls) if (call.kind === "Edit") touch(relPath(call.file, where), call.failed);
  return [...marks].map(([part, failed]) => ({ part, look: "turn", failed, agents: [] }));
}

// The strip (spec #1085, "The strip"): one lane for the agent and up to `LANES` subagents, then "+N more"; idle gaps over `GAP` fold.
const LANES = 5;
const GAP = 5 * 60_000;
// A folded gap's share of the strip's width, in percent, smaller when there are many so the turns keep most of it.
const FOLD = 3;
const FOLDS = 30;
// The narrowest segment drawn, in percent, so a short turn can still be seen and pressed.
const THINNEST = 0.6;

/** A turn's or a subagent's span on the strip, in percent of its width: `turn` is the turn it goes to on a press. */
type Seg = { x: number; w: number; turn: number | null; on: boolean; live: boolean; failed: boolean };
type Lane = { name: string; title: string; segs: Seg[] };
/**
 * The strip's layout: its lanes and the subagents left out (`more`), its folded gaps, the clock's ends in Unix ms (`live` when something
 * still runs, so `to` is now), the playhead at the current turn's middle (`at`), and the clock itself (`x`, ms to percent), so a later
 * moment inside a turn can put the playhead at its own time.
 */
export type Strip = { lanes: Lane[]; more: number; gaps: { x: number; w: number; label: string }[]; from: number; to: number; live: boolean; at: number; x: (ms: number) => number };

/** A folded gap's label: "8m", "2h", "1d". */
export function gapLabel(ms: number): string {
  const minutes = Math.round(ms / 60_000);
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.round(minutes / 60);
  return hours < 24 ? `${hours}h` : `${Math.round(hours / 24)}d`;
}

type Span = Pick<Turn, "started_at" | "ended_at">;
type StripAgent = Pick<Subagent, "id" | "name" | "started_at" | "ended_at" | "turn">;

/**
 * The strip of a session: its turns on the agent's lane, the `LANES` subagents that started last on theirs, in start order. The clock runs
 * from the first start to the last end (now while something runs); a stretch over `GAP` in which neither a turn nor a subagent runs folds.
 * `current` is the turn the mode is at, and `failed` the turns with a failed call.
 */
export function stripOf(given: { turns: Span[]; agents: StripAgent[]; current: number; now: number; failed: ReadonlySet<number> }): Strip {
  const { turns, agents, current, now, failed } = given;
  // A span runs to now while it runs; an end recorded before its start (another clock's) lasts no time.
  const end = (span: Span) => Math.max(span.started_at, span.ended_at ?? now);
  const spans = [...turns, ...agents].map((span) => [span.started_at, end(span)] as const).sort((a, b) => a[0] - b[0]);
  const from = spans[0]?.[0] ?? now;
  const to = Math.max(from, ...spans.map(([, b]) => b));
  const live = [...turns, ...agents].some((span) => span.ended_at === null);
  // The idle stretches between the merged spans.
  const gaps: [number, number][] = [];
  let reach = from;
  for (const [a, b] of spans) {
    if (a - reach > GAP) gaps.push([reach, a]);
    reach = Math.max(reach, b);
  }
  const fold = gaps.length ? Math.min(FOLD, FOLDS / gaps.length) : 0;
  const busy = to - from - gaps.reduce((sum, [a, b]) => sum + (b - a), 0) || 1;
  const usable = 100 - fold * gaps.length;
  const x = (ms: number) => {
    let at = 0;
    let start = from;
    for (const [a, b] of gaps) {
      if (ms <= a) break;
      if (ms < b) return at + ((a - start) / busy) * usable + ((ms - a) / (b - a)) * fold;
      at += ((a - start) / busy) * usable + fold;
      start = b;
    }
    return Math.min(100, at + ((Math.max(ms, start) - start) / busy) * usable);
  };
  const seg = (span: Span, turn: number | null, on: boolean, isFailed: boolean): Seg => ({ x: x(span.started_at), w: Math.max(x(end(span)) - x(span.started_at), THINNEST), turn, on, live: span.ended_at === null, failed: isFailed });
  const shown = [...agents].sort((a, b) => a.started_at - b.started_at).slice(-LANES);
  const lanes: Lane[] = [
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

/**
 * A turn's title on its card and its neighbour rows: the writer's headline, a wake-up's "<what came back> came back", else the first line of
 * what Daniel asked.
 */
export function turnTitle(given: { headline: string | null; prompt: string; wake: boolean; back: string[] }): string {
  const line = rowLine({ ...given, parts: [], files: 0 });
  if (!line.made || given.wake) return line.words;
  return given.prompt.trim().split("\n")[0]?.trim() || "No prompt";
}

// The wheel past the panel's edge (spec #1085, "Wheel"): a push of `PUSH` px within one gesture moves a turn. A gesture is wheel events
// less than `GESTURE` ms apart; after a move the rest of it (a trackpad's momentum) is spent, and nothing moves for `PAUSE` ms.
const PUSH = 220;
const GESTURE = 300;
const PAUSE = 700;

/** The wheel's count so far: the push of this gesture, its last event, and when it last moved a turn (null while it hasn't). */
export type Push = { sum: number; last: number; moved: number | null };

/**
 * One wheel event, `dy` px down, with the panel scrolled to its `top` or its `end` (both when it doesn't scroll), at `t` ms: the count after
 * it, and the turn it moves to, -1 the earlier, 1 the later, 0 none.
 */
export function pushed(state: Push | undefined, event: { dy: number; top: boolean; end: boolean; t: number }): { state: Push; by: -1 | 0 | 1 } {
  const was = state ?? { sum: 0, last: Number.NEGATIVE_INFINITY, moved: null };
  const gap = event.t - was.last;
  if (was.moved !== null && (event.t - was.moved < PAUSE || gap < GESTURE)) return { state: { ...was, sum: 0, last: event.t }, by: 0 };
  const by = event.dy < 0 && event.top ? -1 : event.dy > 0 && event.end ? 1 : 0;
  if (by === 0) return { state: { sum: 0, last: event.t, moved: null }, by: 0 };
  const sum = (gap >= GESTURE || Math.sign(was.sum) !== by ? 0 : was.sum) + event.dy;
  if (Math.abs(sum) >= PUSH) return { state: { sum: 0, last: event.t, moved: event.t }, by };
  return { state: { sum, last: event.t, moved: null }, by: 0 };
}

// A command's lead that says nothing of what it does: `cd <dir> &&` or `cd <dir>;`, and `NAME=value` env prefixes, any number of each.
const LEAD = /^\s*(cd\s+[^;&\n]+(&&|;)\s*|[A-Za-z_][A-Za-z0-9_]*=\S*\s+)*/;
// A heredoc's opening: `<<EOF`, `<<-'EOF'`, `<<"JS"`.
const HEREDOC = /<<-?\s*['"]?\w+/;

/** A command as one line (ticket #1088): its leading `cd … &&` and env prefixes dropped; a heredoc as "python3 script · 12 lines". */
export function commandLabel(command: string | null): string {
  const lines = (command ?? "").replace(LEAD, "").split("\n");
  const first = lines[0] ?? "";
  if (!HEREDOC.test(first)) return first;
  // The script's lines, between the opening line and its terminator.
  return `${first.split(/\s+/)[0] || "shell"} script · ${plural(Math.max(0, lines.length - 2), "line")}`;
}

/** A step of a turn (ticket #1088): its calls on one map part (`part`), else off the map, the commands, or one failed command. */
export type TurnStep = { key: string; part: string | null; title: string; sub: string; calls: SessionCall[]; failed: boolean };

// A step's group: a part's id, or one of these, which no part id starts with.
const OUTSIDE = "~outside";
const COMMANDS = "~commands";
const FAILED = "~failed ";

// A call's file as its step names it: relative to the repository, else as recorded.
const shownPath = (call: SessionCall, where: Where) => relPath(call.file, where) ?? call.file;

/** Several paths as one line: one by its path, several as "N files in <their common folder>/", or "N files" with none in common. */
function filesLine(paths: string[]): string {
  const unique = [...new Set(paths)];
  if (unique.length <= 1) return unique[0] ?? "";
  const folders = unique.map((path) => path.split("/").slice(0, -1));
  const common: string[] = [];
  for (let i = 0; folders.every((folder) => folder[i] !== undefined && folder[i] === folders[0]?.[i]); i++) common.push(folders[0]?.[i] ?? "");
  const folder = common.join("/");
  return folder ? `${unique.length} files in ${folder}/` : `${unique.length} files`;
}

// What a fileless call did, in a word or a line: a command's label, else its tool.
const callLine = (call: SessionCall) => (call.command ? commandLabel(call.command) : call.tool);

/**
 * Turn's `calls` (time order) as steps by map part (spec #1085, "Steps by map part"): a call with a file the map places goes to its
 * part's step, one with a file off the map to "Files outside the map", a fileless one to "Commands" ("Ran" for one), and a failed fileless
 * one to a step of its own. Steps keep the order each first appeared. Reads and edits come from the call's kind: an Edit is an edit, any
 * other call with a file a read. `placed` is `map_place`'s answer by repo-relative path, and `name` a part's name on the map.
 */
export function stepsOf(calls: SessionCall[], where: Where, placed: Record<string, string[]>, name: (part: string) => string): TurnStep[] {
  const groups = new Map<string, SessionCall[]>();
  for (const call of calls) {
    const path = relPath(call.file, where);
    // A call id is its agent's: Agy numbers calls per agent, so two agents' ids can be the same.
    const group = call.file ? ((path === null ? undefined : placed[path]?.[0]) ?? OUTSIDE) : call.failed ? `${FAILED}${call.agent ?? ""} ${call.call}` : COMMANDS;
    groups.set(group, [...(groups.get(group) ?? []), call]);
  }
  return [...groups].map(([group, list]) => {
    const failed = list.some((call) => call.failed);
    const step = (part: string | null, title: string, sub: string): TurnStep => ({ key: group, part, title, sub, calls: list, failed });
    if (group === COMMANDS) {
      const words = [...new Set(list.map((call) => callLine(call).split(/\s+/)[0] ?? ""))].slice(0, 4).join(", ");
      const one = list.length === 1 && list[0];
      return step(null, one ? "Ran" : "Commands", one ? callLine(one) : `${plural(list.length, list.every((call) => call.command) ? "command" : "call")}: ${words}`);
    }
    const first = list[0];
    if (group.startsWith(FAILED) && first) return step(null, first.command ? "Command" : first.tool, first.command ? commandLabel(first.command) : "");
    const edits = list.filter((call) => call.kind === "Edit").length;
    const reads = list.length - edits;
    const counts = [reads ? `read ${reads}` : "", edits ? `edited ${edits}` : ""].filter(Boolean).join(", ");
    const files = filesLine(list.map((call) => shownPath(call, where) ?? ""));
    const sub = [counts, files].filter(Boolean).join(" · ");
    return group === OUTSIDE ? step(null, "Files outside the map", sub) : step(group, name(group), sub);
  });
}

/** How many calls `calls` are: a patch comes once for each of its files (#1784), under one id, and an id is its agent's. */
export const callCount = (calls: SessionCall[]): number => new Set(calls.map((call) => `${call.agent ?? ""} ${call.call}`)).size;

/** "What it did"'s count: "1 call", "3 steps · 7 calls"; only the calls when each step is one call. */
export const stepsCount = (steps: number, calls: number): string => (steps === calls ? plural(calls, "call") : `${plural(steps, "step")} · ${plural(calls, "call")}`);

type StepAgent = Pick<Subagent, "id" | "name" | "started_at" | "ended_at">;

/**
 * The map's marks at step `at` of a turn's `steps` (spec #1085, "The map shows only this session's moment"): the step's part solid, ✗ when
 * the step failed; the parts of the steps before it dashed where they were edited before it began, faint where only read by then; and each subagent running when
 * the step began named on the part of its latest placed file by then. `calls` are all the session's, `placed` is `map_place`'s answer.
 */
export function stepMarks(given: { where: Where; steps: TurnStep[]; at: number; calls: SessionCall[]; agents: StepAgent[]; placed: Record<string, string[]>; now: number }): Mark[] {
  const { where, steps, at, calls, agents, placed, now } = given;
  const step = steps[at];
  const start = step?.calls[0]?.at;
  if (!step || start === undefined) return [];
  const marks = new Map<string, Mark>();
  if (step.part !== null) marks.set(step.part, { part: step.part, look: "now", failed: step.failed, agents: [] });
  // An earlier step's part is dashed for an edit made before this step began, faint while it was only read by then: a step holds all its
  // part's calls in the turn, later ones too. One patch's edits, each a file's, are at one time.
  for (const before of steps.slice(0, at))
    if (before.part !== null) marks.set(before.part, { part: before.part, look: before.calls.some((call) => call.kind === "Edit" && call.at <= start) ? "edited" : "read", failed: false, agents: [] });
  const partOf = (call: SessionCall) => {
    const path = relPath(call.file, where);
    return path === null ? undefined : placed[path]?.[0];
  };
  for (const agent of agents) {
    if (agent.started_at > start || (agent.ended_at ?? now) < start) continue;
    const part = calls.filter((call) => call.agent === agent.id && call.at <= start && partOf(call) !== undefined).sort((a, b) => a.at - b.at).map(partOf).at(-1);
    if (part === undefined) continue;
    const mark = marks.get(part) ?? { part, look: null, failed: false, agents: [] };
    mark.agents.push(agent.name);
    marks.set(part, mark);
  }
  return [...marks.values()];
}
