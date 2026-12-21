// The history strip in the part sheet and a commit on the map.
import type { HistoricalMap, HistoryEntry, HistoryPage } from "../../ui/types.ts";
import { base, type Fixture } from "./base.ts";
import { brokenCi, draftHarness, mapBaseOf, savedCheckout, zonesFile } from "./fixtures-map.ts";
import { busyPlace, busySessions, mapFile, mapOpened, mapState } from "./fixtures-shared.ts";

// A part's history strip and a past commit (#313): the shell's sheet open on a part with four commits, the newest two not caught up on;
// scrubbing to an older one shows that commit's map (without the workbench) read-only, with no fog, broken-law mark or live agent and a
// banner; "Files" opens the commit's diff in the drawer; Esc then peels the drawer, the past commit, the sheet and the view, in that order.
const past = JSON.parse(mapFile);
past.parts = past.parts.filter((part: { id: string }) => part.id !== "workbench");
past.links = past.links.filter((link: { from: string; to: string }) => link.from !== "workbench" && link.to !== "workbench");
const strip = (n: number, label: string, fogged: boolean, pr: number) => ({ commit: `${n}`.repeat(40), short: `${n}`.repeat(7), label, fogged, pr, brief: pr === 306 ? pr : null, placement: "own" as const });
export const mapScrubbed = (): Fixture => {
  const esc = `document.dispatchEvent(new KeyboardEvent("keydown", { code: "Escape", key: "Escape", bubbles: true }));
      await wait(100);`;
  const f = mapOpened(`
      await wait(200);
      if (!document.querySelector("#map .plate .law-broken") || !document.querySelector("#map .session-badge")) return log("snap:fail the live map lacks its mark or badges");
      document.querySelector("#map .plate[data-id=shell]").click();
      await wait(200);
      if (!document.querySelector("#map-sheet .catch-up-card")) return log("snap:fail the live sheet has no catch-up card");
      const liveEdits = document.querySelector("#map-sheet .sheet-edits");
      if (!liveEdits || liveEdits.checkVisibility()) log("snap:fail the live sheet's light edits are not under Details");
      const rows = [...document.querySelectorAll("#map-sheet .hist-row")];
      if (rows.length !== 4) return log("snap:fail expected 4 strip rows, saw " + rows.length);
      if (rows.filter((r) => r.classList.contains("fogged")).length !== 2 || !rows[0].classList.contains("fogged") || rows[3].classList.contains("fogged")) log("snap:fail fogged rows");
      const offers = [...document.querySelectorAll("#map-sheet .hist-pr")];
      if (offers.length !== 4 || offers.some(b => b.textContent !== "Open PR")) return log("snap:fail every PR should open");
      rows[2].querySelector(".hist-commit").click();
      await wait(200);
      const banner = document.getElementById("map-banner");
      if (!banner.textContent.includes("The map as it was at #150 · changed 1 part") || !banner.textContent.includes("Back to now")) return log("snap:fail banner: " + banner.textContent);
      if (document.querySelector("#map .session-badge, #map .spot-chip, #map-not-placed .not-placed-line")) log("snap:fail a live session shows in the past");
      if (document.querySelector("#map .plate .law-broken")) log("snap:fail a broken-law mark shows in the past");
      if (document.querySelector("#map .plate:is(.fog-thin, .fog-thick, .fog-next)")) log("snap:fail fog shows in the past");
      if (document.querySelector("#map .plate[data-id=workbench]")) log("snap:fail the workbench was not yet there");
      if (!document.querySelector("#map-sheet .sheet")) log("snap:fail the sheet closed on a scrub");
      if (document.querySelector("#map-sheet .catch-up-card")) log("snap:fail a past commit's sheet has a catch-up card");
      const pastSheet = document.querySelector("#map-sheet .sheet");
      const rowsSurface = pastSheet.querySelector(".sheet-folds");
      if (!rowsSurface.previousElementSibling?.matches(".sheet-purpose, .sheet-caption")) log("snap:fail the past sheet's rows do not follow its description");
      pastSheet.querySelector(".sheet-details").click();
      const pastTier = pastSheet.querySelector(".sheet-tier");
      if (pastTier?.tagName !== "SPAN" || !pastTier.checkVisibility() || pastSheet.querySelector(".sheet-ci-chip, .sheet-ci-fail")) log("snap:fail the past sheet has no plain tier or shows live CI");
      pastSheet.querySelector(".sheet-details").click();
      // Else closing the drawer gives Details the focus back, and the next Esc closes its hint first.
      document.activeElement.blur();
      if (document.querySelector("#map-sheet .sheet-edits")) log("snap:fail a past commit's sheet offers light edits");
      if (!document.querySelector("#map-sheet .hist-row.current")) log("snap:fail no current row");
      rows[2].querySelector(".hist-files").click();
      await wait(150);
      if (!document.querySelector("#map-drawer .drawer-code")?.textContent.includes("+two")) return log("snap:fail the diff is not in the drawer");
      if ([...document.querySelectorAll("#map-drawer .drawer-jump")].map((b) => b.textContent).join() !== "Open on GitHub") log("snap:fail the commit's jump");
      ${esc}
      if (document.querySelector("#map-drawer .drawer") || !banner.textContent.includes("The map as it was")) return log("snap:fail the first Esc did not close the drawer alone");
      document.querySelectorAll("#map-sheet .hist-row")[2].querySelector(".hist-files").click();
      await wait(150);
      ${esc}
      ${esc}
      if (banner.textContent !== "" || !document.querySelector("#map .plate .law-broken") || !document.querySelector("#map-sheet .sheet")) return log("snap:fail the second Esc did not return to now alone: " + banner.textContent);
      document.querySelectorAll("#map-sheet .hist-row")[2].querySelector(".hist-commit").click();
      await wait(200);
      if (!document.getElementById("map-banner").textContent.includes("The map as it was")) return log("snap:fail could not scrub again");
      const pastPlate = document.querySelector("#map .plate[data-id=core] .plate-open");
      const sent = window.fetch;
      let writes = 0;
      window.fetch = (url, init) => { if (String(url).includes("/map_save_")) writes++; return sent(url, init); };
      await __snapDrag(pastPlate, 160, 0);
      if (writes || document.querySelector("#map .layout-selected")) log("snap:fail dragging the historical map wrote personal state");
      log("scrubbed ok");`, {
    map_state: mapState({ ci: brokenCi, fog: { shell: "thick", core: "thin" } }),
    map_place: busyPlace(),
    map_history: { history: mapState().history, stop: "start", cursor: null, reached: 1800000000,
      entries: [strip(4, "#306 Live agents on the map", true, 306), strip(3, "#210 Fog engine", true, 210), strip(2, "#150 Plates and links", false, 150), strip(1, "#101 Map first drawn", false, 101)] },
    map_at: { pr: 150, placement: "own", parts: ["shell"], removed: 0, unowned: 0, commit: "2".repeat(40), short: "2222222", label: "#150 Plates and links", source: JSON.stringify(past) },
    // History was left open in this browser (#637), so the strip shows.
    storage: { "map-sheet-folds": JSON.stringify(["history"]) },
    map_commit: { commit: "2".repeat(40), short: "2222222", label: "#150 Plates and links", url: "https://github.com/danielrispler/plotkeeper/commit/" + "2".repeat(40), files: [{ path: "src-tauri/src/map.rs", diff: "@@ -1,2 +1,2 @@\n-one\n+two" }, { path: "ui/map.ts", diff: "@@ -1 +1,2 @@\n+three" }] },
  });
  return { ...f, realPointer: true, snapDone: "scrubbed ok", sessions: busySessions(), selected: { session: busySessions()[6], agent: null } };
};

