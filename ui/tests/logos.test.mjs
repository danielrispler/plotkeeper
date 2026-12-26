// Agent logos (#158): one pure function maps a session to its logo, and the rows that show it. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { styles } from "./css.mjs";
import { fakeDocument } from "./dom.mjs";

const { agentColours, logoKey, logo } = await import("../../dist/logos.js");
const { row, strip: stripOf, projectHead, agentRow } = await import("../../dist/list.js");
const { rowMark } = await import("../../dist/list-model.js");
// The document is set after the import: times.ts starts a timer when one exists at load.
globalThis.document = fakeDocument({ visibilityState: "hidden" });
const make = (tag) => document.createElement(tag);

const base = /** @type {import("../../dist/types.js").Session} */ ({ id: "s", name: null, prompt_name: null, folder_name: "p", state: "idle", line: "", questions: [], unseen: false, landed: false });
const caps = (agent) => /** @type {import("../../dist/types.js").Capabilities} */ ({ agent, context: agent === "claude", transcript_model: agent === "claude" });
const claude = /** @type {import("../../dist/types.js").Session} */ ({ ...base, capabilities: caps("claude"), identity: { issue: null, name: "p" }, transcript: { context: { tokens: 9000 } } });
const agy = /** @type {import("../../dist/types.js").Session} */ ({ ...base, capabilities: caps("agy"), identity: { issue: null, name: "p" }, transcript: { context: null } });
const codex = /** @type {import("../../dist/types.js").Session} */ ({ ...base, capabilities: caps("codex"), identity: { issue: null, name: "p" }, transcript: { context: null } });

test("a session's logo follows its adapter's agent", () => {
  assert.equal(logoKey(claude), "claude");
  assert.equal(logoKey(agy), "agy");
  // Only the agent `codex` is Codex's: a longer name is not.
  assert.equal(logoKey("codex-fork"), "generic");
  // An agent alone, as the usage glance asks.
  assert.equal(logoKey({ agent: "claude" }), "claude");
  assert.equal(logoKey({ agent: "codex" }), "codex");
});

test("an agent the page does not know by name wears the generic logo, drawn with its title", () => {
  const newagent = { ...claude, capabilities: /** @type {import("../../dist/types.js").Capabilities} */ ({ agent: "newagent", context: true, transcript_model: true }) };
  assert.equal(logoKey(newagent), "generic");
  assert.equal(logoKey("newagent"), "generic");
  const drawn = logoOf(row(newagent, new Map()));
  assert.equal(drawn.getAttribute("data-logo"), "generic");
  assert.ok(drawn.getAttribute("aria-label").length > 0);
  assert.match(drawn.innerHTML, /<path d="[^"]+"/);
});

// `node` is the stand-in DOM's, which the page types as an `HTMLElement`.
// A session with only the fields the rail's header reads; the rest of the page is not drawn.
const partial = (/** @type {object} */ fields) => /** @type {import("../../dist/types.js").Session} */ (/** @type {unknown} */ (fields));

const logoOf = (/** @type {any} */ node) => node.find("span").find((s) => s.className === "logo");

test("a recorded Codex session wears Codex's logo, titled by its name (#359)", () => {
  assert.equal(logoKey(codex), "codex");
  const drawn = logoOf(row(codex, new Map()));
  assert.equal(drawn.getAttribute("data-logo"), "codex");
  // Its row's title is the note on what it reports; the mark's own title names Codex.
  assert.match(drawn.getAttribute("aria-label"), /no context size/);
  assert.equal(logo("codex").getAttribute("aria-label"), "Codex");
});

test("a recorded Qwen Code session wears Qwen's logo, titled by its name (#360)", () => {
  const qwen = /** @type {import("../../dist/types.js").Session} */ ({ ...base, capabilities: caps("qwen"), identity: { issue: null, name: "p" }, transcript: { context: null } });
  assert.equal(logoKey(qwen), "qwen");
  const drawn = logoOf(row(qwen, new Map()));
  assert.equal(drawn.getAttribute("data-logo"), "qwen");
  assert.match(drawn.getAttribute("aria-label"), /no context size/);
  assert.equal(logo("qwen").getAttribute("aria-label"), "Qwen Code");
});

test("a recorded OpenCode, Copilot, Cline or Antigravity session wears its agent's logo, and the page names the agent (#370, #361, #371, #1673)", async () => {
  const { agentNames } = await import("../../dist/capabilities.js");
  for (const [agent, title, name] of [
    ["opencode", "OpenCode", "OpenCode"],
    ["copilot", "GitHub Copilot", "Copilot"],
    ["cline", "Cline", "Cline"],
    ["agy", "Antigravity: followed by what it reports", "Antigravity"],
  ]) {
    const session = /** @type {import("../../dist/types.js").Session} */ ({ ...base, capabilities: caps(agent), identity: { issue: null, name: "p" }, transcript: { context: null } });
    assert.equal(logoKey(session), agent);
    assert.equal(logoOf(row(session, new Map())).getAttribute("data-logo"), agent);
    assert.equal(logo(agent).getAttribute("aria-label"), title);
    assert.equal(agentNames[agent], name);
  }
});

