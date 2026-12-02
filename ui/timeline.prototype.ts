// PROTOTYPE, throwaway (branch prototype/session-timeline, #990): the session timeline strip on the real page, variant A (lanes on a
// clock). Shown under the map while a session's panel is open. Main lane = turns, one lane per subagent, failed calls as red ticks; a press
// on a turn picks it (the map lights its parts, the panel row highlights), a second press or Enter opens its calls, ← → step, Esc goes
// back, then to now. A failed call shows its last output lines, the rest one press away.

import { invoke, text } from "./dom.js";
import { groupLit, litOf, type Lit } from "./session-panel-model.js";
import type { PanelInput } from "./session-panel.js";
import type { CheckOutput, ProtoStep, Session } from "./types.js";

type State = { session: string; turn: number; call: number | null; follow: boolean };
let st: State | null = null;
let input: PanelInput | null = null;
const steps = new Map<string, { at: number; turns: number; rows: ProtoStep[] }>();
const outputs = new Map<string, CheckOutput | null>();
const GAP = 5 * 60_000;
const LANES = 5;

/** Whether the panel's row for these turns is the strip's moment. */
export function stripPicks(session: string, members: number[]): boolean {
  return st !== null && st.session === session && !st.follow && members.includes(st.turn);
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
        draw();
      })
      .catch(() => undefined);
  }
  return got?.rows ?? [];
}

const callsOf = (session: Session, turn: number) => rowsOf(session).filter((r) => r.turn === turn).sort((a, b) => a.at - b.at);

// ---- The moment on the map

function litNow(session: Session): Lit | null {
  if (!st || st.follow) return null;
  const turn = session.turns[st.turn];
  if (!turn) return null;
  if (st.call === null) return groupLit(session.turns, { lead: st.turn, wakes: [] });
  const call = callsOf(session, st.turn)[st.call];
  const file = call?.file;
  if (!file) return litOf([turn], () => false);
  return litOf([turn], (path) => file === path || file.endsWith(`/${path}`));
}

function apply(redrawPanel = true) {
  if (!input) return;
  const lit = litNow(input.session);
  input.hold(lit);
  if (lit) input.reveal(lit);
  if (redrawPanel) input.redraw();
  else draw();
}

// ---- Moving

function pick(turn: number, call: number | null) {
  if (!st || !input) return;
  st.turn = Math.max(0, Math.min(input.session.turns.length - 1, turn));
  st.call = call;
  st.follow = false;
  apply();
}

function step(by: number) {
  if (!st || !input) return;
  if (st.call !== null) {
    const n = callsOf(input.session, st.turn).length;
    pick(st.turn, Math.max(0, Math.min(n - 1, st.call + by)));
  } else pick((st.follow ? input.session.turns.length - 1 : st.turn) + by, null);
}

function toNow() {
  if (!st) return;
  st.follow = true;
  st.call = null;
  apply();
}

addEventListener(
  "keydown",
  (event) => {
    if (!st || !input || !document.getElementById("proto-strip")) return;
    const target = event.target as HTMLElement | null;
    if (target?.isContentEditable || target?.matches?.("input, textarea, select") || document.querySelector(".since-replayer")) return;
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const act =
      event.key === "ArrowLeft" ? () => step(-1)
      : event.key === "ArrowRight" ? () => step(1)
      : event.key === "Enter" && !st.follow && st.call === null && callsOf(input.session, st.turn).length ? () => pick(st?.turn ?? 0, 0)
      : event.key === "Escape" && st.call !== null ? () => pick(st?.turn ?? 0, null)
      : event.key === "Escape" && !st.follow ? toNow
      : null;
    if (!act) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    act();
  },
  true,
);

// ---- Drawing

/** The panel drew `panel`: the strip follows it. */
export function drawStrip(panel: PanelInput) {
  input = panel;
  if (!st || st.session !== panel.session.id) {
    if (st) panel.hold(null);
    st = { session: panel.session.id, turn: panel.session.turns.length - 1, call: null, follow: true };
  }
  requestAnimationFrame(draw);
}

// The panel closes on a press outside it (light dismiss): the strip keeps its presses to itself.
function inside(node: HTMLElement) {
  for (const kind of ["pointerdown", "pointerup"]) node.addEventListener(kind, (event) => event.stopPropagation());
  return node;
}

