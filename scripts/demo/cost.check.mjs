// What the playable costs a visitor's machine (spec #1608, "What it costs"), with `npm run demo:check`: Chrome with its processor slowed four
// times, on a page of a phone's size and in a frame of a computer's. Prints what it measured. Run it while nothing else is busy.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import { startChrome, until } from "./chrome.mjs";
import { makeScene, recordScene } from "./scene.mjs";
import { serve } from "./serve.mjs";

const limits = { "map drawn, ms": 3000, "longest task while loading, ms": 300, "main thread playing, %": 15, "main thread scrolled away, %": 1, "main thread hidden, %": 1, "main thread covered, %": 1 };
let scene, server;

for (const signal of ["SIGINT", "SIGTERM"]) process.once(signal, () => process.exit(1));

before(async () => {
  scene = makeScene();
  const folder = join(scene.work, "play");
  const { status, stderr } = spawnSync(process.execPath, [join(import.meta.dirname, "build.mjs"), await recordScene(scene, 10), "--out", folder, "--longest-wait", "3"], { encoding: "utf8", env: { ...process.env, TMPDIR: scene.work } });
  assert.equal(status, 0, stderr);
  const around = `<!doctype html><meta name="viewport" content="width=device-width"><body style="margin: 0; height: 5000px"><iframe id="demo" src="/?embed&strip=off" style="border: 0; display: block; width: 1440px; height: 900px"></iframe>`;
  server = await serve(folder, { "/frame": around, "/blank": "<!doctype html>" });
});
after(() => {
  server?.close();
  scene?.stop();
});

const script = `window.longest = 0;
new PerformanceObserver((list) => { for (const { duration } of list.getEntries()) window.longest = Math.max(window.longest, duration); }).observe({ type: "longtask", buffered: true });`;
const megabits = 1_000_000 / 8;

async function open(t, path, width, height) {
  const profile = join(scene.work, `chrome-${width}`);
  mkdirSync(profile);
  const chrome = await startChrome(profile);
  t.after(() => chrome.stop());
  const tab = await chrome.tab({ script, width, height, visitor: "mouse" });
  await tab.send("Network.enable");
  await tab.send("Performance.enable");
  await tab.send("Network.emulateNetworkConditions", { offline: false, latency: 70, downloadThroughput: 9 * megabits, uploadThroughput: 9 * megabits });
  await tab.send("Emulation.setCPUThrottlingRate", { rate: 4 });
  await tab.send("Page.navigate", { url: server.origin + path });
  const own = path === "/" ? "window" : `document.getElementById("demo").contentWindow`;
  const js = (expression) => tab.js(`${own}.eval(${JSON.stringify(expression)})`);
  await until("the playable", () => js("!!window.demo").catch(() => false));
  return { tab, js };
}

// The share of `seconds` that the main thread works, for the page around the frame and the playable together, once what a change set off is over.
async function busy({ tab }, seconds) {
  await delay(1000);
  const read = async () => Object.fromEntries((await tab.send("Performance.getMetrics")).metrics.map(({ name, value }) => [name, value]));
  const from = await read();
  await delay(seconds * 1000);
  const to = await read();
  return ((to.TaskDuration - from.TaskDuration) / (to.Timestamp - from.Timestamp)) * 100;
}

async function idle(page) {
  const recorded = await page.js("player.recorded()");
  const figure = await busy(page, 5);
  assert.equal(await page.js("player.recorded()"), recorded, "the clock stands");
  return figure;
}

async function waits({ js }) {
  await js(`document.querySelector('#map .plate[data-id="cart"] .plate-open').click()`);
  await delay(1500);
  const recorded = await js("player.recorded()");
  await delay(500);
  assert.deepEqual([await js("player.state().clock"), await js("player.recorded()")], ["waiting", recorded]);
  const moving = `document.getAnimations().filter(({ playState, effect }) => playState === "running" && effect.target.closest(".map-canvas")).map(({ animationName }) => animationName)`;
  assert.deepEqual(await js(moving), [], "nothing moves on the map while it waits");
  await js("demo.close()");
}

async function measure(page, framed) {
  const { tab, js } = page;
  const got = {};
  got["map drawn, ms"] = await js(`import(new URL("player/player.mjs", document.baseURI)).then(async ({ player }) => {
    window.player = player;
    await player.drawn;
    return performance.now() + performance.timeOrigin - top.performance.timeOrigin;
  })`);
  got["longest task while loading, ms"] = Math.max(await tab.js("longest"), await js("longest"));
  // From here on with parts lit, which follow the agents.
  assert((await js(`demo.light("working")`)).length > 0);
  got["main thread playing, %"] = await busy(page, 6);
  await waits(page);
  await js("demo.covered(true)");
  got["main thread covered, %"] = await idle(page);
  await js("demo.covered(false)");
  if (framed) {
    await tab.js("scrollTo(0, 3000)");
    await delay(500);
    got["main thread scrolled away, %"] = await idle(page);
    await tab.js("scrollTo(0, 0)");
  }
  await tab.send("Runtime.evaluate", { expression: `window.open("/blank")`, userGesture: true });
  await until("the page is hidden", () => tab.js("document.hidden"), 3000);
  got["main thread hidden, %"] = await idle(page);
  return got;
}

for (const [what, path, width, height] of [["on a phone", "/", 390, 844], ["in a frame", "/frame", 1440, 900]]) {
  test(`what it costs ${what}`, { timeout: 120_000 }, async (t) => {
    const got = await measure(await open(t, path, width, height), path !== "/");
    for (const [name, figure] of Object.entries(got)) t.diagnostic(`${name}: ${figure.toFixed(figure < 10 ? 2 : 0)}, at most ${limits[name]}`);
    assert.deepEqual(Object.entries(got).filter(([name, figure]) => !(figure <= limits[name])), []);
  });
}
