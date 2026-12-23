// `npm run snap -- <fixture> <out.png>`: renders the studio UI from dist/ against a stubbed server (scripts/snap/page.mjs)
// fed by a fixture (scripts/snap/fixtures.ts) to a PNG, with headless Chrome. Run `npm run build` first.
// Chrome never opens a window, so it takes no focus. Set CHROME to a Chrome binary to override the default.
import { spawn } from "node:child_process";
import { once } from "node:events";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { inflateSync } from "node:zlib";
import { fixtures } from "./fixtures.ts";
import { chromeFailure, consoleLines, failed, snapPage } from "./page.mjs";

const [name, out] = process.argv.slice(2);
// Optional, from the environment: SNAP_SIZE=1728x1117 is the window's size (default 1900x900), and SNAP_BODY=rail-open,list-open
// are classes put on <body>, such as the rail's overlay open. A fixture's `snapScript` runs once the UI has drawn: what it logs
// is printed, and a line that starts `snap:fail`, or an uncaught error in the page, makes this exit non-zero.
const [width, height] = (process.env.SNAP_SIZE ?? "1900x900").split("x");
// SNAP_SCALE=2 draws at twice the pixel density (the PNG is twice as wide).
const scale = process.env.SNAP_SCALE ?? "1";
// SNAP_FRAMES=<folder> is frame mode, for a moving picture: a fixture's `snapScript` calls `await __snapFrame(holdMs)` at each moment it
// wants kept, and snap takes Chrome's own screenshot there (as `contrast` does, which opens Chrome's DevTools port for any fixture) and
// writes it to the folder as `0001.png`, `0002.png`, … in the order called, with `frames.json` beside them: `[{ "file": "0001.png",
// "holdMs": 2000 }, …]`, each frame's name and how long it is to be shown, which the GIF's maker reads. The folder is emptied first.
// Without SNAP_FRAMES `__snapFrame` resolves at once and captures nothing, and the DevTools port stays as the fixture's own flags have it.
// A fixture with many frames names a `budget` that covers the page's time they take. `snapFrames` is the demo.
const framesFolder = process.env.SNAP_FRAMES ? resolve(process.env.SNAP_FRAMES) : null;
// SNAP_CHROME_TIMEOUT_MS (default 90 s) is how long Chrome may run: past it Chrome is killed and the fixture fails, so a Chrome that
// never writes its screenshot (or, with its DevTools port open, never ends) cannot hang a run until CI's own limit.
const chromeTimeout = Number(process.env.SNAP_CHROME_TIMEOUT_MS ?? 90000);
const bodyClasses = (process.env.SNAP_BODY ?? "").split(",").filter(Boolean);
if (!fixtures[name] || !out) {
  console.error(`usage: npm run snap -- <${Object.keys(fixtures).join("|")}> <out.png>`);
  process.exit(2);
}
const dist = resolve(dirname(fileURLToPath(import.meta.url)), "../../dist");
const chrome = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";

// A copy of dist/ with the stubbed index, so the stub never reaches dist.
const site = mkdtempSync(join(tmpdir(), "snap-site-"));
const profile = mkdtempSync(join(tmpdir(), "snap-chrome-"));
cpSync(dist, site, { recursive: true });
const fixture = fixtures[name]();
const page = snapPage(readFileSync(join(dist, "index.html"), "utf8"), fixture, { bodyClasses, frames: !!framesFolder });
// Headless Chrome's window is never narrower than 500 px, so a `…Phone` fixture (390 px) draws the page in a frame of the asked width, which
// is the page's own window (`innerWidth`) and keeps real input's coordinates, since the frame sits at the window's origin.
// The First map stills also need the frame. Chrome grows its viewport to
// the picture's height at capture, which would refit the map after the checks.
if (Number(width) < 500 || name.startsWith("readmeFirst")) {
  writeFileSync(join(site, "page.html"), page);
  writeFileSync(join(site, "index.html"), `<!doctype html><meta charset="utf-8"><body style="margin:0"><iframe src="page.html" style="display:block;border:0;width:${Number(width)}px;height:${Number(height)}px"></iframe>`);
} else writeFileSync(join(site, "index.html"), page);
if (framesFolder) {
  rmSync(framesFolder, { recursive: true, force: true });
  mkdirSync(framesFolder, { recursive: true });
}

