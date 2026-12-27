// The Map view's pure logic (spec danielrispler/plotkeeper#306, ticket #309): the map file as the window reads it, where parts
// are placed, the drag threshold, the link's rim points, the layered Esc, the part sheet and the left panel. `map.ts` draws and wires them. By concern
// (spec #548, Group 4), the camera is `map-camera.ts`, the PR brief's logic `map-brief-model.ts` and the part catch-up's `map-catch-up.ts`.

import { messageOf } from "./dom.js";
import { isObject } from "./settings.js";
import type { Ci, CommitFiles, DriftFlag, Fog, UnreadCommit, HistoricalMap, HistoryEntry, MapDiff, MapTag, MapState, MapWeek, Proof, MapDraft, MapScan, Runs, WhichMap } from "./types.js";

export type Tier = "core" | "interface" | "black-box";
export type Point = { x: number; y: number };
export type Size = { w: number; h: number };
export const points = (spots: Record<string, [number, number]> = {}) => Object.fromEntries(Object.entries(spots).map(([id, [x, y]]) => [id, { x, y }]));
export type Rect = { x0: number; y0: number; x1: number; y1: number };
// A part of a version 2 map (spec #473): a short purpose and the named things it holds, each with its key files. The server sends a
// version 1 map converted, so the page reads only these.
type Held = { name: string; text: string; paths?: string[] };
export type Part = { id: string; name: string; caption: string; purpose: string; holds: Held[]; tier: Tier; paths: string[]; zone?: string };
type Actor = { id: string; name: string };
/**
 * A link's kind (spec #473): `import`, a code dependency the check proves, or a run-time kind with a one-sentence reason. A version 1
 * map's links have none.
 */
export type LinkKind = "import" | "http" | "spawn" | "file";
export type MapLink = { id: string; from: string; to: string; kind?: LinkKind; reason?: string };
export type Law = { id: string; on: string; backing: "check" | "trust"; text: string };
export type Zone = { id: string; name: string; caption: string; purpose: string };
export type MapDoc = { ok: true; parts: Part[]; actors: Actor[]; links: MapLink[]; laws: Law[]; zones: Zone[] } | { ok: false; why: string };

/** The sizes the stylesheet draws, `--plate-w` and the rest of tokens.css; a test holds them equal. */
export const plateSize: Size = { w: 264, h: 76 };
export const actorSize: Size = { w: 120, h: 28 };
export type Sizes = Readonly<Record<string, Size>>;
/** Each item's dimensions in world units. Parts and closed zones use the default plate unless given a size. */
export const sizeOf = (sizes: Sizes, id: string): Size => own(sizes, id) ?? plateSize;
/** How far the pointer moves before a press on a plate becomes a drag, so a click never nudges it. */
export const dragThreshold = 6;
/**
 * The layers Esc peels, first to last (user story 5, spec #334 and spec #380): an overlay over the map (a micro-world, #399, then the pre-flight,
 * #394; spec #378, "Layers and keys"), the patch review (#398), the list of a part's agents (`badges`, #562), a drawer, a brief's "not confirmed" popover (#491), a PR brief (closing it keeps its step), a scrubbed past commit (back to now), Timeline mode (#1087, left as a scrub is), a part's sheet, the left panel (#385), then the expanded tray. The
 * tickets that add them register a `Layer` under its name in `map.ts`; the Map view itself is left only when none is open.
 */
export const layerOrder = ["micro-world", "pre-flight", "patch-review", "badges", "drawer", "popover", "brief", "scrubbed", "timeline", "sheet", "panel", "tray"] as const;
export type LayerName = (typeof layerOrder)[number];
/**
 * A layer Esc peels; `holdsFocus`: the keyboard's focus is inside it, which Esc closes first (spec #1035, Q14). A layer without one has no
 * box of its own the focus could be in: it lives in or comes from one that has (the brief's popover, Timeline mode from the panel, a scrub from
 * the sheet), so the focus never passes it over.
 */
export type Layer = { open: () => boolean; close: () => void; holdsFocus?: () => boolean };

const tiers: Tier[] = ["core", "interface", "black-box"];
// The map file's lists, each entry checked for the fields that name it and tie it to the rest; the server read the file leniently, so
// the other fields are as the map's version writes them. A list that is missing or holds anything else is a broken map.
const named = (value: unknown, fields: string[]): value is Record<string, string> => isObject(value) && fields.every((field) => typeof value[field] === "string");
const isPart = (value: unknown): value is Part => named(value, ["id", "name"]);
const isActor = (value: unknown): value is Actor => named(value, ["id", "name"]);
const isLink = (value: unknown): value is MapLink => named(value, ["id", "from", "to"]);
const isLaw = (value: unknown): value is Law => named(value, ["id", "on"]);
const isZone = (value: unknown): value is Zone => named(value, ["id", "name"]);
const listOf = <T>(value: unknown, is: (entry: unknown) => entry is T): T[] | null => (Array.isArray(value) && value.every(is) ? value : null);

/** The map file's text as the window draws it. The server already read it leniently, so an unknown field is ignored here too. */
export function parseMap(text: string): MapDoc {
  let file: unknown;
  try {
    file = JSON.parse(text);
  } catch (e) {
    return { ok: false, why: messageOf(e) };
  }
  if (!isObject(file)) return { ok: false, why: "the map is not a JSON object" };
  const [parts, actors, links, laws] = [listOf(file.parts, isPart), listOf(file.actors, isActor), listOf(file.links, isLink), listOf(file.laws, isLaw)];
  if (!parts || !actors || !links || !laws) return { ok: false, why: "the map lacks its parts, actors, links or laws" };
  // Zones (spec #834) are optional: a map without the list, or one the check would refuse, draws no zones rather than breaking.
  const zones = Array.isArray(file.zones) ? file.zones.filter(isZone) : [];
  return { ok: true, parts, actors, links, laws, zones };
}

/**
 * Each part's zone, by the zone's id (spec #834): a part's `zone` counts only when the map's `zones` list holds it, so a version 2 map whose
 * parts carry a free-text `zone` and no list (the chery maps) groups nothing.
 */
export const zoneOf = (doc: { parts: Pick<Part, "id" | "zone">[]; zones: Pick<Zone, "id">[] }): Record<string, string> => {
  const ids = new Set(doc.zones.map((zone) => zone.id));
  // No prototype, so a part id such as `constructor` is never found through `Object.prototype` by a reader's `in` or `[]`.
  const lookup: Record<string, string> = Object.create(null);
  for (const part of doc.parts) if (part.zone !== undefined && ids.has(part.zone)) lookup[part.id] = part.zone;
  return lookup;
};

/**
 * The value `record` holds under its own `key`, none for no record: never one of `Object.prototype`'s members, for a key such as
 * `constructor`. Every read keyed by a part or zone id from the server's JSON goes through it (#917).
 */
export const own = <T>(record: Readonly<Record<string, T>> | null | undefined, key: string): T | undefined => (record && Object.hasOwn(record, key) ? record[key] : undefined);

/** Sets `record`'s own `key` to `value`: never `Object.prototype`'s setter, for a key such as `__proto__`. */
export const put = <T>(record: Record<string, T>, key: string, value: T) => Object.defineProperty(record, key, { value, enumerable: true, writable: true, configurable: true });

/** Sets each of `spots` on `record` as its own key, as `put` does: `Object.assign` would set `record`'s prototype for a `__proto__` key. */
export const putAll = <T>(record: Record<string, T>, spots: Record<string, T>) => {
  for (const [key, value] of Object.entries(spots)) put(record, key, value);
};

/** Daniel's tier for a part beats the map's own; a choice that is no tier is ignored. */
export const effectiveTier = (part: Part, chosen: Record<string, string>): Tier => {
  const mine = own(chosen, part.id) as Tier | undefined;
  return mine && tiers.includes(mine) ? mine : part.tier;
};

/** The head uses the server's mist recommendation when its part is drawn (a pending edit can remove it), else the week's starting part. */
export function startWith(parts: readonly Part[], week: MapWeek["start"] | undefined, next: MapState["next"]) {
  const drawn = (id: string) => parts.find((part) => part.id === id);
  const misted = next && drawn(next.part);
  if (next && misted) return { part: misted, label: `Start with ${misted.name}: ${next.why}` };
  const part = week && drawn(week.part);
  if (!week || !part) return undefined;
  // The server offers no part with neither (`week.rs`), so a reason always remains.
  const why = [week.lines ? "most of this week's changes" : "", week.dependents ? `${counted(week.dependents, "part depends", "parts depend")} on it` : ""];
  return { part, label: `Start with ${part.name}: ${why.filter(Boolean).join(", and ")}` };
}

// The gap kept between top-level items (spec #834, "Geometry": 52 px, tuned on the prototype), and where the world starts placing.
const gap = 52;
const start: Point = { x: 640, y: 360 };
const directions: Point[] = [0, 90, 180, 270, 45, 135, 225, 315].map((degrees) => ({ x: Math.cos((degrees * Math.PI) / 180), y: Math.sin((degrees * Math.PI) / 180) }));

/**
 * Where each item without a saved position goes, once: never an item already placed. An item is put near what it links to, else near
 * the others of its `zone`, else near the middle of the plates there are, on the nearest spot clear of every item by `gap`, each item
 * taking its box in `sizes` (a zone's reserved rectangle), else a plate's. The one with the most placed neighbours goes first, so a map
 * grows outwards from what is placed; ties go in the map's order. Pure, so the same map and positions always give the same places.
 */
