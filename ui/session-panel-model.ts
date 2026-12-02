// The session panel's rules (spec #1019, ticket #1021): pure functions over a session's turns, with no DOM. The page's placement is
// passed in as `lit`, so the module touches nothing of the map's drawing.

import type { Anchor, PartLine, ReplyPrompt, Subagent, SummaryLine, Turn, TurnFile, TurnSummary } from "./types.js";
import { plural, withoutAgentSays } from "./words.js";

export type Lit = Pick<Turn, "files" | "started_at" | "ended_at">;
// The parts a turn lights by the map's placement, cut at 7 days (`turnLit`).
export type PartsOf = (turn: Lit) => string[];
export type Group = { lead: number; wakes: number[] };
export type Snapshot = { shown: number[]; earlier: number[]; recent: boolean };
// `from` and `to`: the first and the last turn that changed the part, by index.
type PartRow = { part: string; mark: "◆" | "●"; recent: boolean; files: string[]; line: string; made: boolean; stale: boolean; from: number; to: number };
export type PartRows = { rows: PartRow[]; more: number };
export type PartAnchor = Extract<Anchor, { kind: "part" }>;

const BACKGROUND = "a background command";
const RECENT = 5;
const MAX_PARTS = 3;

// Markdown and path noise out of a line: links keep their text, code marks and emphasis go.
const plain = (words: string) =>
  withoutAgentSays(words).replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/[`*_]+/g, "").replace(/^#+\s*/, "").replace(/\s+/g, " ").trim();

// A group: a turn of Daniel's and the wake-up turns after it, which fold under it. The first of `indexes` leads even as a wake-up.
export function groupsOf(turns: Pick<Turn, "wake_up">[], indexes: number[]): Group[] {
  const out: Group[] = [];
  for (const i of [...indexes].sort((a, b) => a - b)) {
    const last = out.at(-1);
    if (turns[i]?.wake_up && last) last.wakes.push(i);
    else out.push({ lead: i, wakes: [] });
  }
  return out;
}

// A wake-up's senders: "worker <name> returned", or "workers A, B and C returned" (core's wording). Each is its subagent's own name
// (often several words, "and" among them, matched whole), else a background command: no agent, or one named by its id's first 5
// characters.
export function wakeNames(agents: Pick<Subagent, "id" | "name">[], turn: Pick<Turn, "prompt">): string[] {
  const [, many, list] = /^worker(s?) (.+) returned$/.exec(turn.prompt) ?? [];
  if (!list) return [BACKGROUND];
  const named = agents.filter((agent) => agent.name !== agent.id.slice(0, 5)).sort((a, b) => b.name.length - a.name.length);
  if (!many) return [named.some((agent) => agent.name === list) ? list : BACKGROUND];
  const out: string[] = [];
  let rest = list;
  while (rest) {
    // The longest subagent name that ends at a separator, else the words up to the next separator.
    const name = named.find((agent) => rest === agent.name || rest.startsWith(`${agent.name}, `) || rest.startsWith(`${agent.name} and `))?.name;
    const end = name?.length ?? [", ", " and "].map((sep) => rest.indexOf(sep)).filter((at) => at >= 0).reduce((a, b) => Math.min(a, b), rest.length);
    out.push(name ?? BACKGROUND);
    rest = rest.slice(end).replace(/^(, | and )/, "");
  }
  return out;
}

// What came back, once each: named subagents (×N when one came back more than once), then the background commands counted.
export function cameBack(agents: Pick<Subagent, "id" | "name">[], turns: Pick<Turn, "prompt">[]): string[] {
  const named = new Map<string, number>();
  let commands = 0;
  for (const turn of turns)
    for (const name of wakeNames(agents, turn)) {
      if (name === BACKGROUND) commands++;
      else named.set(name, (named.get(name) ?? 0) + 1);
    }
  return [...[...named].map(([n, k]) => (k > 1 ? `${n} ×${k}` : n)), ...(commands ? [plural(commands, "background command")] : [])];
}

// The snapshot of `count` turns from `seenAtSelection`: the turns since it, and the earlier ones. At 0 (never opened) the last 5 are
// "Recent", with no read point.
export function snapshotOf(count: number, seenAtSelection: number): Snapshot {
  const recent = seenAtSelection <= 0;
  const from = recent ? Math.max(0, count - RECENT) : Math.min(seenAtSelection, count);
  const range = (a: number, b: number) => Array.from({ length: b - a }, (_, i) => a + i);
  return { shown: range(from, count), earlier: range(0, from), recent };
}

// The parts the whole session changed, from the map's placement file by file: those changed since the read point first, then the most
// recent change. ◆ is a part new since the read point (never without one), else ●. Each has its files and its line: its behaviour line
// (`lines`, written at a Your turn), stale when a later turn than the one it covers changed the part, else "N files changed: a, b, …",
// `made`. At most 3 rows, with the count of the rest.
export function partRows(turns: Turn[], base: number, lit: PartsOf, lines: Pick<PartLine, "part" | "line" | "turn">[]): PartRows {
  const byPart = new Map<string, { index: number; path: string }[]>();
  turns.forEach((turn, index) => {
    for (const file of turn.files?.files ?? [])
      for (const part of lit(litOf([turn], (path) => path === file.path)))
        byPart.set(part, [...(byPart.get(part) ?? []), { index, path: file.path }]);
  });
  const hasBase = base > 0;
  const changedSince = (part: string) => hasBase && (byPart.get(part) ?? []).some((f) => f.index >= base);
  const before = (part: string) => (byPart.get(part) ?? []).some((f) => f.index < base);
  const last = (part: string) => Math.max(...(byPart.get(part) ?? []).map((f) => f.index));
  const order = [...byPart.keys()].sort((a, b) => Number(changedSince(b)) - Number(changedSince(a)) || last(b) - last(a));
  const rows = order.map((part): PartRow => {
    const found = byPart.get(part) ?? [];
    const files = [...new Set(found.map((f) => f.path))];
    const written = lines.find((one) => one.part === part);
    const said = written ? plain(written.line) : "";
    const names = files.slice(0, 2).map((p) => p.split("/").at(-1) ?? p);
    const recent = changedSince(part);
    return {
      part,
      mark: recent && !before(part) ? "◆" : "●",
      recent,
      files,
      line: said || `${plural(files.length, "file")} changed: ${names.join(", ")}${files.length > 2 ? ", …" : ""}`,
      made: !said,
      stale: Boolean(said) && last(part) > (written?.turn ?? 0),
      from: Math.min(...found.map((f) => f.index)),
      to: last(part),
    };
  });
  return { rows: rows.slice(0, MAX_PARTS), more: Math.max(0, rows.length - MAX_PARTS) };
}

// A part row's `[why?]` anchor (#1025): its changed files over the turns from the first to the last that changed it. A later change gives
// a new `to`, so a new key in Ask's page memory, and a fresh answer.
export const partAnchor = (row: Pick<PartRow, "part" | "from" | "to">): PartAnchor => ({ kind: "part", part: row.part, from: row.from, to: row.to });

// A group's row line, by precedence: the writer's headline; a wake-up group's "<what came back> came back" (with the parts it changed);
// "Changed <parts> · N files"; else what Daniel asked. `made` is true for all but the writer's.
export function rowLine(given: { headline: string | null; prompt: string; wake: boolean; back: string[]; parts: string[]; files: number }): { words: string; made: boolean } {
  const { headline, prompt, wake, back, parts, files } = given;
  if (headline && plain(headline)) return { words: plain(headline), made: false };
  if (wake) return { words: `${back.join(", ")} came back${parts.length ? ` · changed ${parts.join(", ")}` : ""}`, made: true };
  if (parts.length) return { words: `Changed ${parts.join(", ")} · ${plural(files, "file")}`, made: true };
  const asked = plain(prompt.split("\n")[0] ?? "");
  return { words: asked ? `You: “${asked}”` : "No changes", made: true };
}

// A replay step (#1026): a group's lead and its whole set of files, as one lit turn.
export type ReplayStep = { lead: number; lit: Lit };

// `turns`' changed files as one lit turn, each path once (its latest), those `keep` keeps, dated by the last turn, its start and its end,
// so the 7-day cut reads the last: a running last turn lights them however long ago the first started. What a group, a part row or Show on
// map lights.
export function litOf(turns: Lit[], keep: (path: string) => boolean = () => true): Lit {
  const files = new Map<string, TurnFile>();
  for (const turn of turns) for (const file of turn.files?.files ?? []) if (keep(file.path)) files.set(file.path, file);
  const last = turns.at(-1);
  return { files: { files: [...files.values()], merged: 0 }, started_at: last?.started_at ?? 0, ended_at: last?.ended_at ?? null };
}

// The union of a group's changed files, as one lit turn.
export const groupLit = (turns: Lit[], group: Group): Lit => litOf([group.lead, ...group.wakes].map((i) => turns[i]).filter((turn): turn is Lit => turn !== undefined));

// ▶ replay's steps (#1019, "▶ replay"): the groups the snapshot shows whose last turn has ended and that changed parts, oldest first, each
// lighting its whole group. None under 2: one step is Show on map. None on a first open ("Recent"): nothing there is unseen.
export function replaySteps(turns: (Lit & Pick<Turn, "wake_up">)[], snapshot: Pick<Snapshot, "shown" | "recent">, lit: PartsOf): ReplayStep[] {
  if (snapshot.recent) return [];
  const steps = groupsOf(turns, snapshot.shown)
    .map((group) => ({ lead: group.lead, lit: groupLit(turns, group) }))
    .filter((step) => step.lit.ended_at !== null && lit(step.lit).length > 0);
  return steps.length < 2 ? [] : steps;
}

// The turn card's content (spec #1062, ticket #1068), from the newest turn's summary and the Headline and Body lines read from it. `next`
// and `did` are null for a summary stored before them (or none): the card then leaves the label out. An empty `next` is "asks nothing".
// `notDone` is the Body's `open` lines. `prompts` is passed on whole for the reply row (ticket #1069), null when the summary has none.
export type TurnCard = { headline: string | null; next: string[] | null; did: string[] | null; notDone: string[]; prompts: ReplyPrompt[] | null };
// The line keeps the guards' "Agent says:" (outside review of spec #1062), as `did` items do, where the timeline's row drops it.
export function turnCardOf(summary: TurnSummary | null, said: { headline: string | null; body: SummaryLine[] }): TurnCard {
  const stored = summary?.summary;
  const line = said.headline ? plain(said.headline) : "";
  const marked = said.headline !== null && withoutAgentSays(said.headline) !== said.headline;
  return {
    headline: line ? `${marked ? "Agent says: " : ""}${line}` : null,
    next: stored?.next ?? null,
    did: stored?.did ?? null,
    notDone: said.body.filter((line) => line.kind === "open").map((line) => plain(line.text)).filter(Boolean),
    prompts: stored?.prompts ?? null,
  };
}
