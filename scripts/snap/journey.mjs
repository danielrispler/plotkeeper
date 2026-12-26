// Unix only: the real First map runner requires the OS sandbox and cleanup signals process groups.
// `npm run snap:journey` builds the page, studio-server and fake-claude first. Pass the screenshot folder after npm's --.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import {
  chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync,
  renameSync, rmSync, writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

const root = resolve(import.meta.dirname, "../..");
const bin = join(root, "target/debug");
const chrome = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
// Classic scrollbars take room from the page and overlay ones take none. A run uses one style, SNAP_SCROLLBARS=classic (the default) or
// overlay, whatever the machine shows, and checks that Chrome drew it: run both before handing off.
const scrollbars = process.env.SNAP_SCROLLBARS ?? "classic";
const fixture = "amber birch cedar denim elm flint grove hazel indigo juniper kelp linen".split(" ");
const children = [];
const pageErrors = [];
const interrupt = new AbortController();
let step = "setup";
let work, checkout, socket, runs, env, screenshots;

const deadline = (ms = 15_000) => AbortSignal.any([interrupt.signal, AbortSignal.timeout(ms)]);

async function until(description, read, timeout = 15_000) {
  const end = performance.now() + timeout;
  do {
    interrupt.signal.throwIfAborted();
    const value = await read();
    if (value) return value;
    await delay(40, undefined, { signal: interrupt.signal });
  } while (performance.now() < end);
  assert.fail(`Timed out waiting for ${description}`);
}

function start(program, args, options) {
  const child = spawn(program, args, { detached: true, ...options });
  const record = { child, output: "", errors: "", program };
  record.done = once(child, "exit").catch((error) => { record.errors += error.message; });
  child.stdout?.on("data", (chunk) => { record.output += chunk; });
  child.stderr?.on("data", (chunk) => { record.errors += chunk; });
  children.push(record);
  return record;
}

function signalGroup(pid, signal) {
  if (!pid) return;
  try {
    process.kill(-pid, signal);
  } catch (error) {
    if (error.code !== "ESRCH") throw error;
  }
}

async function stopChild({ child, done, program }) {
  if (child.exitCode === null && child.signalCode === null) {
    try {
      signalGroup(child.pid, "SIGKILL");
    } catch (error) {
      if (error.code !== "EPERM" || !child.kill("SIGKILL")) throw error;
    }
  }
  await Promise.race([done, delay(5_000, undefined, { ref: false }).then(() => {
    throw Error(`Timed out stopping ${program}`);
  })]);
}

function git(args, gitEnv = env) {
  return execFileSync("git", args, { cwd: checkout, env: gitEnv, encoding: "utf8", timeout: 10_000 }).trim();
}

const merged = "Name what amber and birch keep (#14)";
function makeCheckout() {
  git(["init", "-q", "-b", "main"]);
  git(["config", "maintenance.auto", "false"]);
  for (const [i, part] of fixture.entries()) {
    mkdirSync(join(checkout, part));
    const uses = i === 1 ? `import { value as previous } from "../${fixture[i - 1]}/x";\n` : "";
    writeFileSync(join(checkout, part, "x.ts"), `${uses}export const value = ${i === 1 ? "previous + 1" : i};\n`);
  }
  const now = Date.now();
  for (let days = 6; days >= 0; days--) {
    const date = new Date(now - days * 86_400_000).toISOString();
    const message = days === 3
      ? "Connect the parts (#12)\n\nCo-authored-by: Claude <noreply@anthropic.com>"
      : days === 2 ? merged : `Update the fixture, day ${7 - days}`;
    // Longer activity on amber also gives the open details a useful scroll range.
    writeFileSync(join(checkout, "amber/activity.ts"), `export const day = ${days};\n`);
    // The one PR here worth a look: 40 lines in two parts.
    if (days === 2) for (const part of ["amber", "birch"]) {
      writeFileSync(join(checkout, part, "names.ts"), Array.from({ length: 20 }, (_, i) => `export const name${i} = "${part} ${i}";\n`).join(""));
    }
    git(["add", "."]);
    git(["commit", "-qm", message, "--date", date], { ...env, GIT_COMMITTER_DATE: date });
  }
}

let nextId = 0;
async function devtools(method, params = {}, signal = deadline()) {
  const id = ++nextId;
  signal.throwIfAborted();
  // Install the listener before sending so the acknowledgement cannot arrive between reads.
  const reply = new Promise((resolve, reject) => {
    function finish() {
      socket.removeEventListener("message", message);
      signal.removeEventListener("abort", abort);
    }
    function abort() {
      finish();
      reject(Error(`No Chrome reply to ${method}: ${signal.reason.message}`));
    }
    function message(event) {
      const response = JSON.parse(event.data);
      if (response.id !== id) return;
      finish();
      if (response.error) reject(Error(`${method}: ${response.error.message}`));
      else resolve(response.result);
    }
    socket.addEventListener("message", message);
    signal.addEventListener("abort", abort, { once: true });
    socket.send(JSON.stringify({ id, method, params }));
  });
  return await reply;
}

async function page(fn, ...args) {
  const result = await devtools("Runtime.evaluate", {
    expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true,
  });
  if (result.exceptionDetails) throw Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
  return result.result.value;
}

