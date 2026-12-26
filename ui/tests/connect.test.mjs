// The line that says connecting worked and what makes the first agent show (spec #1548, "On the page"). Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";

const { otherAgent, connectLine, drawConnect } = await import("../../dist/connect.js");

// The `wired` reply's agents, connected at 1000; the server's words are its own tests' (`server/src/install.rs`).
const names = { claude: "Claude Code", agy: "Antigravity CLI", opencode: "OpenCode", cursor: "Cursor", codex: "Codex", copilot: "Copilot", cline: "Cline", qwen: "Qwen Code" };
const agent = (id, connected_at = 1000) => ({ id, name: names[id], connected_at, next: `${id} first\n${id} second`, step: ["codex", "copilot", "cline", "qwen"].includes(id), tried: id !== "cursor" });
// A session of `id` that started, last got a prompt and last had an event then; an ended one's last event is its end.
const session = (id, started_at, prompted = started_at, last_event_at = prompted, state = "running") =>
  /** @type {any} */ ({ capabilities: { agent: id }, started_at, turn_span: prompted ? { start: prompted, end: null } : null, last_event_at, state });

const ready = (where) => `Connected. Send your next prompt in ${where} to see it in the session list`;
// Each case: the connected agents, the sessions, what the browser kept, then the closed line (null for none), the rows' agents, and the
// keys newly kept as appeared.
/** @type {[string, { agents?: string[], sessions?: any[], kept?: Record<string, string>, at?: Record<string, number> }, string | null, string[], string[]][]} */
const cases = [
  ["nothing connected, or no connected_at (the reply leaves such an agent out)", { sessions: [session("claude", 2000)] }, null, [], []],
  ["one waiting", { agents: ["claude"] }, ready("Claude Code"), ["claude"], []],
  ["two", { agents: ["claude", "agy"] }, ready("Claude Code or Antigravity CLI"), ["claude", "agy"], []],
  ["three", { agents: ["claude", "agy", "cursor"] }, ready("one of your agents"), ["claude", "agy", "cursor"], []],
  ["Codex alone", { agents: ["codex"] }, "One step left. Trust plotkeeper's hooks in Codex: `/fork`, then `/hooks`", ["codex"], []],
  ["Copilot alone", { agents: ["copilot"] }, "One step left. Open Copilot sessions need `/new`", ["copilot"], []],
  ["Cline alone", { agents: ["cline"] }, "One step left. Open Cline sessions need `/new`", ["cline"], []],
  ["Qwen Code alone", { agents: ["qwen"] }, "One step left. Open Qwen Code sessions need `/reload-plugins`", ["qwen"], []],
  ["Claude Code with Codex", { agents: ["claude", "codex"] }, `${ready("Claude Code")}. Codex needs one step`, ["claude", "codex"], []],
  ["one ready, two with a step", { agents: ["claude", "codex", "copilot"] }, `${ready("Claude Code")}. Codex and Copilot each need a step`, ["claude", "codex", "copilot"], []],
  ["two with a step", { agents: ["codex", "copilot"] }, "One step left. Codex and Copilot each need a step", ["codex", "copilot"], []],
  ["three with a step", { agents: ["codex", "copilot", "cline"] }, "One step left. Codex, Copilot and Cline each need a step", ["codex", "copilot", "cline"], []],
  ["one appeared, and the ready ones leave with it", { agents: ["claude", "agy"], sessions: [session("claude", 1000)] }, null, [], ["claude@1000", "agy@1000"]],
  ["one appeared with Codex waiting", { agents: ["claude", "codex"], sessions: [session("claude", 2000)] }, "One step left. Trust plotkeeper's hooks in Codex: `/fork`, then `/hooks`", ["codex"], ["claude@1000"]],
  ["Codex appeared first, and Claude Code leaves with it", { agents: ["claude", "codex"], sessions: [session("codex", 2000)] }, null, [], ["claude@1000", "codex@1000"]],
  ["dismissed", { agents: ["codex"], kept: { "codex@1000": "dismissed" } }, null, [], []],
  ["one dismissed, the other still waits, as none has appeared", { agents: ["claude", "agy"], kept: { "claude@1000": "dismissed" } }, ready("Antigravity CLI"), ["agy"], []],
  ["one appeared after its row was dismissed", { agents: ["claude", "agy"], sessions: [session("claude", 2000)], kept: { "claude@1000": "dismissed" } }, null, [], ["claude@1000", "agy@1000"]],
  ["hidden after appearing", { agents: ["claude"], kept: { "claude@1000": "appeared" } }, null, [], []],
  ["connected anew", { agents: ["claude"], at: { claude: 3000 }, sessions: [session("claude", 2000)], kept: { "claude@1000": "appeared" } }, ready("Claude Code"), ["claude"], []],
  ["an old event before connected_at", { agents: ["claude"], sessions: [session("claude", 999)] }, ready("Claude Code"), ["claude"], []],
  ["an old session ends after connected_at", { agents: ["claude"], sessions: [session("claude", 500, 600, 2000, "ended")] }, ready("Claude Code"), ["claude"], []],
  ["a session of which only the end was recorded", { agents: ["claude"], sessions: [session("claude", 2000, 0, 2000, "ended")] }, ready("Claude Code"), ["claude"], []],
  ["one appeared by a prompt in an old session", { agents: ["claude"], sessions: [session("claude", 500, 1000, 2000)] }, null, [], ["claude@1000"]],
  ["one appeared by a session that started and ended with no prompt", { agents: ["claude"], sessions: [session("claude", 1000, 0, 2000, "ended")] }, null, [], ["claude@1000"]],
  ["one appeared by a session that started and has no prompt yet", { agents: ["claude"], sessions: [session("claude", 1000, 0, 1000)] }, null, [], ["claude@1000"]],
  ["Codex's hooks changed by an upgrade, after both had appeared", { agents: ["claude", "codex"], at: { codex: 3000 }, sessions: [session("codex", 2000)], kept: { "claude@1000": "appeared", "codex@1000": "appeared" } }, "One step left. Trust plotkeeper's hooks in Codex: `/fork`, then `/hooks`", ["codex"], []],
  ["one appeared, and an agent is connected after it", { agents: ["claude", "opencode"], at: { opencode: 3000 }, sessions: [session("claude", 2000)], kept: { "claude@1000": "appeared" } }, ready("OpenCode"), ["opencode"], []],
  ["one appeared, and another is connected anew", { agents: ["claude", "codex"], at: { claude: 3000 }, sessions: [session("claude", 2000), session("codex", 2000)], kept: { "claude@1000": "appeared", "codex@1000": "appeared" } }, ready("Claude Code"), ["claude"], []],
  ["one appeared, and its next prompt takes the agent connected after it along", { agents: ["claude", "opencode"], at: { opencode: 3000 }, sessions: [session("claude", 2000, 3000)], kept: { "claude@1000": "appeared" } }, null, [], ["opencode@3000"]],
  ["a session of an agent that is not connected takes none along", { agents: ["claude"], sessions: [session("agy", 2000)] }, ready("Claude Code"), ["claude"], []],
];

