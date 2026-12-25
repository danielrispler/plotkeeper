// What the playable's checks share: the scene built as a playable, and a visitor to it in Chrome, with a mouse or a finger.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, test } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import { startChrome, until } from "./chrome.mjs";
import { linesOf } from "./player/replies.mjs";

/** Runs `build.mjs`, or the one at `tool`, on what is `given`. */
export const build = (scene, { tool = join(import.meta.dirname, "build.mjs") }, ...given) => spawnSync(process.execPath, [tool, ...given], { encoding: "utf8", env: { ...process.env, TMPDIR: scene.work } });

const layouts = {
  wide: { positions: { cart: [0, 0], checkout: [300, 0], orders: [600, 0], mail: [0, 150], back: [300, 150] }, widths: { cart: 214 }, heights: { cart: 76 } },
  phone: { positions: { cart: [0, 0], checkout: [240, 0], orders: [0, 150], mail: [240, 150], back: [0, 300] } },
};
/** Builds `recording` into the folder `name` of the scene's, with an arrangement for the parts the scene has. */
export function playFrom(scene, recording, name) {
  const { status, stdout, stderr } = build(scene, {}, recording, "--out", join(scene.work, name), "--longest-wait", "3");
  assert.equal(status, 0, stdout + stderr);
  writeFileSync(join(scene.work, name, "layouts.json"), JSON.stringify(layouts));
}

/** The tape in `folder` again, each line as what `change` gives of its cut gives it. */
export function cutTape(folder, change) {
  const path = join(folder, "tape.jsonl");
  const each = change(JSON.parse(readFileSync(join(folder, "cut.json"), "utf8")));
  writeFileSync(path, linesOf(readFileSync(path, "utf8")).map((line) => `${JSON.stringify(each(line))}\n`).join(""));
}
/** The page around a frame of `src`, which notes what it is told and is long enough to scroll. */
export const around = (src, width, height) => `<!doctype html><meta name="viewport" content="width=device-width"><body style="margin: 0; height: 4000px">
<script>const told = [];</script><iframe id="demo" src="${src}" style="border: 0; display: block; margin-top: 60px; width: ${width}px; height: ${height}px"></iframe>
<script>const frame = document.getElementById("demo"); const drawn = () => { const all = (selector) => [...frame.contentDocument.querySelectorAll("#map " + selector)]; return { plates: all(".plate").length, agents: all(".avatar[data-on-plate]").map(({ dataset }) => dataset.agent).sort() }; };
for (const name of ["ready", "state", "arranged"]) frame.addEventListener(name, () => told.push([name, frame.contentWindow.demo.state(), frame.contentWindow.demo.parts(), drawn(), frame.contentWindow.demo.agents()]));</script>`;

// What is wrong at any moment, noted in the page itself: a second without an agent, the clock moving while something is open, an agent that
// travels while the recording jumps, and a page that was loaded anew.
export const watching = `import(new URL("player/player.mjs", document.baseURI)).then(async ({ player }) => {
  window.player = player;
  await player.drawn;
  const wrong = (window.wrong = []);
  let [seen, was] = [performance.now(), null];
  // Between two looks, one can close and the next open.
  player.onState(() => { was = null; });
  setInterval(() => {
    const [now, state] = [performance.now(), player.state()];
    if ([...document.querySelectorAll("#map .avatar, #map .crew-count")].some((node) => node.checkVisibility())) seen = now;
    else if (now - seen > 1000) { wrong.push("a second without an agent"); seen = now; }
    // A jump that was on its way as something opened moves it once; time that passes moves it from each look to the next.
    const moves = state.open && was?.open === state.open && was.recorded !== player.recorded();
    if (moves && was.moves) wrong.push("the clock moves while something is open");
    was = { ...state, recorded: player.recorded(), moves };
  }, 100);
  new MutationObserver((changes) => {
    if (!player.state().open && player.state().clock !== "playing" && changes.some(({ target }) => target.classList.contains("travels"))) wrong.push("an agent travels in a jump");
  }).observe(document.getElementById("map"), { subtree: true, attributes: true, attributeFilter: ["class"] });
  return true;
})`;

const walks = [];
/** A walk of a check, which `walkAll` runs beside the others. Each has a Chrome of its own, since only one window of a Chrome has the focus. */
export const walk = (what, run) => void walks.push([what, run]);
export const walkAll = (what, timeout) => describe(what, { concurrency: 4 }, () => {
  for (const [each, run] of walks) test(each, { timeout }, run);
});

/**
 * Opens `path` of the `server` in a Chrome of its own, whose profile goes with the `scene`; `ready` gets its tab before. `js` runs in the
 * playable's window, `outside` in the page around it.
 */
