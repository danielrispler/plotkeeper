// PROTOTYPE, throwaway (branch prototype/session-timeline, #990): Timeline mode. Closed by default: the session panel's ▶ timeline enters
// it. While on, a banner over the map says so (Exit, Esc); the left panel becomes the session's turns as a vertical timeline, the current
// turn open with your prompt, the writer's lines and the agent's steps (a failed one with its last output lines, the rest a press away);
// the map shows only this session's moment (✓/✗ on a turn's parts; on a step its part solid, earlier edits dashed, reads faint, a running
// subagent's part dotted with its name); the bottom strip is an overview of the whole session that never zooms.
// ← → walk one sequence: a turn, its steps, the next turn. Entering starts at the first unseen turn, else the latest; only reaching the last
// turn moves the read point (`see_session`).

import { invoke, text } from "./dom.js";
import { protoMarks, protoParts, type ProtoMark } from "./map-agents.js";
import { groupLit, litOf } from "./session-panel-model.js";
import type { PanelInput } from "./session-panel.js";
import type { CheckOutput, ProtoStep, Session } from "./types.js";

type State = { session: string; turn: number; call: number | null; saw: boolean };
let st: State | null = null;
let input: PanelInput | null = null;
const steps = new Map<string, { at: number; turns: number; rows: ProtoStep[] }>();
const outputs = new Map<string, CheckOutput | null>();
const GAP = 5 * 60_000;
const LANES = 5;
const READS = new Set(["Read", "Grep", "Glob", "LS", "NotebookRead"]);

/** Whether Timeline mode is on for `session`. */
export const timelineOn = (session: string) => st?.session === session;

/** Whether the panel's row for these turns is the mode's moment. */
export function stripPicks(session: string, members: number[]): boolean {
  return st !== null && st.session === session && members.includes(st.turn);
}

/** ▶ timeline: the mode opens on `panel.session`, at its first unseen turn, else its latest. */
export function enterTimeline(panel: PanelInput) {
  const s = panel.session;
  if (!s.turns.length) return;
  input = panel;
  const seen = s.seen ?? s.turns.length;
  st = { session: s.id, turn: seen < s.turns.length ? seen : s.turns.length - 1, call: null, saw: false };
  panel.hold(null);
  apply();
}

/** Esc or Now: the mode closes, the map gives back its own marks, the read point stays where reaching the end put it. */
export function leaveTimeline() {
  if (!st) return;
  st = null;
  document.getElementById("proto-strip")?.remove();
  document.getElementById("proto-banner")?.remove();
  protoMarks(null);
  input?.redraw();
  requestAnimationFrame(() => document.querySelector<HTMLElement>("#session-panel .since-replay")?.focus());
}

const hhmm = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
const end = (at: number | null) => at ?? input?.now ?? Date.now();

function rowsOf(session: Session): ProtoStep[] {
  const got = steps.get(session.id);
  const stale = !got || got.turns !== session.turns.length || (session.state === "running" && Date.now() - got.at > 5000);
  if (stale && !(got && Date.now() - got.at < 1500)) {
    steps.set(session.id, { at: Date.now(), turns: session.turns.length, rows: got?.rows ?? [] });
    invoke("proto_steps", { id: session.id })
      .then((rows) => {
        steps.set(session.id, { at: Date.now(), turns: session.turns.length, rows });
        apply(false);
      })
      .catch(() => undefined);
  }
  return got?.rows ?? [];
}

const callsOf = (session: Session, turn: number) => rowsOf(session).filter((r) => r.turn === turn).sort((a, b) => a.at - b.at);

// ---- Variants: how a turn's calls are grouped into steps. Each unit is one step of ← →, folded until pressed.
// A: runs of the same kind of call ("Edited 9 files in reports/"). B: by map part ("Core · read 2, edited 3"). C: phases, Litt's named
// stages (Explored → Changed → Checked ✗ → Changed → Checked ✓). D: only what changed (one step per edited file, a failure on its own,
// the rest folded into one "Looked around").
export type Variant = "A" | "B" | "C" | "D";
export const VARIANTS: Record<Variant, string> = { A: "Runs of the same kind", B: "By map part", C: "Phases", D: "Only what changed" };
export function variant(): Variant {
  const v = new URLSearchParams(location.search).get("variant");
  return v === "B" || v === "C" || v === "D" ? v : "A";
}
function setVariant(v: Variant) {
  const params = new URLSearchParams(location.search);
  params.set("variant", v);
  history.replaceState(null, "", `?${params}`);
  if (st) st.call = null;
  opened.clear();
  apply(false);
}

