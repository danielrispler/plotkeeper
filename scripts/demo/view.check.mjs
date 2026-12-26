// What a visitor sees of the playable (spec #1608, "What a visitor can do", "The strip" and "On a phone"), in Chrome with `npm run demo:check`:
// the scene's playable on a computer, on a phone and in a frame. Whatever can be seen or focused is on the short list below, and does
// something when it is pressed.
import assert from "node:assert/strict";
import { cpSync } from "node:fs";
import { join } from "node:path";
import { after, before } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import { until } from "./chrome.mjs";
import { makeScene, recordScene } from "./scene.mjs";
import { serve } from "./serve.mjs";
import { around, cutTape, demo, key, lastStep, opens, plate, playFrom, press, state, step, visit, walk, walkAll, whole } from "./visitor.mjs";

// Everything a visitor can press, by the spec's words.
const allowed = {
  part: '#map .plate-open, #map-sheet .sheet[data-zone] button[data-part]',
  agent: "#map [data-on-plate]",
  change: ".map-tray .tray-row[data-pr]",
  close: "#map-sheet .sheet-close",
  missed: "#map-sheet .catch-up-card .sheet-catch-up",
  week: '#map-sheet .sheet-fold[data-fold="week"] > summary',
  // A step that asks something holds the next one until it is answered.
  answer: "#map-brief .brief-opt",
  back: "#map-brief .brief-back",
  next: "#map-brief #brief-next",
  leave: "#map-brief .brief-leave",
  pause: ".demo-strip .demo-pause",
  replay: ".demo-strip .demo-replay",
  copy: ".demo-strip .demo-copy",
  site: ".demo-strip a[href]",
};
const lines = {
  start: "Press a part to see who is working there",
  part: "This map was explained with Claude. Yours starts free, with names from your folders.",
  ready: "A change is ready: see what it could break",
  change: "We made this change for the demo. It is not a bug in shop.",
};

// The parts have a change of 4 s in, and its explanation is there for a press from then on.
const explained = 6000;
let scene, server, from;

for (const signal of ["SIGINT", "SIGTERM"]) process.once(signal, () => process.exit(1));

before(async () => {
  scene = makeScene();
  const recording = await recordScene(scene, 8);
  const real = join(scene.work, "real");
  cpSync(recording, real, { recursive: true });
  // Its last step says as much as a real one does.
  const words = (length) => "a word of it and then the next one, ".repeat(9).slice(0, length);
  cutTape(real, (cut) => (line) => {
    ({ from } = cut);
    if (line.args?.landed) Object.assign(line, { asked: from + explained, at: from + explained });
    for (const step of (line.name === "pr_brief" && line.body.brief?.brief.chapters[0].steps) || []) {
      if (step.k === "Could break") Object.assign(step, { h: words(58), b: words(170), risks: [{ ...step.risks[0], trigger: words(110), check: words(125) }], cites: [{ from: "cart/index.ts", quote: "cart" }] });
    }
    return line;
  });
  playFrom(scene, real, "play");
  server = await serve(scene.work, {
    "/": "<!doctype html><title>The site</title>",
    "/frame": around("/play/?embed", 1120, 700), "/led": around("/play/?embed&strip=off", 820, 1180), "/led-phone": around("/play/?embed&strip=off", 390, 700),
  });
});
after(() => {
  server?.close();
  scene?.stop();
});

// What of a visitor's list is there now, by its name; anything else that can be seen and pressed, or focused, is refused.
async function onlyTheList(page, seen, when) {
  const { found, strays } = await page.js(`(() => {
    const allowed = ${JSON.stringify(allowed)};
    const can = 'a[href], button, input, select, textarea, summary, [role="button"], [role="link"], [contenteditable]';
    const found = new Set(), strays = [];
    for (const node of document.querySelectorAll("*")) {
      if (!(node.tabIndex >= 0 || node.matches(can)) || !node.checkVisibility({ visibilityProperty: true })) continue;
      const [name] = Object.entries(allowed).find(([, selector]) => node.matches(selector)) ?? [];
      if (name) found.add(name);
      else strays.push(node.outerHTML.slice(0, 160));
    }
    for (const hint of document.querySelectorAll('[popover="hint"]:popover-open')) if (hint.checkVisibility()) strays.push(hint.outerHTML);
    return { found: [...found], strays };
  })()`);
  assert.deepEqual(strays, [], `${when}: not on the list`);
  for (const name of found) seen.add(name);
}
// Tab goes over what is on the list and nothing else.
async function tabOver(page, when) {
  const at = [];
  for (let i = 0; i < 25; i++) {
    await key(page, "Tab");
    at.push(await page.js(`(() => {
      const node = document.activeElement;
      return node === document.body || node.matches(${JSON.stringify(Object.values(allowed).join(", "))}) ? null : node.outerHTML.slice(0, 160);
    })()`));
  }
  assert.deepEqual(at.filter((stray) => stray !== null), [], `${when}: the focus`);
}

