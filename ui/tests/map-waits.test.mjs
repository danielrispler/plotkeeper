// Whose map it is and what waits for an answer (spec #1713, ticket #1752), run on the `tsc` output: one bar at a time under the map's head,
// what each press sends, what a refused one leaves, and the copied prompts for the person's own agent.
import { beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";

/** @type {[string, any][]} */
const calls = [];
/** @type {Record<string, any>} */
let answers = {};
tauri([], (command, args) => {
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
Object.assign(globalThis.window, { dispatchEvent: () => true });
/** @type {string[]} */
const clipboard = [];
Object.defineProperty(globalThis, "navigator", { configurable: true, value: { clipboard: { writeText: async (words) => void clipboard.push(words) } } });

const { drawWaits, agentPrompt } = await import("../../dist/map-waits.js");
const { hintOf } = await import("../../dist/dom.js");

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof Live).flatMap(all)];
const state = (extra = {}) => /** @type {any} */ ({ project: "/w/app", main: "/w/app", status: "loaded", from: "checkout", personal: true, other_map: null, moved: false, root_map: null, import: null, ...extra });
/** @type {string[]} */
const done = [];
let box, said, project = 0;
const draw = (now) => drawWaits(box, said, now, (changed) => done.push(changed));
const buttons = () => all(box).filter((node) => node.tag === "button");
const button = (words) => buttons().find((node) => node.textContent === words);
const line = () => all(box).find((node) => node.className === "map-pending-line")?.textContent ?? null;
const shown = () => (box.hidden ? null : [line(), ...buttons().map((node) => node.textContent).filter(Boolean)]);
const sent = () => calls.filter(([command]) => command.startsWith("map_"));

beforeEach(async () => {
  box = connect(new Live("div"));
  said = connect(new Live("p"));
  draw(null);
  await settle();
  calls.length = clipboard.length = done.length = 0;
  answers = {};
  at("share-dialog").close?.();
  project += 1;
});

const moved = "Your map moved into this repository's .git folder, out of your project's files.";
const found = "There is a system-map.json in your project that Git doesn't track.";
const differs = "Your project's system-map.json differs from your Personal map.";
const waiting = "Waiting for your agent's map";
const problems = "Your agent's map isn't in yet";
const added = "Your team added a map";
const teams = "This is your team's map";
const gone = { state: "problems", problems: ["a part has no path", "app owns no file"] };

// (the case, the state, the bar's line and its buttons' words, the button pressed, what it sends)
/** @type {[string, object, (string | null)[] | null, string?, [string, object]?][]} */
const rows = [
  ["nothing waits", {}, null],
  ["a moved map", { moved: true }, [moved, "Dismiss"], "Dismiss", ["map_moved_seen", {}]],
  ["a map found at the root", { personal: false, root_map: "found" }, [found, "Keep it Personal", "Share it"], "Keep it Personal", ["map_root_answer", { answer: "take" }]],
  ["one found while the team's default branch map shows", { personal: false, from: "default-branch", root_map: "found" }, [found, "Keep it Personal"]],
  ["a root map that differs", { root_map: "differs" }, [differs, "Use that one", "Keep mine"], "Use that one", ["map_root_answer", { answer: "take" }]],
  ["a root map that differs, left", { root_map: "differs" }, [differs, "Use that one", "Keep mine"], "Keep mine", ["map_root_answer", { answer: "leave" }]],
  ["a map on its way", { import: { state: "waiting", problems: [] } }, [waiting]],
  ["a map that fails the check", { import: gone }, [problems]],
  ["a team's map beside mine", { other_map: "team" }, [added, "Show it"], "Show it", ["map_show", { which: "team" }]],
  ["mine beside the team's", { personal: false, other_map: "mine" }, [teams, "Show mine"], "Show mine", ["map_show", { which: "mine" }]],
  // One bar at a time, in this order.
  ["moved before a root map", { moved: true, root_map: "differs", import: gone, other_map: "team" }, [moved, "Dismiss"]],
  ["a root map before an agent's", { root_map: "differs", import: gone, other_map: "team" }, [differs, "Use that one", "Keep mine"]],
  // An agent's map can wait for long, so its bar has the switch of the two maps too.
  ["an agent's before the team's map", { import: { state: "waiting", problems: [] }, other_map: "team" }, [waiting, "Show your team's map"], "Show your team's map", ["map_show", { which: "team" }]],
  ["an agent's before mine", { personal: false, import: { state: "waiting", problems: [] }, other_map: "mine" }, [waiting, "Show mine"], "Show mine", ["map_show", { which: "mine" }]],
  ["one with problems before the team's map", { import: gone, other_map: "team" }, [problems, "Show your team's map"], "Show your team's map", ["map_show", { which: "team" }]],
];

test("one bar says what waits, and its press sends the answer and reads the map again", async () => {
  for (const [name, given, expected, press, command] of rows) {
    project += 1;
    const path = `/w/row${project}`;
    calls.length = done.length = 0;
    draw(state({ project: path, ...given }));
    assert.deepEqual(shown(), expected, name);
    assert.equal(said.textContent, expected?.[0] ?? "", `${name}: said`);
    for (const each of buttons()) assert.ok(hintOf(each), `${name}: ${each.textContent || each.getAttribute("aria-label")} has a hint`);
    if (!press || !command) continue;
    button(press).click();
    await settle();
    assert.deepEqual(sent(), [[command[0], { project: path, ...command[1] }]], name);
    assert.deepEqual(done, [path], name);
  }
});

test("Share it opens the share dialog for the map at the root", async () => {
  answers.map_setup = () => new Promise(() => {});
  draw(state({ project: "/w/found", personal: false, root_map: "found" }));
  button("Share it").click();
  await settle();
  assert.equal(at("share-dialog").open, true);
  assert.deepEqual(sent(), [["map_setup", { project: "/w/found" }]]);
});

test("the problems show under their line, and Copy puts them on the clipboard with the file and the check", () => {
  draw(state({ main: "/w/main", import: gone }));
  assert.deepEqual(all(box).filter((node) => node.tag === "li").map((node) => node.textContent), gone.problems);
  buttons()[0].click();
  assert.ok(clipboard[0].endsWith("takes the map in by itself once your turn ends."), clipboard[0]);
  for (const words of ["/w/main", ".plotkeeper/system-map.json", "- a part has no path", "- app owns no file", "plotkeeper map check --map .plotkeeper/system-map.json"]) assert.ok(clipboard[0].includes(words), words);
  assert.deepEqual(sent(), [], "nothing is started again");
});

test("the switch on an agent's bar keeps the focus as the maps change places, and shows the map it now names", async () => {
  const at = state({ project: "/w/switched", import: { state: "waiting", problems: [] }, other_map: "team" });
  draw(at);
  const shown = button("Show your team's map");
  shown.focus();
  draw({ ...at, personal: false, other_map: "mine" });
  assert.equal(button("Show mine"), shown);
  assert.equal(document.activeElement, shown);
  shown.click();
  await settle();
  assert.deepEqual(sent(), [["map_show", { project: "/w/switched", which: "mine" }]]);
});

test("a bar on screen follows its answer: given here, given in another window, gone by itself, or refused", async () => {
  // (the case, the state before, the state after, the bar after)
  /** @type {[string, object, object, (string | null)[] | null][]} */
  const changes = [
    ["moved, dismissed elsewhere", { moved: true }, {}, null],
    ["found, taken elsewhere", { personal: false, root_map: "found" }, {}, null],
    ["differs, left elsewhere, the team's map behind it", { root_map: "differs", other_map: "team" }, { other_map: "team" }, [added, "Show it"]],
    ["waiting, then problems", { import: { state: "waiting", problems: [] } }, { import: gone }, [problems]],
    ["problems, then taken in", { import: gone }, {}, null],
    ["waiting, gone with its folder", { import: { state: "waiting", problems: [] } }, {}, null],
    ["the team's map taken away", { other_map: "team" }, {}, null],
    ["switched elsewhere", { other_map: "team" }, { personal: false, other_map: "mine" }, [teams, "Show mine"]],
  ];
  for (const [name, before, after, expected] of changes) {
    project += 1;
    const path = `/w/change${project}`;
    draw(state({ project: path, ...before }));
    draw(state({ project: path, ...after }));
    assert.deepEqual(shown(), expected, name);
    assert.equal(said.textContent, expected?.[0] ?? "", `${name}: said`);
  }
  // Refused while a First map or Update map is unfinished: the bar stays with the server's sentence, one press at a time.
  const refusal = "Finish or discard the unfinished Update map first";
  for (const [given, press] of /** @type {[object, string][]} */ ([[{ root_map: "differs" }, "Use that one"], [{ root_map: "differs" }, "Keep mine"], [{ other_map: "team" }, "Show it"]])) {
    project += 1;
    const path = `/w/refused${project}`;
    const now = state({ project: path, ...given });
    let refuse;
    answers.map_root_answer = answers.map_show = () => new Promise((_, reject) => {
      refuse = reject;
    });
    calls.length = done.length = 0;
    draw(now);
    const before = shown();
    button(press).click();
    button(press).click();
    assert.equal(button(press).getAttribute("aria-disabled"), "true", press);
    await settle();
    assert.equal(sent().length, 1, `${press}: one press on its way`);
    refuse(new Error(refusal));
    await settle();
    assert.deepEqual(shown(), before, press);
    assert.ok(box.textContent.includes(refusal), press);
    assert.ok(said.textContent.includes(refusal), `${press}: said`);
    assert.equal(button(press).getAttribute("aria-disabled"), null, press);
    assert.deepEqual(done, [], press);
    draw(state({ project: path, moved: true }));
    assert.ok(!box.textContent.includes(refusal), `${press}: another bar says nothing of it`);
  }
});

test("Copy writes the prompt at once, then makes the folder the agent writes in; a failure shows beside the button", async () => {
  const failure = "/w/app/.plotkeeper is a file: plotkeeper makes a folder of its own there, so move the file first";
  // (the case, the command's `update`, or null for a prompt that starts no import)
  /** @type {[string, boolean | null][]} */
  const cases = [["a scan's prompt", false], ["Update map on a Personal map", true], ["Update map on a Shared map", null]];
  for (const [name, update] of cases) {
    project += 1;
    const path = `/w/prompt${project}`;
    calls.length = clipboard.length = 0;
    let fail;
    answers.map_import_start = () => new Promise((_, reject) => {
      fail = reject;
    });
    const host = connect(new Live("div"));
    host.append(agentPrompt(path, `the prompt of ${name}`, update));
    all(host).find((node) => node.tag === "button").click();
    assert.deepEqual(clipboard, [`the prompt of ${name}`], `${name}: on the clipboard before any answer`);
    await settle();
    assert.deepEqual(sent(), update === null ? [] : [["map_import_start", { project: path, update }]], name);
    if (update === null) continue;
    fail(new Error(failure));
    await settle();
    assert.ok(host.textContent.includes(failure), name);
    assert.ok(agentPrompt(path, "drawn again", update).textContent.includes(failure), `${name}: a redraw keeps it`);
    answers.map_import_start = null;
    // It is of this prompt alone: the others of the project, one that makes no folder too, say nothing of it.
    const others = [true, false, null].filter((other) => other !== update).map((other) => agentPrompt(path, "another prompt", other));
    for (const other of others) assert.ok(!other.textContent.includes(failure), `${name}: under another prompt`);
    all(others.at(-1)).find((node) => node.tag === "button").click();
    await settle();
    assert.ok(!agentPrompt(path, "drawn again", update).textContent.includes(failure), `${name}: a press on another prompt clears it`);
    all(host).find((node) => node.tag === "button").click();
    await settle();
    assert.ok(!host.textContent.includes(failure), `${name}: the next press clears it`);
  }
});
