// The recorder on a real plotkeeper (spec danielrispler/plotkeeper#1608, "Testing Decisions"), with `npm run demo:check`: the scene, recorded
// for 20 seconds at two addresses, then cut off by a kill, then with a private string in it.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer, request } from "node:http";
import { userInfo } from "node:os";
import { join, relative, resolve } from "node:path";
import { after, before, test } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import { connect, evaluate, until } from "./chrome.mjs";
import { linesOf } from "./player/replies.mjs";
import { makeScene } from "./scene.mjs";

const root = resolve(import.meta.dirname, "../..");
const words = "Every buyer hears back now";
let scene, temporary, addresses;
const recorders = [];

// Ends as a failed run does, so the scene and the recorders' `exit` clean up.
for (const signal of ["SIGINT", "SIGTERM"]) process.once(signal, () => process.exit(1));
process.on("exit", () => {
  for (const { child } of recorders) child.kill("SIGTERM");
});

before(async () => {
  scene = makeScene();
  temporary = join(scene.work, "tmp");
  mkdirSync(temporary);
  // The explained map and the free one, of the same agents.
  addresses = [await scene.plotkeeper(scene.repo), await scene.plotkeeper(scene.free)];
  scene.begin();
});

after(async () => {
  for (const { child, ended } of recorders) {
    child.kill("SIGTERM");
    await ended;
  }
  const { work } = scene;
  scene.stop();
  assert(!existsSync(work), "the scene's folder is gone");
  // Unix only: Windows has no ps.
  if (process.platform === "win32") return;
  const left = execFileSync("/bin/ps", ["-axo", "command="], { encoding: "utf8" }).split("\n").filter((line) => line.includes(work));
  assert.deepEqual(left, [], "nothing the check started still runs");
});

// A recorder that is under way, with what it printed and the address of the first tab.
async function record(folder, ...recorded) {
  const child = spawn(process.execPath, [join(root, "scripts/demo/record.mjs"), "--out", folder, ...recorded], { env: { ...process.env, TMPDIR: temporary }, stdio: ["ignore", "pipe", "pipe"] });
  const run = { child, out: "", ended: once(child, "exit") };
  recorders.push(run);
  for (const stream of [child.stdout, child.stderr]) stream.on("data", (chunk) => { run.out += chunk; });
  // Longer than the recorder's own waits, which name what they waited for.
  await until("the recorder", () => {
    assert.equal(child.exitCode, null, `the recorder stopped:\n${run.out}`);
    return run.out.match(/ws:\/\/\S+/g)?.length === recorded.length;
  }, 130_000).catch((error) => {
    throw Error(`${error.message}, which said:\n${run.out}`);
  });
  run.tab = new RegExp(`^record: ${new URL(recorded[0]).origin},[^]*?(ws://\\S+)`, "m").exec(run.out)[1];
  return run;
}

const files = (folder) => readdirSync(folder, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile()).map((entry) => join(entry.parentPath, entry.name));
const tapeIn = (folder) => readFileSync(join(folder, "tape.jsonl"), "utf8");
const tokenOf = (address) => new URL(address).searchParams.get("token");
const portOf = (address) => new URL(address).port;

const repliesIn = (lines, name) => lines.filter((line) => line.kind === "reply" && line.name === name && line.ok);

// The recorded session, in real time, and nothing of another project or of what was said.
function checkLines(tape, lines, { began, stopped, project }) {
  const { at, ...start } = JSON.parse(tape.slice(0, tape.indexOf("\n")));
  const version = /^version = "(.+)"/m.exec(readFileSync(join(root, "server/Cargo.toml"), "utf8"))[1];
  assert.deepEqual(start, { kind: "start", version, project });
  assert(at > began - 60_000 && at <= began && lines.every((line) => line.at >= at && line.at <= stopped + 1000), "real times");
  assert(lines.at(-1).at > stopped - 3000, "recorded to the end");

  const listed = lines.filter((line) => line.kind === "event" && line.name === "sessions").flatMap(({ data }) => data);
  assert.deepEqual([...new Set(listed.map(({ id }) => id))].sort(), ["demo-1", "demo-2", "demo-3"]);
  assert(new Set(listed.map(({ last_touch }) => last_touch?.path)).size > 4, "the agents move");

  for (const text of [scene.other, "elsewhere", words, userInfo().username]) assert(!tape.includes(text), `the tape holds ${text}`);
  for (const line of lines) if (line.kind === "left-out") assert.deepEqual(Object.keys(line).sort(), ["at", "kind", "name"]);
}

