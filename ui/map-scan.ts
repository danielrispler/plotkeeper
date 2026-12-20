// The scan screen (spec danielrispler/plotkeeper#753, "The free scan"; tickets #760, #761): a git repository with no map opens on its free scan. The
// proposed parts are grey plates, each with its folder and file count, with no fog, badges or footprints, and the import links the readers
// computed are lines between them, below a card: the title, one line, Draft the map with its recommendation, and two drawers' openers.
// The card says how many loose files the scan's placement rule placed (spec #1092, "Placement"), and the Adjust drawer lists them, a row a
// folder with its reason and a choice to change it (Placed for you), and the folders left out; the other holds the copy-prompt for another agent. A plate's press opens its
// Merge into… and Split by subfolders; a zone (spec #855) is an open frame round its parts' plates, and its header's press opens Back to one
// part. Each edit goes to the server, which computes the lines again (`map_scan_edit`); its answer redraws the
// plates and lines and patches the panel in place, so the panel keeps its scroll and its focus. Only choices are saved. The skeleton is the
// value `map.ts` holds, the plates are placed afresh on each draw, and large maps scroll at reading size. `map-model.ts` holds its words.

import { paintScanWeek, readWeek, scanWeekLine } from "./map-week.js";
import { availability, closeButton, hint, isUnavailable, messageOf, patch, pressable, svg, text } from "./dom.js";
import { UNREACHABLE } from "./transport.js";
import { fitCamera } from "./map-camera.js";
import { counted, draftTime, frameSize, ignoredFolders, languagesLine, type MapDoc, openAt, own, parseMap, placement, type Point, type Size, plateSize, rimPoint, rolledLines, scanPrompt, zoneGrid, zoneOf } from "./map-model.js";
import { copyButton } from "./copy-button.js";
import { buildUsage } from "./run-cost.js";
import type { Camera, Figure, MapScan, MapState, Placement, ScanEdit } from "./types.js";

type Doc = Extract<MapDoc, { ok: true }>;
type Part = Doc["parts"][number];
type Zone = Doc["zones"][number];
/**
 * What the scan screen's presses do: `edit` sends one edit to the server, `redraw` draws the screen again with no edit, and `note` is why the
 * last edit did not apply, or null; `draft`
 * starts the drafting run from the skeleton as the edits leave it (#763), and `refused` is why the last start was refused, or null.
 * `placed` is the loose files as placed for the person, `targets` the parts a row may go into (the scan's own, still on the map), and
 * `choose` moves a row (by its folder) to a choice of `PlacedRow`.
 */
export type ScanActs = {
  edit: (edit: ScanEdit) => void;
  redraw: () => void;
  note: string | null;
  draft: () => void;
  restore: () => void;
  refused: string | null;
  placed: PlacedRow[];
  targets: string[];
  choose: (folder: string, choice: string) => void;
};

/**
 * One folder of loose files as the scan placed it (`Placement`), with where it goes now: "off", "new" (its own part), a part's id, or, for a
 * copy, "keep". It starts on the scan's own place.
 */
export type PlacedRow = Placement & { choice: string };

/** The rows of `placements`, each on the scan's own choice. */
export const placedRows = (placements: Placement[]): PlacedRow[] => placements.map((placement) => ({ ...placement, choice: placement.place }));

/** Restore overrides by folder, keeping today's files and falling back to today's default if the choice disappeared. */
export function restorePlacements(rows: PlacedRow[], saved: Record<string, string>, targets: string[]): string | null {
  let dropped: string | null = null;
  for (const [folder, choice] of Object.entries(saved)) {
    const row = rows.find((each) => each.folder === folder);
    const label = folder || "Root files";
    if (!row) dropped ??= `${label} no longer needs a placement`;
    else if (choice === "off" || (row.copy ? choice === "keep" : choice === "new" || targets.includes(choice))) row.choice = choice;
    else dropped ??= `the previous choice for ${label} is no longer available`;
  }
  return dropped;
}

/**
 * The skeleton edits that place `rows` as chosen (#1092, "Placement"): a copy left off is ignored; a folder left off is ignored whole, unless
 * it is the root or holds parts, whose files are left off by their own paths; a new part, or a part chosen, takes the files (`home`).
 */
export function placedEdits(rows: PlacedRow[]): ScanEdit[] {
  return rows.flatMap((row): ScanEdit[] => {
    if (row.copy) return row.choice === "off" ? [{ kind: "ignore", folder: row.folder, ignored: true }] : [];
    if (!row.files.length) return [];
    if (row.choice === "off") return [row.holds_parts || !row.folder ? { kind: "off-files", files: row.files } : { kind: "ignore-folder", folder: row.folder, ignored: true }];
    return [{ kind: "home", files: row.files, part: row.choice === "new" ? null : row.choice }];
  });
}

