// The playable in Chrome (spec #1608, "Testing Decisions"), with `npm run demo:check`: the scene is recorded and built, then walked as a
// visitor does, with a mouse and with a finger, on a page of its own and in a frame, for two rounds. No focus is made up: a frame's first press
// is also what gives it the focus.
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { appendFileSync, cpSync, readFileSync, symlinkSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { after, before, test } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import { until } from "./chrome.mjs";
import { linesOf } from "./player/replies.mjs";
import { makeScene, recordScene } from "./scene.mjs";
import { serve } from "./serve.mjs";
import { around, build, cutTape, demo, drag, heading, key, lastStep, opens, plate, playFrom, press, pressAt, spotOf, state, step, touch, visit, walk, walkAll, watching, whole } from "./visitor.mjs";

const seconds = 10;
let scene, recording, server, landed, turns;

for (const signal of ["SIGINT", "SIGTERM"]) process.once(signal, () => process.exit(1));

before(async () => {
  scene = makeScene();
  recording = await recordScene(scene, seconds);
  const late = join(scene.work, "late");
  cpSync(recording, late, { recursive: true });
  comesLate(late);
  const inTurn = join(scene.work, "in-turn");
  cpSync(recording, inTurn, { recursive: true });
  turns = comesInTurn(inTurn);
  playFrom(scene, recording, "play");
  playFrom(scene, late, "late-play");
  playFrom(scene, inTurn, "in-turn-play");
  server = await serve(scene.work, { "/mouse": around("/play/?embed", 1120, 700), "/finger": around("/play/?embed&strip=off", 390, 700), "/led": around("/late-play/?embed", 1120, 700) });
});

// The same session with its answers late: its change is offered 4 s in, and its explanation there for a press 1.5 s after; the map takes 1.5 s
// to say what landed; `mail`'s history is asked for all the time and always on its way; and its sessions were listed by a reply at first.
function comesLate(folder) {
  const tape = join(folder, "tape.jsonl");
  const { from, to } = JSON.parse(readFileSync(join(folder, "cut.json"), "utf8"));
  const before = linesOf(readFileSync(tape, "utf8"));
  landed = before.find(({ kind, name, at }) => kind === "event" && name === "map-landed" && at > from).at;
  const history = before.findLast(({ kind, name, args }) => kind === "reply" && name === "map_history" && args.part === "mail");
  const offers = before.findLast(({ kind, name, at }) => kind === "reply" && name === "map_state" && at <= from);
  cutTape(folder, () => (line) => {
    if (line.name === "map_state" && line.at < from + 4000) for (const pr of line.body.ready) pr.brief = null;
    if (line.name === "map_state" && line.asked >= landed) line.at += 1500;
    if (line.name === "pr_brief") Object.assign(line, { asked: from + 5400, at: from + 5500 });
    if (line.name === "sessions" && line.kind === "event" && line.at <= from) return { kind: "reply", name: "sessions", args: {}, asked: line.at, at: line.at, ok: true, body: line.data };
    return line;
  });
  appendFileSync(tape, `${JSON.stringify({ ...offers, asked: from + 4000, at: from + 4000 })}\n`);
  for (let at = from - 1000; at < to; at += 300) appendFileSync(tape, `${JSON.stringify({ ...history, asked: at, at: at + 900, body: { ...history.body, nth: at } })}\n`);
}

// The same session with what a merge brings one after the other: the map, on which `mail` now owns every file, then whose file is whose, then the
// week and the history of the merged part, and the change that is ready at the very end. Gives the times.
function comesInTurn(folder) {
  const { to } = JSON.parse(readFileSync(join(folder, "cut.json"), "utf8"));
  const tape = join(folder, "tape.jsonl");
  const before = linesOf(readFileSync(tape, "utf8"));
  const { args, asked, at } = before.find((line) => line.name === "map_state" && line.asked >= landed);
  const [map, place, week] = [at + 400, at + 1200, at + 1600].map((time) => Math.min(time, to - 400));
  const all = before.filter(({ name, ok }) => name === "map_place" && ok).flatMap(({ body }) => Object.keys(body));
  const owns = (paths) => Object.fromEntries(paths.map((path) => [path, ["mail"]]));
  cutTape(folder, () => (line) => {
    if (line.name === "map_state" && line.asked >= landed) {
      const source = JSON.parse(line.body.source);
      for (const part of source.parts) part.paths = part.id === "mail" ? scene.parts.map((id) => `${id}/`) : [`none/${part.id}/`];
      line.body.source = JSON.stringify(source);
      line.at = Math.max(line.at, map);
    }
    if (line.name === "map_place" && line.at > at) line.body = owns(Object.keys(line.body));
    if (line.name === "map_week" && line.asked >= landed) line.at = Math.max(line.at, week);
    if (line.name === "map_history" && line.args.part === scene.merged.part && line.asked >= landed) line.at = Math.max(line.at, week);
    if (line.name === "pr_brief") Object.assign(line, { asked: to - 200, at: to - 100 });
    return line;
  });
  appendFileSync(tape, `${JSON.stringify({ kind: "reply", name: "map_place", args: { project: args.project, groups: {} }, asked: map + 10, at: place, ok: true, body: owns(all) })}\n`);
  return { asked, map };
}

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
    const page = await visit(t, { scene, server }, path, given);
    await twoRounds(page);
    await clean(page);
  });
}

