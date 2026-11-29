// The README's brief GIF (`npm run snap:readme`, spec #893): a PR brief adapted from PR #848 (zones) playing on its Map diff, in frame mode.
// The `server-crate` zone is new and three parts move into it; #848 changed no flow, so no step has a hop. The map is the repository's own.

import { readFileSync } from "node:fs";
import type { BriefChapter, RatifyRow } from "../../ui/types.ts";
import type { Fixture } from "./base.ts";
import { at, briefOf, mapOpened, mapState, step } from "./fixtures-shared.ts";

const realMap = readFileSync(new URL("../../system-map.json", import.meta.url), "utf8");

// The steps, across the brief's overview and its one chapter. Each lights the parts it names; the zone holding them opens for it.
const steps = [
  { title: "A zone groups parts that belong together", lit: ["server", "install", "map-briefs-runs"] },
  { title: "Server keeps its own part", lit: ["server"] },
  { title: "Install joins it", lit: ["install"] },
  { title: "So does the map, briefs and runs part", lit: ["map-briefs-runs"] },
];
const ratifyTitle = "Accept or overturn";
const ratifyRows: RatifyRow[] = [
  { pr: 334, kind: "zone", id: "server-crate", text: "Server crate", change: "added", status: "not-yet", detail: null, mark: "zone:server-crate" },
  ...["server", "install", "map-briefs-runs"].map((id): RatifyRow => ({ pr: 334, kind: "part", id, text: id === "map-briefs-runs" ? "Map, briefs and runs" : id === "server" ? "Server" : "Install", change: "edited", status: "not-yet", detail: null, mark: `part:${id}` })),
];

const readmeBrief = (): Fixture => {
  const chapters: BriefChapter[] = [{
    behaviour: "zones", parts: ["server", "install", "map-briefs-runs"], title: "Zones", flags: [],
    steps: [
      step("Now", steps[1].title, "The server itself: the page's host, its API and its settings.", steps[1].lit),
      step("Now", steps[2].title, "Install wires each agent to the hook.", steps[2].lit),
      step("Now", steps[3].title, "The map's data, the briefs and the agent runs.", steps[3].lit),
    ],
  }];
  const view = briefOf([], false, {
    title: "Zones: a part group that opens in place", chapters,
    overview: [step("Where", steps[0].title, "The server's three parts now sit in one zone, which opens in place and closes again.", steps[0].lit)],
  });
  const diff = {
    pr: 334, base: "a".repeat(40), head: "b".repeat(40), source: realMap,
    parts: { server: "edited", install: "edited", "map-briefs-runs": "edited" } as const,
    zones: { "server-crate": "added" } as const, actors: {}, lines: [], laws: {},
  };
  const positions = {
    plugins: at(120, 120), hook: at(420, 120), core: at(720, 120), "npm-package": at(1020, 120),
    server: at(330, 420), install: at(620, 420), "map-briefs-runs": at(930, 420),
    understanding: at(330, 700), "map-engine": at(620, 700), window: at(930, 700), workbench: at(1230, 700),
    agents: at(120, 420), writer: at(1230, 420), github: at(1230, 120),
  };
  return {
    ...mapOpened(`
      const media = window.matchMedia.bind(window);
      window.matchMedia = (query) => (query.includes("prefers-reduced-motion") ? { ...media(query), matches: true } : media(query));
      const calm = document.createElement("style");
      calm.textContent = "*, *::before, *::after { transition: none !important; animation: none !important; }";
      document.head.append(calm);
      const steps = ${JSON.stringify(steps)};
      const title = () => document.querySelector("#map-brief .brief-title")?.textContent;
      const lit = () => [...document.querySelectorAll(".plate.lit")].map((p) => p.dataset.id).sort().join("|");
      const row = document.querySelector('#map-tray .tray-row[data-pr="334"]');
      if (!row) return log("snap:fail the tray has no row for the brief");
      document.getElementById("fit-map-button").click();
      await wait(500);
      await __snapFrame(1500);
      row.click();
      await wait(700);
      if (document.getElementById("map-brief").hidden) return log("snap:fail the tray did not open the brief");
      if (!document.querySelector(".plate.d-edited") || !document.querySelector(".d-added")) return log("snap:fail the Map diff is not showing");
      for (const [i, one] of steps.entries()) {
        if (i) { document.getElementById("brief-next").click(); await wait(700); }
        if (title() !== one.title) return log("snap:fail step " + (i + 1) + " is " + JSON.stringify(title()) + ", not " + JSON.stringify(one.title));
        if (lit() !== [...one.lit].sort().join("|")) log("snap:fail step " + (i + 1) + " lights " + lit() + ", not " + one.lit.join("|"));
        await __snapFrame(2000);
      }
      document.getElementById("brief-next").click();
      await wait(700);
      if (title() !== ${JSON.stringify(ratifyTitle)}) return log("snap:fail the last step is " + JSON.stringify(title()) + ", not Ratify");
      if (document.querySelectorAll("#map-brief .ratify-row").length !== ${ratifyRows.length}) log("snap:fail Ratify lists " + document.querySelectorAll("#map-brief .ratify-row").length + " rows, not ${ratifyRows.length}");
      if (document.getElementById("brief-next").disabled === false && document.querySelector("#map-brief .story-bar") === null) log("snap:fail Ratify is not the last step");
      await __snapFrame(3000);
      log("readme brief ok");`, {
      map_state: mapState({ source: realMap, user: { tiers: {}, positions }, ready: [{ number: 334, title: "Zones: a part group that opens in place", head: "b".repeat(40), brief: { stale: false, writing: false, chapters: ["Zones"], quiet: false } }] }),
      pr_brief: view,
      pr_map_diff: diff,
      pr_ratify: ratifyRows,
    }),
    snapDone: "readme brief ok", budget: 40000,
  };
};

export const readmeBriefFixtures = { readmeBrief };
