// `npm run snap:readme`: draws the README's pictures into docs/studio/assets/readme/, dark, from fixtures, with headless Chrome:
// hero.png (the whole page, on the `readmeHero` fixture), spotlit.png (`readmeSpotlit`), first-map.png (`readmeFirstMap`) and brief.gif (a PR brief playing on its Map diff, the `readmeBrief` fixture in
// frame mode: snap keeps a PNG per moment the fixture names, and `ffmpeg` joins them into a looping GIF, each frame held as long as
// the fixture said). A fixture that finds its content missing logs `snap:fail`, which stops this run. Run `npm run build` first.
// Needs Chrome and `ffmpeg` (`brew install ffmpeg`). The GIF is over its budget, and the run fails with its size, at more than 1200 px
// wide or 4 MB (movie.mjs). All four are drawn and checked in a temp folder first, so a run that fails leaves the committed pictures as they were.
import { copyFileSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { makeGif, needFfmpeg, snapAt, Stop } from "./movie.mjs";

const folder = resolve(import.meta.dirname, "../../docs/studio/assets/readme");
const pictures = ["hero.png", "spotlit.png", "first-map.png", "brief.gif"];

const work = mkdtempSync(join(tmpdir(), "plotkeeper-readme-"));
try {
  needFfmpeg();
  snapAt("readmeHero", join(work, "hero.png"));
  snapAt("readmeSpotlit", join(work, "spotlit.png"));
  snapAt("readmeFirstMap", join(work, "first-map.png"));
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
