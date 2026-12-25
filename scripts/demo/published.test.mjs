// The playable the site shows (spec #1608, "Testing Decisions"): `site/play/`, once `build.mjs` has written it. What was built from a recording
// is checked there against nothing but itself and the player's source, since the recording isn't in the repository.
import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { privateStrings } from "./private.mjs";

const play = join(import.meta.dirname, "../../site/play");
const skip = !existsSync(play) && "there is no site/play/ yet";

test("the published recording holds no private string, and its project's licence is beside it", { skip }, () => {
  assert.deepEqual(privateStrings(JSON.parse(readFileSync(join(play, "recording.json"), "utf8"))), []);
  assert(readFileSync(join(play, "LICENSE"), "utf8").trim());
});

test("the published player is the one in scripts/demo/player/", { skip }, () => {
  const filesOf = (folder) => Object.fromEntries(readdirSync(folder).sort().map((name) => [name, readFileSync(join(folder, name), "utf8")]));
  assert.deepEqual(filesOf(join(play, "player")), filesOf(join(import.meta.dirname, "player")), "build site/play/ again");
});