test("a session row in the list and History shows the logo before its name; an agy row no longer shows \"agy\"", () => {
  const drawn = row(claude, new Map());
  const first = drawn.childNodes[0];
  assert.equal(first.childNodes[0], logoOf(drawn));
  assert.equal(logoOf(drawn).getAttribute("data-logo"), "claude");
  const agyRow = /** @type {any} */ (row(agy, new Map()));
  assert.equal(logoOf(agyRow).getAttribute("data-logo"), "agy");
  assert.match(logoOf(agyRow).getAttribute("aria-label"), /no context size/);
  assert.equal(agyRow.text.includes("agy"), false);
  assert.equal(rowMark(agy), "");
  assert.equal(rowMark(claude), "9k");
});

test("the strip, the project header's rollup and a subagent row draw no logo", () => {
  const withLogos = (/** @type {any} */ node) => node.find("span").filter((s) => s.className === "logo");
  /** @type {import("../../dist/types.js").Session[]} */
  const sessions = [{ ...claude, state: "running" }, { ...agy, id: "g", state: "needs_you" }, { ...codex, id: "c", state: "running" }];
  const strip = stripOf(sessions);
  assert.ok(strip.length > 1);
  for (const button of strip) assert.equal(withLogos(button).length, 0);
  // Its rows do: the same sessions drawn as rows show a logo each.
  for (const s of sessions) assert.equal(withLogos(row(s, new Map())).length, 1);
  const head = /** @type {any} */ (projectHead(/** @type {import("../../dist/projects.js").ProjectGroup<import("../../dist/types.js").Session>} */ (/** @type {unknown} */ ({ key: "/w/p", name: "p", project: true, rollup: "running", states: [] }))));
  assert.equal(withLogos(head).length, 0);
  assert.ok(head.find("span").some((s) => s.dataset?.glyph === "spinner"));
  const worker = /** @type {import("../../dist/types.js").Subagent} */ ({ id: "a1", parent: "session", kind: "worker", name: "Review", asked: null, agent_type: null, status: "running", started_at: 1, ended_at: null, last_step: null, step_span: null });
  const drawnAgent = /** @type {any} */ (agentRow({ ...claude, agents: [worker], asker: null }, new Map(), worker, 1));
  assert.equal(withLogos(drawnAgent).length, 0);
  assert.ok(drawnAgent.find("span").length > 0);
});

test("each agent's logo reads on its disc and on the dark one, and none has the Needs-you colour (#1561)", () => {
  const tokens = readFileSync(new URL("../tokens.css", import.meta.url), "utf8");
  const value = (name) => tokens.match(new RegExp(`${name}: (#[0-9a-f]{6});`))?.[1] ?? assert.fail(`no colour ${name}`);
  const light = (hex) => {
    const [r, g, b] = [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05;
  };
  const contrast = (a, b) => Math.max(light(a), light(b)) / Math.min(light(a), light(b));
  assert.equal(contrast("#000000", "#ffffff").toFixed(1), "21.0");
  assert.equal(value("--needs-you"), "#ffc53d");
  for (const [agent, disc] of [
    ["claude", "#e07b56"], ["codex", "#5fdcb8"], ["agy", "#6aa5ff"], ["cline", "#4fc3e0"], ["copilot", "#b78cff"],
    ["qwen", "#f08cc8"], ["opencode", "#9fc46a"], ["cursor", "#d6d3cb"], ["generic", "#a8a6a0"], ["newagent", "#a8a6a0"],
  ]) {
    const colours = agentColours(logoKey(agent)), of = (part) => value(colours[part].match(/^var\((--[a-z-]+)\)$/)[1]);
    assert.equal(of("disc"), disc, agent);
    assert.notEqual(of("disc"), "#ffc53d", agent);
    const reads = (words, ratio) => assert.ok(ratio >= 4.5, `${agent}: ${words} is ${ratio.toFixed(2)}:1`);
    reads("its dark logo on its disc", contrast(of("logo"), of("disc")));
    reads("its coloured logo on the dark disc", contrast(of("disc"), value("--agent-dark-disc")));
  }
});

test("the logo is drawn in the muted text colour", () => {
  const css = styles();
  const rules = [...css.matchAll(/([^{}]+)\{([^}]*)\}/g)].filter(([, selector]) => /\.logo/.test(selector));
  assert.ok(rules.length > 0);
  assert.match(rules[0][2], /color: var\(--muted\)/);
});

