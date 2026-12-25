// The recorded page with the player in it, for the playable (`build.mjs`) and for a film (`film.mjs`).
import { cpSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";

/** The files in `folder` and below, as paths in it. */
export const filesIn = (folder) => readdirSync(folder, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile()).map((entry) => relative(folder, join(entry.parentPath, entry.name)).replaceAll("\\", "/")).sort();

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

/** Puts the player into `folder`, which holds the recorded page's files, with what it plays: `recording` is `recording.json`'s content. */
export function writePlayer(folder, recording) {
  cpSync(join(import.meta.dirname, "player"), join(folder, "player"), { recursive: true });
  cpSync(join(import.meta.dirname, "layouts.json"), join(folder, "layouts.json"));
  writeFileSync(join(folder, "recording.json"), JSON.stringify(recording));
  writeIndex(folder);
}