async function boot() {
  for (const file of ["plotkeeper", "plotkeeper-run", "fake-claude"]) {
    assert(existsSync(join(bin, file)), `Build ${file} first (see AGENTS.md, Checks)`);
  }
  // Studio skips projects in system temp directories and maps .claude/worktrees to their parent project.
  work = realpathSync(mkdtempSync(join(homedir(), ".plotkeeper-journey-")));
  const home = join(work, "home");
  checkout = join(work, "journey-repo");
  const inbox = join(work, "inbox");
  const fakeBin = join(work, "bin");
  const profile = join(work, "chrome");
  for (const dir of [home, checkout, inbox, fakeBin]) mkdirSync(dir);
  // Use only fixture settings and system tools. A missing fake cannot fall through to an installed Claude.
  env = {
    HOME: home, USERPROFILE: home,
    XDG_DATA_HOME: join(home, "data"), XDG_CACHE_HOME: join(home, "cache"),
    PATH: `${fakeBin}:/usr/bin:/bin:/usr/sbin:/sbin`, SHELL: join(fakeBin, "claude"),
    LC_ALL: "C", GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null",
    GIT_AUTHOR_NAME: "Journey", GIT_AUTHOR_EMAIL: "journey@example.com",
    GIT_COMMITTER_NAME: "Journey", GIT_COMMITTER_EMAIL: "journey@example.com",
    PLOTKEEPER_JOURNEY_INBOX: inbox, PLOTKEEPER_NO_BROWSER: "1", PLOTKEEPER_CARD_WRITER: "fake",
  };
  const mac = process.platform === "darwin";
  runs = join(mac ? join(home, "Library/Caches") : env.XDG_CACHE_HOME, "plotkeeper/runs");
  const data = join(mac ? join(home, "Library/Application Support") : env.XDG_DATA_HOME, "plotkeeper");
  mkdirSync(data, { recursive: true });
  writeFileSync(join(data, "settings.json"), JSON.stringify({ plan: { kind: "pro", confirmed: true } }));
  execFileSync(join(bin, "fake-claude"), ["--install", join(fakeBin, "claude")], { env });
  makeCheckout();

  const server = start(join(bin, "plotkeeper"), [], { cwd: checkout, env, stdio: ["ignore", "pipe", "pipe"] });
  const url = await until("the plotkeeper address", () => {
    assert.equal(server.child.exitCode, null, "plotkeeper exited during startup");
    return server.output.match(/^plotkeeper: (http:\/\/127\.0\.0\.1:[^\s]+)/m)?.[1];
  });
  assert.equal(new URLSearchParams(new URL(url).hash.slice(1)).get("project"), checkout,
    "plotkeeper did not register the fixture checkout");

  const response = await fetch(new URL(url).origin + "/index.html", { signal: deadline(3_000) });
  assert(response.status < 500, `plotkeeper could not serve its page (HTTP ${response.status})`);
  await response.body?.cancel();
  await connectChrome(profile, url);
}

