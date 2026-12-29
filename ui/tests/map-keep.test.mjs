// Share with the team (spec #1713, ticket #1751), run on the `tsc` output: the menu's two items, the dialog's files and ticks, what each
// button sends, and what a slow or repeated press leaves.
import { readFileSync } from "node:fs";
import { beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";

const line = "When you change files, update `system-map.json`.\n";
const workflow = "name: Map check\non: [pull_request]\n";
const file = (name, preview, present = false) => ({ file: name, present, preview });
const setup = (extra = {}) => ({
  map: "system-map.json", pr_muted: null,
  agents: [file("CLAUDE.md", line)], ci: file(".github/workflows/map-check.yml", workflow), ...extra,
});
const hasMap = "This repository has a map already";

/** @type {[string, any][]} */
const calls = [];
// What each command answers: a value, or a function that gives a promise.
/** @type {Record<string, any>} */
let answers = {};
tauri([], (command, args) => {
  if (command === "map_git") return answers.map_git;
  calls.push([command, args]);
  const answer = answers[command];
  return typeof answer === "function" ? answer(args) : answer;
});
globalThis.HTMLDialogElement = Live;
const nodes = new Map();
const at = (id) => {
  if (!nodes.has(id)) nodes.set(id, connect(new Live("div")));
  return nodes.get(id);
};
globalThis.document = fakeDocument({ body: connect(new Live("body")), getElementById: at }, Live);
at("confirm-dialog").append(new Live("form"));

const { drawShare, openShare, startOverWords, startShare } = await import("../../dist/map-keep.js");
const { askGit } = await import("../../dist/map-finish.js");

let shown = "/w/app";
const done = [];
startShare(() => shown, (project) => done.push(project));

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof Live).flatMap(all)];
const dialog = () => at("share-dialog");
const boxes = () => all(at("share-files")).filter((node) => node.tag === "input");
const press = (id) => at(id).listeners.click();
const sent = () => calls.filter(([command]) => command !== "map_setup");
const later = () => {
  /** @type {any} */
  const held = {};
  held.answer = () => new Promise((resolve, reject) => Object.assign(held, { resolve, reject }));
  return held;
};
const state = (extra) => ({ project: "/w/app", status: "loaded", from: "checkout", personal: true, other_map: null, pending: null, ...extra });

beforeEach(async () => {
  dialog().close();
  at("confirm-dialog").close();
  await settle();
  calls.length = 0;
  done.length = 0;
  shown = "/w/app";
  answers = { map_setup: setup() };
});

/** @param {object} found */
async function opened(found = setup(), personal = true, project = "/w/app") {
  answers.map_setup = found;
  openShare(project, personal);
  await settle();
}

test("the menu names the share by the map on screen, and offers Make it Personal again only where the server would take it", async () => {
  const closed = { number: 7, closed: true };
  const share = "Share with the team…";
  const agents = "Agent instructions and CI…";
  // (the state, whether HEAD holds its map, the share item's words or none, whether Make it Personal again shows)
  const rows = [
    ["a Personal map", state({}), null, share, false],
    ["a Personal map beside a team's: the server refuses to share it", state({ other_map: "team" }), null, null, false],
    ["a map at the root in no commit", state({ personal: false, project: "/w/root" }), false, share, true],
    ["a map a commit holds", state({ personal: false, project: "/w/held" }), true, agents, false],
    ["a map at the root before Git answered", state({ personal: false, project: "/w/unknown" }), null, share, false],
    ["the team's map in no commit, beside a Personal one", state({ personal: false, other_map: "mine", project: "/w/both" }), false, share, false],
    ["the default branch's map", state({ personal: false, from: "default-branch" }), null, agents, false],
    ["a map waiting on an open PR", state({ personal: false, from: "pending-pr", pending: { number: 7, closed: false } }), null, agents, false],
    ["a map of a closed PR", state({ personal: false, from: "pending-pr", pending: closed }), null, agents, true],
    ["a map of a closed PR beside a Personal one", state({ personal: false, from: "pending-pr", pending: closed, other_map: "mine" }), null, agents, false],
  ];
  for (const [name, now, inHead, words, back] of rows) {
    if (inHead !== null) {
      answers.map_git = { in_head: inHead, changed: true, branch: "main", pushed: false, left_out: [] };
      askGit(now.project, () => {});
      await settle();
    }
    drawShare(now, true);
    assert.equal(at("map-share").hidden ? null : at("map-share").textContent, words, name);
    assert.equal(at("map-unshare").hidden, !back, name);
  }
  drawShare(state({}), false);
  assert.deepEqual([at("map-share").hidden, at("map-unshare").hidden], [true, true], "no live map, no items");
});