/** A part's History fold whose read fails: its place says so, with Try again, never "Reading the history…". */
export const mapHistoryUnread = (): Fixture =>
  mapOpened(`
    await wait(200);
    document.querySelector("#map .plate[data-id=shell]").click();
    await wait(300);
    const line = document.querySelector("#map-sheet .hist [role=alert]");
    if (!line?.textContent.startsWith("The history could not be read.")) return log("snap:fail no failed-read line in History: " + document.querySelector("#map-sheet .hist")?.textContent);
    if (document.querySelector("#map-sheet .hist").textContent.includes("Reading the history")) log("snap:fail the loading line stays beside the error");
    if (![...line.querySelectorAll("button")].some((b) => b.textContent === "Try again")) log("snap:fail History's failed read has no Try again");
    log("history unread ok");`, {
    map_state: mapState({ fog: { shell: "thick" } }),
    map_place: busyPlace(),
    map_history: { __throw: "git failed" } as never,
    storage: { "map-sheet-folds": JSON.stringify(["history"]) },
    snapDone: "history unread ok",
  });

export const mapPersonalHistory = (): Fixture =>
  mapBaseOf(`
    {
    ${draftHarness}
    const restore = button(document.querySelector(".map-scan-panel"), "Restore your map");
    if (!restore) return log("snap:fail no backup to restore");
    answer("map_restore", { state: "saved", exclude_failed: false });
    answer("map_state", ${JSON.stringify(savedCheckout)});
    restore.click();
    await wait(300);
    const app = document.querySelector("#map .plate[data-id=app]");
    if (!app || sentOf("map_restore").length !== 1) return log("snap:fail Restore did not reopen the map");
    app.click();
    await wait(200);
    const history = document.querySelector("#map-sheet .hist");
    const track = button(history, "Track with Git");
    if (track || !history.textContent.includes("No commits for this part on this page")) return log("snap:fail unexpected empty Personal history");
    history.scrollIntoView({ block: "nearest" });
    }
    log("base ok");`, { map_state: mapState({ status: "none", from: null, source: null, backup: "available" }),
      map_history: base.map_history, storage: { "map-sheet-folds": JSON.stringify(["history"]) } });

