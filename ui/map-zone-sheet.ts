// The zone's sheet of the Map view (spec #834, ticket #842; the part sheet's twin, spec #1029, ticket #1032): in the part sheet's glass and
// place, a zone read like a part. Under its name and caption it draws the purpose whole and muted, then four folds, each with its value:
// Parts (open the first time; each opens that part's sheet, with its fog), Laws (those on its parts and on the links inside it and out of
// it), Talks to (one sentence per verb, ticket #1033) and Inside (one sentence per part and verb). It has no tier, card, status row or
// History fold: it owns no files.

import { hint, pressable, prose, text } from "./dom.js";
import { ZONE_FOLDS } from "./explanations.js";
import { lawMark, type MapView, nameIn, zoneParts } from "./map.js";
import { brokenParts, counted, type LinkKind, type MapLink, own, type Part, type Zone, type ZoneFoldKey, zoneFoldTitles } from "./map-model.js";
import { type Fold, fold, type FoldFamily } from "./map-sheet-folds.js";

/** The zone sheet's folds: its own page store, and Parts open the first time. */
const zoneFolds: FoldFamily<ZoneFoldKey> = { store: "map-zone-sheet-folds", titles: zoneFoldTitles, hints: ZONE_FOLDS, open: ["parts"] };

// A link's verb (spec #1029, "Talks to's model"), by its kind and whether it leaves the zone, in the order the sentences are read; a link
// with no kind (a version 1 map's) reads "Linked with", last.
const VERBS: Record<LinkKind, [out: string, into: string]> = { import: ["Imports", "Imported by"], spawn: ["Starts", "Started by"], file: ["Writes for", "Reads from"], http: ["Serves", "Served by"] };
const ORDER = ["Started by", "Reads from", "Serves", "Starts", "Writes for", "Imports", "Imported by", "Served by", "Linked with"];
const verbOf = (link: MapLink, out: boolean) => (link.kind ? VERBS[link.kind][out ? 0 : 1] : "Linked with");

/** A link that gives a reason: its two ends' own names, in its direction, and the reason. */
type ZoneReason = { first: string; second: string; reason: string };
/**
 * One sentence: its key (`talks:<verb>`, or `inside:<part>:<verb>`), the part it is said of (Inside's; its name once drawn), its verb,
 * the other ends named once each in the map's link order, its links' ids and those of them that give a reason.
 */
type ZoneSentence = { key: string; by?: string; verb: string; ends: string[]; links: string[]; reasons: ZoneReason[] };

/**
 * The zone's sentences (spec #1029): Talks to's, from the links with exactly one end in `zone`, one per verb, each other end named as the
 * top level draws it (another zone's name for a part in it); Inside's, from the links with both ends in it, one per `from` part and verb.
 */
function zoneVerbs(view: MapView, zone: string): { talks: ZoneSentence[]; inside: ZoneSentence[] } {
  const groups = new Map<string, ZoneSentence>();
  // Each sentence's ends as drawn, so an end is named once; and Inside's parts, first seen first.
  const seen = new Map<string, Set<string>>();
  const parts: string[] = [];
  for (const link of view.doc.links) {
    const [from, to] = [view.zoneOf[link.from] === zone, view.zoneOf[link.to] === zone];
    if (!from && !to) continue;
    const inside = from && to;
    const verb = verbOf(link, from);
    const other = from ? link.to : link.from;
    const drawn = inside ? other : (view.zoneOf[other] ?? other);
    if (inside && !parts.includes(link.from)) parts.push(link.from);
    const key = inside ? `inside:${link.from}:${verb}` : `talks:${verb}`;
    const group = groups.get(key) ?? { key, verb, ends: [], links: [], reasons: [], ...(inside ? { by: link.from } : {}) };
    const ends = seen.get(key) ?? new Set<string>();
    if (!ends.has(drawn)) group.ends.push(view.doc.zones.find((z) => z.id === drawn)?.name ?? nameIn(view, drawn));
    ends.add(drawn);
    seen.set(key, ends);
    group.links.push(link.id);
    if (link.reason) group.reasons.push({ first: nameIn(view, link.from), second: nameIn(view, link.to), reason: link.reason });
    groups.set(key, group);
  }
  const verbs = (a: ZoneSentence, b: ZoneSentence) => ORDER.indexOf(a.verb) - ORDER.indexOf(b.verb);
  const all = [...groups.values()];
  return {
    talks: all.filter((each) => each.by === undefined).sort(verbs),
    inside: all
      .filter((each) => each.by !== undefined)
      .sort((a, b) => parts.indexOf(a.by ?? "") - parts.indexOf(b.by ?? "") || verbs(a, b))
      .map((each) => ({ ...each, by: nameIn(view, each.by ?? "") })),
  };
}