/**
 * The scan again from `base`, the scan as it came: the placements of `rows`, then the person's own skeleton `edits`, in order, each sent by
 * `send` with the skeleton the one before left. An edit of the person's that no longer applies (a part it names is gone) is dropped from
 * `kept`; `failed` is why the first edit did not apply, or null.
 */
export async function replayScan(base: MapScan, rows: PlacedRow[], edits: ScanEdit[], send: (map: string, edit: ScanEdit) => Promise<MapScan>): Promise<{ scan: MapScan; kept: ScanEdit[]; failed: string | null }> {
  let scan = base;
  let failed: string | null = null;
  const kept: ScanEdit[] = [];
  const placed = placedEdits(rows);
  for (const [i, edit] of [...placed, ...edits].entries()) {
    try {
      scan = await send(scan.map, edit);
      if (i >= placed.length) kept.push(edit);
    } catch (why) {
      // A lost connection says nothing about which choices still apply. Never prune on that evidence.
      if (messageOf(why) === UNREACHABLE) throw why;
      failed ??= messageOf(why);
    }
  }
  return { scan, kept, failed };
}

/** The card's line for `rows`: "N loose files placed for you (K new parts)", or null when no loose file was placed. */
export function placedLine(rows: PlacedRow[]): string | null {
  const files = rows.reduce((sum, row) => sum + row.files.length, 0);
  if (!files) return null;
  const parts = rows.filter((row) => !row.copy && row.choice === "new").length;
  return `${filesWord(files).replace(" ", " loose ")} placed for you${parts ? ` (${counted(parts, "new part", "new parts")})` : ""}`;
}

// The gutter kept around the plates when they are fitted to the canvas: `--map-gutter` in tokens.css.
const gutter = 32;
const filesWord = (n: number) => `${n} ${n === 1 ? "file" : "files"}`;
// "a/, b/ and c/".
const listed = (items: string[]) => (items.length < 2 ? items.join("") : `${items.slice(0, -1).join(", ")} and ${items.at(-1)}`);
// The plate to focus once the next draw is in: a merge's target, the split part, or a folded zone's merged part; its plate's key.
let focusAfter: string | null = null;
// The drawer's control to focus once the next scan is drawn, after a press took the pressed one away: its `data-focus`, or, with none
// such, the open drawer's Close.
let panelFocus: string | null = null;
// The scan each screen's plates were drawn from.
const canvasOf = new WeakMap<HTMLElement, MapScan>();

// A plate's actions: Merge into… the other parts, and Split by subfolders, muted with a reason when its folders have none to split by.
function plateActions(menu: HTMLElement, doc: Doc, scan: MapScan, id: string, acts: ScanActs) {
  const part = doc.parts.find((each) => each.id === id);
  if (!part) return;
  const close = () => menu.hidePopover();
  const nodes: HTMLElement[] = [text("p", part.name, "map-scan-actions-title")];
  const others = doc.parts.filter((each) => each.id !== id);
  if (others.length) {
    const merge = text("form", "", "map-scan-merge");
    const pick = text("select", "", "field map-scan-pick");
    pick.id = "map-scan-merge-into";
    pick.name = "into";
    pick.append(...others.map((other) => Object.assign(text("option", other.name), { value: other.id })));
    const label = text("label", "Merge into", "map-scan-label");
    label.htmlFor = pick.id;
    const go = Object.assign(pressable(text("button", "Merge", "btn small"), null), { type: "submit" });
    go.dataset.key = `scan merge ${id}`;
    hint(go, `Put ${part.name}'s folders into the part chosen; the lines are drawn again`);
    merge.append(label, pick, go);
    merge.addEventListener("submit", (event) => {
      event.preventDefault();
      focusAfter = `scan ${pick.value}`;
      close();
      acts.edit({ kind: "merge", part: id, into: pick.value });
    });
    nodes.push(merge);
  }
  const into = own(scan.splits, id);
  const split = pressable(text("button", "Split by subfolders", "btn small"), null, () => {
    if (isUnavailable(split)) return;
    focusAfter = `scan ${id}`;
    close();
    acts.edit({ kind: "split", part: id });
  });
  split.dataset.key = `scan split ${id}`;
  // A part in no zone becomes a zone of its subfolders' parts; a zone's part adds them to its zone (spec #855).
  const words = id in zoneOf(doc) ? `Make a part of each of ${listed(into ?? [])}` : `Make a zone of ${listed(into ?? [])}`;
  availability(split, words, into ? null : "Its folders have no subfolders of code to split by");
  nodes.push(split);
  menu.setAttribute("aria-label", "Change this part");
  menu.replaceChildren(...nodes);
}