export function autoPlace(items: { id: string; zone?: string }[], links: { from: string; to: string }[], placed: Record<string, Point>, sizes: Record<string, Size> = {}): Record<string, Point> {
  // Read by own key only, and `all` has no prototype, so an item id such as `constructor` or `__proto__` is placed like any other.
  const all: Record<string, Point> = Object.assign(Object.create(null), placed);
  const added: Record<string, Point> = {};
  const box = (id: string) => sizeOf(sizes, id);
  let waiting = items.filter((item) => !Object.hasOwn(placed, item.id));
  const neighbours = (id: string) => links.flatMap((link) => (link.from === id ? [link.to] : link.to === id ? [link.from] : [])).filter((other) => other in all);
  const mean = (points: Point[]): Point => ({ x: points.reduce((s, p) => s + p.x, 0) / points.length, y: points.reduce((s, p) => s + p.y, 0) / points.length });
  while (waiting.length) {
    const item = waiting.reduce((best, next) => (neighbours(next.id).length > neighbours(best.id).length ? next : best));
    waiting = waiting.filter((other) => other !== item);
    const near = neighbours(item.id);
    const zoned = items.filter((other) => other.zone !== undefined && other.zone === item.zone && other.id in all && other.id !== item.id).map((other) => other.id);
    const anchors = [...near, ...zoned].flatMap((id) => all[id] ?? []);
    const where = anchors.length ? mean(anchors) : Object.keys(all).length ? mean(Object.values(all)) : start;
    const size = box(item.id);
    const free = (at: Point) =>
      Object.entries(all).every(([id, other]) => Math.abs(other.x - at.x) >= (box(id).w + size.w) / 2 + gap || Math.abs(other.y - at.y) >= (box(id).h + size.h) / 2 + gap);
    let spot: Point | null = null;
    for (let ring = 0; spot === null; ring++) {
      const around = ring === 0 ? [{ x: 0, y: 0 }] : directions.map((d) => ({ x: d.x * ring * (plateSize.w + gap), y: d.y * ring * (plateSize.h + gap) }));
      for (const offset of around) {
        const at = { x: Math.round(where.x + offset.x), y: Math.round(where.y + offset.y) };
        if (free(at)) {
          spot = at;
          break;
        }
      }
    }
    all[item.id] = spot;
    put(added, item.id, spot);
  }
  return added;
}

// A zone's open frame (spec #834, "Geometry"): its parts 32 px apart across and 40 px down, inside its padding and under its header.
const zoneSpacing = { across: 32, down: 40, pad: 28, head: 48 };

/**
 * A zone's parts on its grid, before any is moved inside it: each part's centre relative to the open frame's corner, as many columns as
 * the square root of the count, two at least, in the order given.
 */
export function zoneGrid(parts: string[], sizes: Sizes = {}, columns = Math.max(2, Math.ceil(Math.sqrt(parts.length)))): Record<string, Point> {
  const { across, down, pad, head } = zoneSpacing;
  const w = Math.max(plateSize.w, ...parts.map((id) => sizeOf(sizes, id).w));
  const h = Math.max(plateSize.h, ...parts.map((id) => sizeOf(sizes, id).h));
  return Object.fromEntries(parts.map((id, i) => [id, {
    x: pad + (i % columns) * (w + across) + w / 2,
    y: head + Math.floor(i / columns) * (h + down) + h / 2,
  }]));
}

/** The size of a zone's open frame, from its parts' centres in it (`zoneGrid`): reaching its farthest part, then its padding. */
export function frameSize(inside: Record<string, Point>, sizes: Sizes = {}): Size {
  const { pad, head } = zoneSpacing;
  const spots = Object.entries(inside);
  return {
    w: Math.max(pad + plateSize.w, ...spots.map(([id, at]) => at.x + sizeOf(sizes, id).w / 2)) + pad,
    h: Math.max(head + plateSize.h, ...spots.map(([id, at]) => at.y + sizeOf(sizes, id).h / 2)) + pad,
  };
}

/**
 * Each part's spot inside its zone's open frame (spec #834, "Positions"), relative to the frame's corner: the spot `kept` for it, else the
 * first slot of the zone's grid (`zoneGrid`) that no spot already taken overlaps, in the order given; `added` holds the spots placed here.
 */
export function insideSpots(parts: string[], kept: Record<string, Point> = {}, sizes: Sizes = {}): { at: Record<string, Point>; added: Record<string, Point> } {
  const at: Record<string, Point> = Object.fromEntries(parts.flatMap((id) => {
    const spot = own(kept, id);
    return spot ? [[id, spot]] : [];
  }));
  const added: Record<string, Point> = {};
  const grid = zoneGrid(parts, sizes);
  const slots = parts.flatMap((id) => grid[id] ?? []);
  for (const id of parts.filter((part) => !Object.hasOwn(at, part))) {
    const size = sizeOf(sizes, id);
    const occupied = Object.entries(at);
    const free = (slot: Point) => occupied.every(([other, p]) => Math.abs(p.x - slot.x) >= (size.w + sizeOf(sizes, other).w) / 2 || Math.abs(p.y - slot.y) >= (size.h + sizeOf(sizes, other).h) / 2);
    const slot = slots.find(free) ?? { x: zoneSpacing.pad + size.w / 2, y: Math.max(...occupied.map(([other, p]) => p.y + sizeOf(sizes, other).h / 2)) + zoneSpacing.down + size.h / 2 };
    put(at, id, slot);
    put(added, id, slot);
  }
  return { at, added };
}

// The top left corner of a zone's open frame, centred on the zone's `spot` and sized by its parts' spots `inside`.
function frameCorner(spot: Point, inside: Record<string, Point>, sizes: Sizes): Point {
  const size = frameSize(inside, sizes);
  return { x: spot.x - size.w / 2, y: spot.y - size.h / 2 };
}

/** An open zone's parts in the world: its frame is centred on the zone's `spot`, and each part sits at the frame's corner plus its spot `inside`. */
export function openSpots(spot: Point, inside: Record<string, Point>, sizes: Sizes = {}): Record<string, Point> {
  const corner = frameCorner(spot, inside, sizes);
  return Object.fromEntries(Object.entries(inside).map(([id, at]) => [id, { x: corner.x + at.x, y: corner.y + at.y }]));
}

/**
 * Each of `zones` that has a spot in `at` opened there: its parts, from `inside`, set at their spots in its frame, each its own key, so a
 * part id such as `__proto__` never sets `at`'s prototype (#917).
 */
export function openAt(at: Record<string, Point>, zones: Iterable<string>, inside: Record<string, Record<string, Point>>, sizes: Sizes = {}) {
  for (const zone of zones) {
    const spot = own(at, zone);
    if (spot) putAll(at, openSpots(spot, own(inside, zone) ?? {}, sizes));
  }
}

/**
 * A part of an open zone dragged to `to`, its centre in the world (spec #834, "Positions"): its spot inside the frame is held at the
 * frame's left and top, so it never leaves the zone, and past the right or bottom edge the frame grows. The frame's corner stays still,
 * so the zone's `spot`, its centre, moves by half the growth.
 */
export function arrangeInside(spot: Point, inside: Record<string, Point>, part: string, to: Point, sizes: Sizes = {}, selected: readonly string[] = [part]): { spot: Point; inside: Record<string, Point> } {
  const { pad, head } = zoneSpacing;
  const corner = frameCorner(spot, inside, sizes);
  const origin = own(inside, part);
  if (!origin) return { spot, inside };
  const parts = selected.flatMap((id) => {
    const at = own(inside, id);
    return at ? [{ id, at }] : [];
  });
  let dx = to.x - corner.x - origin.x, dy = to.y - corner.y - origin.y;
  for (const { id, at } of parts) {
    const size = sizeOf(sizes, id);
    dx = Math.max(dx, pad + size.w / 2 - at.x);
    dy = Math.max(dy, head + size.h / 2 - at.y);
  }
  const moved = { ...inside };
  for (const { id, at } of parts) put(moved, id, { x: at.x + dx, y: at.y + dy });
  const grown = frameSize(moved, sizes);
  return { spot: { x: corner.x + grown.w / 2, y: corner.y + grown.h / 2 }, inside: moved };
}

/**
 * `part` of an open zone resized from `before` to `after`, its centre moved by `shift`: the frame is rebased around its parts, and the
 * others keep their place in the world.
 */
export function resizeInside(spot: Point, inside: Record<string, Point>, part: string, shift: Point, before: Sizes, after: Sizes) {
  const corner = frameCorner(spot, inside, before);
  const spots = Object.entries(inside).map(([id, at]) => [id, id === part ? { x: at.x + shift.x, y: at.y + shift.y } : at] as const);
  const dx = Math.max(0, ...spots.map(([id, at]) => zoneSpacing.pad + sizeOf(after, id).w / 2 - at.x));
  const dy = Math.max(0, ...spots.map(([id, at]) => zoneSpacing.head + sizeOf(after, id).h / 2 - at.y));
  const rebased = Object.fromEntries(spots.map(([id, at]) => [id, { x: at.x + dx, y: at.y + dy }]));
  const size = frameSize(rebased, after);
  return { spot: { x: corner.x - dx + size.w / 2, y: corner.y - dy + size.h / 2 }, inside: rebased };
}

