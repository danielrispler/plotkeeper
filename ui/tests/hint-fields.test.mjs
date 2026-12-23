// The listener path of `hint()` (spec #582, ticket 2): a summary, an input or a select, which `interestfor` cannot reach, opens its
// hint on pointer and on focus after the shared delay, at once beside an open one, and closes it on leaving. Run: `npm test`.
import { test, mock, beforeEach, afterEach } from "node:test";
import assert from "node:assert/strict";
import { fakeDocument } from "./dom.mjs";
import { hint, hintOf as hintFor } from "../../dist/dom.js";

// The stand-in DOM's nodes, read as such.
/** @type {(node: any) => any} */
const hintOf = (node) => hintFor(node);

const page = new Map();
globalThis.document = fakeDocument({
  getElementById: (id) => page.get(id) ?? page.set(id, document.createElement("div")).get(id),
});
/** @returns {any} */
const make = (tag, key, attrs = {}) => {
  const node = document.createElement(tag);
  node.setAttribute("data-key", key);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
  return node;
};
beforeEach(() => mock.timers.enable({ apis: ["setTimeout"] }));
afterEach(() => mock.timers.reset());

test("a summary, an input and a select get a hint of their own, no interestfor and no title", () => {
  for (const tag of ["summary", "input", "select"]) {
    const node = hint(make(tag, `f-${tag}`, { title: "old" }), `About the ${tag}`);
    assert.equal(hintOf(node)?.textContent, `About the ${tag}`);
    assert.equal(hintOf(node)?.getAttribute("popover"), "hint");
    assert.equal(node.getAttribute("title"), null);
    assert.equal(node.getAttribute("interestfor"), null);
    assert.equal(node.getAttribute("aria-describedby"), hintOf(node)?.getAttribute("id"));
    assert.equal(hintOf(node)?.getAttribute("role"), "tooltip");
  }
});

test("a hint that only repeats the summary's text adds no description", () => {
  const node = hint(Object.assign(make("summary", "f-same"), {}), "x");
  node.textContent = "Brief";
  hint(node, "Brief");
  assert.equal(node.getAttribute("aria-describedby"), null);
});

test("pointer on a summary opens its hint, from the summary, after the delay; leaving closes it", () => {
  const node = hint(make("summary", "f-hover"), "Show or hide");
  const shown = hintOf(node);
  node.listeners.pointerenter({ pointerType: "mouse" });
  mock.timers.tick(499);
  assert.equal(shown.popoverOpen, false);
  mock.timers.tick(2);
  assert.equal(shown.popoverOpen, true);
  assert.equal(shown.source, node);
  node.listeners.pointerleave({});
  mock.timers.tick(200);
  assert.equal(shown.popoverOpen, false);
});

test("focus on an input opens its hint, and blur closes it", () => {
  const node = hint(make("input", "f-focus"), "The key");
  node.matches = () => true;
  node.listeners.focus({});
  mock.timers.tick(500);
  assert.equal(hintOf(node).popoverOpen, true);
  node.listeners.blur({});
  mock.timers.tick(200);
  assert.equal(hintOf(node).popoverOpen, false);
});

test("the pointer on the hint keeps it open", () => {
  const node = hint(make("select", "f-rest"), "Which model");
  const shown = hintOf(node);
  node.listeners.pointerenter({});
  mock.timers.tick(500);
  node.listeners.pointerleave({});
  shown.listeners.pointerenter({});
  mock.timers.tick(500);
  assert.equal(shown.popoverOpen, true);
  shown.listeners.pointerleave({});
  mock.timers.tick(200);
  assert.equal(shown.popoverOpen, false);
});

test("a hint opens at once while another is open, beside it or elsewhere on the page", () => {
  for (const [what, shared] of [["sharing a parent", true], ["in another container", false]]) {
    const [a, b] = /** @type {any[]} */ ([hint(make("summary", `f-a-${shared}`), "A words"), hint(make("summary", `f-b-${shared}`), "B words")]);
    const one = /** @type {any} */ (document.createElement("div"));
    const two = /** @type {any} */ (document.createElement("div"));
    a.parentElement = one;
    b.parentElement = shared ? one : two;
    a.listeners.pointerenter({});
    mock.timers.tick(500);
    assert.equal(hintOf(a).popoverOpen, true, String(what));
    a.listeners.pointerleave({});
    b.listeners.pointerenter({});
    mock.timers.tick(1);
    assert.equal(hintOf(b).popoverOpen, true, String(what));
    // The stand-in's hints do not close each other, as `popover="hint"` does, so the next row starts with none open.
    hintOf(a).hidePopover();
    hintOf(b).hidePopover();
  }
});

test("a hint drawn again for the same trigger keeps one hint and one set of listeners", () => {
  const node = make("input", "f-again");
  hint(node, "one");
  const listener = node.listeners.pointerenter;
  hint(node, "two");
  assert.equal(hintOf(node).textContent, "two");
  assert.equal(node.listeners.pointerenter, listener);
});

test("the story bar's explain-back line has a hint, described by it, no title, and a placeholder with no example", async () => {
  const { storyBar } = await import("../../dist/story-bar.js");
  const bar = /** @type {any} */ (storyBar({ project: "/p", pr: 1, chapter: 0 }, "The gist"));
  const [field] = bar.node.find("input");
  assert.equal(field.placeholder, "Say it back in one line…");
  assert.match(hintOf(field).textContent, /^Optional: say the story back/);
  assert.equal(field.getAttribute("title"), null);
  assert.equal(field.getAttribute("aria-describedby"), hintOf(field).getAttribute("id"));
});

test("a fold's summary drawn again keeps its one hint", async () => {
  const { hint, keyed } = await import("../../dist/dom.js");
  const draw = () => hint(keyed(make("summary", "x"), "fold a b"), "Show or hide the sessions");
  const first = draw();
  const second = draw();
  assert.equal(hintOf(first), hintOf(second));
  assert.equal(hintOf(second).getAttribute("id"), second.getAttribute("data-hint"));
});