test("each form of the dialog shows its files, ticks none, and sends the ticks by the button pressed", async () => {
  // (the form, what map_setup answers, whether the map is Personal, the files shown, the buttons, the button pressed, the ticks, what it sends)
  const both = ["CLAUDE.md", ".github/workflows/map-check.yml"];
  const codex = setup({ agents: [file("AGENTS.md", line)] });
  const two = setup({ agents: [file("CLAUDE.md", line), file("AGENTS.md", line)] });
  /** @type {[string, object, boolean, string[], boolean[], string, boolean[], string][]} */
  const rows = [
    ["Personal", setup(), true, ["system-map.json", ...both], [true, true], "share-write", [false, false], "map_share"],
    ["Personal", setup(), true, ["system-map.json", ...both], [true, true], "share-pr", [true, false], "map_share_pr"],
    ["Personal, off GitHub", setup({ ci: null }), true, ["system-map.json", "CLAUDE.md"], [true, true], "share-write", [true], "map_share"],
    ["found at the root", setup({ pr_muted: hasMap }), false, ["system-map.json", ...both], [true, true], "share-write", [false, true], "map_share"],
    ["Personal, Codex alone", codex, true, ["system-map.json", "AGENTS.md", both[1]], [true, true], "share-write", [true, false], "map_share"],
    ["Shared, two agents", two, false, ["CLAUDE.md", "AGENTS.md", both[1]], [true, false], "share-write", [true, false], "map_setup_agents"],
    ["Shared", setup(), false, both, [true, false], "share-write", [true, true], "map_setup_agents"],
  ];
  for (const [form, found, personal, files, [write, pr], button, ticks, command] of rows) {
    calls.length = 0;
    await opened(found, personal);
    assert.equal(dialog().open, true, form);
    assert.deepEqual(all(at("share-files")).filter((node) => node.className === "share-path").map((node) => node.textContent), files, form);
    assert.equal(at("share-files").textContent.split(line).length, 2, `${form}: what is written, once`);
    assert.deepEqual(boxes().map((box) => box.checked), ticks.map(() => false), `${form}: no box ticked, and none for the map`);
    assert.deepEqual([!at("share-write").hidden, !at("share-pr").hidden], [write, pr], form);
    assert.deepEqual(sent(), [], `${form}: nothing is written before a press`);
    boxes().forEach((box, i) => {
      box.checked = ticks[i];
    });
    press(button);
    await settle();
    assert.deepEqual(sent(), [[command, { project: "/w/app", agent: ticks[0], ci: ticks[1] ?? false }]], form);
    assert.equal(dialog().open, false, `${form}: done`);
  }
  assert.equal(done.length, rows.length, "the map is read again after each");
});

test("the headings and captions say what each press does, and a muted draft PR says why and sends nothing", async () => {
  await opened();
  assert.equal(at("share-heading").textContent, "Share this map with your team");
  // The other button's words never change, so the page holds them.
  assert.match(readFileSync(new URL("../index.html", import.meta.url), "utf8"), />Write to my checkout<\/button><span id="share-write-note" class="share-note">Nothing is committed</);
  assert.equal(at("share-pr-note").textContent, "Pushes a branch");
  dialog().close();
  await opened(setup(), false);
  assert.equal(at("share-heading").textContent, "Agent instructions and CI");
  dialog().close();
  await opened(setup({ pr_muted: hasMap }), false);
  assert.equal(at("share-pr").getAttribute("aria-disabled"), "true");
  assert.equal(at("share-pr-note").textContent, hasMap);
  press("share-pr");
  await settle();
  assert.deepEqual(sent(), []);
});

