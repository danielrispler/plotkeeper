// The playable in Chrome (spec #1608, "Testing Decisions"), with `npm run demo:check`: the scene is recorded and built, then walked as a
// visitor does, with a mouse and with a finger, on a page of its own and in a frame, for two rounds. No focus is made up: a frame's first press
// is also what gives it the focus.
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { cpSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, describe, test } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import { until } from "./chrome.mjs";
import { makeScene, recordScene } from "./scene.mjs";
import { serve } from "./serve.mjs";
import { around, build, cutTape, drag, heading, key, opens, plate, playFrom, press, pressAt, spotOf, state, touch, visit, watching, whole } from "./visitor.mjs";

const seconds = 10;
let scene, recording, server;
// Walked side by side, each in a Chrome of its own, since only one window of a Chrome has the focus.
const walks = [];
const walk = (what, run) => walks.push([what, run]);
const site = () => ({ work: scene.work, origin: server.origin });

for (const signal of ["SIGINT", "SIGTERM"]) process.once(signal, () => process.exit(1));

before(async () => {
  scene = makeScene();
  recording = await recordScene(scene, seconds);
  // The same session with its change ready only 4 s in, and without the replies that the player never gives.
  const late = join(scene.work, "late");
  cpSync(recording, late, { recursive: true });
  cutTape(late, ({ from }) => (line) => {
    if (line.name === "map_state" && line.at < from + 4000) for (const pr of line.body.ready) pr.brief = null;
    if (["pr_ratify", "pr_map_review"].includes(line.name)) return { kind: "left-out", name: line.name, at: line.at };
    return line;
  });
  playFrom(scene, recording, "play");
  playFrom(scene, late, "late-play");
  server = await serve(scene.work, { "/mouse": around("/play/?embed", 1120, 700), "/finger": around("/play/?embed&strip=off", 390, 700), "/led": around("/late-play/?embed", 1120, 700) });
});

after(() => {
  server?.close();
  scene?.stop();
});

// Every part in reach, and an agent, whose part is told instead of its session.
async function pressParts(page) {
  let pressed = 0;
  for (const part of await page.js(`[...document.querySelectorAll("#map .plate[data-id]")].map(({ dataset }) => dataset.id)`)) {
    const spot = await spotOf(page, plate(part));
    if (!spot) continue;
    await pressAt(page, spot);
    await opens(page, "part");
    await whole(page, "#map-sheet");
    assert.equal(await heading(page), await page.js(`document.querySelector('${plate(part)} .plate-name').textContent`), part);
    await press(page, "#map-sheet .sheet-close");
    await opens(page, null);
    pressed++;
  }
  assert(pressed >= 2, `only ${pressed} parts in reach`);
  // Where they stand changes until one is pressed.
  await page.js("player.pause()");
  const agent = await until("an agent in reach", async () => {
    for (const id of await page.js(`[...document.querySelectorAll("#map .plate:has(.avatar[data-on-plate])")].map(({ dataset }) => dataset.id)`)) {
      const spot = await spotOf(page, `#map .plate[data-id="${id}"] .avatar[data-on-plate]`);
      if (spot) return { id, spot };
    }
    await page.js("player.play()");
    await delay(400);
    await page.js("player.pause()");
  }, 8000);
  await pressAt(page, agent.spot);
  await opens(page, "part");
  await whole(page, "#map-sheet");
  assert.equal(await heading(page), await page.js(`document.querySelector('${plate(agent.id)} .plate-name').textContent`), "an agent opens its part");
  await press(page, "#map-sheet .sheet-close");
  await page.js("player.play()");
}