/** A box by its centre and its size. */
export type Box = Point & Size;
/**
 * The moves an opening or a fold plays (spec #834, "Animation"), each a drawn node's box flown from and to: opening flies the frame and each
 * part out of the closed plate's box; folding flies the plate in from the frame's.
 */
export function flights(zone: string, spot: Point, inside: Record<string, Point>, opening: boolean, sizes: Sizes = {}): { id: string; from: Box; to: Box }[] {
  const plate = { ...spot, ...sizeOf(sizes, zone) };
  const frame = { ...spot, ...frameSize(inside, sizes) };
  if (!opening) return [{ id: zone, from: frame, to: plate }];
  return [{ id: zone, from: plate, to: frame }, ...Object.entries(openSpots(spot, inside, sizes)).map(([id, at]) => ({ id, from: plate, to: { ...at, ...sizeOf(sizes, id) } }))];
}

/**
 * A press on a plate that may become a drag: the pointer where it began, the plate's centre then, and whether the pointer has
 * moved the threshold's distance yet.
 */
export type Drag = { id: string; from: Point; origin: Point; moved: boolean };
export const dragStart = (id: string, from: Point, origin: Point): Drag => ({ id, from, origin, moved: false });

/**
 * The pointer at `at`: where the plate goes, null while the press is still a click. Once past the threshold the plate follows the
 * pointer exactly, even back over the start.
 */
export function dragMove(drag: Drag, at: Point): { drag: Drag; to: Point | null } {
  const moved = drag.moved || Math.hypot(at.x - drag.from.x, at.y - drag.from.y) >= dragThreshold;
  return { drag: { ...drag, moved }, to: moved ? { x: drag.origin.x + at.x - drag.from.x, y: drag.origin.y + at.y - drag.from.y } : null };
}

/**
 * Where the line from the centre of a box of `size` towards `toward` leaves the box: a link runs rim to rim. The centre itself
 * when `toward` is on it.
 */
export function rimPoint(center: Point, size: Size, toward: Point): Point {
  const [dx, dy] = [toward.x - center.x, toward.y - center.y];
  if (dx === 0 && dy === 0) return center;
  const reach = Math.min(dx === 0 ? Infinity : size.w / 2 / Math.abs(dx), dy === 0 ? Infinity : size.h / 2 / Math.abs(dy));
  return { x: center.x + dx * reach, y: center.y + dy * reach };
}

/** A project switch: closes the layers that belong to the project shown, whatever the next one draws, since it may have no map to draw. */
export function switchProject(layers: Partial<Record<LayerName, Layer>>) {
  for (const name of ["micro-world", "pre-flight", "patch-review", "badges", "popover", "brief", "tray"] as const) if (layers[name]?.open()) layers[name].close();
}

/**
 * Esc: closes the open layer that holds the focus, else the first layer that is open, in `layerOrder`, and says which; null when none was:
 * on the bare map Esc does nothing, since the map is the page's base (#386). An overlay opened from the keyboard takes the focus (spec
 * #1035), so Esc follows Daniel's attention; one opened by a click leaves it, and the order decides. The focus passes over open layers
 * that could hold it, never one that cannot (no `holdsFocus`): that one, earlier in the order, still closes first.
 */
export function escapeMap(layers: Partial<Record<LayerName, Layer>>): LayerName | null {
  const focused = layerOrder.find((name) => layers[name]?.open() && layers[name].holdsFocus?.());
  const name = layerOrder.find((name) => layers[name]?.open() && (!focused || name === focused || !layers[name].holdsFocus));
  if (!name) return null;
  layers[name]?.close();
  return name;
}

// What a copied prompt says of the check: the installed command first, since `npx` needs the network, which a sandbox may refuse (#1671).
const checkWith = (command: string) =>
  `run \`plotkeeper ${command}\`, or \`npx -y --fetch-retries=0 plotkeeper ${command}\` if plotkeeper is not installed, and fix what it reports until it passes. ` +
  "If neither can run in your sandbox, say so and ask the user to run it.";

/** Where the user's own agent writes its map, from the main checkout's root (`server/src/map_import.rs`), and the check of that file. */
export const agentMapFile = ".plotkeeper/system-map.json";
export const checkAgentMap = checkWith(`map check --map ${agentMapFile}`);

// The file is in the main checkout alone, so a prompt gives its path: an agent can be at work in a linked worktree.
const agentPlace = (main: string) =>
  `\`${agentMapFile}\` in this repository's main checkout, \`${main}\`. Work in that folder, also when your session is in a linked worktree: every path here starts there.`;
export const takenIn = "plotkeeper takes the map in by itself once your turn ends.";

/** The first prompt of "Draft a map", for a project with no `system-map.json` on its default branch, whose main checkout is `main`. */
export const draftPrompt = (main: string) =>
  `Draft ${agentPlace(main)} Write it in plain words: its parts, each with the files it owns, a purpose of one or two sentences ` +
  "and the named things it holds (each with one sentence and its key files), the outside actors, the links between them, " +
  "and the files that belong to no part on purpose. " +
  `Then ${checkAgentMap} Add the extractors its \`note:\` lines suggest to \`extractors\`. ${takenIn}`;

// The scan screen (#753, "The free scan"; ticket #760): its words, worked out from the scan the server sends (`MapScan`).

// "A, B and C".
const listed = (names: string[]) => (names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);

// Languages whose code has no imports to draw links from: they never trigger the languages line.
const noImports = new Set(["HTML", "CSS", "SQL", "Shell", "Protobuf"]);

/** The languages line beside Explain my map: the unread languages that have imports, which get parts but no links; null when there are none. */
export function languagesLine(unread: string[]): string | null {
  const named = unread.filter((language) => !noImports.has(language));
  return named.length ? `${listed(named)}: parts only, no links yet.` : null;
}

/** What the scan saw in place of code, its folders and extensions in backticks: the first two folders, and how many more; null with none. */
export function unrecognisedLine(seen: MapScan["unrecognised"]): string | null {
  if (!seen.length) return null;
  const named = seen.slice(0, 2).map(({ folder, extension, count }) => `${folder ? `\`${folder}\`` : "the root"} holds ${count} \`.${extension}\` ${count === 1 ? "file" : "files"}`);
  const more = seen.length - named.length;
  if (more) named.push(more === 1 ? "1 more folder holds others" : `${more} more folders hold others`);
  return `The scan found no code it recognises: ${listed(named)}`;
}

/**
 * The shortest and longest a build of `parts` parts is said to take, in ms: its estimate over and times 1.5. The estimate is a pace times the
 * parts and a start worth 2.5 more: this machine's pace (`ms_per_part`, for which `Costs::first_map` in `server/src/runner.rs` counts the start
 * as 2.5 parts too), else 4 s, so 10 s and 4 s a part.
 */
export function buildRange(parts: number, msPerPart?: number | null): [number, number] {
  const estimate = (parts + 2.5) * (msPerPart || 4000);
  return [estimate / 1.5, estimate * 1.5];
}

/** A build's range in words: the upper end rounds up, since a build that runs late is worse than one that ends early. */
export function buildTime(parts: number, msPerPart?: number | null): string {
  const [least, most] = buildRange(parts, msPerPart).map((ms) => ms / 1000) as [number, number];
  const upper = Math.ceil(most / 10) * 10;
  const [high, highUnit] = upper < 60 ? [upper, "s"] : [Math.ceil(most / 60), "min"];
  // From 45 s up the upper end is always in minutes, being 2.25 times this one.
  const [low, lowUnit] = least < 45 ? [Math.max(10, Math.round(least / 10) * 10), "s"] : [Math.round(least / 60), "min"];
  if (lowUnit !== highUnit) return `about ${low} ${lowUnit}–${high} ${highUnit}`;
  return `about ${low === high ? low : `${low}–${high}`} ${highUnit}`;
}

/** Format a whole duration for past PR stories. */
export function draftTime(expectedMs?: number | null): string {
  const seconds = (expectedMs || 60000) / 1000;
  return seconds < 60 ? `about ${Math.max(1, Math.round(seconds / 5)) * 5} s` : `about ${Math.round(seconds / 60)} min`;
}

/** One row of the scan's loose list: a folder's own files, or a parent row (#790) over the rows below it, which holds no files to give. */
// The files a reader could read: a folder holding none of them is suggested to leave out of the map.
// The scan's list (`system-map/src/scan.rs`, `is_code`), hidden folders left out as it leaves them.
const codeFile = /\.(ts|tsx|js|jsx|mjs|cjs|go|py|rs|dart|java|kt|php|cs|rb|swift|c|h|cpp|cc|hpp|cxx|c\+\+|hh|hxx|h\+\+|inl|ipp|tcc|sql|sh|proto|html|css|vue|svelte|scala|ex|exs|erl|hrl|lua|zig|hs|ml|mli|clj|cljs|cljc|fs|fsi|fsx|groovy|pl|pm|r|R|jl|nim|cr|gleam|elm|m|mm|vb|ps1|psm1|sol|astro|mts|cts)$/;
const isCode = (file: string) => codeFile.test(file) && !file.split("/").slice(0, -1).some((folder) => folder.startsWith("."));

export type LooseArea = { folder: string; label: string; files: string[]; code: number; muted: string | null; leave: boolean };

/**
 * The loose files or tests of a scan as the scan screen's Adjust drawer offers them: one row a top-level folder (the root's own files are
 * one row), how many of its files are code, why leaving it out is muted, or null (the root, and a folder holding a path of one of `parts`,
 * whose files `ignored` would take: `map_scan.rs` refuses it), and whether it is suggested to leave out: a folder with no code that may be.
 */
