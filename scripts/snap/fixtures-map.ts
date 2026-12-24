// The Map view: its states, fog and marks, the camera, broken laws, the base and its projects.

import type { Ci, MapDraft, MapDraftState, MapReviewItem, MapRewrite, MapScan, MapState, MapWeek, RuledOutNote, Session, StoredCatchUp } from "../../ui/types.ts";
import { base, type Fixture } from "./base.ts";
import { planWaiting } from "./rail-fixtures.ts";
import { at, brief, briefOf, busyPlace, busySessions, confirmFirst, mapBrief, mapFile, list, mapOpened, mapScanOf, mapState, openBrief, pairFile, panelChecks, session, step, storySteps, subagent, withSaved } from "./fixtures-shared.ts";

// The page opens on pokedex, the last viewed project, whose folder is gone: its header is hidden, as it has no live session (spec #659).
const goneOpened: Fixture = { selected: null, storage: { project: "/w/pokedex" } };
const openGone = `
    if (named("pokedex")) log("snap:fail the gone project with no live session has a header");
    const gone = document.querySelector("#map .map-empty.map-gone");
    if (!gone) return log("snap:fail the gone project shows no gone state: " + document.getElementById("map-body").textContent);
    if (!gone.textContent.includes("This folder is gone") || !gone.textContent.includes("/w/pokedex")) log("snap:fail the gone state lacks its words or its path: " + gone.textContent);
    const remove = [...gone.querySelectorAll("button")].find((b) => b.textContent === "Remove project");
    if (!remove) return log("snap:fail the gone state has no Remove project");`;

/**
 * Staleness bands (#392): Core, Shell and Understanding untouched for 3, 6 and 12 weeks carry a band along their foot, firmer with each;
 * the Interface-only and Black box parts never do. Understanding's sheet says how long and offers the refresher.
 */
export const mapStale = (): Fixture =>
  mapOpened(`
      const band = (id) => [1, 2, 3].find((n) => document.querySelector("#map .plate[data-id=" + id + "]").classList.contains("stale-" + n)) ?? 0;
      const bands = ["core", "shell", "understanding", "plugins", "workbench", "window"].map(band).join(",");
      if (bands !== "1,2,3,0,0,0") return log("snap:fail bands: " + bands);
      if (document.querySelectorAll("#map .plate .plate-stale").length !== 3) log("snap:fail a band without its line");
      document.querySelector("#map .plate[data-id=understanding]").click();
      await wait(300);
      if (!document.querySelector("#map-sheet .sheet-stale")?.textContent.includes("12 weeks")) log("snap:fail the sheet does not say how long");
      if (!document.querySelector("#map-sheet .sheet-refresher")) log("snap:fail no refresher on a stale part with no fog");
      log("stale ok");`, {
    map_state: mapState({ stale: { core: 1, shell: 2, understanding: 3 } }),
  });
/**
 * The refresher (#392) on Shell's sheet, a stale part with no fog: its one row says "Caught up" with the staleness words (spec #1011, ticket
 * #1015); pressed, the Refresher opens in the row's place, drawn at once from the map file, the flows through it hop by hop (the sheet
 * already shows the rest, its links as "Talks to", spec #473), with no writer and no "Writing…".
 */
export const mapRefresher = (): Fixture => {
  const file = JSON.parse(mapFile);
  file.flows = [{ id: "turn-writing", name: "Turn writing", hops: [
    { link: "hook-shell", text: "The hook's line reaches the Shell, which reads the log." },
    { link: "shell-understanding", text: "The Shell asks Understanding to write the turn's summary." },
    { link: "understanding-writer", text: "Understanding calls the writer." },
    { link: "shell-window", text: "The Shell tells the Window, which shows the summary." },
  ] }];
  file.parts.find((part: { id: string }) => part.id === "shell").purpose = "Reads the hook's log, feeds the core, writes the summaries through Understanding and serves the Window.";
  return mapOpened(`
      document.querySelector("#map .plate[data-id=shell]").click();
      await wait(300);
      const enter = document.querySelector("#map-sheet .sheet-refresher");
      if (!enter) return log("snap:fail no refresher button");
      const row = document.querySelector("#map-sheet .catch-up-caught")?.textContent;
      if (row !== "Caught up · 6 weeks or more since you last engaged with this part, on 2026-10-01") log("snap:fail the caught-up row: " + row);
      enter.click();
      await wait(400);
      const node = document.querySelector("#map-sheet .refresher");
      if (!node) return log("snap:fail the refresher did not show");
      if (!node.parentElement?.classList.contains("catch-up-card")) log("snap:fail the refresher is not in the catch-up card");
      const words = node.textContent;
      for (const want of ["Flows through it", "Turn writing", "The Shell asks Understanding"]) {
        if (!words.includes(want)) log("snap:fail the refresher lacks " + want);
      }
      if (words.includes("Linked with") || node.querySelector(".refresher-links")) log("snap:fail the refresher still lists the links");
      if (words.includes("Understanding calls the writer.")) log("snap:fail a hop not at the part shows");
      if (document.querySelector("#map-sheet .sheet-refresher, #map-sheet .catch-up-row")) log("snap:fail the row stays once the refresher shows");
      if (document.body.textContent.includes("Writing")) log("snap:fail the refresher waits on a writer");
      log("refresher ok");`, {
    map_state: mapState({ source: JSON.stringify(file), personal: true, from: "checkout", stale: { shell: 2 }, stale_why: { shell: "6 weeks or more since you last engaged with this part, on 2026-10-01" } }),
  });
};
/**
 * A purpose longer than two lines (spec #1011, ticket #1015), its sheet opened while the side column is hidden: a part's purpose shows whole
 * and muted, with no clamp and no More.
 */
export const mapPurposeWhole = (): Fixture => {
  const file = JSON.parse(mapFile);
  file.parts.find((part: { id: string }) => part.id === "shell").purpose =
    "Reads the hook's log line by line, feeds each line to the core, writes the turn summaries through Understanding, keeps the sessions' state on disk and serves the Window the page and its events.";
  return mapOpened(`
      if (!document.getElementById("map-side").hidden) return log("snap:fail the side column shows before the sheet opens: " + [...document.getElementById("map-side").children].map((c) => c.id + ":" + c.childElementCount).join());
      document.querySelector("#map .plate[data-id=shell]").click();
      await wait(300);
      const words = document.querySelector("#map-sheet .sheet-purpose");
      if (!words) return log("snap:fail the sheet has no purpose");
      if (words.classList.contains("clamped") || words.scrollHeight > words.clientHeight + 1) log("snap:fail the purpose is clamped");
      if (document.querySelector("#map-sheet .sheet-more")) log("snap:fail the part's purpose has a More");
      if (words.getBoundingClientRect().height < 3 * parseFloat(getComputedStyle(words).lineHeight) - 1) log("snap:fail the purpose is under three lines");
      log("purpose whole ok");`, { sessions: [], selected: null, projects: [{ path: "/w/plotkeeper", gone: false, temporary: false }], map_state: mapState({ source: JSON.stringify(file) }) });
};
/**
 * A part named in three long words (spec #1011, ticket #1014): its name wraps in balanced lines beside the `?` and ×, and never runs under the header controls.
 */
export const mapSheetLongName = (): Fixture => {
  const file = JSON.parse(mapFile);
  file.parts.find((part: { id: string }) => part.id === "shell").name = "Understanding summarisation writer";
  return mapOpened(`
      document.querySelector("#map .plate[data-id=shell]").click();
      await wait(300);
      const name = document.querySelector("#map-sheet .sheet-name");
      const buttons = document.querySelector("#map-sheet .sheet-header-actions").getBoundingClientRect();
      if (name.textContent !== "Understanding summarisation writer") return log("snap:fail the name: " + name.textContent);
      if (getComputedStyle(name).textWrap !== "balance") log("snap:fail the name does not wrap balanced: " + getComputedStyle(name).textWrap);
      const range = document.createRange();
      range.selectNodeContents(name);
      const lines = new Set([...range.getClientRects()].map((r) => Math.round(r.top)));
      if (lines.size < 2) log("snap:fail the long name stays on one line");
      for (const r of range.getClientRects()) if (r.right > buttons.left + 1 && r.top < buttons.bottom) log("snap:fail the name runs under the header controls");
      // The glass's rise ends before the picture is taken.
      await wait(900);
      log("sheet long name ok");`, { sessions: [], selected: null, projects: [{ path: "/w/plotkeeper", gone: false, temporary: false }], map_state: mapState({ source: JSON.stringify(file) }) });
};
/** A part with no fog has its caught-up row and Refresher directly after the purpose. */
export const mapCaughtUp = (motion: "full" | "reduce" = "full"): Fixture => ({
  ...mapOpened(`
      document.querySelector("#map .plate[data-id=shell]").click();
      await wait(300);
      const sheet = document.querySelector("#map-sheet .sheet");
      const card = sheet.querySelector(".catch-up-card");
      if (!card) return log("snap:fail no catch-up card");
      if (card.previousElementSibling !== sheet.querySelector(".sheet-purpose, .sheet-caption")) log("snap:fail the caught-up row does not follow the description");
      if (card.querySelector(".catch-up-line")?.textContent !== "Shows only when its laws, links or flows change") log("snap:fail the Interface-only line");
      if (!card.classList.contains("clear")) log("snap:fail the card is not the clear one");
      if (card.querySelector(".catch-up-caught")?.textContent !== "Caught up") log("snap:fail the row: " + card.querySelector(".catch-up-caught")?.textContent);
      if ([...card.querySelectorAll("button")].map((b) => b.textContent).join("|") !== "Refresher") log("snap:fail the card's buttons");
      if (card.querySelector(".catch-up-title, .sheet-know")) log("snap:fail a clear part offers a catch-up");
      if ([...sheet.querySelectorAll(".sheet-heading")].some((h) => h.textContent === "Fog")) log("snap:fail the Fog section is still drawn");
      const laws = sheet.querySelector(".sheet-fold-laws");
      const summary = laws.querySelector("summary");
      const height = () => laws.getBoundingClientRect().height;
      // Chrome does not list the disclosure's own transition in getAnimations, so the row's drawn heights say whether it slid.
      const press = async () => {
        const from = height(), seen = [];
        summary.click();
        // A slow machine draws the slide's first frame late, so the wait counts from that frame.
        for (let end = performance.now() + 10000, moved = false; performance.now() < end; await new Promise(requestAnimationFrame)) {
          seen.push(height());
          if (!moved && seen.at(-1) !== from) [moved, end] = [true, performance.now() + 2500];
        }
        const to = height();
        return { from, to, slid: seen.some((at) => at > Math.min(from, to) + 1 && at < Math.max(from, to) - 1) };
      };
      const animated = ${motion === "full"} && CSS.supports("selector(::details-content)") && CSS.supports("interpolate-size: allow-keywords") && CSS.supports("transition-behavior: allow-discrete");
      // Slowed, so that even a slow machine draws a frame partway.
      laws.style.setProperty("--glass-in", "2s");
      // The sheet rises by a transform, and a height read during the rise is off by a fraction of a pixel (#1259).
      await Promise.all(document.getElementById("map-sheet").getAnimations().map((a) => a.finished));
      const opened = await press();
      if (opened.to <= opened.from || opened.slid !== animated) log("snap:fail the row's opening: " + JSON.stringify(opened));
      const closed = await press();
      if (closed.to !== opened.from || closed.slid !== animated) log("snap:fail the row's closing: " + JSON.stringify({ opened, closed }));
      log("caught up ok");`, { map_state: mapState({ user: { ...mapState().user, tiers: { shell: "interface" } } }), snapDone: "caught up ok" }),
  motion,
  realTime: true,
});
/**
 * A part whose fog grew since its catch-up was written (#638): while the new one is written, Understanding's catch-up card says so and offers
 * "Read the one you have", described by the line naming the two of its three changes the stored one covers.
 */
export const mapCatchUpOlder = (): Fixture => {
  const entry = (c: string, pr: number) => ({ commit: c.repeat(40), strength: "thick" as const, pr, why: ["paths"], lines: 1 });
  const outline = { title: "Briefs are written in the background", steps: [{ k: "Where", h: "Understanding writes each brief" }] };
  return mapOpened(`
      document.querySelector("#map .plate[data-id=understanding]").click();
      await wait(300);
      const sheet = document.querySelector("#map-sheet .sheet");
      const card = sheet.querySelector(".catch-up-card");
      if (!card) return log("snap:fail no catch-up card");
      const buttons = [...card.querySelectorAll("button")].map((b) => b.textContent);
      if (buttons.join("|") !== "Catch up|Mark as caught up|Read the one you have") log("snap:fail the card's buttons: " + buttons.join("|"));
      if (card.querySelector(".sheet-catch-up-note")?.textContent !== "Checking claims…") log("snap:fail the stage: " + card.querySelector(".sheet-catch-up-note")?.textContent);
      if (card.querySelector(".catch-up-title")) log("snap:fail the older one's outline is on the card");
      const read = card.querySelector(".sheet-catch-up-older");
      const line = read && document.getElementById(read.getAttribute("aria-describedby"));
      if (line?.textContent !== "Covers 2 of 3 changes: #598, #605") log("snap:fail the older line: " + line?.textContent);
      if (card.getBoundingClientRect().right > sheet.getBoundingClientRect().right + 1) log("snap:fail the card overflows the sheet");
      log("older catch-up ok");`, {
    map_state: mapState({
      fog: { understanding: "thick" },
      unread: { understanding: { commits: [entry("e", 598), entry("d", 605), entry("c", 612)], lines: 3 } },
      catch_ups: { understanding: { kind: "catch-up", ready: false, writing: true, failed: false, stage: { kind: "checking" }, older: { outline, fog: ["e".repeat(40), "d".repeat(40)] } } },
    }),
    snapDone: "older catch-up ok",
  });
};
/**
 * A brief step that lights the second link of a pair (spec #473): the light runs along the pair's one line, from Understanding to Shell,
 * though the line is drawn from Shell, the end of the pair's first link.
 */
export const mapBriefPairLight = (): Fixture => {
  const base = mapBrief(briefOf([step("Now", "Understanding answers the Shell", "The summary comes back over the link.", ["shell", "understanding"], { hops: [["understanding-shell", false]] })]), 0, `
      const line = document.querySelector('#map .map-links [data-link~="understanding-shell"]');
      if (!line || line.getAttribute("data-from") !== "shell") return log("snap:fail the pair's line: " + line?.outerHTML);
      const trails = [...document.querySelectorAll(".map-light .light-trail")];
      if (trails.length !== 1) return log("snap:fail the step lit " + trails.length + " trails");
      const at = (node, a, b) => node.getAttribute(a) + "," + node.getAttribute(b);
      if (at(trails[0], "x1", "y1") !== at(line, "x2", "y2") || at(trails[0], "x2", "y2") !== at(line, "x1", "y1")) log("snap:fail the light runs the wrong way along the pair");
      if (!document.querySelector('.plate[data-id="shell"].lit') || !document.querySelector('.plate[data-id="understanding"].lit')) log("snap:fail the pair's ends are not lit");
      log("pair light ok");`, true);
  return { ...base, map_state: { ...(base.map_state as MapState), source: pairFile }, snapDone: "pair light ok" };
};
/**
 * Talks to on Shell's sheet: seven one-line links, including a long name, a plain import and a pending link. The pending link
 * slides open by pointer and stays open on redraw. A spawn link opens by keyboard. The map's exact and paired lines still draw.
 */
export const mapTalksTo = (motion: "full" | "reduce" = "full"): Fixture => {
  const longName = "Understanding summaries, briefs, turn history and background writing";
  const reason = "Understanding answers the Shell's summary requests. It reads the saved turn, prepares the summary, and returns the whole result to the session panel.";
  const file = JSON.parse(pairFile);
  file.parts.find((p: { id: string }) => p.id === "understanding").name = longName;
  file.links.find((link: { id: string }) => link.id === "understanding-shell").reason = reason;
  const state = mapState({ source: JSON.stringify(file), ratify: [{ pr: 334, kind: "link", id: "understanding-shell" }] });
  return {
    ...mapOpened(`
      document.querySelector("#map .plate[data-id=shell]").click();
      await wait(300);
      const sheet = document.getElementById("map-sheet");
      // The sections are folds (#637): a summary's title is its heading.
      const headings = [...sheet.querySelectorAll(".sheet-fold-title")].map((h) => h.textContent);
      if (!headings.includes("Talks to") || headings.includes("Links") || headings.includes("Linked with")) log("snap:fail headings: " + headings.join("|"));
      if (sheet.querySelectorAll("ul.sheet-links").length !== 1) log("snap:fail not one list of links");
      const rows = [...sheet.querySelectorAll(".sheet-links .sheet-link")];
      if (rows.length !== 7) return log("snap:fail Talks to rows: " + rows.length);
      // Folded at first (#637); its summary opens it, and carries its value.
      const talks = sheet.querySelector(".sheet-fold-talks");
      if (talks.open) log("snap:fail Talks to is open before its summary is pressed");
      if (talks.querySelector(".sheet-fold-value")?.textContent !== "7 links") log("snap:fail Talks to's value: " + talks.querySelector(".sheet-fold-value")?.textContent);
      if (sheet.querySelector(".sheet-chips, .sheet-chip")) log("snap:fail the sheet still has chips");
      const width = sheet.clientWidth;
      talks.querySelector("summary").click();
      const frame = () => new Promise(requestAnimationFrame);
      // A slow machine draws an opening's first frame late, so each wait counts from that frame.
      const pendingMark = sheet.querySelector(".sheet-links .ratify-mark");
      for (const end = performance.now() + 10000; !pendingMark?.checkVisibility() && performance.now() < end;) await frame();
      await wait(400);
      if (!talks.open) log("snap:fail the summary did not open Talks to");
      const row = (id) => rows.find((r) => r.dataset.link === id);
      const back = row("understanding-shell"), out = row("shell-understanding"), spawn = row("shell-daemon");
      const lineOf = (row) => row.querySelector(".sheet-link-line");
      if (sheet.querySelector(".sheet-link details[open]")) log("snap:fail a link starts open");
      const lineHeight = lineOf(out).getBoundingClientRect().height;
      if (rows.some((r) => Math.abs(r.getBoundingClientRect().height - lineHeight) > 1 || getComputedStyle(lineOf(r)).whiteSpace !== "nowrap")) log("snap:fail the links are not seven single lines");
      if (sheet.clientWidth !== width || sheet.scrollWidth > width + 1) log("snap:fail a link widens the sheet");
      if (back.querySelector(".sheet-link-dir").getAttribute("aria-label") !== "from" || out.querySelector(".sheet-link-dir").getAttribute("aria-label") !== "to") log("snap:fail the arrows' directions");
      const name = back.querySelector(".sheet-link-text");
      if (name.textContent !== ${JSON.stringify(longName)} || name.scrollWidth <= name.clientWidth || back.querySelector(".sheet-link-kind").textContent !== "http") log("snap:fail the run-time row: " + back.textContent);
      if (out.querySelector(".sheet-link-kind").textContent !== "import" || out.querySelector("details, button")) log("snap:fail the import is not plain");
      const mark = lineOf(back).querySelector(".ratify-mark");
      if (mark?.textContent !== "Not yet ratified" || !mark.checkVisibility()) log("snap:fail the pending mark is not shown while closed");
      const controls = (row) => [...row.querySelectorAll("button")].filter((b) => b.checkVisibility()).map((b) => b.textContent).join("|");
      if (controls(back)) log("snap:fail decision controls shown while closed");
      if (sheet.querySelectorAll(".sheet-link.unratified").length !== 1) log("snap:fail a ratified link shows as unratified");
      const pending = back.querySelector("details");
      const height = () => pending.getBoundingClientRect().height;
      const from = height(), heights = [];
      lineOf(back).scrollIntoView({ block: "nearest" });
      // Slowed, so that even a slow machine draws a frame partway.
      pending.style.setProperty("--glass-in", "2s");
      const pressed = __snapClick(lineOf(back));
      // Chrome does not report ::details-content transitions through getAnimations.
      for (let end = performance.now() + 10000, grew = false; performance.now() < end; await frame()) {
        heights.push(height());
        if (!grew && heights.at(-1) > from) [grew, end] = [true, performance.now() + 2500];
      }
      await pressed;
      pending.style.removeProperty("--glass-in");
      const to = height();
      const animated = ${motion === "full"} && CSS.supports("selector(::details-content)") && CSS.supports("interpolate-size: allow-keywords") && CSS.supports("transition-behavior: allow-discrete");
      if (!pending.open || to <= from || heights.some((at) => at > from + 1 && at < to - 1) !== animated) log("snap:fail the pending link's opening: " + JSON.stringify({ from, to, heights }));
      const why = back.querySelector(".sheet-link-reason");
      if (!why.checkVisibility() || why.textContent !== ${JSON.stringify(reason)} || why.scrollHeight > why.clientHeight + 1) log("snap:fail the whole reason is not visible");
      if (controls(back) !== "Accept|Overturn") log("snap:fail the open line lacks its decision controls");
      const spawnDetails = spawn.querySelector("details");
      lineOf(spawn).focus();
      await __snapKey("Enter");
      await wait(400);
      if (!spawnDetails.open || !pending.open || !spawn.querySelector(".sheet-link-reason")?.textContent.includes("starts the daemon")) log("snap:fail Enter did not open just the spawn link");
      await __snapKey("Space");
      await wait(400);
      if (spawnDetails.open) log("snap:fail Space did not close the spawn link");
      __snapEmit("map-landed", "/w/plotkeeper");
      await wait(300);
      if (pending.isConnected || !sheet.querySelector('.sheet-link[data-link="understanding-shell"] details')?.open || sheet.querySelectorAll(".sheet-link details[open]").length !== 1) log("snap:fail the open link was not kept across a map reload");
      const lines = [...document.querySelectorAll("#map .map-links line.link:not(.focus)")];
      if (lines.length !== 10) log("snap:fail one line per pair: " + lines.length);
      // Shell's sheet is open, so it is selected (spec #834): its 7 links drawn exactly, each alone, and the lines at rest dim.
      if (document.querySelectorAll("#map .map-links line.focus").length !== 7 || lines.some((l) => !l.classList.contains("dim"))) log("snap:fail the selected part's focus lines");
      const pair = document.querySelector('#map .map-links [data-link~="understanding-shell"]');
      if (!pair || pair !== document.querySelector('#map .map-links [data-link~="shell-understanding"]')) log("snap:fail the pair is not one line");
      if (!document.querySelector("#map .map-links .link-mark.trust")) log("snap:fail the law on the pair's run-time link has no mark");
      log("talks to ok");`, {
      // An identical map reply skips the redraw, so the landed push brings a change away from Shell.
      map_state: { __by: "fetch", values: { true: state, false: { ...state, stale: { core: 1 } } } },
      settings_files: { settings: '{ "explanations": false }', keymap: null },
      snapDone: "talks to ok",
    }),
    realKeys: true,
    realPointer: true,
    realTime: true,
    motion,
  };
};
/**
 * The part sheet's Ruled out fold (spec #1134, ticket #1139) on Shell's sheet: closed at first with its count (the dismissed note is not
 * counted); open, a You picked row and an Agent said row; the picked row opens to Daniel's pick, the agent's reason, Open turn (its session
 * is kept) and Dismiss; "1 dismissed" shows the dismissed row, which opens to Restore. Every button has its own hint (`hover.mjs`).
 */
export const mapRuledOut = (): Fixture => {
  const day = 24 * 60 * 60 * 1000;
  const note = (id: string, session: string, over: Partial<RuledOutNote>): RuledOutNote => ({ id, session, turn: "t1", at: Date.now() - 2 * day, tag: "you", text: "", quote: "q", source: "prompt", parts: ["shell"], ...over });
  const ruled = [
    note("n1", "s1", { text: "Ruled out a sequence number from the hook: separate processes share no counter.", you: { picked: "(b) a drop file", round: "Q16", raw: "b, and yes to Q17" }, agent_quote: "a counter would need shared state between the processes" }),
    note("n2", "gone", { text: "Ruled out a second state machine for agy.", tag: "agent", at: Date.now() - 20 * day, quote: "a second state machine", agent_quote: "a second state machine would fix the turn rules twice" }),
    note("n3", "s1", { text: "Ruled out polling the log.", you: { said: "no polling, ever" }, dismissed_at: Date.now() - day }),
  ];
  return mapOpened(`
      document.querySelector("#map .plate[data-id=shell]").click();
      await wait(300);
      const sheet = document.getElementById("map-sheet");
      const fold = sheet.querySelector(".sheet-fold-ruled");
      if (!fold || fold.hidden) return log("snap:fail no Ruled out fold");
      if (fold.open) log("snap:fail Ruled out is open at first");
      if (fold.querySelector(".sheet-fold-value")?.textContent !== "2") log("snap:fail the count: " + fold.querySelector(".sheet-fold-value")?.textContent);
      const titles = [...sheet.querySelectorAll(".sheet-fold-title")].map((t) => t.textContent);
      if (titles.indexOf("Ruled out") !== titles.indexOf("History") - 1) log("snap:fail the fold's place: " + titles.join("|"));
      fold.querySelector("summary").click();
      await wait(200);
      const rows = [...fold.querySelectorAll(".sheet-ruled-note")];
      if (rows.length !== 2) return log("snap:fail rows: " + rows.length);
      if (!rows[1].querySelector(".sheet-ruled-who.agent") || rows[0].querySelector(".sheet-ruled-who.agent")) log("snap:fail the Agent said mark");
      rows[0].querySelector(".sheet-ruled-line").click();
      await wait(100);
      const open = fold.querySelector(".sheet-ruled-note");
      if (!open.querySelector(".sheet-ruled-you")?.textContent.includes("(b) a drop file") || !open.querySelector(".sheet-ruled-agent")?.textContent.includes("Agent's reason")) log("snap:fail the picked row's quotes");
      if (!open.querySelector(".sheet-ruled-open") || !open.querySelector(".sheet-ruled-dismiss")) log("snap:fail Open turn or Dismiss is missing");
      fold.querySelector(".sheet-ruled-more").click();
      await wait(100);
      const gone = fold.querySelector(".sheet-ruled-note.dismissed");
      if (!gone) return log("snap:fail no dismissed row");
      gone.querySelector(".sheet-ruled-line").click();
      await wait(100);
      if (gone.querySelector(".sheet-ruled-dismiss")?.textContent !== "Restore") log("snap:fail Restore is missing");
      if (fold.getBoundingClientRect().right > sheet.getBoundingClientRect().right + 1) log("snap:fail the fold overflows the sheet");
      log("ruled out ok");`, {
    map_state: mapState({ source: pairFile }),
    ruled_out: ruled,
    snapDone: "ruled out ok",
  });
};
/**
 * Closed zones (spec #834, ticket #839): Engine holds Core and Understanding, Terminals holds the daemon and the Workbench. Each is drawn
 * closed, a part's size with its stacked edge, name, caption and part count, its parts not drawn, in the plates' reading order by its spot,
 * which starts at the centre of its parts' saved spots. Every line ends at a zone: Shell's two links into Engine are one line, carrying the
 * diamond of the law on one of them. Pointing at Engine draws its own links exactly, brighter, each with its id and its parts' ends, and
 * dims the rest; the picture is taken with it pointed at.
 */
// The map with two zones: Engine holds Core and Understanding, Terminals the daemon and the Workbench, and a law on one of Shell's links into
// Engine.
export const zonesFile = () => {
  const file = JSON.parse(mapFile);
  file.zones = [
    { id: "engine", name: "Engine", caption: "Session state and summaries", purpose: "Turns events into state and writes what you read." },
    { id: "terminals", name: "Terminals", caption: "Terminals, git and worktrees", purpose: "Owns the terminals and the repositories they work in." },
  ];
  const zoned: Record<string, string> = { core: "engine", understanding: "engine", daemon: "terminals", workbench: "terminals" };
  for (const part of file.parts as { id: string; zone?: string }[]) if (zoned[part.id]) part.zone = zoned[part.id];
  file.laws.push({ id: "summaries-asked", on: "shell-understanding", backing: "trust", text: "The Shell asks for a summary once a turn." });
  return JSON.stringify(file);
};
export const mapZones = (): Fixture =>
  mapOpened(`
      const ids = [...document.querySelectorAll("#map .plate")].map((plate) => plate.dataset.id).join();
      if (ids !== "engine,plugins,hook,shell,window,terminals") log("snap:fail the plates' reading order: " + ids);
      for (const [id, words] of [["engine", "EngineSession state and summaries2 parts"], ["terminals", "TerminalsTerminals, git and worktrees2 parts"]]) {
        const plate = document.querySelector("#map .plate.zone[data-id=" + id + "]");
        if (!plate) return log("snap:fail no closed plate for " + id);
        if (plate.querySelector(".plate-open")?.textContent !== words) log("snap:fail " + id + "'s plate reads " + plate.querySelector(".plate-open")?.textContent);
        const box = plate.getBoundingClientRect(), part = document.querySelector("#map .plate[data-id=shell]").getBoundingClientRect();
        if (Math.round(box.width) !== Math.round(part.width) || Math.round(box.height) !== Math.round(part.height)) log("snap:fail " + id + " is not a part's size");
        if (!getComputedStyle(plate).boxShadow.includes("8px 8px")) log("snap:fail " + id + " has no stacked edge");
      }
      if (document.querySelector('#map .plate[data-id="core"], #map .plate[data-id="daemon"]')) log("snap:fail a part inside a closed zone is drawn");
      const line = (selector) => [...document.querySelectorAll("#map .map-links line" + selector)].map((l) => l.dataset.link).sort().join(" | ");
      const rest = "agents-plugins | hook-shell | plugins-hook | shell-core shell-understanding | shell-daemon shell-workbench | shell-window | understanding-writer | workbench-github";
      if (line(".link") !== rest) log("snap:fail the lines at rest: " + line(".link"));
      if (document.querySelectorAll('#map .map-links .link-mark[data-mark="law:summaries-asked"]').length !== 1) log("snap:fail the rolled line lacks its member link's law");
      document.querySelector("#map .plate[data-id=engine]").dispatchEvent(new PointerEvent("pointerenter"));
      if (line(".focus") !== "shell-core | shell-understanding | understanding-writer") log("snap:fail Engine's focus lines: " + line(".focus"));
      const exact = document.querySelector('#map .map-links .focus[data-link="shell-core"]');
      if (exact?.dataset.from !== "shell" || exact?.dataset.mark !== "line:core|shell") log("snap:fail a focus line's ends: " + exact?.outerHTML);
      if (line(".dim") !== rest) log("snap:fail the other lines are not dimmed: " + line(".dim"));
      if (getComputedStyle(document.querySelector("#map .map-links .focus")).pointerEvents !== "none") log("snap:fail a line takes the pointer");
      log("zones ok");`, {
    map_state: mapState({ source: zonesFile() }),
    snapDone: "zones ok",
  });
/**
 * The zone's sheet (spec #834, ticket #842; the part sheet's twin, spec #1029, tickets #1032 and #1033): a press on closed Engine opens it
 * in the part sheet's glass, with its name, caption and the purpose whole and muted, then four folds with a value each: Parts (open the
 * first time; Core caught up, Understanding fogged with 3 changes), Laws, Talks to (one sentence per verb: "Started by Shell", which opens
 * to its two links' reasons, then the plain "Starts Writer" and "Imported by Window") and Inside ("Core imports Understanding", opening to
 * its reason); no card, tier, status row or History fold. A part's button opens that part's sheet; back on the zone's sheet the sentence
 * opened before is closed, and the picture is taken with Laws folded and Talks to open, its first sentence opened again.
 */
export const mapZoneSheet = (): Fixture => {
  const file = JSON.parse(zonesFile());
  file.links.push({ id: "core-understanding", from: "core", to: "understanding", kind: "import", reason: "Core hands each turn's events over for summaries." });
  file.links.push({ id: "window-core", from: "window", to: "core", kind: "import" });
  const said: Record<string, { kind: string; reason?: string }> = {
    "shell-core": { kind: "spawn", reason: "The Shell starts the core when a session opens." },
    "shell-understanding": { kind: "spawn", reason: "The Shell runs `understanding write` once a turn ends." },
    "understanding-writer": { kind: "spawn" },
  };
  for (const link of file.links as { id: string }[]) Object.assign(link, said[link.id]);
  file.laws.push({ id: "events-once", on: "core-understanding", backing: "trust", text: "Core hands each event over once." });
  const entry = (c: string, pr: number) => ({ commit: c.repeat(40), strength: "thick" as const, pr, why: ["paths"], lines: 1 });
  return mapOpened(`
      document.querySelector("#map .plate.zone[data-id=engine] .plate-open").click();
      await wait(300);
      const sheet = document.getElementById("map-sheet");
      const card = sheet.querySelector(".zone-sheet[data-zone=engine]");
      if (!card) return log("snap:fail no zone sheet: " + sheet.innerHTML.slice(0, 200));
      if (!document.querySelector("#map .plate.zone[data-id=engine].open")) log("snap:fail Engine's plate is not marked open");
      if (document.querySelector("#map .zone-frame")) log("snap:fail pressing changed the layout");
      const words = (selector) => [...card.querySelectorAll(selector)].map((n) => n.textContent).join("|");
      if (card.querySelector(".sheet-name").textContent !== "Engine" || !card.querySelector(".sheet-caption").textContent.includes("Session state")) log("snap:fail name or caption");
      const purpose = card.querySelector(".sheet-purpose");
      if (!purpose?.textContent.includes("writes what you read") || !purpose.classList.contains("whole") || card.querySelector(".sheet-more")) log("snap:fail purpose");
      if (purpose.scrollHeight > purpose.clientHeight + 1) log("snap:fail the purpose is clamped");
      const fold = (key) => card.querySelector('.sheet-fold[data-fold="' + key + '"]');
      const value = (key) => fold(key).querySelector(".sheet-fold-value").textContent;
      if (words(".sheet-fold-title") !== "Parts|Laws|Talks to|Inside") log("snap:fail the folds: " + words(".sheet-fold-title"));
      if (!fold("parts").open || fold("laws").open || fold("talks").open || fold("inside").open) log("snap:fail only Parts is open at first");
      if (value("parts") !== "1 part has changes · 2") log("snap:fail Parts' value: " + value("parts"));
      if (value("laws") !== "7 · 3 tested") log("snap:fail Laws' value: " + value("laws"));
      if (value("talks") !== "4 links" || value("inside") !== "1 link") log("snap:fail link values: " + value("talks") + " / " + value("inside"));
      if (words(".sheet-zone-name") !== "Core|Understanding") log("snap:fail Parts: " + words(".sheet-zone-name"));
      if (words(".sheet-zone-state") !== "Caught up|3 changes") log("snap:fail Parts' fog: " + words(".sheet-zone-state"));
      for (const key of ["laws", "talks", "inside"]) fold(key).open = true;
      await wait(100);
      if (words(".sheet-law-on") !== "Core|Understanding|Shell · Understanding|Core · Understanding") log("snap:fail Laws: " + words(".sheet-law-on"));
      const sentences = (key) => [...fold(key).querySelectorAll(".sheet-sentence")].map((row) => (row.tagName === "DETAILS" ? "› " : "") + row.querySelector(".sheet-sentence-key").textContent + " " + row.querySelector(".sheet-sentence-ends").textContent).join("|");
      if (sentences("talks") !== "› Started by Shell|Starts Writer|Imported by Window") log("snap:fail Talks to: " + sentences("talks"));
      if (sentences("inside") !== "› Core imports Understanding") log("snap:fail Inside: " + sentences("inside"));
      if (card.querySelector(".sheet-sentence[name], .sheet-sentence button")) log("snap:fail a sentence is exclusive or holds a button");
      // The keys line up, a plain row's with an opening one's.
      const keys = [...fold("talks").querySelectorAll(".sheet-sentence-key")].map((key) => Math.round(key.getBoundingClientRect().left));
      if (new Set(keys).size !== 1) log("snap:fail the keys do not line up: " + keys.join(","));
      const opening = fold("talks").querySelector("details.sheet-sentence");
      opening.querySelector("summary").click();
      await wait(100);
      const reasons = [...opening.querySelectorAll(".sheet-sentence-reason")].map((n) => n.textContent).join("|");
      if (reasons !== "Shell → Core · The Shell starts the core when a session opens.|Shell → Understanding · The Shell runs understanding write once a turn ends.") log("snap:fail the reasons: " + reasons);
      if (opening.querySelector(".sheet-sentence-reason code")?.textContent !== "understanding write") log("snap:fail a reason's code is not code");
      if (card.querySelector(".sheet-tiers, .sheet-status, .catch-up-card, .sheet-details")) log("snap:fail a part's cards are on the zone's sheet");
      if (card.scrollWidth > card.clientWidth + 1) log("snap:fail the sheet runs off its edge");
      // A part's button opens that part's sheet, opening its zone first.
      card.querySelector('.sheet-zone-part button[data-part="core"]').click();
      await wait(300);
      if (!document.querySelector("#map-sheet .sheet[data-part=core]")) log("snap:fail the part's sheet did not open");
      if (!document.querySelector("#map .zone-frame[data-id=engine]")) log("snap:fail the part's zone did not open");
      // Core's tier buttons, opened and then left for the zone's sheet, start closed when Core's sheet opens again.
      document.querySelector("#map-sheet .sheet-details").click();
      document.querySelector("#map-sheet .sheet-tier").click();
      if (document.querySelector("#map-sheet .sheet-tier").getAttribute("aria-expanded") !== "true") log("snap:fail Core ▾ did not open");
      document.querySelector("#map .zone-head .plate-open").click();
      await wait(300);
      if (!document.querySelector("#map-sheet .zone-sheet[data-zone=engine]")) log("snap:fail the open zone's header did not open its sheet");
      document.querySelector('#map-sheet .sheet-zone-part button[data-part="core"]').click();
      await wait(300);
      if (document.querySelector("#map-sheet .sheet[data-part=core] .sheet-tier")?.getAttribute("aria-expanded") !== "false") log("snap:fail Core's tier buttons were still open after the zone's sheet");
      document.querySelector("#map .zone-head .plate-open").click();
      await wait(300);
      // The sentence opened before is forgotten once another sheet showed; Talks to, a fold, stays open. It is opened again for the picture.
      const again = document.querySelector("#map-sheet .sheet-fold-talks details.sheet-sentence");
      if (!document.querySelector("#map-sheet .sheet-fold-talks").open || again.open) log("snap:fail Talks to or its sentence after a part's sheet: " + document.querySelector("#map-sheet .sheet-fold-talks").open + " " + again.open);
      again.querySelector("summary").click();
      document.querySelector("#map-sheet .sheet-fold-laws summary").click();
      await wait(300);
      log("zone sheet ok");`, {
    map_state: mapState({
      source: JSON.stringify(file),
      fog: { understanding: "thick" },
      unread: { understanding: { commits: [entry("e", 598), entry("d", 605), entry("c", 612)], lines: 3 } },
    }),
    motion: "reduce",
    snapDone: "zone sheet ok",
  });
};
/**
 * The zone's sheet at its first width, 360 px (spec #1029, ticket #1033): Engine imports seven ends, one of them a long name with no space,
 * so its sentence, the longest, wraps over lines inside the sheet, breaking that name where it must; its opened reason wraps too.
 */
export const mapZoneSheetNarrow = (): Fixture => {
  const file = JSON.parse(zonesFile());
  file.parts.find((part: { id: string }) => part.id === "plugins").name = "AgentPluginsHooksAndSettingsInstaller";
  const ends = ["hook", "shell", "window", "plugins", "daemon", "writer", "github"];
  file.links = [
    ...ends.map((to) => ({ id: "core-" + to, from: "core", to, kind: "import", ...(to === "window" ? { reason: "Core's session state is what the window draws, through `studio_core::Session` and every one of its fields." } : {}) })),
    { id: "core-understanding", from: "core", to: "understanding", kind: "import" },
  ];
  return mapOpened(`
      document.querySelector("#map .plate.zone[data-id=engine] .plate-open").click();
      await wait(300);
      const card = document.querySelector("#map-sheet .zone-sheet[data-zone=engine]");
      if (!card) return log("snap:fail no zone sheet");
      const column = Math.round(document.getElementById("map-sheet").getBoundingClientRect().width);
      if (Math.abs(column - 360) > 2) log("snap:fail the sheet is not at its first width, 360 px: " + column);
      const talks = card.querySelector(".sheet-fold-talks");
      talks.open = true;
      await wait(100);
      const row = talks.querySelector("details.sheet-sentence");
      const ends = row.querySelector(".sheet-sentence-ends");
      if (ends.textContent !== "Hook, Shell, Window, AgentPluginsHooksAndSettingsInstaller, Terminals, Writer and GitHub") log("snap:fail the sentence: " + ends.textContent);
      row.querySelector("summary").click();
      await wait(100);
      const inside = card.getBoundingClientRect();
      for (const node of [ends, row.querySelector(".sheet-sentence-reason")]) {
        const range = document.createRange();
        range.selectNodeContents(node);
        const rects = [...range.getClientRects()];
        if (new Set(rects.map((r) => Math.round(r.top))).size < 3) log("snap:fail it does not wrap over lines: " + node.textContent);
        for (const r of rects) if (r.right > inside.right + 1) log("snap:fail it runs past the sheet's edge: " + node.textContent);
      }
      if (card.scrollWidth > card.clientWidth + 1) log("snap:fail the sheet runs off its edge");
      log("zone sheet narrow ok");`, {
    map_state: mapState({ source: JSON.stringify(file) }),
    motion: "reduce",
    snapDone: "zone sheet narrow ok",
  });
};
/**
 * One zone open beside a closed one (ticket #840): Engine, saved open, is a frame centred on its spot with Core and Understanding inside it,
 * on its grid; Terminals stays closed. Lines at rest end at the frame, and pointing at Core draws its own links from Core itself. Its −
 * folds Engine and its + opens it again, the keyboard kept on the zone's button, and neither moves any other plate. The picture is taken
 * open.
 */
export const mapZoneOpen = (): Fixture => {
  const base = mapState();
  return mapOpened(`
      const box = (node) => node.getBoundingClientRect();
      const frame = () => document.querySelector('#map .zone-frame[data-id="engine"]');
      if (!frame()) return log("snap:fail Engine is not drawn open");
      if (document.querySelector('#map .plate.zone[data-id="engine"]')) log("snap:fail Engine is drawn closed too");
      if (!document.querySelector('#map .plate.zone[data-id="terminals"]')) log("snap:fail Terminals is not drawn closed");
      const f = box(frame());
      for (const id of ["core", "understanding"]) {
        const plate = document.querySelector("#map .plate[data-id=" + id + "]");
        if (!plate) return log("snap:fail no plate for " + id + " inside Engine");
        const p = box(plate);
        if (p.left < f.left || p.right > f.right || p.top < f.top || p.bottom > f.bottom) log("snap:fail " + id + " is outside Engine's frame");
      }
      if (!document.querySelector('#map .map-links line.link:not(.focus)[data-link~="shell-core"]')) log("snap:fail the line at rest into Engine");
      document.querySelector("#map .plate[data-id=core]").dispatchEvent(new PointerEvent("pointerenter"));
      if (document.querySelector('#map .map-links .focus[data-link="shell-core"]')?.dataset.from !== "shell") log("snap:fail Core's focus line");
      document.querySelector("#map .plate[data-id=core]").dispatchEvent(new PointerEvent("pointerleave"));
      const others = ["plugins", "hook", "shell", "window", "terminals", "agents", "writer", "github"];
      const spots = () => others.map((id) => { const b = box(document.querySelector('#map [data-id="' + id + '"]')); return [id, Math.round(b.left), Math.round(b.top)].join(); }).join(" ");
      const before = spots();
      frame().querySelector(".zone-toggle").click();
      await wait(50);
      const plate = document.querySelector('#map .plate.zone[data-id="engine"]');
      if (!plate || frame()) return log("snap:fail − did not fold Engine");
      if (document.activeElement !== plate.querySelector(".zone-toggle")) log("snap:fail the keyboard is not on Engine's +");
      if (spots() !== before) log("snap:fail folding moved a plate: " + spots());
      plate.querySelector(".zone-toggle").click();
      await wait(50);
      if (!frame()) return log("snap:fail + did not open Engine");
      if (document.activeElement !== frame().querySelector(".zone-toggle")) log("snap:fail the keyboard is not on Engine's −");
      if (spots() !== before) log("snap:fail opening moved a plate: " + spots());
      document.activeElement.blur();
      log("zone open ok");`, {
    map_state: mapState({ source: zonesFile(), user: { ...base.user, open: ["engine"] } }),
    motion: "reduce",
    snapDone: "zone open ok",
  });
};
/**
 * A closed zone's marks (spec #834, ticket #843): Engine, with thick fog on Core and the session badges of Core and Understanding, carries
 * the thick mist and one badge counting their distinct sessions, accented since one needs Daniel; Terminals, whose Workbench has a broken law
 * and whose daemon is picked by hand, carries the dot, the rim, the dashed frame and its word. Hovering a session of Engine's parts puts its
 * chip, with its line, where Engine's badge was, and its footprint's brackets round Engine; the picture is taken with that hover.
 */
export const mapZoneMarks = (): Fixture => {
  const sessions = badgeSessions();
  const base = mapState();
  const f = mapOpened(`
      const zone = (id) => document.querySelector("#map .plate.zone[data-id=" + id + "]");
      const list = document.getElementById("map-badge-list");
      await wait(300);
      const engine = zone("engine"), terminals = zone("terminals");
      if (!engine || !terminals) return log("snap:fail the zones are not drawn closed");
      if (!engine.classList.contains("fog-thick") || engine.querySelector(".plate-fog") === null) log("snap:fail Engine has no thick mist");
      if (terminals.classList.contains("fog-thick") || terminals.classList.contains("fog-thin")) log("snap:fail Terminals has mist");
      const badge = engine.querySelector(".session-badge");
      if (badge?.textContent !== "3" || !badge.matches(".needs-you")) log("snap:fail Engine's badge: " + badge?.textContent + " " + badge?.className);
      if (terminals.querySelector(".session-badge")) log("snap:fail Terminals has a badge");
      if (!terminals.classList.contains("broken") || !terminals.querySelector(".law-broken")) log("snap:fail Terminals lacks the broken law's dot and rim");
      if (engine.classList.contains("broken")) log("snap:fail Engine is broken");
      if (!terminals.classList.contains("predicted") || terminals.querySelector(".plate-predicted")?.textContent !== "picked") log("snap:fail Terminals lacks the pre-flight's frame and word");
      if (getComputedStyle(terminals).outlineStyle !== "dashed") log("snap:fail the pre-flight's frame is not dashed");
      if (!getComputedStyle(terminals).boxShadow.includes("8px 8px")) log("snap:fail a mark dropped the stacked edge");
      if (engine.querySelector(".law-mark, .plate-stale") || /tier-/.test(engine.className)) log("snap:fail Engine carries a law diamond, a band or a tier");
      // The badge's press opens the list a part's badge opens.
      await __snapClick(badge);
      await wait(100);
      if (!list.matches(":popover-open") || list.querySelectorAll(".session-pick").length !== 3) log("snap:fail Engine's list: " + list.querySelectorAll(".session-pick").length);
      await __snapKey("Escape");
      await wait(100);
      const row = document.querySelector('#groups .session-row[data-key="s1 "]');
      row.dispatchEvent(new PointerEvent("pointerenter"));
      await wait(150);
      const chip = engine.querySelector(".spot-chip");
      if (!chip || engine.querySelector(".session-badge")) log("snap:fail Engine shows no chip in place of its badge");
      if (!engine.classList.contains("foot-firm")) log("snap:fail Engine has no firm brackets");
      if (!chip?.querySelector(".spot-chip-line")) log("snap:fail the chip lacks its line");
      log("zone marks ok");`, {
    map_state: mapState({
      source: zonesFile(),
      fog: { core: "thick" },
      ci: { ...brokenCi, parts: ["workbench"] },
      pre_flight: { issue: null, title: "", parts: ["daemon"], predicted: false, at: 0 },
      user: base.user,
    }),
    map_place: badgePlace(),
    select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
  });
  return { ...f, sessions, selected: { session: sessions[6], agent: null }, realPointer: true, realKeys: true, snapDone: "zone marks ok" };
};
/**
 * The Map diff of a PR that reshapes zones (spec #834, ticket #844), drawn while its brief plays: it reworded Engine's caption (Edited),
 * moved Agent plugins and the Hook out of IO, which it removed (a ghost, Gone, with no part left in it), into a new zone, Surface (New).
 * The two parts that moved zones are Edited, so Surface opens for the brief, unsaved, its frame marked New; Engine and the ghost stay
 * closed with their words, the ghost with no +. The step's light runs from Agent plugins to the Hook, inside Surface, then on to Shell,
 * across zones, each along the link drawn exactly between its parts, as is Agents' new link into Surface. The step's dim and ring are
 * taken off after the checks, so the picture shows the marks and the light alone.
 */
export const mapDiffZones = (): Fixture => {
  const today = JSON.parse(zonesFile());
  today.zones.push({ id: "surface", name: "Surface", caption: "Where agents meet plotkeeper", purpose: "Wires each agent to the hook that records it." });
  today.zones[0].caption = "Session state and what you read";
  for (const part of today.parts as { id: string; zone?: string }[]) if (part.id === "plugins" || part.id === "hook") part.zone = "surface";
  const source = JSON.parse(JSON.stringify(today));
  source.zones.push({ id: "io", name: "IO", caption: "Agents in, events out", purpose: "Held the plugins and the hook." });
  const base = mapState();
  const parts = (today.parts as { id: string }[]).map((part) => part.id);
  const chapters = [{ behaviour: "story", parts, title: "The change", steps: [step("Where", "Surface replaces IO", "The plugins and the hook now sit in <b>Surface</b>.", ["shell"], { hops: [["plugins-hook", false], ["hook-shell", false]] })], flags: [] }];
  const fixture = mapBrief(briefOf([], false, { chapters }), 0, `
      const tagOf = (node) => node?.querySelector(".plate-tag")?.textContent;
      const engine = document.querySelector('#map .plate.zone[data-id="engine"]');
      const ghost = document.querySelector('#map .plate.zone[data-id="io"]');
      const surface = document.querySelector('#map .zone-frame[data-id="surface"]');
      if (!engine?.classList.contains("d-edited") || tagOf(engine) !== "Edited") log("snap:fail Engine is not marked Edited: " + engine?.className);
      if (!ghost?.classList.contains("d-removed") || tagOf(ghost) !== "Gone") return log("snap:fail IO is not a Gone ghost: " + ghost?.className);
      if (getComputedStyle(ghost).outlineStyle !== "dashed") log("snap:fail the gone zone's edge is not dashed");
      if (ghost.querySelector(".zone-toggle")) log("snap:fail the gone zone has a +");
      if (document.querySelector("#map .plate-resize, #map .plate-edge")) log("snap:fail a Map diff can resize a plate");
      if (!getComputedStyle(ghost.querySelector(".plate-name")).textDecorationLine.includes("line-through")) log("snap:fail the gone zone's name is not struck");
      if (!surface?.classList.contains("d-added") || tagOf(surface) !== "New") return log("snap:fail Surface is not open and New: " + surface?.className);
      if (getComputedStyle(surface).outlineStyle !== "solid") log("snap:fail the new zone's edge is not a solid outline");
      if (!__snapName(surface.querySelector(".plate-open")).startsWith("New")) log("snap:fail the new zone's button does not say New first");
      const moved = [...document.querySelectorAll(".plate.d-edited:not(.zone)")].map((plate) => plate.dataset.id).sort().join("|");
      if (moved !== "hook|plugins") log("snap:fail the parts that moved zones: " + moved);
      if (document.querySelector('#map .zone-frame[data-id="engine"], #map .zone-frame[data-id="terminals"]')) log("snap:fail a zone the brief does not need opened");
      const exact = [...document.querySelectorAll("#map .map-links .link.exact")].map((l) => [l.dataset.link, l.dataset.from, l.dataset.mark, l.getAttribute("class")].join(" ")).join(" | ");
      if (exact !== "agents-plugins agents line:agents|plugins link exact d-added | plugins-hook plugins line:hook|plugins link exact | hook-shell hook line:hook|shell link exact") log("snap:fail the exact lines: " + exact);
      const trails = [...document.querySelectorAll("#map .light-trail")];
      const inside = document.querySelector('#map .link.exact[data-link="plugins-hook"]');
      if (trails.length !== 2 || trails[0].getAttribute("x1") !== inside?.getAttribute("x1") || trails[0].getAttribute("y2") !== inside?.getAttribute("y2")) log("snap:fail the light does not run the exact lines: " + trails.length);
      const off = document.createElement("style");
      off.textContent = ".map-world.briefing .plate, .map-world.briefing .actor { opacity: 1 !important; } " +
        ".map-world.briefing .plate.lit { box-shadow: inset 0 0 0 var(--hair) var(--plate-edge), var(--shadow) !important; } " +
        "#map-brief { display: none !important; } body.brief-open .map-panel > *, body.brief-open .map-side > * > * { opacity: 1 !important; }";
      document.head.append(off);
      const sent = window.fetch;
      let writes = 0;
      window.fetch = (url, init) => { if (String(url).includes("/map_save_")) writes++; return sent(url, init); };
      const ghostButton = ghost.querySelector(".plate-open"), rect = ghostButton.getBoundingClientRect();
      if (!ghost.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2))) return log("snap:fail the comparison ghost is out of reach");
      await __snapDrag(ghostButton, 160, 0);
      if (writes || document.querySelector("#map .layout-selected")) log("snap:fail dragging a comparison ghost wrote personal state");`, false, 300);
  return {
    ...fixture, realPointer: true,
    map_state: mapState({ source: JSON.stringify(today), user: { ...base.user, positions: { ...base.user.positions, surface: at(420, 900), io: at(440, 430) } }, ready: [{ number: 334, title: "The change", head: "b".repeat(40), brief: { stale: false, writing: false, chapters: ["The change"], quiet: false } }] }),
    pr_map_diff: { pr: 334, base: "a".repeat(40), head: "b".repeat(40), source: JSON.stringify(source), parts: { plugins: "edited", hook: "edited" }, zones: { engine: "edited", surface: "added", io: "removed" }, actors: {}, lines: [{ ends: ["agents", "plugins"], change: "added" }], laws: {} },
  };
};
export const mapBusy = (): Fixture => {
    const sessions = busySessions();
    const f = mapOpened(`
      const badge = (id) => document.querySelector("#map .plate[data-id=" + id + "] .session-badge");
      await wait(400);
      const counts = [...document.querySelectorAll("#map .plate .session-badge")].map((b) => b.closest(".plate").dataset.id + ":" + b.textContent).sort().join();
      // #311 counts once on each of its parts, its Worker's Shell included; Ship PR 286 needs you on Hook.
      if (counts !== "core:1,hook:1,shell:1,window:1") log("snap:fail the badges: " + counts);
      if (!badge("hook")?.matches(".needs-you") || badge("core")?.matches(".needs-you")) log("snap:fail only Hook's badge carries the Needs-you accent");
      if (document.querySelector("#map .spot-chip")) log("snap:fail a chip shows with no session spotlit");
      // Of the four sessions no part holds (#313 asks; #312, agy and Codex run), only the one that needs Daniel is on the map, as one line (#694).
      const rest = [...document.querySelectorAll("#map-not-placed .not-placed-line")].map((c) => c.textContent);
      if (rest.join("|") !== "1 needs you \u00B7 not on the map") log("snap:fail not placed: " + rest.join("|"));
      if (document.querySelector("#map-not-placed details, #map-not-placed .session-pick")) log("snap:fail the not placed list is still there");
      // Which subagents a badge's list holds is mapNowSubagents' check: opening a list here would change this shot.
      log("badges ok, not placed " + rest.length);`, {
      map_state: mapState(),
      map_place: busyPlace(),
      select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
    });
    return { ...f, sessions, selected: { session: sessions[6], agent: null } };
  };

/**
 * A session's background subagents at work (spec #999, ticket #1000): an orchestrator at Your turn, already seen, whose turn spawned a Worker on
 * Core and a Helper on Core and Window. Both are still running, so Core and Window carry a badge in normal colours, and Core's open list holds
 * the orchestrator with its two subagents under it, each reading "Read this subagent's log", and Window's the Helper alone. The shot ends with
 * Core's list open.
 */
export const mapNowSubagents = (): Fixture => {
  const at = (path: string, agent: string) => ({ root: "/w/plotkeeper", path, from: null, added: 3, removed: 1, agent });
  const spawning = { started_at: Date.now() - 600e3, ended_at: Date.now() - 300e3, prompt: "", id: null, message: null, checks: [], listed: [], files: { files: [at("core/lib.rs", "w1"), at("core/lib.rs", "h1"), at("ui/map.ts", "h1")], merged: 0 } };
  const worker = { ...subagent("w1", "Map chips"), turn: 0 };
  const helper = { ...subagent("h1", "Read the log"), kind: "helper" as const, turn: 0 };
  const sessions = [session("s1", "#999 · Subagents on the map", "your_turn", { turns: [spawning], agents: [worker, helper] })];
  const f = mapOpened(`
      const badge = (id) => document.querySelector("#map .plate[data-id=" + id + "] .session-badge");
      const list = document.getElementById("map-badge-list");
      await wait(400);
      const counts = [...document.querySelectorAll("#map .plate .session-badge")].map((b) => b.closest(".plate").dataset.id + ":" + b.textContent).sort().join();
      if (counts !== "core:1,window:1") return log("snap:fail the badges: " + counts);
      if (document.querySelector("#map .session-badge.needs-you")) log("snap:fail a badge for background work carries the accent");
      // A running subagent, Helper or Worker, is in the list of each badge whose part it is credited on, and only there.
      const rows = () => [...list.querySelectorAll(".session-pick")].map((r) => (r.matches(".worker") ? "\u21B3 " : "") + r.querySelector(".session-pick-name").textContent).join("|");
      await __snapClick(badge("window"));
      await wait(100);
      if (!list.matches(":popover-open") || rows() !== "#999 · Subagents on the map|\u21B3 Read the log") log("snap:fail Window's list: " + rows());
      await __snapClick(badge("core"));
      await wait(100);
      if (!list.matches(":popover-open") || rows() !== "#999 · Subagents on the map|\u21B3 Map chips|\u21B3 Read the log") log("snap:fail Core's list: " + rows());
      if (!list.querySelector(".session-pick-state")?.textContent.startsWith("Your turn")) log("snap:fail the orchestrator's state: " + list.querySelector(".session-pick-state")?.textContent);
      log("now subagents ok");`, {
    map_state: mapState(),
    map_place: busyPlace(),
    select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
  });
  return { ...f, sessions, selected: { session: sessions[0], agent: null }, realPointer: true, realKeys: true, snapDone: "now subagents ok" };
};

// The badge fixtures' sessions (#562): the busy ones, with Ship PR 286 also on Core, #311 telling its Intention, and an unseen session on
// Core and Understanding, so Core's badge counts three and carries the accent.
const badgePlace = () => ({ ...busyPlace(), "understanding/u.rs": ["understanding"] });
const badgeSessions = () => {
  const touched = (message: string | null, ...paths: (string | [string, string])[]) => [{ started_at: Date.now() - 600e3, ended_at: Date.now() - 60e3, prompt: "", id: null, message, checks: [], listed: [], files: { files: paths.map((given) => { const [path, agent] = typeof given === "string" ? [given, null] : given; return { root: "/w/plotkeeper", path, from: null, added: 3, removed: 1, agent }; }), merged: 0 } }];
  const sessions = busySessions().map((s) => {
    if (s.id === "s1") return { ...s, transcript: { ...s.transcript, intention: "Drawing the session badges on the plates" } };
    if (s.id === "s2") return { ...s, turns: touched(null, "hook/src/main.rs", "core/lib.rs") };
    return s;
  });
  return [...sessions, session("s8", "#410 · Reading review", "your_turn", { unseen: true, turns: touched("Reviewed how the core reads a turn", "core/lib.rs", "understanding/u.rs") })];
};
// `sessions` with session `id` started on a new turn that has changed no file yet, so its badges go.
const emptyTurn = (sessions: Session[], id: string) =>
  sessions.map((s) => (s.id === id ? { ...s, turns: [...s.turns, { started_at: Date.now(), ended_at: null, prompt: "", id: null, message: null, checks: [], listed: [], files: null }] } : s));
const badgeFixture = (check: string, done: string): Fixture => {
  const sessions = badgeSessions();
  const f = mapOpened(`
      const badge = (id) => document.querySelector("#map .plate[data-id=" + id + "] .session-badge");
      const list = document.getElementById("map-badge-list");
      const listOpen = () => list.matches(":popover-open");
      const names = () => [...list.querySelectorAll(".session-pick")].map((r) => (r.matches(".worker") ? "↳ " : "") + r.querySelector(".session-pick-name").textContent);
      const sheetOpen = () => document.getElementById("map-sheet").childElementCount > 0;
      await wait(200);
      ${check}
      log(${JSON.stringify(done)});`, {
    map_state: mapState(),
    map_place: badgePlace(),
    select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
  });
  return { ...f, sessions, selected: { session: sessions[6], agent: null }, realPointer: true, realKeys: true, snapDone: done };
};

// A badge with the Needs-you accent and its open list (#562): real presses, as a mouse and keys give them. The badge's press opens the list
// beside it and never the sheet; a row's press opens its story; Esc, a click outside and a zoom close it; the shot ends with Core's list open.
export const mapBadgeList = (): Fixture => {
  const sessions = badgeSessions();
  const daemon = session("s9", "#420 · Terminal resize", "running", { turns: [{ started_at: Date.now() - 600e3, ended_at: null, prompt: "", id: null, message: null, checks: [], listed: [], files: { files: [{ root: "/w/plotkeeper", path: "daemon/pty.rs", from: null, added: 3, removed: 1, agent: null }], merged: 0 } }] });
  const f = badgeFixture(`
      const sent = [];
      const batches = [];
      const fetched = window.fetch;
      window.fetch = (url, init) => {
        if (String(url).endsWith("/stop_log")) sent.push(JSON.parse(init.body).kind);
        if (String(url).endsWith("/map_save_layout")) batches.push(JSON.parse(init.body).layout);
        return fetched(url, init);
      };
      // A drag from id's badge resizes from the bottom right corner, the top left still, and leaves the list closed and the sheet too.
      const pulled = async (id, words, dx, dy, midway) => {
        const plate = () => document.querySelector("#map .plate[data-id=" + id + "]"), box = () => plate().getBoundingClientRect();
        const scale = new DOMMatrixReadOnly(getComputedStyle(document.querySelector("#map .map-world")).transform).a;
        const was = box(), count = batches.length;
        const want = [was.left, was.top, was.width + dx, was.height + dy];
        await __snapDrag(badge(id), dx, dy, midway);
        await wait(100);
        const now = box(), got = [now.left, now.top, now.width, now.height], batch = batches[count];
        if (got.some((n, i) => Math.abs(n - want[i]) > 1)) log("snap:fail " + words + " left " + id + " at " + got + ", not " + want);
        if (batches.length !== count + 1 || Math.abs(batch.widths?.[id] - want[2] / scale) > 1 || Math.abs(batch.heights?.[id] - want[3] / scale) > 1 || !batch.positions?.[id]) log("snap:fail " + words + " saved " + JSON.stringify(batches.slice(count)));
        if (listOpen() || badge(id).getAttribute("aria-expanded") !== "false") log("snap:fail " + words + " left the list open");
        if (sheetOpen()) log("snap:fail " + words + " opened a sheet");
      };
      if (badge("core")?.textContent !== "3" || !badge("core").matches(".needs-you")) return log("snap:fail Core's badge: " + badge("core")?.outerHTML);
      if (!document.getElementById(badge("core").getAttribute("interestfor"))?.textContent.includes("Ship PR 286") || badge("core").getAttribute("aria-label") !== "3 sessions on this part, 1 needs you") log("snap:fail Core's badge names: " + document.getElementById(badge("core").getAttribute("interestfor"))?.textContent + " / " + badge("core").getAttribute("aria-label"));
      await __snapClick(badge("core"));
      await wait(60);
      if (!listOpen()) return log("snap:fail the badge's press did not open its list");
      if (sheetOpen()) log("snap:fail the badge's press opened the plate's sheet");
      if (!sent.includes("map-action")) log("snap:fail the badge's press logged no map-action: " + sent);
      if (badge("core").getAttribute("aria-expanded") !== "true") log("snap:fail the open badge is not expanded");
      // Needs you first, then the session list's order.
      if (names().join("|") !== "Ship PR 286|#311 · Live agents|#410 · Reading review") log("snap:fail Core's list: " + names().join("|"));
      const states = [...list.querySelectorAll(".session-pick-state")].map((r) => r.textContent).join("|");
      if (states !== "Needs you|Running|Your turn, not seen") log("snap:fail the list's states: " + states);
      const lines = [...list.querySelectorAll(".session-pick-line")].map((r) => r.textContent).join("|");
      if (lines !== "Drawing the session badges on the plates|Reviewed how the core reads a turn") log("snap:fail the list's lines: " + lines);
      if (list.querySelectorAll(".session-pick .logo").length !== 3) log("snap:fail a row lacks its logo");
      const [b, l] = [badge("core").getBoundingClientRect(), list.getBoundingClientRect()];
      if (Math.abs(l.right - b.right) > 1 || l.top < b.bottom || l.top - b.bottom > 12) log("snap:fail the list is not under its badge: " + JSON.stringify([b, l]));
      // A live paint replaces every badge (spec #1035): a session list row's hover puts #311's chip in Core's badge's place, and the hover's
      // end a new copy of the badge. The list stays where it was, under the badge's new copy.
      const opened = badge("core");
      const hovered = document.querySelector('#groups .session-row[data-key="s1 "]');
      hovered.dispatchEvent(new PointerEvent("pointerenter"));
      await wait(100);
      const during = list.getBoundingClientRect();
      if (badge("core") || !listOpen() || Math.abs(during.top - l.top) > 1 || Math.abs(during.right - l.right) > 1) log("snap:fail the list moved while a chip stood in its badge's place: " + JSON.stringify([l, during]));
      hovered.dispatchEvent(new PointerEvent("pointerleave"));
      await wait(100);
      const [b2, l2] = [badge("core").getBoundingClientRect(), list.getBoundingClientRect()];
      if (badge("core") === opened) log("snap:fail the paint did not replace Core's badge");
      if (!listOpen() || Math.abs(l2.right - b2.right) > 1 || l2.top < b2.bottom || l2.top - b2.bottom > 12) log("snap:fail after a paint the list is not under the badge's new copy: " + JSON.stringify([b2, l2]));
      // Esc closes the list alone, and the keyboard is back on the badge.
      await __snapKey("Escape");
      await wait(60);
      if (listOpen()) log("snap:fail Esc did not close the list");
      if (document.activeElement !== badge("core")) log("snap:fail after Esc the focus is on " + document.activeElement?.className);
      // A badge of one opens its list too, with its session's Worker on the part under it.
      await __snapClick(badge("shell"));
      await wait(60);
      if (names().join("|") !== "#311 · Live agents|↳ Map chips") log("snap:fail Shell's list: " + names().join("|"));
      // A second press closes it.
      await __snapClick(badge("shell"));
      await wait(60);
      if (listOpen()) log("snap:fail a second press on the badge left its list open");
      // A click outside closes it, and so does a zoom.
      await __snapClick(badge("core"));
      await wait(60);
      await __snapClick(document.querySelector("#map .actor"));
      await wait(60);
      if (listOpen()) log("snap:fail a click outside left the list open");
      await __snapClick(badge("core"));
      await wait(60);
      document.querySelector("#map .map-canvas").dispatchEvent(new WheelEvent("wheel", { deltaY: 40, clientX: 400, clientY: 300, bubbles: true, cancelable: true }));
      await wait(60);
      if (listOpen()) log("snap:fail a zoom left the list open");
      // A drag from the badge resizes the plate and closes the list, open before it or not; the badge's next press, by the keyboard too,
      // opens it again.
      await pulled("core", "a drag from the badge", -40, 30);
      await __snapClick(badge("core"));
      await wait(60);
      if (!listOpen()) log("snap:fail after a drag from the badge, its next press did not open its list");
      await pulled("core", "a drag from the open list's badge", 80, 0);
      // A session update replaces every badge, before the drag's threshold or after it, and the drag goes on.
      for (const [words, dx, dy] of [["a session update in a drag from the badge", -80, 40], ["a session update before the drag's threshold", 10, 0]]) await pulled("core", words, dx, dy, async () => {
        const old = badge("core");
        __snapEmit("sessions", ${JSON.stringify(emptyTurn(sessions, "s1"))});
        await wait(150);
        if (badge("core") === old) log("snap:fail " + words + " kept Core's badge");
      });
      __snapEmit("sessions", ${JSON.stringify(sessions)});
      await wait(250);
      document.querySelector("#map .plate[data-id=core] .plate-resize").focus();
      await __snapKey("Enter");
      await wait(60);
      // Less than the threshold is a press.
      const settled = batches.length;
      await __snapDrag(badge("core"), 3, 2);
      await wait(60);
      if (!listOpen() || batches.length !== settled) log("snap:fail a move of 4 px on the badge did not open its list alone");
      await __snapKey("Escape");
      await wait(60);
      badge("core").focus();
      await __snapKey("Enter");
      await wait(60);
      if (!listOpen()) log("snap:fail after a drag from the badge, its next press from the keyboard did not open its list");
      await __snapClick(badge("core"));
      await wait(60);
      // Opening another badge's list from the keyboard while one is open leaves the first badge collapsed (outside review).
      await __snapClick(badge("core"));
      await wait(60);
      badge("shell").focus();
      await __snapKey("Enter");
      await wait(60);
      if (badge("core").getAttribute("aria-expanded") !== "false" || badge("shell").getAttribute("aria-expanded") !== "true") log("snap:fail a list opened over another left expanded: core " + badge("core").getAttribute("aria-expanded") + ", shell " + badge("shell").getAttribute("aria-expanded"));
      await __snapKey("Escape");
      await wait(60);
      // A list open from the keyboard whose badge goes away (its session starts a turn that has changed no file yet) closes, and the
      // keyboard lands on its part's button, never on the page's body (#1045).
      const focusName = () => document.activeElement === document.body ? "the body" : document.activeElement?.className + " " + document.activeElement?.closest(".plate")?.dataset.id;
      badge("shell").focus();
      await __snapKey("Enter");
      await wait(60);
      if (!list.contains(document.activeElement)) log("snap:fail Enter on Shell's badge left the keyboard on " + focusName());
      __snapEmit("sessions", ${JSON.stringify(emptyTurn(sessions, "s1"))});
      await wait(250);
      if (badge("shell") || listOpen()) log("snap:fail Shell's badge or its list stayed once its session's turn changed no file");
      if (document.activeElement !== document.querySelector("#map .plate[data-id=shell] .plate-open")) log("snap:fail with Shell's badge gone the keyboard is on " + focusName());
      __snapEmit("sessions", ${JSON.stringify(sessions)});
      await wait(250);
      if (badge("shell")?.textContent !== "1") log("snap:fail Shell's badge did not come back: " + badge("shell")?.textContent);
      // The same for a closed zone's badge: a session on the daemon gives Terminals a badge, and once it goes the keyboard is on the zone's
      // sheet button.
      const terminals = () => document.querySelector("#map .plate.zone[data-id=terminals]");
      __snapEmit("sessions", ${JSON.stringify([...sessions, daemon])});
      await wait(250);
      const zoneBadge = terminals()?.querySelector(".session-badge");
      if (zoneBadge?.textContent !== "1") log("snap:fail Terminals' badge: " + zoneBadge?.outerHTML);
      zoneBadge?.focus();
      await __snapKey("Enter");
      await wait(60);
      if (!list.contains(document.activeElement)) log("snap:fail Enter on Terminals' badge left the keyboard on " + focusName());
      __snapEmit("sessions", ${JSON.stringify(emptyTurn([...sessions, daemon], "s9"))});
      await wait(250);
      if (terminals()?.querySelector(".session-badge") || listOpen()) log("snap:fail Terminals' badge or its list stayed once its session's turn changed no file");
      if (document.activeElement !== terminals()?.querySelector(".plate-open")) log("snap:fail with Terminals' badge gone the keyboard is on " + focusName());
      __snapEmit("sessions", ${JSON.stringify(sessions)});
      await wait(250);
      // A row's press opens its story and closes the list, never the sheet.
      await __snapClick(badge("core"));
      await wait(60);
      await __snapClick(list.querySelector(".session-pick"));
      await wait(250);
      if (listOpen()) log("snap:fail the row's press left the list open");
      if (document.getElementById("session-name").textContent !== "Ship PR 286") log("snap:fail the row opened the story of " + JSON.stringify(document.getElementById("session-name").textContent));
      if (sheetOpen()) log("snap:fail the row's press opened the plate's sheet");
      document.getElementById("panel-close").click();
      await wait(150);
      await __snapClick(badge("core"));
      await wait(60);
      if (!listOpen()) log("snap:fail the list did not open again");
      // The keyboard ends on the list's first row, whose hint would open over Core once the script is done: the shot is of the list alone.
      document.activeElement?.blur();`, "badge list ok");
  // Daemon and Workbench, where no session works until the daemon's comes, sit in Terminals, closed.
  const file = JSON.parse(mapFile);
  file.zones = [{ id: "terminals", name: "Terminals", caption: "Terminals, git and worktrees", purpose: "Owns the terminals and the repositories they work in." }];
  for (const part of file.parts as { id: string; zone?: string }[]) if (part.id === "daemon" || part.id === "workbench") part.zone = "terminals";
  return { ...f, map_state: mapState({ source: JSON.stringify(file) }), map_place: { ...badgePlace(), "daemon/pty.rs": ["daemon"] }, budget: 9000 };
};

// The spotlight's view (#562): hovering #311's row spotlights it. Its chip replaces the badge on Core, Window and Shell, with its line on Core alone (a tie of
// one file each goes to reading order); Understanding's badge dims and Hook's Needs-you one stays full. The shot keeps the hover.
export const mapSpotlight = (): Fixture =>
  badgeFixture(`
      const chips = () => [...document.querySelectorAll("#map .spot-chip")].map((c) => c.closest(".plate").dataset.id + ":" + c.querySelector(".spot-chip-name").textContent + (c.querySelector(".spot-chip-line") ? " · " + c.querySelector(".spot-chip-line").textContent : "")).sort().join("|");
      const row = document.querySelector('#groups .session-row[data-key="s1 "]');
      row.dispatchEvent(new PointerEvent("pointerenter"));
      await wait(150);
      if (chips() !== "core:#311 · Live agents · Drawing the session badges on the plates|shell:#311 · Live agents|window:#311 · Live agents") log("snap:fail the spotlit chips: " + chips());
      if (badge("core") || badge("window") || badge("shell")) log("snap:fail a badge shows beside the spotlit chip");
      if (!badge("understanding")?.matches(".dim")) log("snap:fail Understanding's badge is not dimmed");
      if (badge("hook")?.matches(".dim") || getComputedStyle(badge("hook")).opacity !== "1") log("snap:fail Hook's Needs-you badge dimmed");
      if (!(Number(getComputedStyle(badge("understanding")).opacity) < 0.5)) log("snap:fail the dimmed badge's opacity is " + getComputedStyle(badge("understanding")).opacity);
      // The hover ends: the badges come back undimmed.
      row.dispatchEvent(new PointerEvent("pointerleave"));
      await wait(150);
      if (chips() !== "" || badge("core")?.textContent !== "3" || document.querySelector("#map .session-badge.dim")) log("snap:fail the badges did not come back: " + chips());
      // Hovering a badge spotlights nothing.
      badge("core").dispatchEvent(new PointerEvent("pointerenter", { bubbles: true }));
      await wait(100);
      if (chips() !== "") log("snap:fail hovering a badge spotlit " + chips());
      // A badge list's row spotlights its session while hovered.
      await __snapClick(badge("understanding"));
      await wait(150);
      list.querySelector(".session-pick").dispatchEvent(new PointerEvent("pointerenter"));
      await wait(150);
      if (!chips().startsWith("core:#410 · Reading review")) log("snap:fail the badge list's row did not spotlight its session: " + chips());
      if (!listOpen()) log("snap:fail spotlighting from the list closed it");
      // Esc closes the list under the pointer: the hover ends with it.
      await __snapKey("Escape");
      await wait(100);
      if (chips() !== "") log("snap:fail the closed list's row stayed spotlit: " + chips());
      // A row's press from the keyboard opens its story, whose spotlit chip takes the badge's place: the keyboard lands on Core's button.
      badge("core").focus();
      await __snapKey("Enter");
      await wait(60);
      await __snapKey("Enter");
      await wait(300);
      if (document.getElementById("session-name").textContent !== "Ship PR 286") log("snap:fail Enter on the row opened the story of " + JSON.stringify(document.getElementById("session-name").textContent));
      if (!document.activeElement?.matches("#map .plate[data-id=core] .plate-open")) log("snap:fail after a row's Enter the focus is on " + (document.activeElement?.className || document.activeElement?.tagName) + ", not Core's button");
      document.getElementById("panel-close").click();
      await wait(100);
      document.activeElement?.blur();
      row.dispatchEvent(new PointerEvent("pointerenter"));
      await wait(150);`, "spotlight ok");

/**
 * The map from the keyboard (#460), at the busy fixture: each plate's open button, named by the part's name and caption, sits beside
 * its session badge in reading order; real Tab reaches a part and then its badge, never an actor; real Enter and Space open its sheet.
 */
export const mapPartKeys = (): Fixture => {
  const f = mapBusy();
  return {
    ...f,
    snapScript: (f.snapScript ?? "").replace(/log\("badges ok, not placed " \+ rest\.length\);/, `
      const press = async (key) => { await __snapKey(key); await wait(80); };
      const sheetPart = () => document.querySelector("#map-sheet .sheet")?.dataset.part;
      const plates = [...document.querySelectorAll("#map .plate[data-id]")];
      for (const plate of plates) {
        const open = plate.querySelector(":scope > button.plate-open");
        const handle = plate.querySelector(".plate-resize");
        if (!handle || __snapName(handle) !== "Resize " + plate.querySelector(".plate-name").textContent + " with the arrow keys; Enter restores its automatic size") return log("snap:fail " + plate.dataset.id + "'s resize control is named " + (handle && __snapName(handle)));
        const words = [".plate-name", ".plate-caption"].map((at) => plate.querySelector(at)?.textContent ?? "").filter(Boolean);
        if (!open) { log("snap:fail " + plate.dataset.id + " has no open button"); continue; }
        if (plate.hasAttribute("role") || plate.hasAttribute("tabindex")) log("snap:fail the plate " + plate.dataset.id + " takes a role or a tabindex");
        if (open.parentElement !== plate.querySelector(".plate-chips")?.parentElement) log("snap:fail " + plate.dataset.id + "'s open button is not a sibling of its badge's slot");
        if (open.contains(plate.querySelector(".session-badge"))) log("snap:fail " + plate.dataset.id + "'s open button holds a badge");
        if (!words.length || words.some((word) => !open.textContent.includes(word))) log("snap:fail " + plate.dataset.id + "'s open button is not named " + words.join(", "));
      }
      // Reading order: each next button is a row lower (half a plate or more), or on the same row and to the right.
      const boxes = [...document.querySelectorAll("#map .plate-open")].map((b) => ({ id: b.closest(".plate").dataset.id, box: b.closest(".plate").getBoundingClientRect() }));
      boxes.slice(1).forEach(({ id, box }, i) => {
        const before = boxes[i].box;
        if (!(box.top - before.top >= box.height / 2 || (Math.abs(box.top - before.top) < box.height / 2 && box.left > before.left))) log("snap:fail " + id + " comes after " + boxes[i].id + " out of reading order");
      });
      // Real Tab from the first part's button walks the map: every part's button, then its session badge, and no actor.
      const first = document.querySelector("#map .plate-open");
      if (!first) return log("snap:fail the map has no open button");
      first.focus();
      const walked = [first];
      while (walked.length < 40) {
        await press("Tab");
        if (!document.activeElement?.closest("#map .map-world")) break;
        walked.push(document.activeElement);
      }
      const expected = [...document.querySelectorAll("#map .plate-open, #map .plate .session-badge, #map .plate-resize")];
      const named = (node) => node.closest(".plate, .actor")?.dataset.id + (node.matches(".session-badge") ? " badge" : "");
      if (walked.map(named).join() !== expected.map(named).join()) log("snap:fail Tab walked " + walked.map(named).join() + ", not " + expected.map(named).join());
      if (walked.some((node) => node.closest(".actor"))) log("snap:fail Tab reached an actor");
      const core = document.querySelector("#map .plate[data-id=core] .plate-open");
      const at = walked.indexOf(core);
      if (at < 0 || !walked[at + 1]?.matches("#map .plate[data-id=core] .session-badge")) log("snap:fail Tab did not reach core's button and then its badge");
      if (!walked[at + 2]?.matches("#map .plate[data-id=core] .plate-resize")) log("snap:fail Core's badge is not followed by its resize control");
      // Real Enter, then real Space, on the focused button open the part's sheet, and the focus ring shows.
      core.focus();
      await press("Tab");
      await press("Shift+Tab");
      if (document.activeElement !== core || !core.matches(":focus-visible") || getComputedStyle(core).outlineStyle === "none") log("snap:fail the focused part shows no focus ring");
      await press("Enter");
      if (sheetPart() !== "core") log("snap:fail Enter did not open core's sheet: " + sheetPart());
      await press("Escape");
      if (sheetPart()) log("snap:fail Esc left the sheet open");
      const hook = document.querySelector("#map .plate[data-id=hook] .plate-open");
      hook.focus();
      await press("Space");
      if (sheetPart() !== "hook") log("snap:fail Space did not open hook's sheet: " + sheetPart());
      hook.focus();
      log("part keys ok");`),
    realKeys: true,
    budget: 8000,
    snapDone: "part keys ok",
  };
};

/**
 * A map redraw, here at a landed push that thins Core's fog, keeps the keyboard on the same part's button (#452's review), and then at
 * the window's focus on the same part's session badge (#562).
 */
export const mapPartRedraw = (): Fixture => {
  const f = mapBusy();
  return {
    ...f,
    map_state: { __by: "fetch", values: { true: mapState(), false: mapState({ fog: { core: "thin" } }) } } as never,
    snapScript: (f.snapScript ?? "").replace(/log\("badges ok, not placed " \+ rest\.length\);/, `
      const hook = document.querySelector("#map .plate[data-id=hook] > .plate-open");
      hook.focus();
      __snapEmit("map-landed", "/w/plotkeeper");
      await wait(300);
      const redrawn = document.activeElement;
      if (hook.isConnected) log("snap:fail the landed push did not draw the map again");
      if (!redrawn?.matches("#map .plate[data-id=hook] > .plate-open")) log("snap:fail after a map redraw focus is on " + (redrawn?.className || redrawn?.tagName) + ", not hook's button");
      // The keyboard on a part's session badge stays on that part's new badge (#562).
      const hookBadge = document.querySelector("#map .plate[data-id=hook] .session-badge");
      hookBadge.focus();
      // The window's focus reads the map again, which has Core's fog back.
      window.dispatchEvent(new Event("focus"));
      await wait(300);
      if (hookBadge.isConnected) log("snap:fail the window's focus did not draw the map again");
      if (!document.activeElement?.matches("#map .plate[data-id=hook] .session-badge")) log("snap:fail after a map redraw focus is on " + (document.activeElement?.className || document.activeElement?.tagName) + ", not hook's badge");
      // A redraw at a new commit asks map_place again, so the badges come after the map: the badge gets the keyboard back when they do.
      const fetched = window.fetch;
      window.fetch = async (url, init) => {
        const reply = await fetched(url, init);
        if (String(url).endsWith("/api/map_place")) await wait(150);
        if (!String(url).endsWith("/api/map_state")) return reply;
        const state = await reply.json();
        return { ...reply, json: async () => ({ ...state, commit: "f".repeat(40) }) };
      };
      const before = document.activeElement;
      window.dispatchEvent(new Event("focus"));
      await wait(500);
      if (before.isConnected) log("snap:fail the new commit did not draw the map again");
      if (!document.activeElement?.matches("#map .plate[data-id=hook] .session-badge")) log("snap:fail after a new commit's redraw focus is on " + (document.activeElement?.className || document.activeElement?.tagName) + ", not hook's badge");
      log("part redraw ok");`),
    snapDone: "part redraw ok",
  };
};

/**
 * A part's sheet and the focus (spec #1035), with real keys and the real pointer: a sheet opened by Enter on a part's button takes the
 * focus; a landed push that draws the map and the sheet again keeps it on the same control in the sheet (drawn afresh: the × again); Esc
 * closes the sheet and the focus goes back to
 * the part's button. A sheet opened by a click leaves the focus where it was.
 */
export const mapSheetFocus = (): Fixture => {
  const f = mapBusy();
  return {
    ...f,
    map_state: { __by: "fetch", values: { true: mapState(), false: mapState({ fog: { core: "thin" } }) } } as never,
    snapScript: (f.snapScript ?? "").replace(/log\("badges ok, not placed " \+ rest\.length\);/, `
      const press = async (key) => { await __snapKey(key); await wait(150); };
      const sheetPart = () => document.querySelector("#map-sheet .sheet")?.dataset.part;
      const openOf = (id) => document.querySelector("#map .plate[data-id=" + id + "] > .plate-open");
      const inSheet = () => !!document.activeElement?.closest("#map-sheet");
      const named = (node) => node ? node.tagName + " " + JSON.stringify((node.getAttribute("aria-label") || node.textContent || "").slice(0, 30)) + (node.closest("#map-sheet") ? " in the sheet" : "") : "nothing";
      openOf("hook").focus();
      await press("Enter");
      if (sheetPart() !== "hook") return log("snap:fail Enter did not open hook's sheet: " + sheetPart());
      if (!inSheet()) log("snap:fail a sheet opened by Enter left the focus on " + named(document.activeElement));
      const held = document.activeElement;
      const button = openOf("hook");
      const was = named(held);
      __snapEmit("map-landed", "/w/plotkeeper");
      await wait(400);
      if (button.isConnected) log("snap:fail the landed push did not draw the map again");
      if (held.isConnected) log("snap:fail the landed push did not draw the sheet again");
      if (named(document.activeElement) !== was || !inSheet()) log("snap:fail after a map redraw the focus is on " + named(document.activeElement) + ", not " + was);
      await press("Escape");
      if (sheetPart()) log("snap:fail Esc left the sheet open");
      if (document.activeElement !== openOf("hook")) log("snap:fail closing the sheet put the focus on " + named(document.activeElement) + ", not hook's button");
      await __snapClick(openOf("core"));
      await wait(200);
      if (sheetPart() !== "core") return log("snap:fail a click did not open core's sheet: " + sheetPart());
      if (inSheet()) log("snap:fail a sheet opened by a click took the focus: " + named(document.activeElement));
      log("sheet focus ok");`),
    realKeys: true,
    realPointer: true,
    snapDone: "sheet focus ok",
  };
};

// A map whose default branch's CI failed in a test that backs a law of the shell (#312): the red mark beside a Needs-you badge, at the
// size of the busy fixture; `drawer` opens the proof of a law, `log` the broken-law drill-down.
export const brokenCi: Ci = {
  status: "broken", run_url: "https://github.com/danielrispler/plotkeeper/actions/runs/9", commit: "35745b1693c5d061e5aea891e98a58515942a12d", earlier: false,
  parts: ["shell"], laws: ["wire-types-agree"], note: null, at: null,
  tail: "        FAIL [   0.013s] (4/4) studio-workbench::wire wire_types_match\n  stderr ───\n\n    thread 'wire_types_match' panicked at workbench/tests/wire.rs:11:25:\n    assertion `left == right` failed: wire drifted\n      left: 1\n     right: 2\n\n────────────\n     Summary [   0.014s] 4 tests run: 3 passed, 1 failed, 0 skipped",
};
export const mapBroken = (open: "none" | "sheet" | "proof" | "log"): Fixture => {
  const sessions = busySessions();
  const opened = {
    none: "",
    // A broken law stays visible with Details closed. The tier keeps its quiet, hover, focus and selected states when revealed.
    sheet: `${commitHarness}
      document.querySelector("#map .plate[data-id=shell]").click();
      await wait(400);
      const sheet = document.querySelector("#map-sheet .sheet");
      const folds = [...sheet.querySelectorAll(".sheet-fold:not([hidden])")];
      const order = folds.map((f) => f.querySelector(".sheet-fold-title").textContent + (f.open ? "+" : "")).join("|");
      if (order !== "Laws|Talks to|History") log("snap:fail the folds: " + order);
      if (sheet.querySelector(".sheet-chips, .sheet-mark-broken, .sheet-ci")) log("snap:fail an old CI or chips element is on the sheet");
      const tierButton = () => document.querySelector("#map-sheet .sheet-tier");
      const tier = tierButton(), row = sheet.querySelector(".sheet-ci-fail");
      if (tier?.textContent !== "Core" || tier.getAttribute("aria-expanded") !== "false" || tier.checkVisibility()) log("snap:fail the tier is not under Details");
      if (row?.querySelector(".sheet-ci-words")?.textContent !== "✕ A law's test failed on main" || row.querySelector("button")?.textContent !== "Log") log("snap:fail the red row: " + row?.textContent);
      if (row.textContent.includes("wire-types-agree")) log("snap:fail the red row names the law");
      if (!row.checkVisibility() || row.querySelector(".sheet-ci-words").getBoundingClientRect().height > 20) log("snap:fail the red warning is hidden or wraps at the first width");
      if (getComputedStyle(row).color === getComputedStyle(sheet.querySelector(".sheet-purpose, .sheet-caption")).color) log("snap:fail the red row reads as the description");
      sheet.querySelector(".sheet-details").click();
      const column = document.getElementById("map-side").getBoundingClientRect().width;
      if (Math.abs(column - 360) > 2) log("snap:fail the sheet is not at its first width, 360 px: " + column);
      await wait(900);
      const paint = () => {
        const look = getComputedStyle(tierButton());
        return [look.color, look.backgroundColor, look.borderColor, look.boxShadow];
      };
      if (paint()[1] !== "rgba(0, 0, 0, 0)" || paint()[3] !== "none") log("snap:fail the collapsed tier still has button chrome");
      await __snapMove(tier);
      await wait(250);
      const hover = paint().join();
      if (paint()[1] === "rgba(0, 0, 0, 0)") log("snap:fail the hovered tier has no fill");
      await __snapMove(document.querySelector(".map-legend"));
      await __snapKey("Tab");
      tier.focus();
      await wait(250);
      if (!tier.matches(":focus-visible") || paint().join() !== hover) log("snap:fail the focused tier looks weaker than hover");
      tierButton().click();
      tierButton().blur();
      await wait(250);
      if (tierButton().getAttribute("aria-expanded") !== "true" || paint()[1] === "rgba(0, 0, 0, 0)") log("snap:fail the expanded tier is still quiet: aria-expanded=" + tierButton().getAttribute("aria-expanded") + ", paint=" + paint().join());
      const picked = document.querySelector('#map-sheet .sheet-tiers [aria-pressed="true"]');
      if (getComputedStyle(picked).backgroundColor === "rgba(0, 0, 0, 0)") log("snap:fail the pressed tier choice is still quiet");
      tierButton().click();
      sheet.querySelector(".sheet-details").click();
      const live = () => document.querySelector("#map-sheet .sheet");
      const ci = () => live().querySelector(".sheet-ci-chip, .sheet-ci-fail");
      const refresh = async (status) => {
        answer("map_state", { ...${JSON.stringify(mapState({ ci: brokenCi }))}, ci: { ...${JSON.stringify(brokenCi)}, status } });
        window.dispatchEvent(new Event("focus"));
        await wait(350);
        if (live().dataset.part !== "shell" || live().querySelector(".sheet-details").getAttribute("aria-expanded") !== "false") log("snap:fail a CI refresh changed the open sheet or Details");
      };
      await refresh("passed");
      if (ci()?.textContent !== "✓ CI passing" || ci().checkVisibility()) log("snap:fail a passing refresh did not move CI into Details");
      if (getComputedStyle(ci()).backgroundColor !== "rgba(0, 0, 0, 0)") log("snap:fail a passing CI chip is not quiet");
      await refresh("not-run");
      if (ci()?.textContent !== "CI failed" || !ci().checkVisibility()) log("snap:fail a failed refresh was hidden");
      const chip = getComputedStyle(ci());
      if (chip.color !== red || chip.backgroundColor === "rgba(0, 0, 0, 0)") log("snap:fail a failed CI chip is as quiet as a passing one: " + chip.color + " on " + chip.backgroundColor);
      await refresh("broken");
      if (!ci()?.checkVisibility() || !ci().textContent.includes("A law's test failed on main")) log("snap:fail a broken-law refresh was hidden");`,
    proof: `document.querySelector("#map .plate[data-id=shell]").click();
      await wait(300);
      const see = [...document.querySelectorAll("#map-sheet .sheet-law button")].find((b) => b.textContent === "See the proof");
      if (!see) return log("snap:fail no See the proof on a check-backed law");
      // A law on trust has Back a law instead (#398), never See the proof.
      if ([...document.querySelectorAll("#map-sheet .sheet-law button")].filter((b) => b.textContent === "See the proof").length !== 1) log("snap:fail See the proof is on a law no check backs");
      see.click();
      await wait(300);
      const code = document.querySelector("#map-drawer .drawer-code");
      if (!code || !code.textContent.includes("@law: wire-types-agree")) return log("snap:fail the proof drawer does not show the tag");
      const jumps = [...document.querySelectorAll("#map-drawer .drawer-jump")].map((b) => b.textContent);
      if (jumps.length) log("snap:fail the proof has jumps out of the page: " + jumps);
      const side = document.querySelector(".map-side");
      if (side.scrollWidth > side.clientWidth) log("snap:fail the side column scrolls sideways: " + side.scrollWidth + " > " + side.clientWidth);
      document.dispatchEvent(new KeyboardEvent("keydown", { code: "Escape", key: "Escape", bubbles: true }));
      await wait(100);
      if (document.querySelector("#map-drawer .drawer") || !document.querySelector("#map-sheet .sheet")) log("snap:fail the first Esc did not close the drawer alone");
      see.click();
      await wait(300);`,
    log: `document.querySelector("#map .plate[data-id=shell]").click();
      await wait(300);
      const drill = [...document.querySelectorAll("#map-sheet .sheet-ci-fail button")].find((b) => b.textContent === "Log");
      if (!drill) return log("snap:fail no broken-law Log");
      drill.click();
      await wait(300);
      if (!document.querySelector("#map-drawer .drawer-code")?.textContent.includes("wire_types_match")) return log("snap:fail the log tail is not shown");
      const jumps = [...document.querySelectorAll("#map-drawer .drawer-jump")].map((b) => b.textContent);
      if (jumps.join() !== "Open on GitHub") log("snap:fail the log's jumps are " + jumps);`,
  }[open];
  const f = mapOpened(`
      await wait(400);
      const marked = [...document.querySelectorAll("#map .plate .law-broken")].map((m) => m.closest(".plate").dataset.id);
      if (marked.join() !== "shell") log("snap:fail the broken-law mark is on " + marked);
      if (!document.querySelector("#map .session-badge.needs-you")) log("snap:fail no needs-you badge beside the mark");
      const red = getComputedStyle(document.querySelector("#map .plate .law-broken")).backgroundColor;
      const orange = getComputedStyle(document.querySelector("#map .session-badge.needs-you")).color;
      if (red === orange) log("snap:fail the broken mark and Needs you are one colour");
      ${opened}
      log("broken " + marked.join());`, {
    map_state: mapState({ ci: brokenCi }),
    map_place: busyPlace(),
    map_proof: [{ file: "workbench/tests/wire.rs", line: 11, test: "studio_workbench::wire::the_wire_types_the_server_sends_match_the_types_the_page_reads_for_every_command", first: 11, snippet: "// @law: wire-types-agree\n#[test]\nfn wire_types_match() {\n    studio_test_support::assert_wire_types_agree();\n}" }],
  });
  return { ...f, sessions, selected: { session: sessions[6], agent: null }, ...(open === "sheet" ? { contrast: true, realPointer: true, realKeys: true, motion: "reduce" as const } : {}) };
};

/** The map's read fails (spec #1035, "Errors and loading"): "The map could not be read." with Try again in the map's place, never "Reading the map…". */
export const mapUnread = (): Fixture =>
  mapOpened(`
    await wait(200);
    const line = document.querySelector("#map-body [role=alert]");
    if (!line?.textContent.startsWith("The map could not be read.")) return log("snap:fail no failed-read line: " + document.getElementById("map-body").textContent);
    if (document.getElementById("map-body").textContent.includes("Reading the map")) log("snap:fail the loading line stays beside the error");
    if (![...line.querySelectorAll("button")].some((b) => b.textContent === "Try again")) log("snap:fail the failed read has no Try again");
    log("map unread ok");`, {
    map_state: { __throw: "the server is down" } as never,
    snapDone: "map unread ok",
  });
// The busy map with a session selected by a press, as the shell answers it.
// The map as the page's base (#386), each drawn at 1900x1180 and, as `…Narrow`, at 1000x800, to review beside the prototype's scenes `bare`,
// `zero`, `nomap`, `fresh` and `narrow`. Each script fails when a colour other than Needs you orange or failure red shows, or when a layer
// covers a map that is present (`panelChecks`), and checks Treatment C's frame: a 34 px top bar, the list at 252 px (its strip below 1007 px)
// on the darkest tone, the map on `--bg` with a rounded corner, no border line between them, and no Home, centre column or unseen chip.
const baseProjects = [{ path: "/w/plotkeeper", gone: false, temporary: false }, { path: "/w/falinks", gone: false, temporary: false }, { path: "/w/timburr", gone: false, temporary: false }];
const baseChecks = `${panelChecks}
      const frame = (when) => {
        const bar = document.querySelector(".top").getBoundingClientRect();
        if (Math.round(bar.height) !== 34) log("snap:fail the top bar is " + bar.height + " px tall " + when);
        const list = document.querySelector(".list").getBoundingClientRect();
        if (Math.round(list.width) !== (narrow ? 56 : 252)) log("snap:fail the list is " + list.width + " px wide " + when);
        const map = document.getElementById("map");
        const look = getComputedStyle(map);
        if (map.hidden || look.display === "none") return log("snap:fail the map is not the page's base " + when);
        if (Math.abs(map.getBoundingClientRect().right - list.left) > 1) log("snap:fail the map does not meet the list " + when);
        const tone = (token) => { probe.style.color = "var(" + token + ")"; document.body.append(probe); const c = getComputedStyle(probe).color; probe.remove(); return c; };
        const probe = document.createElement("i");
        if (look.backgroundColor !== tone("--bg")) log("snap:fail the map is not on --bg: " + look.backgroundColor);
        if (parseFloat(look.borderTopLeftRadius) <= 0) log("snap:fail the map has no rounded corner");
        if (getComputedStyle(document.body).backgroundColor !== tone("--chrome")) log("snap:fail the frame is not on --chrome");
        for (const node of [map, document.querySelector(".list"), document.querySelector(".top")]) {
          const s = getComputedStyle(node);
          if (["Top", "Right", "Bottom", "Left"].some((side) => parseFloat(s["border" + side + "Width"]) > 0)) log("snap:fail a border line on " + node.className);
        }
        for (const gone of ["#centre", "#column", "#unseen", "#session-header", "#spine", "#map-project", ".pane.home"]) if (document.querySelector(gone)) log("snap:fail " + gone + " is still on the page");
      };`;
export const mapBaseOf = (check: string, extra: Fixture = {}): Fixture => ({
  ...base,
  sessions: busySessions(),
  selected: null,
  projects: baseProjects,
  map_state: mapState({ fog: { understanding: "thin" } }),
  map_place: busyPlace(),
  ...extra,
  snapScript: `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    await wait(500);
    ${baseChecks}
    ${check}`,
  snapDone: "base ok",
});
/** The bare map with the list: the page opens on the last viewed project's map, its name in the top bar, its header marked; Esc does nothing. */
export const mapBase = (): Fixture =>
  mapBaseOf(`
      if (document.getElementById("bar-project").textContent !== "plotkeeper") log("snap:fail the top bar names " + document.getElementById("bar-project").textContent);
      if (!document.querySelector("#map .map-canvas")) return log("snap:fail the page did not open on a map");
      if (!narrow && !document.querySelector('#groups .project-head.current[data-project="/w/plotkeeper"]')) log("snap:fail the shown project's header is not marked");
      frame("on the bare map");
      checkColours("on the bare map");
      checkHit("on the bare map");
      await esc();
      if (!document.querySelector("#map .map-canvas") || panelOpen()) log("snap:fail Esc on the bare map changed the page");
      log("base ok");`);
/**
 * A project with no sessions keeps its header, with the quiet dot drawn as the map's mist; its hover names what lit it. A click on the header
 * shows that project's map.
 */
export const mapHeaderDot = (): Fixture =>
  mapBaseOf(`
      const head = document.querySelector('#groups .project-head[data-project="/w/falinks"]');
      if (!head) return log("snap:fail falinks has no header");
      const dot = head.querySelector(".project-dot");
      if (!narrow) {
        if (!dot) return log("snap:fail falinks's header has no dot");
        const words = document.getElementById(dot.getAttribute("data-hint"))?.textContent;
        if (words !== "A test that backs a law failed on main\\nA PR brief is waiting" || dot.getAttribute("aria-label") !== words || dot.hasAttribute("title")) log("snap:fail the dot's hint says " + JSON.stringify(words));
        if (dot.textContent !== "") log("snap:fail the dot carries text, a count?");
        if (document.querySelector('#groups .project-head[data-project="/w/plotkeeper"] .project-dot')) log("snap:fail an unmarked project has a dot");
      }
      frame("with the dot");
      checkColours("with the dot");
      head.querySelector(".project-toggle").click();
      await wait(400);
      if (document.getElementById("bar-project").textContent !== "falinks") log("snap:fail the header's click did not show falinks's map");
      if (!head.isConnected ? !document.querySelector('#groups .project-head.current[data-project="/w/falinks"]') : !head.classList.contains("current")) log("snap:fail falinks's header is not marked after the switch");
      frame("after the switch");
      checkColours("after the switch");
      checkHit("after the switch");
      log("base ok");`, {
    // falinks is misted too, and mist never lights the dot (#1376): the server sends only a broken law and a waiting brief.
    map_marks: [{ project: "/w/falinks", why: ["broken", "brief"] }],
    map_state: { __by: "project", values: { "/w/plotkeeper": mapState(), "/w/falinks": mapState({ project: "/w/falinks", fog: { understanding: "thick" } }) } },
  });
/** A fresh install: no project, so the map's place holds one calm line and the install docs, and nothing covers the page. */
export const mapFresh = (): Fixture =>
  mapBaseOf(`
      const fresh = document.querySelector("#map .map-empty.map-fresh");
      if (!fresh) return log("snap:fail no fresh-install line: " + document.getElementById("map-body").textContent);
      if (fresh.querySelector(".map-empty-title").textContent !== "Run your agent in a repository; it appears here") log("snap:fail the fresh line says " + fresh.textContent);
      // The teaching sentence (#526) sits under the title, whatever the Explanations switch says.
      if (fresh.querySelector(".map-empty-title + .empty")?.textContent !== "plotkeeper follows each agent session and maps what it changes. Folders under /tmp aren't projects") log("snap:fail no teaching sentence under the fresh line: " + fresh.textContent);
      const link = fresh.querySelector("a.map-install");
      if (!link || !link.href.includes("plugin.md")) log("snap:fail no link to the install docs");
      if (document.getElementById("bar-project").textContent !== "plotkeeper") log("snap:fail the top bar names a project");
      frame("on a fresh install");
      checkColours("on a fresh install");
      log("base ok");`, { sessions: [], projects: [] });

const draftTimeHint = "Uses your Claude subscription · about 10–40 s";

/**
 * A git repository without a map opens on the free scan (#753, ticket #760): its parts as grey plates, each with its folder and file count, no
 * fog, badges or footprints, the computed import links as lines, the languages line, Draft the map with its time hint, and the copy-prompt that
 * carries the skeleton. Nothing on it is a colour, and one lead line follows the title.
 */
export const mapScan = (): Fixture =>
  mapBaseOf(`
      const screen = document.querySelector("#map .map-scan");
      if (!screen) return log("snap:fail no scan screen: " + document.getElementById("map-body").textContent);
      if (document.querySelector("#map .map-empty")) log("snap:fail the empty screen shows beside the scan");
      const plates = [...screen.querySelectorAll(".plate")];
      if (plates.length !== 3 || plates.some((p) => !p.classList.contains("draft"))) log("snap:fail the scan's plates: " + plates.map((p) => p.className).join(" | "));
      const lib = screen.querySelector(".plate[data-id=lib]");
      if (lib?.querySelector(".plate-name")?.textContent !== "Lib" || lib.querySelector(".plate-caption")?.textContent !== "src/lib/ · 30 files") log("snap:fail lib's plate says " + lib?.textContent);
      if (screen.querySelector(".plate[data-id=cli] .plate-caption")?.textContent !== "src/cli/ · 1 file") log("snap:fail one file is not said so");
      if (screen.querySelector(".plate-fog, .plate-marks, .plate-chips, .session-badge, .plate.fog-thin, .plate.fog-thick, .plate.foot-firm, .plate.foot-faint")) log("snap:fail a scan plate has fog, a badge or a footprint");
      const lines = [...screen.querySelectorAll(".map-links line.link")].map((l) => l.dataset.link);
      if (JSON.stringify(lines) !== JSON.stringify(["app-lib", "cli-lib"])) log("snap:fail the scan's lines: " + JSON.stringify(lines));
      for (const line of screen.querySelectorAll(".map-links line.link")) if (!(Number(line.getAttribute("x1")) > 0)) log("snap:fail a line is not placed: " + line.outerHTML);
      // The plates fit the canvas: none is cut by its edge.
      const area = screen.querySelector(".map-canvas").getBoundingClientRect();
      for (const plate of plates) {
        const box = plate.getBoundingClientRect();
        if (box.left < area.left - 1 || box.right > area.right + 1 || box.top < area.top - 1 || box.bottom > area.bottom + 1) log("snap:fail " + plate.dataset.id + "'s plate is cut by the canvas's edge");
      }
      const languages = screen.querySelector(".map-scan-languages")?.textContent;
      if (languages !== "Ruby: parts only, no links yet.") log("snap:fail the languages line says " + languages);
      const lead = screen.querySelector(".map-empty-title + .empty")?.textContent;
      if (lead !== "3 parts found") log("snap:fail the lead line says " + JSON.stringify(lead));
      const draft = [...screen.querySelectorAll("button")].find((b) => b.textContent === "Build my map");
      if (!draft || draft.getAttribute("aria-disabled") === "true") return log("snap:fail Build my map is missing or muted with claude found");
      if (/little use of the Map view/i.test(screen.textContent)) log("snap:fail the scan discourages using the Map view");
      if (/\\blaws?\\b/i.test(screen.querySelector(".map-draft").textContent.split("\\n\\n")[0])) log("snap:fail the prompt asks for laws");
      const usage = screen.querySelector(".map-scan-time");
      const time = usage?.checkVisibility() ? usage.textContent : "";
      if (time !== ${JSON.stringify(draftTimeHint)}) log("snap:fail the time hint says " + JSON.stringify(time));
      const tip = document.getElementById(draft.getAttribute("aria-describedby"));
      if (!tip?.textContent.includes("about 2–4% of the 5-hour window")) log("snap:fail no subscription share on the button");
      if (screen.textContent.includes("$")) log("snap:fail the scan screen shows a dollar figure");
      const prompt = screen.querySelector(".map-draft");
      if (!prompt?.textContent.includes('"src/lib/"') || !prompt.textContent.includes("npx plotkeeper map check")) log("snap:fail the copy-prompt lacks the skeleton or the check: " + prompt?.textContent);
      if (draft.compareDocumentPosition(prompt) & Node.DOCUMENT_POSITION_PRECEDING) log("snap:fail the copy-prompt leads while claude is found");
      const copy = screen.querySelector(".copy-icon");
      if (copy?.getAttribute("aria-label") !== "Copy the prompt") return log("snap:fail the copy-prompt has no copy icon");
      Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (words) => void (window.__copied = words) } });
      copy.click();
      await wait(150);
      if (window.__copied !== prompt.textContent) log("snap:fail the clipboard holds " + JSON.stringify(window.__copied) + ", not the prompt");
      // The card sits above the plates, centred, the drawers closed until pressed.
      const card = screen.querySelector(".map-scan-card");
      const box = card?.getBoundingClientRect();
      if (!box || Math.abs((box.left + box.right) / 2 - (area.left + area.right) / 2) > 2) log("snap:fail the card is not centred on the canvas");
      if (box.top < area.top || plates.some(plate => plate.getBoundingClientRect().top < box.bottom)) log("snap:fail a plate sits under the scan bar");
      if (screen.querySelector(".map-scan-drawer:popover-open")) log("snap:fail a drawer is open before any press");
      if (draft.compareDocumentPosition(card.querySelector(".map-scan-links")) & Node.DOCUMENT_POSITION_PRECEDING) log("snap:fail the drawers' openers come before Draft the map");
      frame("on the scan");
      checkColours("on the scan");
      // The Adjust drawer (#761): the copy left out.
      [...card.querySelectorAll(".map-scan-links button")].find((b) => b.textContent === "Adjust parts (optional)")?.click();
      await wait(100);
      const adjust = screen.querySelector(".map-scan-drawer:popover-open");
      if (!adjust) return log("snap:fail Adjust parts opens no drawer");
      const gone = [...adjust.querySelectorAll(".map-scan-chip.out code")].map((c) => c.textContent);
      if (JSON.stringify(gone) !== JSON.stringify(["vendor"])) log("snap:fail the left-out chips: " + JSON.stringify(gone));
      frame("with the Adjust drawer open");
      checkColours("with the Adjust drawer open");
      log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf({ placements: [], ignore_candidates: [{ path: "vendor/", ticked: true }], estimate: { text: "about 2–4% of the 5-hour window, under 1% of the week", measured: "2026-12-01" } }) });
/** A large build warns even without a five-hour window. */
export const mapScanCost = (api = false): Fixture => {
  const estimate = api ? { text: "$0.64–$4.00", api: true, measured: null }
    : { text: "about 1% of the week", measured: "2026-12-01" };
  const expected = api ? "about $0.64–$4.00 · Large build · about 1–2 min"
    : "Uses your Claude subscription · about 1–2 min Large build: may use a large share of your plan's limit";
  const map = JSON.parse(mapScanOf().map);
  const files = { ...mapScanOf().files };
  for (let i = map.parts.length; i < 16; i++) {
    const id = `module-${i}`;
    map.parts.push({ ...map.parts[0], id, name: `Module ${i}`, paths: [`src/${id}/`] });
    files[id] = 3;
  }
  return mapBaseOf(`
      const screen = document.querySelector("#map .map-scan");
      const lines = [...(screen?.querySelectorAll(".map-scan-draft .map-scan-time") ?? [])].filter(node => node.checkVisibility()).map((node) => node.textContent);
      if (JSON.stringify(lines) !== JSON.stringify([${JSON.stringify(expected)}])) return log("snap:fail the card's lines: " + JSON.stringify(lines));
      frame("with Draft the map's estimate");
      checkColours("with Draft the map's estimate");
      log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf({ placements: [], map: JSON.stringify(map), files, estimate }) });
};
// The base scan with App merged into Lib: Lib holds both folders, and Cli's line to Lib is the one left.
const mergedScan = (() => {
  const map = JSON.parse(mapScanOf().map);
  const lib = map.parts.find((part: { id: string }) => part.id === "lib");
  lib.paths.push("src/app/");
  map.parts = map.parts.filter((part: { id: string }) => part.id !== "app");
  map.links = map.links.filter((link: { from: string }) => link.from !== "app");
  return JSON.stringify(map);
})();
/** #1277: only the stub server (here in sessionStorage) keeps the choices across a real page reload. */
export const mapScanReload = (): Fixture => ({
  ...mapBaseOf("", { map_state: mapState({ status: "none", source: null, from: null }) }),
  budget: 10000,
  snapSetup: `
    const read = window.fetch;
    const saved = JSON.parse(sessionStorage.choices ?? "null");
    let interrupted = !!saved;
    if (saved) fixture.map_scan.choices = saved;
    window.fetch = async (url, init) => {
      if (url === "/api/map_scan_save") sessionStorage.choices = JSON.stringify(JSON.parse(init.body).choices);
      if (url === "/api/map_scan_edit") {
        const { edit } = JSON.parse(init.body);
        if (edit.kind === "split" && edit.part === "gone") return { ok: false, json: async () => "no part gone" };
        if (edit.kind === "merge" && interrupted) {
          interrupted = false;
          throw new TypeError("Failed to fetch");
        }
        if (edit.kind === "merge") return { ok: true, json: async () => ({ ...fixture.map_scan, map: ${JSON.stringify(mergedScan)} }) };
        if (edit.kind === "home" && edit.part === "lib") window.placed = edit.files;
      }
      return read(url, init);
    };`,
  snapScript: `
    const screen = document.querySelector("#map .map-scan");
    const pick = screen.querySelector("[data-key='scan placed tests/'] select");
    const app = screen.querySelector(".plate[data-id=app] .plate-open");
    const copy = screen.querySelector("[data-key='scan placed reference-copy/'] select");
    if (!sessionStorage.reloaded) {
      copy.value = "off";
      copy.dispatchEvent(new Event("change"));
      await new Promise((done) => setTimeout(done, 100));
      pick.value = "lib";
      pick.dispatchEvent(new Event("change"));
      await new Promise((done) => setTimeout(done, 100));
      app.click();
      const menu = screen.querySelector(".map-scan-actions");
      menu.querySelector("select").value = "lib";
      menu.querySelector("form").requestSubmit();
      await new Promise((done) => setTimeout(done, 100));
      if (screen.querySelector(".plate[data-id=app]")) return log("snap:fail merge did not apply before reload");
      sessionStorage.reloaded = "yes";
      location.reload();
      return;
    }
    if (copy.value !== "off") return log("snap:fail copy placement lost on reload");
    if (pick.value !== "lib" || window.placed?.[0] !== "tests/app.test.ts") return log("snap:fail placement lost on reload");
    if (app || !screen.querySelector(".plate[data-id=lib]")) return log("snap:fail merge lost on reload");
    screen.querySelector("[data-key='scan placed line'] button").click();
    log("scan restored");`,
  snapDone: "scan restored",
});

/** A removed placement target and a stale split leave today's default and the still-valid merge. */
export const mapScanReloadChanged = (): Fixture => ({
  ...mapScanReload(),
  map_scan: mapScanOf({ choices: {
    placed: { "tests/": "gone", "reference-copy/": "off" },
    own: [{ kind: "split", part: "gone" }, { kind: "merge", part: "app", into: "lib" }],
  } }),
  snapScript: `
    const screen = document.querySelector("#map .map-scan");
    const pick = screen.querySelector("[data-key='scan placed tests/'] select");
    if (pick.value !== "new") return log("snap:fail stale placement did not revert to the fresh scan");
    const reason = screen.querySelector("[data-key='scan failed']")?.textContent;
    if (!reason?.includes("tests/") || /gone|draft/i.test(reason)) return log("snap:fail dropped choice says " + reason);
    const kept = JSON.parse(sessionStorage.choices ?? "null");
    if (kept?.placed["tests/"] || kept?.placed["reference-copy/"] !== "off" || kept.own.length !== 1 || kept.own[0].kind !== "merge" || screen.querySelector(".plate[data-id=app]")) return log("snap:fail wrong choices after replay: " + JSON.stringify(kept));
    screen.querySelector("[data-key='scan placed line'] button").click();
    log("scan restored");`,
});

/**
 * A scan with no part (#1403, "No part"): the bar names what it did not recognise and Build my map waits. One press sets those folders'
 * placement rows to Its own part and replays, no ignore before them (the stub refuses a file already left off, as the server does); with the
 * parts taken back Build my map waits again, and the parts made are still there after a reload.
 */
export const mapScanNoPart = (): Fixture => ({
  ...mapBaseOf("", {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_scan: mapScanOf({
      map: JSON.stringify({ version: 2, extractors: [], parts: [], actors: [], links: [], ignored: [], laws: [] }),
      files: {}, read_languages: [], unread_languages: [], ignore_candidates: [], loose_tests: [], splits: {},
      loose_files: ["README.md", "main.abc", "docs/guide.md", "lib/a.xyz", "lib/b.xyz"],
      unrecognised: [{ folder: "lib/", extension: "xyz", count: 2 }, { folder: "", extension: "abc", count: 1 }],
      placements: [
        { folder: "", files: ["README.md", "main.abc"], place: "off", reason: "Config files at the root", holds_parts: false, copy: false },
        { folder: "docs/", files: ["docs/guide.md"], place: "off", reason: "No code", holds_parts: false, copy: false },
        { folder: "lib/", files: ["lib/a.xyz", "lib/b.xyz"], place: "off", reason: "No code", holds_parts: false, copy: false },
      ],
    }),
  }),
  budget: 10000,
  snapSetup: `
    const read = window.fetch;
    const saved = JSON.parse(sessionStorage.choices ?? "null");
    if (saved) fixture.map_scan.choices = saved;
    window.__edits = [];
    window.fetch = async (url, init) => {
      if (url === "/api/map_scan_save") sessionStorage.choices = JSON.stringify(JSON.parse(init.body).choices);
      if (url !== "/api/map_scan_edit") return read(url, init);
      const { map, edit } = JSON.parse(init.body);
      const doc = JSON.parse(map);
      window.__edits.push(edit);
      if (edit.kind === "home") {
        const off = edit.files.find((file) => doc.ignored.some((path) => file.startsWith(path)));
        if (off) return { ok: false, json: async () => off + " is not a loose file" };
        const id = edit.files[0].includes("/") ? edit.files[0].split("/")[0] : "root";
        doc.parts.push({ id, name: id[0].toUpperCase() + id.slice(1), caption: "Not yet described", purpose: "Not yet described.", holds: [], tier: "core", paths: id === "root" ? edit.files : [id + "/"] });
      } else doc.ignored.push(...(edit.kind === "off-files" ? edit.files : [edit.folder]));
      const files = Object.fromEntries(doc.parts.map((part) => [part.id, 2]));
      return { ok: true, json: async () => ({ ...fixture.map_scan, map: JSON.stringify(doc), files }) };
    };`,
  snapScript: `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const button = (words) => [...screen.querySelectorAll(".map-scan-card button")].find((b) => b.textContent === words && b.checkVisibility());
    const press = () => button("Make parts from these folders");
    const seen = () => ({
      lead: screen.querySelector("[data-key='scan lead']").textContent,
      plates: [...screen.querySelectorAll(".plate")].map((plate) => plate.dataset.id),
      press: !!press(),
      muted: button("Build my map").getAttribute("aria-disabled") === "true",
      why: screen.querySelector(".map-scan-draft .map-scan-why")?.textContent ?? null,
    });
    const check = (when, want) => {
      if (JSON.stringify(seen()) !== JSON.stringify(want)) log("snap:fail " + when + ": " + JSON.stringify(seen()));
    };
    const none = { lead: "The scan found no code it recognises: lib/ holds 2 .xyz files and the root holds 1 .abc file", plates: [], press: true, muted: true, why: "No parts yet" };
    const made = { lead: "2 parts found", plates: ["root", "lib"], press: false, muted: false, why: null };
    const pick = (folder) => screen.querySelector("[data-key='scan placed " + folder + "'] select");
    const set = async (folder, choice) => {
      pick(folder).value = choice;
      pick(folder).dispatchEvent(new Event("change"));
      await wait(100);
    };
    if (sessionStorage.reloaded) {
      check("after a reload", made);
      if (["", "docs/", "lib/"].map((folder) => pick(folder).value).join() !== "new,off,new") log("snap:fail the placed rows after a reload");
      return log("parts kept");
    }
    check("before the press", none);
    const words = [...screen.querySelectorAll("[data-key='scan lead'] code")].map((code) => code.textContent);
    if (words.join() !== "lib/,.xyz,.abc" || screen.querySelector("[data-key='scan lead'] code:not([translate=no])")) log("snap:fail the folders and extensions are not in code: " + words);
    window.__edits.length = 0;
    press()?.click();
    await wait(200);
    check("after the press", made);
    const sent = window.__edits.map((edit) => [edit.kind, edit.folder ?? edit.files.length].join(" "));
    if (sent.join() !== "home 2,ignore-folder docs/,home 2") log("snap:fail the press replayed " + JSON.stringify(sent));
    if (!document.activeElement?.closest(".plate")) log("snap:fail focus left the page's new plates for " + document.activeElement?.outerHTML.slice(0, 80));
    await set("", "off");
    check("with one part taken back", { ...made, lead: "1 part found", plates: ["lib"] });
    await set("lib/", "off");
    check("with both taken back", none);
    press()?.click();
    await wait(200);
    check("after a second press", made);
    if (sessionStorage.choices !== JSON.stringify({ placed: { "": "new", "lib/": "new" }, own: [] })) log("snap:fail the choices saved: " + sessionStorage.choices);
    sessionStorage.reloaded = "yes";
    location.reload();`,
  snapDone: "parts kept",
});

/**
 * Merge into… on a scan's plate (#753, story 9; ticket #761): App's press opens its actions beside it, with the other parts to merge into and
 * Split by subfolders muted, as its folder has none. Merging it into Lib sends the held skeleton and the edit; the answer redraws the plates
 * and lines (Cli's line to Lib alone) while the card stays, the same node, and focus lands on Lib's plate.
 */
export const mapScanMerge = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const side = screen.querySelector(".map-scan-panel");
    window.__sent = [];
    const real = window.fetch;
    window.fetch = (url, init) => {
      if (String(url).endsWith("/map_scan_edit")) window.__sent.push(JSON.parse(init.body));
      return real(url, init);
    };
    const app = screen.querySelector(".plate[data-id=app] .plate-open");
    if (!app) return log("snap:fail App's plate has no button to press");
    app.click();
    await wait(100);
    const menu = screen.querySelector(".map-scan-actions");
    if (!menu?.matches(":popover-open")) return log("snap:fail App's press opens no actions");
    if (app.getAttribute("aria-expanded") !== "true") log("snap:fail App's plate does not say its actions are open");
    const [plateBox, menuBox] = [app.closest(".plate").getBoundingClientRect(), menu.getBoundingClientRect()];
    if (Math.abs(menuBox.top - plateBox.bottom) > 16 && Math.abs(plateBox.top - menuBox.bottom) > 16) log("snap:fail the actions are not beside App's plate: " + JSON.stringify([plateBox, menuBox]));
    // Placed by the badge list's rule (spec #1035): under the plate, their end edges together.
    if (Math.abs(menuBox.right - plateBox.right) > 1 || menuBox.top < plateBox.bottom) log("snap:fail App's actions are not under its plate, end to end: " + JSON.stringify([plateBox, menuBox]));
    const options = [...menu.querySelectorAll("select option")].map((o) => o.textContent);
    if (JSON.stringify(options) !== JSON.stringify(["Cli", "Lib"])) log("snap:fail Merge into offers " + JSON.stringify(options));
    const split = [...menu.querySelectorAll("button")].find((b) => b.textContent === "Split by subfolders");
    if (split?.getAttribute("aria-disabled") !== "true") log("snap:fail App's Split by subfolders is not muted, though its folder has no subfolders");
    split?.click();
    await wait(50);
    if (window.__sent.length) log("snap:fail a muted split was sent");
    frame("with App's actions open");
    // A manual camera separates placement from the following camera's refit.
    screen.querySelector(".map-canvas").dispatchEvent(new WheelEvent("wheel", { deltaY: 60, bubbles: true, cancelable: true }));
    const survivors = [...screen.querySelectorAll(".plate:not([data-id=app])")].map(node => [node.dataset.id, node.getBoundingClientRect()]);
    menu.querySelector("select").value = "lib";
    menu.querySelector("form").requestSubmit();
    await wait(300);
    const sent = window.__sent[0];
    if (sent?.edit?.kind !== "merge" || sent.edit.part !== "app" || sent.edit.into !== "lib" || sent.project !== "/w/plotkeeper" || !sent.map?.includes('"src/app/"')) log("snap:fail the merge sent " + JSON.stringify(sent));
    if (menu.matches(":popover-open")) log("snap:fail the actions stay open after Merge");
    const after = document.querySelector("#map .map-scan");
    if (after !== screen) log("snap:fail the scan screen was drawn anew");
    for (const [id, before] of survivors) {
      const now = after.querySelector('.plate[data-id="' + id + '"]')?.getBoundingClientRect();
      if (!now || ["x","y","width","height"].some(key => Math.abs(now[key] - before[key]) > 1)) log("snap:fail merge moved " + id);
    }
    if (after.querySelector(".map-scan-panel") !== side) log("snap:fail the panel was drawn anew, not kept open");
    const plates = [...after.querySelectorAll(".plate")].map((p) => p.dataset.id);
    if (JSON.stringify(plates) !== JSON.stringify(["cli", "lib"])) log("snap:fail the plates after the merge: " + JSON.stringify(plates));
    const lines = [...after.querySelectorAll(".map-links line.link")].map((l) => l.dataset.link);
    if (JSON.stringify(lines) !== JSON.stringify(["cli-lib"])) log("snap:fail the lines after the merge: " + JSON.stringify(lines));
    for (const line of after.querySelectorAll(".map-links line.link")) if (!(Number(line.getAttribute("x1")) > 0)) log("snap:fail a line is not placed: " + line.outerHTML);
    const lib = after.querySelector(".plate[data-id=lib]");
    if (lib?.querySelector(".plate-caption")?.textContent !== "src/lib/ +1 · 42 files") log("snap:fail Lib's plate says " + lib?.textContent);
    if (document.activeElement !== lib?.querySelector(".plate-open")) log("snap:fail focus is not on the part merged into, but on " + document.activeElement?.outerHTML.slice(0, 80));
    if (!side.querySelector(".map-draft")?.textContent.includes('"src/app/"') || side.querySelector(".map-scan-proposes")) log("snap:fail the copy-prompt lost the merged folder");
    if (side.querySelector("[data-key='scan lead']")?.textContent !== "2 parts found") log("snap:fail the scan bar does not count the two remaining parts");
    frame("after the merge");
    checkColours("after the merge");
    // Stop before any writer lands starts a fresh scan, closing the gap.
    const centres = () => [...document.querySelectorAll("#map-body .plate")].map(n => [n.dataset.id, n.style.left, n.style.top]).join();
    const merged = centres();
    document.querySelector(".map-scan-draft button").click();
    await wait(250);
    if (centres() !== merged) return log("snap:fail Draft closed the merge gap");
    const stop = [...document.querySelectorAll("#map-build button")].find(b => b.textContent === "Stop");
    if (!stop) return log("snap:fail no Stop after merge");
    stop.click();
    await wait(300);
    const scan = document.querySelector(".map-scan.scan-card");
    if (!scan || centres() === merged) return log("snap:fail Stop kept the draft's layout");
    const area = scan.querySelector(".map-canvas").getBoundingClientRect();
    const bounds = [...scan.querySelectorAll(".plate")].map(n => n.getBoundingClientRect());
    if (Math.abs(Math.min(...bounds.map(b => b.left)) + Math.max(...bounds.map(b => b.right)) - area.left - area.right) > 2)
      log("snap:fail Stop left the new scan at the old camera");
    log("base ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    // No loose files placed, so no edit is replayed before the merge: the stub answers every edit with the merged skeleton.
    map_scan: mapScanOf({ placements: [] }),
    map_draft_start: draftOf([], { map: mergedScan, groups: [group(["cli", "lib"], "writing")] }),
    map_scan_edit: mapScanOf({ map: mergedScan, files: { cli: 1, lib: 42 } }),
  });
/**
 * Placed for you (#1092, stories 4-13; ticket #1100): the scan placed every loose folder, so the card says "3 loose files placed for you (2 new
 * parts) · Review", and Review opens the Adjust drawer on a row a folder, each with its reason and a picker already on the scan's choice: Off
 * the map, Its own part or a part the scan proposed; a copy's, Keep or Off the map. A change replays the scan as it came, every placement in
 * order with the changed one, says "Your choice" in its row and recounts the card, the focus staying on the picker.
 */
export const mapScanPlaced = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const card = screen.querySelector(".map-scan-card");
    const line = () => card.querySelector("[data-key='scan placed line']")?.textContent;
    if (line() !== "3 loose files placed for you (2 new parts) · Review") log("snap:fail the card's line says " + JSON.stringify(line()));
    const review = [...card.querySelectorAll("[data-key='scan placed line'] button")].find((b) => b.textContent === "Review");
    if (!review) return log("snap:fail the card's line has no Review");
    review.click();
    await wait(100);
    const drawer = screen.querySelector(".map-scan-drawer:popover-open");
    if (!drawer) return log("snap:fail Review opens no drawer");
    const section = drawer.querySelector(".map-scan-sec[data-key='scan placed']");
    if (section?.querySelector(".map-scan-h")?.textContent !== "Placed for you") return log("snap:fail the drawer has no Placed for you list");
    const off = [...section.querySelectorAll(":scope > .map-scan-sub")].filter((each) => each.textContent === "Off the map: no part, and its changes don't show.");
    if (off.length !== 1) log("snap:fail the list says what Off the map means " + off.length + " times");
    const rows = () => [...section.querySelectorAll(".map-scan-row")].map((row) => [row.querySelector(".map-scan-name").textContent, row.querySelector(".map-scan-count").textContent, row.querySelector(".map-scan-placed-why").textContent, row.querySelector("select").value]);
    const placed = [["src", "2 files", "Code beside src's parts, so its own part", "new"], ["tests", "1 file", "Code no part holds, so its own part", "new"], ["reference-copy", "copy", "May be a copy: leave it out if it is", "keep"]];
    if (JSON.stringify(rows()) !== JSON.stringify(placed)) log("snap:fail the placed rows: " + JSON.stringify(rows()));
    const offered = (name) => [...section.querySelector("[data-key='scan placed " + name + "'] select").options].map((o) => o.textContent);
    if (JSON.stringify(offered("src/")) !== JSON.stringify(["Off the map", "Its own part", "Into App", "Into Cli", "Into Lib"])) log("snap:fail a row offers " + JSON.stringify(offered("src/")));
    if (JSON.stringify(offered("reference-copy/")) !== JSON.stringify(["Keep on the map", "Off the map"])) log("snap:fail the copy's row offers " + JSON.stringify(offered("reference-copy/")));
    for (const pick of drawer.querySelectorAll("select")) if (!pick.labels?.length) log("snap:fail a select has no label");
    frame("with the Placed for you list");
    checkColours("with the Placed for you list");
    window.__sent = [];
    const real = window.fetch;
    window.fetch = (url, init) => {
      if (String(url).endsWith("/map_scan_edit")) window.__sent.push(JSON.parse(init.body));
      return real(url, init);
    };
    const pick = section.querySelector("[data-key='scan placed tests/'] select");
    pick.focus();
    pick.value = "lib";
    pick.dispatchEvent(new Event("change"));
    await wait(500);
    const edits = window.__sent.map((call) => call.edit);
    const replayed = [{ kind: "home", files: ["src/index.ts", "src/main.ts"], part: null }, { kind: "home", files: ["tests/app.test.ts"], part: "lib" }];
    if (JSON.stringify(edits) !== JSON.stringify(replayed)) log("snap:fail the change replayed " + JSON.stringify(edits));
    if (window.__sent[0]?.map !== ${JSON.stringify(mapScanOf().map)}) log("snap:fail the replay did not start from the scan as it came");
    const after = drawer.querySelector(".map-scan-sec[data-key='scan placed'] [data-key='scan placed tests/']");
    if (after?.querySelector(".map-scan-placed-why")?.textContent !== "Your choice" || after.querySelector("select").value !== "lib") log("snap:fail the changed row says " + after?.textContent);
    if (line() !== "3 loose files placed for you (1 new part) · Review") log("snap:fail the card's line after the change says " + JSON.stringify(line()));
    if (document.activeElement !== after?.querySelector("select")) log("snap:fail focus left the changed picker for " + document.activeElement?.outerHTML.slice(0, 80));
    frame("after a row is changed");
    log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf() });
const runsRefused = "Background runs need Claude Code's OS sandbox, which native Windows does not have. Inside WSL2 they can run as on Linux.";
/** Either reason mutes Draft the map and puts the copy-prompt first. */
export const mapScanNoClaude = () => scanUnavailable("Needs the claude CLI, which is not on your PATH.");
export const mapScanRunsRefused = () => scanUnavailable(runsRefused);
/** With no part, Build my map gives that reason first, then why it could not run anyway. */
export const mapScanNoPartNoClaude = () => scanUnavailable("Needs the claude CLI, which is not on your PATH.", "No parts yet. Needs the claude CLI, which is not on your PATH.", {
  map: JSON.stringify({ version: 2, parts: [], actors: [], links: [], ignored: [], laws: [] }), files: {}, splits: {},
});
const scanUnavailable = (reason: string, shown = reason, scan: Partial<MapScan> = {}): Fixture =>
  mapOpened(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const draft = [...screen.querySelectorAll("button")].find((b) => b.textContent === "Build my map");
    if (draft?.getAttribute("aria-disabled") !== "true") return log("snap:fail Build my map is missing or not muted");
    const why = screen.querySelector(".map-scan-why")?.textContent ?? "";
    if (why !== ${JSON.stringify(shown)}) log("snap:fail the muted button gives no reason: " + JSON.stringify(why));
    const own = screen.querySelector(".map-scan-own");
    if (own?.textContent !== "Use your own agent" || !(draft.compareDocumentPosition(own) & Node.DOCUMENT_POSITION_PRECEDING)) log("snap:fail the copy-prompt's opener does not lead");
    log("copy-prompt leads");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf({ run_unavailable: reason, placements: [], ...scan }) });
/**
 * The layout follows the payload while the Map view stays open (#760): a repository with no map shows a quiet line while its scan runs, then the
 * scan screen; once a map appears (the user's agent wrote it into the checkout), the window's focus draws the map, and the scan is gone.
 */
export const mapScanSwitch = (): Fixture =>
  mapOpened(`
    const body = document.getElementById("map-body");
    if (!body.textContent.includes("Scanning")) log("snap:fail no line while the scan runs: " + body.textContent);
    if (body.querySelector(".map-scan")) log("snap:fail the scan screen shows before its scan");
    await wait(1500);
    if (!body.querySelector(".map-scan .plate.draft")) return log("snap:fail the scan did not draw once it came: " + body.textContent);
    if (!document.getElementById("map-legend").hidden) log("snap:fail the map's legend shows on the scan");
    const fetched = window.fetch;
    window.fetch = async (url, init) => {
      if (!String(url).endsWith("/api/map_state")) return fetched(url, init);
      return { ok: true, status: 200, json: async () => (${JSON.stringify(mapState({ from: "checkout" }))}) };
    };
    window.dispatchEvent(new Event("focus"));
    await wait(400);
    if (body.querySelector(".map-scan, .plate.draft")) log("snap:fail the scan stays once a map appears");
    if (!body.querySelector(".map-canvas .plate[data-id=shell]")) log("snap:fail the map that appeared is not drawn");
    if (document.getElementById("map-ref").textContent !== "Map not committed yet") log("snap:fail the head says " + document.getElementById("map-ref").textContent);
    log("switch ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: { __delay: 3500, value: mapScanOf() } as never, budget: 9000, snapDone: "switch ok" });
// The base scan with Lib split by its subfolders (spec #855): a zone, "Lib", of Lib (its own files), Core and Net, beside App and Cli at the
// top level. App's and Cli's links end in the zone, and the links between its parts are inside it. `zonedPart` is a skeleton part.
const zonedPart = (id: string, name: string, paths: string[], zone?: string) => ({ id, name, caption: "Not yet described", purpose: "Not yet described.", holds: [], tier: "interface", paths, ...(zone ? { zone } : {}) });
const zonedSkeleton = {
  version: 2,
  extractors: ["typescript-imports", "go-imports"],
  parts: [zonedPart("app", "App", ["src/app/"]), zonedPart("cli", "Cli", ["src/cli/"]), zonedPart("lib", "Lib", ["src/lib/index.ts"], "src-lib"), zonedPart("core", "Core", ["src/lib/core/"], "src-lib"), zonedPart("net", "Net", ["src/lib/net/"], "src-lib")],
  actors: [],
  links: [
    { id: "app-core", from: "app", to: "core", kind: "import" }, { id: "cli-net", from: "cli", to: "net", kind: "import" },
    { id: "lib-core", from: "lib", to: "core", kind: "import" }, { id: "net-core", from: "net", to: "core", kind: "import" },
  ],
  ignored: [],
  laws: [],
  zones: [{ id: "src-lib", name: "Lib", caption: "Not yet described", purpose: "Not yet described." }],
};
const zonedScan = (extra: Partial<MapScan> = {}) =>
  mapScanOf({ placements: [], map: JSON.stringify(zonedSkeleton), files: { app: 12, cli: 1, lib: 2, core: 18, net: 10 }, splits: { app: ["src/app/api/", "src/app/web/"], core: ["src/lib/core/disk/", "src/lib/core/mem/"] }, ...extra });
// Back to one part on the zone: Lib holds every path of the zone's parts, and the zone is gone.
const foldedScan = (() => {
  const { zones: _, ...map } = zonedSkeleton;
  const parts = [zonedPart("app", "App", ["src/app/"]), zonedPart("cli", "Cli", ["src/cli/"]), zonedPart("lib", "Lib", ["src/lib/index.ts", "src/lib/core/", "src/lib/net/"])];
  const links = [{ id: "app-lib", from: "app", to: "lib", kind: "import" }, { id: "cli-lib", from: "cli", to: "lib", kind: "import" }];
  return mapScanOf({ map: JSON.stringify({ ...map, parts, links }), files: { app: 12, cli: 1, lib: 30 }, splits: {} });
})();
/**
 * The scan screen with one zone (spec #855, "The scan screen"): the zone is an open frame, its name and part count on its header and its
 * parts' grey plates inside it, at the Map view's open-frame geometry, and the lines from App and Cli end at the frame, none drawn between
 * its own parts. Split's hint says it makes a zone on a top-level plate and adds parts on a zone's. The header's press opens Back to one
 * part beside it, which sends `fold` and puts the focus on the merged plate. Folding a zone keeps the per-part rate and shortens the estimate.
 */
export const mapScanZone = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen: " + document.getElementById("map-body").textContent);
    const hintText = (node) => document.getElementById(node?.getAttribute("interestfor") ?? node?.getAttribute("data-hint") ?? "")?.textContent;
    const time = () => screen.querySelector(".map-scan-draft .map-scan-time")?.textContent;
    if (time() !== "Uses your Claude Code login · about 2–5 min") log("snap:fail the five-part fallback hint says " + JSON.stringify(time()));
    const zoneFrame = screen.querySelector(".zone-frame[data-id='src-lib']");
    if (!zoneFrame) return log("snap:fail the zone is not drawn as a frame");
    const head = zoneFrame.querySelector(".zone-head .plate-open");
    if (head?.querySelector(".plate-name")?.textContent !== "Lib" || head.querySelector(".plate-count")?.textContent !== "3 parts") log("snap:fail the frame's header says " + head?.textContent);
    // Its parts are plates inside it, on its grid; App and Cli stand outside it.
    const box = (node) => node.getBoundingClientRect();
    const within = (inner, outer) => inner.left >= outer.left - 1 && inner.right <= outer.right + 1 && inner.top >= outer.top - 1 && inner.bottom <= outer.bottom + 1;
    const plates = Object.fromEntries([...screen.querySelectorAll(".plate")].map((p) => [p.dataset.id, p]));
    if (JSON.stringify(Object.keys(plates)) !== JSON.stringify(["app", "cli", "lib", "core", "net"])) log("snap:fail the plates: " + JSON.stringify(Object.keys(plates)));
    for (const id of ["lib", "core", "net"]) if (!plates[id] || !within(box(plates[id]), box(zoneFrame))) log("snap:fail " + id + "'s plate is not inside the zone's frame");
    for (const id of ["app", "cli"]) if (!plates[id] || within(box(plates[id]), box(zoneFrame))) log("snap:fail " + id + "'s plate is inside the zone's frame");
    if (!(box(plates.lib).bottom <= box(plates.net).top || box(plates.core).bottom <= box(plates.net).top)) log("snap:fail the zone's third part is not on a second row");
    if (!(box(head).bottom <= box(plates.lib).top)) log("snap:fail the header overlaps the zone's first part");
    if (parseFloat(plates.core.style.top) - parseFloat(plates.lib.style.top) !== 12) log("snap:fail scan zone lost its stagger");
    // The lines are rolled up to the frame: one from App and one from Cli, each ending at its rim, none between the zone's parts.
    const lines = [...screen.querySelectorAll(".map-links line.link")];
    if (JSON.stringify(lines.map((l) => l.dataset.link)) !== JSON.stringify(["app-core", "cli-net"])) log("snap:fail the scan's lines: " + JSON.stringify(lines.map((l) => l.dataset.link)));
    const world = screen.querySelector(".map-world");
    const [w, h] = [parseFloat(zoneFrame.style.width), parseFloat(zoneFrame.style.height)];
    const [cx, cy] = [parseFloat(zoneFrame.style.left), parseFloat(zoneFrame.style.top)];
    for (const line of lines) {
      const [x, y] = [Number(line.getAttribute("x2")), Number(line.getAttribute("y2"))];
      const onRim = (Math.abs(Math.abs(x - cx) - w / 2) < 1 && Math.abs(y - cy) <= h / 2 + 1) || (Math.abs(Math.abs(y - cy) - h / 2) < 1 && Math.abs(x - cx) <= w / 2 + 1);
      if (!onRim) log("snap:fail " + line.dataset.link + " does not end at the frame's rim: " + line.outerHTML);
    }
    // Everything is fitted to the canvas as it is drawn, with no wait for a frame, which snap's Chrome may draw late.
    if (!world.style.transform.includes("scale")) log("snap:fail the world is not fitted");
    const area = box(screen.querySelector(".map-canvas"));
    for (const node of [zoneFrame, ...Object.values(plates)]) if (!within(box(node), area)) log("snap:fail " + (node.dataset.id ?? "a node") + " is cut by the canvas's edge");
    frame("with a zone");
    checkColours("with a zone");
    // Split's hint: a top-level part makes a zone, a zone's part adds parts to it; the label stays.
    const actionsOf = async (id) => {
      plates[id].querySelector(".plate-open").click();
      await wait(100);
      return screen.querySelector(".map-scan-actions:popover-open");
    };
    let menu = await actionsOf("app");
    let split = [...(menu?.querySelectorAll("button") ?? [])].find((b) => b.dataset.key === "scan split app");
    if (split?.textContent !== "Split by subfolders") log("snap:fail App's Split is labelled " + split?.textContent);
    if (hintText(split) !== "Make a zone of src/app/api/ and src/app/web/") log("snap:fail App's Split hint says " + JSON.stringify(hintText(split)));
    menu?.hidePopover();
    menu = await actionsOf("core");
    split = [...(menu?.querySelectorAll("button") ?? [])].find((b) => b.dataset.key === "scan split core");
    if (split?.textContent !== "Split by subfolders") log("snap:fail Core's Split is labelled " + split?.textContent);
    if (hintText(split) !== "Make a part of each of src/lib/core/disk/ and src/lib/core/mem/") log("snap:fail Core's Split hint says " + JSON.stringify(hintText(split)));
    frame("with a zone's part's actions open");
    menu?.hidePopover();
    // The header's press opens Back to one part beside it.
    window.__sent = [];
    const real = window.fetch;
    window.fetch = (url, init) => {
      if (String(url).endsWith("/map_scan_edit")) window.__sent.push(JSON.parse(init.body));
      return real(url, init);
    };
    head.focus();
    head.click();
    await wait(100);
    menu = screen.querySelector(".map-scan-actions:popover-open");
    if (!menu) return log("snap:fail the header's press opens no actions");
    if (head.getAttribute("aria-expanded") !== "true") log("snap:fail the header does not say its actions are open");
    const [headBox, menuBox] = [box(head.closest(".zone-head")), box(menu)];
    if (Math.abs(menuBox.top - headBox.bottom) > 16 && Math.abs(headBox.top - menuBox.bottom) > 16) log("snap:fail the actions are not beside the header");
    const fold = menu.querySelector("button[data-key='scan fold src-lib']");
    if (fold?.textContent !== "Back to one part") return log("snap:fail the zone's actions hold " + menu.textContent);
    if (hintText(fold) !== "Merge its 3 parts into one") log("snap:fail Back to one part's hint says " + JSON.stringify(hintText(fold)));
    if (menu.querySelector("select") || [...menu.querySelectorAll("button")].some((b) => b.textContent === "Split by subfolders")) log("snap:fail the zone's actions offer a part's");
    const initialCamera = world.style.transform;
    frame("with the zone's actions open");
    fold.click();
    await wait(300);
    const sent = window.__sent[0];
    if (sent?.edit?.kind !== "fold" || sent.edit.zone !== "src-lib" || !sent.map?.includes('"src-lib"')) log("snap:fail Back to one part sent " + JSON.stringify(sent));
    if (menu.matches(":popover-open")) log("snap:fail the actions stay open after Back to one part");
    if (screen.querySelector(".zone-frame")) log("snap:fail the frame stays after Back to one part");
    for (const id of ["app", "cli", "lib"]) {
      const node = screen.querySelector('.plate[data-id="' + id + '"]');
      if (node.style.left !== plates[id].style.left || node.style.top !== plates[id].style.top) log("snap:fail fold moved " + id);
    }
    const bounds = [...screen.querySelectorAll(".plate")].map(box);
    if (screen.querySelector(".map-world").style.transform === initialCamera ||
        Math.abs(Math.min(...bounds.map(b => b.left)) + Math.max(...bounds.map(b => b.right)) - area.left - area.right) > 2)
      log("snap:fail following camera did not refit on fold");
    if (time() !== "Uses your Claude Code login · about 1–4 min") log("snap:fail the three-part fallback hint says " + JSON.stringify(time()));
    const lib = screen.querySelector(".plate[data-id=lib]");
    if (lib?.querySelector(".plate-caption")?.textContent !== "src/lib/index.ts +2 · 30 files") log("snap:fail Lib's plate says " + lib?.textContent);
    if (document.activeElement !== lib?.querySelector(".plate-open")) log("snap:fail focus is not on the merged plate, but on " + document.activeElement?.outerHTML.slice(0, 80));
    log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: zonedScan({ fallback: true, ms_per_part: 24000 }), map_scan_edit: { ...foldedScan, fallback: true, ms_per_part: 24000 } });
// Core merged into App out of the zone: Lib's zone keeps Lib and Net. Then Net merged into Cli leaves Lib alone, and the zone goes.
const zoneOfTwo = JSON.stringify({
  ...zonedSkeleton,
  parts: [zonedPart("app", "App", ["src/app/", "src/lib/core/"]), zonedPart("cli", "Cli", ["src/cli/"]), zonedPart("lib", "Lib", ["src/lib/index.ts"], "src-lib"), zonedPart("net", "Net", ["src/lib/net/"], "src-lib")],
  links: [{ id: "cli-net", from: "cli", to: "net", kind: "import" }, { id: "lib-app", from: "lib", to: "app", kind: "import" }, { id: "net-app", from: "net", to: "app", kind: "import" }],
});
const zoneGone = (() => {
  const { zones: _, ...map } = zonedSkeleton;
  const parts = [zonedPart("app", "App", ["src/app/", "src/lib/core/"]), zonedPart("cli", "Cli", ["src/cli/", "src/lib/net/"]), zonedPart("lib", "Lib", ["src/lib/index.ts"])];
  return JSON.stringify({ ...map, parts, links: [{ id: "cli-app", from: "cli", to: "app", kind: "import" }, { id: "lib-app", from: "lib", to: "app", kind: "import" }] });
})();
/**
 * The one-part rule on the scan screen (spec #855): an edit that leaves a zone with one part removes it, and the card says so in a polite
 * live region, "Lib had one part left, so it is no longer a zone.", until the next edit, whose answer clears it. `mapScanDissolvedNone`
 * is the line when no part is left.
 */
export const mapScanDissolved = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const card = screen.querySelector(".map-scan-card");
    const region = card.querySelector("[data-key='scan dissolved']");
    if (region?.getAttribute("aria-live") !== "polite" || region.textContent !== "") return log("snap:fail the card has no quiet polite region before an edit: " + region?.outerHTML);
    // Each canvas an edit draws is fitted in the task that draws it, before Chrome draws a frame: a fit on its first frame would close the
    // actions opened before it. Checked once the task's other microtasks have run, as no frame can come between them.
    const unfitted = [];
    new MutationObserver(() => queueMicrotask(() => {
      const world = screen.querySelector(".map-canvas .map-world");
      if (!world?.style.transform.includes("scale")) unfitted.push(world?.outerHTML.slice(0, 80));
    })).observe(screen, { childList: true });
    const merge = async (id, into) => {
      screen.querySelector(".plate[data-id=" + id + "] .plate-open").click();
      await wait(100);
      const menu = screen.querySelector(".map-scan-actions:popover-open");
      menu.querySelector("select").value = into;
      menu.querySelector("form").requestSubmit();
      await wait(300);
    };
    await merge("net", "cli");
    if (screen.querySelector(".zone-frame")) log("snap:fail the zone's frame stays once it has one part");
    const lines = [...region.querySelectorAll("p")].map((p) => p.textContent);
    if (JSON.stringify(lines) !== JSON.stringify(["Lib had one part left, so it is no longer a zone."])) log("snap:fail the card says " + JSON.stringify(region.textContent));
    if (card.querySelector("[data-key='scan dissolved']") !== region) log("snap:fail the live region was drawn anew, so it may not be read out");
    frame("with a zone dissolved");
    checkColours("with a zone dissolved");
    await merge("lib", "app");
    if (region.textContent !== "") log("snap:fail the next edit left the line: " + region.textContent);
    if (unfitted.length) log("snap:fail a canvas was drawn unfitted: " + JSON.stringify(unfitted));
    log("base ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_scan: zonedScan({ map: zoneOfTwo, files: { app: 30, cli: 1, lib: 2, net: 10 }, splits: {} }),
    // Each edit's answer by the skeleton it was sent: the first removes the zone, the next removes nothing.
    map_scan_edit: { __by: "map", values: { [zoneOfTwo]: mapScanOf({ map: zoneGone, dissolved: [{ name: "Lib", left: 1 }] }), [zoneGone]: mapScanOf({ map: zoneGone }) } } as never,
  });
// The zoned scan with a second zone, Vendor, of X and Y in vendor/, a folder that looks like a copy.
const vendorZoned = JSON.stringify({
  ...zonedSkeleton,
  parts: [...zonedSkeleton.parts, zonedPart("x", "X", ["vendor/x/"], "vendor"), zonedPart("y", "Y", ["vendor/y/"], "vendor")],
  zones: [...zonedSkeleton.zones, { id: "vendor", name: "Vendor", caption: "Not yet described", purpose: "Not yet described." }],
});
/**
 * The one-part rule when no part is left (spec #855): vendor/, which holds all of a zone's parts, looks like a copy, so the scan places it off
 * the map (#1092, story 8) and the zone goes, the card's line saying none was left, "Vendor had no parts left, so it is no longer a zone.",
 * not that one was. Keep in its Placed for you row replays the scan without it, bringing the zone back and clearing the line.
 */
export const mapScanDissolvedNone = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const card = screen.querySelector(".map-scan-card");
    const region = card.querySelector("[data-key='scan dissolved']");
    await wait(300);
    if (screen.querySelector(".zone-frame[data-id=vendor]")) log("snap:fail the zone's frame stays with no part in it");
    const lines = [...region.querySelectorAll("p")].map((p) => p.textContent);
    if (JSON.stringify(lines) !== JSON.stringify(["Vendor had no parts left, so it is no longer a zone."])) log("snap:fail the card says " + JSON.stringify(region.textContent));
    frame("with a zone left with no parts");
    const pick = card.querySelector("[data-key='scan placed vendor/'] select");
    if (JSON.stringify([...(pick?.options ?? [])].map((o) => o.textContent)) !== JSON.stringify(["Keep on the map", "Off the map"])) return log("snap:fail the copy's row offers " + pick?.textContent);
    pick.value = "keep";
    pick.dispatchEvent(new Event("change"));
    await wait(300);
    if (!screen.querySelector(".zone-frame[data-id=vendor]")) log("snap:fail the zone is not back once the copy is kept");
    if (region.textContent !== "") log("snap:fail the line stays once the copy is kept: " + region.textContent);
    if (card.querySelector("[data-key='scan placed vendor/'] .map-scan-placed-why")?.textContent !== "Your choice") log("snap:fail the kept copy's row does not say it is the person's choice");
    log("base ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_scan: zonedScan({ map: vendorZoned, files: { app: 12, cli: 1, lib: 2, core: 18, net: 10, x: 3, y: 2 }, ignore_candidates: [{ path: "vendor/", ticked: false }], placements: [{ folder: "vendor/", files: [], place: "off", reason: "Looks like a copy", holds_parts: false, copy: true }] }),
    map_scan_edit: { __by: "map", values: { [vendorZoned]: zonedScan({ map: JSON.stringify({ ...zonedSkeleton, ignored: ["vendor/"] }), ignore_candidates: [{ path: "vendor/", ticked: true }], dissolved: [{ name: "Vendor", left: 0 }] }) } } as never,
  });
// First map's Map draft (#753, stories 14-22; ticket #763) on the base scan's three parts. `written` is what the writers gave each part,
// `draftOf` a draft whose map shows the texts of `landed` (the parts whose writer answered) and `edits`, and `group` one writer group.
const written: Record<string, { name: string; caption: string; purpose: string }> = {
  app: { name: "App shell", caption: "Draws the window", purpose: "Draws the window and routes its keys to the commands." },
  cli: { name: "Command line", caption: "Parses the flags", purpose: "Parses the flags and starts the app with them." },
  lib: { name: "Store", caption: "Reads and writes the store", purpose: "Reads and writes the store on disk, one file a record." },
};
export const draftOf = (landed: string[], extra: Partial<MapDraft> = {}, edits: Record<string, Record<string, string>> = {}): MapDraft => {
  const map = JSON.parse(mapScanOf().map);
  for (const part of map.parts) Object.assign(part, landed.includes(part.id) ? written[part.id] : {}, edits[part.id] ?? {});
  return { map: JSON.stringify(map), groups: [], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/plotkeeper/system-map.json", ...extra };
};
export const group = (parts: string[], state: MapDraftState, why: string | null = null, redraft = false, undone = false) => ({ parts, zones: [], state, why, redraft, undone });
const verdict = (id: string, flag: MapReviewItem["verdict"] = "supported", why = "", cites: string[] = [], summary: string | null = null): MapReviewItem => ({ id: `part:${id}/purpose`, verdict: flag, why, summary, cites, flagged: flag !== "supported" });
const checked = { app: verdict("app"), lib: verdict("lib") };
const flagged = { ...checked, cli: verdict("cli", "overreach", "It parses the flags, but the app is started by src/app/main.ts, not here.", ["src/cli/args.ts:12-30", "src/app/main.ts:4-9"]) };
// The review screen: every reviewer answered, Cli's purpose flagged.
const reviewDraft = draftOf(["app", "cli", "lib"], { groups: [group(["app"], "done"), group(["cli"], "done"), group(["lib"], "done")], verdicts: flagged, ready: true });
// `answer` sets what a command answers from here on, past the fixture's own reply; `sent` holds each command the page sent, with its arguments.
// `hintText` is a button's hint.
export const draftHarness = `
    const hintText = (node) => document.getElementById(node?.getAttribute("interestfor") ?? node?.getAttribute("data-hint") ?? "")?.textContent;
    const sent = [];
    const answers = {};
    const answer = (command, reply) => void (answers[command] = reply);
    const real = window.fetch;
    window.fetch = async (url, init) => {
      const command = /\\/api\\/(\\w+)$/.exec(String(url))?.[1];
      sent.push([command, init?.body ? JSON.parse(init.body) : null]);
      // An answer \`{ refuse: why }\` is a refusal, as the server's \`Err\`.
      if (command in answers && answers[command]?.refuse) return { ok: false, status: 400, json: async () => answers[command].refuse };
      if (command in answers) return { ok: true, status: 200, json: async () => answers[command] };
      return real(url, init);
    };
    const sentOf = (command) => sent.filter(([c]) => c === command).map(([, args]) => args);
    const card = (id) => document.querySelector('#map .map-drafting-part[data-id="' + id + '"]');
    // A part opens on a press of its header, and its fields on a press of its Edit, as a person opens them; a part being written offers no Edit.
    const openCard = (id) => {
      const item = card(id)?.querySelector("details");
      if (item && !item.open) item.querySelector("summary").click();
    };
    const field = (id, name) => {
      openCard(id);
      if (!card(id)?.querySelector("[name]")) card(id)?.querySelector('[data-key="draft edit ' + id + '"], [data-key="draft fix ' + id + '"]')?.click();
      return card(id)?.querySelector('[name="' + name + '"]');
    };
    const tierOf = (id) => (openCard(id), card(id)?.querySelector('[aria-pressed="true"][data-tier]')?.dataset.tier);
    const plate = (id) => document.querySelector('#map .map-drafting .plate[data-id="' + id + '"]');
    // Waits until every transition under the node has ended, the camera's glide included, however slow the machine is.
    const settled = async (node) => {
      const running = () => node.getAnimations({ subtree: true }).filter((each) => each instanceof CSSTransition);
      for (let left = running(); left.length; left = running()) await Promise.allSettled(left.map((each) => each.finished));
    };
    const fixedPlates = () => {
      const boxes = [...document.querySelectorAll("#map-body .plate")].map(node => [node.dataset.id, node.getBoundingClientRect()]);
      if (!boxes.length) log("snap:fail no plates to track");
      return (when = "Ready") => {
        if (document.querySelectorAll("#map-body .plate").length !== boxes.length) log("snap:fail plate count changed at " + when);
        for (const [id, before] of boxes) {
          const after = document.querySelector('#map-body .plate[data-id="' + id + '"]')?.getBoundingClientRect();
          if (!after || ["x", "y", "width", "height"].some(key => Math.abs(before[key] - after[key]) > 1)) log("snap:fail " + id + " moved at " + when + " " + JSON.stringify([before, after]));
        }
      };
    };
    const button = (root, words) => [...(root?.querySelectorAll("button") ?? [])].find((b) => b.textContent === words);
    const land = async (draft) => {
      answer("map_draft", draft);
      __snapEmit("map-landed", "/w/plotkeeper");
      await wait(300);
    };`;
/**
 * The layout steps while the Map view stays open (#753, stories 14-18 and 21): Draft the map waits for a placed row's replay still on its way
 * and sends the skeleton it left; the scan gives way to the build, every plate being written. The plates then fill in as groups land
 * (`map-landed`), each the same node, "being checked" until its reviewer answers; a failed group says why and offers Retry of it alone. A
 * caption being typed keeps its words and its focus while another group lands, and is kept in the Map draft once committed, as is a tier.
 */
export const mapDraftSteps = (): Fixture =>
  mapOpened(`
    ${draftHarness}
    const body = document.getElementById("map-body");
    const scan = body.querySelector(".map-scan");
    if (!scan || scan.classList.contains("map-drafting")) return log("snap:fail the scan does not show first: " + body.textContent.replace(/\\s+/g, " ").slice(0, 200));
    // A placed row changed, its replay on its way when Build my map is pressed: the draft starts from the skeleton it leaves.
    const placed = scan.querySelector("[data-key='scan placed tests/'] select");
    placed.value = "off";
    placed.dispatchEvent(new Event("change"));
    button(scan, "Build my map").click();
    await wait(2000);
    const order = sent.map(([c]) => c).filter((c) => c === "map_scan_edit" || c === "map_draft_start");
    if (order.at(-1) !== "map_draft_start" || order.filter((c) => c === "map_scan_edit").length < 3) log("snap:fail Draft the map did not wait for the replay: " + JSON.stringify(order));
    const started = sentOf("map_draft_start")[0];
    if (started?.project !== "/w/plotkeeper" || !JSON.parse(started.skeleton ?? "{}").ignored?.includes("reference-copy/")) log("snap:fail Draft the map sent " + JSON.stringify(started));
    for (const node of body.querySelectorAll(".map-world .plate")) {
      if (String(started.layout?.positions[node.dataset.id]) !== [parseFloat(node.style.left), parseFloat(node.style.top)].join())
        log("snap:fail Build did not send " + node.dataset.id + " at its scan position");
    }
    // No writer has answered. Stop returns directly to the same scan, including the placement.
    const panel = body.querySelector(".map-drafting-panel");
    const stop = button(document.getElementById("map-build"), "Stop");
    if (!panel?.querySelector(".map-drafting-time")?.textContent.startsWith("Reading your code · ")) log("snap:fail wrong first stage");
    if (!stop?.checkVisibility() || button(panel, "Discard")) return log("snap:fail expected Stop in place of Discard");
    answer("map_draft_stop", null);
    stop.click();
    await wait(300);
    if (sentOf("map_draft_stop").length !== 1 || body.querySelector(".map-drafting") ||
        body.querySelector("[data-key='scan placed tests/'] select")?.value !== "off") return log("snap:fail Stop lost the scan choice");
    const fixed = fixedPlates();
    button(body, "Build my map").click();
    await wait(300);
    fixed("Draft");
    const counted = () => document.getElementById("build-count").textContent;
    if (counted() !== "Reading your code") log("snap:fail the strip before the first text says " + counted());
    const invitation = "You can explore the map while the rest is written and checked";
    let invited = 0;
    new MutationObserver(() => { if (document.getElementById("build-status").textContent === invitation) invited++; })
      .observe(document.getElementById("build-status"), { childList: true });
    const screen = body.querySelector(".map-scan.map-drafting");
    if (!screen) return log("snap:fail the Map draft does not show after Draft the map: " + body.textContent.replace(/\\s+/g, " ").slice(0, 200));
    if (body.querySelector(".map-scan-card, .map-scan-prompt")) log("snap:fail the scan's card stays on the Map draft");
    if (!document.getElementById("map-legend").hidden) log("snap:fail the map's legend shows on the Map draft");
    // A panel that starts to scroll as rows grow keeps its rows' width, whichever scrollbars the system draws.
    const side = screen.querySelector(".map-drafting-panel");
    const strip = document.getElementById("map-build");
    const details = button(strip, "Details");
    details.click();
    if (!side.checkVisibility() || !side.classList.contains("glass") || details.getAttribute("aria-expanded") !== "true" || !button(side, "Stop")?.checkVisibility()) log("snap:fail Details did not open the glass panel");
    fixed("Details");
    const rows = () => side.querySelector(".map-drafting-list").getBoundingClientRect().width;
    const roomy = rows();
    const tall = side.appendChild(document.createElement("div"));
    Object.assign(tall.style, { flex: "none", blockSize: "200vh" });
    if (side.scrollHeight <= side.clientHeight || rows() !== roomy) log("snap:fail the build panel's rows narrow when it starts to scroll: " + roomy + " to " + rows());
    tall.remove();
    const states = () => ["app", "cli", "lib"].map((id) => plate(id)?.querySelector(".plate-state")?.textContent ?? "none");
    if (JSON.stringify(states()) !== JSON.stringify(["Being written…", "Being written…", "Being written…"])) log("snap:fail the plates being written say " + JSON.stringify(states()));
    if (field("app", "name")) log("snap:fail a part being written can be edited");
    details.click();
    details.focus();
    fixed("closing Details");
    const appPlate = plate("app");
    // App's group lands, being checked; Lib's writer failed.
    await land(${JSON.stringify(draftOf(["app"], { groups: [group(["app"], "checking"), group(["cli"], "writing"), group(["lib"], "writer-failed", "The writer timed out after 10 minutes.")] }))});
    fixed("writer landing and failure");
    if (counted() !== "Explore now · 1 of 3 described" || invited !== 1) log("snap:fail the first text: " + counted() + ", invited " + invited);
    const chip = strip.querySelector(".build-attention");
    const notice = strip.querySelector('[aria-live="polite"]');
    if (side.checkVisibility() || notice?.textContent !== "1 needs you") log("snap:fail expected just one polite attention chip");
    const stalled = ${JSON.stringify(draftOf(["app", "cli"], { groups: [group(["app"], "done"), group(["cli"], "done"), group(["lib"], "writer-failed", "The writer timed out after 10 minutes.")], verdicts: { app: verdict("app"), cli: verdict("cli") } }))};
    const announcements = [];
    const observer = new MutationObserver(changes => announcements.push(...changes));
    if (notice) observer.observe(notice, { childList: true, characterData: true, subtree: true });
    await land(stalled);
    if (!side.checkVisibility() || document.activeElement !== details || chip.innerText !== "Waiting for you · 1 group failed" ||
        strip.querySelector("progress").checkVisibility() || strip.querySelector(".build-time").checkVisibility()) log("snap:fail stalled wording, auto-open or focus");
    fixed("auto-open");
    const retry = button(side, "Retry");
    retry.focus();
    await __snapKey("Escape");
    if (side.checkVisibility() || document.activeElement !== details || details.getAttribute("aria-expanded") !== "false") log("snap:fail Escape did not return to Details");
    await land(stalled);
    if (side.checkVisibility() || announcements.length) log("snap:fail dismissed problem reopened or repeated");
    if (strip.querySelector('[role="status"]').textContent !== "2 of 3 parts checked · 1 failed") log("snap:fail collapsed progress did not update");
    observer.disconnect();
    chip.click();
    if (document.activeElement !== button(side, "Retry")) log("snap:fail chip did not take me to Retry");
    await land(${JSON.stringify(draftOf(["app"], { groups: [group(["app"], "checking"), group(["cli"], "writing"), group(["lib"], "writer-failed", "The writer timed out after 10 minutes.")] }))});
    fixed("reopening the panel");
    if (!screen.querySelector(".map-drafting-time")?.textContent.startsWith("Writing · ")) log("snap:fail first words did not change the stage");
    if (plate("app") !== appPlate) log("snap:fail App's plate was drawn anew, not patched");
    if (plate("app")?.querySelector(".plate-name")?.textContent !== "App shell" || plate("app")?.querySelector(".plate-caption")?.textContent !== "Draws the window") log("snap:fail App's plate says " + plate("app")?.textContent);
    if (JSON.stringify(states()) !== JSON.stringify(["Being checked", "Being written…", "Writing failed"])) log("snap:fail the plates say " + JSON.stringify(states()));
    if (field("app", "name")?.value !== "App shell" || field("app", "name")?.readOnly) log("snap:fail App's landed name is not there to edit");
    const failed = document.querySelector("#map .map-drafting-failed");
    if (!failed?.textContent.includes("The writer timed out after 10 minutes.")) log("snap:fail the failed group does not say why: " + failed?.textContent);
    answer("map_draft_retry", ${JSON.stringify(draftOf(["app"], { groups: [group(["app"], "checking"), group(["cli"], "writing"), group(["lib"], "writing")] }))});
    button(failed, "Retry")?.click();
    await wait(300);
    if (JSON.stringify(sentOf("map_draft_retry")) !== JSON.stringify([{ project: "/w/plotkeeper", group: 2 }])) log("snap:fail Retry sent " + JSON.stringify(sentOf("map_draft_retry")));
    fixed("Retry");
    if (counted() !== "Explore now · 1 of 3 described" || invited !== 1) log("snap:fail a retry: " + counted() + ", invited " + invited);
    document.querySelector(".map-head").style.paddingBottom = "72px";
    await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
    fixed("head growth");
    // A caption being typed in App's card while Cli's group lands keeps its words and its focus.
    if (field("app", "purpose")?.maxLength !== 240) log("snap:fail the purpose allows more than 240 characters");
    const caption = field("app", "caption");
    caption.focus();
    caption.value = "Draws the whole window";
    await land(${JSON.stringify(draftOf(["app", "cli"], { groups: [group(["app"], "done"), group(["cli"], "checking"), group(["lib"], "writing")], verdicts: { app: verdict("app") } }))});
    fixed("next writer landing");
    if (document.activeElement !== caption || !caption.isConnected) log("snap:fail the caption being typed lost its focus when a group landed");
    if (caption.value !== "Draws the whole window") log("snap:fail the caption being typed was replaced by " + JSON.stringify(caption.value));
    if (field("cli", "name")?.value !== "Command line") log("snap:fail Cli's landed name is not in its card");
    if (sentOf("map_draft_edit").length) log("snap:fail an edit was sent before it was committed");
    // Committed, it is kept in the Map draft: only the caption is sent.
    answer("map_draft_edit", ${JSON.stringify(draftOf(["app", "cli"], { groups: [group(["app"], "done"), group(["cli"], "checking"), group(["lib"], "writing")], verdicts: { app: verdict("app") } }, { app: { caption: "Draws the whole window" } }))});
    caption.dispatchEvent(new Event("change", { bubbles: true }));
    await wait(300);
    if (JSON.stringify(sentOf("map_draft_edit")) !== JSON.stringify([{ project: "/w/plotkeeper", part: "app", caption: "Draws the whole window" }])) log("snap:fail the caption's edit sent " + JSON.stringify(sentOf("map_draft_edit")));
    if (plate("app")?.querySelector(".plate-caption")?.textContent !== "Draws the whole window") log("snap:fail App's plate does not show the edited caption");
    if (tierOf("app") !== "interface") log("snap:fail App does not start as Interface: " + tierOf("app"));
    card("app").querySelector('[data-tier="core"]').click();
    await wait(300);
    if (JSON.stringify(sentOf("map_draft_edit")[1]) !== JSON.stringify({ project: "/w/plotkeeper", part: "app", tier: "core" })) log("snap:fail the tier's edit sent " + JSON.stringify(sentOf("map_draft_edit")[1]));
    answer("map_state", ${JSON.stringify({ ...savedCheckout, not_verified: { cli: flagged.cli.why } })});
    details.focus();
    await __snapKey("Enter");
    await __snapKey("Enter");
    if (!side.checkVisibility()) log("snap:fail keyboard Details did not reopen the panel");
    await land(${JSON.stringify({ ...reviewDraft, save: savedBuild.save, cost: { text: "$0.41", measured: null } })});
    fixed();
    if (document.activeElement !== body.querySelector(".map-canvas")) log("snap:fail Ready lost keyboard focus from Details");
    // #1475: Cli's row, opened last, is its sheet now, and the page opening it is no first interaction.
    if (!document.querySelector("#map-sheet .sheet[data-part=cli]")) log("snap:fail Ready did not open Cli's sheet");
    if (sentOf("stop_log").some(({ kind }) => kind === "map-first-interaction" || kind === "map-action")) log("snap:fail Ready counted its sheet as the person's action");
    const finished = document.getElementById("map-ready");
    if (side.isConnected || strip.checkVisibility() || !finished?.checkVisibility() || !/^Map ready · took [0-9]+ (s|min) · \\$0\\.41/.test(finished.innerText)) log("snap:fail missing Ready time or cost, or panel stayed open: " + finished?.innerText);
    button(finished, "×")?.click();
    if (finished?.checkVisibility()) log("snap:fail Ready stayed after dismissal");
    fixed("ready line dismissed");
    if (body.querySelector(".map-drafting") || !body.querySelector(".plate[data-id=cli]")?.textContent.includes("Not verified")) log("snap:fail a flag at Ready did not go live");
    if (!document.getElementById("map-drifted").hidden) log("snap:fail a fresh map looks drifted");
    body.querySelector(".plate[data-id=cli] .plate-open")?.click();
    await wait(100);
    const timings = sentOf("stop_log").filter((event) => Number.isInteger(event.ms));
    if (timings.map((event) => event.kind).join() !== "map-first-words,map-live-clickable,map-first-interaction") log("snap:fail build clocks " + JSON.stringify(timings));
    log("draft steps ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf({ choices: { placed: { "reference-copy/": "off" }, own: [] } }), map_scan_edit: { __delay: 300, value: mapScanOf({ map: JSON.stringify({ ...JSON.parse(mapScanOf().map), ignored: ["reference-copy/"] }), ignore_candidates: [{ path: "reference-copy/", ticked: true }, { path: "vendor/", ticked: true }] }) } as never, map_draft_start: draftOf([], { groups: [group(["app"], "writing"), group(["cli"], "writing"), group(["lib"], "writing")] }), realTime: true, realKeys: true, budget: 11000, snapDone: "draft steps ok" });
/** #1264: a quiet writer sends no event to rescue a failed first read after a reload. */
export const mapDraftReload = (): Fixture => ({
  ...mapDrafting(),
  // Deliberate gaps from a scan edit. Recomputing from the remaining parts would close them.
  map_draft: { ...mapDrafting().map_draft as MapDraft, ...draftOf(["app", "cli"], { groups: [group(["app"], "done"), group(["cli"], "done"), group(["lib"], "writer-failed", "Claude hit its usage or rate limit."), group(["cli"], "checking", null, true)], verdicts: { app: verdict("app"), cli: flagged.cli } }), layout: { positions: { app: at(-18, 438), cli: at(785, 94), lib: at(152, 150) }, inside: {} } },
  map_state: mapState({ status: "none", from: null, source: null, user: { positions: {}, tiers: {}, view: { x: 80, y: 130, scale: 0.75, mode: "yours" } } }),
  budget: 10000,
  snapSetup: `
    if (sessionStorage.reloaded === "slow") {
      // A group lands after the server took the first snapshot but before the page gets it.
      const read = window.fetch;
      window.fetch = async (url, init) => {
        if (url !== "/api/map_draft") return read(url, init);
        window.fetch = read;
        await Promise.resolve();
        window.__snapEmit("map-landed", "/w/plotkeeper");
        return { ok: true, json: async () => (${JSON.stringify(draftOf([], { groups: [group(["app", "cli", "lib"], "writing")] }))}) };
      };
    } else if (sessionStorage.reloaded) {
      const first = new Set(["/api/map_state", "/api/map_draft"]);
      const read = window.fetch;
      window.fetch = async (url, init) => {
        if (first.delete(url)) throw new TypeError("Failed to fetch");
        return read(url, init);
      };
    }`,
  snapScript: `
    const panel = document.querySelector("#map .map-drafting-panel");
    if (!panel) return log("snap:fail build missing " + (sessionStorage.reloaded ? "after reload" : "before reload") + " — " + document.getElementById("map-body").textContent.slice(0, 100));
    const app = document.querySelector(".map-canvas .plate[data-id=app]");
    if (!app || Math.abs(app.getBoundingClientRect().width / app.offsetWidth - 0.75) > 0.001) return log("snap:fail build lost the saved zoom");
    const spots = [...document.querySelectorAll(".map-canvas .plate")].map(n => [n.dataset.id, parseFloat(n.style.left), parseFloat(n.style.top)]);
    if (spots.join() !== "app,-18,438,cli,785,94,lib,152,150") log("snap:fail draft positions lost " + spots);
    if (sessionStorage.reloaded !== "slow") {
      if (!sessionStorage.reloaded) sessionStorage.said = [...document.querySelectorAll("#build-count, #build-short, .map-canvas .plate :is(.plate-state, .plate-caption), .map-drafting-purpose, .map-drafting-box.correcting")].map((node) => node.textContent).join("|");
      sessionStorage.reloaded = sessionStorage.reloaded ? "slow" : "failed";
      location.reload();
      return;
    }
    if (!panel.textContent.includes("rate limit")) return log("snap:fail lost the failed group");
    const said = [...document.querySelectorAll("#build-count, #build-short, .map-canvas .plate :is(.plate-state, .plate-caption), .map-drafting-purpose, .map-drafting-box.correcting")].map((node) => node.textContent).join("|");
    if (sessionStorage.said !== said || !said.includes("Being corrected")) log("snap:fail a reload changed the words: " + sessionStorage.said + " / " + said);
    log("build restored");`,
  snapDone: "build restored",
});

/** After a restart the paused build has lost its pass. */
export const mapBuildPaused = (): Fixture =>
  mapBaseOf(`
    const strip = document.getElementById("map-build");
    const resume = strip.querySelector("#build-resume");
    if (!resume?.checkVisibility() || resume.innerText !== "Resume 3 queued runs" ||
        !strip.innerText.includes("Claude hit its usage or rate limit") || strip.scrollWidth > strip.clientWidth)
      return log("snap:fail held build strip " + strip.innerText);
    if (document.querySelector("#map-body").innerText.includes("Being written")) log("snap:fail paused writer looks active");
    // #1474: a held part keeps an unchecked text's mark at the caption's size, and the person's own settles it.
    const word = (id) => document.querySelector('#map-body .plate[data-id="' + id + '"] .plate-state');
    const said = ["app", "cli", "lib"].map((id) => word(id)?.textContent + (word(id)?.classList.contains("unsettled") ? " (unsettled)" : ""));
    if (JSON.stringify(said) !== JSON.stringify(["Reviewed by you", "Paused (unsettled)", "Paused"])) log("snap:fail held plates say " + JSON.stringify(said));
    const size = (node) => getComputedStyle(node).fontSize;
    if (size(word("cli")) !== size(word("cli").parentElement.querySelector(".plate-caption"))) log("snap:fail a held unchecked word is not the caption's size");
    log("base ok");`, {
    map_state: mapState({ status: "none", source: null, from: null, runs: {
      paused: "Claude hit its usage or rate limit", queued: 3,
      runs: [{ id: "writer", kind: "first-map", state: "queued", held: true, at: 1, outcome: null, line: null, denials: [], prompt: null }],
    } }),
    map_draft: draftOf(["app", "cli"], { groups: [{ ...group(["app", "cli"], "checking"), run: "writer" }, { ...group(["lib"], "writing"), run: "writer" }], settled: ["app"] }),
    contrast: true,
  });

// Whether the strip's row is wider than the strip. It packs to its end, so it spills over its start, which `scrollWidth` leaves out.
const stripSpills = `const spills = (strip) => strip.scrollWidth > strip.clientWidth ||
      [...strip.children].some((node) => node.checkVisibility() && !node.classList.contains("visually-hidden") && node.getBoundingClientRect().left < strip.getBoundingClientRect().left - 1);`;
/**
 * Drafting (#753, stories 14-16): App's group in and checked, Cli's being checked, Lib's writer failed with why and Retry, Accept locked;
 * the progress line counts the parts.
 */
export const mapDrafting = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan.map-drafting");
    if (!screen) return log("snap:fail no Map draft: " + document.getElementById("map-body").textContent.replace(/\\s+/g, " ").slice(0, 200));
    const states = ["app", "cli", "lib"].map((id) => screen.querySelector('.plate[data-id="' + id + '"] .plate-state')?.textContent);
    if (JSON.stringify(states) !== JSON.stringify(["Checked", "Being checked", "Writing failed"])) log("snap:fail the plates say " + JSON.stringify(states));
    const progress = screen.querySelector(".map-drafting-progress")?.textContent;
    if (progress !== "1 of 3 parts checked · 1 being checked · 1 failed") log("snap:fail the progress line says " + JSON.stringify(progress));
    const strip = document.querySelector(".map-head #map-build");
    const buildPanel = screen.querySelector(".map-drafting-panel");
    if (!strip?.checkVisibility() || buildPanel?.checkVisibility()) return log("snap:fail expected a collapsed build in the head while another group runs");
    // A build already described when the page loads says the invitation once, then progress as it changes.
    if (strip.querySelector('[role="status"]')?.textContent !== "You can explore the map while the rest is written and checked") log("snap:fail no invitation to explore");
    const details = strip.querySelector('[aria-controls="map-drafting-panel"]');
    if (details?.getAttribute("aria-expanded") !== "false" || details.textContent !== "Details" || buildPanel.id !== details.getAttribute("aria-controls")) log("snap:fail no Details disclosure");
    const track = strip.querySelector("progress");
    if (document.getElementById(track?.getAttribute("interestfor") ?? track?.getAttribute("data-hint"))?.textContent !== "Double-checking") log("snap:fail no phase tooltip");
    const mapHead = strip.closest(".map-head");
    const otherControls = mapHead.clientWidth - strip.clientWidth;
    ${stripSpills}
    // Resize the head itself so the other controls still compete for room. #1474: each stage's words at each width; #1471: without the
    // attention chip the full words fit a narrower strip.
    const widths = (full, short, timed, chip) => {
      for (const [width, count, barShown, eta] of [[680, full, true, true], [440, chip ? short : full, true, false], [350, short, true, false], [290, short, false, false]]) {
        mapHead.style.width = (otherControls + width) + "px";
        const line = strip.innerText.replace(/\\s+/g, " ");
        const buttons = [...strip.querySelectorAll("button")].filter(b => b.checkVisibility());
        if (!line.includes(count) || line.includes("Ready") || strip.querySelector("progress")?.checkVisibility() !== barShown || (timed && line.includes("left") !== eta) ||
            buttons.map(b => b.innerText).join() !== (chip ? "1 needs you,Details,Stop" : "Details,Stop") || spills(strip) ||
            buttons.some(b => b.offsetTop !== buttons[0].offsetTop || b.scrollWidth > b.clientWidth) || strip.offsetHeight > buttons[0].offsetHeight + 2 ||
            mapHead.scrollWidth > mapHead.clientWidth || Math.abs(strip.clientWidth - width) > 1)
          log("snap:fail build strip at " + width + ": " + line + " " + [strip.scrollWidth,strip.clientWidth,strip.offsetHeight, mapHead.scrollWidth, mapHead.clientWidth, strip.querySelector("progress").checkVisibility()] + " " + JSON.stringify([...strip.children].filter(b => b.checkVisibility()).map(b => [b.id, b.offsetWidth, b.scrollWidth, b.clientWidth, b.offsetTop])));
      }
      mapHead.style.width = "";
    };
    widths("Explore now · checking in the background", "Checking", true, true);
    const drawn = window.fetch;
    for (const [draft, full, short, chip] of ${JSON.stringify(["writer-failed", "writing"].flatMap((lib) => [
      [draftOf([], { groups: [group(["app", "cli"], "writing"), group(["lib"], lib as MapDraftState)] }), "Reading your code", "Reading", lib === "writer-failed"],
      [draftOf(["app"], { groups: [group(["app"], "checking"), group(["cli"], "writing"), group(["lib"], lib as MapDraftState)] }), "Explore now · 1 of 3 described", "1/3", lib === "writer-failed"],
    ]).concat([[draftOf(["app", "cli", "lib"], { groups: [group(["app", "cli", "lib"], "checking")] }), "Explore now · checking in the background", "Checking", false]]))}) {
      window.fetch = async (url, init) => url === "/api/map_draft" ? { ok: true, status: 200, json: async () => draft } : drawn(url, init);
      __snapEmit("map-landed", "/w/plotkeeper");
      await wait(300);
      widths(full, short, false, chip);
    }
    window.fetch = drawn;
    __snapEmit("map-landed", "/w/plotkeeper");
    await wait(300);
    const failed = screen.querySelector(".map-drafting-failed");
    if (!failed?.textContent.includes("Store") && !failed?.textContent.includes("Lib")) log("snap:fail the failed group does not name its part: " + failed?.textContent);
    if (!failed?.textContent.includes("rate limit")) log("snap:fail the failed group does not say why");
    for (const pick of screen.querySelectorAll("input, textarea, select")) if (!pick.labels?.length) log("snap:fail a field has no label: " + pick.name);
    const meter = screen.querySelector(".map-drafting-meter");
    const time = meter?.querySelector(".map-drafting-time")?.textContent ?? "";
    if (!time.startsWith("Double-checking · about ")) log("snap:fail the stage and time left say " + JSON.stringify(time));
    const bar = meter?.querySelector("progress.map-drafting-bar");
    if (bar?.getAttribute("aria-label") !== "Map draft progress" || bar.max !== 100) log("snap:fail the bar is not a named progress bar out of 100");
    const barAt = bar?.value;
    await wait(800);
    if (!(bar && bar.value === barAt && bar.value > 0 && bar.value < 100)) log("snap:fail progress moved without a landing");
    frame("while drafting");
    checkColours("while drafting");
    log("base ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_draft: draftOf(["app", "cli"], { groups: [group(["app"], "done"), group(["cli"], "checking"), group(["lib"], "writer-failed", "Claude hit its usage or rate limit. Wait for the limit to reset, then Retry.")], verdicts: { app: verdict("app") } }),
    budget: 9000,
  });
/** A new user's head at 1440 wide (#1471): the not-recording line takes its room, and the strip beside it still says "Explore now" in full. */
export const mapDraftingNotice = (): Fixture =>
  mapBaseOf(`
    const [strip, notice] = ["map-build", "map-wiring"].map((id) => document.getElementById(id));
    const mapHead = strip.closest(".map-head");
    const said = strip.innerText.replace(/\\s+/g, " ");
    if (!notice.checkVisibility() || document.getElementById("build-attention").checkVisibility()) return log("snap:fail the head shows no notice, or a chip: " + mapHead.innerText);
    if (strip.clientWidth >= 520) log("snap:fail the notice leaves the strip " + strip.clientWidth + " px, too wide to try the words");
    if (!said.includes("Explore now · checking in the background") || !strip.querySelector("progress").checkVisibility()) log("snap:fail the strip beside the notice says " + said);
    ${stripSpills}
    const middle = (node) => { const at = node.getBoundingClientRect(); return (at.top + at.bottom) / 2; };
    if (spills(strip) || mapHead.scrollWidth > mapHead.clientWidth || Math.abs(middle(strip) - middle(notice)) > 4) log("snap:fail the strip wraps or overflows beside the notice: " + [spills(strip), ...[strip, notice].map(middle)]);
    log("base ok");`, {
    wired: { wired: false, blocked: null, agents: [] },
    map_state: mapState({ status: "none", source: null, from: null }),
    map_draft: draftOf(["app", "cli", "lib"], { groups: [group(["app", "cli", "lib"], "checking")] }),
  });
/** Rewrites count as Double-checking. */
export const mapDraftFlags = (): Fixture =>
  mapBaseOf(`
    const meter = document.querySelector("#map .map-drafting .map-drafting-meter");
    const time = meter?.querySelector(".map-drafting-time")?.textContent ?? "";
    if (!time.startsWith("Double-checking · ")) log("snap:fail the rewrite says " + JSON.stringify(time));
    const bar = meter?.querySelector("progress.map-drafting-bar");
    if (!(bar && bar.value > 0 && bar.value < 100)) log("snap:fail no progress before the rewrite");
    frame("in Double-checking");
    checkColours("in Double-checking");
    log("base ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_draft: draftOf(["app", "cli", "lib"], { groups: [group(["app"], "done"), group(["cli"], "done"), group(["lib"], "done"), group(["cli"], "writing", null, true)], verdicts: flagged }),
    budget: 9000,
  });
/**
 * The review screen (#753, stories 19 and 21) after the redraft round: Cli's purpose, still flagged, opens by itself with "Needs review", why
 * in a line and Edit before Keep this text, without locking Accept; a supported purpose has no box. Every part starts Interface, with a tier
 * picker in each part.
 */
export const mapDraftReview = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan.map-drafting");
    if (!screen) return log("snap:fail no Map draft: " + document.getElementById("map-body").textContent.replace(/\\s+/g, " ").slice(0, 200));
    document.getElementById("build-details").click();
    const item = (id) => screen.querySelector('.map-drafting-part[data-id="' + id + '"] details');
    const open = ["app", "cli", "lib"].map((id) => item(id)?.open);
    if (JSON.stringify(open) !== "[false,true,false]") log("snap:fail the part needing review does not open alone: " + JSON.stringify(open));
    if (!item("cli")?.querySelector("summary")?.textContent.includes("Needs review")) log("snap:fail Cli's header does not say it needs review");
    const box = item("cli")?.querySelector(".map-drafting-box.review");
    if (!box?.textContent.includes("Why: It parses the flags") || !box.querySelector(".map-drafting-why.clamp")) log("snap:fail Cli's box says " + box?.textContent);
    const choices = [...(box?.querySelectorAll(".map-drafting-choices button") ?? [])].map((b) => b.textContent);
    if (JSON.stringify(choices) !== JSON.stringify(["Edit", "Keep this text"])) log("snap:fail Cli's box offers " + JSON.stringify(choices));
    if (box?.querySelector(".map-drafting-again")) log("snap:fail Cli's first text says it is a rewrite");
    if (item("app")?.querySelector(".map-drafting-box")) log("snap:fail a supported purpose shows a box");
    if (!screen.querySelector('.plate[data-id="cli"]')?.classList.contains("flagged")) log("snap:fail Cli's plate is not marked flagged");
    for (const each of screen.querySelectorAll(".map-drafting-part details:not([open]) > summary")) each.click();
    const tiers = [...screen.querySelectorAll('[role="group"] [aria-pressed="true"][data-tier]')].map((pick) => pick.dataset.tier);
    if (JSON.stringify(tiers) !== JSON.stringify(["interface", "interface", "interface"])) log("snap:fail the tiers start as " + JSON.stringify(tiers));
    const offered = [...screen.querySelector('.map-drafting-tiers').querySelectorAll("[data-tier]")].map((o) => o.textContent);
    if (JSON.stringify(offered) !== JSON.stringify(["Core", "Interface", "Black box"])) log("snap:fail a tier picker offers " + JSON.stringify(offered));
    // The picture shows Cli's box: the other parts close again, and the panel scrolls to it.
    for (const id of ["app", "lib"]) item(id).querySelector("summary").click();
    box?.scrollIntoView({ block: "center" });
    frame("on the review screen");
    checkColours("on the review screen");
    log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_draft: reviewDraft });
// After the redraft round: Cli's redraft was supported, Lib's flag stands with its one-line summary.
const roundDraft = draftOf(["app", "cli", "lib"], {
  groups: [group(["app"], "done"), group(["cli"], "done"), group(["lib"], "done"), group(["cli"], "done", null, true), group(["lib"], "done", null, true)],
  verdicts: { app: verdict("app"), cli: verdict("cli"), lib: verdict("lib", "overreach", "It says one file a record, but src/store/day.ts groups the records by day.", ["src/store/day.ts:20-44"], "Records are grouped by day, not one file each.") },
  rewritten: { cli: { before: "Parses the flags and starts the app.", why: "It parses the flags, but src/app/main.ts starts the app.", summary: "The app is started elsewhere." } },
  ready: true,
});
/**
 * The redraft round's two outcomes (#753, story 22), from a Map draft kept across a restart: Cli, rewritten after check, says so
 * quietly, and opened shows why, the text before and Undo, which sends its part; Lib, its rewrite still flagged, opens by itself saying so, and Keep this text settles
 * it, its plate then saying the person reviewed it. Edit on a flag opens the part's fields, its purpose focused.
 */
export const mapDraftRound = (): Fixture =>
  mapOpened(`
    ${draftHarness}
    if (!document.querySelector("#map .map-drafting")) return log("snap:fail a kept Map draft does not show on open: " + document.getElementById("map-body").textContent.replace(/\\s+/g, " ").slice(0, 200));
    document.getElementById("build-details").click();
    const item = (id) => card(id)?.querySelector("details");
    if (!item("lib")?.open || item("cli")?.open) log("snap:fail Lib, needing review, does not open alone");
    const heads = ["cli", "lib"].map((id) => item(id)?.querySelector(".map-drafting-line")?.textContent);
    if (!heads[0]?.endsWith("Rewritten after check") || !heads[1]?.endsWith("Needs review")) log("snap:fail the headers say " + JSON.stringify(heads));
    const count = document.querySelector("#map .map-drafting-panel .pr-section .pr-count")?.textContent;
    if (count !== "1 rewritten · 1 to review") log("snap:fail the Parts count says " + JSON.stringify(count));
    if (!item("lib")?.querySelector(".map-drafting-box.review")?.textContent.includes("Why: Records are grouped by day, not one file each.")) log("snap:fail Lib's box does not give its summary");
    // Lib's flagged text is its rewrite: the box says so, so its Keep keeps the new text, not an older one.
    const again = item("lib")?.querySelector(".map-drafting-box.review .map-drafting-again")?.textContent;
    if (again !== "This is the rewritten text: the reviewer flagged the first one, then this.") log("snap:fail Lib's box does not say its text is the rewrite: " + JSON.stringify(again));
    openCard("cli");
    const rewrite = item("cli")?.querySelector(".map-drafting-box.rewritten");
    if (!rewrite?.textContent.includes("Why: The app is started elsewhere.") || rewrite.querySelector("s")?.textContent !== "Parses the flags and starts the app.") log("snap:fail Cli's rewrite says " + rewrite?.textContent);
    answer("map_draft_undo", ${JSON.stringify({ ...roundDraft, rewritten: {}, groups: roundDraft.groups.map((each, at) => (at === 3 ? { ...each, undone: true } : each)) })});
    button(rewrite, "Undo")?.click();
    await wait(300);
    if (JSON.stringify(sentOf("map_draft_undo")) !== JSON.stringify([{ project: "/w/plotkeeper", part: "cli" }])) log("snap:fail Undo sent " + JSON.stringify(sentOf("map_draft_undo")));
    answer("map_draft_keep", ${JSON.stringify({ ...roundDraft, settled: ["lib"] })});
    button(item("lib")?.querySelector(".map-drafting-box"), "Keep this text")?.click();
    await wait(300);
    if (JSON.stringify(sentOf("map_draft_keep")) !== JSON.stringify([{ project: "/w/plotkeeper", part: "lib" }])) log("snap:fail Keep this text sent " + JSON.stringify(sentOf("map_draft_keep")));
    if (item("lib")?.querySelector(".map-drafting-box.review") || item("lib")?.textContent.includes("Needs review")) log("snap:fail Lib still asks after Keep this text");
    if (plate("lib")?.querySelector(".plate-state")?.textContent !== "Reviewed by you") log("snap:fail Lib's plate says " + plate("lib")?.textContent);
    await land(${JSON.stringify(roundDraft)});
    button(item("lib")?.querySelector(".map-drafting-box"), "Edit")?.click();
    if (document.activeElement !== card("lib")?.querySelector('[name="purpose"]')) log("snap:fail Edit did not open Lib's purpose");
    if (!card("lib")?.querySelector('[name="name"]') || !card("lib")?.querySelector('[name="caption"]')) log("snap:fail Edit did not open Lib's name and caption");
    for (const pick of document.querySelectorAll("#map .map-drafting input, #map .map-drafting textarea")) if (!pick.labels?.length) log("snap:fail a field has no label: " + pick.name);
    button(card("lib"), "Done")?.click();
    // #1474: one row left open goes from before its text lands to its settled text.
    const panel = document.querySelector("#map .map-drafting-panel");
    const row = item("lib");
    const word = (id) => [plate(id)?.querySelector(".plate-state")?.textContent, card(id)?.querySelector(".map-drafting-caption")?.textContent];
    const purpose = () => card("lib")?.querySelector(".map-drafting-purpose > span")?.textContent;
    const talks = (id) => [...(card(id)?.querySelectorAll(".map-drafting-talks li") ?? [])].map((each) => each.textContent).join();
    const why = () => card("lib")?.querySelector(".map-drafting-box.correcting")?.textContent ?? "";
    let still;
    const says = async (draft, words, text, when) => {
      const top = panel.scrollTop;
      await land(draft);
      still?.(when);
      for (const [id, said] of Object.entries(words)) {
        if (word(id)[0] !== said || (said !== "Checked" && word(id)[1] !== said)) log("snap:fail " + when + " " + id + " says " + JSON.stringify(word(id)));
        if (!hintText(plate(id)?.querySelector(".plate-open"))?.startsWith(plate(id).querySelector(".plate-name").textContent + ": " + said + "\\nRead it in the panel")) log("snap:fail " + when + " hint of " + id);
      }
      if (purpose() !== text) log("snap:fail " + when + " Lib's text says " + purpose());
      // A Keep would not stop the redraft replacing the text.
      if (words.lib === "Being corrected" && button(card("lib"), "Keep this text")) log("snap:fail " + when + " Keep shows under correction");
      if (item("lib") !== row || !row.open || Math.abs(panel.scrollTop - top) > 1) log("snap:fail " + when + " Lib's row closed or the panel scrolled");
    };
    await land(${JSON.stringify(draftOf([], { groups: [group(["app", "cli", "lib"], "writing")] }))});
    openCard("lib");
    if (purpose() !== "Description being written…" || talks("lib") !== "←Appimport,←Cliimport") log("snap:fail Lib before its text: " + purpose() + " " + talks("lib"));
    if (plate("lib").classList.contains("described")) log("snap:fail an undescribed plate looks live");
    panel.scrollTop = 60;
    still = fixedPlates();
    const text = ${JSON.stringify(written.lib.purpose)};
    await says(${JSON.stringify(draftOf(["app", "lib"], { groups: [group(["app", "cli", "lib"], "checking")] }))}, { app: "Being checked", cli: "Not described", lib: "Being checked" }, text, "as text lands");
    if (!plate("lib").classList.contains("described") || getComputedStyle(plate("lib")).backgroundColor === getComputedStyle(plate("cli")).backgroundColor) log("snap:fail a described plate does not look live");
    await says(${JSON.stringify(draftOf(["app", "cli", "lib"], { groups: [group(["app", "cli", "lib"], "done"), group(["cli"], "checking", null, true), group(["lib"], "writing", null, true)], verdicts: { lib: flagged.cli } }))},
      { app: "Not checked", cli: "Being shortened", lib: "Being corrected" }, text, "under correction");
    if (!why().startsWith("Why: It parses the flags") || card("lib").querySelector(".map-drafting-edit") || card("cli").querySelector(".map-drafting-box.correcting")) log("snap:fail the correction says " + why());
    await says(${JSON.stringify(draftOf(["app", "cli", "lib"], { groups: [group(["app", "cli", "lib"], "done"), group(["lib"], "checking", null, true)], verdicts: { cli: verdict("cli"), lib: flagged.cli }, settled: ["lib"] }))},
      { cli: "Checked", lib: "Reviewed by you" }, text, "once edited");
    if (why()) log("snap:fail an edited part still says why: " + why());
    if (!plate("cli").querySelector(".plate-state.visually-hidden") || card("cli").querySelector(".map-drafting-caption").textContent !== ${JSON.stringify(written.cli.caption)}) log("snap:fail a checked part shows a word");
    await says(${JSON.stringify(draftOf(["app", "cli", "lib"], { groups: [group(["app", "cli", "lib"], "done"), group(["lib"], "done", null, true)], verdicts: { app: verdict("app"), cli: verdict("cli"), lib: verdict("lib") }, rewritten: { lib: { before: "Old.", why: "It was wrong.", summary: null } } }))},
      { app: "Checked", lib: "Checked" }, text, "once settled");
    // Left under correction for the picture and the contrast pass, one of each unsettled word.
    await says(${JSON.stringify(draftOf(["app", "cli", "lib"], { groups: [group(["app"], "checking"), group(["cli", "lib"], "done"), group(["lib"], "checking", null, true)], verdicts: { lib: flagged.cli } }))},
      { app: "Being checked", cli: "Not checked", lib: "Being corrected" }, text, "at the end");
    log("draft round ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_draft: roundDraft,
    budget: 12000,
    contrast: true,
    snapDone: "draft round ok",
  });
// The Map draft of the scan with Lib split (spec #855, "The Map draft's panel and canvas"): App and Cli at the top level, the zone Lib of Lib,
// Core and Net. Its two writer groups come first, then the zone group, at index 2. `zonedDraftOf` is a draft whose map shows the texts of
// `landed` (the parts and zones whose writer answered) and `edits`.
const zonedWritten: Record<string, { name?: string; caption: string; purpose: string }> = {
  ...written,
  core: { name: "Records", caption: "Keeps the records", purpose: "Keeps each record in one file under the data folder." },
  net: { name: "Sync", caption: "Syncs with the server", purpose: "Sends changed records to the server and pulls the others." },
  "src-lib": { caption: "The store and its sync", purpose: "Keeps the records on disk and syncs them with the server." },
};
const zonedDraftOf = (landed: string[], extra: Partial<MapDraft> = {}, edits: Record<string, Record<string, string>> = {}): MapDraft => {
  const map = structuredClone(zonedSkeleton);
  for (const item of [...map.parts, ...map.zones]) Object.assign(item, landed.includes(item.id) ? zonedWritten[item.id] : {}, edits[item.id] ?? {});
  return { map: JSON.stringify(map), groups: [], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/plotkeeper/system-map.json", ...extra };
};
const zoneGroups = (writers: MapDraftState, zone: MapDraftState, why: string | null = null) => [group(["app", "cli"], writers), group(["lib", "core", "net"], writers), { parts: [], zones: ["src-lib"], state: zone, why, redraft: false, undone: false }];
const zonedParts = ["app", "cli", "lib", "core", "net"];
const partsChecked = Object.fromEntries(zonedParts.map((id) => [id, verdict(id)]));
const zoneVerdict = (flag: MapReviewItem["verdict"] = "supported", why = "", cites: string[] = []) => ({ ...verdict("src-lib", flag, why, cites), id: "zone:src-lib/purpose" });
// The zone's card and its frame's header on the canvas, and what each says it stands at.
const zoneHarness = `
    const zoneCard = () => card("src-lib");
    const zoneFrame = () => document.querySelector('#map .map-drafting .zone-frame[data-id="src-lib"]');
    const stages = () => [zoneCard()?.querySelector(".map-drafting-state")?.textContent, zoneFrame()?.querySelector(".zone-head .plate-state")?.textContent];
    const progress = () => document.querySelector("#map .map-drafting-progress")?.textContent;`;
/**
 * A zone's card and frame through the zone group's stages (spec #855, stories 23-26 and 29-32), while the Map view stays open: the zone's
 * card comes before its parts' cards, with no tier picker and no Redraft; it waits for its parts, then is written, both read-only, then
 * checked; its frame's header on the canvas says the same stage and is the same node at each, patched by the zone's id. A zone caption
 * being typed keeps its words and its focus while the zone's reviewer answers, and is kept in the Map draft once committed, by the zone's
 * id. The progress line adds the zones' item until they are checked, and Accept's locked hint names zones. A flag shows its verdict, reason
 * and cited lines on the card, and the frame's header says it.
 */
export const mapDraftZoneSteps = (): Fixture =>
  mapOpened(`
    ${draftHarness}
    ${zoneHarness}
    document.getElementById("build-details").click();
    if (!zoneCard()) return log("snap:fail no zone card: " + document.getElementById("map-body").textContent.replace(/\\s+/g, " ").slice(0, 200));
    const order = [...document.querySelectorAll("#map .map-drafting-part")].map((each) => each.dataset.id);
    if (JSON.stringify(order) !== JSON.stringify(["app", "cli", "src-lib", "lib", "core", "net"])) log("snap:fail the cards come in the order " + JSON.stringify(order));
    if (zoneCard().querySelector(".map-drafting-tiers") || button(zoneCard(), "Undo")) log("snap:fail the zone's card offers a tier or Undo");
    if (zoneCard().querySelector(".map-drafting-talks")) log("snap:fail the zone's card lists what it talks to");
    const readOnly = () => ["name", "caption", "purpose"].map((name) => field("src-lib", name)?.readOnly ?? "no field");
    if (JSON.stringify(stages()) !== JSON.stringify(["Waits for its parts", "Waits for its parts"])) log("snap:fail a waiting zone says " + JSON.stringify(stages()));
    if (JSON.stringify(readOnly()) !== '["no field","no field","no field"]') log("snap:fail a waiting zone's fields can be edited: " + JSON.stringify(readOnly()));
    if (progress() !== "0 of 5 parts checked · 5 being written · zones wait for their parts") log("snap:fail the progress line says " + JSON.stringify(progress()));
    const fixed = fixedPlates();
    const [cardNode, frameNode] = [zoneCard(), zoneFrame()];
    const kept = (when) => {
      fixed(when);
      if (zoneCard() !== cardNode) log("snap:fail the zone's card was drawn anew " + when);
      if (zoneFrame() !== frameNode) log("snap:fail the zone's frame was drawn anew " + when);
    };
    await land(${JSON.stringify(zonedDraftOf(zonedParts, { groups: zoneGroups("checking", "writing") }))});
    kept("when its writer started");
    if (JSON.stringify(stages()) !== JSON.stringify(["Being written…", "Being written…"])) log("snap:fail a zone being written says " + JSON.stringify(stages()));
    if (JSON.stringify(readOnly()) !== '["no field","no field","no field"]') log("snap:fail a zone being written can be edited: " + JSON.stringify(readOnly()));
    if (progress() !== "0 of 5 parts checked · 5 being checked · zones being written") log("snap:fail the progress line says " + JSON.stringify(progress()));
    await land(${JSON.stringify(zonedDraftOf([...zonedParts, "src-lib"], { groups: zoneGroups("done", "checking"), verdicts: partsChecked }))});
    kept("when its text landed");
    if (JSON.stringify(stages()) !== JSON.stringify(["Being checked", "Being checked"])) log("snap:fail a zone being checked says " + JSON.stringify(stages()));
    if (JSON.stringify(readOnly()) !== "[false,false,false]") log("snap:fail a zone being checked cannot be edited: " + JSON.stringify(readOnly()));
    if (field("src-lib", "caption")?.value !== "The store and its sync" || field("src-lib", "name")?.value !== "Lib") log("snap:fail the zone's landed text is not in its card");
    if (zoneFrame()?.querySelector(".plate-name")?.textContent !== "Lib") log("snap:fail the frame's header names " + zoneFrame()?.querySelector(".plate-name")?.textContent);
    if (progress() !== "5 of 5 parts checked · zones being checked") log("snap:fail the progress line says " + JSON.stringify(progress()));
    // A caption being typed in the zone's card while its reviewer answers keeps its words and its focus.
    const caption = field("src-lib", "caption");
    caption.focus();
    caption.value = "The records and their sync";
    await land(${JSON.stringify(zonedDraftOf([...zonedParts, "src-lib"], { groups: zoneGroups("done", "done"), verdicts: { ...partsChecked, "src-lib": zoneVerdict() }, ready: true }))});
    kept("when its reviewer answered");
    if (document.activeElement !== caption || !caption.isConnected) log("snap:fail the zone caption being typed lost its focus");
    if (caption.value !== "The records and their sync") log("snap:fail the zone caption being typed was replaced by " + JSON.stringify(caption.value));
    if (JSON.stringify(stages()) !== JSON.stringify(["Checked", "Checked"])) log("snap:fail a checked zone says " + JSON.stringify(stages()));
    if (progress() !== "5 of 5 parts checked") log("snap:fail the progress line says " + JSON.stringify(progress()));
    // Committed, it is kept in the Map draft by the zone's id.
    answer("map_draft_edit", ${JSON.stringify(zonedDraftOf([...zonedParts, "src-lib"], { groups: zoneGroups("done", "done"), verdicts: { ...partsChecked, "src-lib": zoneVerdict() }, ready: true }, { "src-lib": { caption: "The records and their sync" } }))});
    caption.dispatchEvent(new Event("change", { bubbles: true }));
    await wait(300);
    if (JSON.stringify(sentOf("map_draft_edit")) !== JSON.stringify([{ project: "/w/plotkeeper", part: "src-lib", caption: "The records and their sync" }])) log("snap:fail the zone caption's edit sent " + JSON.stringify(sentOf("map_draft_edit")));
    // The frame's header goes to the zone's card.
    caption.blur();
    zoneFrame()?.querySelector(".zone-head .plate-open")?.click();
    if (document.activeElement !== zoneCard()?.querySelector("summary")) log("snap:fail the frame's header did not go to the zone's card");
    // Done closes the zone's fields, so its flag's box shows.
    button(zoneCard(), "Done")?.click();
    await land(${JSON.stringify(zonedDraftOf([...zonedParts, "src-lib"], { groups: zoneGroups("done", "done"), verdicts: { ...partsChecked, "src-lib": zoneVerdict("overreach", "Its parts keep and sync records; nothing in them talks to the server's accounts.", ["src/lib/net/sync.ts:4-20"]) }, ready: true }, { "src-lib": { caption: "The records and their sync" } }))});
    kept("when its flag came");
    if (JSON.stringify(stages()) !== JSON.stringify(["Flagged: overreach", "Flagged: overreach"])) log("snap:fail a flagged zone says " + JSON.stringify(stages()));
    if (!zoneFrame()?.querySelector(".zone-head")?.classList.contains("flagged")) log("snap:fail the flagged zone's header is not marked");
    const flag = zoneCard()?.querySelector(".map-drafting-box.review");
    if (!flag?.textContent.includes("accounts") || !zoneCard()?.querySelector("summary")?.textContent.includes("Needs review")) log("snap:fail the zone's flag says " + flag?.textContent);
    for (const pick of document.querySelectorAll("#map .map-drafting input, #map .map-drafting textarea, #map .map-drafting select")) if (!pick.labels?.length) log("snap:fail a field has no label: " + pick.name);
    // The picture shows the zone's card with its flag.
    document.activeElement?.blur();
    zoneCard().scrollIntoView({ block: "start" });
    const saved = ${JSON.stringify(zonedDraftOf([...zonedParts, "src-lib"], { groups: zoneGroups("done", "done"), ready: true }, { "src-lib": { caption: "The records and their sync" } }))};
    // A tier refused just as the save lands uses the live tier control.
    // A zone name still in the editor has no live equivalent.
    let releaseTier;
    const fetchDraft = window.fetch;
    window.fetch = async (url, init) => {
      if (url === "/api/map_draft_edit") await new Promise(resolve => { releaseTier = resolve; });
      return fetchDraft(url, init);
    };
    answer("map_draft_edit", { refuse: "There is no Map draft" });
    openCard("app");
    card("app").querySelector('[data-tier="core"]').click();
    const name = field("src-lib", "name");
    name.focus();
    name.value = "Records and sync";
    answer("map_state", { ...${JSON.stringify(savedCheckout)}, source: saved.map });
    await land({ ...saved, save: { state: "saved", exclude_failed: false } });
    if (!document.querySelector("#map-body > .map-canvas .zone-frame")) return log("snap:fail no open frame at Ready");
    fixed("zoned Ready");
    if (document.activeElement !== name) return log("snap:fail zone name lost focus at Ready");
    releaseTier();
    name.blur();
    await wait(400);
    const tier = sentOf("map_set_tier");
    if (tier.length !== 1 || tier[0].part !== "app" || tier[0].tier !== "core") log("snap:fail missing late tier");
    document.getElementById("map-unsaved").click();
    const held = document.getElementById("map-review");
    if (sentOf("map_edit").length || !held.checkVisibility() || !held.innerText.includes("Records and sync") ||
        !held.innerText.includes("Zone") || button(held, "Try again")) log("snap:fail missing late zone name or unsafe retry");
    log("draft zone steps ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_draft: zonedDraftOf([], { groups: zoneGroups("writing", "waiting") }),
    budget: 9000,
    snapDone: "draft zone steps ok",
  });
/**
 * A failed zone group (spec #855, story 27): among the failed groups, its line names its zone and says why, with Retry of it alone, which
 * sends the zone group's index; the zone's card and frame say Writing failed, and the progress line says the zones failed. Once retried and
 * then failed at its reviewer, it says Checking failed.
 */
export const mapDraftZoneFailed = (): Fixture =>
  // In a block of its own: the base checks name a `plate` too.
  mapBaseOf(`{
    ${draftHarness}
    ${zoneHarness}
    const screen = document.querySelector("#map .map-scan.map-drafting");
    if (!screen) return log("snap:fail no Map draft: " + document.getElementById("map-body").textContent.replace(/\\s+/g, " ").slice(0, 200));
    const failed = () => [...screen.querySelectorAll(".map-drafting-failed")];
    const line = () => failed()[0]?.querySelector(".map-scan-why")?.textContent;
    if (failed().length !== 1 || line() !== "Writing the zone Lib failed: The writer's answer held no JSON") log("snap:fail the failed groups say " + JSON.stringify(failed().map((row) => row.textContent)));
    if (JSON.stringify(stages()) !== JSON.stringify(["Writing failed", "Writing failed"])) log("snap:fail a zone whose writing failed says " + JSON.stringify(stages()));
    if (progress() !== "5 of 5 parts checked · zones failed") log("snap:fail the progress line says " + JSON.stringify(progress()));
    if (hintText(button(failed()[0], "Retry")) !== "Run the zones' writer again; the parts stay as they are") log("snap:fail Retry's hint says " + JSON.stringify(hintText(button(failed()[0], "Retry"))));
    frame("with a failed zone group");
    checkColours("with a failed zone group");
    answer("map_draft_retry", ${JSON.stringify(zonedDraftOf(zonedParts, { groups: zoneGroups("done", "writing"), verdicts: partsChecked }))});
    button(failed()[0], "Retry")?.click();
    await wait(300);
    if (JSON.stringify(sentOf("map_draft_retry")) !== JSON.stringify([{ project: "/w/plotkeeper", group: 2 }])) log("snap:fail Retry sent " + JSON.stringify(sentOf("map_draft_retry")));
    if (failed().length || JSON.stringify(stages()) !== JSON.stringify(["Being written…", "Being written…"])) log("snap:fail the retried zone says " + JSON.stringify(stages()));
    await land(${JSON.stringify(zonedDraftOf([...zonedParts, "src-lib"], { groups: zoneGroups("done", "reviewer-failed", "The reviewer's process went away before it finished"), verdicts: partsChecked }))});
    if (line() !== "Checking the zone Lib failed: The reviewer's process went away before it finished") log("snap:fail the failed groups say " + JSON.stringify(failed().map((row) => row.textContent)));
    if (JSON.stringify(stages()) !== JSON.stringify(["Checking failed", "Checking failed"])) log("snap:fail a zone whose checking failed says " + JSON.stringify(stages()));
    if (hintText(button(failed()[0], "Retry")) !== "Check the zones again; their text stays as it is") log("snap:fail Retry's hint after a reviewer failure says " + JSON.stringify(hintText(button(failed()[0], "Retry"))));
    checkColours("with a zone group whose checking failed");
    log("base ok");
    }`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_draft: zonedDraftOf(zonedParts, { groups: zoneGroups("done", "writer-failed", "The writer's answer held no JSON"), verdicts: partsChecked }),
  });
/** The Map draft's status line says what the draft's runs took once it is ready (spec #1056), and says nothing while it is not. */
export const mapDraftCost = (): Fixture =>
  mapBaseOf(`
    document.getElementById("build-details").click();
    const status = document.querySelector('#map .map-drafting [data-key="draft status"]');
    const took = status?.querySelector(".run-cost");
    if (took?.textContent !== "Took about 3% of the 5-hour window") log("snap:fail the status line's cost: " + status?.textContent);
    if (took && !document.getElementById(took.getAttribute("data-hint") ?? "")?.textContent.includes("measured on 2026-12-01")) log("snap:fail the hover does not say where the figure comes from");
    frame("with what the draft took");
    checkColours("with what the draft took");
    log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_draft: { ...reviewDraft, cost: { text: "about 3% of the 5-hour window", measured: "2026-12-01" } } });
// Why Open a draft PR is muted when `gh` is not logged in, as the server says it.
const ghLoggedOut = "`gh` is not logged in: run `gh auth login` to open a draft PR, or save it in your checkout instead";
// The first problem from an unreadable checkout file.
const brokenFile = "expected `,` or `}` at line 1 column 13";

export const mapScanBecomesUnreadable = (): Fixture =>
  mapOpened(`
    ${draftHarness}
    const title = () => document.querySelector("#map-body .map-empty-title")?.textContent;
    if (title() !== "No map yet") return log("snap:fail the scan was missing before the file appeared");
    answer("map_state", ${JSON.stringify(mapState({ status: "unreadable", from: "checkout", source: null, note: brokenFile }))});
    window.dispatchEvent(new Event("focus"));
    await wait(400);
    if (title() !== "This map does not read" || document.querySelector("#map-body .map-scan")) return log("snap:fail the scan stayed over the unreadable file");
    log("unreadable checkout ok");`, { map_state: mapState({ status: "none", source: null, from: null }), snapDone: "unreadable checkout ok" });

const checkedBuild = draftOf(["app", "cli", "lib"], { groups: [group(["app", "cli", "lib"], "done")], ready: true });
const savedBuild = { ...checkedBuild, save: { state: "saved", exclude_failed: false } } satisfies MapDraft;
export const savedCheckout = mapState({ from: "checkout", source: savedBuild.map, personal: true });

// #1367 F: a verified save whose draft could not be deleted refuses the
// in-flight edit. Leave a second field blank across the same Ready.
export const mapUnsaved = (): Fixture => ({
  ...mapBaseOf(`{
    ${draftHarness}
    const saved = ${JSON.stringify(savedCheckout)};
    const refusal = "Retry the save before editing the map";
    const note = () => document.querySelector("#map-unsaved");
    const review = () => document.querySelector("#map-review");
    const check = (when) => {
      if (!note()?.checkVisibility() || !note().innerText.includes("2 edits not saved")) return log("snap:fail missing edits " + when);
      if (!review()?.checkVisibility()) note().click();
      for (const words of ["App shell", "caption", "My own caption", refusal, "purpose", "blank", "Copy", "Try again", "Dismiss"]) {
        if (!review()?.innerText.includes(words)) log("snap:fail missing " + words + " " + when);
      }
    };
    if (!location.search) {
      document.getElementById("build-details").click();
      answer("map_draft_edit", { refuse: refusal });
      const caption = field("app", "caption");
      caption.focus();
      caption.value = "My own caption";
      caption.dispatchEvent(new Event("change"));
      await wait(150);
      if (sentOf("map_draft_edit")[0]?.caption !== "My own caption") return log("snap:fail case F did not send");
      if (!note()?.checkVisibility() || !note().innerText.includes("1 edit not saved")) return log("snap:fail F refusal silently lost");
      const purpose = field("app", "purpose");
      purpose.focus();
      purpose.select();
      document.execCommand("insertText", false, "  ");
      answer("map_state", saved);
      await land(${JSON.stringify(savedBuild)});
      if (document.activeElement !== purpose) return log("snap:fail lost focus at Ready");
      purpose.blur();
      await wait(200);
      check("after Ready");
      answer("map_state", { ...saved, note: "redraw" });
      await land(null);
      check("after redraw");
      const visit = async (name, state) => {
        answer("map_state", state);
        document.querySelector('#groups .project-head[data-project="/w/' + name + '"] .project-toggle').click();
        await wait(350);
        if (document.getElementById("bar-project").textContent !== name) log("snap:fail did not switch to " + name);
      };
      await visit("falinks", { ...saved, project: "/w/falinks" });
      if (note()?.checkVisibility() || review()?.checkVisibility()) log("snap:fail another project shows these edits");
      await visit("plotkeeper", saved);
      check("after returning");
      location.search = "?reload";
      return;
    }
    answer("map_state", saved);
    await land(null);
    check("after reload");
    let copied;
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async value => { copied = value; } } });
    button(review(), "Copy")?.click();
    if (copied !== "My own caption") log("snap:fail Copy lost the original caption");
    // Replace the file behind the open page: App now covers other paths.
    const replacement = JSON.parse(saved.source);
    replacement.parts.find(part => part.id === "app").paths = ["elsewhere/"];
    answer("map_state", { ...saved, source: JSON.stringify(replacement) });
    const retry = button(review(), "Try again");
    retry.focus();
    retry.click();
    await wait(300);
    if (sentOf("map_edit").length || !review().innerText.includes("Part replaced") ||
        !review().innerText.includes("My own caption")) return log("snap:fail retried on a replaced map or lost the edit");
    if (document.activeElement !== retry) log("snap:fail a refused retry lost keyboard focus");
    // Another part's change leaves App's caption as it began, so it applies.
    const unrelated = JSON.parse(saved.source);
    unrelated.parts.find(part => part.id === "lib").name = "Renamed elsewhere";
    answer("map_state", { ...saved, source: JSON.stringify(unrelated) });
    const changed = JSON.parse(JSON.stringify(unrelated));
    changed.parts.find(part => part.id === "app").caption = "My own caption";
    const map = JSON.stringify(changed);
    answer("map_edit", { map, from: "checkout", pending: 0, created: [], reshaped: [] });
    const send = window.fetch;
    window.fetch = (url, init) => {
      if (url === "/api/map_edit") answer("map_state", { ...saved, source: map });
      return send(url, init);
    };
    button(review(), "Try again")?.click();
    await wait(300);
    const edits = sentOf("map_edit");
    if (edits.length !== 1 || edits[0].project !== saved.project || edits[0].edit.kind !== "set-text" ||
        edits[0].edit.part !== "app" || edits[0].edit.caption !== "My own caption" ||
        !note()?.innerText.includes("1 edit not saved") || review()?.innerText.includes("My own caption")) log("snap:fail retry did not apply just the caption");
    button(review(), "Dismiss")?.click();
    if (note()?.checkVisibility() || review()?.checkVisibility()) log("snap:fail Dismiss left the blank edit");
    log("unsaved edits ok"); }`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_draft: draftOf(["app"], { groups: [group(["app"], "done"), group(["cli", "lib"], "writing")] }),
  }),
  snapDone: "unsaved edits ok", realTime: true,
});

const weekCommit = {
  sha: "adc1162", subject: "Keep a backup (#42)", at: 1797624000, lines: 8, pr: 42,
  files: ["src/lib/records/on-disk/keep-a-backup-before-writing.ts"], co_wrote: true, url: "https://github.com/example/app/commit/adc1162",
} as const;
export const week: MapWeek = {
  parts: {
    lib: { lines: 12, dependents: 2, commits: [
      { ...weekCommit, files: [...weekCommit.files] },
      { ...weekCommit, sha: "dea7041", subject: "Read records (#42)", lines: 4, files: ["src/lib/read.ts"], url: "https://github.com/example/app/commit/dea7041", co_wrote: null },
    ] },
    app: { lines: 2, dependents: 0, commits: [{ ...weekCommit, lines: 2, files: ["src/app/main.ts"] }] },
    cli: { lines: 0, dependents: 0, commits: [] },
  },
  areas_changed: 2, commits_co_written: 1, session_parts_changed: 0,
  start: { part: "lib", lines: 12, dependents: 2 },
};

// The same parts, links and ignored paths as `map`, each list and each link's fields the other way round.
const reordered = (map: string) => {
  const doc = JSON.parse(map);
  const links = doc.links.map((link: object) => Object.fromEntries(Object.entries(link).reverse()));
  return JSON.stringify({ ...doc, parts: doc.parts.toReversed(), links: links.toReversed(), ignored: doc.ignored.toReversed() });
};
export const mapWeekScan = (building: boolean): Fixture =>
  mapOpened(`
    ${draftHarness}
    const marks = () => [...document.querySelectorAll(".plate.week-bracket")]
      .filter(node => getComputedStyle(node, "::after").content !== "none").map(node => node.dataset.id).sort().join();
    if (marks() !== "app,lib" || !document.querySelector(".map-scan")?.textContent.includes("Your project changed in 2 areas this week")) log("snap:fail missing week or wrong brackets " + marks());
    const line = document.getElementById("map-week");
    if (!${building} && !line.hidden) log("snap:fail the scan shows the live week line: " + line.textContent);
    if (${building}) {
      // #1475: the live map's own line, from before any text to after Ready.
      const says = (words, when) => {
        if (line.checkVisibility() !== !!words || (words && line.textContent !== words)) log("snap:fail " + when + " the week line says " + JSON.stringify([line.hidden, line.textContent]));
      };
      const summary = "2 areas changed this week, 1 by commits your agents co-wrote";
      const lead = (name) => summary + ". Start with " + name + ": most of this week's changes, and 2 parts depend on it";
      const refresh = async (answered) => {
        answer("map_week", answered);
        window.dispatchEvent(new Event("focus"));
        await wait(300);
      };
      const eachLine = async (when, name) => {
        await refresh(${JSON.stringify({ ...week, start: null })});
        says(summary, when + " with no starting part");
        await refresh(${JSON.stringify(base.map_week)});
        says("", when + " in an empty week");
        await refresh(${JSON.stringify(week)});
        says(lead(name), when);
      };
      says(lead("Lib"), "before any text");
      await eachLine("while writing", "Lib");
      answer("map_draft_stop", null);
      document.getElementById("build-stop").click();
      await wait(300);
      if (document.querySelector(".map-drafting")) log("snap:fail Stop did not return to the scan");
      says("", "after Stop returned to the scan");
      await land(${JSON.stringify(draftOf([], { groups: [group(["app"], "writing"), group(["lib", "cli"], "waiting")] }))});
      const start = line.querySelector("button");
      start?.click();
      const row = card("lib")?.querySelector("details[open]");
      if (!row?.checkVisibility() || document.activeElement !== row.querySelector("summary") || !row.textContent.includes("src/lib/") || !row.textContent.includes("Keep a backup (#42)")) log("snap:fail Start with did not open Lib's row: " + row?.textContent);
      if (document.querySelector(".sheet")) log("snap:fail Start with opened a sheet during the build");
      sent.length = 0;
      let hid = 0;
      new MutationObserver((changes) => { hid += changes.length; }).observe(line, { attributes: true, attributeFilter: ["hidden"] });
      await land(${JSON.stringify(draftOf(["app"], { groups: [group(["app"], "done"), group(["lib", "cli"], "writing")] }))});
      if (!card("lib")?.textContent.includes("This week") || !card("lib")?.textContent.includes("Keep a backup (#42)")) log("snap:fail missing week during writing");
      if (marks() !== "app,lib") log("snap:fail landing words lost the week's marks");
      await land(${JSON.stringify(checkedBuild)});
      says(lead("Store"), "at the last landing");
      // The save writes the same map in another order.
      answer("map_state", ${JSON.stringify({ ...savedCheckout, source: reordered(savedBuild.map) })});
      await land(${JSON.stringify(savedBuild)});
      if (document.querySelector(".map-drafting")) log("snap:fail Ready did not go live");
      says(lead("Store"), "at Ready");
      if (hid || sentOf("map_week").length || line.querySelector("button") !== start) log("snap:fail Ready hid, asked again or redrew the week line: " + [hid, sentOf("map_week").length]);
      document.querySelector(".sheet-close")?.click();
      start.click();
      if (!document.querySelector(".sheet[data-part=lib]")) log("snap:fail Start with did not open the sheet after Ready");
      await eachLine("after Ready", "Store");
    }
    log("week ok");`, {
    map_state: mapState({ status: "none", source: null, from: null,
      user: { positions: {}, tiers: {}, fog: { first: null, processed: null, parts: {}, reads: {}, misted: true } } }),
    map_week: week,
    map_draft: building ? draftOf([], { groups: [group(["app"], "writing"), group(["lib", "cli"], "waiting")] }) : null,
    budget: 12000,
    snapDone: "week ok",
  });

/**
 * Ready keeps the reader's part open (#1475): the part or zone the person opened last in the open build panel, and left open, becomes its
 * live sheet, with the focus only when the panel had it, no pan and no action logged. A row the page opened, a reload or a closed panel
 * opens nothing. Each case is a build of its own on one page, which Ready ends with the last writers' answers, so a sheet left by one
 * build must not come back at the next one's Ready.
 */
export const mapReadyReads = (): Fixture => {
  const all = [...zonedParts, "src-lib"];
  const building = zonedDraftOf(["app"], { groups: zoneGroups("writing", "waiting") });
  const flaggedBuild = zonedDraftOf(all, { groups: zoneGroups("done", "checking"), verdicts: { ...partsChecked, cli: flagged.cli } });
  const ready = zonedDraftOf(all, { groups: zoneGroups("done", "done"), verdicts: partsChecked, ready: true });
  const saved = { ...ready, save: { state: "saved", exclude_failed: false } } satisfies MapDraft;
  const failedSave = { ...ready, save: { state: "failed", why: "The checkout is read-only." } } satisfies MapDraft;
  const scan = mapState({ status: "none", source: null, from: null });
  const live = { ...savedCheckout, source: saved.map };
  return {
    ...mapBaseOf(`{
    ${draftHarness}
    const [building, saved, scan, live] = ${JSON.stringify([building, saved, scan, live])};
    const details = document.getElementById("build-details");
    const panel = () => document.getElementById("map-drafting-panel");
    const sheet = () => document.querySelector("#map-sheet .sheet");
    const sheetOf = () => sheet()?.dataset.part ?? sheet()?.dataset.zone ?? null;
    const named = () => { const node = document.activeElement; return (node.closest("#map-sheet") ? "sheet " : "") + (node.getAttribute("aria-label") || node.id || node.className); };
    const build = async (draft = building) => {
      answer("map_state", scan);
      // The first notice finds no map; the second reads the new build.
      await land(draft);
      if (!panel()) await land(draft);
      if (!panel()) log("snap:fail no build to read");
      if (sheet()) log("snap:fail a sheet stayed over the build");
    };
    const opener = (id) => document.querySelector('#map .map-drafting :is(.plate, .zone-frame)[data-id="' + id + '"] .plate-open');
    const header = (id) => card(id).querySelector("summary");
    const startWith = () => document.querySelector("#map-week button");
    const goLive = async () => {
      answer("map_state", live);
      await land(saved);
    };
    const visit = async (name, state) => {
      answer("map_state", state);
      answer("map_draft", name === "plotkeeper" ? building : null);
      document.querySelector('#groups .project-head[data-project="/w/' + name + '"] .project-toggle').click();
      await wait(350);
    };
    const pan = (dx) => {
      const canvas = document.querySelector("#map-body .map-canvas");
      for (const [type, x] of [["pointerdown", 0], ["pointermove", dx], ["pointerup", dx]])
        canvas.dispatchEvent(new PointerEvent(type, { bubbles: true, clientX: 900 + x, clientY: 880, pointerId: 1, button: 0, isPrimary: true }));
    };
    const ends = async (when, opens, focus, finish = goLive) => {
      const fixed = fixedPlates();
      sent.length = 0;
      await finish();
      await wait(300);
      if (document.querySelector(".map-drafting")) return log("snap:fail " + when + ": the build stayed");
      if (sheetOf() !== opens) log("snap:fail " + when + ": Ready opened " + sheetOf() + ", not " + opens);
      fixed(when);
      if (focus && named() !== focus) log("snap:fail " + when + ": the focus is on " + named() + ", not " + focus);
      if (sentOf("stop_log").some(({ kind }) => kind === "map-action")) log("snap:fail " + when + ": Ready was logged as the person's action");
    };
    if (!sessionStorage.reloaded) {
      opener("app").click();
      if (!card("app").querySelector("details").open) log("snap:fail the plate did not open its row");
      sessionStorage.reloaded = "yes";
      location.reload();
      return;
    }
    await land(${JSON.stringify(flaggedBuild)});
    details.click();
    if (!card("cli").querySelector("details").open) log("snap:fail the part to review did not open by itself");
    button(card("cli"), "Edit").click();
    if (!card("cli").querySelector("[name]")) log("snap:fail Edit opened no fields to leave open");
    details.focus();
    await ends("after a reload, with a row the page opened", null);
    // #1471: the next build's part to review opens by itself too, and not in the fields the last build left open.
    await build(${JSON.stringify(flaggedBuild)});
    details.click();
    if (!card("cli").querySelector("details").open) log("snap:fail the next build's part to review did not open by itself");
    if (card("cli").querySelector("[name]")) log("snap:fail the next build's part to review opened in the last one's fields");
    await ends("the next build, with a row the page opened", null);

    const cases = [
      ["a plate", () => opener("app").click(), "app", "sheet Close"],
      ["a row's header", () => { details.click(); header("cli").click(); }, "cli"],
      ["a zone's frame", () => opener("src-lib").click(), "src-lib", "sheet Close"],
      ["Start with", () => startWith().click(), "lib", "sheet Close"],
      ["the last of two", () => { opener("app").click(); header("net").click(); }, "net"],
      ["the one left open", () => { opener("app").click(); opener("cli").click(); header("cli").click(); }, "app"],
      ["a row closed again", () => { opener("app").click(); header("app").click(); }, null],
      ["the panel closed", () => { opener("app").click(); details.click(); }, null],
      ["nothing opened", () => details.click(), null],
      ["the focus in the head", () => { opener("app").click(); startWith().focus(); }, "app", "link btn"],
      ["a part panned out of view", () => { opener("app").click(); pan(-2400); if (opener("app").getBoundingClientRect().right > 0) log("snap:fail App is still in view"); }, "app"],
    ];
    for (const [when, act, opens, focus] of cases) {
      await build();
      act();
      await wait(50);
      await ends(when, opens, focus);
    }
    document.getElementById("fit-map-button").click();
    await wait(300);

    // From the keyboard the focus follows the same rule, and closing the sheet gives it back to the part's plate.
    await build();
    opener("app").focus();
    await __snapKey("Enter");
    await ends("the keyboard in the panel", "app", "sheet Close");
    await __snapKey("Enter");
    await wait(150);
    if (sheet() || document.activeElement !== document.querySelector("#map .plate[data-id=app] .plate-open")) log("snap:fail closing the sheet left the focus on " + named());
    await build();
    opener("app").focus();
    await __snapKey("Enter");
    startWith().focus();
    await ends("the keyboard in the head", "app", "link btn");

    await build();
    opener("app").click();
    await ends("Stop", "app", null, async () => {
      answer("map_draft_stop", saved);
      answer("map_draft", saved);
      answer("map_state", live);
      document.getElementById("build-stop").click();
      await wait(300);
    });

    await build();
    opener("app").click();
    await land(${JSON.stringify(failedSave)});
    if (sheet()) log("snap:fail a failed save opened a sheet");
    await ends("a save that failed first", "app", null, async () => {
      answer("map_draft_retry_save", saved);
      answer("map_draft", saved);
      answer("map_state", live);
      button(panel(), "Retry").click();
      await wait(300);
    });

    await build();
    opener("app").click();
    await visit("falinks", { ...live, project: "/w/falinks" });
    if (sheet() || document.querySelector(".map-drafting")) log("snap:fail falinks shows plotkeeper's build or its part");
    await visit("plotkeeper", scan);
    // No frame is drawn here to report the head's growth by the week line, asked again for the project.
    window.dispatchEvent(new Event("resize"));
    if (panel()?.checkVisibility()) log("snap:fail the panel came back open");
    details.click();
    await ends("back from another project", "app");

    await build();
    opener("app").click();
    answer("map_state", ${JSON.stringify(mapState({ from: "checkout" }))});
    await land(${JSON.stringify({ ...ready, save: { state: "appeared" } })});
    if (document.querySelector(".map-drafting") || sheet()) log("snap:fail another map that appeared opened a sheet: " + sheetOf());
    log("ready reads ok"); }`, {
      map_state: scan,
      map_scan: zonedScan(),
      map_draft: building,
      map_week: { ...week, start: { part: "lib", lines: 12, dependents: 1 } },
      budget: 60000,
    }),
    motion: "reduce",
    realKeys: true,
    snapDone: "ready reads ok",
  };
};

export const mapWeekLive = (mode: "sessions" | "git" | "quiet"): Fixture => {
  const quiet = mode === "quiet";
  const spotlit = mode === "sessions";
  const sessions = busySessions();
  const summary = mode === "sessions" ? "Your agents changed 3 parts this week"
    : quiet ? "Start with Store" : "2 areas changed this week, 1 by commits your agents co-wrote";
  return mapOpened(`
    ${draftHarness}
    const head = () => document.querySelector(".map-head .week-line");
    const start = () => head()?.querySelector("button");
    if (!head()?.textContent.startsWith("${summary}") || start()?.textContent !== "Start with Store: ${quiet ? "" : "most of this week's changes, and "}2 parts depend on it") log("snap:fail week head says " + head()?.textContent);
    start()?.click();
    if (!document.querySelector(".sheet[data-part=lib]")) log("snap:fail start did not open Store");
    document.querySelector(".sheet-close")?.click();

    const { currentMap, lendCamera, giveCameraBack } = await import("./map.js");
    const scales = [1, 0.9, 0.66, 0.51, 0.41, 0.24];
    const weekly = () => [...document.querySelectorAll(".plate.week-bracket")];
    const bracketShows = (node) => getComputedStyle(node, "::after").content !== "none";
    for (const scale of scales) {
      lendCamera({ x: 64, y: 64, scale });
      const shown = weekly().filter(bracketShows).length;
      const expected = ${quiet} || scale < 12 / 14 ? 0 : 2;
      if (shown !== expected) log("snap:fail " + shown + " weekly brackets at scale " + scale + ", expected " + expected);
    }
    giveCameraBack();

    if (!${quiet}) {
      const saved = ${JSON.stringify(savedCheckout)};
      const fog = { first: null, processed: null, parts: {}, reads: {}, misted: true };
      const misted = { ...saved, fog: { lib: "thin" }, next: { part: "lib", why: "the most changed" },
        stale: { app: 2 }, user: { ...saved.user, fog,
          staleness: { since: null, parts: { app: { at: 1794000000, kind: "chapter" } } } } };
      answer("map_state", misted);
      if (${spotlit}) __snapEmit("map-landed", saved.project);
      else window.dispatchEvent(new Event("focus"));
      await wait(300);
      const store = document.querySelector(".plate[data-id=lib].fog-next");
      const mist = store?.querySelector(".plate-fog");
      const band = document.querySelector(".plate[data-id=app].stale-2 .plate-stale");
      if (!mist || !band) return log("snap:fail first mist or staleness band did not arrive");
      if (weekly().length) log("snap:fail first mist left weekly brackets on the open map");
      const data = () => {
        const { next, fog, stale, user } = currentMap().state;
        return JSON.stringify([next, start()?.textContent, fog, stale, user.staleness, user.fog.misted]);
      };
      const before = data();
      const writes = sent.length;
      const rim = () => parseFloat(getComputedStyle(store).boxShadow.match(/0px 0px 0px ([0-9.]+)px/)?.[1]);
      lendCamera({ x: 64, y: 64, scale: 1 });
      if (${mode === "git"}) await settled(store);
      const detailRim = rim();
      const blur = () => parseFloat(/0px 0px ([\\d.]+)px/.exec(getComputedStyle(mist).boxShadow)?.[1]);
      const detailBlur = blur();
      for (const scale of scales) {
        lendCamera({ x: 64, y: 64, scale });
        if (${mode === "git"}) await settled(store);
        if (weekly().length) log("snap:fail retired weekly bracket at scale " + scale);
        if (band.checkVisibility() !== (scale >= 12 / 14)) log("snap:fail staleness band visibility at scale " + scale);
        const screenRim = scale * rim();
        if (!Number.isFinite(screenRim) || screenRim < detailRim * 0.98 || screenRim > detailRim * 1.33) log("snap:fail Next to read rim at scale " + scale + " is " + screenRim + "px");
        const screenBlur = scale * blur();
        if (!(screenBlur > 0 && screenBlur <= detailBlur * 1.02 && screenBlur >= detailBlur * 0.38)) log("snap:fail mist blur at scale " + scale + " is " + screenBlur + "px");
        if (data() !== before || !mist.checkVisibility() || Number(getComputedStyle(mist).opacity) < 0.6) log("snap:fail zoom changed what to read or the map's reading state at scale " + scale);
      }
      giveCameraBack();
      const readingWrites = ["map_know", "map_set_tier", "map_refresher", "part_catch_up_done", "brief_chapter_done", "brief_since_done"];
      if (sent.slice(writes).some(([command]) => readingWrites.includes(command))) log("snap:fail changing bands wrote reading state");

      if (${spotlit}) {
        const row = document.querySelector('#groups .session-row[data-key="s2 "]');
        row.dispatchEvent(new PointerEvent("pointerenter"));
        const footprint = document.querySelector(".plate[data-id=app].foot-firm");
        for (const scale of scales) {
          lendCamera({ x: 64, y: 64, scale });
          if (!footprint || !bracketShows(footprint) || weekly().length) log("snap:fail spotlit footprint on a retired map at scale " + scale);
        }
        giveCameraBack();
        row.dispatchEvent(new PointerEvent("pointerleave"));
      }

      document.querySelector(".plate[data-id=lib] .plate-open").click();
      await wait(100);
      const fixedAfterClear = fixedPlates();
      answer("map_state", { ...misted, fog: {}, next: null });
      button(document.getElementById("map-sheet"), "Mark as caught up")?.click();
      await wait(${mode === "git" ? 1700 : 300});
      if (sentOf("map_know").length !== 1 || document.querySelector(".plate.fog-next, .plate.week-bracket")) log("snap:fail clearing mist kept the rim or restored weekly brackets");
      fixedAfterClear("clearing mist");
      document.querySelector(".sheet-close")?.click();

      const { introduce, clearIntroductions } = await import("./introduce.js");
      clearIntroductions();
      const fixedAfterIntro = fixedPlates();
      const introduction = document.getElementById("map-introduction");
      introduce("turn");
      await wait(100);
      if (introduction.textContent !== "Parts your agent works in light up as it works") log("snap:fail the turn introduction did not appear");
      fixedAfterIntro("showing the introduction");
      if (${mode === "git"}) {
        for (let i = 0; i < 80 && introduction.textContent; i++) await wait(100);
      }
      else {
        clearIntroductions();
        await wait(100);
      }
      if (introduction.textContent) log("snap:fail introduction line did not clear");
      fixedAfterIntro("clearing the introduction");
    }
    log("week live ok");`, {
    map_state: savedCheckout, map_week: quiet ? { ...base.map_week, start: { part: "lib", lines: 0, dependents: 2 } }
      : { ...week, session_parts_changed: mode === "sessions" ? 3 : 0 },
    ...(spotlit ? { sessions, selected: { session: sessions[0], agent: null }, map_place: { "hook/src/main.rs": ["app"] } } : {}),
    snapDone: "week live ok", motion: mode === "git" ? "full" : "reduce", map_know: savedCheckout.user, realTime: mode === "git",
  });
};

export const mapWeekMist = (): Fixture => {
  const clear = { ...savedCheckout, personal: false, next: null };
  const misted = { ...clear, user: { ...clear.user, tiers: { app: "core" } }, fog: { app: "thin" as const }, next: { part: "app", why: "the most changed since you caught up" } };
  return mapOpened(`
    ${draftHarness}
    const start = () => document.querySelector("#map-week:not([hidden]) button")?.textContent;
    const landState = async (state) => {
      answer("map_state", state);
      __snapEmit("map-landed", "/w/plotkeeper");
      await wait(300);
    };
    const geometry = fixedPlates();
    if (start() !== "Start with Store: 2 parts depend on it") log("snap:fail missing weekly start");
    await landState(${JSON.stringify(misted)});
    if (start() !== "Start with App shell: the most changed since you caught up") log("snap:fail mist did not replace weekly start: " + start());
    if (!document.querySelector(".plate[data-id=app].fog-next")) log("snap:fail the server's pick has no bright plate");
    geometry("mist appears");
    await landState(${JSON.stringify(clear)});
    if (start() !== "Start with Store: 2 parts depend on it") log("snap:fail clearing mist did not restore weekly start");
    geometry("mist clears");
    answer("map_week", ${JSON.stringify(base.map_week)});
    await landState(${JSON.stringify({ ...clear, commit: "quiet" })});
    if (start() || !document.getElementById("map-week").hidden) log("snap:fail the head line stayed visible in an empty week");
    geometry("Start with disappears");
    await landState(${JSON.stringify({ ...misted, commit: "quiet" })});
    if (start() !== "Start with App shell: the most changed since you caught up") log("snap:fail mist with an empty week has no starting part");
    geometry("Start with appears");
    log("week mist ok");`, {
    map_state: clear, map_week: { ...base.map_week, start: { part: "lib", lines: 0, dependents: 2 } },
    motion: "reduce", snapDone: "week mist ok",
  });
};

export const mapPersonal = (zoned = false): Fixture => {
  const build = zoned ? zonedDraftOf([...zonedParts, "src-lib"], { groups: zoneGroups("done", "checking") })
    : { ...checkedBuild, ready: false, groups: [group(["app", "cli", "lib"], "checking")], loose: ["new.ts"] };
  const part = zoned ? "core" : "app";
  const live = mapState({ ...savedCheckout, source: build.map, user: { ...savedCheckout.user, tiers: { [part]: "core" } }, unread: {}, next: null });
  const firstCommit = { commit: "abcdef123", strength: "thin" as const, pr: 42, why: ["1 file"], paths: ["src/app.ts"], lines: 2 };
  const secondCommit = { commit: "987654321", strength: "thin" as const, pr: null, why: ["1 file"], paths: ["src/entry.ts"], lines: 1 };
  const chapters = [{
    behaviour: "story", parts: [part], title: "The app opens saved records", flags: [],
    steps: [
      step("What landed", "The app can open saved records", "The app opens a saved record when it starts.", [part]),
      step("Also changed", "Startup now uses the saved entry", "The entry tells the app which record to open.", [part]),
    ],
  }];
  const story = {
    version: 1, part, fog: [firstCommit.commit, secondCommit.commit], written_at: 1, model: "opus", partial: false,
    brief: brief([], { title: chapters[0].title, chapters }),
  } satisfies StoredCatchUp;
  return mapOpened(`
    ${draftHarness}
    const body = document.getElementById("map-body");
    if (!body.querySelector(".map-drafting")) return log("snap:fail the build did not show first");
    if (body.querySelector(".map-drafting-finish, .map-setup, .map-drafting-loose") || document.getElementById("map-finish") ||
        body.textContent.includes("Not in any part")) return log("snap:fail old Finish controls are visible");
    button(document.getElementById("map-build"), "Details").click();
    const panel = document.getElementById("map-drafting-panel");
    const purpose = field("app", "purpose");
    purpose.focus();
    if (!${zoned}) {
      panel.style.maxHeight = "300px";
      panel.scrollTop = 180;
      const scroll = panel.scrollTop;
      await land(${JSON.stringify({ ...build, groups: [group(["app"], "done"), group(["cli", "lib"], "reviewer-failed", "Timed out")] })});
      if (!scroll || panel.scrollTop !== scroll || document.activeElement !== purpose) log("snap:fail stall moved a focused field " + [scroll, panel.scrollTop]);
    }
    purpose.value = "Still writing when Ready arrives";
    const ready = fixedPlates();
    answer("map_state", ${JSON.stringify({ ...savedCheckout, source: build.map })});
    await land(${JSON.stringify({ ...savedBuild, map: build.map })});
    ready();
    if (body.querySelector(".map-drafting") || !body.querySelector(".plate[data-id=app]")) return log("snap:fail Ready did not draw the live map");
    if (document.getElementById("map-ref").textContent !== "Kept on this machine" || !document.getElementById("map-commit").hidden) return log("snap:fail the Personal head is missing");
    if (!hintText(document.getElementById("map-ref"))?.includes("out of Git's view")) return log("snap:fail the Personal hint is missing");
    if (!document.getElementById("map-law-draft").hidden) return log("snap:fail a Law draft followed the save");
    await land(null);
    if (!panel.checkVisibility() || purpose !== document.activeElement || purpose.value !== "Still writing when Ready arrives") log("snap:fail Ready or its next redraw lost the focused editor");
    purpose.blur();
    if (document.querySelector("#map-sheet .sheet")) log("snap:fail Ready opened a sheet over a field being typed in");
    if (panel.checkVisibility()) log("snap:fail the panel stayed after leaving the Ready field");
    ready("leaving the Ready field");
    await wait(50);
    if (!sentOf("map_draft_edit").concat(sentOf("map_edit")).some((each) => JSON.stringify(each).includes("Still writing when Ready arrives"))) log("snap:fail the words typed at Ready were not saved");
    if (document.getElementById("map-ref").textContent !== "Kept on this machine" || !document.getElementById("map-commit").hidden) return log("snap:fail the Personal head needs the saved draft reply");
    const legend = document.getElementById("map-legend");
    const swatches = () => [...legend.querySelectorAll(".mist-swatch")].filter(node => node.checkVisibility());
    const intro = document.getElementById("map-introduction");
    const start = () => document.querySelector("#map-week:not([hidden]) button");
    const weeklyStart = "Start with Store: most of this week's changes, and 2 parts depend on it";
    if (legend.hidden || swatches().length || intro.textContent) return log("snap:fail mist explained before it arrived");
    const anyMistOrBand = () => body.querySelector(".plate.fog-thin, .plate.fog-thick, .plate-stale");
    if (anyMistOrBand()) return log("snap:fail Ready showed mist or a staleness band");
    // Let the saved map redraw on its own layout before measuring the mist update.
    const live = ${JSON.stringify(live)};
    answer("map_state", live);
    await land(null);
    document.getElementById("fit-map-button").click();
    await settled(body);
    const fixed = fixedPlates();
    if (!${zoned} && start()?.textContent !== weeklyStart) return log("snap:fail Ready did not show this week's starting part");
    const misted = ${JSON.stringify(mapState({
      ...live, commit: firstCommit.commit,
      user: { ...live.user, fog: { first: live.commit, processed: firstCommit.commit, parts: {}, reads: {}, misted: true } }, fog: { [part]: "thin" },
      next: { part, why: "the most changed since you caught up" },
      catch_ups: { [part]: { kind: "catch-up", ready: false, writing: false, failed: false } },
      unread: { [part]: { lines: 2, commits: [firstCommit] } },
    }))};
    answer("map_state", misted);
    await land(null);
    const mistWords = "Mist marks changes you haven't caught up on yet. Select a misted part to see what changed.";
    if (swatches().length !== 1 || !legend.innerText.includes("Mist: changes you haven't caught up on")) return log("snap:fail the Personal legend did not show one mist swatch");
    if (intro.textContent !== mistWords || hintText(swatches()[0]) !== mistWords) return log("snap:fail the first mist did not introduce itself");
    const mistedParts = [...body.querySelectorAll(".plate.fog-thin")].map(node => node.dataset.id);
    if (mistedParts.join() !== ${JSON.stringify(zoned ? "src-lib" : part)} || body.querySelector(".plate.fog-thick")) return log("snap:fail the Personal map misted the wrong plate: " + mistedParts);
    if (!${zoned} && start()?.textContent !== "Start with App shell: the most changed since you caught up") return log("snap:fail Start with did not name the misted part");
    fixed("the mist introduction");
    const unreadPart = misted.unread[${JSON.stringify(part)}];
    unreadPart.commits.push(${JSON.stringify(secondCommit)});
    unreadPart.lines += ${secondCommit.lines};
    misted.commit = misted.user.fog.processed = ${JSON.stringify(secondCommit.commit)};
    await land(null);
    ${zoned ? "" : `
    for (let i = 0; i < 80 && intro.textContent; i++) await wait(100);
    if (intro.textContent) return log("snap:fail the seen mist introduction did not clear");
    fixed("the end of the mist introduction");
    answer("map_state", { ...misted, note: "Another map update" });
    await land(null);
    if (intro.textContent) return log("snap:fail the seen mist introduction repeated");
    `}
    const sheet = document.getElementById("map-sheet");
    ${zoned ? `
    document.querySelector("#map .plate.zone[data-id=src-lib] .plate-open, #map .zone-frame[data-id=src-lib] .zone-head .plate-open").click();
    await wait(300);
    if (hintText(sheet.querySelector('[data-fold="parts"] summary')) !== "Its parts, and which have changes you haven't caught up on.") return log("snap:fail the Personal zone Parts hint");
    if (!sheet.textContent.includes("Caught up") || !sheet.textContent.includes("1 part has changes") || !sheet.textContent.includes("2 changes")) return log("snap:fail Personal zone rows omitted changes or caught-up state");
    ` : `
    start().click();
    await wait(300);
    const details = sheet.querySelector(".sheet-details");
    if (!hintText(details)?.includes("what changed")) return log("snap:fail the Personal Details hint");
    details.click();
    const catchUp = button(sheet, "Catch up");
    if (hintText(catchUp) !== "One story of what changed here since you caught up. Reading it to the end takes the mist off.") return log("snap:fail the Personal Catch up hint");
    const rows = [...sheet.querySelectorAll(".catch-up-source")];
    if (rows.length !== 2 || !rows[0].textContent.includes("#42") || !rows[0].querySelector(".path-link")?.textContent.includes("src/app.ts") ||
        !rows[1].textContent.includes("9876543") || !rows[1].querySelector(".path-link")?.textContent.includes("src/entry.ts") ||
        !sheet.textContent.includes("2 changes since you caught up") || !button(sheet, "Mark as caught up")) return log("snap:fail the Personal sheet omitted changes or catch-up words");
    answer("part_catch_up", ${JSON.stringify(story)});
    answer("part_catch_up_done", null);
    document.hasFocus = () => true;
    catchUp.click();
    await wait(750);
    const next = document.getElementById("brief-next");
    if (!next?.checkVisibility()) return log("snap:fail Catch up did not open its story");
    if (sentOf("part_catch_up_done").length) return log("snap:fail opening the catch-up counted as reading it");
    next.click();
    for (let i = 0; i < 30 && !sentOf("part_catch_up_done").length; i++) await wait(100);
    const done = sentOf("part_catch_up_done");
    if (done.length !== 1 || done[0].part !== "app" || done[0].fog.join() !== "abcdef123,987654321") return log("snap:fail reading the last step did not finish this catch-up");
    answer("map_state", { ...live, commit: misted.commit, user: misted.user });
    await land(null);
    document.getElementById("brief-next").click();
    await wait(300);
    if (start()?.textContent !== weeklyStart) return log("snap:fail Start with did not return to this week's part");
    if (anyMistOrBand()) return log("snap:fail the map kept mist or showed a staleness band");
    document.querySelector("#map .plate[data-id=app] .plate-open").click();
    await wait(300);
    if (sheet.querySelector(".catch-up-caught")?.textContent !== "Caught up" || sheet.querySelector(".sheet-stale")) return log("snap:fail the part did not show Caught up without a band");
    `}
    log("personal map ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_week: week,
    map_draft: build,
    budget: 12000,
    motion: zoned ? "reduce" : "full",
    realTime: !zoned,
    snapDone: "personal map ok",
  });
};

// The same controls before and after Build. Use rendered boxes so a transform
// on an old or detached world cannot pass. Reduced motion makes Fit immediate.
export const mapFirstCamera = (): Fixture => {
  const doc = JSON.parse(mapScanOf().map);
  doc.parts = Array.from({ length: 12 }, (_, i) => ({ ...doc.parts[0], id: "area" + i, name: "Area " + i, paths: ["area" + i + "/"] }));
  doc.links = [];
  const map = JSON.stringify(doc);
  return mapOpened(`
    ${draftHarness}
    const canvas = document.querySelector("#map-body .map-canvas");
    if (!canvas) return log("snap:fail scan has no map canvas");
    const expected = ${JSON.stringify(process.env.SNAP_SCROLLBARS ?? null)};
    if (expected) {
      const probe = document.body.appendChild(document.createElement("div"));
      probe.style.cssText = "position:absolute;width:100px;height:50px;overflow:scroll";
      const actual = probe.offsetWidth > probe.clientWidth ? "classic" : "overlay";
      probe.remove();
      if (actual !== expected) log("snap:fail Chrome drew " + actual + " scrollbars instead of " + expected);
    }
    const first = () => canvas.querySelector(".plate").getBoundingClientRect();
    const area = canvas.getBoundingClientRect();
    const bar = document.querySelector(".map-scan-card").getBoundingClientRect();
    if (bar.top < area.top || bar.height > 80 || bar.width > area.width) log("snap:fail scan bar does not fit one line");
    const plates = [...canvas.querySelectorAll(".plate")];
    if (plates.length !== 12) return log("snap:fail expected twelve plates");
    for (const node of plates) {
      const b = node.getBoundingClientRect();
      if (b.top < bar.bottom || b.bottom > area.bottom || b.left < area.left || b.right > area.right) log("snap:fail clipped " + node.dataset.id + " at " + innerWidth);
    }
    const navigate = (stage) => {
      if (!canvas.isConnected) return log("snap:fail canvas replaced at " + stage);
      if (!["clip", "hidden"].includes(getComputedStyle(canvas).overflowX) || document.documentElement.scrollWidth > innerWidth) log("snap:fail horizontal scroll at " + stage);
      const start = first();
      for (const [type, dx] of [["pointerdown", 0], ["pointermove", 60], ["pointerup", 60]]) {
        canvas.dispatchEvent(new PointerEvent(type, { bubbles: true, clientX: 10 + dx, clientY: 400, pointerId: 1, button: 0, isPrimary: true }));
      }
      if (Math.abs(first().x - start.x - 60) > 1) log("snap:fail pan at " + stage);
      const zoom = (ctrlKey) => {
        const before = first().width;
        const wheel = new WheelEvent("wheel", { bubbles: true, cancelable: true, deltaY: -50, ctrlKey });
        canvas.dispatchEvent(wheel);
        if (!wheel.defaultPrevented || first().width <= before) log("snap:fail zoom at " + stage);
      };
      zoom(false);
      document.getElementById("fit-map-button").click();
      if (Math.abs(first().x - start.x) > 1 || canvas.querySelector(".map-world").getAnimations().length) log("snap:fail Fit did not settle immediately at " + stage);
      const fitted = fixedPlates();
      zoom(true);
      canvas.dispatchEvent(new KeyboardEvent("keydown", { code: "Digit0", key: "0", bubbles: true }));
      fitted("0 on " + stage);
    };
    navigate("scan");
    const fixed = fixedPlates();
    button(document, "Build my map").click();
    await wait(400);
    if (!document.querySelector(".map-drafting")) return log("snap:fail missing build");
    fixed("Build");
    navigate("build");
    const rightmost = [...canvas.querySelectorAll(".plate")].sort((a, b) => b.getBoundingClientRect().right - a.getBoundingClientRect().right)[0];
    const move = area.right - 12 - rightmost.getBoundingClientRect().right;
    for (const [type, dx] of [["pointerdown", 0], ["pointermove", move], ["pointerup", move]]) {
      canvas.dispatchEvent(new PointerEvent(type, { bubbles: true, clientX: 10 + dx, clientY: 400, pointerId: 1, button: 0, isPrimary: true }));
    }
    const before = rightmost.getBoundingClientRect();
    rightmost.querySelector(".plate-open").click();
    const panel = document.getElementById("map-drafting-panel");
    const after = rightmost.getBoundingClientRect();
    const head = card(rightmost.dataset.id).querySelector("details[open] > summary");
    if (!panel.checkVisibility() || !head || document.activeElement !== head || panel.getAnimations().length) log("snap:fail plate did not open its row immediately under reduced motion");
    const edge = panel.getBoundingClientRect().left;
    if (before.right <= edge || after.right > edge || after.left < area.left || after.width !== before.width || after.y !== before.y) log("snap:fail plate not revealed beside panel " + JSON.stringify({ before, after, edge }));
    const revealed = fixedPlates();
    button(document.getElementById("map-build"), "Details").click();
    revealed("closing after reveal");
    log("first camera ok");`, {
    motion: "reduce", map_state: mapState({ status: "none", source: null, from: null }),
    map_scan: mapScanOf({ map, placements: [] }),
    map_draft_start: draftOf([], { map, groups: [group(doc.parts.map((part: { id: string }) => part.id), "writing")] }),
    snapDone: "first camera ok",
  });
};

// #1452: a name takes two lines at most, its plate grows around a fixed centre, and nothing meets anything else, at every band and just
// either side of the one-line limit. Drawn with the brief's camera, which can go below the wheel's floor. Ends on the fitted map.
const nameChecks = (oneLineBelow: number) => `
    {
      const { lendCamera, giveCameraBack } = await import("./map.js");
      const world = document.querySelector("#map-body .map-world");
      const all = (selector) => [...world.querySelectorAll(selector)].filter((node) => node.checkVisibility());
      const box = (node) => node.getBoundingClientRect();
      const meets = (x, y) => Math.min(x.right, y.right) - Math.max(x.left, y.left) > 0.1 && Math.min(x.bottom, y.bottom) - Math.max(x.top, y.top) > 0.1;
      const within = (x, y) => x.left >= y.left - 0.1 && x.right <= y.right + 0.1 && x.top >= y.top - 0.1 && x.bottom <= y.bottom + 0.1;
      const plates = all(".plate"), names = plates.map((plate) => plate.querySelector(".plate-name"));
      const corner = (node) => node.querySelector(".plate-edge.north.west"), ink = (node) => getComputedStyle(corner(node), "::after").backgroundColor;
      const centres = {}, whole = new Set();
      let grown = 0;
      for (const scale of [0.24, ${oneLineBelow} - 0.001, ${oneLineBelow}, 0.34, 0.399, 0.4, 0.45, 0.499, 0.5, 0.649, 0.65, 0.85, 12 / 14, 0.959, 0.96, 1, 1.25]) {
        lendCamera({ x: 40, y: 40, scale });
        const say = (words) => log("snap:fail names at " + scale + ": " + words);
        const boxes = plates.map(box), overview = scale < 12 / 14;
        const frames = all(".zone-frame").map((node) => ({ box: box(node), head: box(node.querySelector(".zone-head")) }));
        plates.forEach((plate, i) => {
          const at = boxes[i], id = plate.dataset.id, name = names[i], text = box(name);
          const twin = boxes.findIndex((other, j) => j > i && meets(at, other));
          if (twin >= 0) say(id + " meets " + plates[twin].dataset.id);
          if (frames.some(({ head }) => meets(at, head))) say(id + " reaches a zone's header");
          if (frames.length && !frames.some((frame) => within(at, frame.box))) say(id + " leaves its zone");
          const centre = [(at.left + at.right) / 2, (at.top + at.bottom) / 2].map((each) => (each - 40) / scale);
          const area = box(world.parentElement);
          centre[0] -= area.left / scale; centre[1] -= area.top / scale;
          centres[id] ??= centre;
          if (centre.some((each, j) => Math.abs(each - centres[id][j]) > 0.6)) say(id + " moved from " + centres[id] + " to " + centre);
          const height = at.height / scale;
          if (height < 75.9) say(id + " is only " + height + " high");
          if (height > 77) grown++;
          const lines = name.clientHeight / parseFloat(getComputedStyle(name).lineHeight);
          if (lines > (scale < ${oneLineBelow} ? 1.1 : 2.1)) say(id + " has " + lines + " lines");
          if (!within(text, at)) say(id + "'s name passes its plate");
          if (parseFloat(getComputedStyle(name).fontSize) * scale < 11.999) say(id + "'s name is below 12 px");
          if (overview && Math.abs((text.top + text.bottom - at.top - at.bottom) / 2) > 1) say(id + "'s name is not in the middle");
          const cut = name.scrollWidth > name.clientWidth + 1 || name.scrollHeight > name.clientHeight + 1;
          if (cut && whole.has(id)) say(id + " was whole further out and is cut");
          if (!cut) whole.add(id);
          if (cut && id === "area10" && scale >= 0.5) say("a name of 34 characters is cut");
          const opener = plate.querySelector(".plate-open");
          const hint = document.getElementById(opener.getAttribute("interestfor") ?? opener.getAttribute("data-hint"));
          if (!hint?.textContent.includes(name.textContent)) say(id + "'s hint lacks its name");
          for (const mark of plate.querySelectorAll(".session-badge, .law-broken")) if (mark.checkVisibility()) {
            if (meets(text, box(mark))) say(id + "'s " + mark.className + " covers its name");
            if (overview && boxes.some((other, j) => j !== i && meets(other, box(mark)))) say(id + "'s " + mark.className + " reaches another plate");
          }
          const dot = getComputedStyle(opener, "::after");
          const dotSize = parseFloat(dot.inlineSize) * (parseFloat(dot.scale) || 1);
          if (dot.content !== "none" && text.right > at.right - (parseFloat(dot.right) + dotSize) * scale + 0.1 && text.top < at.top + (parseFloat(dot.top) + dotSize) * scale - 0.1) say(id + "'s dot covers its name");
          if (corner(plate) && ink(plate) !== "rgba(0, 0, 0, 0)") say(id + " has a resize mark at rest");
        });
        const matrix = world.querySelector(".map-links").getScreenCTM();
        const landings = [...boxes, ...frames.map((frame) => frame.box)];
        for (const line of all(".map-links line.link")) for (const end of ["1", "2"]) {
          const p = new DOMPoint(line["x" + end].baseVal.value, line["y" + end].baseVal.value).matrixTransform(matrix);
          if (!landings.some((at) => p.x >= at.left - 1 && p.x <= at.right + 1 && p.y >= at.top - 1 && p.y <= at.bottom + 1)) say(line.dataset.link + " ends beside its plate");
        }
      }
      if (!grown) log("snap:fail no plate grew for its name");
      const control = world.querySelector(".plate-resize");
      if (control) for (const scale of [0.24, 0.5, 1.25]) {
        lendCamera({ x: 40, y: 40, scale });
        control.focus({ preventScroll: true });
        if (ink(control) === "rgba(0, 0, 0, 0)") log("snap:fail at " + scale + " a focused resize control shows no marks");
        control.blur();
      }
      giveCameraBack();
      const camera = () => world.style.transform;
      const fit = document.getElementById("fit-map-button");
      fit.click();
      const first = camera();
      fit.click();
      if (camera() !== first) log("snap:fail Fit pressed twice moved from " + first + " to " + camera());
    }`;

// 40 parts in 5 zones with 60-character names, but Area 10's 34, which two lines hold.
const longNames = () => {
  const doc = JSON.parse(mapScanOf().map);
  const zones = Array.from({ length: 5 }, (_, i) => ({
    id: "zone" + i, name: ("Zone " + i + " · User-facing workflows and supporting services").padEnd(60, "–"),
    caption: "One area of the project", purpose: "Groups related parts.",
  }));
  const parts = Array.from({ length: 40 }, (_, i) => ({
    ...doc.parts[0], id: "area" + i, zone: zones[Math.floor(i / 8)].id,
    name: i === 10 ? "Area 10 · Integration and settings" : ("Area " + i + " · Integration and configuration for this part").padEnd(60, "–"),
    caption: "Coordinates the work of this part", purpose: "Does the work of this part.", paths: ["area" + i + "/"],
  }));
  const map = JSON.stringify({
    ...doc, parts, zones,
    links: zones.slice(1).map((_, i) => ({ id: "link" + i, from: parts[i * 8].id, to: parts[(i + 1) * 8].id, kind: "import" })),
    laws: [{ id: "area-law", on: "area0", text: "A part keeps its own records.", backing: "trust" }],
  });
  return { parts, zones, map };
};

/** #1452: the same names on the scan, on a live map without zones, whose one-line limit is lower, and on closed zones' plates. */
export const mapSemanticZoomNames = (on: "scan" | "flat" | "closed"): Fixture => {
  const { parts, map } = longNames();
  const flat = JSON.stringify({ ...JSON.parse(map), zones: [], parts: parts.map(({ zone: _, ...part }) => part) });
  return mapOpened(`
    if (document.querySelectorAll("#map-body .plate").length !== ${on === "closed" ? 5 : 40}) return log("snap:fail the plates drawn");
    ${nameChecks(on === "scan" ? 0.4 : 0.33)}
    log("names ok");`, {
    motion: "reduce", snapDone: "names ok",
    ...(on === "scan" ? { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf({ placements: [], map, files: Object.fromEntries(parts.map(({ id }) => [id, 3])) }) }
      : { map_state: mapState({ source: on === "flat" ? flat : map, user: { positions: {}, tiers: {} }, fog: { area0: "thick" }, ci: { ...brokenCi, parts: ["area0"] } }),
        sessions: busySessions(), map_place: { ...busyPlace(), "hook/src/main.rs": parts.map(({ id }) => id) } }),
  });
};

// One organically laid-out document at both acceptance sizes, in the draft and on the live map.
export const mapSemanticZoom = (building: boolean): Fixture => {
  const { parts, zones, map } = longNames();
  const state = mapState({
    source: map, user: { positions: {}, tiers: {}, open: zones.map(({ id }) => id) },
    fog: { area0: "thick" }, not_verified: { area0: "Needs another look" },
    ci: { ...brokenCi, parts: ["area0"] },
  });
  // Zone 0's plates say each word of the plate table (#1471) but "Being checked", which the parts after them say; the zones' heads say each
  // word of an unchecked text, and "Paused".
  const undescribed = ["area0", "area3", "area9"];
  const zoned = (zone: string, state: MapDraftState, redraft = false) => ({ ...group([], state, null, redraft), zones: [zone] });
  const draft = draftOf([], {
    map: JSON.stringify({ ...JSON.parse(map), parts: parts.map((part) => (undescribed.includes(part.id) ? { ...part, purpose: "Not yet described." } : part)) }),
    verdicts: { area1: verdict("area1", "overreach"), area5: verdict("area5", "overreach"), zone1: verdict("zone1", "overreach") },
    settled: ["area4"],
    groups: [group(["area0"], "writer-failed", "Fixture failure"), group(["area1"], "done"), group(["area2", "area3"], "reviewer-failed", "Fixture failure"),
      group(["area5", "area6", "area7"], "done"), group(["area5"], "writing", null, true), group(["area6"], "checking", null, true),
      { ...group(["area8"], "checking"), run: "held" }, group(["area9"], "writing"), group(["area4", ...parts.slice(10).map(({ id }) => id)], "checking"),
      zoned("zone0", "checking"), zoned("zone1", "writing", true), zoned("zone2", "checking", true), zoned("zone3", "done"), { ...zoned("zone4", "checking"), run: "held" }],
  });
  const words = ["Writing failed", "Flagged: overreach", "Checking failed", "Not described", "Reviewed by you", "Being corrected", "Being shortened", "Not checked", "Paused", "Being written…"];
  const zoneWords = ["Being checked", "Being corrected", "Being shortened", "Not checked", "Paused"];
  const paused = { paused: "Claude hit its usage or rate limit", queued: 1, runs: [{ id: "held", kind: "first-map" as const, state: "queued" as const, held: true, at: 1, outcome: null, line: null, denials: [], prompt: null }] };
  const sessions = busySessions();
  return mapOpened(`
    const building = ${building};
    const canvas = document.querySelector("#map-body .map-canvas");
    const world = canvas.firstElementChild;
    const view = () => new DOMMatrixReadOnly(getComputedStyle(world).transform);
    const fit = view();
    const bounds = canvas.getBoundingClientRect();
    const zoom = (scale) => canvas.dispatchEvent(new WheelEvent("wheel", { ctrlKey: true,
      cancelable: true, deltaY: -Math.log(scale / view().a) / 0.012,
      clientX: bounds.x + bounds.width / 2, clientY: bounds.y + bounds.height / 2 }));
    const plates = [...world.querySelectorAll(".plate")];
    const frames = [...world.querySelectorAll(".zone-frame")];
    const titles = [...world.querySelectorAll(".plate-name")];
    const intersects = (a, b) => {
      const x = a.getBoundingClientRect(), y = b.getBoundingClientRect();
      return Math.min(x.right, y.right) > Math.max(x.left, y.left) && Math.min(x.bottom, y.bottom) > Math.max(x.top, y.top);
    };
    const overlap = (nodes) => nodes.some((a, i) => nodes.slice(i + 1).some((b) => intersects(a, b)));
    const shown = (selector) => [...world.querySelectorAll(selector)].filter((node) => node.checkVisibility());
    const marks = ".plate-state, .plate-count, .law-mark, .spot-chip, .plate-unverified";
    if (plates.length !== 40 || frames.length !== 5 || titles.length !== 45) return log("snap:fail expected forty plates and five frames");
    const boxes = frames.map((node) => node.getBoundingClientRect());
    const span = (start, end) => (Math.max(...boxes.map((box) => box[end])) - Math.min(...boxes.map((box) => box[start]))) / fit.a;
    const whole = Math.min((bounds.width - 64) / span("left", "right"), (bounds.height - 64) / span("top", "bottom"), 1.25);
    if (Math.abs(fit.a - Math.max(0.5, whole)) > 0.001) log("snap:fail first frame scale " + fit.a + ", whole fit " + whole);
    if (whole < 0.5) {
      const left = Math.min(...frames.map((node) => node.getBoundingClientRect().left));
      const top = Math.min(...frames.map((node) => node.getBoundingClientRect().top));
      if (Math.abs(left - bounds.left - 32) > 1 || Math.abs(top - bounds.top - 32) > 1) log("snap:fail oversized first frame is not anchored");
    }
    const sizeAt = (selector) => shown(selector)[0]?.getBoundingClientRect().height;
    const fog = world.querySelector(".fog-thick .plate-fog");
    const blurAt = () => parseFloat(/0px 0px ([\\d.]+)px/.exec(getComputedStyle(fog).boxShadow)?.[1]) * view().a;
    const failures = () => ["writer-failed", "reviewer-failed", "flagged"].map((stage) => {
      const opener = world.querySelector("." + stage + " .plate-open");
      if (!opener) return 0;
      return parseFloat(getComputedStyle(opener, "::after").inlineSize) * view().a;
    });
    if (building) {
      const said = (nodes) => JSON.stringify(nodes.map((node) => node.querySelector(".plate-state").textContent));
      if (said(plates.slice(0, 10)) !== ${JSON.stringify(JSON.stringify(words))} || said(frames) !== ${JSON.stringify(JSON.stringify(zoneWords))}) log("snap:fail the words are " + said(plates.slice(0, 10)) + said(frames));
      // Area 3's writer left it out: its group's failed check is not its own.
      if (getComputedStyle(plates[3].querySelector(".plate-open"), "::after").content !== "none") log("snap:fail a part left out has the failure dot");
    }
    zoom(1);
    const badgeSize = sizeAt(".session-badge.needs-you");
    const failedSize = sizeAt(".law-broken");
    const fogSize = fog ? blurAt() : 0;
    const draftSizes = building ? failures() : [];
    if (!building && (!badgeSize || !failedSize || !fogSize || !shown(".plate-unverified").length || !shown(".law-mark").length)) {
      log("snap:fail live fixture lacks its session badge, broken law, fog, unverified mark or law");
    }
    const held = (measured, reference) => Number.isFinite(measured) && measured >= reference * 0.98 && measured <= reference * 1.33;
    for (const [scale, captions] of [[1, building ? 40 : 45], [0.9, building ? 37 : 40], [0.66, 0], [0.51, 0], [0.41, 0]]) {
      zoom(scale);
      const outsideZone = plates.some((plate, i) => frames.some((frame, j) => j !== Math.floor(i / 8) && intersects(plate, frame)));
      if (overlap(plates) || overlap(frames) || outsideZone) log("snap:fail layout overlaps at " + scale);
      if (shown(".plate-caption").length !== captions) log("snap:fail caption count at " + scale + ": " + shown(".plate-caption").length);
      if (scale < 12 / 14 && shown(marks).length) log("snap:fail secondary marks visible at " + scale);
      // #1474: an unchecked plate says so wherever captions show, and nowhere else.
      if (building && shown(".plate-state.unsettled").length !== (scale < 12 / 14 ? 0 : 39)) log("snap:fail unchecked words at " + scale + ": " + shown(".plate-state.unsettled").length);
      {
        const got = building ? failures() : [sizeAt(".session-badge.needs-you"), sizeAt(".law-broken")];
        const normal = building ? draftSizes : [badgeSize, failedSize];
        if (normal.some((size) => !size)) log("snap:fail now mark missing at detail");
        if (got.some((size, i) => !held(size, normal[i]))) {
          log("snap:fail now mark size at " + scale + ": " + JSON.stringify({ got, normal }));
        }
      }
      if (!building) {
        // The mist stays by its plate: never wider on screen than at reading size, nor gone.
        if (!(blurAt() <= fogSize * 1.02 && blurAt() >= fogSize * 0.5)) log("snap:fail mist blur at " + scale + " is " + blurAt() + ", at reading size " + fogSize);
        for (const badge of shown(".session-badge")) {
          const digits = document.createRange();
          digits.selectNodeContents(badge);
          const [text, box] = [digits.getBoundingClientRect(), badge.getBoundingClientRect()];
          if (Math.abs((text.left + text.right - box.left - box.right) / 2) > 0.5) log("snap:fail at " + scale + " the badge's " + badge.textContent + " is off its middle");
          // Its list opens above or under the row (\`.list-anchor\`), so the row holds the whole badge.
          const row = badge.parentElement.getBoundingClientRect();
          if (row.top > box.top + 0.5 || row.bottom < box.bottom - 0.5) log("snap:fail at " + scale + " the badge is taller than the row its list opens from");
        }
      }
      // #1471: a word never runs over the name beside it, however long.
      if (building) {
        for (const state of shown(".plate-state:not(.visually-hidden)")) {
          if (intersects(state, state.parentElement.querySelector(".plate-name"))) log("snap:fail at " + scale + " " + state.textContent + " runs over " + state.parentElement.querySelector(".plate-name").textContent);
        }
      }
      for (const title of titles) {
        const style = getComputedStyle(title);
        const opener = title.closest("button");
        const hint = document.getElementById(opener.getAttribute("interestfor") ?? opener.getAttribute("data-hint"));
        if (!title.checkVisibility() || !hint?.textContent.includes(title.textContent) || style.textOverflow !== "ellipsis") log("snap:fail title or full hint at " + scale + ": " + title.textContent);
      }
      for (const node of shown(".plate-name, .plate-caption, .plate-state, .plate-count, .plate-unverified, .session-badge")) {
        const style = getComputedStyle(node);
        const size = parseFloat(style.fontSize) * (parseFloat(style.scale) || 1) * view().a;
        if (size < 11.999) log("snap:fail text below 12 px at " + scale + ": " + size + " " + node.textContent);
      }
    }
    const observer = new MutationObserver(() => {});
    observer.observe(world, { subtree: true, attributes: true, attributeFilter: ["class", "data-zoom-band"] });
    const original = titles.map((title) => getComputedStyle(title).fontSize).join();
    zoom(0.42);
    if (observer.takeRecords().length || original !== titles.map((title) => getComputedStyle(title).fontSize).join() || Math.abs(view().a - 0.42) > 0.001) {
      log("snap:fail wheel within a band changed a class, band or text layout");
    }
    observer.disconnect();
    ${nameChecks(0.4)}
    if (!building) {
      ${openBrief()}
      await wait(300);
      // Use the live brief's camera port to exercise the same light at each band.
      const { lendCamera, giveCameraBack } = await import("./map.js");
      const light = () => document.querySelector("#map-body .light-trail");
      if (!light()) return log("snap:fail the live brief did not light its link");
      for (const scale of [1, 0.9, 0.66, 0.51, 0.41, 0.24]) {
        lendCamera({ x: 0, y: 0, scale });
        const width = light()?.checkVisibility() ? parseFloat(getComputedStyle(light()).strokeWidth) * scale : 0;
        if (!held(width, 2)) log("snap:fail PR brief light at " + scale + " measured " + width + " px");
      }
      giveCameraBack();
    }
    if (building) {
      // Zone 0 at full size in the canvas's corner, for the picture and the contrast pass: the zoom's fixed point that takes it there.
      const corner = frames[0].getBoundingClientRect();
      const grow = 1 / view().a;
      const fixed = (from, to) => (grow * from - to) / (grow - 1);
      canvas.dispatchEvent(new WheelEvent("wheel", { ctrlKey: true, cancelable: true, deltaY: -Math.log(grow) / 0.012, clientX: fixed(corner.left, bounds.left + 16), clientY: fixed(corner.top, bounds.top + 16) }));
    }
    log("semantic zoom ok");`, {
    contrast: building,
    motion: "reduce", map_state: building ? mapState({ status: "none", source: null, from: null, runs: paused }) : state,
    ...(building ? { map_draft: draft } : {
      sessions, selected: { session: sessions[6], agent: null },
      map_place: { ...busyPlace(), "hook/src/main.rs": ["area0"] },
      pr_brief: briefOf([step("Now", "Areas work together", "The first area calls the second.", ["area0", "area8"], { hops: [["link0", false]] })]),
    }),
    snapDone: "semantic zoom ok",
  });
};

// Stop after one group saves the map. The head offers the ordinary Update map estimate without starting a run.
export const mapStopped = (): Fixture => {
  const partial = draftOf(["app"], { groups: [group(["app"], "checking"), group(["cli", "lib"], "writing")] });
  const edited = draftOf(["app"], { groups: partial.groups }, { app: { caption: "My app" } });
  const stopped = { ...savedBuild, map: edited.map };
  return {
    ...list(),
    realTime: true,
    snapScript: `
    const wait = (ms) => new Promise(done => setTimeout(done, ms));
    const until = async (shown) => {
      const end = performance.now() + 5000;
      while (!shown() && performance.now() < end) await new Promise(requestAnimationFrame);
    };
    await until(() => document.querySelector(".map-drafting-panel"));
    ${draftHarness}
    document.getElementById("build-details").click();
    const stop = button(document.querySelector(".map-drafting-panel"), "Stop");
    if (!stop) return log("snap:fail no Stop while writing");
    // Committing the open field on the way to Stop must not race the save.
    const send = window.fetch;
    window.fetch = async (url, init) => {
      if (url === "/api/map_draft_edit") {
        await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
        ready("Stop before the edit reply");
      }
      return send(url, init);
    };
    answer("map_draft_edit", ${JSON.stringify(edited)});
    const caption = field("app", "caption");
    caption.value = "My app";
    caption.dispatchEvent(new Event("change"));
    answer("map_draft_stop", ${JSON.stringify(stopped)});
    answer("map_draft", ${JSON.stringify(stopped)});
    answer("map_state", ${JSON.stringify(mapState({ from: "checkout", source: stopped.map, personal: true }))});
    // #1383: the draft is fitted to its canvas by now, without waiting for a frame, so no late refit can move the plates at Stop.
    const area = document.querySelector(".map-drafting .map-canvas").getBoundingClientRect();
    const plates = [...document.querySelectorAll(".map-drafting .plate")].map((node) => node.getBoundingClientRect());
    const middle = (Math.min(...plates.map((box) => box.left)) + Math.max(...plates.map((box) => box.right))) / 2;
    if (Math.abs(middle - (area.left + area.right) / 2) > 1) return log("snap:fail the draft is not fitted to its canvas: " + middle + " in " + area.left + ".." + area.right);
    // #1349: close the session panel and press Stop in the same task.
    // Hold the edit across a resize delivery before the save can start.
    if (!document.body.classList.contains("panel-open")) return log("snap:fail missing session panel");
    document.dispatchEvent(new KeyboardEvent("keydown", { code: "KeyM", key: "m", metaKey: true, shiftKey: true, bubbles: true }));
    const ready = fixedPlates();
    stop.focus({ preventScroll: true });
    stop.click();
    await until(() => document.querySelector("#map-body > .map-canvas .plate"));
    ready();
    const order = sent.map(([command]) => command).filter((c) => c === "map_draft_edit" || c === "map_draft_stop");
    if (order.join() !== "map_draft_edit,map_draft_stop") return log("snap:fail Stop overtook the edit: " + order);
    const chip = document.querySelector("#map-drifted button");
    if (!chip?.checkVisibility() || chip.textContent !== "2 parts not written yet · Finish writing") return log("snap:fail missing Finish writing: " + chip?.textContent);
    if (sentOf("map_draft_stop").length !== 1 || document.querySelector(".map-drafting")) return log("snap:fail Stop did not go live once");
    answer("map_update_scope", ${JSON.stringify({ ...updateScope, parts: [{ id: "cli", new: true, files: 1 }, { id: "lib", new: true, files: 2 }] })});
    chip.click();
    await until(() => document.querySelector("#map-update .map-update-line"));
    const estimate = document.getElementById("map-update");
    if (estimate.hidden || chip.getAttribute("aria-expanded") !== "true" || !estimate.querySelector(".map-update-line") ||
        !estimate.textContent.includes("Cli · new") || !estimate.textContent.includes("Lib · new") ||
        sentOf("map_update_scope").length !== 1 || sentOf("map_update_start").length) return log("snap:fail Finish writing did not open just the estimate: " + estimate.textContent);
    button(estimate, "Not now").click();
    await wait(200);
    log("stopped map ok");`,
    map_state: mapState({ status: "none", source: null, from: null }),
    map_draft: partial,
    snapDone: "stopped map ok",
  };
};

const saveFailure = { ...checkedBuild, save: { state: "failed", why: "The checkout is read-only." } } satisfies MapDraft;
export const mapDraftSaveFailed = (): Fixture =>
  mapOpened(`
    ${draftHarness}
    const body = document.getElementById("map-body");
    const retry = button(body, "Retry");
    const stop = document.getElementById("build-stop");
    if (!stop.checkVisibility() || stop.getAttribute("aria-disabled") !== "true") log("snap:fail Stop should stay visible but unavailable once saving began");
    if (!body.querySelector(".map-drafting") || !retry || !body.textContent.includes("Could not save your map. The checkout is read-only.")) return log("snap:fail the failed save is missing");
    if (!retry.checkVisibility() || document.querySelector(".build-attention").innerText !== "Waiting for you · your map was not saved") log("snap:fail a failed save did not open at Retry");
    if (document.getElementById("map-ref").textContent.includes("Kept on this machine")) return log("snap:fail a failed save shows as saved");
    if ([...body.querySelectorAll(".plate-state")].map((node) => node.textContent).join() !== "Not checked,Not checked,Not checked") log("snap:fail parts with no verdict after a failed save do not say Not checked");
    // #1350: no empty slot before the head's first item. Width, not checkVisibility(), which is true for a zero-width span.
    const head = document.querySelector(".map-head");
    const first = [...head.children].find((item) => item.getBoundingClientRect().width > 0);
    const gap = first.getBoundingClientRect().left - head.getBoundingClientRect().left - parseFloat(getComputedStyle(head).paddingLeft);
    if (Math.abs(gap) > 1) return log("snap:fail the map head starts with a " + gap + "px gap before " + (first.id || first.className));
    answer("map_draft_retry_save", ${JSON.stringify(savedBuild)});
    answer("map_draft", ${JSON.stringify(savedBuild)});
    answer("map_state", ${JSON.stringify(savedCheckout)});
    retry.focus();
    await __snapKey("Enter");
    await wait(400);
    if (sentOf("map_draft_retry_save").length !== 1 || body.querySelector(".map-drafting")) return log("snap:fail Retry did not redraw the saved map");
    if (!document.activeElement?.matches(".map-canvas:focus-visible")) return log("snap:fail Retry lost keyboard focus when the map went live");
    await land(${JSON.stringify(saveFailure)});
    if (!body.querySelector(".map-drafting")) return log("snap:fail checkout bytes from a failed save show as a live map");
    // A write that failed leaves no file. A Retry that fails again: the read the server's notice brings answers first, so the Retry's own
    // reply is stale. Retry comes back.
    answer("map_state", ${JSON.stringify(mapState({ status: "none", source: null, from: null }))});
    await land(${JSON.stringify(saveFailure)});
    const prompt = window.fetch;
    window.fetch = async (url, init) => {
      const reply = prompt(url, init);
      if (url === "/api/map_draft_retry_save") await wait(300);
      return reply;
    };
    answer("map_draft_retry_save", ${JSON.stringify(saveFailure)});
    button(body, "Retry").click();
    await land(${JSON.stringify(saveFailure)});
    await wait(300);
    const again = button(body, "Retry");
    if (!again || again.getAttribute("aria-disabled") === "true" || body.textContent.includes("Saving your map…")) return log("snap:fail Retry stays busy after a newer read");
    log("save failure ok");`, { map_state: savedCheckout, map_draft: saveFailure, realKeys: true, snapDone: "save failure ok" });

/**
 * A map that appears during the build wins (#1268): the server ends the build and says so once. The page draws the map that appeared, says
 * why the build was not saved, once, and offers nothing that would replace that map.
 */
const savingBuild = { ...checkedBuild, save: { state: "saving" } } satisfies MapDraft;
const theirs = mapState({ from: "checkout" });
export const mapDraftAppeared = (): Fixture =>
  mapOpened(`
    ${draftHarness}
    const body = document.getElementById("map-body");
    const notice = document.getElementById("error-toast");
    if (!body.querySelector(".map-drafting")) return log("snap:fail the build is not shown while it saves");
    answer("map_state", ${JSON.stringify(theirs)});
    await land(${JSON.stringify({ ...checkedBuild, save: { state: "appeared" } })});
    if (body.querySelector(".map-drafting")) return log("snap:fail the build stays after a map appeared");
    if (!body.querySelector(".map-canvas .plate[data-id=shell]")) return log("snap:fail the map that appeared is not drawn");
    const said = "A map appeared in this project, so your build was not saved";
    if (notice.hidden || !notice.textContent.startsWith(said)) return log("snap:fail the notice is missing: " + notice.textContent);
    if (button(body, "Retry") || button(body, "Restore your map") || button(body, "Discard")) return log("snap:fail something offers to replace the map");
    await land(null);
    if (notice.hidden || notice.querySelector(".name")?.textContent !== said) return log("snap:fail the notice repeats or goes: " + notice.textContent);
    log("appeared ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_draft: savingBuild, snapDone: "appeared ok" });

// The map head’s actions and Start over’s confirmation.
export const mapMenu = (): Fixture =>
  mapBaseOf(`
    {
    ${draftHarness}
    const more = document.getElementById("map-more");
    if (!more || more.hidden || document.querySelector(".map-head > #keep-current-button")) return log("snap:fail the map menu has not replaced the toolbar button");
    more.click();
    await wait(80);
    const menu = document.querySelector("#map-actions:popover-open");
    if (!button(menu, "Track with Git") || !button(menu, "Set up your agents") || !button(menu, "Start over")) return log("snap:fail missing map actions");
    button(menu, "Start over").click();
    await wait(80);
    if (!document.querySelector("#confirm-dialog[open]") || sentOf("map_start_over").length) return log("snap:fail Start over did not ask first");
    document.getElementById("confirm-dialog-cancel").click();
    await wait(80);
    if (sentOf("map_start_over").length) return log("snap:fail cancelled Start over removed the map");
    more.click();
    await wait(80);
    }
    log("base ok");`, { map_state: savedCheckout });

export const mapRestore = (aside = false): Fixture =>
  mapBaseOf(`
    {
    ${draftHarness}
    const aside = ${aside};
    const centre = () => document.querySelector("#map-body .plate[data-id=app]")?.style.left;
    const old = centre();
    if (aside) {
      answer("map_state", ${JSON.stringify(mapState({ status: "none", source: null, from: null, backup: "set-aside" }))});
      answer("map_start_over", null);
      document.getElementById("map-more").click();
      document.getElementById("map-start-over").click();
      document.getElementById("confirm-yes").click();
      await wait(350);
      if (sentOf("map_start_over")[0]?.source !== ${JSON.stringify(savedCheckout.source)}) return log("snap:fail the confirmed checkout was not sent");
    }
    const panel = document.querySelector(".map-scan-panel");
    const restore = button(panel, "Restore your map");
    const build = button(panel, "Build my map");
    if (aside && build) {
      if (old !== "-333px" || !centre() || centre() === old) return log("snap:fail Start over kept the old positions");
      const fresh = parseFloat(centre());
      build.click();
      await wait(300);
      if (sentOf("map_draft_start")[0]?.layout?.positions.app[0] !== fresh) log("snap:fail Start over did not send the fresh positions");
    }
    if (!restore || !build || !restore.classList.contains(aside ? "link" : "primary") ||
        panel.querySelector(".primary") !== (aside ? build : restore)) return log("snap:fail wrong restore priority");
    }
    log("base ok");`, { map_state: aside ? { ...savedCheckout, user: { tiers: {}, positions: { app: at(-333, 138), cli: at(310, 300), lib: at(19, 320) } } } : mapState({ status: "none", from: null, source: null, backup: "available" }) });

export const mapKeepCurrent = (personal = false): Fixture =>
  mapBaseOf(`
    {
    ${draftHarness}
    const more = document.getElementById("map-more");
    const setup = document.getElementById("keep-current-button");
    const box = document.getElementById("map-keep");
    const personal = ${personal};
    if (!box.hidden) log("snap:fail the card is open before it is asked for");
    more.click();
    await wait(80);
    if (!personal && document.getElementById("map-start-over").getAttribute("aria-disabled") !== "true") log("snap:fail Start over enabled on default branch");
    setup.click();
    await wait(200);
    if (box.hidden || setup.getAttribute("aria-expanded") !== "true") return log("snap:fail the menu did not open the card");
    const code = [...box.querySelectorAll("pre")].map((pre) => pre.textContent);
    if (code.length !== (personal ? 1 : 2) || !code[0].includes("npx -y plotkeeper map check") || (!personal && !code[1].includes("actions/checkout"))) log("snap:fail the snippets are " + JSON.stringify(code));
    if ([...box.querySelectorAll('button[aria-label^="Copy"]')].length !== code.length) log("snap:fail each snippet needs Copy");
    if (box.textContent.includes(".git/info/exclude") || box.textContent.includes("CI can't see a map kept out of Git") !== personal) log("snap:fail wrong CI guidance");
    frame("with the Keep it current card");
    checkColours("with the Keep it current card");
    button(box, "Close").click();
    if (!box.hidden) log("snap:fail Close did not shut the card");
    more.click();
    setup.click();
    await wait(100);
    const save = button(box, personal ? "Add agent line" : "Add agent line and workflow");
    if (!save) return log("snap:fail no combined setup action");
    if (save.getBoundingClientRect().bottom > box.getBoundingClientRect().bottom) log("snap:fail the setup action is below the card’s visible area");
    answer("map_setup_agents", ${JSON.stringify({ ...base.map_setup, agent: { ...base.map_setup.agent, present: true }, ci: { ...base.map_setup.ci, present: !personal } })});
    save.click();
    await wait(100);
    if (sentOf("map_setup_agents").length !== 1 || !box.textContent.includes("Already")) log("snap:fail setup did not update the card");
    }
    log("base ok");`, personal ? { map_state: savedCheckout, map_setup: { ...base.map_setup, tracked: false } } : {});

// Switching projects (#386's review): what one project's map started is not lost or left over on the next. `calls` are the commands the
// page sends from here on; `open(path)` presses a project's header. Pokedex's folder is gone, and it has a live session, so its header
// shows (spec #659).
const switchProjects = [...baseProjects, { path: "/w/pokedex", gone: true, temporary: false }];
const switching = (check: string, extra: Fixture = {}): Fixture =>
  mapBaseOf(`
      const calls = [];
      const sent = window.fetch;
      window.fetch = (url, init) => {
        calls.push([/\\/api\\/(\\w+)$/.exec(String(url))?.[1], init?.body ? JSON.parse(init.body) : null]);
        return sent(url, init);
      };
      const open = async (path) => { document.querySelector('#groups .project-head[data-project="' + path + '"] .project-toggle').click(); await wait(150); };
      ${check}
      log("base ok");`, {
    projects: switchProjects,
    sessions: [...busySessions(), session("p1", "Pokedex trial", "idle", { cwd: "/w/pokedex", project: "/w/pokedex", folder_name: "pokedex" })],
    map_state: { __by: "project", values: { "/w/plotkeeper": mapState(), "/w/falinks": mapState({ project: "/w/falinks" }) } },
    ...extra,
  });
/** A view moved on one project and, within the save's moment, on another: both are saved. */
export const mapSwitchSavesViews = (): Fixture =>
  switching(`
      const zoom = () => document.querySelector("#map .map-canvas").dispatchEvent(new WheelEvent("wheel", { deltaY: -100, ctrlKey: true, clientX: 700, clientY: 400, bubbles: true, cancelable: true }));
      const camera = () => document.querySelector("#map .map-world").style.transform;
      const hook = () => document.querySelector('#map .plate[data-id="hook"]');
      await __snapClick(hook().querySelector(".plate-open"), { metaKey: true });
      if (!hook().classList.contains("layout-selected")) return log("snap:fail Hook was not selected before switching");
      zoom();
      const mine = camera();
      await __snapClick(document.querySelector('#groups .project-head[data-project="/w/falinks"] .project-toggle')); await wait(150);
      if (document.getElementById("bar-project").textContent !== "falinks" || hook().classList.contains("layout-selected")) return log("snap:fail project switch kept the other selection");
      if (camera() === mine) log("snap:fail falinks inherited the other project's zoom");
      zoom();
      await open("/w/plotkeeper");
      if (camera() !== mine) log("snap:fail returning before the delayed save lost the zoom");
      if (hook().classList.contains("layout-selected")) log("snap:fail returning restored an obsolete selection");
      await wait(700);
      const saved = calls.filter(([command]) => command === "map_save_view").map(([, args]) => args.project).sort().join();
      if (saved !== "/w/falinks,/w/plotkeeper") log("snap:fail the views saved were of " + JSON.stringify(saved));`, { realPointer: true, platform: "mac" });
/**
 * A badge list open from the keyboard when another project shows (#1045): the list closes, and the keyboard is left alone, never put on
 * the new map's plate of the same id.
 */
export const mapBadgeSwitch = (): Fixture =>
  switching(`
      const list = document.getElementById("map-badge-list");
      document.querySelector("#map .plate[data-id=core] .session-badge")?.focus();
      await __snapKey("Enter");
      await wait(60);
      if (!list.contains(document.activeElement)) return log("snap:fail Enter on Core's badge left the keyboard on " + document.activeElement?.className);
      await open("/w/falinks");
      await wait(300);
      if (list.matches(":popover-open")) log("snap:fail the list stayed open over falinks");
      if (document.activeElement?.closest("#map .plate")) log("snap:fail the switch put the keyboard on falinks' " + document.activeElement.closest("#map .plate").dataset.id);`, { realKeys: true });
/** A map that appeared over a build on one project, heard after another project shows: the other project hears nothing of it (#1268). */
export const mapAppearedSwitch = (): Fixture =>
  switching(`
      const asked = window.fetch;
      window.fetch = async (url, init) => {
        const project = init?.body ? JSON.parse(init.body).project : null;
        if (String(url).endsWith("/api/map_state") && project === "/w/plotkeeper") return { ok: true, status: 200, json: async () => (${JSON.stringify(mapState({ from: "checkout" }))}) };
        if (String(url).endsWith("/api/map_draft") && project === "/w/plotkeeper") {
          await wait(400);
          return { ok: true, status: 200, json: async () => (${JSON.stringify({ ...checkedBuild, save: { state: "appeared" } })}) };
        }
        return asked(url, init);
      };
      window.dispatchEvent(new Event("focus"));
      await wait(50);
      await open("/w/falinks");
      await wait(600);
      const notice = document.getElementById("error-toast");
      if (!notice.hidden && notice.textContent.includes("A map appeared")) log("snap:fail falinks heard that a map appeared in another project");`);
/** A gone folder's empty state: the window's focus asks nothing about it. */
export const mapGoneFocus = (): Fixture =>
  switching(`
      await open("/w/pokedex");
      if (!document.querySelector("#map .map-gone")) return log("snap:fail pokedex shows no gone state");
      calls.length = 0;
      window.dispatchEvent(new Event("focus"));
      await wait(300);
      const asked = calls.filter(([command, args]) => command === "map_state" && args.project === "/w/pokedex");
      if (asked.length) log("snap:fail the focus read the gone folder's map " + asked.length + " times");`);
/** A PR brief open on one project's map closes when a project with no map shows. */
export const mapBriefSwitch = (): Fixture =>
  switching(`
      const media = window.matchMedia.bind(window);
      window.matchMedia = (query) => (query.includes("prefers-reduced-motion") ? { ...media(query), matches: true } : media(query));
      const camera = () => document.querySelector("#map .map-world").style.transform;
      const mine = camera();
      ${openBrief()}
      await wait(800);
      if (document.getElementById("map-brief").hidden) return log("snap:fail the brief did not open");
      if (camera() === mine) log("snap:fail the brief did not borrow a camera");
      const core = document.querySelector('#map .plate[data-id="core"] .plate-open');
      await __snapDrag(core, 40, 30);
      const pill = document.querySelector('#map .plate[data-id="core"] .session-badge');
      if (!pill) return log("snap:fail the brief hid Core's badge");
      await __snapDrag(pill, 40, 30);
      if (calls.some(([cmd]) => cmd === "map_save_positions" || cmd === "map_save_layout")) log("snap:fail dragging in a brief wrote a live position");
      document.dispatchEvent(new KeyboardEvent("keydown", { code: "Escape", key: "Escape", bubbles: true }));
      await wait(100);
      if (camera() !== mine) log("snap:fail closing the brief lost the fitted camera");
      const arrange = document.getElementById("arrange-map-button"), beforeArrange = window.fetch;
      let resolve, saved;
      window.fetch = async (url, init) => {
        if (String(url).endsWith("/map_save_layout")) {
          saved = JSON.parse(init.body).layout.view;
          await new Promise(done => resolve = done);
        }
        return beforeArrange(url, init);
      };
      await __snapClick(arrange);
      ${openBrief()}
      await wait(200);
      if (!resolve || arrange.checkVisibility()) return log("snap:fail an active brief offered Arrange");
      resolve(); await wait(120);
      document.dispatchEvent(new KeyboardEvent("keydown", { code: "Escape", key: "Escape", bubbles: true }));
      await wait(150);
      const restored = new DOMMatrix(document.querySelector("#map .map-world").style.transform);
      if (Math.abs(restored.a-saved.scale)>0.00001 || Math.abs(restored.e-saved.x)>0.005 || Math.abs(restored.f-saved.y)>0.005) return log("snap:fail closing the brief lost the arrangement saved while it held the camera");
      ${openBrief()}
      await wait(200);
      await open("/w/pokedex");
      if (!document.getElementById("map-brief").hidden || document.body.classList.contains("brief-open")) log("snap:fail the brief stayed open over the gone project");`, {
    realPointer: true, budget: 5000,
    map_state: { __by: "project", values: { "/w/plotkeeper": mapState({ ready: [{ number: 334, title: "PR briefs on the map", head: "b".repeat(40), brief: { stale: false, writing: false, chapters: ["PR briefs on the map"], quiet: false } }] }) } },
    pr_brief: briefOf(storySteps()),
  });
// The header dots' reads (#386's review): a read that failed is tried again on the next draw of the list, and an older read's answer never
// lands over a newer one's. `answer(fn)` answers \`map_marks\` from here on with \`fn(n)\` for its n-th call, a promise or a value.
const dots = (check: string, extra: Fixture = {}): Fixture =>
  mapBaseOf(`
      const dot = () => document.querySelector('#groups .project-head[data-project="/w/falinks"] .project-dot');
      const sent = window.fetch;
      const answer = (fn) => {
        let n = 0;
        window.fetch = async (url, init) => (String(url).endsWith("/map_marks") ? { ok: true, status: 200, json: async () => await fn(n++) } : sent(url, init));
      };
      const falinks = [{ project: "/w/falinks", why: ["brief"] }];
      ${check}
      log("base ok");`, extra);
export const mapDotsRetry = (): Fixture =>
  dots(`
      if (dot()) return log("snap:fail a dot shows though the read failed");
      answer(() => falinks);
      // A press on the shown project's chevron folds it, which draws the list again.
      document.querySelector('#groups .project-head[data-project="/w/plotkeeper"] .fold').click();
      await wait(200);
      if (!dot()) log("snap:fail the failed read was never tried again");`, { map_marks: { __throw: "the server is busy" } as never });
export const mapDotsOrder = (): Fixture =>
  dots(`
      answer((n) => (n === 0 ? new Promise((done) => setTimeout(() => done(falinks), 400)) : []));
      window.dispatchEvent(new Event("focus"));
      await wait(50);
      window.dispatchEvent(new Event("focus"));
      await wait(700);
      if (dot()) log("snap:fail the older read's answer landed over the newer one's");`, { map_marks: [] });
/**
 * Small gaps (#462): a real Shift+Tab from a row reaches the row before's Hide, hidden only by opacity; the fold and Hide boxes are
 * at least 24×24; the drawer's jumps are links to a new tab; a real Tab reaches the drawer's code block, which has a name; and the panels,
 * overlays and dialogs keep their scroll to themselves.
 */
export const mapSmallGaps = (): Fixture => ({
  ...mapOpened(`
      const press = async (key) => { await __snapKey(key); await wait(50); };
      const named = (node) => (node?.className || node?.tagName) + " " + (node?.getAttribute?.("aria-label") ?? "");
      const items = [...document.querySelectorAll("#groups .item")];
      const pair = items.findIndex((item, i) => item.querySelector(":scope > .hide") && !item.querySelector(":scope > .row[aria-pressed=true]")
        && items[i + 1] === item.nextElementSibling && items[i + 1].firstElementChild?.matches(".row"));
      if (pair < 0) return log("snap:fail no unselected row with a Hide before a row with no fold");
      const remove = items[pair].querySelector(":scope > .hide");
      if (getComputedStyle(remove).opacity !== "0") log("snap:fail an unselected row's Hide shows before hover or focus: opacity " + getComputedStyle(remove).opacity);
      items[pair + 1].firstElementChild.focus();
      await press("Shift+Tab");
      if (document.activeElement !== remove) log("snap:fail Shift+Tab from the next row focused " + named(document.activeElement) + ", not the row before's Hide");
      for (const control of document.querySelectorAll("#groups .item > .fold, #groups .item > .hide")) {
        const box = control.getBoundingClientRect();
        if (box.width < 24 || box.height < 24) { log("snap:fail a row's " + control.className + " is " + box.width + "x" + box.height + ", under 24x24"); break; }
      }
      document.querySelector("#map .plate[data-id=shell]").click();
      await wait(300);
      [...document.querySelectorAll("#map-sheet .sheet-ci-fail button")].find((b) => b.textContent === "Log")?.click();
      await wait(300);
      const jumps = [...document.querySelectorAll("#map-drawer .drawer-jump")];
      if (!jumps.length) return log("snap:fail the CI log's drawer has no jump");
      for (const jump of jumps)
        if (!jump.matches("a[href]") || jump.target !== "_blank" || !jump.relList.contains("noopener")) log("snap:fail the drawer's jump " + jump.textContent + " is not a link to a new tab: " + jump.outerHTML);
      const code = document.querySelector("#map-drawer .drawer-code");
      document.querySelector("#map-drawer .sheet-close").focus();
      await press("Tab");
      if (document.activeElement !== code) log("snap:fail Tab from the drawer's × focused " + named(document.activeElement) + ", not its code block");
      if (!code.getAttribute("aria-label")) log("snap:fail the drawer's code block has no name");
      document.body.classList.add("list-open");
      const contained = ["#panel-body", "#map-pre-flight", "#map-patch-review", "#palette", "nav.list", "nav.list .full", "#rename-dialog", "#hide-dialog"];
      const loose = contained.filter((selector) => getComputedStyle(document.querySelector(selector)).overscrollBehaviorY !== "contain");
      document.body.classList.remove("list-open");
      if (loose.length) log("snap:fail these scroll the page behind them at their ends: " + loose.join(", "));
      // A ::backdrop honours overscroll-behavior only as a scroll container, so it needs overflow hidden too (modern-web-guidance,
      // prevent-page-scroll-under-modal-dialog).
      const leaky = ["#rename-dialog", "#hide-dialog", "#confirm-dialog"].filter((selector) => {
        const backdrop = getComputedStyle(document.querySelector(selector), "::backdrop");
        return backdrop.overflowY !== "hidden" || backdrop.overscrollBehaviorY !== "contain";
      });
      if (leaky.length) log("snap:fail these dialogs' backdrops scroll the page behind them: " + leaky.join(", "));
      log("small gaps ok");`, {
    map_state: mapState({ ci: brokenCi }),
    map_place: busyPlace(),
  }),
  realKeys: true, snapDone: "small gaps ok",
});

/** A saved project whose folder is gone, in the map's place: its words, its path and Remove project, never an error (#381). */
export const mapProjectGone = () => withSaved(openGone + `
  log("gone: " + gone.textContent);`, goneOpened);
/** Remove project on the gone state: the map gives way to another project, and no header comes back for it. */
export const mapProjectRemoved = () => withSaved(openGone + `
  remove.click();
  await wait(300);
  if (named("pokedex")) log("snap:fail the removed project keeps its header");
  if (document.querySelector("#map .map-gone")) log("snap:fail the map still shows the removed project");
  log("removed; headers " + heads().map((head) => head.querySelector(".name").textContent).join());`, goneOpened);
/** The calm Map view: plates, law marks of both kinds, a black box part, actors, and the session list live beside it. */
export const mapCalm = () =>
  mapOpened(`
    const plates = document.querySelectorAll("#map .plate").length;
    const checks = document.querySelectorAll("#map .plate .law-mark.check").length;
    const trusts = document.querySelectorAll("#map .plate .law-mark.trust").length;
    if (plates !== 8) log("snap:fail expected 8 plates, saw " + plates);
    if (checks !== 6 || trusts !== 5) log("snap:fail law marks: " + checks + " check, " + trusts + " trust");
    if (document.querySelectorAll("#map .link").length !== 10) log("snap:fail expected 10 links");
    if (document.querySelectorAll("#map .actor").length !== 3) log("snap:fail expected 3 actors");
    if (document.querySelector("#map .plate[data-id=workbench]").className.indexOf("tier-black-box") < 0) log("snap:fail workbench is not a black box plate");
    const list = document.querySelector(".list").getBoundingClientRect();
    const map = document.getElementById("map").getBoundingClientRect();
    if (map.right > list.left + 1) log("snap:fail the map overlaps the session list");
    log("plates " + plates + ", marks " + checks + "/" + trusts);`, { map_state: mapState() });
/**
 * The map's camera (#383): an empty point of the map is the map itself (no layer over it), a drag there pans, a wheel and a pinch
 * zoom up to 200 % and never scroll the page, and `0` fits the whole map; no part's place changes. Shown fitted.
 */
export const mapCamera = () => {
  const base = mapState();
  const user = { ...base.user, open: ["engine"], positions: { ...base.user.positions, writer: at(-380, -180), removed: at(50000, 50000) } };
  return mapOpened(`
    const canvas = document.querySelector("#map .map-canvas");
    const world = () => document.querySelector("#map .map-world");
    const camera = () => {
      const m = /translate\\((-?[\\d.e+-]+)px, (-?[\\d.e+-]+)px\\) scale\\(([\\d.e+-]+)\\)/.exec(world().style.transform);
      return m ? { x: +m[1], y: +m[2], scale: +m[3] } : null;
    };
    const places = () => [...document.querySelectorAll("#map .plate, #map .actor, #map .zone-frame")].map((n) => n.dataset.id + n.style.left + n.style.top).join();
    const before = places();
    const box = canvas.getBoundingClientRect();
    const [px, py] = [box.left + 300, box.top + 60];
    const hit = document.elementFromPoint(px, py);
    if (!hit || !(hit === canvas || hit === world())) return log("snap:fail the element under an empty point of the map is not the map: " + (hit ? hit.tagName + "." + hit.className : "none"));
    if (getComputedStyle(hit).cursor !== "grab") log("snap:fail the empty map's cursor is " + getComputedStyle(hit).cursor);
    const start = camera();
    if (!start) return log("snap:fail the world has no camera: " + world().style.transform);
    const pointer = (type, x) => new PointerEvent(type, { bubbles: true, clientX: x, clientY: py, pointerId: 1, button: 0, buttons: 1, isPrimary: true });
    hit.dispatchEvent(pointer("pointerdown", px));
    canvas.dispatchEvent(pointer("pointermove", px + 120));
    canvas.dispatchEvent(pointer("pointerup", px + 120));
    const panned = camera();
    if (Math.round(panned.x - start.x) !== 120 || panned.y !== start.y || panned.scale !== start.scale) log("snap:fail a drag of the empty map did not pan by 120: " + JSON.stringify([start, panned]));
    const wheel = (extra) => new WheelEvent("wheel", { bubbles: true, cancelable: true, deltaY: -100, clientX: px, clientY: py, ...extra });
    const scrolled = document.scrollingElement.scrollTop;
    const plain = wheel({ deltaY: 100 });
    canvas.dispatchEvent(plain);
    const out = camera();
    // One 100 px mouse-wheel tick zooms about ×1.16 (rate 0.0015 a pixel, #669).
    const tick = panned.scale / out.scale;
    if (!(tick > 1.15 && tick < 1.17)) log("snap:fail one 100 px wheel tick zoomed by ×" + tick.toFixed(3) + ", not about ×1.16");
    if (!plain.defaultPrevented || document.scrollingElement.scrollTop !== scrolled) log("snap:fail a plain wheel was not swallowed");
    // A wheel that reports lines zooms by the same feel: 6.25 lines of 16 px are 100 px.
    canvas.dispatchEvent(wheel({ deltaY: -6.25, deltaMode: 1 }));
    const lines = camera().scale / out.scale;
    if (!(lines > 1.15 && lines < 1.17)) log("snap:fail a 6.25-line wheel event zoomed by ×" + lines.toFixed(3) + ", not about ×1.16");
    canvas.dispatchEvent(wheel({ deltaY: 6.25, deltaMode: 1 }));
    // A large plain wheel event is held to ×1.25.
    const prior = camera().scale;
    canvas.dispatchEvent(wheel({ deltaY: -300 }));
    const held = camera().scale / prior;
    if (Math.abs(held - 1.25) > 0.001) log("snap:fail a 300 px wheel event zoomed by ×" + held.toFixed(3) + ", not ×1.25");
    canvas.dispatchEvent(wheel({ deltaY: 300 }));
    // A pinch (Ctrl held) keeps its rate: 100 px is ×e^1.2.
    const unpinched = camera().scale;
    canvas.dispatchEvent(wheel({ ctrlKey: true }));
    const pinched = camera().scale;
    if (Math.abs(pinched - Math.min(2, unpinched * Math.exp(1.2))) > 0.001) log("snap:fail a pinch zoomed from " + unpinched + " to " + pinched + ", not by ×e^1.2");
    // Its delta is read as it comes, as before #669: Firefox's Ctrl+wheel notch of 3 lines zooms ×e^-0.036, not ×0.56.
    canvas.dispatchEvent(wheel({ ctrlKey: true, deltaY: 3, deltaMode: 1 }));
    const notch = camera().scale / pinched;
    if (Math.abs(notch - Math.exp(-0.036)) > 0.001) log("snap:fail a 3-line Ctrl+wheel notch zoomed by ×" + notch.toFixed(3) + ", not ×e^-0.036");
    for (let i = 0; i < 40; i++) canvas.dispatchEvent(wheel({ deltaY: -300 }));
    if (camera().scale !== 2) log("snap:fail zoom is not held at 200 %: " + camera().scale);
    for (let i = 0; i < 40; i++) canvas.dispatchEvent(wheel({ deltaY: 300 }));
    if (camera().scale !== 0.4) log("snap:fail zoom is not held at 40 %: " + camera().scale);
    document.dispatchEvent(new KeyboardEvent("keydown", { code: "Digit0", key: "0", bubbles: true }));
    const fitted = camera();
    if (JSON.stringify(start) !== JSON.stringify(fitted)) log("snap:fail first view differed from explicit Fit: " + JSON.stringify([start, fitted]));
    // Headless Chrome's virtual time does not run the fit's glide: skip to where it ends.
    world().classList.remove("glide");
    await wait(100);
    const shown = [...document.querySelectorAll("#map .plate, #map .actor, #map .zone-frame")].map((n) => n.getBoundingClientRect());
    if (shown.some((r) => r.left < box.left + 31 || r.right > box.right - 31 || r.top < box.top + 31 || r.bottom > box.bottom - 31)) log("snap:fail Fit did not leave the gutter around every item");
    const width = Math.max(...shown.map((r) => r.right)) - Math.min(...shown.map((r) => r.left));
    const height = Math.max(...shown.map((r) => r.bottom)) - Math.min(...shown.map((r) => r.top));
    if (fitted.scale !== 1.25 && Math.abs(box.width - width - 64) > 1 && Math.abs(box.height - height - 64) > 1) log("snap:fail Fit left room for an undrawn item");
    if (places() !== before) log("snap:fail a part's saved position changed");
    // The Fit button in the map head (#669) fits the map as 0 does, and its hint names 0.
    const fit = document.querySelector("#map .map-head #fit-map-button");
    if (!fit) return log("snap:fail the map head has no Fit button");
    for (let i = 0; i < 40; i++) canvas.dispatchEvent(wheel({ deltaY: 300 }));
    fit.click();
    if (camera().scale !== fitted.scale) log("snap:fail the Fit button fitted at " + camera().scale + ", 0 at " + fitted.scale);
    const fitHint = document.getElementById(fit.getAttribute("interestfor") ?? fit.getAttribute("data-hint"));
    if (!fitHint || !/\\(0\\)/.test(fitHint.textContent)) log("snap:fail the Fit button's hint does not name 0: " + (fitHint ? fitHint.textContent : "none"));
    world().classList.remove("glide");
    await wait(100);
    log("camera ok: fitted at " + Math.round(fitted.scale * 100) + "% over " + shown.length + " items");`, { map_state: mapState({ source: zonesFile(), user }) });
};
/** Real dragging with a saved camera: the plate, line and law diamond cross the origin together. */
export const mapSignedDrag = (): Fixture => {
  const parts = JSON.parse(mapFile).parts.filter((p: { id: string }) => ["core", "hook"].includes(p.id));
  const state = mapState({
    source: JSON.stringify({ parts, actors: [], links: [{ id: "flow", from: "core", to: "hook" }], laws: [{ id: "law", on: "flow", backing: "trust", text: "A signed connection." }] }),
    user: { tiers: {}, positions: { core: at(50, 60), hook: at(-450, -100) }, view: { x: 850, y: 410, scale: 1.25 } },
  });
  return mapOpened(`
    const state = ${JSON.stringify(state)};
    const sent = window.fetch;
    window.fetch = (url, init) => {
      if (String(url).endsWith("/map_save_layout")) Object.assign(state.user.positions, JSON.parse(init.body).layout.positions);
      if (String(url).endsWith("/map_state")) return Promise.resolve({ ok: true, json: async () => state });
      return sent(url, init);
    };
    const core = () => document.querySelector('#map .plate[data-id="core"]');
    const node = core();
    const before = node.getBoundingClientRect();
    const canvas = document.querySelector("#map .map-canvas").getBoundingClientRect();
    if (Math.abs((before.left + before.right) / 2 - canvas.left - 912.5) > 1) return log("snap:fail saved camera was lost on first draw");
    await __snapDrag(node.querySelector(".plate-open"), -250, -200);
    if (JSON.stringify(state.user.positions.core) !== "[-150,-100]") return log("snap:fail cross-origin drag saved " + JSON.stringify(state.user.positions.core));
    const button = node.querySelector(".plate-open");
    const order = () => [...document.querySelectorAll("#map .plate")].map(n => n.dataset.id).join();
    const move = Element.prototype.moveBefore;
    for (const fallback of [false, true]) {
      if (fallback) Element.prototype.moveBefore = undefined;
      await __snapDrag(button, 0, -90, async () => button.focus());
      if (order() !== "core,hook" || document.activeElement !== button) return log("snap:fail moving Core above Hook lost reading order or focus (fallback " + fallback + ")");
      await __snapKey("Tab"); await __snapKey("Tab");
      if (document.activeElement !== document.querySelector('#map [data-id="hook"] .plate-open')) return log("snap:fail Tab did not reach Hook after Core");
      await __snapDrag(button, 0, 90);
      if (order() !== "hook,core") return log("snap:fail returning Core left stale reading order");
    }
    Element.prototype.moveBefore = move;
    window.dispatchEvent(new Event("focus"));
    await wait(200);
    if (core() === node) return log("snap:fail the saved layout was not reloaded");
    const rect = (selector) => document.querySelector(selector).getBoundingClientRect();
    const moved = core().getBoundingClientRect(), hook = rect('#map .plate[data-id="hook"]');
    const link = rect('#map .link[data-link="flow"]'), mark = rect('#map .link-mark');
    const y = (moved.top + moved.bottom) / 2, mid = (link.left + link.right) / 2;
    if (Math.abs(link.right - moved.left) > 1 || Math.abs(link.left - hook.right) > 1 || Math.abs(link.top - y) > 1) log("snap:fail the signed link missed the plates");
    if (Math.abs((mark.left + mark.right) / 2 - mid) > 1 || Math.abs((mark.top + mark.bottom) / 2 - y) > 1) log("snap:fail the law mark missed its link");
    if (!document.elementFromPoint(mid, y)?.closest(".link-mark")) log("snap:fail the law mark outside the world origin could not be hit");
    await __snapClick(core().querySelector(".plate-open"));
    if (!document.querySelector('#map-sheet [data-part="core"]')) log("snap:fail the reloaded signed plate could not be opened");
    log("signed drag ok");`, { map_state: state, realPointer: true, realKeys: true, snapDone: "signed drag ok", realTime: true });
};

/** The same scoped selection gestures with the shortcuts of each platform. */
export const mapSelection = (platform: "mac" | "linux"): Fixture => {
  const file = JSON.parse(zonesFile());
  const state = mapState({
    source: JSON.stringify({ ...file, parts: file.parts.filter((p: { id: string }) => ["core", "understanding", "hook"].includes(p.id)),
      zones: file.zones.slice(0, 1), actors: [{ id: "person", name: "Person" }], links: [], laws: [] }),
    user: { tiers: {}, positions: { engine: at(650, 300), hook: at(650, 540), person: at(1050, 540) }, open: ["engine"], view: { x: 0, y: 0, scale: 1 } },
  });
  return mapOpened(`
    const node = (id) => document.querySelector('#map .map-world > [data-id="' + id + '"]');
    const button = (id) => node(id).querySelector(".plate-open") ?? node(id);
    const selected = () => [...document.querySelectorAll("#map .layout-selected")].map(n => n.dataset.id).sort().join();
    const modifier = ${JSON.stringify(platform === "mac" ? { metaKey: true } : { ctrlKey: true })};
    const all = () => __snapKey(${JSON.stringify(platform === "mac" ? "Cmd+A" : "Ctrl+A")});
    await __snapClick(button("hook"), modifier);
    if (selected() !== "hook" || document.querySelector("#map-sheet .sheet")) return log("snap:fail modified click should select Hook without opening its sheet: " + selected());
    await __snapClick(button("engine"), modifier);
    if (selected() !== "engine,hook") return log("snap:fail adding the zone selected " + selected());
    await __snapClick(button("engine"), modifier);
    if (selected() !== "hook") return log("snap:fail toggling the zone selected " + selected());
    await __snapClick(button("core"), modifier);
    if (selected() !== "core") return log("snap:fail switching into the zone selected " + selected());
    button("core").focus();
    await all();
    if (selected() !== "core,understanding") return log("snap:fail Select All in the zone selected " + selected());
    const canvas = () => document.querySelector("#map .map-canvas");
    canvas().focus();
    await all();
    if (selected() !== "engine,hook,person") return log("snap:fail Select All on the canvas selected " + selected());
    const field = document.createElement("input");
    field.value = "a text field"; canvas().append(field); field.focus();
    let fieldOwned;
    window.addEventListener("keydown", e => { fieldOwned = !e.defaultPrevented; }, { once: true });
    await all(); field.remove();
    if (!fieldOwned || selected() !== "engine,hook,person") return log("snap:fail a field lost its Select All");
    node("core").querySelector(".plate-resize").focus();
    await all();
    if (selected() !== "core,understanding") return log("snap:fail Select All from Core's resize handle selected " + selected());
    const rect = (id) => node(id).getBoundingClientRect();
    // Input coordinates are in screen pixels; start just outside an edge to test rectangle intersection.
    const point = (x, y) => ({ getBoundingClientRect: () => ({ left: x, top: y, width: 0, height: 0 }) });
    const from = (id, x, y) => point(rect(id).left + x, rect(id).top + y);
    const camera = () => canvas().firstElementChild.style.transform;
    const before = camera();
    await __snapDrag(from("engine", -18, -15), 35, 30, { shiftKey: true });
    if (selected() !== "engine" || before !== camera()) return log("snap:fail top-level box selected " + selected() + " or moved the camera");
    const core = rect("core");
    await __snapDrag(from("core", -12, core.height - 4), 24, -10, { shiftKey: true });
    if (selected() !== "core") return log("snap:fail box inside Engine selected " + selected());
    await __snapDrag(from("engine", -60, -60), 20, 10, { shiftKey: true });
    if (selected()) return log("snap:fail an empty box kept " + selected());
    await __snapDrag(from("engine", -60, -60), 30, 12);
    if (camera() === before) return log("snap:fail ordinary background drag did not pan");
    const stored = ${JSON.stringify(state)}, batches = [], writes = [];
    let holdMove = false, releaseMove;
    const sent = window.fetch;
    window.fetch = async (url, init) => {
      const name = String(url).split("/").pop();
      if (["map_save_positions", "map_save_inside", "map_save_layout"].includes(name)) writes.push(name);
      if (name === "map_save_layout") {
        const { layout } = JSON.parse(init.body); batches.push(layout);
        if (holdMove) await new Promise(resolve => releaseMove = resolve);
        Object.assign(stored.user.positions, layout.positions);
        for (const [zone, spots] of Object.entries(layout.inside ?? {})) Object.assign((stored.user.inside ??= {})[zone] ??= {}, spots);
      }
      if (name === "map_state") return Promise.resolve({ ok: true, json: async () => stored });
      return sent(url, init);
    };
    const xy = (id) => [parseFloat(node(id).style.left), parseFloat(node(id).style.top)];
    const at = (id, x, y) => String(xy(id)) === [x, y].join();
    const [cx, cy] = xy("core");
    await __snapClick(button("hook"), modifier);
    await __snapClick(button("engine"), modifier);
    await __snapDrag(button("hook"), -34, 18);
    if (!at("engine", 616, 318) || !at("hook", 616, 558) || !at("core", cx - 34, cy + 18) || !at("person", 1050, 540)) return log("snap:fail dragging Hook did not translate the selected zone with its children");
    if (writes.join() !== "map_save_layout" || Object.keys(batches[0].positions).sort().join() !== "engine,hook") return log("snap:fail group drag writes: " + writes);
    await __snapDrag(node("person"), 20, -10);
    if (!at("person", 1070, 530) || !at("hook", 616, 558) || Object.keys(batches[1]?.positions ?? {}).join() !== "person") return log("snap:fail unselected actor did not move alone");
    button("core").focus(); await all();
    const u = xy("understanding");
    await __snapDrag(button("understanding"), 56, 30);
    if (!at("core", cx + 22, cy + 48) || !at("understanding", u[0] + 56, u[1] + 30) || !at("engine", 644, 333)) return log("snap:fail selected children did not translate and grow their frame");
    const batch = batches[2];
    if (batch?.positions?.engine?.join() !== "644,333" || Object.keys(batch.inside?.engine ?? {}).sort().join() !== "core,understanding" || writes.length !== 3) return log("snap:fail incomplete nested batch: " + JSON.stringify(batch));
    const saved = ["engine", "hook", "person", "core", "understanding"].map(xy).join();
    const old = node("hook");
    await __snapDrag(button("core"), 50, 30, async () => {
      window.dispatchEvent(new Event("focus")); await wait(200);
    });
    if (node("hook") === old || ["engine", "hook", "person", "core", "understanding"].map(xy).join() !== saved || batches.length !== 3) return log("snap:fail a redraw during a drag lost or committed its preview");
    await __snapDrag(button("core"), 50, 30, async () => {
      const captured = node("core");
      captured.releasePointerCapture(1);
    });
    if (["engine", "hook", "person", "core", "understanding"].map(xy).join() !== saved || batches.length !== 3) return log("snap:fail losing pointer capture saved a partial drag");
    stored.commit = "e".repeat(40);
    canvas().focus(); window.dispatchEvent(new Event("focus")); await wait(200);
    if (document.activeElement !== canvas()) return log("snap:fail redraw lost canvas focus for Select All");
    holdMove = true;
    await __snapDrag(button("hook"), 18, 0);
    if (!releaseMove) return log("snap:fail the delayed move never reached storage");
    await __snapClick(node("engine").querySelector(".zone-toggle")); await wait(250);
    releaseMove(); await wait(120);
    if (!at("hook", 634, 558)) return log("snap:fail the frame fold hid an acknowledged move");
    if (selected() || node("core")) return log("snap:fail folding kept an inaccessible selection");
    await __snapClick(button("hook"));
    if (!document.querySelector('#map-sheet [data-part="hook"]')) return log("snap:fail ordinary click lost Hook's sheet");
    log("selection ok");`, { map_state: state, platform, realPointer: true, realKeys: true, budget: 9000, snapDone: "selection ok", realTime: true });
};

// Keeps a saved `layout`'s places and sizes in the fixture's `state`, where a null clears one, as the server does.
const keepLayout = `for (const key of ["positions", "widths", "heights"]) for (const [id, value] of Object.entries(layout[key] ?? {})) {
          if (value === null) delete state.user[key]?.[id];
          else (state.user[key] ??= {})[id] = value;
        }
        for (const [zone, spots] of Object.entries(layout.inside ?? {})) Object.assign((state.user.inside ??= {})[zone] ??= {}, spots);`;

/**
 * Resizing at 125% (spec #1498): the arrow keys, a drag of each edge and corner and the way back to the automatic size, on a top-level part,
 * a part in an open zone and a closed zone, then a reload of the same layout and a brief over it.
 */
export const mapResize = (): Fixture => {
  const file = JSON.parse(zonesFile());
  const long = "A long caption with enough words to fill the narrowest plate. ".repeat(12);
  const names: Record<string, string> = { hook: "Hook that carries each event to the server", plugins: "Plugins that wire each agent to the hook", window: "Window, panels and sheets" };
  for (const part of file.parts) {
    if (part.id !== "daemon") part.caption = long;
    part.name = names[part.id] ?? part.name;
  }
  file.parts.find((part: { id: string }) => part.id === "daemon").caption = "Short.";
  file.zones.find((zone: { id: string }) => zone.id === "engine").caption = long;
  const base = mapState();
  const state = mapState({
    source: JSON.stringify(file), not_verified: { understanding: "Needs another look" },
    ready: [{ number: 334, title: "Core", head: "b".repeat(40), brief: { stale: false, writing: false, chapters: ["Core"], quiet: false } }],
    // Shell was widened by an earlier build; a height with no width is not a size.
    user: { ...base.user, positions: { ...base.user.positions, engine: at(600, 300) }, open: ["engine"], widths: { shell: 200 }, heights: { plugins: 200 },
      view: { scale: 1.25, x: -140, y: -80 } },
  });
  return mapOpened(`
    const media = window.matchMedia.bind(window);
    window.matchMedia = (q) => q.includes("prefers-reduced-motion") ? { ...media(q), matches: true } : media(q);
    const state = ${JSON.stringify(state)}, batches = [];
    let refuse = false, held = null;
    const sent = window.fetch;
    window.fetch = async (url, init) => {
      if (String(url).endsWith("/map_save_layout")) {
        const { layout } = JSON.parse(init.body);
        batches.push(layout);
        await held;
        if (refuse) throw Error("fixture refused the layout");
        ${keepLayout}
      }
      if (String(url).endsWith("/map_state")) return { ok: true, json: async () => structuredClone(state) };
      return sent(url, init);
    };
    const plate = (id) => document.querySelector('#map .plate[data-id="' + id + '"]');
    const core = () => plate("core"), control = (id) => plate(id).querySelector(".plate-resize"), handle = () => control("core");
    const rect = (node) => node.getBoundingClientRect();
    const center = (node) => { const r = rect(node); return [r.left + r.width / 2, r.top + r.height / 2]; };
    const near = (a, b) => a.every((n, i) => Math.abs(n - b[i]) <= 1);
    const scale = () => new DOMMatrixReadOnly(getComputedStyle(document.querySelector("#map .map-world")).transform).a;
    // A plate's left, top, right and bottom on screen, and its size in world pixels.
    const edges = (id) => { const r = rect(plate(id)); return [r.left, r.top, r.right, r.bottom]; };
    const size = (id) => { const r = rect(plate(id)); return [r.width / scale(), r.height / scale()]; };
    const caption = (id) => {
      const node = plate(id).querySelector(".plate-caption"), line = parseFloat(getComputedStyle(node).lineHeight);
      const lines = node.clientHeight / line, last = rect(node.parentElement.lastElementChild).bottom;
      const spare = (rect(plate(id)).bottom - last) / scale() - parseFloat(getComputedStyle(plate(id)).paddingBottom);
      if (Math.abs(lines - Math.round(lines)) > 0.05) log("snap:fail " + id + "'s caption is cut inside a line: " + lines);
      if (spare < -1) log("snap:fail " + id + "'s words pass its padding by " + -spare);
      if (spare > line && node.scrollHeight > node.clientHeight + 1) log("snap:fail " + id + " leaves room for a caption line: " + spare);
      return Math.round(lines);
    };
    const holder = { core: "engine", understanding: "engine" };
    // The corner of id that stays still while side is dragged.
    const still = (id, side) => { const [left, top, right, bottom] = edges(id); return [side.includes("west") ? right : left, side.includes("north") ? bottom : top]; };
    // One completed resize of id: its new size, the corner opposite side still, during a drag too (gesture gets the check to run midway), and
    // one batch with its size (saved, the nulls of a reset), its or its zone's place and the offsets.
    const resized = async (id, words, gesture, want, side = "south east", saved = want) => {
      const corner = still(id, side), count = batches.length, zone = holder[id], sibling = id === "core" ? "understanding" : "core";
      const beside = zone && center(plate(sibling));
      const say = (what) => log("snap:fail " + id + ", " + words + ": " + what);
      const holds = (when) => {
        if (!near(still(id, side), corner)) say("the corner that stays moved from " + corner + " to " + still(id, side) + when);
        if (beside && !near(center(plate(sibling)), beside)) say("moved " + sibling + when);
      };
      await gesture(async () => holds(" during the drag"));
      if (!near(size(id), want)) say("is " + size(id) + ", not " + want);
      holds("");
      const batch = batches[count];
      if (batches.length !== count + 1) return say("sent " + (batches.length - count) + " batches");
      if (!near([batch.widths?.[id], batch.heights?.[id]], saved) || !batch.positions?.[zone ?? id]) say("saved " + JSON.stringify(batch));
      if (zone && (!batch.inside?.[zone]?.[id] || !batch.inside[zone][sibling])) say("saved no offsets: " + JSON.stringify(batch));
      if (zone) {
        const frame = rect(document.querySelector('#map .zone-frame[data-id="' + zone + '"]')), r = rect(plate(id));
        if (r.left < frame.left + 27 * scale() || r.top < frame.top + 47 * scale() || r.right > frame.right - 27 * scale() || r.bottom > frame.bottom - 27 * scale()) say("leaves its zone's frame");
      }
      if (plate(id).classList.contains("resized") === saved.includes(null)) say("draws as " + plate(id).className);
      if (plate(id).classList.contains("resized")) caption(id);
    };
    const key = (id, name) => async () => { control(id).focus({ preventScroll: true }); await __snapKey(name); if (document.activeElement !== control(id)) log("snap:fail " + name + " lost the focus on " + id); };
    const arrows = async (id, from) => {
      if (!near(size(id), from)) log("snap:fail " + id + " starts at " + size(id) + ", not " + from);
      const [w, h] = from;
      await resized(id, "Right", key(id, "ArrowRight"), [w + 16, h]);
      await resized(id, "Down", key(id, "ArrowDown"), [w + 16, h + 16]);
      await resized(id, "Left", key(id, "ArrowLeft"), [w, h + 16]);
      await resized(id, "Up", key(id, "ArrowUp"), [w, h]);
    };
    // A point on the band along side of id's border, 2 px outside it.
    const grip = (id, side) => {
      const [left, top, right, bottom] = edges(id);
      const at = (low, high, from, to) => (side.includes(low) ? from - 2 : side.includes(high) ? to + 2 : (from + to) / 2);
      return { getBoundingClientRect: () => ({ left: at("west", "east", left, right), top: at("north", "south", top, bottom), width: 0, height: 0 }) };
    };
    // With words, the limit the drag goes past: far enough that the check midway, where the still corner is read, is past it already.
    const pull = (id, side, dx, dy, want, words = "") => resized(id, "a drag of the " + side + words, (midway) => __snapDrag(grip(id, side), dx, dy, async () => {
      if (words && !near(size(id), want)) log("snap:fail halfway through a drag of the " + side + words + ", " + id + " is " + size(id) + ", not at its limit yet");
      await midway();
    }), want, side);
    // Every edge and corner of id from the size w by h, 40 screen pixels each way it goes, back to that size at the end.
    const everySide = async (id, [w, h]) => {
      if (!near(size(id), [w, h])) log("snap:fail " + id + " starts at " + size(id) + ", not " + [w, h]);
      await pull(id, "north", 0, -40, [w, h + 32]);
      await pull(id, "south", 0, -40, [w, h]);
      await pull(id, "west", -40, 0, [w + 32, h]);
      await pull(id, "east", -40, 0, [w, h]);
      await pull(id, "north west", -40, -40, [w + 32, h + 32]);
      await pull(id, "north east", -40, 40, [w, h]);
      await pull(id, "south west", 40, 40, [w - 32, h + 32]);
      await pull(id, "south east", 40, -40, [w, h]);
    };
    // Back to the automatic size want by a double-click on side, or by Enter with none.
    const reset = (id, want, side) => resized(id, side ? "a double-click on the " + side : "Enter", side ? async () => {
      await __snapDoubleClick(grip(id, side));
      if (document.activeElement !== control(id)) log("snap:fail a double-click on the " + side + " lost the focus on " + id);
    } : key(id, "Enter"), want, "south east", [null, null]);
    const nothing = async (id, words, gesture) => {
      const before = edges(id), count = batches.length;
      await gesture();
      if (document.querySelector("#map-sheet .sheet")) log("snap:fail " + id + ", " + words + ": opened a sheet");
      if (batches.length !== count || !near(edges(id), before)) log("snap:fail " + id + ", " + words + ": moved from " + before + " to " + edges(id) + " with " + (batches.length - count) + " batches");
    };
    // Sizes saved before heights were, as an earlier build drew them.
    if (!near(size("shell"), [200, 117]) || caption("shell") !== 4) log("snap:fail a width with no height draws " + size("shell") + " with " + caption("shell") + " lines");
    const automatic = size("plugins");
    if (automatic[0] !== 264 || !near([automatic[1]], [85]) || plate("plugins").classList.contains("resized")) log("snap:fail a height with no width draws " + size("plugins"));
    await nothing("plugins", "Enter on its automatic size", key("plugins", "Enter"));
    await nothing("plugins", "a double-click on its automatic size", () => __snapDoubleClick(grip("plugins", "south east")));
    const beside = () => center(plate("understanding"));
    const before = beside();
    if (!handle()) return log("snap:fail no Core resize handle");
    if (!/arrow keys.*Enter.*automatic size/.test(__snapName(handle()))) log("snap:fail the handle is named " + __snapName(handle()));
    await everySide("core", [264, 76]);
    // Core is set to the size it has on its own, so only the save changes.
    await reset("core", [264, 76]);
    for (const side of ["north", "south", "west", "east", "north west", "north east", "south west", "south east"]) {
      await resized("core", "Down", key("core", "ArrowDown"), [264, 92]);
      await reset("core", [264, 76], side);
    }
    const count = batches.length;
    await resized("core", "a drag of the right edge", () => __snapDrag(grip("core", "east"), -80, 0, async () => {
      const holding = [...document.querySelectorAll("#map .map-canvas *")].find((node) => node.hasPointerCapture(1));
      if (!holding) return log("snap:fail nothing holds the pointer during a drag of Core's right edge");
      holding.dispatchEvent(new PointerEvent("lostpointercapture", { pointerId: 99 }));
      if (!document.querySelector("#map .map-canvas.resizing")) return log("snap:fail a different pointer cancelled the resize");
      control("understanding").focus({ preventScroll: true });
      await __snapKey("ArrowRight");
      if (batches.length !== count || plate("understanding").offsetWidth !== 264) log("snap:fail a second resize committed during Core's drag");
    }), [200, 76]);
    await arrows("core", [200, 76]);
    // Two name lines: the first resize starts from the box on screen.
    const twoLines = size("hook")[1];
    if (twoLines < 80) log("snap:fail Hook's name takes one line");
    await everySide("hook", [264, twoLines]);
    await arrows("hook", [264, twoLines]);
    await resized("hook", "Up to the smallest height for two name lines", key("hook", "ArrowUp"), [264, 82]);
    await nothing("hook", "Up at the smallest height for two name lines", key("hook", "ArrowUp"));
    await resized("shell", "Right, its first height", key("shell", "ArrowRight"), [216, 118]);
    if (caption("shell") !== 4) log("snap:fail Shell's first height took its caption from 4 lines to " + caption("shell"));
    // More height, more caption lines.
    const few = caption("hook");
    for (let n = 1; n <= 4; n++) await resized("hook", "Down " + n, key("hook", "ArrowDown"), [264, 82 + 16 * n]);
    const more = caption("hook");
    if (few !== 1 || more !== 4) log("snap:fail 64 px more height took the caption from " + few + " to " + more + " lines");
    // Both limits, from the left and from the top, with the right edge or the bottom still.
    await pull("hook", "west", 400, 0, [200, 146], " past the smallest width");
    await pull("hook", "west", -900, 0, [528, 146], " past the largest width");
    await pull("hook", "north", 0, 300, [528, 76], " past the smallest height, its name on one line");
    await pull("hook", "north", 0, -600, [528, 304], " past the largest height");
    await nothing("hook", "a drag past both largest sizes", () => __snapDrag(grip("hook", "north west"), -60, -60));
    await pull("hook", "north west", 900, 600, [200, 82], " past both smallest sizes");
    // A press on the band that is not a drag, and one that moves less than 6 px.
    await nothing("hook", "a press on its right edge", () => __snapClick(grip("hook", "east")));
    await nothing("hook", "a drag of 5 px", () => __snapDrag(grip("hook", "south east"), 4, 3));
    // Its own word takes its room first.
    await resized("understanding", "Down", key("understanding", "ArrowDown"), [264, 92]);
    if (caption("understanding") !== 2) log("snap:fail Not verified and " + caption("understanding") + " caption lines at 92 px");
    // Narrowed until its name wraps, Window grows at the bottom, or at the top when its top is the one dragged.
    await pull("window", "south east", -80, 0, [200, 82]);
    await pull("window", "south east", 80, -20, [264, 76]);
    await pull("window", "north east", -80, 0, [200, 82]);
    await pull("window", "north east", 80, 20, [264, 76]);
    // The limits, with the top left corner still.
    await resized("window", "Left", key("window", "ArrowLeft"), [248, 76]);
    const oneLine = plate("window").querySelector(".plate-name").offsetHeight;
    let grew = 0;
    for (let w = 232; w >= 200; w -= 16) {
      const [, h] = size("window"), [left, top] = edges("window");
      await key("window", "ArrowLeft")();
      if (!near(edges("window").slice(0, 2), [left, top])) log("snap:fail narrowing Window to " + w + " moved its corner");
      if (plate("window").querySelector(".plate-name").offsetHeight > oneLine && size("window")[1] > h) grew++;
      caption("window");
    }
    if (grew !== 1 || plate("window").offsetWidth !== 200) log("snap:fail Window grew " + grew + " times for its second name line, at " + size("window"));
    await nothing("window", "Left at the smallest width", key("window", "ArrowLeft"));
    state.user.heights.window = 300;
    window.dispatchEvent(new Event("focus")); await wait(220);
    await resized("window", "Down to the largest height", key("window", "ArrowDown"), [200, 304]);
    await nothing("window", "Down at the largest height", key("window", "ArrowDown"));
    // #1452: zoomed out, a drag reserves what the saved width will, and a set plate keeps its height with its name in its middle.
    const wheel = (to) => { const canvas = document.querySelector("#map .map-canvas"), r = rect(canvas);
      canvas.dispatchEvent(new WheelEvent("wheel", { ctrlKey: true, cancelable: true, deltaY: -Math.log(to / scale()) / 0.012, clientX: r.x + r.width / 2, clientY: r.y + r.height / 2 })); };
    wheel(0.45);
    let during;
    await __snapDrag(grip("understanding", "east"), -20, 0, async () => { during = size("understanding"); });
    const after = size("understanding"), name = rect(plate("understanding").querySelector(".plate-name")), whole = rect(plate("understanding"));
    if (Math.abs(name.top + name.bottom - whole.top - whole.bottom) > 2) log("snap:fail a set plate's name is not in its middle at 45%");
    // The first resize of a plate drawn larger for its overview name starts from its own full size.
    const saves = batches.length;
    await __snapDrag(grip("plugins", "east"), 9, 0);
    if (batches.length !== saves + 1 || !near([batches.at(-1).widths?.plugins, batches.at(-1).heights?.plugins], [284, automatic[1]])) log("snap:fail Plugins' first resize at 45% saved " + JSON.stringify(batches.at(-1)));
    wheel(1.25);
    // 20 px on screen are 44 in the world, and half of them midway.
    const [halfway, kept, close] = [during, after, size("understanding")].map((each) => each.map(Math.round));
    if (String([halfway, kept, close]) !== "242,92,220,92,220,92") log("snap:fail a plate resized at 45% is " + halfway + " in the drag, " + kept + " after it and " + close + " at 125%");
    const [w] = size("core");
    await pull("core", "east", 75, 0, [w + 60, 76]);
    await pull("core", "east", 700, 0, [528, 76], " past the largest width");
    // A drag of a selected plate's edge resizes that plate alone, and the selection stays.
    const selected = () => [...document.querySelectorAll("#map .layout-selected")].map((node) => node.dataset.id).sort().join();
    for (const id of ["shell", "hook"]) await __snapClick(plate(id).querySelector(".plate-open"), { metaKey: true });
    const unmoved = edges("shell");
    await pull("hook", "south east", 40, 40, [232, 114]);
    if (selected() !== "hook,shell" || !near(edges("shell"), unmoved)) log("snap:fail a drag of a selected plate's corner left " + selected() + " selected and Shell at " + edges("shell") + ", not " + unmoved);
    await reset("hook", [264, twoLines]);
    // A width from an earlier build, with no height, is cleared too.
    state.user.widths.shell = 200; delete state.user.heights.shell;
    window.dispatchEvent(new Event("focus")); await wait(220);
    if (!near(size("shell"), [200, 117])) log("snap:fail Shell's width alone draws " + size("shell"));
    await reset("shell", [264, 76]);
    // Beside its words, such a plate keeps the room it was saved with, so these captions, which would fit one line without it, still take
    // two: the sizes are what the build before heights drew. The first resize starts from them.
    const file = JSON.parse(state.source);
    file.parts.find((part) => part.id === "shell").caption = "Runs the agents' terminals";
    file.zones.find((zone) => zone.id === "terminals").caption = "Runs each open terminal";
    state.source = JSON.stringify(file);
    Object.assign(state.user.widths, { shell: 200, terminals: 200 }); delete state.user.heights.shell;
    window.dispatchEvent(new Event("focus")); await wait(220);
    for (const [id, h] of [["shell", 81], ["terminals", 89]]) {
      if (!near(size(id), [200, h]) || caption(id) !== 2) log("snap:fail " + id + "'s width alone draws " + size(id) + " with " + caption(id) + " caption lines, not 200," + h + " with 2");
      await resized(id, "Right, its first height", key(id, "ArrowRight"), [216, h]);
    }
    // A refused save puts the size and the place back.
    const settled = edges("core"), other = beside();
    refuse = true;
    await key("core", "ArrowDown")(); await wait(200);
    if (!near(edges("core"), settled) || !near(beside(), other)) log("snap:fail a refused resize left Core at " + edges("core") + ", not " + settled);
    if (document.getElementById("error-toast").hidden) log("snap:fail a refused resize says nothing");
    await __snapClick(document.querySelector("#error-toast button"));
    if (!document.getElementById("error-toast").hidden) log("snap:fail the refused resize's message was not hidden");
    await key("core", "Enter")(); await wait(200);
    if (!near(edges("core"), settled) || !near(beside(), other)) log("snap:fail a refused reset left Core at " + edges("core") + ", not " + settled);
    if (document.getElementById("error-toast").hidden) log("snap:fail a refused reset says nothing");
    refuse = false;
    window.dispatchEvent(new Event("focus"));
    await wait(220);
    if (!near(edges("core"), settled) || !near(beside(), other)) log("snap:fail reloading lost the batch");
    const toggle = () => document.querySelector('#map [data-id="engine"] .zone-toggle');
    await __snapClick(toggle()); await wait(250);
    await everySide("engine", [264, 76]);
    await arrows("engine", [264, 76]);
    await resized("engine", "Down again", key("engine", "ArrowDown"), [264, 92]);
    // An arrow key pressed before the reset is saved starts from the automatic size.
    let release;
    held = new Promise((done) => release = done);
    await key("engine", "Enter")();
    await key("engine", "ArrowRight")();
    if (!near(size("engine"), [280, 76])) log("snap:fail Right on Engine's unsaved reset shows " + size("engine"));
    release(); held = null; await wait(60);
    if (!near(size("engine"), [280, 76]) || batches.at(-2).widths?.engine !== null || batches.at(-1).widths?.engine !== 280 || batches.at(-1).heights?.engine !== 76) log("snap:fail Right after Engine's reset saved " + JSON.stringify(batches.slice(-2)));
    await reset("engine", [264, 76]);
    await __snapClick(toggle()); await wait(250);
    // The zone has one spot, which its closed plate moved by half of each change: 32 px left and 32 up by the drags, 8 down
    // by the key and 8 up by the reset.
    if (!near(beside(), [other[0] - 32 * scale(), other[1] - 32 * scale()])) log("snap:fail reopening put Understanding at " + beside() + ", not 32 px left and 32 above " + other);
    ${openBrief()}
    await wait(750);
    const r = rect(core()), canvas = rect(document.querySelector("#map .map-canvas")), brief = rect(document.querySelector("#map-brief"));
    if (core().offsetWidth !== 528 || r.left < canvas.left || r.right > canvas.right || r.top < canvas.top || r.bottom > brief.top + 1) log("snap:fail brief did not frame the resized Core");
    if (document.querySelector("#map .plate-resize, #map .plate-edge")) log("snap:fail a playing brief can resize a plate");
    log("resize ok");`, { map_state: state, realPointer: true, realKeys: true, platform: "mac", budget: 15000, snapDone: "resize ok", realTime: true,
    pr_brief: briefOf([step("one", "Core", "Read Core.", ["core"])]) });
};

/**
 * The band and the marks of a resize (spec #1498) at 100% and at a Fit far out: what each side's band covers, what wins over it, when the marks
 * show, and what ends a drag without saving. `touch` is a device with no hover and a coarse pointer. Core and Understanding sit 32 px apart in
 * the open Engine, Shell lies over Hook, and Window is far away, so that Fit is small.
 */
export const mapResizeBand = (touch = false): Fixture => {
  const state = mapState({
    source: zonesFile(),
    user: { tiers: {}, open: ["engine"], view: { scale: 1, x: 0, y: 0 }, inside: { engine: { core: at(160, 86), understanding: at(456, 86) } },
      positions: { engine: at(900, 300), hook: at(620, 560), shell: at(840, 590), plugins: at(300, 760), window: at(5000, 900), terminals: at(1300, 800), agents: at(200, 560), writer: at(1700, 300), github: at(1700, 800) } },
  });
  const f = badgeFixture(`
      const touch = ${touch}, reach = touch ? 20 : 6, state = ${JSON.stringify(state)}, batches = [];
      const sent = window.fetch;
      window.fetch = async (url, init) => {
        if (String(url).endsWith("/map_save_layout")) {
          const { layout } = JSON.parse(init.body);
          batches.push(layout);
          ${keepLayout}
        }
        if (String(url).endsWith("/map_state")) return { ok: true, json: async () => ({ ...structuredClone(state), project: JSON.parse(init.body).project }) };
        return sent(url, init);
      };
      const node = (id) => document.querySelector('#map .map-world > [data-id="' + id + '"]');
      const canvas = () => document.querySelector("#map .map-canvas");
      const scale = () => new DOMMatrixReadOnly(getComputedStyle(canvas().firstElementChild).transform).a;
      const edges = (id) => { const r = node(id).getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; };
      const near = (a, b) => a.every((n, i) => Math.abs(n - b[i]) <= 1);
      const spot = (x, y) => ({ getBoundingClientRect: () => ({ left: x, top: y, width: 0, height: 0 }) });
      // The point off px outside (or, below 0, inside) the middle of one side of id, or its corner.
      const by = (id, side, off) => {
        const [left, top, right, bottom] = edges(id);
        const one = (low, high, from, to) => (side.includes(low) ? from - off : side.includes(high) ? to + off : (from + to) / 2);
        return [one("west", "east", left, right), one("north", "south", top, bottom)];
      };
      const cursors = { north: "ns", south: "ns", west: "ew", east: "ew", "north west": "nwse", "south east": "nwse", "north east": "nesw", "south west": "nesw" };
      const marks = (id) => [...node(id).querySelectorAll(".plate-resize > *")].map((edge) => getComputedStyle(edge, "::after")).filter((mark) => mark.content !== "none");
      const inks = (id) => [...new Set(marks(id).map((mark) => mark.backgroundColor))].join(" ");
      const probe = document.createElement("i");
      probe.style.color = "var(--muted)";
      document.body.append(probe);
      const strong = getComputedStyle(probe).color, clear = "rgba(0, 0, 0, 0)";
      const sheet = () => document.querySelector("#map-sheet .sheet")?.dataset;
      // On a slow run the band's hint has opened by now, and Esc closes an open hint first, alone.
      const closeSheet = async () => { if (document.querySelector(".hint:popover-open")) await __snapKey("Escape"); await __snapKey("Escape"); await wait(80); if (sheet()) log("snap:fail Esc left the sheet open"); };
      const look = async () => {
        const say = (words) => log("snap:fail at " + scale() + ": " + words);
        await __snapMove(spot(...by("plugins", "south", 120)));
        const rest = inks("plugins");
        if (touch ? rest === clear || rest === strong : rest !== clear) say("the marks at rest are " + rest);
        if (marks("plugins").length !== 4 || marks("plugins").some((mark) => Math.abs(parseFloat(mark.width) * scale() - 6) > 0.1)) say("the marks are " + marks("plugins").map((mark) => mark.width));
        for (const [side, cursor] of Object.entries(cursors)) {
          for (const off of [reach - 1, -2]) {
            const hit = document.elementFromPoint(...by("plugins", side, off));
            if (hit?.closest(".plate") !== node("plugins") || getComputedStyle(hit).cursor !== cursor + "-resize") say(off + " px outside the " + side + " is " + hit?.className);
          }
          if (document.elementFromPoint(...by("plugins", side, reach + 2))?.closest(".plate") === node("plugins")) say("the band of the " + side + " reaches past " + reach + " px");
          if (document.elementFromPoint(...by("plugins", side, -6))?.closest(".plate-resize")) say("the band of the " + side + " reaches 6 px inside");
        }
        // The band's own hint, over the plate, leaves all of it in reach.
        const high = by("plugins", "north", 5.5);
        await __snapMove(spot(...high));
        await wait(800);
        if (!document.querySelector(".hint:popover-open")?.textContent.includes("resize Agent plugins") || !document.elementFromPoint(...high)?.matches(".plate-edge")) say("the band's hint is not open, or covers it");
        await __snapMove(node("plugins").querySelector(".plate-open"));
        if (inks("plugins") !== strong || inks("window") !== rest) say("pointed at, the marks are " + inks("plugins") + ", and Window's " + inks("window"));
        await __snapMove(spot(...by("plugins", "south", 120)));
        await __snapKey("Tab");
        node("plugins").querySelector(".plate-resize").focus({ preventScroll: true });
        if (inks("plugins") !== strong) say("with the keyboard on the control, the marks are " + inks("plugins"));
        document.activeElement.blur();
      };
      await look();
      document.getElementById("fit-map-button").click();
      await wait(500);
      if (scale() > 0.4) return log("snap:fail Fit is at " + scale());
      await look();
      // Inside the plate a press opens the sheet and a drag moves, 5 px from the edge.
      await __snapClick(spot(...by("plugins", "west", -5)));
      await wait(80);
      if (sheet()?.part !== "plugins") log("snap:fail a press inside Plugins opened " + JSON.stringify(sheet()));
      await closeSheet();
      const moved = async (id, from) => {
        const before = edges(id), count = batches.length;
        await __snapDrag(from, 12, 12);
        await wait(60);
        if (!near(edges(id), before.map((n) => n + 12)) || batches.length !== count + 1 || batches.at(-1).widths) log("snap:fail a drag inside " + id + " took it from " + before + " to " + edges(id) + " and saved " + JSON.stringify(batches.slice(count)));
        await __snapDrag(spot(...by(id, "west", -5)), -12, -12);
      };
      await moved("plugins", spot(...by("plugins", "north", -5)));
      // The band of Understanding reaches over Core's badge, and by touch over Core: a press there is Core's.
      const pill = badge("core").getBoundingClientRect();
      await __snapClick(spot(pill.right - 2, pill.top + 4));
      await wait(80);
      if (!listOpen() || names().length !== 3) log("snap:fail a press on Core's badge under Understanding's band opened no list");
      await __snapClick(spot(pill.right - 2, pill.top + 4));
      await wait(80);
      if (listOpen()) log("snap:fail a second press on Core's badge there left its list open");
      // A drag from there resizes Core and leaves Understanding where it is.
      const [coreBox, other, count] = [edges("core"), edges("understanding"), batches.length];
      await __snapDrag(spot(pill.right - 2, pill.top + 4), 12, 12);
      await wait(80);
      if (!near(edges("core"), [coreBox[0], coreBox[1], coreBox[2] + 12, coreBox[3] + 12]) || !near(edges("understanding"), other) || batches.length !== count + 1 || listOpen()) log("snap:fail a drag from Core's badge there took it from " + coreBox + " to " + edges("core"));
      node("core").querySelector(".plate-resize").focus({ preventScroll: true });
      await __snapKey("Enter"); await wait(80);
      document.activeElement.blur();
      if (touch) {
        const beside = () => spot(edges("core")[2] - 5, edges("core")[1] + 5);
        if (document.elementFromPoint(...Object.values(beside().getBoundingClientRect()).slice(0, 2))?.closest(".plate") !== node("understanding")) log("snap:fail Understanding's band does not reach Core");
        await __snapClick(beside());
        await wait(80);
        if (sheet()?.part !== "core") log("snap:fail a press on Core under Understanding's band opened " + JSON.stringify(sheet()));
        await closeSheet();
        await moved("core", beside());
        // The zone's header is the band's neighbour too.
        await __snapClick(spot((edges("core")[0] + edges("core")[2]) / 2, edges("core")[1] - 8));
        await wait(80);
        if (sheet()?.zone !== "engine") log("snap:fail a press on Engine's header under Core's band opened " + JSON.stringify(sheet()));
        await closeSheet();
      }
      // The focus after such a press is where the same press puts it with no band in the way.
      const bare = document.createElement("style");
      bare.textContent = "#map .plate-edge { pointer-events: none !important }";
      const focusAfter = async (at, presses) => {
        node("plugins").querySelector(".plate-resize").focus({ preventScroll: true });
        for (let n = 0; n < presses; n++) { await __snapClick(spot(...at)); await wait(80); }
        const on = document.activeElement, ring = on.matches(":focus-visible");
        if (sheet()) await closeSheet();
        return { on, ring };
      };
      const sameFocus = async (words, at, want, presses = 1) => {
        document.head.append(bare);
        const direct = await focusAfter(at, presses);
        bare.remove();
        const through = await focusAfter(at, presses);
        if (direct.on !== want || through.on !== want || through.ring !== direct.ring) log("snap:fail a press on " + words + " through a band focused " + through.on.className + " (ring " + through.ring + "), not " + direct.on.className + " (ring " + direct.ring + ")");
      };
      await sameFocus("Core's badge", [pill.right - 2, pill.top + 4], badge("core"), 2);
      if (touch) {
        const [left, top, right] = edges("core");
        await sameFocus("Core", [right - 5, top + 5], node("core").querySelector(".plate-open"));
        await sameFocus("Engine's name", [left + 10, top - 8], node("engine").querySelector(".plate-open"));
        await sameFocus("Engine's header beside its name", [(left + right) / 2, top - 8], canvas());
      }
      // A release that never reached the page: the next move, with no button down, ends the press and saves nothing.
      for (const [words, id, from, dx] of [
        ["Core's badge", "core", () => badge("core"), 0],
        ["Plugins' corner", "plugins", () => spot(...by("plugins", "south east", 2)), 60],
        ["Plugins", "plugins", () => spot(...by("plugins", "west", -5)), 60],
      ]) {
        const was = edges(id), count = batches.length, { left, top } = from().getBoundingClientRect();
        await __snapDrag(from(), dx, dx, async () => {
          for (const off of [70, 90]) await __snapMove(spot(left + off, top + off));
          if (canvas().matches(".resizing, .moving") || !near(edges(id), was)) log("snap:fail a move with no button after a press on " + words + " left it at " + edges(id) + ", from " + was + ", on " + canvas().className);
        });
        await wait(80);
        if (batches.length !== count || !near(edges(id), was)) log("snap:fail a lost release on " + words + " saved " + JSON.stringify(batches.slice(count)));
        if (listOpen()) await __snapKey("Escape");
      }
      // Shell lies over Hook, so its band wins there: it can be made smaller again.
      const [left, , right] = edges("shell"), before = batches.length;
      if (left > edges("hook")[2]) log("snap:fail Shell is not over Hook");
      await __snapDrag(spot(...by("shell", "west", 3)), 10, 0);
      if (batches.length !== before + 1 || !near([edges("shell")[0], edges("shell")[2]], [left + 10, right])) log("snap:fail a drag of Shell's left edge over Hook left it at " + edges("shell") + ", from " + [left, right]);
      // What ends a drag without saving, and puts the plate back.
      const held = () => [...document.querySelectorAll("#map .map-canvas *")].find((each) => each.hasPointerCapture(1));
      const ends = async (words, midway, after = async () => {}) => {
        // Putting the plate back draws a new canvas, so the one the drag began on tells whether the drag let go of it.
        const was = edges("plugins"), count = batches.length, began = canvas();
        await __snapDrag(spot(...by("plugins", "south east", 2)), 60, 40, async () => {
          if (near(edges("plugins"), was)) log("snap:fail " + words + ": the drag had not begun");
          await midway();
        });
        await after();
        if (batches.length !== count || !near(edges("plugins"), was)) log("snap:fail " + words + " left Plugins at " + edges("plugins") + ", not " + was + ", with " + (batches.length - count) + " saves");
        return began.matches(".resizing");
      };
      const { lendCamera, giveCameraBack } = await import("./map.js");
      if (await ends("a lost pointer", async () => held().releasePointerCapture(1))) log("snap:fail a lost pointer left the canvas resizing");
      await ends("a redraw", async () => { const old = node("plugins"); state.commit = "e".repeat(40); window.dispatchEvent(new Event("focus")); await wait(200); if (node("plugins") === old) log("snap:fail the map was not drawn again"); });
      if (await ends("a lent camera", async () => lendCamera({ x: 40, y: 40, scale: 0.5 }), async () => giveCameraBack())) log("snap:fail a lent camera left the canvas resizing");
      const open = async (project) => { document.querySelector('#groups .project-head[data-project="' + project + '"] .project-toggle').click(); await wait(300); };
      await ends("a project switch", () => open("/w/falinks"), async () => { await open("/w/plotkeeper"); document.getElementById("fit-map-button").click(); await wait(500); });`, touch ? "band touch ok" : "band ok");
  return { ...f, map_state: state, projects: switchProjects, touch, realTime: true };
};

/** The Map view with fog (#310): thin and thick fog on Core and interface parts, and the part sheet of a thick one open. */
export const mapFog = () =>
  mapOpened(`
    const legend = document.getElementById("map-legend");
    if ([...legend.querySelectorAll(".mist-swatch")].filter(node => node.checkVisibility()).length !== 2 ||
        !legend.innerText.includes("Mist: changes you haven't caught up on") ||
        !legend.innerText.includes("Stronger mist: laws, links or flows changed")) log("snap:fail the tracked mist legend");
    const thin = document.querySelectorAll("#map .plate.fog-thin").length;
    const thick = document.querySelectorAll("#map .plate.fog-thick").length;
    if (thin !== 2 || thick !== 2) log("snap:fail expected 2 thin and 2 thick plates, saw " + thin + " and " + thick);
    const name = document.querySelector("#map .plate.fog-thick .plate-name");
    if (!name || getComputedStyle(name).opacity !== "1") log("snap:fail a fogged part's name is not at full strength");
    document.querySelector("#map .plate[data-id=shell]").click();
    await wait(300);
    const sheet = document.querySelector("#map-sheet .sheet");
    if (!sheet) return log("snap:fail the sheet did not open");
    const pressed = [...sheet.querySelectorAll(".sheet-tiers [aria-pressed=true]")].map((b) => b.textContent);
    if (pressed.join() !== "Core") log("snap:fail the tier pressed is " + pressed);
    if (sheet.querySelectorAll(".sheet-law").length !== 2) log("snap:fail expected 2 laws on the sheet");
    if (![...sheet.querySelectorAll("button")].some((b) => b.textContent === "Mark as caught up")) log("snap:fail no Mark as caught up");
    document.dispatchEvent(new KeyboardEvent("keydown", { code: "Escape", key: "Escape", bubbles: true }));
    await wait(100);
    if (document.querySelector("#map-sheet .sheet")) log("snap:fail the first Esc did not close the sheet");
    if (document.getElementById("map").hidden) log("snap:fail the first Esc left the Map view");
    document.querySelector("#map .plate[data-id=shell]").click();
    await wait(300);
    // With the sheet open, the not placed line sits over no plate (#466).
    const title = document.querySelector("#map-not-placed .not-placed-line");
    if (!title) return log("snap:fail no not placed line");
    const at = title.getBoundingClientRect();
    for (const plate of document.querySelectorAll("#map .plate")) {
      const box = plate.getBoundingClientRect();
      if (at.left < box.right && box.left < at.right && at.top < box.bottom && box.top < at.bottom) log("snap:fail the not placed line is over the " + plate.dataset.id + " plate");
    }
    log("thin " + thin + ", thick " + thick);`, { map_state: mapState({ fog: { shell: "thick", window: "thick", core: "thin", hook: "thin" } }), map_know: { positions: {}, tiers: {} }, contrast: true });
/** Full and soft mist under the contrast pass, including the handoff to Window after clearing Shell with reduced motion. */
export const mapFogPlates = (motion: "full" | "reduce" = "full"): Fixture => {
  const state = mapState({ fog: { shell: "thick", window: "thick", core: "thin", hook: "thin", understanding: "thin" }, next: { part: "shell", why: "a law, link or flow changed here" } });
  const cleared = mapState({ ...state, fog: { window: "thick", core: "thin", hook: "thin", understanding: "thin" }, next: { part: "window", why: "a law, link or flow changed here" } });
  return {
    ...mapOpened(`
      const plate = (id) => document.querySelector("#map .plate[data-id=" + id + "]");
      const mist = (id) => getComputedStyle(plate(id).querySelector(".plate-fog"));
      const fogged = () => [...document.querySelectorAll("#map .plate.fog-thick, #map .plate.fog-thin")];
      const alpha = (id) => Number(/^rgba\\([^)]*, ([\\d.]+)\\)/.exec(mist(id).boxShadow)?.[1]);
      const full = () => {
        const most = Math.max(...fogged().map((p) => alpha(p.dataset.id)));
        return fogged().filter((p) => alpha(p.dataset.id) === most).map((p) => p.dataset.id).join();
      };
      const breathing = () => fogged().filter((p) => mist(p.dataset.id).animationName === "mist-breathe").map((p) => p.dataset.id).join();
      const shadow = (id) => getComputedStyle(plate(id)).boxShadow;
      if (full() !== "shell") log("snap:fail full mist on " + full() + ", expected Shell only");
      for (const id of ["window", "core", "hook", "understanding"]) {
        if (shadow(id) !== shadow("daemon")) log("snap:fail " + id + " has a fog rim");
      }
      if (!(alpha("window") > alpha("core") && alpha("shell") > alpha("window"))) log("snap:fail the fog densities are not distinct");
      if (shadow("shell") === shadow("daemon")) log("snap:fail Shell has no fog rim");
      if (breathing() !== ${JSON.stringify(motion === "full" ? "shell" : "")}) log("snap:fail unexpected mist motion on " + breathing());
      ${motion === "reduce" ? `
        plate("shell").click();
        await wait(300);
        const clear = [...document.querySelectorAll("#map-sheet button")].find((b) => b.textContent === "Mark as caught up");
        if (!clear) return log("snap:fail Shell has no Mark as caught up button");
        let clearedShell = false;
        const fetch = window.fetch;
        window.fetch = (url, init) => {
          if (String(url).endsWith("/api/map_know") && JSON.parse(init.body).part === "shell") clearedShell = true;
          if (clearedShell && String(url).endsWith("/api/map_state")) {
            return Promise.resolve({ ok: true, json: async () => (${JSON.stringify(cleared)}) });
          }
          return fetch(url, init);
        };
        clear.click();
        await wait(400);
        if (full() !== "window" || shadow("window") === shadow("daemon")) log("snap:fail Window did not take over the full mist and rim");
        if (fogged().some((p) => p.dataset.id === "shell")) log("snap:fail Shell still has fog");
        if (breathing()) log("snap:fail the new next part's mist moves under reduced motion");
      ` : ""}
      log("fog plates ok");`, { map_state: state }),
    motion,
    snapDone: "fog plates ok",
    contrast: true,
  };
};
/** Story 34: every card over the map, the left panel and the sheet and drawer alike, arrives by a 12 px slide with a fade. */
export const mapGlassMotion = () =>
  mapOpened(`
    const start = (name) => {
      const probe = document.createElement("div");
      probe.style.animation = name + " 1s linear paused";
      document.body.append(probe);
      const look = getComputedStyle(probe);
      const found = [look.opacity, look.transform];
      probe.remove();
      return found;
    };
    const want = { "panel-in": "matrix(1, 0, 0, 1, -12, 0)", "glass-in": "matrix(1, 0, 0, 1, 0, -12)" };
    for (const [name, transform] of Object.entries(want)) {
      const [opacity, moved] = start(name);
      if (opacity !== "0" || moved !== transform) log("snap:fail " + name + " starts at opacity " + opacity + ", " + moved + ", not a 12 px slide with a fade");
    }
    log("motion ok");`, { map_state: mapState(), snapDone: "motion ok" });
/** Opening a map records its use, and the retired little-used review stays off the page. */
export const mapUsage = (): Fixture => ({ ...mapBaseOf(`
    const calls = [];
    const fetchFromFixture = window.fetch;
    window.fetch = (url, init) => {
      calls.push([String(url).split("/").at(-1), init?.body ? JSON.parse(init.body) : null]);
      return fetchFromFixture(url, init);
    };
    document.querySelector('[data-project="/w/falinks"] .project-toggle').click();
    await wait(400);
    if (/Little used so far|Worth pruning|cleared more fog than finishing/.test(document.getElementById("map").textContent)) log("snap:fail the little-used review is still on the page");
    document.querySelector('#map .plate[data-id="core"] .plate-open').click();
    await wait(200);
    for (const kind of ["map-open", "map-action"]) {
      if (!calls.some(([command, args]) => command === "stop_log" && args.kind === kind && args.project === "/w/falinks")) log("snap:fail missing stop_log " + kind);
    }
    log("map usage ok");`, { map_state: { __by: "project", values: { "/w/plotkeeper": mapState(), "/w/falinks": mapState({ project: "/w/falinks" }) } } }), snapDone: "map usage ok" });
/** Map controls and marks recede at rest and return when pointed at or focused. */
export const mapQuiet = (): Fixture => mapOpened(`
    const fit = document.getElementById("fit-map-button");
    const part = document.querySelector('#map .plate[data-id="core"]');
    const law = part.querySelector(".law-mark.check");
    const resize = part.querySelector(".plate-resize");
    const stroke = () => getComputedStyle(document.querySelector('.map-links .link[data-link="shell-core"]')).stroke;
    const looks = (node, pseudo) => getComputedStyle(node, pseudo);
    const paint = (button) => [looks(button).color, looks(button).backgroundColor];
    const clear = "rgba(0, 0, 0, 0)";
    const ink = (property, token) => {
      const probe = document.createElement("span");
      probe.style[property] = "var(--" + token + ")";
      document.body.append(probe);
      const value = looks(probe)[property];
      probe.remove();
      return value;
    };
    const fitRest = paint(fit), linkRest = stroke(), lawRest = looks(law).backgroundColor;
    const corners = () => new Set([...resize.querySelectorAll(".plate-edge:is(.north, .south):is(.west, .east)")].map((edge) => looks(edge, "::after").backgroundColor));
    if ([...corners()].join() !== clear) log("snap:fail the corners' resize marks are drawn at rest: " + [...corners()]);
    if (fitRest.join() !== [ink("color", "faint"), clear].join()) log("snap:fail the toolbar button is not plain faint text at rest");
    if (linkRest !== ink("color", "link") || linkRest === ink("color", "link-focus")) log("snap:fail the resting link is not its quiet, readable stroke");
    if (lawRest === ink("color", "law-check")) log("snap:fail the resting law is still at full strength");
    const linkLaw = document.querySelector('.map-links [data-mark="law:understanding-answers"]');
    if (looks(linkLaw).opacity === "1") log("snap:fail the resting link law is at full strength");
    const broken = document.querySelector('#map .plate[data-id="shell"] .law-broken');
    if (looks(broken).backgroundColor !== ink("color", "failed") || looks(broken).opacity !== "1") log("snap:fail the broken law lost its full strength");
    await __snapMove(fit);
    await wait(250);
    const hovered = paint(fit).join();
    if (hovered === fitRest.join() || looks(fit).backgroundColor === clear) log("snap:fail the toolbar button does not strengthen on hover");
    await __snapMove(part.querySelector(".plate-open"));
    await wait(250);
    const focusedLink = () => document.querySelector('.map-links .link.focus[data-link="shell-core"]');
    if (!focusedLink() || looks(focusedLink()).stroke !== ink("color", "link-focus")) log("snap:fail the hovered part's link is not at full strength");
    if (looks(law).backgroundColor !== ink("color", "law-check")) log("snap:fail the hovered part's law is not at full strength");
    if ([...corners()].join() !== ink("color", "muted")) log("snap:fail the hovered part's resize marks are " + [...corners()]);
    await __snapMove(document.getElementById("map-ref"));
    await __snapKey("Tab");
    fit.focus();
    await wait(250);
    if (!fit.matches(":focus-visible") || paint(fit).join() !== hovered) log("snap:fail the focused toolbar button looks weaker than hover");
    resize.focus();
    await wait(250);
    if (!focusedLink() || looks(focusedLink()).stroke !== ink("color", "link-focus")) log("snap:fail the focused part's link is not at full strength");
    if (looks(law).backgroundColor !== ink("color", "law-check") || [...corners()].join() !== ink("color", "muted")) log("snap:fail keyboard focus did not restore the law and the resize marks");
    resize.blur();
    document.querySelector('#map .plate[data-id="understanding"] .plate-open').focus();
    await wait(250);
    if (looks(linkLaw).opacity !== "1") log("snap:fail focusing a link's part did not strengthen the link law");
    document.activeElement.blur();
    log("quiet map ok");`, { map_state: mapState({ ci: brokenCi, source: pairFile }), contrast: true, realPointer: true, realKeys: true, motion: "reduce" });

/** A repository whose scan failed keeps the first map's plain prompt (#669) in the map's place. */
export const mapEmpty = () =>
  mapOpened(`
    const draft = document.querySelector("#map .map-empty .map-draft");
    if (!draft) return log("snap:fail no drafting prompt");
    if (!draft.textContent.includes("system-map.json") || !draft.textContent.includes("system-map check")) log("snap:fail the drafting prompt lacks the file or the check: " + draft.textContent);
    // The only button is the prompt's copy icon (#669); none starts a session from the page.
    if ([...document.querySelectorAll("#map .map-empty .btn")].some((b) => !b.matches(".copy-icon"))) log("snap:fail a button starts a session from the page");
    const copy = document.querySelector("#map .map-empty .copy-icon");
    if (!copy) return log("snap:fail the drafting prompt has no copy icon");
    if (copy.getAttribute("aria-label") !== "Copy the prompt") log("snap:fail the copy icon's name: " + copy.getAttribute("aria-label"));
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (words) => void (window.__copied = words) } });
    copy.click();
    await wait(150);
    const toast = document.getElementById("copy-toast");
    if (!toast.matches(":popover-open") || !toast.textContent.includes("Prompt copied")) log("snap:fail the copy toast does not say the prompt was copied: " + toast.textContent);
    if (window.__copied !== draft.textContent) log("snap:fail the clipboard holds " + JSON.stringify(window.__copied) + ", not the prompt");
    log("drafting prompt: " + draft.textContent.slice(0, 40));`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: { __throw: "git ls-files failed" } as never });

// A map waiting on draft PR #7 (#765), open or closed unmerged.
const pendingState = (closed: boolean, extra: Partial<NonNullable<MapState["pending"]>> = {}) =>
  mapState({ from: "pending-pr", reference: "origin/main", pending: { number: 7, closed, path: "/w/plotkeeper/system-map.json", pr_muted: null, ...extra } });
// The check's problems of a map read from the checkout (#753): four, of which the banner shows three.
const checkoutProblems = [
  "server/src/new.rs: no part owns it",
  "part shell: owns no tracked file",
  "link shell-window: no import proves it",
  "law brief-cites-facts: no test is tagged with it",
];
/**
 * A map the user's agent wrote into the checkout (#753): drawn at once, the head says "Map not committed yet" in the ref's place, and the
 * check's problems show over it as a banner, the count, the first three and a copy of all four.
 */
export const mapCheckout = () =>
  mapOpened(`
    const ref = document.getElementById("map-ref");
    if (ref.textContent !== "Map not committed yet") log("snap:fail the head says " + JSON.stringify(ref.textContent));
    if ([...document.querySelectorAll("#map-commit button")].map((b) => b.textContent).join() !== "Commit map") log("snap:fail the head offers no Commit map");
    if (!document.querySelector("#map .plate[data-id=shell]")) return log("snap:fail a checkout map failing the check is not drawn");
    const banner = document.getElementById("map-problems");
    if (banner.hidden || banner.getAttribute("role") !== "status") return log("snap:fail no problems banner");
    if (!banner.textContent.includes("system-map check found 4 problems")) log("snap:fail the banner's count: " + banner.textContent);
    const shown = [...banner.querySelectorAll("li")].map((li) => li.textContent);
    if (JSON.stringify(shown) !== ${JSON.stringify(JSON.stringify(checkoutProblems.slice(0, 3)))}) log("snap:fail the banner lists " + JSON.stringify(shown));
    if (!banner.textContent.includes("and 1 more")) log("snap:fail the banner does not say there is one more");
    const copy = banner.querySelector(".copy-icon");
    if (copy?.getAttribute("aria-label") !== "Copy all the problems") return log("snap:fail the banner has no copy of them all");
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (words) => void (window.__copied = words) } });
    copy.click();
    await wait(150);
    for (const problem of ${JSON.stringify(checkoutProblems)}) if (!window.__copied?.includes(problem)) log("snap:fail the copy lacks " + problem);
    log("checkout ok");`, { map_state: mapState({ from: "checkout", problems: checkoutProblems }) });
// The head's Commit map (#1092, "After writing"; ticket #1101): `press` finds the head's button by its words.
const commitHarness = `
    const commitBox = () => document.getElementById("map-commit");
    const commitPress = (words) => [...commitBox().querySelectorAll("button")].find((b) => b.textContent === words);
    const sent = [];
    const answers = {};
    const answer = (command, reply) => void (answers[command] = reply);
    const real = window.fetch;
    window.fetch = async (url, init) => {
      const command = /\\/api\\/(\\w+)$/.exec(String(url))?.[1];
      sent.push([command, init?.body ? JSON.parse(init.body) : null]);
      if (command in answers && answers[command]?.refuse) return { ok: false, status: 400, json: async () => answers[command].refuse };
      if (command in answers) return { ok: true, status: 200, json: async () => answers[command] };
      return real(url, init);
    };
    const sentOf = (command) => sent.filter(([c]) => c === command).map(([, args]) => args);`;
/**
 * Commit map (#1092, stories 38-42; ticket #1101): a checkout map not in `HEAD` says "Map not committed yet" with Commit map; a press commits
 * it, and the head then says "Map committed on main, not pushed yet" with the hint to push it or open a PR, and no button.
 */
export const mapCommit = (): Fixture =>
  mapBaseOf(`
    ${commitHarness}
    const ref = document.getElementById("map-ref");
    if (ref.textContent !== "Map not committed yet") log("snap:fail the head says " + JSON.stringify(ref.textContent));
    if (!commitPress("Commit map")) return log("snap:fail no Commit map: " + commitBox().textContent);
    commitPress("Commit map").click();
    await wait(400);
    if (JSON.stringify(sentOf("map_git_commit")) !== JSON.stringify([{ project: "/w/plotkeeper" }])) log("snap:fail Commit map sent " + JSON.stringify(sentOf("map_git_commit")));
    if (ref.textContent !== "Map committed on main, not pushed yet") log("snap:fail after the commit the head says " + JSON.stringify(ref.textContent));
    if (commitBox().textContent !== "Push it, or open a PR, to share it") log("snap:fail after the commit the head's box says " + JSON.stringify(commitBox().textContent));
    if (commitBox().querySelector("button")) log("snap:fail a committed map still offers a commit");
    frame("with the map committed");
    checkColours("with the map committed");
    log("base ok");`, { map_state: mapState({ from: "checkout" }) });
/**
 * A committed map with changes in the working tree (#1092, story 41): "Map has uncommitted changes" with Commit map changes; a commit git
 * refuses says why beside the button, which stays.
 */
export const mapCommitChanges = (): Fixture =>
  mapBaseOf(`
    ${commitHarness}
    const ref = document.getElementById("map-ref");
    if (ref.textContent !== "Map has uncommitted changes") log("snap:fail the head says " + JSON.stringify(ref.textContent));
    if (!commitPress("Commit map changes")) return log("snap:fail no Commit map changes: " + commitBox().textContent);
    answer("map_git_commit", { refuse: "Author identity unknown: set user.name and user.email" });
    commitPress("Commit map changes").click();
    await wait(400);
    const note = commitBox().querySelector('[role="status"]');
    if (note?.textContent !== "That did not go through: Author identity unknown: set user.name and user.email") log("snap:fail the refusal says " + JSON.stringify(note?.textContent));
    if (!commitPress("Commit map changes") || commitPress("Commit map changes").hasAttribute("aria-disabled")) log("snap:fail Commit map changes is not there to try again");
    if (ref.textContent !== "Map has uncommitted changes") log("snap:fail after a refusal the head says " + JSON.stringify(ref.textContent));
    frame("with uncommitted map changes");
    checkColours("with uncommitted map changes");
    log("base ok");`, { map_state: mapState({ from: "checkout" }), map_git: { in_head: true, changed: true, branch: "map-onboarding", pushed: false, left_out: [] } });
// The free check's new files (#1102): the root's own file left off, and a folder of code made a new part.
const newFiles = [
  { folder: "", files: ["notes.txt"], place: "off" as const, reason: "Config files at the root", holds_parts: true, copy: false },
  { folder: "relay/", files: ["relay/main.rs", "relay/net.rs"], place: "new" as const, reason: "Code no part holds, so its own part", holds_parts: false, copy: false },
];
/**
 * The free check's chip and Place (#1092, stories 46-47; ticket #1102): a map with new files says "3 new files not on the map · Place" in its
 * head, a closed disclosure; its press opens the rows, each with its reason and labelled picker, the focus on the first; a changed picker says
 * "Your choice", and back on the rule's place its reason again.
 */
export const mapNewFiles = (): Fixture =>
  mapBaseOf(`
    ${commitHarness}
    const chip = () => document.querySelector("#map-new-files button");
    const place = document.getElementById("map-place");
    if (chip()?.textContent !== "3 new files not on the map · Place") return log("snap:fail the chip says " + JSON.stringify(chip()?.textContent));
    if (!place.hidden) log("snap:fail the Place rows show before the chip is pressed");
    if (chip().getAttribute("aria-expanded") !== "false" || chip().getAttribute("aria-controls") !== "map-place") log("snap:fail the chip is not a closed disclosure of the rows");
    chip().click();
    await wait(200);
    if (place.hidden) return log("snap:fail the chip's press opened no rows");
    if (chip().getAttribute("aria-expanded") !== "true") log("snap:fail the open chip says it is closed");
    const rows = [...place.querySelectorAll(".map-scan-row")].map((row) => [row.querySelector(".map-scan-name").textContent, row.querySelector(".map-scan-count").textContent, row.querySelector(".map-scan-sub").textContent, row.querySelector("select").value]);
    const want = [["Root files", "1 file", "Config files at the root", "off"], ["relay", "2 files", "Code no part holds, so its own part", "new"]];
    if (JSON.stringify(rows) !== JSON.stringify(want)) log("snap:fail the rows are " + JSON.stringify(rows));
    if (document.activeElement !== place.querySelector("select")) log("snap:fail the focus is not on the first row's picker");
    for (const pick of place.querySelectorAll("select")) if (!pick.labels?.[0]?.textContent) log("snap:fail a picker has no label");
    frame("with the Place rows open");
    checkColours("with the Place rows open");
    // A changed picker says it is the person's choice, and back on the rule's place its reason again.
    const relay = () => place.querySelectorAll("select")[1];
    relay().value = "off";
    relay().dispatchEvent(new Event("change"));
    await wait(100);
    if (place.querySelectorAll(".map-scan-row")[1].querySelector(".map-scan-sub").textContent !== "Your choice") log("snap:fail a changed row does not say it is your choice");
    relay().value = "new";
    relay().dispatchEvent(new Event("change"));
    await wait(100);
    if (place.querySelectorAll(".map-scan-row")[1].querySelector(".map-scan-sub").textContent !== "Code no part holds, so its own part") log("snap:fail a row back on the rule's place does not give its reason");
    log("base ok");`, { map_state: mapState({ fog: { understanding: "thin" }, new_files: newFiles }) });
/**
 * Place in two presses (#1092, story 47; ticket #1102): the chip, then Place them, which sends each row's edit through the map-edit command,
 * in order; the map read again with nothing new takes the chip and the rows away, and the focus goes to the map, not the page's body.
 */
export const mapNewFilesPlaced = (): Fixture =>
  mapBaseOf(`
    ${commitHarness}
    const place = document.getElementById("map-place");
    const chip = document.querySelector("#map-new-files button");
    if (!chip) return log("snap:fail no chip for the new files");
    chip.click();
    await wait(200);
    answer("map_state", { ...${JSON.stringify(mapState({ fog: { understanding: "thin" } }))}, new_files: [] });
    [...place.querySelectorAll("button")].find((b) => b.textContent === "Place them").click();
    await wait(500);
    const edits = sentOf("map_edit");
    const placed = [{ project: "/w/plotkeeper", edit: { kind: "off-files", files: ["notes.txt"] } }, { project: "/w/plotkeeper", edit: { kind: "home", files: ["relay/main.rs", "relay/net.rs"], part: null } }];
    if (JSON.stringify(edits) !== JSON.stringify(placed)) log("snap:fail Place them sent " + JSON.stringify(edits));
    if (sentOf("map_state").length === 0) log("snap:fail the map was not read again after Place them");
    if (!document.getElementById("map-new-files").hidden || !place.hidden) log("snap:fail the chip or the rows stay once the files are placed");
    if (document.activeElement === document.body) log("snap:fail the focus fell to the body once the rows went");
    log("base ok");`, { map_state: mapState({ fog: { understanding: "thin" }, new_files: newFiles }) });
/**
 * A part's light edits (#1092, stories 55-60; ticket #1103): on a default-branch map the open card has Rename (inline), Merge into…, Split by
 * subfolders and Leave off the map; each is sent through the map-edit command at once, the edit toast says what it did, and its Undo sends the
 * undo and the map is read again.
 */
export const mapPartEdits = (): Fixture =>
  mapBaseOf(`
    ${commitHarness}
    const edited = { map: ${JSON.stringify(mapFile)}, from: "default-branch", created: [], reshaped: [], pending: 1 };
    answer("map_edit", edited);
    answer("map_edits_undo", { ...edited, pending: 0 });
    document.querySelector("#map .plate[data-id=core] > .plate-open").click();
    await wait(300);
    const editRow = () => document.querySelector("#map-sheet .sheet-edits");
    if (!editRow() || editRow().checkVisibility()) return log("snap:fail the edits are not under Details");
    document.querySelector("#map-sheet .sheet-details").click();
    const names = [...editRow().querySelectorAll("button")].map((b) => b.textContent);
    if (JSON.stringify(names) !== JSON.stringify(["Rename", "Split by subfolders", "Leave off the map"]) || !editRow().querySelector("select")) log("snap:fail the card's edits are " + JSON.stringify(names));
    frame("a part's edits");
    checkColours("a part's edits");
    editRow().querySelector("button").click();
    const field = editRow().querySelector("input");
    if (!field || document.activeElement !== field) return log("snap:fail Rename opened no focused field");
    field.value = "Engine";
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await wait(300);
    if (JSON.stringify(sentOf("map_edit")) !== JSON.stringify([{ project: "/w/plotkeeper", edit: { kind: "rename", part: "core", name: "Engine" } }])) log("snap:fail Rename sent " + JSON.stringify(sentOf("map_edit")));
    const toast = document.getElementById("edit-toast");
    if (toast.hidden || !toast.textContent.startsWith("Renamed ")) return log("snap:fail the edit toast says " + JSON.stringify(toast.textContent) + (toast.hidden ? " (hidden)" : ""));
    if (sentOf("map_state").length === 0) log("snap:fail the map was not read again after the edit");
    frame("with the Undo toast");
    checkColours("with the Undo toast");
    [...toast.querySelectorAll("button")].find((b) => b.textContent === "Undo").click();
    await wait(300);
    if (sentOf("map_edits_undo").length !== 1) log("snap:fail Undo sent " + JSON.stringify(sentOf("map_edits_undo")));
    if (!toast.hidden) log("snap:fail the toast stays after Undo");
    const pick = editRow().querySelector("select");
    pick.value = "shell";
    pick.dispatchEvent(new Event("change"));
    await wait(300);
    const merge = sentOf("map_edit")[1]?.edit;
    if (JSON.stringify(merge) !== JSON.stringify({ kind: "merge", part: "core", into: "shell" })) log("snap:fail Merge into sent " + JSON.stringify(merge));
    log("base ok");`, { map_state: mapState({ fog: { understanding: "thin" } }) });
/**
 * The pending edits bar (#1092, stories 63-65; ticket #1103): a default-branch map with two edits kept over it says "2 edits not in the repo"
 * with Open a PR, Write to checkout and Discard, and why an edit was dropped; Open a PR and Write to checkout send their commands and read the
 * map again, and Discard asks first.
 */
export const mapEditsBar = (): Fixture =>
  mapBaseOf(`
    ${commitHarness}
    answer("map_edits_pr", { number: 9, url: "https://github.com/o/r/pull/9" });
    answer("map_edits_write", { kind: "written", path: "/w/plotkeeper/system-map.json" });
    const box = document.getElementById("map-edits");
    if (box.hidden) return log("snap:fail no bar over a map with pending edits");
    if (!box.textContent.startsWith("2 edits not in the repo")) log("snap:fail the bar says " + JSON.stringify(box.textContent));
    if (!box.textContent.includes("An edit was dropped: Renamed Gone no longer applies")) log("snap:fail the bar gives no note: " + JSON.stringify(box.textContent));
    const editPress = (words) => [...box.querySelectorAll("button")].find((b) => b.textContent === words);
    const names = [...box.querySelectorAll("button")].map((b) => b.textContent);
    if (JSON.stringify(names) !== JSON.stringify(["Open a PR", "Write to checkout", "Discard"])) log("snap:fail the bar's buttons are " + JSON.stringify(names));
    frame("the pending edits bar");
    checkColours("the pending edits bar");
    editPress("Open a PR").click();
    await wait(300);
    if (sentOf("map_edits_pr").length !== 1) log("snap:fail Open a PR sent " + JSON.stringify(sentOf("map_edits_pr")));
    editPress("Write to checkout").click();
    await wait(300);
    if (sentOf("map_edits_write").length !== 1) log("snap:fail Write to checkout sent " + JSON.stringify(sentOf("map_edits_write")));
    if (sentOf("map_state").length < 2) log("snap:fail the map was not read again after the presses");
    editPress("Discard").click();
    await wait(200);
    if (!document.getElementById("confirm-dialog").open) log("snap:fail Discard did not ask first");
    if (sentOf("map_edits_discard").length) log("snap:fail Discard sent before it was confirmed");
    document.getElementById("confirm-yes").click();
    await wait(300);
    if (sentOf("map_edits_discard").length !== 1) log("snap:fail a confirmed Discard sent " + JSON.stringify(sentOf("map_edits_discard")));
    log("base ok");`, { map_state: mapState({ edits: { count: 2, notes: ["Renamed Gone no longer applies"], pr: null, written: false, committed: false } }) });
/** A map waiting on its draft PR (#753, story 26): drawn from plotkeeper's copy, the head says "Map waiting on PR #7", and nothing asks more. */
export const mapPendingOpen = (): Fixture =>
  mapBaseOf(`
    const ref = document.getElementById("map-ref");
    if (ref.textContent !== "Map waiting on PR #7") log("snap:fail the head says " + JSON.stringify(ref.textContent));
    if (!document.querySelector("#map .plate[data-id=shell]")) return log("snap:fail the map waiting on its PR is not drawn");
    if (!document.getElementById("map-pending").hidden) log("snap:fail an open PR's map shows a closed PR's ways forward");
    if (!document.getElementById("map-problems").hidden) log("snap:fail a pending map has a problems banner");
    frame("waiting on its PR");
    log("base ok");`, { map_state: pendingState(false) });
/**
 * A map whose draft PR closed unmerged (#753, story 28): still drawn, the head says "Map not in the repo", and under it the line and the three
 * ways forward, a named group: Write to the checkout's path, Open a draft PR, and Discard.
 */
export const mapPendingClosed = (): Fixture =>
  mapBaseOf(`
    const ref = document.getElementById("map-ref");
    if (ref.textContent !== "Map not in the repo") log("snap:fail the head says " + JSON.stringify(ref.textContent));
    if (!document.querySelector("#map .plate[data-id=shell]")) return log("snap:fail the closed PR's map is not drawn");
    const box = document.getElementById("map-pending");
    if (box.hidden) return log("snap:fail no ways forward for the closed PR's map");
    if (!box.textContent.includes("PR #7 closed without merging")) log("snap:fail the line says " + box.textContent);
    const group = box.querySelector('[role="group"]');
    if (!group?.getAttribute("aria-label")) log("snap:fail the ways forward are not a named group");
    const order = [...box.querySelectorAll("button")].map((b) => b.dataset.key);
    if (JSON.stringify(order) !== JSON.stringify(["pending write", "pending pr", "pending discard"])) log("snap:fail the ways forward come in the order " + JSON.stringify(order));
    const write = box.querySelector('[data-key="pending write"]');
    if (write?.textContent !== "Write system-map.json to /w/plotkeeper") log("snap:fail Write says " + JSON.stringify(write?.textContent));
    for (const b of box.querySelectorAll("button")) if (b.hasAttribute("aria-disabled")) log("snap:fail " + b.dataset.key + " is muted");
    frame("with a closed PR");
    checkColours("with a closed PR");
    log("base ok");`, { map_state: pendingState(true) });
/**
 * A closed PR's ways forward pressed (#753, story 28): Open a draft PR muted with why while `gh` is logged out sends nothing; Discard asks
 * first, then sends; Write sends, and once written the map shows from the checkout, "Map not committed yet", with no ways forward left.
 */
export const mapPendingSteps = (): Fixture =>
  mapOpened(`
    ${draftHarness}
    const press = (key) => document.querySelector('#map-pending [data-key="' + key + '"]');
    if (!press("pending write")) return log("snap:fail no ways forward for the closed PR's map");
    if (press("pending pr").getAttribute("aria-disabled") !== "true") log("snap:fail Open a draft PR is not muted with gh logged out");
    if (hintText(press("pending pr")) !== ${JSON.stringify(ghLoggedOut)}) log("snap:fail the muted button's hint says " + JSON.stringify(hintText(press("pending pr"))));
    press("pending pr").click();
    await wait(200);
    if (sentOf("map_pending_pr").length) log("snap:fail a muted Open a draft PR reached the server");
    ${confirmFirst(`document.querySelector('#map-pending [data-key="pending discard"]').click()`, "map_pending_discard", "Discard map", ["plotkeeper's copy", "closed PR stays"])}
    await wait(300);
    // A no to the replace question writes nothing and opens no Keep it current card.
    answer("map_pending_write", { kind: "replace", path: "/w/plotkeeper/system-map.json", problem: ${JSON.stringify(brokenFile)}, seen: "00c0ffee00c0ffee" });
    press("pending write").click();
    await wait(300);
    const dialog = document.getElementById("confirm-dialog");
    if (!dialog.matches(":modal")) return log("snap:fail the closed PR's Write did not ask before replacing the file");
    [...dialog.querySelectorAll("button")].find((b) => b.textContent === "Cancel").click();
    await wait(600);
    if (!document.getElementById("map-keep").hidden) log("snap:fail a no to the replace question opened Keep it current");
    answer("map_pending_write", { kind: "written", path: "/w/plotkeeper/system-map.json" });
    answer("map_state", ${JSON.stringify(mapState({ from: "checkout" }))});
    press("pending write").click();
    await wait(600);
    if (JSON.stringify(sentOf("map_pending_write")) !== JSON.stringify([{ project: "/w/plotkeeper" }, { project: "/w/plotkeeper" }])) log("snap:fail Write sent " + JSON.stringify(sentOf("map_pending_write")));
    if (document.getElementById("map-keep").hidden) log("snap:fail the card does not open after the closed PR's Write");
    if (document.getElementById("map-ref").textContent !== "Map not committed yet") log("snap:fail the head says " + document.getElementById("map-ref").textContent);
    if (!document.getElementById("map-pending").hidden) log("snap:fail the ways forward stay once the map is written");
    log("pending steps ok");`, {
    map_state: pendingState(true, { pr_muted: ghLoggedOut }),
    budget: 9000,
    snapDone: "pending steps ok",
  });
/** The default branch's map gets no banner, whatever its check would say: CI owns that (#753). */
export const mapDefaultNoBanner = () =>
  mapOpened(`
    if (!document.getElementById("map-problems").hidden) log("snap:fail the default branch's map has a problems banner");
    if (document.getElementById("map-ref").textContent !== "origin/main · 35745b1") log("snap:fail the head lost its ref: " + document.getElementById("map-ref").textContent);
    if (document.getElementById("map-commit").checkVisibility()) log("snap:fail the default branch's map offers Commit map");
    log("default ok");`, { map_state: mapState() });
/** A project whose folder is in no git repository (#753): it says so, and offers no prompt and no button. */
export const mapNotGit = () =>
  mapOpened(`
    const empty = document.querySelector("#map .map-empty");
    if (!empty?.textContent.includes("Not a git repository: no map")) return log("snap:fail the non-git folder says " + document.getElementById("map-body").textContent);
    if (empty.querySelector(".map-draft, .btn")) log("snap:fail the non-git folder offers a prompt or a button");
    if (document.getElementById("pre-flight-button").checkVisibility()) log("snap:fail the non-git folder offers Pre-flight");
    if (!document.getElementById("map-problems").hidden) log("snap:fail a problems banner with no map");
    log("not git ok");`, { map_state: mapState({ status: "not-git", source: null, from: null, reference: null, commit: null, note: "not a git repository: no map" }) });

/**
 * The map's marks show their hint to the real pointer (spec #582, ticket 4): a plate's law mark, a broken-law mark and a link's mark on
 * its line (an SVG shape) each open a hint beside them after the delay, and none is in the Tab order, or has a title.
 */
export const mapMarkHints = (): Fixture => {
  // A law on a link, which draws the mark on its line.
  const file = JSON.parse(mapFile);
  file.laws.push({ id: "shell-core-fed", on: "shell-core", backing: "check", text: "The shell tells the core only what the log says." });
  return {
  ...mapOpened(
    `
      const hintOf = (node) => document.getElementById(node.getAttribute("data-hint"));
      const beside = (hint, trigger) => {
        const [h, t] = [hint.getBoundingClientRect(), trigger.getBoundingClientRect()];
        const apart = Math.max(h.top - t.bottom, t.top - h.bottom);
        return apart >= -1 && apart <= 24 && h.right > t.left && h.left < t.right;
      };
      for (const [name, selector] of [["a law mark", "#map .plate .law-mark"], ["the broken-law mark", "#map .plate .law-broken"], ["a link's mark", "#map .map-links .link-mark"]]) {
        const mark = document.querySelector(selector);
        if (!mark) return log("snap:fail the map has no " + name);
        if (mark.getAttribute("role") !== "img" || !mark.getAttribute("aria-label")) log("snap:fail " + name + " is no role img with an aria-label");
        if (mark.hasAttribute("tabindex") || mark.hasAttribute("title")) log("snap:fail " + name + " takes the Tab order or has a title");
        const hint = hintOf(mark);
        if (!hint) return log("snap:fail " + name + " has no hint");
        await __snapMove(mark);
        await wait(570);
        if (!hint.matches(":popover-open")) return log("snap:fail " + name + "'s hint did not open on the pointer");
        if (hint.textContent !== mark.getAttribute("aria-label")) log("snap:fail " + name + "'s hint says " + JSON.stringify(hint.textContent));
        if (!beside(hint, mark)) log("snap:fail " + name + "'s hint is not beside it " + JSON.stringify([hint.getBoundingClientRect(), mark.getBoundingClientRect()]));
      }
      log("mark hints ok");`,
    { map_state: mapState({ source: JSON.stringify(file), ci: { ...brokenCi, at: "2026-11-24T10:00:00Z" } }) },
  ),
  realPointer: true,
  snapDone: "mark hints ok",
  };
};
/**
 * The plan's light on the map (spec #892, ticket #900): a plan waits in the plan view on its first step, whose parts, Core and Shell, take
 * the brief's ring and their link its light; Window, the second step's, is dashed with its step's number and "+1 new"; every other plate
 * dims. Understanding, dimmed, keeps the open session's footprint brackets and its thick fog at full strength. Hovering step
 * 2's number previews Window; the picture is taken once the pointer has left it.
 */
export const mapPlanLight = (): Fixture => {
  const text = [
    "# Row folds",
    "",
    "## Keep the fold state",
    "Keep each row's fold state in `core/src/rows.rs`, read by the shell in `src-tauri/src/fold.rs`.",
    "",
    "## Fold toggle",
    "Add a fold toggle to each row in `ui/list.ts`, drawn in `ui/fold.ts`.",
    "",
    "## Verification",
    "- Run `npm run check`.",
  ].join("\n");
  const fixture = planWaiting(text, [["core/src/rows.rs", "core", true], ["src-tauri/src/fold.rs", "shell", false], ["ui/list.ts", "window", true], ["ui/fold.ts", "window", false]]);
  const session = fixture.selected.session;
  // The session strays: its latest turn also touched Understanding, which no step names.
  const latest = session.turns.at(-1);
  latest?.files?.files.push({ ...latest.files.files[0], path: "understanding/src/brief.rs" });
  return {
    ...fixture,
    map_state: { ...fixture.map_state, fog: { understanding: "thick", core: "thin" }, next: { part: "understanding", why: "a law, link or flow changed here" } },
    map_place: { "ui/style.css": ["window"], "ui/list.ts": ["window"], "ui/tests/rows.test.mjs": ["window"], "understanding/src/brief.rs": ["understanding"] },
    snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      const plate = (id) => document.querySelector("#map .plate[data-id=" + id + "]");
      const ids = (cls) => [...document.querySelectorAll("#map .plate." + cls)].map((p) => p.dataset.id).sort().join();
      await wait(400);
      if (!document.getElementById("plan-view").checkVisibility()) return log("snap:fail no plan view");
      if (ids("plan-lit") !== "core,shell") log("snap:fail lit: " + ids("plan-lit"));
      if (ids("plan-planned") !== "window") log("snap:fail dashed: " + ids("plan-planned"));
      if (ids("plan-dim") !== "daemon,hook,plugins,understanding,workbench") log("snap:fail dimmed: " + ids("plan-dim"));
      const lines = [...document.querySelectorAll("#map .link.plan-lit")].map((l) => l.dataset.link).join();
      if (lines !== "shell-core") log("snap:fail lit lines: " + lines);
      const badges = (id) => plate(id)?.querySelector(".plan-badges")?.textContent ?? "";
      if (badges("core") !== "1" || badges("shell") !== "1+1 new" || badges("window") !== "2+1 new") log("snap:fail badges: " + ["core", "shell", "window"].map(badges).join(" | "));
      if (getComputedStyle(plate("window")).outlineStyle !== "dashed") log("snap:fail Window's outline is not dashed");
      // A dimmed plate's body dims; its chip, brackets and fog do not.
      const u = plate("understanding");
      if (!u.classList.contains("foot-firm") || !u.classList.contains("fog-thick")) log("snap:fail Understanding lost its brackets or fog: " + u.className);
      const opacity = (node, pseudo) => getComputedStyle(node, pseudo).opacity;
      if (opacity(u) !== "1" || opacity(u.querySelector(".plate-chips")) !== "1" || Number(opacity(u.querySelector(".plate-fog"))) < 0.6) log("snap:fail the chip, the fog or the plate is dimmed");
      if (opacity(u.querySelector(".plate-open")) === "1" || getComputedStyle(u, "::before").content === "none") log("snap:fail Understanding's body is not dimmed");
      if (getComputedStyle(u, "::after").content === "none") log("snap:fail Understanding's brackets are not drawn");
      // Step 2's number previews Window; leaving it ends the preview.
      const two = document.querySelector('#plan-view .plan-steps button[data-key="plan-step-1"]');
      two.dispatchEvent(new PointerEvent("pointerenter"));
      await wait(50);
      if (!plate("window").classList.contains("plan-preview") || getComputedStyle(plate("window")).outlineStyle !== "solid") log("snap:fail hovering step 2 did not preview Window");
      two.dispatchEvent(new PointerEvent("pointerleave"));
      await wait(50);
      if (ids("plan-preview") !== "") log("snap:fail the preview stayed: " + ids("plan-preview"));
      log("plan light ok");`,
    snapDone: "plan light ok",
  };
};
// Update map's scope and run (#1106): Hook and Core drifted, Relay new; the run's groups, and a rewrite of Core and a first text of Relay.
const updateScope = {
  parts: [{ id: "relay", new: true, files: 12 }, { id: "hook", new: false, files: 4 }, { id: "core", new: false, files: 9 }],
  estimate: { text: "about 1–2% of the 5-hour window", measured: "2026-12-01" },
  plan: "max" as const,
  run_unavailable: null,
  prompt: "Update system-map.json: write the text of relay and re-check hook and core. Run `npx plotkeeper map check` until it passes. Never remove or loosen a law, or add a link, only to make it pass: say so in the PR instead.",
  leftover: false,
};
const updateRun = (groups: MapDraft["groups"], proposals: MapRewrite[]): MapDraft => ({
  map: mapFile, groups, verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/plotkeeper/system-map.json", update: true, proposals,
});
const updateText = (extra: object) => ({ cites: [], ...extra });
const updateProposals: MapRewrite[] = [
  { part: "core", new: false, text: updateText({ caption: "Turns events into session state and the map's fog", purpose: "Folds each agent event into one session state." }), before: updateText({ caption: "Turns events into session state", purpose: "" }), why: "The caption leaves out the fog the part now computes.", summary: "Its caption missed the fog." },
  { part: "hook", new: false, text: updateText({ caption: "Records every agent event" }), before: updateText({ caption: "Records every agent event" }), why: null, summary: null },
];
const updateDone: MapDraft["groups"] = [{ parts: ["hook", "core"], zones: [], state: "done", why: null, redraft: false, undone: false }];
const lawFlag = { part: "core", item: "law:core-order/text", name: "core-order", summary: "Events can now arrive out of order.", changed: false };

/** A live First map can be kept or sent to the Update map estimate from the sheet. */
export const mapSheetNotVerified = (): Fixture =>
  mapOpened(`
    ${draftHarness}
    const sheet = document.getElementById("map-sheet");
    const live = (id) => document.querySelector("#map .plate[data-id=" + id + "] > .plate-open");
    live("app").click();
    await wait(300);
    if (!live("app").textContent.includes("Not verified") || !sheet.textContent.includes("Shortened to fit")) return log("snap:fail no shortening mark or reason");
    answer("map_keep_text", { refuse: "The data folder is read-only" });
    button(sheet, "Keep this text").click();
    await wait(100);
    if (!sheet.querySelector("[role=status]")?.textContent.includes("read-only") || button(sheet, "Keep this text").disabled) log("snap:fail Keep failed silently or cannot retry");
    answer("map_keep_text", null);
    answer("map_state", ${JSON.stringify({ ...savedCheckout, not_verified: { cli: flagged.cli.why } })});
    button(sheet, "Keep this text").click();
    await wait(300);
    if (sentOf("map_keep_text")[0]?.part !== "app" || live("app").textContent.includes("Not verified")) log("snap:fail Keep did not clear App");
    live("cli").click();
    await wait(300);
    if (!sheet.textContent.includes(${JSON.stringify(flagged.cli.why)}) || !button(sheet, "Keep this text")?.checkVisibility()) log("snap:fail missing reviewer reason or Keep");
    answer("map_update_scope", ${JSON.stringify({ ...updateScope, parts: [{ id: "cli", new: false, not_verified: true, files: 1 }] })});
    button(sheet, "Rewrite with Update map").click();
    await wait(300);
    const panel = document.getElementById("map-update");
    if (panel.hidden || !panel.textContent.includes("Command line · Not verified") || sentOf("map_update_start").length) log("snap:fail expected just the estimate: " + panel.textContent);
    button(panel, "Not now").click();
    await wait(300);
    if (!sheet.textContent.includes("Not verified") || !button(sheet, "Rewrite with Update map")?.checkVisibility()) log("snap:fail missing live sheet");
    if (document.activeElement !== button(sheet, "Rewrite with Update map")) log("snap:fail focus did not return to Rewrite");
    document.activeElement.blur();
    await wait(300);
    log("not verified ok");`, {
    map_state: { ...savedCheckout, not_verified: { app: "Shortened to fit", cli: flagged.cli.why } },
    motion: "reduce",
    snapDone: "not verified ok",
  });

/** An open law flag and an edited purpose show under the purpose while Details is closed (#1187). */
export const mapSheetDrifted = (): Fixture => {
  const file = JSON.parse(mapFile);
  file.parts.find((part: { id: string }) => part.id === "core").purpose = "Turns events into session state and keeps their order.";
  return mapBaseOf(`
    document.querySelector("#map .plate[data-id=core] > .plate-open").click();
    await wait(300);
    const driftedSheet = document.getElementById("map-sheet");
    const note = driftedSheet.querySelector(".sheet-purpose + .sheet-drifted");
    if (!note?.checkVisibility() || driftedSheet.querySelector(".sheet-details")?.getAttribute("aria-expanded") !== "false") log("snap:fail the note is missing with Details closed");
    const flags = [...driftedSheet.querySelectorAll(".map-drift-flags li")].filter((li) => li.checkVisibility()).map((li) => li.textContent);
    if (JSON.stringify(flags) !== JSON.stringify(["core-order · Events can now arrive out of order.", "Core purpose · It also tracks workers. · changed, not checked yet"])) log("snap:fail the sheet flags say " + JSON.stringify(flags));
    checkColours("with the drifted sheet");
    log("base ok");`, {
    map_state: mapState({ source: JSON.stringify(file), drifted: ["core"], drift_flags: [lawFlag,
      { part: "core", item: "part:core/purpose", name: "Core purpose", summary: "It also tracks workers.", changed: true }] }),
  });
};

/** A completed check with only a law flag has no rewrite and lists why the law is still flagged (#1187). */
export const mapUpdateLawFlag = (): Fixture =>
  mapBaseOf(`
    const upd = document.getElementById("map-update");
    const flags = [...upd.querySelectorAll(".map-drift-flags li")].filter((li) => li.checkVisibility()).map((li) => li.textContent);
    if (JSON.stringify(flags) !== JSON.stringify(["core-order · Events can now arrive out of order."])) log("snap:fail the panel flags say " + JSON.stringify(flags));
    if (upd.textContent.includes("Everything checked is still true") || upd.querySelector(".map-update-rewrite")) log("snap:fail the law-only run shows an all-clear or a rewrite");
    checkColours("with the law flag");
    log("base ok");`, {
    map_state: mapState({ drifted: ["core"], drift_flags: [lawFlag] }),
    map_draft: { ...updateRun([{ ...updateDone[0], parts: ["core"], check: true }], []), ready: true, drift_flags: [lawFlag] },
  });
/**
 * The drifted chip and Update map's estimate (#1092, stories 49-50, 53; ticket #1106): "2 parts drifted · Update map" in the head, a note on a
 * drifted part's card, and a press that opens the estimate (the parts, a time, "Uses your Claude subscription") and starts nothing; only Start
 * sends `map_update_start`. Without `claude` the press opens the copy-prompt and offers no Start.
 */
export const mapUpdateEstimate = (): Fixture =>
  mapBaseOf(`
    ${commitHarness}
    const chip = () => document.querySelector("#map-drifted button");
    const upd = document.getElementById("map-update");
    if (chip()?.textContent !== "2 parts drifted · Update map") return log("snap:fail the chip says " + JSON.stringify(chip()?.textContent));
    if (!upd.hidden) log("snap:fail the estimate shows before the chip is pressed");
    document.querySelector("#map .plate[data-id=core] > .plate-open").click();
    await wait(300);
    const drifted = document.querySelector("#map-sheet .sheet-drifted");
    if (!drifted?.checkVisibility() || document.querySelector("#map-sheet .sheet-details")?.getAttribute("aria-expanded") !== "false") log("snap:fail the drifted note is missing with Details closed");
    if (document.querySelector("#map-sheet .map-drift-flags")) log("snap:fail the sheet has a flag list with no flags");
    answer("map_update_scope", ${JSON.stringify(updateScope)});
    chip().click();
    await wait(300);
    if (upd.hidden || chip().getAttribute("aria-expanded") !== "true") return log("snap:fail the press opened no estimate");
    const line = upd.querySelector(".map-update-line")?.textContent ?? "";
    if (!/^3 parts · about .+ · Uses your Claude subscription$/.test(line)) log("snap:fail the estimate line says " + JSON.stringify(line));
    const parts = [...upd.querySelectorAll("[data-key='update parts'] li")].map((li) => li.textContent);
    if (JSON.stringify(parts) !== JSON.stringify(["relay · new · 12 files", "Hook · drifted · 4 files", "Core · drifted · 9 files"])) log("snap:fail the parts are " + JSON.stringify(parts));
    const usage = upd.querySelector(".map-update-line");
    chip().focus();
    usage.focus();
    await wait(600);
    const tip = document.getElementById(usage.getAttribute("aria-describedby"));
    if (!tip?.matches(":popover-open") || !tip.textContent.startsWith("about 1–2% of the 5-hour window.")) log("snap:fail focus on the usage line does not open its share: " + tip?.textContent);
    usage.blur();
    if (sentOf("map_update_start").length) log("snap:fail the run started before Start was pressed");
    frame("with the Update map estimate");
    checkColours("with the Update map estimate");
    answer("map_update_start", ${JSON.stringify(updateRun([{ parts: ["hook", "core"], zones: [], state: "checking", why: null, redraft: false, undone: false }], []))});
    [...upd.querySelectorAll("button")].find((b) => b.textContent === "Start Update map").click();
    await wait(400);
    if (sentOf("map_update_start").length !== 1) log("snap:fail Start sent " + sentOf("map_update_start").length + " runs");
    const bar = upd.querySelector("progress");
    if (!bar || bar.getAttribute("aria-label") !== "Update map progress") log("snap:fail the run shows no labelled bar");
    frame("with the Update map run");
    checkColours("with the Update map run");
    answer("map_draft", ${JSON.stringify(updateRun(updateDone, [updateProposals[0]]))});
    __snapEmit("map-landed", "/w/plotkeeper");
    await wait(400);
    answer("map_draft", null);
    const keep = upd.querySelector("[data-key='update keep core']");
    keep.focus();
    keep.click();
    await wait(500);
    if (!upd.hidden || upd.children.length) log("snap:fail the old estimate returned after the last Keep");
    if (document.activeElement !== chip()) log("snap:fail focus did not return to the remaining drifted chip");
    chip().click();
    await wait(300);
    if (!upd.querySelector("[data-key='update start']")) return log("snap:fail the chip did not reopen the estimate");
    // A run started in another window replaces this window's open estimate.
    answer("map_draft", ${JSON.stringify(updateRun(updateDone, [updateProposals[1]]))});
    __snapEmit("map-landed", "/w/plotkeeper");
    await wait(400);
    answer("map_draft", null);
    upd.querySelector("[data-key='update undo hook']").click();
    await wait(500);
    if (!upd.hidden || upd.children.length) log("snap:fail the old estimate returned after the last Undo");
    log("base ok");`, { budget: 9000, map_state: mapState({ fog: { understanding: "thin" }, drifted: ["hook", "core"] }) });
/** Either reason leaves Update map's scoped copy-prompt available and hides Start. */
export const mapUpdateNoClaude = () => updateUnavailable("Claude Code was not found.");
export const mapUpdateRunsRefused = () => updateUnavailable(runsRefused);
const updateUnavailable = (reason: string): Fixture =>
  mapBaseOf(`
    ${commitHarness}
    const upd = document.getElementById("map-update");
    document.querySelector("#map-drifted button").click();
    await wait(300);
    const why = upd.querySelector("[data-key='update unavailable']")?.textContent;
    if (why !== ${JSON.stringify(reason + " Give this to your own agent, in the project:")}) log("snap:fail Update map gives the wrong reason: " + JSON.stringify(why));
    if (!upd.querySelector(".map-draft")?.textContent.includes("relay")) log("snap:fail the copy-prompt is missing or does not name the parts");
    if (!upd.querySelector(".copy-icon")) log("snap:fail the prompt has no copy button");
    if ([...upd.querySelectorAll("button")].some((b) => b.textContent === "Start Update map")) log("snap:fail Start shows for an unavailable run");
    if (sentOf("map_update_start").length) log("snap:fail an unavailable run started");
    frame("with the copy-prompt");
    checkColours("with the copy-prompt");
    log("base ok");`, { map_state: mapState({ fog: { understanding: "thin" }, drifted: ["hook", "core"] }), map_update_scope: { ...updateScope, run_unavailable: reason } });
/**
 * A rewrite with Keep or Undo (#1092, story 51; ticket #1106): the run's finished text shows the part, why it was flagged, its text before and
 * after, and Keep or Undo; each calls the server with the part and the map is read again.
 */
export const mapUpdateRewrites = (): Fixture =>
  mapBaseOf(`
    ${commitHarness}
    const upd = document.getElementById("map-update");
    if (upd.hidden) return log("snap:fail a run on the server did not show its upd");
    if (!document.getElementById("map-drifted").hidden) log("snap:fail the chip shows while a run is on");
    const cards = () => [...upd.querySelectorAll(".map-update-rewrite")];
    if (cards().length !== 2) return log("snap:fail the rewrites are " + cards().length);
    const first = cards()[0];
    if (!first.textContent.includes("Core") || !first.textContent.includes("Rewrite") || !first.textContent.includes("Its caption missed the fog.")) log("snap:fail the first card says " + JSON.stringify(first.textContent));
    if (!first.querySelector(".map-update-before") || !first.querySelector(".map-update-after")) log("snap:fail the first card has no before and after");
    frame("with a rewrite to keep");
    checkColours("with a rewrite to keep");
    answer("map_update_keep", { map: ${JSON.stringify(mapFile)}, from: "default-branch", created: [], reshaped: [], pending: 1 });
    answer("map_update_undo", null);
    const stateReads = sentOf("map_state").length;
    answer("map_draft", ${JSON.stringify(updateRun(updateDone, [updateProposals[1]]))});
    cards()[0].querySelector("[data-key='update keep core']").click();
    await wait(500);
    if (JSON.stringify(sentOf("map_update_keep")) !== JSON.stringify([{ project: "/w/plotkeeper", part: "core" }])) log("snap:fail Keep sent " + JSON.stringify(sentOf("map_update_keep")));
    if (sentOf("map_state").length <= stateReads) log("snap:fail the map was not read again after Keep");
    if (cards().length !== 1) log("snap:fail the kept rewrite stays: " + cards().length);
    answer("map_draft", ${JSON.stringify(updateRun(updateDone, []))});
    cards()[0].querySelector("[data-key='update undo hook']").click();
    await wait(500);
    if (JSON.stringify(sentOf("map_update_undo")) !== JSON.stringify([{ project: "/w/plotkeeper", part: "hook" }])) log("snap:fail Undo sent " + JSON.stringify(sentOf("map_update_undo")));
    if (cards().length !== 0) log("snap:fail the undone rewrite stays");
    if (!upd.textContent.includes("Everything checked is still true")) log("snap:fail the finished run says " + JSON.stringify(upd.textContent));
    log("base ok");`, { map_state: mapState({ fog: { understanding: "thin" }, drifted: ["hook", "core"] }), map_draft: updateRun(updateDone, updateProposals) });

/** A crossed pair of connections, one from an open Zone to an actor. */
export const mapArrange = (): Fixture => {
  const file = JSON.parse(zonesFile());
  file.parts = file.parts.filter((p: { id: string }) => ["core", "understanding", "hook", "shell"].includes(p.id));
  file.zones = file.zones.slice(0, 1);
  file.actors = [{ id: "person", name: "Person" }];
  file.links = [{ id: "one", from: "core", to: "person" }, { id: "two", from: "hook", to: "shell" }];
  file.laws = [];
  const state = mapState({ source: JSON.stringify(file), user: { tiers: {}, open: ["engine"],
    widths: { core: 310 }, inside: { engine: { core: at(185, 121), understanding: at(490, 128) } },
    positions: { engine: at(440, 155), hook: at(1380, 155), shell: at(440, 660), person: at(1380, 660) }, view: { x: 30, y: 10, scale: 0.9 } } });
  return mapOpened(`
    const state = ${JSON.stringify(state)}, original = structuredClone(state.user);
    const arrange = document.getElementById("arrange-map-button"), undo = document.getElementById("undo-arrangement-button");
    if (!arrange?.checkVisibility() || undo?.checkVisibility()) return log("snap:fail Arrange must be available beside Fit before an arrangement");
    const nodes = id => document.querySelector('#map .map-world > [data-id="' + id + '"]');
    const top = Object.keys(original.positions);
    const xy = id => [parseFloat(nodes(id).style.left), parseFloat(nodes(id).style.top)];
    const positions = () => Object.fromEntries(top.map(id => [id, xy(id)]));
    const rect = id => nodes(id).getBoundingClientRect();
    const childOffsets = () => ["core","understanding"].map(id => xy(id).map((n,i) => n - xy("engine")[i])).join();
    const offsets = childOffsets();
    if (top.some(id => String(xy(id)) !== String(original.positions[id])) || xy("understanding")[1] - xy("core")[1] !== 7)
      return log("snap:fail opening changed the saved layout");
    const area = () => {
      const edges = top.map(id => { const [x,y] = xy(id), n = nodes(id); return [x-n.offsetWidth/2, x+n.offsetWidth/2, y-n.offsetHeight/2, y+n.offsetHeight/2]; });
      const edge = i => edges.map(e => e[i]);
      return (Math.max(...edge(1))-Math.min(...edge(0))) * (Math.max(...edge(3))-Math.min(...edge(2)));
    };
    const originalArea = area();
    const side = (a,b,c) => Math.sign((b[0]-a[0])*(c[1]-a[1]) - (b[1]-a[1])*(c[0]-a[0]));
    const crossed = () => {
      const [a,b,c,d] = ["one","two"].flatMap(id => {
        const line = document.querySelector('#map .link[data-link="' + id + '"]');
        return [1,2].map(i => [Number(line.getAttribute("x"+i)),Number(line.getAttribute("y"+i))]);
      });
      return side(a,b,c)*side(a,b,d)<0 && side(c,d,a)*side(c,d,b)<0;
    };
    if (!crossed()) return log("snap:fail expected crossed links before Arrange");
    const batches = [], written = [];
    let release, rejectResize, holdResize = false, refuse = false;
    const sent = window.fetch;
    window.fetch = async (url, init) => {
      const command = String(url).split("/").pop();
      if (command === "map_state") return {ok:true, json:async () => structuredClone(state)};
      if (command === "map_save_view") {
        const {view} = JSON.parse(init.body);
        await new Promise(resolve => release = resolve);
        state.user.view = view; written.push("camera");
      }
      if (command === "map_save_layout") {
        const {project,layout} = JSON.parse(init.body);
        if (project !== state.project) throw Error("wrong project");
        batches.push(layout);
        if (holdResize && layout.widths) {
          holdResize = false;
          await new Promise((_, reject) => rejectResize = () => reject(Error("fixture refused resize")));
        }
        if (refuse) throw Error("fixture refused the layout");
        ${keepLayout}
        if (layout.view) state.user.view = layout.view;
        written.push("layout");
      }
      return sent(url,init);
    };
    const canvas = () => document.querySelector("#map .map-canvas");
    const pan = async () => {
      const r = canvas().getBoundingClientRect();
      await __snapDrag({getBoundingClientRect:()=>({left:r.right-65,top:r.top+12,width:0,height:0})},20,12);
    };
    const camera = () => canvas().firstElementChild.style.transform;
    await pan(); await wait(460);
    if (!release) return log("snap:fail the pan did not start a delayed camera save");
    const before = camera();
    document.getElementById("fit-map-button").focus(); await __snapKey("Tab");
    if (document.activeElement !== arrange) return log("snap:fail Arrange did not follow Fit in Tab order");
    await __snapKey("Enter"); release(); await wait(210);
    if (written.join() !== "camera,layout") return log("snap:fail a late camera save overtook Arrange: " + written);
    const arranged = positions(), framed = camera(), first = batches[0];
    const shape = layout => Object.keys(layout ?? {}).sort().join() === "inside,positions,view" && Object.keys(layout.inside.engine).sort().join() === "core,understanding" && Object.keys(layout.positions).sort().join() === [...top].sort().join();
    if (!shape(first) || framed === before || crossed() || area() >= originalArea) return log("snap:fail Arrange did not frame and untangle the whole map in one batch");
    for (const [i,id] of top.entries()) {
      const a = rect(id), c = canvas().getBoundingClientRect();
      if (a.left < c.left+31 || a.top < c.top+31 || a.right > c.right-31 || a.bottom > c.bottom-31) return log("snap:fail Fit missed " + id);
      for (const other of top.slice(i+1)) {
        const b = rect(other);
        if (a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top) return log("snap:fail overlapping " + id + " and " + other);
      }
      if (String(xy(id)) !== String(first.positions[id])) return log("snap:fail displayed and saved position differ for " + id);
    }
    const transform = new DOMMatrix(getComputedStyle(canvas().firstElementChild).transform);
    if (Math.abs(transform.a-first.view.scale)>0.00001 || Math.abs(transform.e-first.view.x)>0.005 || Math.abs(transform.f-first.view.y)>0.005) return log("snap:fail the saved camera did not match Fit");
    if (childOffsets() === offsets || nodes("core").offsetWidth !== 310 || xy("understanding")[1] - xy("core")[1] !== 12 ||
        first.inside.engine.understanding[1] - first.inside.engine.core[1] !== 12) return log("snap:fail Arrange missed the stagger or changed a child's width");
    const staggered = childOffsets();
    const old = nodes("hook"); window.dispatchEvent(new Event("focus")); await wait(180);
    if (old === nodes("hook") || childOffsets() !== staggered || JSON.stringify(positions()) !== JSON.stringify(arranged) || camera() !== framed) return log("snap:fail stubbed reload lost arrangement");
    await pan();
    if (camera() === framed || !undo.checkVisibility()) return log("snap:fail pan retired Undo");
    arrange.focus(); await __snapKey("Tab");
    if (document.activeElement !== undo) return log("snap:fail Undo did not follow Arrange");
    await __snapKey("Space"); await wait(450);
    if (childOffsets() !== offsets || JSON.stringify(batches[1]?.inside) !== JSON.stringify(original.inside) || camera() !== before || !shape(batches[1]) || JSON.stringify(positions()) !== JSON.stringify(original.positions) || written.join() !== "camera,layout,layout") return log("snap:fail Undo did not restore the prior layout and camera");
    if (document.activeElement !== arrange || undo.checkVisibility()) return log("snap:fail keyboard Undo lost focus");
    await __snapClick(arrange); await __snapClick(arrange); await __snapClick(undo);
    if (JSON.stringify(positions()) !== JSON.stringify(arranged) || undo.checkVisibility()) return log("snap:fail latest Arrange did not replace Undo");
    await __snapClick(arrange);
    const prior = JSON.stringify(positions());
    refuse = true;
    await __snapDrag(nodes("hook").querySelector(".plate-open"), 30, 15);
    if (!undo.checkVisibility() || JSON.stringify(positions()) !== prior) log("snap:fail refused move lost geometry or Undo");
    refuse = false;
    holdResize = true;
    const children = ["core", "understanding"].map(xy);
    nodes("core").querySelector(".plate-resize").focus();
    await __snapKey("ArrowRight");
    await __snapKey("ArrowRight");
    await __snapDrag(nodes("understanding").querySelector(".plate-open"), 0, 28);
    if (!rejectResize) return log("snap:fail resize never reached persistence");
    rejectResize(); await wait(120);
    const lastResize = batches.at(-2), lastMove = batches.at(-1);
    if (nodes("core").offsetWidth !== 326 || lastResize.widths?.core !== 326 || lastResize.heights?.core !== 76 || lastMove.inside?.engine?.understanding?.[0] !== 525)
      return log("snap:fail later edits retained rejected width or offsets: " + JSON.stringify([lastResize, lastMove]));
    // Core's left edge stays still, so its centre moves by half of the one saved step.
    if (Math.abs(children[0][0] + 8 - xy("core")[0]) > 0.01 || children[0][1] !== xy("core")[1] || Math.abs(children[1][0] - xy("understanding")[0]) > 0.01)
      return log("snap:fail queued edits shifted children after refusal");
    nodes("core").querySelector(".plate-resize").focus();
    await __snapKey("ArrowDown"); await wait(60);
    await __snapClick(arrange); await wait(60);
    const tall = rect("core"), next = rect("understanding");
    if (nodes("core").offsetWidth !== 326 || nodes("core").offsetHeight !== 92 || tall.right > next.left && tall.bottom > next.top) return log("snap:fail Arrange lost Core's set size or its room: " + nodes("core").offsetWidth + " by " + nodes("core").offsetHeight);
    refuse = true;
    nodes("core").querySelector(".plate-resize").focus();
    await __snapKey("Enter"); await wait(60);
    if (nodes("core").offsetWidth !== 326 || nodes("core").offsetHeight !== 92 || !undo.checkVisibility()) return log("snap:fail a refused reset lost Core's size or Undo");
    refuse = false;
    await __snapKey("Enter"); await wait(60);
    if (nodes("core").offsetWidth !== 264 || undo.checkVisibility()) return log("snap:fail a reset kept Core's size or Undo");
    await __snapClick(arrange); await wait(60);
    // A reset pressed while Core's first resize is still being saved: once that is refused Core is automatic, so the reset sends nothing.
    holdResize = true;
    const saves = batches.length;
    nodes("core").querySelector(".plate-resize").focus();
    await __snapKey("ArrowRight"); await __snapKey("Enter");
    rejectResize(); await wait(120);
    if (batches.length !== saves + 1 || nodes("core").offsetWidth !== 264 || !undo.checkVisibility()) return log("snap:fail a reset behind a refused first resize sent " + JSON.stringify(batches.slice(saves + 1)) + " and left Undo " + undo.checkVisibility());
    canvas().focus(); await __snapKey("Cmd+A"); await __snapDrag(nodes("hook").querySelector(".plate-open"),15,12);
    if (undo.checkVisibility() || Object.keys(batches.at(-1).positions).length !== top.length) return log("snap:fail a group move retained stale Undo");
    const kept = JSON.stringify(state.user);
    refuse = true; await __snapClick(arrange); await wait(120);
    if (document.getElementById("error-toast").hidden || JSON.stringify(state.user) !== kept) return log("snap:fail refusal lost the prior saved layout or feedback");
    refuse = false; await __snapClick(arrange);
    const changed = JSON.parse(state.source);
    changed.actors = []; changed.links = changed.links.filter(l => l.to !== "person"); state.source = JSON.stringify(changed);
    window.dispatchEvent(new Event("focus")); await wait(180);
    if (nodes("person") || undo.checkVisibility()) return log("snap:fail removing the actor kept its stale Undo");
    // A first visit on another machine must produce what Arrange did, including the stagger.
    state.source = ${JSON.stringify(state.source)};
    state.user = { tiers: {}, positions: {}, widths: original.widths, inside: {}, open: ["engine"] };
    window.dispatchEvent(new Event("focus")); await wait(200);
    if (childOffsets() !== staggered || JSON.stringify(positions()) !== JSON.stringify(arranged)) return log("snap:fail first visit differs from Arrange");
    if (!top.every(id => String(state.user.positions[id]) === String(arranged[id])) ||
        JSON.stringify(state.user.inside) !== JSON.stringify(first.inside)) return log("snap:fail first visit did not save both levels");
    log("arrange ok");`, { map_state: state, realKeys: true, realPointer: true, platform: "mac", budget: 11000, snapDone: "arrange ok", realTime: true });
};

/** Draft laws on a part sheet, with the estimate, availability and checkout review rows. */
export const mapSheetDraftLaws = (mode: "estimate" | "muted" | "part-muted" | "drafts"): Fixture => {
  const muted = mode === "muted" ? "Wait for the map’s draft PR to merge." : null;
  const partReason = mode === "part-muted" ? "Open the pending edits’ PR first." : null;
  const reason = muted ?? partReason;
  const laws = mode === "drafts" ? [
    { id: "shell-reads", target: "part:shell", sentence: "The Shell reads new log entries in order.", files: ["src-tauri/log.rs"], flag: null, why: null },
    { id: "shell-core-orders", target: "link:shell-core", sentence: "The Shell sends the Core every log entry.", files: ["src-tauri/run.rs"], flag: "overreach", why: "The Shell skips malformed entries." },
  ] : [];
  return mapOpened(`
    document.querySelector("#map .plate[data-id=shell]").click();
    await wait(300);
    const draft = document.querySelector("#map-sheet .sheet-law-draft");
    const start = [...(draft?.querySelectorAll("button") ?? [])].find((button) => button.textContent === "Draft laws");
    if (!start?.checkVisibility()) return log("snap:fail the sheet has no visible Draft laws");
    if (start.parentElement.querySelector(".run-cost")?.textContent !== "Uses your Claude subscription") log("snap:fail the usage is missing beside Draft laws");
    if ((start.getAttribute("aria-disabled") === "true") !== ${reason !== null}) log("snap:fail the Draft laws availability is wrong");
    if (${JSON.stringify(reason)} && !draft.textContent.includes(${JSON.stringify(reason)})) log("snap:fail the muted reason is missing");
    const rows = [...draft.querySelectorAll(".drafted-law")];
    if (rows.length !== ${laws.length}) log("snap:fail the number of drafted laws is wrong");
    if (rows.length === 2) {
      for (const [index, law] of ${JSON.stringify(laws)}.entries()) {
        if (!rows[index].textContent.includes(law.sentence) || !rows[index].textContent.includes(law.files[0])) log("snap:fail a sentence or citation is missing");
        if ([...rows[index].querySelectorAll("button")].map((button) => button.textContent).join() !== "Keep,Edit,Drop") log("snap:fail the law decisions are missing");
      }
      const flags = [...draft.querySelectorAll(".drafted-law-flag")];
      if (flags.length !== 1 || !flags[0].textContent.includes("The Shell skips malformed entries.")) log("snap:fail the reviewer flag and reason are missing");
      const fold = document.querySelector("#map-sheet .sheet-fold-laws");
      if (fold && !fold.open) fold.querySelector("summary").click();
      if (![...document.querySelectorAll("#map-sheet .sheet-law-actions button")].some((button) => button.textContent === "Back a law" && button.checkVisibility())) log("snap:fail the existing trust law lost Back a law");
    }
    log("sheet Draft laws ok");`, {
    map_state: mapState({ from: mode === "drafts" ? "checkout" : "default-branch" }),
    law_draft: { ...base.law_draft, muted, muted_parts: partReason ? { shell: partReason } : {}, laws, estimate: { text: "about 1–3% of the 5-hour window", measured: "2026-12-01" } },
    storage: { "map-sheet-folds": JSON.stringify(["laws"]) },
  });
};