// The page moves the map so that a panel doesn't cover its part, and there is no Fit here to bring the other parts back.
async function comesBack(page) {
  const last = await page.js(`[...document.querySelectorAll("#map .plate")].map((node) => [node.getBoundingClientRect().right, node.dataset.id]).sort(([a], [b]) => b - a)[0][1]`);
  const world = () => page.js(`document.querySelector(".map-world").style.transform`);
  const stood = await world();
  await press(page, plate(last));
  await opens(page, "part");
  await still(page);
  await press(page, allowed.close);
  await opens(page, null);
  await still(page);
  assert.deepEqual([await world(), await page.js(names)], [stood, []], "the map stands as before, with each part in view");
}

const line = ({ js }) => js(`document.querySelector(".demo-line")?.textContent`);
const says = (page, words) => until(`"${words}"`, async () => await line(page) === words, 3000);
// What a press can change: what is open and what it shows, how it plays and what the strip says.
const look = ({ js }) => js(`JSON.stringify([player.state(), Math.floor(player.recorded() / 1e4), [...document.querySelectorAll("#map-sheet, #map-brief, .demo-strip")].map((node) => node.innerText), [...document.querySelectorAll("#map-sheet details, .brief-opt")].map((node) => node.open ?? node.className + node.ariaPressed)])`);
// Until neither the panels nor the map glide: what opens takes its time, and on a phone it grows upward.
const still = (page) => until("the panels to stand", () => page.js(`document.getAnimations().every(({ playState, effect: { target } }) => playState !== "running" || !(target.closest(".map-side, .map-brief") || target.matches(".map-world")))`), 3000);
const pressed = async (page, done, name, selector = allowed[name]) => {
  done.add(name);
  await still(page);
  return changes(page, name, () => press(page, selector));
};
async function changes(page, name, act) {
  const was = await look(page);
  await act();
  await until(`${name} to change something`, async () => await look(page) !== was, 2000);
}

// What the ring stands on: the part, or the tray.
const ringed = ({ js }) => js(`(() => {
  const on = document.getAnimations().filter(({ animationName }) => animationName === "demo-ring").map(({ effect }) => effect.target);
  if (on.length > 1) return "several rings";
  const { x, y, right, bottom } = on[0]?.getBoundingClientRect() ?? {};
  if (!on[0]) return null;
  if (x < 0 || y < 0 || right > document.documentElement.clientWidth || bottom > document.documentElement.clientHeight) return "out of view";
  return on[0].matches(".plate:has([data-on-plate])") ? "part" : on[0].matches(".map-tray") ? "change" : on[0].outerHTML.slice(0, 160);
})()`);
const rings = (page, what) => until(`a ring on the ${what}`, async () => {
  const on = await ringed(page);
  assert(on === null || on === what, on);
  return on;
}, 6000);


async function readsAPart(page, seen, done) {
  // Nothing of it is unread.
  await pressed(page, done, "part", plate("orders"));
  await opens(page, "part");
  await whole(page, "#map-sheet");
  assert.equal(await page.js(card), null, "no card");
  await says(page, lines.part);
  assert.equal(await ringed(page), null);
  await onlyTheList(page, seen, "a part");
  await tabOver(page, "a part");
  await pressed(page, done, "week");
  await onlyTheList(page, seen, "a part's week");
  // It is hidden in the panel for a visitor alone: a film can show the panel whole.
  const details = `document.querySelector("#map-sheet .sheet-details").checkVisibility()`;
  assert.deepEqual(await page.js(`(() => { const { dataset } = document.documentElement; const was = ${details}; dataset.demoSheet = "whole"; const whole = ${details}; dataset.demoSheet = "short"; return [was, whole]; })()`), [false, true]);
  await pressed(page, done, "close");
  await opens(page, null);
}

