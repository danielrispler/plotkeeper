// Renders a moment of a recording as numbered PNG frames, the same picture every time (spec danielrispler/plotkeeper#1608, "The film"):
//   node scripts/demo/film.mjs <recording folder> <shot.json> <out>
// The shot says what, and `docs/studio/demo.md` what each of its fields is. Beside the frames it writes `frames.jsonl`, which says where
// everything is in each. The page plays as in the playable, but nothing that is open holds its clock: a press comes at a time of the cut.
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { startChrome, until } from "./chrome.mjs";
import { filmClock } from "./film-clock.js";
import { tapeIn, writePlayer } from "./page.mjs";
import { cutLines, recordedAt, refusedPairs } from "./player/model.mjs";
import { serve } from "./serve.mjs";

const json = (path) => JSON.parse(readFileSync(path, "utf8"));
// How long the page has to come to rest before the first frame, in its own time: what fades in when it opens is no part of the recording.
const rest = 3000;
// The page tells its port, which is another one for each film's server, so it is opened at an address that has none.
const address = "https://film.invalid";

// Run in the page. Where everything is, in its pixels.
function places() {
  const boxOf = (node) => {
    const { x, y, width, height } = node.getBoundingClientRect();
    return [x, y, width, height].map((n) => Math.round(n * 100) / 100);
  };
  const all = (selector, name) => Object.fromEntries([...document.querySelectorAll(selector)].map((node) => [node.dataset[name], boxOf(node)]));
  const { open } = player.state();
  return {
    parts: all("#map .plate[data-id]:not(.zone)", "id"),
    // One that travels is where its picture is.
    agents: { ...all("#map .avatar[data-on-plate]", "agent"), ...all("#map .crew-trip .avatar", "agent") },
    sheet: open === "part" ? boxOf(document.getElementById("map-sheet")) : null,
    explanation: open === "change" ? boxOf(document.getElementById("map-brief")) : null,
  };
}

// Run in the page: does what `on` says, as the page around a frame does it, so nothing takes the keyboard's focus. It gives back what is wrong
// with it, or how the player's state has to be once it is done.
async function press(on) {
  const { open, parts, openChange, close } = window.demo;
  const now = player.state().open;
  if (on.part) {
    const plates = [...document.querySelectorAll("#map .plate[data-id]:not(.zone)")].map(({ dataset }) => dataset.id);
    const ids = [...new Set([...plates, ...Object.keys(parts())])];
    if (!ids.includes(on.part)) return { wrong: `the map has no such part; it has ${ids.join(", ")}` };
    open(on.part);
    return { open: "part" };
  }
  if (on === "change") {
    if (player.change() === null) return { wrong: "no change is ready for review by then" };
    openChange();
    return { open: "change" };
  }
  if (on === "close") {
    if (!now) return { wrong: "nothing is open" };
    close();
    return { open: null };
  }
  if (now !== "change") return { wrong: "no explanation is open" };
  const button = document.querySelector(`#map-brief .brief-${on}`);
  if (on === "next" && button.disabled) {
    const { player: reader, steps } = await import(new URL("map-brief-player.js", document.baseURI));
    const { kind, key } = steps()[reader.current().step].check;
    if (kind === "pick") document.querySelectorAll("#map-brief .brief-opt")[key].click();
    else for (const id of key) document.querySelector(`#map .plate[data-id="${CSS.escape(id)}"]`).click();
  }
  if (button.disabled) return { wrong: "its button can't be pressed on this step" };
  button.click();
  return {};
}

const layouts = [...Object.keys(json(join(import.meta.dirname, "layouts.json"))), "auto"];
const named = ({ at, on }) => `the press on ${JSON.stringify(on.part ?? on)} at ${at} ms`;

function check({ layout, sheet, presses = [] }, { pairs }) {
  if (!layouts.includes(layout)) throw Error(`there is no layout ${JSON.stringify(layout)}, only ${layouts.join(", ")}`);
  if (!["short", "whole"].includes(sheet)) throw Error(`sheet is "short" or "whole", not ${JSON.stringify(sheet)}`);
  for (const each of presses) {
    if (!each.on?.part && !["change", "next", "back", "leave", "close"].includes(each.on)) throw Error(`${JSON.stringify(each)} is no press`);
    if (!(each.at >= 0 && each.at < pairs.at(-1)[1])) throw Error(`${named(each)} never comes: the film ends at ${pairs.at(-1)[1]}`);
  }
}

function writeFilm(folder, recording, cut) {
  const { version, project, lines } = tapeIn(recording);
  const refused = refusedPairs(lines, cut);
  if (refused.length) throw Error(`the cut is refused:\n  ${refused.join("\n  ")}`);
  cpSync(join(recording, "page"), folder, { recursive: true });
  writePlayer(folder, { version, project, ...cut, lines: cutLines(lines, cut) });
}