type Unit = { key: string; title: string; sub: string; calls: ProtoStep[]; failed: boolean; agent: string | null };
const opened = new Set<string>();

const EXPLORE = /^\s*(cd [^;&]+[;&]+\s*)?(sed|cat|grep|rg|ls|find|head|tail|wc|tree|jq|git (log|show|diff|status|blame)|gh \S+ (view|list))\b/;
const CHECK = /\b(test|nextest|check|build|tsc|lint|clippy|snap|vitest|jest|pytest)\b/;
function kindOf(c: ProtoStep): "explore" | "change" | "check" | "run" | "delegate" {
  if (c.tool === "Task" || c.tool === "Agent") return "delegate";
  if (READS.has(c.tool) || c.tool === "WebFetch" || c.tool === "WebSearch") return "explore";
  if (["Edit", "MultiEdit", "Write", "NotebookEdit"].includes(c.tool)) return "change";
  if (c.tool === "Bash") return EXPLORE.test(c.command ?? "") ? "explore" : CHECK.test(c.command ?? "") ? "check" : "run";
  return "run";
}

// "core/lib.rs", "3 files in ui/", "9 files in local-evidence/…/reports/".
function filesLine(paths: string[]): string {
  const uniq = [...new Set(paths)];
  if (!uniq.length) return "";
  if (uniq.length === 1) return short(uniq[0] ?? "");
  const parts = uniq.map((p) => p.split("/").slice(0, -1));
  const common: string[] = [];
  for (let i = 0; parts.every((d) => d[i] !== undefined && d[i] === parts[0]?.[i]); i++) common.push(parts[0]?.[i] ?? "");
  const dirs = [...new Set(parts.map((d) => d[0] ?? "."))];
  return common.length ? `${uniq.length} files in ${short(`${common.join("/")}/`)}` : `${uniq.length} files in ${dirs.slice(0, 3).join("/, ")}/${dirs.length > 3 ? "…" : ""}`;
}
const short = (path: string) => (path.length > 42 ? `${path.split("/")[0]}/…/${path.split("/").slice(-2).join("/")}` : path);
const cmdWord = (c: ProtoStep) => (c.command ?? "").replace(/^\s*(cd [^;&]+[;&]+\s*|[A-Z_]+=\S+\s*;?\s*)*/, "").split(/\s+/)[0] ?? "";
function commandsLine(calls: ProtoStep[]): string {
  if (calls.length === 1 && calls[0]) return cmdLabel(calls[0]);
  return `${calls.length} commands: ${[...new Set(calls.map(cmdWord))].slice(0, 4).join(", ")}`;
}

function describe(s: Session, calls: ProtoStep[]): string {
  const files = calls.map((c) => rel(s, c.file) ?? "").filter(Boolean);
  const cmds = calls.filter((c) => c.command);
  return [filesLine(files), cmds.length ? commandsLine(cmds) : ""].filter(Boolean).join(" · ");
}

