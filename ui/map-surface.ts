// The map that shows, whichever it is (spec danielrispler/plotkeeper#1556, "One surface for the three canvases"; ticket #1562): the live map,
// the free map (the scan) or the Map draft while it is explained. They share plates, links and a camera, and only the live map has a
// `currentMap()` (`map.ts`), which stays for what needs its state. What stands on the plates reads this instead: `currentSurface()`, and
// `onSurface(hook)` for when it is drawn, moves, zooms or gives way to another. `map.ts` and, for its own redraws, `map-draft.ts` say so.

import { type MapDoc, zoneOf } from "./map-model.js";

type LoadedMap = Extract<MapDoc, { ok: true }>;

/**
 * A map as drawn. `text` is the map text its parts are placed by (`map_place`), `doc` the parts, zones and links drawn (while a PR brief
 * plays its Map diff they hold the PR's too, and `text` stays the project's), `zoneOf` each zoned part's zone and `open` the zones drawn
 * open: every one on the free map and the draft. `canvas` holds the `.plate[data-id]` nodes, a closed zone's among them, each with its
 * `.plate-chips` slot, and the lines (`.map-links line[data-link]`, the link ids in it). `now` is false on a past commit and in Timeline mode,
 * where no live session shows.
 */
export type MapSurface = {
  kind: "live" | "scan" | "draft";
  project: string;
  text: string;
  doc: LoadedMap;
  zoneOf: Record<string, string>;
  open: ReadonlySet<string>;
  canvas: HTMLElement;
  now: boolean;
};

/**
 * What happened to the map that shows. `swapped`: another one shows, by its kind, project or `now`, or none does (null). `drawn`: the same
 * one was drawn again, so its plates and lines may be new nodes and its parts others. `moved`: a drag or a resize moved plates and lines in
 * place, once a step. `zoomed`: its scale changed (a pan changes nothing in the map's own space, so it says nothing; `onCamera` hears both).
 */
export type SurfaceChange = "swapped" | "drawn" | "moved" | "zoomed";

let shown: MapSurface | null = null;
export const currentSurface = (): MapSurface | null => shown;

const hooks: ((change: SurfaceChange, surface: MapSurface | null) => void)[] = [];
export const onSurface = (hook: (change: SurfaceChange, surface: MapSurface | null) => void) => void hooks.push(hook);
// A hook may draw the map again: that draw told every hook of the newer one, so the rest skip this.
const tell = (change: SurfaceChange) => {
  const told = shown;
  for (const hook of hooks) if (shown === told) hook(change, told);
};

// Whether the free map and the draft show now, by the page's draw: a redraw of the draft's own (`map-draft.ts`) keeps to it.
let firstNow = true;
export const firstShowsNow = (now: boolean) => {
  firstNow = now;
};
/** The free map's or the draft's surface: every zone is open on them. */
export const firstSurface = (kind: "scan" | "draft", project: string, text: string, doc: LoadedMap, canvas: HTMLElement): MapSurface =>
  ({ kind, project, text, doc, zoneOf: zoneOf(doc), open: new Set(doc.zones.map((zone) => zone.id)), canvas, now: firstNow });

/** `next` was drawn, its plates and camera in place; null when no map shows. */
export function showSurface(next: MapSurface | null) {
  const before = shown;
  if (!before && !next) return;
  shown = next;
  tell(before && next && before.kind === next.kind && before.project === next.project && before.now === next.now ? "drawn" : "swapped");
}

/** The plates and lines of the map that shows moved in place. */
export const surfaceMoved = () => shown && tell("moved");
/** `canvas` is drawn at another scale: said of the map that shows only, not of one a draw is still making. */
export const surfaceZoomed = (canvas: HTMLElement) => shown?.canvas === canvas && tell("zoomed");
