// The film (spec #1608, "The film"), with `npm run demo:check`: the scene is recorded on its own map and on the free one, and each is rendered as
// `film.mjs` is run by hand. Two rules of the film's clock are held on an empty page.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { appendFileSync, cpSync, existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, describe, test } from "node:test";
import { startChrome } from "./chrome.mjs";
import { filmClock } from "./film-clock.js";
import { linesOf } from "./player/replies.mjs";
import { makeScene, recordScenes } from "./scene.mjs";
import { cutTape } from "./visitor.mjs";

let scene, explained, free, cut;
// Rendered side by side.
const takes = [];
const take = (what, run) => takes.push([what, run]);

for (const signal of ["SIGINT", "SIGTERM"]) process.once(signal, () => process.exit(1));

before(async () => {
  scene = makeScene();
  [explained, free] = await recordScenes(scene, 10, [scene.repo, scene.free]);
  cut = JSON.parse(readFileSync(join(explained, "cut.json"), "utf8"));
});
after(() => scene?.stop());

let films = 0;
/** Renders `shot` of `recording`, from `from` ms into the cut and `ms` long, in real time. */
async function film(recording, { from = 0, ms = 1000, ...shot }) {
  const out = join(scene.work, `film-${++films}`);
  const start = cut.from + from;
  writeFileSync(`${out}-cut.json`, JSON.stringify({ from: start, to: start + ms, pairs: [[start, 0], [start + ms, ms]] }));
  writeFileSync(`${out}.json`, JSON.stringify({ size: [1000, 700], scale: 1, fps: 2, cut: `${out}-cut.json`, layout: "auto", strip: false, sheet: "short", presses: [], ...shot }));
  const child = spawn(process.execPath, [join(import.meta.dirname, "film.mjs"), recording, `${out}.json`, out], { env: { ...process.env, TMPDIR: scene.work }, stdio: ["ignore", "ignore", "pipe"] });
  let said = "";
  child.stderr.on("data", (chunk) => { said += chunk; });
  const [code] = await once(child, "exit");
  const files = existsSync(out) ? readdirSync(out).sort() : [];
  return {
    code, said,
    files: files.filter((name) => name.endsWith(".png")),
    pictures: files.filter((name) => name.endsWith(".png")).map((name) => readFileSync(join(out, name))),
    frames: files.includes("frames.jsonl") ? readFileSync(join(out, "frames.jsonl"), "utf8").trim().split("\n").map((line) => JSON.parse(line)) : [],
  };
}
// The first time in the cut that an agent goes to another plate, and which one. The closed zone has one for both of its parts.
function moveIn(recording) {
  const at = new Map();
  for (const line of linesOf(readFileSync(join(recording, "tape.jsonl"), "utf8"))) {
    if (line.kind !== "event" || line.name !== "sessions") continue;
    for (const { id, last_touch: touch } of line.data) {
      const part = scene.parts.find((each) => touch?.path.includes(`/${each}/`))?.replace("reports", "stock");
      if (at.has(id) && at.get(id) !== part && line.at > cut.from + 500) return { at: line.at, id };
      at.set(id, part);
    }
  }
  throw Error("no agent moves in the cut");
}
const sizeOf = (png) => [png.readUInt32BE(16), png.readUInt32BE(20)];
// `recording` again under `name`, changed by `change`, which is given its folder.
function copyOf(recording, name, change) {
  const folder = join(scene.work, name);
  cpSync(recording, folder, { recursive: true });
  change(folder);
  return folder;
}
const inside = ([x, y, w, h], [width, height]) => w > 0 && h > 0 && x >= 0 && y >= 0 && x + w <= width && y + h <= height;

take("a recording without an explanation, in numbered frames that say where everything is", async () => {
  const { code, said, files, pictures, frames } = await film(free, { fps: 4, scale: 2 });
  assert.equal(code, 0, said);
  assert.deepEqual(files, ["00000.png", "00001.png", "00002.png", "00003.png"]);
  assert.deepEqual(pictures.map(sizeOf), Array(4).fill([2000, 1400]));
  assert.deepEqual(frames.map(({ frame, played, recorded, sheet, explanation }) => [frame, played, recorded - cut.from, sheet, explanation]), [0, 250, 500, 750].map((ms, i) => [i, ms, ms, null, null]));
  for (const { parts, agents } of frames) {
    assert(scene.parts.every((id) => inside(parts[id], [1000, 700])), JSON.stringify(parts));
    assert(Object.keys(agents).length && Object.values(agents).every((box) => inside(box, [1000, 700])), JSON.stringify(agents));
  }
});