test("the rail header shows the logo, titled with the model line", async () => {
  const { showView } = await import("../../dist/story.js");
  const els = new Map();
  const get = (id) => els.get(id) ?? els.set(id, make("div")).get(id);
  globalThis.document = { ...globalThis.document, getElementById: get };
  const session = partial({ ...claude, transcript: { ...claude.transcript, model: "claude-opus-5-5" }, permission_mode: null, work: {}, agents: [], turns: [], checks: [], cleared: [], prompts: [], model: null });
  try {
    showView({ session, agent: null });
  } catch {
    // The rest of the rail needs more of a page than the stand-in has; the header is drawn first.
  }
  const mark = get("mark");
  assert.equal(mark.childNodes.length, 1, "the header draws its logo");
  assert.equal(mark.childNodes[0].getAttribute("data-logo"), "claude");
  assert.equal(mark.childNodes[0].getAttribute("aria-label"), "Claude · Opus 5.5");
});

test("the rail header's logo for agy keeps the note that it has no context size, after the model line", async () => {
  const { showView } = await import("../../dist/story.js");
  const els = new Map();
  const get = (id) => els.get(id) ?? els.set(id, make("div")).get(id);
  globalThis.document = { ...globalThis.document, getElementById: get };
  const session = partial({ ...agy, transcript: agy.transcript, permission_mode: null, work: {}, agents: [], turns: [], checks: [], cleared: [], prompts: [], model: "gemini-3-flash" });
  try {
    showView({ session, agent: null });
  } catch {
    // The rest of the rail needs more of a page than the stand-in has; the header is drawn first.
  }
  const title = get("mark").childNodes[0].getAttribute("aria-label");
  assert.match(title, /no context size/);
  assert.ok(title.length > "no context size".length);
});

const railOf = (session, agent = null) => {
  const els = new Map();
  const get = (id) => els.get(id) ?? els.set(id, make("div")).get(id);
  globalThis.document = { ...globalThis.document, getElementById: get };
  const full = partial({ permission_mode: null, work: {}, agents: [], turns: [], checks: [], cleared: [], prompts: [], model: null, ...session });
  return import("../../dist/story.js").then(({ showView }) => {
    showView({ session: full, agent });
    return get;
  });
};

test("the no-context note follows the session's capabilities, not the agent's name", async () => {
  const other = { ...agy, capabilities: /** @type {import("../../dist/types.js").Capabilities} */ ({ agent: "newagent", context: false }), model: null };
  const get = await railOf(other);
  assert.match(get("mark").childNodes[0].getAttribute("aria-label"), /no context size/);
  assert.match(logoOf(row(other, new Map())).getAttribute("aria-label"), /no context size/);
  const noNote = await railOf({ ...agy, capabilities: /** @type {import("../../dist/types.js").Capabilities} */ ({ agent: "agy", context: true }) });
  assert.doesNotMatch(noNote("mark").childNodes[0].getAttribute("aria-label"), /no context size/);
  assert.doesNotMatch(logoOf(row({ ...agy, capabilities: /** @type {import("../../dist/types.js").Capabilities} */ ({ agent: "agy", context: true }) }, new Map())).getAttribute("aria-label"), /no context size/);
});

test("a selected subagent's rail logo carries no model line", async () => {
  const worker = /** @type {import("../../dist/types.js").Subagent} */ ({ id: "a1", parent: "session", kind: "worker", name: "Review", asked: null, agent_type: null, status: "running", started_at: 1, ended_at: null, last_step: null, step_span: null });
  const session = /** @type {import("../../dist/types.js").Session} */ ({ ...claude, transcript: { ...claude.transcript, model: "claude-opus-5-5" }, agents: [worker] });
  const get = await railOf(session, "a1");
  assert.doesNotMatch(get("mark").childNodes[0].getAttribute("aria-label"), /Opus/);
});

test("the rail's #detail has no title when the step has no detail", async () => {
  const get = await railOf({ ...claude, transcript: { ...claude.transcript, model: "claude-opus-5-5" } });
  assert.notEqual(get("detail").title, "");
});

test("a recorded Cursor session wears Cursor's logo, titled by its name (#362)", () => {
  const cursor = /** @type {import("../../dist/types.js").Session} */ ({ ...base, capabilities: caps("cursor"), identity: { issue: null, name: "p" }, transcript: { context: null } });
  assert.equal(logoKey(cursor), "cursor");
  const drawn = logoOf(row(cursor, new Map()));
  assert.equal(drawn.getAttribute("data-logo"), "cursor");
  assert.equal(logo("cursor").getAttribute("aria-label"), "Cursor");
});
