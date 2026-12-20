// Staleness bands and the refresher on the Map view (spec danielrispler/plotkeeper#378, ticket #392). A Core part Daniel has not engaged with
// for 3, 6 or 12 weeks carries a mild band along its plate's foot (the server works the bands out, `server/src/staleness.rs`; the map
// shows only what `MapState.stale` lists). The refresher, on a part's sheet, is the part as the map has it now (`refresher.ts`), drawn at
// once with no writer call; reading it to its end is an activity on the part, which clears its band (spec #1371). A past commit's map and
// Timeline mode show no band.

import { logStop } from "./stop-rules.js";
import { failure, hint, hintOf, invoke, keyed, mark, statusLine, text } from "./dom.js";
import { mapShown, onPlate, reloadMap, showsNow, type MapView } from "./map.js";
import { chapterGate, type Gate } from "./map-brief-model.js";
import { own } from "./map-model.js";
import { watchSeen } from "./seen.js";
import { exploreRow } from "./micro-world.js";
import { refresherOf, staleWords } from "./refresher.js";

onPlate(({ view, part, plate }) => {
  const band = showsNow(view) ? own(view.state.stale, part.id) : undefined;
  if (!band) return;
  plate.classList.add("stale", `stale-${band}`);
  plate.append(staleMark(part.id, band));
  const open = plate.querySelector<HTMLElement>(".plate-open");
  if (open) hint(open, `${hintOf(open)?.textContent ?? ""}\n\n${staleWords(band)}`);
});

/** A stale part's band along its plate's foot: a mark named by its band's words, keyed before its hint reads the name. */
export const staleMark = (part: string, band: number) => mark(keyed(text("div", "", "plate-stale"), `stale-${part}`), staleWords(band));

/**
 * The band's line on the sheet's Caught up row (#495, #1015): the server's, with the last engagement's date, else the band alone; null when the part
 * is not stale (or a past commit is shown).
 */
export function staleWhy(view: MapView, part: string): { line: string; band: number } | null {
  const band = view.scrub ? undefined : own(view.state.stale, part);
  return band ? { line: own(view.state.stale_why, part) ?? staleWords(band), band } : null;
}

// The open Refresher's reading: its activity counts once, when its last row has been seen, as a brief chapter's last step (spec #1371).
// A redraw rebuilds its node, so each build moves the one watcher to the new last row; pressing Refresher again starts a new reading.
type Reading = { project: string; part: string; gate: Gate };
let reading: Reading | null = null;
let unwatch = () => {};

/** A reading of `part`'s refresher. A record that fails starts it over, so the next sight of its last row records again. */
function readingOf(project: string, part: string): Reading {
  const read: Reading = {
    project,
    part,
    gate: chapterGate([], () => {
      void invoke("map_refresher", { project, part }).then(
        () => reloadMap().catch(failure("map_refresher")),
        (e: unknown) => {
          failure("map_refresher")(e);
          if (reading === read) reading = readingOf(project, part);
        },
      );
    }),
  };
  return read;
}

/** Enters `part`'s refresher: logged (with "stale-entered" when the part had a band). Its activity waits for its last row to be seen. */
export function enterRefresher(view: MapView, part: string) {
  const { project } = view;
  logStop("refresher-entered", project);
  if (own(view.state.stale, part)) logStop("stale-entered", project);
  reading = readingOf(project, part);
}

/**
 * The refresher of `part` as the sheet shows it, from the map's text; null when the map does not have the part. The sheet already shows the
 * part's caption, purpose, held items, laws and links ("Talks to", spec #473), so the refresher adds the flows through it, hop by hop.
 */
export function refresherNode(view: MapView, part: string, open: () => boolean): HTMLElement | null {
  const found = view.state.source ? refresherOf(view.state.source, part) : null;
  if (!found) return null;
  const node = text("section", "", "refresher");
  node.dataset.part = part;
  const flows = text("ul", "", "refresher-flows");
  const rows: HTMLElement[] = [];
  for (const flow of found.flows) {
    const row = text("li", "", "refresher-flow");
    const hops = text("ol", "", "refresher-hops");
    hops.append(...flow.hops.map((hop) => text("li", hop, "refresher-hop")));
    row.append(text("span", flow.name, "refresher-flow-name"), hops);
    // "Explore this" (#399): a micro-world of the flow; a past commit's map offers none.
    if (!view.scrub) row.append(exploreRow(view.project, view.state.micro_worlds, `flow:${flow.id}`, flow.name, { kind: "flow", id: flow.id }));
    rows.push(row);
  }
  flows.append(...rows);
  const last = rows.at(-1) ?? statusLine("empty", "No flow of the map crosses this part");
  node.append(text("h3", "Flows through it", "sheet-heading"), rows.length ? flows : last);
  unwatch();
  const gate = reading?.project === view.project && reading.part === part ? reading.gate : null;
  if (gate && !gate.done()) unwatch = watchSeen(last, { active: () => mapShown() && last.isConnected && open(), onSeen: gate.sawLast });
  return node;
}
