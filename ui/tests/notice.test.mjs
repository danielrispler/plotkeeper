import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { Live, fakeDocument } from "./dom.mjs";

const elements = new Map();
const get = (id) => {
  if (!elements.has(id)) elements.set(id, Object.assign(new Live("div"), { id, hidden: true }));
  return elements.get(id);
};
const connection = get("connection");
let present = true;
globalThis.document = fakeDocument({
  getElementById: (id) => present ? get(id) : null,
}, Live);
const logged = [];
globalThis.window = /** @type {any} */ ({ __TAURI__: { log: { warn: async (m) => logged.push(["warn", m]), error: async (m) => logged.push(["error", m]) } } });
const { notRecording, showError, dropUnreachable, setSettingsErrors, showNotice, showServerError } = await import("../../dist/notice.js");
const { failure, logLine } = await import("../../dist/dom.js");
const reply = get("reply-toast");
const words = (toast) => toast.querySelector("p")?.textContent ?? "";
const dismiss = (toast) => toast.querySelector('[aria-label="Dismiss"]')?.click();

beforeEach(() => {
  dismiss(reply);
  setSettingsErrors([]);
  connection.textContent = "";
});

test("server errors show one summary and keep the original text under Details", () => {
  const toast = get("server-toast");
  for (const [save, summary] of /** @type {const} */ ([
    [true, "plotkeeper could not save some data. Check disk space and folder permissions."],
    [false, "Something went wrong in plotkeeper."],
  ])) {
    const error = { message: "store: <unavailable>\nhint: try again", save };
    showServerError(error);
    assert.equal(toast.popoverOpen, true);
    assert.equal(words(toast), summary);
    const details = toast.querySelector("details");
    assert.equal(details?.querySelector("summary")?.textContent, "Details");
    assert.equal(details?.querySelector("pre")?.textContent, error.message);
    assert.equal(details?.hasAttribute("open"), false);
    details?.setAttribute("open", "");
    showServerError(error);
    assert.deepEqual(toast.querySelectorAll("details"), [details]);
    assert.equal(details?.hasAttribute("open"), true);
    dismiss(toast);
    assert.equal(toast.popoverOpen, false);
  }
});

test("an error-level failure from the UI helper shows, and a warn-level one does not", () => {
  failure("sounds")(new Error("no sound"));
  assert.equal(reply.popoverOpen, false);
  failure("delete_session", "error")(new Error("gone"));
  assert.equal(reply.popoverOpen, true);
  assert.equal(words(reply), "delete_session: gone");
  logLine("error", "delete_session: gone");
  showNotice("Review PR opened.");
  assert.equal(words(reply), "delete_session: gone\nReview PR opened.");
  dismiss(reply);
  assert.equal(reply.popoverOpen, false);
  logLine("error", "delete_session: gone");
  assert.equal(reply.popoverOpen, true);
  assert.equal(words(reply), "delete_session: gone");
});

test("settings and keymap errors show on the main page in their original words", () => {
  const toast = get("settings-toast");
  showNotice("Review PR opened.");
  for (const messages of [["settings.json: bad"], ["keymap.json: bad"], ["settings.json: bad", "keymap.json: bad"]]) {
    setSettingsErrors(messages);
    assert.equal(toast.popoverOpen, true);
    assert.equal(words(toast), messages.join("\n"));
  }
  setSettingsErrors([]);
  assert.equal(toast.popoverOpen, false);
  assert.equal(words(reply), "Review PR opened.");
});

test("an error with no toast in the page is still sent to the log, and nothing throws", () => {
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
  assert.equal(reply.popoverOpen, false);
  assert.deepEqual(logged.at(-1), ["error", unreachable]);
  failure("rename", "error")(new Error("not a session id"));
  assert.equal(words(reply), "rename: not a session id");
  dismiss(reply);
  connection.textContent = "";
  failure("select", "error")(new Error("plotkeeper is not reachable"));
  assert.equal(words(reply), unreachable);
  connection.textContent = "plotkeeper restarted — this tab is out of date";
  dismiss(reply);
  showError(unreachable);
  assert.equal(reply.popoverOpen, false);
});

test("a drawn unreachable error goes when the connection changes, and the other lines stay", () => {
  showNotice("Review PR opened.");
  showError("rename: not a session id");
  showError("select: plotkeeper is not reachable");
  dropUnreachable();
  assert.equal(words(reply), "Review PR opened.\nrename: not a session id");
  assert.equal(reply.popoverOpen, true);
  dismiss(reply);
  showError("select: plotkeeper is not reachable");
  dropUnreachable();
  assert.equal(reply.popoverOpen, false);
});

test("the recording status shows a Windows refusal for either wiring answer", () => {
  const refusals = [
    "Windows could not start plotkeeper-answer.exe: Access is denied (os error 5)",
    String.raw`Windows could not start C:\Users\Daniel\AppData\Local\plotkeeper\bin\plotkeeper-hook.exe: An Application Control policy has blocked this file. (os error 4551). Smart App Control is the likely cause.`,
  ];
  for (const wired of [true, false]) {
    for (const blocked of refusals) assert.equal(notRecording({ wired, blocked, agents: [] }), `Not recording: ${blocked}`);
    assert.equal(notRecording({ wired, blocked: null, agents: [] }), wired ? "" : "Not recording: no agent is connected. Run plotkeeper install in a terminal.");
  }
});