export function looseAreas(files: string[], parts: { name: string; paths: string[] }[] = []): LooseArea[] {
  const byFolder = new Map<string, string[]>();
  for (const file of files) {
    const cut = file.indexOf("/") + 1;
    const folder = file.slice(0, cut);
    byFolder.set(folder, [...(byFolder.get(folder) ?? []), file]);
  }
  return [...byFolder.keys()].sort().map((folder) => {
    const list = (byFolder.get(folder) ?? []).sort();
    const held = parts.filter((part) => part.paths.some((path) => path.startsWith(folder))).map((part) => part.name);
    const muted = !folder ? "Leaving out the root would leave out the whole repository" : held.length ? `Leaving out ${folder} would leave out the files of ${listed(held)}` : null;
    const code = list.filter(isCode).length;
    return { folder, label: folder ? folder.slice(0, -1) : "Root files", files: list, code, muted, leave: !muted && code === 0 };
  });
}

/** The folders Ignore left out of a scan's loose rows (#753): the skeleton's `ignored` that are not the copies the scan asks about, sorted. */
export function ignoredFolders(scan: { map: string; ignore_candidates: { path: string }[] }): string[] {
  const ignored: unknown = (JSON.parse(scan.map) as { ignored?: unknown }).ignored;
  const candidates = new Set(scan.ignore_candidates.map((candidate) => candidate.path));
  return (Array.isArray(ignored) ? ignored : []).filter((path): path is string => typeof path === "string" && !candidates.has(path)).sort();
}

/**
 * The copy-prompt for the user's own agent (#753, story 13): the skeleton, the file to write and the check to pass, so the agent fills the
 * words; a skeleton with zones (Split, spec #855) asks for each zone's caption and purpose too, written from its parts.
 */
export function scanPrompt(skeleton: string, main: string): string {
  const file = JSON.parse(skeleton) as { zones?: unknown };
  const zoned = Array.isArray(file.zones) && file.zones.length > 0;
  return (
    `Write ${agentPlace(main)} Start from the skeleton below, which plotkeeper's free scan ` +
    `proposed from the folders and build manifests. Keep its parts, ${zoned ? "zones, " : ""}paths and import links unless the check asks otherwise. For each part, ` +
    "read its files and write a name, a caption of a few words and a purpose of one or two sentences, saying only what the code shows. " +
    (zoned ? "For each zone, write a caption of a few words and a purpose of one or two sentences from its parts' names and purposes, once theirs are written. " : "") +
    `Then ${checkAgentMap} ${takenIn}\n\n` +
    JSON.stringify(file, null, 2)
  );
}

/**
 * Whether the map on screen gets thin mist only, so its Interface-only parts show none: a Personal map, and a team's map beside one, since
 * the reads behind the thicker mist are the Personal map's (#1747).
 */
export const thinOnly = (state: Pick<MapState, "personal" | "other_map">): boolean => state.personal || state.other_map === "mine";

// The part sheet (ticket #310) as data: what `map-sheet.ts` draws for one part.
const tierLabel: Record<Tier, string> = { core: "Core", interface: "Interface-only", "black-box": "Black box" };
export type Sheet = {
  name: string;
  caption: string;
  purpose: string;
  // Each held item with its key files, its `paths` as written; an item without paths shows none.
  holds: { name: string; text: string; files: string[] }[];
  tier: Tier;
  // The three tiers in a fixed order, the effective one pressed. Never a hint to lower one.
  tiers: { tier: Tier; label: string; pressed: boolean }[];
  laws: { id: string; text: string; backing: Law["backing"]; label: string }[];
  fogLine: string;
  // Mark as caught up shows only while the part shows fog.
  canClear: boolean;
};
export function sheetOf(part: Part, laws: Law[], tier: Tier, fog: Fog | undefined): Sheet {
  const fogLine = fog === "thick"
    ? "Its laws, links or flows changed since you last looked"
    : fog === "thin"
      ? "Files in this part changed since you last looked"
      : tier === "black-box"
        ? "A black box part never shows changes"
        : tier === "interface"
          ? "Shows only when its laws, links or flows change"
          : "Clear: nothing has changed since you last looked";
  return {
    name: part.name,
    caption: part.caption,
    purpose: part.purpose,
    holds: (part.holds ?? []).map((item) => ({ name: item.name, text: item.text, files: item.paths ?? [] })),
    tier,
    tiers: tiers.map((each) => ({ tier: each, label: tierLabel[each], pressed: each === tier })),
    laws: laws.filter((law) => law.on === part.id).map((law) => ({ id: law.id, text: law.text, backing: law.backing, label: law.backing === "check" ? "Backed by a check" : "On trust" })),
    fogLine,
    canClear: fog !== undefined,
  };
}

/** One unread change, identified by its PR or short commit, with the catch-up's law named first when it changed. */
export function fogSource(entry: UnreadCommit, stepLaw?: string): string {
  const law = `law ${stepLaw}`;
  const why = stepLaw && entry.why.includes(law) ? ["the Must stay true law", ...entry.why.filter((item) => item !== law)] : entry.why;
  const from = entry.pr === null ? entry.commit.slice(0, 7) : `#${entry.pr}`;
  return [`${entry.strength === "thick" ? "Thick change" : "Change"}: ${from}`, ...(why.length ? [why.join(", ")] : [])].join(" · ");
}

/**
 * The sheet's "Talks to" (spec #473): each link at either end of `part`, in the map's order, with the other end by name, whether its
 * arrow leaves the part, its kind and its reason. The sheet has no other list of links.
 */
export type TalkRow = { link: string; other: string; out: boolean; kind?: LinkKind | undefined; reason?: string | undefined };
export const talksTo = (part: string, links: MapLink[], nameOf: (id: string) => string): TalkRow[] =>
  links
    .filter((link) => link.from === part || link.to === part)
    .map((link) => ({ link: link.id, other: nameOf(link.from === part ? link.to : link.from), out: link.from === part, kind: link.kind, reason: link.reason }));

/**
 * The map's lines (spec #473): links joining the same two ends, in either direction, are one line, drawn the way its first link runs and
 * holding every link's id, so a brief's light and a law's mark on any of them find it.
 */
export type LinkLine = { ids: string[]; from: string; to: string };
export function linkLines(links: MapLink[]): LinkLine[] {
  const lines = new Map<string, LinkLine>();
  for (const link of links) {
    const key = JSON.stringify([link.from, link.to].sort());
    const line = lines.get(key);
    if (line) line.ids.push(link.id);
    else lines.set(key, { ids: [link.id], from: link.from, to: link.to });
  }
  return [...lines.values()];
}

/** What end `id` is drawn as (spec #834): a part in a zone not `open` is drawn as its zone (`zones`, part id to zone id), any other as itself. */
export const drawnAs = (zones: Record<string, string>, id: string, open: ReadonlySet<string> = new Set()): string => {
  const zone = zones[id];
  return zone !== undefined && !open.has(zone) ? zone : id;
};

/**
 * The lines at rest (spec #834, "Lines"): every part end is drawn as its zone (`zones`, part id to zone id), and the pairs go through
 * `linkLines`, so two zones joined by links of any kinds and directions are one line holding every link's id, with no count. A link with
 * both ends in one zone draws no line.
 */
export function rolledLines(links: MapLink[], zones: Record<string, string>): LinkLine[] {
  return linkLines(links.flatMap((link) => {
    const [from, to] = [drawnAs(zones, link.from), drawnAs(zones, link.to)];
    return from === to ? [] : [{ ...link, from, to }];
  }));
}

/**
 * While a plate is hovered or selected (`focus`), its own links are drawn exactly, each alone (spec #834, "Focus"): a part's links, or a
 * zone's parts' links that leave it. Each runs between the ends drawn, a part in a closed zone being drawn as its zone and one in an `open`
 * zone as itself (ticket #840), so one with both drawn ends the same draws none.
 */
export function focusLines(links: MapLink[], zones: Record<string, string>, focus: string | null, open: ReadonlySet<string> = new Set()): { link: MapLink; from: string; to: string }[] {
  if (focus === null) return [];
  return links.flatMap((link) => {
    const [from, to] = [drawnAs(zones, link.from, open), drawnAs(zones, link.to, open)];
    const own = link.from === focus || link.to === focus || (zones[link.from] === focus) !== (zones[link.to] === focus);
    return own && from !== to ? [{ link, from, to }] : [];
  });
}

/** A plate's hover text: its name, caption and purpose, never the held items, so a glance stays a glance. A hint is plain text, so backticks go. */
export const plateTitle = (part: Pick<Part, "name" | "caption" | "purpose">): string => [part.name, part.caption, part.purpose].filter(Boolean).join("\n\n").replaceAll("`", "");

/**
 * Broken laws and the drawer (ticket #312). The drawer is read-only and holds any content a ticket gives it: blocks of code or text and
 * the one-click jumps out of it. `openDrawer` (map-drawer.ts) draws a `Drawer`; the history strip's commit drill-down builds one too.
 */
export type Jump = { label: string; title: string; to: { url: string } };
/**
 * A block's `first` numbers its lines from that line, and `mark` is a line to mark (#499's import site); `picks`, rows that each open
 * something else in the drawer.
 */
type Block = { label?: string; code: string; jumps: Jump[]; first?: number; mark?: number | undefined };
type DrawerPick = { label: string; title: string; open: () => void };
export type Drawer = { title: string; note?: string | undefined; blocks: Block[]; jumps: Jump[]; picks?: DrawerPick[] };

