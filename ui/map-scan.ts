// The scan screen (spec danielrispler/plotkeeper#753, "The free scan"; tickets #760, #761): a git repository with no map opens on its free scan. The
// proposed parts are solid plates, each with its folder and file count and the badge of the agents on it (#1562, `map-agents.ts`), with no fog
// or footprints, and the import links the readers computed are lines between them, below a card: the title, one line, Draft the map with its recommendation, and two drawers' openers.
// The card says how many loose files the scan's placement rule placed (spec #1092, "Placement"), and the Adjust drawer lists them, a row a
// folder with its reason and a choice to change it (Placed for you), and the folders left out; the other holds the copy-prompt for another agent. A plate's press opens its
// panel of facts (`map-here.ts`, #1564). The Adjust drawer has a row for each part and zone: Merge into… and Split by subfolders, or Back to one
// part. A zone (spec #855) is an open frame round its parts' plates, and its header's press opens the drawer at its row.
// Each edit goes to the server, which computes the lines again (`map_scan_edit`); its answer redraws the plates and lines and patches the
// panel in place, so the panel keeps its scroll and its focus. Only choices are saved. The skeleton is the value `map.ts` holds, the first draw chooses the layout, and the map camera frames them. `map-model.ts` holds its words.

import { readWeek } from "./map-week.js";
import { availability, closeButton, hint, isUnavailable, keyed, messageOf, patch, pressable, prose, svg, text } from "./dom.js";
import { UNREACHABLE } from "./transport.js";
import { buildTime, counted, frameSize, insideSpots, ignoredFolders, languagesLine, type MapDoc, openAt, own, parseMap, placement, type Point, plateSize, rimPoint, rolledLines, scanPrompt, organicLayout, unrecognisedLine, points, put, zoneOf } from "./map-model.js";
import { firstSurface, type MapSurface } from "./map-surface.js";
import { copyButton } from "./copy-button.js";
import { buildUsage, LARGE_ABOVE, withHover } from "./run-cost.js";
import type { MapDraft, MapScan, MapState, MapWeek, Placement, ScanEdit } from "./types.js";

