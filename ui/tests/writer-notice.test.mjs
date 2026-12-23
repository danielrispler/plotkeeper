import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument } from "./dom.mjs";
import { writerNotices } from "../../dist/writer-notice.js";

/** The page's notice and its toast, both new. */
const page = (openSettings = () => {}) => {
  const elements = new Map();
  globalThis.document = fakeDocument({
    getElementById: (id) => {
      if (!elements.has(id)) elements.set(id, Object.assign(new El("div"), { id, hidden: true }));
      return elements.get(id);
    },
  });
  const notice = writerNotices(openSettings);
  const toast = /** @type {any} */ (document.getElementById("writer-toast"));
  const says = () => (toast?.matches(":popover-open") ? (toast.querySelector("p")?.textContent ?? "") : null);
  return { notice, toast, says, dismiss: () => toast?.querySelector("button[aria-label=\"Dismiss\"]")?.click() };
};
const OFF = "Summaries are off: pick a writer in Settings and press Test.";
const FAILED = "Summaries are off: `claude` did not start (No such file).";

test("Summaries are off stays on the main page with a Settings action until dismissed or resolved", () => {
  let opened = 0;
  const { notice, toast } = page(() => opened++);
  notice.place(true, false);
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

test("Summaries are off shows only while a session is listed and no first map's scan or build screen shows", () => {
  const { notice, says } = page();
  notice.gate(true);
  assert.equal(says(), null, "nothing is known of the page yet");
  // Each row: whether a session is listed, whether a first map's screen shows (null while the map is read), and what the notice says then.
  for (const [listed, firstMap, want] of /** @type {[boolean, boolean | null, string | null][]} */ ([
    [true, null, null],
    [true, true, null],
    [false, true, null],
    [false, false, null],
    [true, false, OFF],
    [true, null, OFF],
    [true, true, null],
    [true, null, null],
    [true, false, OFF],
    [false, false, null],
    [true, false, OFF],
  ])) {
    notice.place(listed, firstMap);
    assert.equal(says(), want, `${listed} ${firstMap}`);
  }
});

test("a dismissed notice stays dismissed through a scan screen, a session and a failure, until a writer passes its Test", () => {
  const { notice, says, dismiss } = page();
  notice.place(true, false);
  notice.gate(true);
  dismiss();
  for (const [listed, firstMap] of /** @type {const} */ ([[true, true], [true, false], [false, false], [true, false]])) {
    notice.place(listed, firstMap);
    notice.gate(true);
    assert.equal(says(), null, `${listed} ${firstMap}`);
  }
  notice.report(FAILED);
  assert.equal(says(), FAILED, "a failure is news");
  notice.report(null);
  assert.equal(says(), null);
  notice.gate(false);
  notice.gate(true);
  assert.equal(says(), OFF);
});

test("a writer's failure shows at once, on a first map's scan screen and with no session too", () => {
  const { notice, says, dismiss } = page();
  notice.place(false, true);
  notice.gate(true);
  notice.report(FAILED);
  assert.equal(says(), FAILED);
  dismiss();
  notice.place(true, false);
  assert.equal(says(), null, "dismissed, it is not said again as the screen changes");
  notice.report(null);
  assert.equal(says(), OFF, "dismissing a failure dismisses that failure alone");
});