// The change opens at its first step, ends on "Could break" and closes to the map; so again after it was left at another step.
async function readChange(page) {
  const kick = () => page.js(`document.querySelector("#map-brief .brief-kick")?.textContent`);
  const answered = async () => {
    await press(page, "#map-brief .brief-opt");
    await press(page, "#brief-next");
    await press(page, "#brief-next");
    await until("the last step", async () => /Could break/i.test(await kick()), 3000);
  };
  for (const leaves of ["#map-brief .brief-leave", "#brief-next"]) {
    await press(page, ".tray-row[data-pr]");
    await opens(page, "change");
    await until("the explanation, whole", () => page.js(`getComputedStyle(document.getElementById("map-brief")).opacity === "1"`), 2000);
    assert.match(await kick(), /#7\s*Now/i, "its first step");
    if (await page.js(`!!document.querySelector("#map-brief .brief-opt:not(:disabled)")`)) await answered();
    else await press(page, "#brief-next");
    assert.match(await page.js(`document.getElementById("brief-next").textContent`), /Done/);
    await press(page, leaves);
    await opens(page, null);
    assert.equal(await page.js(`document.getElementById("map-panel").checkVisibility()`), false, "it closes to the map");
  }
}

async function twoRounds(page) {
  // Nobody presses anything: the first round goes over into the second.
  const start = await page.js("player.recorded()");
  const page_time = await page.js("Date.now()");
  await page.js("window.same = true");
  let last = start;
  await until("the second round", async () => {
    const now = await page.js("player.recorded()");
    const over = now < last;
    last = now;
    return over;
  }, seconds * 1000 + 5000);
  assert(await page.js("Date.now()") > page_time, "the page's time goes on");
  await pressParts(page);
  await readChange(page);
  // Now that something was opened, it ends, with everything still open to press.
  await until("the end", async () => (await state(page)).clock === "ended", seconds * 1000 + 5000);
  await pressParts(page);
  await press(page, ".tray-row[data-pr]");
  await opens(page, "change");
  await page.js("player.replay()");
  await until("it plays again", async () => { const now = await state(page); return now.clock === "playing" && now.open === null; }, 3000);
  assert(await page.js("player.recorded()") - start < 3000, "from its start");
}

async function clean(page) {
  assert.deepEqual(page.errors, []);
  assert.deepEqual(await page.js("window.wrong"), []);
  assert.deepEqual(await page.js("player.misses"), []);
  assert.equal(await page.js("window.same"), true, "the page was never loaded again");
  const kept = await page.tab.send("DOMStorage.getDOMStorageItems", { storageId: { securityOrigin: server.origin, isLocalStorage: true } });
  const { cookies } = await page.tab.send("Network.getCookies");
  assert.deepEqual([kept.entries, cookies, (await page.outside("indexedDB.databases()"))], [[], [], []], "nothing is stored");
}

for (const [what, path, given] of [
  ["on a computer", "/play/", { width: 1440, height: 900, visitor: "mouse" }],
  ["on a phone", "/play/", { width: 390, height: 844, visitor: "touch" }],
  ["in a frame", "/mouse", { width: 1300, height: 900, visitor: "mouse" }],
]) {
  walk(`two rounds ${what}`, async (t) => {
    const page = await visit(t, site(), path, given);
    await twoRounds(page);
    await clean(page);
  });
}

// ---- A visitor's keyboard, Pause and reduced motion.

walk("the keys that pass, and what opens while it is paused", async (t) => {
  const page = await visit(t, site(), "/play/", { width: 1440, height: 900, visitor: "mouse" });
  await page.js("player.pause()");
  assert.deepEqual(await state(page), { clock: "playing", paused: true, open: null, by: null });
  const stood = await page.js("player.recorded()");
  await press(page, plate("cart"));
  await opens(page, "part");
  await whole(page, "#map-sheet");
  // The keyboard's focus on a control opens its hint, and a single Escape still closes the part.
  await key(page, "Tab");
  await page.js(`document.querySelector("#map-sheet .sheet-close").focus()`);
  await until("a hint", () => page.js(`!!document.querySelector('[popover="hint"]:popover-open')`), 3000);
  await key(page, "Escape");
  await opens(page, null);
  // Its own keys are the product's: this one opens its palette.
  await page.tab.send("Input.dispatchKeyEvent", { type: "keyDown", key: "k", code: "KeyK", windowsVirtualKeyCode: 75, modifiers: 4 });
  await page.tab.send("Input.dispatchKeyEvent", { type: "keyDown", key: "p", code: "KeyP", windowsVirtualKeyCode: 80, modifiers: 12 });
  await delay(300);
  assert.equal(await page.js(`document.getElementById("palette").matches(":popover-open")`), false, "no shortcut");
  // Enter on the part that has the focus opens it.
  await page.js(`document.querySelector('${plate("cart")}').focus()`);
  await key(page, "Enter", "Enter", "\r");
  await opens(page, "part");
  await key(page, "Escape");
  await opens(page, null);
  assert.equal(await page.js("player.recorded()"), stood, "Pause holds the clock");
  await page.js("player.play()");
  await until("it goes on", async () => await page.js("player.recorded()") > stood, 2000);
  assert.deepEqual(page.errors, []);
});

walk("with reduced motion it stands still on its first frame until Play", async (t) => {
  const page = await visit(t, site(), "/play/", { width: 1440, height: 900, visitor: "mouse", media: { name: "prefers-reduced-motion", value: "reduce" } });
  const { from } = JSON.parse(readFileSync(join(recording, "cut.json"), "utf8"));
  await delay(1000);
  assert.deepEqual([await state(page), await page.js("player.recorded()")], [{ clock: "playing", paused: true, open: null, by: null }, from]);
  assert.equal(await page.js("document.getAnimations().filter(({ playState, effect }) => playState === 'running' && effect.target.closest('.map-canvas')).length"), 0);
  await page.js("player.play()");
  await until("it plays", async () => await page.js("player.recorded()") > from, 2000);
  assert.deepEqual(page.errors, []);
});

// ---- In a frame.

// A plate's left edge and its middle: one with much to say grows up and down.
const place = (page, id) => page.js(`(({ x, y, height }) => [x, y + height / 2])(document.querySelector('#map .plate[data-id="${id}"]').getBoundingClientRect())`);
const demo = (page, call) => page.outside(`frame.contentWindow.demo.${call}`);
const near = (got, wanted, what) => assert(got.every((n, i) => Math.abs(n - wanted[i]) < 1.5), `${what}: ${got} is not ${wanted}`);
const told = (page, name) => page.outside(`told.filter(([what]) => what === "${name}")`);
// A spot of the bare map, in the outermost page.
const bare = (page) => page.js(`(() => {
  const { x, y } = window.frameElement.getBoundingClientRect();
  for (let top = 150; top < innerHeight; top += 20) for (let left = 40; left < innerWidth - 300; left += 20) {
    if (document.elementFromPoint(left, top)?.matches(".map-canvas, .map-world, .map-links") && document.elementFromPoint(left + 60, top + 20)?.closest(".map-canvas")) return [x + left, y + top];
  }
})()`);

walk("a frame leaves the scroll to the page around it, and its first press works", async (t) => {
  const page = await visit(t, site(), "/mouse", { width: 1300, height: 900, visitor: "mouse" });
  await page.js("player.pause()");
  const [stood, spot] = [await place(page, "cart"), await bare(page)];
  await page.tab.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: spot[0], y: spot[1], deltaX: 0, deltaY: 50 });
  await until("the page scrolls", async () => await page.outside("scrollY") === 50, 2000);
  near(await place(page, "cart"), stood, "a wheel leaves the map");
  const [x, y] = await bare(page);
  const pull = [[x, y], [x + 20, y + 5], [x + 60, y + 20]];
  await drag(page, pull);
  near(await place(page, "cart"), stood, "the bare map before a press");
  await page.tab.send("Page.reload");
  await until("the playable", () => page.js("!!window.demo").catch(() => false));
  await page.js(watching);
  await page.js("player.pause()");
  await page.js(`addEventListener("focus", ({ target }) => { if (target === window) window.wrong.push("the page hears of the focus"); }, true)`);
  assert.equal(await page.js("document.hasFocus()"), false, "the frame has no focus yet");
  await press(page, plate("cart"));
  await opens(page, "part");
  await press(page, "#map-sheet .sheet-close");
  await opens(page, null);
  await drag(page, pull);
  const moved = [stood[0] + 60, stood[1] + 20];
  near(await place(page, "cart"), moved, "the bare map after a press");
  await press(page, plate("cart"));
  await opens(page, "part");
  await press(page, "#map-sheet .sheet-close");
  await opens(page, null);
  await delay(600);
  near(await place(page, "cart"), moved, "a map that was moved by hand stays");
  assert.equal((await told(page, "ready")).length, 1);
  assert.deepEqual([page.errors, await page.js("window.wrong")], [[], []]);
});