const unitCache = new Map<string, Unit[]>();
function unitsOf(s: Session, turn: number): Unit[] {
  const calls = callsOf(s, turn);
  const key = `${s.id} ${turn} ${variant()} ${calls.length}`;
  const got = unitCache.get(key);
  if (got) return got;
  const v = variant();
  const units: Unit[] = [];
  const who = (c: ProtoStep) => c.agent;
  const push = (title: string, list: ProtoStep[], sub = describe(s, list)) =>
    units.push({ key: `${turn}:${units.length}:${title}`, title, sub, calls: list, failed: list.some((c) => c.failed), agent: list[0]?.agent ?? null });
  // Runs: consecutive calls with the same group key (and agent) merge.
  const runs = (group: (c: ProtoStep) => string) => {
    const out: ProtoStep[][] = [];
    for (const c of calls) {
      const last = out.at(-1);
      if (last?.[0] && group(last[0]) === group(c) && who(last[0]) === who(c) && !c.failed && !last.some((x) => x.failed)) last.push(c);
      else out.push([c]);
    }
    return out;
  };
  if (v === "A") {
    for (const run of runs((c) => VERB[c.tool] ?? c.tool)) {
      const first = run[0];
      if (!first) continue;
      const verb = VERB[first.tool] ?? first.tool;
      const n = run.length;
      const title = first.tool === "Bash" ? (n > 1 ? `Ran ${n} commands` : "Ran") : first.file ? `${verb}${n > 1 ? ` ${new Set(run.map((c) => c.file)).size} files` : ""}` : `${verb}${n > 1 ? ` ×${n}` : ""}`;
      push(title, run, first.tool === "Bash" ? (n > 1 ? commandsLine(run) : commandsLine(run)) : describe(s, run));
    }
  } else if (v === "B") {
    const byPart = new Map<string, ProtoStep[]>();
    for (const c of calls) {
      const path = rel(s, c.file);
      const part = path ? protoParts([path])[0] ?? "~outside" : c.failed ? `~fail ${c.call}` : "~commands";
      byPart.set(part, [...(byPart.get(part) ?? []), c]);
    }
    for (const [part, list] of byPart) {
      const reads = list.filter((c) => kindOf(c) === "explore").length;
      const edits = list.filter((c) => kindOf(c) === "change").length;
      const counts = [reads ? `read ${reads}` : "", edits ? `edited ${edits}` : ""].filter(Boolean).join(", ");
      const name = part === "~outside" ? "Files outside the map" : part === "~commands" ? (list.length > 1 ? "Commands" : "Ran") : part.startsWith("~fail") ? "Command" : input?.name(part) ?? part;
      push(name, list, part.startsWith("~") ? describe(s, list) : `${counts}${counts ? " · " : ""}${filesLine(list.map((c) => rel(s, c.file) ?? "").filter(Boolean))}`);
    }
  } else if (v === "C") {
    const NAMES = { explore: "Explored", change: "Changed", check: "Checked", run: "Ran", delegate: "Handed off" };
    for (const run of runs((c) => kindOf(c))) {
      const first = run[0];
      if (!first) continue;
      const kind = kindOf(first);
      const agentName = first.agent ? s.agents.find((a) => a.id === first.agent)?.name : null;
      const title = `${NAMES[kind]}${agentName ? ` · ${agentName}` : ""}`;
      const sub = kind === "check" ? commandsLine(run) : kind === "explore" ? [filesLine(run.map((c) => rel(s, c.file) ?? "").filter(Boolean)) && `read ${filesLine(run.map((c) => rel(s, c.file) ?? "").filter(Boolean))}`, run.some((c) => c.command) ? commandsLine(run.filter((c) => c.command)) : ""].filter(Boolean).join(" · ") : describe(s, run);
      push(title, run, sub);
    }
  } else {
    const rest: ProtoStep[] = [];
    const byFile = new Map<string, ProtoStep[]>();
    for (const c of calls) {
      const path = rel(s, c.file) ?? c.file;
      if (kindOf(c) === "change" && path) byFile.set(path, [...(byFile.get(path) ?? []), c]);
      else if (c.failed) {
        if (rest.length) push(`Looked around`, rest.splice(0));
        push(c.command ? "Ran" : VERB[c.tool] ?? c.tool, [c], commandsLine([c]) || describe(s, [c]));
      } else rest.push(c);
    }
    for (const [path, list] of byFile) push(`Edited ${short(path)}`, list, list.length > 1 ? `${list.length} edits` : "1 edit");
    if (rest.length) push("Looked around", rest, `${rest.length === 1 ? "1 read or command" : `${rest.length} reads and commands`}: ${describe(s, rest)}`);
  }
  unitCache.set(key, units);
  return units;
}

// A call's file as the map places it: relative to the repository (a worktree's, the session's folder's, or the project's).
function rel(session: Session, file: string | null): string | null {
  if (!file) return null;
  const tree = file.match(/\/\.claude\/worktrees\/[^/]+\/(.*)$/);
  if (tree?.[1]) return tree[1];
  for (const root of [session.cwd, session.project]) if (root && file.startsWith(`${root}/`)) return file.slice(root.length + 1);
  return file.startsWith("/") ? null : file;
}

// ---- The moment on the map