// ---- A visitor's keyboard, Pause and reduced motion.

walk("the keys that pass, and what opens while it is paused", async (t) => {
  const page = await visit(t, { scene, server }, "/play/", { width: 1440, height: 900, visitor: "mouse" });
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
  const page = await visit(t, { scene, server }, "/play/", { width: 1440, height: 900, visitor: "mouse", media: { name: "prefers-reduced-motion", value: "reduce" } });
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
  const page = await visit(t, { scene, server }, "/mouse", { width: 1300, height: 900, visitor: "mouse" });
  await page.js("player.pause()");
  const [stood, spot] = [await place(page, "cart"), await bare(page)];
  await page.tab.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: spot[0], y: spot[1], deltaX: 0, deltaY: 50 });
  await until("the page scrolls", async () => await page.outside("scrollY") === 50, 2000);
  near(await place(page, "cart"), stood, "a wheel leaves the map");
  const [x, y] = await bare(page);
  const pull = [[x, y], [x + 20, y + 5], [x + 60, y + 20]];
  // What the page around it opens is no press.
  await demo(page, 'open("cart")');
  await opens(page, "part", "page");
  await demo(page, "close()");
  await opens(page, null);
  await delay(600);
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
  const [[, , parts, drawn], ...again] = await told(page, "ready");
  assert.deepEqual([again, Object.keys(parts).sort(), drawn], [[], [...scene.parts].sort(), { plates: 5, agents: ["demo-1", "demo-2", "demo-3"] }], "told once, with the map and its agents drawn");
  assert.deepEqual([page.errors, await page.js("window.wrong")], [[], []]);
});