walk("a finger that swipes up from a part scrolls the page around the frame", async (t) => {
  const page = await visit(t, site(), "/finger", { width: 390, height: 844, visitor: "touch" });
  const [x, y] = await spotOf(page, plate("cart"));
  await touch(page, Array.from({ length: 12 }, (_, i) => [x, y - i * 15]));
  let [last, now] = [0, 0];
  // Until it glides no more: a finger down on a page that still moves only stops it.
  await until("the page has scrolled", async () => {
    [last, now] = [now, await page.outside("scrollY")];
    await delay(100);
    return now > 50 && now === last;
  }, 4000);
  assert.equal((await state(page)).open, null, "a swipe is no press");
  await press(page, plate("cart"));
  await opens(page, "part");
  assert.deepEqual(page.errors, []);
});

const words = (page) => page.js(`document.querySelector("#map-brief.open .brief-kick")?.textContent ?? ""`);
const lastStep = (page) => until("its last step", async () => /Could break/i.test(await words(page)), 5000);
const ledTo = { x: 200, y: 150, scale: 0.8 };
async function isLed(page, what) {
  const [left, top, , height] = (await demo(page, "parts()")).cart;
  near(await place(page, "cart"), [ledTo.x + left * ledTo.scale, ledTo.y + (top + height / 2) * ledTo.scale], what);
}

