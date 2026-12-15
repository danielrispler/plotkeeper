// Errors in the notice line (danielrispler/plotkeeper#191): one line per distinct message, a dismiss, and the settings errors beside them. Run: `npm test`.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";

const line = { textContent: "", hidden: true };
const connection = { textContent: "" };
let present = true;
// The stand-in page: the notice line alone, and a log that keeps its lines.
globalThis.document = /** @type {any} */ ({ getElementById: (id) => (id === "connection" ? connection : present ? line : null) });
const logged = [];
globalThis.window = /** @type {any} */ ({ __TAURI__: { log: { warn: async (m) => logged.push(["warn", m]), error: async (m) => logged.push(["error", m]) } } });
const { notRecording, showError, dismissNotice, dropUnreachable, setSettingsErrors, showNotice } = await import("../../dist/notice.js");
const { failure, logLine } = await import("../../dist/dom.js");
// What the page does with a `server-error` event (`main.ts`), whose payload is the error's message.
const serverError = showError;
const lines = () => line.textContent.split("\n").filter(Boolean);

beforeEach(() => {
  dismissNotice();
  line.textContent = "";
  line.hidden = true;
  connection.textContent = "";
});

test("a server error shows in the notice line", () => {
  assert.equal(line.hidden, true);
  serverError("cards did not save");
  assert.deepEqual(lines(), ["cards did not save"]);
  assert.equal(line.hidden, false);
});

test("an error-level failure from the UI helper shows, and a warn-level one does not", () => {
  failure("sounds")(new Error("no sound"));
  assert.equal(line.hidden, true);
  failure("delete_session", "error")(new Error("gone"));
  assert.deepEqual(lines(), ["delete_session: gone"]);
});

test("the same message from the server shows once, beside the UI's own error", () => {
  serverError("cards did not save");
  serverError("cards did not save");
  logLine("error", "delete_session: gone");
  assert.deepEqual(lines(), ["cards did not save", "delete_session: gone"]);
});

test("a message of several lines, as git's stderr is, shows as one line, once, and a dismiss removes it", () => {
  serverError("branch kept:\nhint: it is not merged\n");
  serverError("branch kept:\nhint: it is not merged\n");
  assert.deepEqual(lines(), ["branch kept: hint: it is not merged"]);
  dismissNotice();
  assert.deepEqual(lines(), []);
  assert.equal(line.hidden, true);
});

test("dismissing hides the line and clears its errors, and a later error shows it again", () => {
  serverError("cards did not save");
  dismissNotice();
  assert.equal(line.hidden, true);
  assert.deepEqual(lines(), []);
  serverError("cards did not save");
  assert.equal(line.hidden, false);
  assert.deepEqual(lines(), ["cards did not save"]);
});

test("settings errors share the line with errors, and clearing them keeps the errors", () => {
  line.textContent = "Claude Code 3 changed.";
  line.hidden = false;
  setSettingsErrors(["settings.json: bad"]);
  serverError("cards did not save");
  assert.deepEqual(lines(), ["Claude Code 3 changed.", "settings.json: bad", "cards did not save"]);
  setSettingsErrors([]);
  assert.deepEqual(lines(), ["Claude Code 3 changed.", "cards did not save"]);
  assert.equal(line.hidden, false);
});

test("clearing the settings errors hides a line that holds nothing else", () => {
  setSettingsErrors(["keymap.json: bad"]);
  assert.equal(line.hidden, false);
  setSettingsErrors([]);
  assert.equal(line.hidden, true);
});

test("dismissing removes the errors and keeps the version and writer notices beside them", () => {
  showNotice("Claude Code 3 changed.");
  line.textContent += "\nSummaries are off: no writer";
  serverError("cards did not save");
  dismissNotice();
  assert.deepEqual(lines(), ["Claude Code 3 changed.", "Summaries are off: no writer"]);
  assert.equal(line.hidden, false);
});

test("the version notice keeps the errors and settings lines shown beside it", () => {
  setSettingsErrors(["settings.json: bad"]);
  serverError("cards did not save");
  showNotice("Claude Code 3 changed.");
  assert.deepEqual(lines(), ["settings.json: bad", "cards did not save", "Claude Code 3 changed."]);
  assert.equal(line.hidden, false);
});

test("an error with no notice element in the page is still sent to the log, and nothing throws", () => {
  present = false;
  try {
    logged.length = 0;
    logLine("error", "delete_session: gone");
    assert.deepEqual(logged, [["error", "delete_session: gone"]]);
  } finally {
    present = true;
  }
});

test("an unreachable error draws nothing while the connection line shows, and draws without it; another error draws either way", () => {
  const unreachable = "select: plotkeeper is not reachable";
  connection.textContent = "Lost connection to plotkeeper — retrying";
  failure("select", "error")(new Error("plotkeeper is not reachable"));
  assert.deepEqual(lines(), []);
  assert.equal(line.hidden, true);
  assert.deepEqual(logged.at(-1), ["error", "select: plotkeeper is not reachable"]);
  failure("rename", "error")(new Error("not a session id"));
  assert.deepEqual(lines(), ["rename: not a session id"]);
  dismissNotice();
  connection.textContent = "";
  failure("select", "error")(new Error("plotkeeper is not reachable"));
  assert.deepEqual(lines(), [unreachable]);
  connection.textContent = "plotkeeper restarted — this tab is out of date";
  dismissNotice();
  serverError(unreachable);
  assert.deepEqual(lines(), []);
});

// An unreachable error drawn before the connection line showed is stale once the connection changes (#1046): the line says it, or
// plotkeeper is back. The page drops it whenever the stream's state changes (`main.ts`); the other lines stay.
test("a drawn unreachable error goes when the connection changes, and the other lines stay", () => {
  showNotice("Claude Code 3 changed.");
  serverError("rename: not a session id");
  serverError("select: plotkeeper is not reachable");
  dropUnreachable();
  assert.deepEqual(lines(), ["Claude Code 3 changed.", "rename: not a session id"]);
  assert.equal(line.hidden, false);
  dismissNotice();
  assert.deepEqual(lines(), ["Claude Code 3 changed."], "a dismiss still removes the error that stayed");
  line.textContent = "";
  serverError("select: plotkeeper is not reachable");
  dropUnreachable();
  assert.deepEqual(lines(), []);
  assert.equal(line.hidden, true, "a line left empty hides");
});

test("the recording status shows a Windows refusal for either wiring answer", () => {
  const blocked = "Windows could not start plotkeeper-answer.exe: Access is denied (os error 5)";
  for (const wired of [true, false]) {
    assert.equal(notRecording({ wired, blocked }), `Not recording: ${blocked}`);
    assert.equal(notRecording({ wired, blocked: null }), wired ? "" : "Not recording: no agent is wired. Run `plotkeeper install` in a terminal to wire them.");
  }
});
