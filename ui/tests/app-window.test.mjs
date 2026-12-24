// The installed app window (#885, spec #873): the install line, the Dock badge, a link sent to the open window and the port line.
// Run: `npm test`.
import { mock, test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument } from "./dom.mjs";

const els = new Map();
const get = (id) => {
  if (!els.has(id)) els.set(id, Object.assign(new El("p"), { hidden: true }));
  return els.get(id);
};
/** @type {Record<string, (event?: any) => void>} */
let listeners = {};
const addEventListener = (name, run) => (listeners[name] = run);
globalThis.document = /** @type {any} */ (fakeDocument({ getElementById: get, body: new El("body"), addEventListener }));
let standalone = false;
const badges = [];
const store = new Map();
let refused = false;
const open = () => {
  if (refused) throw new Error("storage is blocked");
  return store;
};
globalThis.localStorage = /** @type {any} */ ({ getItem: (k) => open().get(k) ?? null, setItem: (k, v) => open().set(k, String(v)) });
globalThis.matchMedia = /** @type {any} */ ((query) => ({ matches: query === "(display-mode: standalone)" && standalone }));
globalThis.window = /** @type {any} */ ({ addEventListener });
globalThis.location = /** @type {any} */ ({ hash: "", port: "47800", pathname: "/", search: "" });
Object.defineProperty(globalThis, "navigator", { configurable: true, value: { setAppBadge: async (n) => badges.push(n), clearAppBadge: async () => badges.push("clear") } });
const { startInstallHint, setBadge, startLaunchQueue, startPortLine } = await import("../../dist/install-hint.js");

/** A `beforeinstallprompt` event: prevented and prompted calls are counted. */
const promptEvent = () => ({ prevented: 0, prompted: 0, preventDefault() { this.prevented++; }, prompt() { this.prompted++; return Promise.resolve(); } });
// Every start is just after midnight on 24 December, by default in a browser first used the day before.
mock.timers.enable({ apis: ["Date"] });
const start = ({ stand = false, stored = null, first = "2026-12-23", throws = false } = {}) => {
  mock.timers.setTime(new Date(2026, 11, 24, 0, 1).getTime());
  els.clear();
  store.clear();
  listeners = {};
  standalone = stand;
  refused = throws;
  if (stored) store.set("install-hint", stored);
  if (first) store.set("first-day", first);
  startInstallHint();
  return get("install-hint");
};
const press = (line, label) => line.querySelectorAll("button").find((b) => b.getAttribute("aria-label") === label || b.textContent === label).listeners.click({ stopPropagation() {}, detail: 1 });

test("the install line shows after beforeinstallprompt from the second day of use, with its words and two buttons, never in a standalone window, and Install, × and appinstalled hide it for good", () => {
  // `first`: the stored first day; `shows`: after the event; `hidden`: after the row's press; `kept`: the stored press; `day`: the first
  // day stored after it all.
  const back = () => listeners.visibilitychange?.();
  const nextDay = () => {
    mock.timers.setTime(new Date(2026, 11, 25, 0, 1).getTime());
    back();
  };
  const installed = () => {
    listeners.appinstalled();
    back();
  };
  const rows = [
    { name: "the event shows it the day after the first", shows: true, hidden: false },
    { name: "a browser with no first day starts today", first: null, shows: false, hidden: true, day: "2026-12-24" },
    { name: "a later load on the first day keeps it hidden", first: "2026-12-24", act: back, shows: false, hidden: true, day: "2026-12-24" },
    { name: "a page left open shows it when looked at the next day", first: null, act: nextDay, shows: false, hidden: false, day: "2026-12-24" },
    { name: "a store that throws never shows it, not in a page left open to the next day either", throws: true, act: nextDay, shows: false, hidden: true },
    { name: "a standalone window never shows it", stand: true, shows: false, hidden: true },
    { name: "Install prompts and hides it for good", act: (line) => press(line, "Install"), shows: true, hidden: true, prompted: 1, kept: "1" },
    { name: "a later load after a press keeps it hidden", stored: "1", shows: false, hidden: true, kept: "1" },
    { name: "× hides it for good", act: (line) => press(line, "Dismiss"), shows: true, hidden: true, kept: "1" },
    { name: "appinstalled hides it", act: installed, shows: true, hidden: true },
  ];
  for (const { name, stand, stored, first, throws, act = () => {}, shows, hidden, prompted = 0, kept = null, day = "2026-12-23" } of rows) {
    const line = start({ stand, stored, first, throws });
    assert.equal(line.hidden, true, `${name}: nothing before the event`);
    const event = promptEvent();
    listeners.beforeinstallprompt?.(event);
    assert.equal(line.hidden, !shows, name);
    if (shows) {
      assert.equal(event.prevented, 1, `${name}: Chrome's own mini-bar is held back`);
      assert.match(line.textContent, /Install plotkeeper as an app: its own window and a Dock badge/);
      assert.deepEqual(line.querySelectorAll("button").map((b) => b.textContent), ["Install", "×"]);
    }
    act(line);
    assert.equal(line.hidden, hidden, name);
    assert.equal(event.prompted, prompted, name);
    assert.equal(store.get("install-hint") ?? null, kept, name);
    assert.equal(store.get("first-day"), day, name);
  }
});

test("the Dock badge follows the needs-you count and clears at 0", () => {
  badges.length = 0;
  setBadge(3);
  setBadge(1);
  setBadge(0);
  assert.deepEqual(badges, [3, 1, "clear"]);
});

test("launchQueue applies a #session= link through the address", () => {
  let consumer;
  /** @type {any} */ (globalThis.window).launchQueue = { setConsumer: (run) => (consumer = run) };
  startLaunchQueue();
  consumer({ targetURL: "http://127.0.0.1:47800/#session=s2" });
  assert.equal(location.hash, "#session=s2");
  consumer({ targetURL: "http://127.0.0.1:47800/" });
  assert.equal(location.hash, "#session=s2", "a launch with no address changes nothing");
});

test("the port line shows only off 47800", () => {
  els.clear();
  startPortLine();
  assert.equal(get("port-line").hidden, true);
  els.clear();
  /** @type {any} */ (location).port = "47801";
  startPortLine();
  assert.equal(get("port-line").hidden, false);
  assert.equal(get("port-line").textContent, "plotkeeper is on port 47801: an installed app window opens 47800");
});

test("with both notices due only the install line shows, and the port line follows once it is dismissed or the app installed", () => {
  for (const act of [(line) => press(line, "Dismiss"), (line) => press(line, "Install"), () => listeners.appinstalled()]) {
    const line = start();
    /** @type {any} */ (location).port = "47801";
    startPortLine();
    assert.equal(get("port-line").hidden, false, "no install offer yet: the port line shows");
    listeners.beforeinstallprompt(promptEvent());
    assert.equal(line.hidden, false);
    assert.equal(get("port-line").hidden, true, "the install line wins");
    act(line);
    assert.equal(line.hidden, true);
    assert.equal(get("port-line").hidden, false, "the port line shows when the install line is gone");
  }
  /** @type {any} */ (location).port = "47800";
});
