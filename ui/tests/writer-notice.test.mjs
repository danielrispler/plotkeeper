import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument } from "./dom.mjs";
import { writerNotices } from "../../dist/writer-notice.js";

test("Summaries are off stays on the main page with a Settings action until dismissed or resolved", () => {
  const elements = new Map();
  globalThis.document = fakeDocument({
    getElementById: (id) => {
      if (!elements.has(id)) elements.set(id, Object.assign(new El("div"), { id, hidden: true }));
      return elements.get(id);
    },
  });
  let opened = 0;
  const notice = writerNotices(() => opened++);
  const toast = elements.get("writer-toast") ?? document.getElementById("writer-toast");
  notice.gate(true);
  assert.equal(toast?.matches(":popover-open"), true);
  assert.match(toast?.querySelector("p")?.textContent ?? "", /^Summaries are off/);
  const settings = toast?.querySelector("button.btn:not(.quiet)");
  assert.equal(settings?.textContent, "Settings");
  settings?.click();
  assert.equal(opened, 1);
  assert.equal(toast?.matches(":popover-open"), true);
  toast?.querySelector("button[aria-label=\"Dismiss\"]")?.click();
  notice.gate(true);
  assert.equal(toast?.matches(":popover-open"), false);
  const failure = "Summaries are off: `claude` did not start (No such file).";
  notice.report(failure);
  notice.gate(false);
  assert.equal(toast?.matches(":popover-open"), true);
  assert.equal(toast?.querySelector("p")?.textContent, failure);
  notice.report(null);
  assert.equal(toast?.matches(":popover-open"), false);
  notice.gate(true);
  assert.equal(toast?.matches(":popover-open"), true);
});