// A fixture with `realPointer` or `realKeys` runs Chrome with its DevTools port open, and the page's `__snapClick`, `__snapDrag`,
// `__snapDoubleClick`, `__snapMove` and `__snapKey` ask here for real input, sent as Chrome's own (`Input.dispatchMouseEvent`, `Input.dispatchKeyEvent`):
// what `element.click()` or a synthetic KeyboardEvent skips, such as pointer capture, Tab moving focus or Esc closing a popover, then
// happens as in use. `events` are that method's params in order; it returns Chrome's replies in that order.
function devtools(method, events) {
  // A wall-clock deadline reports a missing acknowledgement even if Chrome's virtual clock stops.
  const deadline = AbortSignal.timeout(Math.min(15000, Math.max(1, Math.floor(chromeTimeout / 2))));
  return devtoolsCalls(events.map((event) => [method, event]), deadline);
}
// The same for calls of different methods, `[method, params]` each, on one connection: a setting such as Emulation's lasts only as long as it.
async function devtoolsCalls(calls, deadline) {
  let stage = "finding Chrome's page", socket;
  try {
    const port = readFileSync(join(profile, "DevToolsActivePort"), "utf8").split("\n")[0];
    const targets = await (await fetch(`http://127.0.0.1:${port}/json`, { signal: deadline })).json();
    stage = "opening Chrome's DevTools connection";
    socket = new WebSocket(targets.find((target) => target.type === "page").webSocketDebuggerUrl);
    const disconnected = new AbortController();
    socket.onerror = socket.onclose = () => disconnected.abort();
    const signal = deadline ? AbortSignal.any([deadline, disconnected.signal]) : disconnected.signal;
    await once(socket, "open", { signal });
    let id = 0;
    const replies = [];
    for (const [method, params] of calls) {
      stage = method + " " + JSON.stringify(params);
      const message = once(socket, "message", { signal });
      socket.send(JSON.stringify({ id: ++id, method, params }));
      let reply = JSON.parse((await message)[0].data);
      while (reply.id !== id) reply = JSON.parse((await once(socket, "message", { signal }))[0].data);
      replies.push(reply);
    }
    return replies;
  } catch (error) {
    throw new Error(`${deadline?.aborted ? "Timed out" : "DevTools failed"} while ${stage}: ${error.message}`, { cause: error });
  } finally {
    socket?.close();
  }
}
// Where the page's script is, as Chrome's debugger pauses it: the top frames, `function url:line` each. A page whose own script never
// returns takes no input and never draws, so Chrome then runs past snap's limit; this names the loop. The debugger is enabled on a
// connection kept open from the first input, while the page still answers: enabling it needs the page's thread, pausing does not.
let watcher = null;
function watchPage() {
  watcher ??= (async () => {
    const port = readFileSync(join(profile, "DevToolsActivePort"), "utf8").split("\n")[0];
    const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
    const socket = new WebSocket(targets.find((target) => target.type === "page").webSocketDebuggerUrl);
    await once(socket, "open");
    const paused = [];
    socket.onmessage = (message) => {
      const reply = JSON.parse(message.data);
      if (reply.method === "Debugger.paused") paused.push(reply.params.callFrames);
    };
    socket.send(JSON.stringify({ id: 1, method: "Debugger.enable" }));
    return { socket, paused };
  })();
  watcher.catch(() => {});
  return watcher;
}
async function pausedStack() {
  if (!watcher) return [];
  const { socket, paused } = await watcher;
  socket.send(JSON.stringify({ id: 2, method: "Debugger.pause" }));
  for (let tries = 0; !paused.length && tries < 50; tries++) await new Promise((done) => setTimeout(done, 100));
  socket.close();
  if (!paused.length) return ["the debugger did not pause the page within 5 s"];
  return paused[0].slice(0, 12).map((frame) => `${frame.functionName || "(anonymous)"} ${frame.url.split("/").pop()}:${frame.location.lineNumber + 1}`);
}
const realMouse = (events, modifiers) => devtools("Input.dispatchMouseEvent", events.map((event) => ({ ...event, modifiers })));
// Chrome's DevTools Protocol modifier bits.
const ctrl = 2, meta = 4, shift = 8;
// The keys a fixture may press: each a key down and up, with `text` for the keys that type (Enter, Space) so Chrome presses a focused
// button with them as it does in use. Shift+Tab holds Shift (modifier 8) over the Tab.
const keys = {
  Tab: { key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 },
  "Shift+Tab": { key: "Tab", code: "Tab", windowsVirtualKeyCode: 9, modifiers: shift },
  Enter: { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" },
  Space: { key: " ", code: "Space", windowsVirtualKeyCode: 32, text: " " },
  Escape: { key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 },
  ArrowLeft: { key: "ArrowLeft", code: "ArrowLeft", windowsVirtualKeyCode: 37 },
  ArrowRight: { key: "ArrowRight", code: "ArrowRight", windowsVirtualKeyCode: 39 },
  "Cmd+A": { key: "a", code: "KeyA", windowsVirtualKeyCode: 65, modifiers: meta },
  "Ctrl+A": { key: "a", code: "KeyA", windowsVirtualKeyCode: 65, modifiers: ctrl },
  ArrowUp: { key: "ArrowUp", code: "ArrowUp", windowsVirtualKeyCode: 38 },
  ArrowDown: { key: "ArrowDown", code: "ArrowDown", windowsVirtualKeyCode: 40 },
};
const realKey = async (name) => {
  // "Composing Enter" is Enter pressed to confirm an input method's word (#461): a composition of "か" is begun in the focused field
  // (`Input.imeSetComposition`), so Chrome reports the key down with `isComposing`, as with a Japanese input method, and the word is
  // committed after it (`Input.insertText`), as the Enter does in use.
  const composing = name === "Composing Enter";
  if (composing) await devtools("Input.imeSetComposition", [{ text: "か", selectionStart: 1, selectionEnd: 1 }]);
  const key = keys[composing ? "Enter" : name];
  if (!key) throw new Error(`no such key: ${name}; snap presses ${Object.keys(keys).join(", ")} and Composing Enter`);
  const { text, ...rest } = key;
  await devtools("Input.dispatchKeyEvent", [{ type: text ? "keyDown" : "rawKeyDown", ...key }, { type: "keyUp", ...rest }]);
  if (composing) await devtools("Input.insertText", [{ text: "か" }]);
};
const press = (x, y, clickCount = 1) => [
  { type: "mousePressed", x, y, button: "left", buttons: 1, clickCount },
  { type: "mouseReleased", x, y, button: "left", buttons: 0, clickCount },
];
const realClick = ({ x, y, modifiers }) => realMouse([{ type: "mouseMoved", x, y }, ...press(x, y)], modifiers);
// The pointer moved to (x, y) with no press, as a hover: a hint then waits its delay, as in use.
const realMove = ({ x, y, modifiers }) => realMouse([{ type: "mouseMoved", x, y }], modifiers);
const realDoubleClick = ({ x, y, modifiers }) => realMouse([{ type: "mouseMoved", x, y }, ...press(x, y, 1), ...press(x, y, 2)], modifiers);
// A press at (x, y), a move to (toX, toY) in eight steps with the button held, and the release there; `realDragStart` is the press and
// the first four steps, `realDragEnd` the last four and the release, so the page can act with the button held halfway.
const steps = (x, y, toX, toY, from, to) =>
  Array.from({ length: to - from }, (_, i) => ({ type: "mouseMoved", x: x + ((toX - x) * (from + i + 1)) / 8, y: y + ((toY - y) * (from + i + 1)) / 8, button: "left", buttons: 1 }));
const dragStart = (x, y, toX, toY) => [
  { type: "mouseMoved", x, y },
  { type: "mousePressed", x, y, button: "left", buttons: 1, clickCount: 1 },
  ...steps(x, y, toX, toY, 0, 4),
];
const dragEnd = (x, y, toX, toY) => [...steps(x, y, toX, toY, 4, 8), { type: "mouseReleased", x: toX, y: toY, button: "left", buttons: 0, clickCount: 1 }];
const realDrag = ({ x, y, toX, toY, modifiers }) => realMouse([...dragStart(x, y, toX, toY), ...dragEnd(x, y, toX, toY)], modifiers);
const realDragStart = ({ x, y, toX, toY, modifiers }) => realMouse(dragStart(x, y, toX, toY), modifiers);
const realDragEnd = ({ x, y, toX, toY, modifiers }) => realMouse(dragEnd(x, y, toX, toY), modifiers);

// A fixture with `contrast` asks for the page as drawn, Chrome's own screenshot (`Page.captureScreenshot`), whose pixels its contrast
// pass samples (contrast.mjs). Chrome draws the shot only as the page's virtual time runs, which a waiting fetch holds, and that time runs
// ahead of the clock's, so `/__snap/shot-start` only starts it, and the page asks `/__snap/shot` until it is there, letting some of its
// time pass between asks, while each ask waits up to 100 ms of the clock's.
let shot = null;
async function realShot() {
  const [reply] = await devtools("Page.captureScreenshot", [{ format: "png" }]);
  if (!reply.result) throw new Error(JSON.stringify(reply.error));
  return pixels(Buffer.from(reply.result.data, "base64"));
}
// A PNG of 8-bit RGB or RGBA, as Chrome writes them, made into its width and height (4 bytes each) and its RGBA pixels. The page gets the
// pixels, not the PNG: decoding it there runs off the page's thread, and its virtual time races to the end of the budget meanwhile.
function pixels(png) {
  let at = 8;
  let width, height, kind;
  const packed = [];
  while (at < png.length) {
    const length = png.readUInt32BE(at);
    const type = png.toString("latin1", at + 4, at + 8);
    const data = png.subarray(at + 8, at + 8 + length);
    if (type === "IHDR") [width, height, kind] = [data.readUInt32BE(0), data.readUInt32BE(4), data[9]];
    if (type === "IDAT") packed.push(data);
    at += 12 + length;
  }
  if (png[24] !== 8 || (kind !== 2 && kind !== 6)) throw new Error(`a PNG of depth ${png[24]} and colour type ${kind}`);
  const step = kind === 6 ? 4 : 3;
  const raw = inflateSync(Buffer.concat(packed));
  const row = width * step;
  const out = Buffer.alloc(8 + width * height * 4);
  out.writeUInt32BE(width, 0);
  out.writeUInt32BE(height, 4);
  let previous = new Uint8Array(row);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (row + 1)];
    const line = Uint8Array.from(raw.subarray(y * (row + 1) + 1, (y + 1) * (row + 1)));
    // The row's filter undone byte by byte; a filter of 0 left the row as it is.
    if (filter !== 0) {
      for (let x = 0; x < row; x++) {
        const left = x >= step ? line[x - step] : 0;
        const up = previous[x];
        line[x] = (line[x] + predict(filter, left, up, x >= step ? previous[x - step] : 0)) & 255;
      }
    }
    for (let x = 0; x < width; x++) {
      const into = 8 + (y * width + x) * 4;
      out[into] = line[x * step];
      out[into + 1] = line[x * step + 1];
      out[into + 2] = line[x * step + 2];
      out[into + 3] = step === 4 ? line[x * step + 3] : 255;
    }
    previous = line;
  }
  return out;
}

