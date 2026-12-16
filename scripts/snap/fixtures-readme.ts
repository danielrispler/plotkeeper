// The README's pictures (`npm run snap:readme`): fixtures that draw this repository's own map. Each script fails when its picture's content is missing.

import { readFileSync } from "node:fs";
import type { Fixture } from "./base.ts";
import type { MapDraft, SummaryLine } from "../../ui/types.ts";
import { group, mapBaseOf, verdict } from "./fixtures-map.ts";
import { at, busyPlace, busySessions, mapState, session } from "./fixtures-shared.ts";

// The repository's map, read when the fixtures are built, so the README's pictures follow it.
export const realMap = readFileSync(new URL("../../system-map.json", import.meta.url), "utf8");
// The README pictures' size: `npm run snap:readme` draws them at it, and `snap:all` draws these fixtures at it.
export const readmeSize = "1400x800";
type RealMap = { parts: { id: string; zone?: string }[]; zones: { id: string }[]; actors: { id: string }[] };

// The hero's hand-set spots for the top level: a part outside every zone, a zone and an actor. A new one of these has none, and the script fails.
const heroSpots: Record<string, [number, number]> = {
  agents: at(70, 130), plugins: at(290, 130), hook: at(580, 130), core: at(870, 130), apps: at(1075, 130),
  window: at(290, 300), "server-crate": at(580, 300), understanding: at(870, 300), writer: at(1075, 300),
  "npm-package": at(290, 470), "map-engine": at(580, 470), workbench: at(870, 470), github: at(1075, 470),
  site: at(580, 640),
};

