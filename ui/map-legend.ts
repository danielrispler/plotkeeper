// What the marks on the map mean (spec danielrispler/plotkeeper#1556, ticket #1566): a "?" at the map's lower right, on the live map and the free
// map, that opens the legend over it: the agents' states and a changed file, drawn by the map's own styles (`map-crew.css`), then the law marks
// and the mist, which only the live map draws, or the languages whose parts the free map draws without links. A native popover, so Esc closes it before any
// layer of the map and the button says whether it is open. Its rows are in the page only while it is open.

import { currentSurface, onSurface } from "./map-surface.js";
import { element, hint, keyed, patch, text } from "./dom.js";
import { agentColours, logoMark } from "./logos.js";
import { languagesLine, own, type Part } from "./map-model.js";
import { mistIntroduction } from "./introduce.js";
import { lookWords } from "./words.js";
import type { MapView } from "./map.js";

/** The live map as drawn, null on the free map, and the free map's languages with no reader. */
export type LegendDeps = { live: () => Pick<MapView, "state" | "scrub" | "timeline"> | null; unread: () => string[] };
let deps: LegendDeps;

function row(key: string, drawn: HTMLElement, words: string): HTMLElement {
  const [item, at] = [keyed(text("li", "", "legend-row"), `legend ${key}`), text("span", "", "legend-mark")];
  drawn.setAttribute("aria-hidden", "true");
  at.append(drawn);
  item.append(at, text("span", words));
  return item;
}

function agentRows(): HTMLElement[] {
  const colours = agentColours("claude");
  const avatar = (look: keyof typeof lookWords, words = "") => {
    const [node, face] = [text("span", "", "avatar"), text("span", "", "avatar-face")];
    node.dataset.look = look;
    node.style.setProperty("--disc", colours.disc);
    node.style.setProperty("--ink", colours.logo);
    face.append(logoMark("claude"));
    node.append(face);
    return row(look, node, lookWords[look] + words);
  };
  const pixel = text("span", "", "crew-pixel");
  pixel.style.setProperty("--disc", colours.disc);
  return [
    avatar("editing", ", on the part where it last changed a file"), avatar("reading", ", it has changed nothing this turn"),
    row("pixel", pixel, "A file it changed"), avatar("needs-you"), avatar("finished", ", and you haven't looked yet"),
  ];
}

function liveRows({ state, scrub }: Pick<MapView, "state" | "scrub">, parts: Part[]): HTMLElement[] {
  const swatch = (strength: "thin" | "thick") => text("span", "", `mist-swatch ${strength}`);
  const misted = !scrub && parts.some((part) => own(state.fog, part.id));
  return [
    row("check", text("span", "", "law-mark check"), "A law, backed by a check"),
    row("trust", text("span", "", "law-mark trust"), "A law, on trust"),
    row("broken", text("span", "", "law-broken"), "A test that backs a law failed on main"),
    // A personal map's mist comes from its own reads alone, and never says why it is stronger.
    ...(state.personal && !misted ? [] : [row("mist", hint(keyed(swatch("thin"), "legend mist swatch"), mistIntroduction), "Mist: changes you haven't caught up on")]),
    ...(state.personal ? [] : [row("thick", swatch("thick"), "Stronger mist: laws, links or flows changed")]),
  ];
}

function drawLegend() {
  const [button, legend, surface] = [element("map-legend-button"), element("map-legend"), currentSurface()];
  const live = surface?.kind === "live" ? deps.live() : null;
  // The Map draft has its own panel there, and Timeline mode its strip.
  if (!surface || surface.kind === "draft" || (live ? live.timeline : !surface.now)) {
    if (legend.matches(":popover-open")) legend.hidePopover();
    const focused = document.activeElement === button;
    button.hidden = true;
    if (focused) (surface?.canvas ?? element("map")).focus({ preventScroll: true });
    return;
  }
  button.hidden = false;
  if (!legend.matches(":popover-open")) return;
  fill();
}

function fill() {
  const surface = currentSurface();
  if (!surface) return;
  const live = surface.kind === "live" ? deps.live() : null;
  const languages = live ? null : languagesLine(deps.unread());
  const list = keyed(text("ul", "", "legend-list"), "legend list");
  list.setAttribute("role", "list");
  list.append(...(surface.now ? agentRows() : []), ...(live ? liveRows(live, surface.doc.parts) : []), ...(languages ? [text("li", languages, "legend-languages")] : []));
  patch(element("map-legend"), [list]);
}

/** Wires the "?" and its legend, drawn as it opens and with each draw of the map while it is open. */
export function startMapLegend(given: LegendDeps) {
  deps = given;
  hint(element("map-legend-button"), "What the marks on the map mean", "start");
  const legend = element("map-legend");
  legend.addEventListener("beforetoggle", (event) => {
    if ((event as ToggleEvent).newState === "open") fill();
    else legend.replaceChildren();
  });
  onSurface((change) => {
    if (change === "swapped" || change === "drawn") drawLegend();
  });
}
