// The live link's rules (spec danielrispler/plotkeeper#549, ticket #559): pure functions over the sessions the page already holds, which
// the map's drawing (`map-agents.ts`) and the story read. Placement is per path: `map_place` is asked one group per distinct path, and its
// answer (`Placement`, a path to the part that owns it) is folded back here per session, Worker and turn.

import { nextNeedsYou } from "./keys.js";
import { relPath } from "./timeline-model.js";
import type { Session, Subagent, Turn, TurnFile } from "./types.js";

// The page's 7-day cut, mirroring core's `SINCE_MS` (`core/src/turn_files.rs`): core asks for a turn's files only within it, but keeps
// them after, so the page applies the cut itself.
const CUT_MS = 7 * 24 * 60 * 60 * 1000;

// Whether a turn counts: its end, or its start if it never ended, is within the cut of `now`, whatever files it still holds.
const inCut = (turn: Pick<Turn, "started_at" | "ended_at">, now: number) => (turn.ended_at ?? turn.started_at) + CUT_MS >= now;

const editing = ["Edit", "Write", "MultiEdit", "NotebookEdit"];

// Place a Running session's edit by its checkout-relative path when available. `relPath` also strips drive-letter roots.
// The last edit of a session that stopped never counts.
function inFlight(session: Pick<Session, "state" | "last_step" | "cwd" | "project">): string | null {
  const step = session.last_step;
  const path = session.state === "running" && step && editing.includes(step.tool) ? step.detail : null;
  if (!path) return null;
  return relPath(path, session) ?? path;
}

// A session's turns within the cut, with their index in `session.turns`.
const recentTurns = (session: Pick<Session, "turns">, now: number) =>
  session.turns.flatMap((turn, index) => (inCut(turn, now) ? [{ turn, index }] : []));

// An agent's name in `Kept` and on the map: its session's id, and a subagent's own after it.
const agentKey = (session: Session, subagent: Subagent | null = null) => (subagent ? `${session.id} ${subagent.id}` : session.id);

// The path that last placed each agent on a part, by `agentKey`: a file no part owns moves nobody, and another map places the path anew.
export type Kept = Readonly<Record<string, string>>;

// The file an agent last changed this turn, or else last read, relative to the repository; null with none, or for one outside it.
const touchedPath = (agent: Pick<Session, "last_touch">, session: Session) => relPath(agent.last_touch?.path ?? null, session);

// The paths `map_place` is asked about for `sessions` (the shown project's): every file of every turn within the cut, Workers' included,
// each Running session's in-flight edit, and each agent's last touch and the path that last placed it (`kept`); one group per distinct
// path, keyed by the path.
export function placeGroups(sessions: Session[], now: number, kept: Kept = {}): Record<string, string[]> {
  const paths = new Set<string>();
  for (const session of sessions) {
    for (const { turn } of recentTurns(session, now)) for (const file of turn.files?.files ?? []) paths.add(file.path);
    const flight = inFlight(session);
    if (flight) paths.add(flight);
    for (const agent of [null, ...runningAgents(session, now)]) {
      for (const path of [touchedPath(agent ?? session, session), kept[agentKey(session, agent)]]) if (path) paths.add(path);
    }
  }
  return Object.fromEntries([...paths].map((path) => [path, [path]]));
}

// Where `map_place` put each path: the part that owns it, or none for an unowned or ignored file.
export type Placement = Record<string, string[]>;

// A session's footprint: the parts its turns within the cut changed, Workers' files included; `firm` the now turns', `faint` the rest.
export type Footprint = { firm: string[]; faint: string[] };
export function footprint(session: Session | null, placed: Placement, now: number, week: string[] = []): Footprint {
  if (!session) return { firm: [], faint: week };
  const nowTurns = nowIndexes(session, now);
  const firm = new Set<string>();
  const all = new Set<string>();
  for (const { turn, index } of recentTurns(session, now)) {
    for (const part of turnParts(turn, placed)) (nowTurns.has(index) ? firm : all).add(part);
  }
  const flight = inFlight(session);
  if (flight) for (const part of placed[flight] ?? []) firm.add(part);
  return { firm: [...firm], faint: [...all].filter((part) => !firm.has(part)) };
}

// The parts `paths` touch, each once, in the order first met.
const partsOf = (paths: string[], placed: Placement): string[] => [...new Set(paths.flatMap((path) => placed[path] ?? []))];

// The parts a turn changed, Workers' files included; none while its files are not diffed.
const turnParts = (turn: Pick<Turn, "files">, placed: Placement): string[] => partsOf((turn.files?.files ?? []).map((file) => file.path), placed);

