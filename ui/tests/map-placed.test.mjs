// Placed for you (spec danielrispler/plotkeeper#1092, "Placement"; ticket #1100), run on the `tsc` output: the scan's placements as rows, the
// edits they make, the card's line, and the replay of the scan as it came, the placements, then the person's own edits. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

tauri([]);
globalThis.document = fakeDocument({ body: new El("body") });
const { placedEdits, placedLine, placedRows, restorePlacements, replayScan } = await import("../../dist/map-scan.js");

const files = (folder, n, ext = "ts") => Array.from({ length: n }, (_, i) => `${folder}f${i}.${ext}`);
const placement = (folder, list, place, reason, holds_parts = false) => ({ folder, files: list, place, reason, holds_parts, copy: false });

// skill-truce's shape (`system-map/tests/scan.rs`), at the walk's 51 loose files: bench/'s leftover beside its parts and plugins/ are new
// parts; the root's files, .claude-plugin/, .github/ and docs/ go off.
const skillTruce = [
  placement("", files("", 6, "md"), "off", "Config files at the root", true),
  placement(".claude-plugin/", files(".claude-plugin/", 2, "json"), "off", "No code"),
  placement(".github/", files(".github/", 3, "yml"), "off", "No code"),
  placement("bench/", files("bench/", 24), "new", "Code beside bench's parts, so its own part", true),
  placement("docs/", files("docs/", 6, "md"), "off", "No code"),
  placement("plugins/", files("plugins/truce/", 10), "new", "Code no part holds, so its own part"),
];

test("skill-truce's 51 loose files are placed as 2 new parts, no row left undecided, each by the edit its place needs", () => {
  const rows = placedRows(skillTruce);
  assert.equal(placedLine(rows), "51 loose files placed for you (2 new parts)");
  assert.deepEqual(rows.map((row) => row.choice), ["off", "off", "off", "new", "off", "new"]);
  assert.deepEqual(
    placedEdits(rows).map((/** @type {any} */ edit) => [edit.kind, edit.folder ?? edit.files?.length, edit.part]),
    [
      // The root and a folder holding parts are left off by their files: ignoring the folder would take its parts.
      ["off-files", 6, undefined],
      ["ignore-folder", ".claude-plugin/", undefined],
      ["ignore-folder", ".github/", undefined],
      ["home", 24, null],
      ["ignore-folder", "docs/", undefined],
      ["home", 10, null],
    ],
  );
});

test("the card's line and the edits follow each choice: a part chosen, a copy kept, and a single file", () => {
  /** @type {import("../types.js").Placement} */
  const copy = { folder: "vendor-copy/", files: [], place: "keep", reason: "May be a copy: leave it out if it is", holds_parts: true, copy: true };
  const tools = placement("tools/", ["tools/run.ts"], "new", "Code no part holds, so its own part");
  for (const [candidate, saved, expected] of /** @type {const} */ ([
    [copy, {}, "keep"],
    [copy, { "vendor-copy/": "off" }, "off"],
    [copy, { "vendor-copy/": "keep" }, "keep"],
    [{ ...copy, place: "off" }, { "vendor-copy/": "keep" }, "keep"],
  ])) {
    const rows = placedRows([tools, candidate]);
    assert.equal(restorePlacements(rows, saved, []), null);
    assert.equal(rows[1].choice, expected);
    const edits = expected === "off" ? [{ kind: "ignore", folder: "vendor-copy/", ignored: true }] : [];
    assert.equal(placedLine(rows), "1 loose file placed for you (1 new part)");
    assert.deepEqual(placedEdits(rows), [{ kind: "home", files: ["tools/run.ts"], part: null }, ...edits]);
    rows[0].choice = "lib";
    assert.equal(placedLine(rows), "1 loose file placed for you");
    assert.deepEqual(placedEdits(rows), [{ kind: "home", files: ["tools/run.ts"], part: "lib" }, ...edits]);
  }
  assert.equal(placedLine([]), null);
});