// The answers to a visitor's presses, those of before and after the change landed.
function checkAnswers(lines, landed) {
  const { open, merged } = scene;
  const histories = repliesIn(lines, "map_history");
  for (const part of scene.parts) assert(histories.some(({ args }) => args.part === part), `an answer for ${part}`);
  const unread = ({ args, body }) => args.part === merged.part && body.entries.some(({ fogged }) => fogged);
  assert(histories.some((line) => line.args.part === merged.part && line.asked < landed && !unread(line)), "its part before the change landed");
  assert(histories.some((line) => line.asked > landed && unread(line)), "its part after the change landed");

  const about = (name, number, landedToo) => repliesIn(lines, name).filter(({ args }) => args.number === number && !!args.landed === landedToo).map(({ body }) => body);
  for (const name of ["pr_panel", "pr_brief_stored", "pr_brief", "pr_map_diff"]) assert(about(name, open.pr, false).length, `an answer to ${name}`);
  assert.equal(about("pr_brief", open.pr, false)[0].brief.pr, open.pr);
  // The unread change is a merged PR, whose panel asks with the commit it landed as.
  assert.equal(about("pr_panel", merged.pr, true)[0]?.merged, true);
  assert.equal(about("pr_brief_stored", merged.pr, true)[0]?.brief.brief.title, merged.title);
  assert(about("pr_map_diff", merged.pr, true).length, "an answer to pr_map_diff of the merged PR");
  // The walking tab read both to the end and left them unread.
  const last = repliesIn(lines, "map_state").at(-1).body;
  assert(last.fog[merged.part], `the change of ${merged.part} is still unread`);
  assert.deepEqual(last.catch_ups[merged.part], { kind: "chapter", pr: merged.pr, chapter: 0 });
  assert.deepEqual(last.ready.map(({ number, brief }) => [number, brief.read, brief.writing]), [[open.pr, false, false]]);
}

// What the free page draws its map from: the scan, each edit that places its loose files, made on the map of the one before, and the week and
// the agents' places on the last of them.
function checkFree(lines, out) {
  const names = ["map_scan", "map_scan_edit", "map_week", "map_place"];
  assert.deepEqual(names.filter((name) => lines.some((line) => line.kind === "left-out" && line.name === name)), [], "none is left out");
  const maps = new Set(repliesIn(lines, "map_scan").map(({ body }) => body.map));
  const edits = repliesIn(lines, "map_scan_edit");
  assert(edits.length > 1, "the loose files are placed");
  for (const { args, body } of edits) {
    assert(maps.has(args.map), "an edit of a map that the tape holds");
    maps.add(body.map);
  }
  const drawn = edits.at(-1).body.map;
  for (const name of ["map_week", "map_place"]) assert(repliesIn(lines, name).some(({ args }) => args.map === drawn), `an answer to ${name} on the map as drawn`);
  const { parts } = JSON.parse(drawn);
  assert(parts.length >= scene.parts.length, "a part of each folder");
  assert.match(out, new RegExp(`over ${parts.length} parts\\n {2}read to the last step: no explanation\\n`));
}

// The page's own files, as served.
function checkFiles(folder, token) {
  for (const file of files(folder)) assert(!readFileSync(file, "utf8").includes(token), `${relative(folder, file)} holds the token`);
  for (const file of ["index.html", "main.js", "style.css", "vendor/marked.umd.js", "manifest.webmanifest"]) assert.deepEqual(readFileSync(join(folder, "page", file)), readFileSync(join(root, "dist", file)), file);
}