setInterval(() => {
  if (!document.getElementById("session-panel")) {
    document.getElementById("proto-strip")?.remove();
    if (st && input) input.hold(null);
    st = null;
  }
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
  if (!s.turns.length) return;
  let strip = document.getElementById("proto-strip");
  if (!strip) {
    strip = inside(text("section", "", "proto-strip"));
    strip.id = "proto-strip";
    strip.setAttribute("aria-label", "Session timeline");
    document.body.append(strip);
  }
  const panelBox = document.getElementById("map-panel")?.getBoundingClientRect() ?? panelNode.getBoundingClientRect();
  strip.style.left = `${Math.round(panelBox.right + 12)}px`;

  const open = st.call !== null;
  const cur = s.turns[st.follow ? s.turns.length - 1 : st.turn];
  const first = s.turns[0];
  if (!cur || !first) return;
  const calls = callsOf(s, st.turn);
  let from: number;
  let to: number;
  const gaps: [number, number][] = [];
  if (open) {
    from = Math.min(cur.started_at, calls[0]?.at ?? cur.started_at);
    to = Math.max(end(cur.ended_at), ...calls.map((c) => c.at + (c.ms ?? 0)));
  } else {
    from = first.started_at;
    to = end(s.turns.at(-1)?.ended_at ?? null);
    for (let i = 1; i < s.turns.length; i++) {
      const a = end(s.turns[i - 1]?.ended_at ?? null);
      const b = s.turns[i]?.started_at ?? a;
      if (b - a > GAP) gaps.push([a, b]);
    }
  }
  const x = scaleOf(from, Math.max(to, from + 1), gaps);
  const inView = (a: number, b: number) => b >= from && a <= to;

  // Lanes: main, then the subagents in view (in a turn: the turn's), at most LANES, the rest as "+N".
  const agents = s.agents.filter((a) => (open ? a.turn === st?.turn : true) && inView(a.started_at, end(a.ended_at)));
  const shownAgents = agents.slice(-LANES);
  const lanes: { name: string; id: string | null; html: string }[] = [{ name: "main", id: null, html: "" }, ...shownAgents.map((a) => ({ name: a.name, id: a.id, html: "" }))];
  const laneOf = (agent: string | null) => lanes.find((l) => l.id === agent) ?? (agent ? null : lanes[0]);
  const seg = (a: number, b: number, cls: string, data: string) =>
    `<div class="pk-seg ${cls}" ${data} style="left:${x(a)}%;width:${Math.max(x(b) - x(a), 0.4)}%"></div>`;

  const main = lanes[0];
  if (!main) return;
  const shownTurns = open ? [st.turn] : s.turns.map((_, i) => i);
  for (const i of shownTurns) {
    const t = s.turns[i];
    if (!t) continue;
    const on = !st.follow && i === st.turn;
    const unseen = i >= (s.seen ?? s.turns.length);
    main.html += seg(t.started_at, end(t.ended_at), `${on ? "on" : ""} ${unseen ? "unseen" : ""} ${t.ended_at === null ? "live" : ""}`, `data-turn="${i}"`);
  }
  for (const a of shownAgents) {
    const lane = laneOf(a.id);
    if (lane) lane.html += seg(a.started_at, end(a.ended_at), a.turn !== null && !st.follow && a.turn === st.turn ? "on" : "", `data-turn="${a.turn ?? ""}"`);
  }
  const ticks = open ? calls : rowsOf(s).filter((r) => r.failed);
  ticks.forEach((c) => {
    const lane = laneOf(c.agent);
    if (!lane) return;
    const index = open ? calls.indexOf(c) : -1;
    lane.html += `<div class="pk-tick ${c.failed ? "x" : ""} ${open && index === st?.call ? "on" : ""}" data-turn="${c.turn ?? ""}" data-call="${open ? index : ""}" data-failed-call="${c.call}" style="left:${x(c.at)}%"></div>`;
  });
  for (const [a, b] of gaps) main.html += `<div class="pk-gap" style="left:${x(a)}%;width:3%">${span(b - a)}</div>`;
  if (!open && s.seen && s.seen < s.turns.length) {
    const lastSeen = s.turns[s.seen - 1];
    if (lastSeen) main.html += `<div class="pk-seen" style="left:${x(end(lastSeen.ended_at))}%"></div>`;
  }
  const more = agents.length - shownAgents.length;

  // The moment's time, for the playhead.
  const call = open && st.call !== null ? calls[st.call] : null;
  const at = st.follow ? to : call ? call.at : end(cur.ended_at);

  // Head: ‹ where › · breadcrumb · Now. A call: what it was, and a failure's last lines.
  const where = st.follow ? `now` : call ? `call ${(st.call ?? 0) + 1}/${calls.length}` : `turn ${st.turn + 1}/${s.turns.length}`;
  const running = s.turns.at(-1)?.ended_at === null;
  let callLine = "";
  if (call) {
    const what = (call.command ?? call.file ?? "").split("\n")[0] ?? "";
    const who = call.agent ? s.agents.find((a) => a.id === call.agent)?.name ?? "subagent" : "";
    callLine = `<div class="pk-call"><span class="pk-tool">${esc(call.tool)}</span> <span class="pk-what">${esc(what)}</span> <span class="pk-k">${hhmm(call.at)}${call.ms ? ` · ${Math.round(call.ms / 1000)}s` : ""}${who ? ` · ${esc(who)}` : ""}</span>${call.failed ? ' <span class="pk-x">✗</span>' : ""}</div>`;
    if (call.failed) {
      const key = `${s.id} ${call.call}`;
      if (!outputs.has(key)) {
        outputs.set(key, null);
        invoke("check_output", { session: s.id, agent: call.agent, call: call.call })
          .then((out) => {
            outputs.set(key, out);
            draw();
          })
          .catch(() => undefined);
      }
      const out = outputs.get(key);
      const lines = (out?.tail ?? "").split("\n").filter((l) => l.trim());
      if (lines.length) {
        callLine += `<pre class="pk-out">${esc(lines.slice(-2).join("\n"))}</pre>`;
        if (lines.length > 2) callLine += `<details class="pk-full"><summary>full output</summary><pre class="pk-out">${esc(lines.join("\n"))}</pre></details>`;
      }
    }
  }
  const crumb = open ? `<button type="button" class="pk-crumb" data-act="close">Session</button> › ${esc(input.read(st.turn).headline ?? cur.prompt.split("\n")[0] ?? "")}` : "";
  strip.innerHTML = `<div class="pk-head">
      <button type="button" class="pk-btn" data-act="prev" aria-label="Back">‹</button><span class="pk-where">${where}</span><button type="button" class="pk-btn" data-act="next" aria-label="Forward">›</button>
      <span class="pk-crumbs">${crumb}</span>
      ${!st.follow && running ? '<button type="button" class="pk-btn" data-act="now"><span class="pk-dot"></span>Now</button>' : ""}
    </div>${callLine}
    <div class="pk-lanes" style="grid-template-rows:repeat(${lanes.length + (more ? 1 : 0)}, 16px) 12px">
      ${lanes.map((l, i) => `<div class="pk-name" style="grid-row:${i + 1}">${esc(l.name)}</div><div class="pk-lane" style="grid-row:${i + 1}">${l.html}</div>`).join("")}
      ${more ? `<div class="pk-name" style="grid-row:${lanes.length + 1}">+${more}</div>` : ""}
      <div class="pk-axis" style="grid-row:${lanes.length + (more ? 2 : 1)}"><span style="left:0">${hhmm(from)}</span><span style="left:100%;transform:translateX(-100%)">${st.follow || !open ? "now" : hhmm(to)}</span></div>
      <div class="pk-play" style="grid-row:1 / ${lanes.length + 1};"><i style="left:${x(at)}%"></i></div>
    </div>`;

  strip.onclick = (event) => {
    const el = (event.target as HTMLElement).closest<HTMLElement>("[data-act],[data-turn]");
    if (!el || !st || !input) return;
    const act = el.dataset.act;
    if (act === "prev") return step(-1);
    if (act === "next") return step(1);
    if (act === "now") return toNow();
    if (act === "close") return pick(st.turn, null);
    const turn = el.dataset.turn ? Number(el.dataset.turn) : null;
    if (turn === null || Number.isNaN(turn)) return;
    if (el.dataset.call) return pick(turn, Number(el.dataset.call));
    if (el.dataset.failedCall) {
      const index = callsOf(input.session, turn).findIndex((c) => c.call === el.dataset.failedCall);
      return pick(turn, index >= 0 ? index : null);
    }
    if (!st.follow && st.turn === turn && st.call === null && callsOf(input.session, turn).length) return pick(turn, 0);
    pick(turn, null);
  };
}

const span = (ms: number) => { const m = Math.round(ms / 60_000); return m < 60 ? `${m}m` : m < 48 * 60 ? `${Math.round(m / 60)}h` : `${Math.round(m / 1440)}d`; };
const esc = (words: string) => words.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c] ?? c);