export async function openAt(t, { scene, server }, path, given, ready) {
  const profile = join(scene.work, `chrome-${t.name}`);
  mkdirSync(profile);
  const chrome = await startChrome(profile);
  t.after(() => chrome.stop());
  const tab = await chrome.tab(given);
  await tab.send("Network.enable");
  await ready(tab);
  await tab.send("Page.navigate", { url: server.origin + path });
  await tab.send("Page.bringToFront");
  const framed = !path.includes("play/");
  const js = framed ? (expression) => tab.js(`document.getElementById("demo").contentWindow.eval(${JSON.stringify(expression)})`) : tab.js;
  await until("the playable", () => js("!!window.demo").catch(() => false));
  return { tab, js, outside: tab.js };
}

/** A visitor at `path` with a mouse or a finger, who notes what is wrong. */
export async function visit(t, at, path, { width, height, visitor, media }) {
  const errors = [];
  const heard = (method, params) => {
    if (method === "Runtime.exceptionThrown") errors.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    if (method === "Runtime.consoleAPICalled" && params.type === "error") errors.push(params.args.map(({ value, description }) => value ?? description).join(" "));
    if (method === "Network.requestWillBeSent" && !params.request.url.startsWith("data:") && (!params.request.url.startsWith(at.server.origin) || params.request.method !== "GET")) errors.push(`asked ${params.request.url}`);
  };
  const page = await openAt(t, at, path, { heard, width, height, visitor }, (tab) => media && tab.send("Emulation.setEmulatedMedia", { features: [media] }));
  await page.js(watching);
  return { ...page, errors, visitor };
}

// Where the middle of `selector` can be pressed, in the outermost page; null when something else is there, or it is out of view.
export const spotOf = ({ js }, selector) => js(`(() => {
  const node = document.querySelector(${JSON.stringify(selector)});
  // A panel scrolls, the map doesn't.
  if (!node?.closest(".map-canvas")) node?.scrollIntoView({ block: "nearest" });
  const { x, y, width, height } = node?.getBoundingClientRect() ?? {};
  const [left, top] = [x + width / 2, y + height / 2];
  const over = node && document.elementFromPoint(left, top);
  const frame = window.frameElement?.getBoundingClientRect() ?? { x: 0, y: 0 };
  return over && (node.contains(over) || over.contains(node)) && top + frame.y < parent.innerHeight ? [left + frame.x, top + frame.y] : null;
})()`);

export async function touch({ tab }, points) {
  for (const [i, [x, y]] of points.entries()) {
    await tab.send("Input.dispatchTouchEvent", { type: i ? "touchMove" : "touchStart", touchPoints: [{ x, y }] });
    await delay(16);
  }
  await tab.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
}
export async function drag({ tab }, points) {
  const [last] = points.slice(-1);
  const send = (type, [x, y], buttons) => tab.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons, clickCount: 1 });
  await tab.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: points[0][0], y: points[0][1] });
  await send("mousePressed", points[0], 1);
  // As long as a person holds it.
  await delay(60);
  for (const point of points.slice(1)) await send("mouseMoved", point, 1);
  await send("mouseReleased", last, 0);
}
export const pressAt = (page, spot) => (page.visitor === "touch" ? touch : drag)(page, [spot]);
export async function press(page, selector) {
  const spot = await until(`${selector} in reach`, () => spotOf(page, selector), 5000);
  await pressAt(page, spot);
}
export async function key({ tab }, name, code = name, text = undefined) {
  const keyed = { key: name, code, text, windowsVirtualKeyCode: { Escape: 27, Tab: 9, Enter: 13, s: 83 }[name] };
  await tab.send("Input.dispatchKeyEvent", { type: "keyDown", ...keyed });
  await tab.send("Input.dispatchKeyEvent", { type: "keyUp", ...keyed });
}

export const state = ({ js }) => js("player.state()");
/** Runs `call` of the playable's `demo`, as the page around the frame does. */
export const demo = (page, call) => page.outside(`frame.contentWindow.demo.${call}`);
/** What stands over the open explanation's step, "" with none. */
export const step = ({ js }) => js(`document.querySelector("#map-brief.open .brief-kick")?.innerText ?? ""`);
export const lastStep = (page) => until("Could break", async () => /could break/i.test(await step(page)) && page.js(`!document.querySelector(".brief-cols.swap")`), 5000);
export const opens = (page, open, by = "visitor") => until(`${open ?? "nothing"} open by ${by}`, async () => {
  const now = await state(page);
  return now.open === open && now.by === (open && by);
}, 5000);
// What fades in is the card in the panel.
export const whole = (page, panel) => until(`${panel} whole`, () => page.js(`(() => { const card = document.querySelector("${panel} .glass, ${panel}.glass"); return card && getComputedStyle(card).opacity === "1" })()`), 2000);
export const plate = (id) => `#map .plate[data-id="${id}"] .plate-open`;
export const heading = (page) => page.js(`document.querySelector("#map-sheet h2, #map-sheet h3")?.textContent`);
