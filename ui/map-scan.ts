// The scan screen (spec danielrispler/plotkeeper#753, "The free scan"; tickets #760, #761): a git repository with no map opens on its free scan. The
// proposed parts are grey plates, each with its folder and file count, with no fog, badges or footprints, and the import links the readers
// computed are lines between them, below a card: the title, one line, Draft the map with its recommendation, and two drawers' openers.
// The Adjust drawer holds the skeleton's optional edits (the folders with no code and the copies to leave out, the loose code to give a part by
// top-level folder, and the folders left out); the other holds the copy-prompt for another agent. A plate's press opens its
// Merge into… and Split by subfolders; a zone (spec #855) is an open frame round its parts' plates, and its header's press opens Back to one
// part. Each edit goes to the server, which computes the lines again (`map_scan_edit`); its answer redraws the
// plates and lines and patches the panel in place, so the panel keeps its scroll and its focus. Nothing here is saved: the skeleton is the
// value `map.ts` holds, the plates are placed afresh on each draw, and the camera only fits them in the canvas. `map-model.ts` holds its words.

import { availability, hint, isUnavailable, patch, pressable, svg, text } from "./dom.js";
import { fitCamera } from "./map-camera.js";
import { counted, draftTime, frameSize, ignoredFolders, languagesLine, looseAreas, type LooseArea, type MapDoc, openAt, own, parseMap, placement, type Point, type Size, plateSize, rimPoint, rolledLines, scanPrompt, zoneGrid, zoneOf } from "./map-model.js";
import { copyButton } from "./copy-button.js";
import type { MapScan, MapState, ScanEdit } from "./types.js";

type Doc = Extract<MapDoc, { ok: true }>;
type Part = Doc["parts"][number];
type Zone = Doc["zones"][number];
/**
 * What the scan screen's presses do: `edit` sends one edit to the server, `redraw` draws the screen again with no edit, and `note` is why the
 * last edit did not apply, or null; `draft`
 * starts the drafting run from the skeleton as the edits leave it (#763), and `refused` is why the last start was refused, or null.
 */
export type ScanActs = { edit: (edit: ScanEdit) => void; redraw: () => void; note: string | null; draft: () => void; refused: string | null };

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
// The folders the person kept in the map against the leave-out suggestion, as "<project> <folder>".
const kept = new Set<string>();
// What the latest draw offered to leave out: a kept button's press reads it, since `patch` keeps the first draw's listener.
let latest: { leave: LooseArea[]; copies: { path: string }[] } = { leave: [], copies: [] };

