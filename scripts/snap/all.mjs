// `npm run snap:all`: renders every fixture (scripts/snap/fixtures.ts) once into a temp folder, as CI does after
// `npm run build` (#144), and fails if any fails: Chrome's exit, a `snap:fail` line or an uncaught error in the page.
// Fixtures render one per core at a time, each with its own Chrome (`SNAP_JOBS=<n>` caps that, for a machine that runs several
// of these at once); once one fails, no new one starts.
// Run `npm run build` first. `npm run check` leaves it out, so agents' checks stay fast.
// `npm run snap:all -- --shard=<i>/<n>` renders only the i-th of n shares (shard.mjs), as CI's two snap jobs do (#432).
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { availableParallelism, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { fixtures } from "./fixtures.ts";
import { sizeOf } from "./input.mjs";
import { shard } from "./shard.mjs";

// The sample fixture whose script fails on purpose (rail-fixtures.ts).
const failsOnPurpose = new Set(["railIdleFail"]);

const shardFlag = process.argv.slice(2).find((arg) => arg.startsWith("--shard="))?.slice("--shard=".length);
let queue;
try {
  queue = shard(Object.keys(fixtures).filter((name) => !failsOnPurpose.has(name)), shardFlag);
} catch (why) {
  console.error(why.message);
  process.exit(2);
}

const snap = join(dirname(fileURLToPath(import.meta.url)), "snap.mjs");
const folder = mkdtempSync(join(tmpdir(), "snap-all-"));
const total = queue.length;
let failure;

// A fixture's output is printed whole once it finishes, so parallel renders don't interleave.
const render = (name) =>
  new Promise((done) => {
    const size = sizeOf(name);
    const child = spawn(process.execPath, [snap, name, join(folder, `${name}.png`)], { stdio: ["ignore", "pipe", "pipe"], env: { ...process.env, ...(size && { SNAP_SIZE: size }) } });
    let output = "";
    child.stdout.on("data", (chunk) => (output += chunk));
    child.stderr.on("data", (chunk) => (output += chunk));
    child.on("close", (status) => {
      process.stdout.write(output);
      if (status !== 0) {
        console.error(`snap:all: ${name} failed`);
        failure ??= status ?? 1;
      }
      done();
    });
  });

const worker = async () => {
  while (queue.length && failure === undefined) await render(queue.shift());
};
const jobs = Number.parseInt(process.env.SNAP_JOBS ?? "", 10);
await Promise.all(Array.from({ length: jobs > 0 ? jobs : availableParallelism() }, worker));
rmSync(folder, { recursive: true, force: true });
if (failure !== undefined) process.exit(failure);
console.log(`snap:all: ${total} fixtures rendered${shardFlag ? ` (shard ${shardFlag})` : ""}`);
