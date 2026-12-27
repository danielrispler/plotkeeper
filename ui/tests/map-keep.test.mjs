// The Keep it current card (spec #753, ticket #766), run on the `tsc` output: when it opens, and the two snippets it holds.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

// The server's setup texts (`map_setup`): a project on GitHub gets the workflow too, `/w/gitlab` none.
const file = (name, preview) => ({ file: name, exists: false, present: false, preview });
const line = "When you change files, update `system-map.json` and run `plotkeeper map check`, or `npx -y --fetch-retries=0 plotkeeper map check` if plotkeeper is not installed, until it passes. Never remove or loosen a law, or add a link, only to make it pass: say so in the PR instead.\n";
const workflow = "name: Map check\non: [pull_request]\njobs:\n  map:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v7\n        with:\n          fetch-depth: 0\n      - uses: actions/setup-node@v7\n        with:\n          node-version: 22\n      - run: npx -y plotkeeper map check\n";
/** @type {unknown[]} */
const sent = [];
tauri([], (command, args) => {
  if (command === "map_setup_agents") sent.push(args);
  return command.startsWith("map_setup") ? { map: { file: "system-map.json", exists: true }, pr_muted: null, tracked: true, agent: file("CLAUDE.md", line), ci: args.project === "/w/gitlab" ? null : file(".github/workflows/map-check.yml", workflow), github: args.project !== "/w/gitlab" } : null;
});
globalThis.document = fakeDocument({ body: new El("body") });
const { askKeep, drawKeep, startKeep } = await import("../../dist/map-keep.js");

const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
const page = () => ({ box: /** @type {any} */ (document.createElement("div")), button: /** @type {any} */ (document.createElement("button")) });
const project = "/w/app";

test("Set up your agents shows only while a map is drawn, and the card stays shut until it is asked for", () => {
  const { box, button } = page();
  drawKeep(box, button, project, false);
  assert.equal(button.hidden, true, "no map drawn, no button");
  assert.equal(box.hidden, true);
  drawKeep(box, button, project, true);
  assert.equal(button.hidden, false, "a map is drawn");
  assert.equal(box.hidden, true, "the card is not open unasked");
});

test("the menu action opens the card, and a second press shuts it", () => {
  const { box, button } = page();
  const redraw = () => drawKeep(box, button, project, true);
  startKeep(button, () => project, redraw);
  button.listeners.click();
  assert.equal(box.hidden, false);
  assert.equal(button.getAttribute("aria-expanded"), "true");
  button.listeners.click();
  assert.equal(box.hidden, true);
  assert.equal(button.getAttribute("aria-expanded"), "false");
});

test("A closed PR’s Write opens the card for its project, and a map drawn with no card asked for hides it", () => {
  const { box, button } = page();
  askKeep(project);
  drawKeep(box, button, project, true);
  assert.equal(box.hidden, false, "shown after Accept");
  drawKeep(box, button, "/w/other", true);
  assert.equal(box.hidden, true, "another project's card is not open");
  drawKeep(box, button, project, false);
  assert.equal(box.hidden, true, "no map drawn, no card");
});

test("the card holds the server's agent line and, with a GitHub origin, its Actions workflow, each with Copy, without the exclude note", async () => {
  // (the project, whether its map is Personal, the snippets the card shows, what it says of CI in place of the workflow)
  /** @type {[string, boolean, string[], string | null][]} */
  const rows = [
    ["/w/github", false, [line, workflow], null],
    ["/w/gitlab", false, [line], null],
    ["/w/github", true, [line], "CI can't see a map kept out of Git"],
    // CI is offered only on GitHub, so a Personal map elsewhere hears nothing of it.
    ["/w/gitlab", true, [line], null],
  ];
  for (const [asked, personal, shown, ci] of rows) {
    const { box, button } = page();
    askKeep(asked);
    drawKeep(box, button, asked, true, personal);
    assert.match(box.text, /Reading what to add/, asked);
    // The server answers, and the card draws again with its texts.
    await new Promise((done) => setTimeout(done, 0));
    const nodes = all(box);
    const snippets = nodes.filter((node) => node.tag === "pre").map((node) => node.text);
    assert.deepEqual(snippets, shown, asked);
    assert.equal(nodes.filter((node) => node.getAttribute("aria-label")?.startsWith("Copy")).length, shown.length, asked);
    assert.doesNotMatch(box.text, /\.git\/info\/exclude/, asked);
    const muted = nodes.find((node) => node.tag === "section" && node.text.startsWith("For CI") && !all(node).some((each) => each.tag === "pre"));
    assert.equal(muted?.text.slice("For CI".length) ?? null, ci, `${asked}, Personal ${personal}`);
  }
});

test("the card's one button sends both ticks, and no workflow where the card shows none", async () => {
  for (const [asked, ci] of /** @type {[string, boolean][]} */ ([["/w/github", true], ["/w/gitlab", false]])) {
    const { box, button } = page();
    askKeep(asked);
    drawKeep(box, button, asked, true);
    await new Promise((done) => setTimeout(done, 0));
    sent.length = 0;
    all(box).find((node) => node.tag === "button" && node.text.startsWith("Add agent line")).listeners.click();
    await new Promise((done) => setTimeout(done, 0));
    assert.deepEqual(sent, [{ project: asked, agent: true, ci }]);
  }
});