// A zone's actions (spec #855): Back to one part, which merges its parts into its first, the plate the focus goes to.
function zoneActions(menu: HTMLElement, zone: Zone, parts: Part[], acts: ScanActs) {
  const fold = pressable(text("button", "Back to one part", "btn small"), null, () => {
    focusAfter = `scan ${parts[0]?.id}`;
    menu.hidePopover();
    acts.edit({ kind: "fold", zone: zone.id });
  });
  fold.dataset.key = `scan fold ${zone.id}`;
  hint(fold, `Merge its ${parts.length} parts into one`);
  menu.setAttribute("aria-label", "Change this zone");
  menu.replaceChildren(text("p", zone.name, "map-scan-actions-title"), fold);
}

// A press that opens actions beside the opener pressed: the opener and the press itself.
type Press = (open: HTMLElement, event: MouseEvent) => void;

// A grey plate: its name, its folder (and how many more a merged part has) and file count, on a button that opens its actions.
function plateOf(part: Part, files: number, press: Press): HTMLElement {
  const plate = text("div", "", "plate draft");
  plate.dataset.id = part.id;
  const where = part.paths.length > 1 ? `${part.paths[0]} +${part.paths.length - 1}` : (part.paths[0] ?? "");
  const open: HTMLButtonElement = pressable(text("button", "", "btn plate-open"), null, (event) => press(open, event));
  open.append(text("span", part.name, "plate-name"), text("span", `${where} · ${filesWord(files)}`, "plate-caption"));
  open.setAttribute("aria-expanded", "false");
  // A long folder is cut on the plate: its hint holds it whole, with every folder of a merged part.
  open.dataset.key = `scan ${part.id}`;
  hint(open, `${part.name}: ${part.paths.join(", ")} · ${filesWord(files)}\nMerge or split it`);
  plate.append(open);
  return plate;
}

// A zone's frame header (spec #855): its name and part count, on a button that opens its actions.
function frameHead(zone: Zone, parts: Part[], press: Press): HTMLElement {
  const head = text("div", "", "zone-head");
  const open: HTMLButtonElement = pressable(text("button", "", "btn plate-open"), null, (event) => press(open, event));
  open.append(text("span", zone.name, "plate-name"), text("span", counted(parts.length, "part", "parts"), "plate-count"));
  open.setAttribute("aria-expanded", "false");
  open.dataset.key = `scan zone ${zone.id}`;
  hint(open, `${zone.name}: a zone of ${listed(parts.map((part) => part.name))}\nPut it back as one part`);
  head.append(open);
  return head;
}

// Where `doc` is drawn, afresh: each zone open, its parts on its grid (`zoneGrid`) and its frame placed as a top-level item, as the Map view
// places a zone; `size` is a frame's for a zone and a plate's for a part, `zones` the zones holding a part, with their parts, `of` each
// part's zone.
function layout(doc: Doc) {
  const of = zoneOf(doc);
  const zones = doc.zones.map((zone) => ({ zone, parts: doc.parts.filter((part) => of[part.id] === zone.id) })).filter((each) => each.parts.length);
  const grids = zones.map(({ zone, parts }) => ({ id: zone.id, parts: parts.map((part) => part.id), inside: zoneGrid(parts.map((part) => part.id)) }));
  const inside = Object.fromEntries(grids.map((grid) => [grid.id, grid.inside]));
  // Use the compact grid when links join immediate neighbours. Otherwise keep
  // the link-aware placement so a line doesn't run through another plate.
  const compact = zoneGrid(doc.parts.map((part) => part.id));
  const adjacent = doc.links.every(({ from, to }) => {
    const a = own(compact, from), b = own(compact, to);
    return a && b && Math.abs(a.x - b.x) < 2 * plateSize.w && Math.abs(a.y - b.y) < 2 * plateSize.h;
  });
  const at = !zones.length && adjacent ? compact : placement(doc.parts, doc.links, {}, [], grids).at;
  openAt(at, grids.map((grid) => grid.id), inside);
  const size = (id: string) => {
    const grid = own(inside, id);
    return grid ? frameSize(grid) : plateSize;
  };
  return { at, size, zones, of };
}

const scanPositions = new WeakMap<HTMLElement, Record<string, Point>>();

// Carry the world origin in page coordinates across the change of panel and the live head.
export function scanCamera(body: HTMLElement) {
  const world = body.querySelector<HTMLElement>(".map-scan-canvas .map-world");
  const positions = world && scanPositions.get(world);
  if (!positions || !world.dataset.scale) return null;
  const { x, y } = world.getBoundingClientRect();
  return { x, y, scale: Number(world.dataset.scale), positions };
}

const refits = new WeakMap<HTMLElement, () => void>();

