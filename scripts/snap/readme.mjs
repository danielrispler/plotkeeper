// `npm run snap:readme`: draws the README's pictures into docs/studio/assets/readme/, dark, from fixtures, with headless Chrome:
// The three First map stills are stacked from scan to live view. The PR brief is made in frame mode:
// snap keeps a PNG per moment the fixture names, and ffmpeg joins them into a looping GIF.
// Run `npm run build` first. Chrome and ffmpeg are required. All pictures are drawn and checked
// in a temp folder first, so an assertion or GIF budget failure leaves the existing pictures in place.
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { makeGif, needFfmpeg, snapAt, Stop } from "./movie.mjs";

const folder = resolve(import.meta.dirname, "../../docs/studio/assets/readme");
const stills = {
  "hero.png": "readmeHero",
  "spotlit.png": "readmeSpotlit",
};
const firstRun = ["readmeFirstScan", "readmeFirstMap", "readmeFirstLive"];
const pictures = [...Object.keys(stills), "first-map.png", "brief.gif"];

const work = mkdtempSync(join(tmpdir(), "plotkeeper-readme-"));
try {
  needFfmpeg();
  for (const [picture, fixture] of Object.entries(stills)) snapAt(fixture, join(work, picture));
  const stages = firstRun.map((fixture) => {
    const file = join(work, `${fixture}.png`);
    snapAt(fixture, file);
    return file;
  });
  const stacked = spawnSync("ffmpeg", [
    "-loglevel", "error", ...stages.flatMap((file) => ["-i", file]),
    "-filter_complex", "vstack=inputs=3", "-frames:v", "1", join(work, "first-map.png"),
  ], { encoding: "utf8" });
  if (stacked.status !== 0) throw new Stop(`could not stack the First map stills: ${stacked.stderr || stacked.error}`);
  const frames = join(work, "readmeBrief");
  snapAt("readmeBrief", join(work, "last.png"), { SNAP_FRAMES: frames });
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