// The sentences open on this zone's sheet, kept by the sheet across its draws, and how Daniel's opening or closing one reaches it.
type Kept = { opened: ReadonlySet<string>; flipped: (key: string, open: boolean) => void };

// The ends joined as a sentence names them: "A", "A and B", "A, B and C".
const said = (names: string[]) => (names.length < 3 ? names.join(" and ") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);

// A sentence as a row: its key (the verb, or Inside's part) and the rest of it. With a reason among its links it opens (›, before the key)
// to one line per such link; with none it is a plain row, lined up with the others.
function sentenceRow(sentence: ZoneSentence, kept: Kept): HTMLElement {
  const key = text("span", sentence.by ?? sentence.verb, "sheet-sentence-key");
  const ends = text("span", sentence.by === undefined ? said(sentence.ends) : `${sentence.verb.toLowerCase()} ${said(sentence.ends)}`, "sheet-sentence-ends");
  if (!sentence.reasons.length) {
    const row = text("div", "", "sheet-sentence plain");
    row.append(key, ends);
    return row;
  }
  const row = text("details", "", "sheet-sentence") as HTMLDetailsElement;
  const summary = text("summary", "", "sheet-sentence-summary");
  summary.append(key, ends);
  hint(summary, "Why these links exist");
  const why = text("div", "", "sheet-sentence-why");
  for (const { first, second, reason } of sentence.reasons) {
    const line = prose("p", reason);
    line.className = "sheet-sentence-reason";
    const arrow = text("span", "→");
    arrow.setAttribute("role", "img");
    arrow.setAttribute("aria-label", "to");
    const pair = text("span", "", "sheet-sentence-pair");
    pair.append(`${first} `, arrow, ` ${second}`);
    line.prepend(pair, " · ");
    why.append(line);
  }
  row.append(summary, why);
  let drawn = kept.opened.has(sentence.key);
  row.open = drawn;
  // Only Daniel's own opening and closing is kept: the toggle the drawn state fires is not.
  row.addEventListener("toggle", () => {
    if (row.open === drawn) return;
    drawn = row.open;
    kept.flipped(sentence.key, row.open);
  });
  return row;
}

const listOf = (className: string, rows: HTMLElement[]): HTMLElement => {
  const list = text("ul", "", className);
  list.setAttribute("role", "list");
  list.append(...rows);
  return list;
};

// A part's row: one button holding its name, caption and, on today's map, its fog, "N changes" in the mist's colour or "Caught up".
function partRow(view: MapView, part: Part, show: (part: Part) => void): HTMLElement {
  const row = text("li", "", "sheet-zone-part");
  const button = pressable(text("button", "", "btn quiet"), null);
  button.dataset.part = part.id;
  hint(button, `Open ${part.name}'s sheet`);
  button.addEventListener("click", () => show(part));
  button.append(text("span", part.name, "sheet-zone-name"), text("span", part.caption, "sheet-zone-caption"));
  if (!view.scrub) {
    const fogged = own(view.state.fog, part.id) !== undefined;
    const n = Math.max(1, own(view.state.user.fog?.parts, part.id)?.length ?? 0);
    button.append(text("span", fogged ? counted(n, "change", "changes") : "Caught up", `sheet-zone-state${fogged ? " fogged" : ""}`));
  }
  row.append(button);
  return row;
}