test("one tick names every agent file it changes, and a file that has what a tick would add gets no box", async () => {
  const labels = () => all(at("share-files")).filter((node) => node.tag === "label").map((node) => node.textContent);
  const [claude, agents, ci] = ["CLAUDE.md", "AGENTS.md", ".github/workflows/map-check.yml"];
  // (the agent files and the workflow, each with whether what a tick adds is there, the words beside each box, the files that have it)
  /** @type {[[string, boolean][], boolean, string[], string[]][]} */
  const rows = [
    [[[agents, false]], false, ["AGENTS.md", ci], []],
    [[[claude, false], [agents, false]], false, ["CLAUDE.md and AGENTS.md", ci], []],
    [[[claude, true], [agents, false]], true, ["AGENTS.md"], [claude, ci]],
    [[[claude, true]], false, [ci], [claude]],
    [[[claude, true], [agents, true]], true, [], [claude, agents, ci]],
  ];
  for (const [files, workflowThere, boxed, there] of rows) {
    await opened(setup({ agents: files.map(([name, present]) => file(name, line, present)), ci: file(ci, workflow, workflowThere) }), false);
    assert.deepEqual(labels(), boxed);
    assert.equal(boxes().length, boxed.length);
    const said = at("share-files").childNodes.map((row) => row.textContent).filter((words) => words.includes("Already there"));
    assert.deepEqual(said, there.map((name) => `${name}Already there`));
    assert.equal(at("share-write").hidden, boxed.length === 0, "a Shared map with nothing to add has nothing to write");
    dialog().close();
  }
});

test("a failure stays in the dialog with the server's sentence, and the ticks stay", async () => {
  const why = "Git ignores system-map.json by .gitignore:3:*.json: remove that rule to share the map";
  answers.map_share = () => Promise.reject(why);
  await opened();
  boxes()[1].checked = true;
  press("share-write");
  await settle();
  assert.equal(dialog().open, true);
  assert.equal(at("share-status").textContent, why);
  assert.deepEqual(boxes().map((box) => box.checked), [false, true]);
  assert.equal(at("share-write").getAttribute("aria-disabled"), null, "it can be pressed again");
  press("share-write");
  await settle();
  assert.equal(sent().length, 2);
});

test("a setup that cannot be read says so, with no button to write by", async () => {
  answers.map_setup = () => Promise.reject("CLAUDE.md cannot be read: permission denied");
  openShare("/w/app", true);
  await settle();
  assert.equal(at("share-status").textContent, "CLAUDE.md cannot be read: permission denied");
  assert.deepEqual([at("share-write").hidden, at("share-pr").hidden], [true, true]);
});

test("a redraw of the map while the dialog is open changes neither its ticks nor its focus", async () => {
  await opened();
  const [agent, ci] = boxes();
  agent.checked = true;
  ci.focus();
  drawShare(state({}), true);
  drawShare(state({ other_map: "team" }), true);
  // The timeline and a past commit hide the menu's items, not the dialog.
  drawShare(state({}), false);
  assert.equal(dialog().open, true);
  assert.deepEqual(boxes(), [agent, ci]);
  assert.deepEqual([agent.checked, ci.checked], [true, false]);
  assert.equal(globalThis.document.activeElement, ci);
  openShare("/w/app", true);
  assert.deepEqual(boxes(), [agent, ci], "a second open leaves it as it is");
});

test("another project, or a map that goes, closes the dialog with nothing sent", async () => {
  for (const [name, now] of [["another project", state({ project: "/w/other" })], ["a project not read yet", null], ["the map is gone", state({ status: "none" })]]) {
    await opened();
    drawShare(now, false);
    assert.equal(dialog().open, false, name);
    press("share-write");
    await settle();
    assert.deepEqual(sent(), [], name);
  }
});

