// The player's rules as pure functions (spec #1608, "The player" and "The cut"). `build.mjs` cuts and checks a recording with them, and
// `player.mjs` plays by them. A recording's times are epoch milliseconds; a played time counts from 0 at the cut's start.
import { edits } from "./replies.mjs";

// What a question is known by. Whether `map_state` fetches first says nothing of what it answers, and `map_week` and `map_place` repeat the
// whole map.
const unsaid = { map_state: ["fetch"], map_week: ["map"] };
const keyOf = (name, args) => `${name} ${JSON.stringify(Object.entries(args ?? {}).filter(([arg]) => !unsaid[name]?.includes(arg)).sort())}`;

// An answer that the recorded page asked for this long after an event, or sooner, was asked for by it.
const asksWithin = 500;

/**
 * Who answers what in `lines`, a recording's in the order of their time. `answer(name, args, now, told)` gives the newest reply that had
 * arrived by `now`, as `{ ok, body }`. `{ from }` says that it comes only then: there is none yet, or the event told at `told` made the
 * recorded page ask, and its answer was still on its way. Null: none ever comes. `missed` are the paths of a `map_place` that nothing places.
 */
export function answersOf(lines) {
  const kept = new Map();
  const keep = (key, reply) => (kept.get(key) ?? kept.set(key, []).get(key)).push(reply);
  for (const { kind, name, args, asked, at, ok, body, data } of lines) {
    if (kind === "event") keep(keyOf(name, {}), { asked: at, at, ok: true, body: data });
    else if (kind !== "reply") continue;
    // The page asks for groups of its own making, so each path answers for itself.
    else if (name === "map_place" && ok) for (const [path, parts] of Object.entries(body)) keep(`place ${path}`, { asked, at, ok, body: parts });
    else keep(keyOf(name, name === "sessions" || name === "projects" ? {} : args), { asked, at, ok, body });
  }
  const find = (key, now, told) => {
    const all = kept.get(key) ?? [];
    const arrived = all.findLast(({ at }) => at <= now);
    const coming = all.find(({ asked, at }) => at > now && (!arrived || (asked >= told && asked <= now + asksWithin)));
    if (coming && !(arrived && arrived.asked >= told)) return { from: coming.at };
    return arrived ? { ok: arrived.ok, body: arrived.body } : null;
  };
  const answer = (name, args, now, told = Infinity) => {
    if (name !== "map_place") return find(keyOf(name, args), now, told);
    const placed = Object.keys(args.groups).map((path) => [path, find(`place ${path}`, now, told)]);
    const from = Math.max(...placed.map(([, found]) => found?.from ?? 0));
    if (from) return { from };
    const missed = placed.filter(([, found]) => !found).map(([path]) => path);
    return { ok: true, body: Object.fromEntries(placed.map(([path, found]) => [path, found?.body ?? []])), ...(missed.length && { missed }) };
  };
  return { answer };
}

// What the map draws of an agent: where it stands, how it looks and what it changed. The same file read again moves nothing.
const touch = (last) => last && [last.path, last.changed, last.changed && last.at];
const changing = (step) => edits(step) && step.detail;
const lookOf = (session) => JSON.stringify([
  session.id, session.state, session.unseen, session.asker?.agent, touch(session.last_touch), changing(session.last_step),
  session.agents.map((agent) => [agent.id, agent.status, touch(agent.last_touch), changing(agent.last_step)]),
  session.turns.map(({ files }) => files?.files.map(({ path, added, removed, agent }) => [path, added, removed, agent])),
]);

// The longest trip, and the line that fades after it (`TRIP.most` and `LIT.fades`, `ui/map-trips.ts`), take 1.95 s.
const settles = 2000;

// The waits of the cut: where no agent moves, changes its state or changes a file, from `settles` after the last one did.
function waitsIn(lines, { from, to }) {
  const changes = [];
  let was;
  for (const { kind, name, at, data } of lines) {
    if (kind !== "event" || name !== "sessions") continue;
    const looks = data.map(lookOf).sort().join();
    if (looks !== was) changes.push(at);
    was = looks;
  }
  return changes
    .map((at, i) => [Math.max(from, at + settles), Math.min(to, changes[i + 1] ?? Infinity)])
    .filter(([start, end]) => start < end);
}