// Refits a canvas `plateCanvas` made to its size now, in this task. A resize observer waits for a frame, which snap's Chrome may draw late,
// so a panel that closed since the last fit could otherwise leave the plates where the narrower canvas put them until after the next read.
export const refitCanvas = (canvas: HTMLElement) => refits.get(canvas)?.();

// Fits `world`'s `boxes` to `canvas` in the task that drew it, once the caller has put it in the page, before any frame or press, and
// again whenever the canvas changes size, closing `menu`; a resize observer's call for the size it was fitted to does nothing.
function fitOnDraw(canvas: HTMLElement, world: HTMLElement, boxes: (Point & Size)[], menu: HTMLElement | null, previous: Camera | null) {
  let fitted = "";
  const fit = () => {
    const now = `${canvas.clientWidth}x${canvas.clientHeight}`;
    if (now === fitted) return;
    fitted = now;
    if (menu?.matches(":popover-open")) menu.hidePopover();
    if (!boxes.length) return;
    const box = {
      x0: Math.min(...boxes.map((b) => b.x - b.w / 2)), y0: Math.min(...boxes.map((b) => b.y - b.h / 2)),
      x1: Math.max(...boxes.map((b) => b.x + b.w / 2)), y1: Math.max(...boxes.map((b) => b.y + b.h / 2)),
    };
    // Leave a large map at reading size. Put even negative world coordinates within
    // native scroll reach, then scroll to the same point the scan was showing.
    const w = Math.max(canvas.clientWidth, box.x1 - box.x0 + 2 * gutter);
    const h = Math.max(canvas.clientHeight, box.y1 - box.y0 + 2 * gutter);
    const fittedCamera = fitCamera(box, { w, h }, gutter);
    const scale = previous?.scale ?? fittedCamera.scale;
    const area = canvas.getBoundingClientRect();
    const left = previous ? previous.x - area.left : fittedCamera.x;
    const top = previous ? previous.y - area.top : fittedCamera.y;
    const x = Math.max(left, gutter - box.x0 * scale);
    const y = Math.max(top, gutter - box.y0 * scale);
    world.dataset.scale = String(scale);
    world.style.transformOrigin = "0 0";
    world.style.transform = `translate(${x}px, ${y}px) scale(${scale})`;
    canvas.scrollLeft = x - left;
    canvas.scrollTop = y - top;
    previous = null;
  };
  refits.set(canvas, fit);
  const resized = new ResizeObserver(() => (canvas.isConnected ? fit() : resized.disconnect()));
  resized.observe(canvas);
  queueMicrotask(() => {
    if (canvas.isConnected) fit();
  });
}

/**
 * `doc`'s plates, each made by `plateOf`, each zone's open frame round its parts' plates (spec #855), its header made by `frameOf`, and the
 * lines, fitted to a canvas as soon as the caller has put it in the page, in the same task, and again whenever the canvas changes size;
 * `menu`, a popover the canvas holds, is closed by a fit that moves the plates. Fitted on its first frame instead, a canvas drawn by an
 * edit could close the actions opened on it before that frame, which snap's Chrome may draw late (`mapScanDissolved`). The
 * scan's grey plates and the Map draft's (#763) are placed the same way, afresh on each draw, a zone's parts on its grid at the Map view's
 * open-frame geometry, and each line ends at the frame of a zone it leaves, as the Map view's open zones' lines do. A frame is a
 * `.zone-frame` this sizes and places, its `data-id` and its `data-key` (`frame <zone id>`) the zone's, so a patch keeps it by zone; it
 * comes before its zone's plates, in its first part's place.
 */