test("a session is recorded at two addresses, and nothing else of the machine", { timeout: 240_000 }, async () => {
  const out = join(scene.work, "recording");
  const run = await record(out, ...addresses);
  const began = Date.now();
  // Both walks are under way before the change lands, so its part was pressed before and after.
  await delay(4000);

  // As a film's director would: a part and a session, in the first tab. plotkeeper keeps the selection, so the next recording finds a
  // session of another project selected.
  const first = await connect(run.tab);
  const press = (selector) => evaluate(first.send, `document.querySelector(${JSON.stringify(selector)}).click()`);
  const pressed = Date.now();
  await press('#map .plate[data-id="mail"] .plate-open');
  await press('.session-row[data-key*="elsewhere"]');
  await delay(1000);
  first.close();

  const landed = Date.now();
  scene.land(words);
  await delay(20_000 - (Date.now() - began));
  const stopped = Date.now();
  run.child.kill("SIGINT");
  const [code] = await run.ended;
  assert.equal(code, 0, run.out);
  assert.doesNotMatch(run.out, /token=/);
  assert.match(run.out, /not sent[^\n]*page_focus/, "the walking tab names what it didn't send");
  assert.equal(run.out.match(/over 6 parts\n {2}read to the last step: #7, the change cart has unread\n/g)?.length, 1, run.out);
  assert.doesNotMatch(run.out, /an error in the page|a walk stopped/);
  assert.deepEqual(readdirSync(temporary), [], "Chrome's profile is deleted");

  for (const [i, address] of addresses.entries()) {
    const folder = join(out, portOf(address));
    const lines = linesOf(tapeIn(folder));
    checkLines(tapeIn(folder), lines, { began, stopped, project: [scene.repo, scene.free][i] });
    if (i === 0) checkAnswers(lines, landed);
    else checkFree(lines, run.out);
    checkFiles(folder, tokenOf(address));

    // Only the first tab selects a session, and only its press opened a part just then.
    const selected = lines.some((line) => line.kind === "left-out" && line.name === "select" && line.at >= pressed);
    assert.equal(selected, i === 0, "a press from outside, in the tab that got it");
    if (i === 0) assert(repliesIn(lines, "map_history").some(({ args, asked }) => args.part === "mail" && asked >= pressed && asked < pressed + 1000), "the part pressed from outside");
  }
});

test("a kill leaves whole lines", { timeout: 180_000 }, async () => {
  const folder = join(scene.work, "killed");
  const run = await record(folder, addresses[1]);
  await delay(3000);
  run.child.kill("SIGKILL");
  await run.ended;
  // Its Chrome outlives a kill.
  const { webSocketDebuggerUrl } = await (await fetch(`http://${new URL(run.tab).host}/json/version`)).json();
  const { send } = await connect(webSocketDebuggerUrl);
  await send("Browser.close").catch(() => {});
  const tape = tapeIn(join(folder, portOf(addresses[1])));
  const whole = tape.split("\n").slice(0, -1);
  assert(whole.length > 20);
  assert.equal(linesOf(tape).length, whole.length);
});

// Stands in front of the plotkeeper at `address`, adds `words` to the page's own module, and can be gone at any time and there again.
async function standBefore(address, words) {
  const url = new URL(address);
  const { origin, host } = url;
  const proxy = createServer((asked, reply) => {
    const headers = { ...asked.headers, host, "accept-encoding": "identity", ...(asked.headers.origin && { origin }) };
    asked.pipe(request(origin + asked.url, { method: asked.method, headers }, (answer) => {
      const main = asked.url === "/main.js";
      const { "content-length": length, ...given } = answer.headers;
      reply.writeHead(answer.statusCode, main ? given : answer.headers);
      answer.on("end", () => reply.end(main ? words : ""));
      answer.pipe(reply, { end: false });
    }).on("error", () => reply.destroy()));
  });
  await new Promise((done) => proxy.listen(0, "127.0.0.1", done));
  url.port = proxy.address().port;
  const stop = () => {
    proxy.close();
    proxy.closeAllConnections();
  };
  const again = () => new Promise((done) => proxy.listen(url.port, "127.0.0.1", done));
  return { address: url.href, stop, again };
}

test("a private string is named, in the tape and in the page, a lost connection is said at once, and the files are kept", { timeout: 180_000 }, async (t) => {
  scene.say("Write to kim@example.com about it");
  const folder = join(scene.work, "private");
  const before = await standBefore(addresses[0], '\nwindow.writer = "lee@example.com";\n');
  t.after(before.stop);
  const run = await record(folder, before.address, addresses[1]);
  const [spoken, spoilt] = [before.address, addresses[1]].map((address) => join(folder, portOf(address)));
  await delay(2000);
  const says = (words, times) => until(words, () => run.out.split(`${new URL(before.address).origin}: the connection to plotkeeper is ${words}`).length === times + 1, 15_000);
  before.stop();
  await says("lost", 1);
  await before.again();
  await says("back", 1);
  const back = Date.now();
  await until("what comes after it", () => linesOf(tapeIn(spoken)).some(({ kind, at }) => kind === "event" && at > back), 5000);
  before.stop();
  await says("lost", 2);
  assert.equal(run.child.exitCode, null, "it is still there to be ended");
  // The other's page can't be looked at, and its token stands in a file.
  rmSync(join(spoilt, "page"), { recursive: true });
  writeFileSync(join(spoilt, "notes.txt"), tokenOf(addresses[1]));
  run.child.kill("SIGINT");
  const [code] = await run.ended;
  assert.equal(code, 1, run.out);
  assert.match(run.out, /tape\.jsonl:\d+ sessions .*prompt: an email, kim@example\.com/);
  assert.match(run.out, /page[\\/]main\.js: an email, lee@example\.com/);
  assert.match(run.out, /notes\.txt holds the address's token/);
  const lines = linesOf(tapeIn(spoken));
  assert(lines.length > 20);
  // Though a session of another project is selected.
  assert.equal(lines[0].project, scene.repo);
});