/** The pairs of a cut whose waits last `longest` milliseconds at most. */
export function pairsFor(lines, { from, to }, longest) {
  const pairs = [[from, 0]];
  const till = (recorded, shortened = 0) => {
    const [last, played] = pairs.at(-1);
    if (recorded > last) pairs.push([recorded, played + recorded - last - shortened]);
  };
  for (const [start, end] of waitsIn(lines, { from, to })) {
    if (end - start <= longest) continue;
    till(start);
    till(end, end - start - longest);
  }
  till(to);
  return pairs;
}

/** What is wrong with a cut's pairs, one line each; none when they keep its rule. */
export function refusedPairs(lines, { from, to, pairs }) {
  if (!(pairs?.length > 1) || !pairs.flat().every(Number.isFinite)) return ["there are no pairs of numbers, [recorded, played]"];
  const wrong = [];
  if (pairs[0][0] !== from || pairs[0][1] !== 0) wrong.push(`the pairs start at ${pairs[0][0]}, played at ${pairs[0][1]}, and not at ${from}, played at 0`);
  if (pairs.at(-1)[0] !== to) wrong.push(`the pairs end at ${pairs.at(-1)[0]} and not at ${to}`);
  const waits = waitsIn(lines, { from: -Infinity, to: Infinity });
  for (const [i, [end, playedEnd]] of pairs.entries()) {
    if (i === 0) continue;
    const [start, playedStart] = pairs[i - 1];
    const [recorded, played] = [end - start, playedEnd - playedStart];
    const where = `from ${start} to ${end} (${new Date(start).toISOString()})`;
    if (recorded <= 0 || played <= 0) wrong.push(`${where} is out of order`);
    else if (played > recorded) wrong.push(`${where} plays slower than it was recorded`);
    else if (played < recorded && !waits.some((wait) => wait[0] <= start && end <= wait[1])) wrong.push(`${where} is shortened, and only a wait may be`);
  }
  return wrong;
}

// Between two pairs the time runs evenly.
function between(pairs, value, a, b) {
  const next = Math.min(Math.max(pairs.findIndex((pair) => pair[a] >= value), 1), pairs.length - 1);
  const [low, high] = value > pairs.at(-1)[a] ? [pairs.at(-1), pairs.at(-1)] : [pairs[next - 1], pairs[next]];
  if (value <= low[a] || low === high) return low[b];
  return low[b] + (value - low[a]) / (high[a] - low[a]) * (high[b] - low[b]);
}
/** The played time of a recorded one, held to the cut. */
export const playedAt = (pairs, recorded) => between(pairs, recorded, 0, 1);
/** The recorded time of a played one, held to the cut. */
export const recordedAt = (pairs, played) => between(pairs, played, 1, 0);

const only = (ids, item) => Object.fromEntries(Object.entries(item ?? {}).filter(([id]) => ids.has(id)));

// A person's own state of the map with `layout`'s arrangement, as dragging its parts would leave it. What the layout doesn't name, the page
// places by itself. One that names nothing of this map was made for another, and the recording's own arrangement stays.
function arranged({ source, user }, layout) {
  const own = { ...user, view: null };
  if (!layout || !source) return own;
  const { parts = [], zones = [], actors = [] } = JSON.parse(source);
  const ids = new Set([...parts, ...zones, ...actors].map(({ id }) => id));
  const positions = only(ids, layout.positions);
  if (!Object.keys(positions).length) return own;
  // It is made to be seen whole. Without a camera, the page's first one keeps a floor under its scale, and a small phone's lacks the last parts.
  return { ...own, view: { scale: 1, x: 0, y: 0, mode: "fitted" }, positions, inside: only(ids, layout.inside), widths: only(ids, layout.widths), heights: only(ids, layout.heights) };
}

/** A reply as the playable gives it to the page. It leaves things out of two of them, and changes no word and no time. */
export function asPlayed(name, body, layout) {
  if (name === "map_week" && body) {
    const plain = (part) => ({ ...part, commits: part.commits.map((commit) => ({ ...commit, url: null, pr: null })) });
    return { ...body, parts: Object.fromEntries(Object.entries(body.parts).map(([id, part]) => [id, plain(part)])) };
  }
  if (name === "map_state" && body?.user) return { ...body, user: arranged(body, layout) };
  return body;
}