export function plateCanvas(doc: Doc, plateOf: (part: Part) => HTMLElement, frameOf: (zone: Zone, parts: Part[]) => HTMLElement, menu: HTMLElement | null = null, previous: Camera | null = null): HTMLElement {
  const canvas = text("div", "", "map-scan-canvas");
  const world = text("div", "", "map-world");
  const links = svg("svg", { class: "map-links", "aria-hidden": "true" });
  const { at, size, zones, of } = layout(doc);
  scanPositions.set(world, at);
  const placed = (node: HTMLElement, id: string) => {
    const spot = at[id];
    if (spot) Object.assign(node.style, { left: `${spot.x}px`, top: `${spot.y}px` });
    return node;
  };
  const frameNode = (zone: Zone, parts: Part[]) => {
    const frame = text("div", "", "zone-frame");
    frame.dataset.id = zone.id;
    frame.dataset.key = `frame ${zone.id}`;
    const { w, h } = size(zone.id);
    Object.assign(frame.style, { width: `${w}px`, height: `${h}px` });
    frame.append(frameOf(zone, parts));
    return placed(frame, zone.id);
  };
  const drawn = new Set<string>();
  const nodes = doc.parts.flatMap((part) => {
    const zoned = zones.find(({ zone }) => zone.id === of[part.id]);
    if (!zoned) return [placed(plateOf(part), part.id)];
    if (drawn.has(zoned.zone.id)) return [];
    drawn.add(zoned.zone.id);
    return [frameNode(zoned.zone, zoned.parts), ...zoned.parts.map((each) => placed(plateOf(each), each.id))];
  });
  links.replaceChildren(...rolledLines(doc.links, of).flatMap((line) => {
    const [from, to] = [at[line.from], at[line.to]];
    if (!from || !to) return [];
    const [a, b] = [rimPoint(from, size(line.from), to), rimPoint(to, size(line.to), from)];
    return [svg("line", { class: "link", "data-link": line.ids.join(" "), x1: String(a.x), y1: String(a.y), x2: String(b.x), y2: String(b.y) })];
  }));
  world.append(links, ...nodes);
  canvas.append(world, ...(menu ? [menu] : []));
  // What the fit frames: each part outside a zone, and each zone's frame.
  const boxes = [...doc.parts.filter((part) => !(part.id in of)).map((part) => part.id), ...zones.map(({ zone }) => zone.id)].flatMap((id) => {
    const spot = at[id];
    return spot ? [{ ...spot, ...size(id) }] : [];
  });
  fitOnDraw(canvas, world, boxes, menu, previous);
  return canvas;
}

// The grey plates, the zones' frames and the lines; a plate's press, or a frame header's, opens its actions.
function drawCanvas(doc: Doc, scan: MapScan, acts: ScanActs): HTMLElement {
  // The actions of the plate last pressed: one popover in the top layer, beside its opener by the rule the badges' list follows (`style.css`).
  const menu = text("div", "", "menu map-scan-actions");
  menu.setAttribute("popover", "auto");
  menu.setAttribute("aria-label", "Change this part");
  let opener: HTMLElement | null = null;
  menu.addEventListener("toggle", (event) => {
    if ((event as ToggleEvent).newState === "closed") opener?.setAttribute("aria-expanded", "false");
  });
  const press = (fill: () => void): Press => (open, event) => {
    if (opener === open && menu.matches(":popover-open")) return menu.hidePopover();
    fill();
    // One opener says its actions are open, and anchors them (`style.css`): one a light dismiss closed may not have heard it yet.
    if (opener !== open) opener?.setAttribute("aria-expanded", "false");
    opener = open;
    menu.showPopover({ source: open });
    open.setAttribute("aria-expanded", "true");
    // A keyboard press (no pointer, `detail` 0) goes into the actions.
    if (event.detail === 0) menu.querySelector<HTMLElement>("select, button")?.focus();
  };
  return plateCanvas(
    doc,
    (part) => plateOf(part, own(scan.files, part.id) ?? 0, press(() => plateActions(menu, doc, scan, part.id, acts))),
    (zone, parts) => frameHead(zone, parts, press(() => zoneActions(menu, zone, parts, acts))),
    menu,
  );
}

// Draft the map, its time hint, and why it is muted when the run cannot start; it starts the drafting run (#762) with the skeleton
// (#763), and says why when the server refused it.
export function draftBlock(expectedMs: number | null | undefined, why: string | null, acts: Pick<ScanActs, "draft" | "refused">, estimate?: Figure | null, restoring = false): HTMLElement {
  const block = text("div", "", "map-scan-draft");
  block.dataset.key = "scan draft";
  const button = pressable(text("button", "Build my map", restoring ? "btn" : "btn primary"), null, () => {
    if (!isUnavailable(button)) acts.draft();
  });
  button.dataset.key = "scan draft button";
  const { line, share, warning } = buildUsage(estimate, draftTime(expectedMs));
  availability(button, share ?? "Build and save your map with Claude Code", why);
  block.append(button);
  if (why === null) {
    const usage = text("p", line, "run-cost map-scan-time");
    usage.dataset.key = "scan usage";
    if (warning) {
      const shareLine = text("span", "", "map-scan-share");
      for (const phrase of warning.split(/(?<=,) /)) shareLine.append(" ", text("span", phrase));
      usage.append(shareLine);
    }
    if (share) {
      usage.tabIndex = 0;
      hint(usage, share);
    }
    block.append(usage);
  }
  if (why !== null) block.append(text("p", why, "map-scan-why"));
  if (acts.refused) {
    const refused = text("p", `The build did not start: ${acts.refused}`, "map-scan-why");
    refused.dataset.key = "scan draft refused";
    refused.setAttribute("role", "status");
    block.append(refused);
  }
  return block;
}

