// `npm run snap:all` (#1579): the browser it downloads, with a stand-in for the installer, how its folder is deleted, and what it says
// and how it exits when the browser fails it, with a DevTools address this test serves. No test here starts a browser or uses the network.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { browserPath, removeProfile, shellVersion } from "../../scripts/snap/browser.mjs";

const name = `chrome-headless-shell-${shellVersion}`;
/** A cache folder of its own, and an installer that writes a program there after a moment and counts its downloads. */
const cacheWith = (t, { fails = false } = {}) => {
  const cache = join(mkdtempSync(join(tmpdir(), "snap-browser-")), "browsers");
  t.after(() => rmSync(join(cache, ".."), { recursive: true, force: true }));
  const seen = { downloads: 0, said: /** @type {string[]} */ ([]) };
  const installer = async () => ({
    url: "https://example.test/shell.zip",
    program: (folder) => join(folder, "shell"),
    install: async (folder, onSize) => {
      seen.downloads++;
      onSize(106_000_000);
      onSize(106_000_000);
      writeFileSync(join(folder, "half"), "");
      await new Promise((done) => setTimeout(done, 20));
      if (fails) throw new Error("All providers failed:\n  - the line dropped");
      writeFileSync(join(folder, "shell"), "");
    },
  });
  return { cache, seen, options: { chrome: "", cache, installer, say: (line) => seen.said.push(line) } };
};

test("the first call downloads the browser and says so once; a later one gives the same path and downloads nothing", async (t) => {
  const { cache, seen, options } = cacheWith(t);
  const path = await browserPath(options);
  assert.equal(path, join(cache, name, "shell"));
  assert.ok(existsSync(path));
  assert.equal(await browserPath(options), path);
  assert.equal(seen.downloads, 1);
  assert.deepEqual(seen.said, [`snap: downloading chrome-headless-shell ${shellVersion}, 106 MB, once, into ${cache}`]);
});

test("callers that ask at once on an empty cache all get the browser, and one folder is left", async (t) => {
  const { cache, options } = cacheWith(t);
  const paths = await Promise.all([1, 2, 3].map(() => browserPath(options)));
  assert.deepEqual(new Set(paths), new Set([join(cache, name, "shell")]));
  assert.ok(existsSync(paths[0]));
  assert.deepEqual(readdirSync(cache), [name]);
});

test("a download cut off halfway is not taken for a browser", async (t) => {
  const { cache, seen, options } = cacheWith(t);
  mkdirSync(join(cache, `${name}.part-old`), { recursive: true });
  writeFileSync(join(cache, `${name}.part-old`, "shell"), "");
  assert.equal(await browserPath(options), join(cache, name, "shell"));
  assert.equal(seen.downloads, 1);
});

test("a failed download is one line with the URL and the cause, and leaves nothing behind", async (t) => {
  const { cache, options } = cacheWith(t, { fails: true });
  await assert.rejects(browserPath(options), { message: "snap: could not download https://example.test/shell.zip: All providers failed: - the line dropped" });
  assert.deepEqual(readdirSync(cache), []);
});

test("a run stopped in the middle of a download, as with Ctrl+C, leaves nothing behind", async (t) => {
  const { cache } = cacheWith(t);
  const stopped = `import { browserPath } from ${JSON.stringify(new URL("../../scripts/snap/browser.mjs", import.meta.url).href)};
    const install = async (folder) => { writeFileSync(join(folder, "half"), ""); console.log(readdirSync(${JSON.stringify(cache)}).length); process.exit(130); };
    await browserPath({ chrome: "", cache: ${JSON.stringify(cache)}, installer: async () => ({ url: "", program: String, install }) });`;
  const child = spawn(process.execPath, ["--input-type=module", "-e", `import { readdirSync, writeFileSync } from "node:fs"; import { join } from "node:path"; ${stopped}`], { stdio: ["ignore", "pipe", "inherit"] });
  let parts = "";
  child.stdout.on("data", (chunk) => (parts += chunk));
  assert.deepEqual(await once(child, "close"), [130, null]);
  assert.equal(parts, "1\n");
  assert.deepEqual(readdirSync(cache), []);
});

test("CHROME names the browser, and the cache is neither read nor written", async (t) => {
  const { cache, seen, options } = cacheWith(t);
  assert.equal(await browserPath({ ...options, chrome: "/opt/chrome" }), "/opt/chrome");
  assert.equal(seen.downloads, 0);
  assert.equal(existsSync(cache), false);
});

test("a browser's folder is deleted although a file is written into it meanwhile (#1667)", async (t) => {
  const profile = mkdtempSync(join(tmpdir(), "snap-profile-"));
  t.after(() => rmSync(profile, { recursive: true, force: true }));
  const inner = join(profile, "Default");
  mkdirSync(inner);
  // Enough files that the deletion is still under way when the late ones come.
  for (let i = 0; i < 4000; i++) writeFileSync(join(inner, `f${i}`), "");
  // As a helper that outlives Chrome does: once the deletion has begun it writes for 300 ms.
  const late = spawn(process.execPath, ["-e", `const { existsSync, writeFileSync } = require("node:fs");
    console.log("ready");
    while (existsSync(${JSON.stringify(join(inner, "f0"))}));
    for (let n = 0, end = Date.now() + 300; Date.now() < end; n++) try { writeFileSync(${JSON.stringify(join(inner, "late"))} + n, ""); } catch {}`], { stdio: ["ignore", "pipe", "inherit"] });
  t.after(() => late.kill());
  await once(late.stdout, "data");
  removeProfile(profile);
  if (late.exitCode === null) await once(late, "exit");
  assert.ok(!existsSync(profile));
});

