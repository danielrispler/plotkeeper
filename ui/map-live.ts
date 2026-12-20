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

// The paths `map_place` is asked about for `sessions` (the shown project's): every file of every turn within the cut, Workers' included,
// and each Running session's in-flight edit; one group per distinct path, keyed by the path.
export function placeGroups(sessions: Session[], now: number): Record<string, string[]> {
  const paths = new Set<string>();
  for (const session of sessions) {
    for (const { turn } of recentTurns(session, now)) for (const file of turn.files?.files ?? []) paths.add(file.path);
    const flight = inFlight(session);
    if (flight) paths.add(flight);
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

// Session badges (ticket #562, spec #999): one count badge per part that sessions' now touches.

// A badge's session: the session, and its running subagents (Workers or Helpers) whose counted files are on the part.
export type BadgeRow = { session: Session; subagents: Subagent[] };
// A part's badge: its sessions, Needs you first, then in the order given; `accent` when any of them needs you.
export type Badge = { rows: BadgeRow[]; accent: boolean };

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

// The badges of the parts, from the sessions in the session list's order: each session in the shown project that is not Ended and is marked
// (`marked`) or has a running subagent spawned within the cut, counted once on every part of its now, with the running subagents whose counted
// files are there; the marked sessions whose now touches no part are `notPlaced` (the map says only which of them need you, `notPlacedLine`).
export function sessionBadges(sessions: Session[], placed: Placement, now: number, inProject: (project: string) => boolean): { byPart: Record<string, Badge>; notPlaced: Session[] } {
  // No prototype, so a part id such as `constructor` is never found through `Object.prototype` by a reader's `[]`.
  const byPart: Record<string, Badge> = Object.create(null);
  const notPlaced: Session[] = [];
  const first = [...sessions.filter((one) => one.state === "needs_you"), ...sessions.filter((one) => one.state !== "needs_you")];
  for (const session of first.filter((one) => inProject(one.project) && one.state !== "ended")) {
    const isMarked = marked(session, inProject);
    if (!isMarked && !spawningTurns(session, now).size) continue;
    const parts = nowParts(session, placed, now);
    if (!parts.length && isMarked) notPlaced.push(session);
    const files = nowFiles(session, now);
    const agents = runningAgents(session, now);
    for (const part of parts) {
      const badge = byPart[part] ?? { rows: [], accent: false };
      byPart[part] = badge;
      const on = (agent: Subagent) => files.some((file) => agentFile(agent, file) && (placed[file.path] ?? []).includes(part));
      badge.rows.push({ session, subagents: agents.filter(on) });
      badge.accent ||= session.state === "needs_you";
    }
  }
  return { byPart, notPlaced };
}

// A closed zone's badge (spec #834): the sessions of its parts' badges, each once (its subagents on any of the parts), in a part's badge's
// order, Needs you first, then the session list's; accented when any part's badge is. None when no part has a badge.
export function rollBadge(badges: (Badge | undefined)[]): Badge | undefined {
  // Each part's rows keep that one order, so the next session is a first row that no part's rows hold later; it leads every list it is in.
  const lists = badges.map((badge) => [...(badge?.rows ?? [])]);
  const later = (id: string) => lists.some((list) => list.slice(1).some((row) => row.session.id === id));
  const rows: BadgeRow[] = [];
  for (;;) {
    const heads = lists.flatMap((list) => list.slice(0, 1));
    const next = heads.find((head) => !later(head.session.id)) ?? heads[0];
    if (!next) break;
    const same = lists.flatMap((list) => (list[0]?.session.id === next.session.id ? [list.shift() as BadgeRow] : []));
    const subagents = same.flatMap((row) => row.subagents).filter((agent, i, all) => all.findIndex((each) => each.id === agent.id) === i);
    rows.push({ session: next.session, subagents });
  }
  return rows.length ? { rows, accent: badges.some((badge) => badge?.accent) } : undefined;
}

// The home part of a session, where its line sits while it is spotlit: while Running, the part that owns the in-flight edit's file; else the
// part holding most of its now turns' counted paths, each once (`nowFiles`, so always one of the chips' parts); a tie goes to the map's reading
// `order`. Null with no part.
export function homePart(session: Session, placed: Placement, now: number, order: string[]): string | null {
  const flight = inFlight(session);
  const owner = flight ? placed[flight]?.[0] : undefined;
  if (owner !== undefined) return owner;
  const count = new Map<string, number>();
  for (const path of new Set(nowFiles(session, now).map((file) => file.path))) for (const part of placed[path] ?? []) count.set(part, (count.get(part) ?? 0) + 1);
  const rank = (part: string) => (order.includes(part) ? order.indexOf(part) : order.length);
  return [...count].sort(([a, x], [b, y]) => y - x || rank(a) - rank(b))[0]?.[0] ?? null;
}

// The spotlight's view while a session is spotlit: its chip on the parts of its now (`chips`, replacing their badges), its line on `home`, and
// the other badges `dimmed`, but a badge with the Needs-you accent.
export type SpotlightView = { chips: string[]; home: string | null; dimmed: string[] };
export function spotlightView(byPart: Record<string, Badge>, spot: Session | null, placed: Placement, now: number, order: string[]): SpotlightView {
  if (!spot) return { chips: [], home: null, dimmed: [] };
  const chips = nowParts(spot, placed, now);
  const dimmed = Object.entries(byPart).flatMap(([part, badge]) => (chips.includes(part) || badge.accent ? [] : [part]));
  return { chips, home: chips.length ? homePart(spot, placed, now, order) : null, dimmed };
}

// The sessions among those no part holds that need Daniel: the only ones the map says anything about (#694), since the session list already
// shows the rest.
export const askingOf = <T extends Pick<Session, "state">>(notPlaced: T[]): T[] => notPlaced.filter((session) => session.state === "needs_you");

// The one line over the map for the unplaced sessions that need Daniel (#694), "2 need you · not on the map"; null when none does.
export function notPlacedLine(notPlaced: Pick<Session, "state">[]): string | null {
  const asking = askingOf(notPlaced).length;
  return asking ? `${asking} ${asking === 1 ? "needs" : "need"} you \u00B7 not on the map` : null;
}

// The session the line's press opens: the next unplaced one that needs Daniel after the session open in the left panel, in the list's order,
// wrapping; the first with none open (or an open one the line does not count). Null with none.
export const notPlacedTarget = (notPlaced: Pick<Session, "id" | "state">[], open: string | null): string | null => nextNeedsYou(askingOf(notPlaced), open);
