// The listener path's hints across redraws (spec #582's review): a view drawn again through `patch` hands `hint()` a new trigger each
// time. The trigger the page keeps opens the hint its current `data-hint` names, with the current words; the hint gains no listeners per
// draw; a hint no trigger on the page names any more, its trigger dropped, leaves `#hints`; a trigger whose hint was taken away opens nothing; and an open hint whose trigger left the page closes (#1044). Run: `npm test`.
import { test, mock, beforeEach, afterEach } from "node:test";
import assert from "node:assert/strict";
import v8 from "node:v8";
import vm from "node:vm";
import { El, fakeDocument } from "./dom.mjs";

v8.setFlagsFromString("--expose_gc");
const gc = vm.runInNewContext("gc");

// Imported before there is a document: times.ts starts a timer when one exists at load.
const { showView } = await import("../../dist/story.js");

const page = new Map();
const body = new El("body");
globalThis.document = fakeDocument({
  getElementById: (id) => page.get(id) ?? page.set(id, document.createElement("div")).get(id),
  querySelectorAll: (selector) => body.querySelectorAll(selector),
});
const { hint, patch, keyed, hintOf: hintFor } = await import("../../dist/dom.js");
/** @type {(node: any) => any} */
const hintOf = (node) => hintFor(node);
/** @type {any} */
const hints = document.getElementById("hints");
const inHints = (id) => hints.childNodes.some((node) => node.getAttribute?.("id") === id);
const open = () => hints.childNodes.filter((node) => node.popoverOpen);

beforeEach(() => mock.timers.enable({ apis: ["setTimeout"] }));
// Every queued prune runs before the clock goes, so the next test's `hint()` queues its own: the hints close first, as a prune queues
// the next one while a hint shows.
afterEach(() => {
  for (const node of open()) node.hidePopover();
  mock.timers.tick(1000);
  mock.timers.reset();
});

/** A row of the page, drawn by `patch`. @returns {any} */
const row = () => {
  const node = new El("div");
  body.append(node);
  return node;
};

test("an unkeyed span drawn again opens the hint of its new words, not the first draw's", () => {
  const line = row();
  const draw = (/** @type {string} */ words) => [hint(document.createElement("span"), words)];
  patch(line, draw("turn words 1"));
  const [kept] = line.childNodes;
  patch(line, draw("turn words 2"));
  assert.equal(line.childNodes[0], kept, "patch keeps the span");
  kept.listeners.pointerenter({});
  mock.timers.tick(501);
  assert.deepEqual(open().map((node) => node.textContent), ["turn words 2"]);
  kept.listeners.pointerleave({});
  mock.timers.tick(200);
  assert.deepEqual(open(), []);
});

test("an unkeyed span drawn again leaves no hint of its first draw in #hints", () => {
  const line = row();
  const draw = (/** @type {string} */ words) => [hint(document.createElement("span"), words)];
  patch(line, draw("first words"));
  const first = line.childNodes[0].getAttribute("data-hint");
  patch(line, draw("second words"));
  mock.timers.tick(300);
  assert.equal(inHints(first), false);
  assert.ok(inHints(line.childNodes[0].getAttribute("data-hint")));
});

test("an unkeyed summary drawn again while its hint is open keeps that hint until it closes", () => {
  const line = row();
  const draw = () => [hint(document.createElement("summary"), "Show or hide the sessions")];
  patch(line, draw());
  const [kept] = line.childNodes;
  kept.listeners.pointerenter({});
  mock.timers.tick(501);
  const [shown] = open();
  const id = shown.getAttribute("id");
  patch(line, draw());
  mock.timers.tick(300);
  assert.ok(inHints(id), "the open hint stays while the pointer rests on its trigger");
  assert.ok(shown.popoverOpen);
  kept.listeners.pointerleave({});
  mock.timers.tick(200);
  mock.timers.tick(300);
  assert.equal(inHints(id), false);
});

test("a keyed span drawn again ten times keeps one set of listeners on its hint", () => {
  const line = row();
  const draw = () => [hint(keyed(document.createElement("span"), "mark-redrawn"), "A plain terminal")];
  patch(line, draw());
  const shown = hintOf(line.childNodes[0]);
  const count = () => Object.values(shown.added).reduce((sum, all) => sum + all.length, 0);
  const once = count();
  for (let n = 0; n < 10; n++) patch(line, draw());
  assert.equal(count(), once);
});