async function readsTheChange(page, seen, done, width) {
  await says(page, lines.ready);
  await rings(page, "change");
  await pressed(page, done, "change");
  await opens(page, "change");
  await says(page, lines.change);
  await whole(page, "#map-brief");
  await onlyTheList(page, seen, "the explanation");
  await pressed(page, done, "answer");
  await pressed(page, done, "next");
  await pressed(page, done, "next");
  await lastStep(page);
  await onlyTheList(page, seen, "Could break");
  await tabOver(page, "Could break");
  const { hidden, card, room } = await page.js(`(({ scrollHeight, clientHeight }, card) => ({ hidden: scrollHeight - clientHeight, card: card.toJSON(), room: [innerWidth, document.documentElement.clientHeight] }))(document.querySelector(".brief-cols"), document.getElementById("map-brief").getBoundingClientRect())`);
  if (width < 640) assert(hidden <= 0, `"Could break" needs a scroll of ${hidden} px`);
  assert(card.left >= 0 && card.top >= 0 && card.right <= room[0] && card.bottom <= room[1], "the card stands inside");
  await pressed(page, done, "back");
  await until("the step before", async () => /now/i.test(await step(page)), 2000);
  await pressed(page, done, "next");
  await lastStep(page);
  await pressed(page, done, "next");
  await opens(page, null);
  await says(page, "");
  await pressed(page, done, "change");
  await opens(page, "change");
  await pressed(page, done, "leave");
  await opens(page, null);
}

const names = `[...document.querySelectorAll("#map .plate .plate-name")].filter((name) => {
  const [it, plate] = [name, name.closest(".plate")].map((node) => node.getBoundingClientRect());
  const words = document.createRange();
  words.selectNodeContents(name);
  const { width, height } = words.getBoundingClientRect();
  const over = document.elementFromPoint(it.x + it.width / 2, it.y + it.height / 2);
  return name.scrollWidth > name.clientWidth || width > it.width + 1 || height > it.height + 1 || plate.left < 0 || plate.right > innerWidth || over?.closest(".plate") !== name.closest(".plate");
}).map(({ textContent }) => textContent)`;

async function usesTheStrip(page, done, own) {
  const pause = ({ js }) => js(`document.querySelector(".demo-pause").textContent`);
  await pressed(page, done, "pause");
  assert.deepEqual([await pause(page), (await state(page)).paused], ["Play", true]);
  await pressed(page, done, "pause");
  assert.deepEqual([await pause(page), (await state(page)).paused], ["Pause", false]);
  await until("the end", async () => (await state(page)).clock === "ended", 15_000);
  // The strip hears of it by a timer.
  await until("Play at the end", async () => await pause(page) === "Play", 1000);
  await pressed(page, done, "pause");
  await until("it starts over", async () => (await state(page)).clock === "playing", 3000);
  await press(page, plate("cart"));
  await opens(page, "part");
  await pressed(page, done, "replay");
  await opens(page, null);
  assert.equal(await page.js(`document.querySelector(".demo-said").textContent`), "Recorded session · 8 s, waits shortened");
  const there = await page.js(`[...document.querySelectorAll(".demo-copy, .demo-strip a")].map((node) => node.checkVisibility())`);
  if (!own) return assert.deepEqual(there, [], "the page around it has its own");
  await page.js(`(() => { const { clipboard } = navigator; const write = clipboard.writeText.bind(clipboard); clipboard.writeText = (words) => { window.copied = words; return write(words); }; })()`);
  await pressed(page, done, "copy");
  assert.deepEqual([await page.js("copied"), await page.js(`document.querySelector(".demo-told").textContent`)], ["npx plotkeeper", "Copied"]);
  done.add("site");
  await press(page, allowed.site);
  await until("the site", () => page.outside(`document.title === "The site"`), 3000);
}

for (const [what, path, given, own] of [
  ["on a computer", "/play/", { width: 1440, height: 900, visitor: "mouse" }, true],
  ["on a phone", "/play/", { width: 390, height: 844, visitor: "touch" }, true],
  ["in a frame", "/frame", { width: 1300, height: 900, visitor: "mouse" }, false],
]) {
  walk(`what is there works ${what}`, async (t) => {
    const [seen, done] = [new Set(), new Set()];
    const page = await visit(t, { scene, server }, path, given);
    await says(page, lines.start);
    assert.equal(await ringed(page), null, "not at once");
    await rings(page, "part");
    await onlyTheList(page, seen, "the map");
    await tabOver(page, "the map");
    assert.deepEqual(await page.js(names), [], "each part's name is whole and in view");
    await readsAPart(page, seen, done);
    await comesBack(page);
    await readsTheChange(page, seen, done, given.width);
    assert.equal(await ringed(page), null, "each ring is gone for good");
    // One that is on its way is let through to its part.
    await page.js("player.pause()");
    await until("nobody on the way", () => page.js(`!document.querySelector("#map .travels")`), 5000);
    await pressed(page, done, "agent", await until("an agent in reach", () => page.js(`(() => {
      const agent = [...document.querySelectorAll(".plate .avatar[data-on-plate]")].find((node) => { const { x, y, width, height } = node.getBoundingClientRect(); return node.contains(document.elementFromPoint(x + width / 2, y + height / 2)); });
      return agent && '#map .plate[data-id="' + agent.closest(".plate").dataset.id + '"] .avatar[data-on-plate]';
    })()`), 5000));
    await opens(page, "part");
    await press(page, allowed.close);
    await opens(page, null);
    await page.js("player.play()");
    await usesTheStrip(page, done, own);
    assert.deepEqual([...seen].filter((name) => !done.has(name)), [], "each was pressed");
    assert.deepEqual(page.errors, []);
  });
}

