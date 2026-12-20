import { test } from "node:test";
import assert from "node:assert/strict";
import * as map from "../../dist/map-model.js";

const itemsNamed = (ids) => ids.map((id) => ({ id }));
const canvas = { w: 1480, h: 820 };

test("Organic layout is deterministic and keeps parts inside their own frame, clear of other plates", () => {
  const zones = [{ id: "open", parts: ["a", "b", "c"] }, { id: "closed", parts: ["d", "e"] }];
  const items = itemsNamed(["a", "b", "c", "d", "e", "loose"]);
  const links = [{ from: "a", to: "d" }, { from: "loose", to: "b" }];
  const open = new Set(["open"]);
  assert.equal(typeof map.organicLayout, "function", "map-model exports the organic layout");
  const layout = map.organicLayout(items, links, zones, open, canvas);
  assert.deepEqual(map.organicLayout(items, links, zones, open, canvas), layout);

  const { save, inside } = layout;
  assert.deepEqual(Object.keys(save).sort(), ["closed", "loose", "open"]);
  assert.deepEqual(Object.keys(inside.open), zones[0].parts);
  assert.deepEqual(Object.keys(inside.closed), zones[1].parts);
  assert.notEqual(inside.open.a.y, inside.open.b.y, "columns are staggered");
  assert.notEqual(inside.open.a.x, inside.open.c.x, "alternate rows are offset");
  const frame = map.frameSize(inside.open);
  const top = [
    { id: "open", ...save.open, ...frame },
    { id: "closed", ...save.closed, ...map.plateSize },
    { id: "loose", ...save.loose, ...map.plateSize },
  ];
  const parts = Object.entries(map.openSpots(save.open, inside.open))
    .map(([id, at]) => ({ id, ...at, ...map.plateSize }));
  for (const part of parts) {
    assert.ok(Math.abs(part.x - save.open.x) + part.w / 2 < frame.w / 2, part.id);
    assert.ok(Math.abs(part.y - save.open.y) + part.h / 2 < frame.h / 2, part.id);
  }
  for (const boxes of [top, parts]) {
    for (const [i, a] of boxes.entries()) for (const b of boxes.slice(i + 1)) {
      assert.ok(Math.abs(a.x - b.x) >= (a.w + b.w) / 2 || Math.abs(a.y - b.y) >= (a.h + b.h) / 2,
        `${a.id} overlaps ${b.id}`);
    }
  }

  // With the same pair, packing both as closed plates brings them closer.
  const closed = map.organicLayout(items, links, zones, new Set(), canvas).save;
  assert.ok(Math.hypot(closed.open.x - closed.closed.x, closed.open.y - closed.closed.y)
    < Math.hypot(save.open.x - save.closed.x, save.open.y - save.closed.y));
});

test("Organic layout chooses the largest whole-map scale for wide, laptop and half-screen canvases", () => {
  const parts = Array.from({ length: 16 }, (_, i) => `part-${i}`);
  const zones = [{ id: "zone", parts }];
  const cases = [
    { name: "wide", w: 1920, h: 820, columns: 4 },
    { name: "laptop", w: 1280, h: 850, columns: 3 },
    { name: "half-screen", w: 640, h: 850, columns: 2 },
  ];
  for (const { name, w, h, columns } of cases) {
    const { inside } = map.organicLayout(itemsNamed(parts), [], zones, new Set(["zone"]), { w, h });
    // Each first-row column starts further across. The next row starts back at the left.
    const rowLength = parts.findIndex((id, i) => i > 0 && inside.zone[id].x < inside.zone[parts[i - 1]].x);
    assert.equal(rowLength, columns, name);
  }
});

const linksBetween = (pairs) => pairs.map(([from, to], i) => ({ id: String(i), from, to }));

// Clip the line's x range to the box, then see whether the resulting y range
// intersects the box's y range. Use the drawn rim points as the segment ends.
function passesThrough(a, b, center, size) {
  const left = center.x - size.w / 2, right = center.x + size.w / 2;
  const top = center.y - size.h / 2, bottom = center.y + size.h / 2;
  if (a.x > b.x) [a, b] = [b, a];
  const start = Math.max(a.x, left), end = Math.min(b.x, right);
  if (start > end) return false;
  if (a.x === b.x) return Math.min(a.y, b.y) < bottom && Math.max(a.y, b.y) > top;
  const y = (x) => a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x);
  return Math.min(y(start), y(end)) < bottom && Math.max(y(start), y(end)) > top;
}

function longNamedMap(count) {
  const names = ["Workspace", "Session", "Repository", "Activity", "Settings"];
  const items = Array.from({ length: count }, (_, i) => ({
    id: `part-${i}`,
    name: `${names[i % names.length]} service ${i}: tracked state, history and metadata`.slice(0, 60).padEnd(60, "s"),
  }));
  const perZone = (count - 5) / names.length;
  const zones = names.map((id, i) => ({ id, parts: items.slice(i * perZone, (i + 1) * perZone).map(({ id }) => id) }));
  const links = linksBetween([
    ...zones.flatMap(({ parts }, i) => [
      ...parts.slice(1).map((part) => [part, parts[0]]),
      [items[count - 5 + i].id, parts[0]],
      [parts[0], zones[(i + 1) % zones.length].parts[0]],
    ]),
    [zones[0].parts[0], zones[2].parts[0]],
    [zones[0].parts[0], zones[3].parts[0]],
    [items[count - 5].id, zones[3].parts[0]],
    [items[count - 4].id, zones[2].parts[0]],
    [items[count - 3].id, zones[4].parts[0]],
  ]);
  return { items, links, zones };
}

