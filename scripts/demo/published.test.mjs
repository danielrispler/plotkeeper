// What the site serves. First the playable (spec #1608, "Testing Decisions"): `site/play/`, once `build.mjs` has written it. What was built from a recording
// is checked there against nothing but itself and the player's source, since the recording isn't in the repository.
import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { privateStrings } from "./private.mjs";

const site = join(import.meta.dirname, "../../site");
const play = join(site, "play");
const skip = !existsSync(play) && "there is no site/play/ yet";

test("the published recording holds no private string, and its project's licence is beside it", { skip }, () => {
  assert.deepEqual(privateStrings(JSON.parse(readFileSync(join(play, "recording.json"), "utf8"))), []);
  assert(readFileSync(join(play, "LICENSE"), "utf8").trim());
});

test("the published player is the one in scripts/demo/player/", { skip }, () => {
  const filesOf = (folder) => Object.fromEntries(readdirSync(folder).sort().map((name) => [name, readFileSync(join(folder, name), "utf8")]));
  assert.deepEqual(filesOf(join(play, "player")), filesOf(join(import.meta.dirname, "player")), "build site/play/ again");
});

// What `demo.test.mjs` holds of a page that is built, for the one that is served (#1691).
test("the published page starts the player by one script", { skip }, () => {
  assert.deepEqual([...readFileSync(join(play, "index.html"), "utf8").matchAll(/<script type="module" src="([^"]+)"/g)].map(([, name]) => name), ["player/strip.mjs"], "build site/play/ again");
});

// A video that is full range, or doesn't say what its colours are, looks too dark on some phones: a box in the page's black (spec #1665).
test("every video says that its colours are bt709, in limited range", () => {
  const videos = readdirSync(site, { recursive: true }).filter((path) => path.endsWith(".mp4"));
  assert(videos.length);
  const colours = (path) => {
    const file = readFileSync(join(site, path));
    const at = file.indexOf("colrnclx", 0, "latin1");
    // Primaries, transfer and matrix, two bytes each, then the range in the first bit of the next one.
    return at < 0 ? "none" : file.subarray(at + 8, at + 15).toString("hex");
  };
  assert.deepEqual(Object.fromEntries(videos.map((path) => [path, colours(path)])), Object.fromEntries(videos.map((path) => [path, "00010001000100"])));
});