const recent = strip(4, "#306 Live agents on the map", true, 306);
const earlier: HistoryEntry = { ...strip(3, "#210 Fog engine", false, 210), placement: "today" };
const direct: HistoryEntry = { ...earlier, commit: "1".repeat(40), short: "1111111", label: "Read the hook log", pr: null };

function historyFold(entries: HistoryEntry[], stop: HistoryPage["stop"], personal = false): Fixture {
  const state = mapState(personal ? { personal, from: "checkout" } : {});
  const more = stop === "limit" ? "Look further" : stop === "rows" ? "Show older" : "";
  return mapOpened(`
    document.querySelector("#map .plate[data-id=shell]").click();
    await wait(250);
    const strip = document.querySelector("#map-sheet .hist");
    if (!strip || strip.querySelectorAll(".hist-row").length !== ${entries.length}) return log("snap:fail history count");
    if (strip.textContent.includes("Track with Git")) log("snap:fail tracking in history");
    if (${personal} && !strip.textContent.startsWith("Placed by today's parts")) log("snap:fail no Personal line");
    const divider = strip.querySelector(".hist-divider");
    if (${!personal && entries.includes(earlier)} ? divider?.nextElementSibling?.dataset.commit !== "${earlier.commit}" : !!divider) log("snap:fail placement divider");
    const more = strip.querySelector(".hist-more");
    if ((more?.textContent ?? "") !== "${more}") log("snap:fail wrong history action");
    if (${stop === "limit"} && !strip.textContent.includes("Looked back to March 2025")) log("snap:fail missing month");
    (more ?? strip).scrollIntoView({ block: "nearest" });
    if (strip.scrollWidth > strip.clientWidth + 1) log("snap:fail history overflows");
    log("history ok");`, {
    map_state: state,
    map_history: { history: state.history, entries, stop, cursor: stop === "rows" ? 24 : stop === "limit" ? 2000 : null, reached: Date.UTC(2025, 2, 15) / 1000 },
    storage: { "map-sheet-folds": JSON.stringify(["history"]) },
    contrast: true, snapDone: "history ok",
  });
}