function marksNow(session: Session): ProtoMark[] {
  if (!st) return [];
  const turn = session.turns[st.turn];
  if (!turn) return [];
  const calls = callsOf(session, st.turn);
  const fileOf = (c: ProtoStep) => rel(session, c.file);
  if (st.call === null) {
    const failed = calls.filter((c) => c.failed).map(fileOf).filter((p): p is string => p !== null);
    const touched = [...(turn.files?.files ?? []).map((f) => f.path), ...calls.filter((c) => !READS.has(c.tool)).map(fileOf).filter((p): p is string => p !== null)];
    return [{ cls: "pk-ok", paths: touched.filter((p) => !failed.includes(p)) }, { cls: "pk-x", paths: failed }];
  }
  const units = unitsOf(session, st.turn);
  const unit = units[st.call];
  const call = unit?.calls[0];
  if (!unit || !call) return [];
  const before = units.slice(0, st.call).flatMap((u) => u.calls);
  const pathsOf = (list: ProtoStep[]) => list.map(fileOf).filter((p): p is string => p !== null);
  const marks: ProtoMark[] = [
    { cls: "pk-read", paths: pathsOf(before.filter((c) => READS.has(c.tool))) },
    { cls: "pk-was", paths: pathsOf(before.filter((c) => !READS.has(c.tool))) },
  ];
  for (const agent of session.agents) {
    if (agent.id === call.agent || agent.started_at > call.at || end(agent.ended_at) < call.at) continue;
    const last = rowsOf(session).filter((r) => r.agent === agent.id && r.at <= call.at).at(-1);
    const path = last ? fileOf(last) : null;
    if (path) marks.push({ cls: "pk-agent", paths: [path], label: agent.name });
  }
  const now = pathsOf(unit.calls);
  if (now.length) marks.push({ cls: unit.failed ? "pk-now pk-x" : "pk-now", paths: now });
  return marks.flatMap((m) => m.cls.split(" ").map((cls) => ({ ...m, cls })));
}

function apply(pan = true) {
  if (!st || !input) return;
  const s = input.session;
  protoMarks(marksNow(s));
  if (pan) {
    const turn = s.turns[st.turn];
    const unit = st.call === null ? null : unitsOf(s, st.turn)[st.call];
    const paths = (unit?.calls ?? []).map((c) => rel(s, c.file)).filter((p): p is string => p !== null);
    if (turn) input.reveal(paths.length ? litOf([turn], (p) => paths.includes(p)) : groupLit(s.turns, { lead: st.turn, wakes: [] }));
  }
  if (st.turn === s.turns.length - 1 && !st.saw) {
    st.saw = true;
    invoke("see_session", { id: s.id }).catch(() => undefined);
  }
  input.redraw();
}

// ---- Moving

function pick(turn: number, call: number | null) {
  if (!st || !input) return;
  st.turn = Math.max(0, Math.min(input.session.turns.length - 1, turn));
  st.call = call;
  apply();
}

// One sequence: a turn, then each of its calls, then the next turn.
function step(by: number) {
  if (!st || !input) return;
  const s = input.session;
  const n = unitsOf(s, st.turn).length;
  if (by > 0) {
    if (st.call === null && n) return pick(st.turn, 0);
    if (st.call !== null && st.call < n - 1) return pick(st.turn, st.call + 1);
    return pick(st.turn + 1, null);
  }
  if (st.call !== null) return pick(st.turn, st.call === 0 ? null : st.call - 1);
  if (st.turn === 0) return;
  const before = unitsOf(s, st.turn - 1).length;
  pick(st.turn - 1, before ? before - 1 : null);
}

addEventListener(
  "keydown",
  (event) => {
    if (!st || !input) return;
    const target = event.target as HTMLElement | null;
    if (target?.isContentEditable || target?.matches?.("input, textarea, select")) return;
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const act =
      event.key === "ArrowLeft" ? () => step(-1)
      : event.key === "ArrowRight" ? () => step(1)
      : event.key === "Escape" ? leaveTimeline
      : null;
    if (!act) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    act();
  },
  true,
);

// ---- Drawing

/** The panel drew `panel`: the strip follows it, and leaves when another session is drawn. */
export function drawStrip(panel: PanelInput) {
  if (st && st.session !== panel.session.id) leaveTimeline();
  input = panel;
  if (st) requestAnimationFrame(draw);
}

// The panel closes on a press outside it (light dismiss): the strip keeps its presses to itself.
function inside(node: HTMLElement) {
  for (const kind of ["pointerdown", "pointerup"]) node.addEventListener(kind, (event) => event.stopPropagation());
  return node;
}

setInterval(() => {
  if (st && !document.getElementById("session-panel")) leaveTimeline();
}, 400);

type Scale = (ms: number) => number;
function scaleOf(from: number, to: number, gaps: [number, number][]): Scale {
  const fold = 3;
  const spans: [number, number][] = [];
  let at = from;
  for (const [a, b] of gaps) {
    spans.push([at, a]);
    at = b;
  }
  spans.push([at, to]);
  const live = spans.reduce((sum, [a, b]) => sum + (b - a), 0) || 1;
  const usable = 100 - fold * gaps.length;
  return (ms) => {
    let x = 0;
    for (const [a, b] of spans) {
      if (ms <= b) return x + ((Math.max(ms, a) - a) / live) * usable;
      x += ((b - a) / live) * usable + fold;
    }
    return 100;
  };
}