// The page of the shot, at rest on the cut's start.
async function openPage(chrome, origin, { size: [width, height], scale, layout, strip, sheet }) {
  const errors = [];
  const heard = (method, { requestId, request, exceptionDetails }) => {
    if (method === "Fetch.requestPaused") void tab.send("Fetch.continueRequest", { requestId, url: request.url.replace(address, origin) }).catch(() => {});
    if (method === "Runtime.exceptionThrown") errors.push(exceptionDetails.exception?.description ?? exceptionDetails.text);
  };
  const tab = await chrome.tab({ script: `(${filmClock})()`, heard });
  await tab.send("Fetch.enable");
  await tab.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: false });
  await tab.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });
  // An animation would begin in the browser's own time, and on a busy machine be over before the film's clock takes it.
  await tab.send("Animation.enable");
  await tab.send("Animation.setPlaybackRate", { playbackRate: 0 });
  await tab.send("Page.navigate", { url: `${address}/?${new URLSearchParams({ film: "", layout, ...(!strip && { strip: "off" }) })}` });
  await until("the player", () => tab.js(`import("/player/player.mjs").then(({ player }) => {
    window.player = player;
    player.pause();
    void player.drawn.then(() => { window.drawn = true; });
    return true;
  }, () => false)`));
  await until("the map", () => tab.js("film.to(0).then(() => window.drawn)"));
  await tab.js(`document.documentElement.dataset.demoSheet = ${JSON.stringify(sheet)}`);
  for (let at = 100; at <= rest; at += 100) await tab.js(`film.to(${at})`);
  await tab.js("player.play()");
  return { ...tab, errors };
}

// Run in the page. Chrome keeps the layers that it once made of the page, and how their edges come out hangs on when that was. A hint that
// comes and goes has it make them anew.
async function layAnew() {
  for (const hint of ["opacity", ""]) {
    document.body.style.willChange = hint;
    await film.drawn();
  }
}

// Nothing the page asked for may be missing in what it shows, and nothing in it may have failed.
async function answered(tab, what) {
  if (tab.errors.length) throw Error(`${what}: an error in the page: ${tab.errors.join("\n")}`);
  const misses = await tab.js("player.misses");
  if (misses.length) throw Error(`${what}: the recording has no answer to ${misses.join(", nor to ")}`);
}

// The clock stands meanwhile, so what a press asks for is answered from what was there at its time, or not at all.
async function pressAt(tab, each) {
  await tab.js(`film.to(${rest + each.at})`);
  await answered(tab, `before ${named(each)}`);
  await tab.js("player.pause()");
  const { wrong, open } = await tab.js(`(${press})(${JSON.stringify(each.on)})`);
  if (wrong) throw Error(`${named(each)}: ${wrong}`);
  let settled = false;
  for (let turn = 0; turn < 20 && !settled; turn++) {
    await tab.js(`film.to(${rest + each.at})`);
    await answered(tab, named(each));
    settled = open === undefined || await tab.js("player.state().open") === open;
  }
  if (!settled) throw Error(`${named(each)} opened nothing`);
  await tab.js("player.play()");
}

async function takeFrames(tab, { fps, presses = [] }, { pairs }, out) {
  const frames = [];
  const coming = presses.toSorted((a, b) => a.at - b.at);
  for (let frame = 0; (frame * 1000) / fps < pairs.at(-1)[1]; frame++) {
    const played = (frame * 1000) / fps;
    while (coming[0]?.at <= played) await pressAt(tab, coming.shift());
    await tab.js(`film.to(${rest + played})`);
    await answered(tab, `frame ${frame}`);
    await tab.js(`(${layAnew})()`);
    const { data } = await tab.send("Page.captureScreenshot", { format: "png", optimizeForSpeed: true });
    writeFileSync(join(out, `${String(frame).padStart(5, "0")}.png`), data, "base64");
    frames.push({ frame, played: Math.round(played), recorded: Math.round(recordedAt(pairs, played)), ...await tab.js(`(${places})()`) });
    writeFileSync(join(out, "frames.jsonl"), frames.map((each) => `${JSON.stringify(each)}\n`).join(""));
  }
  return frames.length;
}

async function render(recording, shot, out) {
  if (existsSync(out) && readdirSync(out).length) throw Error(`${out} holds something already`);
  const cut = json(resolve(recording, shot.cut));
  const work = mkdtempSync(join(tmpdir(), "plotkeeper-film-"));
  process.on("exit", () => rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }));
  let chrome, server;
  try {
    const folder = join(work, "page");
    writeFilm(folder, recording, cut);
    check(shot, cut);
    mkdirSync(out, { recursive: true });
    server = await serve(folder);
    // The graphics chip rounds a colour now one way, now the other. And a fade that Chrome's compositor has begun in its own thread, before
    // the film's clock takes it, can stay in the picture as it was there, whatever the page says of it since.
    chrome = await startChrome(join(work, "chrome"), ["--disable-gpu-rasterization", "--disable-threaded-animation"]);
    const tab = await openPage(chrome, server.origin, shot);
    const began = performance.now();
    const count = await takeFrames(tab, shot, cut, out);
    console.log(`film: ${count} frames in ${out}, ${((performance.now() - began) / 1000 / count).toFixed(2)} s each`);
  } finally {
    await chrome?.stop();
    server?.close();
  }
}

// Chrome and the folder it works in go with it.
for (const signal of ["SIGINT", "SIGTERM"]) process.once(signal, () => process.exit(1));
try {
  const given = process.argv.slice(2);
  if (given.length !== 3) throw Error("usage: node scripts/demo/film.mjs <recording folder> <shot.json> <out>");
  const [recording, shot, out] = given.map((path) => resolve(path));
  await render(recording, json(shot), out);
} catch (error) {
  console.error(`film: ${error.message}`);
  process.exitCode = 1;
}