// ---- What a visitor missed.

// The words and the controls that show in the open part's catch-up card, and whether all of it is in view; null with no card.
const card = `(() => {
  const card = document.querySelector("#map-sheet .catch-up-card");
  if (!card?.checkVisibility()) return null;
  const shown = [...card.querySelectorAll("*")].filter((node) => node.checkVisibility() && !node.childElementCount);
  const [box, panel] = [card, document.getElementById("map-side")].map((node) => node.getBoundingClientRect());
  const side = document.getElementById("map-side");
  return { words: shown.map(({ textContent }) => textContent), whole: side.scrollTop === 0 && box.top >= panel.top && box.bottom <= Math.min(panel.bottom, innerHeight) };
})()`;
const missed = "1 change since you caught up";
const brief = "Read #5's brief";
const visible = (page, selector) => page.js(`!!document.querySelector(${JSON.stringify(selector)})?.checkVisibility()`);
// Plays on to `ms` after the cut's start, and stands there.
async function playsTo(page, ms) {
  await page.js("player.play()");
  await until(`${ms} ms`, async () => await page.js("player.recorded()") >= from + ms, 20_000);
  await page.js("player.pause()");
}
const focused = ({ js }) => js(`(({ activeElement: node }) => node.closest("#map-sheet, #map-brief")?.id ?? node.closest(".plate")?.dataset.id ?? node.nodeName)(document)`);
async function tabTo(page, selector) {
  await until(`the focus on ${selector}`, async () => {
    await key(page, "Tab");
    return page.js(`document.hasFocus() && document.activeElement.matches(${JSON.stringify(selector)})`);
  }, 10_000);
}
const enter = (page) => key(page, "Enter", "Enter", "\r");