// The laws on the zone's parts and on links with an end in the zone, in the map's order, grouped under where each is on: a part's name, or
// a link's two ends.
function lawsFold(view: MapView, zone: Zone, parts: Part[]): Fold {
  const places = new Map<string, string>();
  for (const part of parts) places.set(part.id, part.name);
  for (const link of view.doc.links) {
    if (view.zoneOf[link.from] === zone.id || view.zoneOf[link.to] === zone.id) places.set(link.id, `${nameIn(view, link.from)} · ${nameIn(view, link.to)}`);
  }
  const groups = new Map<string, { group: HTMLElement; list: HTMLElement }>();
  let [total, tested] = [0, 0];
  for (const law of view.doc.laws) {
    const place = places.get(law.on);
    if (place === undefined) continue;
    total++;
    if (law.backing === "check") tested++;
    let found = groups.get(law.on);
    if (!found) {
      const list = listOf("sheet-laws", []);
      const group = text("div", "", "sheet-law-group");
      group.append(text("h3", place, "sheet-law-on"), list);
      found = { group, list };
      groups.set(law.on, found);
    }
    const row = text("li", "", "sheet-law");
    row.dataset.law = law.id;
    row.append(lawMark(law, `zone-sheet-${zone.id}-${law.id}`), text("span", law.text, "sheet-law-text"));
    found.list.append(row);
  }
  const broken = view.scrub ? [] : parts.filter((part) => brokenParts(view.state.ci).has(part.id));
  const glance = total ? `${total} · ${tested} tested` : "None";
  const laws = fold(zoneFolds, "laws", broken.length ? `✕ ${glance}` : glance, false, total ? [...groups.values()].map((found) => found.group) : [text("p", "No law on its parts or links", "empty")]);
  if (broken.length) {
    laws.value.classList.add("broken");
    // The summary's own hint says it; a hint on the value inside it would nest two.
    hint(laws.summary, `${ZONE_FOLDS.laws} A law's test failed on main: ${broken.map((part) => part.name).join(", ")}`);
  }
  return laws;
}

// Talks to or Inside: a sentence a row, its value the links they hold.
function sentencesFold(key: "talks" | "inside", sentences: ZoneSentence[], empty: string, kept: Kept): HTMLElement {
  const n = sentences.reduce((sum, each) => sum + each.links.length, 0);
  const rows = text("div", "", "sheet-sentences");
  rows.append(...sentences.map((sentence) => sentenceRow(sentence, kept)));
  return fold(zoneFolds, key, n ? counted(n, "link", "links") : "None", false, n ? [rows] : [text("p", empty, "empty")]).node;
}

/**
 * The card for `zone` on `view`. `show` opens a part's sheet and `close` closes the sheet; the sentences whose keys `opened` holds draw
 * open, and `flipped` hears Daniel open or close one.
 */
export function zoneSheetCard(view: MapView, zone: Zone, give: { show: (part: Part) => void; close: () => void } & Kept): HTMLElement {
  const closer = pressable(text("button", "×", "btn quiet sheet-close"), null);
  closer.setAttribute("aria-label", "Close");
  hint(closer, "Close the sheet (Esc)");
  closer.addEventListener("click", give.close);
  const header = text("div", "", "sheet-header");
  header.append(closer);
  const parts = zoneParts(view, zone.id);
  const fogged = view.scrub ? 0 : parts.filter((part) => own(view.state.fog, part.id) !== undefined).length;
  const { talks, inside } = zoneVerbs(view, zone.id);
  const card = text("div", "", "sheet zone-sheet");
  card.dataset.zone = zone.id;
  card.append(
    header,
    text("h2", zone.name, "sheet-name"),
    text("p", zone.caption, "sheet-caption"),
    ...(zone.purpose ? [Object.assign(prose("p", zone.purpose), { className: "sheet-purpose whole" })] : []),
  );
  const folds = text("div", "", "sheet-folds");
  folds.append(
    fold(zoneFolds, "parts", `${fogged ? `${fogged} fogged · ` : ""}${parts.length}`, false, [listOf("sheet-zone-parts", parts.map((part) => partRow(view, part, give.show)))]).node,
    lawsFold(view, zone, parts).node,
    sentencesFold("talks", talks, "No link out of this zone", give),
    sentencesFold("inside", inside, "No link between its parts", give),
  );
  card.append(folds);
  return card;
}
