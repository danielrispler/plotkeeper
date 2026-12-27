// The Place panel for files no part of the map owns, run on the `tsc` output. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

globalThis.document = fakeDocument({ body: new El("body") });
const calls = [];
tauri(calls);
const { drawNewFiles } = await import("../../dist/map-place.js");
Object.assign(globalThis.window, { dispatchEvent: () => true });

const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
const button = (box, words) => all(box).find((node) => node.tag === "button" && node.text.includes(words));
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

test("the rows opened for one of a project's maps close when the other shows, and Place them names the map they are for", async () => {
  const part = (id) => ({ id, name: id, caption: "c", purpose: "p", holds: [], tier: "core", paths: [`${id}/`] });
  const source = JSON.stringify({ version: 2, parts: [part("a"), part("b")], actors: [], links: [], ignored: [], laws: [] });
  const new_files = [{ folder: "new", files: ["new/x.rs"], place: "new", reason: "r", holds_parts: false, copy: false }];
  const chip = /** @type {any} */ (document.createElement("div"));
  const panel = /** @type {any} */ (document.createElement("div"));
  const draw = (personal) => drawNewFiles(chip, panel, /** @type {any} */ ({ project: "/w/both", status: "loaded", from: "checkout", source, new_files, personal }), true, () => {});
  draw(true);
  button(chip, "Place").click();
  draw(true);
  assert.equal(panel.hidden, false);
  draw(false);
  assert.equal(panel.hidden, true);
  button(chip, "Place").click();
  button(panel, "Place them").click();
  await settled();
  const [command, args] = calls.at(-1);
  assert.deepEqual([command, args.which], ["map_edit", "team"]);
});