// Each opens the part in its own way, and reads the explanation in its own way.
const byPress = { opens: (page) => press(page, plate("cart")), reads: (page) => press(page, allowed.missed) };
const byKeys = {
  async opens(page) {
    await tabTo(page, plate("cart"));
    await enter(page);
    await opens(page, "part");
    assert.equal(await focused(page), "map-sheet", "the panel takes the focus");
    await key(page, "Escape");
    await opens(page, null);
    assert.equal(await focused(page), "cart", "and gives it back");
    await enter(page);
  },
  async reads(page) {
    await tabTo(page, allowed.missed);
    await enter(page);
  },
};
for (const [what, path, given, hand] of [
  ["a mouse", "/play/", { width: 1440, height: 900, visitor: "mouse" }, byPress],
  ["a tap", "/play/", { width: 390, height: 844, visitor: "touch" }, byPress],
  ["Enter in a frame", "/frame", { width: 1300, height: 900, visitor: "mouse" }, byKeys],
]) {
  walk(`a part that changed says what was missed, with ${what}`, async (t) => {
    const page = await visit(t, { scene, server }, path, given);
    await until("the unread change", () => page.js(`!!document.querySelector('#map .plate[data-id="cart"]:is(.fog-thin, .fog-thick)')`), 20_000);
    await page.js("player.pause()");
    if (await page.js("player.recorded()") < from + explained) {
      await press(page, plate("cart"));
      await opens(page, "part");
      assert.deepEqual(await page.js(card), { words: [missed], whole: true }, "before its explanation was there");
      await press(page, allowed.close);
      await opens(page, null);
    }
    await playsTo(page, explained + 100);
    await hand.opens(page);
    await opens(page, "part");
    await whole(page, "#map-sheet");
    assert.deepEqual(await page.js(card), { words: [missed, brief], whole: true });
    await onlyTheList(page, new Set(), "a part with an unread change");
    await hand.reads(page);
    await opens(page, "change");
    await whole(page, "#map-brief");
    assert.match(await step(page), /#5\s*Now/i, "the merged change, at its first step");
    assert.deepEqual([await visible(page, "#map-panel"), await visible(page, "#map-sheet .sheet")], [false, false], "alone");
    await onlyTheList(page, new Set(), "what was missed");
    if (hand === byKeys) await until("the focus in it", async () => await focused(page) === "map-brief", 2000);
    // It is not the change that is ready, which is still to be pressed.
    await says(page, lines.part);
    if (hand === byKeys) await key(page, "Escape");
    else await press(page, allowed.leave);
    await opens(page, null);
    if (hand === byKeys) assert.equal(await focused(page), "cart");
    await says(page, lines.ready);
    await page.js("player.play()");
    await rings(page, "change");
    assert.deepEqual([page.errors, await page.js("player.misses")], [[], []]);
  });
}

const inFrame = (page) => page.outside("document.activeElement === frame");

walk("what the page around a frame opened takes the focus only when that page gives it", async (t) => {
  const page = await visit(t, { scene, server }, "/led-phone", { width: 390, height: 844, visitor: "mouse" });
  await playsTo(page, explained + 100);
  await demo(page, "focusOpen()");
  assert.equal(await inFrame(page), false, "with nothing open");
  await demo(page, `open("cart")`);
  await opens(page, "part", "page");
  await whole(page, "#map-sheet");
  assert.deepEqual([await page.js(card), await inFrame(page)], [{ words: [missed, brief], whole: true }, false]);
  await demo(page, "focusOpen()");
  assert.deepEqual([await inFrame(page), await page.js(`document.activeElement.matches("${allowed.close}")`)], [true, true]);
  await byKeys.reads(page);
  await opens(page, "change");
  await until("the focus in it", async () => await focused(page) === "map-brief", 2000);
  await key(page, "Escape");
  await opens(page, null);
  // Beside what that page opened, a visitor's own press takes the focus as ever.
  await demo(page, `open("orders")`);
  await opens(page, "part", "page");
  await tabTo(page, plate("cart"));
  await enter(page);
  await opens(page, "part");
  assert.equal(await focused(page), "map-sheet");
  await demo(page, "close()");
  await opens(page, null);
  await demo(page, `openChange("last")`);
  await opens(page, "change", "page");
  await demo(page, "focusOpen()");
  assert.equal(await focused(page), "map-brief");
  assert.deepEqual([page.errors, await page.js("player.misses")], [[], []]);
});

// ---- What the page around a frame points at.

// The plates that stand out, once their light is there, and those that `selector` finds: a closed zone's stands for its parts.
const lit = `[...document.querySelectorAll("#map .plate")].filter((node) => getComputedStyle(node).opacity === "1").map(({ dataset }) => dataset.id).sort()`;
const having = (selector) => `[...document.querySelectorAll("#map .plate")].filter((node) => node.matches(${JSON.stringify(selector)})).map(({ dataset }) => dataset.id).sort()`;
const kinds = { working: ":has(.avatar:not(.leaving), .crew-count)", changed: ":has(.crew-pixel)", risk: '[data-id="orders"]', unread: ":is(.fog-thin, .fog-thick)" };
// A line stands out between two of them alone, and a glow, which breathes, and its rim on one of them.
const standsOut = (page, kind) => until(`the ${kind} parts alone`, () => page.js(`(() => {
  const [lit, meant] = [${lit}, ${kind ? having(kinds[kind]) : having("*")}];
  const out = (node) => getComputedStyle(node).opacity > 0.5;
  const [lines, glows] = [".map-links .link", ".plate-fog"].map((what) => [...document.querySelectorAll("#map " + what)]);
  return document.querySelectorAll("#map .plate").length > 0 && lines.length > 0 && lit.join() === meant.join()
    && lines.every((node) => out(node) === node.dataset.mark.replace("line:", "").split("|").every((id) => lit.includes(id)))
    && glows.every((node) => out(node) === lit.includes(node.closest(".plate").dataset.id))
    && [...document.querySelectorAll("#map .plate.fog-next")].every((node) => / 0px inset/.test(getComputedStyle(node).boxShadow) !== lit.includes(node.dataset.id));
})()`), 3000);

walk("the page around a frame lights parts, and nothing else changes", async (t) => {
  const page = await visit(t, { scene, server }, "/led", { width: 900, height: 1300, visitor: "mouse" });
  assert.deepEqual(await demo(page, `light("risk")`), ["orders"], "from the first second, and only what the step names");
  await standsOut(page, "risk");
  // The change lands later, and a part glows. That page asks once.
  assert.deepEqual(await demo(page, `light("unread")`), []);
  await standsOut(page, "unread");
  await page.js(`window.old = document.querySelector("#map .plate")`);
  await until("the change", () => page.js(`document.querySelector('#map .plate[data-id="cart"]').matches(".fog-thin, .fog-thick")`), 20_000);
  await page.js("player.pause()");
  assert.equal(await page.js("window.old.isConnected"), false, "the page drew its map anew");
  await standsOut(page, "unread");
  const before = `JSON.stringify([player.state(), document.querySelector(".map-world").style.transform, player.recorded()])`;
  const [stood, told] = [await page.js(before), await page.outside("told.length")];
  for (const kind of ["working", "changed", "risk", "unread"]) {
    const ids = await demo(page, `light("${kind}")`);
    await standsOut(page, kind);
    const drawn = await page.js(having(kinds[kind]));
    assert.deepEqual([...new Set(ids.map((id) => (["stock", "reports"].includes(id) ? "back" : id)))].sort(), drawn, kind);
    assert(drawn.length > 0, `some are ${kind}`);
  }
  assert.deepEqual([await page.js(before), await page.outside("told.length"), await inFrame(page)], [stood, told, false], "it only shows");
  await demo(page, "camera({ x: 200, y: 150, scale: 0.8 })");
  await standsOut(page, "unread");
  // A part that stepped back is pressed as ever, and stands out while it has the keyboard.
  await press(page, plate("orders"));
  await opens(page, "part");
  await standsOut(page, "unread");
  assert.equal((await state(page)).clock, "waiting");
  for (const kind of ["risk", "unread"]) {
    await demo(page, `light("${kind}")`);
    await standsOut(page, kind);
  }
  await press(page, allowed.close);
  await opens(page, null);
  await tabTo(page, plate("mail"));
  await until("the focused part", () => page.js(`${lit}.join() === "cart,mail"`), 2000);
  assert.deepEqual(await demo(page, "light(null)"), []);
  await standsOut(page, null);
  await page.js("document.activeElement.blur()");
  await page.js("player.play()");
  await until("the end", async () => (await state(page)).clock === "ended", 20_000);
  await demo(page, `light("risk")`);
  await standsOut(page, "risk");
  assert.deepEqual(page.errors, []);
});

walk("parts that are lit leave the first press and the loop alone, and with reduced motion they are lit at once", async (t) => {
  const page = await visit(t, { scene, server }, "/led", { width: 900, height: 1300, visitor: "mouse" });
  await demo(page, `light("working")`);
  await rings(page, "part");
  // An agent that goes to another part takes the light along, on a map that isn't drawn anew.
  const mark = () => page.js(`(() => { window.old = document.querySelector("#map .plate"); return ${having(kinds.working)}.join(); })()`);
  const moved = (stood) => page.js(`!window.old.isConnected || ${having(kinds.working)}.join() !== "${stood}"`);
  await until("an agent on another part of the same map", async () => {
    const stood = await mark();
    await until("a move", () => moved(stood), 10_000);
    await page.js("player.pause()");
    if (await page.js("window.old.isConnected")) return true;
    await page.js("player.play()");
  }, 25_000);
  await standsOut(page, "working");
  assert.equal(await page.js("window.old.isConnected"), true, "still the same");
  await page.js("player.play()");
  await until("the next round", () => page.js("!window.old.isConnected && player.state().clock === 'playing' && player.recorded()").then((now) => now && now < from + 2000), 20_000);
  await standsOut(page, "working");
  await page.tab.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await page.js("player.pause()");
  assert.deepEqual(await page.js(`(() => { demo.light("risk"); return ${lit}; })()`), ["orders"]);
});

walk("the page around a frame without the strip offers the change itself", async (t) => {
  const page = await visit(t, { scene, server }, "/led", { width: 900, height: 1300, visitor: "mouse" });
  assert.notEqual(await page.js("player.change()"), null, "the change is ready");
  const [seen, tray] = [new Set(), `document.getElementById("map-tray").checkVisibility()`];
  await rings(page, "part");
  await onlyTheList(page, seen, "the map");
  await tabOver(page, "the map");
  assert.deepEqual([...seen].sort(), ["agent", "part"]);
  await press(page, plate("cart"));
  await opens(page, "part");
  await press(page, allowed.close);
  await opens(page, null);
  await delay(500);
  assert.deepEqual([await ringed(page), await page.js(tray)], [null, false], "nothing points to what isn't there");
  await page.outside(`frame.contentWindow.demo.openChange("last")`);
  await opens(page, "change", "page");
  await lastStep(page);
  await onlyTheList(page, seen, "the explanation");
  // The page around it moves the card beside its own words.
  const card = () => page.js(`(({ left, right }) => [left, right, innerWidth])(document.getElementById("map-brief").getBoundingClientRect())`);
  const starts = (px) => page.js(`document.documentElement.style.setProperty("--demo-change-start", "${px}")`);
  const [stood] = await card();
  await starts("100px");
  const [moved] = await card();
  assert(moved > stood + 40, `the card moves: ${stood} to ${moved}`);
  await starts("5000px");
  const [far, right, room] = await card();
  assert(far > moved && right <= room, "and stays inside");
  const high = () => page.js(`document.getElementById("map-brief").offsetHeight`);
  const as = await high();
  await page.js(`document.documentElement.style.setProperty("--demo-open-height", "160px")`);
  assert.equal(await high(), as, "a height is for a phone alone");
  await page.js(`document.documentElement.style.removeProperty("--demo-open-height")`);
  await page.outside("frame.contentWindow.demo.close()");
  await opens(page, null);
  // And a part's panel under them.
  await page.js(`document.documentElement.style.setProperty("--demo-part-top", "1000px")`);
  await page.outside(`frame.contentWindow.demo.open("orders")`);
  await opens(page, "part", "page");
  await whole(page, "#map-sheet");
  assert.equal(await inFrame(page), true, "the frame has the focus since the visitor's press");
  assert.equal(await focused(page), "BODY", "and nothing that the page around it opened or closed takes it");
  const [title, close, foot, height] = await page.js(`(() => {
    const [title, close, panel] = ["#map-sheet .sheet-name", "#map-sheet .sheet-close", "#map-side"].map((selector) => document.querySelector(selector).getBoundingClientRect());
    return [title.top, close.top, panel.bottom, document.documentElement.clientHeight];
  })()`);
  assert(title > 1000 && close > 1000 && foot <= height, `the panel is under the line and inside: ${title}, ${close}, ${foot} of ${height}`);
  await page.js(`document.documentElement.style.setProperty("--demo-part-top", "5000px")`);
  const { top, bottom } = await page.js(`document.getElementById("map-side").getBoundingClientRect().toJSON()`);
  assert(top > 1000 && bottom - top > 100 && bottom <= height, `and stays inside: ${top} to ${bottom} of ${height}`);
  assert.deepEqual(page.errors, []);
});

walk("on a phone that is shorter than its map each part is in view from the first frame, and once it is turned", async (t) => {
  const page = await visit(t, { scene, server }, "/play/", { width: 375, height: 420, visitor: "touch" });
  const out = `(() => {
    const canvas = document.querySelector("#map .map-canvas").getBoundingClientRect();
    return [...document.querySelectorAll("#map .plate")].filter((node) => { const { left, top, right, bottom } = node.getBoundingClientRect(); return left < canvas.left || top < canvas.top || right > canvas.right || bottom > canvas.bottom; }).map(({ dataset }) => dataset.id);
  })()`;
  const scale = () => page.js(`new DOMMatrix(document.querySelector(".map-world").style.transform).a`);
  assert.deepEqual(await page.js(out), []);
  assert(await scale() < 0.5, "smaller than the page's own first frame would be");
  // Too narrow a phone on its side for the wide arrangement.
  for (const [width, height] of [[600, 330], [375, 420]]) {
    const was = await scale();
    await page.tab.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: true });
    await until("another scale", async () => await scale() !== was, 3000);
    await still(page);
    assert.deepEqual(await page.js(out), [], `at ${width}x${height}`);
  }
  assert.deepEqual(page.errors, []);
});