type Doc = Extract<MapDoc, { ok: true }>;
type Part = Doc["parts"][number];
type Zone = Doc["zones"][number];
/**
 * What the scan screen's presses do: `edit` sends one edit to the server, `redraw` draws the screen again with no edit, and `note` is why the
 * last edit did not apply, or null; `draft`
 * starts the drafting run from the skeleton as the edits leave it (#763), and `refused` is why the last start was refused, or null.
 * `placed` is the loose files as placed for the person, `targets` the parts a row may go into (the scan's own, still on the map), and
 * `choose` moves a row (by its folder) to a choice of `PlacedRow`; `makeParts` gives each folder the scan did not recognise its own part.
 * `open` shows who is on a part (`map-here.ts`), whose commits come from the week, which `week` hears once a draw, null until it is read,
 * and again when it is.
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
  makeParts: () => void;
  open: (part: string) => void;
  week: (answer: MapWeek | null) => void;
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
 * A kept copy is already in the skeleton. Off ignores the whole copy, even when it holds parts. Other rows left off
 * use their own file paths if they hold parts or are the root. A new part or a chosen part takes the files via `home`.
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

const filesWord = (n: number) => `${n} ${n === 1 ? "file" : "files"}`;
// "a/, b/ and c/".
const listed = (items: string[]) => (items.length < 2 ? items.join("") : `${items.slice(0, -1).join(", ")} and ${items.at(-1)}`);
// Whether the first plate takes the focus once the next draw is in: the press that made the parts went with its message.
let focusFirst = false;
// The drawer's control to focus once the next scan is drawn, after a press took the pressed one away: its `data-focus`, or, with none
// such, the row now in the pressed row's place (`rowPlace`; none, -1), else the open drawer's Close.
let panelFocus: string | null = null;
let rowPlace = -1;
// The scan each screen's plates were drawn from.
const canvasOf = new WeakMap<HTMLElement, MapScan>();

// What a part's row in Adjust parts holds: Merge into… the other parts, and Split by subfolders, muted with a reason when its folders have
// none to split by.
function partActions(doc: Doc, scan: MapScan, id: string, acts: ScanActs): HTMLElement[] {
  const part = doc.parts.find((each) => each.id === id);
  if (!part) return [];
  const nodes: HTMLElement[] = [];
  const others = doc.parts.filter((each) => each.id !== id);
  if (others.length) {
    const merge = keyed(text("form", "", "map-scan-merge"), `scan merge-form ${id}`);
    const pick = text("select", "", "field map-scan-pick");
    pick.id = `map-scan-merge-${id}`;
    pick.name = "into";
    pick.required = true;
    // Keyed, so a part chosen here stays chosen while an edit elsewhere takes another out of the list.
    const option = (words: string, value: string) => keyed(Object.assign(text("option", words), { value }), `into ${value}`);
    pick.append(option("Merge into…", ""), ...others.map((other) => option(other.name, other.id)));
    const label = text("label", `Merge ${part.name} into`, "visually-hidden");
    label.htmlFor = pick.id;
    const go = Object.assign(pressable(text("button", "Merge", "btn small"), null), { type: "submit" });
    go.dataset.key = `scan merge ${id}`;
    // Rows open together hold the same words: each control's name says whose it is.
    go.setAttribute("aria-label", `Merge: ${part.name}`);
    hint(go, `Put ${part.name}'s folders into the part chosen; the lines are drawn again`);
    merge.append(label, pick, go);
    merge.addEventListener("submit", (event) => {
      event.preventDefault();
      if (!pick.value) return;
      panelFocus = `part:${pick.value}`;
      acts.edit({ kind: "merge", part: id, into: pick.value });
    });
    nodes.push(merge);
  }
  const into = own(scan.splits, id);
  const split = pressable(text("button", "Split by subfolders", "btn small"), null, () => {
    if (isUnavailable(split)) return;
    // A part whose every file goes to a subfolder's part is gone: its zone, or its first new part, is in its place.
    const row = split.closest(".map-scan-part");
    rowPlace = row ? [...(row.parentElement?.querySelectorAll(".map-scan-part") ?? [])].indexOf(row) : -1;
    panelFocus = `part:${id}`;
    acts.edit({ kind: "split", part: id });
  });
  split.dataset.key = `scan split ${id}`;
  split.setAttribute("aria-label", `Split by subfolders: ${part.name}`);
  // A part in no zone becomes a zone of its subfolders' parts; a zone's part adds them to its zone (spec #855).
  const words = id in zoneOf(doc) ? `Make a part of each of ${listed(into ?? [])}` : `Make a zone of ${listed(into ?? [])}`;
  availability(split, words, into ? null : "Its folders have no subfolders of code to split by");
  nodes.push(split);
  return nodes;
}

// What a zone's row holds (spec #855): Back to one part, which merges its parts into its first.
function zoneActions(zone: Zone, parts: Part[], acts: ScanActs): HTMLElement[] {
  const fold = pressable(text("button", "Back to one part", "btn small"), null, () => {
    panelFocus = `part:${parts[0]?.id}`;
    acts.edit({ kind: "fold", zone: zone.id });
  });
  fold.dataset.key = `scan fold ${zone.id}`;
  fold.setAttribute("aria-label", `Back to one part: ${zone.name}`);
  return [hint(fold, `Merge its ${parts.length} parts into one`)];
}

// The controls of each row of the screen drawn last, by the row's key. A row builds its own as it opens: each part lists every other.
let controls = new Map<string, () => HTMLElement[]>();
const fillRow = (row: HTMLDetailsElement) => {
  const body = row.querySelector(".map-scan-part-body");
  if (body && !body.childElementCount) body.append(...(controls.get(row.dataset.key ?? "")?.() ?? []));
};

// A row of Adjust parts, `key` its part or zone: its name and `words`, unfolding to its controls. `open` keeps one open across a draw.
type Row = { key: string; name: string; words: string; tip: string; inZone: boolean; actions: () => HTMLElement[] };
function adjustRow({ key, name, words, tip, inZone, actions }: Row, open: ReadonlySet<string>): HTMLElement {
  const row = keyed(text("details", "", `sheet-fold map-scan-part${inZone ? " in-zone" : ""}`), `adjust ${key}`);
  controls.set(`adjust ${key}`, actions);
  const head = text("summary", "", "sheet-fold-summary");
  head.dataset.key = `adjust ${key} head`;
  head.dataset.focus = key;
  hint(head, tip);
  head.append(text("span", name, "map-scan-name"), text("span", words, "sheet-fold-value map-scan-count"));
  row.append(head, text("div", "", "sheet-fold-body map-scan-part-body"));
  if (open.has(`adjust ${key}`)) {
    row.open = true;
    fillRow(row);
  }
  row.addEventListener("toggle", () => row.open && fillRow(row));
  return row;
}

// "Parts" (#1564): a row for each part, and for each zone before its parts, with what changes it.
function partsSection(doc: Doc, scan: MapScan, acts: ScanActs, open: ReadonlySet<string>): HTMLElement | null {
  controls = new Map();
  if (!doc.parts.length) return null;
  const of = zoneOf(doc);
  const partRow = (part: Part) => adjustRow({
    key: `part:${part.id}`, name: part.name, words: `${part.paths.join(", ")} · ${filesWord(own(scan.files, part.id) ?? 0)}`, tip: `Merge or split ${part.name}`,
    inZone: part.id in of, actions: () => partActions(doc, scan, part.id, acts),
  }, open);
  const drawn = new Set<string>();
  const rows = doc.parts.flatMap((part) => {
    const zone = doc.zones.find((each) => each.id === of[part.id]);
    if (!zone) return [partRow(part)];
    if (drawn.has(zone.id)) return [];
    drawn.add(zone.id);
    const parts = doc.parts.filter((each) => of[each.id] === zone.id);
    const row = adjustRow({
      key: `zone:${zone.id}`, name: zone.name, words: `Zone of ${counted(parts.length, "part", "parts")}`, tip: `Change the zone ${zone.name}`,
      inZone: false, actions: () => zoneActions(zone, parts, acts),
    }, open);
    return [row, ...parts.map(partRow)];
  });
  return section("scan parts", "Parts", "Merge a part into another, split it by its subfolders, or put a zone back as one part.", rows);
}

// Opens Adjust parts at the row of `key`, for the control `from` on the map, which has the focus back once it closes. A keyboard press (no
// pointer, `detail` 0) goes into the row.
function openAdjust(from: HTMLElement, key: string, byKeyboard: boolean) {
  const pane = from.closest(".map-scan")?.querySelector<HTMLElement>(".map-scan-adjust");
  const row = pane?.querySelector<HTMLDetailsElement>(`[data-key="${CSS.escape(`adjust ${key}`)}"]`);
  if (!pane || !row) return;
  if (!pane.matches(":popover-open")) pane.showPopover({ source: from });
  row.open = true;
  fillRow(row);
  row.scrollIntoView({ block: "nearest" });
  if (byKeyboard) row.querySelector("summary")?.focus({ preventScroll: true });
}

// A plate: its name, its folder (and how many more a merged part has) and file count, on a button that opens its panel, and the slot of
// what stands on it.
function plateOf(part: Part, files: number, acts: ScanActs): HTMLElement {
  const plate = text("div", "", "plate draft");
  plate.dataset.id = part.id;
  const where = part.paths.length > 1 ? `${part.paths[0]} +${part.paths.length - 1}` : (part.paths[0] ?? "");
  const open = pressable(text("button", "", "btn plate-open"), null, () => acts.open(part.id));
  open.append(text("span", part.name, "plate-name"), text("span", `${where} · ${filesWord(files)}`, "plate-caption"));
  // A long folder is cut on the plate: its hint holds it whole, with every folder of a merged part.
  open.dataset.key = `scan ${part.id}`;
  hint(open, `${part.name}: ${part.paths.join(", ")} · ${filesWord(files)}\nShow who is on it`);
  plate.append(open, text("div", "", "plate-chips"));
  return plate;
}

// A zone's frame header (spec #855): its name and part count, on a button that opens Adjust parts at the zone's row.
function frameHead(zone: Zone, parts: Part[]): HTMLElement {
  const head = text("div", "", "zone-head");
  const open: HTMLButtonElement = pressable(text("button", "", "btn plate-open"), null, (event) => openAdjust(open, `zone:${zone.id}`, event.detail === 0));
  open.append(text("span", zone.name, "plate-name"), text("span", counted(parts.length, "part", "parts"), "plate-count"));
  open.setAttribute("aria-haspopup", "dialog");
  open.dataset.key = `scan zone ${zone.id}`;
  hint(open, `${zone.name}: a zone of ${listed(parts.map((part) => part.name))}\nChange it in Adjust parts`);
  head.append(open);
  return head;
}

type Spots = ReturnType<typeof organicLayout> & { at: Record<string, Point> };
const scanPositions = new WeakMap<HTMLElement, Spots>();

// Anchor a changing frame at its corner. A dissolved zone's survivor keeps its
// world centre. A split that keeps the original part anchors the new frame on it.
function editedSpots(doc: Doc, grids: { id: string; parts: string[] }[], previous: Spots) {
  const loose = new Set(doc.parts.map(part => part.id));
  const save = Object.fromEntries(Object.entries(previous.at).filter(([id]) => loose.has(id)));
  const zones = grids.map(({ id, parts }) => {
    const before = own(previous.inside, id);
    const { at: inside } = insideSpots(parts, before);
    const center = own(previous.save, id);
    const size = frameSize(inside);
    const anchor = parts.find(part => own(save, part));
    if (before && center) {
      const old = frameSize(before);
      put(save, id, { x: center.x + (size.w - old.w) / 2, y: center.y + (size.h - old.h) / 2 });
    } else if (anchor) {
      const point = own(save, anchor), offset = own(inside, anchor);
      if (point && offset) put(save, id, { x: point.x - offset.x + size.w / 2, y: point.y - offset.y + size.h / 2 });
    }
    for (const part of parts) delete save[part];
    return { id, parts, inside };
  });
  const added = placement(doc.parts, doc.links, save, [], zones).save;
  return { save: { ...save, ...added }, inside: Object.fromEntries(zones.map(zone => [zone.id, zone.inside])) };
}

export function mapCanvas() {
  const canvas = text("div", "", "map-canvas");
  canvas.tabIndex = 0;
  canvas.setAttribute("aria-label", "Map canvas");
  canvas.setAttribute("role", "region");
  return canvas;
}

// Only the world positions pass to the live layout. The camera belongs to the canvas.
export function scanSpots(canvas: HTMLElement) {
  const world = canvas.querySelector<HTMLElement>(".map-world");
  return world ? scanPositions.get(world) : undefined;
}

// Keep the canvas and its navigation listeners when the build replaces the scan.
export function showWorld(canvas: HTMLElement, next: HTMLElement) {
  canvas.replaceChildren(...next.childNodes);
  canvas.dataset.parts = next.dataset.parts;
}

// The scan and build draw the same open frames and plates. A build patches
// the keyed children of the world as each writer lands.
export function plateCanvas(body: HTMLElement, doc: Doc, previous: HTMLElement | null, plateOf: (part: Part) => HTMLElement, frameOf: (zone: Zone, parts: Part[]) => HTMLElement, stored?: MapDraft["layout"]): HTMLElement {
  const canvas = mapCanvas();
  const world = text("div", "", "map-world");
  const links = svg("svg", { class: "map-links", "aria-hidden": "true" });
  const of = zoneOf(doc);
  const zones = doc.zones.map(zone => ({ zone, parts: doc.parts.filter(part => of[part.id] === zone.id) })).filter(each => each.parts.length);
  const grids = zones.map(({ zone, parts }) => ({ id: zone.id, parts: parts.map(part => part.id) }));
  const open = new Set(grids.map(grid => grid.id));
  canvas.dataset.parts = doc.parts.map(({ id }) => of[id] ? `${id}@${of[id]}` : id).join(" ");
  const prior = previous && scanSpots(previous);
  const choose = () => {
    if (prior) return previous.dataset.parts === canvas.dataset.parts ? prior : editedSpots(doc, grids, prior);
    if (stored) return {
      save: points(stored.positions),
      inside: Object.fromEntries(Object.entries(stored.inside).map(([id, spots]) => [id, points(spots)])),
    };
    return organicLayout(doc.parts, doc.links, grids, open, { w: body.clientWidth, h: body.clientHeight });
  };
  const { save, inside } = choose();
  const at = { ...save };
  openAt(at, open, inside);
  scanPositions.set(world, { at, save, inside });
  const size = (id: string) => {
    const grid = own(inside, id);
    return grid ? frameSize(grid) : plateSize;
  };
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
  canvas.append(world);
  return canvas;
}

// The plates, the zones' frames and the lines.
const drawCanvas = (body: HTMLElement, doc: Doc, scan: MapScan, acts: ScanActs, previous: HTMLElement | null = null): HTMLElement =>
  plateCanvas(body, doc, previous, (part) => plateOf(part, own(scan.files, part.id) ?? 0, acts), frameHead);

// Draft the map, its time hint, and why it is muted when the run cannot start; it starts the drafting run (#762) with the skeleton
// (#763), and says why when the server refused it.
export function draftBlock(
  scan: Pick<MapScan, "ms_per_part" | "estimate" | "ignore_candidates">,
  parts: { paths: string[] }[],
  why: string | null,
  acts: Pick<ScanActs, "draft" | "refused">,
  restoring = false,
): HTMLElement {
  const block = text("div", "", "map-scan-draft");
  block.dataset.key = "scan draft";
  const button = pressable(text("button", "Explain my map", restoring ? "btn" : "btn primary"), null, () => {
    if (!isUnavailable(button)) acts.draft();
  });
  button.dataset.key = "scan draft button";
  const { estimate, ms_per_part: msPerPart } = scan;
  const copies = scan.ignore_candidates.map((c) => c.path);
  const ordinary = parts.filter(({ paths }) => paths.some((path) => !copies.some((folder) => path.startsWith(folder))));
  const { line, share, warning } = buildUsage(estimate, buildTime(parts.length, msPerPart), ordinary.length > LARGE_ABOVE);
  availability(button, share ?? "Say what each part does, with Claude Code, and save the map", why);
  block.append(button);
  if (why === null) {
    const usage = text("p", line, "run-cost map-scan-time");
    usage.dataset.key = "scan usage";
    if (warning) usage.append(text("span", " " + warning, "map-scan-share"));
    block.append(withHover(usage, share));
  }
  if (why !== null) block.append(text("p", why, "map-scan-why"));
  if (acts.refused) {
    const refused = text("p", `It did not start: ${acts.refused}`, "map-scan-why");
    refused.dataset.key = "scan draft refused";
    refused.setAttribute("role", "status");
    block.append(refused);
  }
  return block;
}

// The languages line under Explain my map: no element when every unread language has no imports (or none is unread).
function languagesNote(scan: MapScan): HTMLElement[] {
  const line = languagesLine(scan.unread_languages);
  if (!line) return [];
  const note = text("p", line, "map-scan-languages");
  note.dataset.key = "scan languages";
  return [note];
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

// A drawer at the screen's right edge, light-dismissed, with its title and Close; `id` is the target of the buttons that open it. Closing
// it gives the focus back to what opened it, or, once an edit made in it took that away, such as a zone's header, to its own opener.
function drawer(id: string, title: string, body: Node[], className = ""): HTMLElement {
  const pane = text("div", "", `map-scan-drawer ${className}`.trim());
  let inside = false;
  pane.addEventListener("beforetoggle", (event) => {
    if ((event as ToggleEvent).newState === "closed") inside = pane.contains(document.activeElement);
  });
  pane.addEventListener("toggle", (event) => {
    if ((event as ToggleEvent).newState !== "closed" || !inside) return;
    // Chrome leaves the focus on the control it hid until it next draws.
    if (document.activeElement !== document.body && !pane.contains(document.activeElement)) return;
    [...(pane.parentElement?.querySelectorAll<HTMLElement>(".map-scan-links [popovertarget]") ?? [])].find((each) => each.getAttribute("popovertarget") === pane.id)?.focus({ preventScroll: true });
  });
  pane.id = id;
  pane.dataset.key = id;
  pane.setAttribute("popover", "auto");
  pane.setAttribute("aria-label", title);
  const head = text("div", "", "map-scan-drawer-head");
  const close = closeButton("Close this drawer", null, "map-scan-close");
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
  const off = text("p", "Off the map: no part, and its changes don't show.", "map-scan-sub");
  return section("scan placed", "Placed for you", "Each folder went where it most likely belongs. Changes are saved on this machine.", [off, ...rows]);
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

// The Adjust drawer (#753, stories 7-10; #1092, story 10; #1564): where the loose files were placed, what is left out, and the parts.
function adjustBody(doc: Doc, scan: MapScan, acts: ScanActs, open: ReadonlySet<string>): Node[] {
  const nodes: Node[] = [text("p", acts.placed.length ? "Optional. Everything already has a place." : "Optional. The draft works without this.", "map-scan-sub")];
  if (acts.note) {
    const note = text("p", `That change did not apply because ${acts.note}. Try again, or explain the map as it is.`, "map-scan-why");
    note.dataset.key = "scan failed";
    note.setAttribute("role", "status");
    nodes.push(note);
  }
  nodes.push(...[placedSection(doc, acts), goneSection(scan, acts), partsSection(doc, scan, acts, open)].filter((node) => node !== null));
  return nodes;
}

// A line about what the scan proposes: its folders and extensions, in backticks, are code a page translator leaves as they are.
function proposed(words: string, className: string, key: string): HTMLElement {
  const line = prose("p", words);
  line.className = className;
  line.dataset.key = key;
  for (const code of line.querySelectorAll("code")) code.setAttribute("translate", "no");
  return line;
}

// The card's lead: how many parts were found, or Restore's, with its button `restore`, when a lost map has a copy. With no part, what the scan
// saw instead of code, and one press to make parts of it (#1403, "No part").
function leadOf(count: number, scan: MapScan, acts: ScanActs, restore: HTMLElement | null): HTMLElement[] {
  const unseen = count ? null : unrecognisedLine(scan.unrecognised);
  const found = count ? `${counted(count, "part", "parts")} found` : (unseen ?? "The scan found no code to propose parts from");
  const nodes = restore ? [proposed("Bring back the last saved copy, or explain this map.", "empty", "scan lead"), restore] : [proposed(found, "empty", "scan lead")];
  if (!unseen) return nodes;
  if (restore) nodes.push(proposed(unseen, "map-scan-sub", "scan unrecognised"));
  const make = pressable(text("button", "Make parts from these folders", restore || scan.run_unavailable !== null ? "btn map-scan-own" : "btn primary map-scan-own"), null, () => {
    // The press goes with the message, so the focus goes to the first part made.
    focusFirst = true;
    acts.makeParts();
  });
  make.dataset.key = "scan make parts";
  hint(make, "Give each of these folders its own part; Adjust parts can change it");
  return [...nodes, make];
}

// The card above the plates (#753): the title, one line, Draft the map with its recommendation, and the two drawers' openers; when the run
// cannot start the copy-prompt's opener leads (story 12) and Draft the map is muted.
function panelOf(state: MapState, doc: Doc, scan: MapScan, acts: ScanActs, open: ReadonlySet<string>): HTMLElement {
  const panel = text("aside", "", "map-scan-panel map-scan-card glass");
  panel.setAttribute("aria-label", "Free scan");
  const count = doc.parts.length;
  const id = (what: string) => `map-scan-${what}-${state.project.replace(/[^a-z0-9]/gi, "-")}`;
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
  panel.append(...leadOf(count, scan, acts, restoring ? restore : null));
  panel.append(dissolved);
  if (acts.note) {
    const note = text("p", "A change did not apply. Open Adjust parts to see why.", "map-scan-why");
    note.setAttribute("role", "status");
    note.dataset.key = "scan failed card";
    panel.append(note);
  }
  const own = opener(id("own"), "Use your own agent", "Show a prompt to paste into your own agent in the project, instead of Explain my map", scan.run_unavailable === null || restoring ? "btn link map-scan-link" : "btn primary map-scan-own");
  // How many loose files the scan placed, with a press to review them (#1092, story 9).
  const line = placedLine(acts.placed);
  if (line) {
    const placed = text("p", `${line} · `, "map-scan-sub map-scan-placed-line");
    placed.dataset.key = "scan placed line";
    placed.append(opener(id("adjust"), "Review", "See where each loose folder went, and change it", "btn link map-scan-link"));
    panel.append(placed);
  }
  const adjust = opener(id("adjust"), "Adjust parts (optional)", "See where the loose files went, and what is left out; You can explain your map without adjusting parts", "btn link map-scan-link");
  const links = text("div", "", "map-scan-links");
  links.dataset.key = "scan links";
  if (state.backup === "set-aside") links.append(restore);
  const why = count ? scan.run_unavailable : ["No parts yet", scan.run_unavailable].filter((each) => each !== null).join(". ");
  const draft = draftBlock(scan, doc.parts, why, acts, restoring);
  draft.append(...languagesNote(scan));
  if (scan.run_unavailable === null) {
    links.append(adjust, own);
    panel.append(draft, links);
  } else {
    links.append(adjust);
    panel.append(own, draft, links);
  }
  panel.append(drawer(id("adjust"), "Adjust parts", adjustBody(doc, scan, acts, open), "map-scan-adjust"), drawer(id("own"), "Use your own agent", [promptBlock(scan.map, true)]));
  return panel;
}

// The focus after an edit's answer: in the open drawer, whose pressed control the answer may have taken away, or on the first part made.
function focusAfterEdit(body: HTMLElement) {
  if (panelFocus !== null) {
    const [want, at] = [panelFocus, rowPlace];
    [panelFocus, rowPlace] = [null, -1];
    const open = body.querySelector<HTMLElement>(".map-scan-drawer:popover-open");
    const target = open?.querySelector<HTMLElement>(`[data-focus="${CSS.escape(want)}"]`)
      ?? open?.querySelectorAll<HTMLElement>(".map-scan-part > summary")[at]
      ?? open?.querySelector<HTMLElement>(".map-scan-close");
    target?.focus({ preventScroll: true });
    target?.scrollIntoView({ block: "nearest" });
  }
  if (focusFirst) {
    focusFirst = false;
    body.querySelector<HTMLElement>(".map-canvas .plate-open")?.focus({ preventScroll: true });
  }
}

/**
 * Draws `state`'s project's scan screen into `body`; a scan whose map does not read draws nothing and gives null, else the surface drawn. A screen already drawn for
 * the project keeps its panel: the plates and lines are drawn again and the panel is patched, so its scroll and focus stay.
 */
