// Turns a recording into the playable (spec #1608, "The cut" and "The build"), a folder that any static server shows:
//   node scripts/demo/build.mjs <recording folder> [--out <folder>] [--longest-wait <seconds>]
// The folder is one that `record.mjs` made, `<its --out>/<port>/`; without `--out` the playable goes into `site/play/`. `cut.json` in it says
// what is played, `{ from, to, pairs }`. `--longest-wait` writes the pairs there, between the `from` and `to` it finds, else over the whole
// recording. They can then be edited by hand. The licence is the recording's own `LICENSE`, else the one in the recorded project's folder.
// It names everything it refuses, and then writes no playable. `strings.txt`, beside `cut.json`, holds every distinct string that would be
// published, to be read before it is.
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, extname, join, relative, resolve } from "node:path";
import { parseArgs } from "node:util";
import { gzipSync } from "node:zlib";
import { startChrome, until } from "./chrome.mjs";
import { cutLines, pairsFor, refusedExplanations, refusedPairs } from "./player/model.mjs";
import { linesOf } from "./player/replies.mjs";
import { privateStrings } from "./private.mjs";
import { serve } from "./serve.mjs";

const root = resolve(import.meta.dirname, "../..");
// What the first visit may load, compressed.
const most = 500_000;
const still = "first-frame.webp";
// plotkeeper's own public address, which the page's code links to and the site shows already. Its account is also a user name.
const own = "https://github.com/danielrispler/plotkeeper";

const filesIn = (folder) => readdirSync(folder, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile()).map((entry) => relative(folder, join(entry.parentPath, entry.name)).replaceAll("\\", "/")).sort();
const json = (path) => JSON.parse(readFileSync(path, "utf8"));

function cutIn(recording, lines, longest) {
  const path = join(recording, "cut.json");
  const cut = existsSync(path) ? json(path) : { from: lines[0].at, to: lines.at(-1).at };
  if (longest !== undefined) {
    cut.pairs = pairsFor(lines, cut, Number(longest) * 1000);
    writeFileSync(path, `{ "from": ${cut.from}, "to": ${cut.to}, "pairs": [\n${cut.pairs.map((pair) => `  ${JSON.stringify(pair)}`).join(",\n")}\n] }\n`);
  }
  return cut;
}

function licenceOf(recording, project) {
  const of = (folder) => existsSync(folder) ? readdirSync(folder).filter((name) => /^licen[cs]e/i.test(name)).map((name) => join(folder, name)) : [];
  return [...of(recording), ...of(project)][0];
}

// The page's own files as they were served, without their comments, which name the maintainer. What it loads from others keeps its own, which
// are their licences.
function writePage(from, to) {
  cpSync(from, to, { recursive: true });
  const scripts = readdirSync(from).filter((name) => extname(name) === ".js");
  execFileSync(process.execPath, [
    join(root, "node_modules/typescript/bin/tsc"), "--allowJs", "--noCheck", "--noResolve", "--removeComments", "--target", "ES2022", "--module", "ES2022", "--ignoreConfig", "--outDir", to,
    ...scripts.map((name) => join(from, name)),
  ], { stdio: ["ignore", "inherit", "inherit"] });
  for (const name of readdirSync(from).filter((each) => extname(each) === ".css")) writeFileSync(join(to, name), readFileSync(join(from, name), "utf8").replaceAll(/\/\*[\s\S]*?\*\/\n?/g, ""));
  // It is no app to install.
  rmSync(join(to, "manifest.webmanifest"), { force: true });
}

