// The zone's sheet of the Map view (spec #834, ticket #842): in the part sheet's glass and place, a zone read like a part. Under its name,
// caption and purpose (clamped as a part's) it lists the zone's Parts (each opens that part's sheet), Talks to (every link out of the zone,
// grouped per other end as the top level draws it: the other zone, else the other part or actor) and Inside (the links between its own
// parts, with the diamonds of their laws). It has no tier, laws card, fog card, catch-up or History fold: it owns no files.

import { hint, pressable, text } from "./dom.js";
import { lawMark, type MapView } from "./map.js";
import type { Law, MapLink, Part, Zone } from "./map-model.js";
import { purposeNodes } from "./map-sheet-folds.js";

/** One link as a row: its ends' names in the link's own direction (`first` to `second`), its kind and reason, and the laws on it. */
export type ZoneLink = { link: string; first: string; second: string; kind?: string | undefined; reason?: string | undefined; laws: Law[] };
/** The links out of the zone sharing one other end as the top level draws it: that end's name, and the links, one row each. */
export type ZoneTalk = { other: string; links: ZoneLink[] };

const nameIn = (view: MapView, id: string) => view.doc.parts.find((p) => p.id === id)?.name ?? view.doc.actors.find((a) => a.id === id)?.name ?? id;
const rowOf = (view: MapView, link: MapLink): ZoneLink => ({
  link: link.id,
  first: nameIn(view, link.from),
  second: nameIn(view, link.to),
  kind: link.kind,
  reason: link.reason,
  laws: view.doc.laws.filter((law) => law.on === link.id),
});

/** The parts of `zone`, in the map file's order. */
const zoneParts = (view: MapView, zone: string): Part[] => view.doc.parts.filter((part) => view.zoneOf[part.id] === zone);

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

function linkRow(row: ZoneLink, withLaws = false): HTMLElement {
  const item = text("li", "", "sheet-link");
  item.dataset.link = row.link;
  const arrow = text("span", "→", "sheet-link-dir");
  arrow.setAttribute("role", "img");
  arrow.setAttribute("aria-label", "to");
  item.append(arrow, text("span", `${row.first} · ${row.second}`, "sheet-link-text"));
  // The kind is a code token: never machine-translated.
  if (row.kind) item.append(Object.assign(text("span", row.kind, "sheet-link-kind"), { translate: false }));
  if (row.reason) item.append(text("span", row.reason, "sheet-link-reason"));
  // A law on a link inside one zone shows here and on a focused line, not at rest (spec #834, Q24).
  if (withLaws && row.laws.length) {
    const marks = text("span", "", "sheet-link-laws");
    marks.append(...row.laws.map((law) => lawMark(law, `zone-sheet-${row.link}-${law.id}`)));
    item.append(marks);
  }
  return item;
}

const listOf = (className: string, rows: HTMLElement[]): HTMLElement => {
  const list = text("ul", "", className);
  list.setAttribute("role", "list");
  list.append(...rows);
  return list;
};

const section = (title: string, ...body: HTMLElement[]): HTMLElement => {
  const node = text("section", "", "sheet-zone-section");
  node.append(text("h3", title, "sheet-fold-title"), ...body);
  return node;
};

/**
 * The card for `zone` on `view`. `show` opens a part's sheet, `close` closes the sheet, and `whole`/`flipped` are the purpose's More, as
 * a part's: `whole` says whether the purpose shows whole, `flipped` is told when More or Less is pressed.
 */
export function zoneSheetCard(view: MapView, zone: Zone, give: { show: (part: Part) => void; close: () => void; whole: boolean; flipped: (whole: boolean) => void }): HTMLElement {
  const closer = pressable(text("button", "×", "btn quiet sheet-close"), null);
  closer.setAttribute("aria-label", "Close");
  hint(closer, "Close the sheet (Esc)");
  closer.addEventListener("click", give.close);
  const header = text("div", "", "sheet-header");
  header.append(closer);
  const parts = zoneParts(view, zone.id).map((part) => {
    const row = text("li", "", "sheet-zone-part");
    const button = pressable(text("button", part.name, "btn quiet"), null);
    button.dataset.part = part.id;
    hint(button, `Open ${part.name}'s sheet`);
    button.addEventListener("click", () => give.show(part));
    row.append(button, text("span", part.caption, "sheet-zone-caption"));
    return row;
  });
  const talks = zoneTalks(view, zone.id);
  const inside = zoneInside(view, zone.id);
  const card = text("div", "", "sheet zone-sheet");
  card.dataset.zone = zone.id;
  card.append(
    header,
    text("h2", zone.name, "sheet-name"),
    text("p", zone.caption, "sheet-caption"),
    ...(zone.purpose ? purposeNodes(zone.purpose, give.whole, give.flipped) : []),
    section("Parts", listOf("sheet-zone-parts", parts)),
    section(
      "Talks to",
      ...(talks.length
        ? talks.map((talk) => {
            const group = text("div", "", "sheet-zone-end");
            group.append(text("h4", talk.other, "sheet-zone-other"), listOf("sheet-links", talk.links.map((row) => linkRow(row))));
            return group;
          })
        : [text("p", "No link out of this zone", "empty")]),
    ),
    section("Inside", ...(inside.length ? [listOf("sheet-links", inside.map((row) => linkRow(row, true)))] : [text("p", "No link between its parts", "empty")])),
  );
  return card;
}
