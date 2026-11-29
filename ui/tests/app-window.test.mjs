// The installed app window (#885, spec #873): the install line, the Dock badge, a link sent to the open window and the port line.
// Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument } from "./dom.mjs";

const els = new Map();
const get = (id) => {
  if (!els.has(id)) els.set(id, Object.assign(new El("p"), { hidden: true }));
  return els.get(id);
};
globalThis.document = /** @type {any} */ (fakeDocument({ getElementById: get, body: new El("body") }));
/** @type {Record<string, (event?: any) => void>} */
let listeners = {};
let standalone = false;
const badges = [];
const store = new Map();
globalThis.localStorage = /** @type {any} */ ({ getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, String(v)) });
globalThis.matchMedia = /** @type {any} */ ((query) => ({ matches: query === "(display-mode: standalone)" && standalone }));
globalThis.window = /** @type {any} */ ({ addEventListener: (name, run) => (listeners[name] = run) });
globalThis.location = /** @type {any} */ ({ hash: "", port: "47800", pathname: "/", search: "" });
Object.defineProperty(globalThis, "navigator", { configurable: true, value: { setAppBadge: async (n) => badges.push(n), clearAppBadge: async () => badges.push("clear") } });
const { startInstallHint, setBadge, startLaunchQueue, startPortLine } = await import("../../dist/install-hint.js");

/** A `beforeinstallprompt` event: prevented and prompted calls are counted. */
const promptEvent = () => ({ prevented: 0, prompted: 0, preventDefault() { this.prevented++; }, prompt() { this.prompted++; return Promise.resolve(); } });
const start = ({ stand = false, stored = null } = {}) => {
  els.clear();
  store.clear();
  listeners = {};
  standalone = stand;
  if (stored) store.set("install-hint", stored);
  startInstallHint();
  return get("install-hint");
};
const press = (line, label) => line.querySelectorAll("button").find((b) => b.getAttribute("aria-label") === label || b.textContent === label).listeners.click({ stopPropagation() {}, detail: 1 });

test("the install line shows only after beforeinstallprompt, with its words and two buttons", () => {
  const line = start();
  assert.equal(line.hidden, true, "nothing before the event");
  const event = promptEvent();
  listeners.beforeinstallprompt(event);
  assert.equal(event.prevented, 1, "Chrome's own mini-bar is held back");
  assert.equal(line.hidden, false);
  assert.match(line.textContent, /Install plotkeeper as an app: its own window and a Dock badge/);
  assert.deepEqual(line.querySelectorAll("button").map((b) => b.textContent), ["Install", "×"]);
});

test("the install line never shows in a standalone window", () => {
  const line = start({ stand: true });
  listeners.beforeinstallprompt?.(promptEvent());
  assert.equal(line.hidden, true);
});

test("Install prompts and is gone for good; so is ×; appinstalled hides it", () => {
  let line = start();
  const event = promptEvent();
  listeners.beforeinstallprompt(event);
  press(line, "Install");
  assert.equal(event.prompted, 1);
  assert.equal(line.hidden, true);
  assert.equal(store.get("install-hint"), "1");
  // A later load: the stored press keeps it hidden even after the event.
  line = start({ stored: "1" });
  listeners.beforeinstallprompt?.(promptEvent());
  assert.equal(line.hidden, true, "Install was pressed before");

  line = start();
  listeners.beforeinstallprompt(promptEvent());
  press(line, "Dismiss");
  assert.deepEqual([line.hidden, store.get("install-hint")], [true, "1"]);

  line = start();
  listeners.beforeinstallprompt(promptEvent());
  assert.equal(line.hidden, false);
  listeners.appinstalled();
  assert.equal(line.hidden, true);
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