// Whether a session is marked, wants Daniel's attention on the map: Running or Needs you, or Your turn or Idle while unseen. Never an
// Ended session; `inProject`, asked of its project folder, keeps another project's out. (A Helper is an agent of a session,
// never a session.)
export function marked(session: Session, inProject: (project: string) => boolean): boolean {
  if (!inProject(session.project)) return false;
  if (session.state === "running" || session.state === "needs_you") return true;
  return (session.state === "your_turn" || session.state === "idle") && session.unseen === true;
}

// What decides the spotlit session: the hovered session (a session list or History row; `null` once its row left the page), the session
// open in the left panel, whether a PR brief plays or a past commit shows, and the ids of the sessions the map shows (the shown project's).
export type Spotlight = { hovered: string | null; open: string | null; brief: boolean; past: boolean; shown: string[] };

// The spotlit session: the hovered one, else the open one, each only while the map shows it; none while a brief plays or a past commit shows.
export function spotlit(given: Spotlight): string | null {
  if (given.brief || given.past) return null;
  return [given.hovered, given.open].find((id) => id !== null && given.shown.includes(id)) ?? null;
}

export const NO_FOOTPRINT = "Touched no part in the last 7 days";

// A hovered row's added hover text when its session touched no part within the cut; null when it did, or while `map_place` has not yet
// answered for one of its paths, so a pending answer never reads as an empty footprint.
export function footprintNote(session: Session, placed: Placement, now: number): string | null {
  const paths = Object.keys(placeGroups([session], now));
  if (paths.some((path) => !(path in placed))) return null;
  const { firm, faint } = footprint(session, placed, now);
  return firm.length || faint.length ? null : NO_FOOTPRINT;
}

// "This session here" on a part's sheet (#561): the open session's turns within the cut that changed `part`, newest first, each with its
// index in `session.turns` and its number (the index from 1); `older` says whether the session has turns older than the cut, and `pending`
// whether `map_place` has yet to answer for a file of one of those turns, so a pending answer never reads as "no turn changed this part".
export type HereRow = { turn: Turn; index: number; number: number };
export function sessionHere(session: Pick<Session, "turns">, part: string, placed: Placement, now: number): { rows: HereRow[]; older: boolean; pending: boolean } {
  const recent = recentTurns(session, now);
  const rows = recent
    .filter(({ turn }) => turnParts(turn, placed).includes(part))
    .map(({ turn, index }) => ({ turn, index, number: index + 1 }))
    .reverse();
  const pending = recent.some(({ turn }) => (turn.files?.files ?? []).some((file) => !(file.path in placed)));
  return { rows, older: session.turns.some((turn) => !inCut(turn, now)), pending };
}

// Turn lighting (ticket #560): a story's turn, hovered or focused, lights the parts it changed; unfolding it or "Show on map" reveals them.

// The parts a turn lights and reveals: the parts it changed (its Workers' files included) while it is within the cut; none for an older
// turn, a turn with no files, or while a PR brief plays, which keeps the map.
export function turnLight(turn: Pick<Turn, "files" | "started_at" | "ended_at">, placed: Placement, now: number, brief: boolean): string[] {
  return brief || !inCut(turn, now) ? [] : turnParts(turn, placed);
}

export const OLD_TURN = "Files older than 7 days aren't shown on the map";

// Whether a turn says `OLD_TURN`: it is past the cut, and its agent records turn files (an agent that never does blames no rule).
export function oldTurn(turn: Pick<Turn, "started_at" | "ended_at">, trees: boolean, now: number): boolean {
  return trees && !inCut(turn, now);
}

// Where the agents stand (spec #1556, ticket #1562): who is on the map, on which part, with which look and which changed files.

// How an agent looks where it stands: it has changed nothing this turn, it has, it needs the user, or it is done and nobody has looked.
export type Look = "reading" | "editing" | "needs-you" | "finished";
// An agent on the map: a session's own (`subagent` null) or a running subagent, its `agentKey`, the part it stands on and the files its
// current work changed that a part holds, each with that part.
export type Standing = { key: string; session: Session; subagent: Subagent | null; part: string; look: Look; files: { path: string; part: string }[] };

// A running subagent with no event for this long stops counting toward now, Idle's threshold, so a missed stop never lights the map for days.
const QUIET_MS = 2 * 60 * 60 * 1000;

// The subagents of a session that count now: running, and heard from (their last event, else their start) within `QUIET_MS`.
const runningAgents = (session: Session, now: number) =>
  session.agents.filter((agent) => agent.status === "running" && now - (agent.last_event_at ?? agent.started_at) < QUIET_MS);
