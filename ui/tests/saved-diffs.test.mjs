// The saved diffs' clean-up on the page: the question in a notice and the button in Settings. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, Live, connect, fakeDocument, tauri } from "./dom.mjs";

const DELETED = "Deleted. Git erases the data at its next clean-up, often at once for older diffs. To do it now, run git gc --prune=now.";
const QUESTION = "Delete the diffs plotkeeper saved in shop? They may hold files you never committed. File lists and line counts stay. Every plotkeeper on this computer shares them.";
const MOVED = "A diff was being saved just now, so nothing was deleted. Press again.";
const later = () => new Promise((done) => setTimeout(done, 10));
const toasts = new Map();
const get = (id) => toasts.get(id) ?? toasts.set(id, connect(Object.assign(new Live("div"), { id, hidden: true }))).get(id);
const { savedDiffs } = await import("../../dist/saved-diffs.js");

// One open page on the server's answers: `answers` is what `saved_diffs` replies, `refusal` the words a delete or a keep fails with, and
// `tell` sends it the `saved-diffs` event. While `held` is set, `saved_diffs` replies with it.
const open = async (answers = { ask: true, found: true }) => {
  toasts.clear();
  globalThis.document = fakeDocument({ getElementById: get, body: new El("body") }, Live);
  const server = { answers, refusal: /** @type {string | Promise<any> | null} */ (null), held: /** @type {Promise<any> | null} */ (null), calls: /** @type {[string, any][]} */ ([]), tell: (_path) => {} };
  tauri(server.calls, (command) => {
    if (command === "saved_diffs") return server.held ?? { ...server.answers };
    if (server.refusal) return typeof server.refusal === "string" ? Promise.reject(server.refusal) : server.refusal;
    server.answers = { ask: false, found: command === "keep_saved_diffs" && server.answers.found };
    return null;
  });
  window.__TAURI__.event = /** @type {any} */ ({
    listen: (_event, heard) => {
      server.tell = (path) => heard({ payload: path });
      return Promise.resolve(() => {});
    },
  });
  const diffs = savedDiffs(() => ({ project: "/w/shop", name: "shop" }));
  diffs.place(true);
  await later();
  const reads = () => server.calls.filter(([command]) => command === "saved_diffs").length;
  const toast = get("saved-diffs-toast");
  const button = (words, node = toast) => node.find("button").find((each) => each.text === words);
  const says = () => (toast.matches(":popover-open") ? toast.querySelector("p")?.textContent : null);
  return { server, diffs, toast, button, says, reads };
};

test("the question shows once the sessions are read and no first map's screen does, with two buttons and neither focused", async () => {
  const { diffs, button, says, toast } = await open();
  assert.equal(says(), QUESTION);
  assert.deepEqual(toast.find("button").map((each) => [each.text, each.getAttribute("type"), each.getAttribute("autofocus")]), [["Delete saved diffs", "button", null], ["Keep them", "button", null]]);
  assert.notEqual(document.activeElement, button("Delete saved diffs"));
  assert.notEqual(document.activeElement, button("Keep them"));
  diffs.place(false);
  assert.equal(says(), null, "a first map's screen shows");
  diffs.place(true);
  assert.equal(says(), QUESTION);
});

test("before that the page asks the server nothing", async () => {
  globalThis.document = fakeDocument({ getElementById: get, body: new El("body") });
  const calls = [];
  tauri(calls, () => null);
  window.__TAURI__.event = /** @type {any} */ ({ listen: () => Promise.resolve(() => {}) });
  savedDiffs(() => ({ project: "/w/shop", name: "shop" })).place(false);
  await later();
  assert.deepEqual(calls, []);
});

test("Delete saved diffs says they are deleted until dismissed; Keep them takes the question away; a reload brings neither back", async () => {
  const deleted = await open();
  deleted.button("Delete saved diffs")?.click();
  await later();
  assert.deepEqual(deleted.server.calls.filter(([command]) => command === "delete_saved_diffs"), [["delete_saved_diffs", { project: "/w/shop" }]]);
  assert.equal(deleted.says(), DELETED);
  assert.equal(deleted.toast.querySelector(".saved-diffs-actions").hidden, true);
  deleted.toast.querySelector("[aria-label=\"Dismiss\"]").click();
  assert.equal(deleted.says(), null);
  const kept = await open();
  kept.button("Keep them")?.click();
  await later();
  assert.equal(kept.says(), null);
  const reloaded = await open({ ask: false, found: true });
  assert.equal(reloaded.says(), null);
});

test("a question answered in another tab goes on this one at the event, whatever path it carries", async () => {
  const { server, says } = await open();
  server.answers = { ask: false, found: true };
  server.tell("/w/shop-worktree");
  await later();
  assert.equal(says(), null);
});

test("an answer read before an event never shows again: not while the next is read, not on the next page, not in Settings", async () => {
  const { server, diffs, says, reads } = await open();
  assert.equal(says(), QUESTION);
  // A first map's screen shows while the question is answered elsewhere.
  diffs.place(false);
  const before = reads();
  let reply = (_answer) => {};
  server.held = new Promise((done) => {
    reply = done;
  });
  server.tell("/w/shop");
  assert.equal(reads(), before + 1, "the event reads again");
  diffs.place(true);
  assert.equal(says(), null, "the old question");
  const section = /** @type {any} */ (diffs.section());
  assert.equal(section.hidden, true, "the old button in Settings");
  reply({ ask: false, found: true });
  server.held = null;
  await later();
  assert.equal(says(), null);
  assert.equal(section.hidden, false);
});

