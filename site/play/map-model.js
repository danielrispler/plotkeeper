import { messageOf } from "./dom.js";
import { isObject } from "./settings.js";
export const points = (spots = {}) => Object.fromEntries(Object.entries(spots).map(([id, [x, y]]) => [id, { x, y }]));
export const plateSize = { w: 264, h: 76 };
export const actorSize = { w: 120, h: 28 };
export const sizeOf = (sizes, id) => own(sizes, id) ?? plateSize;
export const dragThreshold = 6;
export const layerOrder = ["micro-world", "pre-flight", "patch-review", "badges", "drawer", "popover", "brief", "scrubbed", "timeline", "sheet", "panel", "tray"];
const tiers = ["core", "interface", "black-box"];
const named = (value, fields) => isObject(value) && fields.every((field) => typeof value[field] === "string");
const isPart = (value) => named(value, ["id", "name"]);
const isActor = (value) => named(value, ["id", "name"]);
const isLink = (value) => named(value, ["id", "from", "to"]);
const isLaw = (value) => named(value, ["id", "on"]);
const isZone = (value) => named(value, ["id", "name"]);
const listOf = (value, is) => (Array.isArray(value) && value.every(is) ? value : null);
export function parseMap(text) {
    let file;
    try {
        file = JSON.parse(text);
    }
    catch (e) {
        return { ok: false, why: messageOf(e) };
    }
    if (!isObject(file))
        return { ok: false, why: "the map is not a JSON object" };
    const [parts, actors, links, laws] = [listOf(file.parts, isPart), listOf(file.actors, isActor), listOf(file.links, isLink), listOf(file.laws, isLaw)];
    if (!parts || !actors || !links || !laws)
        return { ok: false, why: "the map lacks its parts, actors, links or laws" };
    const zones = Array.isArray(file.zones) ? file.zones.filter(isZone) : [];
    return { ok: true, parts, actors, links, laws, zones };
}
export const zoneOf = (doc) => {
    const ids = new Set(doc.zones.map((zone) => zone.id));
    const lookup = Object.create(null);
    for (const part of doc.parts)
        if (part.zone !== undefined && ids.has(part.zone))
            lookup[part.id] = part.zone;
    return lookup;
};
export const own = (record, key) => (record && Object.hasOwn(record, key) ? record[key] : undefined);
export const put = (record, key, value) => Object.defineProperty(record, key, { value, enumerable: true, writable: true, configurable: true });
export const putAll = (record, spots) => {
    for (const [key, value] of Object.entries(spots))
        put(record, key, value);
};
export const effectiveTier = (part, chosen) => {
    const mine = own(chosen, part.id);
    return mine && tiers.includes(mine) ? mine : part.tier;
};
export function startWith(parts, week, next) {
    const drawn = (id) => parts.find((part) => part.id === id);
    const misted = next && drawn(next.part);
    if (next && misted)
        return { part: misted, label: `Start with ${misted.name}: ${next.why}` };
    const part = week && drawn(week.part);
    if (!week || !part)
        return undefined;
    const why = [week.lines ? "most of this week's changes" : "", week.dependents ? `${counted(week.dependents, "part depends", "parts depend")} on it` : ""];
    return { part, label: `Start with ${part.name}: ${why.filter(Boolean).join(", and ")}` };
}
const gap = 52;
const start = { x: 640, y: 360 };
const directions = [0, 90, 180, 270, 45, 135, 225, 315].map((degrees) => ({ x: Math.cos((degrees * Math.PI) / 180), y: Math.sin((degrees * Math.PI) / 180) }));
export function autoPlace(items, links, placed, sizes = {}) {
    const all = Object.assign(Object.create(null), placed);
    const added = {};
    const box = (id) => sizeOf(sizes, id);
    let waiting = items.filter((item) => !Object.hasOwn(placed, item.id));
    const neighbours = (id) => links.flatMap((link) => (link.from === id ? [link.to] : link.to === id ? [link.from] : [])).filter((other) => other in all);
    const mean = (points) => ({ x: points.reduce((s, p) => s + p.x, 0) / points.length, y: points.reduce((s, p) => s + p.y, 0) / points.length });
    while (waiting.length) {
        const item = waiting.reduce((best, next) => (neighbours(next.id).length > neighbours(best.id).length ? next : best));
        waiting = waiting.filter((other) => other !== item);
        const near = neighbours(item.id);
        const zoned = items.filter((other) => other.zone !== undefined && other.zone === item.zone && other.id in all && other.id !== item.id).map((other) => other.id);
        const anchors = [...near, ...zoned].flatMap((id) => all[id] ?? []);
        const where = anchors.length ? mean(anchors) : Object.keys(all).length ? mean(Object.values(all)) : start;
        const size = box(item.id);
        const free = (at) => Object.entries(all).every(([id, other]) => Math.abs(other.x - at.x) >= (box(id).w + size.w) / 2 + gap || Math.abs(other.y - at.y) >= (box(id).h + size.h) / 2 + gap);
        let spot = null;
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
const zoneSpacing = { across: 32, down: 40, pad: 28, head: 48 };
export function zoneGrid(parts, sizes = {}, columns = Math.max(2, Math.ceil(Math.sqrt(parts.length)))) {
    const { across, down, pad, head } = zoneSpacing;
    const w = Math.max(plateSize.w, ...parts.map((id) => sizeOf(sizes, id).w));
    const h = Math.max(plateSize.h, ...parts.map((id) => sizeOf(sizes, id).h));
    return Object.fromEntries(parts.map((id, i) => [id, {
            x: pad + (i % columns) * (w + across) + w / 2,
            y: head + Math.floor(i / columns) * (h + down) + h / 2,
        }]));
}
export function frameSize(inside, sizes = {}) {
    const { pad, head } = zoneSpacing;
    const spots = Object.entries(inside);
    return {
        w: Math.max(pad + plateSize.w, ...spots.map(([id, at]) => at.x + sizeOf(sizes, id).w / 2)) + pad,
        h: Math.max(head + plateSize.h, ...spots.map(([id, at]) => at.y + sizeOf(sizes, id).h / 2)) + pad,
    };
}
export function insideSpots(parts, kept = {}, sizes = {}) {
    const at = Object.fromEntries(parts.flatMap((id) => {
        const spot = own(kept, id);
        return spot ? [[id, spot]] : [];
    }));
    const added = {};
    const grid = zoneGrid(parts, sizes);
    const slots = parts.flatMap((id) => grid[id] ?? []);
    for (const id of parts.filter((part) => !Object.hasOwn(at, part))) {
        const size = sizeOf(sizes, id);
        const occupied = Object.entries(at);
        const free = (slot) => occupied.every(([other, p]) => Math.abs(p.x - slot.x) >= (size.w + sizeOf(sizes, other).w) / 2 || Math.abs(p.y - slot.y) >= (size.h + sizeOf(sizes, other).h) / 2);
        const slot = slots.find(free) ?? { x: zoneSpacing.pad + size.w / 2, y: Math.max(...occupied.map(([other, p]) => p.y + sizeOf(sizes, other).h / 2)) + zoneSpacing.down + size.h / 2 };
        put(at, id, slot);
        put(added, id, slot);
    }
    return { at, added };
}
function frameCorner(spot, inside, sizes) {
    const size = frameSize(inside, sizes);
    return { x: spot.x - size.w / 2, y: spot.y - size.h / 2 };
}
export function openSpots(spot, inside, sizes = {}) {
    const corner = frameCorner(spot, inside, sizes);
    return Object.fromEntries(Object.entries(inside).map(([id, at]) => [id, { x: corner.x + at.x, y: corner.y + at.y }]));
}
export function openAt(at, zones, inside, sizes = {}) {
    for (const zone of zones) {
        const spot = own(at, zone);
        if (spot)
            putAll(at, openSpots(spot, own(inside, zone) ?? {}, sizes));
    }
}
export function arrangeInside(spot, inside, part, to, sizes = {}, selected = [part]) {
    const { pad, head } = zoneSpacing;
    const corner = frameCorner(spot, inside, sizes);
    const origin = own(inside, part);
    if (!origin)
        return { spot, inside };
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
    for (const { id, at } of parts)
        put(moved, id, { x: at.x + dx, y: at.y + dy });
    const grown = frameSize(moved, sizes);
    return { spot: { x: corner.x + grown.w / 2, y: corner.y + grown.h / 2 }, inside: moved };
}
export function resizeInside(spot, inside, part, shift, before, after) {
    const corner = frameCorner(spot, inside, before);
    const spots = Object.entries(inside).map(([id, at]) => [id, id === part ? { x: at.x + shift.x, y: at.y + shift.y } : at]);
    const dx = Math.max(0, ...spots.map(([id, at]) => zoneSpacing.pad + sizeOf(after, id).w / 2 - at.x));
    const dy = Math.max(0, ...spots.map(([id, at]) => zoneSpacing.head + sizeOf(after, id).h / 2 - at.y));
    const rebased = Object.fromEntries(spots.map(([id, at]) => [id, { x: at.x + dx, y: at.y + dy }]));
    const size = frameSize(rebased, after);
    return { spot: { x: corner.x - dx + size.w / 2, y: corner.y - dy + size.h / 2 }, inside: rebased };
}
export function flights(zone, spot, inside, opening, sizes = {}) {
    const plate = { ...spot, ...sizeOf(sizes, zone) };
    const frame = { ...spot, ...frameSize(inside, sizes) };
    if (!opening)
        return [{ id: zone, from: frame, to: plate }];
    return [{ id: zone, from: plate, to: frame }, ...Object.entries(openSpots(spot, inside, sizes)).map(([id, at]) => ({ id, from: plate, to: { ...at, ...sizeOf(sizes, id) } }))];
}
export const dragStart = (id, from, origin) => ({ id, from, origin, moved: false });
export function dragMove(drag, at) {
    const moved = drag.moved || Math.hypot(at.x - drag.from.x, at.y - drag.from.y) >= dragThreshold;
    return { drag: { ...drag, moved }, to: moved ? { x: drag.origin.x + at.x - drag.from.x, y: drag.origin.y + at.y - drag.from.y } : null };
}
export function rimPoint(center, size, toward) {
    const [dx, dy] = [toward.x - center.x, toward.y - center.y];
    if (dx === 0 && dy === 0)
        return center;
    const reach = Math.min(dx === 0 ? Infinity : size.w / 2 / Math.abs(dx), dy === 0 ? Infinity : size.h / 2 / Math.abs(dy));
    return { x: center.x + dx * reach, y: center.y + dy * reach };
}
export function switchProject(layers) {
    for (const name of ["micro-world", "pre-flight", "patch-review", "badges", "popover", "brief", "tray"])
        if (layers[name]?.open())
            layers[name].close();
}
export function escapeMap(layers) {
    const focused = layerOrder.find((name) => layers[name]?.open() && layers[name].holdsFocus?.());
    const name = layerOrder.find((name) => layers[name]?.open() && (!focused || name === focused || !layers[name].holdsFocus));
    if (!name)
        return null;
    layers[name]?.close();
    return name;
}
export const draftPrompt = "Draft system-map.json at this repository's root, in plain words: its parts, each with the files it owns, a purpose of one or two sentences " +
    "and the named things it holds (each with one sentence and its key files), the outside actors, the links between them, " +
    "and the files that belong to no part on purpose. Run `system-map check` and fix what it reports until it passes. " +
    "Add the extractors its `note:` lines suggest to `extractors`.";
const listed = (names) => (names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);
const noImports = new Set(["HTML", "CSS", "SQL", "Shell", "Protobuf"]);
export function languagesLine(unread) {
    const named = unread.filter((language) => !noImports.has(language));
    return named.length ? `${listed(named)}: parts only, no links yet.` : null;
}
export function unrecognisedLine(seen) {
    if (!seen.length)
        return null;
    const named = seen.slice(0, 2).map(({ folder, extension, count }) => `${folder ? `\`${folder}\`` : "the root"} holds ${count} \`.${extension}\` ${count === 1 ? "file" : "files"}`);
    const more = seen.length - named.length;
    if (more)
        named.push(more === 1 ? "1 more folder holds others" : `${more} more folders hold others`);
    return `The scan found no code it recognises: ${listed(named)}`;
}
export function buildRange(parts, msPerPart) {
    const estimate = (parts + 2.5) * (msPerPart || 4000);
    return [estimate / 1.5, estimate * 1.5];
}
export function buildTime(parts, msPerPart) {
    const [least, most] = buildRange(parts, msPerPart).map((ms) => ms / 1000);
    const upper = Math.ceil(most / 10) * 10;
    const [high, highUnit] = upper < 60 ? [upper, "s"] : [Math.ceil(most / 60), "min"];
    const [low, lowUnit] = least < 45 ? [Math.max(10, Math.round(least / 10) * 10), "s"] : [Math.round(least / 60), "min"];
    if (lowUnit !== highUnit)
        return `about ${low} ${lowUnit}–${high} ${highUnit}`;
    return `about ${low === high ? low : `${low}–${high}`} ${highUnit}`;
}
export function draftTime(expectedMs) {
    const seconds = (expectedMs || 60000) / 1000;
    return seconds < 60 ? `about ${Math.max(1, Math.round(seconds / 5)) * 5} s` : `about ${Math.round(seconds / 60)} min`;
}
const codeFile = /\.(ts|tsx|js|jsx|mjs|cjs|go|py|rs|dart|java|kt|php|cs|rb|swift|c|h|cpp|cc|hpp|cxx|c\+\+|hh|hxx|h\+\+|inl|ipp|tcc|sql|sh|proto|html|css|vue|svelte|scala|ex|exs|erl|hrl|lua|zig|hs|ml|mli|clj|cljs|cljc|fs|fsi|fsx|groovy|pl|pm|r|R|jl|nim|cr|gleam|elm|m|mm|vb|ps1|psm1|sol|astro|mts|cts)$/;
const isCode = (file) => codeFile.test(file) && !file.split("/").slice(0, -1).some((folder) => folder.startsWith("."));
export function looseAreas(files, parts = []) {
    const byFolder = new Map();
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
export function ignoredFolders(scan) {
    const ignored = JSON.parse(scan.map).ignored;
    const candidates = new Set(scan.ignore_candidates.map((candidate) => candidate.path));
    return (Array.isArray(ignored) ? ignored : []).filter((path) => typeof path === "string" && !candidates.has(path)).sort();
}
export function scanPrompt(skeleton) {
    const file = JSON.parse(skeleton);
    const zoned = Array.isArray(file.zones) && file.zones.length > 0;
    return ("Write system-map.json at the root of this repository's main checkout, starting from the skeleton below, which plotkeeper's free scan " +
        `proposed from the folders and build manifests. Keep its parts, ${zoned ? "zones, " : ""}paths and import links unless the check asks otherwise. For each part, ` +
        "read its files and write a name, a caption of a few words and a purpose of one or two sentences, saying only what the code shows. " +
        (zoned ? "For each zone, write a caption of a few words and a purpose of one or two sentences from its parts' names and purposes, once theirs are written. " : "") +
        "Then run `npx plotkeeper map check` and fix what it reports until it passes.\n\n" +
        JSON.stringify(file, null, 2));
}
const tierLabel = { core: "Core", interface: "Interface-only", "black-box": "Black box" };
export function sheetOf(part, laws, tier, fog) {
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
export function fogSource(entry, stepLaw) {
    const law = `law ${stepLaw}`;
    const why = stepLaw && entry.why.includes(law) ? ["the Must stay true law", ...entry.why.filter((item) => item !== law)] : entry.why;
    const from = entry.pr === null ? entry.commit.slice(0, 7) : `#${entry.pr}`;
    return [`${entry.strength === "thick" ? "Thick change" : "Change"}: ${from}`, ...(why.length ? [why.join(", ")] : [])].join(" · ");
}
export const talksTo = (part, links, nameOf) => links
    .filter((link) => link.from === part || link.to === part)
    .map((link) => ({ link: link.id, other: nameOf(link.from === part ? link.to : link.from), out: link.from === part, kind: link.kind, reason: link.reason }));
export function linkLines(links) {
    const lines = new Map();
    for (const link of links) {
        const key = JSON.stringify([link.from, link.to].sort());
        const line = lines.get(key);
        if (line)
            line.ids.push(link.id);
        else
            lines.set(key, { ids: [link.id], from: link.from, to: link.to });
    }
    return [...lines.values()];
}
export const drawnAs = (zones, id, open = new Set()) => {
    const zone = zones[id];
    return zone !== undefined && !open.has(zone) ? zone : id;
};
export function rolledLines(links, zones) {
    return linkLines(links.flatMap((link) => {
        const [from, to] = [drawnAs(zones, link.from), drawnAs(zones, link.to)];
        return from === to ? [] : [{ ...link, from, to }];
    }));
}
export function focusLines(links, zones, focus, open = new Set()) {
    if (focus === null)
        return [];
    return links.flatMap((link) => {
        const [from, to] = [drawnAs(zones, link.from, open), drawnAs(zones, link.to, open)];
        const own = link.from === focus || link.to === focus || (zones[link.from] === focus) !== (zones[link.to] === focus);
        return own && from !== to ? [{ link, from, to }] : [];
    });
}
export const plateTitle = (part) => [part.name, part.caption, part.purpose].filter(Boolean).join("\n\n").replaceAll("`", "");
export const brokenText = "A test that backs laws here failed on main";
export function ciLine(ci) {
    const earlier = ci?.earlier ? " (for an earlier commit; a newer run is going)" : "";
    switch (ci?.status) {
        case "passed": return `CI on main passed${earlier}`;
        case "broken": return `${brokenText}${earlier}`;
        case "not-run": return `CI on main failed, but the law tests did not run${earlier}`;
        case "unreadable": return `CI on main failed and its log cannot be read${earlier}`;
        default: return "CI on main has not been read";
    }
}
export const brokenParts = (ci) => new Set(ci?.status === "broken" ? ci.parts : []);
export function sheetCi(ci, part, backed) {
    const broken = brokenParts(ci).has(part);
    if (!broken && !backed)
        return null;
    return { line: ciLine(ci), broken, drill: ci !== null && ci.status !== "unknown" };
}
export const foldTitles = { laws: "Laws", talks: "Talks to", here: "This session here", week: "This week", holds: "Holds", ruled: "Ruled out", history: "History" };
export const zoneFoldTitles = { parts: "Parts", laws: "Laws", talks: "Talks to", inside: "Inside" };
export const foldOrder = (holds) => ["week", "laws", "talks", "here", ...(holds ? ["holds"] : []), "ruled", "history"];
export const counted = (n, one, many) => `${n} ${n === 1 ? one : many}`;
export const flagLine = ({ name, summary, changed }) => `${name} · ${summary}${changed ? " · changed, not checked yet" : ""}`;
export const ciWord = (ci) => {
    switch (ci?.status) {
        case "passed": return "passing";
        case "broken": return "failing";
        case "not-run":
        case "unreadable": return "failed";
        default: return "not read";
    }
};
export function sheetGlances(sheet, links) {
    const tested = sheet.laws.filter((law) => law.backing === "check").length;
    return {
        laws: sheet.laws.length ? `${sheet.laws.length} · ${tested} tested` : "None",
        talks: links ? counted(links, "link", "links") : "None",
        holds: counted(sheet.holds.length, "thing", "things"),
    };
}
export function proofDrawer(law, proofs) {
    const blocks = proofs.map((proof) => ({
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
export function ciDrawer(ci) {
    return {
        title: ciLine({ ...ci, earlier: false }),
        note: ci.earlier ? "This is the last finished run, for an earlier commit; a newer run is going." : undefined,
        blocks: ci.tail ? [{ label: "End of the failed log", code: ci.tail, jumps: [] }] : [],
        jumps: ci.run_url ? [{ label: "Open on GitHub", title: "Open this run on GitHub", to: { url: ci.run_url } }] : [],
    };
}
export const prOffer = (row) => {
    if (row.pr === null)
        return null;
    return { number: row.pr, label: "Open PR", title: `Open PR #${row.pr} at ${row.short}` };
};
export const stripOf = (entries, viewing, unread) => entries.map((entry) => {
    const current = entry.commit === viewing;
    const fogged = unread?.has(entry.commit) ?? entry.fogged;
    const title = `${entry.short}${fogged ? " · you have not caught up on this" : ""}\n${current ? "Back to now" : "Show this commit on the map"}`;
    return { ...entry, current, fogged, title };
});
export function scrubBanner(scrub) {
    const { pr, short, label, placement, parts, removed, unowned } = scrub;
    const rewound = placement === "own";
    const commitName = pr === null ? short : `#${pr}`;
    const subject = pr === null ? `${short} ${label}`.trimEnd() : label;
    const name = rewound ? `The map as it was at ${commitName}` : subject;
    const count = parts.length === 0 ? "no part" : `${parts.length} ${parts.length === 1 ? "part" : "parts"}`;
    const clauses = [name, `changed ${count}${rewound ? "" : " on today's map"}`];
    if (removed)
        clauses.push(`removed ${removed}`);
    if (unowned)
        clauses.push(`${unowned} ${unowned === 1 ? "file" : "files"} in no part`);
    return { text: clauses.join(" · "), back: "Back to now" };
}
export function commitDrawer(found) {
    const count = `${found.files.length} ${found.files.length === 1 ? "file" : "files"}`;
    return {
        title: found.label,
        note: `${found.short} · ${count}`,
        blocks: found.files.length ? found.files.map((file) => ({ label: file.path, code: file.diff, jumps: [] })) : [{ code: "No files changed", jumps: [] }],
        jumps: found.url ? [{ label: "Open on GitHub", title: "Open this commit on GitHub", to: { url: found.url } }] : [],
    };
}
export function scrubTickets() {
    let latest = 0;
    return {
        start: () => ++latest,
        cancel: () => void ++latest,
        live: (ticket) => ticket === latest,
    };
}
export const narrowBelow = 1007;
export const withPanel = (now, panel, width) => ({
    panel,
    sheet: panel && (width < narrowBelow || panel.kind === "diff") ? null : now.sheet,
});
export const withSheet = (now, sheet, width) => ({
    sheet,
    panel: sheet && (width < narrowBelow || now.panel?.kind === "diff") ? null : now.panel,
});
export const pressRow = (panel, session) => panel?.kind === "story" && panel.session === session ? null : { kind: "story", session };
export const clickSlop = 4;
const keepsPanel = ["#map-panel", "#map-side", "#map-tray", "#map-brief", "#map-pre-flight", "#map-micro-world", "#map-patch-review", "#map-timeline", "#map-timeline-banner", "#map-legend-button", ".toasts", ".list", "#hints", "[popover]", "dialog", "header", "button[data-on-plate]"];
export const pressClosesPanel = (panel, within, moved) => panel !== null && moved <= clickSlop && !keepsPanel.some(within);
export const panelSession = (panel) => panel?.kind === "story" || panel?.kind === "diff" || panel?.kind === "log" ? panel.session : null;
export const startProject = (wanted, projects, listed) => wanted.find((path) => path !== null && projects.includes(path)) ?? listed[0] ?? projects[0] ?? null;
export const askedAddress = (hash) => {
    const fragment = new URLSearchParams(hash.slice(1));
    return { project: fragment.get("project"), session: fragment.get("session") };
};
export const addressedSession = (id, sessions) => {
    const live = sessions.filter((session) => session.state !== "ended");
    return live.find((session) => session.id === id) ?? live.find((session) => session.resume_id === id) ?? null;
};
export const wasRemoved = (shown, before, now) => before.includes(shown) && !now.includes(shown);
export const selectedView = (session, project, agent) => ({
    project,
    panel: agent === null ? { kind: "story", session } : { kind: "log", session, agent },
});
export function pressHeader(page, pressed, projectOf) {
    if (page.panel?.kind === "pr")
        return { project: pressed, panel: page.panel.project === pressed ? page.panel : null };
    const session = panelSession(page.panel);
    if (session === null)
        return { project: pressed, panel: pressed === page.project ? page.panel : null };
    return { project: pressed, panel: projectOf(session) === pressed ? page.panel : null };
}
export function readingOrder(positions, sizes = {}) {
    const rows = [];
    for (const entry of Object.entries(positions).sort(([, a], [, b]) => a.y - b.y || a.x - b.x)) {
        const row = rows.at(-1);
        const first = row?.[0];
        if (row && first && entry[1].y - first[1].y < sizeOf(sizes, first[0]).h / 2)
            row.push(entry);
        else
            rows.push([entry]);
    }
    return rows.flatMap((row) => row.sort(([, a], [, b]) => a.x - b.x).map(([id]) => id));
}
export function markPoints(a, b, count) {
    const [dx, dy] = [b.x - a.x, b.y - a.y];
    const length = Math.hypot(dx, dy) || 1;
    return Array.from({ length: count }, (_, i) => {
        const along = (i - (count - 1) / 2) * 10;
        return { x: (a.x + b.x) / 2 + (along * dx) / length, y: (a.y + b.y) / 2 + (along * dy) / length };
    });
}
const zonedParts = (zones) => Object.assign(Object.create(null), Object.fromEntries(zones.flatMap((zone) => zone.parts.map((part) => [part, zone.id]))));
function reservedSizes(zones, sizes) {
    const of = zonedParts(zones);
    const reserved = { ...sizes };
    for (const zone of zones) {
        const closed = sizeOf(sizes, zone.id);
        const frame = frameSize(zone.inside ?? zoneGrid(Object.keys(of).filter((part) => of[part] === zone.id), sizes), sizes);
        put(reserved, zone.id, { w: Math.max(closed.w, frame.w), h: Math.max(closed.h, frame.h) });
    }
    return reserved;
}
export function crossings(at, links) {
    const side = (a, b, c) => Math.sign((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x));
    const lines = links.flatMap(({ from, to }) => {
        const a = own(at, from), b = own(at, to);
        return a && b && from !== to ? [{ from, to, a, b }] : [];
    });
    let count = 0;
    for (const [i, one] of lines.entries()) {
        for (const two of lines.slice(i + 1)) {
            if ([two.from, two.to].some((end) => end === one.from || end === one.to))
                continue;
            if (side(one.a, one.b, two.a) * side(one.a, one.b, two.b) < 0 && side(two.a, two.b, one.a) * side(two.a, two.b, one.b) < 0)
                count++;
        }
    }
    return count;
}
function obstructedLines(at, links, sizes) {
    const boxes = Object.entries(at).map(([id, p]) => ({ id, ...p, ...sizeOf(sizes, id) }));
    let count = 0;
    for (const { from, to } of links) {
        const a = own(at, from), b = own(at, to);
        if (!a || !b)
            continue;
        const dx = b.x - a.x, dy = b.y - a.y;
        const left = Math.min(a.x, b.x), right = Math.max(a.x, b.x);
        const top = Math.min(a.y, b.y), bottom = Math.max(a.y, b.y);
        if (boxes.some(({ id, x, y, w, h }) => id !== from && id !== to
            && right > x - w / 2 && left < x + w / 2 && bottom > y - h / 2 && top < y + h / 2
            && Math.abs((x - a.x) * dy - (y - a.y) * dx) < (w * Math.abs(dy) + h * Math.abs(dx)) / 2))
            count++;
    }
    return count;
}
export function arrangement(items, links, zones = [], sizes = {}) {
    const of = zonedParts(zones);
    const reserved = reservedSizes(zones, sizes);
    const rolled = links.map((link) => ({ from: of[link.from] ?? link.from, to: of[link.to] ?? link.to })).filter((link) => link.from !== link.to);
    const degree = (id) => rolled.filter((link) => link.from === id || link.to === id).length;
    const length = (at) => rolled.reduce((sum, { from, to }) => {
        const a = own(at, from), b = own(at, to);
        return a && b ? sum + Math.hypot(a.x - b.x, a.y - b.y) : sum;
    }, 0);
    const visible = [...new Map(rolled.map((line) => [JSON.stringify([line.from, line.to].sort()), line])).values()];
    const score = (at) => ({
        crossed: crossings(at, rolled),
        obstructed: obstructedLines(at, visible, reserved),
        long: length(at),
    });
    const better = (a, b) => a.crossed < b.crossed || (a.crossed === b.crossed
        && (a.obstructed < b.obstructed || (a.obstructed === b.obstructed && a.long < b.long - 0.5)));
    const byDegree = (list) => [...list].sort((a, b) => degree(b.id) - degree(a.id));
    const orders = [[items, zones], [[...items].reverse(), [...zones].reverse()], [byDegree(items), byDegree(zones)]];
    let best = {}, bestScore = { crossed: Infinity, obstructed: Infinity, long: Infinity };
    for (const [order, zoneOrder] of orders) {
        const { save } = placement(order, links, {}, [], zoneOrder, sizes);
        const candidate = score(save);
        if (better(candidate, bestScore))
            [best, bestScore] = [save, candidate];
    }
    if (bestScore.obstructed) {
        const alternateStarts = Math.min(8, Math.max(items.length, zones.length) - 1);
        for (let i = 1; i <= alternateStarts; i++) {
            const order = [...items.slice(i), ...items.slice(0, i)];
            const zoneOrder = [...zones.slice(i), ...zones.slice(0, i)];
            const { save } = placement(order, links, {}, [], zoneOrder, sizes);
            const candidate = score(save);
            if (better(candidate, bestScore))
                [best, bestScore] = [save, candidate];
        }
    }
    const ids = Object.keys(best);
    const clear = (at, id) => ids.every((other) => {
        if (other === id)
            return true;
        const a = own(at, id), b = own(at, other), s = sizeOf(reserved, id), t = sizeOf(reserved, other);
        return !a || !b || Math.abs(a.x - b.x) >= (s.w + t.w) / 2 + gap || Math.abs(a.y - b.y) >= (s.h + t.h) / 2 + gap;
    });
    for (let pass = 0, improved = true; improved && pass < 4; pass++) {
        improved = false;
        for (const [i, one] of ids.entries()) {
            for (const two of ids.slice(i + 1)) {
                const traded = { ...best };
                const [p, q] = [own(best, one), own(best, two)];
                if (!p || !q)
                    continue;
                put(traded, one, q);
                put(traded, two, p);
                if (!clear(traded, one) || !clear(traded, two))
                    continue;
                const candidate = score(traded);
                if (better(candidate, bestScore))
                    [best, bestScore, improved] = [traded, candidate, true];
            }
        }
    }
    return { at: placement(items, links, best, [], zones, sizes).at, save: best };
}
function layoutScale(save, footprints, canvas) {
    const boxes = Object.entries(save).map(([id, at]) => ({ ...at, ...sizeOf(footprints, id) }));
    const width = Math.max(...boxes.map((b) => b.x + b.w / 2)) - Math.min(...boxes.map((b) => b.x - b.w / 2));
    const height = Math.max(...boxes.map((b) => b.y + b.h / 2)) - Math.min(...boxes.map((b) => b.y - b.h / 2));
    return boxes.length ? Math.min(canvas.w / width, canvas.h / height) : Infinity;
}
export function organicLayout(items, links, zones, open, canvas, sizes = {}) {
    const of = zonedParts(zones);
    const top = [...items.filter(({ id }) => !(id in of)), ...zones].map(({ id }) => ({ id }));
    const rolled = rolledLines(links.map((link, i) => ({ ...link, id: String(i) })), of);
    const columnOffsets = [0, 0.16, 0.08];
    const candidate = (columns) => {
        const inside = Object.fromEntries(zones.map(({ id, parts }) => {
            const grid = zoneGrid(parts, sizes, columns);
            for (const [i, part] of parts.entries()) {
                const spot = grid[part];
                if (!spot)
                    continue;
                spot.x += (Math.floor(i / columns) % 2) * 12;
                spot.y += Math.round(plateSize.h * (columnOffsets[(i % columns) % columnOffsets.length] ?? 0));
            }
            return [id, grid];
        }));
        const footprints = { ...sizes };
        for (const [id, grid] of Object.entries(inside)) {
            if (open.has(id))
                put(footprints, id, frameSize(grid, sizes));
        }
        const { save } = arrangement(top, rolled, [], footprints);
        return { save, inside, scale: layoutScale(save, footprints, canvas) };
    };
    const largest = Math.max(0, ...zones.map(({ parts }) => parts.length));
    let best = candidate(2);
    if (zones.some(({ id }) => open.has(id))) {
        for (let columns = 3; columns <= Math.ceil(Math.sqrt(largest)); columns++) {
            const next = candidate(columns);
            if (next.scale > best.scale)
                best = next;
        }
    }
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
            if (fit > scale)
                [columns, scale] = [n, fit];
        }
        if (columns) {
            const save = Object.fromEntries(plates.map(({ id }, i) => {
                const col = i % columns, row = Math.floor(i / columns);
                return [id, { x: start.x + col * (w + zoneSpacing.across) + (row % 2) * 12, y: start.y + row * (h + 16) + (col % 2) * 8 }];
            }));
            if (!crossings(save, rolled) && !obstructedLines(save, rolled, sizes))
                return { save: { ...save, ...placement(top, links, save, [], [], sizes).save }, inside: {} };
        }
    }
    return { save: best.save, inside: best.inside };
}
export function placement(items, links, saved, unsaved, zones = [], sizes = {}) {
    const of = zonedParts(zones);
    const partsOf = (zone) => Object.keys(of).filter((part) => of[part] === zone);
    const reserved = reservedSizes(zones, sizes);
    const kept = Object.fromEntries(Object.entries(saved).filter(([id]) => !(id in of)));
    const centred = Object.fromEntries(zones.flatMap((zone) => {
        const spots = partsOf(zone.id).flatMap((part) => own(saved, part) ?? []);
        if (Object.hasOwn(saved, zone.id) || !spots.length)
            return [];
        return [[zone.id, { x: Math.round(spots.reduce((s, p) => s + p.x, 0) / spots.length), y: Math.round(spots.reduce((s, p) => s + p.y, 0) / spots.length) }]];
    }));
    const top = [...items.filter((item) => !(item.id in of)), ...zones.map((zone) => ({ id: zone.id }))];
    const rolled = links.map((link) => ({ from: of[link.from] ?? link.from, to: of[link.to] ?? link.to }));
    const added = { ...centred, ...autoPlace(top, rolled, { ...kept, ...centred }, reserved) };
    const save = Object.fromEntries(Object.entries(added).filter(([id]) => !unsaved.includes(id)));
    const at = { ...kept, ...added };
    for (const [part, zone] of Object.entries(of)) {
        const spot = own(at, zone);
        if (spot)
            put(at, part, spot);
    }
    return { at, save };
}
export const lineTag = (diff, from, to) => {
    const [a, b] = [from, to].sort();
    return diff?.lines.find((line) => line.ends[0] === a && line.ends[1] === b)?.change;
};
export function briefZones(doc, of, diff, needs) {
    const linkEnds = (id) => doc.links.flatMap((link) => (link.id === id ? [link.from, link.to] : []));
    const lawEnds = (id) => doc.laws.flatMap((law) => (law.id !== id ? [] : doc.links.some((link) => link.id === law.on) ? linkEnds(law.on) : [law.on]));
    const markEnds = (mark) => {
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
export const tagWord = (tag) => ({ added: "New", removed: "Gone", edited: "Edited" })[tag];
export function resumeWords(runs) {
    const count = runs?.queued ?? 0;
    return count ? `Resume ${count} queued run${count === 1 ? "" : "s"}` : "Resume";
}
export function partStage(draft, id) {
    const group = draft.groups.filter((each) => !each.undone && (each.parts.includes(id) || each.zones.includes(id))).at(-1);
    if (!group || group.state === "writing")
        return group?.redraft ? "redrafting" : "writing";
    if (group.redraft && group.state === "checking")
        return "rechecking";
    if (group.state !== "done")
        return group.state;
    const verdict = own(draft.verdicts, id);
    return verdict ? (verdict.flagged ? "flagged" : "checked") : "unchecked";
}
export const described = (item) => item.purpose !== "" && item.purpose !== "Not yet described.";
export function draftWords(draft, id, landed) {
    if (draft.settled.includes(id))
        return ["reviewed", "Reviewed by you"];
    const stage = partStage(draft, id);
    if (!landed && (stage === "checking" || stage === "unchecked" || stage === "reviewer-failed"))
        return ["undescribed", "Not described"];
    const verdict = own(draft.verdicts, id);
    if (stage === "redrafting" || stage === "rechecking")
        return [stage, verdict?.flagged ? "Being corrected" : "Being shortened"];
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
export function stripWords(draft, parts) {
    const writing = draft.groups.some((group) => !group.undone && !group.redraft && !group.zones.length && group.state === "writing");
    const count = parts.filter(described).length;
    if (!count)
        return ["Reading your code", "Reading"];
    return writing ? [`Explore now · ${count} of ${parts.length} described`, `${count}/${parts.length}`] : ["Explore now · checking in the background", "Checking"];
}
export function draftProgress(draft, ids) {
    const stages = ids.map((id) => partStage(draft, id));
    const count = (...of) => stages.filter((stage) => of.includes(stage)).length;
    const rest = [[count("checking", "rechecking"), "being checked"], [count("writing", "redrafting"), "being written"], [count("writer-failed", "reviewer-failed"), "failed"]];
    const zoned = draft.groups.find((group) => group.zones.length)?.state;
    const zones = { waiting: "zones wait for their parts", writing: "zones being written", checking: "zones being checked", "writer-failed": "zones failed", "reviewer-failed": "zones failed", done: null };
    return [
        `${count("checked", "flagged")} of ${ids.length} ${ids.length === 1 ? "part" : "parts"} checked`,
        ...rest.filter(([n]) => n > 0).map(([n, words]) => `${n} ${words}`),
        ...(zoned && zones[zoned] ? [zones[zoned]] : []),
    ].join(" · ");
}