test("an answer that arrives after Cancel opens nothing, fills nothing and still reads the map again", async () => {
  const read = later();
  answers.map_setup = read.answer;
  openShare("/w/app", true);
  await settle();
  dialog().close();
  read.resolve(setup());
  await settle();
  assert.equal(dialog().open, false);
  assert.equal(boxes().length, 0);
  // The reply of an earlier opening never fills a later one.
  const first = later();
  answers.map_setup = first.answer;
  openShare("/w/one", true);
  await settle();
  dialog().close();
  await opened(setup({ agents: [file("AGENTS.md", line)] }), true, "/w/two");
  first.resolve(setup());
  await settle();
  assert.match(at("share-files").textContent, /AGENTS\.md/);
  press("share-write");
  await settle();
  assert.deepEqual(sent().map(([, args]) => args.project), ["/w/two"]);

  /** @type {[string, (held: any) => void][]} */
  const ends = [["a success", (held) => held.resolve(null)], ["a refusal", (held) => held.reject("There is no map to share")]];
  for (const [name, finish] of ends) {
    dialog().close();
    done.length = 0;
    const write = later();
    answers.map_share = write.answer;
    await opened();
    press("share-write");
    dialog().close();
    finish(write);
    await settle();
    assert.equal(dialog().open, false, name);
    assert.equal(done.length, name === "a success" ? 1 : 0, name);
  }
});

test("a press on its way takes no second one, also from the dialog opened again", async () => {
  const write = later();
  answers.map_share = write.answer;
  await opened();
  press("share-write");
  press("share-write");
  press("share-pr");
  assert.equal(at("share-status").textContent, "Writing…");
  dialog().close();
  await opened();
  press("share-write");
  press("share-pr");
  await settle();
  assert.deepEqual(sent().map(([command]) => command), ["map_share"]);
  write.resolve(null);
  await settle();
  assert.equal(dialog().open, false, "its files are written, so the dialog opened again closes too");
});

test("Make it Personal again asks first, says what stays, and sends one unshare", async () => {
  const yes = () => at("confirm-dialog").childNodes[0].onsubmit({ submitter: { value: "confirm" } });
  const no = () => at("confirm-dialog").childNodes[0].onsubmit({ submitter: { value: "cancel" } });
  const ask = async (answer) => {
    press("map-unshare");
    answer();
    at("confirm-dialog").close();
    await settle();
  };
  await ask(no);
  assert.match(at("confirm-lost").textContent, /leaves your project’s files.*agent file.*workflow.*yours to undo/);
  assert.deepEqual(sent(), []);
  // The map of a closed PR is plotkeeper's copy: no file of the project goes.
  drawShare(state({ personal: false, from: "pending-pr", pending: { closed: true } }), true);
  await ask(no);
  assert.match(at("confirm-lost").textContent, /closed PR.*No file of your project changes/);
  drawShare(state({ personal: false }), true);
  const back = later();
  answers.map_unshare = back.answer;
  await ask(yes);
  await ask(yes);
  assert.deepEqual(sent(), [["map_unshare", { project: "/w/app" }]]);
  back.resolve(null);
  await settle();
  assert.deepEqual(done, ["/w/app"]);
  calls.length = 0;
  press("map-unshare");
  shown = "/w/other";
  yes();
  await settle();
  assert.deepEqual(sent(), [], "the question was about another project's map");
});

test("Start over names the map it removes and what shows after it", () => {
  // (the map on screen, the other one, what is removed, what then shows)
  /** @type {[boolean, "mine" | "team" | null, string, string][]} */
  const rows = [
    [true, null, "your Personal map", "returns to the scan"],
    [true, "team", "your Personal map", "shows your team's map"],
    [false, null, "system-map.json from your checkout", "returns to the scan"],
    [false, "mine", "system-map.json from your checkout", "shows your Personal map"],
  ];
  for (const [personal, other_map, map, then] of rows) {
    const { hover, lost } = startOverWords({ personal, other_map });
    assert.ok(lost.startsWith(`This removes ${map} and ${then}. `), lost);
    assert.equal(hover, `Remove ${map} and ${then.replace("returns", "return").replace("shows", "show")}`);
  }
});

test("the page holds no card of the agent files and no Track with Git, so a Personal map is offered the agent line in the dialog alone", () => {
  const page = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  for (const gone of ['id="map-keep"', "keep-current-button", "map-track", "Keep it current", "Set up your agents", "Track with Git"]) assert.ok(!page.includes(gone), gone);
});