async function leadsTheCamera(page) {
  await demo(page, `camera(${JSON.stringify(ledTo)})`);
  await isLed(page, "led, at once");
  await demo(page, 'open("cart")');
  await opens(page, "part", "page");
  await whole(page, "#map-sheet");
  await isLed(page, "beside a part");
  await demo(page, 'open("stock")');
  await until("a part in a closed zone", async () => await heading(page) === "Stock", 2000);
  await demo(page, "close()");
  await opens(page, null);
  const here = await demo(page, "agents()");
  assert.deepEqual(here.map(({ session }) => session).sort(), ["demo-1", "demo-2", "demo-3"]);
  assert(here.every(({ part, colour }) => scene.parts.includes(part) && /^#|^\w+\(/.test(colour)), JSON.stringify(here));
}

async function opensTheChange(page) {
  // It isn't ready yet, and one that was called off never opens.
  assert.equal(await page.js("player.change()"), null);
  assert.deepEqual([await demo(page, 'light("risk")'), await demo(page, "light(null)")], [["orders"], []], "what it could break is lit already");
  await demo(page, 'openChange("last")');
  await demo(page, "close()");
  await delay(1500);
  assert((await told(page, "state")).every(([, { open }]) => open !== "change"), "called off");
  await demo(page, "replay()");
  await delay(600);
  await demo(page, "pause()");
  await demo(page, 'openChange("last")');
  await opens(page, "change", "page");
  await lastStep(page);
  assert.equal((await state(page)).paused, true, "it stays paused");
  await isLed(page, "over the explanation's own framing");
  await demo(page, "close()");
  await opens(page, null);
  await demo(page, "play()");
  // A visitor's explanation frames its own parts, keeps its step, and gives the camera back.
  await press(page, ".tray-row[data-pr]");
  await opens(page, "change");
  await delay(600);
  await assert.rejects(() => isLed(page, "a visitor reads"));
  await demo(page, 'openChange("last")');
  await delay(300);
  assert.match(await words(page), /Now/i);
  await press(page, "#map-brief .brief-leave");
  await opens(page, null);
  await delay(600);
  await isLed(page, "after the explanation");
}

async function resizes(page) {
  const size = (name, px) => page.outside(`void (frame.style.${name} = "${px}px")`);
  await size("height", 660);
  await delay(300);
  await isLed(page, "in a lower frame");
  assert.equal((await told(page, "arranged")).length, 0);
  await size("width", 500);
  await until("the other arrangement", async () => (await told(page, "arranged")).length, 5000);
  const [[, , parts], ...more] = await told(page, "arranged");
  assert.deepEqual(more, []);
  assert.deepEqual(parts.orders.slice(0, 2), [parts.cart[0], parts.checkout[1] + 150], "it tells of the new places");
  await isLed(page, "in the other arrangement");
}

async function holds(page) {
  await page.js("player.pause()");
  await demo(page, "play()");
  assert.equal((await state(page)).paused, true, "a visitor's own Pause wins");
  await page.js("player.play()");
  await demo(page, "covered(true)");
  const stood = await page.js("player.recorded()");
  assert.equal(await page.js("document.getAnimations().filter(({ playState }) => playState === 'running').length"), 0);
  await delay(300);
  assert.deepEqual([(await state(page)).clock, await page.js("player.recorded()")], ["waiting", stood]);
  await demo(page, "covered(false)");
  assert.equal((await state(page)).clock, "playing");
}

walk("the page around a frame leads it, and is no visitor", async (t) => {
  const page = await visit(t, site(), "/led", { width: 1300, height: 900, visitor: "mouse" });
  await leadsTheCamera(page);
  assert.equal(await page.outside("document.activeElement === frame"), false, "the focus stays outside");
  // Nothing a visitor opened: it goes round. Meanwhile the change becomes ready, and is told.
  await page.js(`window.heard = []; player.onState(() => heard.push([player.state().clock, player.change()]))`);
  let last = 0;
  await until("another round", async () => {
    const now = await page.js("player.recorded()");
    const over = now < last;
    last = now;
    return over;
  }, seconds * 1000 + 5000);
  assert((await page.js("heard")).some(([clock, change]) => clock === "playing" && change === 7), "a change that is ready is told as it is");
  await opensTheChange(page);
  await resizes(page);
  await holds(page);
  const states = (await told(page, "state")).map(([, said]) => JSON.stringify(said));
  assert(states.every((said, i) => said !== states[i - 1]), "one event for each change");
  assert.deepEqual([page.errors, await page.js("window.wrong"), await page.js("player.misses")], [[], [], []]);
});

walk("a height of its own moves no camera", async (t) => {
  const page = await visit(t, site(), "/mouse", { width: 1300, height: 900, visitor: "mouse" });
  const foot = () => page.js(`innerHeight; document.documentElement.clientHeight - document.getElementById("map-tray").getBoundingClientRect().bottom`);
  const [stood, under] = [await place(page, "cart"), await foot()];
  await page.outside(`void (frame.style.height = "660px")`);
  await delay(600);
  near(await place(page, "cart"), stood, "the map");
  near([await foot()], [under], "the panels stay at the foot");
  assert.deepEqual(page.errors, []);
});

describe("someone at the playable", { concurrency: 4 }, () => {
  for (const [what, run] of walks) test(what, { timeout: 180_000 }, run);
});

test("a recording that may not be published is refused, with what and where", () => {
  const refused = (name, spoil) => {
    const folder = join(scene.work, name);
    cpSync(recording, folder, { recursive: true });
    spoil(folder);
    const { status, stderr } = build(scene, folder, "--out", join(scene.work, `${name}-play`));
    assert.equal(status, 1, name);
    return stderr;
  };
  const changed = (name, change) => refused(name, (folder) => cutTape(folder, () => (line) => change(line) ?? line));
  assert.match(changed("private", (line) => { if (line.name === "map_history") line.body.note = "Ask kim@example.com"; }), /recording\.json\.lines\[\d+\]\.body\.note: an email, kim@example\.com/);
  assert.match(changed("elsewhere", (line) => { if (line.name === "pr_brief") line.body.brief.brief.chapters[0].steps.pop(); }), /#7 ends on "Now"/);
  assert.match(refused("uneven", (folder) => {
    const { from, to } = JSON.parse(readFileSync(join(folder, "cut.json"), "utf8"));
    writeFileSync(join(folder, "cut.json"), JSON.stringify({ from, to, pairs: [[from, 0], [to, 1000]] }));
  }), /cut\.json: from \d+ to \d+ .* only a wait may be/);
  assert.match(refused("heavy", (folder) => writeFileSync(join(folder, "page/main.js"), `${readFileSync(join(folder, "page/main.js"), "utf8")}\nexport const heavy = "${randomBytes(300_000).toString("hex")}";`)), /the first load is \d+ KB compressed, over 500 KB: main\.js/);
});
