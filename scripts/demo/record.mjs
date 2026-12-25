// Records a running plotkeeper (spec danielrispler/plotkeeper#1608, "The recorder"), or two side by side:
//   node scripts/demo/record.mjs --out <folder> "<address>" ["<address>"]
// with the address plotkeeper prints, in quotes for the shell. Each is saved in `<folder>/<its port>/`: `tape.jsonl`, whose lines and what is left out of them
// `player/replies.mjs` lists, and the page's own files as served, in `page/`. Ctrl+C ends it. It starts no plotkeeper and no agent.
// The page runs in a Chrome of its own on a throwaway profile. One tab hears everything, and can be pressed from outside at the DevTools address
// printed; a second one walks (`walk.mjs`).
import { appendFileSync, closeSync, existsSync, mkdirSync, mkdtempSync, openSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve, sep } from "node:path";
import { parseArgs } from "node:util";
import { startChrome, until } from "./chrome.mjs";
import { privateInFiles, writePage } from "./page.mjs";
import { asSaved, replies } from "./player/replies.mjs";
import { privateStrings } from "./private.mjs";
import { tapEvents, tapReplies } from "./tap.js";
import { startWalk } from "./walk.mjs";

// Every file the page has loaded, as the server gives it: [path, base64].
const servedFiles = `(async () => {
  const linked = [...document.querySelectorAll("link[href], script[src]")].map((each) => each.href || each.src);
  const urls = [location.origin + "/", ...linked, ...performance.getEntriesByType("resource").map(({ name }) => name)].map((url) => new URL(url));
  const paths = new Set(urls.filter(({ origin, pathname }) => origin === location.origin && pathname !== "/events" && !pathname.startsWith("/api/")).map(({ pathname }) => pathname));
  return Promise.all([...paths].map(async (path) => {
    const reply = await fetch(path);
    if (!reply.ok) throw Error(path + ": " + reply.status);
    return [path === "/" ? "index.html" : path.slice(1), new Uint8Array(await reply.arrayBuffer()).toBase64()];
  }));
})()`;

let failed = false;
const trouble = (what) => {
  failed = true;
  console.error(`record: ${what}`);
};

// Names the files that hold the token, each private string of a tape once, where it stands first, and those of the page as it would be
// published. That comes last, since it writes files of its own, which can fail.
function checkSaved(folder, token) {
  for (const entry of readdirSync(folder, { recursive: true, withFileTypes: true })) {
    const saved = join(entry.parentPath, entry.name);
    if (token && entry.isFile() && readFileSync(saved).includes(token)) trouble(`private: ${saved} holds the address's token`);
  }
  const tape = join(folder, "tape.jsonl");
  const seen = new Map();
  for (const [i, text] of readFileSync(tape, "utf8").split("\n").slice(0, -1).entries()) {
    const { name, kind, ...line } = JSON.parse(text);
    for (const { place, what, text: string } of privateStrings(line)) {
      const words = `${what}, ${string}`;
      const known = seen.get(words) ?? { at: `${tape}:${i + 1} ${name ?? kind} ${place.replace(/^\./, "")}`, times: 0 };
      known.times++;
      seen.set(words, known);
    }
  }
  for (const [words, { at, times }] of seen) trouble(`private: ${at}: ${words}${times > 1 ? ` (${times} times in all)` : ""}`);
  const page = mkdtempSync(join(tmpdir(), "plotkeeper-record-"));
  try {
    writePage(join(folder, "page"), page);
    for (const found of privateInFiles(page)) trouble(`private: ${join(folder, "page")}${sep}${found}`);
  } finally {
    rmSync(page, { recursive: true, force: true });
  }
}

// The page at `url` in a tab of its own, once it has drawn the map of the address's project. `lineCame` gets each line of the tap in it;
// `walked` is the tap's.
async function openPage(chrome, url, walked, lineCame) {
  const { origin, hash } = new URL(url);
  const heard = (method, params) => {
    if (method === "Runtime.bindingCalled") lineCame(JSON.parse(params.payload));
    else if (method === "Inspector.targetCrashed") trouble(`${origin}: a tab crashed`);
    else if (method === "Runtime.exceptionThrown") trouble(`${origin}: an error in the page: ${params.exceptionDetails.exception?.description ?? params.exceptionDetails.text}`);
  };
  const tab = await chrome.tab({ script: [tapReplies, tapEvents].map((tap) => `(${tap})(${JSON.stringify(walked)});`).join("\n"), heard });
  await tab.send("Inspector.enable");
  await tab.send("Runtime.addBinding", { name: "demoTape" });
  const { errorText } = await tab.send("Page.navigate", { url });
  if (errorText) throw Error(`nothing answers at ${origin}`);
  await until(`the page at ${origin}`, () => tab.js(`(() => {
    if (document.readyState === "complete" && !document.getElementById("map")) throw Error("${origin} did not open its page: give the whole address that plotkeeper prints");
    return demoTab.idle();
  })()`), 120_000);
  // A session that is selected in plotkeeper opens its own project's map over the address's, so the address is given once more.
  const project = new URLSearchParams(hash.slice(1)).get("project");
  if (project !== null && await tab.js("demoTab.shown()") !== project) await tab.js(`void (location.hash = ${JSON.stringify(hash)})`);
  await until(`the map of ${project ?? "a project"} at ${origin}`, () => tab.js(`(${JSON.stringify(project)} ?? demoTab.shown()) === demoTab.shown() && demoTab.idle() && !!document.querySelector("#map .plate[data-id]")`), 120_000);
  return tab;
}