/** What the mark and the drill-down say for a broken law: coarse, never naming the law. */
export const brokenText = "A test that backs laws here failed on main";

/** What CI on the default branch said, in words. A missing red mark means only "no known failure", so each outcome says which it is. */
export function ciLine(ci: Ci | null): string {
  const earlier = ci?.earlier ? " (for an earlier commit; a newer run is going)" : "";
  switch (ci?.status) {
    case "passed": return `CI on main passed${earlier}`;
    case "broken": return `${brokenText}${earlier}`;
    case "not-run": return `CI on main failed, but the law tests did not run${earlier}`;
    case "unreadable": return `CI on main failed and its log cannot be read${earlier}`;
    default: return "CI on main has not been read";
  }
}

/** Which of a project's maps `state` holds, as a command about the map on screen names it. */
export const whichMap = (state: Pick<MapState, "personal"> | null): WhichMap => (state?.personal ? "mine" : "team");

/** The parts a broken law marks: only when the run failed in a test that backs a law. */
export const brokenParts = (ci: Ci | null): Set<string> => new Set(ci?.status === "broken" ? ci.parts : []);

/**
 * What the part sheet says of CI for `part`, or null when it holds no law a check backs and is not marked: its line, whether it is
 * the loud one, and whether a drill-down has anything to show.
 */
export function sheetCi(ci: Ci | null, part: string, backed: boolean): { line: string; broken: boolean; drill: boolean } | null {
  const broken = brokenParts(ci).has(part);
  if (!broken && !backed) return null;
  return { line: ciLine(ci), broken, drill: ci !== null && ci.status !== "unknown" };
}

/**
 * The part sheet's folds (spec #633, ticket #637; spec #1011), from most to least used: Laws, Talks to, This session here (hidden while no
 * session's story is open beside the sheet), Holds (none when the part holds nothing), Ruled out (spec #1134; hidden until the part has a note) and History. The tier and CI are the status row's.
 */
export type FoldKey = "laws" | "talks" | "here" | "holds" | "ruled" | "history" | "week";
export const foldTitles: Record<FoldKey, string> = { laws: "Laws", talks: "Talks to", here: "This session here", week: "This week", holds: "Holds", ruled: "Ruled out", history: "History" };
/** The zone sheet's folds (spec #1029), from the way in to the links: Parts, Laws, Talks to, Inside. */
export type ZoneFoldKey = "parts" | "laws" | "talks" | "inside";
export const zoneFoldTitles: Record<ZoneFoldKey, string> = { parts: "Parts", laws: "Laws", talks: "Talks to", inside: "Inside" };
export const foldOrder = (holds: boolean): FoldKey[] => ["week", "laws", "talks", "here", ...(holds ? (["holds"] as const) : []), "ruled", "history"];

/** `n` and the word for it, `one` or `many`. */
export const counted = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
/** An open flag's line, on the part sheet and in Update map's panel. */
export const flagLine = ({ name, summary, changed }: DriftFlag) => `${name} · ${summary}${changed ? " · changed, not checked yet" : ""}`;
// CI on main in a word, on the status row's chip.
export const ciWord = (ci: Ci | null): string => {
  switch (ci?.status) {
    case "passed": return "passing";
    case "broken": return "failing";
    case "not-run":
    case "unreadable": return "failed";
    default: return "not read";
  }
};
/** The short values beside the folds' titles that are known when the sheet is drawn (History's rows load after, so it has none). */
export function sheetGlances(sheet: Sheet, links: number) {
  const tested = sheet.laws.filter((law) => law.backing === "check").length;
  return {
    laws: sheet.laws.length ? `${sheet.laws.length} · ${tested} tested` : "None",
    talks: links ? counted(links, "link", "links") : "None",
    holds: counted(sheet.holds.length, "thing", "things"),
  };
}

/** "See the proof" for a law: each tagged test's code from the tag on, with the file and line named in its label, not linked. */
export function proofDrawer(law: string, proofs: Proof[]): Drawer {
  const blocks: Block[] = proofs.map((proof) => ({
    label: `${proof.file}:${proof.line}${proof.test ? ` · ${proof.test}` : ""}`,
    code: proof.snippet,
    jumps: [],
  }));
  return {
    title: `The proof of ${law}`,
    blocks: blocks.length ? blocks : [{ code: "No test is tagged for this law on the default branch", jumps: [] }],
    jumps: [],
  };
}

/**
 * The broken-law drill-down: the run's status, a note when a newer run is going, the failing log's tail, and a jump to the run on GitHub.
 */
export function ciDrawer(ci: Ci): Drawer {
  return {
    title: ciLine({ ...ci, earlier: false }),
    note: ci.earlier ? "This is the last finished run, for an earlier commit; a newer run is going." : undefined,
    blocks: ci.tail ? [{ label: "End of the failed log", code: ci.tail, jumps: [] }] : [],
    jumps: ci.run_url ? [{ label: "Open on GitHub", title: "Open this run on GitHub", to: { url: ci.run_url } }] : [],
  };
}

/** The history strip and time travel (ticket #313). A scrub is a past commit's map shown read-only. */
export type Scrub = HistoricalMap;
export type StripRow = HistoryEntry & { current: boolean; title: string };

/** A landed PR opens even when no brief was stored. */
export const prOffer = (row: Pick<HistoryEntry, "pr" | "short">): { number: number; label: string; title: string } | null => {
  if (row.pr === null) return null;
  return { number: row.pr, label: "Open PR", title: `Open PR #${row.pr} at ${row.short}` };
};

export const stripOf = (entries: HistoryEntry[], viewing: string | null, unread?: ReadonlySet<string>): StripRow[] =>
  entries.map((entry) => {
    const current = entry.commit === viewing;
    const fogged = unread?.has(entry.commit) ?? entry.fogged;
    const title = `${entry.short}${fogged ? " · you have not caught up on this" : ""}\n${current ? "Back to now" : "Show this commit on the map"}`;
    return { ...entry, current, fogged, title };
  });

/** The quiet banner while a past commit is shown: what it says and the word of the way back. */
export function scrubBanner(scrub: Scrub): { text: string; back: string } {
  const { pr, short, label, placement, parts, removed, unowned } = scrub;
  const rewound = placement === "own";
  const commitName = pr === null ? short : `#${pr}`;
  const subject = pr === null ? `${short} ${label}`.trimEnd() : label;
  const name = rewound ? `The map as it was at ${commitName}` : subject;
  const count = parts.length === 0 ? "no part" : `${parts.length} ${parts.length === 1 ? "part" : "parts"}`;
  const clauses = [name, `changed ${count}${rewound ? "" : " on today's map"}`];
  if (removed) clauses.push(`removed ${removed}`);
  if (unowned) clauses.push(`${unowned} ${unowned === 1 ? "file" : "files"} in no part`);
  return { text: clauses.join(" · "), back: "Back to now" };
}

/** A commit's drill-down: each file it changed with its diff, and the commit on GitHub when the project is there. */
export function commitDrawer(found: CommitFiles): Drawer {
  const count = `${found.files.length} ${found.files.length === 1 ? "file" : "files"}`;
  return {
    title: found.label,
    note: `${found.short} · ${count}`,
    blocks: found.files.length ? found.files.map((file) => ({ label: file.path, code: file.diff, jumps: [] })) : [{ code: "No files changed", jumps: [] }],
    jumps: found.url ? [{ label: "Open on GitHub", title: "Open this commit on GitHub", to: { url: found.url } }] : [],
  };
}

/**
 * Tells which of a series of scrubs is the newest. `start` takes a ticket; `cancel` (Back to now) makes every ticket out stale; a
 * scrub that reads slowly lands only while its ticket is still `live`, so it never overrides what Daniel did after it.
 */
export function scrubTickets() {
  let latest = 0;
  return {
    start: () => ++latest,
    cancel: () => void ++latest,
    live: (ticket: number) => ticket === latest,
  };
}

// ---- The left panel (spec #380, ticket #385): one slot over the map's left side for a session's story, History, a turn's diff (widened) or
/** Settings, beside the part's sheet on the right. */
export type PanelContent =
  | { kind: "story"; session: string }
  | { kind: "history" }
  | { kind: "diff"; session: string; turn: number }
  | { kind: "settings" }
  // A worker's or helper's log (#386): it had the centre column, which the map replaced.
  | { kind: "log"; session: string; agent: string }
  // The PR panel (spec #957): PR `number` of `project`, the whole PR beside the chapter playing on the map (`pr-panel.ts`).
  | { kind: "pr"; project: string; number: number; landed?: string };
export type Overlays = { panel: PanelContent | null; sheet: string | null };
/** Below this window width only one overlay is open at a time (user story 52). */
export const narrowBelow = 1007;
/** Opens `panel` (null closes it). Below `narrowBelow`, or for the widened diff, the part's sheet closes (user stories 29, 52). */
export const withPanel = (now: Overlays, panel: PanelContent | null, width: number): Overlays => ({
  panel,
  sheet: panel && (width < narrowBelow || panel.kind === "diff") ? null : now.sheet,
});
/** Opens the sheet of part `sheet` (null closes it). Below `narrowBelow`, or over the widened diff, the panel closes. */
export const withSheet = (now: Overlays, sheet: string | null, width: number): Overlays => ({
  sheet,
  panel: sheet && (width < narrowBelow || now.panel?.kind === "diff") ? null : now.panel,
});
/** A press on a session's row (the list's or the list of a part's agents): its story, or none when the panel already shows that story (a second click closes it). */
export const pressRow = (panel: PanelContent | null, session: string): PanelContent | null =>
  panel?.kind === "story" && panel.session === session ? null : { kind: "story", session };