walk("on a phone the card in a led frame keeps its place", async (t) => {
  const page = await visit(t, { scene, server }, "/led-phone", { width: 390, height: 844, visitor: "touch" });
  await page.js(`document.documentElement.style.setProperty("--demo-change-start", "300px")`);
  await page.outside(`frame.contentWindow.demo.openChange("last")`);
  await opens(page, "change", "page");
  await lastStep(page);
  assert.equal(await page.js(`document.getElementById("map-tray").checkVisibility()`), false);
  const [left, right] = await page.js(`(({ left, right }) => [left, innerWidth - right])(document.getElementById("map-brief").getBoundingClientRect())`);
  assert.equal(left, right);
});

walk("on a phone what opens is no higher than the page around the frame says", async (t) => {
  const page = await visit(t, { scene, server }, "/led-phone", { width: 390, height: 844, visitor: "touch" });
  const holds = (px) => page.js(`document.documentElement.style.setProperty("--demo-open-height", "${px}")`);
  await playsTo(page, explained + 100);
  // Its box and the scroller in it, what doesn't fit, and which of its controls are whole inside, scrolled to the end.
  const look = (box, scroller, ...controls) => page.js(`(() => {
    const [box, scroller, ...controls] = ${JSON.stringify([box, scroller, ...controls])}.map((selector) => document.querySelector(selector));
    scroller.scrollTop = 1e4;
    const { top, bottom, height } = box.getBoundingClientRect();
    return { height: Math.round(height), hidden: scroller.scrollTop > 0, inside: controls.every((node) => { const at = node.getBoundingClientRect(); return at.height > 0 && at.top >= top && at.bottom <= bottom && at.bottom <= innerHeight; }) };
  })()`);
  for (const [call, by, box, scroller, ...controls] of [['open("cart")', "part", "#map-side", "#map-side"], ['openChange("last")', "change", "#map-brief", ".brief-cols", ".brief-back", "#brief-next"]]) {
    await demo(page, call);
    await opens(page, by, "page");
    await whole(page, by === "part" ? "#map-sheet" : "#map-brief");
    if (by === "change") await lastStep(page);
    const free = await look(box, scroller, ...controls);
    assert(free.height > 200, `${box} has more to show than 200 px: ${free.height}`);
    for (const [given, height] of [["200px", 200], ["50px", 160], ["2000px", free.height]]) {
      await holds(given);
      const held = await look(box, scroller, ...controls);
      assert.deepEqual([held.height, held.inside, held.hidden || height === free.height], [height, true, true], `${box} at ${given}`);
    }
    await holds("");
    assert.equal((await look(box, scroller)).height, free.height, "as before without it");
  }
  assert.deepEqual(page.errors, []);
});