// The modules that `name` brings along, itself first.
function modulesFrom(folder, name, found = new Set()) {
  if (found.has(name)) return found;
  found.add(name);
  for (const [, next] of readFileSync(join(folder, name), "utf8").matchAll(/(?:^|[;\n])\s*(?:import|export)\b[^"';]*["']\.\/([^"']+)["']/g)) modulesFrom(folder, join(dirname(name), next), found);
  return found;
}

// The page as the playable opens it: the player stands where its own module stood, and loads that once it can answer it.
function writeIndex(folder) {
  const main = '<script type="module" src="main.js"></script>';
  const page = readFileSync(join(folder, "index.html"), "utf8").replaceAll(/<!--[\s\S]*?-->\s*/g, "").replaceAll(/\s*<link rel="(?:manifest|apple-touch-icon)"[^>]*>/g, "");
  if (!page.includes(main)) throw Error(`the recorded index.html doesn't load main.js as ${main}`);
  const player = filesIn(join(folder, "player")).map((name) => `player/${name}`);
  const head = [
    '<meta name="viewport" content="width=device-width, initial-scale=1">',
    '<meta name="robots" content="noindex">',
    ...player.filter((name) => name.endsWith(".css")).map((name) => `<link rel="stylesheet" href="${name}">`),
    ...["recording.json", "layouts.json"].map((name) => `<link rel="preload" href="${name}" as="fetch" crossorigin>`),
    ...modulesFrom(folder, "main.js").values().map((name) => `<link rel="modulepreload" href="${name}">`),
    ...player.filter((name) => name.endsWith(".mjs")).map((name) => `<script type="module" src="${name}"></script>`),
  ];
  writeFileSync(join(folder, "index.html"), page.replace(main, head.join("\n  ")));
}

// The first frame, drawn by the playable itself, which stands still on it when motion is reduced.
async function writeStill(folder) {
  const { origin, close } = await serve(folder);
  const profile = mkdtempSync(join(tmpdir(), "plotkeeper-build-"));
  let chrome;
  try {
    chrome = await startChrome(profile);
    const tab = await chrome.tab({ script: "" });
    await tab.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
    await tab.send("Page.navigate", { url: `${origin}/?strip=off` });
    await until("the first frame", () => tab.js("import('/player/player.mjs').then(({ player }) => player.drawn).then(() => true)"));
    const { data } = await tab.send("Page.captureScreenshot", { format: "webp", quality: 90 });
    writeFileSync(join(folder, still), data, "base64");
  } finally {
    await chrome?.stop();
    close();
    rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  }
}

// Every distinct string of the recording, the longest thing to read before it is published.
function stringsIn(value, found = new Set()) {
  if (typeof value === "string") found.add(value);
  else if (value !== null && typeof value === "object") for (const item of Object.values(value)) stringsIn(item, found);
  return found;
}

function* refusals(folder, { all, played, cut }) {
  for (const why of refusedPairs(all, cut)) yield `cut.json: ${why}`;
  for (const why of refusedExplanations(played)) yield why;
  const names = new Set();
  const files = filesIn(folder).filter((name) => /\.(html|css|m?js|json|svg)$/.test(name));
  for (const name of files) {
    const held = name.endsWith(".json") ? json(join(folder, name)) : { "": readFileSync(join(folder, name), "utf8").replaceAll(own, "") };
    for (const { place, what, text } of privateStrings(held)) {
      const said = `${name}: ${what}, ${text}`;
      if (names.has(said)) continue;
      names.add(said);
      yield `${name}${place.replace(/^\.$/, "")}: ${what}, ${text}`;
    }
  }
}

async function build(recording, out, longest) {
  // It is deleted first, so it is never a folder that holds something else.
  if (existsSync(out) && readdirSync(out).length && !existsSync(join(out, "player/player.mjs"))) throw Error(`${out} holds something that is no playable`);
  const all = linesOf(readFileSync(join(recording, "tape.jsonl"), "utf8"));
  const { version, project } = all.find(({ kind }) => kind === "start");
  const cut = cutIn(recording, all, longest);
  if (!cut.pairs) throw Error(`${join(recording, "cut.json")} has no pairs yet: --longest-wait <seconds> writes them`);
  const licence = licenceOf(recording, project);
  if (!licence) throw Error(`there is no licence in ${recording}, nor in ${project}`);

  const folder = mkdtempSync(join(tmpdir(), "plotkeeper-play-"));
  try {
    writePage(join(recording, "page"), folder);
    cpSync(join(import.meta.dirname, "player"), join(folder, "player"), { recursive: true });
    cpSync(join(import.meta.dirname, "layouts.json"), join(folder, "layouts.json"));
    cpSync(licence, join(folder, "LICENSE"));
    writeIndex(folder);
    const played = cutLines(all, cut);
    writeFileSync(join(folder, "recording.json"), JSON.stringify({ version, project, ...cut, lines: played }));
    writeFileSync(join(recording, "strings.txt"), `${[...stringsIn(played)].sort().join("\n")}\n`);

    const refused = [...refusals(folder, { all, played, cut })];
    const sizes = filesIn(folder).filter((name) => name !== "LICENSE").map((name) => [name, gzipSync(readFileSync(join(folder, name))).length]);
    const load = sizes.reduce((sum, [, size]) => sum + size, 0);
    if (load > most) refused.push(`the first load is ${Math.round(load / 1000)} KB compressed, over ${most / 1000} KB: ${sizes.sort((a, b) => b[1] - a[1]).slice(0, 3).map(([name, size]) => `${name} ${Math.round(size / 1000)}`).join(", ")}`);
    if (refused.length) throw Error(`refused:\n  ${refused.join("\n  ")}`);

    await writeStill(folder);
    rmSync(out, { recursive: true, force: true });
    mkdirSync(dirname(out), { recursive: true });
    cpSync(folder, out, { recursive: true });
    console.log(`build: ${out}, ${((cut.pairs.at(-1)[1]) / 1000).toFixed(1)} s of ${((cut.to - cut.from) / 1000).toFixed(1)} s, a first load of ${Math.round(load / 1000)} KB compressed, of which the recording is ${Math.round(sizes.find(([name]) => name === "recording.json")[1] / 1000)}\n  read ${join(recording, "strings.txt")} before it is published`);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

try {
  const { values, positionals } = parseArgs({ allowPositionals: true, options: { out: { type: "string" }, "longest-wait": { type: "string" } } });
  const longest = values["longest-wait"];
  if (positionals.length !== 1 || (longest !== undefined && !(Number(longest) >= 0))) throw Error("usage: node scripts/demo/build.mjs <recording folder> [--out <folder>] [--longest-wait <seconds>]");
  await build(resolve(positionals[0]), resolve(values.out ?? join(root, "site/play")), longest);
} catch (error) {
  console.error(`build: ${error.message}`);
  process.exitCode = 1;
}