/** How far, in screen pixels, a press may move and still be a click (#445, tldraw's threshold): further, it is a drag. */
export const clickSlop = 4;
/**
 * What a press may land in without closing the open panel: the panel, the side area and the layers over the map, Timeline mode's strip and
 * banner (spec #1085), the legend's button, the list, hints and popovers, dialogs, the top bar, and a button that stands on a plate (`data-on-plate`), an
 * agent's avatar or a part's count, whose press opens a story or a list beside it (spec #1035).
 */
const keepsPanel = ["#map-panel", "#map-side", "#map-tray", "#map-brief", "#map-pre-flight", "#map-micro-world", "#map-patch-review", "#map-timeline", "#map-timeline-banner", "#map-legend-button", ".toasts", ".list", "#hints", "[popover]", "dialog", "header", "button[data-on-plate]"];
/**
 * A click anywhere closes the open panel, as the part sheet closes (spec #1035), unless it landed in one of `keepsPanel` (`within(selector)`
 * says whether it did); a press that `moved` past `clickSlop` is a drag, a pan of the map or a part moved, and keeps it.
 */
export const pressClosesPanel = (panel: PanelContent | null, within: (selector: string) => boolean, moved: number): boolean =>
  panel !== null && moved <= clickSlop && !keepsPanel.some(within);
/** The session the panel shows (its story, a turn's diff or a worker's log), which is spotlit while it is open, and whose closing selects no session. */
export const panelSession = (panel: PanelContent | null): string | null =>
  panel?.kind === "story" || panel?.kind === "diff" || panel?.kind === "log" ? panel.session : null;
/**
 * The project the page opens on (#386): the first of `wanted` (the one its address asks for, then the last viewed) while the saved list
 * still holds it, else the first of those the session list shows (`listed`: not a gone or temporary one, spec #659), else, when it shows
 * none, or the sessions are not read yet, the first saved; none on a fresh install.
 */
export const startProject = (wanted: (string | null)[], projects: string[], listed: string[]): string | null =>
  wanted.find((path) => path !== null && projects.includes(path)) ?? listed[0] ?? projects[0] ?? null;
/** What the page's address asks for (#756, #879): `#project=<path>`, which `plotkeeper` started in a repository opens on, and `#session=<id>`. */
export type Asked = { project: string | null; session: string | null };
export const askedAddress = (hash: string): Asked => {
  const fragment = new URLSearchParams(hash.slice(1));
  return { project: fragment.get("project"), session: fragment.get("session") };
};
/**
 * The live session an address's `#session=<id>` names: the row whose id it is, else the one whose latest conversation it is (`resume_id`, which
 * a `/clear` changes, so a link made after one still finds its row). Null for an ended or unknown session.
 */
export const addressedSession = <S extends { id: string; resume_id: string; state: string }>(id: string, sessions: S[]): S | null => {
  const live = sessions.filter((session) => session.state !== "ended");
  return live.find((session) => session.id === id) ?? live.find((session) => session.resume_id === id) ?? null;
};
/**
 * Whether the shown project was removed from the saved list (`before` to `now`), so the map gives way: a project never saved, a temporary
 * one or a live session's, stays shown through another project's change.
 */
export const wasRemoved = (shown: string, before: string[], now: string[]): boolean => before.includes(shown) && !now.includes(shown);
/** What the page shows (#386): a project's map, and what the left panel holds over it. */
export type PageView = { project: string | null; panel: PanelContent | null };
/** Selecting a session shows its project's map, with its story, or a worker's log, in the left panel. */
export const selectedView = (session: string, project: string, agent: string | null): PageView => ({
  project,
  panel: agent === null ? { kind: "story", session } : { kind: "log", session, agent },
});
/**
 * A press on a project's name shows that project's map, the shown one's included; a session's panel or a PR panel of another project closes
 * with the switch, and so do History and Settings, which belong to no project. Folding the group is the header's chevron (#674).
 */
export function pressHeader(page: PageView, pressed: string, projectOf: (session: string) => string | null): PageView {
  if (page.panel?.kind === "pr") return { project: pressed, panel: page.panel.project === pressed ? page.panel : null };
  const session = panelSession(page.panel);
  if (session === null) return { project: pressed, panel: pressed === page.project ? page.panel : null };
  return { project: pressed, panel: projectOf(session) === pressed ? page.panel : null };
}

/**
 * The parts' tab order (#460): top to bottom, then left to right. A plate within half a plate's height of a row's first (highest) plate
 * reads on that row, so one dragged a little out of line keeps its place.
 */
export function readingOrder(positions: Record<string, Point>, sizes: Sizes = {}): string[] {
  const rows: [string, Point][][] = [];
  for (const entry of Object.entries(positions).sort(([, a], [, b]) => a.y - b.y || a.x - b.x)) {
    const row = rows.at(-1);
    const first = row?.[0];
    if (row && first && entry[1].y - first[1].y < sizeOf(sizes, first[0]).h / 2) row.push(entry);
    else rows.push([entry]);
  }
  return rows.flatMap((row) => row.sort(([, a], [, b]) => a.x - b.x).map(([id]) => id));
}

/**
 * Where the law marks of a line from `a` to `b` sit: `count` points along it, 10px apart, centred on its middle, so several never stack.
 */
export function markPoints(a: Point, b: Point, count: number): Point[] {
  const [dx, dy] = [b.x - a.x, b.y - a.y];
  const length = Math.hypot(dx, dy) || 1;
  return Array.from({ length: count }, (_, i) => {
    const along = (i - (count - 1) / 2) * 10;
    return { x: (a.x + b.x) / 2 + (along * dx) / length, y: (a.y + b.y) / 2 + (along * dy) / length };
  });
}

// Each zoned part's zone, read by own key only: `of` has no prototype, so a part id such as `constructor` is never taken for a zoned part (#917).
const zonedParts = (zones: { id: string; parts: string[] }[]): Record<string, string> =>
  Object.assign(Object.create(null), Object.fromEntries(zones.flatMap((zone) => zone.parts.map((part) => [part, zone.id]))));

/** Each item's box among the top level: a zone reserves the larger of its closed plate and its open frame. */
function reservedSizes(zones: { id: string; parts: string[]; inside?: Record<string, Point> }[], sizes: Sizes): Record<string, Size> {
  const of = zonedParts(zones);
  const reserved = { ...sizes };
  for (const zone of zones) {
    const closed = sizeOf(sizes, zone.id);
    const frame = frameSize(zone.inside ?? zoneGrid(Object.keys(of).filter((part) => of[part] === zone.id), sizes), sizes);
    put(reserved, zone.id, { w: Math.max(closed.w, frame.w), h: Math.max(closed.h, frame.h) });
  }
  return reserved;
}

/** How many pairs of straight links between the `at` centres cross; links that share an end never count. */
export function crossings(at: Record<string, Point>, links: { from: string; to: string }[]): number {
  const side = (a: Point, b: Point, c: Point) => Math.sign((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x));
  const lines = links.flatMap(({ from, to }) => {
    const a = own(at, from), b = own(at, to);
    return a && b && from !== to ? [{ from, to, a, b }] : [];
  });
  let count = 0;
  for (const [i, one] of lines.entries()) {
    for (const two of lines.slice(i + 1)) {
      if ([two.from, two.to].some((end) => end === one.from || end === one.to)) continue;
      if (side(one.a, one.b, two.a) * side(one.a, one.b, two.b) < 0 && side(two.a, two.b, one.a) * side(two.a, two.b, one.b) < 0) count++;
    }
  }
  return count;
}

/** Counts each line that enters an unrelated item's footprint once, even if it enters several. */
function obstructedLines(at: Record<string, Point>, links: { from: string; to: string }[], sizes: Sizes): number {
  const boxes = Object.entries(at).map(([id, p]) => ({ id, ...p, ...sizeOf(sizes, id) }));
  let count = 0;
  for (const { from, to } of links) {
    const a = own(at, from), b = own(at, to);
    if (!a || !b) continue;
    // A segment and a rectangle intersect if neither the horizontal, vertical nor
    // segment-normal axis separates them. Rim trimming cannot change a hit on
    // another box because the endpoint boxes are already clear of every other box.
    const dx = b.x - a.x, dy = b.y - a.y;
    const left = Math.min(a.x, b.x), right = Math.max(a.x, b.x);
    const top = Math.min(a.y, b.y), bottom = Math.max(a.y, b.y);
    if (boxes.some(({ id, x, y, w, h }) => id !== from && id !== to
      && right > x - w / 2 && left < x + w / 2 && bottom > y - h / 2 && top < y + h / 2
      && Math.abs((x - a.x) * dy - (y - a.y) * dx) < (w * Math.abs(dy) + h * Math.abs(dx)) / 2)) count++;
  }
  return count;
}

/**
 * Arrange (spec #1117, ticket #1122): the whole top level placed afresh, with fewer crossings and compact. `autoPlace` runs over a few
 * orders of the items; it prefers fewer crossings, then fewer lines through unrelated boxes, then shorter links. Two items trade
 * places while that improves the score and keeps every item clear of the others by `gap`. Pure: the same map gives the same places.
 */