// Each screenshot ends at one zoom and checks the brackets' computed treatment as well as the banner's count.
function markedCommit(placement: HistoricalMap["placement"], overview: boolean): Fixture {
  const today = zonesFile();
  const rewound = JSON.parse(today);
  rewound.parts = rewound.parts.filter((part: { id: string }) => part.id !== "workbench");
  rewound.links = rewound.links.filter((link: { from: string; to: string }) => link.from !== "workbench" && link.to !== "workbench");
  const pending = JSON.parse(today);
  pending.parts.find((part: { id: string }) => part.id === "shell").name = "Pending shell rename";
  const oldRow = { ...recent, placement: "own" as const };
  const todayRow = { ...earlier, placement: "today" as const };
  const own: HistoricalMap = { ...oldRow, source: JSON.stringify(rewound), parts: ["core", "shell"], removed: 0, unowned: 0 };
  const current: HistoricalMap = { ...todayRow, source: today, parts: ["daemon"], removed: 0, unowned: 3 };
  const state = mapState({ source: JSON.stringify(pending),
    edits: { count: 1, notes: ["Renamed Shell"], pr: null, written: false, committed: false },
    user: { ...mapState().user, open: ["terminals"] },
    fog: { shell: "thick" },
  });
  const target = placement === "own" ? own : current;
  return mapOpened(`
    {
    ${draftHarness}
    const banner = document.querySelector("#map-banner");
    const marks = () => [...document.querySelectorAll("#map .plate.commit-bracket")];
    const frames = () => [...document.querySelectorAll("#map .zone-frame")].map((node) => node.dataset.id).join();
    const markIds = () => marks().map((node) => node.dataset.id).sort().join();
    const checkMarks = () => {
      const count = Number(banner.querySelector(".banner-text").textContent.match(/changed ([0-9]+) parts?/)?.[1]);
      if (marks().length !== count) log("snap:fail bracket count differs from the banner");
      if (marks().some((node) => getComputedStyle(node, "::after").backgroundImage === "none")) log("snap:fail brackets are hidden");
    };
    if (frames() !== "terminals" || !document.querySelector("#map .plate[data-id=shell]").textContent.includes("Pending shell rename") ||
        document.querySelector("#map-edits").hidden) return log("snap:fail missing live zone or pending edits");
    document.querySelector("#map .plate[data-id=shell] .plate-open").click();
    await wait(200);
    const pressCommit = async (at) => {
      answer("map_at", at);
      document.querySelector('#map-sheet .hist-row[data-commit="' + at.commit + '"] .hist-commit').click();
      await wait(200);
    };

    await pressCommit(${JSON.stringify(own)});
    if (markIds() !== "core,shell" || frames() !== "engine") return log("snap:fail rewind did not open only the changed zone");
    checkMarks();
    await pressCommit(${JSON.stringify(current)});
    if (markIds() !== "daemon" || frames() !== "terminals") return log("snap:fail second commit left the first marks or zone");
    checkMarks();
    banner.querySelector(".banner-back").click();
    await wait(100);
    if (marks().length || frames() !== "terminals" || banner.textContent) return log("snap:fail Back to now did not restore the saved zones");
    if (sentOf("map_set_open").length) return log("snap:fail scrubbing saved a zone");

    await pressCommit(${JSON.stringify(target)});
    if (!document.querySelector("#map-edits").hidden || document.querySelector("#map .plate[data-id=shell]").textContent.includes("Pending shell rename")) return log("snap:fail pending edits appear in the scrub");
    if (document.querySelector("#map .fog-thick, #map .session-badge, #map .foot-faint, #map .foot-firm, #map .week-bracket, #map .zone-toggle")) return log("snap:fail live marks or controls appear in the scrub");
    if (!!document.querySelector("#map .plate[data-id=workbench]") !== ${placement === "today"}) return log("snap:fail wrong map source");

    const canvas = document.querySelector("#map-body .map-canvas");
    const world = canvas.firstElementChild;
    const scale = new DOMMatrixReadOnly(getComputedStyle(world).transform).a;
    const bounds = canvas.getBoundingClientRect();
    canvas.dispatchEvent(new WheelEvent("wheel", { ctrlKey: true, cancelable: true,
      deltaY: -Math.log(${overview ? 0.7 : 1} / scale) / 0.012,
      clientX: bounds.x + bounds.width / 2, clientY: bounds.y + bounds.height / 2 }));
    await wait(100);
    if (world.dataset.zoomBand.startsWith("overview") !== ${overview}) return log("snap:fail wrong zoom band");
    checkMarks();
    log("marked commit ok");
    }`, {
    map_state: state,
    map_history: { history: state.history, entries: [oldRow, todayRow], stop: "start", cursor: null, reached: 1800000000 },
    storage: { "map-sheet-folds": JSON.stringify(["history"]) },
    snapDone: "marked commit ok",
  });
}

export const historyFixtures = {
  mapCommitRewoundReading: () => markedCommit("own", false),
  mapCommitRewoundOverview: () => markedCommit("own", true),
  mapCommitTodayReading: () => markedCommit("today", false),
  mapCommitTodayOverview: () => markedCommit("today", true),
  mapHistoryPersonal: () => historyFold([earlier, direct], "start", true),
  mapHistoryDivider: () => historyFold([recent, earlier, direct], "start"),
  mapHistoryShowOlder: () => historyFold(Array.from({ length: 20 }, (_, i) => {
    const short = (0xcbf9231 - 7319 * i).toString(16);
    const pr = 306 - i;
    return { ...recent, commit: short.padEnd(40, "0"), short, fogged: i === 0, pr, brief: null,
      label: `#${pr} ${["Read agent events", "Show the session on the map", "Keep the last turn"][i % 3]}` };
  }), "rows"),
  mapHistoryLookFurther: () => historyFold([], "limit"),
};
