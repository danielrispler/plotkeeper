import { readWeek } from "./map-week.js";
import { availability, closeButton, element, held, hint, isUnavailable, keyed, messageOf, patch, pressable, prose, svg, text } from "./dom.js";
import { UNREACHABLE } from "./transport.js";
import { buildTime, counted, frameSize, insideSpots, ignoredFolders, openAt, own, parseMap, placement, plateSize, rimPoint, rolledLines, scanPrompt, organicLayout, unrecognisedLine, points, put, zoneOf } from "./map-model.js";
import { firstSurface } from "./map-surface.js";
import { copyButton } from "./copy-button.js";
import { buildUsage, LARGE_ABOVE, withHover } from "./run-cost.js";
export const placedRows = (placements) => placements.map((placement) => ({ ...placement, choice: placement.place }));
export function restorePlacements(rows, saved, targets) {
    let dropped = null;
    for (const [folder, choice] of Object.entries(saved)) {
        const row = rows.find((each) => each.folder === folder);
        const label = folder || "Root files";
        if (!row)
            dropped ??= `${label} no longer needs a placement`;
        else if (choice === "off" || (row.copy ? choice === "keep" : choice === "new" || targets.includes(choice)))
            row.choice = choice;
        else
            dropped ??= `the previous choice for ${label} is no longer available`;
    }
    return dropped;
}
export function placedEdits(rows) {
    return rows.flatMap((row) => {
        if (row.copy)
            return row.choice === "off" ? [{ kind: "ignore", folder: row.folder, ignored: true }] : [];
        if (!row.files.length)
            return [];
        if (row.choice === "off")
            return [row.holds_parts || !row.folder ? { kind: "off-files", files: row.files } : { kind: "ignore-folder", folder: row.folder, ignored: true }];
        return [{ kind: "home", files: row.files, part: row.choice === "new" ? null : row.choice }];
    });
}
export async function replayScan(base, rows, edits, send) {
    let scan = base;
    let failed = null;
    const kept = [];
    const placed = placedEdits(rows);
    for (const [i, edit] of [...placed, ...edits].entries()) {
        try {
            scan = await send(scan.map, edit);
            if (i >= placed.length)
                kept.push(edit);
        }
        catch (why) {
            if (messageOf(why) === UNREACHABLE)
                throw why;
            failed ??= messageOf(why);
        }
    }
    return { scan, kept, failed };
}
export function placedLine(rows) {
    const files = rows.reduce((sum, row) => sum + row.files.length, 0);
    if (!files)
        return null;
    const parts = rows.filter((row) => !row.copy && row.choice === "new").length;
    return `${filesWord(files).replace(" ", " loose ")} placed for you${parts ? ` (${counted(parts, "new part", "new parts")})` : ""}`;
}
const filesWord = (n) => `${n} ${n === 1 ? "file" : "files"}`;
const listed = (items) => (items.length < 2 ? items.join("") : `${items.slice(0, -1).join(", ")} and ${items.at(-1)}`);
let focusFirst = false;
let panelFocus = null;
let rowPlace = -1;
const canvasOf = new WeakMap();
function partActions(doc, scan, id, acts) {
    const part = doc.parts.find((each) => each.id === id);
    if (!part)
        return [];
    const nodes = [];
    const others = doc.parts.filter((each) => each.id !== id);
    if (others.length) {
        const merge = keyed(text("form", "", "map-scan-merge"), `scan merge-form ${id}`);
        const pick = text("select", "", "field map-scan-pick");
        pick.id = `map-scan-merge-${id}`;
        pick.name = "into";
        pick.required = true;
        const option = (words, value) => keyed(Object.assign(text("option", words), { value }), `into ${value}`);
        pick.append(option("Merge into…", ""), ...others.map((other) => option(other.name, other.id)));
        const label = text("label", `Merge ${part.name} into`, "visually-hidden");
        label.htmlFor = pick.id;
        const go = Object.assign(pressable(text("button", "Merge", "btn small"), null), { type: "submit" });
        go.dataset.key = `scan merge ${id}`;
        go.setAttribute("aria-label", `Merge: ${part.name}`);
        hint(go, `Put ${part.name}'s folders into the part chosen; the lines are drawn again`);
        merge.append(label, pick, go);
        merge.addEventListener("submit", (event) => {
            event.preventDefault();
            if (!pick.value)
                return;
            panelFocus = `part:${pick.value}`;
            acts.edit({ kind: "merge", part: id, into: pick.value });
        });
        nodes.push(merge);
    }
    const into = own(scan.splits, id);
    const split = pressable(text("button", "Split by subfolders", "btn small"), null, () => {
        if (isUnavailable(split))
            return;
        const row = split.closest(".map-scan-part");
        rowPlace = row ? [...(row.parentElement?.querySelectorAll(".map-scan-part") ?? [])].indexOf(row) : -1;
        panelFocus = `part:${id}`;
        acts.edit({ kind: "split", part: id });
    });
    split.dataset.key = `scan split ${id}`;
    split.setAttribute("aria-label", `Split by subfolders: ${part.name}`);
    const words = id in zoneOf(doc) ? `Make a part of each of ${listed(into ?? [])}` : `Make a zone of ${listed(into ?? [])}`;
    availability(split, words, into ? null : "Its folders have no subfolders of code to split by");
    nodes.push(split);
    return nodes;
}
function zoneActions(zone, parts, acts) {
    const fold = pressable(text("button", "Back to one part", "btn small"), null, () => {
        panelFocus = `part:${parts[0]?.id}`;
        acts.edit({ kind: "fold", zone: zone.id });
    });
    fold.dataset.key = `scan fold ${zone.id}`;
    fold.setAttribute("aria-label", `Back to one part: ${zone.name}`);
    return [hint(fold, `Merge its ${parts.length} parts into one`)];
}
let controls = new Map();
const fillRow = (row) => {
    const body = row.querySelector(".map-scan-part-body");
    if (body && !body.childElementCount)
        body.append(...(controls.get(row.dataset.key ?? "")?.() ?? []));
};
function adjustRow({ key, name, words, tip, inZone, actions }, open) {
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
function partsSection(doc, scan, acts, open) {
    controls = new Map();
    if (!doc.parts.length)
        return null;
    const of = zoneOf(doc);
    const partRow = (part) => adjustRow({
        key: `part:${part.id}`, name: part.name, words: `${part.paths.join(", ")} · ${filesWord(own(scan.files, part.id) ?? 0)}`, tip: `Merge or split ${part.name}`,
        inZone: part.id in of, actions: () => partActions(doc, scan, part.id, acts),
    }, open);
    const drawn = new Set();
    const rows = doc.parts.flatMap((part) => {
        const zone = doc.zones.find((each) => each.id === of[part.id]);
        if (!zone)
            return [partRow(part)];
        if (drawn.has(zone.id))
            return [];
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
function openAdjust(from, key, byKeyboard) {
    const pane = from.closest(".map-scan")?.querySelector(".map-scan-adjust");
    const row = pane?.querySelector(`[data-key="${CSS.escape(`adjust ${key}`)}"]`);
    if (!pane || !row)
        return;
    if (!pane.matches(":popover-open"))
        pane.showPopover({ source: from });
    row.open = true;
    fillRow(row);
    row.scrollIntoView({ block: "nearest" });
    if (byKeyboard)
        row.querySelector("summary")?.focus({ preventScroll: true });
}
function plateOf(part, files, acts) {
    const plate = text("div", "", "plate draft");
    plate.dataset.id = part.id;
    const where = part.paths.length > 1 ? `${part.paths[0]} +${part.paths.length - 1}` : (part.paths[0] ?? "");
    const open = pressable(text("button", "", "btn plate-open"), null, () => acts.open(part.id));
    open.append(text("span", part.name, "plate-name"), text("span", `${where} · ${filesWord(files)}`, "plate-caption"));
    open.dataset.key = `scan ${part.id}`;
    hint(open, `${part.name}: ${part.paths.join(", ")} · ${filesWord(files)}\nShow who is on it`);
    plate.append(open, text("div", "", "plate-chips"));
    return plate;
}
function frameHead(zone, parts) {
    const head = text("div", "", "zone-head");
    const open = pressable(text("button", "", "btn plate-open"), null, (event) => openAdjust(open, `zone:${zone.id}`, event.detail === 0));
    open.append(text("span", zone.name, "plate-name"), text("span", counted(parts.length, "part", "parts"), "plate-count"));
    open.setAttribute("aria-haspopup", "dialog");
    open.dataset.key = `scan zone ${zone.id}`;
    hint(open, `${zone.name}: a zone of ${listed(parts.map((part) => part.name))}\nChange it in Adjust parts`);
    head.append(open);
    return head;
}
const scanPositions = new WeakMap();
function editedSpots(doc, grids, previous) {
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
        }
        else if (anchor) {
            const point = own(save, anchor), offset = own(inside, anchor);
            if (point && offset)
                put(save, id, { x: point.x - offset.x + size.w / 2, y: point.y - offset.y + size.h / 2 });
        }
        for (const part of parts)
            delete save[part];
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
export function scanSpots(canvas) {
    const world = canvas.querySelector(".map-world");
    return world ? scanPositions.get(world) : undefined;
}
export function showWorld(canvas, next) {
    canvas.replaceChildren(...next.childNodes);
    canvas.dataset.parts = next.dataset.parts;
}
export function plateCanvas(body, doc, previous, plateOf, frameOf, stored) {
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
        if (prior)
            return previous.dataset.parts === canvas.dataset.parts ? prior : editedSpots(doc, grids, prior);
        if (stored)
            return {
                save: points(stored.positions),
                inside: Object.fromEntries(Object.entries(stored.inside).map(([id, spots]) => [id, points(spots)])),
            };
        return organicLayout(doc.parts, doc.links, grids, open, { w: body.clientWidth, h: body.clientHeight });
    };
    const { save, inside } = choose();
    const at = { ...save };
    openAt(at, open, inside);
    scanPositions.set(world, { at, save, inside });
    const size = (id) => {
        const grid = own(inside, id);
        return grid ? frameSize(grid) : plateSize;
    };
    const placed = (node, id) => {
        const spot = at[id];
        if (spot)
            Object.assign(node.style, { left: `${spot.x}px`, top: `${spot.y}px` });
        return node;
    };
    const frameNode = (zone, parts) => {
        const frame = text("div", "", "zone-frame");
        frame.dataset.id = zone.id;
        frame.dataset.key = `frame ${zone.id}`;
        const { w, h } = size(zone.id);
        Object.assign(frame.style, { width: `${w}px`, height: `${h}px` });
        frame.append(frameOf(zone, parts));
        return placed(frame, zone.id);
    };
    const drawn = new Set();
    const nodes = doc.parts.flatMap((part) => {
        const zoned = zones.find(({ zone }) => zone.id === of[part.id]);
        if (!zoned)
            return [placed(plateOf(part), part.id)];
        if (drawn.has(zoned.zone.id))
            return [];
        drawn.add(zoned.zone.id);
        return [frameNode(zoned.zone, zoned.parts), ...zoned.parts.map((each) => placed(plateOf(each), each.id))];
    });
    links.replaceChildren(...rolledLines(doc.links, of).flatMap((line) => {
        const [from, to] = [at[line.from], at[line.to]];
        if (!from || !to)
            return [];
        const [a, b] = [rimPoint(from, size(line.from), to), rimPoint(to, size(line.to), from)];
        return [svg("line", { class: "link", "data-link": line.ids.join(" "), x1: String(a.x), y1: String(a.y), x2: String(b.x), y2: String(b.y) })];
    }));
    world.append(links, ...nodes);
    canvas.append(world);
    return canvas;
}
const drawCanvas = (body, doc, scan, acts, previous = null) => plateCanvas(body, doc, previous, (part) => plateOf(part, own(scan.files, part.id) ?? 0, acts), frameHead);
export function draftBlock(scan, parts, why, acts) {
    const block = keyed(text("div", "", "map-scan-draft"), "scan draft");
    const button = pressable(text("button", "Explain my map", "btn small"), null, () => {
        if (!isUnavailable(button))
            acts.draft();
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
        if (warning)
            usage.append(text("span", " " + warning, "map-scan-share"));
        block.append(withHover(usage, share));
    }
    else
        block.append(text("p", why, "map-scan-why"));
    return block;
}
function promptBlock(skeleton) {
    const block = text("div", "", "map-scan-prompt");
    block.dataset.key = "scan prompt";
    const prompt = scanPrompt(skeleton);
    const row = text("div", "", "map-draft-row");
    const pre = text("pre", prompt, "map-draft");
    pre.setAttribute("translate", "no");
    const copy = copyButton("Copy the prompt", "Copy this prompt, to paste into your own agent in the project", () => row.querySelector("pre")?.textContent ?? prompt);
    copy.dataset.key = "scan copy";
    row.append(pre, copy);
    block.append(text("p", "Paste into your agent in the project:", "empty"), row);
    return block;
}
function drawer(id, title, body, className = "") {
    const pane = text("div", "", `map-scan-drawer ${className}`.trim());
    let inside = false;
    pane.addEventListener("beforetoggle", (event) => {
        if (event.newState === "closed")
            inside = pane.contains(document.activeElement);
    });
    pane.addEventListener("toggle", (event) => {
        if (event.newState !== "closed" || !inside)
            return;
        if (document.activeElement !== document.body && !pane.contains(document.activeElement))
            return;
        element("map-more").focus({ preventScroll: true });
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
function opener(id, label, tip, className) {
    const button = pressable(text("button", label, className), null);
    button.dataset.key = `${id} open`;
    button.setAttribute("popovertarget", id);
    hint(button, tip);
    return button;
}
function section(key, heading, line, body) {
    const node = text("section", "", "map-scan-sec");
    node.dataset.key = key;
    node.append(text("h3", heading, "map-scan-h"), ...(line ? [text("p", line, "map-scan-sub")] : []), ...body);
    return node;
}
function chip(name, words, button, out = false) {
    const node = text("span", "", out ? "map-scan-chip out" : "map-scan-chip");
    const path = text("code", name);
    path.setAttribute("translate", "no");
    node.append(path, ...(words ? [text("span", words, "map-scan-count")] : []), button);
    return node;
}
function placedSection(doc, acts) {
    if (!acts.placed.length)
        return null;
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
        const option = (words, value) => Object.assign(text("option", words), { value, defaultSelected: value === row.choice });
        if (row.copy)
            pick.append(option("Keep on the map", "keep"), option("Off the map", "off"));
        else
            pick.append(option("Off the map", "off"), option("Its own part", "new"), ...into.map((part) => option(`Into ${part.name}`, part.id)));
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
function goneSection(scan, acts) {
    const placed = new Set(acts.placed.map((row) => row.folder));
    const all = [...ignoredFolders(scan).map((folder) => ({ folder, copy: false })), ...scan.ignore_candidates.filter((c) => c.ticked).map((c) => ({ folder: c.path, copy: true }))];
    const gone = all.filter(({ folder }) => !placed.has(folder));
    if (!gone.length)
        return null;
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
const failedWords = (why) => `That change did not apply because ${why}. Try again, or explain the map as it is.`;
function adjustBody(doc, scan, acts, open) {
    const placed = placedLine(acts.placed);
    const nodes = [text("p", placed ? `Optional. Everything already has a place: ${placed}.` : "Optional. The draft works without this.", "map-scan-sub")];
    const dissolved = keyed(text("div", "", "map-scan-dissolved"), "scan dissolved");
    dissolved.setAttribute("aria-live", "polite");
    dissolved.append(...(acts.note ? [] : scan.dissolved).map(({ name, left }) => text("p", `${name} had ${left === 1 ? "one part" : "no parts"} left, so it is no longer a zone.`, "map-scan-why")));
    nodes.push(dissolved);
    if (acts.note)
        nodes.push(keyed(text("p", failedWords(acts.note), "map-scan-why"), "scan failed"));
    nodes.push(...[placedSection(doc, acts), goneSection(scan, acts), partsSection(doc, scan, acts, open)].filter((node) => node !== null));
    return nodes;
}
function proposed(words, className, key) {
    const line = prose("p", words);
    line.className = className;
    line.dataset.key = key;
    for (const code of line.querySelectorAll("code"))
        code.setAttribute("translate", "no");
    return line;
}
const drawerId = (state, what) => `map-scan-${what}-${state.project.replace(/[^a-z0-9]/gi, "-")}`;
export function openScanDrawer(what, from) {
    const pane = element("map-body").querySelector(what === "own" ? ".map-scan-own-agent" : ".map-scan-adjust");
    if (pane && !pane.matches(":popover-open"))
        pane.showPopover({ source: from });
}
function headOf(state, doc, scan, acts) {
    if (scan.run_unavailable === null)
        return draftBlock(scan, doc.parts, doc.parts.length ? null : "No parts yet", acts);
    const block = keyed(text("div", "", "map-scan-draft"), "scan own agent");
    block.append(opener(drawerId(state, "own"), "Use your own agent", "Show a prompt to paste into your own agent in the project, instead of Explain my map", "btn small"), text("p", scan.run_unavailable, "map-scan-why"));
    return block;
}
const refusedWords = (why) => `It did not start: ${why}`;
function boxOf(state, doc, scan, acts) {
    const restoring = state.backup === "available";
    const nodes = [];
    const title = (words) => keyed(text("p", words, "map-empty-title"), "scan title");
    if (restoring) {
        const restore = pressable(text("button", "Restore your map", "btn primary map-scan-own"), null, acts.restore);
        restore.dataset.key = "restore backup";
        hint(restore, "Put the last saved copy of system-map.json back in this checkout");
        nodes.push(title("Your map is missing"), proposed("Bring back the last saved copy, or explain this map.", "empty", "scan lead"), restore);
    }
    if (!doc.parts.length) {
        const unseen = unrecognisedLine(scan.unrecognised);
        if (!restoring)
            nodes.push(title("No map yet"));
        nodes.push(proposed(unseen ?? "The scan found no code to propose parts from", "empty", "scan no part"));
        if (unseen) {
            const make = pressable(text("button", "Make parts from these folders", restoring ? "btn map-scan-own" : "btn primary map-scan-own"), null, () => {
                focusFirst = true;
                acts.makeParts();
            });
            make.dataset.key = "scan make parts";
            nodes.push(hint(make, "Give each of these folders its own part; Adjust parts can change it"));
        }
    }
    if (acts.refused)
        nodes.push(keyed(text("p", refusedWords(acts.refused), "map-scan-why"), "scan draft refused"));
    if (acts.note) {
        nodes.push(keyed(text("p", "A change did not apply. Open Adjust parts to see why.", "map-scan-why"), "scan failed box"), opener(drawerId(state, "adjust"), "Adjust parts", "See why, and try it again", "btn small map-scan-own"));
    }
    if (!nodes.length)
        return null;
    const box = keyed(text("aside", "", "map-scan-box glass"), "scan box");
    box.setAttribute("aria-label", "Before you go on");
    box.append(...nodes);
    return box;
}
function overCanvas(state, doc, scan, acts, open) {
    const said = [acts.refused && refusedWords(acts.refused), acts.note && failedWords(acts.note)].filter((each) => !!each).join(" ");
    const status = keyed(text("p", said, "visually-hidden"), "scan status");
    status.setAttribute("role", "status");
    const box = boxOf(state, doc, scan, acts);
    return [
        ...(box ? [box] : []),
        status,
        drawer(drawerId(state, "adjust"), "Adjust parts", adjustBody(doc, scan, acts, open), "map-scan-adjust"),
        drawer(drawerId(state, "own"), "Use your own agent", [promptBlock(scan.map)], "map-scan-own-agent"),
    ];
}
function focusAfterEdit(body) {
    if (panelFocus !== null) {
        const [want, at] = [panelFocus, rowPlace];
        [panelFocus, rowPlace] = [null, -1];
        const open = body.querySelector(".map-scan-drawer:popover-open");
        const target = open?.querySelector(`[data-focus="${CSS.escape(want)}"]`)
            ?? open?.querySelectorAll(".map-scan-part > summary")[at]
            ?? open?.querySelector(".map-scan-close");
        target?.focus({ preventScroll: true });
        target?.scrollIntoView({ block: "nearest" });
    }
    if (focusFirst) {
        focusFirst = false;
        body.querySelector(".map-canvas .plate-open")?.focus({ preventScroll: true });
    }
}
export function drawScan(body, state, scan, acts) {
    const doc = parseMap(scan.map);
    if (!doc.ok)
        return null;
    const key = `scan ${state.project}`;
    const drawn = body.firstElementChild;
    const same = drawn instanceof HTMLElement && drawn.classList.contains("map-scan") && drawn.dataset.key === key && body.childElementCount === 1;
    const unfolded = new Set(same ? [...drawn.querySelectorAll(".map-scan-part[open]")].map((row) => row.dataset.key ?? "") : []);
    const over = overCanvas(state, doc, scan, acts, unfolded);
    patch(element("map-explain"), [headOf(state, doc, scan, acts)]);
    const current = same ? drawn.querySelector(".map-canvas") : null;
    const canvas = same && canvasOf.get(drawn) === scan ? null : drawCanvas(body, doc, scan, acts, current);
    if (same && current) {
        if (canvas)
            showWorld(current, canvas);
        patch(drawn, [held(current), ...over]);
        for (const pick of drawn.querySelectorAll(".map-scan-placed-pick"))
            pick.value = pick.dataset.choice ?? pick.value;
    }
    else {
        const screen = text("div", "", "map-scan");
        screen.dataset.key = key;
        screen.append(canvas ?? drawCanvas(body, doc, scan, acts), ...over);
        body.replaceChildren(screen);
    }
    acts.week(readWeek(state, scan.map, acts.week));
    canvasOf.set(body.firstElementChild, scan);
    if (acts.note)
        [panelFocus, rowPlace] = [null, -1];
    if (canvas)
        focusAfterEdit(body);
    else if (acts.note)
        focusFirst = false;
    const shown = body.querySelector(".map-canvas");
    return shown && firstSurface("scan", state.project, scan.map, doc, shown);
}
