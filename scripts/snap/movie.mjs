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
  const lines = [...held.flatMap(({ file, holdMs }) => [`file '${file}'`, `duration ${holdMs / 1000}`]), `file '${held[held.length - 1].file}'`];
  writeFileSync(list, `${lines.join("\n")}\n`);
  return held.reduce((sum, { holdMs }) => sum + holdMs, 0) / 1000;
};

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

// One H.264 MP4 playing each folder's frames in turn, at 30 fps for players that want a constant rate, with its index at the front.
export const makeMp4 = (folders, mp4, work) => {
  const seconds = concatList(folders, join(work, "mp4-list.txt"));
  ffmpeg([
    "-f", "concat", "-safe", "0", "-i", join(work, "mp4-list.txt"),
    "-vf", "fps=30,format=yuv420p", "-c:v", "libx264", "-preset", "slow", "-crf", "20", "-movflags", "+faststart", mp4,
  ]);
  console.log(`${basename(mp4)}: ${(statSync(mp4).size / 1024 / 1024).toFixed(2)} MB, ${seconds} s`);
};