async function connectChrome(profile, url) {
  const browser = start(chrome, [
    "--headless=new", "--enable-logging=stderr", "--v=0", "--disable-gpu", "--disable-background-networking",
    `--user-data-dir=${profile}`, "--window-size=1480,820",
    "--force-device-scale-factor=1", "--remote-debugging-port=0", scrollbars === "overlay" ? "--hide-scrollbars" : "--disable-features=OverlayScrollbar", "about:blank",
  ], { stdio: ["ignore", "ignore", "pipe"] });
  const port = await until("Chrome's DevTools port", () => {
    assert.equal(browser.child.exitCode, null, "Chrome exited during startup");
    const file = join(profile, "DevToolsActivePort");
    return existsSync(file) && readFileSync(file, "utf8").split("\n")[0];
  });
  const targets = await (await fetch(`http://127.0.0.1:${port}/json`, { signal: deadline() })).json();
  socket = new WebSocket(targets.find((target) => target.type === "page").webSocketDebuggerUrl);
  await once(socket, "open", { signal: deadline() });
  socket.addEventListener("message", ({ data }) => {
    const { method, params } = JSON.parse(data);
    if (method === "Runtime.exceptionThrown") {
      const details = params.exceptionDetails;
      pageErrors.push(details.exception?.description ?? details.text);
    }
  });
  await devtools("Runtime.enable");
  await devtools("Page.enable");
  await devtools("Emulation.setDeviceMetricsOverride", { width: 1480, height: 820, deviceScaleFactor: 1, mobile: false });
  await devtools("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });
  await devtools("Page.navigate", { url });
  await until("the Studio page", () => page(() => !!document.querySelector("#map-body"))).catch(async (error) => {
    const state = await page(() => [location.protocol, location.pathname, document.title, document.body?.textContent.slice(0, 150)]);
    throw Error(`${error.message}: ${JSON.stringify(state)}`);
  });
  const gutter = await page(() => {
    const probe = Object.assign(document.createElement("div"), { style: "position: absolute; inline-size: 100px; block-size: 50px; overflow: scroll" });
    document.body.append(probe);
    const width = probe.offsetWidth - probe.clientWidth;
    probe.remove();
    return width;
  });
  assert.equal(gutter > 0 ? "classic" : "overlay", scrollbars,
    `Chrome drew ${gutter}px scrollbars for SNAP_SCROLLBARS=${scrollbars}`);
}

async function reload() {
  const previous = await page(() => performance.timeOrigin);
  await devtools("Page.reload");
  await until("the new page document after reload", () =>
    page((previous) => performance.timeOrigin !== previous && !!document.querySelector("#map-body"), previous).catch((error) => {
      if (!/execution context was destroyed|cannot find context/i.test(error.message)) throw error;
      return false;
    }));
}

const plate = (id) => `#map-body .plate[data-id="${id}"]`;
const caption = (id) => `Handles ${id} activity`;
const purpose = (id) => `Keeps ${id} activity available to the next part.`;
const edited = "This purpose was edited while other parts were being written.";
const consumed = new Set();
const visualFailures = [];

// Keep collecting visual evidence through recovery even if a layout assertion fails.
function checkVisual(check) {
  try {
    check();
  } catch (error) {
    if (!(error instanceof assert.AssertionError)) throw error;
    visualFailures.push(`[${step}] ${error.message}`);
  }
}

function requests() {
  const inbox = env.PLOTKEEPER_JOURNEY_INBOX;
  return readdirSync(inbox).filter((name) => name.endsWith(".request")).map((name) => {
    const file = join(inbox, name);
    const prompt = readFileSync(file, "utf8");
    const writer = prompt.match(/^Your parts: (.+)$/m);
    const review = [...prompt.matchAll(/^\s*- part:([^/]+)\/purpose\b/gm)];
    const ids = writer ? [...writer[1].matchAll(/`([^`]+)`/g)].map((match) => match[1]) : review.map((match) => match[1]);
    assert(ids.length && ids.every((id) => fixture.includes(id)), "Unexpected fake Claude prompt or part IDs");
    return { file, ids, role: writer ? "writer" : "reviewer" };
  }).filter(({ file }) => !consumed.has(file));
}

function answer({ file, ids, role }) {
  const result = role === "writer" ? {
    parts: Object.fromEntries(ids.map((id) => [id, {
      name: id[0].toUpperCase() + id.slice(1), caption: caption(id), purpose: purpose(id),
      purpose_cites: [`${id}/x.ts:1-1`],
    }])),
    not_written: [], guesses: [], files_opened: ids.length,
  } : {
    items: ids.map((id) => ({
      id: `part:${id}/purpose`, verdict: "supported", why: "The code supports this purpose.", cites: [`${id}/x.ts:1`],
    })),
  };
  writeFileSync(`${file}.tmp`, JSON.stringify({ type: "result", subtype: "success", result: JSON.stringify(result), is_error: false }));
  renameSync(`${file}.tmp`, file.replace(/\.request$/, ".reply"));
  consumed.add(file);
}

async function click(selector, label = "") {
  await until(`a visible ${label || selector} control`, () => page((selector, label) => {
    const node = [...document.querySelectorAll(selector)].find((el) =>
      el.checkVisibility() && (!label || el.textContent.trim() === label) && el.getAttribute("aria-disabled") !== "true");
    if (!node) return false;
    node.click();
    return true;
  }, selector, label));
}

function visibleText(selector, words) {
  return until(`${JSON.stringify(words)} in ${selector}`, () => page((selector, words) =>
    [...document.querySelectorAll(selector)].some((el) => el.checkVisibility() && el.textContent.includes(words)), selector, words));
}

async function shot(name) {
  step = name;
  await page(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))));
  const { data } = await devtools("Page.captureScreenshot", { format: "png" });
  const file = join(screenshots, `${name}.png`);
  writeFileSync(file, Buffer.from(data, "base64"));
  console.log(`snap:journey wrote ${file}`);
}

function geometry() {
  const rect = (node) => {
    const { x, y, width, height } = node.getBoundingClientRect();
    return { x, y, width, height };
  };
  const regions = [
    ".map-canvas", ".map-drafting-panel", ".map-drafting-panel .pr-head",
    ".map-drafting-panel .week-line", ".map-drafting-meter", ".map-drafting-list", ".map-head",
  ];
  return {
    plates: Object.fromEntries([...document.querySelectorAll("#map-body .plate[data-id]")].map((node) => [node.dataset.id, rect(node)])),
    regions: Object.fromEntries(regions.flatMap((selector) => {
      const node = document.querySelector(selector);
      return node?.checkVisibility() ? [[selector, rect(node)]] : [];
    })),
    rows: Object.fromEntries([...document.querySelectorAll(".map-drafting-part[data-id]")].map((node) =>
      [node.dataset.id, { box: rect(node), open: !!node.querySelector(".map-drafting-item[open]") }])),
    links: [...document.querySelectorAll("#map-body .map-links line")].map((node) =>
      [rect(node), ...["x1", "y1", "x2", "y2"].map((attr) => node.getAttribute(attr))]),
    text: Object.fromEntries([...document.querySelectorAll("#map-body .plate[data-id]")].map((node) => [
      node.dataset.id, [...node.querySelectorAll(".plate-name, .plate-caption, .plate-state")].map((text) => [text.textContent, rect(text)]),
    ])),
  };
}

function firstFrameText() {
  const world = document.querySelector("#map-body .map-world");
  const scale = new DOMMatrixReadOnly(getComputedStyle(world).transform).a;
  const canvas = world.closest(".map-canvas");
  const captions = [...world.querySelectorAll(".plate[data-id] .plate-caption")].map((caption) => ({
    shown: caption.checkVisibility(),
    size: Number.parseFloat(getComputedStyle(caption).fontSize) * scale,
  }));
  const titles = [...world.querySelectorAll(".plate-name")];
  const text = [...world.querySelectorAll(".plate-name, .plate-caption, .plate-state, .plate-count, .plate-unverified, [data-on-plate], [data-on-plate] .glyph, .actor, .moment-agent, .moment-mark, .plate-tag, .zone-toggle, .plan-badges > *")]
    .filter((node) => node.checkVisibility())
    .map((node) => ({ words: node.textContent, size: Number.parseFloat(getComputedStyle(node).fontSize) *
      scale * Number.parseFloat(getComputedStyle(node).scale === "none" ? "1" : getComputedStyle(node).scale) }));
  const area = canvas.getBoundingClientRect();
  const bar = document.querySelector(".map-scan-box")?.getBoundingClientRect();
  const clipped = [...world.querySelectorAll(".plate")].filter((plate) => {
    const box = plate.getBoundingClientRect();
    return box.left < area.left || box.right > area.right || box.top < Math.max(area.top, bar?.bottom ?? area.top) || box.bottom > area.bottom;
  }).map((plate) => plate.dataset.id);
  return {
    clipped, titles: titles.filter((node) => node.checkVisibility()).length,
    lines: world.querySelectorAll(".link").length, undersized: text.filter(({ size }) => size < 11.99999),
    viewport: [innerWidth, innerHeight],
    canvas: [canvas.clientWidth, canvas.clientHeight],
    scale,
    captions: captions.length,
    shown: captions.filter(({ shown }) => shown).length,
    smallestCaption: Math.min(...captions.map(({ size }) => size)),
  };
}

function boxesStay(before, after, label) {
  assert.deepEqual(Object.keys(after).sort(), Object.keys(before).sort(), `${label}: visible boxes changed`);
  for (const [id, box] of Object.entries(before)) {
    for (const [edge, value] of Object.entries(box)) {
      assert(Math.abs(value - after[id][edge]) <= 1,
        `${label}: ${id} ${edge} moved from ${value.toFixed(2)} to ${after[id][edge].toFixed(2)} (limit 1 px)`);
    }
  }
}

async function land(writer, firstDraw, reduced = false) {
  const before = await page(geometry);
  const expected = writer.ids.map((id) => [id, caption(id)]);
  // Arm before releasing the fake. Observe the first rendered frame with the new text, not a later polling sample.
  await page((expected, geometrySource) => {
    const readGeometry = new Function(`return (${geometrySource})`)();
    window.journeyFrame = null;
    const observer = new MutationObserver(() => {
      const arrivals = expected.map(([id, words]) => [
        document.querySelector(`.plate[data-id="${id}"] .plate-caption`), words,
      ]);
      if (!arrivals.some(([node, words]) => node?.textContent === words)) return;
      observer.disconnect();
      requestAnimationFrame(() => {
        window.journeyFrame = {
          visible: arrivals.every(([node, words]) => node?.textContent === words && node.checkVisibility({
            opacityProperty: true, visibilityProperty: true, contentVisibilityAuto: true,
          })),
          motion: arrivals.flatMap(([node]) => node?.closest(".plate").getAnimations({ subtree: true }).map((a) => a.playState) ?? []),
          geometry: readGeometry(),
        };
      });
    });
    observer.observe(document.querySelector("#map-body"), { childList: true, subtree: true, characterData: true });
  }, expected, geometry.toString());
  answer(writer);
  const frame = await until(`the first drawn frame of ${writer.ids.join(", ")}`, () => page(() => window.journeyFrame));
  checkVisual(() => assert(frame.visible, `Writer words for ${writer.ids.join(", ")} were missing or hidden at their first frame`));
  if (reduced) checkVisual(() => assert(!frame.motion.length, "A plate animated with reduced motion"));
  checkVisual(() => boxesStay(firstDraw, frame.geometry.plates, "Writer landing, plates since first draw"));
  checkVisual(() => boxesStay(surrounding(before), surrounding(frame.geometry), "Writer landing, surrounding layout"));
  checkVisual(() => rowsStay(before.rows, frame.geometry.rows, writer.ids));
  checkVisual(() => compareUnchangedMap(before, frame.geometry, writer.ids));
}

// The list may grow only by its rows, which `rowsStay` checks one by one.
const surrounding = ({ regions }) => Object.fromEntries(Object.entries(regions).map(([selector, { height, ...box }]) =>
  [selector, selector === ".map-drafting-list" ? box : { ...box, height }]));

// A row the person opened grows as its words arrive, since they are there to be read, whatever their length or the scrollbars; every
// other row keeps its size, and the rows above the first arrival keep their place.
function rowsStay(before, after, arrived) {
  const ids = Object.keys(before);
  const first = Math.min(...arrived.map((id) => ids.indexOf(id)).filter((at) => at >= 0));
  for (const [at, id] of ids.entries()) {
    if (arrived.includes(id) && before[id].open) continue;
    const pick = ({ x, y, width, height }) => (at < first ? { x, y, width, height } : { width, height });
    boxesStay({ [id]: pick(before[id].box) }, { [id]: pick(after[id].box) }, "Writer landing, panel rows");
  }
}

function compareUnchangedMap(before, after, arrived) {
  assert.equal(after.links.length, before.links.length, "The number of import links changed at a writer landing");
  for (const [i, [box, ...line]] of before.links.entries()) {
    assert.deepEqual(after.links[i].slice(1), line, "An import link changed at a writer landing");
    boxesStay({ link: box }, { link: after.links[i][0] }, "Writer landing, link");
  }
  for (const id of fixture.filter((id) => !arrived.includes(id))) {
    for (const [i, [words, bounds]] of before.text[id].entries()) {
      const [afterWords, afterBounds] = after.text[id][i];
      assert.equal(afterWords, words, `An unrelated plate changed at the writer landing (${id})`);
      boxesStay({ [id]: bounds }, { [id]: afterBounds }, "Writer landing, unrelated text");
    }
  }
}

function checkShownText(frame) {
  checkVisual(() => assert.deepEqual(frame.undersized, [], `Every shown map text renders at 12 px or more (scale ${frame.scale})`));
}

async function openBuildPanel() {
  await click("#build-details");
  await visibleText(".map-drafting-panel .map-drafting-time", "Reading your code");
  // Measure the settled panel before releasing any writer.
  await page(async () => {
    await Promise.all(document.querySelector(".map-drafting-panel").getAnimations().map(animation => animation.finished));
    return true;
  });
}

async function startBuild() {
  await visibleText(".map-scan .plate .plate-caption", "file");
  const scan = await page(geometry);
  await click("#map-explain button", "Explain my map");
  await visibleText("#map-build", "Details");
  assert(await page(() => !document.querySelector(".map-drafting-panel").checkVisibility()), "Build opened its panel before Details");
  const build = await page(geometry);
  checkVisual(() => boxesStay(scan.plates, build.plates, "Scan to build"));
  checkShownText(await page(firstFrameText));
  return await until("all fixture writer groups holding at the fake CLI", () => {
    const writers = requests().filter(({ role }) => role === "writer");
    return writers.reduce((sum, { ids }) => sum + ids.length, 0) === fixture.length && writers;
  });
}

async function personal() {
  await visibleText("#map-commit, #map-ref", "Kept on this machine");
  await until("the live map canvas", () => page(() => !!document.querySelector("#map-body > .map-canvas .plate")));
  const file = join(checkout, "system-map.json");
  assert(existsSync(file), "The checkout has no saved system-map.json");
  assert.equal(git(["status", "--porcelain"]), "", "Saving changed Git status");
  const exclude = readFileSync(join(checkout, git(["rev-parse", "--git-path", "info/exclude"])), "utf8");
  assert.match(exclude, /^# plotkeeper: Personal map \(Track with Git removes these two lines\)\n\/system-map\.json$/m);
  assert.match(git(["check-ignore", "-v", "system-map.json"]), /info\/exclude:.*\/system-map\.json/);
  return readFileSync(file, "utf8");
}

async function startOver() {
  await click("#map-more");
  await click("#map-start-over", "Start over");
  await visibleText("#confirm-dialog[open]", "Start over?");
  await click("#confirm-yes", "Start over");
  await visibleText("#map-explain", "Explain my map");
  assert(!existsSync(join(checkout, "system-map.json")), "Start over left the checkout map in place");
}

async function finishBuild(writers, reduced, closePanel = false, beforeReviews) {
  const initial = await page(geometry);
  for (const writer of writers) await land(writer, initial.plates, reduced);
  const reviews = await until("the fake reviewers", () => {
    const reviewers = requests().filter(({ role }) => role === "reviewer");
    return reviewers.reduce((sum, { ids }) => sum + ids.length, 0) === fixture.length && reviewers;
  });
  // The failing save must bring back a panel we closed while the reviewers ran.
  if (closePanel) await click("#build-details");
  await beforeReviews?.();
  for (const review of reviews) answer(review);
  return initial.plates;
}

async function checkNarrowFirstFrame() {
  const narrow = await page(firstFrameText);
  checkVisual(() => assert(narrow.shown === 0 && narrow.titles === fixture.length && narrow.lines > 0 && !narrow.clipped.length,
    `#1268 narrow first frame shows the whole map in overview: ${JSON.stringify(narrow)}`));
  checkShownText(narrow);
  // A pinch step just across the 12.5 px caption threshold. Fit resets the camera before the build.
  await page((scale) => {
    const canvas = document.querySelector(".map-canvas");
    const { x, y, width, height } = canvas.getBoundingClientRect();
    canvas.dispatchEvent(new WheelEvent("wheel", { ctrlKey: true, cancelable: true,
      deltaY: -Math.log(0.961 / scale) / 0.012, clientX: x + width / 2, clientY: y + height / 2 }));
  }, narrow.scale);
  const detail = await page(firstFrameText);
  checkVisual(() => assert(detail.shown === fixture.length && detail.smallestCaption >= 12,
    `#1268 zoom reveals every narrow caption: ${JSON.stringify(detail)}`));
  checkShownText(detail);
  await devtools("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await click("#fit-map-button");
  await devtools("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });
  console.log(`#1268 narrow scale ${narrow.scale.toFixed(3)}, ${narrow.shown} captions; zoomed scale ${detail.scale.toFixed(3)}, ${detail.shown} captions at ${detail.smallestCaption.toFixed(2)} px or larger`);
}

// The free map says a part's week in its panel (#1564): no line in the bar and no brackets.
async function scanPartWeek() {
  await click(`${plate("amber")} .plate-open`);
  await visibleText("#map-sheet .free-part .here-heading", "This week");
  await visibleText("#map-sheet .free-part .week-list", "line");
  assert.equal(await page(() => document.querySelectorAll(".map-scan :is(.week-line, .week-bracket)").length), 0, "The scan still says its week on the map");
  await shot("01-scan-part");
  await click("#map-sheet .sheet-close");
}

async function scanAndOpenWriter() {
  step = "01-scan";
  const parts = await until("the scan", () => page(() => {
    const ids = [...document.querySelectorAll(".map-scan .plate")].map((plate) => plate.dataset.id);
    return ids.length && ids;
  }));
  assert.deepEqual(parts.sort(), fixture.toSorted());
  const centres = () => [...document.querySelectorAll(".map-scan .plate")].map(node => [node.dataset.id, node.style.left, node.style.top]);
  const original = await page(centres);
  const wide = (await page(geometry)).plates;
  const wideText = await page(firstFrameText);
  for (const [width, height] of [[1024, 768], [1480, 820]]) {
    await devtools("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
    await until("the scan refits after resize", async () => {
      const current = (await page(geometry)).plates;
      return (Math.abs(current.amber.x - wide.amber.x) < 1) === (width === 1480);
    });
    assert.deepEqual(await page(centres), original, "Resize reshuffled the scan");
    if (width !== 1024) continue;
    await checkNarrowFirstFrame();
  }
  checkVisual(() => assert(wideText.shown === fixture.length && wideText.smallestCaption >= 12 &&
    wideText.titles === fixture.length && wideText.lines > 0 && !wideText.clipped.length,
  `#1268 wide first frame shows the whole map in detail: ${JSON.stringify(wideText)}`));
  checkShownText(wideText);
  console.log(`#1268 wide scale ${wideText.scale.toFixed(3)}, ${wideText.shown} captions at ${wideText.smallestCaption.toFixed(2)} px or larger`);
  await shot("01-scan");
  await scanPartWeek();

  step = "02-build";
  const writers = await startBuild();
  const firstDraw = (await page(geometry)).plates;
  assert(writers.length >= 3, "The fixture needs two writer landings with a third writer still held");
  await shot("02-build");
  await openBuildPanel();

  step = "03-first-group";
  const first = writers.find(({ ids }) => ids.includes("amber"));
  await land(first, firstDraw);
  const unfinished = writers.find((writer) => writer !== first);
  const waiting = unfinished.ids[0];
  const other = writers.find((writer) => writer !== first && writer !== unfinished);
  await visibleText(`${plate(waiting)} .plate-caption`, `${waiting}/`);
  await click(`${plate(waiting)} .plate-open`);
  await visibleText(`.map-drafting-part[data-id="${waiting}"] details[open]`, `${waiting}/`);
  await visibleText(".map-drafting-panel .week-line", "Your project changed in 12 areas this week");
  await visibleText(".map-drafting-time", "Writing");
  await shot("03-first-group");

  return { other, waiting, firstDraw };
}

async function editAndStop({ other, waiting, firstDraw }) {
  step = "04-edit-during-writing";
  await click(`${plate("amber")} .plate-open`);
  await click('.map-drafting-part[data-id="amber"] .map-drafting-edit', "Edit");
  const field = "#map-drafting-amber-purpose";
  await page((field) => document.querySelector(field).select(), field);
  await devtools("Input.insertText", { text: edited });
  const editorState = () => {
    const input = document.querySelector("#map-drafting-amber-purpose");
    const panel = document.querySelector(".map-drafting-panel");
    return {
      open: !!input?.closest("details[open]"), focus: document.activeElement === input,
      scroll: panel.scrollTop, value: input?.value,
    };
  };
  await page(() => { document.querySelector(".map-drafting-panel").scrollTop = 190; });
  const editing = await page(editorState);
  assert(editing.open && editing.focus && editing.scroll > 0, "The open editor must have focus and a nonzero scroll position");
  assert.equal(editing.value, edited);
  await land(other, firstDraw);
  const after = await page(editorState);
  checkVisual(() => assert.deepEqual(after, editing, "The open editor lost scroll, focus, or text when another group landed"));
  await shot("04-edit-during-writing");
  await click('.map-drafting-part[data-id="amber"] details[open] button', "Done");
  await visibleText('.map-drafting-part[data-id="amber"] .map-drafting-purpose', edited);

  await reloadAndStop(waiting);
}

async function reloadAndStop(waiting) {
  step = "05-reload";
  await reload();
  await visibleText(`${plate("amber")} .plate-caption`, caption("amber"));
  await visibleText(`${plate(waiting)} .plate-caption`, `${waiting}/`);
  await click(`${plate("amber")} .plate-open`);
  await visibleText('.map-drafting-part[data-id="amber"] .map-drafting-purpose', edited);
  await shot("05-reload");
  const reloadFrame = await page(geometry);
  checkVisual(() => assert(reloadFrame.plates.amber.x >= reloadFrame.regions[".map-canvas"].x,
    "The reloaded build cut off the first part’s name"));

  step = "06-stop";
  await click("#map-build button", "Stop");
  const stopped = JSON.parse(await personal());
  assert.equal(stopped.parts.find(({ id }) => id === "amber").purpose, edited);
  assert.equal(stopped.parts.find(({ id }) => id === waiting).purpose, "Not yet described.");
  await visibleText(".map-drifted-chip", "not written yet");
  await visibleText(".map-drifted-chip", "Finish writing");
  await visibleText("#map-week", "1 by commits your agents co-wrote");
  const stoppedFrame = await page(geometry);
  checkVisual(() => boxesStay(reloadFrame.plates, stoppedFrame.plates, "Reload to Stop"));
  const stoppedRing = await page(() => !!document.querySelector(".map-canvas:focus-visible"));
  await shot("06-stop");
  checkVisual(() => assert(!stoppedRing, "Stop left a focus ring around the map"));
  step = "07-finish-writing";
  await click(".map-drifted-chip");
  await visibleText(".map-update-title", "Update map");
  await visibleText(".map-update-parts", "· new ·");
  await shot("07-finish-writing");
  const offered = await page(geometry);
  checkVisual(() => {
    const top = offered.regions[".map-canvas"].y;
    const covered = Object.keys(stoppedFrame.plates).filter(id => offered.plates[id].y < top);
    assert.deepEqual(covered, [], "The Update map offer covers plates at the map's top");
  });
  // Ignore request files from the cancelled build, including reviewers whose results were still held.
  for (const { file } of requests()) consumed.add(file);

}

const row = '.map-drafting-part[data-id="amber"] details[open]';

// #1471: the suggested part is pressed before its text lands, and its row already says where it is and what it talks to.
async function exploreBeforeText() {
  await visibleText("#map-week button", "Start with Amber: ");
  await click("#map-week button");
  await visibleText(`${row} .map-drafting-purpose`, "Description being written…");
  await visibleText(row, "amber/");
  await visibleText(row, "Update the fixture, day 7");
  await visibleText(`${row} .map-drafting-talks`, "import");
  assert(await page((selector) => !document.querySelector(selector).classList.contains("described"), plate("amber")),
    "Amber's plate looked described before its text");
  await shot("10-start-with");
}

// The row stays open as the text lands: it is read, marked, while its check still runs.
async function readWhileChecked() {
  step = "10-reading-unchecked";
  await visibleText("#map-build", "Explore now · checking in the background");
  await visibleText(`${row} .map-drafting-purpose`, purpose("amber"));
  await visibleText(`${row} .map-drafting-caption`, "Being checked");
  await visibleText(`${plate("amber")} .plate-state`, "Being checked");
  await shot("10-reading-unchecked");
}

async function readyBuild() {
  step = "08-start-over";
  await startOver();
  await shot("08-start-over");

  step = "09-reduced-motion";
  await devtools("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  const second = await startBuild();
  await openBuildPanel();
  const motion = await page(() => {
    const track = document.querySelector(".map-drafting-panel .map-drafting-bar");
    const enabled = (value) => value.split(",").some((duration) => Number.parseFloat(duration) > 0);
    return {
      reduced: matchMedia("(prefers-reduced-motion: reduce)").matches,
      animates: [getComputedStyle(track), getComputedStyle(track, "::-webkit-progress-value"), getComputedStyle(document.getElementById("build-bar")), getComputedStyle(document.querySelector(".map-drafting-panel"))]
        .some((style) => enabled(style.transitionDuration) || enabled(style.animationDuration)),
    };
  });
  checkVisual(() => assert(motion.reduced && !motion.animates, "The panel or progress bar animated with reduced motion"));
  await shot("09-reduced-motion");

  step = "10-start-with";
  await exploreBeforeText();
  const firstDraw = await finishBuild(second, true, false, async () => {
    await readWhileChecked();
    await page(() => {
      const send = window.fetch;
      window.fetch = async (url, init) => {
        if (url === "/api/pr_to_try") await new Promise((resolve) => { window.releaseOffer = resolve; });
        return send(url, init);
      };
      window.restoreFetch = () => { window.fetch = send; };
    });
  });
  step = "10-ready-personal";
  await visibleText('#map-sheet .sheet[data-part="amber"]', purpose("amber"));
  const saved = await personal();
  await visibleText("#map-week", "1 by commits your agents co-wrote");
  await visibleText("#map-ready", "Map ready · took ");
  assert(JSON.parse(saved).parts.every(({ id, purpose: text }) => text === purpose(id)), "Ready did not save all the writer text");
  await shot("10-ready-personal");
  // Report the Ready layout together with the completed recovery checks, even when the camera changes on handoff.
  const ready = await page(geometry);
  checkVisual(() => boxesStay(firstDraw, ready.plates, "First draw to Ready"));
  // #1489: all of Ready came while the merged PR to try was still being picked.
  await until("the question for a merged PR", () => page(() => !!window.releaseOffer));
  assert.equal(await page(() => document.querySelector("#map-tray .tray-offer")), null, "The held offer showed");
  await page(() => { window.restoreFetch(); window.releaseOffer(); });
  await visibleText("#map-tray .tray-offer", "#14 · merged · changed 2 parts");
  return saved;
}

async function recover(saved) {

  step = "11-restore-offer";
  const path = join(checkout, "system-map.json");
  rmSync(path);
  await reload();
  await visibleText(".map-scan-box", "Restore your map");
  await shot("11-restore-offer");
  step = "12-restored";
  await click(".map-scan-box button", "Restore your map");
  assert.equal(await personal(), saved, "Restore did not reproduce the saved map");
  await shot("12-restored");

  step = "13-save-failed";
  await startOver();
  const third = await startBuild();
  await openBuildPanel();
  chmodSync(checkout, 0o555);
  try {
    await finishBuild(third, true, true);
    await visibleText(".map-drafting-save", "Could not save your map");
    const reason = await page(() => document.querySelector(".map-drafting-save .map-scan-why").textContent);
    assert.match(reason, /permission denied/i);
    assert.match(reason, /check .*permissions/i);
    assert.doesNotMatch(reason, /os error|\.system-map\.json\.|at path/i);
    assert(!existsSync(path), "The checkout file appeared despite the save failure");
    assert.equal(await page(() => !!document.querySelector("#map-body > .map-canvas")), false, "The failed save appeared live");
    await shot("13-save-failed");
  } finally {
    chmodSync(checkout, 0o755);
  }
  step = "14-retry-saved";
  await click(".map-drafting-save button", "Retry");
  assert.equal(await personal(), saved, "Retry did not save all the written parts");
  await visibleText("#map-week", "1 by commits your agents co-wrote");
  await shot("14-retry-saved");
}

// #1367. Hold one request at the network boundary so the real server sees
// it after deleting the draft. The final field stays focused across Ready.
async function editsAcrossReady() {
  step = "15-edits-across-ready";
  await startOver();
  const writers = await startBuild();
  await openBuildPanel();
  const type = async (field, text) => {
    await page(field => document.querySelector("#map-drafting-amber-" + field).select(), field);
    await devtools("Input.insertText", { text });
  };
  await finishBuild(writers, true, false, async () => {
    await click(plate("amber") + " .plate-open");
    await click('.map-drafting-part[data-id="amber"] .map-drafting-edit', "Edit");
    await type("caption", "Edited before Ready");
    await page(() => document.activeElement.blur());
    await visibleText(plate("amber") + " .plate-caption", "Edited before Ready");
    await page(() => {
      const send = window.fetch;
      window.fetch = async (url, init) => {
        if (url === "/api/map_draft_edit") {
          window.fetch = send;
          await new Promise(resolve => { window.releaseEdit = resolve; });
          const reply = await send(url, init);
          window.refusal = await reply.clone().json();
          return reply;
        }
        return send(url, init);
      };
    });
    await type("name", "Amber in flight");
    await type("purpose", edited);
    await until("case C in flight", () => page(() => !!window.releaseEdit));
  });
  const amber = source => JSON.parse(source).parts.find(part => part.id === "amber");
  const saved = amber(await personal());
  assert.equal(saved.caption, "Edited before Ready", "B lost the edit before the last group");
  assert.equal(saved.purpose, purpose("amber"));
  assert.equal(await page(() => document.activeElement.id), "map-drafting-amber-purpose");
  await page(() => window.releaseEdit());
  assert.equal(await until("case C refusal", () => page(() => window.refusal)), "There is no Map draft");
  await page(() => document.activeElement.blur());
  const read = () => amber(readFileSync(join(checkout, "system-map.json"), "utf8"));
  await until("A and C in system-map.json", () => read().purpose === edited && read().name === "Amber in flight");
  const source = await page(async project => {
    const reply = await fetch("/api/map_state", {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ project, fetch: false }),
    });
    return (await reply.json()).source;
  }, checkout);
  assert.deepEqual(amber(source), { ...saved, purpose: edited, name: "Amber in flight" });
  await visibleText("#edit-toast", "Updated the purpose");
  await click("#edit-toast button", "Undo");
  await until("Undo of just the late purpose", () => read().purpose === saved.purpose);
  assert.deepEqual(read(), { ...saved, name: "Amber in flight" });
  console.log("snap:journey A, B and C saved across Ready");
}

// #1489: the live map offers one merged PR. Opening it reads; no page request and no `claude` call writes its story.
async function tryAMergedPr() {
  step = "16-pr-to-try";
  await visibleText("#map-tray h3", "Try it on a PR you may know");
  await visibleText("#map-tray .tray-offer", `${merged.replace(" (#14)", "")}#14 · merged · changed 2 parts`);
  await shot("16-pr-to-try");
  step = "17-merged-pr";
  const calls = () => readdirSync(env.PLOTKEEPER_JOURNEY_INBOX).length;
  const before = calls();
  await page(() => {
    const send = window.fetch;
    window.sentToServer = [];
    window.fetch = (url, init) => {
      window.sentToServer.push(url);
      return send(url, init);
    };
  });
  await click("#map-tray .tray-offer .tray-row");
  await visibleText('#map-panel[data-kind="pr"]', `merged · ${git(["rev-parse", "HEAD~2"]).slice(0, 7)}`);
  await visibleText("#map-panel button", "Write this PR's story");
  await delay(1_000, undefined, { signal: interrupt.signal });
  const sent = await page(() => window.sentToServer);
  assert(sent.includes("/api/pr_panel"), "The spy on the page's requests saw nothing");
  console.log(`snap:journey opening the merged PR asked for ${[...new Set(sent)].sort().join(", ")}`);
  assert.deepEqual(sent.filter((url) => ["/api/pr_brief", "/api/write_past_story", "/api/set_pr_briefs_auto"].includes(url)), [], "Opening the merged PR sent a write");
  assert.equal(calls(), before, "Opening the merged PR called claude");
  await shot("17-merged-pr");
}

async function journey() {
  await editAndStop(await scanAndOpenWriter());
  await recover(await readyBuild());
  await editsAcrossReady();
  await tryAMergedPr();
  step = "visual checks";
  assert(!visualFailures.length, visualFailures.join("\n"));
}

async function main() {
  if (!["darwin", "linux"].includes(process.platform)) throw Error("snap:journey requires macOS or Linux.");
  assert(["classic", "overlay"].includes(scrollbars), `SNAP_SCROLLBARS is classic or overlay, not ${scrollbars}`);
  assert(process.getuid() !== 0, "Run snap:journey as a regular user so a read-only checkout refuses writes.");
  for (const signal of ["SIGINT", "SIGTERM"]) {
    process.once(signal, () => interrupt.abort(Error(`Interrupted by ${signal}`)));
  }
  try {
    await boot();
    screenshots = process.argv[2] ? resolve(process.argv[2]) : mkdtempSync(join(tmpdir(), "plotkeeper-journey-shots-"));
    mkdirSync(screenshots, { recursive: true });
    await journey();
  } catch (error) {
    console.error(`snap:journey [${step}]: ${error.message}`);
    for (const exception of pageErrors) console.error(exception);
    if (step !== "visual checks" && visualFailures.length) console.error(visualFailures.join("\n"));
    if (step !== "visual checks" && socket?.readyState === WebSocket.OPEN && screenshots) {
      const { data } = await devtools("Page.captureScreenshot", { format: "png" }).catch(() => ({}));
      if (data) writeFileSync(join(screenshots, "failure.png"), Buffer.from(data, "base64"));
    }
    if (step !== "visual checks") {
      for (const child of children) {
        if (child.errors.trim()) console.error(`${child.program} stderr:\n${child.errors.trim().split("\n").slice(-12).join("\n")}`);
      }
    }
    process.exitCode = 1;
  } finally {
    if (socket?.readyState === WebSocket.OPEN) {
      await devtools("Browser.close", {}, deadline(1_000)).catch(() => {});
      socket.close();
      await Promise.race([children.at(-1).done, delay(1_000)]);
    }
    const stopped = await Promise.allSettled(children.map(stopChild));
    if (runs) execFileSync(join(bin, "fake-claude"), ["--stop-launchers", runs], { env, timeout: 10_000 });
    if (checkout && existsSync(checkout)) chmodSync(checkout, 0o755);
    if (work) rmSync(work, { recursive: true, force: true });
    for (const result of stopped) {
      if (result.status === "fulfilled") continue;
      console.error(`snap:journey cleanup: ${result.reason.message}`);
      process.exitCode = 1;
    }
  }
}

await main().catch((error) => {
  console.error(`snap:journey [${step}]: ${error.message}`);
  process.exitCode = 1;
});