const agentFile = (agent: Pick<Subagent, "id" | "name">, file: TurnFile) => file.agent === agent.id || file.agent === agent.name;

// Whether a file is the session's own: credited to none of its subagents (the server credits an own file to the agent's name, or to no call).
const ownFile = (session: Session, file: TurnFile) => !session.agents.some((agent) => agentFile(agent, file));

// The indexes of the turns within the cut that running subagents were spawned in, none for an Ended session: a subagent with an unknown
// spawning turn, or one spawned before the cut, spawns none.
function spawningTurns(session: Session, now: number): Set<number> {
  if (session.state === "ended") return new Set();
  const recent = new Set(recentTurns(session, now).map(({ index }) => index));
  return new Set(runningAgents(session, now).flatMap((agent) => (agent.turn !== null && recent.has(agent.turn) ? [agent.turn] : [])));
}

// A session's now (spec #999): its latest turn, and each turn whose spawned subagents still run, all within the cut.
const nowIndexes = (session: Session, now: number): Set<number> => {
  const nowTurns = spawningTurns(session, now);
  const latest = session.turns.length - 1;
  const last = session.turns.at(-1);
  if (last && inCut(last, now)) nowTurns.add(latest);
  return nowTurns;
};

// The files of the now turns that count: all of a turn that spawned a running subagent, a finished sibling's included; of the latest turn
// otherwise, its own files and its running subagents' (a finished subagent's no longer count, though the footprint keeps them).
function nowFiles(session: Session, now: number): TurnFile[] {
  const spawning = spawningTurns(session, now);
  const agents = runningAgents(session, now);
  return [...nowIndexes(session, now)].sort((a, b) => a - b).flatMap((index) => {
    const files = session.turns[index]?.files?.files ?? [];
    return spawning.has(index) ? files : files.filter((file) => ownFile(session, file) || agents.some((agent) => agentFile(agent, file)));
  });
}

// The parts a session's now touches: the parts of its counted files, and its in-flight edit's while Running.
export function nowParts(session: Session, placed: Placement, now: number): string[] {
  const flight = inFlight(session);
  return partsOf([...nowFiles(session, now).map((file) => file.path), ...(flight ? [flight] : [])], placed);
}

// The first path of the part that holds most of `paths`, each once; a tie goes to the map's `order`. Null when no part holds any.
function mostOf(paths: string[], partOf: (path: string) => string | undefined, order: string[]): string | null {
  const held = new Map<string, string[]>();
  for (const path of new Set(paths)) {
    const part = partOf(path);
    if (part !== undefined) held.set(part, [...(held.get(part) ?? []), path]);
  }
  const [most] = [...held].sort(([a, x], [b, y]) => y.length - x.length || order.indexOf(a) - order.indexOf(b));
  return most?.[1][0] ?? null;
}

/**
 * The agents of `sessions` (in the session list's order) on the map whose parts are `order`, those that need the user first; the paths that
 * placed them, to pass in next time; and the sessions that need the user while their mark is on no part (`unplaced`).
 *
 * On the map: a session's own agent while the session is `marked`, and its running subagents until it ends, also when it is done and
 * seen. An agent stands on the part of its last touch; while no part owns that file, or `placed` does not say yet, where it stood; else,
 * as on a fresh page or in a state saved before the core kept the last touch, on the part with most of the files it changed in its latest
 * turn that changed any. The mark of a session that needs the user is on the subagent that asks, else on the session's own agent. One whose
 * files `placed` does not all have yet is not `unplaced`, unless they are `failed`: asked about, with no answer to come.
 */