/** `value` with every time in it moved by `by`: a number of the size that epoch milliseconds have. */
export function later(value, by) {
  if (typeof value === "number") return value > 1e12 && value < 1e13 ? value + by : value;
  if (Array.isArray(value)) return value.map((item) => later(item, by));
  if (value === null || typeof value !== "object") return value;
  return Object.fromEntries(Object.entries(value).map(([name, item]) => [name, later(item, by)]));
}

// `map_place`'s replies up to `from` as one, then what each later one places anew.
function placesOf(lines, from) {
  const placed = new Map();
  const kept = [];
  for (const { args, body, ...line } of lines) {
    const fresh = Object.entries(body).filter(([path, parts]) => placed.get(path) !== JSON.stringify(parts));
    for (const [path, parts] of fresh) placed.set(path, JSON.stringify(parts));
    const before = line.at <= from ? kept.pop() : undefined;
    if (before || fresh.length) kept.push({ ...line, args: { project: args.project }, body: { ...before?.body, ...Object.fromEntries(fresh) } });
  }
  return kept;
}

/** The lines of a recording that a cut plays, each question's together: what was true at its start, and what came new until its end. */
export function cutLines(lines, { from, to }) {
  const kept = new Map();
  const placing = [];
  for (const line of lines) {
    const { kind, name, at, ok } = line;
    if (at > to || (kind !== "event" && kind !== "reply")) continue;
    if (name === "map_place") {
      if (ok) placing.push(line);
      continue;
    }
    const told = kind === "event";
    // A reply to `sessions` or `projects` says what their events say.
    const key = told || name === "sessions" || name === "projects" ? name : keyOf(name, line.args);
    const all = kept.get(key) ?? kept.set(key, []).get(key);
    const last = all.at(-1);
    const said = (each) => JSON.stringify([each.ok ?? true, each.body ?? each.data]);
    // The page is told by events alone, so one that says what a reply said before it stays.
    if (last && name !== "map-landed" && said(last) === said(line) && !(told && last.kind === "reply")) {
      // Asked for while the first was still on its way, as both of the recorder's tabs do: the one answer is to either.
      if (last.asked && line.asked <= last.at) all[all.length - 1] = { ...last, asked: Math.max(last.asked, line.asked) };
      continue;
    }
    if (at <= from) all.pop();
    if (at > from || name !== "map-landed") all.push(name === "map_week" ? { ...line, args: { project: line.args.project } } : line);
  }
  return [...kept.values(), placesOf(placing, from)].flat();
}

/** The numbers of the changes that a `map_state` reply offers to explain, as it lists them, whether an explanation can be opened yet or not. */
export const offeredIn = (state) =>
  (state.ready ?? []).filter(({ brief }) => brief?.chapters.length && !brief.stale && !brief.writing && !brief.quiet && !brief.failed).map(({ number }) => number);

/**
 * The explanation of `change`, `{ project, number }`, or with `landed` that of a merged one, once everything that opening it asks for has come
 * by `now`; null before. `answer` is `answersOf`'s.
 */
export function explanationAt(answer, change, now) {
  const told = change.landed ? answer("pr_brief_stored", change, now) : answer("pr_brief", { ...change, full: true }, now);
  return told?.ok && told.body?.brief && answer("pr_map_diff", change, now)?.ok ? told.body : null;
}

/**
 * When a change becomes ready for review in `lines`, in the order of their time, and when none is any more: `{ at, number }` each. It is the
 * first that the map offers whose explanation can be opened.
 */
export function changesIn(lines) {
  const { answer } = answersOf(lines);
  const changes = [];
  for (const { kind, name, at, args } of lines) {
    if (kind !== "reply" || !["map_state", "pr_brief", "pr_map_diff"].includes(name)) continue;
    const { project } = args;
    const offered = offeredIn(answer("map_state", { project }, at)?.body ?? {});
    const number = offered.find((each) => explanationAt(answer, { project, number: each }, at)) ?? null;
    if (number !== (changes.at(-1)?.number ?? null)) changes.push({ at, number });
  }
  return changes;
}

/**
 * The parts of `kind`, which the page around a frame points at: "working", with an agent on them; "changed", with a changed file's mark;
 * "risk", which the last "Could break" of `steps` lights itself, without those it is only linked to; "unread", which glow. `parts` are the
 * map's, `agents` who is on it, `{ part, files }`, `placed` the parts of each path, `fog` what glows.
 */