export function arrangement(
  items: { id: string; zone?: string }[],
  links: { from: string; to: string }[],
  zones: { id: string; parts: string[]; inside?: Record<string, Point> }[] = [],
  sizes: Sizes = {},
): { at: Record<string, Point>; save: Record<string, Point> } {
  const of = zonedParts(zones);
  const reserved = reservedSizes(zones, sizes);
  const rolled = links.map((link) => ({ from: of[link.from] ?? link.from, to: of[link.to] ?? link.to })).filter((link) => link.from !== link.to);
  const degree = (id: string) => rolled.filter((link) => link.from === id || link.to === id).length;
  const length = (at: Record<string, Point>) => rolled.reduce((sum, { from, to }) => {
    const a = own(at, from), b = own(at, to);
    return a && b ? sum + Math.hypot(a.x - b.x, a.y - b.y) : sum;
  }, 0);
  const visible = [...new Map(rolled.map((line) => [JSON.stringify([line.from, line.to].sort()), line])).values()];
  type Score = { crossed: number; obstructed: number; long: number };
  const score = (at: Record<string, Point>): Score => ({
    crossed: crossings(at, rolled),
    obstructed: obstructedLines(at, visible, reserved),
    long: length(at),
  });
  const better = (a: Score, b: Score) => a.crossed < b.crossed || (a.crossed === b.crossed
    && (a.obstructed < b.obstructed || (a.obstructed === b.obstructed && a.long < b.long - 0.5)));
  const byDegree = <T extends { id: string }>(list: T[]) => [...list].sort((a, b) => degree(b.id) - degree(a.id));
  const orders = [[items, zones], [[...items].reverse(), [...zones].reverse()], [byDegree(items), byDegree(zones)]] as const;
  let best: Record<string, Point> = {}, bestScore: Score = { crossed: Infinity, obstructed: Infinity, long: Infinity };
  for (const [order, zoneOrder] of orders) {
    const { save } = placement(order, links, {}, [], zoneOrder, sizes);
    const candidate = score(save);
    if (better(candidate, bestScore)) [best, bestScore] = [save, candidate];
  }
  // When the starting orders leave a blocked line, try other items as the
  // first anchor. Different anchors can open gaps that swaps alone cannot.
  if (bestScore.obstructed) {
    const alternateStarts = Math.min(8, Math.max(items.length, zones.length) - 1);
    for (let i = 1; i <= alternateStarts; i++) {
      const order = [...items.slice(i), ...items.slice(0, i)];
      const zoneOrder = [...zones.slice(i), ...zones.slice(0, i)];
      const { save } = placement(order, links, {}, [], zoneOrder, sizes);
      const candidate = score(save);
      if (better(candidate, bestScore)) [best, bestScore] = [save, candidate];
    }
  }
  const ids = Object.keys(best);
  const clear = (at: Record<string, Point>, id: string) => ids.every((other) => {
    if (other === id) return true;
    const a = own(at, id), b = own(at, other), s = sizeOf(reserved, id), t = sizeOf(reserved, other);
    return !a || !b || Math.abs(a.x - b.x) >= (s.w + t.w) / 2 + gap || Math.abs(a.y - b.y) >= (s.h + t.h) / 2 + gap;
  });
  for (let pass = 0, improved = true; improved && pass < 4; pass++) {
    improved = false;
    for (const [i, one] of ids.entries()) {
      for (const two of ids.slice(i + 1)) {
        const traded = { ...best };
        const [p, q] = [own(best, one), own(best, two)];
        if (!p || !q) continue;
        put(traded, one, q);
        put(traded, two, p);
        if (!clear(traded, one) || !clear(traded, two)) continue;
        const candidate = score(traded);
        if (better(candidate, bestScore)) [best, bestScore, improved] = [traded, candidate, true];
      }
    }
  }
  return { at: placement(items, links, best, [], zones, sizes).at, save: best };
}

function layoutScale(save: Record<string, Point>, footprints: Sizes, canvas: Size) {
  const boxes = Object.entries(save).map(([id, at]) => ({ ...at, ...sizeOf(footprints, id) }));
  const width = Math.max(...boxes.map((b) => b.x + b.w / 2)) - Math.min(...boxes.map((b) => b.x - b.w / 2));
  const height = Math.max(...boxes.map((b) => b.y + b.h / 2)) - Math.min(...boxes.map((b) => b.y - b.h / 2));
  return boxes.length ? Math.min(canvas.w / width, canvas.h / height) : Infinity;
}

/** Fresh top-level centres (`save`) and part centres relative to each zone frame's corner (`inside`). */
export function organicLayout(
  items: { id: string }[],
  links: { from: string; to: string }[],
  zones: { id: string; parts: string[] }[],
  open: ReadonlySet<string>,
  canvas: Size,
  sizes: Sizes = {},
): { save: Record<string, Point>; inside: Record<string, Record<string, Point>> } {
  const of = zonedParts(zones);
  const top = [...items.filter(({ id }) => !(id in of)), ...zones].map(({ id }) => ({ id }));
  const rolled = rolledLines(links.map((link, i) => ({ ...link, id: String(i) })), of);
  const columnOffsets = [0, 0.16, 0.08];
  const candidate = (columns: number) => {
    const inside = Object.fromEntries(zones.map(({ id, parts }) => {
      const grid = zoneGrid(parts, sizes, columns);
      for (const [i, part] of parts.entries()) {
        const spot = grid[part];
        if (!spot) continue;
        spot.x += (Math.floor(i / columns) % 2) * 12;
        spot.y += Math.round(plateSize.h * (columnOffsets[(i % columns) % columnOffsets.length] ?? 0));
      }
      return [id, grid];
    }));
    const footprints = { ...sizes };
    for (const [id, grid] of Object.entries(inside)) {
      if (open.has(id)) put(footprints, id, frameSize(grid, sizes));
    }
    const { save } = arrangement(top, rolled, [], footprints);
    return { save, inside, scale: layoutScale(save, footprints, canvas) };
  };
  const largest = Math.max(0, ...zones.map(({ parts }) => parts.length));
  let best = candidate(2);
  if (zones.some(({ id }) => open.has(id))) {
    for (let columns = 3; columns <= Math.ceil(Math.sqrt(largest)); columns++) {
      const next = candidate(columns);
      if (next.scale > best.scale) best = next;
    }
  }
  // For loose plates the link-aware placement can sprawl, especially
  // with few links. Try staggered rows (the row packer) only below the
  // writing caption floor, and never trade a clear line for a larger scale.
  // Sized items (actors, resized plates) are left out and then placed
  // beside their links, as Ready places the actors a build leaves out, so
  // the build and Arrange map decide and pack alike.
  const plates = top.filter(({ id }) => !own(sizes, id));
  const linkAware = zones.length || !plates.length ? Infinity : plates.length === top.length ? best.scale : layoutScale(arrangement(plates, rolled).save, {}, canvas);
  if (linkAware < 12 / 12.5) {
    const { w, h } = plateSize;
    let columns = 0;
    let scale = linkAware;
    for (let n = 1; n <= plates.length; n++) {
      const rows = Math.ceil(plates.length / n);
      const width = n * w + (n - 1) * zoneSpacing.across + (rows > 1 ? 12 : 0);
      const height = rows * h + (rows - 1) * 16 + (n > 1 ? 8 : 0);
      const fit = Math.min(canvas.w / width, canvas.h / height);
      if (fit > scale) [columns, scale] = [n, fit];
    }
    if (columns) {
      const save = Object.fromEntries(plates.map(({ id }, i) => {
        const col = i % columns, row = Math.floor(i / columns);
        return [id, { x: start.x + col * (w + zoneSpacing.across) + (row % 2) * 12, y: start.y + row * (h + 16) + (col % 2) * 8 }];
      }));
      if (!crossings(save, rolled) && !obstructedLines(save, rolled, sizes)) return { save: { ...save, ...placement(top, links, save, [], [], sizes).save }, inside: {} };
    }
  }
  return { save: best.save, inside: best.inside };
}

/**
 * Where each item is drawn (#640): its saved spot, else one placed once by `autoPlace`, saved (`save`) so it never moves on its own. The
 * `unsaved` ids are placed but never saved: a Map diff's ghosts, and every item of a past commit's map. `zones` are the map's zones, each
 * with the `parts` it holds (`zoneOf`; never an actor) and their spots `inside` when they have them, each drawn closed in its parts' place.
 */