export function standing(sessions: Session[], placed: Placement, kept: Kept, now: number, order: string[], inProject: (project: string) => boolean, failed: ReadonlySet<string> = new Set()): { agents: Standing[]; kept: Kept; unplaced: Session[] } {
  const partOf = (path: string) => (Object.hasOwn(placed, path) ? placed[path]?.find((part) => order.includes(part)) : undefined);
  const waiting = (session: Session) => Object.keys(placeGroups([session], now)).some((path) => !Object.hasOwn(placed, path) && !failed.has(path));
  const next: Record<string, string> = { ...kept };
  const agents: Standing[] = [];
  const unplaced: Session[] = [];
  for (const session of sessions.filter((one) => inProject(one.project))) {
    // `turns` are the paths the agent changed, a list a turn, the latest first.
    const stand = (subagent: Subagent | null, turns: string[][]): Standing | null => {
      const key = agentKey(session, subagent);
      const touch = (subagent ?? session).last_touch ?? null;
      const touched = touchedPath(subagent ?? session, session);
      const before = kept[key] ?? null;
      const most = () => turns.map((paths) => mostOf(paths, partOf, order)).find((path) => path !== null) ?? null;
      const waits = touched !== null && !Object.hasOwn(placed, touched);
      const [path] = (waits ? [before] : touch ? [touched, before, most()] : [most(), before]).filter((one) => one !== null && partOf(one) !== undefined);
      const part = path ? partOf(path) : undefined;
      if (!path || part === undefined) return null;
      next[key] = path;
      // Its current work: a subagent's whole run, a session's latest turn.
      const work = subagent ? turns.flat() : (turns[0] ?? []);
      const changed = touch ? touch.changed : work.length > 0;
      const files = [...new Set(changed ? [...work, ...(touched === null ? [] : [touched])] : [])].flatMap((file) => {
        const on = partOf(file);
        return on === undefined ? [] : [{ path: file, part: on }];
      });
      const look: Look = subagent || session.state === "running" || session.state === "needs_you" ? (changed ? "editing" : "reading") : "finished";
      return { key, session, subagent, part, look, files };
    };
    const latest = recentTurns(session, now).reverse();
    const changedBy = (counts: (file: TurnFile) => boolean) => latest.map(({ turn }) => (turn.files?.files ?? []).filter(counts).map((file) => file.path));
    // Off the map too, so a session that left comes back where it stood.
    const own = stand(null, changedBy((file) => ownFile(session, file)));
    const subagents = session.state === "ended" ? [] : runningAgents(session, now).flatMap((agent) => stand(agent, changedBy((file) => agentFile(agent, file))) ?? []);
    const here = [...(own && marked(session, inProject) ? [own] : []), ...subagents];
    if (session.state === "needs_you") {
      const asker = session.asker?.agent ?? null;
      const carries = subagents.find(({ subagent }) => asker !== null && (subagent?.id === asker || subagent?.name === asker)) ?? own;
      if (carries) carries.look = "needs-you";
      // One whose files `placed` does not all have yet may still get a part.
      else if (!waiting(session)) unplaced.push(session);
    }
    agents.push(...here);
  }
  return { agents: [...agents.filter((one) => one.look === "needs-you"), ...agents.filter((one) => one.look !== "needs-you")], kept: next, unplaced };
}

// An agent on a plate: who it is, its look, and the files its current work changed there.
export type AgentHere = Pick<Standing, "key" | "session" | "subagent" | "look"> & { files: string[] };
// The agents of `agents` on `parts`, in their order: a part's, or all of a closed zone's, which stand on its plate.
export const agentsOn = (agents: Standing[], parts: string[]): AgentHere[] =>
  agents.flatMap(({ key, session, subagent, look, part, files }) =>
    parts.includes(part) ? [{ key, session, subagent, look, files: files.filter((file) => parts.includes(file.part)).map((file) => file.path) }] : []);

// Who sits where on a plate: the agents' keys from its right corner leftwards, and those who wait in the count, the first to come first.
export type Seats = { seats: string[]; waiting: string[] };

/**
 * The seats of a plate with `room` of them, now that `here` stands on it (spec #1556, "Several agents on one part"). A seat is kept until its
 * agent leaves; it is then the longest waiting one's, and only when nobody waits do the others close up. One that needs the user waits
 * only while every seat is another such one's: it takes a free seat before the rest, else the one nearest the count of an agent that does
 * not ask, which then waits first. So an arrival moves nobody but the one whose seat it takes.
 */
export function seated(before: Seats | undefined, here: Pick<AgentHere, "key" | "look">[], room: number): Seats {
  const on = new Set(here.map((one) => one.key));
  const asks = new Set(here.flatMap((one) => (one.look === "needs-you" ? [one.key] : [])));
  const kept = (before?.seats ?? []).map((key) => (on.has(key) ? key : null));
  const known = new Set([...(before?.seats ?? []), ...(before?.waiting ?? [])]);
  const seats = Array.from({ length: room }, (_, i) => kept[i] ?? null);
  const waiting = [...kept.slice(room).filter((key) => key !== null), ...(before?.waiting ?? []).filter((key) => on.has(key)), ...[...on].filter((key) => !known.has(key))];
  const sit = (key: string, seat: number) => {
    const from = seats[seat] ?? null;
    seats[seat] = key;
    waiting.splice(waiting.indexOf(key), 1);
    if (from !== null) waiting.unshift(from);
  };
  for (const key of waiting.filter((one) => asks.has(one))) {
    const free = seats.indexOf(null);
    const seat = free >= 0 ? free : seats.reduce((last, one, i) => (one !== null && !asks.has(one) ? i : last), -1);
    if (seat >= 0) sit(key, seat);
  }
  for (let seat = seats.indexOf(null); seat >= 0 && waiting[0] !== undefined; seat = seats.indexOf(null)) sit(waiting[0], seat);
  return { seats: seats.filter((key) => key !== null), waiting };
}

