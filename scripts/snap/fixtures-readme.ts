// The README's pictures (`npm run snap:readme`): fixtures that draw this repository's own map. Each script fails when its picture's content is missing.

import { readFileSync } from "node:fs";
import type { Fixture } from "./base.ts";
import type { MapDraft, MapWeek, SummaryLine } from "../../ui/types.ts";
import { draftHarness, group, mapBaseOf } from "./fixtures-map.ts";
import { at, busyPlace, busySessions, mapScanOf, mapState, session } from "./fixtures-shared.ts";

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
      // Move in close enough to show the chips that this still demonstrates.
      const scale = new DOMMatrixReadOnly(getComputedStyle(map.firstElementChild).transform).a;
      const focus = map.querySelector('.plate[data-id="window"]').getBoundingClientRect();
      map.dispatchEvent(new WheelEvent("wheel", { ctrlKey: true, cancelable: true,
        deltaY: -Math.log(0.96 / scale) / 0.012, clientX: focus.x + focus.width / 2, clientY: focus.y + focus.height / 2 }));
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

// A compact scan of plotkeeper's own parts and import links, before any writer text.
const firstRunParts = ["map-engine", "understanding", "hook", "window", "core", "site"];
const writtenParts = ["map-engine", "hook", "window"];
const firstRun = () => {
  const map: {
    parts: { id: string; name: string; caption: string; purpose: string; tier: string; paths: string[] }[];
    links: { id: string; kind: string; from: string; to: string }[];
  } = JSON.parse(realMap);
  const parts = firstRunParts.map((id) => {
    const part = map.parts.find((part) => part.id === id);
    if (!part) throw new Error(`The README's first run needs the repository's ${id} part`);
    const { name, caption, purpose, tier, paths } = part;
    return { id, name, caption, purpose, tier, paths, holds: [] };
  });
  const links = map.links.filter(({ kind, from, to }) => kind === "import" && firstRunParts.includes(from) && firstRunParts.includes(to));
  const source = (landed: string[]) => JSON.stringify({
    parts: parts.map((part) => landed.includes(part.id) ? part : { ...part, caption: "", purpose: "Not yet described." }),
    links, actors: [], laws: [],
  });
  const engineWeek = { lines: 36, commits: [], dependents: links.filter((link) => link.to === "map-engine").length };
  const week: MapWeek = {
    parts: { "map-engine": engineWeek, window: { lines: 14, commits: [], dependents: 0 }, understanding: { lines: 8, commits: [], dependents: 0 } },
    areas_changed: 3, commits_co_written: 1, session_parts_changed: 0,
    start: { part: "map-engine", lines: engineWeek.lines, dependents: engineWeek.dependents },
  };
  return { source, week };
};

const firstRunScan = mapScanOf({
  files: { hook: 24, "map-engine": 71, understanding: 88, window: 72, core: 57, site: 15 },
  unread_languages: [], loose_files: [], loose_tests: [], placements: [], ignore_candidates: [], splits: {},
});
// Headless Chrome's screenshot grows the viewport to the window's size once the script is done, and a canvas refits to a new size only
// then: the scan would refit there while a build keeps the camera it carried from the scan. The first-run stills lay the page out at the
// picture's height from the first draw, so the three agree as one window would.
const pictureHeight = `document.head.append(Object.assign(document.createElement("style"), { textContent: ".app { height: ${readmeSize.split("x")[1]}px !important; }" }));`;
const firstRunPage = (): Fixture => {
  const { source, week } = firstRun();
  return {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_scan: { ...firstRunScan, map: source([]) },
    map_week: week,
    projects: [{ path: "/w/plotkeeper", gone: false, temporary: false }],
    sessions: [],
    snapSetup: pictureHeight,
  };
};
const readmeFirstScan = (): Fixture => mapBaseOf(`
  if (![...document.querySelectorAll(".map-scan button")].some((button) => button.textContent === "Build my map" && button.checkVisibility())) log("snap:fail the README scan has no visible Build my map button");
  if (document.querySelectorAll(".map-canvas .plate").length !== ${firstRunParts.length} || !document.querySelector(".map-scan .week-line")?.textContent.includes("Your project changed in 3 areas this week")) log("snap:fail the README scan is missing its plates or weekly activity");
  log("base ok");`, firstRunPage());