export function placement(
  items: { id: string; zone?: string }[],
  links: { from: string; to: string }[],
  saved: Record<string, Point>,
  unsaved: string[],
  zones: { id: string; parts: string[]; inside?: Record<string, Point> }[] = [],
  sizes: Sizes = {},
): { at: Record<string, Point>; save: Record<string, Point> } {
  // A zone (spec #834, "Positions") is a top-level item in its parts' place, reserving its open frame. One with no spot of its own starts
  // at the centre of its parts' saved spots; a part's old world spot is never an obstacle, nor placed or saved here.
  // Read by own key only, and `of` has no prototype, so a part id such as `constructor` is never taken for a zoned part (#917).
  const of = zonedParts(zones);
  const partsOf = (zone: string) => Object.keys(of).filter((part) => of[part] === zone);
  const reserved = reservedSizes(zones, sizes);
  const kept = Object.fromEntries(Object.entries(saved).filter(([id]) => !(id in of)));
  const centred = Object.fromEntries(zones.flatMap((zone) => {
    const spots = partsOf(zone.id).flatMap((part) => own(saved, part) ?? []);
    if (Object.hasOwn(saved, zone.id) || !spots.length) return [];
    return [[zone.id, { x: Math.round(spots.reduce((s, p) => s + p.x, 0) / spots.length), y: Math.round(spots.reduce((s, p) => s + p.y, 0) / spots.length) }]];
  }));
  const top = [...items.filter((item) => !(item.id in of)), ...zones.map((zone) => ({ id: zone.id }))];
  const rolled = links.map((link) => ({ from: of[link.from] ?? link.from, to: of[link.to] ?? link.to }));
  const added = { ...centred, ...autoPlace(top, rolled, { ...kept, ...centred }, reserved) };
  const save = Object.fromEntries(Object.entries(added).filter(([id]) => !unsaved.includes(id)));
  const at: Record<string, Point> = { ...kept, ...added };
  // A part in a closed zone is drawn as its zone.
  for (const [part, zone] of Object.entries(of)) {
    const spot = own(at, zone);
    if (spot) put(at, part, spot);
  }
  return { at, save };
}
/** A Map diff's tag of the line between `from` and `to`, either way round; none for an untagged line or with no diff. */
export const lineTag = (diff: Pick<MapDiff, "lines"> | null, from: string, to: string): MapTag | undefined => {
  const [a, b] = [from, to].sort();
  return diff?.lines.find((line) => line.ends[0] === a && line.ends[1] === b)?.change;
};
/** What a playing PR brief lights on the map: the parts its steps light, its hops' links and its Ratify rows' marks (`RatifyRow.mark`). */
export type BriefNeeds = { parts: string[]; links: string[]; marks: string[] };
/**
 * What a playing brief needs of the zones (spec #834, "PR briefs and the Map diff"), on the map `doc` it plays on, `of` its parts' zones:
 * `open`, the zones holding a part it lights, either end of a hop's link, or any mark of the Map diff `diff` (a new, gone or edited part,
 * line or law) or of a Ratify row (`part:`, `line:` or `law:`; a zone's or an actor's plate shows closed); and `exact`, the links drawn
 * exactly between their parts while it plays: its hops', every link on a line the diff tags or a Ratify row names, and the link inside one
 * zone of a law either marks, which has no line at rest to carry its diamond.
 */
export function briefZones(doc: { links: Pick<MapLink, "id" | "from" | "to">[]; laws: Pick<Law, "id" | "on">[] }, of: Record<string, string>, diff: Pick<MapDiff, "parts" | "lines" | "laws"> | null, needs: BriefNeeds): { open: string[]; exact: string[] } {
  const linkEnds = (id: string) => doc.links.flatMap((link) => (link.id === id ? [link.from, link.to] : []));
  const lawEnds = (id: string) => doc.laws.flatMap((law) => (law.id !== id ? [] : doc.links.some((link) => link.id === law.on) ? linkEnds(law.on) : [law.on]));
  const markEnds = (mark: string) => {
    const [kind, id = ""] = [mark.slice(0, mark.indexOf(":")), mark.slice(mark.indexOf(":") + 1)];
    return kind === "part" ? [id] : kind === "line" ? id.split("|") : kind === "law" ? lawEnds(id) : [];
  };
  const parts = [
    ...needs.parts,
    ...needs.links.flatMap(linkEnds),
    ...needs.marks.flatMap(markEnds),
    ...Object.keys(diff?.parts ?? {}),
    ...(diff?.lines ?? []).flatMap((line) => line.ends),
    ...Object.keys(diff?.laws ?? {}).flatMap(lawEnds),
  ];
  const named = new Set(needs.marks.filter((mark) => mark.startsWith("line:")));
  const tagged = doc.links.flatMap((link) => (lineTag(diff, link.from, link.to) || named.has(`line:${[link.from, link.to].sort().join("|")}`) ? [link.id] : []));
  const marked = new Set([...needs.marks.flatMap((mark) => (mark.startsWith("law:") ? [mark.slice(4)] : [])), ...Object.keys(diff?.laws ?? {})]);
  const inside = doc.links.flatMap((link) => (of[link.from] !== undefined && of[link.from] === of[link.to] && doc.laws.some((law) => law.on === link.id && marked.has(law.id)) ? [link.id] : []));
  return { open: [...new Set(parts.flatMap((id) => of[id] ?? []))], exact: [...new Set([...needs.links, ...tagged, ...inside])] };
}
/** The word a Map diff's tag writes on a plate's edge. */
export const tagWord = (tag: MapTag): string => ({ added: "New", removed: "Gone", edited: "Edited" })[tag];

/** Resume affects the whole queue, including projects the page isn't showing. */
export function resumeWords(runs: Runs | null | undefined): string {
  const count = runs?.queued ?? 0;
  return count ? `Resume ${count} queued run${count === 1 ? "" : "s"}` : "Resume";
}

/**
 * Where a Map draft's part or zone stands (#753, stories 14-16 and 20; ticket #763; spec #855): as its latest group does, since a redraft of
 * the redraft round is a group of its own after the first, unless it was set aside (`undone`); a done part or zone is flagged or checked as
 * the reviewer's verdict on its purpose says, and unchecked with none. Only the zone group waits, for its parts' writers.
 */
export type DraftStage = "waiting" | "writing" | "redrafting" | "checking" | "rechecking" | "checked" | "unchecked" | "flagged" | "writer-failed" | "reviewer-failed";
export function partStage(draft: MapDraft, id: string): DraftStage {
  // A redraft set aside, failed or undone, no longer stands for the part.
  const group = draft.groups.filter((each) => !each.undone && (each.parts.includes(id) || each.zones.includes(id))).at(-1);
  if (!group || group.state === "writing") return group?.redraft ? "redrafting" : "writing";
  if (group.redraft && group.state === "checking") return "rechecking";
  if (group.state !== "done") return group.state;
  const verdict = own(draft.verdicts, id);
  return verdict ? (verdict.flagged ? "flagged" : "checked") : "unchecked";
}

/** Whether a part's or a zone's own purpose has landed: not the skeleton's placeholder (spec #1471, "The strip"). */
export const described = (item: { purpose: string }) => item.purpose !== "" && item.purpose !== "Not yet described.";

/** What a plate and a row say of a part or zone: its stage, or that the person settled its text, or that its writer left it out. */
export type DraftState = DraftStage | "reviewed" | "undescribed";
/**
 * The state and the word for where a Map draft's part or zone stands, on its plate and in its row (spec #1471, "The plates"). The person's own
 * edit, even to no text, or kept flag wins over a check or a correction still running; a correction of a text with no flag is for its length.
 */
export function draftWords(draft: MapDraft, id: string, landed: boolean): [DraftState, string] {
  if (draft.settled.includes(id)) return ["reviewed", "Reviewed by you"];
  const stage = partStage(draft, id);
  if (!landed && (stage === "checking" || stage === "unchecked" || stage === "reviewer-failed")) return ["undescribed", "Not described"];
  const verdict = own(draft.verdicts, id);
  if (stage === "redrafting" || stage === "rechecking") return [stage, verdict?.flagged ? "Being corrected" : "Being shortened"];
  const words = {
    waiting: "Waits for its parts",
    writing: "Being written…",
    checking: "Being checked",
    checked: "Checked",
    unchecked: "Not checked",
    flagged: `Flagged: ${verdict?.verdict ?? "flagged"}`,
    "writer-failed": "Writing failed",
    "reviewer-failed": "Checking failed",
  };
  return [stage, words[stage]];
}

/** The build strip's words, full and short, until Ready (spec #1471, "The strip"): one count, of the parts described. */
export function stripWords(draft: MapDraft, parts: { purpose: string }[]): [string, string] {
  // A first writer is a part group's own: not a redraft's, nor the zone group's.
  const writing = draft.groups.some((group) => !group.undone && !group.redraft && !group.zones.length && group.state === "writing");
  const count = parts.filter(described).length;
  // Nothing described, nothing to explore, whether or not a writer still runs.
  if (!count) return ["Reading your code", "Reading"];
  return writing ? [`Explore now · ${count} of ${parts.length} described`, `${count}/${parts.length}`] : ["Explore now · checking in the background", "Checking"];
}

/**
 * The Map draft's progress line: how many of `ids` a reviewer answered on, and how many are being checked, being written or failed; then,
 * while the zone group (spec #855) is not done, where it stands.
 */
export function draftProgress(draft: MapDraft, ids: string[]): string {
  const stages = ids.map((id) => partStage(draft, id));
  const count = (...of: DraftStage[]) => stages.filter((stage) => of.includes(stage)).length;
  const rest: [number, string][] = [[count("checking", "rechecking"), "being checked"], [count("writing", "redrafting"), "being written"], [count("writer-failed", "reviewer-failed"), "failed"]];
  const zoned = draft.groups.find((group) => group.zones.length)?.state;
  const zones = { waiting: "zones wait for their parts", writing: "zones being written", checking: "zones being checked", "writer-failed": "zones failed", "reviewer-failed": "zones failed", done: null };
  return [
    `${count("checked", "flagged")} of ${ids.length} ${ids.length === 1 ? "part" : "parts"} checked`,
    ...rest.filter(([n]) => n > 0).map(([n, words]) => `${n} ${words}`),
    ...(zoned && zones[zoned] ? [zones[zoned]] : []),
  ].join(" · ");
}