// The strip: an overview of the whole session (turns on a clock, a lane per subagent). It never zooms into a turn: the panel says the
// step, the strip says where the step sits.
function draw() {
  const panelNode = document.getElementById("session-panel");
  if (!st || !input || !panelNode) return;
  const s = input.session;
  const cur = s.turns[st.turn];
  if (!cur) return;
  drawBanner(s);
  let strip = document.getElementById("proto-strip");
  if (!strip) {
    strip = inside(text("section", "", "proto-strip"));
    strip.id = "proto-strip";
    strip.setAttribute("aria-label", "Where this step sits in the session");
    document.body.append(strip);
  }
  const panelBox = document.getElementById("map-panel")?.getBoundingClientRect() ?? panelNode.getBoundingClientRect();
  strip.style.left = `${Math.round(panelBox.right + 12)}px`;

  const from = s.turns[0]?.started_at ?? cur.started_at;
  const to = Math.max(end(s.turns.at(-1)?.ended_at ?? null), from + 1);
  const gaps: [number, number][] = [];
  for (let i = 1; i < s.turns.length; i++) {
    const a = end(s.turns[i - 1]?.ended_at ?? null);
    const b = s.turns[i]?.started_at ?? a;
    if (b - a > GAP) gaps.push([a, b]);
  }
  const x = scaleOf(from, to, gaps);
  const seg = (a: number, b: number, cls: string, data: string, title: string) =>
    `<div class="pk-seg ${cls}" ${data} title="${esc(title)}" style="left:${x(a)}%;width:${Math.max(x(b) - x(a), 0.6)}%"></div>`;
  const agents = s.agents.slice(-LANES);
  const more = s.agents.length - agents.length;
  const lanes = [{ name: "Agent", title: "The main agent's turns", html: "" }, ...agents.map((a) => ({ name: a.name, title: `Subagent: ${a.name}`, html: "" }))];
  const main = lanes[0];
  if (!main) return;
  s.turns.forEach((t, i) => {
    const unseen = i >= (s.seen ?? s.turns.length);
    const failed = rowsOf(s).some((r) => r.turn === i && r.failed);
    main.html += seg(t.started_at, end(t.ended_at), `${i === st?.turn ? "on" : ""} ${unseen ? "unseen" : ""} ${t.ended_at === null ? "live" : ""} ${failed ? "has-x" : ""}`, `data-turn="${i}"`, `Turn ${i + 1}: ${headlineOf(s, i)}`);
  });
  agents.forEach((a, k) => {
    const lane = lanes[k + 1];
    if (lane) lane.html += seg(a.started_at, end(a.ended_at), `${a.turn === st?.turn ? "on" : ""} ${a.ended_at === null ? "live" : ""}`, `data-turn="${a.turn ?? ""}"`, `${a.name}, from turn ${(a.turn ?? 0) + 1}`);
  });
  for (const [a, b] of gaps) main.html += `<div class="pk-gap" style="left:${x(a)}%;width:3%" title="${span(b - a)} idle">${span(b - a)}</div>`;
  const call = st.call === null ? null : unitsOf(s, st.turn)[st.call]?.calls[0];
  const at = call ? x(call.at) : (x(cur.started_at) + x(end(cur.ended_at))) / 2;
  strip.innerHTML = `<div class="pk-lanes" style="grid-template-rows:repeat(${lanes.length + (more ? 1 : 0)}, 16px) 12px">
      ${lanes.map((l, i) => `<div class="pk-name" title="${esc(l.title)}" style="grid-row:${i + 1}">${esc(l.name)}</div><div class="pk-lane" style="grid-row:${i + 1}">${l.html}</div>`).join("")}
      ${more ? `<div class="pk-name" style="grid-row:${lanes.length + 1}">+${more} more</div>` : ""}
      <div class="pk-axis" style="grid-row:${lanes.length + (more ? 2 : 1)}"><span style="left:0">${hhmm(from)}</span><span style="left:100%;transform:translateX(-100%)">${s.turns.at(-1)?.ended_at === null ? "now" : hhmm(to)}</span></div>
      <div class="pk-play" style="grid-row:1 / ${lanes.length + 1};"><i style="left:${at}%"></i></div>
    </div>`;
  strip.onclick = (event) => {
    const el = (event.target as HTMLElement).closest<HTMLElement>("[data-turn]");
    const turn = el?.dataset.turn ? Number(el.dataset.turn) : Number.NaN;
    if (!Number.isNaN(turn)) pick(turn, null);
  };
}

