// `npm run snap:launch`: draws the launch's moving pictures into docs/studio/assets/launch/, dark, from fixtures, with headless Chrome (#982):
// timeline.gif (Timeline mode walking a session's turns and steps, the `launchTimeline` fixture in frame mode) and demo.mp4 (that walk,
// then the README's PR brief, `readmeBrief`), for posts that play video. The GIF keeps the README GIF's budget (movie.mjs). Both are drawn
// in a temp folder first, so a run that fails leaves the committed ones as they were. Run `npm run build` first; needs Chrome and `ffmpeg`.
import { copyFileSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { makeGif, makeMp4, needFfmpeg, snapAt, Stop } from "./movie.mjs";

const folder = resolve(import.meta.dirname, "../../docs/studio/assets/launch");
const pictures = ["timeline.gif", "demo.mp4"];

const work = mkdtempSync(join(tmpdir(), "plotkeeper-launch-"));
try {
  needFfmpeg();
  const timeline = join(work, "timeline"), brief = join(work, "brief");
  snapAt("launchTimeline", join(work, "timeline.png"), { SNAP_FRAMES: timeline });
  snapAt("readmeBrief", join(work, "brief.png"), { SNAP_FRAMES: brief });
  makeGif(timeline, join(work, "timeline.gif"));
  makeMp4([timeline, brief], join(work, "demo.mp4"), work);
  mkdirSync(folder, { recursive: true });
  for (const picture of pictures) copyFileSync(join(work, picture), join(folder, picture));
  console.log(`snap:launch: wrote ${pictures.join(", ")} to ${folder}`);
} catch (why) {
  if (!(why instanceof Stop)) throw why;
  console.error(`snap:launch: ${why.message}`);
  process.exitCode = 1;
} finally {
  rmSync(work, { recursive: true, force: true });
}
