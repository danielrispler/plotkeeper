// Moving pictures from frame-mode fixtures, for `snap:readme` and `snap:launch`: `snapAt` runs snap on one fixture at the README pictures'
// size, `makeGif` joins one fixture's frames into a looping GIF and `makeMp4` joins several fixtures' frames into one MP4, both with `ffmpeg`.
// A GIF is over its budget at more than 1200 px wide or 4 MB. A failure throws `Stop`, whose message the command prints without a stack.
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { readmeSize } from "./fixtures-readme.ts";

const here = import.meta.dirname;
const gifWidth = 1100;
const maxWidth = 1200;
const maxBytes = 4 * 1024 * 1024;

export class Stop extends Error {}
export const fail = (message) => {
  throw new Stop(message);
};

// Stops at once on a machine without ffmpeg, before anything is drawn.
export const needFfmpeg = () => {
  if (spawnSync("ffmpeg", ["-version"], { encoding: "utf8" }).error) {
    fail("ffmpeg is not on the PATH, and the moving pictures need it: install the Homebrew package with `brew install ffmpeg`");
  }
};

// Runs snap on one fixture at the pictures' size; a failure stops the run.
export const snapAt = (fixture, file, env = {}) => {
  const run = spawnSync(process.execPath, [join(here, "snap.mjs"), fixture, file], {
    encoding: "utf8", env: { ...process.env, SNAP_SIZE: readmeSize, SNAP_SCALE: "1", ...env },
  });
  process.stdout.write(run.stdout ?? "");
  if (run.status !== 0) {
    process.stderr.write(run.stderr ?? "");
    fail(`${fixture} failed`);
  }
};

// ffmpeg's concat list over the frames each folder kept: each file and its hold in seconds, then the last file again, since a concat
// list drops the last hold. Returns the list's path and the seconds it plays.
const concatList = (folders, list) => {
  const held = folders.flatMap((folder) => {
    const kept = join(folder, "frames.json");
    const frames = existsSync(kept) ? JSON.parse(readFileSync(kept, "utf8")) : [];
    if (!frames.length) fail(`${basename(folder)} kept no frames`);
    return frames.map(({ file, holdMs }) => ({ file: join(folder, file), holdMs }));
  });
  const lines = [...held.flatMap(({ file, holdMs }) => [fileLine(file), `duration ${holdMs / 1000}`]), fileLine(held[held.length - 1].file)];
  writeFileSync(list, `${lines.join("\n")}\n`);
  return held.reduce((sum, { holdMs }) => sum + holdMs, 0) / 1000;
};

// A path as a concat list's quoted `file` line; a ' in it is closed, escaped and reopened, as ffmpeg's quoting asks.
const fileLine = (file) => `file '${file.replaceAll("'", "'\\''")}'`;

const ffmpeg = (args) => {
  const made = spawnSync("ffmpeg", ["-loglevel", "error", "-y", ...args], { encoding: "utf8" });
  if (made.status !== 0) fail(`ffmpeg failed: ${made.stderr}`);
};

// The GIF from the frames kept in `frames`, written to `gif` and checked against its budget.
export const makeGif = (frames, gif) => {
  const seconds = concatList([frames], join(frames, "list.txt"));
  ffmpeg([
    "-f", "concat", "-safe", "0", "-i", join(frames, "list.txt"),
    "-filter_complex", `[0:v]scale=${gifWidth}:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse`,
    "-fps_mode", "vfr", "-loop", "0", gif,
  ]);
  const bytes = statSync(gif).size;
  const width = readFileSync(gif).readUInt16LE(6);
  console.log(`${basename(gif)}: ${width} px wide, ${(bytes / 1024 / 1024).toFixed(2)} MB, ${seconds} s`);
  if (width > maxWidth || bytes > maxBytes) fail(`${basename(gif)} is ${width} px wide and ${bytes} bytes, over its budget of ${maxWidth} px and ${maxBytes} bytes`);
};

// The movie's size and rate.
const size = readmeSize.replace("x", ":");
const fps = 30;

// The frames a frame-mode fixture kept in `folder`, as a movie segment: each file and its hold.
export const framesOf = (folder) => {
  const kept = join(folder, "frames.json");
  const frames = existsSync(kept) ? JSON.parse(readFileSync(kept, "utf8")) : [];
  if (!frames.length) fail(`${basename(folder)} kept no frames`);
  return { frames: frames.map(({ file, holdMs }) => ({ file: join(folder, file), holdMs })) };
};

// One segment's frames as its own clip at the movie's size and rate; returns its seconds.
const clipOf = ({ frames }, clip) => {
  const seconds = frames.reduce((sum, { holdMs }) => sum + holdMs, 0) / 1000;
  const list = `${clip}.txt`;
  const lines = [...frames.flatMap(({ file, holdMs }) => [fileLine(file), `duration ${holdMs / 1000}`]), fileLine(frames[frames.length - 1].file)];
  writeFileSync(list, `${lines.join("\n")}\n`);
  ffmpeg(["-f", "concat", "-safe", "0", "-i", list, "-vf", `fps=${fps},scale=${size}`, "-t", String(seconds),
    "-r", String(fps), "-c:v", "libx264", "-preset", "slow", "-crf", "18", "-pix_fmt", "yuv420p", clip]);
  return seconds;
};

// One H.264 MP4 playing the segments in turn, each cut a crossfade of `fade` seconds, with its index at the front.
export const makeMp4 = (segments, mp4, work, fade) => {
  const clips = segments.map((_, i) => join(work, `clip-${i}.mp4`));
  const seconds = segments.map((segment, i) => clipOf(segment, clips[i]));
  // xfade's offset is when a cut starts in the joined movie so far: the clips before it, less the fades already taken.
  let at = 0;
  const chain = seconds.slice(1).map((_, i) => {
    at += seconds[i] - fade;
    return `[${i ? `v${i}` : "0:v"}][${i + 1}:v]xfade=transition=fade:duration=${fade}:offset=${at.toFixed(3)}[v${i + 1}]`;
  });
  const joined = chain.length ? ["-filter_complex", chain.join(";"), "-map", `[v${clips.length - 1}]`] : [];
  ffmpeg([...clips.flatMap((clip) => ["-i", clip]), ...joined,
    "-c:v", "libx264", "-preset", "slow", "-crf", "20", "-pix_fmt", "yuv420p", "-movflags", "+faststart", mp4]);
  const total = seconds.reduce((sum, one) => sum + one, 0) - fade * (clips.length - 1);
  console.log(`${basename(mp4)}: ${(statSync(mp4).size / 1024 / 1024).toFixed(2)} MB, ${total.toFixed(1)} s`);
};