test("an event leaves what shows, and the focus in it, until the next answer is in, unless the page shows something else before", async () => {
  let reply = (_answer) => {};
  const hold = (server) => {
    server.held = new Promise((done) => {
      reply = done;
    });
    server.tell("/w/shop");
  };
  const { server, diffs, says } = await open();
  const section = /** @type {any} */ (diffs.section());
  connect(section);
  await later();
  const button = section.find("button")[0];
  button.focus();
  hold(server);
  await later();
  assert.equal(says(), QUESTION);
  assert.equal(section.hidden, false);
  assert.equal(document.activeElement, button);
  reply({ ask: false, found: true });
  await later();
  assert.equal(says(), null);
  assert.equal(document.activeElement, button);
  hold(server);
  reply({ ask: true, found: true });
  await later();
  assert.equal(says(), QUESTION);
  diffs.place(false);
  diffs.place(true);
  assert.equal(says(), QUESTION, "the newest answer stays");
  hold(server);
  diffs.place(false);
  diffs.place(true);
  assert.equal(says(), null, "the old question, after a first map's screen");
  assert.equal(section.hidden, true, "the old button, after a first map's screen");
  reply({ ask: false, found: false });
  await later();
  assert.equal(section.hidden, true);
});

test("an event or a read during a press leaves the notice, and the answer read after the press decides", async () => {
  const { server, diffs, button, says, toast, reads } = await open();
  let refuse = (_why) => {};
  let reply = (_answer) => {};
  server.refusal = new Promise((_done, no) => {
    refuse = no;
  });
  // One read is on its way as the press starts.
  server.answers = { ask: false, found: true };
  diffs.section();
  const before = reads();
  button("Delete saved diffs")?.focus();
  button("Delete saved diffs")?.click();
  await later();
  assert.equal(says(), QUESTION, "after the read that was on its way");
  server.tell("/w/shop");
  diffs.section();
  await later();
  assert.equal(says(), QUESTION);
  assert.equal(document.activeElement, button("Delete saved diffs"));
  assert.equal(reads(), before, "no read during the press");
  server.held = new Promise((done) => {
    reply = done;
  });
  refuse(MOVED);
  await later();
  assert.equal(reads(), before + 1, "the press's end reads");
  assert.equal(says(), QUESTION);
  assert.ok(toast.text.includes(MOVED), toast.text);
  reply({ ask: false, found: true });
  await later();
  assert.equal(says(), null);
});

test("a delete the server refused shows its words and leaves both buttons", async () => {
  const { server, button, says, toast } = await open();
  server.refusal = MOVED;
  button("Delete saved diffs")?.click();
  await later();
  assert.equal(says(), QUESTION);
  assert.ok(toast.text.includes(MOVED), toast.text);
  assert.ok(button("Delete saved diffs") && button("Keep them"));
  assert.equal(button("Delete saved diffs")?.getAttribute("aria-disabled"), null);
});

test("Settings offers Delete saved diffs while there are any, asks first, and says the same words after", async () => {
  const { diffs, server } = await open({ ask: false, found: true });
  const section = /** @type {any} */ (diffs.section());
  await later();
  assert.equal(section.hidden, false);
  globalThis.HTMLDialogElement = /** @type {any} */ (El);
  const press = async (submitter) => {
    const dialog = /** @type {any} */ (document.getElementById("confirm-dialog"));
    const form = new El("form");
    Object.assign(dialog, { querySelector: () => form, showModal() {} });
    section.find("button")[0].click();
    form.onsubmit({ submitter: { value: submitter } });
    await later();
  };
  await press("cancel");
  assert.equal(server.calls.some(([command]) => command === "delete_saved_diffs"), false);
  await press("confirm");
  assert.equal(section.find("button").length, 0);
  assert.ok(section.text.includes(DELETED), section.text);
  const none = await open({ ask: false, found: false });
  assert.equal(/** @type {any} */ (none.diffs.section()).hidden, true);
});

test("the focus does not fall to the page when the pressed button goes: to × in the notice, to the words in Settings", async () => {
  const notice = await open();
  notice.button("Delete saved diffs")?.focus();
  notice.button("Delete saved diffs")?.click();
  await later();
  assert.equal(document.activeElement, notice.toast.querySelector("[aria-label=\"Dismiss\"]"));
  const settings = await open({ ask: false, found: true });
  const section = /** @type {any} */ (settings.diffs.section());
  connect(section);
  await later();
  const dialog = /** @type {any} */ (document.getElementById("confirm-dialog"));
  const form = new Live("form");
  Object.assign(dialog, { querySelector: () => form, showModal() {} });
  globalThis.HTMLDialogElement = /** @type {any} */ (El);
  section.find("button")[0].focus();
  section.find("button")[0].click();
  // A closed dialog gives the focus back to the button that opened it.
  section.find("button")[0].focus();
  form.onsubmit({ submitter: { value: "confirm" } });
  await later();
  assert.equal(document.activeElement?.textContent, DELETED);
});
