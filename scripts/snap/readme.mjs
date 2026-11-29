// `npm run snap:readme`: draws the README's pictures into docs/studio/assets/readme/, dark, from fixtures, with headless Chrome:
// hero.png (the whole page, on the `readmeHero` fixture), spotlit.png (`readmeSpotlit`), first-map.png (`readmeFirstMap`) and brief.gif (a PR brief playing on its Map diff, the `readmeBrief` fixture in
// frame mode: snap keeps a PNG per moment the fixture names, and `ffmpeg` joins them into a looping GIF, each frame held as long as
// the fixture said). A fixture that finds its content missing logs `snap:fail`, which stops this run. Run `npm run build` first.
// Needs Chrome and `ffmpeg` (`brew install ffmpeg`). The GIF is over its budget, and the run fails with its size, at more than 1200 px
// wide or 4 MB. All four are drawn and checked in a temp folder first, so a run that fails leaves the committed pictures as they were.
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { readmeSize } from "./fixtures-readme.ts";

const here = dirname(fileURLToPath(import.meta.url));
const folder = resolve(here, "../../docs/studio/assets/readme");
const pictures = ["hero.png", "spotlit.png", "first-map.png", "brief.gif"];
const gifWidth = 1100;
const maxWidth = 1200;
const maxBytes = 4 * 1024 * 1024;

// A failure of this run: its message is printed, without a stack, and the run exits non-zero once the temp folder is gone.
class Stop extends Error {}
const fail = (message) => {
  throw new Stop(message);
};

// Runs snap on one fixture at the pictures' size; a failure stops this run.
const snap = (fixture, file, env = {}) => {
  const run = spawnSync(process.execPath, [join(here, "snap.mjs"), fixture, file], {
    encoding: "utf8", env: { ...process.env, SNAP_SIZE: readmeSize, SNAP_SCALE: "1", ...env },
  });
  process.stdout.write(run.stdout ?? "");
  if (run.status !== 0) {
    process.stderr.write(run.stderr ?? "");
    fail(`${fixture} failed`);
  }
};

// The GIF from the frames `readmeBrief` kept in `frames`, written to `gif` and checked against its budget.
const makeGif = (frames, gif) => {
  const list = join(frames, "frames.json");
  const held = existsSync(list) ? JSON.parse(readFileSync(list, "utf8")) : [];
  if (!held.length) fail("readmeBrief kept no frames");
  // ffmpeg's concat list: each file and its hold in seconds; the last file again, since a concat list drops the last hold.
  const concat = [...held.flatMap(({ file, holdMs }) => [`file '${file}'`, `duration ${holdMs / 1000}`]), `file '${held[held.length - 1].file}'`].join("\n");
  writeFileSync(join(frames, "list.txt"), `${concat}\n`);
  const made = spawnSync("ffmpeg", [
    "-loglevel", "error", "-y", "-f", "concat", "-i", join(frames, "list.txt"),
    "-filter_complex", `[0:v]scale=${gifWidth}:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse`,
    "-fps_mode", "vfr", "-loop", "0", gif,
  ], { encoding: "utf8" });
  if (made.status !== 0) fail(`ffmpeg failed: ${made.stderr}`);
  const bytes = statSync(gif).size;
  const width = readFileSync(gif).readUInt16LE(6);
  const seconds = held.reduce((sum, { holdMs }) => sum + holdMs, 0) / 1000;
  console.log(`brief.gif: ${width} px wide, ${(bytes / 1024 / 1024).toFixed(2)} MB, ${seconds} s`);
  if (width > maxWidth || bytes > maxBytes) fail(`brief.gif is ${width} px wide and ${bytes} bytes, over its budget of ${maxWidth} px and ${maxBytes} bytes`);
};

const work = mkdtempSync(join(tmpdir(), "plotkeeper-readme-"));
try {
  // Checked before anything is drawn, so a machine without ffmpeg stops at once.
  if (spawnSync("ffmpeg", ["-version"], { encoding: "utf8" }).error) {
    fail("ffmpeg is not on the PATH, and the brief GIF needs it: install the Homebrew package with `brew install ffmpeg`");
  }
  snap("readmeHero", join(work, "hero.png"));
  snap("readmeSpotlit", join(work, "spotlit.png"));
  snap("readmeFirstMap", join(work, "first-map.png"));
  const frames = join(work, "frames");
  snap("readmeBrief", join(work, "last.png"), { SNAP_FRAMES: frames });
  makeGif(frames, join(work, "brief.gif"));
  mkdirSync(folder, { recursive: true });
  for (const picture of pictures) copyFileSync(join(work, picture), join(folder, picture));
  console.log(`snap:readme: wrote ${pictures.join(", ")} to ${folder}`);
} catch (why) {
  if (!(why instanceof Stop)) throw why;
  console.error(`snap:readme: ${why.message}`);
  process.exitCode = 1;
} finally {
  rmSync(work, { recursive: true, force: true });
}