// PNG's predictor of a byte from the bytes to its left, above, and above-left, by the row's filter.
function predict(filter, left, up, corner) {
  if (filter === 1) return left;
  if (filter === 2) return up;
  if (filter === 3) return (left + up) >> 1;
  const guess = left + up - corner;
  const toLeft = Math.abs(guess - left);
  const toUp = Math.abs(guess - up);
  const toCorner = Math.abs(guess - corner);
  return toLeft <= toUp && toLeft <= toCorner ? left : toUp <= toCorner ? up : corner;
}

// Frame mode: `/__snap/frame-start?hold=<ms>` starts the screenshot of the page as it is, written as the next numbered frame, and the page
// asks `/__snap/frame` until it is there, as for `shot`, with the frame list written once the file is.
const frames = [];
let frame = null;
async function realFrame(holdMs) {
  // The page's viewport is smaller than the window (headless Chrome's own `--screenshot` resizes it to the window's size), so the frame
  // sets the viewport to the window's size first, on the same connection, and so is as big as the picture `snap` writes.
  const size = { width: Number(width), height: Number(height), deviceScaleFactor: Number(scale), mobile: false };
  const [, reply] = await devtoolsCalls([["Emulation.setDeviceMetricsOverride", size], ["Page.captureScreenshot", { format: "png" }]]);
  if (!reply.result) throw new Error(JSON.stringify(reply.error));
  const file = `${String(frames.length + 1).padStart(4, "0")}.png`;
  writeFileSync(join(framesFolder, file), Buffer.from(reply.result.data, "base64"));
  frames.push({ file, holdMs });
  writeFileSync(join(framesFolder, "frames.json"), `${JSON.stringify(frames, null, 2)}\n`);
}

