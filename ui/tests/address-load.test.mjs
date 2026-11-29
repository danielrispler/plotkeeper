// The address's ended session on load (#879): its line stays when the saved list arrives after the session list and the selection, as the
// load's reads can, and goes only when another project opens. Its own file, so the page's modules start fresh, as a load does. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { openPage } from "./address-page.mjs";

test("an ended session's line from the address on load survives the saved list arriving last, and goes when another project opens", async (t) => {
  // The page's modules tick the shown times on an interval, which would keep this test's process alive.
  t.mock.timers.enable({ apis: ["setInterval"] });
  const page = await openPage("#session=c3");
  page.map.listRead();
  await page.settle();
  assert.match(page.ended.textContent, /^That session has ended/);
  // The saved list's first arrival opens a project: the line is the load's own, so it stays.
  page.map.projectsChanged();
  const [shown] = page.shows();
  assert.ok(shown, "a project opened");
  assert.deepEqual([page.ended.hidden, page.ended.textContent.startsWith("That session has ended")], [false, true]);
  page.map.openMap(shown === "/w/a" ? "/w/b" : "/w/a");
  assert.deepEqual([page.ended.hidden, page.ended.textContent], [true, ""], "another project's map takes the line away");
});
