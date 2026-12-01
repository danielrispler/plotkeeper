// The zone's sheet of the Map view (spec #834, ticket #842; the part sheet's twin, spec #1029, ticket #1032): in the part sheet's glass and
// place, a zone read like a part. Under its name and caption it draws the purpose whole and muted, then four folds, each with its value:
// Parts (open the first time; each opens that part's sheet, with its fog), Laws (those on its parts and on the links inside it and out of
// it), Talks to (every link out of the zone, grouped per other end as the top level draws it) and Inside (the links between its own
// parts). It has no tier, card, status row or History fold: it owns no files.

import { hint, pressable, prose, text } from "./dom.js";
import { ZONE_FOLDS } from "./explanations.js";
import { lawMark, type MapView, nameIn, zoneParts } from "./map.js";
import { brokenParts, counted, type MapLink, own, type Part, type Zone, type ZoneFoldKey, zoneFoldTitles } from "./map-model.js";
import { type Fold, fold, type FoldFamily } from "./map-sheet-folds.js";

/** The zone sheet's folds: its own page store, and Parts open the first time. */
const zoneFolds: FoldFamily<ZoneFoldKey> = { store: "map-zone-sheet-folds", titles: zoneFoldTitles, hints: ZONE_FOLDS, open: ["parts"] };

/** One link as a row: its ends' names in the link's own direction (`first` to `second`), its kind and reason. */
export type ZoneLink = { link: string; first: string; second: string; kind?: string | undefined; reason?: string | undefined };
/** The links out of the zone sharing one other end as the top level draws it: that end's name, and the links, one row each. */
export type ZoneTalk = { other: string; links: ZoneLink[] };

const rowOf = (view: MapView, link: MapLink): ZoneLink => ({
  link: link.id,
  first: nameIn(view, link.from),
  second: nameIn(view, link.to),
  kind: link.kind,
  reason: link.reason,
});

/** Every link with exactly one end in `zone`, grouped by the other end as drawn: the other zone's name, else the part's or actor's. */
export function zoneTalks(view: MapView, zone: string): ZoneTalk[] {
  const groups = new Map<string, ZoneTalk>();
  for (const link of view.doc.links) {
    const [from, to] = [view.zoneOf[link.from] === zone, view.zoneOf[link.to] === zone];
    if (from === to) continue;
    const end = from ? link.to : link.from;
    const drawn = view.zoneOf[end] ?? end;
    const group = groups.get(drawn) ?? { other: view.doc.zones.find((z) => z.id === drawn)?.name ?? nameIn(view, drawn), links: [] };
    group.links.push(rowOf(view, link));
    groups.set(drawn, group);
  }
  return [...groups.values()];
}

/** The links with both ends in `zone`. */
export const zoneInside = (view: MapView, zone: string): ZoneLink[] =>
  view.doc.links.filter((link) => view.zoneOf[link.from] === zone && view.zoneOf[link.to] === zone).map((link) => rowOf(view, link));

function linkRow(row: ZoneLink): HTMLElement {
  const item = text("li", "", "sheet-link");
  item.dataset.link = row.link;
  const arrow = text("span", "→", "sheet-link-dir");
  arrow.setAttribute("role", "img");
  arrow.setAttribute("aria-label", "to");
  item.append(arrow, text("span", `${row.first} · ${row.second}`, "sheet-link-text"));
  // The kind is a code token: never machine-translated.
  if (row.kind) item.append(Object.assign(text("span", row.kind, "sheet-link-kind"), { translate: false }));
  if (row.reason) item.append(text("span", row.reason, "sheet-link-reason"));
  return item;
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

/** The card for `zone` on `view`. `show` opens a part's sheet and `close` closes the sheet. */
export function zoneSheetCard(view: MapView, zone: Zone, give: { show: (part: Part) => void; close: () => void }): HTMLElement {
  const closer = pressable(text("button", "×", "btn quiet sheet-close"), null);
  closer.setAttribute("aria-label", "Close");
  hint(closer, "Close the sheet (Esc)");
  closer.addEventListener("click", give.close);
  const header = text("div", "", "sheet-header");
  header.append(closer);
  const parts = zoneParts(view, zone.id);
  const fogged = view.scrub ? 0 : parts.filter((part) => own(view.state.fog, part.id) !== undefined).length;
  const talks = zoneTalks(view, zone.id);
  const inside = zoneInside(view, zone.id);
  const links = (n: number) => (n ? counted(n, "link", "links") : "None");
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
    fold(zoneFolds, "talks", links(talks.reduce((n, talk) => n + talk.links.length, 0)), false, talks.length
      ? talks.map((talk) => {
          const group = text("div", "", "sheet-zone-end");
          group.append(text("h3", talk.other, "sheet-zone-other"), listOf("sheet-links", talk.links.map(linkRow)));
          return group;
        })
      : [text("p", "No link out of this zone", "empty")]).node,
    fold(zoneFolds, "inside", links(inside.length), false, inside.length ? [listOf("sheet-links", inside.map(linkRow))] : [text("p", "No link between its parts", "empty")]).node,
  );
  card.append(folds);
  return card;
}