async function answerFrame(url, res) {
  try {
    if (!framesFolder) throw new Error("snap has no SNAP_FRAMES folder");
    if (url.pathname === "/__snap/frame-start") {
      const holdMs = Number(url.searchParams.get("hold"));
      if (!(holdMs > 0)) throw new Error(`a frame's hold must be a number of ms above 0, not ${url.searchParams.get("hold")}`);
      frame = realFrame(holdMs);
      frame.catch(() => {});
      res.end("started");
      return;
    }
    if (!frame) throw new Error("no frame was started");
    const written = await Promise.race([frame.then(() => true), new Promise((done) => setTimeout(done, 100))]);
    res.statusCode = written ? 200 : 202;
    res.end(written ? "done" : "not yet");
  } catch (why) {
    res.statusCode = 500;
    res.end(String(why));
  }
}

let lastInput = "";
// The page's stack when Chrome ran past snap's limit (`pausedStack`).
let stack = [];
// The page's last requests to this server, with snap's own clock, printed if Chrome runs past its limit: they show whether the page
// was still polling for an input or had stopped asking at all.
const started = Date.now();
const recent = [];
let inputId = 0;
const pendingInputs = new Map();

// Chrome may need its next frame to deliver a mouse move. Release the page's fetch while CDP is still awaiting its reply.
async function answerInput(path, result, res) {
  try {
    const done = await Promise.race([result.then(() => true), new Promise(resolve => setTimeout(() => resolve(false), 100))]);
    if (!done) {
      pendingInputs.set(path, result);
      res.statusCode = 202;
      res.end(path);
      return;
    }
    res.end("done");
  } catch (why) {
    res.statusCode = 500;
    res.end(String(why));
  }
  pendingInputs.delete(path);
}