test("a dropped span's hint leaves #hints once the span is gone", async () => {
  const line = row();
  const draw = () => [hint(keyed(document.createElement("span"), "mark-dropped"), "Dropped words")];
  patch(line, draw());
  patch(line, draw());
  const id = line.childNodes[0].getAttribute("data-hint");
  patch(line, []);
  // A WeakRef holds its target to the end of the job that read it: collect in a later one.
  await new Promise((done) => setImmediate(done));
  gc();
  hint(keyed(document.createElement("button"), "requeue-prune"), "Queues a prune");
  mock.timers.tick(300);
  assert.equal(inHints(id), false);
});

test("the step's detail drawn without a shortened path opens no hint left from the last step", () => {
  const step = (/** @type {string} */ detail) => /** @type {any} */ ({ tool: "Read", detail, command: null });
  const session = (/** @type {string} */ detail) =>
    /** @type {any} */ ({ id: "s", name: null, prompt_name: null, folder_name: "p", state: "idle", line: "", questions: [], capabilities: { agent: "claude", context: true }, identity: { issue: null, name: "p" }, transcript: { context: null }, permission_mode: null, work: {}, agents: [], turns: [], checks: [], cleared: [], prompts: [], model: null, last_step: step(detail) });
  const draw = (/** @type {string} */ detail) => {
    try {
      showView({ session: session(detail), agent: null });
    } catch {
      // The rest of the rail needs more of a page than the stand-in has; the step is drawn before it.
    }
  };
  /** @type {any} */
  const detail = document.getElementById("detail");
  body.append(detail);
  draw("/Users/me/work/project/src/deep/file.ts");
  assert.equal(hintOf(detail)?.textContent, "/Users/me/work/project/src/deep/file.ts", "a shortened path says itself whole");
  draw("README.md");
  assert.equal(detail.textContent, "README.md");
  assert.equal(hintOf(detail), null);
  assert.equal(detail.getAttribute("aria-describedby"), null);
  detail.listeners.pointerenter?.({});
  mock.timers.tick(501);
  assert.deepEqual(open(), []);
});

// A hint whose trigger left the page closes (#1044): no trigger on the page names it any more, and no further `hint()` call or redraw
// is needed, as when closing the left panel clears History under an open row hint.
test("an open listener-path hint whose trigger is removed closes within one prune tick", () => {
  const line = row();
  patch(line, [hint(keyed(document.createElement("span"), "name-removed"), "Map view drawer · plotkeeper")]);
  const [trigger] = line.childNodes;
  trigger.listeners.pointerenter({});
  mock.timers.tick(501);
  mock.timers.tick(1000);
  assert.equal(open().length, 1, "the hint opened");
  line.replaceChildren();
  mock.timers.tick(300);
  assert.deepEqual(open().map((node) => node.textContent), []);
});

// A redraw hands `hint()` a new trigger, which `patch` drops for the one on the page: the open hint stays, by either path.
for (const tag of ["span", "button"]) {
  test(`an open hint whose ${tag} patch() kept across a redraw stays open`, () => {
    const line = row();
    const draw = () => [hint(keyed(document.createElement(tag), `kept-${tag}`), "Kept words")];
    patch(line, draw());
    const [trigger] = line.childNodes;
    if (tag === "span") {
      trigger.listeners.pointerenter({});
      mock.timers.tick(501);
    } else hintOf(trigger).showPopover();
    patch(line, draw());
    assert.equal(line.childNodes[0], trigger, "patch keeps the trigger");
    mock.timers.tick(900);
    assert.deepEqual(open().map((node) => node.textContent), ["Kept words"]);
  });
}

test("a trigger set aside and put back keeps its hint node, closed while it was away", () => {
  const line = row();
  patch(line, [hint(keyed(document.createElement("span"), "set-aside"), "Set aside words")]);
  const [trigger] = line.childNodes;
  const shown = hintOf(trigger);
  trigger.listeners.pointerenter({});
  mock.timers.tick(501);
  line.replaceChildren();
  mock.timers.tick(600);
  assert.ok(inHints(shown.getAttribute("id")), "the hint stays in #hints while its trigger is kept off the page");
  assert.equal(shown.popoverOpen, false, "the hint closed while its trigger was off the page");
  patch(line, [trigger]);
  assert.equal(hintOf(trigger), shown);
  trigger.listeners.pointerleave({});
  trigger.listeners.pointerenter({});
  mock.timers.tick(501);
  assert.ok(shown.popoverOpen, "the kept hint opens again once its trigger is back");
});