// A plate's actions: Merge into… the other parts, and Split by subfolders, muted with a reason when its folders have none to split by.
function plateActions(menu: HTMLElement, doc: Doc, scan: MapScan, id: string, acts: ScanActs) {
  const part = doc.parts.find((each) => each.id === id);
  if (!part) return;
  const close = () => menu.hidePopover();
  const nodes: HTMLElement[] = [text("p", part.name, "map-scan-actions-title")];
  const others = doc.parts.filter((each) => each.id !== id);
  if (others.length) {
    const merge = text("form", "", "map-scan-merge");
    const pick = text("select", "", "map-scan-pick");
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

// A press that opens actions beside `anchor`: the opener pressed and the press itself.
type Press = (anchor: HTMLElement, open: HTMLElement, event: MouseEvent) => void;

// A grey plate: its name, its folder (and how many more a merged part has) and file count, on a button that opens its actions.
function plateOf(part: Part, files: number, press: Press): HTMLElement {
  const plate = text("div", "", "plate draft");
  plate.dataset.id = part.id;
  const where = part.paths.length > 1 ? `${part.paths[0]} +${part.paths.length - 1}` : (part.paths[0] ?? "");
  const open: HTMLButtonElement = pressable(text("button", "", "btn plate-open"), null, (event) => press(plate, open, event));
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
  const open: HTMLButtonElement = pressable(text("button", "", "btn plate-open"), null, (event) => press(head, open, event));
  open.append(text("span", zone.name, "plate-name"), text("span", counted(parts.length, "part", "parts"), "plate-count"));
  open.setAttribute("aria-expanded", "false");
  open.dataset.key = `scan zone ${zone.id}`;
  hint(open, `${zone.name}: a zone of ${listed(parts.map((part) => part.name))}\nPut it back as one part`);
  head.append(open);
  return head;
}

// Places an open `menu` under `anchor`'s box on the screen (a plate's, or a frame's header), over it when there is no room below, always
// inside the window.
function placeBeside(menu: HTMLElement, anchor: HTMLElement) {
  const box = anchor.getBoundingClientRect();
  const [w, h, room] = [menu.offsetWidth, menu.offsetHeight, 8];
  const below = box.bottom + room + h <= window.innerHeight - room;
  menu.style.left = `${Math.max(room, Math.min(box.left, window.innerWidth - w - room))}px`;
  menu.style.top = `${Math.max(room, below ? box.bottom + room : box.top - room - h)}px`;
}

// Where `doc` is drawn, afresh: each zone open, its parts on its grid (`zoneGrid`) and its frame placed as a top-level item, as the Map view
// places a zone; `size` is a frame's for a zone and a plate's for a part, `zones` the zones holding a part, with their parts, `of` each
// part's zone.
function layout(doc: Doc) {
  const of = zoneOf(doc);
  const zones = doc.zones.map((zone) => ({ zone, parts: doc.parts.filter((part) => of[part.id] === zone.id) })).filter((each) => each.parts.length);
  const grids = zones.map(({ zone, parts }) => ({ id: zone.id, parts: parts.map((part) => part.id), inside: zoneGrid(parts.map((part) => part.id)) }));
  const inside = Object.fromEntries(grids.map((grid) => [grid.id, grid.inside]));
  const { at } = placement(doc.parts, doc.links, {}, [], grids);
  openAt(at, grids.map((grid) => grid.id), inside);
  const size = (id: string) => {
    const grid = own(inside, id);
    return grid ? frameSize(grid) : plateSize;
  };
  return { at, size, zones, of };
}

// Fits `world`'s `boxes` to `canvas` in the task that drew it, once the caller has put it in the page, before any frame or press, and
// again whenever the canvas changes size, closing `menu`; a resize observer's call for the size it was fitted to does nothing.
function fitOnDraw(canvas: HTMLElement, world: HTMLElement, boxes: (Point & Size)[], menu: HTMLElement | null) {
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
    const { scale, x, y } = fitCamera(box, { w: canvas.clientWidth, h: canvas.clientHeight }, gutter);
    world.style.transformOrigin = "0 0";
    world.style.transform = `translate(${x}px, ${y}px) scale(${scale})`;
  };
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
export function plateCanvas(doc: Doc, plateOf: (part: Part) => HTMLElement, frameOf: (zone: Zone, parts: Part[]) => HTMLElement, menu: HTMLElement | null = null): HTMLElement {
  const canvas = text("div", "", "map-scan-canvas");
  const world = text("div", "", "map-world");
  const links = svg("svg", { class: "map-links", "aria-hidden": "true" });
  const { at, size, zones, of } = layout(doc);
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
  fitOnDraw(canvas, world, boxes, menu);
  return canvas;
}

// The grey plates, the zones' frames and the lines; a plate's press, or a frame header's, opens its actions.
function drawCanvas(doc: Doc, scan: MapScan, acts: ScanActs): HTMLElement {
  // The actions of the plate last pressed: one popover in the top layer, placed by the plate's box on the screen, as the badges' list is.
  const menu = text("div", "", "menu map-scan-actions");
  menu.setAttribute("popover", "auto");
  menu.setAttribute("aria-label", "Change this part");
  let opener: HTMLElement | null = null;
  menu.addEventListener("toggle", (event) => {
    if ((event as ToggleEvent).newState === "closed") opener?.setAttribute("aria-expanded", "false");
  });
  const press = (fill: () => void): Press => (anchor, open, event) => {
    if (opener === open && menu.matches(":popover-open")) return menu.hidePopover();
    fill();
    opener = open;
    menu.showPopover({ source: open });
    open.setAttribute("aria-expanded", "true");
    placeBeside(menu, anchor);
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

// Draft the map, its time hint, and why it is muted when `claude` was not found; it starts the drafting run (#762) with the skeleton
// (#763), and says why when the server refused it.
function draftBlock(parts: number, claude: boolean, acts: ScanActs): HTMLElement {
  const block = text("div", "", "map-scan-draft");
  block.dataset.key = "scan draft";
  const button = pressable(text("button", "Draft the map", "btn primary"), null, () => {
    if (!isUnavailable(button)) acts.draft();
  });
  button.dataset.key = "scan draft button";
  const why = claude ? null : "Needs the claude CLI, which is not on your PATH.";
  availability(button, "Name and describe these parts with Claude Code, in the background, on your Claude Code plan; nothing is written until you accept", why);
  block.append(button);
  if (claude) block.append(text("p", `Recommended · ${draftTime(parts).toLowerCase()}`, "map-scan-time"));
  if (why) block.append(text("p", why, "map-scan-why"));
  if (acts.refused) {
    const refused = text("p", `Draft the map did not start: ${acts.refused}`, "map-scan-why");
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
  const close = pressable(text("button", "✕", "btn quiet map-scan-close"), null);
  close.dataset.key = `${id} close`;
  close.setAttribute("popovertarget", id);
  close.setAttribute("popovertargetaction", "hide");
  close.setAttribute("aria-label", `Close ${title}`);
  hint(close, "Close this drawer; Draft the map stays on the card");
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

// A chip's ×, which keeps `folder` in the map against the suggestion: a folder needs no edit, and the redraw moves it among the code; a copy's
// `edit` unticks what is unticked already, and its answer draws the chip away.
const body = () => document.getElementById("map-body") ?? document.body;
function keepButton(state: MapState, folder: string, words: string, edit: ScanEdit | null, acts: ScanActs): HTMLButtonElement {
  const keep = pressable(text("button", "×", "btn quiet map-scan-chip-x"), null, () => {
    kept.add(`${state.project} ${folder}`);
    const focus = () => {
      const open = body().querySelector(".map-scan-drawer:popover-open");
      (open?.querySelector<HTMLElement>("[data-focus='leave all']") ?? open?.querySelector<HTMLElement>(".map-scan-close"))?.focus({ preventScroll: true });
    };
    if (edit) {
      panelFocus = "leave all";
      acts.edit(edit);
    } else {
      acts.redraw();
      focus();
    }
  });
  keep.dataset.key = `scan keep ${folder}`;
  keep.setAttribute("aria-label", `Keep ${folder} in the map`);
  hint(keep, words);
  return keep;
}

// "Recommended: leave out" (#753, story 7): the folders with no code and the copies as chips, and one press that leaves them all out.
function leaveSection(state: MapState, leave: LooseArea[], copies: { path: string }[], acts: ScanActs): HTMLElement | null {
  if (!leave.length && !copies.length) return null;
  const chips = text("div", "", "map-scan-chips");
  for (const area of leave) {
    const keep = keepButton(state, area.folder, `Keep ${area.folder} in the map: it moves down among the folders to give a part`, null, acts);
    chips.append(chip(area.label, filesWord(area.files.length), keep));
  }
  for (const candidate of copies) {
    const keep = keepButton(state, candidate.path, `${candidate.path} looks like a copy of other code; this keeps it in the map`, { kind: "ignore", folder: candidate.path, ignored: false }, acts);
    chips.append(chip(candidate.path.replace(/\/$/, ""), "copy", keep));
  }
  const count = leave.length + copies.length;
  const all = pressable(text("button", count === 1 ? "Leave it out" : `Leave out these ${count}`, "btn primary map-scan-all"), null, () => {
    const now = latest;
    // A second press while the first one's edits are on their way sends nothing again.
    latest = { leave: [], copies: [] };
    const first = now.leave[0]?.folder ?? now.copies[0]?.path;
    panelFocus = first ? `undo ${first}` : null;
    for (const area of now.leave) acts.edit({ kind: "ignore-folder", folder: area.folder, ignored: true });
    for (const candidate of now.copies) acts.edit({ kind: "ignore", folder: candidate.path, ignored: true });
  });
  all.dataset.key = "scan leave all";
  all.dataset.focus = "leave all";
  hint(all, "Leave these folders out of the map: no part needs their files");
  return section("scan leave", "Recommended: leave out", "No code here: docs, settings, assets, copies.", [chips, all]);
}

// "Code no part holds yet" (#753, story 8): one row a top-level folder, with a part picker that sends `home` as soon as it changes.
function giveSection(doc: Doc, give: LooseArea[], acts: ScanActs): HTMLElement | null {
  if (!give.length) return null;
  const rows = give.map((area, i) => {
    const row = text("div", "", "map-scan-row");
    row.dataset.key = `scan give ${area.folder}`;
    const what = text("div", "", "map-scan-what");
    const name = text("code", area.label, "map-scan-name");
    name.setAttribute("translate", "no");
    what.append(name, text("span", `${filesWord(area.files.length)}${area.code ? "" : " · no code"}`, "map-scan-count"));
    const pick = text("select", "", "map-scan-pick");
    pick.id = `map-scan-give-${i}`;
    pick.name = "part";
    pick.dataset.focus = `give ${area.folder}`;
    pick.dataset.files = JSON.stringify(area.files);
    pick.dataset.folder = area.folder;
    const out = area.muted ? [] : [Object.assign(text("option", "Leave out of the map"), { value: "out" })];
    pick.append(Object.assign(text("option", "Leave as is"), { value: "-" }), Object.assign(text("option", "New part"), { value: "" }), ...doc.parts.map((part) => Object.assign(text("option", part.name), { value: part.id })), ...out);
    const label = text("label", `Part for ${area.label}`, "visually-hidden");
    label.htmlFor = pick.id;
    // The row's files and folder are read from the picker, so a picker `patch` keeps sends what the latest draw listed.
    pick.addEventListener("change", () => {
      if (pick.value === "-") return;
      const picks = [...(pick.closest(".map-scan-sec")?.querySelectorAll<HTMLSelectElement>(".map-scan-pick") ?? [])];
      const at = picks.indexOf(pick);
      const next = picks[at + 1] ?? picks[at - 1];
      panelFocus = next?.dataset.focus ?? null;
      const folder = pick.dataset.folder ?? "";
      if (pick.value === "out") acts.edit({ kind: "ignore-folder", folder, ignored: true });
      else acts.edit({ kind: "home", files: JSON.parse(pick.dataset.files ?? "[]") as string[], part: pick.value || null });
    });
    row.append(what, label, pick);
    return row;
  });
  return section("scan give", "Code no part holds yet", "Pick a part, or leave it as it is.", rows);
}

// "Left out": the folders left out and the copies ticked, each with Undo, which puts its files back among the loose ones.
function goneSection(scan: MapScan, acts: ScanActs): HTMLElement | null {
  const gone = [...ignoredFolders(scan).map((folder) => ({ folder, copy: false })), ...scan.ignore_candidates.filter((c) => c.ticked).map((c) => ({ folder: c.path, copy: true }))];
  if (!gone.length) return null;
  const chips = text("div", "", "map-scan-chips");
  for (const { folder, copy } of gone) {
    const undo = pressable(text("button", "Undo", "btn quiet map-scan-chip-x"), null, () => {
      panelFocus = "leave all";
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

// The Adjust drawer (#753, stories 7-10), by recommendation: what to leave out, the code to give a part, what is left out, and its foot.
function adjustBody(state: MapState, doc: Doc, scan: MapScan, acts: ScanActs): Node[] {
  const areas = looseAreas([...scan.loose_files, ...scan.loose_tests], doc.parts);
  const isKept = (folder: string) => kept.has(`${state.project} ${folder}`);
  const leave = areas.filter((area) => area.leave && !isKept(area.folder));
  const give = areas.filter((area) => !leave.includes(area));
  const copies = scan.ignore_candidates.filter((candidate) => !candidate.ticked && !isKept(candidate.path));
  latest = { leave, copies };
  const nodes: Node[] = [text("p", "Optional. The draft works without this.", "map-scan-sub")];
  if (acts.note) {
    const note = text("p", `That change did not apply: ${acts.note}. Try it again, or draft the map as it is.`, "map-scan-why");
    note.dataset.key = "scan failed";
    note.setAttribute("role", "status");
    nodes.push(note);
  }
  nodes.push(...[leaveSection(state, leave, copies, acts), giveSection(doc, give, acts), goneSection(scan, acts)].filter((node) => node !== null));
  const languages = languagesLine(scan.read_languages, scan.unread_languages);
  const foot = text("div", "", "map-scan-foot");
  foot.dataset.key = "scan foot";
  if (doc.parts.length) foot.append(text("p", "Tip: press a plate on the map to merge or split it.", "map-scan-sub"));
  if (languages) foot.append(text("p", languages, "map-scan-languages"));
  if (foot.childElementCount) nodes.push(foot);
  return nodes;
}

// The card above the plates (#753): the title, one line, Draft the map with its recommendation, and the two drawers' openers; without
// `claude` the copy-prompt's opener leads (story 12) and Draft the map is muted.
function panelOf(state: MapState, doc: Doc, scan: MapScan, acts: ScanActs): HTMLElement {
  const panel = text("aside", "", "map-scan-panel map-scan-card");
  panel.setAttribute("aria-label", "Free scan");
  const count = doc.parts.length;
  const id = (what: string) => `map-scan-${what}-${state.project.replace(/[^a-z0-9]/gi, "-")}`;
  const lead = text("p", !count ? "The scan found no code to propose parts from." : scan.claude ? `Claude can draft it from these ${count === 1 ? "part" : `${count} parts`}.` : "Give the prompt to your own agent.", "empty");
  lead.dataset.key = "scan lead";
  const title = text("p", "No map yet", "map-empty-title");
  title.dataset.key = "scan title";
  // The zones the last edit removed (spec #855, "The one-part rule"), in a live region kept across draws, so its new words are read out;
  // the next edit's answer, or its failure, clears it.
  const dissolved = text("div", "", "map-scan-dissolved");
  dissolved.dataset.key = "scan dissolved";
  dissolved.setAttribute("aria-live", "polite");
  dissolved.append(...(acts.note ? [] : scan.dissolved).map(({ name, left }) => text("p", `${name} had ${left === 1 ? "one part" : "no parts"} left, so it is no longer a zone.`, "map-scan-why")));
  panel.append(title, lead, dissolved);
  if (acts.note) {
    const note = text("p", "A change did not apply; the drawer says why.", "map-scan-why");
    note.dataset.key = "scan failed card";
    panel.append(note);
  }
  const own = opener(id("own"), "Use your own agent", "Show a prompt to paste into your own agent in the project, instead of Draft the map", scan.claude ? "btn link map-scan-link" : "btn primary map-scan-own");
  const adjust = opener(id("adjust"), "Adjust parts (optional)", "Leave out folders with no code, and give loose code a part; Draft the map needs none of it", "btn link map-scan-link");
  const links = text("div", "", "map-scan-links");
  links.dataset.key = "scan links";
  if (scan.claude) {
    links.append(adjust, own);
    panel.append(draftBlock(count, true, acts), links);
  } else {
    links.append(adjust);
    panel.append(own, draftBlock(count, false, acts), links);
  }
  panel.append(drawer(id("adjust"), "Adjust parts", adjustBody(state, doc, scan, acts)), drawer(id("own"), "Use your own agent", [promptBlock(scan.map, true)]));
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
    // A kept box the person ticked says the skeleton's tick again, as an edit that did not apply leaves it.
    // A picker the person changed shows the skeleton's choice again, as a change that did not apply leaves it.
    for (const pick of drawn.querySelectorAll<HTMLSelectElement>(".map-scan-drawer .map-scan-pick")) pick.value = "-";
  } else {
    const screen = text("div", "", "map-scan scan-card");
    screen.dataset.key = key;
    screen.append(canvas ?? drawCanvas(doc, scan, acts), panel);
    body.replaceChildren(screen);
  }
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