// The build and the live map are reached as the product reaches them, by Build my map from the scan and Ready from the build, so the three
// stills share one camera and the build's plate positions.
const firstRunDraft = (): MapDraft => {
  const { source } = firstRun();
  return {
    map: source(writtenParts),
    groups: [group(writtenParts, "checking"), group(firstRunParts.filter((id) => !writtenParts.includes(id)), "writing")],
    verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false,
    path: "/w/plotkeeper/system-map.json", expected_ms: 60000,
  };
};
// A block of its own: the harness's names would clash with the base checks'.
const buildFromScan = `
    {
    ${draftHarness}
    const body = document.getElementById("map-body");
    answer("map_draft_start", ${JSON.stringify(firstRunDraft())});
    button(body, "Build my map")?.click();
    await wait(600);
    const screen = body.querySelector(".map-scan.map-drafting");
    if (!screen) return log("snap:fail Build my map did not open the README build");`;

const readmeFirstMap = (): Fixture => mapBaseOf(`
    ${buildFromScan}
    if (!screen.querySelector(".map-drafting-time")?.textContent.startsWith("Writing · ")) log("snap:fail the README build must show one writer group landed while another is still writing");
    const draftPlate = (id) => screen.querySelector('.plate[data-id="' + id + '"]');
    for (const id of ${JSON.stringify(firstRunParts)}) {
      const expected = ${JSON.stringify(writtenParts)}.includes(id) ? "Being checked" : "Being written…";
      if (draftPlate(id)?.querySelector(".plate-state")?.textContent !== expected) log("snap:fail the README build should show " + id + " as " + expected);
    }
    document.getElementById("build-details").click();
    screen.querySelector('.map-drafting-part[data-id="map-engine"] summary')?.click();
    const opened = screen.querySelector('.map-drafting-part[data-id="map-engine"] details[open]');
    if (!opened?.querySelector(".map-drafting-purpose")?.textContent || !draftPlate("map-engine")?.querySelector(".plate-caption")?.textContent) log("snap:fail the README build is missing the landed words");
    await wait(300);
    }
    log("base ok");`, firstRunPage());

const readmeFirstLive = (): Fixture => {
  const { source } = firstRun();
  const saved = { ...firstRunDraft(), map: source(firstRunParts), groups: [group(firstRunParts, "done")], ready: true, save: { state: "saved", exclude_failed: false } } satisfies MapDraft;
  const live = mapState({ source: saved.map, from: "checkout", personal: true, user: { tiers: {}, positions: {} } });
  return mapBaseOf(`
    ${buildFromScan}
    const before = Object.fromEntries([...screen.querySelectorAll(".plate[data-id]")].map((plate) => [plate.dataset.id, plate.getBoundingClientRect()]));
    answer("map_state", ${JSON.stringify(live)});
    await land(${JSON.stringify(saved)});
    await wait(600);
    if (body.querySelector(".map-drafting")) return log("snap:fail Ready did not open the README live map");
    if (!document.querySelector(".map-head")?.textContent.includes("Kept on this machine")) log("snap:fail the README live map is missing its Personal label");
    const week = document.querySelector("#map-week");
    if (!week?.textContent.includes("3 areas changed this week") || !week.querySelector("button")?.textContent.startsWith("Start with Map engine")) log("snap:fail the README live map is missing its weekly activity or starting part");
    if (document.querySelectorAll(".map-canvas .plate").length !== ${firstRunParts.length}) log("snap:fail the README live map is missing its plates");
    for (const [id, box] of Object.entries(before)) {
      const now = document.querySelector('.map-canvas .plate[data-id="' + id + '"]')?.getBoundingClientRect();
      if (!now || Math.abs(now.width - box.width) > 2 || Math.abs(now.left - box.left) > 2) log("snap:fail " + id + " moved or changed size at Ready");
    }
    }
    log("base ok");`, firstRunPage());
};

export const readmeFixtures = { readmeHero, readmeSpotlit, readmeFirstScan, readmeFirstMap, readmeFirstLive };
