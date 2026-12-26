// A recording's tape and page: as they may be published and what is private in the page, for the build and the recorder, and with the player in
// it, for the playable (`build.mjs`) and for a film (`film.mjs`).
import { execFileSync } from "node:child_process";
import { cpSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, extname, join, relative, resolve } from "node:path";
import { asSaved, linesOf } from "./player/replies.mjs";
import { privateStrings } from "./private.mjs";

// plotkeeper's own public address, which the page's code links to and the site shows already. Its account is also a user name.
const own = "https://github.com/danielrispler/plotkeeper";

/** The files in `folder` and below, as paths in it. */
export const filesIn = (folder) => readdirSync(folder, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile()).map((entry) => relative(folder, join(entry.parentPath, entry.name)).replaceAll("\\", "/")).sort();

/** The tape in the folder `recording`, `{ version, project, lines }`, without what an older recorder kept and today's leaves out. */
export function tapeIn(recording) {
  const tape = linesOf(readFileSync(join(recording, "tape.jsonl"), "utf8"));
  const { version, project } = tape.find(({ kind }) => kind === "start");
  return { version, project, lines: tape.map((line) => (line.kind === "reply" || line.kind === "event" ? asSaved(line, project) : line)) };
}

/**
 * The page's own files as they were served, without their comments, which name the maintainer. What it loads from others keeps its own, which
 * are their licences.
 */
export function writePage(from, to) {
  cpSync(from, to, { recursive: true });
  const named = (ending) => readdirSync(from).filter((name) => extname(name) === ending);
  execFileSync(process.execPath, [
    resolve(import.meta.dirname, "../../node_modules/typescript/bin/tsc"), "--allowJs", "--noCheck", "--noResolve", "--removeComments", "--target", "ES2022", "--module", "ES2022", "--ignoreConfig", "--outDir", to,
    ...named(".js").map((name) => join(from, name)),
  ], { stdio: ["ignore", "inherit", "inherit"] });
  for (const [ending, comments] of [[".css", /\/\*[\s\S]*?\*\/\n?/g], [".html", /<!--[\s\S]*?-->\s*/g]]) {
    for (const name of named(ending)) writeFileSync(join(to, name), readFileSync(join(from, name), "utf8").replaceAll(comments, ""));
  }
  // It is no app to install.
  rmSync(join(to, "manifest.webmanifest"), { force: true });
}

/** Each private string in the files of `folder` that hold text, named once in each file. */
export function* privateInFiles(folder) {
  for (const name of filesIn(folder).filter((each) => /\.(html|css|m?js|json|svg)$/.test(each))) {
    const text = readFileSync(join(folder, name), "utf8");
    const seen = new Set();
    for (const { place, what, text: string } of privateStrings(name.endsWith(".json") ? JSON.parse(text) : { "": text.replaceAll(own, "") })) {
      const words = `${what}, ${string}`;
      if (seen.has(words)) continue;
      seen.add(words);
      yield `${name}${place.replace(/^\.$/, "")}: ${words}`;
    }
  }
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
  const page = readFileSync(join(folder, "index.html"), "utf8").replaceAll(/\s*<link rel="(?:manifest|apple-touch-icon)"[^>]*>/g, "");
  if (!page.includes(main)) throw Error(`the recorded index.html doesn't load main.js as ${main}`);
  const player = filesIn(join(folder, "player")).map((name) => `player/${name}`);
  // One script alone, which imports the others: Safari before 27 can run a second one before `player.mjs`, which waits for the recording, is done.
  const start = "player/strip.mjs";
  const head = [
    '<meta name="viewport" content="width=device-width, initial-scale=1">',
    '<meta name="robots" content="noindex">',
    ...player.filter((name) => name.endsWith(".css")).map((name) => `<link rel="stylesheet" href="${name}">`),
    ...["recording.json", "layouts.json"].map((name) => `<link rel="preload" href="${name}" as="fetch" crossorigin>`),
    ...["main.js", start].flatMap((name) => [...modulesFrom(folder, name)]).map((name) => `<link rel="modulepreload" href="${name}">`),
    `<script type="module" src="${start}"></script>`,
  ];
  writeFileSync(join(folder, "index.html"), page.replace(main, head.join("\n  ")));
}

/** Puts the player into `folder`, which holds the recorded page's files, with what it plays: `recording` is `recording.json`'s content. */
export function writePlayer(folder, recording) {
  cpSync(join(import.meta.dirname, "player"), join(folder, "player"), { recursive: true });
  cpSync(join(import.meta.dirname, "layouts.json"), join(folder, "layouts.json"));
  writeFileSync(join(folder, "recording.json"), JSON.stringify(recording));
  writeIndex(folder);
}