take("a press opens its part in its own frame, and time goes on", async () => {
  const { code, said, frames } = await film(explained, { ms: 1500, fps: 4, presses: [{ at: 1000, on: "close" }, { at: 450, on: { part: "cart" } }] });
  assert.equal(code, 0, said);
  assert.deepEqual(frames.map(({ sheet }) => sheet !== null && inside(sheet, [1000, 700])), [false, false, true, true, false, false]);
  assert.deepEqual(frames.map(({ recorded }) => recorded - cut.from), [0, 250, 500, 750, 1000, 1250]);
});

take("the explanation opens at its first step, and Next and Back go through it", async () => {
  // The first step asks something: Next answers it, then goes on to the last step, where it is Done.
  const presses = ["change", "next", "next", "back", "next", "next", "change", "leave"].map((on, i) => ({ at: i * 100, on }));
  const { code, said, frames } = await film(explained, { ms: 800, fps: 10, presses });
  assert.equal(code, 0, said);
  assert.deepEqual(frames.map(({ explanation }) => explanation !== null && inside(explanation, [1000, 700])), [true, true, true, true, true, false, true, false]);
});

take("the panel is short or whole, and the strip is left out, as the shot says", async () => {
  // The page shows what it is told, and whether it has a strip, by the size of the panel.
  // And it fails when it is given what an older recorder kept and today's leaves out.
  const telling = copyOf(explained, "telling", (folder) => {
    cutTape(folder, () => (line) => {
      if (line.name === "sessions") for (const session of line.data ?? line.body) session.line = "Said in the terminal";
      return line;
    });
    appendFileSync(join(folder, "page/main.js"), '\nimport("./recording.json", { with: { type: "json" } }).then((given) => { if (JSON.stringify(given.default).includes("Said in the terminal")) throw Error("kept"); });\n');
    appendFileSync(join(folder, "page/style.css"), `
      [data-demo-sheet="short"] #map-sheet { box-sizing: border-box; height: 210px !important; }
      [data-demo-sheet="whole"] #map-sheet { box-sizing: border-box; height: 310px !important; }
      :root #map-sheet { width: 250px !important; }
      :root:has(.demo-strip) #map-sheet { width: 200px !important; }`);
  });
  const taken = await Promise.all([{ sheet: "short", strip: false }, { sheet: "whole", strip: true }].map((shot) => film(telling, { ms: 100, fps: 10, presses: [{ at: 0, on: { part: "cart" } }], ...shot })));
  assert.deepEqual(taken.map(({ frames, said }) => frames[0]?.sheet?.slice(2) ?? said), [[250, 210], [200, 310]]);
});

take("what can't be rendered stops it, with what and when", async () => {
  const unanswered = copyOf(explained, "unanswered", (folder) => {
    const tape = join(folder, "tape.jsonl");
    writeFileSync(tape, linesOf(readFileSync(tape, "utf8")).filter(({ name, args }) => name !== "map_history" || args.part !== "mail").map((line) => `${JSON.stringify(line)}\n`).join(""));
  });
  const spoilt = copyOf(explained, "spoilt", (folder) => appendFileSync(join(folder, "page/main.js"), '\nsetTimeout(() => { throw Error("spoilt"); }, 3200);\n'));
  const press = (on) => ({ fps: 10, presses: [{ at: 200, on }] });
  const refused = [
    [unanswered, press({ part: "mail" }), /press on "mail" at 200 ms.*map_history/],
    [explained, press({ part: "attic" }), /press on "attic" at 200 ms.*no such part.*cart/],
    [explained, press("next"), /press on "next" at 200 ms.*no explanation is open/],
    [explained, press("close"), /press on "close" at 200 ms.*nothing is open/],
    [free, press("change"), /press on "change" at 200 ms.*no change is ready/],
    [explained, { ms: 200, presses: press("change").presses }, /press on "change" at 200 ms.*the film ends at 200/],
    [spoilt, { fps: 10 }, /frame 2: an error in the page: Error: spoilt/],
    [explained, { layout: "tall" }, /layout "tall".*wide.*phone.*auto/],
  ];
  const taken = await Promise.all(refused.map(([recording, shot]) => film(recording, shot)));
  for (const [i, [, , why]] of refused.entries()) {
    assert.equal(taken[i].code, 1, String(why));
    assert.match(taken[i].said, why);
  }
});