// The copy-prompt for another agent: the skeleton, where to write the map and the check to pass. The copy reads the prompt as drawn, so a
// panel kept across an edit copies the edited skeleton.
function promptBlock(skeleton: string, leads: boolean): HTMLElement {
  const block = text("div", "", "map-scan-prompt");
  block.dataset.key = "scan prompt";
  const prompt = scanPrompt(skeleton);
  const row = text("div", "", "map-draft-row");
  const pre = text("pre", prompt, "map-draft");
  // The prompt is for an agent, with the skeleton's JSON in it: a page translator leaves it as it is.
  pre.setAttribute("translate", "no");
  const copy = copyButton("Copy the prompt", "Copy this prompt, to paste into your own agent in the project", () => row.querySelector("pre")?.textContent ?? prompt);
  copy.dataset.key = "scan copy";
  row.append(pre, copy);
  block.append(text("p", leads ? "Paste into your agent in the project:" : "Or paste into your agent in the project:", "empty"), row);
  return block;
}

// A drawer at the screen's right edge, light-dismissed, with its title and Close; `id` is the target of the buttons that open it.
function drawer(id: string, title: string, body: Node[]): HTMLElement {
  const pane = text("div", "", "map-scan-drawer");
  pane.id = id;
  pane.dataset.key = id;
  pane.setAttribute("popover", "auto");
  pane.setAttribute("aria-label", title);
  const head = text("div", "", "map-scan-drawer-head");
  const close = closeButton("Close this drawer; Build my map stays on the card", null, "map-scan-close");
  close.dataset.key = `${id} close`;
  close.setAttribute("popovertarget", id);
  close.setAttribute("popovertargetaction", "hide");
  head.append(text("h2", title, "map-scan-drawer-title"), close);
  pane.append(head, ...body);
  return pane;
}

// A button that opens the drawer `id`.
function opener(id: string, label: string, tip: string, className: string): HTMLButtonElement {
  const button = pressable(text("button", label, className), null);
  button.dataset.key = `${id} open`;
  button.setAttribute("popovertarget", id);
  hint(button, tip);
  return button;
}

// A drawer section: its heading, a line under it, and its body.
function section(key: string, heading: string, line: string | null, body: Node[]): HTMLElement {
  const node = text("section", "", "map-scan-sec");
  node.dataset.key = key;
  node.append(text("h3", heading, "map-scan-h"), ...(line ? [text("p", line, "map-scan-sub")] : []), ...body);
  return node;
}

// A chip: a folder's name, a few words after it, and its one button.
function chip(name: string, words: string, button: HTMLButtonElement, out = false): HTMLElement {
  const node = text("span", "", out ? "map-scan-chip out" : "map-scan-chip");
  const path = text("code", name);
  path.setAttribute("translate", "no");
  node.append(path, ...(words ? [text("span", words, "map-scan-count")] : []), button);
  return node;
}

// "Placed for you" (#1092, stories 5 and 10): a row a folder of loose files, saying where the scan's rule put it and why, or that the person
// chose, with a picker sent as soon as it changes: Off the map, Its own part, or a part the scan proposed that is still on the map; a copy's,
// Keep or Off the map. The picker reads its folder from itself, since `patch` keeps the first draw's listener, and says its choice in
// `data-choice`, which `drawScan` sets it to once patched.
function placedSection(doc: Doc, acts: ScanActs): HTMLElement | null {
  if (!acts.placed.length) return null;
  const into = doc.parts.filter((part) => acts.targets.includes(part.id));
  const rows = acts.placed.map((row, i) => {
    const node = text("div", "", "map-scan-row");
    node.dataset.key = `scan placed ${row.folder}`;
    const what = text("div", "", "map-scan-what");
    const label = row.folder ? row.folder.slice(0, -1) : "Root files";
    const name = text("code", label, "map-scan-name");
    name.setAttribute("translate", "no");
    what.append(name, text("span", row.copy ? "copy" : filesWord(row.files.length), "map-scan-count"), text("p", row.choice === row.place ? row.reason : "Your choice", "map-scan-sub map-scan-placed-why"));
    const pick = text("select", "", "field map-scan-placed-pick");
    pick.id = `map-scan-placed-${i}`;
    pick.name = "placed";
    pick.dataset.folder = row.folder;
    pick.dataset.choice = row.choice;
    pick.dataset.focus = `placed ${row.folder}`;
    const option = (words: string, value: string) => Object.assign(text("option", words), { value, defaultSelected: value === row.choice });
    if (row.copy) pick.append(option("Keep on the map", "keep"), option("Off the map", "off"));
    else pick.append(option("Off the map", "off"), option("Its own part", "new"), ...into.map((part) => option(`Into ${part.name}`, part.id)));
    pick.addEventListener("change", () => {
      panelFocus = pick.dataset.focus ?? null;
      acts.choose(pick.dataset.folder ?? "", pick.value);
    });
    const named = text("label", `Where ${label} goes`, "visually-hidden");
    named.htmlFor = pick.id;
    node.append(what, named, pick);
    return node;
  });
  return section("scan placed", "Placed for you", "Each folder went where it most likely belongs. Changes are saved on this machine.", rows);
}