test("the scan and build show the week line only while areas have changed", async () => {
  const { paintScanWeek, scanWeekLine } = await import("../../dist/map-week.js");
  const body = document.createElement("div");
  const line = scanWeekLine();
  body.append(line);
  for (const [areas, words] of [[2, "Your project changed in 2 areas this week"], [0, ""], [1, "Your project changed in 1 area this week"]]) {
    paintScanWeek(body, { areas_changed: Number(areas), parts: {}, session_parts_changed: 0, commits_co_written: 0, start: null });
    assert.equal(line.hidden, !words);
    assert.equal(line.textContent, words);
  }
});

// A stand-in for the server's scan-edit command (`map_scan.rs`), enough of each edit for the replay: it keeps the parts' paths and the
// ignored, and refuses an edit that names a part that is not there, as the server does.
function server() {
  const sent = [];
  const apply = (map, edit) => {
    sent.push(edit);
    const doc = JSON.parse(map);
    const part = (id) => {
      const found = doc.parts.find((each) => each.id === id);
      if (!found) throw new Error(`no part ${id}`);
      return found;
    };
    switch (edit.kind) {
      case "home": {
        if (edit.part) part(edit.part).paths.push(...edit.files);
        else {
          const top = edit.files[0].split("/")[0];
          doc.parts.push({ id: top, name: top, paths: [...edit.files] });
        }
        break;
      }
      case "merge":
        part(edit.into).paths.push(...part(edit.part).paths);
        doc.parts = doc.parts.filter((each) => each.id !== edit.part);
        break;
      case "ignore-folder":
      case "ignore":
        doc.ignored.push(edit.folder);
        break;
      case "off-files":
        doc.ignored.push(...edit.files);
        break;
    }
    return { ...base, map: JSON.stringify(doc) };
  };
  // An answer later, as the command's is; a refusal rejects it.
  const send = (map, edit) => new Promise((resolve) => resolve(apply(map, edit)));
  return { sent, send };
}
/** @type {any} The scan as it came, with only what the replay reads. */
const base = {
  map: JSON.stringify({ parts: [{ id: "app", name: "App", paths: ["src/app/"] }, { id: "lib", name: "Lib", paths: ["src/lib/"] }], ignored: [] }),
  files: {},
  placements: [placement("docs/", ["docs/a.md"], "off", "No code"), placement("plugins/", ["plugins/x.ts", "plugins/y.ts"], "new", "Code no part holds, so its own part")],
};
const parts = (scan) => Object.fromEntries(JSON.parse(scan.map).parts.map((part) => [part.id, part.paths]));

test("a placement changed and then a merge done keep both after the redraw: the replay sends the placements, then the person's edits", async () => {
  const { sent, send } = server();
  const rows = placedRows(base.placements);
  let own = [];
  // plugins/ goes into App instead of its own part.
  rows[1].choice = "app";
  let { scan } = await replayScan(base, rows, own, send);
  // Then App is merged into Lib, as a plate's Merge into… does, on the skeleton as it stands.
  const merge = /** @type {const} */ ({ kind: "merge", part: "app", into: "lib" });
  scan = await send(scan.map, merge);
  own = [...own, merge];
  // docs/ then becomes its own part: the scan is replayed from the scan as it came.
  rows[0].choice = "new";
  sent.length = 0;
  const again = await replayScan(base, rows, own, send);
  assert.deepEqual(
    sent.map((edit) => edit.kind),
    ["home", "home", "merge"],
    "the placements, in order, then the merge",
  );
  assert.deepEqual(parts(again.scan), { lib: ["src/lib/", "src/app/", "plugins/x.ts", "plugins/y.ts"], docs: ["docs/a.md"] });
  assert.deepEqual([again.kept, again.failed], [[merge], null]);
});

test("an edit of the person's that no longer applies after a change is dropped, saying why, and the rest stands", async () => {
  const { send } = server();
  const rows = placedRows(base.placements);
  // The new part plugins/ became is merged into Lib; then plugins/ is put off the map, so there is no part to merge.
  const merge = /** @type {const} */ ({ kind: "merge", part: "plugins", into: "lib" });
  rows[1].choice = "off";
  const { scan, kept, failed } = await replayScan(base, rows, [merge], send);
  assert.deepEqual(kept, []);
  assert.equal(failed, "no part plugins");
  assert.deepEqual(JSON.parse(scan.map).ignored, ["docs/", "plugins/"]);
});