walk("a film has no ring, and the row as the product draws it", async (t) => {
  const page = await visit(t, { scene, server }, "/play/?film&strip=off", { width: 1440, height: 900, visitor: "mouse" });
  const tray = `document.getElementById("map-tray").checkVisibility()`;
  assert.notEqual(await page.js("player.change()"), null, "the change is ready");
  await until("the row", () => page.js(tray), 3000);
  await delay(4000);
  assert.equal(await ringed(page), null);
  await page.js("demo.openChange()");
  await opens(page, "change", "page");
  assert.equal(await page.js(tray), true, "it stays beside the explanation");
  await page.js(`document.getElementById("map-tray").replaceChildren()`);
  assert.equal(await page.js(tray), false, "with nothing in it, it isn't there");
});

walk("the strip looks and stands as the page around it says", async (t) => {
  const page = await visit(t, { scene, server }, "/frame", { width: 1300, height: 900, visitor: "mouse" });
  await page.outside(`(() => {
    const { style } = frame.contentDocument.documentElement;
    for (const [name, value] of Object.entries({ ground: "rgb(1, 2, 3)", text: "rgb(4, 5, 6)", font: "Georgia", size: "20px", place: "10px 12px auto auto" })) style.setProperty("--demo-" + name, value);
  })()`);
  assert.deepEqual(await page.js(`(() => {
    const strip = document.querySelector(".demo-strip");
    const { backgroundColor, color, fontFamily, fontSize } = getComputedStyle(strip);
    const { top, right } = strip.getBoundingClientRect();
    return [backgroundColor, color, fontFamily, fontSize, top, innerWidth - right];
  })()`), ["rgb(1, 2, 3)", "rgb(4, 5, 6)", "Georgia", "20px", 10, 12]);
});

