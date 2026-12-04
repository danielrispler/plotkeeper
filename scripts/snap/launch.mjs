// `npm run snap:launch`: draws the launch's moving pictures into docs/studio/assets/launch/, dark, from fixtures, with headless Chrome (#982),
// and copies the video and its poster into site/img/ for the website's hero:
// timeline.gif (Timeline mode walking a session's turns and steps, the `launchTimeline` fixture in frame mode, held to the README GIF's
// budget) and demo.mp4, the launch video: five scenes filmed like a screen recording (fog and Catch up, Timeline, Planning, PR review,
// Pre-flight), each already in its feature's state, with a drawn cursor and a caption, played 1.25x and joined by short crossfades
// (movie.mjs); and demo-poster.png, the PR review scene's last frame, which the site shows before the video plays. All are drawn in a
// temp folder first, so a run that fails leaves the committed ones as they were. Run `npm run build` first; needs Chrome and `ffmpeg`.
import { copyFileSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { framesOf, makeGif, makeMp4, needFfmpeg, snapAt, Stop } from "./movie.mjs";

const folder = resolve(import.meta.dirname, "../../docs/studio/assets/launch");
const site = resolve(import.meta.dirname, "../../site/img");
const pictures = ["timeline.gif", "demo.mp4"];
const onSite = ["demo.mp4", "demo-poster.png"];
// The video's scenes, in order, and how fast they play: each frame is held this share of what its fixture asked.
const scenes = ["launchFog", "launchReplay", "launchPlan", "launchReview", "launchPreFlight"];
const pace = 0.8;
const fade = 0.3;

const work = mkdtempSync(join(tmpdir(), "plotkeeper-launch-"));
try {
  needFfmpeg();
  const filmed = (fixture) => {
    const frames = join(work, fixture);
    snapAt(fixture, join(work, `${fixture}.png`), { SNAP_FRAMES: frames });
    return frames;
  };
  makeGif(filmed("launchTimeline"), join(work, "timeline.gif"));
  const segments = scenes.map((scene) => {
    const { frames } = framesOf(filmed(scene));
    if (scene === "launchReview") copyFileSync(frames[frames.length - 1].file, join(work, "demo-poster.png"));
    return { frames: frames.map((frame) => ({ ...frame, holdMs: Math.max(20, Math.round(frame.holdMs * pace)) })) };
  });
  makeMp4(segments, join(work, "demo.mp4"), work, fade);
  mkdirSync(folder, { recursive: true });
  for (const picture of pictures) copyFileSync(join(work, picture), join(folder, picture));
  for (const picture of onSite) copyFileSync(join(work, picture), join(site, picture));
  console.log(`snap:launch: wrote ${pictures.join(", ")} to ${folder}, and ${onSite.join(", ")} to ${site}`);
} catch (why) {
  if (!(why instanceof Stop)) throw why;
  console.error(`snap:launch: ${why.message}`);
  process.exitCode = 1;
} finally {
  rmSync(work, { recursive: true, force: true });
}