export function partsOf(kind, { parts, agents, placed, fog, steps }) {
  const found = {
    working: () => agents.map(({ part }) => part),
    changed: () => agents.flatMap(({ files }) => files.map((path) => placed[path]?.find((id) => parts.includes(id)))),
    risk: () => steps.findLast(({ k }) => k === "Could break")?.on ?? [],
    unread: () => Object.keys(fog),
  }[kind]();
  return parts.filter((id) => found.includes(id));
}

// What would keep the explanation of `got` from ending on "Could break", on the map of `state` (`ratifyStep`, `ui/ratify.ts`).
function* spoils(got, state) {
  const { pr, guard, map_problems: problems, loosenings, brief: { chapters } } = got.brief;
  if (chapters.length > 1) yield `has ${chapters.length} chapters, and the playable shows one`;
  else if (chapters[0]?.steps.at(-1)?.k !== "Could break") yield `ends on "${chapters[0]?.steps.at(-1)?.k}" and not on "Could break"`;
  const begun = state.law_patches?.some((patch) => patch.guards === pr && patch.text);
  if (guard && (begun || (state.source && JSON.parse(state.source).laws?.length))) yield "offers a law, which adds a step after \"Could break\"";
  if (problems?.length || loosenings?.some(({ owners }) => !owners.length)) yield "comes with a word on the map check, which adds a step after \"Could break\"";
}

/** Why the changes that `lines` offer to explain can't be shown, one line each; none when each explanation ends on "Could break". */
export function refusedExplanations(lines) {
  const replies = lines.filter(({ kind, ok }) => kind === "reply" && ok);
  const states = replies.filter(({ name }) => name === "map_state").map(({ body }) => [offeredIn(body), body]);
  // The refusals too, as the player goes by them.
  const ready = new Set(changesIn(lines.toSorted((a, b) => a.at - b.at)).map(({ number }) => number));
  // The first of each map, and any other that the playable offers in its place.
  const offered = new Map(states.flatMap(([numbers, state]) => numbers.filter((number, i) => i === 0 || ready.has(number)).map((number) => [number, state])));
  if (!offered.size) return ["no change is ready for review with its explanation"];
  return [...offered].flatMap(([number, state]) => {
    const read = replies.filter(({ name, args }) => name === "pr_brief" && args.number === number && !args.landed).map(({ body }) => body);
    if (!ready.has(number)) return [`the explanation of #${number} was never read, or refused when it was read last, so a press on it has no answer`];
    return [...new Set(read.filter((got) => got?.brief).flatMap((got) => [...spoils(got, state)]))].map((why) => `the explanation of #${number} ${why}`);
  });
}

/** What of `pressed`, `{ part, change }`, a visitor has opened once `state` is over; what the page around a frame opens doesn't count. */
export const pressedIn = (pressed, { open, by }) => (open && by === "visitor" ? { ...pressed, [open]: true } : pressed);

const lasts = (length) => (length < 60_000 ? `${Math.round(length / 1000)} s` : `${Math.round(length / 60_000)} min`);

/**
 * What the strip says and has in `state`, and what the ring stands on, "part", "change" or null: it points to what the line asks for. `change`
 * is the one that is ready, `length` the recording's. At the end, Play starts over. `own` is what a page around a frame has itself, and `tray`
 * the row that offers the change. A page that frames it without the strip leads it, and offers the change in its own words. A film
 * points nowhere.
 */
export function stripOf({ state: { open, clock, paused }, change, pressed, embed, strip, film, project, length }) {
  const asks = open ? null : !pressed.part ? "part" : change !== null && !pressed.change ? "change" : null;
  const lines = {
    part: "This map was explained with Claude. Yours starts free, with names from your folders.",
    change: `We made this change for the demo. It is not a bug in ${project.split("/").at(-1)}.`,
  };
  const asked = { part: "Press a part to see who is working there", change: "A change is ready: see what it could break" };
  const offers = strip || !embed;
  return {
    said: `Recorded session · ${lasts(length)}, waits shortened`,
    line: lines[open] ?? asked[asks] ?? "",
    ring: film || clock === "waiting" || (asks === "change" && !offers) ? null : asks,
    button: paused || clock === "ended" ? "Play" : "Pause",
    own: !embed,
    tray: change !== null && offers,
  };
}