// Runs `script` on an empty page with the film's clock, and without the film's Chrome flags, which its rules don't need. `realFrame` there is
// the browser's own.
async function underClock(name, script) {
  const chrome = await startChrome(join(scene.work, name));
  try {
    const tab = await chrome.tab({ script: `window.realFrame = requestAnimationFrame.bind(window); (${filmClock})()` });
    await tab.send("Page.navigate", { url: "about:blank" });
    return await tab.js(`(async () => { ${script} })()`);
  } finally {
    await chrome.stop();
  }
}

take("an answer that the page waits for is read before an animation that is due ends", async () => {
  assert.deepEqual(await underClock("order", `
    const order = [];
    // Its last bytes come two of the browser's own frames after the page asked, and an animation's end takes one.
    const answer = () => new Response(new ReadableStream({ start(body) {
      realFrame(() => realFrame(() => { body.enqueue(new TextEncoder().encode("{}")); body.close(); }));
    } }));
    setTimeout(() => void answer().json().then(() => order.push("answer")), 60_000);
    document.documentElement.animate({ opacity: [0, 1] }, 60_000).onfinish = () => order.push("end");
    await film.to(0);
    await film.to(60_000);
    return order;
  `), ["answer", "end"]);
});

take("what begins to move is held before the browser draws it", async () => {
  assert.deepEqual(await underClock("held", `
    document.head.innerHTML = "<style>@keyframes named { from { opacity: 0 } } .named { animation: named 60s } .moves { transition: opacity 60s } .moves.gone { opacity: 0 }</style>";
    document.body.innerHTML = '<p class="moves"></p><p></p><p></p>';
    const [moves, named, own] = document.querySelectorAll("p");
    await film.to(0);
    moves.classList.add("gone");
    named.classList.add("named");
    own.animate({ opacity: [0, 1] }, 60_000);
    return new Promise((done) => realFrame(() => done(document.getAnimations().map(({ playState }) => playState))));
  `), ["paused", "paused", "paused"]);
});

// `explained` on a machine that holds the page up for `ms` now and then, in the browser's own time, which the page can't tell but by an event.
// What Chrome does beside the page's code meanwhile then comes out otherwise each time.
const heldUp = (ms) => copyOf(explained, `held-${ms}`, (folder) => appendFileSync(join(folder, "page/main.js"), `
{
  const [{ port1, port2 }, real] = [new MessageChannel(), () => new Event("now").timeStamp];
  let turn = 0;
  port1.onmessage = () => {
    const began = real();
    if (document.timeline.currentTime) throw Error("an animation runs in the browser's own time");
    if (++turn % 7 === 0) while (real() - began < ${ms});
    port2.postMessage(null);
  };
  port2.postMessage(null);
}
`));

take("a recording rendered five times is the same pictures, however the machine is held up", async () => {
  const { at, id } = moveIn(explained);
  // Each fade begins before the last one's end.
  const presses = Array.from({ length: 16 }, (_, i) => ({ at: 200 + i * 300, on: i % 2 ? "close" : { part: i % 4 ? "mail" : "cart" } }));
  const ms = Math.max(5000, Math.ceil((at - cut.from + 2100) / 100) * 100);
  const [one, ...others] = await Promise.all([explained, ...[5, 12, 25, 40].map(heldUp)].map((recording) => film(recording, { ms, fps: 10, strip: true, sheet: "whole", presses })));
  assert.equal(one.code, 0, one.said);
  assert.equal(one.files.length, ms / 100);
  for (const other of others) {
    assert.equal(other.code, 0, other.said);
    assert.deepEqual(one.pictures.flatMap((picture, i) => (other.pictures[i]?.equals(picture) ? [] : [i])), [], "frames that differ");
    assert.deepEqual(other.frames, one.frames);
  }
  const places = one.frames.filter(({ recorded }) => recorded > at - 300 && recorded < at + 2000).map(({ agents }) => agents[id].slice(0, 2).join());
  assert(new Set(places).size > 5, `it moves over many frames: ${places.join(" ")}`);
  assert(new Set(one.pictures.map((picture) => picture.toString("base64"))).size > 10);
});

describe("a film of a recording", { concurrency: 4 }, () => {
  for (const [what, run] of takes) test(what, { timeout: 150_000 }, run);
});
