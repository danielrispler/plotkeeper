import { test } from "node:test";
import assert from "node:assert/strict";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";

test("introductions wait for Seen, show one at a time, stay seen and respect explanations", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  tauri([]);
  const line = connect(new Live("p"));
  const store = new Map();
  globalThis.localStorage = /** @type {any} */ ({ getItem: (key) => store.get(key) ?? null, setItem: (key, value) => store.set(key, value) });
  globalThis.document = fakeDocument({ getElementById: () => line, visibilityState: "visible", hasFocus: () => true });
  let visible = () => {};
  globalThis.IntersectionObserver = /** @type {any} */ (class {
    constructor(report) {
      visible = () => report([{ intersectionRatio: 1, intersectionRect: { width: 10, height: 10 }, rootBounds: { width: 100, height: 100 } }]);
    }
    observe() {}
    disconnect() {}
  });
  const { studio } = await import("../../dist/state.js");
  const { explanationsApplied } = await import("../../dist/explanations.js");
  const { introduce } = await import("../../dist/introduce.js");
  const explanations = (on) => {
    studio.files.settings.explanations = on;
    explanationsApplied();
  };
  explanations(false);
  introduce("turn");
  assert.equal(line.textContent, "");
  explanations(true);
  introduce("turn");
  introduce("turn");
  introduce("story");
  t.mock.timers.tick(10000);
  assert.equal(line.textContent, "Parts your agent works in light up as it works");
  assert.equal(store.size, 0);
  visible();
  t.mock.timers.tick(500);
  assert.equal(store.size, 1);
  t.mock.timers.tick(5000);
  assert.equal(line.textContent, "This PR's story is ready: play it to see what changed");
  for (const [feature, words, count] of /** @type {const} */ ([
    ["story", "This PR's story is ready: play it to see what changed", 2],
    ["mist", "Mist marks changes you haven't caught up on yet. Select a misted part to see what changed.", 3],
  ])) {
    explanations(false);
    introduce(feature);
    assert.equal(line.textContent, "");
    explanations(true);
    introduce(feature);
    assert.equal(line.textContent, words);
    visible();
    t.mock.timers.tick(500);
    t.mock.timers.tick(5000);
    assert.equal(store.size, count);
    introduce(feature);
    introduce("turn");
    assert.equal(line.textContent, "");
  }
});