const headlineOf = (s: Session, i: number) => input?.read(i).headline ?? s.turns[i]?.prompt.split("\n")[0] ?? "";

// ---- The banner: the mode says it is on, where you are, and how to leave.

function drawBanner(s: Session) {
  if (!st) return;
  let bar = document.getElementById("proto-banner");
  if (!bar) {
    bar = inside(text("div", "", "proto-banner"));
    bar.id = "proto-banner";
    bar.setAttribute("role", "status");
    document.body.append(bar);
  }
  const map = document.getElementById("map")?.getBoundingClientRect();
  if (map) bar.style.left = `${Math.round(map.left + map.width / 2)}px`;
  const units = unitsOf(s, st.turn);
  const where = `Turn ${st.turn + 1} of ${s.turns.length}${st.call !== null ? ` · step ${st.call + 1} of ${units.length}` : ""}`;
  const v = variant();
  const pills = (Object.keys(VARIANTS) as Variant[]).map((k) => `<button type="button" class="pk-var" data-v="${k}" aria-pressed="${k === v}" title="${VARIANTS[k]}">${k}</button>`).join("");
  bar.innerHTML = `<span class="pk-badge">Timeline</span><span>Replaying this session · ${where}</span><span class="pk-keys"><kbd>←</kbd><kbd>→</kbd></span><button type="button" class="pk-exit">Exit <kbd>Esc</kbd></button><span class="pk-vars" role="group" aria-label="Prototype variant">${pills}<span class="pk-k">${VARIANTS[v]}</span></span>`;
  bar.querySelector<HTMLButtonElement>(".pk-exit")?.addEventListener("click", leaveTimeline);
  for (const b of bar.querySelectorAll<HTMLButtonElement>(".pk-var")) b.addEventListener("click", () => setVariant(b.dataset.v as Variant));
}

// ---- The panel in the mode: the session's turns as a vertical timeline, the current one open with what the agent did, step by step.

const VERB: Record<string, string> = { Read: "Read", Edit: "Edited", MultiEdit: "Edited", Write: "Wrote", Bash: "Ran", Grep: "Searched", Glob: "Listed", Task: "Started", Agent: "Started", WebFetch: "Fetched", WebSearch: "Searched the web" };