test("the line follows the agents that wait", () => {
  for (const [name, { agents = [], sessions = [], kept = {}, at = {} }, words, rows, appeared] of cases) {
    const now = connectLine(agents.map((id) => agent(id, at[id])), sessions, (key) => kept[key] ?? null);
    assert.equal(now.line && `${now.line.lead} ${now.line.words}`, words, name);
    assert.deepEqual(now.line?.rows.map((row) => row.key.split("@")[0]) ?? [], rows, name);
    assert.deepEqual(now.appeared, appeared, name);
    // The more noticeable look lasts until any agent has appeared.
    if (now.line) assert.equal(now.line.fresh, !/^one appeared|^Codex's hooks changed/.test(name), name);
  }
});

test("a row says its agent's step, when it shows on the map, and what only the page adds for Claude Code and Codex", () => {
  const shows = "It shows on the map when it first reads a file.";
  const rows = connectLine([agent("claude"), agent("codex"), agent("agy")], [], () => null).line.rows;
  assert.deepEqual(rows.map(({ name, lines }) => [name, ...lines]), [
    ["Claude Code", "claude first", "claude second", shows, "Nothing after a prompt? Run /reload-plugins in that session."],
    ["Codex", "codex first", "codex second", shows, "Codex counts new hooks: with exactly 8, all of them are plotkeeper's; with more, some are not."],
    ["Antigravity CLI", "agy first", "agy second", shows],
  ]);
});

// A page with the line in it, whose browser keeps what `storage` does.
function page(storage) {
  tauri([]);
  globalThis.localStorage = /** @type {any} */ (storage);
  const at = Object.fromEntries(["map", "map-connect", "map-connect-line", "map-connect-rows", "map-connect-status", "hints"].map((id) => [id, new Live("div")]));
  at["map-connect"].append(at["map-connect-line"], at["map-connect-rows"]);
  at.map.append(at["map-connect"], at["map-connect-status"]);
  connect(at.map);
  globalThis.document = fakeDocument({ getElementById: (id) => at[id] ?? null }, Live);
  const line = at["map-connect"];
  const dismissers = () => line.querySelectorAll("button");
  const names = () => dismissers().map((button) => button.getAttribute("aria-label"));
  return { at, line, status: at["map-connect-status"], dismissers, names };
}

test("the open line and the focus in it stay while sessions change, and the last row going moves the focus to the map", () => {
  const store = new Map();
  const { at, line, status, dismissers, names } = page({ getItem: (key) => store.get(key) ?? null, setItem: (key, value) => store.set(key, value) });

  drawConnect({ agents: ["claude", "codex", "copilot"].map((id) => agent(id)) });
  assert.equal(status.textContent, "", "nothing is said before the sessions are read");
  drawConnect({ sessions: [] });
  assert.equal(line.hidden, false);
  assert.equal(status.textContent, `${ready("Claude Code")}. Codex and Copilot each need a step`);
  assert.deepEqual(names(), ["Dismiss Claude Code", "Dismiss Codex", "Dismiss Copilot"]);

  line.open = true;
  const codex = dismissers()[1];
  codex.focus();
  drawConnect({ sessions: [session("claude", 2000)] });
  assert.deepEqual(names(), ["Dismiss Codex", "Dismiss Copilot"]);
  assert.equal(line.open, true);
  assert.equal(document.activeElement, codex);

  // The row in focus goes: the focus stays in the line, on what opens it.
  codex.click();
  assert.deepEqual(names(), ["Dismiss Copilot"]);
  assert.equal(document.activeElement, at["map-connect-line"]);
  assert.equal(status.textContent, "One step left. Open Copilot sessions need /new");

  dismissers()[0].focus();
  drawConnect({ sessions: [session("copilot", 2000)] });
  assert.equal(line.hidden, true);
  assert.equal(status.textContent, "");
  assert.equal(document.activeElement, at.map);
  // Hidden sessions bring no row back.
  drawConnect({ sessions: [] });
  assert.equal(line.hidden, true);
  assert.equal(line.open, false, "the next agent's line starts closed");
  assert.deepEqual([...store], [["connect:claude@1000", "appeared"], ["connect:codex@1000", "dismissed"], ["connect:copilot@1000", "appeared"]]);
});

test("with storage refused, what is dismissed stays gone while the page is open", () => {
  const refuse = () => {
    throw new Error("refused");
  };
  const { line, dismissers, names } = page({ getItem: refuse, setItem: refuse });
  drawConnect({ agents: [agent("codex", 5000)], sessions: [] });
  assert.deepEqual(names(), ["Dismiss Codex"]);
  dismissers()[0].click();
  drawConnect({ sessions: [session("claude", 2000)] });
  assert.equal(line.hidden, true);
});

test("without Claude Code the legend draws the first other agent connected, else the first listed session's (#1673)", () => {
  page({ getItem: () => null, setItem() {} });
  for (const [agents, sessions, want] of /** @type {[any[], any[], string | null][]} */ ([
    [[agent("codex"), agent("agy")], [session("agy", 2000)], "codex"],
    [[], [session("agy", 2000)], "agy"],
    // Claude Code connected once, its program gone since.
    [[agent("claude"), agent("codex")], [session("claude", 2000)], "codex"],
    [[], [session("claude", 2000), session("agy", 2000)], "agy"],
    [[agent("claude")], [session("claude", 2000)], null],
    [[], [], null],
  ])) {
    drawConnect({ agents, sessions });
    assert.equal(otherAgent(), want);
  }
});
