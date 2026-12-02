// PROTOTYPE, throwaway (branch prototype/session-timeline, #990): Timeline mode, as settled in the grilling. Closed by default: the
// session panel's ▶ timeline enters it (in place of Replay); Esc or Now leaves. While on, a strip sits at the bottom of the map and the map
// shows only this session's moment (other sessions' badges and the footprint hide).
// - The session: a main lane of turns and a lane per subagent (at most 5, then "+N"), on a clock, idle gaps over 5 minutes folded.
//   Entering starts at the first unseen turn, else the latest.
// - A turn step: the map marks its parts ✓, or ✗ where a failed call touched them; the strip says the turn's headline.
// - Enter or a second press opens the turn: its calls, evenly spaced. A call step: the call's part solid, the turn's earlier edits dashed,
//   its earlier reads faint, a running subagent's part dotted with its name; one line for the call, and on ✗ the last 2 lines of output, the
//   rest one press away.
// - ← → step, Esc goes from a call back to its turn, then leaves. Only reaching the last turn moves the read point (`see_session`).

import { invoke, text } from "./dom.js";
import { protoMarks, type ProtoMark } from "./map-agents.js";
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
  protoMarks(null);
  input?.redraw();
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
  const call = calls[st.call];
  if (!call) return [];
  const before = calls.slice(0, st.call);
  const pathsOf = (list: ProtoStep[]) => list.map(fileOf).filter((p): p is string => p !== null);
  const marks: ProtoMark[] = [
    { cls: "pk-read", paths: pathsOf(before.filter((c) => READS.has(c.tool))) },
    { cls: "pk-was", paths: pathsOf(before.filter((c) => !READS.has(c.tool))) },
  ];
  // Subagents running at this call: the part of each one's latest call so far.
  for (const agent of session.agents) {
    if (agent.id === call.agent || agent.started_at > call.at || end(agent.ended_at) < call.at) continue;
    const last = rowsOf(session).filter((r) => r.agent === agent.id && r.at <= call.at).at(-1);
    const path = last ? fileOf(last) : null;
    if (path) marks.push({ cls: "pk-agent", paths: [path], label: agent.name });
  }
  const path = fileOf(call);
  if (path) marks.push({ cls: call.failed ? "pk-now pk-x" : "pk-now", paths: [path] });
  return marks.flatMap((m) => m.cls.split(" ").map((cls) => ({ ...m, cls })));
}

