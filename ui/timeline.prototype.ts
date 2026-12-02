// PROTOTYPE, throwaway (branch prototype/session-timeline, #990): Timeline mode. Closed by default: the session panel's ▶ timeline enters
// it. While on, a banner over the map says so (Exit, Esc); the left panel becomes the session's turns as a vertical timeline, the current
// turn open with your prompt, the writer's lines and the agent's steps (a failed one with its last output lines, the rest a press away);
// the map shows only this session's moment (✓/✗ on a turn's parts; on a step its part solid, earlier edits dashed, reads faint, a running
// subagent's part dotted with its name); the bottom strip is an overview of the whole session that never zooms.
// ← → walk one sequence: a turn, its steps, the next turn. Entering starts at the first unseen turn, else the latest; only reaching the last
// turn moves the read point (`see_session`).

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

// One sequence: a turn, then each of its calls, then the next turn.
function step(by: number) {
  if (!st || !input) return;
  const s = input.session;
  const n = callsOf(s, st.turn).length;
  if (by > 0) {
    if (st.call === null && n) return pick(st.turn, 0);
    if (st.call !== null && st.call < n - 1) return pick(st.turn, st.call + 1);
    return pick(st.turn + 1, null);
  }
  if (st.call !== null) return pick(st.turn, st.call === 0 ? null : st.call - 1);
  if (st.turn === 0) return;
  const before = callsOf(s, st.turn - 1).length;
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
  const call = st.call === null ? null : callsOf(s, st.turn)[st.call];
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
  const calls = callsOf(s, st.turn);
  const where = `Turn ${st.turn + 1} of ${s.turns.length}${st.call !== null ? ` · step ${st.call + 1} of ${calls.length}` : ""}`;
  bar.innerHTML = `<span class="pk-badge">Timeline</span><span>Replaying this session · ${where}</span><span class="pk-keys"><kbd>←</kbd><kbd>→</kbd></span><button type="button" class="pk-exit">Exit <kbd>Esc</kbd></button>`;
  bar.querySelector<HTMLButtonElement>(".pk-exit")?.addEventListener("click", leaveTimeline);
}

// ---- The panel in the mode: the session's turns as a vertical timeline, the current one open with what the agent did, step by step.

const VERB: Record<string, string> = { Read: "Read", Edit: "Edited", MultiEdit: "Edited", Write: "Wrote", Bash: "Ran", Grep: "Searched", Glob: "Listed", Task: "Started", Agent: "Started", WebFetch: "Fetched", WebSearch: "Searched the web" };

/** The panel's children while Timeline mode is on for `panel.session`. */
export function timelinePanel(panel: PanelInput): HTMLElement[] {
  input = panel;
  const s = panel.session;
  if (!st) return [];
  const box = inside(text("div", "", "pk-panel"));
  const head = text("div", "", "pk-panel-head");
  head.innerHTML = `<span class="pk-badge">Timeline</span><strong>${esc(panel.purpose)}</strong><button type="button" class="pk-exit" data-act="exit">Exit <kbd>Esc</kbd></button>`;
  const list = text("ol", "", "pk-turns");
  list.setAttribute("aria-label", "Turns");
  s.turns.forEach((turn, i) => {
    const item = document.createElement("li");
    const on = i === st?.turn;
    const calls = on ? callsOf(s, i) : [];
    const failed = rowsOf(s).filter((r) => r.turn === i && r.failed).length;
    const unseen = i >= (s.seen ?? s.turns.length);
    item.className = `pk-turn${on ? " on" : ""}${unseen ? " unseen" : ""}`;
    item.innerHTML = `<button type="button" class="pk-turn-btn" data-turn="${i}" ${on && st?.call === null ? 'aria-current="step"' : ""}>
        <span class="pk-n">${i + 1}</span><span class="pk-turn-line">${esc(headlineOf(s, i))}</span>${failed ? `<span class="pk-x" title="${failed} failed"><span aria-hidden="true">✗ </span>${failed}<span class="pk-sr"> failed</span></span>` : ""}<span class="pk-k">${hhmm(turn.started_at)}</span>
      </button>`;
    if (on) {
      const body = panel.read(i).body;
      const prompt = turn.prompt.trim();
      let html = "";
      if (prompt) html += `<p class="pk-you"><span>${turn.wake_up ? "Wake-up" : "You asked"}</span>${esc(prompt.length > 220 ? `${prompt.slice(0, 220)}…` : prompt)}</p>`;
      if (body.length) html += `<ul class="pk-body">${body.map((l) => `<li>${esc(l.text)}</li>`).join("")}</ul>`;
      if (calls.length) {
        html += `<p class="pk-steps-lead">What the agent did · ${calls.length} steps</p><ol class="pk-calls">`;
        calls.forEach((c, k) => {
          const what = (c.command ?? rel(s, c.file) ?? c.file ?? "").split("\n")[0] ?? "";
          const who = c.agent ? s.agents.find((a) => a.id === c.agent)?.name ?? "subagent" : "";
          const cur = st?.call === k;
          html += `<li class="pk-callrow${cur ? " on" : ""}${c.failed ? " failed" : ""}${READS.has(c.tool) ? " read" : ""}"><button type="button" data-call="${k}" ${cur ? 'aria-current="step"' : ""}>
              <span class="pk-verb">${esc(VERB[c.tool] ?? c.tool)}</span><code>${esc(what)}</code>${c.failed ? '<span class="pk-x"><span aria-hidden="true">✗ </span>failed</span>' : ""}${who ? `<span class="pk-who">${esc(who)}</span>` : ""}
            </button>${cur && c.failed ? outputOf(s, c) : ""}</li>`;
        });
        html += "</ol>";
      } else html += `<p class="pk-k">No tool calls recorded for this turn.</p>`;
      const detail = text("div", "", "pk-turn-detail");
      detail.innerHTML = html;
      item.append(detail);
    }
    list.append(item);
  });
  box.append(head, list);
  box.onclick = (event) => {
    const el = (event.target as HTMLElement).closest<HTMLElement>("[data-act],[data-turn],[data-call]");
    if (!el || !st) return;
    if (el.dataset.act === "exit") return leaveTimeline();
    if (el.dataset.call) return pick(st.turn, Number(el.dataset.call));
    if (el.dataset.turn) {
      const turn = Number(el.dataset.turn);
      return pick(turn, null);
    }
  };
  requestAnimationFrame(() => box.querySelector('[aria-current="step"]')?.scrollIntoView({ block: "nearest" }));
  return [box];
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