walk("with reduced motion the ring stands still, and without the strip the change is still offered", async (t) => {
  const page = await visit(t, { scene, server }, "/play/?strip=off", { width: 1440, height: 900, visitor: "mouse", media: { name: "prefers-reduced-motion", value: "reduce" } });
  const ring = `[...document.querySelectorAll(".plate, .map-tray")].filter((node) => { const { outlineStyle, outlineColor } = getComputedStyle(node); return outlineStyle === "solid" && !/, 0\\)$|transparent/.test(outlineColor); }).map((node) => node.dataset.id ?? node.id)`;
  // On an agent that is at work, wherever it stands, before one that isn't.
  const at = await page.js(`(() => {
    const agents = [...document.querySelectorAll("#map .avatar[data-on-plate]")];
    for (const agent of agents) agent.dataset.look = agent === agents.at(-1) ? "editing" : "finished";
    return agents.map((agent) => agent.closest(".plate").dataset.id);
  })()`);
  assert.notEqual(at[0], at.at(-1), "two parts have agents");
  assert.deepEqual(await until("a ring", async () => { const on = await page.js(ring); return on.length && on; }, 6000), [at.at(-1)]);
  assert.equal(await page.js("document.getAnimations().length"), 0);
  assert.equal(await page.js(`document.querySelector(".demo-strip")`), null);
  await press(page, plate("cart"));
  await opens(page, "part");
  await press(page, allowed.close);
  await until("the ring on the change", async () => (await page.js(ring)).join() === "map-tray", 3000);
  await comesBack(page);
});

walkAll("a visitor's view", 120_000);