function apply(pan = true) {
  if (!st || !input) return;
  const s = input.session;
  protoMarks(marksNow(s));
  if (pan) {
    const turn = s.turns[st.turn];
    const call = st.call === null ? null : callsOf(s, st.turn)[st.call];
    const path = call ? rel(s, call.file) : null;
    if (turn) input.reveal(path ? litOf([turn], (p) => p === path) : groupLit(s.turns, { lead: st.turn, wakes: [] }));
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

function step(by: number) {
  if (!st || !input) return;
  if (st.call !== null) pick(st.turn, Math.max(0, Math.min(callsOf(input.session, st.turn).length - 1, st.call + by)));
  else pick(st.turn + by, null);
}

addEventListener(
  "keydown",
  (event) => {
    if (!st || !input) return;
    const target = event.target as HTMLElement | null;
    if (target?.isContentEditable || target?.matches?.("input, textarea, select")) return;
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const s = input.session;
    const act =
      event.key === "ArrowLeft" ? () => step(-1)
      : event.key === "ArrowRight" ? () => step(1)
      : event.key === "Enter" && st.call === null && callsOf(s, st.turn).length ? () => pick(st?.turn ?? 0, 0)
      : event.key === "Escape" && st.call !== null ? () => pick(st?.turn ?? 0, null)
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

function draw() {
  const panelNode = document.getElementById("session-panel");
  if (!st || !input || !panelNode) return;
  const s = input.session;
  const cur = s.turns[st.turn];
  if (!cur) return;
  let strip = document.getElementById("proto-strip");
  if (!strip) {
    strip = inside(text("section", "", "proto-strip"));
    strip.id = "proto-strip";
    strip.setAttribute("aria-label", "Timeline");
    document.body.append(strip);
  }
  const panelBox = document.getElementById("map-panel")?.getBoundingClientRect() ?? panelNode.getBoundingClientRect();
  strip.style.left = `${Math.round(panelBox.right + 12)}px`;

  const open = st.call !== null;
  const calls = callsOf(s, st.turn);
  const lanes: { name: string; id: string | null; html: string }[] = [{ name: "main", id: null, html: "" }];
  const laneOf = (agent: string | null) => lanes.find((l) => l.id === agent) ?? null;
  const seg = (a: number, b: number, cls: string, data: string) => `<div class="pk-seg ${cls}" ${data} style="left:${a}%;width:${Math.max(b - a, 0.6)}%"></div>`;
  const tick = (left: number, cls: string, data: string, title: string) => `<div class="pk-tick ${cls}" ${data} title="${esc(title)}" style="left:${left}%"></div>`;
  let at: number;
  let more = 0;
  let axis: [string, string];

  if (open) {
    // Inside a turn: its calls, evenly spaced, each on its agent's lane.
    const slot = (i: number) => ((i + 0.5) / Math.max(calls.length, 1)) * 100;
    const agents = [...new Set(calls.map((c) => c.agent).filter((a): a is string => a !== null))];
    const shown = agents.slice(0, LANES);
    more = agents.length - shown.length;
    for (const id of shown) lanes.push({ name: s.agents.find((a) => a.id === id)?.name ?? "subagent", id, html: "" });
    calls.forEach((c, i) => {
      const lane = laneOf(c.agent);
      if (lane) lane.html += tick(slot(i), `${c.failed ? "x" : ""} ${READS.has(c.tool) ? "read" : ""} ${i === st?.call ? "on" : ""}`, `data-call="${i}"`, `${c.tool} ${c.file ?? c.command ?? ""}`);
    });
    at = slot(st.call ?? 0);
    axis = [hhmm(calls[0]?.at ?? cur.started_at), `${calls.length} calls`];
  } else {
    const from = s.turns[0]?.started_at ?? cur.started_at;
    const to = Math.max(end(s.turns.at(-1)?.ended_at ?? null), from + 1);
    const gaps: [number, number][] = [];
    for (let i = 1; i < s.turns.length; i++) {
      const a = end(s.turns[i - 1]?.ended_at ?? null);
      const b = s.turns[i]?.started_at ?? a;
      if (b - a > GAP) gaps.push([a, b]);
    }
    const x = scaleOf(from, to, gaps);
    const agents = s.agents.slice(-LANES);
    more = s.agents.length - agents.length;
    for (const a of agents) lanes.push({ name: a.name, id: a.id, html: "" });
    const main = lanes[0];
    if (!main) return;
    s.turns.forEach((t, i) => {
      const unseen = i >= (s.seen ?? s.turns.length);
      const failed = rowsOf(s).some((r) => r.turn === i && r.failed);
      main.html += seg(x(t.started_at), x(end(t.ended_at)), `${i === st?.turn ? "on" : ""} ${unseen ? "unseen" : ""} ${t.ended_at === null ? "live" : ""} ${failed ? "has-x" : ""}`, `data-turn="${i}"`);
    });
    for (const a of agents) {
      const lane = laneOf(a.id);
      if (lane) lane.html += seg(x(a.started_at), x(end(a.ended_at)), `${a.turn === st.turn ? "on" : ""} ${a.ended_at === null ? "live" : ""}`, `data-turn="${a.turn ?? ""}"`);
    }
    for (const [a, b] of gaps) main.html += `<div class="pk-gap" style="left:${x(a)}%;width:3%">${span(b - a)}</div>`;
    at = (x(cur.started_at) + x(end(cur.ended_at))) / 2;
    axis = [hhmm(from), s.turns.at(-1)?.ended_at === null ? "now" : hhmm(to)];
  }

  // Head: ‹ where › · what this step is · Now.
  const headline = input.read(st.turn).headline ?? cur.prompt.split("\n")[0] ?? "";
  const failedHere = calls.filter((c) => c.failed).length;
  const call = open ? calls[st.call ?? 0] : null;
  const where = call ? `${(st.call ?? 0) + 1}/${calls.length}` : `turn ${st.turn + 1}/${s.turns.length}`;
  let what: string;
  if (call) {
    const line = (call.command ?? rel(s, call.file) ?? call.file ?? "").split("\n")[0] ?? "";
    const who = call.agent ? s.agents.find((a) => a.id === call.agent)?.name ?? "subagent" : "";
    what = `<button type="button" class="pk-crumb" data-act="close">Turn ${st.turn + 1}</button> › <span class="pk-tool">${esc(call.tool)}</span> <span class="pk-what">${esc(line)}</span>${call.ms ? ` <span class="pk-k">${Math.round(call.ms / 1000)}s</span>` : ""}${who ? ` <span class="pk-k">${esc(who)}</span>` : ""}${call.failed ? ' <span class="pk-x">✗</span>' : ""}`;
  } else {
    what = `<span class="pk-headline">${esc(headline)}</span>${failedHere ? ` <span class="pk-x">✗ ${failedHere}</span>` : ""}${calls.length ? ` <button type="button" class="pk-crumb" data-act="open">${calls.length} calls ↵</button>` : ""}`;
  }
  let out = "";
  if (call?.failed) {
    const key = `${s.id} ${call.call}`;
    if (!outputs.has(key)) {
      outputs.set(key, null);
      invoke("check_output", { session: s.id, agent: call.agent, call: call.call })
        .then((got) => {
          outputs.set(key, got);
          draw();
        })
        .catch(() => undefined);
    }
    const lines = (outputs.get(key)?.tail ?? "").split("\n").filter((l) => l.trim());
    if (lines.length) {
      out = `<pre class="pk-out">${esc(lines.slice(-2).join("\n"))}</pre>`;
      if (lines.length > 2) out += `<details class="pk-full"><summary>full output</summary><pre class="pk-out">${esc(lines.join("\n"))}</pre></details>`;
    }
  }
  strip.innerHTML = `<div class="pk-head">
      <button type="button" class="pk-btn" data-act="prev" aria-label="Back (←)">‹</button><span class="pk-where" role="status">${where}</span><button type="button" class="pk-btn" data-act="next" aria-label="Forward (→)">›</button>
      <span class="pk-crumbs">${what}</span>
      <button type="button" class="pk-btn" data-act="now" title="Leave the timeline (Esc)">${s.state === "running" ? '<span class="pk-dot"></span>' : ""}Now</button>
    </div>${out}
    <div class="pk-lanes" style="grid-template-rows:repeat(${lanes.length + (more ? 1 : 0)}, 16px) 12px">
      ${lanes.map((l, i) => `<div class="pk-name" style="grid-row:${i + 1}">${esc(l.name)}</div><div class="pk-lane" style="grid-row:${i + 1}">${l.html}</div>`).join("")}
      ${more ? `<div class="pk-name" style="grid-row:${lanes.length + 1}">+${more}</div>` : ""}
      <div class="pk-axis" style="grid-row:${lanes.length + (more ? 2 : 1)}"><span style="left:0">${axis[0]}</span><span style="left:100%;transform:translateX(-100%)">${axis[1]}</span></div>
      <div class="pk-play" style="grid-row:1 / ${lanes.length + 1};"><i style="left:${at}%"></i></div>
    </div>`;

  strip.onclick = (event) => {
    const el = (event.target as HTMLElement).closest<HTMLElement>("[data-act],[data-turn],[data-call]");
    if (!el || !st || !input) return;
    const act = el.dataset.act;
    if (act === "prev") return step(-1);
    if (act === "next") return step(1);
    if (act === "now") return leaveTimeline();
    if (act === "close") return pick(st.turn, null);
    if (act === "open") return pick(st.turn, 0);
    if (el.dataset.call) return pick(st.turn, Number(el.dataset.call));
    const turn = el.dataset.turn ? Number(el.dataset.turn) : Number.NaN;
    if (Number.isNaN(turn)) return;
    if (st.turn === turn && st.call === null && callsOf(input.session, turn).length) return pick(turn, 0);
    pick(turn, null);
  };
}

const span = (ms: number) => { const m = Math.round(ms / 60_000); return m < 60 ? `${m}m` : m < 48 * 60 ? `${Math.round(m / 60)}h` : `${Math.round(m / 1440)}d`; };
const esc = (words: string) => words.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c] ?? c);