/** The panel's children while Timeline mode is on for `panel.session`: only the turn you are in, the one before above it and the one after below. */
export function timelinePanel(panel: PanelInput): HTMLElement[] {
  input = panel;
  const s = panel.session;
  if (!st) return [];
  const i = st.turn;
  const turn = s.turns[i];
  if (!turn) return [];
  const box = inside(text("div", "", "pk-panel"));
  const head = text("div", "", "pk-panel-head");
  head.innerHTML = `<span class="pk-badge">Timeline</span><strong>${esc(panel.purpose)}</strong><button type="button" class="pk-exit" data-act="exit">Exit <kbd>Esc</kbd></button>`;
  const near = (j: number, dir: "prev" | "next") => {
    const b = text("button", "", `pk-near ${dir}`) as HTMLButtonElement;
    b.type = "button";
    if (!s.turns[j]) {
      b.disabled = true;
      b.innerHTML = `<span class="pk-k">${dir === "prev" ? "First turn" : "Latest turn"}</span>`;
      return b;
    }
    b.dataset.turn = String(j);
    b.innerHTML = `<span class="pk-arrow" aria-hidden="true">${dir === "prev" ? "↑" : "↓"}</span><span class="pk-k">${j + 1}</span><span class="pk-near-line">${esc(headlineOf(s, j))}</span>`;
    b.setAttribute("aria-label", `${dir === "prev" ? "Earlier" : "Later"}: turn ${j + 1}, ${headlineOf(s, j)}`);
    return b;
  };
  const card = text("article", "", "pk-card");
  const calls = callsOf(s, i);
  const failed = calls.filter((r) => r.failed).length;
  const headline = headlineOf(s, i);
  const prompt = turn.prompt.trim();
  let html = `<header class="pk-card-head" ${st.call === null ? 'aria-current="step"' : ""}><span class="pk-k">Turn ${i + 1} of ${s.turns.length} · ${hhmm(turn.started_at)}${failed ? ` · <span class="pk-x">✗ ${failed} failed</span>` : ""}</span><h3>${esc(headline)}</h3></header>`;
  const body = panel.read(i).body;
  if (body.length) html += `<ul class="pk-body">${body.map((l) => `<li>${esc(l.text)}</li>`).join("")}</ul>`;
  html += `<dl class="pk-talk">`;
  if (prompt && prompt !== headline) html += `<dt>${turn.wake_up ? "Wake-up" : "You"}</dt><dd class="pk-you">${esc(prompt.length > 220 ? `${prompt.slice(0, 220)}…` : prompt)}</dd>`;
  const said = cleanSaid(replyOf(s, i) ?? "");
  const open = saidOpen.has(`${s.id} ${i}`);
  if (said) html += `<dt>Agent</dt><dd class="pk-said${open ? " open" : ""}"><div class="pk-said-text">${said.split(/\n{2,}/).map((p) => `<p>${esc(p)}</p>`).join("")}</div>${said.length > 240 || said.split("\n").length > 4 ? `<button type="button" class="pk-more" data-said="${i}" aria-expanded="${open}">${open ? "Show less" : "Read all"}</button>` : ""}</dd>`;
  html += `</dl>`;
  const units = unitsOf(s, i);
  if (units.length) {
    const counts = units.length === calls.length ? plural(calls.length, "call") : `${plural(units.length, "step")} · ${plural(calls.length, "call")}`;
    html += `<h4 class="pk-steps-lead">What it did <span class="pk-k">${counts}</span></h4><ol class="pk-units">`;
    units.forEach((u, k) => {
      const cur = st?.call === k;
      const unfolded = opened.has(u.key);
      const who = u.agent ? s.agents.find((a) => a.id === u.agent)?.name ?? "subagent" : "";
      html += `<li class="pk-unit${cur ? " on" : ""}${u.failed ? " failed" : ""}${unfolded ? " open" : ""}">
        <button type="button" class="pk-unit-btn" data-unit="${k}" aria-expanded="${unfolded}" ${cur ? 'aria-current="step"' : ""}>
          <span class="pk-caret" aria-hidden="true">${unfolded ? "▾" : "▸"}</span>
          <span class="pk-unit-text"><span class="pk-unit-title">${esc(u.title)}${u.failed ? ' <span class="pk-x"><span aria-hidden="true">✗ </span>failed</span>' : ""}${who ? ` <span class="pk-who">${esc(who)}</span>` : ""}</span><span class="pk-unit-sub">${esc(u.sub)}</span></span>
          <span class="pk-k">${u.calls.length > 1 ? u.calls.length : ""}</span>
        </button>`;
      const failedCall = u.calls.find((c) => c.failed);
      if (cur && failedCall && !unfolded) html += `<div class="pk-unit-out">${outputOf(s, failedCall)}</div>`;
      if (unfolded) {
        html += `<ol class="pk-calls">${u.calls.map((c) => {
          const what = cmdLabel(c) || rel(s, c.file) || c.file || "";
          return `<li class="pk-callrow${c.failed ? " failed" : ""}${READS.has(c.tool) ? " read" : ""}"><span class="pk-verb">${esc(VERB[c.tool] ?? c.tool)}</span><code title="${esc(what)}">${esc(what)}</code>${c.failed ? '<span class="pk-x" aria-label="failed">✗</span>' : ""}</li>${c.failed ? `<li class="pk-callout">${outputOf(s, c)}</li>` : ""}`;
        }).join("")}</ol>`;
      }
      html += "</li>";
    });
    html += "</ol>";
  } else html += `<p class="pk-k">No tool calls recorded for this turn.</p>`;
  card.innerHTML = html;
  box.append(head, near(i - 1, "prev"), card, near(i + 1, "next"));
  box.onclick = (event) => {
    const el = (event.target as HTMLElement).closest<HTMLElement>("[data-act],[data-turn],[data-unit],[data-said]");
    if (!el || !st) return;
    if (el.dataset.act === "exit") return leaveTimeline();
    if (el.dataset.said) {
      const k = `${s.id} ${el.dataset.said}`;
      if (saidOpen.has(k)) saidOpen.delete(k);
      else saidOpen.add(k);
      return panel.redraw();
    }
    if (el.dataset.unit) {
      const k = Number(el.dataset.unit);
      const u = unitsOf(s, st.turn)[k];
      if (u && st.call === k) {
        if (opened.has(u.key)) opened.delete(u.key);
        else opened.add(u.key);
        return panel.redraw();
      }
      return pick(st.turn, k);
    }
    if (el.dataset.turn) return pick(Number(el.dataset.turn), null);
  };
  // Scrolling past the top goes to the turn before, past the bottom to the turn after.
  box.addEventListener("wheel", (event) => overscroll(box, event), { passive: true });
  // A new turn starts at the top of the panel; a step further down scrolls only as far as it needs.
  const turnKey = `${s.id} ${i}`;
  requestAnimationFrame(() => {
    const scroller = scrollerOf(box);
    if (lastTop !== turnKey && scroller) scroller.scrollTop = 0;
    else box.querySelector('.pk-unit [aria-current="step"]')?.scrollIntoView({ block: "nearest" });
    lastTop = turnKey;
  });
  return [box];
}

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
// The reply as prose: no rules, no lone ellipses, no runs of blank lines.
const cleanSaid = (said: string) => said.split("\n").filter((l) => !/^\s*(-{3,}|\*{3,}|…|\.{3})\s*$/.test(l)).join("\n").replace(/\n{3,}/g, "\n\n").trim();
// A command as one line: `cd x &&` dropped, a heredoc said as "python3 script · 12 lines".
function cmdLabel(c: ProtoStep): string {
  const cmd = (c.command ?? "").replace(/^\s*(cd [^;&]+[;&]+\s*)/, "");
  const lines = cmd.split("\n");
  if (/<<-?\s*['"]?\w+/.test(lines[0] ?? "")) return `${cmdWord(c) || "shell"} script · ${lines.length - 2 > 0 ? plural(lines.length - 2, "line") : "inline"}`;
  return lines[0] ?? "";
}
function scrollerOf(node: HTMLElement): HTMLElement | null {
  for (let el: HTMLElement | null = node; el; el = el.parentElement) {
    const y = getComputedStyle(el).overflowY;
    if ((y === "auto" || y === "scroll") && el.scrollHeight > el.clientHeight) return el;
  }
  return null;
}
let pushed = 0;
let pushedAt = 0;
let movedAt = 0;
function overscroll(box: HTMLElement, event: WheelEvent) {
  if (!st || !input) return;
  const now = performance.now();
  if (now - movedAt < 700) return;
  const sc = scrollerOf(box);
  const atTop = !sc || sc.scrollTop <= 0;
  const atEnd = !sc || sc.scrollTop + sc.clientHeight >= sc.scrollHeight - 1;
  const by = event.deltaY < 0 && atTop ? -1 : event.deltaY > 0 && atEnd ? 1 : 0;
  if (!by || now - pushedAt > 300 || Math.sign(pushed) !== by) pushed = 0;
  pushedAt = now;
  if (!by) return;
  pushed += event.deltaY;
  if (Math.abs(pushed) < 220) return;
  pushed = 0;
  const next = st.turn + by;
  if (!input.session.turns[next]) return;
  movedAt = now;
  pick(next, null);
}

let lastTop = "";
const saidOpen = new Set<string>();
const replies = new Map<string, string | null>();
// The agent's reply to turn `i`: the newest from the transcript, an older one asked once.
function replyOf(s: Session, i: number): string | null {
  if (i === s.turns.length - 1) {
    const all = s.transcript.responses.filter((t) => t.trim()).join("\n\n");
    if (all) return all;
  }
  const key = `${s.id} ${i}`;
  if (!replies.has(key)) {
    replies.set(key, null);
    invoke("turn_reply", { id: s.id, index: i })
      .then((r) => {
        replies.set(key, r);
        input?.redraw();
      })
      .catch(() => undefined);
  }
  return replies.get(key) ?? null;
}

function outputOf(s: Session, c: ProtoStep): string {
  const key = `${s.id} ${c.call}`;
  if (!outputs.has(key)) {
    outputs.set(key, null);
    invoke("check_output", { session: s.id, agent: c.agent, call: c.call })
      .then((got) => {
        outputs.set(key, got);
        input?.redraw();
      })
      .catch(() => undefined);
  }
  const lines = (outputs.get(key)?.tail ?? "").split("\n").filter((l) => l.trim());
  if (!lines.length) return `<p class="pk-k">Loading the output…</p>`;
  let html = `<pre class="pk-out">${esc(lines.slice(-2).join("\n"))}</pre>`;
  if (lines.length > 2) html += `<details class="pk-full" ${fullOpen ? "open" : ""}><summary>Full output · ${lines.length} lines</summary><pre class="pk-out">${esc(lines.join("\n"))}</pre></details>`;
  return html;
}
let fullOpen = false;
addEventListener("toggle", (event) => {
  const t = event.target as HTMLElement;
  if (t.matches?.(".pk-full")) fullOpen = (t as HTMLDetailsElement).open;
}, true);

const span = (ms: number) => { const m = Math.round(ms / 60_000); return m < 60 ? `${m}m` : m < 48 * 60 ? `${Math.round(m / 60)}h` : `${Math.round(m / 1440)}d`; };
const esc = (words: string) => words.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c] ?? c);