// The most avatars on one part, how far apart they stand, the room the count takes beside them, and how far the row may pass the plate's
// edges, the two together: pixels on screen.
const MOST_SEATS = 3;
/** The room between two avatars, and between the last and the count, in pixels on screen. */
export const SEAT_GAP = 3;
const COUNT_ROOM = 30;
const PAST_EDGES = 10;
/** The seats a plate `width` wide has room for beside a count, for avatars of `size`, both on screen: three at most, never none. Whether a count stands there makes no difference, so an arrival takes no seat away. */
export function seatRoom(width: number, size: number): number {
  for (let seats = MOST_SEATS; seats > 1; seats--) {
    if (seats * (size + SEAT_GAP) - SEAT_GAP + COUNT_ROOM <= width + PAST_EDGES) return seats;
  }
  return 1;
}

// The agent that changed each file last, by the file's path: its `agentKey`, and when, 0 while that is not known.
export type Changers = ReadonlyMap<string, { key: string; at: number }>;
/**
 * Who changed each file of the current work of `agents` last: the one whose last touch it is, the latest of them. Once that one has gone on to
 * another file the change stays its own, as `before` has it, until another agent changes the file later or it no longer has the file; where
 * neither says, the first listed.
 */
export function lastChangers(agents: Standing[], before: Changers = new Map()): Changers {
  const has = new Map(agents.map((agent) => [agent.key, new Set(agent.files.map((file) => file.path))]));
  const by = new Map([...before].filter(([path, { key }]) => has.get(key)?.has(path)));
  for (const agent of agents) {
    const { last_touch: touch } = agent.subagent ?? agent.session;
    const touched = touchedPath(agent.subagent ?? agent.session, agent.session);
    for (const { path } of agent.files) {
      const at = touch && touched === path ? touch.at : 0;
      const known = by.get(path);
      if (!known || at > known.at) by.set(path, { key: agent.key, at });
    }
  }
  return by;
}

// A file pixel: a file changed on a plate's parts, the agent whose colour it has, and whether that agent is done.
export type Pixel = { path: string; agent: Standing; done: boolean };
/**
 * The file pixels of `parts`: one a file the agents changed there in their current work, wherever each stands now, its agent the one that
 * changed it last (`changers`). The files of `before` keep their order and new ones follow, so a pixel never moves past another.
 */
export function pixelsOn(agents: Standing[], parts: string[], before: string[], changers: Changers): Pixel[] {
  const here = new Set(agents.flatMap(({ files }) => files.flatMap(({ path, part }) => (parts.includes(part) ? [path] : []))));
  const byKey = new Map(agents.map((agent) => [agent.key, agent]));
  return [...new Set([...before.filter((path) => here.has(path)), ...here])].flatMap((path) => {
    const agent = byKey.get(changers.get(path)?.key ?? "");
    return agent ? [{ path, agent, done: agent.look === "finished" }] : [];
  });
}

/** The last change of a file by an agent, null while it has made none this turn: its path, and an `id` no other change of its has. */
export function lastChange({ session, subagent }: Pick<Standing, "session" | "subagent">): { path: string; id: string } | null {
  const touch = (subagent ?? session).last_touch;
  const path = touchedPath(subagent ?? session, session);
  return touch?.changed && path !== null ? { path, id: `${touch.at} ${path}` } : null;
}

// The sessions among those no part holds that need Daniel: the only ones the map says anything about (#694), since the session list already
// shows the rest.
const askingOf = <T extends Pick<Session, "state">>(notPlaced: T[]): T[] => notPlaced.filter((session) => session.state === "needs_you");

// The one line over the map for the unplaced sessions that need Daniel (#694), "2 need you · not on the map"; null when none does.
export function notPlacedLine(notPlaced: Pick<Session, "state">[]): string | null {
  const asking = askingOf(notPlaced).length;
  return asking ? `${asking} ${asking === 1 ? "needs" : "need"} you \u00B7 not on the map` : null;
}

// The session the line's press opens: the next unplaced one that needs Daniel after the session open in the left panel, in the list's order,
// wrapping; the first with none open (or an open one the line does not count). Null with none.
export const notPlacedTarget = (notPlaced: Pick<Session, "id" | "state">[], open: string | null): string | null => nextNeedsYou(askingOf(notPlaced), open);