walk("a finger that swipes up from a part scrolls the page around the frame", async (t) => {
  const page = await visit(t, { scene, server }, "/finger", { width: 390, height: 844, visitor: "touch" });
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

const playsFromItsStart = (page) => until("it plays from its start", async () => {
  const [now, recorded] = [await state(page), await page.js("player.recorded()")];
  return now.clock === "playing" && !now.paused && now.open === null && recorded < landed - 2000 && recorded;
}, 3000);

async function opensTheChange(page) {
  // It isn't ready yet, and one that was called off never opens.
  assert.equal(await page.js("player.change()"), null);
  assert.deepEqual([await demo(page, 'light("risk")'), await demo(page, "light(null)")], [["orders"], []], "what it could break is lit already");
  const again = async () => {
    await demo(page, "replay()");
    await playsFromItsStart(page);
  };
  for (const [call, open] of [["close()", null], ['open("cart")', "part"]]) {
    await again();
    await demo(page, 'openChange("last")');
    await demo(page, call);
    await delay(1500);
    assert.equal((await state(page)).open, open, `${call} calls it off`);
  }
  assert((await told(page, "state")).every(([, { open }]) => open !== "change"), "called off");
  await again();
  await demo(page, 'openChange("last")');
  await delay(400);
  await page.js("player.replay()");
  await playsFromItsStart(page);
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
  assert.match(await step(page), /Now/i);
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
  // A merge that lands meanwhile has the page read its map again, and drop the read before.
  await page.js(`import(new URL("map.js", document.baseURI)).then(({ reloadMap }) => addEventListener("resize", () => void reloadMap(), { once: true }))`);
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
  const { from } = JSON.parse(readFileSync(join(recording, "cut.json"), "utf8"));
  await demo(page, "replay()");
  await until("its start", async () => (await state(page)).clock === "playing", 3000);
  assert.deepEqual([(await state(page)).paused, await page.js("player.recorded()")], [true, from], "over replay() too");
  const [[, , , , first]] = await told(page, "ready");
  assert.deepEqual(await demo(page, "agents()"), first, "each agent is back where it was");
  await page.js("player.play()");
  // Covered between the two halves of a jump's fade.
  await demo(page, `replay(); void frame.contentDocument.querySelector(".map-canvas").getAnimations().at(-1).finished.then(() => frame.contentWindow.demo.covered(true))`);
  await delay(800);
  await demo(page, "covered(false)");
  await until("the map again", () => page.js(`getComputedStyle(document.querySelector(".map-canvas")).opacity === "1"`), 2000);
  await demo(page, "covered(true)");
  const stood = await page.js("player.recorded()");
  assert.equal(await page.js("document.getAnimations().filter(({ playState }) => playState === 'running').length"), 0);
  await delay(300);
  assert.deepEqual([(await state(page)).clock, await page.js("player.recorded()")], ["waiting", stood]);
  await demo(page, "covered(false)");
  assert.equal((await state(page)).clock, "playing");
}

walk("the page around a frame leads it, and is no visitor", async (t) => {
  const page = await visit(t, { scene, server }, "/led", { width: 1300, height: 900, visitor: "mouse" });
  await leadsTheCamera(page);
  assert.equal(await page.outside("document.activeElement === frame"), false, "the focus stays outside");
  // Nothing a visitor opened: it goes round. Meanwhile the change becomes ready, and is told. What came before can have taken so long that it was
  // ready already.
  await demo(page, "replay()");
  await playsFromItsStart(page);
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

walk("a press that stops the clock is answered, and what the page was waiting for still comes", async (t) => {
  const page = await visit(t, { scene, server }, "/late-play/", { width: 1440, height: 900, visitor: "mouse" });
  // From here on an event comes every 0.4 s, and the history that it asks for is on its way.
  const { from } = JSON.parse(readFileSync(join(recording, "cut.json"), "utf8"));
  await until("a second", async () => await page.js("player.recorded()") > from + 1000, 5000);
  await press(page, plate("mail"));
  await opens(page, "part");
  await until("its history", () => page.js(`!/Reading the history/.test(document.querySelector("#map-sheet .hist").textContent)`), 2000);
  await press(page, "#map-sheet .sheet-close");
  await until("the change to land", async () => await page.js("player.recorded()") >= landed, seconds * 1000);
  await press(page, plate("checkout"));
  await opens(page, "part");
  assert(await page.js("player.recorded()") < landed + 1500, "the map hasn't said it yet");
  await delay(2500);
  await press(page, "#map-sheet .sheet-close");
  await until("the unread change", () => unread(page), 4000);
  assert.deepEqual([page.errors, await page.js("player.misses")], [[], []]);
});

const unread = (page) => page.js(`!!document.querySelector('#map .plate[data-id="cart"]:is(.fog-thin, .fog-thick)')`);
const passes = (page, recorded) => until(`${recorded}`, async () => await page.js("player.recorded()") >= recorded, seconds * 1000 + 5000);
const ends = (page) => until("the end", async () => (await state(page)).clock === "ended", seconds * 1000 + 5000);
const inPanel = (page, selector) => page.js(`document.querySelector("#map-sheet ${selector}").textContent`);
const onMail = async (page) => (await page.js("demo.agents()")).every(({ part }) => part === "mail");
async function weekOf(page, part) {
  await press(page, plate(part));
  await opens(page, "part");
  await whole(page, "#map-sheet");
  const week = await inPanel(page, ".sheet-fold-week");
  await press(page, "#map-sheet .sheet-close");
  await opens(page, null);
  return week;
}

// Whatever holds the clock while a merge's answers come in: the page goes without the ones on their way, and has them once time has passed.
const holdsBy = {
  "Pause": [(page) => page.js("player.pause()"), (page) => page.js("player.play()")],
  "a part that is open": [async (page) => {
    await press(page, plate("cart"));
    await opens(page, "part");
    await whole(page, "#map-sheet");
    assert.doesNotMatch(await inPanel(page, ".sheet-fold-week"), new RegExp(scene.merged.title), "not before its time");
  }, (page) => press(page, "#map-sheet .sheet-close")],
  "what covers it": [(page) => page.js("demo.covered(true)"), (page) => page.js("demo.covered(false)")],
  "a jump over them": [async (page) => {
    await page.js("player.pause()");
    await page.js("demo.openChange()");
    await opens(page, "change", "page");
  }, (page) => page.js("demo.close(); player.play()")],
};
for (const [how, before] of [["Pause", "map"], ["Pause", "rest"], ["a part that is open", "map"], ["a part that is open", "rest"], ["what covers it", "rest"], ["a jump over them", "map"], ["a jump over them", "rest"]]) {
  walk(`a merge is shown whole after ${how}, before its ${before}`, async (t) => {
    const page = await visit(t, { scene, server }, "/in-turn-play/", { width: 1440, height: 900, visitor: "mouse" });
    // Once something was opened, it stands still at its end.
    assert.doesNotMatch(await weekOf(page, "cart"), new RegExp(scene.merged.title));
    if (before === "map") await passes(page, turns.asked + 100);
    else await until("the unread change", () => unread(page), seconds * 1000);
    const [holds, lets] = holdsBy[how];
    await holds(page);
    if (how !== "a jump over them") assert.deepEqual([await unread(page), await onMail(page)], [before === "rest", false], "held between two answers");
    await delay(400);
    await lets(page);
    await ends(page);
    await delay(300);
    assert.deepEqual([await unread(page), await onMail(page)], [true, true], "the map, and who stands where on it");
    assert.match(await weekOf(page, "cart"), new RegExp(scene.merged.title));
    await page.js("player.replay()");
    await until("its start", async () => (await state(page)).clock === "playing", 3000);
    assert.deepEqual([await unread(page), await onMail(page)], [false, false], "and nothing of it at the start");
    assert.doesNotMatch(await weekOf(page, "cart"), new RegExp(scene.merged.title));
    assert.deepEqual([page.errors, await page.js("window.wrong"), await page.js("player.misses")], [[], [], []]);
  });
}

for (const [how, folder, before] of [
  ["", "in-turn-play", async (page) => {
    await until("the unread change", () => unread(page), seconds * 1000);
    await page.js("player.pause()");
  }],
  // Its change is ready before the merge.
  [", over an explanation too", "play", async (page) => {
    await page.js("player.pause(); demo.openChange()");
    await opens(page, "change", "page");
    assert(await page.js("player.recorded()") < landed);
  }],
]) {
  walk(`a part that a film opens on the way says what comes in${how}`, async (t) => {
    const page = await visit(t, { scene, server }, `/${folder}/?film&strip=off`, { width: 1440, height: 900, visitor: "mouse" });
    await before(page);
    await page.js(`document.querySelector('#map .plate[data-id="cart"] .plate-open').click()`);
    await until("its history", async () => !/^$|Reading the history/.test(await inPanel(page, ".hist")), 2000);
    const says = async () => Promise.all([".sheet-fold-week", ".hist"].map(async (where) => (await inPanel(page, where)).includes(scene.merged.title)));
    assert.deepEqual(await says(), [false, false]);
    await page.js("player.play()");
    await ends(page);
    await delay(300);
    assert.deepEqual([await says(), await page.js("player.misses")], [[true, true], []]);
  });
}

walk("widths that follow each other after a merge end in the last one's arrangement", async (t) => {
  const page = await visit(t, { scene, server }, "/led", { width: 1300, height: 900, visitor: "mouse" });
  await page.js(`{ window.reads = 0; const ask = window.fetch; window.fetch = (url, init) => { if (String(url).endsWith("/map_state")) window.reads++; return ask(url, init); }; }`);
  const last = async () => (await told(page, "arranged")).at(-1)?.[2];
  for (const [widths, gap] of [[[500, 1120], 100], [[500, 1120], 250], [[500, 1120, 500], 120]]) {
    await until("before the change lands", async () => await page.js("player.recorded()") < landed && (await state(page)).clock === "playing", 3000);
    await passes(page, landed + 100);
    await page.outside("told.splice(0)");
    for (const width of widths) {
      await page.outside(`void (frame.style.width = "${width}px")`);
      await delay(gap);
    }
    // Under it on a narrow frame, beside it on a wide one. A width that lasts can be told before the next.
    const [under, beside] = widths.at(-1) === 500 ? [true, false] : [false, true];
    await until(`the arrangement at ${widths}`, async () => { const at = await last(); return at && (at.orders[0] === at.cart[0]) === under && (at.orders[1] === at.cart[1]) === beside; }, 5000);
    await until("the unread change", () => unread(page), 4000);
    const [reads, times] = [await page.js("reads"), (await told(page, "arranged")).length];
    await delay(1000);
    assert(await page.js("reads") - reads < 5, "it reads its map no more");
    assert.equal((await told(page, "arranged")).length, times, "nor tells of it again");
    assert.deepEqual(await demo(page, "parts()"), await last(), "and it stays");
    await demo(page, "replay()");
  }
  assert.deepEqual(page.errors, []);
});

walk("an explanation that is closed as it opens leaves the map as it was", async (t) => {
  const page = await visit(t, { scene, server }, "/mouse", { width: 1300, height: 900, visitor: "mouse" });
  await page.js("player.pause()");
  const closes = `new Promise((done) => {
    const watch = new MutationObserver(() => {
      const leave = document.querySelector("#map-brief.open .brief-leave");
      if (!leave) return;
      watch.disconnect();
      leave.click();
      done();
    });
    watch.observe(document.getElementById("map-brief"), { attributes: true, childList: true });
    document.querySelector(".tray-row[data-pr]").click();
  })`;
  const stood = await place(page, "cart");
  await page.js(closes);
  await delay(1000);
  assert.equal((await state(page)).open, null);
  near(await place(page, "cart"), stood, "the map");
  await demo(page, `camera(${JSON.stringify(ledTo)})`);
  const places = await page.js(`(async () => {
    const seen = new Set();
    const look = () => void seen.add(document.querySelector(".map-world").style.transform);
    look();
    const every = setInterval(() => requestAnimationFrame(look), 1);
    await ${closes};
    await new Promise((done) => setTimeout(done, 1000));
    clearInterval(every);
    return [...seen];
  })()`);
  await isLed(page, "led again");
  assert.equal(places.length, 1, `led all the while: ${places.join(", ")}`);
});

for (const [what, path, given] of [
  ["a wheel", "/mouse", { width: 1300, height: 900, visitor: "mouse" }],
  ["a finger", "/finger", { width: 390, height: 844, visitor: "touch" }],
]) {
  walk(`${what} over what is open scrolls the page around the frame`, async (t) => {
    const page = await visit(t, { scene, server }, path, given);
    for (const [call, open, over] of [['open("cart")', "part", "#map-side"], ['openChange("last")', "change", ".brief-cols"]]) {
      await demo(page, call);
      await opens(page, open, "page");
      await whole(page, open === "part" ? "#map-sheet" : "#map-brief");
      const [x, y] = await until("a place on it", () => spotOf(page, over), 3000);
      const stood = await page.outside("scrollY");
      if (what === "a wheel") await page.tab.send("Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX: 0, deltaY: 50 });
      else await touch(page, Array.from({ length: 12 }, (_, i) => [x, y - i * 12]));
      await until(`the page scrolls over ${over}`, async () => await page.outside("scrollY") > stood + 20, 3000);
      assert.equal((await state(page)).open, open);
      await page.outside("scrollTo(0, 0)");
      await delay(300);
    }
    assert.deepEqual(page.errors, []);
  });
}

walk("a height of its own moves no camera", async (t) => {
  const page = await visit(t, { scene, server }, "/mouse", { width: 1300, height: 900, visitor: "mouse" });
  const foot = () => page.js(`innerHeight; document.documentElement.clientHeight - document.getElementById("map-tray").getBoundingClientRect().bottom`);
  const [stood, under] = [await place(page, "cart"), await foot()];
  await page.outside(`void (frame.style.height = "660px")`);
  await delay(600);
  near(await place(page, "cart"), stood, "the map");
  near([await foot()], [under], "the panels stay at the foot");
  assert.deepEqual(page.errors, []);
});

walkAll("someone at the playable", 180_000);

test("a build without a place goes into the site, whole, without what an older recorder kept and what is for films", () => {
  const older = join(scene.work, "older");
  cpSync(recording, older, { recursive: true });
  cutTape(older, () => (line) => {
    if (line.name === "sessions") for (const session of line.data ?? line.body) session.line = "Said in the terminal";
    if (line.name === "map_place" && line.ok) line.body["cart/placed-alone.ts"] = ["cart"];
    return line.name === "pr_panel" ? { ...line, name: "pr_ratify" } : line;
  });
  // What is kept for a film.
  const { project, at } = linesOf(readFileSync(join(older, "tape.jsonl"), "utf8")).find(({ kind }) => kind === "start");
  const { from } = JSON.parse(readFileSync(join(older, "cut.json"), "utf8"));
  appendFileSync(join(older, "tape.jsonl"), [
    { kind: "reply", name: "part_catch_up", args: { project, part: "cart" }, asked: at, at: from + 500, ok: true, body: { writing: true, fog: ["ab"] } },
    { kind: "event", name: "catch-up-draft", at: from + 600, data: { project, draft: { started: from + 500 } } },
    { kind: "event", name: "catch-up-ended", at: from + 700, data: { project, part: "cart", stored: null } },
  ].map((line) => `${JSON.stringify(line)}\n`).join(""));
  // The tool of a repository of its own, so nothing is written into this one.
  const [own, root] = [resolve(import.meta.dirname, "../.."), join(scene.work, "repository")];
  for (const folder of ["scripts/demo", "scripts/snap"]) cpSync(join(own, folder), join(root, folder), { recursive: true });
  symlinkSync(join(own, "node_modules"), join(root, "node_modules"), "junction");
  const { status, stdout, stderr } = build(scene, { tool: join(root, "scripts/demo/build.mjs") }, older, "--longest-wait", "3");
  assert.equal(status, 0, stdout + stderr);
  const inPlay = (name) => readFileSync(join(root, "site/play", name));
  const still = inPlay("first-frame.webp");
  assert.deepEqual([still.toString("latin1", 0, 4), still.toString("latin1", 8, 12), still.length > 5000], ["RIFF", "WEBP", true], "a picture");
  assert.deepEqual([inPlay("LICENSE"), inPlay("layouts.json")], [readFileSync(join(scene.repo, "LICENSE")), readFileSync(join(import.meta.dirname, "layouts.json"))]);
  const { lines } = JSON.parse(inPlay("recording.json"));
  assert.deepEqual([lines.filter(({ name }) => name === "pr_ratify" || /catch.up/.test(name)), inPlay("recording.json").includes("Said in the terminal")], [[], false]);
  assert(inPlay("recording.json").includes("cart/placed-alone.ts"));
  assert.match(readFileSync(join(older, "strings.txt"), "utf8"), /^cart\/placed-alone\.ts$/m, "a path that only names what it was placed on is there to be read");
});

test("a recording that may not be published is refused, with what and where", () => {
  const refused = (name, spoil) => {
    const folder = join(scene.work, name);
    cpSync(recording, folder, { recursive: true });
    spoil(folder);
    const { status, stderr } = build(scene, {}, folder, "--out", join(scene.work, `${name}-play`));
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