async function savePage(tab, folder) {
  for (const [path, content] of await tab.js(servedFiles)) {
    const to = join(folder, path);
    mkdirSync(dirname(to), { recursive: true });
    writeFileSync(to, content, "base64");
  }
}

const sayWalk = (folder, { walks, parts, explained }, notSent) => console.log([
  `record: ${folder}`, `walked ${walks} times, over ${parts.size} parts`, `read to the last step: ${[...explained].join(", ") || "no explanation"}`,
  `not sent by the walking tab: ${[...notSent].sort().join(", ")}`,
].join("\n  "));

// What the tap says of the page's connection. After the first of them something is missing, whatever comes next.
const streams = {
  lost: "the connection to plotkeeper is lost, and nothing is recorded until it is back",
  back: "the connection to plotkeeper is back, and what came meanwhile is missing",
  closed: "the page has ended its connection, as it does when plotkeeper started anew, and nothing more is recorded",
};

// The tape. What comes before the recorded project is known waits in memory, since nothing of another one may be saved.
function newTape() {
  let held = [];
  let file, project;
  const saved = (line) => {
    try {
      return asSaved(line, project);
    } catch (error) {
      // A session can't be repeated, so one odd line doesn't end it.
      trouble(`${line.name} at ${line.at} is left out: ${error.message}`);
      return { kind: "left-out", name: line.name, at: line.at };
    }
  };
  const save = (line) => {
    if (file === undefined) held.push(line);
    else appendFileSync(file, `${JSON.stringify(saved(line))}\n`);
  };
  const begin = (path, start) => {
    // Never over an earlier recording.
    file = openSync(path, "wx");
    project = start.project;
    appendFileSync(file, `${JSON.stringify(start)}\n`);
    held.forEach(save);
    held = [];
  };
  return { save, begin, begun: () => file !== undefined, close: () => closeSync(file) };
}

/** One address on its way into `folder`. `over` is called when its Chrome is gone before its time. */
function take(address, folder, over) {
  const { origin, searchParams } = new URL(address);
  const profile = mkdtempSync(join(tmpdir(), "plotkeeper-record-"));
  const removeProfile = () => rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  process.on("exit", removeProfile);
  const notSent = new Set();
  const tape = newTape();
  let chrome, walk;
  let ended = false;
  const save = (line) => ended || tape.save(line);

  const start = async () => {
    chrome = await startChrome(profile);
    void chrome.closed.then(() => {
      if (ended) return;
      trouble(`${origin}: Chrome closed, so its recording stops here`);
      ended = true;
      over();
    });
    const at = Date.now();
    let version;
    const first = await openPage(chrome, address, null, (line) => {
      if (Object.hasOwn(streams, line.kind)) return ended || trouble(`${origin}: ${streams[line.kind]}`);
      if (line.name === "about" && line.ok) version ??= line.body.version;
      save(line);
    });
    await until("plotkeeper's version", () => version);
    const project = await first.js("demoTab.shown()");
    mkdirSync(folder, { recursive: true });
    tape.begin(join(folder, "tape.jsonl"), { kind: "start", at, version, project });
    await savePage(first, join(folder, "page"));

    const second = new URL(address);
    second.hash = String(new URLSearchParams({ project }));
    const walking = await openPage(chrome, second.href, replies, (line) => {
      if (line.kind === "landed") walk?.landed();
      else if (line.kind === "not-sent") notSent.add(line.name);
      else save(line);
    });
    walk = startWalk(walking, (what) => ended || trouble(`${origin}: ${what}`));
    console.log(`record: ${origin}, plotkeeper ${version}, ${project}\n  into ${folder}\n  its first tab can be pressed at ${first.address}`);
  };

  const stop = async () => {
    ended = true;
    await chrome?.stop();
    removeProfile();
    process.off("exit", removeProfile);
    if (!tape.begun()) return;
    tape.close();
    if (walk) sayWalk(folder, walk.did, notSent);
    checkSaved(folder, searchParams.get("token"));
  };
  return { start, stop };
}

const takes = [];
let ending = false;
async function end() {
  if (ending) return;
  ending = true;
  for (const each of takes) await each.stop().catch((error) => trouble(error.message));
  if (failed) console.error("record: ended with the trouble above; every file is kept");
  process.exit(failed ? 1 : 0);
}

const usage = "usage: node scripts/demo/record.mjs --out <folder> \"<address>\" [\"<address>\"], with the addresses that plotkeeper prints";
function given() {
  const { values, positionals } = parseArgs({ allowPositionals: true, options: { out: { type: "string" } } });
  const ports = positionals.map((address) => URL.canParse(address) && new URL(address).port);
  if (!values.out || positionals.length < 1 || positionals.length > 2 || !ports.every(Boolean) || new Set(ports).size < ports.length) throw Error(usage);
  return positionals.map((address, i) => {
    const folder = join(resolve(values.out), ports[i]);
    if (existsSync(join(folder, "tape.jsonl"))) throw Error(`${folder} holds a recording already`);
    return { address, folder };
  });
}

let left = 0;
try {
  for (const { address, folder } of given()) takes.push(take(address, folder, () => --left || void end()));
  left = takes.length;
} catch (error) {
  console.error(error.message);
  process.exit(1);
}
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => void end());
// A full disk among them: what is on the tape stays, and it is said at once.
process.on("uncaughtException", (error) => {
  trouble(error.message);
  void end();
});
try {
  await Promise.all(takes.map((each) => each.start()));
  if (!ending) console.log("record: Ctrl+C ends it");
} catch (error) {
  if (!ending) trouble(error.message);
  void end();
}