// "Left out": the folders left out and the copies ticked, each with Undo, which puts its files back among the loose ones; a folder a placed
// row holds is changed in its row instead.
function goneSection(scan: MapScan, acts: ScanActs): HTMLElement | null {
  const placed = new Set(acts.placed.map((row) => row.folder));
  const all = [...ignoredFolders(scan).map((folder) => ({ folder, copy: false })), ...scan.ignore_candidates.filter((c) => c.ticked).map((c) => ({ folder: c.path, copy: true }))];
  const gone = all.filter(({ folder }) => !placed.has(folder));
  if (!gone.length) return null;
  const chips = text("div", "", "map-scan-chips");
  for (const { folder, copy } of gone) {
    const undo = pressable(text("button", "Undo", "btn quiet map-scan-chip-x"), null, () => {
      panelFocus = null;
      acts.edit(copy ? { kind: "ignore", folder, ignored: false } : { kind: "ignore-folder", folder, ignored: false });
    });
    undo.dataset.key = `scan undo ${folder}`;
    undo.dataset.focus = `undo ${folder}`;
    undo.setAttribute("aria-label", `Put ${folder} back in the map`);
    hint(undo, copy ? `Put ${folder} back in the map, as the scan proposed it` : `Put the files of ${folder} back among the loose ones`);
    chips.append(chip(folder.replace(/\/$/, ""), "", undo, true));
  }
  return section("scan gone", `Left out (${gone.length})`, null, [chips]);
}

// The Adjust drawer (#753, stories 7-10; #1092, story 10): where the loose files were placed, what is left out, and its foot.
function adjustBody(doc: Doc, scan: MapScan, acts: ScanActs): Node[] {
  const nodes: Node[] = [text("p", acts.placed.length ? "Optional. Everything already has a place." : "Optional. The draft works without this.", "map-scan-sub")];
  if (acts.note) {
    const note = text("p", `That change did not apply because ${acts.note}. Try again or build your map as it is.`, "map-scan-why");
    note.dataset.key = "scan failed";
    note.setAttribute("role", "status");
    nodes.push(note);
  }
  nodes.push(...[placedSection(doc, acts), goneSection(scan, acts)].filter((node) => node !== null));
  const languages = languagesLine(scan.read_languages, scan.unread_languages);
  const foot = text("div", "", "map-scan-foot");
  foot.dataset.key = "scan foot";
  if (doc.parts.length) foot.append(text("p", "Tip: press a part on the map to merge or split it.", "map-scan-sub"));
  if (languages) foot.append(text("p", languages, "map-scan-languages"));
  if (foot.childElementCount) nodes.push(foot);
  return nodes;
}