export function drawScan(body: HTMLElement, state: MapState, scan: MapScan, acts: ScanActs): MapSurface | null {
  const doc = parseMap(scan.map);
  if (!doc.ok) return null;
  const key = `scan ${state.project}`;
  const drawn = body.firstElementChild;
  const same = drawn instanceof HTMLElement && drawn.classList.contains("map-scan") && drawn.dataset.key === key && body.childElementCount === 1;
  const unfolded = new Set(same ? [...drawn.querySelectorAll<HTMLElement>(".map-scan-part[open]")].map((row) => row.dataset.key ?? "") : []);
  const panel = panelOf(state, doc, scan, acts, unfolded);
  // A draw of the scan already drawn (a focus, a session's event) keeps its plates.
  const current = same ? drawn.querySelector<HTMLElement>(".map-canvas") : null;
  const canvas = same && canvasOf.get(drawn) === scan ? null : drawCanvas(body, doc, scan, acts, current);
  if (same) {
    if (canvas && current) showWorld(current, canvas);
    const kept = drawn.querySelector(".map-scan-panel");
    if (kept) patch(kept, [...panel.childNodes]);
    // A placed row's picker shows the row's choice, which a patch of its options' attributes may not select.
    for (const pick of drawn.querySelectorAll<HTMLSelectElement>(".map-scan-placed-pick")) pick.value = pick.dataset.choice ?? pick.value;
  } else {
    const screen = text("div", "", "map-scan scan-card");
    screen.dataset.key = key;
    screen.append(canvas ?? drawCanvas(body, doc, scan, acts), panel);
    body.replaceChildren(screen);
  }
  acts.week(readWeek(state, scan.map, acts.week));
  canvasOf.set(body.firstElementChild as HTMLElement, scan);
  // A press that did not apply leaves its control where it was, focused.
  if (acts.note) [panelFocus, rowPlace] = [null, -1];
  if (canvas) focusAfterEdit(body);
  const shown = body.querySelector<HTMLElement>(".map-canvas");
  return shown && firstSurface("scan", state.project, scan.map, doc, shown);
}