const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const server = createServer(async (req, res) => {
  const url = new URL(req.url, "http://x");
  recent.push(`${Date.now() - started} ms ${req.url.slice(0, 160)}`);
  if (recent.length > 12) recent.shift();
  if (url.pathname === "/__snap/shot-start" || url.pathname === "/__snap/shot") {
    if (!fixture.contrast) {
      res.statusCode = 500;
      res.end("the fixture has no contrast");
      return;
    }
    if (url.pathname === "/__snap/shot-start") {
      shot = realShot();
      shot.catch(() => {});
      res.end("started");
      return;
    }
    try {
      if (!shot) throw new Error("no shot was started");
      const png = await Promise.race([shot, new Promise((done) => setTimeout(done, 100))]);
      if (png) res.setHeader("content-type", "application/octet-stream");
      else res.statusCode = 202;
      res.end(png ?? "not yet");
    } catch (why) {
      res.statusCode = 500;
      res.end(String(why));
    }
    return;
  }
  if (url.pathname === "/__snap/frame-start" || url.pathname === "/__snap/frame") return answerFrame(url, res);
  const pending = pendingInputs.get(url.pathname);
  if (pending) return answerInput(url.pathname, pending, res);
  const input = { "/__snap/click": realClick, "/__snap/dblclick": realDoubleClick, "/__snap/move": realMove, "/__snap/drag": realDrag, "/__snap/drag-start": realDragStart, "/__snap/drag-end": realDragEnd }[url.pathname];
  if (input || url.pathname === "/__snap/key") {
    lastInput = "awaiting " + req.url;
    void watchPage();
    const result = (async () => {
      if (input && !fixture.realPointer) throw new Error("the fixture has no realPointer");
      if (!input && !fixture.realKeys) throw new Error("the fixture has no realKeys");
      if (input) {
        const coords = Object.fromEntries(["x", "y", "toX", "toY"].map((key) => [key, Number(url.searchParams.get(key))]));
        const modifiers = (url.searchParams.get("ctrlKey") === "true" ? ctrl : 0)
          | (url.searchParams.get("metaKey") === "true" ? meta : 0)
          | (url.searchParams.get("shiftKey") === "true" ? shift : 0);
        await input({ ...coords, modifiers });
      } else await realKey(url.searchParams.get("key"));
      lastInput = "completed " + req.url;
    })();
    result.catch((why) => (lastInput = `failed ${req.url}: ${why.message}`));
    return answerInput(`/__snap/input/${++inputId}`, result, res);
  }
  try {
    const file = join(site, new URL(req.url, "http://x").pathname.replace(/^\/$/, "/index.html"));
    if (!file.startsWith(site)) throw new Error("outside");
    res.setHeader("content-type", types[extname(file)] ?? "application/octet-stream");
    res.end(readFileSync(file));
  } catch {
    res.statusCode = 404;
    res.end();
  }
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
// The page's time: 5 s, and a second more for a fixture with `contrast`, whose pass runs after a script written against the 5 s.
// A fixture with a long script names its own `budget`, in ms. One that sends real input gets a minute at least: each time the page asks
// whether Chrome has taken an input yet it lets its own time run, so a slow machine spends more of the budget on the same script, and
// a budget that runs out mid-input leaves Chrome unable to take its screenshot until snap kills it. Unused virtual time costs nothing.
const inputBudget = fixture.realPointer || fixture.realKeys ? 60000 : 0;
const budget = Math.max(fixture.budget ?? (fixture.contrast ? 6000 : 5000), inputBudget);
// A fixture with `realTime` runs on the clock, with no virtual time: on CI's macOS runner a long real-input script could freeze Chrome's
// virtual time mid-gesture, the page idle and Chrome taking no input, until snap killed it. Its screenshot is taken through the DevTools
// port once the script logs its `snapDone` line, a `snap:fail` or an uncaught error.
const realTime = fixture.realTime === true;
const chromeArgs = [
  "--headless=new", "--enable-logging=stderr", "--v=0", "--disable-gpu", `--force-device-scale-factor=${scale}`, `--user-data-dir=${profile}`, `--window-size=${width},${height}`,
  ...(realTime ? [] : [`--virtual-time-budget=${budget}`, `--screenshot=${resolve(out)}`]),
  ...(realTime || fixture.realPointer || fixture.realKeys || fixture.contrast || framesFolder ? ["--remote-debugging-port=0"] : []),
  // Match journey.mjs when a specific scrollbar style is requested.
  ...(process.env.SNAP_SCROLLBARS === "overlay" ? ["--hide-scrollbars"] : []),
  ...(process.env.SNAP_SCROLLBARS === "classic" ? ["--disable-features=OverlayScrollbar"] : []),
  ...(fixture.motion ? [fixture.motion === "reduce" ? "--force-prefers-reduced-motion" : "--force-prefers-no-reduced-motion"] : []),
  // Blink's own numbers: hover "none" is 1, and a coarse pointer 2.
  ...(fixture.touch ? ["--blink-settings=primaryHoverType=1,availableHoverTypes=1,primaryPointerType=2,availablePointerTypes=2"] : []),
  `http://127.0.0.1:${server.address().port}/index.html`,
];
// A screenshot left from an earlier run must not pass for this one's.
rmSync(resolve(out), { force: true });
const run = await new Promise((done) => {
  // Chrome leads its own process group, so killing the group ends its helper processes too, and none is left holding stderr open.
  // Being out of the terminal's group, it misses a Ctrl+C, so snap passes that on.
  const child = spawn(chrome, chromeArgs, { stdio: ["ignore", "ignore", "pipe"], detached: true });
  const killGroup = () => {
    try {
      process.kill(-child.pid, "SIGKILL");
    } catch {
      // The group has already ended.
    }
  };
  process.once("SIGINT", () => {
    killGroup();
    process.exit(130);
  });
  let stderr = "";
  let shot = false;
  let finishing = false;
  let timedOut = false;
  const timer = setTimeout(async () => {
    timedOut = true;
    stack = await pausedStack().catch((why) => [`could not pause the page: ${why.message}`]);
    killGroup();
  }, chromeTimeout);
  child.stderr.on("data", (chunk) => {
    stderr += chunk;
    // Chrome is ended once the screenshot is written: the page's console lines came before it, and its teardown is of no use to a
    // throwaway profile. On a starved CPU that teardown can outlast Chrome's own watchdog, which then exits 2 (#413); with its
    // DevTools port open, Chrome would not end at all.
    if (realTime && !finishing && consoleLines(stderr).some((line) => line === fixture.snapDone || line.startsWith("snap:fail") || line.startsWith("Uncaught"))) {
      finishing = true;
      devtools("Page.captureScreenshot", [{ format: "png" }])
        .then(([reply]) => {
          if (!reply.result) throw new Error(JSON.stringify(reply.error));
          writeFileSync(resolve(out), Buffer.from(reply.result.data, "base64"));
          shot = true;
        })
        .catch((why) => (stderr += `\nsnap could not take the screenshot: ${why.message}\n`))
        .finally(killGroup);
    }
    if (!shot && /bytes written to file/.test(stderr)) {
      shot = true;
      killGroup();
    }
  });
  // A process forked just as the group was killed can outlive the kill and hold stderr open, so the group is killed again once
  // Chrome itself has ended.
  child.on("exit", () => {
    if (shot || timedOut) killGroup();
  });
  child.on("close", (status) => {
    clearTimeout(timer);
    done({ status: shot ? 0 : status, stderr, timedOut });
  });
});
server.close();
rmSync(site, { recursive: true, force: true });
rmSync(profile, { recursive: true, force: true });
const log = consoleLines(run.stderr ?? "");
if (log.length) console.log(log.join("\n"));
if (run.timedOut) {
  console.error(`snap:fail Chrome ran past snap's time limit (${chromeTimeout} ms) and was killed`);
  if (lastInput) console.error("last input: " + lastInput);
  if (stack.length) console.error(`the page's script, paused:\n  ${stack.join("\n  ")}`);
  console.error(`at ${Date.now() - started} ms, the page's last requests:\n  ${recent.join("\n  ")}`);
  console.error(chromeFailure(run.status ?? "killed", run.stderr ?? ""));
  process.exit(1);
}
if (run.status !== 0) {
  console.error(chromeFailure(run.status, run.stderr ?? ""));
  process.exit(run.status ?? 1);
}
if (failed(log, fixture.snapDone)) {
  if (!log.some((line) => line.startsWith("snap:fail"))) console.error(`snap:fail the script never printed "${fixture.snapDone}": Chrome's time budget cut it off`);
  process.exit(1);
}
if (fixture.contrast && !log.some((line) => line.startsWith("contrast: "))) {
  console.error("snap:fail the contrast pass never finished: Chrome's time budget cut it off");
  process.exit(1);
}
if (!existsSync(resolve(out))) {
  console.error(`snap:fail Chrome wrote no screenshot to ${out}`);
  process.exit(1);
}
console.log(`wrote ${out}`);
