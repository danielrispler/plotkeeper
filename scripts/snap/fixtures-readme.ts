// The README's pictures (`npm run snap:readme`): fixtures that draw this repository's own map. Each script fails when its picture's content is missing.

import { readFileSync } from "node:fs";
import type { Fixture } from "./base.ts";
import { mapBaseOf } from "./fixtures-map.ts";
import { at, busyPlace, mapState } from "./fixtures-shared.ts";

// The repository's map, read when the fixture is built, so the picture follows it.
const realMap = readFileSync(new URL("../../system-map.json", import.meta.url), "utf8");
type RealMap = { parts: { id: string; zone?: string }[]; zones: { id: string }[]; actors: { id: string }[] };

// The hero's hand-set spots for the top level: a part outside every zone, a zone and an actor. A new one of these has none, and the script fails.
const heroSpots: Record<string, [number, number]> = {
  agents: at(70, 190), plugins: at(290, 190), hook: at(580, 190), core: at(870, 190),
  window: at(290, 400), "server-crate": at(580, 400), understanding: at(870, 400), writer: at(1075, 400),
  "npm-package": at(290, 610), "map-engine": at(580, 610), workbench: at(870, 610), github: at(1075, 610),
};

/** The README hero: the real map with its zone closed, and the busy sessions on it. */
const readmeHero = (): Fixture => {
  const map: RealMap = JSON.parse(realMap);
  const top = [...map.parts.filter((part) => !part.zone).map((part) => part.id), ...map.zones.map((zone) => zone.id), ...map.actors.map((actor) => actor.id)];
  const counts = Object.fromEntries(map.zones.map((zone) => [zone.id, map.parts.filter((part) => part.zone === zone.id).length]));
  return mapBaseOf(`
      const top = ${JSON.stringify(top)}, counts = ${JSON.stringify(counts)};
      for (const id of ${JSON.stringify(top.filter((id) => !(id in heroSpots)))}) log("snap:fail " + id + " has no set position on the hero: add it to heroSpots in fixtures-readme.ts");
      if (!document.querySelector("#map .map-canvas")) return log("snap:fail the page did not open on a map");
      for (const id of top) if (!document.querySelector('#map [data-id="' + id + '"]')) log("snap:fail " + id + " has no plate on the hero");
      for (const [id, count] of Object.entries(counts)) {
        const zone = document.querySelector('#map .plate.zone[data-id="' + id + '"]');
        if (!zone) log("snap:fail the zone " + id + " is not drawn closed");
        else if (zone.querySelector(".plate-count")?.textContent !== count + (count === 1 ? " part" : " parts")) log("snap:fail " + id + " counts " + zone.querySelector(".plate-count")?.textContent + ", the map has " + count);
      }
      for (const node of document.querySelectorAll("#map .plate-name, #map .plate-caption, #map .plate-count, #map .actor")) if (node.scrollWidth > node.clientWidth) log("snap:fail a caption is cut short: " + node.textContent);
      frame("on the readme hero");
      checkColours("on the readme hero");
      log("base ok");`, {
    map_state: mapState({ source: realMap, fog: { understanding: "thin" }, user: { tiers: {}, positions: heroSpots } }),
    map_place: busyPlace("server"),
  });
};

export const readmeFixtures = { readmeHero };
