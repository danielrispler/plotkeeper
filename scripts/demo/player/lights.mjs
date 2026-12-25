// The parts that the page around a frame points at (#1613): they stay as they are, and the rest of the map steps back as it does behind the
// explanation. The page draws its map anew at any time, so what is lit hangs on the ids of what is drawn and not on the nodes.
import { partsOf } from "./model.mjs";

const fades = `@media (prefers-reduced-motion: no-preference) {
    .map-world :is(.plate, .actor):not(.dragging) { transition: opacity var(--motion), box-shadow var(--plate-move) }
    .map-world :is(.link, .link-mark, .plate-fog) { transition: opacity var(--motion) }
  }`;
const having = (name, ids) => ids.map((id) => `[${name}=${JSON.stringify(id)}]`);

/**
 * The lights of the page whose own modules are given. It gives `light(kind)`, which lights the parts of that kind, or none with null, keeps
 * them as they are now, and gives their ids. `steps()` are those of the explanation to read.
 */
export function lightsOf({ map, model, agents: { agentsHere, currentPlacement, onAgents } }, steps) {
  const sheet = document.createElement("style");
  document.head.append(sheet);
  let pointed = null;
  function light() {
    const view = map.currentMap();
    if (!view || pointed === null) {
      if (sheet.textContent) sheet.textContent = fades;
      return [];
    }
    const parts = view.doc.parts.map(({ id }) => id);
    const ids = partsOf(pointed, {
      parts, placed: currentPlacement(), fog: view.state.fog, steps: steps(),
      agents: parts.flatMap((part) => agentsHere([part]).map(({ key }) => ({ part, files: agentsHere(parts).find((one) => one.key === key).files }))),
    });
    // A closed zone's plate stands for the parts in it, and for the ends of their links.
    const drawnAs = (id) => model.drawnAs(view.zoneOf, id, view.open);
    const plates = new Set(ids.map(drawnAs));
    const lit = `:is(${[":has(:focus-visible)", ...having("data-id", [...plates])]})`;
    const links = view.doc.links.filter(({ from, to }) => plates.has(drawnAs(from)) && plates.has(drawnAs(to))).map(({ id }) => id);
    const stays = `:is(${[...having("data-link~", links), ...having("data-law-link", links)]})`;
    // An unread part's glow would outshine a lit one even as faint as its plate, so it steps back twice, and the rim beside it goes.
    const words = `${fades}
      .map-world :is(.plate, .actor, :is(.link, .link-mark):not(${stays})), .map-world .plate:not(${lit}) .plate-fog { opacity: var(--brief-dim) !important; }
      .map-world .plate:not(${lit}) { --mist-rim: 0px !important; }
      .map-world .plate${lit} { opacity: 1 !important; }`;
    if (sheet.textContent !== words) sheet.textContent = words;
    return ids;
  }
  onAgents(light);
  map.onDraw(light);
  return (kind) => {
    pointed = kind;
    return light();
  };
}
