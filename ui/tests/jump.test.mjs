// Jump (spec #873, ticket #880): the selected session's header has "Open in <app>" when its terminal's app is known and
// the page runs on macOS, drawn again as the terminal changes; pressing it asks the server's `jump`. Run: `npm test`.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";

mock.timers.enable({ apis: ["setInterval", "Date"], now: 1_800_000_000_000 });
const page = new Map();
globalThis.document = fakeDocument(
  { getElementById: (id) => page.get(id) ?? page.set(id, connect(document.createElement("div"))).get(id), body: { dataset: {} } },
  Live,
);
globalThis.marked = createRequire(import.meta.url)("marked");
const calls = [];
let refusal = null;
tauri(calls, (command) => {
  if (command === "jump" && refusal) throw new Error(refusal);
  return null;
});
// The page's window events: a saved settings or keymap file sends "settings".
/** @type {Record<string, () => void>} */
const windowListeners = {};
/** @type {any} */ (globalThis.window).addEventListener = (name, run) => (windowListeners[name] = run);
const { showView, startStory } = await import("../../dist/story.js");
const { jumpLabel, jumpToTerminal } = await import("../../dist/jump.js");
const { setSelection, setSettings, studio } = await import("../../dist/state.js");
const { reload } = await import("../../dist/settings.js");
startStory(() => {});

const NOW = 1_800_000_000_000;
const terminal = (fields) => ({ bundle: null, program: null, herdr: null, app: null, ...fields });
/** @returns {any} */
const sessionOf = (fields = {}) => ({
  id: "s1", capabilities: { agent: "claude", asks: true, replies: true, turn_trees: true, permission_mode: true }, model: null, cwd: "/w/p", folder_name: "p",
  name: "Story", prompt_name: null, resume_id: "r", permission_mode: null, cleared: [],
  landed: false, last_step: null, started_at: NOW - 3600e3, last_event_at: NOW, turn_span: null, step_span: null, state: "your_turn",
  agents: [], asker: null, prompts: [], turns: [], questions: [], blocked_commands: [], returned: null,
  transcript: { intention: null, steps_ago: 0, unavailable: null, responses: [], effort: null, context: null },
  identity: { issue: null, pr: null, name: "p" }, work: { kind: null, phases: [], agent_ms: 0, estimate: { range: null, depends_on_you: false } }, seen: 0, since_looked: { turns: 0 },
  terminal: null,
  ...fields,
});
const draw = (session) => {
  const selected = { session, agent: null };
  setSelection(selected);
  showView(selected);
};
const later = () => new Promise((done) => setImmediate(done));

test("the jump is named for the terminal's app, and there is none without an app or off macOS", () => {
  const rows = [
    [terminal({ bundle: "dev.herdr.app", program: "ghostty", herdr: "t10y", app: "Herdr" }), "mac", "Open in Herdr"],
    [terminal({ bundle: "com.mitchellh.ghostty", app: "Ghostty" }), "mac", "Open in Ghostty"],
    [terminal({ bundle: "com.microsoft.VSCode", program: "vscode", app: "VS Code" }), "mac", "Open in VS Code"],
    [terminal({ bundle: "com.jetbrains.intellij", app: "IntelliJ IDEA" }), "mac", "Open in IntelliJ IDEA"],
    [terminal({ program: "vscode" }), "mac", null],
    [null, "mac", null],
    [undefined, "mac", null],
    [terminal({ bundle: "dev.herdr.app", herdr: "t10y", app: "Herdr" }), "linux", null],
  ];
  for (const [given, on, want] of rows) assert.equal(jumpLabel(given, on), want, `${JSON.stringify(given)} on ${on}`);
});

test("the header's button appears, renames and goes as the session's terminal changes while the header is open", async () => {
  draw(sessionOf());
  const button = page.get("jump");
  assert.ok(button, "the header draws a jump button");
  assert.equal(button.hidden, true, "no terminal, no button");

  draw(sessionOf({ terminal: terminal({ bundle: "dev.herdr.app", herdr: "t10y", app: "Herdr" }) }));
  assert.equal(page.get("jump"), button, "the same node");
  assert.equal(button.hidden, false);
  assert.equal(button.textContent, "Open in HerdrJ", "its label, then its key");
  assert.equal(button.querySelector("kbd")?.textContent, "J");

  draw(sessionOf({ terminal: terminal({ bundle: "com.mitchellh.ghostty", app: "Ghostty" }) }));
  assert.equal(button.hidden, false);
  assert.equal(button.textContent, "Open in GhosttyJ");
  calls.length = 0;
  button.onclick();
  await later();
  assert.deepEqual(calls, [["jump", { session: "s1" }]]);

  // A keymap that binds the jump to G, read after the header was drawn (as on load) or edited: the button and its hint follow at once.
  const before = studio.files;
  const keymap = '[{ "bindings": { "g": "studio::JumpToTerminal" } }]';
  setSettings({ settings: null, keymap }, reload(before, { settings: null, keymap }));
  windowListeners.settings?.();
  assert.equal(button.textContent, "Open in GhosttyG", "the key the keymap binds now");
  // The stand-in header is a div, so its hint is named by data-hint.
  const named = button.getAttribute("interestfor") ?? button.getAttribute("data-hint");
  const jumpHint = [...page.get("hints").childNodes].find((node) => node.getAttribute?.("id") === named);
  assert.equal(jumpHint?.textContent, "Bring this session's terminal to the front (G)");
  setSettings({ settings: null, keymap: null }, before);
  windowListeners.settings?.();
  assert.equal(button.textContent, "Open in GhosttyJ");

  draw(sessionOf({ terminal: terminal({ program: "vscode" }) }));
  assert.equal(button.hidden, true, "an app it doesn't know has none");
  draw(sessionOf({ terminal: terminal({ bundle: "dev.herdr.app", herdr: "t10y", app: "Herdr" }) }));
  showView(null);
  assert.equal(button.hidden, true, "no session selected, no button");
});

test("the jump key asks for the selected session's jump and says a refusal in the reply toast; with no jump it does nothing", async () => {
  const herdr = terminal({ bundle: "dev.herdr.app", herdr: "t10y", app: "Herdr" });
  const rows = [
    { name: "a jump that fails says why", session: sessionOf({ terminal: herdr }), fails: "Herdr isn't running", want: [["jump", { session: "s1" }]] },
    { name: "a terminal with no app has no jump", session: sessionOf({ terminal: terminal({ program: "vscode" }) }), want: [] },
    { name: "no session selected", session: null, want: [] },
  ];
  for (const { name, session, fails = null, want } of rows) {
    if (session) draw(session);
    else setSelection(null);
    refusal = fails;
    calls.length = 0;
    jumpToTerminal();
    await later();
    refusal = null;
    assert.deepEqual(calls.filter(([command]) => command === "jump"), want, name);
    if (fails) {
      assert.match(page.get("reply-toast").textContent, new RegExp(fails), name);
      assert.equal(page.get("reply-toast").hidden, false, name);
    }
  }
});