// Unix only: on Windows a folder's mode does not keep what is in it from being deleted.
test("a browser's folder that cannot be deleted is an error, after a limited number of tries", { skip: process.platform === "win32" }, (t) => {
  const parent = mkdtempSync(join(tmpdir(), "snap-profile-"));
  t.after(() => {
    chmodSync(parent, 0o700);
    rmSync(parent, { recursive: true, force: true });
  });
  const profile = join(parent, "profile");
  mkdirSync(profile);
  chmodSync(parent, 0o500);
  assert.throws(() => removeProfile(profile, 3), { code: "EACCES" });
});

/** The calls in what a client sent: short text frames, each with its length, a mask of four bytes and its masked bytes. */
const callsIn = (chunk) => {
  const calls = [];
  for (let at = 0; at < chunk.length; ) {
    const start = at + 6, end = start + (chunk[at + 1] & 127), mask = chunk.subarray(at + 2, start);
    calls.push(JSON.parse(chunk.subarray(start, end).map((byte, i) => byte ^ mask[i % 4]).toString()));
    at = end;
  }
  return calls;
};

/**
 * A DevTools address that takes a connection and answers its first `replies` calls, then closes it (`closes`), refuses every call (`refuses`)
 * or says nothing more. Without `replies` it never even opens the WebSocket.
 */
const devtools = async (t, { replies = null, closes = false, refuses = false }) => {
  const sockets = new Set();
  const server = createServer((socket) => {
    sockets.add(socket);
    socket.on("error", () => {});
    let left = replies;
    // A short text frame is its length and its bytes.
    const say = (reply) => socket.write(Buffer.concat([Buffer.from([0x81, JSON.stringify(reply).length]), Buffer.from(JSON.stringify(reply))]));
    socket.on("data", (chunk) => {
      if (replies === null) return;
      const key = /Sec-WebSocket-Key: (\S+)/i.exec(chunk.toString("latin1"))?.[1];
      if (key) {
        const accept = createHash("sha1").update(`${key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`).digest("base64");
        socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
        return;
      }
      if (left-- > 0) {
        // The runner's first call has the id 1.
        say({ id: 1, result: { product: "Stand-in/1" } });
      } else if (closes) socket.destroy();
      else if (refuses) for (const { id } of callsIn(chunk)) say({ id, error: { message: "not today" } });
    });
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  t.after(() => {
    for (const socket of sockets) socket.destroy();
    server.close();
  });
  return `ws://127.0.0.1:${/** @type {import("node:net").AddressInfo} */ (server.address()).port}/`;
};

const shared = async (args, env = {}) => {
  const child = spawn(process.execPath, [join(import.meta.dirname, "../../scripts/snap/shared.mjs"), ...args], { env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"] });
  let output = "";
  child.stdout.on("data", (chunk) => (output += chunk));
  child.stderr.on("data", (chunk) => (output += chunk));
  const [status] = await once(child, "close");
  return { status, output };
};

test("a browser that never answers, stops answering, closes its connection or refuses a page fails the run, with the reason and what was open", { concurrency: true }, async (t) => {
  // How long the runner waits for an answer, in ms: long where the stand-in does answer first, so a busy machine does not fail the row.
  /** @type {[string, { replies?: number; closes?: boolean; refuses?: boolean }, number, RegExp][]} */
  const rows = [
    ["never answers", {}, 500, /the browser was lost: it gave no answer within 0\.5 s of its start\n$/],
    ["opens and never answers", { replies: 0 }, 500, /the browser was lost: it gave no answer within 0\.5 s of its start\n$/],
    ["closes at once", { replies: 0, closes: true }, 20000, /the browser was lost: its connection closed\n$/],
    ["stops answering", { replies: 1 }, 3000, /the browser was lost: it gave no answer within 3 s to Target\.createBrowserContext\nopen then: failLine, failLineBroken, uncaughtError, rejectedOnTheClock, neverReady\n$/],
    ["closes in the middle", { replies: 1, closes: true }, 20000, /the browser was lost: its connection closed\nopen then: failLine, failLineBroken, uncaughtError, rejectedOnTheClock, neverReady\n$/],
    ["refuses every page", { replies: 1, refuses: true }, 20000, /\nownStorageTwo\n {2}the fixture could not be rendered: Target\.createBrowserContext: not today\n/],
  ];
  await Promise.all(rows.map(([row, how, limit, want]) => t.test(row, async (t) => {
    // No `CI`: with it the runner opens fewer fixtures at once, and the rows name the ones that are open.
    const { status, output } = await shared([], { CI: "", SNAP_DEVTOOLS: await devtools(t, how), SNAP_ANSWER_MS: String(limit) });
    assert.match(output, want);
    assert.equal(status, 1);
  })));
});

test("a wrong call is refused before any browser starts", async () => {
  /** @type {[string[], RegExp][]} */
  const rows = [
    [["--some"], /snap:some needs a fixture's name/],
    [["--some", "railIdle", "noSuchOne"], /no such fixture: noSuchOne/],
    [["--some", "railIdle", "--repeat", "0"], /--repeat takes a whole number above 0, not 0/],
    [["railIdle"], /snap:all renders every fixture/],
    [["--shard=3/2"], /usage: --shard=<i>\/<n>/],
    [["--fast"], /Unknown option '--fast'/],
  ];
  await Promise.all(rows.map(async ([args, want]) => {
    const { status, output } = await shared(args, { SNAP_DEVTOOLS: "ws://127.0.0.1:1/" });
    assert.match(output, want);
    assert.equal(status, 2, args.join(" "));
  }));
});