// The busy sessions with one that needs you (story 4): Ship PR 286, on Hook. The brief GIF shows them too.
export const readmeSessions = () => busySessions().filter((one) => one.id !== "s6");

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
      for (const node of document.querySelectorAll("#map .plate-name, #map .plate-caption, #map .plate-count, #map .actor")) if (node.scrollWidth > node.clientWidth || node.scrollHeight > node.clientHeight) log("snap:fail a caption is cut short: " + node.textContent);
      // One "needs you" (story 4): the top bar's chip and one session row.
      const chip = document.getElementById("needs-you").textContent;
      const asking = [...document.querySelectorAll("#groups .session-row")].filter((row) => row.textContent.includes("Needs you")).length;
      if (chip !== "1 needs you" || asking !== 1) log("snap:fail the hero shows " + JSON.stringify(chip) + " and " + asking + " Needs you rows, not one");
      frame("on the readme hero");
      checkColours("on the readme hero");
      log("base ok");`, {
    map_state: mapState({ source: realMap, fog: { understanding: "thin" }, user: { tiers: {}, positions: heroSpots } }),
    map_place: busyPlace("server"),
    sessions: readmeSessions(),
  });
};

// The Spotlit still's spots: the rail covers the left of the map, so the parts the picture is about, Window and the closed zone, sit in the middle columns.
const spotlitSpots: Record<string, [number, number]> = {
  ...heroSpots, plugins: at(290, 190), "npm-package": at(290, 400), workbench: at(290, 610),
  hook: at(580, 190), window: at(580, 400), "map-engine": at(580, 610),
  core: at(870, 190), "server-crate": at(870, 400), understanding: at(870, 610),
  agents: at(70, 190), apps: at(1075, 190), writer: at(1075, 400), github: at(1075, 610), site: at(580, 820),
};

// The Spotlit session's story, adapted from PR #848's work (zones): #834's newest turn drew a zone on the map in the window and read it in the server's map
// code, which sits in the closed zone; its earlier turn changed the core.
const spotHeadline = "Drew a zone closed as one plate, with its + opening it in place.";
const spotLines: SummaryLine[] = [
  { kind: "why", text: "A closed zone is one plate with a stacked edge and its part count; the plus opens it, and nothing else on the map moves." },
  { kind: "reported", text: "The Map diff now reads each part's zone, so a PR that moves a part between zones shows it as Edited." },
  { kind: "open", text: "Nobody looked at it in a real window." },
];
const spotPlace = { "ui/map.ts": ["window"], "ui/map-model.ts": ["window"], "ui/map-zone-sheet.ts": ["window"], "server/src/map_diff.rs": ["map-briefs-runs"], "core/lib.rs": ["core"], "hook/src/main.rs": ["hook"], "docs/notes.md": [] };

/** The README's Spotlit session: the whole page on the real map, one session spotlit, its turn's Headline in the session panel. */
const readmeSpotlit = (): Fixture => {
  const now = Date.now();
  const turn = (id: string, startedAgo: number, endedAgo: number, ...paths: string[]) => ({
    started_at: now - startedAgo * 60e3, ended_at: now - endedAgo * 60e3, prompt: "Draw a zone closed as one plate", id, message: "Done.", checks: [], listed: [],
    files: { files: paths.map((path) => ({ root: "/w/plotkeeper", path, from: null, added: 18, removed: 4, agent: null })), merged: 0 },
  });
  const zones = session("s1", "#834 · Zones", "your_turn", {
    turns: [turn("t1", 90, 70, "core/lib.rs"), turn("t2", 25, 4, "ui/map.ts", "ui/map-model.ts", "ui/map-zone-sheet.ts", "server/src/map_diff.rs")],
    transcript: { intention: "Drew a zone closed as one plate", steps_ago: 0, responses: [], unavailable: null, context: { tokens: 85000 }, branch: "issue-834-zones", model: "claude-opus-5-5", effort: "high" },
    identity: { issue: 834, branch: "issue-834-zones", pr: null, worktree: "", name: "#834 \u00B7 Zones" }, unseen: true, line: "Drew a zone closed as one plate",
  });
  const sessions = [
    zones,
    session("s2", "Ship PR 286", "needs_you", { turns: [turn("t3", 30, 5, "hook/src/main.rs")] }),
    session("s3", "#843 · Zone marks", "running"),
    session("s4", "#55 · Delete default", "your_turn"),
  ];
  const page = mapBaseOf(`
      const map = document.querySelector("#map .map-canvas");
      if (!map) return log("snap:fail the page did not open on a map");
      // The session panel (#1023): the newest turn's row is its Headline, opened in place to the writer's lines.
      const newest = document.querySelector('#session-panel .since-turn[data-turn="1"]');
      if (!newest?.checkVisibility() || document.getElementById("session-details").getAttribute("aria-expanded") !== "false") log("snap:fail the latest turn is not visible with Details closed");
      const headline = newest?.querySelector(".since-h")?.textContent;
      if (headline?.trim() !== ${JSON.stringify(spotHeadline)}) log("snap:fail the panel's newest row is " + JSON.stringify(headline));
      newest?.querySelector(".since-line").click();
      await wait(200);
      if (!newest?.querySelector(".since-said")) log("snap:fail the newest row did not open to the writer's lines");
      document.getElementById("fit-map-button").click();
      await wait(300);
      const own = document.querySelector('#groups .session-row[data-key="s1 "]');
      if (!own) return log("snap:fail the spotlit session has no row");
      own.dispatchEvent(new PointerEvent("pointerenter"));
      await wait(200);
      const lit = (id) => document.querySelector('#map .plate[data-id="' + id + '"]');
      for (const id of ["window", "server-crate"]) if (!lit(id)?.classList.contains("foot-firm")) log("snap:fail " + id + " has no firm footprint: " + lit(id)?.className);
      if (!lit("core")?.classList.contains("foot-faint")) log("snap:fail Core, of an earlier turn, has no faint footprint");
      const chips = [...document.querySelectorAll("#map .spot-chip")].map((c) => c.closest(".plate").dataset.id + (c.querySelector(".spot-chip-line") ? " with its line" : "")).sort().join("|");
      if (chips !== "server-crate|window with its line") log("snap:fail the chips are on " + chips);
      if (lit("window")?.querySelector(".session-badge")) log("snap:fail the lit part still shows its badge");
      checkColours("on the spotlit session");
      frame("on the spotlit session");
      log("base ok");`, {
    map_state: mapState({ source: realMap, fog: { understanding: "thin" }, user: { tiers: {}, positions: spotlitSpots } }),
    map_place: spotPlace,
    turn_summary: { __by: "id", values: Object.fromEntries(["t1", "t2", "t3"].map((id) => [id, { summary: { summary: spotHeadline, headline: spotHeadline, lines: spotLines } }])) },
    select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
    // Context mode, the session panel (#1023): its issue and title as its purpose, which opens the Goal, and the issue as a link in the header.
    cards: { brief: null, goal: "Let a reader close a zone of the map to one plate and open it in place.", answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] },
    issue_title: { title: "Map: zones a reader can close and open", url: "https://github.com/danielrispler/plotkeeper/issues/834" },
  });
  return { ...page, sessions, selected: { session: zones, agent: null } };
};

// First map's review screen on this repository's own map, as if it had none: the real parts, captions, purposes and zone, every writer and reviewer answered.
const readmeFirstMap = (): Fixture => {
  const map: RealMap = JSON.parse(realMap);
  const parts = map.parts.map((part) => part.id);
  const zone = map.zones[0].id;
  const outside = map.parts.filter((part) => !part.zone).map((part) => part.id);
  const inside = map.parts.filter((part) => part.zone).map((part) => part.id);
  const draft: MapDraft = {
    map: JSON.stringify(map),
    groups: [group(outside, "done"), group(inside, "done"), { parts: [], zones: [zone], state: "done", why: null, redraft: false, undone: false }],
    verdicts: { ...Object.fromEntries(parts.map((id) => [id, verdict(id)])), [zone]: { ...verdict(zone), id: `zone:${zone}/purpose` } },
    rewritten: {}, settled: [], not_written: [], loose: [], ready: true, path: "/w/plotkeeper/system-map.json", pr_muted: null,
  };
  return mapBaseOf(`
      const screen = document.querySelector("#map .map-scan.map-drafting");
      if (!screen) return log("snap:fail no Map draft: " + document.getElementById("map-body").textContent.replace(/\\s+/g, " ").slice(0, 200));
      for (const id of ${JSON.stringify([...parts, zone])}) {
        if (!screen.querySelector('.map-drafting-part[data-id="' + id + '"]')) log("snap:fail " + id + " has no card on the review screen");
        if (!screen.querySelector('.map-scan-canvas .map-world [data-id="' + id + '"]')) log("snap:fail " + id + " is not drawn on the review screen's canvas");
      }
      // The camera. The canvas fits itself, at the map's least zoom, which cuts this map's plates off, at its first layout after it changes
      // size; in a snap's Chrome that is often only the screenshot, where Chrome also makes the page its picture's size. So the canvas takes
      // its height in the picture now, and the plates are framed whole, filling it, by a stylesheet rule that outranks the transform its fit
      // writes inline.
      {
        const canvas = document.querySelector("#map .map-scan-canvas");
        canvas.style.height = canvas.clientHeight + outerHeight - innerHeight + "px";
        const framing = document.createElement("style");
        const frame = (transform) => (framing.textContent = "#map .map-scan-canvas .map-world { transform-origin: 0 0 !important; transform: " + transform + " !important; }");
        frame("none");
        document.head.append(framing);
        const area = canvas.getBoundingClientRect();
        const boxes = [...canvas.querySelectorAll(".map-world .plate:not(.zone-frame .plate), .map-world .zone-frame")].map((node) => node.getBoundingClientRect());
        const [x0, x1] = [Math.min(...boxes.map((b) => b.left)), Math.max(...boxes.map((b) => b.right))].map((x) => x - area.left);
        const [y0, y1] = [Math.min(...boxes.map((b) => b.top)), Math.max(...boxes.map((b) => b.bottom))].map((y) => y - area.top);
        const gutter = 40;
        const fit = Math.min((area.width - 2 * gutter) / (x1 - x0), (area.height - 2 * gutter) / (y1 - y0));
        frame("translate(" + (area.width - fit * (x0 + x1)) / 2 + "px, " + (area.height - fit * (y0 + y1)) / 2 + "px) scale(" + fit + ")");
      }
      // Every plate lies whole on the canvas as the picture has it: inside it, and clear of the review panel over its right. So the canvas
      // already has its height in the picture, where the page is \`outerHeight - innerHeight\` taller.
      const room = document.querySelector("#map .map-scan-canvas").getBoundingClientRect();
      const pictured = document.querySelector("#map .map-scan").getBoundingClientRect().bottom + outerHeight - innerHeight;
      if (Math.abs(room.bottom - pictured) > 1) log("snap:fail the canvas ends at " + Math.round(room.bottom) + " px, not at " + Math.round(pictured) + " as in the picture");
      // The frame holds against the canvas's own fit, which writes the world's transform inline, as here.
      {
        const world = document.querySelector("#map .map-scan-canvas .map-world");
        const [framed, was] = [getComputedStyle(world).transform, world.style.transform];
        world.style.transform = "translate(0px, 0px) scale(1)";
        if (getComputedStyle(world).transform !== framed) log("snap:fail the canvas's own fit undoes the frame: " + getComputedStyle(world).transform + ", not " + framed);
        world.style.transform = was;
      }
      const panelBox = document.querySelector("#map .map-drafting-panel").getBoundingClientRect();
      for (const plate of document.querySelectorAll("#map .map-drafting .plate[data-id]")) {
        const box = plate.getBoundingClientRect();
        if (box.left < room.left || box.top < room.top || box.bottom > room.bottom || box.right > Math.min(room.right, panelBox.left)) log("snap:fail the plate " + plate.dataset.id + " is not whole on the canvas: " + JSON.stringify([box.left, box.top, box.right, box.bottom].map(Math.round)) + " in " + JSON.stringify([room.left, room.top, Math.min(room.right, panelBox.left), room.bottom].map(Math.round)));
      }
      if (!document.querySelector('#map .map-drafting .zone-frame[data-id="${zone}"]')) log("snap:fail the zone ${zone} has no frame");
      log("base ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_draft: draft,
    sessions: [],
  });
};

export const readmeFixtures = { readmeHero, readmeSpotlit, readmeFirstMap };