test("Arrangement avoids lines through unrelated plates and frames", () => {
  const items = itemsNamed(["0", "1", "2", "3", "4", "5"]);
  const links = linksBetween([["0", "4"], ["0", "5"], ["1", "3"], ["1", "4"], ["2", "5"], ["3", "4"], ["4", "5"]]);
  const { save } = map.arrangement(items, links);
  assert.equal(map.crossings(save, links), 0);
  const a = map.rimPoint(save["0"], map.plateSize, save["4"]);
  const b = map.rimPoint(save["4"], map.plateSize, save["0"]);
  assert.equal(passesThrough(a, b, save["5"], map.plateSize), false, "Arrange clears plate 5 from line 0 → 4");

  // scripts/snap/journey.mjs makes twelve one-folder parts and one import.
  const journey = {
    name: "12-part journey",
    items: itemsNamed("amber birch cedar denim elm flint grove hazel indigo juniper kelp linen".split(" ")),
    links: linksBetween([["birch", "amber"]]),
    zones: [],
  };
  // The journey needs 12 px from its 12.5 px writing captions, after
  // the session list, chrome, scan bar and camera gutters take their room.
  for (const area of [{ w: 1164, h: 580 }, { w: 708, h: 530 }]) {
    const { save } = map.organicLayout(journey.items, journey.links, [], new Set(), area);
    const spots = Object.values(save);
    const span = axis => Math.max(...spots.map(p => p[axis])) - Math.min(...spots.map(p => p[axis]));
    const scale = Math.min(area.w / (span("x") + map.plateSize.w), area.h / (span("y") + map.plateSize.h));
    assert.ok(scale * 12.5 >= 12, `journey captions at ${area.w}: ${scale * 12.5}px`);
    for (const [i, a] of spots.entries()) for (const b of spots.slice(i + 1)) {
      assert.ok(Math.abs(a.x - b.x) >= map.plateSize.w || Math.abs(a.y - b.y) >= map.plateSize.h);
    }
  }
  const obstructed = [];
  const realistic = { name: "40 parts in five zones", ...longNamedMap(40) };
  for (const { name, items, links, zones } of [journey, realistic]) {
    const open = new Set(zones.map(({ id }) => id));
    const zoneOf = Object.fromEntries(zones.flatMap(({ id, parts }) => parts.map((part) => [part, id])));
    for (const area of [canvas, { w: 1024, h: 768 }]) {
      const { save, inside } = map.organicLayout(items, links, zones, open, area);
      const size = (id) => open.has(id) ? map.frameSize(inside[id]) : map.plateSize;
      for (const { from, to } of map.rolledLines(links, zoneOf)) {
        const a = map.rimPoint(save[from], size(from), save[to]);
        const b = map.rimPoint(save[to], size(to), save[from]);
        for (const [id, at] of Object.entries(save)) {
          if (id !== from && id !== to && passesThrough(a, b, at, size(id))) {
            obstructed.push(`${name}, ${area.w} × ${area.h}: ${from} → ${to} through ${id}`);
          }
        }
      }
    }
  }
  assert.deepEqual(obstructed, []);
});

test("The row packer gives the build and Arrange map the same layout of a map with actors", () => {
  // The scan lays out the parts alone and Ready places the actors beside
  // their links. Arrange map lays out parts and sized actors together.
  const parts = itemsNamed("amber birch cedar denim elm flint grove hazel indigo juniper kelp linen".split(" "));
  const actors = itemsNamed(["github", "browser"]);
  const links = linksBetween([["birch", "amber"], ["github", "cedar"], ["browser", "amber"]]);
  const sizes = { github: map.actorSize, browser: map.actorSize };
  for (const area of [{ w: 1164, h: 580 }, { w: 708, h: 530 }]) {
    const scan = map.organicLayout(parts, links, [], new Set(), area).save;
    // Rows in reading order: the first row is the first few parts.
    const row = parts.flatMap(({ id }) => (Math.abs(scan[id].y - scan.amber.y) <= 8 ? [id] : []));
    assert.ok(row.length > 1 && row.length < parts.length, "the scan packs rows");
    assert.deepEqual(row, parts.slice(0, row.length).map(({ id }) => id));
    const ready = map.placement([...parts, ...actors], links, scan, [], [], sizes).at;
    assert.deepEqual(map.organicLayout([...parts, ...actors], links, [], new Set(), area, sizes).save, ready, `${area.w} × ${area.h}`);
  }
});

test("Organic layout fits a 100-part map in under 200 ms", (t) => {
  const { items, links, zones } = longNamedMap(100);
  const open = new Set(zones.map(({ id }) => id));
  assert.equal(typeof map.organicLayout, "function", "map-model exports the organic layout");
  const start = performance.now();
  const { save, inside } = map.organicLayout(items, links, zones, open, canvas);
  const elapsed = performance.now() - start;
  t.diagnostic(`100-part layout: ${elapsed.toFixed(2)} ms`);
  assert.equal(Object.keys(save).length - zones.length + Object.values(inside).flatMap(Object.keys).length, 100);
  assert.ok(elapsed < 200, `${elapsed.toFixed(2)} ms exceeds the layout budget`);
});