// The card above the plates (#753): the title, one line, Draft the map with its recommendation, and the two drawers' openers; when the run
// cannot start the copy-prompt's opener leads (story 12) and Draft the map is muted.
function panelOf(state: MapState, doc: Doc, scan: MapScan, acts: ScanActs): HTMLElement {
  const panel = text("aside", "", "map-scan-panel map-scan-card");
  panel.setAttribute("aria-label", "Free scan");
  const count = doc.parts.length;
  const id = (what: string) => `map-scan-${what}-${state.project.replace(/[^a-z0-9]/gi, "-")}`;
  const lead = text("p", !count ? "The scan found no code to propose parts from" : scan.run_unavailable === null ? `Claude can draft it from these ${count === 1 ? "part" : `${count} parts`}.` : "Give the prompt to your own agent.", "empty");
  lead.dataset.key = "scan lead";
  const restoring = state.backup === "available";
  const title = text("p", restoring ? "Your map is missing" : "No map yet", "map-empty-title");
  title.dataset.key = "scan title";
  // The zones the last edit removed (spec #855, "The one-part rule"), in a live region kept across draws, so its new words are read out;
  // the next edit's answer, or its failure, clears it.
  const dissolved = text("div", "", "map-scan-dissolved");
  dissolved.dataset.key = "scan dissolved";
  dissolved.setAttribute("aria-live", "polite");
  dissolved.append(...(acts.note ? [] : scan.dissolved).map(({ name, left }) => text("p", `${name} had ${left === 1 ? "one part" : "no parts"} left, so it is no longer a zone.`, "map-scan-why")));
  panel.append(title);
  const restore = pressable(text("button", "Restore your map", restoring ? "btn primary map-scan-own" : "btn link map-scan-link"), null, acts.restore);
  restore.dataset.key = "restore backup";
  hint(restore, "Put the last saved copy of system-map.json back in this checkout");
  if (restoring) {
    lead.textContent = "Bring back the last saved copy or build a new map.";
    panel.append(lead, restore);
  } else panel.append(lead);
  panel.append(scanWeekLine(), dissolved);
  if (acts.note) {
    const note = text("p", "A change did not apply. Open Adjust parts to see why.", "map-scan-why");
    note.setAttribute("role", "status");
    note.dataset.key = "scan failed card";
    panel.append(note);
  }
  const own = opener(id("own"), "Use your own agent", "Show a prompt to paste into your own agent in the project, instead of Build my map", scan.run_unavailable === null || restoring ? "btn link map-scan-link" : "btn primary map-scan-own");
  // How many loose files the scan placed, with a press to review them (#1092, story 9).
  const line = placedLine(acts.placed);
  if (line) {
    const placed = text("p", `${line} · `, "map-scan-sub map-scan-placed-line");
    placed.dataset.key = "scan placed line";
    placed.append(opener(id("adjust"), "Review", "See where each loose folder went, and change it", "btn link map-scan-link"));
    panel.append(placed);
  }
  const adjust = opener(id("adjust"), "Adjust parts (optional)", "See where the loose files went, and what is left out; You can build your map without adjusting parts", "btn link map-scan-link");
  const links = text("div", "", "map-scan-links");
  links.dataset.key = "scan links";
  if (state.backup === "set-aside") links.append(restore);
  const draft = draftBlock(scan.expected_ms, scan.run_unavailable, acts, scan.estimate, restoring);
  if (scan.run_unavailable === null) {
    links.append(adjust, own);
    panel.append(draft, links);
  } else {
    links.append(adjust);
    panel.append(own, draft, links);
  }
  panel.append(drawer(id("adjust"), "Adjust parts", adjustBody(doc, scan, acts)), drawer(id("own"), "Use your own agent", [promptBlock(scan.map, true)]));
  return panel;
}

/**
 * Draws `state`'s project's scan screen into `body`; a scan whose map does not read draws nothing and says false. A screen already drawn for
 * the project keeps its panel: the plates and lines are drawn again and the panel is patched, so its scroll and focus stay.
 */
export function drawScan(body: HTMLElement, state: MapState, scan: MapScan, acts: ScanActs): boolean {
  const doc = parseMap(scan.map);
  if (!doc.ok) return false;
  const panel = panelOf(state, doc, scan, acts);
  const key = `scan ${state.project}`;
  const drawn = body.firstElementChild;
  const same = drawn instanceof HTMLElement && drawn.classList.contains("map-scan") && drawn.dataset.key === key && body.childElementCount === 1;
  // A draw of the scan already drawn (a focus, a session's event) keeps its plates, and a plate's open actions with them.
  const canvas = same && canvasOf.get(drawn) === scan ? null : drawCanvas(doc, scan, acts);
  if (same) {
    if (canvas) drawn.querySelector(".map-scan-canvas")?.replaceWith(canvas);
    const kept = drawn.querySelector(".map-scan-panel");
    if (kept) patch(kept, [...panel.childNodes]);
    // A placed row's picker shows the row's choice, which a patch of its options' attributes may not select.
    for (const pick of drawn.querySelectorAll<HTMLSelectElement>(".map-scan-placed-pick")) pick.value = pick.dataset.choice ?? pick.value;
  } else {
    const screen = text("div", "", "map-scan scan-card");
    screen.dataset.key = key;
    screen.append(canvas ?? drawCanvas(doc, scan, acts), panel);
    body.replaceChildren(screen);
  }
  const week = readWeek(state, scan.map, (answer) => paintScanWeek(body, answer));
  if (week) paintScanWeek(body, week);
  canvasOf.set(body.firstElementChild as HTMLElement, scan);
  // A press that did not apply leaves its control where it was, focused.
  if (acts.note) panelFocus = null;
  if (canvas && panelFocus !== null) {
    const want = panelFocus;
    panelFocus = null;
    const open = body.querySelector<HTMLElement>(".map-scan-drawer:popover-open");
    const target = open?.querySelector<HTMLElement>(`[data-focus="${CSS.escape(want)}"]`) ?? open?.querySelector<HTMLElement>(".map-scan-close");
    target?.focus({ preventScroll: true });
  }
  if (canvas && focusAfter !== null) {
    const want = focusAfter;
    focusAfter = null;
    const plates = [...body.querySelectorAll<HTMLElement>(".map-scan-canvas .plate-open")];
    (plates.find((plate) => plate.dataset.key === want) ?? plates[0])?.focus({ preventScroll: true });
  }
  return true;
}
