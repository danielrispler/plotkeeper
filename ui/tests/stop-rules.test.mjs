// Stop-rule events on the page's command seam.
import { test } from "node:test";
import assert from "node:assert/strict";
import { tauri } from "./dom.mjs";

const calls = [];
tauri(calls);
const { localDay, logStop } = await import("../../dist/stop-rules.js");

test("a day is the local calendar day", () => {
  assert.equal(localDay(new Date(2026, 10, 3, 23, 59)), "2026-11-03");
  assert.equal(localDay(new Date(2026, 0, 9, 0, 1)), "2026-01-09");
});

test("a day-counting event is told once a day per project, and a use every time", () => {
  calls.length = 0;
  logStop("map-open", "/a");
  logStop("map-open", "/a");
  logStop("map-open", "/b");
  logStop("map-action", "/a");
  logStop("map-action", "/a");
  logStop("scrub", "/a");
  logStop("scrub", "/a");
  const sent = calls.map(([command, args]) => `${command} ${args.kind} ${args.project}`);
  assert.deepEqual(sent, ["stop_log map-open /a", "stop_log map-open /b", "stop_log map-action /a", "stop_log scrub /a", "stop_log scrub /a"]);
  assert.ok(calls.every(([, args]) => args.day === localDay()));
});

test("a brief offered or an unconfirmed mark seen is told once per PR, other brief events every time, each with its PR", () => {
  calls.length = 0;
  logStop("brief-offered", "/a", 7);
  logStop("brief-offered", "/a", 7);
  logStop("brief-offered", "/a", 8);
  logStop("brief-offered", "/b", 7);
  logStop("unconfirmed-seen", "/a", 7);
  logStop("unconfirmed-seen", "/a", 7);
  logStop("brief-opened", "/a", 7);
  logStop("brief-opened", "/a", 7);
  const sent = calls.map(([, args]) => `${args.kind} ${args.project} ${args.pr}`);
  assert.deepEqual(sent, ["brief-offered /a 7", "brief-offered /a 8", "brief-offered /b 7", "unconfirmed-seen /a 7", "brief-opened /a 7", "brief-opened /a 7"]);
});

test("Guard with a law's offer is told once per PR", () => {
  calls.length = 0;
  logStop("guard-offered", "/p", 7);
  logStop("guard-offered", "/p", 7);
  logStop("guard-offered", "/p", 8);
  logStop("guard-started", "/p", 7);
  logStop("guard-started", "/p", 7);
  assert.deepEqual(calls.filter(([c]) => c === "stop_log").map(([, a]) => [a.kind, a.pr]), [["guard-offered", 7], ["guard-offered", 8], ["guard-started", 7], ["guard-started", 7]]);
});

test("First map logs each interval once on the page that saw it, for its project only", async () => {
  const { markMap } = await import("../../dist/stop-rules.js");
  calls.length = 0;
  markMap("scan", "/a", 302.6);
  markMap("scan", "/a", 400);
  markMap("build", "/a", 1000);
  markMap("words", "/a", 15000);
  markMap("words", "/a", 16000);
  markMap("interact", "/a", 17000);
  markMap("live", "/b", 22000);
  markMap("live", "/a", 61500);
  markMap("live", "/a", 63000);
  markMap("interact", "/b", 64000);
  markMap("interact", "/a", 64500);
  markMap("interact", "/a", 65000);
  markMap("build", "/a", 66000);
  markMap("cancel", "/a", 67000);
  markMap("live", "/a", 68000);
  assert.deepEqual(calls.map(([, { kind, project, ms }]) => [kind, project, ms]), [
    ["map-scan-clickable", "/a", 303],
    ["map-first-words", "/a", 14000],
    ["map-live-clickable", "/a", 60500],
    ["map-first-interaction", "/a", 3000],
  ]);
});
