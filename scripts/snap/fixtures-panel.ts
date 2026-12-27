// The map's left panel and a part's sheet beside it.

import { briefWritersOf, type Fixture, foldHarness } from "./base.ts";
import { briefOf, busyPlace, busySessions, mapFile, mapOpened, mapState, openBrief, pairFile, panelChecks, session, step, storySteps, subagent } from "./fixtures-shared.ts";
import { savedCheckout, week, zonesFile } from "./fixtures-map.ts";
import { planWaiting } from "./rail-fixtures.ts";
import type { BriefChapter, BriefView, HistoryRow, PastGh, PastOffer, PrPanel, RatifyRow, ReadyPr, Round, Session, SessionCall, Turn, TurnCheck, TurnSummary } from "../../ui/types.ts";

export const mapSheetWeek = (): Fixture =>
  mapOpened(`
    const opened = [];
    const real = window.fetch;
    window.fetch = (url, init) => {
      if (String(url).endsWith("/api/open_in_editor")) opened.push(JSON.parse(init.body));
      return real(url, init);
    };
    document.querySelector(".map-head .week-line button")?.click();
    const fold = document.querySelector(".sheet-fold-week");
    if (!fold || !fold.textContent.includes("This week")) return log("snap:fail no week on the sheet");
    fold.querySelector("summary").click();
    await wait(150);
    if (fold.textContent.split("#42, from the commit message").length !== 2 || fold.querySelectorAll("time[datetime]").length !== 2 ||
        !fold.textContent.includes("8 lines") || !fold.textContent.includes("4 lines")) log("snap:fail grouping, dates or lines " + fold.textContent);
    const links = [...fold.querySelectorAll("a")];
    if (links.length !== 2 || links[0].href !== "https://github.com/example/app/commit/adc1162") log("snap:fail wrong commit links");
    for (const file of fold.querySelectorAll(".editor-link")) {
      if (file.scrollWidth > file.clientWidth + 1 || file.getBoundingClientRect().right > fold.getBoundingClientRect().right + 1) log("snap:fail clipped file path " + file.textContent);
      file.click();
    }
    if (opened.some(item => item.project !== "/w/plotkeeper") || opened.map(item => item.path).join() !== "src/lib/records/on-disk/keep-a-backup-before-writing.ts,src/lib/read.ts") log("snap:fail editor " + JSON.stringify(opened));
    log("week sheet ok");`, { map_state: savedCheckout, map_week: week, snapDone: "week sheet ok", motion: "reduce" });

/** The part sheet with one law not yet ratified (#343): it says so, with Accept and Overturn. */
export const mapSheetUnratified = (): Fixture =>
  mapOpened(`
      document.querySelector("#map .plate[data-id=shell]").click();
      await wait(300);
      const laws = [...document.querySelectorAll("#map-sheet .sheet-law")];
      const open = laws.filter((l) => l.textContent.includes("Not yet ratified"));
      if (laws.length !== 2 || open.length !== 1 || !open[0].textContent.includes("Notices wait for focus.")) return log("snap:fail laws: " + laws.map((l) => l.textContent).join("|"));
      if (!open[0].querySelector(".ratify-accept") || !open[0].querySelector(".ratify-overturn")) log("snap:fail no Accept and Overturn");
      if (!open[0].closest(".sheet-fold-laws")?.open) log("snap:fail the Laws fold kept open in this browser is folded");
      log("sheet ok");`, {
    map_state: mapState({ ratify: [{ pr: 306, kind: "law", id: "shell-notice" }] }),
    // Laws was left open in this browser (#637).
    storage: { "map-sheet-folds": JSON.stringify(["laws"]) },
  });
/**
 * The part sheet explains itself (#522): Shell's sheet, with links of three kinds and two not yet ratified, with Explanations on (the
 * default), every fold left open in this browser (#637). Each fold's summary is described by the line first in its body, the selected tier
 * by its line, a kind's line follows its first link only and "Not yet ratified"'s the first unratified link only, and the ? is pressed.
 */
export const mapSheetExplained = (): Fixture =>
  mapOpened(`
      document.querySelector("#map .plate[data-id=shell]").click();
      await wait(300);
      const sheet = document.getElementById("map-sheet");
      const toggle = sheet.querySelector(".sheet-header .explain-toggle");
      if (!toggle || toggle.nextElementSibling !== sheet.querySelector(".sheet-header .sheet-close")) return log("snap:fail the ? is not beside the ×");
      if (toggle.getAttribute("aria-pressed") !== "true" || document.getElementById(toggle.getAttribute("interestfor"))?.textContent !== "Hide explanations") log("snap:fail the ?: " + toggle.getAttribute("aria-pressed") + " " + document.getElementById(toggle.getAttribute("interestfor"))?.textContent);
      const described = [...sheet.querySelectorAll("[aria-describedby]")].filter((node) => document.getElementById(node.getAttribute("aria-describedby"))?.classList.contains("explain"));
      const lines = [...sheet.querySelectorAll(".explain")];
      const summaries = [...sheet.querySelectorAll(".sheet-fold:not([hidden]) > .sheet-fold-summary")];
      if (summaries.length < 3) log("snap:fail the sheet shows " + summaries.length + " folds");
      for (const summary of summaries) {
        const line = document.getElementById(summary.getAttribute("aria-describedby"));
        if (!line?.classList.contains("explain") || summary.nextElementSibling?.firstElementChild !== line) log("snap:fail the fold's line: " + summary.textContent);
      }
      if (sheet.querySelector(".sheet-fold:not([hidden]):not([open])")) log("snap:fail a fold left open in this browser is folded");
      // The catch-up card (#1015) carries no explanation line: its labels speak for themselves.
      if (sheet.querySelector(".catch-up-card .explain")) log("snap:fail the catch-up card has an explanation line");
      const tier = sheet.querySelector('.sheet-tiers [aria-pressed="true"]');
      if (document.getElementById(tier.getAttribute("aria-describedby"))?.textContent.startsWith(tier.textContent + ":") !== true) log("snap:fail the selected tier's meaning");
      const notes = [...sheet.querySelectorAll(".sheet-link .explain-link")].map((note) => note.closest(".sheet-link").dataset.link + "=" + note.textContent.split(":")[0]);
      const rows = [...sheet.querySelectorAll(".sheet-links .sheet-link")];
      const first = (test) => rows.find(test).dataset.link;
      const want = [...new Set(rows.map((row) => row.querySelector(".sheet-link-kind")?.textContent))].map((kind) => first((row) => row.querySelector(".sheet-link-kind")?.textContent === kind) + "=" + kind);
      want.push(first((row) => row.classList.contains("unratified")) + "=Not yet ratified");
      if (notes.sort().join("|") !== want.sort().join("|")) log("snap:fail the links' lines: " + notes.join("|") + " want " + want.join("|"));
      const pending = rows.find((row) => row.classList.contains("unratified"));
      const link = pending.querySelector("details");
      const linesVisible = () => [...sheet.querySelectorAll(".sheet-link .explain-link")].every((note) => note.checkVisibility() && note.parentElement.matches(".sheet-link"));
      if (link.open || !linesVisible()) log("snap:fail explanations are not shown under the closed lines");
      link.querySelector("summary").click();
      await wait(300);
      if (!link.open || !linesVisible()) log("snap:fail explanations are not shown under the open line");
      log("explained ok");`, {
    map_state: mapState({ source: pairFile, ratify: [{ pr: 334, kind: "link", id: "understanding-shell" }, { pr: 334, kind: "link", id: "shell-daemon" }] }),
    storage: { "map-sheet-folds": JSON.stringify(["laws", "talks", "here", "holds", "history"]), "map-sheet-details": "true" },
    snapDone: "explained ok",
  });
// PR #334's brief, waiting in the tray.
const readyBrief: ReadyPr[] = [{ number: 334, title: "PR briefs on the map", head: "b".repeat(40), brief: { stale: false, writing: false, chapters: ["PR briefs on the map"], quiet: false } }];
const mapPanel = (check: string, extra: Fixture = {}): Fixture => {
  const sessions = busySessions().map((s) => (s.id === "s1" ? { ...s, turns: s.turns.map((t) => ({ ...t, id: "t1", message: "Chips on the parts a turn touches" })) } : s));
  const selected = Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }]));
  const f = mapOpened(`${panelChecks}
      await wait(300);
      if (document.querySelector("#map .map-canvas")) checkAll("on the bare map");
      ${check}`, {
    map_state: mapState({ fog: { understanding: "thin" }, ready: readyBrief }),
    map_place: busyPlace(),
    select: { __by: "id", values: selected },
    projects: [{ path: "/w/plotkeeper", gone: false, temporary: false }],
    turn_file_hunk: { text: "@@ -261,7 +261,9 @@ function drawMap(\n   const saved = positions;\n-  const added = autoPlace(items, links);\n+  // Placed once and saved, so a part never moves on its own.\n+  const added = autoPlace(items, links, saved);\n", binary: false, left_out: 0, first_line: 261 },
    ...extra,
  });
  return { ...f, sessions: extra.sessions ?? sessions, selected: null, snapDone: "panel ok" };
};
const manyPrs = (expanded: boolean): Fixture => mapPanel(`
      const tray = document.getElementById("map-tray");
      const toggle = () => tray.querySelector(".tray-toggle");
      if (toggle()?.textContent !== "Show all (98)" || tray.querySelectorAll(".tray-row").length !== 2)
        return log("snap:fail expected two rows and Show all (98)");
      if (${expanded}) {
        toggle().click();
        const list = tray.querySelector(".tray-list");
        if (toggle().textContent !== "Show fewer" || list.querySelectorAll(".tray-row").length !== 98)
          return log("snap:fail expected the full tray");
        list.scrollTop = list.scrollHeight;
        if (!list.scrollTop || list.lastElementChild.getBoundingClientRect().bottom > list.getBoundingClientRect().bottom + 1)
          log("snap:fail cannot scroll to the last PR");
        list.scrollTop = 0;
      }
      const box = tray.getBoundingClientRect();
      if (!box.height || box.top < 0 || box.left < 0 || box.bottom > innerHeight || box.right > innerWidth)
        log("snap:fail tray outside the window");
      log("panel ok");`, {
    map_state: mapState({ ready: Array.from({ length: 98 }, (_, i) => ({
      number: 400 + i, title: ["Keep the selected chapter in view", "Show changes to the map", "Restore the last session"][i % 3],
      head: "b".repeat(40), brief: null,
    })) }),
  });

// Three open PRs whose title and note are each longer than the tray, the note the longest it writes itself.
const longPrs: ReadyPr[] = [400, 401, 402].map((number) => ({
  number, title: "Keep the selected chapter in view while the map pans under an open panel", head: "b".repeat(40),
  brief: { stale: false, writing: false, chapters: [], quiet: false, failed: true },
}));
/** The merged PR to try (#1489): under its own heading with no open PR, or as one cut line under the open ones; both controls take the keyboard. */
const mergedPr = (ready: ReadyPr[], title: string, check: string): Fixture => ({
  ...mapOpened(`
      const calm = document.createElement("style");
      calm.textContent = "*, *::before, *::after { transition: none !important; }";
      document.head.append(calm);
      await wait(300);
      const tray = document.getElementById("map-tray");
      let [offer, dismiss] = tray.querySelectorAll(".tray-offer button");
      if (!offer || !dismiss) return log("snap:fail no merged PR is offered");
      const box = tray.getBoundingClientRect();
      if (tray.scrollWidth > tray.clientWidth || box.bottom > innerHeight || dismiss.getBoundingClientRect().right > box.right) log("snap:fail the offer does not fit the tray");
      ${check}
      offer.focus();
      for (const node of [offer, dismiss]) {
        if (document.activeElement !== node || !node.matches(":focus-visible") || getComputedStyle(node).outlineStyle === "none") log("snap:fail no keyboard focus on " + node.textContent);
        if (node === offer) await __snapKey("Tab");
      }
      log("merged pr ok");`, {
    map_state: mapState({ ready }),
    pr_to_try: { number: 412, title, landed: prHead, parts: 3 },
    snapDone: "merged pr ok",
  }),
  contrast: true,
  realKeys: true,
});

export const trayFixtures = {
  mapTrayMergedAlone: () => mergedPr([], "Add team invites", `
      if (tray.innerText.replace(/\\s+/g, " ").toLowerCase() !== "try it on a pr you may know add team invites #412 · merged · changed 3 parts ×") log("snap:fail the tray reads " + tray.innerText);`),
  // The closed tray at its tallest (#1501): at most 190 px, so it clears the parts of a map as it first opens.
  mapTrayMergedUnder: () => mergedPr(longPrs, "Invite a whole team at once from the members page, by address or by link", `
      const rows = [...tray.querySelectorAll(".tray-list .tray-row")];
      const toggle = tray.querySelector(".tray-toggle");
      if (rows.length !== 2 || tray.querySelectorAll("h3").length !== 1 || toggle?.textContent !== "Show all (3)") return log("snap:fail the open PRs changed");
      log("tray height: " + box.height);
      if (box.height > 190) log("snap:fail the closed tray is " + box.height + " px high, over 190");
      const middle = (node) => { const at = node.getBoundingClientRect(); return (at.top + at.bottom) / 2; };
      if (Math.abs(middle(toggle) - middle(tray.querySelector("h3"))) > 4) log("snap:fail Show all is not on the heading's line");
      const oneLine = (row) => {
        for (const part of row.querySelectorAll(".tray-title, .tray-note"))
          if (part.scrollWidth <= part.clientWidth || part.offsetHeight > 24 || getComputedStyle(part).textOverflow !== "ellipsis") log("snap:fail not cut to one line: " + part.textContent);
        const said = document.getElementById(row.getAttribute("interestfor"))?.textContent;
        if (said !== "Open #" + row.dataset.pr + ": " + row.querySelector(".tray-title").textContent + "\\n" + row.querySelector(".tray-note").textContent) log("snap:fail the row's hint says " + said);
      };
      rows.forEach(oneLine);
      toggle.click();
      const all = [...tray.querySelectorAll(".tray-list .tray-row")];
      if (all.length !== 3 || tray.scrollWidth > tray.clientWidth) log("snap:fail the open list does not fit: " + all.length);
      all.forEach(oneLine);
      tray.querySelector(".tray-toggle").click();
      [offer, dismiss] = tray.querySelectorAll(".tray-offer button");
      const line = offer.querySelector(".cut");
      if (line.scrollWidth <= line.clientWidth || line.offsetHeight > 24) log("snap:fail the line is not cut to one: " + line.offsetHeight);
      const seen = document.createRange();
      const words = document.createTreeWalker(line, NodeFilter.SHOW_TEXT).nextNode();
      seen.setStart(words, 0);
      seen.setEnd(words, words.data.indexOf("Invite a whole") + "Invite a whole".length);
      if (seen.getBoundingClientRect().right > line.getBoundingClientRect().right) log("snap:fail the title is cut before its first words");
      if (!document.getElementById(offer.getAttribute("interestfor"))?.textContent.includes("by address or by link")) log("snap:fail the hint has no full title");`),
  mapTrayClosed1280: () => manyPrs(false),
  mapTrayClosed1440: () => manyPrs(false),
  mapTrayOpen1280: () => manyPrs(true),
  mapTrayOpen1440: () => manyPrs(true),
};

export const mapStoryIntroduction = (): Fixture => mapPanel(`
      const intro = document.getElementById("map-introduction");
      if (intro?.textContent !== "This PR's story is ready: play it to see what changed" || !intro.offsetHeight) log("snap:fail no ready story introduction");
      log("panel ok");`, { budget: 4100 });

// The footprint (#559): hovering #311's row brackets every part its turns of the last 7 days changed beside Understanding's thin fog, firm
// on its latest turn's parts (Core and Window, and the Shell its Worker changed) and faint on Understanding, from a turn 2 days ago; its
// 9-day-old turn adds nothing to Daemon. With no hover the open session's footprint shows; a hovered row that leaves the list (its
// session moved to History) gives it back; a session that touched no part says so in its row's hint.
export const mapFootprint = (): Fixture => {
  const day = 24 * 3600e3;
  const turn = (ago: number, paths: (string | [string, string])[]) => ({
    started_at: Date.now() - ago - 60e3, ended_at: Date.now() - ago, prompt: "", id: null, message: null, checks: [], listed: [],
    files: { files: paths.map((given) => { const [path, agent] = typeof given === "string" ? [given, null] : given; return { root: "/w/plotkeeper", path, from: null, added: 3, removed: 1, agent }; }), merged: 0 },
  });
  const sessions = busySessions().map((s) => (s.id === "s1" ? { ...s, turns: [turn(9 * day, ["daemon/old.rs"]), turn(2 * day, ["understanding/u.rs", "core/older.rs"]), ...s.turns] } : s));
  return mapPanel(`
      const marks = () => ["firm", "faint"].map((kind) => kind + ":" + [...document.querySelectorAll("#map .plate.foot-" + kind)].map((p) => p.dataset.id).sort().join()).join(" ");
      const hover = async (key, on = true) => { row(key).dispatchEvent(new PointerEvent(on ? "pointerenter" : "pointerleave")); await wait(150); };
      if (marks() !== "firm: faint:") log("snap:fail a footprint shows with no session hovered or open: " + marks());
      // A session that touched no part says so in its row's hint.
      const hintOf = (key) => document.getElementById(row(key).getAttribute("interestfor"))?.textContent ?? "";
      await hover("s3");
      if (!hintOf("s3").endsWith("\\nTouched no part in the last 7 days")) log("snap:fail #312's row does not say it touched no part: " + JSON.stringify(hintOf("s3")));
      if (hintOf("s1").includes("Touched no part")) log("snap:fail #311's row says it touched no part");
      await hover("s3", false);
      // The open session's footprint shows with no hover.
      await press(row("s2"));
      if (marks() !== "firm:hook faint:") log("snap:fail the open session's footprint: " + marks());
      // A hover replaces it, one footprint at a time; the pointer leaving gives it back.
      await hover("s1");
      if (marks() !== "firm:core,shell,window faint:understanding") log("snap:fail the hovered session's footprint: " + marks());
      await hover("s1", false);
      if (marks() !== "firm:hook faint:") log("snap:fail the open session's footprint did not come back: " + marks());
      // A hovered row that leaves the list never sticks: #312 ends, its row goes to History, and the open session's footprint comes back.
      await hover("s3");
      if (marks() !== "firm: faint:") log("snap:fail #312's empty footprint did not replace the open one: " + marks());
      __snapEmit("sessions", ${JSON.stringify(sessions)}.map((s) => (s.id === "s3" ? { ...s, state: "ended" } : s)));
      await wait(300);
      if (row("s3")) log("snap:fail #312's row stayed in the list after it ended");
      if (marks() !== "firm:hook faint:") log("snap:fail a hover whose row left the list stuck: " + marks());
      await hover("s1");
      const corner = getComputedStyle(document.querySelector("#map .plate[data-id=core]"), "::after");
      if (corner.content === "none" || corner.pointerEvents !== "none") log("snap:fail the brackets are not drawn, or take the pointer");
      log("footprint " + marks());
      log("panel ok");`, {
    sessions,
    map_place: { ...busyPlace(), "daemon/old.rs": ["daemon"], "understanding/u.rs": ["understanding"], "core/older.rs": ["core"] },
  });
};
// "This session here" (#561): #311's story open beside Core's sheet lists its two turns of the last 7 days that changed Core, newest first,
// each its number, Headline and age, under the section's explanation; Hook's says no turn changed it. With `older`, #311 also has a turn 9
// days old, so "Turns older than 7 days aren't listed" shows under the section. Pressing turn 2 opens its row in the session panel, flashes
// its outline and moves the focus to it; the screenshot is that frame. With no story open the section is not there.
// Without `older`, #311's newest turn ended on an error (#1672).
export const mapSheetHere = (older: boolean): Fixture => {
  const day = 24 * 3600e3;
  const turn = (ago: number, paths: string[], message: string) => ({
    started_at: Date.now() - ago - 60e3, ended_at: Date.now() - ago, prompt: "Draw it", id: null, message, checks: [], listed: [],
    files: { files: paths.map((path) => ({ root: "/w/plotkeeper", path, from: null, added: 3, removed: 1, agent: null })), merged: 0 },
  });
  const chips = "Chips on the parts a turn touches";
  const sessions = busySessions().map((s) => (s.id === "s1" ? { ...s, turns: [
    ...(older ? [turn(9 * day, ["daemon/old.rs"], "The daemon's old socket")] : []),
    turn(2 * day, ["core/older.rs", "understanding/u.rs"], "Per-path placement in core"),
    turn(5 * 3600e3, ["understanding/u.rs"], "Turn files read in understanding"),
    ...s.turns.map((t) => ({ ...t, ...(older ? { message: chips } : { message: null, error: "API Error: 400" }) })),
  ] } : s));
  const [newest, second] = older ? [4, 2] : [3, 1];
  const selected = Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }]));
  return mapPanel(`
      // The section is a fold (#637), its summary its heading.
      const here = () => document.querySelector("#map-sheet .sheet-fold-here");
      const rows = () => [...here().querySelectorAll(".sheet-here-turn")].map((b) => [...b.children].map((c) => c.textContent).join(" "));
      await plate("core");
      if (!sheetOpen()) return log("snap:fail the plate's click did not open its sheet");
      if (!here().hidden) return log("snap:fail This session here shows with no story open");
      await press(row("s1"));
      if (!panelOpen() || !sheetOpen()) return log("snap:fail the story and the sheet are not both open");
      if (here().hidden) return log("snap:fail This session here is not shown beside the open story");
      if (here().querySelector(".sheet-fold-title")?.textContent !== "This session here" || here().querySelector("h3")) log("snap:fail the section's heading");
      if (here().querySelector(".sheet-fold-body > .explain")?.textContent !== "The open session's turns that changed this part, newest first.") log("snap:fail the section carries no explanation line");
      const want = ["${newest} ${older ? chips : "Stopped on an error · API Error: 400"} 10m", "${second} Per-path placement in core 2d"];
      if (JSON.stringify(rows()) !== JSON.stringify(want)) log("snap:fail the section's rows: " + JSON.stringify(rows()));
      // Only a turn that ended on an error is in the colour of a failed check (#1672).
      const red = [...here().querySelectorAll(".sheet-here-headline")].map((line) => getComputedStyle(line).color !== getComputedStyle(line.parentElement).color);
      if (JSON.stringify(red) !== "[${!older},false]") log("snap:fail the rows in red: " + JSON.stringify(red));
      const footer = here().querySelector(".sheet-here-older")?.textContent;
      if (${older} ? footer !== "Turns older than 7 days aren't listed" : footer !== undefined) log("snap:fail the footer: " + footer);
      await plate("hook");
      if (here().querySelector("p.empty")?.textContent !== "No turn of this session changed this part in the last 7 days" || rows().length) log("snap:fail Hook's empty section: " + here().textContent);
      await plate("core");
      const details = document.getElementById("session-details");
      const targetRow = () => document.querySelector('#session-panel .since-turn[data-turn="${second - 1}"]');
      if (targetRow()?.checkVisibility() || details.getAttribute("aria-expanded") !== "false") log("snap:fail the target turn already shows");
      here().open = true;
      here().querySelectorAll(".sheet-here-turn")[1].click();
      await wait(100);
      const panelSlot = document.getElementById("session-panel");
      const target = panelSlot.querySelector('.since-turn[data-turn="${second - 1}"]');
      if (!target?.classList.contains("flash") || panelSlot.querySelectorAll(".since-turn.flash").length !== 1) log("snap:fail turn ${second} did not flash, alone");
      if (target?.querySelector(".since-line")?.getAttribute("aria-expanded") !== "true") log("snap:fail turn ${second} did not open");
      if (document.activeElement !== target?.querySelector(".since-line")) log("snap:fail the focus did not move to turn ${second}");
      if (!target?.checkVisibility() || details.getAttribute("aria-expanded") !== "false") log("snap:fail the map press did not reveal just the requested turn");
      // The section in view for the screenshot.
      await wait(50);
      here().scrollIntoView({ block: "start" });
      log("panel ok");`, {
    sessions,
    select: { __by: "id", values: selected },
    map_place: { ...busyPlace(), "daemon/old.rs": ["daemon"], "understanding/u.rs": ["understanding"], "core/older.rs": ["core"] },
  });
};
// A late placement (#549's final review): #311's story is open beside Hook's sheet when a new turn of it changes hook/late.rs, whose
// `map_place` answer is held back. While it is pending the section says nothing rather than "No turn of this session changed this part";
// once it lands the section lists the turn and the session card gets Hook's part row, with no other change. The shot is that frame.
export const mapLatePlace = (): Fixture => {
  const sessions = busySessions();
  const s1 = sessions[0];
  const late = { ...s1, turns: [...s1.turns, { started_at: Date.now() - 120e3, ended_at: Date.now() - 60e3, prompt: "Read the hook late", id: null, message: null, checks: [], listed: [], files: { files: [{ root: "/w/plotkeeper", path: "hook/late.rs", from: null, added: 3, removed: 1, agent: null }], merged: 0 } }] };
  return mapPanel(`
      // The section is a fold (#637), its summary its heading.
      const here = () => document.querySelector("#map-sheet .sheet-fold-here");
      const rows = () => [...here().querySelectorAll(".sheet-here-turn")].map((b) => b.querySelector(".sheet-here-number").textContent);
      const hookRow = () => [...document.querySelectorAll("#session-panel .card-part .part-name")].some((name) => name.textContent === "Hook");
      await plate("hook");
      await press(row("s1"));
      if (!panelOpen() || !sheetOpen() || here().hidden) return log("snap:fail the story and Hook's section are not both shown");
      if (!here().querySelector("p.empty")) log("snap:fail Hook's section does not say no turn changed it: " + here().textContent);
      // map_place's answer for the new path is held until released.
      let release;
      const held = new Promise((done) => (release = done));
      const fetched = window.fetch;
      window.fetch = async (url, init) => {
        if (!String(url).endsWith("/api/map_place")) return fetched(url, init);
        await held;
        return { ok: true, status: 200, json: async () => ({ ...${JSON.stringify(busyPlace())}, "hook/late.rs": ["hook"] }) };
      };
      __snapEmit("sessions", ${JSON.stringify(sessions)}.map((s) => (s.id === "s1" ? ${JSON.stringify(late)} : s)));
      __snapEmit("selected", { session: ${JSON.stringify(late)}, agent: null });
      await wait(300);
      if (here().querySelector("p.empty")) log("snap:fail a pending placement reads as no turn changed Hook");
      if (rows().length) log("snap:fail Hook's section lists rows before the placement came: " + rows());
      if (hookRow()) log("snap:fail the card has Hook's part row before its placement came");
      release();
      await wait(300);
      if (rows().join() !== "2") log("snap:fail the late placement did not reach Hook's section: " + JSON.stringify(rows()) + " " + here().textContent);
      if (!hookRow()) log("snap:fail the late placement did not give the card Hook's part row");
      log("panel ok");`, { sessions });
};
// A story's turn on the map (#560): with #311's story open in the session panel (#1023), hovering or focusing a turn's row lights its
// parts (a brief's ring, nothing dimmed, no camera move); leaving clears it, and so does a draw that swaps its row, while a draw that keeps
// the row keeps it (spec #661). Its 9-day-old turn lights nothing; a turn with no files lights nothing; the card has "Show on map"; under a
// brief nothing lights. It ends on the 2-day-old turn, hovered.
export const mapTurnLight = (): Fixture => {
  const day = 24 * 3600e3;
  const turn = (ago: number, paths: (string | [string, string])[], prompt: string) => ({
    started_at: Date.now() - ago - 60e3, ended_at: Date.now() - ago, prompt, id: null, message: null, checks: [], listed: [],
    files: { files: paths.map((given) => { const [path, agent] = typeof given === "string" ? [given, null] : given; return { root: "/w/plotkeeper", path, from: null, added: 3, removed: 1, agent }; }), merged: 0 },
  });
  const sessions = busySessions().map((s) => (s.id === "s1" ? { ...s, turns: [turn(9 * day, ["daemon/old.rs"], "Rework the daemon"), turn(2 * day, ["understanding/u.rs", "core/older.rs"], "Read the understanding"), turn(day, [], "Explain the fog"), ...s.turns] } : s));
  return mapPanel(`
      const lit = () => [...document.querySelectorAll("#map .plate.turn-lit")].map((p) => p.dataset.id).sort().join();
      const world = () => document.querySelector("#map .map-world").style.transform;
      const turns = () => [...document.querySelectorAll("#session-panel .since-turn")];
      const at = (i) => turns()[i];
      const hover = async (node, on = true) => { node.dispatchEvent(new PointerEvent(on ? "pointerenter" : "pointerleave")); await wait(30); };
      await press(row("s1"));
      if (!panelOpen()) return log("snap:fail #311's story did not open");
      document.getElementById("session-details").click();
      // Its four turns, newest first: the last five of a session never looked at show as Recent.
      if (turns().length !== 4) return log("snap:fail #311's panel has " + turns().length + " rows, not 4");
      const camera = world();
      // The 2-day-old turn lights the parts it changed, nothing dims and the camera stays; leaving clears it.
      await hover(at(2));
      const intro = document.getElementById("map-introduction");
      if (intro?.getAttribute("aria-live") !== "polite" || intro.textContent !== "Parts your agent works in light up as it works") log("snap:fail no turn introduction");
      if (lit() !== "core,understanding") log("snap:fail the hovered turn lights " + JSON.stringify(lit()));
      const dimmed = [...document.querySelectorAll("#map .plate")].filter((p) => Number(getComputedStyle(p).opacity) < 1).map((p) => p.dataset.id);
      if (dimmed.length) log("snap:fail a turn's hover dimmed " + dimmed.join());
      if (world() !== camera) log("snap:fail a turn's hover moved the camera");
      const ring = getComputedStyle(document.querySelector("#map .plate[data-id=core]")).boxShadow;
      if (!ring.includes("0px 0px 0px")) log("snap:fail a lit part has no ring: " + ring);
      await hover(at(2), false);
      if (lit() !== "") log("snap:fail the light stayed after the pointer left: " + lit());
      // Keyboard focus lights it too, and moving the focus out clears it.
      at(2).querySelector(".since-line").focus();
      await wait(30);
      if (lit() !== "core,understanding") log("snap:fail the focused turn lights " + JSON.stringify(lit()));
      at(2).querySelector(".since-line").blur();
      await wait(30);
      if (lit() !== "") log("snap:fail the light stayed after the focus left: " + lit());
      // The newest turn lights its parts, its Worker's Shell included, and the card has "Show on map"; a turn with no files lights nothing.
      await hover(at(0));
      if (lit() !== "core,shell,window") log("snap:fail the newest turn lights " + JSON.stringify(lit()));
      await hover(at(0), false);
      if (!document.querySelector("#session-panel .card-show")) log("snap:fail the card has no Show on map");
      await hover(at(1));
      if (lit() !== "") log("snap:fail a turn with no files lights " + lit());
      await hover(at(1), false);
      // The 9-day-old turn lights nothing.
      await hover(at(3));
      if (lit() !== "") log("snap:fail the old turn lights " + lit());
      await hover(at(3), false);
      // A draw that keeps the hovered row keeps its light; one that swaps it, as new files do, clears it.
      await hover(at(2));
      const hovered = at(2);
      __snapEmit("selected", { session: ${JSON.stringify(sessions[0])}, agent: null });
      await wait(50);
      if (at(2) !== hovered) log("snap:fail a draw of the same story swapped the hovered turn");
      if (lit() !== "core,understanding") log("snap:fail the light went with a draw that kept its turn: " + JSON.stringify(lit()));
      __snapEmit("selected", { session: ${JSON.stringify({ ...sessions[0], turns: sessions[0].turns.map((t, i) => (i === 1 && t.files ? { ...t, files: { ...t.files, files: t.files.files.slice(0, 1) } } : t)) })}, agent: null });
      await wait(50);
      if (at(2) === hovered) log("snap:fail a draw after the turn's files changed kept its row");
      if (lit() !== "") log("snap:fail the light stayed after its turn's node was swapped: " + lit());
      // Under a brief, a turn's hover lights nothing.
      ${openBrief()}
      await wait(400);
      if (document.getElementById("map-brief").hidden) return log("snap:fail the brief did not open");
      await hover(at(2));
      if (lit() !== "") log("snap:fail a turn lit " + lit() + " under a brief");
      await hover(at(2), false);
      await esc();
      if (!document.getElementById("map-brief").hidden) return log("snap:fail Esc did not close the brief");
      await hover(at(2));
      log("turn lit " + lit());
      log("panel ok");`, {
    storage: { "introduced-story": "1", "introduced-mist": "1" },
    sessions,
    select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
    pr_brief: briefOf(storySteps()),
    map_place: { ...busyPlace(), "daemon/old.rs": ["daemon"], "understanding/u.rs": ["understanding"], "core/older.rs": ["core"] },
  });
};
/**
 * The story patched in place (spec #661): with #311's story at your turn in the session panel (#1023), its newest row open, the row's Ask
 * box open and the question box focused, a live update (a new step, a later event) keeps every row, fold and button the node it was, the
 * focus in the question box and the panel's scroll; a real press on "What did this turn change?" right after it lands on that suggestion
 * and asks it.
 */
export const mapPanelPatched = (): Fixture => {
  const ago = (ms: number) => Date.now() - ms;
  const turn = (n: number, at: number) => ({ started_at: ago(at + 60e3), ended_at: ago(at), prompt: "Prompt " + n, id: "p" + n, message: "Reply " + n + ".\nMore of reply " + n + ".", checks: [], listed: [], files: { files: [{ root: "/w/plotkeeper", path: "core/lib.rs", from: null, added: 3, removed: 1, agent: null }], merged: 0 } });
  const sessions = busySessions().map((s) => (s.id === "s1" ? { ...s, state: "your_turn" as const, turns: [turn(1, 900e3), turn(2, 600e3), turn(3, 300e3)], transcript: { ...s.transcript, responses: ["Reply 3.\nMore of reply 3."] } } : s));
  const [s1] = sessions;
  const later = { ...s1, last_event_at: Date.now(), last_step: { tool: "Read", detail: "core/lib.rs", command: null } };
  return mapPanel(`
      await press(row("s1"));
      if (!panelOpen()) return log("snap:fail #311's story did not open");
      document.querySelector("#session-panel .since-line").click();
      await wait(100);
      const box = document.querySelector("#session-panel .since-detail .ask-about");
      if (!box) return log("snap:fail the newest row has no Ask box");
      box.open = true;
      await wait(200);
      const pick = [...box.querySelectorAll(".ask-suggestions button")].find((b) => b.textContent === "What did this turn change?");
      if (!pick) return log("snap:fail the Ask box offers no 'What did this turn change?'");
      const field = box.querySelector("textarea");
      field.focus();
      const scroller = document.getElementById("story");
      scroller.scrollTop = Math.min(40, scroller.scrollHeight - scroller.clientHeight);
      const top = scroller.scrollTop;
      const nodes = [...document.querySelectorAll("#session-panel li, #session-panel details, #session-panel button")];
      const where = JSON.stringify(pick.getBoundingClientRect());
      const asked = [];
      const fetched = window.fetch;
      window.fetch = (url, init) => (String(url).endsWith("/api/ask_anchor") && asked.push(JSON.parse(init.body).question), fetched(url, init));
      __snapEmit("selected", { session: ${JSON.stringify(later)}, agent: null });
      const now = [...document.querySelectorAll("#session-panel li, #session-panel details, #session-panel button")];
      const swapped = nodes.filter((node, i) => node !== now[i]).length;
      if (swapped || now.length !== nodes.length) log("snap:fail the live update swapped " + swapped + " of the panel's " + nodes.length + " rows, folds and buttons");
      if (document.activeElement !== field) log("snap:fail the live update took the focus from the question box");
      if (scroller.scrollTop !== top) log("snap:fail the live update moved the story's scroll from " + top + " to " + scroller.scrollTop);
      if (!pick.isConnected || JSON.stringify(pick.getBoundingClientRect()) !== where) log("snap:fail the suggestion moved under the pointer");
      await __snapClick(pick);
      await wait(300);
      window.fetch = fetched;
      if (JSON.stringify(asked) !== JSON.stringify(["What did this turn change?"])) log("snap:fail the press after the update asked " + JSON.stringify(asked));
      log("panel ok");`, {
    sessions,
    select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
    ask_anchor: { text: "It changed core/lib.rs." },
    realPointer: true,
  });
};
/**
 * A side question stays with its turn (spec #661, Q7): with #311's story at your turn in the session panel (#1023), a press on the newest
 * row's "What did this turn change?", then a new turn starts; the row asked about stays open under the new one, the answer on screen.
 */
export const mapPanelAskStays = (): Fixture => {
  const ago = (ms: number) => Date.now() - ms;
  const turn = (n: number, at: number) => ({ started_at: ago(at + 60e3), ended_at: ago(at), prompt: "Prompt " + n, id: "q" + n, message: "Reply " + n + ".\nMore of reply " + n + ".", checks: [], listed: [], files: { files: [{ root: "/w/plotkeeper", path: "core/lib.rs", from: null, added: 3, removed: 1, agent: null }], merged: 0 } });
  const sessions = busySessions().map((s) => (s.id === "s1" ? { ...s, state: "your_turn" as const, turns: [turn(1, 900e3), turn(2, 600e3)], transcript: { ...s.transcript, responses: ["Reply 2.\nMore of reply 2."] } } : s));
  const [s1] = sessions;
  const next = { ...s1, state: "running" as const, last_event_at: Date.now(), turns: [...s1.turns, { ...turn(3, 0), ended_at: null, message: null }] };
  return mapPanel(`
      await press(row("s1"));
      if (!panelOpen()) return log("snap:fail #311's story did not open");
      document.querySelector('#session-panel .since-turn[data-turn="1"] .since-line').click();
      await wait(100);
      const box = document.querySelector('#session-panel .since-turn[data-turn="1"] .ask-about');
      if (!box) return log("snap:fail the newest row has no Ask box");
      box.open = true;
      await wait(200);
      const pick = [...box.querySelectorAll(".ask-suggestions button")].find((b) => b.textContent === "What did this turn change?");
      if (!pick) return log("snap:fail the Ask box offers no 'What did this turn change?'");
      await __snapClick(pick);
      await wait(300);
      __snapEmit("selected", { session: ${JSON.stringify(next)}, agent: null });
      await wait(200);
      const past = document.querySelector('#session-panel .since-turn[data-turn="1"]');
      if (document.querySelector("#session-panel .since-turn") === past) return log("snap:fail the new turn is not over the row asked about");
      if (past?.querySelector(".since-line")?.getAttribute("aria-expanded") !== "true") log("snap:fail the row asked about is folded");
      const reply = past.querySelector(".ask-about .ask-reply");
      if (!reply?.textContent.includes("It changed core/lib.rs.")) return log("snap:fail the past row shows no answer: " + JSON.stringify(reply?.textContent));
      reply.scrollIntoView({ block: "nearest" });
      await wait(100);
      const [r, view] = [reply.getBoundingClientRect(), document.getElementById("story").getBoundingClientRect()];
      if (!r.height || r.top < view.top || r.bottom > view.bottom) log("snap:fail the answer is not on screen");
      log("panel ok");`, {
    sessions,
    select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
    ask_anchor: { text: "It changed core/lib.rs." },
    realPointer: true,
  });
};
/**
 * The rail with no session picked (#526): the story's session is picked no more while its panel shows, as when it is hidden elsewhere. The
 * rail's empty screen says what will show there, under "Pick a session in the list."; the panel closes with the selection (`followSelection`),
 * so since #385 that screen is not drawn and this checks its words, not its pixels.
 */
export const mapPanelNoSession = (): Fixture =>
  mapPanel(`
      await press(row("s2"));
      if (!panelOpen() || !document.querySelector("#panel-body > .rail")) return log("snap:fail a row's press did not open its story in the left panel");
      __snapEmit("selected", null);
      await wait(300);
      const empty = document.getElementById("empty");
      if (empty.hidden || !document.getElementById("view").hidden) return log("snap:fail the rail does not show its empty screen with no session picked");
      const lines = [...empty.querySelectorAll("p.empty")].map((p) => p.textContent);
      if (JSON.stringify(lines) !== JSON.stringify(["Pick a session in the list.", "Its story shows here: what it is doing, and each finished turn."])) log("snap:fail the rail's empty screen says " + JSON.stringify(lines));
      if (!document.getElementById("view").hidden) log("snap:fail the story shows with no session picked");
      if (panelOpen()) log("snap:fail the story's panel stays open with no session picked");
      log("panel ok");`);
/**
 * The story of Ship PR 286 in the left panel with Understanding's sheet open (both, in a wide window; below 1007 px the sheet takes the
 * panel's place, and the row's press takes it back).
 */
export const mapPanelStory = (): Fixture =>
  mapPanel(`
      await press(row("s2"));
      if (!panelOpen() || !document.querySelector("#panel-body > .rail")) return log("snap:fail a row's press did not open its story in the left panel");
      if (document.getElementById("map").hidden) return log("snap:fail the row's press left the Map view");
      const hook = document.querySelector("#map .plate[data-id=hook]");
      const needsYou = hook.querySelector('.avatar[data-look="needs-you"]');
      if (!needsYou?.checkVisibility()) log("snap:fail the open session's needs-you signal is not on its part");
      // Below 1007 px the open panel leaves no room for the legend (the prototype's scene narrow), and the tray never lies on a plate.
      const checkFoot = (when) => {
        if (narrow && panelOpen() && document.getElementById("map-legend-button").getClientRects().length) log("snap:fail the legend shows beside the open panel below 1007 px " + when);
        const tray = document.getElementById("map-tray");
        const over = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
        if (!tray.getClientRects().length) return;
        const box = tray.getBoundingClientRect();
        const under = [...document.querySelectorAll("#map .plate, #map .actor")].filter((node) => over(box, node.getBoundingClientRect())).map((node) => node.dataset.id);
        if (under.length) log("snap:fail the tray lies on " + under.join() + " " + when);
      };
      checkFoot("with the story open");
      checkAll("with the story open");
      await plate("understanding");
      if (!sheetOpen()) return log("snap:fail the plate's click did not open its sheet");
      if (panelOpen() === narrow) log("snap:fail " + (narrow ? "below 1007 px the sheet did not close the panel" : "the sheet closed the panel in a wide window"));
      if (narrow) {
        await press(row("s2"));
        if (!panelOpen() || sheetOpen()) log("snap:fail below 1007 px the panel did not take the sheet's place");
      }
      checkFoot("with the story and the sheet");
      checkAll("with the story and the sheet");
      if (!narrow && !document.querySelector("#map .plate[data-id=hook].foot-firm")) log("snap:fail the open session's footprint went out");
      log("panel ok");`);
/** Focus mode below 1007 px (#380's review): the open panel hides the legend and the Ready-for-review tray there as in the strip layout. */
export const mapPanelFocus = (): Fixture =>
  mapPanel(`
      document.dispatchEvent(new KeyboardEvent("keydown", { code: "Enter", key: "Enter", metaKey: true, shiftKey: true, bubbles: true }));
      await wait(300);
      if (document.body.dataset.layout !== "focus") return log("snap:fail ⌘⇧↩ did not enter focus mode: " + document.body.dataset.layout);
      if (!document.getElementById("map-tray").getClientRects().length) return log("snap:fail the tray is hidden with no panel open");
      await press(row("s2"));
      if (!panelOpen()) return log("snap:fail a row's press did not open its story in focus mode");
      for (const id of ["map-legend-button", "map-tray"]) if (narrow && document.getElementById(id).getClientRects().length) log("snap:fail #" + id + " shows beside the open panel below 1007 px in focus mode");
      log("panel ok");`);
/** Esc peels the sheet, then the panel, then nothing of the panel is left; a second press on the open row closes its story. */
export const mapPanelPeel = (): Fixture =>
  mapPanel(`
      await press(row("s2"));
      await press(row("s2"));
      if (panelOpen()) return log("snap:fail a second press on the same row did not close its story");
      if (document.querySelector("#map .foot-firm")) log("snap:fail the footprint stays after the story closed");
      checkAll("after the second press");
      await press(row("s2"));
      await plate("understanding");
      await esc();
      if (sheetOpen()) log("snap:fail Esc did not close the sheet first");
      if (panelOpen() === narrow) log("snap:fail Esc closed the panel " + (narrow ? "that the sheet had closed" : "before the sheet"));
      if (!narrow) {
        await esc();
        if (panelOpen()) log("snap:fail the second Esc did not close the panel");
      }
      if (document.getElementById("map").hidden) log("snap:fail Esc left the Map view while a layer was open");
      checkAll("after Esc");
      log("panel ok");`);
/**
 * One Esc per layer (spec #1035), with real keys: Esc with the rail's ⋯ menu open over the story closes the menu alone, the story and its
 * session kept; Rename's dialog, closed with Esc, gives the focus back to ⋯; a second Esc closes the panel.
 */
export const mapPanelMenuEsc = (): Fixture => ({
  ...mapPanel(`
      await press(row("s2"));
      if (!panelOpen()) return log("snap:fail the row's press did not open its story");
      const menu = document.getElementById("rail-actions");
      document.getElementById("rail-more").click();
      await wait(100);
      if (!menu.matches(":popover-open")) return log("snap:fail ⋯ did not open its menu");
      await __snapKey("Escape");
      await wait(150);
      if (menu.matches(":popover-open")) log("snap:fail Esc left the ⋯ menu open");
      if (!panelOpen()) log("snap:fail Esc with the ⋯ menu open also closed the panel");
      if (row("s2").getAttribute("aria-pressed") !== "true") log("snap:fail Esc with the ⋯ menu open deselected the session");
      // Rename from the menu: its dialog closed with Esc gives the focus back to ⋯, and the panel stays.
      document.getElementById("rail-more").click();
      await wait(100);
      document.getElementById("rename").click();
      await wait(150);
      if (!document.getElementById("rename-dialog").open) return log("snap:fail Rename did not open its dialog");
      await __snapKey("Escape");
      await wait(150);
      if (document.getElementById("rename-dialog").open) log("snap:fail Esc left the rename dialog open");
      if (document.activeElement !== document.getElementById("rail-more")) log("snap:fail after Rename the focus is on " + document.activeElement?.id + ", not ⋯");
      if (!panelOpen()) log("snap:fail Esc in the rename dialog closed the panel");
      await __snapKey("Escape");
      await wait(300);
      if (panelOpen()) log("snap:fail the second Esc did not close the panel");
      log("panel ok");`),
  realKeys: true,
});
/**
 * Esc in the plan's Change… box (spec #1035), with real keys: it collapses the box, keeps what was typed and puts the focus on Change…;
 * the part sheet open on the far side stays, and so does the panel.
 */
export const mapPanelChangeEsc = (): Fixture => {
  const text = ["# Row folds", "", "## Fold toggle", "Add a fold toggle to each row in `ui/list.ts`.", "", "## Verification", "- Run `npm run check`."].join("\n");
  const fixture = planWaiting(text, [["ui/list.ts", "window", true]]);
  return {
    ...fixture,
    snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      await wait(400);
      const view = document.getElementById("plan-view");
      if (!view.checkVisibility()) return log("snap:fail no plan view");
      document.querySelector("#map .plate[data-id=core]").click();
      await wait(300);
      const sheetOpen = () => !!document.querySelector("#map-sheet .sheet");
      if (!sheetOpen()) return log("snap:fail the part sheet did not open");
      const change = [...view.querySelectorAll(".plan-bar .answer-buttons button")].find((b) => b.textContent === "Change…");
      if (!change) return log("snap:fail no Change… button");
      change.click();
      await wait(100);
      const box = view.querySelector(".plan-bar .change");
      const field = box?.querySelector("textarea");
      if (!field?.checkVisibility() || document.activeElement !== field) return log("snap:fail Change… did not open its box with the focus in it");
      field.value = "Smaller steps";
      field.dispatchEvent(new Event("input", { bubbles: true }));
      await __snapKey("Escape");
      await wait(150);
      if (box.checkVisibility()) log("snap:fail Esc left the Change box open");
      if (document.activeElement !== change) log("snap:fail the focus is not on Change… but on " + document.activeElement?.outerHTML.slice(0, 80));
      if (change.getAttribute("aria-expanded") !== "false") log("snap:fail Change… still says its box is open");
      if (!sheetOpen()) log("snap:fail Esc in the Change box closed the part sheet");
      if (!view.checkVisibility()) log("snap:fail Esc in the Change box closed the plan's panel");
      change.click();
      await wait(100);
      if (box.querySelector("textarea").value !== "Smaller steps") log("snap:fail the typed words went: " + JSON.stringify(box.querySelector("textarea").value));
      log("change esc ok");`,
    realKeys: true,
    snapDone: "change esc ok",
  };
};
/**
 * The panel closes as the part sheet does (spec #1035), with the real pointer: a drag of the empty map pans it and leaves the panel open; a
 * press on an agent on the map puts its story in the panel; a click without a drag on the empty map closes it.
 */
export const mapPanelLightDismiss = (): Fixture => ({
  ...mapPanel(`
      await press(row("s2"));
      if (!panelOpen()) return log("snap:fail the row's press did not open its story");
      const side = document.getElementById("map-side").getBoundingClientRect();
      const edge = panel.getBoundingClientRect().right;
      let spot = null;
      for (let y = 120; y < innerHeight - 160 && !spot; y += 40) for (let x = edge + 60; x < side.left - 80 && !spot; x += 40) {
        const hit = document.elementFromPoint(x, y);
        if (hit && (hit.classList.contains("map-world") || hit.classList.contains("map-canvas"))) spot = { getBoundingClientRect: () => ({ left: x - 1, top: y - 1, width: 2, height: 2 }) };
      }
      if (!spot) return log("snap:fail no empty spot of the map found");
      await __snapDrag(spot, 40, 0);
      await wait(150);
      if (!panelOpen()) log("snap:fail a drag of the empty map closed the panel");
      const one = document.querySelector('#map .avatar[data-agent="s1"]');
      if (!one) return log("snap:fail no agent on the map");
      await __snapClick(one);
      await wait(250);
      if (!panelOpen() || document.getElementById("session-name").textContent !== "#311 · Live agents") log("snap:fail a press on an avatar did not put its story in the panel: " + document.getElementById("session-name").textContent);
      await press(row("s2"));
      // A press in the panel whose node a redraw replaces before the release (a live update) is still a press in the panel: where it began
      // decides, not what is left of it at the release.
      const gone = document.getElementById("panel-body").appendChild(document.createElement("span"));
      const at = { bubbles: true, clientX: edge - 20, clientY: 200, button: 0 };
      gone.dispatchEvent(new PointerEvent("pointerdown", at));
      gone.remove();
      document.dispatchEvent(new PointerEvent("pointerup", at));
      await wait(150);
      if (!panelOpen()) log("snap:fail a press in the panel whose node was redrawn before its release closed the panel");
      await __snapClick(spot);
      await wait(300);
      if (panelOpen()) log("snap:fail a click on the empty map left the panel open");
      log("panel ok");`),
  realPointer: true,
  realKeys: true,
});
/** `]` closes the selected session's story and opens it again: the session stays selected while it is closed. */
export const mapPanelToggle = (): Fixture =>
  mapPanel(`
      await press(row("s2"));
      const bracket = async () => { document.dispatchEvent(new KeyboardEvent("keydown", { code: "BracketRight", key: "]", bubbles: true })); await wait(300); };
      if (!panelOpen()) return log("snap:fail the row's press did not open its story before ]");
      await bracket();
      if (panelOpen()) log("snap:fail ] did not close the story");
      if (row("s2").getAttribute("aria-pressed") !== "true") log("snap:fail ] deselected the session");
      await bracket();
      if (!panelOpen() || document.getElementById("session-name").textContent !== "Ship PR 286") log("snap:fail ] did not open the story again");
      log("panel ok");`);
/**
 * `[` in a wide window (spec #658, user stories 29–31): the full list gives way to its 56 px strip and the map takes the width; a press on
 * the strip's ☰ opens the full list over the map; `[` again brings the full list back in its column, with no overlay class left and the
 * full list never fixed over the map; behind a modal dialog `[` does nothing. Shown with the list back. `mapListFoldNarrow`: below 1007 px `[` opens the list over the map and
 * closes it again, as ⌘1 did.
 */
export const mapListFold = (): Fixture =>
  mapPanel(`
      const bracket = async () => { document.dispatchEvent(new KeyboardEvent("keydown", { code: "BracketLeft", key: "[", bubbles: true })); await wait(300); };
      const full = document.querySelector("nav.list .full");
      const stripNode = document.getElementById("strip");
      const shows = (node) => node.getClientRects().length > 0;
      if (narrow) {
        if (document.body.dataset.layout !== "strip" || shows(full)) return log("snap:fail below 1007 px the list is not its strip");
        await bracket();
        if (!document.body.classList.contains("list-open") || !shows(full) || getComputedStyle(full).position !== "fixed") log("snap:fail below 1007 px [ did not open the list over the map");
        if (document.body.dataset.layout !== "strip") log("snap:fail below 1007 px [ changed the layout: " + document.body.dataset.layout);
        if (Math.round(full.getBoundingClientRect().width) !== 252) log("snap:fail the list over the map is " + full.getBoundingClientRect().width + " px wide, not 252");
        await bracket();
        if (document.body.classList.contains("list-open") || shows(full)) log("snap:fail below 1007 px [ again did not close the list");
        return log("panel ok");
      }
      const mapBox = () => document.getElementById("map").getBoundingClientRect();
      const wide = mapBox().width;
      if (document.body.dataset.layout !== "full" || !shows(full) || shows(stripNode)) return log("snap:fail the wide window does not open on the full list");
      // Behind a modal dialog, such as Hide's, a key without Cmd does nothing (spec #658's review).
      const dialog = document.getElementById("confirm-dialog");
      dialog.showModal();
      await bracket();
      if (document.body.dataset.layout !== "full") log("snap:fail [ behind a modal dialog folded the list");
      dialog.close();
      await wait(50);
      await bracket();
      if (document.body.dataset.layout !== "strip") log("snap:fail [ did not fold the list to its strip: " + document.body.dataset.layout);
      if (shows(full) || !shows(stripNode)) log("snap:fail [ left the full list or hid the strip");
      if (Math.round(document.querySelector("nav.list").getBoundingClientRect().width) !== 56) log("snap:fail the folded list is " + document.querySelector("nav.list").getBoundingClientRect().width + " px wide, not 56");
      if (!(mapBox().width > wide)) log("snap:fail the map did not take the list's width");
      const opened = mapBox();
      stripNode.querySelector(".open").click();
      await wait(300);
      if (!shows(full) || getComputedStyle(full).position !== "fixed") log("snap:fail the strip's press did not open the full list over the map");
      if (mapBox().width !== opened.width) log("snap:fail the list open over the map moved the map");
      if (Math.round(full.getBoundingClientRect().width) !== 252) log("snap:fail the list over the map is " + full.getBoundingClientRect().width + " px wide, not 252");
      await bracket();
      if (document.body.dataset.layout !== "full") log("snap:fail [ again did not bring the full list back: " + document.body.dataset.layout);
      const left = ["list-open", "list-peek"].filter((name) => document.body.classList.contains(name));
      if (left.length) log("snap:fail [ again left the overlay's classes: " + left.join());
      if (!shows(full) || shows(stripNode) || getComputedStyle(full).position === "fixed") log("snap:fail the full list is not back in its column");
      if (Math.round(mapBox().width) !== Math.round(wide)) log("snap:fail the map is " + mapBox().width + " px wide with the list back, not " + wide);
      // An overlay class left from a narrow window never fixes the full list over the map.
      document.body.classList.add("list-open");
      if (getComputedStyle(full).position === "fixed") log("snap:fail list-open fixes the full list over the map in the full layout");
      document.body.classList.remove("list-open");
      checkPlaces("after [");
      log("panel ok");`);
/** A turn's whole diff, widened, from the palette: it closes the part's sheet; its Back shows the story again. */
export const mapPanelDiff = (): Fixture =>
  mapPanel(`
      await press(row("s1"));
      if (!narrow) {
        await plate("core");
        if (!sheetOpen()) return log("snap:fail the sheet did not open beside the story");
      }
      await palette("Open full diff");
      if (!panelOpen() || !panel.querySelector(".turn-diff")) return log("snap:fail the diff did not open in the left panel");
      if (sheetOpen()) log("snap:fail the widened diff did not close the part's sheet");
      const width = panel.getBoundingClientRect().width;
      const room = document.querySelector("#map .map-stage").getBoundingClientRect().width - 44;
      if (Math.round(width) !== Math.round(Math.min(780, room))) log("snap:fail the diff's panel is " + width + " px wide, not min(780, " + room + ")");
      if (!panel.querySelector(".diff-line.add")) log("snap:fail the diff shows no lines");
      checkAll("with the diff open");
      ${foldHarness}
      const { diffRequest } = await import("./diff.js");
      await foldHolds("a file of the full diff", () => panel.querySelector(".turn-diff .diff-file"), () => diffRequest.open("s1", 0));
      // Closing the diff, like closing its story, leaves the bare map with no session selected.
      await esc();
      if (panelOpen()) log("snap:fail Esc did not close the diff");
      if (row("s1").getAttribute("aria-pressed") === "true") log("snap:fail closing the diff left its session selected");
      log("panel ok");`, { budget: 9000 });
// #312 is prompt-named, so its History row's name has its own hint (the listener path, #586).
const historySessions = [...busySessions(), session("e1", "", "ended", { name: null, prompt_name: "Map view drawer, #312", last_event_at: Date.now() - 2 * 86400e3, turns: [{ started_at: Date.now() - 600e3, ended_at: Date.now() - 300e3, prompt: "", id: null, message: null, checks: [], listed: [], files: { files: [{ root: "/w/plotkeeper", path: "hook/src/main.rs", from: null, added: 3, removed: 1, agent: null }], merged: 0 } }] }), session("e2", "Wire check covers MapState, #333", "ended", { last_event_at: Date.now() - 3 * 86400e3 })];
/**
 * History in the left panel, from the list's link; with the real pointer, a press on an ended session's row opens its story (#1044).
 */
export const mapPanelHistory = (): Fixture =>
  mapPanel(`
      document.querySelector("#history-link .history-link").click();
      await wait(300);
      if (!panelOpen() || panel.querySelector(".panel-title")?.textContent !== "History") return log("snap:fail the History link did not open History in the left panel");
      if (panel.querySelectorAll(".history .row").length !== 2) log("snap:fail History lists " + panel.querySelectorAll(".history .row").length + " sessions");
      if (panel.querySelector('.history .item[data-key="e1"] .hide')?.getAttribute("aria-label") !== "Hide Map view drawer, #312…") log("snap:fail the History row's Hide is named " + panel.querySelector('.history .item[data-key="e1"] .hide')?.getAttribute("aria-label"));
      // A cleared session with its agent open (#1524) moves from the list to the open History, with no chip or agent on the map though it needs you,
      // and its next prompt moves it back.
      const sent = ${JSON.stringify(historySessions)};
      const where = async (extra) => {
        window.__snapEmit("sessions", sent.map((s) => (s.id === "s2" ? { ...s, ...extra } : { ...s, state: s.state === "needs_you" ? "running" : s.state })));
        await wait(150);
        const shown = (root) => !!document.querySelector(root + ' .row[data-key="s2 "]');
        return [shown("#groups") && "list", shown("#panel-body .history") && "History", !document.getElementById("needs-you").hidden && "chip", document.querySelector('#map .avatar[data-look="needs-you"]:not(.leaving)') && "map"].filter(Boolean).join();
      };
      for (const [extra, want] of [[{ state: "needs_you", off_list: true }, "History"], [{ state: "running", off_list: false }, "list"]]) {
        const got = await where(extra);
        if (got !== want) log("snap:fail a session " + JSON.stringify(extra) + " shows in " + got + ", not " + want);
      }
      window.__snapEmit("sessions", sent);
      await wait(150);
      // The tray hides while a left panel is open, at every width (#666), and comes back when it closes.
      const trayShown = () => document.getElementById("map-tray").getClientRects().length > 0;
      if (trayShown()) log("snap:fail the tray shows beside the open panel");
      checkAll("with History open");
      // Hovering an ended session's row spotlights its footprint; Esc closes History under the pointer, and the hover ends with its row.
      const firm = () => [...document.querySelectorAll("#map .plate.foot-firm")].map((p) => p.dataset.id).join();
      panel.querySelector('.history .row[data-key="e1 "]').dispatchEvent(new PointerEvent("pointerenter"));
      await wait(150);
      if (firm() !== "hook") log("snap:fail the History row's footprint: " + firm());
      await esc();
      if (panelOpen()) log("snap:fail Esc did not close History");
      if (!trayShown()) log("snap:fail the tray did not come back when History closed");
      if (firm() !== "") log("snap:fail the removed History row's spotlight stuck: " + firm());
      document.querySelector("#history-link .history-link").click();
      await wait(300);
      // The real pointer (#1044): hovering an ended session's name opens its hint, and pressing the row opens its story in the panel,
      // selected, with no deselect after; the hint, its trigger gone with History, closes within a prune tick, and no hint is stranded.
      const selects = [];
      const fetched = window.fetch;
      window.fetch = (url, init) => (String(url).endsWith("/api/select") && selects.push(JSON.parse(init.body).id ?? null), fetched(url, init));
      const name = panel.querySelector('.history .row[data-key="e1 "] .name');
      const at = name.getBoundingClientRect();
      const [px, py] = [at.left + at.width / 2, at.top + at.height / 2];
      await __snapMove(name);
      await wait(700);
      const openHints = () => [...document.querySelectorAll("#hints .hint:popover-open")];
      if (!openHints().length) log("snap:fail hovering the History row's name opened no hint");
      await __snapClick(name);
      await wait(400);
      window.fetch = fetched;
      if (!panelOpen() || panel.dataset.kind !== "story") log("snap:fail pressing the History row did not open its story: " + (panelOpen() ? panel.dataset.kind : "the panel closed"));
      if (selects[0] !== "e1" || selects.includes(null)) log("snap:fail pressing the History row sent select " + JSON.stringify(selects));
      if (document.getElementById("session-name").textContent !== "Map view drawer, #312") log("snap:fail the story shows " + JSON.stringify(document.getElementById("session-name").textContent));
      // A control the story drew under the resting pointer opens its own hover hint beside it, which is not a stranded one.
      for (const hint of openHints()) {
        const trigger = document.querySelector('[interestfor="' + hint.id + '"], [data-hint="' + hint.id + '"]');
        const [h, t] = [hint.getBoundingClientRect(), trigger?.getBoundingClientRect()];
        if (t && px >= t.left && px <= t.right && py >= t.top && py <= t.bottom) continue;
        const beside = t && h.left <= t.right + 24 && h.right >= t.left - 24 && h.top <= t.bottom + 24 && h.bottom >= t.top - 24;
        log("snap:fail after the press the hint " + hint.id + " is open" + (beside ? "" : ", away from its trigger at " + Math.round(h.left) + "," + Math.round(h.top)));
      }
      log("panel ok");`, {
  sessions: historySessions,
  select: { __by: "id", values: Object.fromEntries(historySessions.map((s) => [s.id, { session: s, agent: null }])) },
  realPointer: true,
  budget: 8000,
});
// A session of History that is in no list, `days` old: stored in a file of its own, or hidden (#1531).
const keptRow = (id: string, name: string, days: number, extra: Partial<HistoryRow> = {}): HistoryRow => ({
  id, name, project: "/w/plotkeeper", folder: "/w/plotkeeper", branch: "main", agent: "claude", last_event_at: Date.now() - days * 86400e3, turns: 1, hidden: false, in_history: true, ended: true, unreadable: false, ...extra,
});
// The second is still in memory, its agent running; the others are stored.
const hiddenRows = [
  keptRow("h1", "Trial of the agy hook", 8, { hidden: true }),
  keptRow("h2", "Stop sending the deleted shapes to", 9, { hidden: true, agent: "codex", in_history: false, branch: "issue-1536-hidden" }),
  keptRow("h3", "A name of the kind the writer gives a long session, cut where the panel ends and read in full on hover", 10, { hidden: true }),
  keptRow("h4", "Hidden, and its file is damaged", 11, { hidden: true, unreadable: true }),
];
/**
 * History's Hidden view (#1536), reached from the list's link: the switch says how many, each row has Unhide and opens nothing, and the search
 * is its own. With real keys: a press on the switch keeps the keyboard on it, and Unhide hands it to the row that takes its place. The view
 * follows what the server sends while it is open, and ends full, for the picture. One whose file can't be read says so, with no Unhide
 * (#1531). `empty` is the view with none.
 */
const hiddenView = (empty: boolean): Fixture =>
  mapPanel(`
      const names = () => [...panel.querySelectorAll(".plain-item .name")].map((node) => node.textContent).join("|");
      const view = (name) => panel.querySelector('[data-key="view ' + name + '"]');
      const all = ${JSON.stringify(hiddenRows)};
      const send = async (rows) => { window.__snapKeep(rows); await wait(150); };
      const listed = () => ["h1", "h2", "h3", "h4"].filter((id) => document.querySelector('#groups [data-key^="' + id + ' "], .strip [data-key*="' + id + '"]'));
      document.querySelector("#history-link .history-link").click();
      await wait(300);
      if (view("history")?.getAttribute("aria-pressed") !== "true" || names()) return log("snap:fail History did not open on its own view: " + names());
      const search = () => panel.querySelector(".history input");
      const type = async (words) => { search().value = words; search().dispatchEvent(new Event("input")); await wait(50); };
      await type("agy");
      if (panel.querySelectorAll(".history .item").length || !panel.textContent.includes("No session matches")) log("snap:fail History's search gives a hidden session");
      view("hidden").focus();
      await __snapKey("Enter");
      await wait(150);
      if (document.activeElement !== view("hidden") || search().value) log("snap:fail the switch lost the keyboard, or kept History's query: " + search().value);
      ${empty ? `
      if (view("hidden").textContent !== "Hidden" || !panel.textContent.includes("No hidden sessions")) log("snap:fail the empty view: " + panel.textContent);
      await send(all.slice(0, 1));
      if (view("hidden").textContent !== "Hidden · 1" || names() !== "Trial of the agy hook") log("snap:fail another tab's hide did not show: " + names());
      await send([]);
      if (names()) log("snap:fail another tab's unhide left the row: " + names());` : `
      if (view("hidden").textContent !== "Hidden · 4" || names() !== all.map((row) => row.name).join("|")) log("snap:fail the hidden rows: " + view("hidden").textContent + ": " + names());
      if (listed().length) log("snap:fail the list shows a hidden session: " + listed());
      const damaged = panel.querySelector('[data-key="h4 unreadable"]');
      if (!damaged?.textContent.includes("Can't be opened") || damaged.querySelector("button")) log("snap:fail the unreadable hidden row: " + damaged?.outerHTML.slice(0, 200));
      panel.querySelector(".plain-item .row").click();
      await wait(100);
      if (panel.dataset.kind !== "history") log("snap:fail a press on a hidden row opened " + panel.dataset.kind);
      panel.querySelector('[data-key="h1 unhide"]').focus();
      await __snapKey("Enter");
      await send(all.slice(1));
      if (document.activeElement?.dataset.key !== "h2 unhide") log("snap:fail Unhide left the keyboard on " + document.activeElement?.outerHTML.slice(0, 120));
      if (view("hidden").textContent !== "Hidden · 3") log("snap:fail the count after an unhide: " + view("hidden").textContent);
      const button = panel.querySelector('[data-key="h3 unhide"]').getBoundingClientRect();
      const box = panel.querySelector(".history").getBoundingClientRect();
      if (button.right > box.right || button.height < 24) log("snap:fail Unhide does not fit beside a long name " + JSON.stringify([button, box]));
      await send(all);`}
      checkAll("with the Hidden view open");
      document.activeElement.blur();
      log("panel ok");`, {
  sessions: historySessions,
  history: { __kept: empty ? [] : hiddenRows },
  realKeys: true,
  contrast: true,
  budget: 8000,
});
/**
 * "Delete permanently" (#1542), by real keys, from the row's own control: in History, with nothing more to say, and in Hidden (`lines`),
 * with the two lines only some sessions have. The dialog opens on Cancel, Esc gives the keyboard back to the row's button, and a row that
 * is confirmed away hands it on. A hidden session that has not ended has no control. It ends on the dialog, for the picture.
 */
const deleteDialog = (lines: boolean): Fixture => {
  const rows = lines
    ? [keptRow("h1", "Trial of the agy hook", 8, { hidden: true }), keptRow("h2", "Still at work", 9, { hidden: true, ended: false }), keptRow("h3", "Old retries of the writer", 10, { hidden: true })]
    : [keptRow("x1", "Wire check of the old format", 8), keptRow("x2", "Old retries of the writer", 9)];
  const [first, last] = [rows[0]?.id, rows.at(-1)?.id];
  return mapPanel(`
      document.querySelector("#history-link .history-link").click();
      await wait(300);
      ${lines ? `panel.querySelector('[data-key="view hidden"]').click();
      await wait(200);
      if (panel.querySelector('[data-key="h2 erase"]')) log("snap:fail a session that has not ended has Delete permanently");` : ""}
      const control = (id) => panel.querySelector('[data-key="' + id + ' erase"]');
      const dialog = document.getElementById("delete-dialog");
      const open = async () => {
        control("${first}").focus();
        await __snapKey("Enter");
        await wait(150);
      };
      if (!control("${first}")) return log("snap:fail no Delete permanently on the row");
      await open();
      if (!dialog.open || document.activeElement?.id !== "delete-dialog-cancel") return log("snap:fail the dialog did not open on Cancel: " + document.activeElement?.outerHTML.slice(0, 120));
      await __snapKey("Escape");
      await wait(150);
      if (dialog.open || document.activeElement !== control("${first}")) log("snap:fail Esc did not give the keyboard back: " + document.activeElement?.outerHTML.slice(0, 120));
      await open();
      document.getElementById("delete-dialog-delete").focus();
      await __snapKey("Enter");
      await wait(150);
      if (dialog.open || document.activeElement !== control("${last}")) log("snap:fail a deleted row did not hand the keyboard on: " + document.activeElement?.outerHTML.slice(0, 120));
      await open();
      const said = dialog.textContent;
      if (!said.includes("Removed from plotkeeper now, and from its event log once those days are over 30 days old and plotkeeper has restarted.")) log("snap:fail the promise: " + said);
      if (document.getElementById("delete-also").children.length !== ${lines ? 2 : 0}) log("snap:fail the lines that only sometimes apply: " + said);
      if (document.getElementById("delete-dialog-delete").getAttribute("aria-disabled") || document.getElementById("delete-checking").textContent) log("snap:fail Delete stayed unavailable");
      const [box, buttons] = [dialog.getBoundingClientRect(), dialog.querySelector(".ask-buttons").getBoundingClientRect()];
      if (box.top < 0 || box.bottom > innerHeight || buttons.bottom > box.bottom) log("snap:fail the dialog or its buttons do not fit " + JSON.stringify([box, buttons]));
      log("panel ok");`, {
    sessions: historySessions,
    history: { __kept: rows },
    ...(lines ? { erase_facts: { retired_cards: true, unreadable: ["briefs.unreadable-1793265004210.json", "sessions/4f1c.session"] } } : {}),
    realKeys: true,
    contrast: true,
    budget: 8000,
  });
};
export const mapPanelDelete = (): Fixture => deleteDialog(false);
export const mapPanelDeleteLines = (): Fixture => deleteDialog(true);

/** The notice of two deletions that are not finished (#1542): one that only git refs are left of, which can be forgotten, and one that can't. */
export const mapDeletionNotice = (): Fixture =>
  mapPanel(`
      const toast = document.getElementById("deletion-toast");
      const entries = () => [...toast.querySelectorAll(".deletion")];
      if (!toast.matches(":popover-open") || entries().length !== 2) return log("snap:fail the notice: " + toast.textContent);
      const verbs = entries().map((entry) => [...entry.querySelectorAll("button")].map((button) => button.textContent).join());
      if (verbs.join("|") !== "Retry,Forget|Retry") log("snap:fail the notice's buttons: " + verbs);
      const box = toast.getBoundingClientRect();
      if (box.left < 0 || box.right > innerWidth || box.bottom > innerHeight) log("snap:fail the notice outside the window " + JSON.stringify(box));
      checkAll("with the deletion notice");
      log("panel ok");`, {
    unfinished_deletions: [
      { id: "4f1c2d8a-77b1-4c0e-9d52-1a6f3e90c4b7", at: Date.now() - 3600e3, left: ["the git refs of its turns in /Users/you/work/falinks"], can_forget: true },
      { id: "b9e04a13-5c2f-4d61-8f07-2e9a6c1d3f58", at: Date.now() - 600e3, left: ["rounds.json: Permission denied (os error 13)"], can_forget: false },
    ],
    contrast: true,
    budget: 8000,
  });

/**
 * History past what the page holds (#1531): 122 ended sessions, two of them in the list and the rest stored. The first 100 rows, then Show
 * older by the keyboard; a row that comes leaves the typed query, the focus and the scroll place; the search finds a stored session, and one
 * whose file can't be read says so. A session whose file fails as it opens says why and leaves History as it is; a stored one opens on its own
 * project's map, with its story, its turn's diff and its subagent's log. It ends on History, for the picture.
 */
export const mapPanelHistoryStored = (): Fixture => {
  const [s1] = busySessions();
  const old = Date.now() - 10 * 86400e3;
  const helper = { ...subagent("a9", "Look for the old check"), status: "done", started_at: old, ended_at: old + 60e3 };
  const stored = { ...s1, id: "x1", name: "Wire check of the old format", state: "ended", project: "/w/falinks", last_event_at: old, agents: [helper], turns: s1.turns.map((t) => ({ ...t, id: "x1t", message: "Checked the old format" })) } as Session;
  const kept = [
    keptRow("x1", "Wire check of the old format", 10, { project: "/w/falinks", branch: "issue-90-wire" }),
    keptRow("x2", "Its file was cut short", 11, { unreadable: true }),
    keptRow("x3", "Its file fails as it opens", 12, { agent: "codex" }),
    ...Array.from({ length: 117 }, (_, i) => keptRow("k" + i, "Old work " + (i + 1), 13 + i)),
  ];
  return mapPanel(`
      const link = document.querySelector("#history-link .history-link");
      if (link?.textContent !== "History · 122") log("snap:fail the link says " + link?.textContent);
      const open = async () => {
        document.querySelector("#history-link .history-link").click();
        await wait(300);
      };
      await open();
      const history = () => panel.querySelector(".history");
      const rows = () => [...history().querySelectorAll(".item, .plain-item")];
      const search = () => history().querySelector("input");
      const type = async (words) => { search().value = words; search().dispatchEvent(new Event("input")); await wait(100); };
      if (rows().length !== 100) log("snap:fail History opened with " + rows().length + " rows");
      const damaged = history().querySelector('[data-key="x2 unreadable"]');
      if (!damaged?.textContent.includes("Can't be opened") || damaged.querySelector("button")) log("snap:fail the unreadable row: " + damaged?.outerHTML.slice(0, 200));
      checkAll("with stored sessions in History");
      // A session ends in a tab of its own while he is half way down: his place stays.
      let scroller = history();
      while (scroller && scroller.scrollHeight <= scroller.clientHeight + 1) scroller = scroller.parentElement;
      if (!scroller) return log("snap:fail History does not scroll");
      scroller.scrollTop = 900;
      await wait(100);
      const mine = history().querySelector('[data-key="k20 "]');
      mine.focus({ preventScroll: true });
      const was = [scroller.scrollTop, mine.getBoundingClientRect().top];
      const sent = ${JSON.stringify(historySessions)};
      window.__snapEmit("sessions", sent.map((s) => (s.id === "s3" ? { ...s, state: "ended", last_event_at: Date.now() } : s)));
      await wait(300);
      if (rows().length !== 100 || !history().querySelector('[data-key="s3 "]')) log("snap:fail the session that ended has no row among " + rows().length);
      if (document.activeElement !== mine) log("snap:fail an update moved the focus to " + document.activeElement?.outerHTML.slice(0, 120));
      if (scroller.scrollTop < was[0] || Math.abs(mine.getBoundingClientRect().top - was[1]) > 2) log("snap:fail an update moved the scroll place: " + JSON.stringify([was, scroller.scrollTop, mine.getBoundingClientRect().top]));
      window.__snapEmit("sessions", sent);
      await wait(200);
      const more = history().querySelector(".history-more");
      if (more?.textContent !== "Show older") return log("snap:fail no Show older: " + more?.textContent);
      more.focus();
      await __snapKey("Enter");
      await wait(300);
      if (rows().length !== 122 || history().querySelector(".history-more")) log("snap:fail Show older left " + rows().length + " rows");
      if (document.activeElement?.dataset.key !== rows()[100].querySelector(".row").dataset.key) log("snap:fail Show older left the keyboard on " + document.activeElement?.outerHTML.slice(0, 120));
      await type("WIRE");
      if (rows().map((row) => row.dataset.key).join() !== "e2,x1") log("snap:fail the search found " + rows().map((row) => row.dataset.key).join());
      await type("fails");
      history().querySelector('[data-key="x3 "]').click();
      await wait(300);
      if (panel.dataset.kind !== "history" || search()?.value !== "fails") log("snap:fail a session that can't be opened left " + panel.dataset.kind);
      if (!document.getElementById("reply-toast").textContent.includes("can't be read from its file")) log("snap:fail no reason: " + document.getElementById("reply-toast").textContent);
      document.querySelector('#reply-toast [aria-label="Dismiss"]')?.click();
      await type("old format");
      await __snapClick(history().querySelector('[data-key="x1 "] .name'));
      await wait(500);
      if (panel.dataset.kind !== "story" || document.getElementById("session-name").textContent !== "Wire check of the old format") log("snap:fail the stored session opened " + panel.dataset.kind + ": " + document.getElementById("session-name").textContent);
      if (document.getElementById("bar-project").textContent !== "falinks" || !document.querySelector("#map .plate")) log("snap:fail the map shown is " + document.getElementById("bar-project").textContent);
      await palette("Open full diff");
      if (!panel.querySelector(".turn-diff .diff-line.add")) log("snap:fail the stored session's diff shows no line: " + panel.dataset.kind);
      document.getElementById("map").focus();
      const { select } = await import("./selection.js");
      await select("x1", "a9");
      await wait(300);
      if (panel.dataset.kind !== "log" || !panel.textContent.includes("The old check is in wire.rs.")) log("snap:fail the stored session's subagent log shows " + panel.dataset.kind + ": " + panel.textContent.slice(0, 200));
      await open();
      await type("");
      const lefts = ['[data-key="e2"]', '[data-key="x1"]', '[data-key="x2 unreadable"]'].map((key) => Math.round(history().querySelector(key + " .name").getBoundingClientRect().left));
      if (new Set(lefts).size !== 1) log("snap:fail the names do not line up: " + lefts);
      await __snapMove(document.getElementById("bar-project"));
      await wait(300);
      checkAll("with History open again");
      document.activeElement.blur();
      log("panel ok");`, {
    sessions: historySessions,
    history: { __kept: kept },
    projects: [{ path: "/w/plotkeeper", gone: false, temporary: false }, { path: "/w/falinks", gone: false, temporary: false }],
    map_state: { __by: "project", values: { "/w/plotkeeper": mapState(), "/w/falinks": mapState({ project: "/w/falinks" }) } },
    select: { __by: "id", values: { x1: { session: stored, agent: null }, x3: { __throw: "This session can't be read from its file, /data/sessions/x3.session: unexpected end of file" } } } as never,
    open: { session: stored, agent: "a9" },
    subagent_log: { entries: [{ kind: "prompt", text: "Look for the old check." }, { kind: "reply", text: "The old check is in wire.rs." }], offset: 1 },
    realPointer: true,
    realKeys: true,
    contrast: true,
    budget: 14000,
  });
};
export const mapPanelHidden = () => hiddenView(false);
export const mapPanelHiddenEmpty = () => hiddenView(true);
// History with a third ended session, e3, which has a turn as e1 does.
const raceSessions = [...historySessions, { ...historySessions.find((s) => s.id === "e1"), id: "e3", prompt_name: "Map view tray, #320", last_event_at: Date.now() - 4 * 86400e3 } as Session];
/**
 * An ended session's row in History has a ▶ (#1089); a row with no turn has none. Pressing e1's opens the map with its panel in
 * Timeline mode, at its latest turn (the read point is past none), and not its story's card. Two ▶ in quick succession (#1085's review):
 * ▶ on e1, then, before its selection lands, History again and ▶ on e3; e1's selection lands first and leaves e3's ask alone, so e3 opens
 * in the mode.
 */
export const mapPanelHistoryTimeline = (): Fixture =>
  mapPanel(`
      document.querySelector("#history-link .history-link").click();
      await wait(300);
      const plays = [...panel.querySelectorAll(".history .item")].filter((item) => item.querySelector(".play")).map((item) => item.dataset.key);
      if (plays.join() !== "e1,e3") log("snap:fail the rows with a ▶: " + plays.join("|"));
      checkAll("with ▶ in History");
      const play = panel.querySelector('.history .item[data-key="e1"] .play');
      if (!play?.checkVisibility()) return log("snap:fail no ▶ on the ended session's row");
      play.click();
      await wait(800);
      if (!document.body.classList.contains("timeline-on")) log("snap:fail ▶ did not turn Timeline mode on");
      const where = document.querySelector("#session-panel .tl-where")?.textContent ?? "";
      if (!where.startsWith("Turn 1 of 1")) log("snap:fail the card says " + JSON.stringify(where));
      if (document.querySelector("#session-panel .since-turns, #session-panel .session-card")) log("snap:fail the story's card shows");
      if (!document.getElementById("map-timeline")?.checkVisibility()) log("snap:fail no strip");
      document.querySelector("#map-timeline-banner .tl-exit").click();
      await wait(200);
      const history = async () => {
        document.querySelector("#history-link .history-link").click();
        await wait(100);
      };
      await history();
      panel.querySelector('.history .item[data-key="e1"] .play').click();
      await history();
      panel.querySelector('.history .item[data-key="e3"] .play').click();
      await wait(1200);
      if (document.querySelector("#session-panel")?.dataset.key !== "session-panel e3") log("snap:fail the panel shows " + document.querySelector("#session-panel")?.dataset.key);
      if (!document.body.classList.contains("timeline-on")) log("snap:fail the second ▶ did not open its session in Timeline mode");
      document.activeElement?.blur();
      await wait(200);
      log("panel ok");`, {
  sessions: raceSessions,
  // e1's selection lands after 300 ms, e3's after 700: a press on e3 within 300 ms of e1's lands last.
  select: { __by: "id", values: Object.fromEntries(raceSessions.map((s) => [s.id, { __delay: s.id === "e3" ? 700 : 300, value: { session: s, agent: null } }])) } as never,
  realPointer: true,
  budget: 12000,
});
/** Settings in the left panel from the top bar's gear, holding the writer section (#387); the gear again closes it. */
export const mapPanelSettings = (): Fixture =>
  mapPanel(`
      document.getElementById("settings-button").click();
      await wait(300);
      if (!panelOpen() || panel.querySelector(".panel-title")?.textContent !== "Settings") return log("snap:fail the gear did not open Settings in the left panel");
      if (document.getElementById("settings-button").ariaPressed !== "true") log("snap:fail the gear does not show pressed");
      if (!panel.querySelector("#writers #writer-pick")) log("snap:fail the Settings panel does not hold the writer section");
      if (!panel.querySelector("#switchboard #open-files-in")) log("snap:fail the Settings panel does not hold the Switchboard section");
      const auto = panel.querySelector("#switchboard #pr-briefs-auto");
      if (!auto?.checked || auto.disabled || !auto.labels[0].textContent.startsWith("Explain PRs automatically in ")) log("snap:fail the switch does not show the shown project's answer");
      // Another tab's answer, which the map's next state brings.
      const { core } = window.__TAURI__;
      const invoke = core.invoke;
      for (const [answer, says] of [["off", ""], ["again", "You changed who writes explanations. Nothing runs by itself here until you say yes."]]) {
        core.invoke = async (command, args) => ({ ...(await invoke.call(core, command, args)), ...(command === "map_state" ? { pr_consent: answer } : {}) });
        await (await import("./map.js")).reloadMap();
        core.invoke = invoke;
        const said = document.getElementById("pr-briefs-auto-said").textContent;
        if (auto.checked || said !== says) log("snap:fail the switch does not follow the map's state: " + answer + ", " + auto.checked + ", " + said);
      }
      if (!panel.querySelector("#switchboard .switchboard-snippet")?.textContent.includes("plotkeeper statusline")) log("snap:fail the Switchboard section does not show the status-line snippet");
      document.getElementById("settings-button").click();
      await wait(200);
      if (panelOpen()) log("snap:fail the gear again did not close Settings");
      await palette("Show settings");
      if (!panelOpen()) return log("snap:fail the palette did not open Settings");
      checkAll("with Settings open");
      log("panel ok");`);
/**
 * The hints of fields and fold-outs (spec #582, ticket 2), with real input: the pointer on Settings' writer picker (a select) opens its
 * hint after the delay, beside the picker, and Esc closes it; Tab, then focus on the picker, opens it by keyboard; the pointer on the
 * story's "Steps only"-style fold-out header, a summary, opens its hint too, and a click on it still folds it.
 */
export const mapPanelFieldHints = (): Fixture => ({
  ...mapPanel(`
      const open = (hint) => hint.matches(":popover-open");
      const hintOf = (node) => document.getElementById(node.getAttribute("data-hint"));
      const beside = (hint, trigger) => {
        const [h, t] = [hint.getBoundingClientRect(), trigger.getBoundingClientRect()];
        const apart = Math.max(h.top - t.bottom, t.top - h.bottom);
        return apart >= 0 && apart <= 24 && h.right > t.left && h.left < t.right;
      };
      document.getElementById("settings-button").click();
      await wait(200);
      const pick = () => document.getElementById("writer-pick");
      if (!pick()) return log("snap:fail Settings has no writer picker");
      const pickHint = hintOf(pick());
      if (!pickHint?.matches('[popover="hint"]')) return log("snap:fail the picker has no hint");
      if (pick().hasAttribute("title")) log("snap:fail the picker kept its title");
      await __snapMove(pick());
      await wait(100);
      if (open(pickHint)) log("snap:fail the picker's hint was open before its delay");
      await wait(450);
      if (!open(pickHint)) return log("snap:fail the picker's hint did not open on hover");
      if (!beside(pickHint, pick())) log("snap:fail the picker's hint is not beside it " + JSON.stringify([pickHint.getBoundingClientRect(), pick().getBoundingClientRect()]));
      await __snapKey("Escape");
      await wait(50);
      if (open(pickHint)) log("snap:fail Esc left the picker's hint open");
      // Esc closes the open hint only: the map's layers stay as they were (spec #582, user story 5).
      if (!panelOpen()) return log("snap:fail Esc on an open hint also closed Settings");
      await __snapMove(document.body);
      await wait(150);
      await __snapKey("Tab");
      pick().focus();
      await wait(600);
      if (!open(pickHint)) log("snap:fail focus on the picker did not open its hint");
      if (document.activeElement !== pick()) log("snap:fail the hint moved the focus from the picker");
      await __snapKey("Escape");
      await wait(150);
      if (open(pickHint)) log("snap:fail Esc left the picker's hint open after focus");
      log("field hints ok");`),
  realKeys: true,
  realPointer: true,
  snapDone: "field hints ok",
});
/**
 * The hint of the map's not placed line (spec #582, ticket 2; #694), with real input: Tab, then focus on the line, opens its hint beside it
 * without moving focus and Esc closes it; the pointer on it opens it too. The hint names the sessions it counts. A press opens the story of
 * the next unplaced session that needs Daniel after the open one, wrapping: the first with none open, the second, then the first again.
 */
export const mapNotPlacedHint = (): Fixture => {
  const asking = (id: string, name: string) => session(id, name, "needs_you", { turns: [] });
  const sessions = [asking("s3", "#312 · CI marks"), asking("s4", "#314 · Runs")];
  const f = mapOpened(`
    const open = (hint) => hint.matches(":popover-open");
    const line = () => document.querySelector("#map-not-placed .not-placed-line");
    window.__snapEmit("sessions", ${JSON.stringify(sessions)});
    await wait(150);
    const hintOf = (node) => document.getElementById(node.getAttribute("interestfor") ?? node.getAttribute("data-hint"));
    if (!line()) return log("snap:fail the map has no not placed line");
    if (line().textContent !== "2 need you \u00B7 not on the map") log("snap:fail the line says " + JSON.stringify(line().textContent));
    if (line().tagName !== "BUTTON") log("snap:fail the line is not a button");
    const shown = hintOf(line());
    if (!shown?.matches('[popover="hint"]')) return log("snap:fail the not placed line has no hint");
    if (line().hasAttribute("title")) log("snap:fail the not placed line kept its title");
    if (shown.textContent !== "#312 \u00B7 CI marks\\n#314 \u00B7 Runs\\nA press opens the next one's story") log("snap:fail the hint says " + JSON.stringify(shown.textContent));
    await __snapKey("Tab");
    line().focus();
    await wait(600);
    if (!open(shown)) log("snap:fail focus on the not placed line did not open its hint");
    if (document.activeElement !== line()) log("snap:fail the hint moved the focus from the line");
    await __snapKey("Escape");
    await wait(150);
    if (open(shown)) log("snap:fail Esc left the hint open");
    line().blur();
    await __snapMove(line());
    await wait(600);
    if (!open(shown)) log("snap:fail the pointer on the not placed line did not open its hint");
    const opened = () => document.getElementById("session-name")?.textContent;
    for (const want of ["#312 \u00B7 CI marks", "#314 \u00B7 Runs", "#312 \u00B7 CI marks"]) {
      await __snapClick(line());
      await wait(100);
      if (opened() !== want) log("snap:fail the press opened " + JSON.stringify(opened()) + ", not " + JSON.stringify(want));
    }
    log("not placed hint ok");`, {
    map_state: mapState(),
    map_place: {},
    select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
  });
  return { ...f, sessions: [], realKeys: true, realPointer: true, snapDone: "not placed hint ok" };
};
/**
 * The toasts beside the side area (#666), in focus mode: the needs-you toast stacks against the side area's left edge, so it covers neither
 * the not placed line nor, once a sheet opens, the sheet's ×; widening the sheet moves it; with no side area it keeps the map's top-right
 * corner. The Clear toast keeps the bottom-left corner. The screenshot is the toast beside the widened sheet.
 */
export const mapToastBeside = (): Fixture => {
  const sessions = busySessions().map((s) => (s.id === "s4" ? { ...s, state: "your_turn" as const, landed: true } : s));
  return mapPanel(`
      const toast = document.getElementById("toast");
      const side = document.getElementById("map-side");
      const region = () => document.getElementById("toasts").getBoundingClientRect();
      const box = (node) => node.getBoundingClientRect();
      const over = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
      const round = (b) => [b.left, b.top, b.right, b.bottom].map(Math.round).join();
      const beside = (when) => {
        const [t, s] = [box(toast), box(side)];
        if (t.right > s.left || s.left - t.right > 40) log("snap:fail the toast is not against the side area's left edge " + when + ": " + round(t) + " beside " + round(s));
        if (Math.round(t.top) !== Math.round(region().top)) log("snap:fail the toast left the map's top " + when + ": " + round(t));
      };
      document.dispatchEvent(new KeyboardEvent("keydown", { code: "Enter", key: "Enter", metaKey: true, shiftKey: true, bubbles: true }));
      await wait(200);
      if (!toast.matches(":popover-open")) return log("snap:fail no needs-you toast in focus mode");
      const line = document.querySelector("#map-not-placed .not-placed-line");
      if (!line || side.hidden) return log("snap:fail the side area does not show the not placed line");
      if (over(box(toast), box(line))) log("snap:fail the toast covers the not placed line: " + round(box(toast)) + " over " + round(box(line)));
      beside("with the not placed line");
      await plate("understanding");
      const close = sheet.querySelector(".sheet-close");
      if (!close) return log("snap:fail the plate's click did not open its sheet");
      if (over(box(toast), box(close))) log("snap:fail the toast covers the sheet's ×: " + round(box(toast)) + " over " + round(box(close)));
      beside("with the sheet");
      const was = box(toast).left;
      for (let i = 0; i < 6; i++) sheet.querySelector(".sheet-resize").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
      await wait(100);
      if (box(toast).left >= was) log("snap:fail widening the sheet did not move the toast: " + was + " then " + box(toast).left);
      beside("with the sheet widened");
      // The Clear toast keeps the bottom-left corner.
      document.querySelector(".list .clear-landed").click();
      await wait(100);
      const clear = document.getElementById("clear-toast");
      if (!clear.matches(":popover-open")) return log("snap:fail Clear landed showed no toast");
      if (Math.round(box(clear).left) !== Math.round(region().left) || Math.round(box(clear).bottom) !== Math.round(region().bottom)) log("snap:fail the Clear toast left its corner: " + round(box(clear)) + " in " + round(region()));
      // With no side area, the toast keeps the map's top-right corner.
      __snapEmit("sessions", ${JSON.stringify(sessions)}.filter((s) => ["s1", "s2"].includes(s.id)));
      await esc();
      await wait(100);
      if (!side.hidden) return log("snap:fail the side area still shows");
      if (Math.round(box(toast).right) !== Math.round(region().right) || Math.round(box(toast).top) !== Math.round(region().top)) log("snap:fail with no side area the toast is not in the map's top-right corner: " + round(box(toast)) + " in " + round(region()));
      // The side area back, the toast moves out of its way again, for the screenshot.
      __snapEmit("sessions", ${JSON.stringify(sessions)});
      await plate("understanding");
      await wait(100);
      beside("with the side area back");
      log("panel ok");`, { sessions });
};
/** A PR brief over the story and the sheet: the one thing that dims the map, and both panels with it. */
export const mapPanelBrief = (): Fixture =>
  mapPanel(`
      await press(row("s2"));
      if (!narrow) await plate("understanding");
      const media = window.matchMedia.bind(window);
      window.matchMedia = (query) => (query.includes("prefers-reduced-motion") ? { ...media(query), matches: true } : media(query));
      ${openBrief()}
      await wait(800);
      if (document.getElementById("map-brief").hidden) return log("snap:fail the brief did not open");
      // A card's glass stays whole, so the dimmed plates under it never show through; what it holds is dimmed (the prototype's scene brief).
      const dim = Number(getComputedStyle(document.documentElement).getPropertyValue("--brief-dim"));
      const cards = [panel, ...document.querySelectorAll("#map-side > .glass")].filter((card) => card.getClientRects().length);
      if (cards.length < (narrow ? 1 : 2)) log("snap:fail the brief shows " + cards.length + " glass cards");
      for (const card of cards) {
        for (let node = card; node && node.id !== "map"; node = node.parentElement) {
          if (Number(getComputedStyle(node).opacity) !== 1) log("snap:fail #" + card.id + " lets the map show through it under the brief: opacity " + getComputedStyle(node).opacity + " on " + node.tagName + "." + node.className);
        }
        for (const inner of card.children) {
          if (inner.getClientRects().length && Number(getComputedStyle(inner).opacity) !== dim) log("snap:fail the brief did not dim #" + card.id + " > " + inner.tagName + "." + inner.className + ": " + getComputedStyle(inner).opacity);
        }
      }
      if (!panelOpen()) log("snap:fail the brief closed the panel");
      if (!narrow && !sheetOpen()) log("snap:fail the brief closed the sheet");
      checkPlaces("under the brief");
      checkColours("under the brief");
      checkGlass();
      log("panel ok");`, {
  pr_brief: briefOf(storySteps()),
});

/**
 * Decisions at the panel's foot (spec #661, Q33): with #311's story long enough to scroll and its decision history folded under the feed,
 * the story scrolled so only its line shows at the panel's foot, opening it scrolls the panel until the opened fold is in view, to the
 * nearest edge. Reduced motion, so the scroll is at once. The Brief is in Context mode's fold at the story's top now (ticket #977), and
 * Context mode is the session panel, which has no Decisions fold (#1023): the story here is in Decision mode.
 */
export const mapPanelBriefFoot = (): Fixture => {
  const ago = (ms: number) => Date.now() - ms;
  const long = "The rail draws each turn's Headline over its Body lines, and the reply below it, folded, so a long turn wraps over several lines here.";
  const count = 30;
  const turn = (n: number) => ({ started_at: ago((count + 1 - n) * 120e3 + 60e3), ended_at: ago((count + 1 - n) * 120e3), prompt: "Prompt " + n + ": " + long, id: "f" + n, message: "Reply " + n + ". " + long, checks: [], listed: [], files: { files: [], merged: 0 } });
  const turns = Array.from({ length: count }, (_, k) => turn(k + 1));
  const sessions = busySessions().map((s) => (s.id === "s1" ? { ...s, state: "needs_you" as const, turns, transcript: { ...s.transcript, responses: [turns[count - 1].message] } } : s));
  const design = Array.from({ length: 4 }, (_, i) => ({ text: "Design line " + (i + 1) + ": " + long, cite: "f1" }));
  const decisions = [1, 2, 3].map((n) => ({ call: "c" + n, agent: null, tool: "Bash", input: { command: "git push" }, answer: "allow" as const, at: ago(n * 600e3), source: "terminal" as const, mode: null, message: null }));
  return mapPanel(`
      await press(row("s1"));
      if (!panelOpen()) return log("snap:fail #311's story did not open");
      await wait(200);
      const scroller = (node) => { for (let n = node.parentElement; n; n = n.parentElement) if (n.scrollHeight > n.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(n).overflowY)) return n; return null; };
      for (const id of ["decisions"]) {
        const fold = document.getElementById(id);
        if (fold.hidden) return log("snap:fail " + id + " is not shown under the feed");
        const view = scroller(fold);
        if (!view) return log("snap:fail the story does not scroll");
        // Only the fold's line shows, at the panel's foot.
        const line = fold.querySelector("summary");
        view.scrollTop += line.getBoundingClientRect().bottom - view.getBoundingClientRect().bottom;
        await wait(50);
        const top = view.scrollTop;
        line.click();
        await wait(200);
        if (!fold.open) return log("snap:fail the press did not open " + id);
        const [f, v] = [fold.getBoundingClientRect(), view.getBoundingClientRect()];
        if (view.scrollTop <= top) log("snap:fail opening " + id + " did not scroll the panel: " + top + " to " + view.scrollTop);
        const inView = f.height <= v.height ? f.top >= v.top - 1 && f.bottom <= v.bottom + 1 : Math.abs(f.top - v.top) <= 1;
        if (!inView) log("snap:fail the opened " + id + " is not in view: " + [f.top, f.bottom].map(Math.round) + " in " + [v.top, v.bottom].map(Math.round));
        line.click();
        await wait(100);
      }
      log("panel ok");`, {
    sessions,
    select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
    cards: { brief: null, goal: "Keep the story panel still while a session runs.", answers: [], open: [], design, decisions, risk_notes: [], decision_notes: [] },
    motion: "reduce",
  });
};

// The part sheet in the map (#445). The shell holds eight items, the most a part may, so its sheet is long; its check-backed law opens
// a long proof in the drawer.
const longSheet = (() => {
  const doc = JSON.parse(mapFile);
  const shell = doc.parts.find((p: { id: string }) => p.id === "shell");
  shell.purpose = "Reads the event log, feeds each line to the core and acts on what the core says, then serves the page and answers its commands.";
  shell.holds = Array.from({ length: 8 }, (_, i) => ({
    name: `Held item ${i + 1}`,
    text: "One sentence on a thing the part holds, long enough to wrap over two lines of the sheet at its first width of 360 px.",
    paths: [`src-tauri/src/item_${i + 1}.rs`],
  }));
  return JSON.stringify(doc);
})();
// The part sheet with its purpose and held items (#483): the purpose first, then each held item's name, sentence and key files; an item
// without paths shows none. The plate's hover text is the purpose, never the held items.
const heldSheet = (() => {
  const doc = JSON.parse(mapFile);
  const shell = doc.parts.find((p: { id: string }) => p.id === "shell");
  shell.purpose = "The program that holds the state, follows the event log and serves the page on 127.0.0.1.";
  shell.holds = [
    { name: "Serving the page", text: "The built page, a POST route per command and one event stream, behind a token, a cookie and a Host check.", paths: ["src-tauri/src/web.rs", "src-tauri/src/api.rs"] },
    { name: "The read loop", text: "Follows the event log and sends what changed to the page.", paths: ["src-tauri/src/read_loop.rs", "src-tauri/src/events/"] },
    { name: "The quiet log", text: "One line per thing you use, kept for the stop rules, with nothing shown." },
  ];
  return JSON.stringify(doc);
})();
export const mapSheetHolds = (): Fixture =>
  mapOpened(`
      const plate = document.querySelector("#map .plate[data-id=shell]");
      const plateHint = document.getElementById(plate.querySelector(".plate-open").getAttribute("interestfor"))?.textContent ?? "";
      if (!plateHint.endsWith("The program that holds the state, follows the event log and serves the page on 127.0.0.1.")) log("snap:fail the plate's hint is not the purpose: " + plateHint);
      if (plateHint.includes("Serving the page")) log("snap:fail the plate's hint holds the held items");
      plate.click();
      await wait(300);
      const sheet = document.querySelector("#map-sheet .sheet");
      if (!sheet) return log("snap:fail the sheet did not open");
      const purpose = sheet.querySelector(".sheet-purpose");
      const list = sheet.querySelector(".sheet-holds");
      if (!purpose || !list) return log("snap:fail the sheet lacks its purpose or its held items");
      if (!(purpose.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING)) log("snap:fail the held items come before the purpose");
      const rows = [...list.querySelectorAll(".sheet-held")];
      if (rows.length !== 3) log("snap:fail the sheet shows " + rows.length + " held items, not 3");
      const files = rows.map((row) => [...row.querySelectorAll(".sheet-held-files code")].map((code) => code.textContent));
      if (files[0].join() !== "src-tauri/src/web.rs,src-tauri/src/api.rs") log("snap:fail the first item's key files are " + files[0].join());
      if (files[2].length) log("snap:fail an item without paths shows key files");
      // A file is a link that opens in the editor (ticket #883); a folder stays plain text.
      const links = [...list.querySelectorAll(".sheet-held-files .path-link")].map((link) => link.textContent);
      if (links.join() !== "src-tauri/src/web.rs↗,src-tauri/src/api.rs↗,src-tauri/src/read_loop.rs↗") log("snap:fail the held files' links are " + links.join());
      if (rows[1].querySelector(".sheet-held-files > code")?.textContent !== "src-tauri/src/events/") log("snap:fail the folder is not plain text");
      if (getComputedStyle(list.querySelector(".path-link")).textDecorationLine !== "underline") log("snap:fail a file link is not underlined");
      const notes = rows.map((row) => row.classList.contains("sheet-held-note"));
      if (notes.join() !== "false,false,true") log("snap:fail only the item without paths is a note: " + notes.join());
      if (rows[2].querySelector(".sheet-held-head")?.textContent !== "The quiet log · note") log("snap:fail the note's head is " + rows[2].querySelector(".sheet-held-head")?.textContent);
      if (list.closest(".sheet-fold")?.querySelector(".sheet-fold-value")?.textContent !== "3 things") log("snap:fail the Holds fold's value");
      // The glass's rise ends before the picture is taken.
      await wait(400);
      log("sheet holds ok");`, { map_state: mapState({ source: heldSheet }), storage: { "map-sheet-folds": JSON.stringify(["holds"]) } });
/** Details keeps its state across parts and a reload, and keeps focus and scroll while empty rows come and go. */
export const mapSheetDetails = (): Fixture => {
  const doc = JSON.parse(longSheet);
  doc.links = doc.links.filter((link: { from: string; to: string }) => link.from !== "shell" && link.to !== "shell");
  doc.laws = doc.laws.filter((law: { on: string }) => law.on !== "shell");
  return {
    ...mapOpened(`
      const plate = (id) => document.querySelector("#map .plate[data-id=" + id + "]");
      const sheet = () => document.querySelector("#map-sheet .sheet");
      const details = () => sheet().querySelector(".sheet-details");
      const empty = (key) => sheet().querySelector(".sheet-fold-" + key);
      const expanded = () => details()?.getAttribute("aria-expanded");
      const shown = (node) => node.checkVisibility();
      plate("shell").click();
      await wait(350);
      if (sessionStorage.reloaded) {
        if (expanded() !== "true" || !shown(empty("laws")) || !shown(empty("talks"))) log("snap:fail Details was not restored on reload");
        return log("details ok");
      }
      if (expanded() !== "false") return log("snap:fail Details did not start closed");
      if (shown(empty("laws")) || shown(empty("talks"))) log("snap:fail a closed None row is visible");
      const side = document.getElementById("map-side");
      side.scrollTop = 20;
      const scroll = side.scrollTop;
      if (scroll === 0) log("snap:fail the fixture has no scroll to preserve");
      const button = details();
      button.focus({ preventScroll: true });
      button.click();
      await wait(100);
      if (document.activeElement !== button || side.scrollTop !== scroll || expanded() !== "true") log("snap:fail opening Details moved focus or scroll");
      const laws = empty("laws");
      if (!shown(laws) || !shown(empty("talks"))) log("snap:fail Details did not reveal both None rows");
      laws.querySelector("summary").click();
      await wait(100);
      side.scrollTop = scroll;
      button.click();
      await wait(100);
      if (document.activeElement !== button || side.scrollTop !== scroll || expanded() !== "false") log("snap:fail closing Details moved focus or scroll");
      if (!shown(laws) || !laws.open || shown(empty("talks"))) log("snap:fail an open empty row was hidden or a closed one stayed visible");
      const summary = laws.querySelector("summary");
      summary.focus({ preventScroll: true });
      summary.click();
      await wait(100);
      if (shown(laws) || document.activeElement !== button) log("snap:fail closing an empty row lost focus or left the row visible");
      // The same with the sheet drawn again right after the press, before the browser says that the row shut (#1621).
      ${foldHarness}
      button.click();
      laws.querySelector("summary").click();
      await wait(100);
      button.click();
      summary.focus({ preventScroll: true });
      summary.click();
      flipExplanations();
      await wait(100);
      if (summary.isConnected) log("snap:fail the sheet was not drawn again");
      if (shown(empty("laws")) || document.activeElement !== details()) log("snap:fail closing an empty row as the sheet is drawn again lost focus or left the row visible: " + document.activeElement?.outerHTML.slice(0, 80));
      details().click();
      plate("core").click();
      await wait(350);
      if (sheet()?.dataset.part !== "core" || expanded() !== "true") log("snap:fail Details was not kept on another part");
      sessionStorage.reloaded = "yes";
      location.reload();`, {
      map_state: mapState({ source: JSON.stringify(doc) }),
      storage: { "map-sheet-folds": JSON.stringify(["holds"]) },
    }),
    motion: "reduce",
    snapDone: "details ok",
  };
};
const longProof = [{ file: "workbench/tests/wire.rs", line: 11, test: "wire_types_match", first: 11, snippet: ["// @law: wire-types-agree", "#[test]", "fn wire_types_match() {", ...Array.from({ length: 40 }, (_, i) => `    let sample_${i} = studio_test_support::sample(${i});`), "}"].join("\n") }];
const sheetHelpers = `
      const esc = async () => { document.dispatchEvent(new KeyboardEvent("keydown", { code: "Escape", key: "Escape", bubbles: true })); await wait(100); };
      const sheetOf = () => document.querySelector("#map-sheet .sheet");
      const drawerOf = () => document.querySelector("#map-drawer .drawer");
      const plate = (id) => document.querySelector("#map .plate[data-id=" + id + "]");
      const proof = async () => {
        [...document.querySelectorAll("#map-sheet .sheet-law button")].find((b) => b.textContent === "See the proof").click();
        await wait(100);
      };`;
/**
 * At 1300x700 (`…Short`): the side column, not the sheet or the drawer, scrolls, so the sheet's last button and the drawer's end are reachable;
 * the drawer's code block keeps its own scroll (danielrispler/plotkeeper#443, issue 2a).
 */
export const mapSheetScrollShort = (): Fixture =>
  mapOpened(`${sheetHelpers}
      plate("shell").click();
      await wait(300);
      const side = document.getElementById("map-side"), sheet = document.getElementById("map-sheet");
      const inWindow = (node) => { const r = node.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; };
      side.scrollTop = 1e6;
      await wait(50);
      const last = [...sheet.querySelectorAll("button")].filter((button) => button.checkVisibility()).at(-1);
      if (!inWindow(last)) log("snap:fail the sheet's last button (" + last.textContent + ") is outside the window with the side column scrolled to its end: bottom " + Math.round(last.getBoundingClientRect().bottom) + " of " + innerHeight);
      await proof();
      const drawer = document.getElementById("map-drawer"), code = drawer.querySelector(".drawer-code");
      if (!code) return log("snap:fail the proof drawer did not open");
      side.scrollTop = 1e6;
      await wait(50);
      if (side.scrollHeight <= side.clientHeight) log("snap:fail the side column does not scroll: " + side.scrollHeight + " <= " + side.clientHeight);
      if (side.getBoundingClientRect().bottom > innerHeight) log("snap:fail the side column runs below the window");
      if (!inWindow([...drawer.querySelectorAll("button")].at(-1) ?? code)) log("snap:fail the drawer's end is outside the window with the side column scrolled to its end");
      for (const [name, box] of [["sheet", sheet], ["drawer", drawer]]) if (box.scrollHeight > box.clientHeight + 1) log("snap:fail the " + name + " is a scroll box of its own: " + box.scrollHeight + " > " + box.clientHeight);
      if (code.scrollHeight <= code.clientHeight) log("snap:fail the drawer's code block does not scroll on its own");
      // The glass's rise ends before the picture is taken.
      await wait(400);
      log("sheet scroll ok");`, { map_state: mapState({ source: longSheet }), map_proof: longProof, storage: { "map-sheet-folds": JSON.stringify(["laws", "talks", "here", "holds", "history"]) } });
/**
 * The sheet's width (#445): a real drag of its left edge, within 300 px and half the map, arrow keys on the focused handle, a double-click
 * back to 360, and the width kept in this browser.
 */
export const mapSheetWidth = (): Fixture => ({
  ...mapOpened(`${sheetHelpers}
      plate("shell").click();
      await wait(300);
      // The width is the side column's, as map-sheet.ts measures it: a sheet taller than the window gets the column's scrollbar inside it.
      const sheet = document.getElementById("map-sheet"), stage = document.querySelector(".map-stage");
      const width = () => Math.round(document.getElementById("map-side").getBoundingClientRect().width);
      const near = (a, b) => Math.abs(a - b) <= 2;
      if (!near(width(), 360)) log("snap:fail the sheet opens " + width() + " px wide, not 360");
      const handle = sheet.querySelector(".sheet-resize");
      if (!handle) return log("snap:fail the sheet has no resize handle");
      await __snapDrag(handle, -100, 0);
      await wait(100);
      if (!near(width(), 460)) log("snap:fail a 100 px drag left made the sheet " + width() + " px wide, not 460");
      if (Number(localStorage.getItem("map-sheet-width")) !== width()) log("snap:fail the dragged width is not kept: " + localStorage.getItem("map-sheet-width"));
      await __snapDrag(handle, -2000, 0);
      await wait(100);
      const half = Math.floor(stage.getBoundingClientRect().width / 2);
      if (!near(width(), half)) log("snap:fail a long drag left made the sheet " + width() + " px wide, not half the map, " + half);
      await __snapDrag(handle, 2000, 0);
      await wait(100);
      if (!near(width(), 300)) log("snap:fail a long drag right made the sheet " + width() + " px wide, not 300");
      handle.focus();
      const before = width();
      handle.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", code: "ArrowLeft", bubbles: true }));
      await wait(50);
      if (width() <= before) log("snap:fail ArrowLeft on the handle did not widen the sheet: " + before + " to " + width());
      const wider = width();
      handle.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", code: "ArrowRight", bubbles: true }));
      await wait(50);
      if (width() >= wider) log("snap:fail ArrowRight on the handle did not narrow the sheet: " + wider + " to " + width());
      if (!sheetOf()) log("snap:fail the arrow keys closed the sheet");
      await __snapDrag(handle, -60, 0);
      await __snapDoubleClick(handle);
      await wait(100);
      if (!near(width(), 360)) log("snap:fail a double-click on the handle left the sheet " + width() + " px wide, not 360");
      log("sheet width ok");`, { map_state: mapState() }),
  realPointer: true, snapDone: "sheet width ok",
});
/**
 * A redraw in the middle of a drag (#443 review): the server's `map-landed`, which #450 sends at every stage of a write, draws the sheet
 * again; the drag still resizes, since the handle stays in the page and keeps the pointer.
 */
export const mapSheetResizeRedraw = (): Fixture => ({
  ...mapOpened(`${sheetHelpers}
      plate("shell").click();
      await wait(300);
      const sheet = document.getElementById("map-sheet");
      const width = () => Math.round(document.getElementById("map-side").getBoundingClientRect().width);
      const handle = sheet.querySelector(".sheet-resize");
      if (!handle) return log("snap:fail the sheet has no resize handle");
      // The next map_state differs, so the map is drawn again.
      const stubbed = window.fetch;
      window.fetch = async (url, init) => {
        const reply = await stubbed(url, init);
        if (!String(url).endsWith("/api/map_state")) return reply;
        const state = await reply.json();
        return { ...reply, json: async () => state && { ...state, __redrawn: true } };
      };
      const before = width(), card = sheetOf();
      await __snapDrag(handle, -100, 0, async () => {
        window.__snapEmit("map-landed", "/w/plotkeeper");
        await wait(300);
        if (sheetOf() === card) log("snap:fail the map-landed did not draw the sheet again");
      });
      await wait(100);
      if (Math.abs(width() - (before + 100)) > 2) log("snap:fail a 100 px drag left with a redraw in its middle made the sheet " + width() + " px wide, not " + (before + 100));
      log("resize redraw ok");`, { map_state: mapState() }),
  realPointer: true, snapDone: "resize redraw ok",
});
/** A width kept from an earlier visit opens the sheet at that width. */
export const mapSheetKeptWidth = (): Fixture => ({
  ...mapOpened(`${sheetHelpers}
      plate("shell").click();
      await wait(300);
      const width = Math.round(document.getElementById("map-side").getBoundingClientRect().width);
      if (Math.abs(width - 480) > 2) log("snap:fail the kept width 480 opened the sheet " + width + " px wide");
      await wait(400);
      log("kept width ok");`, { map_state: mapState() }),
  storage: { "map-sheet-width": "480" }, snapDone: "kept width ok",
});
/**
 * Closing the sheet (#445): a real click, or a press of 3 px, on the empty map closes the sheet and its drawer; a longer drag pans and keeps
 * them; a click on another part switches the sheet; × (named "Close") and Esc close it.
 */
export const mapSheetClose = (): Fixture => ({
  ...mapOpened(`${sheetHelpers}
      const side = document.getElementById("map-side").getBoundingClientRect();
      // A point of the empty map, clear of the plates, the tray, the legend and the side column.
      let spot = null;
      for (let y = 120; y < innerHeight - 160 && !spot; y += 40) for (let x = 80; x < side.left - 80 && !spot; x += 40) {
        const hit = document.elementFromPoint(x, y);
        if (hit && (hit.classList.contains("map-world") || hit.classList.contains("map-canvas"))) spot = { getBoundingClientRect: () => ({ left: x - 1, top: y - 1, width: 2, height: 2 }) };
      }
      if (!spot) return log("snap:fail no empty spot of the map found");
      const opened = async () => {
        await __snapClick(plate("shell"));
        await wait(100);
        if (sheetOf()?.dataset.part !== "shell") log("snap:fail a click on the shell did not open its sheet");
        await proof();
        if (!drawerOf()) log("snap:fail the proof drawer did not open");
      };
      await opened();
      await __snapClick(spot);
      await wait(80);
      if (sheetOf() || drawerOf()) log("snap:fail a click on the empty map left the sheet " + !!sheetOf() + " or the drawer " + !!drawerOf() + " open");
      await opened();
      await __snapDrag(spot, 3, 0);
      await wait(80);
      if (sheetOf() || drawerOf()) log("snap:fail a 3 px press on the empty map left the sheet or the drawer open");
      await opened();
      const was = plate("hook").getBoundingClientRect().left;
      await __snapDrag(spot, 40, 0);
      await wait(80);
      if (Math.abs(plate("hook").getBoundingClientRect().left - was - 40) > 2) log("snap:fail a 40 px drag did not pan the map");
      if (!sheetOf() || !drawerOf()) log("snap:fail a 40 px drag on the empty map closed the sheet or the drawer");
      await __snapClick(plate("hook"));
      await wait(100);
      if (sheetOf()?.dataset.part !== "hook") log("snap:fail a click on another part did not switch the sheet: " + sheetOf()?.dataset.part);
      // The shell's proof drawer stays open over the switch; Esc peels it first.
      await esc();
      if (drawerOf() || !sheetOf()) log("snap:fail the first Esc did not close the drawer alone");
      const close = document.querySelector("#map-sheet .sheet-close");
      if (close?.getAttribute("aria-label") !== "Close") log("snap:fail × is not named Close: " + close?.getAttribute("aria-label"));
      close.click();
      await wait(100);
      if (sheetOf()) log("snap:fail × did not close the sheet");
      await __snapClick(plate("hook"));
      await wait(100);
      await esc();
      if (sheetOf()) log("snap:fail Esc did not close the sheet");
      log("sheet close ok");`, { map_state: mapState(), map_proof: longProof }),
  realPointer: true, snapDone: "sheet close ok",
});

/**
 * An open sheet keeps still while sessions start and stop needing Daniel (#472, #694): the not placed line is one line, "N need you · not on the
 * map", present only while an unplaced session needs him, and its slot keeps its height while a sheet is open, even with no line. Seven unseen
 * Your turn sessions, which the session list already marks, and Running ones place no line. The closed slot has no glass and no rows. Motion is
 * reduced, so that the sheet's own slide as it opens is not read as a move.
 */
export const mapSheetStill = (): Fixture => {
  const idle = session("s7", "#55 · Delete default", "your_turn");
  const running = (id: string, name: string, state: "running" | "needs_you" = "running") => session(id, name, state, { turns: [] });
  const one = [idle, running("s3", "#312 · CI marks")];
  const three = [...one, running("s4", "#314 · Runs"), running("s6", "#313 · Docs", "needs_you")];
  const four = [...three, running("s8", "#316 · Brief", "needs_you")];
  const seen = Array.from({ length: 7 }, (_, at) => session("u" + at, "#7" + at + " · Unseen", "your_turn", { unseen: true, turns: [] }));
  const f = mapOpened(`
    const top = () => document.getElementById("map-sheet").getBoundingClientRect().top;
    const line = () => document.querySelector("#map-not-placed .not-placed-line")?.textContent ?? "";
    const show = async (sessions) => { window.__snapEmit("sessions", sessions); await wait(150); };
    document.querySelector("#map .plate[data-id=shell]").click();
    await wait(300);
    if (!document.querySelector("#map-sheet .sheet")) return log("snap:fail the sheet did not open");
    const still = top();
    const slot = document.getElementById("map-not-placed");
    const middot = " \u00B7 not on the map";
    for (const [sessions, want] of [[${JSON.stringify(one)}, ""], [${JSON.stringify(three)}, "1 needs you" + middot], [${JSON.stringify(four)}, "2 need you" + middot], [${JSON.stringify(seen)}, ""], [${JSON.stringify([idle])}, ""], [${JSON.stringify(three)}, "1 needs you" + middot]]) {
      await show(sessions);
      if (line() !== want) log("snap:fail the not placed line says " + JSON.stringify(line()) + ", not " + JSON.stringify(want));
      if (top() !== still) log("snap:fail the sheet moved from " + still + " to " + top() + " at " + JSON.stringify(want || "none"));
      if (slot.querySelector("details, .agent-pick")) log("snap:fail the not placed slot holds a list");
    }
    const look = getComputedStyle(slot);
    if (look.backdropFilter !== "none") log("snap:fail the not placed line has the glass: " + look.backdropFilter);
    const row = slot.querySelector(".not-placed-line").getBoundingClientRect().height;
    if (slot.getBoundingClientRect().height !== row) log("snap:fail the not placed slot is " + slot.getBoundingClientRect().height + " px tall, not its one line's " + row);
    log("sheet still ok");`, { map_state: mapState(), map_place: {} });
  return { ...f, sessions: [idle], selected: { session: idle, agent: null }, motion: "reduce", snapDone: "sheet still ok" };
};
/**
 * #571: the panel's close is ×, named Close, on its views' header line, within 1 px of the story's "⋯" and of the History, Settings and
 * diff headers' centre; the Ready-for-review tray beside it is on the sheet's glass, since the map pans under it.
 */
export const mapPanelHead = (): Fixture =>
  mapPanel(`
      const close = document.getElementById("panel-close");
      // The centre of a node's content box, so a title's padding does not count.
      const mid = (node) => {
        const box = node.getBoundingClientRect(), style = getComputedStyle(node);
        const top = box.top + parseFloat(style.paddingTop), bottom = box.bottom - parseFloat(style.paddingBottom);
        return (top + bottom) / 2;
      };
      const level = (node, view) => {
        if (!node) return log("snap:fail no header to line the × up with in " + view);
        const off = Math.round(mid(close) - mid(node));
        log(view + " off by " + off + " px");
        if (Math.abs(off) > 1) log("snap:fail the × is " + off + " px off the header line in " + view);
      };
      await press(row("s2"));
      if (close.textContent !== "×" || close.getAttribute("aria-label") !== "Close") log("snap:fail the panel's close is " + JSON.stringify(close.textContent) + " named " + close.getAttribute("aria-label"));
      level(document.getElementById("rail-more"), "the story");
      const tray = document.getElementById("map-tray");
      const style = getComputedStyle(tray);
      if (!style.backdropFilter.includes("blur") || style.backgroundColor !== getComputedStyle(panel).backgroundColor)
        log("snap:fail the tray is not on the glass: " + style.backgroundColor + " " + style.backdropFilter);
      document.querySelector("#history-link .history-link").click();
      await wait(300);
      level(panel.querySelector(".panel-title"), "History");
      await press(row("s1"));
      await palette("Open full diff");
      level(panel.querySelector(".turn-diff header > *"), "the diff");
      document.getElementById("settings-button").click();
      await wait(300);
      level(panel.querySelector(".panel-title"), "Settings");
      log("panel ok");`, {
  // An ended session, so the list has its History link; #311's turn has its id, as in mapPanel, for its diff.
  sessions: [...busySessions().map((s) => (s.id === "s1" ? { ...s, turns: s.turns.map((t) => ({ ...t, id: "t1", message: "Chips on the parts a turn touches" })) } : s)), session("e1", "Map view drawer, #312", "ended", { last_event_at: Date.now() - 2 * 86400e3 })],
});
/**
 * The story header's line 2 (spec #658): only the items a session has, one "·" between them. A running session with no phase, one that needs
 * you with no block kind, and one with neither nor a mode show no empty item, so never "Running ·" or "Running · · auto mode"; a session whose
 * estimate's lower bound has passed reads "est. up to 12m left", and the header's hover starts with that phase and estimate.
 */
export const mapPanelLine2 = (): Fixture => {
  const min = 60e3;
  const implementing = { kind: null, phases: [{ phase: "implementing" as const, at: Date.now() - 5 * min, agent_ms: 0 }], agent_ms: 0, estimate: { range: [0, 12 * min] as [number, number], depends_on_you: false }, planning: null };
  const sessions = [
    session("s1", "#320 · Mode only", "running", { permission_mode: "auto" }),
    session("s2", "#321 · Needs you, no block", "needs_you", { permission_mode: "auto" }),
    session("s3", "#322 · Nothing else", "running"),
    session("s4", "#323 · Estimate passed", "running", { permission_mode: "auto", work: implementing }),
  ];
  return mapPanel(`
      const line = () => {
        const items = [...document.querySelectorAll("#session-meta > *")];
        const stray = items.filter((node) => node.getClientRects().length && !node.textContent.trim()).map((node) => node.id);
        if (stray.length) log("snap:fail line 2 shows empty " + stray.join());
        return items.filter((node) => node.getClientRects().length).map((node) => node.textContent).join(" · ");
      };
      const want = { s1: "Running · auto mode", s2: "Needs you · auto mode", s3: "Running", s4: "Running · auto mode · Implementing · est. up to 12m left" };
      for (const [key, words] of Object.entries(want)) {
        await press(row(key));
        if (!panelOpen()) return log("snap:fail " + key + "'s press did not open its story");
        if (key === "s1") {
          if (line() !== "auto mode") log("snap:fail a closed header reads " + line());
          document.getElementById("session-details").click();
        }
        if (line() !== words) log("snap:fail " + key + "'s line 2 reads " + JSON.stringify(line()) + ", not " + JSON.stringify(words));
        const hover = document.getElementById(document.getElementById("headline").getAttribute("data-hint"))?.textContent ?? "";
        if (key === "s4" && !hover.startsWith("Implementing · est. up to 12m left · Session ")) log("snap:fail the header's hover reads " + JSON.stringify(hover));
        if (key !== "s4" && !hover.startsWith("Session ")) log("snap:fail " + key + "'s header hover reads " + JSON.stringify(hover));
      }
      log("panel ok");`, { sessions, select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) } });
};

// The PR panel (spec #957, ticket #961), variant B of the prototype: #955's three-chapter brief, its first and second chapters read, a
// push since the read with a one-chapter "Since you read" story, its Map changes, two decisions (one ratified, one flagged), Also touched
// and All files, opened through its one open, `openPrPanel`.
const prChapter = (title: string, parts: string[], kinds: string[]): BriefChapter => ({
  behaviour: title, parts, title, flags: [],
  steps: kinds.map((kind, i) => step(kind, `${title}: ${kind.toLowerCase()}`, "The Shell works it out and the Window shows it, with a light along the link.", i === 0 ? [parts[0] ?? "shell"] : parts, i === 1 ? { hops: [["shell-window", false]] } : {})),
});
/** Longer than the panel, and with no space to break at (#1500). */
const prLongPath = "docs/studio/research/windows/platform-neutral-pieces/2026-12/hook-reads-untracked-names-as-text-and-other-findings.md";
const prHead = "c0ffee5".padEnd(40, "1");
const prStored = (): BriefView => ({
  partial: false,
  brief: {
    version: 1, pr: 955, head: prHead, written_at: 1, stale: false, model: "opus",
    brief: {
      title: "Windows prep, platform-neutral pieces", overview: [],
      chapters: [prChapter("Hook reads untracked names as text", ["hook", "shell"], ["Where", "Now", "Could break"]), prChapter("Non-Mac code now marked Linux", ["daemon"], ["Before", "Must stay true"]), prChapter("API-key writer loses HTTPS on Windows", ["shell", "window", "writer"], ["Where", "Could break", "Your turn"])],
      also: [], also_groups: [{ kind: "docs", files: [{ path: prLongPath, lines: 48 }], lines: 48 }, { kind: "config", files: [{ path: ".github/workflows/windows.yml", lines: 22 }], lines: 22 }],
      unseen: [], flags: [],
      decisions: [{ id: "lossy-names", text: "Read untracked names lossily rather than reject them.", flags: [] }, { id: "rustls-everywhere", text: "Use rustls everywhere, not only on Windows.", flags: ["claim check: the diff switches the TLS backend only under cfg(windows)", "not confirmed from the facts"] }],
    },
  },
});
const prAnswer = (): PrPanel => ({
  number: 955, title: "Studio: Windows prep, platform-neutral pieces (#937)", branch: "issue-937-windows-prep", head: prHead, merged: false, brief_head: prHead, chapters_read: [0, 1],
  since_chapters: ["The key writer keeps native TLS on macOS"],
  map_changes: "3 parts edited, 1 link added.",
  files: [
    { path: "hook/src/main.rs", added: 18, removed: 6 }, { path: "daemon/src/platform.rs", added: 44, removed: 30 }, { path: "writer/src/keys.rs", added: 12, removed: 4 },
    { path: "shell/src/api.rs", added: 6, removed: 2 }, { path: ".github/workflows/windows.yml", added: 22, removed: 0 }, { path: prLongPath, added: 40, removed: 8 }, { path: "ui/icons/windows.png", added: null, removed: null },
  ],
});
const prRows = (): RatifyRow[] => [
  { pr: 955, kind: "decision", id: "lossy-names", text: "Read untracked names lossily rather than reject them.", change: "added", status: "ratified", detail: null },
  { pr: 955, kind: "decision", id: "rustls-everywhere", text: "Use rustls everywhere, not only on Windows.", change: "added", status: "not-yet", detail: null },
];
const mapPrPanelOf = (check: string, budget?: number, extra: Fixture = {}): Fixture =>
  mapOpened(`
      const media = window.matchMedia.bind(window);
      window.matchMedia = (query) => (query.includes("prefers-reduced-motion") ? { ...media(query), matches: true } : media(query));
      const calm = document.createElement("style");
      calm.textContent = "*, *::before, *::after { transition: none !important; animation: none !important; }";
      document.head.append(calm);
      await (await import("./pr-panel.js")).openPrPanel("/w/plotkeeper", 955);
      await wait(400);
      const panel = document.getElementById("map-panel");
      if (panel.hidden || document.body.dataset.panel !== "pr") return log("snap:fail the PR panel did not open");
      if (!document.querySelector(".pr-title")?.textContent.includes("Windows prep")) return log("snap:fail the PR panel's title: " + document.querySelector(".pr-title")?.textContent);
      if (getComputedStyle(document.getElementById("map-tray")).display !== "none") log("snap:fail the tray shows beside the PR panel");
      const chapters = [...document.querySelectorAll(".pr-chapters .pr-row")];
      if (chapters.length !== 3) return log("snap:fail expected 3 chapter rows, saw " + chapters.length);
      if (document.querySelector(".pr-chapters .pr-count")?.textContent !== "2 of 3 read") log("snap:fail the read count: " + document.querySelector(".pr-chapters .pr-count")?.textContent);
      const marks = chapters.map((row) => row.querySelector(".pr-mark").textContent).join("");
      if (marks !== "✓✓○") log("snap:fail the read marks: " + marks);
      const go = document.querySelector(".pr-continue");
      if (go?.textContent !== "Continue reading" || go.getAttribute("aria-label") !== "Continue reading: API-key writer loses HTTPS on Windows") log("snap:fail Continue reading: " + go?.getAttribute("aria-label"));
      if (document.querySelectorAll(".pr-new .pr-row").length !== 1) log("snap:fail one What's new entry");
      if (document.querySelector(".pr-map .pr-line")?.textContent !== "3 parts edited, 1 link added.") log("snap:fail the Map changes line: " + document.querySelector(".pr-map .pr-line")?.textContent);
      if (document.querySelectorAll(".pr-decisions li.pr-decision").length !== 2 || !document.querySelector(".pr-decisions .pr-unconfirmed")) log("snap:fail the decisions");
      if (document.querySelectorAll(".pr-files .pr-file .path-link").length !== 7) log("snap:fail All files lists every file");
      if (document.querySelector(".pr-files .pr-file:last-child .pr-lines")?.textContent !== "binary") log("snap:fail a binary file says so");
      if (document.querySelectorAll(".pr-panel .explain").length !== 6) log("snap:fail each section has its line: " + document.querySelectorAll(".pr-panel .explain").length);
      ${check}
      log("pr panel ok");`, {
    map_state: mapState({ fog: { shell: "thick", window: "thin" }, ready: [{ number: 955, title: "Studio: Windows prep, platform-neutral pieces (#937)", head: prHead, branch: "issue-937-windows-prep", brief: { stale: false, writing: false, chapters: prStored().brief.brief.chapters.map((c) => c.title), chapters_read: [0, 1], quiet: false, since: "The key writer keeps native TLS on macOS" } }] }),
    pr_panel: prAnswer(),
    pr_brief_stored: prStored(),
    pr_brief: prStored(),
    pr_ratify: prRows(),
    snapDone: "pr panel ok",
    ...(budget ? { budget } : {}),
    ...extra,
  });
/** The PR panel of a chaptered PR, partly read. */
export const mapPrPanel = (): Fixture => mapPrPanelOf(`
      if (getComputedStyle(document.querySelector(".pr-section-title")).fontWeight !== "400") log("snap:fail the PR section title is not plain weight");
      const look = getComputedStyle(go);
      if (look.backgroundColor === "rgba(0, 0, 0, 0)" || Number(look.fontWeight) < 600 || look.opacity !== "1") log("snap:fail Continue reading lost its primary emphasis");
      // A path longer than the panel wraps in both lists (#1500). An off-screen All files row has no width, so each is scrolled to first.
      const body = document.getElementById("panel-body");
      for (const list of [".pr-also", ".pr-files"]) {
        const label = [...document.querySelectorAll(list + " .path-link code")].find((node) => node.textContent === ${JSON.stringify(prLongPath)});
        if (!label) { log("snap:fail no long path in " + list); continue; }
        label.scrollIntoView({ block: "center" });
        await wait(100);
        if (body.scrollWidth > body.clientWidth) log("snap:fail " + list + " scrolls the panel sideways: " + body.scrollWidth + " > " + body.clientWidth);
        if (label.getClientRects().length < 2) log("snap:fail the long path in " + list + " is on one line");
      }
      body.scrollTop = 0;`, undefined, { contrast: true });
/**
 * A chapter playing beside the PR panel: Continue reading plays the third chapter on the map, its step card centred in the band right of the
 * panel; the panel stays open, dimmed with the map, the chapter marked. Esc closes the brief and leaves the panel; the next Esc closes it.
 * `mapPrPanelPlayingNarrow` draws it at 1000x800, where the card sits as far right as the map allows, over the panel's edge.
 */
export const mapPrPanelPlaying = (): Fixture =>
  mapPrPanelOf(`
      document.querySelector(".pr-continue").click();
      await wait(800);
      const card = document.getElementById("map-brief");
      if (card.hidden || !card.classList.contains("open")) return log("snap:fail Continue reading did not play the chapter");
      if (panel.hidden) return log("snap:fail the chapter closed the PR panel");
      const playing = [...document.querySelectorAll(".pr-chapters .pr-row")].findIndex((row) => row.getAttribute("aria-current") === "true");
      if (playing !== 2) log("snap:fail the chapter playing is not marked: " + playing);
      // Below 1007 px the card is wider than the band right of the panel: it sits as far right as the map allows.
      const wide = innerWidth >= 1007;
      if (wide && card.getBoundingClientRect().left < panel.getBoundingClientRect().right) log("snap:fail the step card is under the panel: " + Math.round(card.getBoundingClientRect().left) + " < " + Math.round(panel.getBoundingClientRect().right));
      const dim = Number(getComputedStyle(document.documentElement).getPropertyValue("--brief-dim"));
      if (Number(getComputedStyle(document.getElementById("panel-body")).opacity) !== dim) log("snap:fail the PR panel is not dimmed with the map");
      const lit = [...document.querySelectorAll(".plate.lit")].map((plate) => plate.getBoundingClientRect());
      if (!lit.length) log("snap:fail no part is lit");
      for (const box of lit) if (wide && box.left < panel.getBoundingClientRect().right) log("snap:fail a lit part sits under the PR panel");
      const esc = () => document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true }));
      esc();
      await wait(200);
      if (!card.hidden) log("snap:fail Esc did not close the brief");
      if (panel.hidden) log("snap:fail Esc from the chapter closed the PR panel");
      if ([...document.querySelectorAll(".pr-chapters .pr-row")].some((row) => row.hasAttribute("aria-current"))) log("snap:fail a chapter stays marked after the brief closed");
      esc();
      await wait(200);
      if (!panel.hidden) log("snap:fail the second Esc did not close the PR panel");
      // Played again for the screenshot.
      await (await import("./pr-panel.js")).openPrPanel("/w/plotkeeper", 955, 2);
      await wait(800);
      if (card.hidden) log("snap:fail openPrPanel with a chapter did not play it");`, 9000);
/**
 * Ratify on its own (#963): Map changes' Ratify plays the Ratify step alone beside the PR panel, the map check's line at its head and the
 * rows still to ratify, Ratify marked in the panel; Esc returns to the panel, and a decision's press plays Ratify alone again.
 */
export const mapPrPanelRatify = (): Fixture =>
  mapPrPanelOf(`
      const ratify = document.querySelector(".pr-map .pr-ratify");
      if (!ratify) return log("snap:fail Map changes offers no Ratify");
      if (document.querySelectorAll(".pr-decisions .pr-decision-open").length !== 1) log("snap:fail only the decision Ratify shows is pressable: " + document.querySelectorAll(".pr-decisions .pr-decision-open").length);
      const card = document.getElementById("map-brief");
      const alone = () => {
        if (card.hidden || !card.classList.contains("open")) return log("snap:fail Ratify did not play"), false;
        if (panel.hidden) log("snap:fail Ratify closed the PR panel");
        if (document.querySelectorAll("#map-brief .brief-dots i").length !== 1) log("snap:fail Ratify plays with other steps: " + document.querySelectorAll("#map-brief .brief-dots i").length);
        if (!card.querySelector(".brief-kick")?.textContent.includes("Ratify")) log("snap:fail the step is not Ratify: " + card.querySelector(".brief-kick")?.textContent);
        if (!card.querySelector(".ratify-head .ratify-check")) log("snap:fail Ratify has no head line for the map check");
        const rows = card.querySelectorAll(".ratify-row").length;
        if (rows !== 4) log("snap:fail Ratify's rows: " + rows);
        if (card.querySelector(".bar-line")) log("snap:fail Ratify alone ends no story");
        if (innerWidth >= 1007 && card.getBoundingClientRect().left < panel.getBoundingClientRect().right) log("snap:fail the step card is under the panel");
        return true;
      };
      ratify.click();
      await wait(800);
      if (!alone()) return;
      if (document.querySelector(".pr-map .pr-ratify")?.getAttribute("aria-current") !== "true") log("snap:fail Ratify is not marked in the panel while it plays");
      if (document.querySelectorAll(".pr-chapters .pr-row[aria-current]").length) log("snap:fail a chapter is marked while Ratify plays");
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true }));
      await wait(300);
      if (!card.hidden) log("snap:fail Esc did not close Ratify");
      if (panel.hidden) log("snap:fail Esc from Ratify closed the PR panel");
      if (document.querySelector(".pr-map .pr-ratify")?.hasAttribute("aria-current")) log("snap:fail Ratify stays marked after it closed");
      document.querySelector(".pr-decisions .pr-decision-open").click();
      await wait(800);
      alone();`, 9000, {
    pr_brief_stored: { ...prStored(), brief: { ...prStored().brief, map_problems: ["stray.ts is tracked but no part owns it"] } },
    pr_ratify: [
      ...prRows(),
      { pr: 955, kind: "part", id: "hook", text: "Hook", change: "edited", status: "not-yet", detail: null, mark: "part:hook" },
      { pr: 955, kind: "part", id: "daemon", text: "Terminal daemon", change: "edited", status: "not-yet", detail: null, mark: "part:daemon" },
      { pr: 955, kind: "link", id: "hook-shell", text: "Hook to Shell", change: "added", status: "not-yet", detail: null, mark: "line:hook|shell" },
    ],
  });
/**
 * The PR panel while its brief is written (#962): opening #955 with no brief stored writes it, and the chapters section shows the waiting
 * card, its files and Map changes beside it; no step card opens. `mapPrPanelRewriting`: a stale brief being written again for a newer
 * push, its chapters readable beside the card.
 */
const writingState = (brief: ReadyPr["brief"] | null) =>
  mapState({ fog: { shell: "thick", window: "thin" }, ready: [{ number: 955, title: "Studio: Windows prep, platform-neutral pieces (#937)", head: prHead, branch: "issue-937-windows-prep", brief }] });
const mapPrPanelWritingOf = (stale: boolean): Fixture =>
  mapOpened(`
      const calm = document.createElement("style");
      calm.textContent = "*, *::before, *::after { transition: none !important; animation: none !important; }";
      document.head.append(calm);
      await (await import("./pr-panel.js")).openPrPanel("/w/plotkeeper", 955);
      await wait(500);
      const panel = document.getElementById("map-panel");
      if (panel.hidden || document.body.dataset.panel !== "pr") return log("snap:fail the PR panel did not open");
      const card = document.querySelector(".pr-chapters .brief-writing");
      if (!card || card.getAttribute("role") !== "status") return log("snap:fail the chapters section has no waiting card");
      if (card.querySelector("progress")?.getAttribute("aria-label") !== "Writing the brief") log("snap:fail the waiting card's bar is not named");
      const stage = card.querySelector(".brief-writing-stage")?.textContent;
      if (stage !== ${JSON.stringify(stale ? "Writing the brief again for the newest push…" : "Writing the brief…")}) log("snap:fail the stage: " + stage);
      if (!document.getElementById("map-brief").hidden) log("snap:fail a step card opened while the brief is written");
      const rows = document.querySelectorAll(".pr-chapters .pr-row").length;
      if (rows !== ${stale ? 3 : 0}) log("snap:fail the chapters beside the card: " + rows);
      if (document.querySelectorAll(".pr-files .pr-file .path-link").length !== 7) log("snap:fail All files lists every file");
      if (document.querySelector(".pr-map .pr-line")?.textContent !== "3 parts edited, 1 link added.") log("snap:fail the Map changes line");
      if (!document.querySelector(".pr-wait + .explain")) log("snap:fail the waiting card has no explanation line");
      log("pr panel writing ok");`, {
    map_state: stale ? writingState({ stale: true, writing: true, asked: true, chapters: prStored().brief.brief.chapters.map((c) => c.title), chapters_read: [0], quiet: false }) : {
      // The server claims the write before it answers the open: the map's state read on opening (fetching) has no brief, the one read
      // after the answer (not fetching) says it is written, as Daniel asked.
      __by: "fetch",
      values: { true: writingState(null), false: writingState({ stale: false, writing: true, asked: true, chapters: [], quiet: false }) },
    },
    pr_panel: { ...prAnswer(), since_chapters: [], ...(stale ? { brief_head: "0ld0ld0".padEnd(40, "0"), chapters_read: [0] } : { brief_head: null, chapters_read: [] }) },
    pr_brief_stored: stale ? { ...prStored(), brief: { ...prStored().brief, head: "0ld0ld0".padEnd(40, "0") } } : null,
    pr_brief: { writing: true },
    pr_ratify: prRows(),
    snapDone: "pr panel writing ok",
  });
export const mapPrPanelWriting = (): Fixture => mapPrPanelWritingOf(false);
/**
 * The PR panel before a model reads the PR (spec #1485, #1487), in a project that gave no answer to automatic briefs: opening #955 sends
 * nothing, and the block fits the panel. `check` runs once it is drawn; `press` is the block's buttons, `sent` the commands that write or save.
 */
const mapPrPanelAskOf = (stale: boolean, check: string, again = false): Fixture => ({
  ...mapOpened(`
      const calm = document.createElement("style");
      calm.textContent = "*, *::before, *::after { transition: none !important; animation: none !important; }";
      document.head.append(calm);
      const sent = [];
      const { core } = window.__TAURI__;
      const invoke = core.invoke.bind(core);
      core.invoke = (command, args) => {
        if (["pr_brief", "set_pr_briefs_auto"].includes(command)) sent.push(command + (command === "pr_brief" ? " " + !!args.press : " " + args.on));
        return invoke(command, args);
      };
      await (await import("./pr-panel.js")).openPrPanel("/w/plotkeeper", 955);
      await wait(500);
      const panel = document.getElementById("map-panel");
      if (panel.hidden || document.body.dataset.panel !== "pr") return log("snap:fail the PR panel did not open");
      const block = () => document.querySelector(".pr-chapters .pr-ask");
      const press = () => [...block().querySelectorAll("button")];
      const fits = () => {
        const body = document.getElementById("panel-body");
        if (panel.offsetWidth !== 380) log("snap:fail the panel is not at its narrowest, 380 px: " + panel.offsetWidth);
        if (body.scrollWidth > body.clientWidth) log("snap:fail the block is wider than the panel: " + body.scrollWidth + " > " + body.clientWidth);
        for (const node of block().children) if (node.scrollWidth > node.clientWidth + 1) log("snap:fail cut: " + node.textContent);
      };
      const ring = (node, name) => {
        const style = getComputedStyle(node);
        if (document.activeElement !== node || !node.matches(":focus-visible") || style.outlineStyle === "none") log("snap:fail no keyboard focus on " + name + ": " + document.activeElement?.textContent);
      };
      if (!block()) return log("snap:fail the panel does not ask");
      if (document.querySelector(".pr-chapters .brief-writing")) log("snap:fail a brief is said to be written");
      if (press().map((each) => each.textContent).join("/") !== ${JSON.stringify(`${stale ? "Explain it again" : "Explain this PR"}/Explain PRs automatically/Not now`)}) log("snap:fail the choices: " + press().map((each) => each.textContent).join("/"));
      fits();
      // The two other choices rest with the ordinary button's fill, taken from one outside the panel (#1501).
      const probe = document.createElement("button");
      probe.className = "btn";
      document.body.append(probe);
      const fill = getComputedStyle(probe).backgroundColor;
      probe.remove();
      for (const each of press().slice(1)) {
        const look = getComputedStyle(each);
        if (look.backgroundColor !== fill || look.color !== getComputedStyle(panel).color) log("snap:fail " + each.textContent + " rests as " + look.color + " on " + look.backgroundColor + ", not on " + fill);
        if (Math.round(each.getBoundingClientRect().left) !== Math.round(press()[0].getBoundingClientRect().left)) log("snap:fail " + each.textContent + " is not in line with the first button");
      }
      ${check}
      log("pr panel asks ok");`, {
    map_state: { ...writingState(stale ? { stale: true, writing: false, chapters: prStored().brief.brief.chapters.map((c) => c.title), chapters_read: [0], quiet: false } : null), pr_consent: again ? "again" : "ask", reviews_alone: false },
    ...(again && { brief_writers: briefWritersOf({ writer: "codex" }) }),
    pr_panel: { ...prAnswer(), since_chapters: [], usage: { estimate: again ? null : { text: "1–3% of the 5-hour window", measured: "2026-12-01" }, median_ms: 65000 }, ...(stale ? { brief_head: "0ld0ld0".padEnd(40, "0"), chapters_read: [0] } : { brief_head: null, chapters_read: [] }) },
    pr_brief_stored: stale ? { ...prStored(), brief: { ...prStored().brief, head: "0ld0ld0".padEnd(40, "0") } } : null,
    pr_ratify: prRows(),
    set_pr_briefs_auto: "{}",
    snapDone: "pr panel asks ok",
    budget: 9000,
  }),
  contrast: true,
  realKeys: true,
});
// Tab goes through the choices in reading order, the usage line between them for its hover.
const tabThrough = `
      press()[0].focus();
      await __snapKey("Tab");
      ring(document.getElementById("pr-usage"), "the usage line");
      await __snapKey("Tab");
      ring(press()[1], "Explain PRs automatically");
      await __snapKey("Tab");
      ring(press()[2], "Not now");`;
/** Not now, pressed by keyboard: the first button alone, focused, with what it uses and sends. */
export const mapPrPanelAskOffNarrow = (): Fixture => mapPrPanelAskOf(false, `${tabThrough}
      await __snapKey("Enter");
      await wait(300);
      if (sent.join("/") !== "set_pr_briefs_auto false") log("snap:fail Not now sent " + sent.join("/"));
      if (press().length !== 1) return log("snap:fail the question stays after Not now");
      ring(press()[0], "Explain this PR");
      if (!block().textContent.includes("Sends Claude Code the PR's description")) log("snap:fail the off block does not say what is sent");
      fits();`);
/** A project that said yes, after Codex was picked (#1781): the question again, why, and both companies a yes sends code to. */
export const mapPrPanelAskAgain = (): Fixture => mapPrPanelAskOf(false, `
      const says = (words) => {
        if (!block().textContent.includes(words)) log("snap:fail the block does not say: " + words);
      };
      says("You changed who writes explanations. Nothing runs by itself here until you say yes.");
      says("They go to OpenAI.");
      says("Claude Code also gets a read-only copy of the project's files to check it, and it goes to the provider your Claude Code uses, normally Anthropic.");
      if (document.getElementById(block().getAttribute("aria-describedby"))?.textContent.startsWith("You changed") !== true) log("snap:fail the question is not described by its reason");
      if (sent.length) log("snap:fail opening it sent " + sent);
      fits();`, true);
export const mapPrPanelAskAgainNarrow = (): Fixture => mapPrPanelAskAgain();
/** Claude Code writes and is not installed, Codex is (#1774): the panel names it, offers Codex and OpenAI, and a press picks it and sends nothing of the PR. */
export const mapPrPanelInsteadNarrow = (): Fixture => ({
  ...mapOpened(`
      const sent = [];
      const { core } = window.__TAURI__;
      const invoke = core.invoke.bind(core);
      core.invoke = (command, args) => {
        if (["pr_brief", "set_brief_writer"].includes(command)) sent.push(command + " " + (args.writer ?? ""));
        return invoke(command, args);
      };
      await (await import("./pr-panel.js")).openPrPanel("/w/plotkeeper", 955);
      await wait(500);
      const block = document.querySelector(".pr-chapters .pr-instead");
      if (!block) return log("snap:fail the panel does not say what is missing");
      if (!block.textContent.startsWith("PR explanations need Claude Code, which was not found.")) log("snap:fail it says " + block.textContent);
      const use = block.querySelector("button");
      if (use?.textContent !== "Use Codex instead") return log("snap:fail no offer of Codex: " + use?.textContent);
      if (!document.getElementById(use.getAttribute("aria-describedby"))?.textContent.includes("they go to OpenAI.")) log("snap:fail the offer does not name OpenAI");
      const body = document.getElementById("panel-body");
      if (body.scrollWidth > body.clientWidth) log("snap:fail the offer is wider than the panel");
      use.focus();
      use.click();
      await wait(300);
      if (sent.join("/") !== "set_brief_writer codex") log("snap:fail the press sent " + sent.join("/"));
      log("pr panel instead ok");`, {
    map_state: { ...writingState(null), pr_consent: "ask" },
    pr_panel: { ...prAnswer(), since_chapters: [], usage: { estimate: null, median_ms: null }, brief_head: null, chapters_read: [] },
    pr_brief_stored: null,
    pr_ratify: prRows(),
    brief_writers: briefWritersOf({ found: ["codex"] }),
    snapDone: "pr panel instead ok",
    budget: 9000,
  }),
  contrast: true,
});
/** A brief of an older push: the question above its chapters, which stay readable. */
export const mapPrPanelAskStaleNarrow = (): Fixture => mapPrPanelAskOf(true, `
      if (!block().textContent.startsWith("This brief is of an older push.")) log("snap:fail the stale brief is not marked");
      const rows = [...document.querySelectorAll(".pr-chapters .pr-row")];
      if (rows.length !== 3 || rows[0].getBoundingClientRect().top < block().getBoundingClientRect().bottom) log("snap:fail the chapters are not under the question: " + rows.length);
      if (sent.length) log("snap:fail opening it sent " + sent);
      ${tabThrough}`);
export const mapPrPanelRewriting = (): Fixture => mapPrPanelWritingOf(true);

// ---- A merged PR's story button (spec #1271, ticket #1422): the PR panel of a landed PR, from the server's `past` offer.
const pastOffer = (extra: Partial<PastOffer> = {}): PastOffer =>
  ({ reason: null, rewrite_with_gh: false, state: "ready", median_ms: null, estimate: { text: "1–3% of the 5-hour window", measured: "2026-12-01" }, ...extra }) as PastOffer;
/** `check` runs once the landed PR's panel is drawn; the button is focused by keyboard first, to see its ring and its reason read. */
const pastStoryOf = (past: PastOffer, gh: PastGh, check: string, story: BriefView | null = null): Fixture => ({
  ...mapOpened(`
      const calm = document.createElement("style");
      calm.textContent = "*, *::before, *::after { transition: none !important; animation: none !important; }";
      document.head.append(calm);
      await (await import("./pr-panel.js")).openPrPanel("/w/plotkeeper", 955, undefined, "${prHead}");
      await wait(500);
      if (document.body.dataset.panel !== "pr") return log("snap:fail the PR panel did not open");
      const button = document.querySelector(".pr-chapters .pr-story-button");
      ${check}
      log("past story ok");`, {
    map_state: mapState({ fog: {}, ready: [] }),
    pr_panel: { ...prAnswer(), merged: true, branch: null, head: prHead, brief_head: story ? prHead : null, chapters_read: [], since_chapters: [], past },
    pr_brief_stored: story,
    pr_ratify: [],
    past_story_gh: gh,
    write_past_story: { kind: "started" },
    snapDone: "past story ok",
  }),
  contrast: true,
});
const focusButton = `
      button.focus();
      if (document.activeElement !== button) log("snap:fail the story button does not take the keyboard focus");
      const ring = getComputedStyle(button);
      if (ring.outlineStyle === "none" && ring.boxShadow === "none") log("snap:fail the story button shows no focus ring");`;
/** Muted, with its reason beside it. */
export const mapPastStoryMuted = (): Fixture => pastStoryOf(pastOffer({ reason: "moved" }), "account", `
      if (button?.getAttribute("aria-disabled") !== "true" || button.hasAttribute("disabled")) log("snap:fail the muted button must be aria-disabled and focusable");
      const why = document.querySelector(".pr-story-why");
      if (why?.textContent !== "Most files have moved since this PR") log("snap:fail the reason: " + why?.textContent);
      if (!button.getAttribute("aria-describedby")) log("snap:fail the reason is not the button's description");
      ${focusButton}`);
/** Without gh: said before the press. */
export const mapPastStoryNoGh = (): Fixture => pastStoryOf(pastOffer(), "installed", `
      const note = document.querySelector(".pr-story-note")?.textContent;
      if (note !== "From the commit and diff only: gh isn't signed in") log("snap:fail the gh note: " + note);
      if (!document.getElementById("pr-sent")?.textContent.startsWith("Sends Claude Code the commit's message")) log("snap:fail what is sent: " + document.getElementById("pr-sent")?.textContent);
      if (button.getAttribute("aria-disabled")) log("snap:fail gh missing mutes the button");
      ${focusButton}`);
export const mapPastStoryWriting = (): Fixture => pastStoryOf(pastOffer({ state: "writing", stage: { kind: "checking" } }), "account", `
      if (document.querySelector(".pr-chapters .brief-writing-stage")?.textContent !== "Checking claims…") log("snap:fail the stage");
      if (button) log("snap:fail the button stays beside the waiting card");`);
export const mapPastStoryFailed = (): Fixture => pastStoryOf(pastOffer({ state: "failed" }), "account", `
      if (!document.querySelector(".pr-failed")?.textContent.includes("The story could not be written.") || button?.textContent !== "Try again") log("snap:fail the failure");
      // Its focus hint would cover the explanation line under it, so the focus is checked on the other states.
      `);
/** Failed, and a reason came to hold since: Try again is muted with it. */
export const mapPastStoryFailedMuted = (): Fixture => pastStoryOf(pastOffer({ state: "failed", reason: "moved" }), "account", `
      if (button?.textContent !== "Try again" || button.getAttribute("aria-disabled") !== "true") log("snap:fail the muted Try again");
      const why = document.querySelector(".pr-failed .pr-story-why");
      if (why?.textContent !== "Most files have moved since this PR") log("snap:fail the reason: " + why?.textContent);`);
// A story written from the commit alone: its line under the title, and in the facts chip when the story plays.
const commitOnly = (): BriefView => ({ ...prStored(), brief: { ...prStored().brief, partial_facts: { commit_only: "no_account" } } });
/** Once gh holds an account: Write it again with the PR's description. */
export const mapPastStoryAgain = (): Fixture => pastStoryOf(pastOffer({ state: "stored", rewrite_with_gh: true }), "account", `
      if (button?.textContent !== "Write it again with the PR's description") log("snap:fail Write it again: " + button?.textContent);
      if (!document.querySelector(".pr-story-cost")) log("snap:fail no cost line under Write it again");
      ${focusButton}`, commitOnly());

// ---- The session panel (spec #1019, ticket #1023): the rail's Context mode as a card and a "since you looked" timeline, over the map.

// #1019's session: three turns before the read point, then four rows since it. Turn 5 (index 4) failed a check, and two wake-ups fold
// under it: its own subagent came back, and a background command. Window, Core and Shell changed since; Shell is new since (◆); Hook changed
// only before, so it is the fourth part, past the three rows.
const panelMin = 60e3;
const panelTurn = (minutes: number, prompt: string, paths: string[], extra: Partial<Turn> = {}): Turn => ({
  started_at: Date.now() - (minutes + 2) * panelMin, ended_at: Date.now() - minutes * panelMin, prompt, id: `pt${minutes}`, message: null, checks: [], listed: [],
  files: paths.length ? { files: paths.map((path) => ({ root: "/w/plotkeeper", path, from: null, added: 3, removed: 1, agent: null })) as NonNullable<Turn["files"]>["files"], merged: 0 } : null, ...extra,
});
const parserCheck: TurnCheck = { suite: "cargo test", worktree: "/w/plotkeeper", foreign: false, status: "failed", retries: 0, runs: [] };
const panelTurns = (): Turn[] => [
  panelTurn(90, "Plan the session panel", ["docs/notes.md", "hook/src/main.rs"]),
  panelTurn(80, "Build the panel's model", ["ui/map.ts"]),
  panelTurn(70, "Move the read point to the page", ["core/lib.rs"]),
  panelTurn(50, "Draw the card", ["ui/map.ts", "core/lib.rs"]),
  panelTurn(40, "Fix the failing parser test", ["core/lib.rs"], { checks: [parserCheck] }),
  panelTurn(35, "worker Fix the parser returned", ["shell/run.rs"], { wake_up: true }),
  panelTurn(33, "worker bv498 returned", [], { wake_up: true }),
  panelTurn(20, "Keep the rows still on hover", ["ui/map.ts"]),
  panelTurn(5, "Explain what changed since yesterday", []),
];
export const panelSession = (extra: Partial<Session> = {}): Session =>
  session("p1", "#1019 · Session panel", "your_turn", {
    turns: panelTurns(),
    agents: [{ ...subagent("a1b2c3d4", "Fix the parser"), ended_at: Date.now() - 34 * panelMin, status: "completed", turn: 4 }],
    identity: { issue: 1019, branch: null, pr: null, worktree: "", name: "#1019 · Session panel" },
    seen: 9,
    seen_at_selection: 3,
    ...extra,
  });
// The panel over the map with `s` as the selected story; `check` runs once its row was pressed and the panel drawn.
const sessionPanel = (s: Session, check: string, extra: Fixture = {}): Fixture => {
  const sessions = [s, ...busySessions().filter((other) => other.id !== "s1")];
  return mapPanel(`
      await press(row("${s.id}"));
      if (!panelOpen()) return log("snap:fail the story did not open");
      await wait(200);
      const panelNode = document.getElementById("session-panel");
      if (!panelNode?.checkVisibility()) return log("snap:fail no session panel");
      const texts = (selector) => [...panelNode.querySelectorAll(selector)].map((node) => node.textContent);
      ${check}
      // Nothing the panel holds widens it (#1147): a long line is cut or wraps, and a code block scrolls in itself.
      for (let box = document.getElementById("session-panel"); box && box.id !== "map-panel"; box = box.parentElement) if (box.scrollWidth > box.clientWidth + 1) log("snap:fail " + (box.id || box.className) + " scrolls sideways: " + box.scrollWidth + " in " + box.clientWidth);
      if (document.querySelector("#map .map-canvas")) checkAll("with the session panel open");
      log("panel ok");`, {
    sessions,
    select: { __by: "id", values: Object.fromEntries(sessions.map((one) => [one.id, { session: one, agent: null }])) },
    issue_title: { title: "Studio: the session panel says what changed since you looked", url: "https://github.com/danielrispler/plotkeeper/issues/1019" },
    turn_summary: { __by: "id", values: { pt50: { summary: { summary: "", headline: "Drew the card: its purpose, its state and the parts it touched.", lines: [{ kind: "why", text: "The rows sort by what changed since you looked." }, { kind: "reported", text: "Agent says: the card stays still on hover." }], quiz: null } } } },
    ...extra,
  });
};

/**
 * Your turn (#1023): the purpose is the issue and its title, the state "Your turn · 5m ago", three part rows (Window, then Shell ◆ new since,
 * then Core, all changed since) and "+ 1 more part"; Window's line is its behaviour line (#1024), written at turn 8, Shell's the files'
 * fallback in italics, with none written yet, and Core's muted after "(earlier)", since turn 5 changed it after the turn its line covers;
 * "Since you looked · 4" lists turns 9, 8, 5 and 4, turn 5's row folding its two
 * wake-ups and saying "✗ 1 failed". Hovering a row, then a part row, lights their parts on the map and moves no row: every row's box is
 * measured before and during each hover, with real pointer moves.
 */
export const panelYourTurn = (): Fixture =>
  sessionPanel(panelSession(), `
      if (texts(".card-purpose-text").join() !== "#1019 · Studio: the session panel says what changed since you looked") log("snap:fail the purpose reads " + texts(".card-purpose-text"));
      if (texts(".card-state").join() !== "Your turn · 5m ago") log("snap:fail the state reads " + texts(".card-state"));
      const parts = [...panelNode.querySelectorAll(".card-part")].map((b) => b.querySelector(".part-dot").textContent + " " + b.querySelector(".part-name").textContent);
      if (parts.join("|") !== "● Window|◆ Shell|● Core") log("snap:fail the part rows: " + parts.join("|"));
      if (texts(".card-more").join() !== "+ 1 more part") log("snap:fail the rest of the parts: " + texts(".card-more"));
      const does = (part) => [...panelNode.querySelectorAll(".card-part")].find((b) => b.querySelector(".part-name").textContent === part)?.querySelector(".part-does");
      if (does("Window")?.textContent !== "Draws a session card and a timeline in place of the feed" || does("Window").matches(".made, .stale")) log("snap:fail Window's line is not its fresh behaviour line: " + does("Window")?.textContent);
      if (!does("Shell")?.matches(".made") || does("Shell").textContent !== "1 file changed: run.rs") log("snap:fail Shell's line is not the files' fallback in italics: " + does("Shell")?.textContent);
      if (!does("Core")?.matches(".stale:not(.made)") || does("Core").textContent !== "(earlier) Keeps the read point until Daniel acts") log("snap:fail Core's line is not stale with (earlier): " + does("Core")?.textContent);
      if (getComputedStyle(does("Core")).color === getComputedStyle(does("Window")).color) log("snap:fail Core's stale line is not muted");
      if (getComputedStyle(panelNode.querySelector(".part-dot.new")).fontWeight < 600) log("snap:fail the ◆ does not stand out by weight");
      const showOnMap = panelNode.querySelector(".card-show");
      if (!showOnMap) log("snap:fail no Show on map");
      else if (getComputedStyle(showOnMap).color !== getComputedStyle(document.getElementById("panel-close")).color) log("snap:fail Show on map is brighter than other resting controls");
      if (texts(".since-lead").join() !== "Since you looked · 4") log("snap:fail the timeline's label: " + texts(".since-lead"));
      const surface = getComputedStyle(panelNode.querySelector(".turn-card")).backgroundColor;
      if (surface === "rgba(0, 0, 0, 0)" || [...panelNode.querySelectorAll(".session-card, .since-turn")].some((block) => getComputedStyle(block).backgroundColor !== surface)) log("snap:fail the turn, session and timeline rows do not have their own lighter surfaces");
      if (texts(".since-turns:not(.earlier) .since-n").join() !== "9,5") log("snap:fail the rows with Details closed: " + texts(".since-n"));
      const failed = panelNode.querySelector('.since-turn[data-turn="4"] .since-fail');
      if (failed?.textContent !== "✗ 1 failed" || getComputedStyle(failed).fontWeight < 600) log("snap:fail turn 5's failed check: " + failed?.textContent);
      if (texts(".since-earlier").join().trim() !== "▸ 3 earlier turns") log("snap:fail the earlier turns: " + texts(".since-earlier"));
      // Hover moves nothing: every row's box before and during a hover of a row, then of a part row.
      const boxes = () => [...panelNode.querySelectorAll(".since-turn, .card-part, .session-card, .since-earlier")].map((node) => JSON.stringify(node.getBoundingClientRect())).join();
      const lit = () => [...document.querySelectorAll("#map .plate.turn-lit")].map((p) => p.dataset.id).sort().join();
      const still = boxes();
      const turnRow = panelNode.querySelector('.since-turn[data-turn="4"]');
      await __snapMove(turnRow.querySelector(".since-h"));
      await wait(100);
      if (boxes() !== still) log("snap:fail a row's hover moved a row");
      if (getComputedStyle(turnRow).backgroundColor === "rgba(0, 0, 0, 0)") log("snap:fail the hovered row is not tinted");
      if (lit() !== "core,shell") log("snap:fail the hovered row lights " + JSON.stringify(lit()));
      const shell = [...panelNode.querySelectorAll(".card-part")].find((b) => b.querySelector(".part-name").textContent === "Shell");
      await __snapMove(shell.querySelector(".part-name"));
      await wait(100);
      if (boxes() !== still) log("snap:fail a part row's hover moved a row");
      if (getComputedStyle(shell.querySelector(".part-why")).opacity !== "1") log("snap:fail the hovered part row's why? does not show");
      if (lit() !== "shell") log("snap:fail the hovered part row lights " + JSON.stringify(lit()));
      const tip = document.getElementById(shell.getAttribute("interestfor"));
      if (tip?.dataset.place !== "end") log("snap:fail the part row's hint does not open beside the panel");
      await __snapMove(document.querySelector("#map .map-canvas"));
      await wait(100);`, {
    realPointer: true,
    part_lines: { __by: "id", values: { p1: [
      { part: "window", line: "Draws a session card and a timeline in place of the feed", turn: 7 },
      { part: "core", line: "Keeps the read point until Daniel acts", turn: 3 },
    ] } },
  });

/** Session Details across a live patch, selection and reload, including real Tab from the header into the turn card. */
export const panelDetails = (): Fixture => {
  const session = panelSession({ name: "Session panel", permission_mode: "acceptEdits" });
  return sessionPanel(session, `
      const details = document.getElementById("session-details");
      const issue = () => document.querySelector("#issue a");
      const rows = () => texts(".since-n").join();
      const expanded = () => details.getAttribute("aria-expanded");
      if (sessionStorage.reloaded) {
        if (expanded() !== "true" || !issue()?.checkVisibility() || rows() !== "9,8,5,4") log("snap:fail session Details was not restored on reload");
      } else {
        if (expanded() !== "false" || issue()?.checkVisibility() || rows() !== "9,5") log("snap:fail a fresh session follows the part panel's Details");
        if (!document.getElementById("mode").checkVisibility() || document.getElementById("mode").textContent !== "accept edits") log("snap:fail the closed header lost its permission mode");
        const tabsTo = async (node) => {
          await __snapKey("Tab");
          if (document.activeElement !== node) log("snap:fail Tab reached " + document.activeElement.outerHTML + " instead of " + node.outerHTML);
        };
        document.getElementById("rail-more").focus();
        await tabsTo(details);
        await tabsTo(panelNode.querySelector(".turn-reply"));
        // Read down the blocks, then Tab through the same blocks, allowing each card its own controls.
        const blocks = [".turn-card", ".session-card", ".since-head", ".since-turns"];
        const inOrder = blocks.map((selector) => panelNode.querySelector(selector));
        if (inOrder.some((node, i) => i && (node.getBoundingClientRect().top < inOrder[i - 1].getBoundingClientRect().bottom ||
            !(inOrder[i - 1].compareDocumentPosition(node) & Node.DOCUMENT_POSITION_FOLLOWING)))) log("snap:fail the blocks disagree in visual and document order");
        const visited = [];
        for (let i = 0; i < 30; i++) {
          const block = blocks.find((selector) => document.activeElement.closest(selector));
          if (!block) break;
          if (block !== visited.at(-1)) visited.push(block);
          if (block === ".since-turns") break;
          await __snapKey("Tab");
        }
        if (visited.join() !== blocks.join()) log("snap:fail Tab traversed the blocks in this order: " + visited.join());
        const story = document.getElementById("story");
        story.style.maxHeight = "240px";
        story.scrollTop = 30;
        details.focus({ preventScroll: true });
        details.click();
        if (expanded() !== "true" || rows() !== "9,8,5,4") log("snap:fail opening Details left out turns");
        if (document.activeElement !== details || story.scrollTop !== 30) log("snap:fail opening Details moved focus or scroll");
        await tabsTo(issue());
        await tabsTo(panelNode.querySelector(".turn-reply"));
        const turn = panelNode.querySelector('.since-turn[data-turn="3"] .since-line');
        turn.click();
        details.focus({ preventScroll: true });
        __snapEmit("selected", { session: ${JSON.stringify({ ...session, last_event_at: session.last_event_at + 1 })}, agent: null });
        await wait(100);
        story.scrollTop = 30;
        details.click();
        if (expanded() !== "false" || rows() !== "9,5,4" || turn.getAttribute("aria-expanded") !== "true") log("snap:fail closing Details lost an opened turn");
        if (document.activeElement !== details || story.scrollTop !== 30) log("snap:fail closing Details after the patch moved focus or scroll");
        const updated = ${JSON.stringify({ ...session, turns: session.turns.map((t, i) => i === 7 ? { ...t, checks: [parserCheck] } : t) })};
        __snapEmit("selected", { session: updated, agent: null });
        await wait(100);
        if (rows() !== "9,8,5,4" || !panelNode.querySelector('.since-turn[data-turn="7"] .since-fail')?.checkVisibility()) log("snap:fail a new failed check stayed under Details");
        if (document.activeElement !== details || story.scrollTop !== 30) log("snap:fail the failure redraw moved focus or scroll");
        details.click();
        await press(row("s3"));
        if (expanded() !== "true" || !document.getElementById("state").checkVisibility()) log("snap:fail the next session lost Details");
        sessionStorage.reloaded = "yes";
        location.reload();
        return;
      }`, { realKeys: true, storage: { "map-sheet-details": "true" } });
};

/** An expanded row (#1023): turn 5's detail, once each: what was asked, its files, the failed check, what came back, its subagent and one Ask. */
export const panelExpanded = (): Fixture =>
  sessionPanel(panelSession({ turns: panelTurns().map((t) => (t.checks.length ? { ...t, checks: [{ ...parserCheck, worktree: "/w/plotkeeper/.claude/worktrees/issue-1147-a-long-step", foreign: true }] } : t)) }), `
      const turnRow = panelNode.querySelector('.since-turn[data-turn="4"]');
      turnRow.querySelector(".since-line").click();
      await wait(200);
      const detail = turnRow.querySelector(".since-detail");
      if (!detail) return log("snap:fail the row did not open in place");
      const said = detail.textContent;
      for (const words of ["You asked Fix the failing parser test", "2 files", "core/lib.rs", "shell/run.rs", "✗ cargo test in /w/plotkeeper/.claude/worktrees/issue-1147-a-long-step failed", "Came back 1 background command", "Fix the parser"]) if (!said.includes(words)) log("snap:fail the detail lacks " + JSON.stringify(words));
      if (detail.querySelectorAll(".ask-about").length !== 1) log("snap:fail the detail has " + detail.querySelectorAll(".ask-about").length + " Asks, not one");
      if ((said.match(/Fix the parser/g) ?? []).length !== 1) log("snap:fail the subagent is named twice");
      document.getElementById("session-details").click();
      // The row that has a writer's Headline shows it, and its lines without "Agent says".
      const card = panelNode.querySelector('.since-turn[data-turn="3"]');
      if (card.querySelector(".since-h").textContent !== "Drew the card: its purpose, its state and the parts it touched." || card.querySelector(".since-h.made")) log("snap:fail turn 4's line is not its Headline");
      card.querySelector(".since-line").click();
      await wait(200);
      if (texts('.since-turn[data-turn="3"] .since-said li').join("|") !== "The rows sort by what changed since you looked.|the card stays still on hover.") log("snap:fail turn 4's lines: " + texts('.since-turn[data-turn="3"] .since-said li').join("|"));
      card.querySelector(".since-line").click();
      await wait(100);`);

/** Caught up (#1023): with no turn since the read point the parts stay, "Since you looked · 0" says so, and the earlier turns, opened in place, are grouped. */
export const panelCaughtUp = (): Fixture =>
  sessionPanel(panelSession({ seen_at_selection: 9 }), `
      if (texts(".since-lead").join() !== "Since you looked · 0" || texts(".since-nothing").join() !== "Nothing new since you looked") log("snap:fail the timeline says " + texts(".since-lead") + " " + texts(".since-nothing"));
      if (panelNode.querySelectorAll(".card-part").length !== 3 || panelNode.querySelector(".part-dot.new")) log("snap:fail the part rows with nothing new: " + panelNode.querySelectorAll(".card-part").length);
      if (texts(".since-n").join() !== "9,5") log("snap:fail the latest and failed turns should show when caught up");
      const toggle = panelNode.querySelector(".since-earlier");
      if (toggle?.textContent.trim() !== "▸ 7 earlier turns") return log("snap:fail the earlier turns: " + toggle?.textContent);
      toggle.click();
      await wait(200);
      if (toggle.getAttribute("aria-expanded") !== "true") log("snap:fail the earlier turns did not open");
      if (texts(".since-turns.earlier .since-n").join() !== "9,8,5,4,3,2,1") log("snap:fail the earlier rows: " + texts(".since-turns.earlier .since-n"));`);

// The three pictures share the same ended turn. The last one's summary arrives while Daniel is writing.
const turnCardSession = () => panelSession({
  terminal: { bundle: "dev.herdr.app", program: null, herdr: "t1", app: "Herdr" },
  transcript: { ...panelSession().transcript, responses: ["Drew the card.\n\nThe notes box is its own step, or sits on the bar: which do you want?"] },
});
const cardSummary: TurnSummary = {
  summary: {
    summary: "", headline: "Drew the card; asks whether the notes box is its own step.", quiz: null,
    lines: [{ kind: "open", text: "The docs are not updated" }, { kind: "reported", text: "Agent says: the card stays still on hover." }],
    next: ["Choose where the notes box goes: on the bar, or its own step", "Implement #1052 when you're ready"],
    did: ["Drew the card: its purpose, its state and the parts it touched", "Sorted the rows by what changed since you looked", "Agent says: the hover audit passes"],
    prompts: [{ text: "The bar is fine, go ahead", from: "agent", quote: "q" }, { text: "Make notes its own step", from: "agent", quote: "q" }, { text: "Implement #1052 in a worktree, then open its pull request against main", from: "suggested", quote: "" }],
  },
};
const turnCardRead = `
      const card = panelNode.querySelector(".turn-card");
      if (!card || panelNode.firstElementChild !== card) return log("snap:fail the turn card is not the panel's first block");
      const work = card.querySelector(".turn-card-work");
      const line = work.querySelector("summary");
      const full = card.querySelector("details.fold:not(.turn-card-work)");
      const pills = [...card.querySelectorAll(".turn-pill")];
      const box = card.querySelector("textarea.turn-reply");
      const buttons = [...card.querySelectorAll(".turn-reply-buttons button")];
      const foot = card.querySelector(".turn-reply-foot");`;

export const panelTurnCard = (): Fixture =>
  sessionPanel(turnCardSession(), turnCardRead + `
      if (texts(".turn-card-line").join() !== "Drew the card; asks whether the notes box is its own step.") log("snap:fail the headline");
      if (texts(".turn-card-label").join() !== "You next,Agent did" || texts(".turn-card-next li").length !== 2) log("snap:fail the labels or next items");
      if (line.textContent !== "Agent did 3 things · 1 not done" || work.open || card.querySelector(".turn-card-open").checkVisibility()) log("snap:fail the folded work");
      if (full.querySelector("summary").textContent !== "Full reply" || full.open) log("snap:fail the Full reply fold");
      if (pills.map((p) => getComputedStyle(p).borderTopStyle).join() !== "solid,solid,dashed" || !pills[2].textContent.startsWith("✦")) log("snap:fail the suggested pill looks like an agent pill");
      if (pills.some((p) => p.getBoundingClientRect().height >= 32)) log("snap:fail a pill is more than one line");
      if (box.getBoundingClientRect().height > 44 || foot.checkVisibility()) log("snap:fail the empty, unfocused reply is more than one line");
      const blocks = [card.querySelector(".turn-card-line"), card.querySelector(".turn-card-label"), card.querySelector(".turn-card-next"), work, full, pills[0].parentElement, box];
      if (blocks.some((node, i) => getComputedStyle(node).order !== "0" || (i > 0 && (
          !(blocks[i - 1].compareDocumentPosition(node) & Node.DOCUMENT_POSITION_FOLLOWING) ||
          node.getBoundingClientRect().top < blocks[i - 1].getBoundingClientRect().bottom)))) log("snap:fail the turn card's visual or reading order");
      if (!panelNode.querySelector(".session-card") || !panelNode.querySelector(".since-lead")) log("snap:fail the session card or timeline is missing");`, {
    turn_summary: { __by: "id", values: { pt5: cardSummary } }, contrast: true,
  });

/** The turn card of a turn whose summary request had secrets taken out of it says so under the summary. */
export const panelTurnCardRemoved = (): Fixture =>
  sessionPanel(turnCardSession(), turnCardRead + `
      const removed = card.querySelector(".removed-line");
      if (removed?.textContent !== "2 secrets removed before sending: GitHub token, private key" || !removed.checkVisibility()) log("snap:fail the removed line says " + removed?.textContent);`, {
    turn_summary: { __by: "id", values: { pt5: { ...cardSummary, removed: [{ kind: "GitHub token", count: 1 }, { kind: "private key", count: 1 }] } } }, contrast: true,
  });

export const panelTurnCardOpen = (): Fixture =>
  sessionPanel(turnCardSession(), turnCardRead + `
      const checkOpen = () => {
        const did = [...work.querySelectorAll("li")];
        const undone = work.querySelector(".turn-card-open");
        if (!work.open || did.length !== 3 || did.some((li) => !li.checkVisibility()) ||
            !undone.checkVisibility() || undone.textContent !== "Not done: The docs are not updated") log("snap:fail the work line did not reveal both lists");
      };
      line.scrollIntoView({ block: "nearest" });
      await __snapClick(line);
      checkOpen();
      line.focus();
      await __snapKey("Space");
      if (work.open) log("snap:fail Space did not close the work");
      await __snapKey("Enter");
      checkOpen();
      document.getElementById("session-details").click();
      checkOpen();
      document.getElementById("session-details").click();
      document.getElementById("session-details").focus();
      for (const control of [line, full.querySelector("summary"), ...pills, box, ...buttons]) {
        await __snapKey("Tab");
        if (document.activeElement !== control || !foot.checkVisibility()) log("snap:fail Tab did not reach " + (control.textContent || control.name) + " with the reply controls visible");
      }
      if (buttons.map((b) => b.textContent).join() !== "Copy & Jump,Send in Herdr" ||
          getComputedStyle(buttons[1]).backgroundColor === "rgba(0, 0, 0, 0)") log("snap:fail Send lost its primary emphasis");
      // On a browser that doesn't focus a pressed button, an uncancelled mousedown blurs the box before mouseup.
      box.focus();
      document.addEventListener("mousedown", (e) => {
        if (e.target === buttons[0] && !e.defaultPrevented) { e.preventDefault(); box.blur(); }
      }, { once: true });
      buttons[0].scrollIntoView({ block: "nearest" });
      await __snapClick(buttons[0]);
      if (foot.querySelector('[role="status"]').textContent !== "Nothing to copy: write a reply, or press a pill") log("snap:fail Copy disappeared during its press");
      document.getElementById("session-details").focus();
      if (!foot.checkVisibility()) log("snap:fail the empty reply lost its status after blur");
      box.value = "More";
      box.dispatchEvent(new Event("input", { bubbles: true }));
      box.value = "";
      box.dispatchEvent(new Event("input", { bubbles: true }));
      if (foot.checkVisibility()) log("snap:fail clearing the reply left its controls visible");
      // A press below the card takes the focus from it: the controls fold only after the click, so it lands on what was pressed.
      const pressBelow = async (from, selector) => {
        const below = panelNode.querySelector(selector);
        document.getElementById("story").scrollTop = 0;
        below.scrollIntoView({ block: "nearest" });
        if (!foot.checkVisibility()) log("snap:fail the reply controls are folded with the focus in the card");
        await __snapClick(below);
        if (below.getAttribute("aria-expanded") !== "true") log("snap:fail with " + from + ", the click on " + selector + " was lost");
        if (foot.checkVisibility()) log("snap:fail the reply controls stayed open after a press on " + selector);
      };
      box.focus();
      await pressBelow("the empty reply focused", ".card-purpose");
      const fullLine = full.querySelector("summary");
      fullLine.scrollIntoView({ block: "center" });
      await __snapClick(fullLine);
      fullLine.scrollIntoView({ block: "center" });
      await __snapClick(fullLine);
      await wait(400);
      await pressBelow("Full reply opened and closed", ".card-part");
      await __snapMove(document.querySelector("#map .map-canvas"));`, {
    turn_summary: { __by: "id", values: { pt5: cardSummary } }, realKeys: true, realPointer: true, budget: 12000,
    realTime: "on GitHub's Macs its virtual time can stop in the middle of a press",
  });

export const panelTurnCardFailed = (): Fixture =>
  sessionPanel(turnCardSession(), `
      const field = () => panelNode.querySelector(".turn-reply");
      const box = field();
      if (panelNode.querySelector(".turn-pill")) log("snap:fail the summary arrived before the draft");
      box.focus();
      box.value = "Make notes its own step";
      box.dispatchEvent(new Event("input", { bubbles: true }));
      box.setSelectionRange(5, 10);
      // Daniel reads further down as the summary arrives above: what he reads stays where it is.
      const story = document.getElementById("story");
      story.style.maxHeight = "240px";
      const reading = panelNode.querySelector(".since-head");
      reading.scrollIntoView({ block: "start" });
      await wait(100);
      const readAt = reading.getBoundingClientRect().top;
      for (let i = 0; i < 80 && !panelNode.querySelector(".turn-pill"); i++) await wait(50);
      await wait(100);
      const readNow = reading.getBoundingClientRect().top;
      if (Math.abs(readNow - readAt) > 1) log("snap:fail the arriving summary moved what Daniel reads from " + readAt + " to " + readNow);
      story.style.maxHeight = "";
      if (!panelNode.querySelector(".turn-pill") || field() !== box || document.activeElement !== box ||
          box.value !== "Make notes its own step" || box.selectionStart !== 5 || box.selectionEnd !== 10) log("snap:fail the arriving summary lost the draft, selection or focus");
      const foot = panelNode.querySelector(".turn-reply-foot");
      const status = foot.querySelector('[role="status"]');
      box.blur();
      if (!foot.checkVisibility()) log("snap:fail the draft's controls vanished on blur");
      const send = foot.querySelector(".primary");
      send.scrollIntoView({ block: "nearest" });
      await __snapClick(send);
      document.getElementById("session-details").focus({ preventScroll: true });
      await wait(250);
      if (box.value !== "Make notes its own step" || !status.checkVisibility() ||
          status.textContent !== "Not sent: The agent is busy") log("snap:fail the failed send lost its text or reason after blur");
      await __snapMove(document.querySelector("#map .map-canvas"));`, {
    turn_summary: { __by: "id", values: { pt5: { __delay: 2400, value: cardSummary } } } as never,
    send: { __throw: "The agent is busy" } as never, realPointer: true, budget: 10000,
  });

/**
 * A turn that ended on an error (#1672): its row in the list, the turn card and the turn's row say "Stopped on an error" with the agent's
 * reason, the card and the turn's row in the colour of a failed check. A session whose agent waits for its usage limit says that instead of Running, with no spinner,
 * and shows the agent's words in the plain colour. Both reasons are as long as the real ones.
 */
export const panelTurnError = (): Fixture => {
  const reason = "Individual quota reached. Please upgrade your subscription to increase your limits. Resets in 4h41m2s.";
  const limit = "You've hit your 5-hour limit · resets 12:01pm (Asia/Jerusalem)";
  const ended = (error: string): Turn[] => [...panelTurns().slice(0, -1), { ...(panelTurns().at(-1) as Turn), message: null, error }];
  const waiting = panelSession({ id: "p2", name: "Rename the readers", identity: { issue: null, branch: null, pr: null, worktree: "", name: "Rename the readers" }, state: "running", turns: ended(limit) });
  const waits = { ...waiting, transcript: { ...waiting.transcript, limit_wait: true } };
  const stopped = panelSession({ unseen: true, turns: ended(reason) });
  const sessions = [stopped, waits, ...busySessions().filter((other) => other.id !== "s1")];
  return sessionPanel(stopped, `
      const red = getComputedStyle(document.documentElement).getPropertyValue("--failed").trim();
      const swatch = document.body.appendChild(document.createElement("i"));
      swatch.style.color = red;
      const failed = getComputedStyle(swatch).color;
      swatch.remove();
      const says = (where, node, words, isRed) => {
        if (node?.textContent !== words) log("snap:fail " + where + " reads " + node?.textContent);
        else if ((getComputedStyle(node).color === failed) !== isRed) log("snap:fail " + where + " is " + getComputedStyle(node).color);
      };
      const error = "Stopped on an error · " + ${JSON.stringify(reason)};
      const step = (id) => row(id).querySelector(".row-step");
      says("the list's row", step("p1"), error, false);
      says("the turn card", panelNode.querySelector(".turn-card-line"), error, true);
      says("the turn's row", panelNode.querySelector(".since-turns .since-h > span"), error, true);
      const glyph = row("p2").querySelector(".glyph");
      if (glyph.dataset.glyph !== "ring" || glyph.getAttribute("aria-label") !== "Waiting for the limit to reset") log("snap:fail the waiting row's glyph: " + glyph.outerHTML);
      says("the waiting row", step("p2"), ${JSON.stringify(limit)}, false);
      if (window.innerWidth > 1006) {
        await press(row("p2"));
        await wait(200);
        const waits = document.getElementById("session-panel");
        says("the waiting session's state", waits.querySelector(".card-state"), "Waiting for the limit to reset", false);
        says("the waiting turn's row", waits.querySelector(".since-turns .since-h"), ${JSON.stringify(limit)}, false);
        if (waits.querySelector(".turn-card")) log("snap:fail a waiting session has a turn card");
        await press(row("p1"));
        await wait(200);
      }`, {
    sessions,
    select: { __by: "id", values: Object.fromEntries(sessions.map((one) => [one.id, { session: one, agent: null }])) },
    contrast: true,
  });
};

/** Running (#1023): the live turn on top, its line the Intention, its step and its running subagents under it; the state counts them. */
export const panelRunning = (): Fixture => {
  const turns = panelTurns();
  const last = turns.length;
  const live = panelTurn(0, "Write the snap fixtures", ["ui/map.ts"], { ended_at: null, started_at: Date.now() - 4 * panelMin, id: "live" });
  const runner = (id: string, name: string): Session["agents"][number] => ({ ...subagent(id, name), started_at: Date.now() - 3 * panelMin, turn: last });
  const s = panelSession({
    state: "running",
    turns: [...turns, live],
    agents: [...panelSession().agents, runner("r1r1r1r1", "Render the fixtures"), runner("r2r2r2r2", "Check the hover audit")],
    last_step: { tool: "Bash", detail: "cd /w/plotkeeper && npm run snap -- panelRunning /w/plotkeeper/out.png && npm run snap -- panelNeedsYou /w/plotkeeper/needs-you.png", command: null },
    transcript: { ...panelSession().transcript, intention: "Rendering the panel's fixtures to look at each one." },
  });
  return sessionPanel(s, `
      if (!/^Running · 4m · 2 subagents$/.test(texts(".card-state").join())) log("snap:fail the state reads " + texts(".card-state"));
      const live = panelNode.querySelector(".since-turns .since-turn");
      if (!live?.classList.contains("live")) return log("snap:fail the live turn is not on top");
      if (live.querySelector(".since-h").textContent !== "Rendering the panel's fixtures to look at each one.") log("snap:fail the live line: " + live.querySelector(".since-h").textContent);
      if (!live.querySelector(".since-step")?.textContent.startsWith("Bash · npm run snap")) log("snap:fail the live step: " + live.querySelector(".since-step")?.textContent);
      // #1147: a step longer than the panel is cut with an ellipsis.
      const step = live.querySelector(".since-step");
      if (step.scrollWidth <= step.clientWidth) log("snap:fail the long step is not cut: " + step.scrollWidth + " in " + step.clientWidth);
      const subs = [...live.querySelectorAll(".since-sub .since-sub-name")].map((n) => n.textContent);
      if (subs.join("|") !== "Render the fixtures|Check the hover audit") log("snap:fail the live subagents: " + subs.join("|"));`);
};

/**
 * Needs you (#1023): selected while running, so Context mode is held when the session comes to need Daniel and its round arrives; the card
 * says "Needs you · 2 questions ↑", ↑ named "Go to the questions", and the round waits in the dock. Its press, the dock's row's own act, is
 * `session-panel.test.mjs`'s: the shot keeps the card.
 */
export const panelNeedsYou = (): Fixture => {
  const running = panelSession({ state: "running", turns: panelTurns().map((t, i, all) => (i === all.length - 1 ? { ...t, ended_at: null } : t)) });
  const needs: Session = { ...panelSession(), state: "needs_you", asker: { agent: null, since: Date.now() }, questions: [{ tool_use_id: "q", agent: null, answer: "open", turn: 9, questions: [{ question: "Keep the base per session or per window?", options: [] }] }] };
  const question = { label: "Q1", question: "Keep the base per session or per window?", context: "", title: "Where the base lives", kind: "", dilemma: "", example: "", why: "", added: false, recommendation: null, recommended: null, options: [], terminal: false, dropped: 0 };
  const round: Round = { session_id: "p1", turn: "pt5", status: "open", questions: [question, { ...question, label: "Q2", question: "Show ◆ on the list too?", title: "◆ in the list" }], accept_all: true, answer: null, copied: null, copied_form: null, added_at: Date.now(), joined: false };
  return sessionPanel(running, `
      __snapEmit("sessions", [${JSON.stringify(needs)}]);
      __snapEmit("selected", { session: ${JSON.stringify(needs)}, agent: null });
      // The round's turn ended: the store tells the page, which asks for the rounds again.
      const asked = window.fetch;
      window.fetch = (url, init) => (String(url).endsWith("/api/rounds") ? Promise.resolve({ ok: true, status: 200, json: async () => [${JSON.stringify(round)}] }) : asked(url, init));
      __snapEmit("cards", { brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] });
      await wait(300);
      if (!document.querySelector("#dock .round-row")?.checkVisibility()) log("snap:fail the round does not wait in the dock");
      const line = document.querySelector("#session-panel .card-state");
      if (line?.textContent !== "Needs you · 2 questions ↑") return log("snap:fail the state reads " + line?.textContent);
      const up = line.querySelector(".card-up");
      if (up.getAttribute("aria-label") !== "Go to the questions") log("snap:fail ↑ is named " + up.getAttribute("aria-label"));
      // Details is closed, and the header still says who waits and for what.
      if (document.getElementById("session-details").getAttribute("aria-expanded") !== "false") log("snap:fail Details is open");
      const headed = ["state", "block"].map((id) => document.getElementById(id)).map((node) => (node.checkVisibility() ? node.textContent : "hidden")).join(" | ");
      if (headed !== "Needs you | question") log("snap:fail the closed header says " + headed);`);
};

// The full permission diff wraps inside the dock and only the long preview scrolls.
function permissionEdit(long: boolean): Fixture {
  const s = panelSession({ name: "Update the example configuration", state: "needs_you", turns: [] });
  const oldString = "mode: draft";
  const newString = long
    ? ["mode: ready", "example: " + "x".repeat(300), ...Array.from({ length: 24 }, (_, i) => `option_${i + 1}: true`)].join("\n")
    : "mode: ready\nshow_preview: true";
  const expectedLines = ["-" + oldString, ...newString.split("\n").map((line) => "+" + line)];
  return mapPanel(`
      await press(row("p1"));
      await wait(500);
      const dock = document.getElementById("dock");
      const card = dock.querySelector(".decision");
      const box = card?.querySelector(".permission-diff");
      if (!box?.checkVisibility()) return log("snap:fail the edit preview is missing");
      if (card.querySelector("code")?.textContent !== "/w/plotkeeper/example.yml") log("snap:fail the edit path is missing");
      const lines = [...box.querySelectorAll(".diff-line")].map((line) => line.textContent);
      if (JSON.stringify(lines) !== ${JSON.stringify(JSON.stringify(expectedLines))}) log("snap:fail the preview lost lines");
      if (box.scrollWidth > box.clientWidth + 1) log("snap:fail the preview scrolls sideways");
      if ((box.scrollHeight > box.clientHeight + 1) !== ${long}) log("snap:fail the preview has the wrong vertical scroll");
      const buttons = [...card.querySelectorAll(".answer-buttons button")];
      if (buttons.map((button) => button.textContent).join("/") !== "Allow/Deny") log("snap:fail the edit answers are missing");
      if (${long}) {
        box.scrollTop = box.scrollHeight;
        if (box.scrollTop === 0 || box.lastElementChild.lastElementChild.getBoundingClientRect().bottom > box.getBoundingClientRect().bottom + 1) log("snap:fail the end of the preview cannot be reached");
      }
      for (const button of buttons) {
        const bounds = button.getBoundingClientRect();
        if (!button.checkVisibility() || bounds.top < box.getBoundingClientRect().bottom - 1 || bounds.bottom > Math.min(dock.getBoundingClientRect().bottom, innerHeight) + 1) log("snap:fail " + button.textContent + " is outside the visible dock");
      }
      box.scrollTop = 0;
      log("panel ok");`, {
    sessions: [s],
    select: { __by: "id", values: { p1: { session: s, agent: null } } },
    watch: [{ nonce: "edit", hook_event_name: "PermissionRequest", tool_name: "Edit", agent_id: null, asked_ms: Date.now(),
      tool_input: { file_path: "/w/plotkeeper/example.yml", old_string: oldString, new_string: newString } }],
  });
}

// A call on a file whose contents are not kept: the paths, where to see the rest, and the same two answers.
function permissionNotShown(): Fixture {
  const s = panelSession({ name: "Change the local settings", state: "needs_you", turns: [] });
  return mapPanel(`
      await press(row("p1"));
      await wait(500);
      const card = document.getElementById("dock").querySelector(".decision");
      if (card?.querySelector("code")?.textContent !== "/w/plotkeeper/.env") log("snap:fail the path is missing");
      if (card.querySelector(".not-shown")?.textContent !== "Contents not shown. See your terminal.") log("snap:fail the line is missing");
      if (card.querySelector(".permission-diff") || card.textContent.includes("studio_not_kept")) log("snap:fail the input shows");
      const buttons = [...card.querySelectorAll(".answer-buttons button")];
      if (buttons.map((button) => button.textContent).join("/") !== "Allow/Deny") log("snap:fail the answers are missing");
      log("panel ok");`, {
    sessions: [s],
    select: { __by: "id", values: { p1: { session: s, agent: null } } },
    watch: [{ nonce: "env", hook_event_name: "PermissionRequest", tool_name: "Edit", agent_id: null, asked_ms: Date.now(),
      tool_input: { file_path: "/w/plotkeeper/.env", studio_not_kept: 64 } }],
  });
}

export const permissionEditFixtures = {
  mapPermissionNotShown: () => permissionNotShown(),
  mapPermissionEditShort1280: () => permissionEdit(false),
  mapPermissionEditShort1440: () => permissionEdit(false),
  mapPermissionEditLong1280: () => permissionEdit(true),
  mapPermissionEditLong1440: () => permissionEdit(true),
};

/**
 * `[why?]` open (#1025): a press on Shell's row asks the writer once, with Shell's anchor over the one turn that changed it and the part's
 * question, and opens under the row "Why Shell?", the answer and the part's files; the row's why? reads "close".
 */
export const panelWhy = (): Fixture =>
  sessionPanel(panelSession(), `
      const asked = [];
      const fetched = window.fetch;
      window.fetch = (url, init) => (String(url).endsWith("/api/ask_anchor") && asked.push(JSON.parse(init.body)), fetched(url, init));
      const shell = () => [...panelNode.querySelectorAll(".card-part")].find((b) => b.querySelector(".part-name").textContent === "Shell");
      shell().click();
      await wait(300);
      window.fetch = fetched;
      const sent = asked.map((one) => JSON.stringify([one.anchor, one.question, one.what])).join("|");
      if (sent !== JSON.stringify([{ kind: "part", part: "shell", from: 5, to: 5 }, "Why did the session go into this part?", "Shell"])) log("snap:fail the press asked " + sent);
      if (shell().getAttribute("aria-expanded") !== "true" || shell().querySelector(".part-why").textContent !== "close") log("snap:fail the open row does not say close");
      const box = shell().closest("li").querySelector(".part-files");
      if (!box?.checkVisibility()) return log("snap:fail [why?] did not open under the row");
      if (box.querySelector(".part-why-box .label")?.textContent !== "Why Shell?") log("snap:fail the label: " + box.querySelector(".part-why-box .label")?.textContent);
      if (!box.querySelector(".why-answer")?.textContent.includes("so the worker moved how a check finds its target")) log("snap:fail the answer: " + box.querySelector(".why-answer")?.textContent);
      if ([...box.querySelectorAll(".panel-files li")].map((li) => li.textContent).join() !== "shell/run.rs") log("snap:fail the files: " + texts(".part-files .panel-files li"));
      if (box.querySelector(".why-earlier")) log("snap:fail a fresh answer says it is earlier");`, {
    ask_anchor: { text: "Turn 5's `cargo test` failed in a worktree that had no build of its own, so the worker moved how a check finds its target into the shell's runner.\n\n```\ncargo test --manifest-path /w/plotkeeper/.claude/worktrees/issue-1147-a-long-step/Cargo.toml --package studio-server\n```" },
  });

/** A session's first open (#1019, D2): no read point, so its last 5 turns are Recent, counted in rows as Details folds them, with no ◆: nothing is unseen. */
export const panelFirstOpen = (): Fixture =>
  sessionPanel(panelSession({ seen: 0, seen_at_selection: 0 }), `
      if (panelNode.querySelector(".since-lead")?.textContent !== "Recent · 3") log("snap:fail the first open's lead is " + panelNode.querySelector(".since-lead")?.textContent);
      if (panelNode.querySelector(".part-dot.new")) log("snap:fail ◆ shows on a first open");`);

/** An agent with no turn trees (#1023): the timeline only, with no part rows, ◆, why? or Show on map. */
export const panelNoTrees = (): Fixture => {
  const agy = { ...panelSession().capabilities, agent: "agy", turn_trees: false };
  const turns = panelTurns().map((t) => ({ ...t, files: null }));
  return sessionPanel(panelSession({ capabilities: agy, turns }), `
      if (panelNode.querySelector(".card-parts, .card-part, .part-why, .part-dot, .card-show")) log("snap:fail an agent with no trees shows parts");
      if (texts(".since-lead").join() !== "Since you looked · 4") log("snap:fail the timeline's label: " + texts(".since-lead"));`);
};

// ---- Timeline mode (spec #1085, ticket #1087): ▶ in the session panel shows one turn at a time, the map showing only its moment.

// #1019's session's ledger: turn 4 (index 3) read and edited Core and failed a test; turn 5 (index 4) failed an edit to Core.
export const timelineCalls = (): SessionCall[] => {
  const tree = "/w/plotkeeper/.claude/worktrees/p1";
  const call = (call: string, turn: number, minutes: number, fields: Partial<SessionCall>): SessionCall => ({ call, tool: "Edit", kind: "Edit", file: null, command: null, turn, agent: null, at: Date.now() - minutes * panelMin, duration_ms: 900, failed: false, ...fields });
  return [
    call("c1", 3, 51.5, { tool: "Read", kind: "Other", file: `${tree}/core/lib.rs` }),
    call("c2", 3, 51, { file: `${tree}/core/lib.rs` }),
    call("c3", 3, 50.5, { tool: "Bash", kind: "Command", command: "cargo test -p core", failed: true }),
    call("c4", 4, 41, { file: `${tree}/core/lib.rs`, failed: true }),
  ];
};
export const timelineReply = "I drew the card: its purpose, its state and the parts the session touched.\n\n---\n\nThe rows sort by what changed since you looked, so the newest work leads, and the read point stays where it was until you act.\n\n…\n\nThe card stays still on hover: nothing is inserted, only tinted.\n\nNext I would test a session with no turn trees, and one whose read point is past its turns after a clear.";
// The panel over the map, `s` selected, ▶ pressed; `check` runs once the mode drew, and `before` just before ▶. `where` reads the card's
// "Turn X of N", `marks` the parts marked on the map with their ✓ or ✗.
export const panelTimeline = (s: Session, check: string, extra: Fixture = {}, before = ""): Fixture =>
  sessionPanel(s, `
      ${before}
      const enter = panelNode.querySelector(".since-timeline");
      if (!enter?.checkVisibility()) return log("snap:fail no ▶ timeline");
      enter.click();
      await wait(400);
      const panelNow = () => document.getElementById("session-panel");
      const where = () => panelNow()?.querySelector(".tl-where")?.textContent ?? "";
      const bannerWhere = () => document.querySelector("#map-timeline-banner .tl-banner-where")?.textContent ?? "";
      const key = async (k) => {
        window.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true }));
        await wait(150);
      };
      const marks = () => [...document.querySelectorAll("#map .plate.moment-lit")].map((p) => p.dataset.id + (p.querySelector(".moment-mark")?.textContent ?? "")).sort().join();
      // A step's marks: each marked plate's look, its ✗, and the subagents named on it.
      const looks = () => [...document.querySelectorAll("#map .plate:is(.moment-now, .moment-edited, .moment-read, :has(.moment-agent))")].map((p) => p.dataset.id + " " + (["now", "edited", "read"].find((look) => p.classList.contains("moment-" + look)) ?? "-") + (p.querySelector(".moment-mark")?.textContent === "✗" ? " ✗" : "") + (p.querySelector(".moment-agent") ? " [" + p.querySelector(".moment-agent").textContent.replace("● Running here: ", "") + "]" : "")).sort().join();
      const steps = () => [...panelNow().querySelectorAll(".tl-step")].map((b) => b.querySelector(".tl-step-title").textContent + " | " + (b.querySelector(".tl-step-sub")?.textContent ?? ""));
      const current = () => panelNow().querySelector('.tl-step[aria-current="step"] .tl-step-title')?.textContent ?? null;
      ${check}
      // The focus leaves the mode's controls, whose hints would reach the bare map the shared check tests.
      document.activeElement?.blur();
      await wait(200);`, { session_calls: timelineCalls(), turn_reply: timelineReply, budget: 9000, ...extra });

// Timeline mode over the free map (#1566): the banner has a row of its own above it, over nothing, and what shows only for now goes: the agents,
// the not placed line and the legend's "?".
export const panelTimelineNoMap = (): Fixture => {
  const at = (path: string): Partial<Session> => ({ last_touch: { path: `/w/plotkeeper/${path}`, changed: false, at: Date.now() } });
  const shown = `[...document.querySelectorAll("#map .plate .avatar:not(.leaving), #map-not-placed .not-placed-line, #map-legend-button")].filter((one) => one.checkVisibility()).map((one) => (one.matches(".avatar") ? "avatar" : one.id || one.classList[0])).sort().join()`;
  return panelTimeline(panelSession(), `
    const [canvas, bar] = [document.querySelector("#map .map-scan > .map-canvas"), document.getElementById("map-timeline-banner")];
    if (!canvas?.querySelector(".plate") || !bar.checkVisibility()) return log("snap:fail the Timeline bar or the free map is missing");
    if (bar.getBoundingClientRect().bottom > canvas.getBoundingClientRect().top) log("snap:fail the Timeline bar covers the free map");
    if (${shown}) log("snap:fail Timeline mode over the free map shows " + ${shown});`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_place: { "src/app/main.ts": ["app"], "README.md": [] },
    sessions: [panelSession(), session("f1", "Smoother laser trail", "running", at("src/app/main.ts")), session("f2", "Which Ruby?", "needs_you", at("README.md"))],
  }, `if (${shown} !== "avatar,map-legend-button,not-placed-line") log("snap:fail before Timeline mode the free map shows " + ${shown});`);
};

/**
 * ▶ enters at the first unseen turn, turn 4 of 9: the panel shows its card alone, "Turn 4 of 9 · time · ✗ 1 failed", the writer's
 * headline and lines, what Daniel asked, and the agent's reply cut to 4 lines; turn 3 above it and turn 5 below. The banner says where
 * he is, the strip lays the turns and the subagent out along the map's foot, and the map shows only the moment: Core and Window marked
 * ✓, with no other session's badge, no fog, no law marks, no staleness band (Core's is 3 weeks), no tray and no legend. The focus is on the card.
 */
export const panelTimelineEnter = (): Fixture =>
  panelTimeline(panelSession({ seen: 3, seen_at_selection: 3 }), `
      if (document.getElementById("session-details").checkVisibility() || !document.getElementById("state").checkVisibility()) log("snap:fail Timeline mode lost its regular header");
      if (!where().startsWith("Turn 4 of 9 · ") || !where().endsWith(" · ✗ 1 failed")) log("snap:fail the card says " + where());
      if (panelNow().querySelector(".tl-title")?.textContent !== "Drew the card: its purpose, its state and the parts it touched.") log("snap:fail the title: " + panelNow().querySelector(".tl-title")?.textContent);
      if ([...panelNow().querySelectorAll(".tl-body li")].map((li) => li.textContent).join("|") !== "The rows sort by what changed since you looked.|the card stays still on hover.") log("snap:fail the writer's lines: " + [...panelNow().querySelectorAll(".tl-body li")].map((li) => li.textContent).join("|"));
      if (panelNow().querySelector(".tl-you")?.textContent !== "Draw the card") log("snap:fail You: " + panelNow().querySelector(".tl-you")?.textContent);
      if (panelNow().querySelector(".since-turns, .session-card, .turn-card")) log("snap:fail the panel shows more than the turn");
      const near = (side) => panelNow().querySelector(".tl-near." + side)?.textContent;
      if (near("prev") !== "↑3Move the read point to the page" || near("next") !== "↓5Fix the failing parser test") log("snap:fail the neighbour rows: " + near("prev") + " / " + near("next"));
      if (!document.getElementById("map-timeline-banner")?.checkVisibility() || bannerWhere() !== "Turn 4 of 9") log("snap:fail the banner says " + bannerWhere());
      const strip = document.getElementById("map-timeline");
      if (!strip?.checkVisibility()) log("snap:fail no strip");
      if ([...strip.querySelectorAll(".tl-lane-name")].map((n) => n.textContent).join() !== "Agent,Fix the parser") log("snap:fail the strip's lanes");
      if (strip.querySelector('.tl-seg[aria-current="step"]')?.dataset.turn !== "3") log("snap:fail the strip's current turn");
      if (marks() !== "core✓,window✓") log("snap:fail the turn's marks: " + marks());
      if (document.querySelector("#map .avatar:not(.leaving)")) log("snap:fail another session shows");
      if (document.querySelector("#map .plate[class*=fog-]")) log("snap:fail fog shows");
      if (document.querySelector("#map .plate .law-mark")) log("snap:fail law marks show");
      if (document.querySelector("#map .plate.stale, #map .plate-stale")) log("snap:fail a staleness band shows");
      if (document.getElementById("map-tray").childElementCount) log("snap:fail the tray shows");
      if (document.getElementById("map-legend-button").checkVisibility()) log("snap:fail the legend shows");
      if (!document.activeElement?.matches(".tl-card")) log("snap:fail the focus is not on the card");`, { map_state: mapState({ fog: { understanding: "thin" }, stale: { core: 1 }, ready: readyBrief }) });

/**
 * ← → walk a turn, its steps, the next turn (#1088). Turn 4's "What it did" lists its two steps, "2 steps · 3 calls": Core (read 1,
 * edited 1) and the failed command. → lights Core solid; → again goes to the failed command, with Core dashed as edited before it; → goes
 * on to turn 5, whose failed edit marks Core ✗; ← comes back to turn 4's last step, and ← ← to the turn itself. The banner says the step.
 */
export const panelTimelineKeys = (): Fixture =>
  panelTimeline(panelSession({ seen: 3, seen_at_selection: 3 }), `
      for (let i = 0; i < 20 && !steps().length; i++) await wait(50);
      if (panelNow().querySelector(".tl-did-head")?.textContent !== "What it did 2 steps · 3 calls") log("snap:fail What it did says " + panelNow().querySelector(".tl-did-head")?.textContent);
      if (steps().join("/") !== "Core | read 1, edited 1 · core/lib.rs/Command ✗ failed | cargo test -p core") log("snap:fail turn 4's steps: " + steps().join("/"));
      if (current() !== null || looks()) log("snap:fail a step is current at the turn: " + current() + " " + looks());
      await key("ArrowRight");
      if (bannerWhere() !== "Turn 4 of 9 · step 1 of 2" || current() !== "Core") log("snap:fail → goes to " + bannerWhere() + " " + current());
      if (looks() !== "core now" || marks()) log("snap:fail step 1's marks: " + looks() + " / " + marks());
      await key("ArrowRight");
      if (bannerWhere() !== "Turn 4 of 9 · step 2 of 2" || current() !== "Command ✗ failed") log("snap:fail → → goes to " + bannerWhere() + " " + current());
      if (looks() !== "core edited") log("snap:fail step 2's marks: " + looks());
      await key("ArrowRight");
      if (!where().startsWith("Turn 5 of 9 · ") || bannerWhere() !== "Turn 5 of 9") log("snap:fail → past the last step goes to " + where() + " / " + bannerWhere());
      if (marks() !== "core✗" || looks()) log("snap:fail turn 5's marks: " + marks() + " / " + looks());
      if (document.querySelector('#map-timeline .tl-seg[aria-current="step"]')?.dataset.turn !== "4") log("snap:fail the strip's current turn");
      await key("ArrowLeft");
      if (bannerWhere() !== "Turn 4 of 9 · step 2 of 2") log("snap:fail ← from turn 5 goes to " + bannerWhere());
      await key("ArrowLeft");
      await key("ArrowLeft");
      if (bannerWhere() !== "Turn 4 of 9" || current() !== null || marks() !== "core✓,window✓") log("snap:fail ← ← goes to " + bannerWhere() + " " + current() + " " + marks());`);

// A failed step's output: turn 4's failed test kept 5 lines; turn 5's failed edit's day was pruned.
const testOutput = "running 12 tests\ntest parse::ok ... ok\ntest parse::nested ... FAILED\n\nfailures: parse::nested\ntest result: FAILED. 11 passed; 1 failed";
const keptOutput = { __by: "call", values: { c3: { exit_code: 101, tail: testOutput }, c4: { exit_code: null, tail: "" } } };

/**
 * A failed step (#1088): turn 4's failed command, its step lit, shows the output's last 2 lines and "Kept output · 5 lines", whose press
 * shows all 5; the fold stays open through a redraw (the step's calls listed and folded). Turn 5's failed edit, whose day was pruned, says
 * "Output no longer kept", and its part is solid with ✗.
 */
export const panelTimelineFailedStep = (): Fixture =>
  panelTimeline(panelSession({ seen: 3, seen_at_selection: 3 }), `${foldHarness}
      for (let i = 0; i < 20 && !steps().length; i++) await wait(50);
      await key("ArrowRight");
      if (panelNow().querySelector(".tl-out")) log("snap:fail a step that did not fail shows output");
      await key("ArrowRight");
      const out = () => panelNow().querySelector(".tl-step-item.on .tl-out");
      for (let i = 0; i < 20 && !out()?.querySelector(".tl-out-tail"); i++) await wait(50);
      if (out()?.querySelector(".tl-out-tail")?.textContent !== "failures: parse::nested\\ntest result: FAILED. 11 passed; 1 failed") log("snap:fail the last 2 lines: " + out()?.textContent);
      const fold = () => out()?.querySelector(".tl-out-full");
      if (fold()?.querySelector("summary")?.textContent !== "Kept output · 5 lines" || fold().open) log("snap:fail the kept output's fold: " + fold()?.textContent);
      fold().querySelector("summary").click();
      await wait(150);
      if (!fold()?.open || fold().querySelector(".tl-out-all")?.textContent.split("\\n").length !== 5) log("snap:fail the kept output did not open whole");
      // A redraw: the step's calls listed, then folded; the output's fold stays open.
      panelNow().querySelector('.tl-step[aria-current="step"]').click();
      await wait(150);
      panelNow().querySelector('.tl-step[aria-current="step"]').click();
      await wait(150);
      if (!fold()?.open) log("snap:fail the kept output folded on a redraw");
      await foldHolds("the kept output", fold, () => { for (let i = 0; i < 2; i++) panelNow().querySelector('.tl-step[aria-current="step"]').click(); });
      // The steps and the fold keep their own keys, which their hints and the patch go by, never a bare part id or call.
      const keys = [...panelNow().querySelectorAll(".tl-step, .tl-out-full")].map((node) => node.dataset.key);
      if (keys.some((key) => !/^tl-(step|out-full) /.test(key))) log("snap:fail a step or fold lost its key: " + keys.join("|"));
      checkAll("with a failed step's output open");
      await key("ArrowRight");
      await key("ArrowRight");
      if (bannerWhere() !== "Turn 5 of 9 · step 1 of 1" || current() !== "Core ✗ failed") log("snap:fail turn 5's step: " + bannerWhere() + " " + current());
      for (let i = 0; i < 20 && out()?.textContent === "Reading its output…"; i++) await wait(50);
      if (out()?.textContent !== "Output no longer kept") log("snap:fail a pruned output says " + out()?.textContent);
      if (looks() !== "core now ✗") log("snap:fail the failed step's marks: " + looks());`, { check_output: keptOutput });

/**
 * A step pressed open (#1088): a press on another step goes to it; a press on the current one lists its calls (Read and Edited
 * core/lib.rs) and says so, and they stay listed when ← → leave the step and come back; a press again folds them.
 */
export const panelTimelineOpenStep = (): Fixture =>
  panelTimeline(panelSession({ seen: 3, seen_at_selection: 3 }), `
      for (let i = 0; i < 20 && !steps().length; i++) await wait(50);
      const core = () => panelNow().querySelectorAll(".tl-step")[0];
      const calls = () => [...panelNow().querySelectorAll(".tl-step-item:first-child .tl-call")].map((row) => row.textContent).join("/");
      core().click();
      await wait(150);
      if (current() !== "Core" || core().getAttribute("aria-expanded") !== "false" || calls()) log("snap:fail a press on another step did not just go to it: " + current() + " " + calls());
      if (bannerWhere() !== "Turn 4 of 9 · step 1 of 2") log("snap:fail the banner says " + bannerWhere());
      core().click();
      await wait(150);
      if (core().getAttribute("aria-expanded") !== "true" || calls() !== "Readcore/lib.rs/Editedcore/lib.rs") log("snap:fail the step did not open: " + calls());
      checkAll("with a step open");
      await key("ArrowRight");
      await key("ArrowLeft");
      if (calls() !== "Readcore/lib.rs/Editedcore/lib.rs") log("snap:fail the opened step folded on a redraw: " + calls());
      core().click();
      await wait(150);
      if (core().getAttribute("aria-expanded") !== "false" || calls()) log("snap:fail the step did not fold: " + calls());`);

/**
 * A subagent running at a step (#1088): Worker, spawned by turn 4, read the map's window file before the turn's own calls, so its read is
 * the turn's first step, Window. At Core's step, Worker still runs: Window is faint as read before, and named Worker on the map. Window's
 * step, opened, names Worker beside its call.
 */
export const panelTimelineRunningAgent = (): Fixture => {
  const worker = { ...subagent("w9", "Worker"), started_at: Date.now() - 52 * panelMin, ended_at: Date.now() - 49 * panelMin, status: "completed", turn: 3 };
  const calls = [...timelineCalls(), { call: "w1", tool: "Read", kind: "Other" as const, file: "/w/plotkeeper/.claude/worktrees/p1/ui/map.ts", command: null, turn: 3, agent: "w9", at: Date.now() - 51.8 * panelMin, duration_ms: 400, failed: false }];
  return panelTimeline(panelSession({ agents: [worker], seen: 3, seen_at_selection: 3 }), `
      for (let i = 0; i < 20 && !steps().length; i++) await wait(50);
      if (steps().map((step) => step.split(" | ")[0]).join() !== "Window,Core,Command ✗ failed") log("snap:fail the steps: " + steps());
      await key("ArrowRight");
      await key("ArrowRight");
      if (current() !== "Core") log("snap:fail at " + current());
      if (looks() !== "core now,window read [Worker]") log("snap:fail the step's marks: " + looks());
      checkAll("with a subagent running");
      // Window's step, opened, says whose call it was.
      for (const _ of [0, 1]) {
        panelNow().querySelectorAll(".tl-step")[0].click();
        await wait(150);
      }
      if ([...panelNow().querySelectorAll(".tl-call-agent")].map((n) => n.textContent).join() !== "Worker") log("snap:fail the call's subagent: " + [...panelNow().querySelectorAll(".tl-call")].map((n) => n.textContent));`, { session_calls: calls });
};

// A fetch in front of the stub that answers `answer(command, args)` when it gives a reply other than undefined, throws its { fail }, and
// passes the rest to the stub.
const answering = `
      const fetched = window.fetch;
      window.fetch = async (url, init) => {
        const command = /\\/api\\/(\\w+)$/.exec(String(url))?.[1];
        const got = answer(command, init?.body ? JSON.parse(init.body) : undefined);
        if (got === undefined) return fetched(url, init);
        if (got?.fail) return { ok: false, status: 500, json: async () => got.fail };
        return { ok: true, status: 200, json: async () => got };
      };`;

/**
 * A live session (spec #1085, story 37): its last turn runs. The mode opens there, at Core's step, the turn's one read so far. Its ledger
 * grows as the session goes on (a subagent read Window before it, and Core was edited): a later update of the session reads the ledger
 * again, Window's step comes first once Window's slow placement lands, and the mode stays at Core's throughout. While the turn runs its reply is empty; once a new turn starts, the turn
 * that ended shows the reply it now has.
 */
export const panelTimelineLive = (): Fixture => {
  const turns = panelTurns().map((t, i) => (i === 8 ? { ...t, ended_at: null } : t));
  const live = panelSession({ state: "running", turns, seen: 8, seen_at_selection: 8 });
  const tree = "/w/plotkeeper/.claude/worktrees/p1";
  const at = (minutes: number) => Date.now() - minutes * panelMin;
  const read = { call: "l1", tool: "Read", kind: "Other" as const, file: `${tree}/core/lib.rs`, command: null, turn: 8, agent: null, at: at(4), duration_ms: 300, failed: false };
  const more = [read, { ...read, call: "l0", file: `${tree}/ui/timeline.ts`, agent: "w9", at: at(5) }, { ...read, call: "l2", tool: "Edit", kind: "Edit" as const, at: at(3) }];
  const next = { ...live, turns: [...turns.map((t, i) => (i === 8 ? { ...t, ended_at: at(2) } : t)), { ...turns[8], id: "pt1", prompt: "Now the docs", started_at: at(1), ended_at: null }] };
  return panelTimeline(live, `
      const reply = () => panelNow().querySelector(".tl-said-text")?.textContent ?? "";
      for (let i = 0; i < 20 && !steps().length; i++) await wait(50);
      if (!where().startsWith("Turn 9 of 9 · ") || steps().join("/") !== "Core | read 1 · core/lib.rs") return log("snap:fail the live turn: " + where() + " " + steps());
      if (reply()) log("snap:fail a running turn shows a reply: " + reply());
      await key("ArrowRight");
      if (current() !== "Core") log("snap:fail → went to " + current());
      ledger = ${JSON.stringify(more)};
      await wait(3100);
      // The subagent's new path's placement is slow: until it lands, the step stays where it was.
      slowPlace = true;
      __snapEmit("selected", { session: ${JSON.stringify(live)}, agent: null });
      await wait(150);
      if (current() !== "Core") log("snap:fail the step went while the placement came: " + current() + " " + steps().join("/"));
      for (let i = 0; i < 30 && !steps()[0]?.startsWith("Window"); i++) await wait(50);
      if (steps().join("/") !== "Window | read 1 · ui/timeline.ts/Core | read 1, edited 1 · core/lib.rs") log("snap:fail the ledger was not read again: " + steps().join("/"));
      if (current() !== "Core" || bannerWhere() !== "Turn 9 of 9 · step 2 of 2") log("snap:fail the step became another: " + current() + " / " + bannerWhere());
      said = "Fixed the parser test.";
      __snapEmit("selected", { session: ${JSON.stringify(next)}, agent: null });
      for (let i = 0; i < 20 && !reply(); i++) await wait(50);
      if (!where().startsWith("Turn 9 of 10 · ")) log("snap:fail a new turn moved the mode to " + where());
      if (reply() !== "Fixed the parser test.") log("snap:fail the ended turn's reply: " + JSON.stringify(reply()));`, { budget: 15000 }, `
      let ledger = ${JSON.stringify([read])};
      let said = "";
      let slowPlace = false;
      const stubbed = window.fetch;
      window.fetch = async (url, init) => {
        if (!slowPlace || !String(url).endsWith("/api/map_place")) return stubbed(url, init);
        await wait(500);
        const placed = await (await stubbed(url, init)).json();
        return { ok: true, status: 200, json: async () => ({ ...placed, "ui/timeline.ts": ["window"] }) };
      };
      const answer = (command, args) => (command === "session_calls" ? ledger : command === "turn_reply" && args?.index === 8 ? said : undefined);
      ${answering}`);
};

/**
 * An ask that failed is asked again, not taken for an answer (#1085's review): the placement's first ask fails, and a later draw asks again,
 * so turn 4's Core calls land on Core; its failed command's output fails once too, and says it could not be read (not "no longer kept"),
 * until a press a few seconds later reads it.
 */
export const panelTimelineRetry = (): Fixture =>
  panelTimeline(panelSession({ seen: 3, seen_at_selection: 3 }), `
      for (let i = 0; i < 20 && !steps().length; i++) await wait(50);
      if (placeFails > 0) log("snap:fail the placement was never asked");
      await key("ArrowRight");
      for (let i = 0; i < 20 && steps()[0]?.startsWith("Files"); i++) await wait(50);
      if (steps().join("/") !== "Core | read 1, edited 1 · core/lib.rs/Command ✗ failed | cargo test -p core") log("snap:fail the placement was not asked again: " + steps().join("/"));
      while (current() !== "Command ✗ failed" && bannerWhere().startsWith("Turn 4")) await key("ArrowRight");
      const out = () => panelNow().querySelector(".tl-step-item.on .tl-out");
      for (let i = 0; i < 20 && out()?.textContent === "Reading its output…"; i++) await wait(50);
      if (out()?.textContent !== "Could not read its output") log("snap:fail a failed read of the output says " + out()?.textContent);
      await wait(3100);
      panelNow().querySelector('.tl-step[aria-current="step"]').click();
      for (let i = 0; i < 20 && !out()?.querySelector(".tl-out-tail"); i++) await wait(50);
      if (out()?.querySelector(".tl-out-tail")?.textContent !== "failures: parse::nested\\ntest result: FAILED. 11 passed; 1 failed") log("snap:fail the output was not read again: " + out()?.textContent);
      // Back to Core's step, whose output fold's hover the shared check does not cover.
      await key("ArrowLeft");`, { check_output: keptOutput, budget: 15000 }, `
      let placeFails = 1;
      let outputFails = 1;
      const answer = (command) => (command === "map_place" && placeFails-- > 0 ? { fail: "no map" } : command === "check_output" && outputFails-- > 0 ? { fail: "no events" } : undefined);
      ${answering}`);

/** A neighbour row's press goes to its turn, and so does a turn on the strip: at the last turn the row below says so and does nothing. */
export const panelTimelineNeighbour = (): Fixture =>
  panelTimeline(panelSession({ seen: 3, seen_at_selection: 3 }), `
      panelNow().querySelector(".tl-near.next").click();
      await wait(150);
      if (!where().startsWith("Turn 5 of 9 · ")) log("snap:fail ↓ went to " + where());
      panelNow().querySelector(".tl-near.prev").click();
      await wait(150);
      panelNow().querySelector(".tl-near.prev").click();
      await wait(150);
      if (!where().startsWith("Turn 3 of 9 · ")) log("snap:fail ↑ ↑ went to " + where());
      document.querySelector('#map-timeline .tl-seg[data-turn="8"]').click();
      await wait(150);
      if (!where().startsWith("Turn 9 of 9 · ")) log("snap:fail the strip's last turn went to " + where());
      const next = panelNow().querySelector(".tl-near.next");
      if (next?.getAttribute("aria-disabled") !== "true" || next.textContent !== "Latest turn") log("snap:fail the row after the last turn: " + next?.textContent);
      next.click();
      await wait(150);
      if (!where().startsWith("Turn 9 of 9 · ")) log("snap:fail the last row moved to " + where());`);

/**
 * Esc leaves the mode and the map comes back as it was: Engine, opened by Daniel, stays open throughout; fog, law marks, Core's staleness band, the tray, the other
 * agents and the legend return; the panel shows its card and rows again with the focus on ▶. ▶ again, at the same turn, pans
 * the map to the turn's parts, as the first entry did, and a firm wheel push inside the card's scroll stays on the turn.
 */
export const panelTimelineEsc = (): Fixture => {
  const base = mapState();
  return panelTimeline(panelSession({ seen: 3, seen_at_selection: 3 }), `
      const open = () => Boolean(document.querySelector('#map .zone-frame[data-id="engine"]'));
      if (!open()) log("snap:fail Engine closed in the mode");
      await __snapKey("Escape");
      await wait(300);
      if (!open()) log("snap:fail Engine closed after the mode");
      if (document.getElementById("map-timeline-banner")?.checkVisibility() || document.getElementById("map-timeline")?.checkVisibility()) log("snap:fail the banner or the strip stayed");
      if (marks()) log("snap:fail marks stayed: " + marks());
      if (!panelNow()?.querySelector(".since-turns") || panelNow().querySelector(".tl-card")) log("snap:fail the panel did not come back");
      if (!document.activeElement?.matches(".since-timeline")) log("snap:fail the focus is not on ▶");
      if (!document.querySelector("#map .plate[class*=fog-]")) log("snap:fail the fog did not come back");
      if (!document.querySelector("#map .plate .law-mark")) log("snap:fail the law marks did not come back");
      if (!document.querySelector('#map .plate.stale[data-id="core"] .plate-stale')) log("snap:fail Core's staleness band did not come back");
      if (!document.getElementById("map-tray").childElementCount) log("snap:fail the tray did not come back");
      if (!document.querySelector("#map .avatar:not(.leaving)")) log("snap:fail the sessions did not come back");
      if (!document.getElementById("map-legend-button").checkVisibility()) log("snap:fail the legend did not come back");
      if (!document.getElementById("map-panel").checkVisibility()) log("snap:fail Esc closed the panel too");
      // ▶ again, at the same turn, with the map panned away from the turn's parts: the map pans to them again. (The panel's return to its
      // top is settle's, in a frame callback, which this headless page does not run reliably.)
      const body = document.getElementById("panel-body");
      const story = () => panelNow().closest("#story");
      const canvas = document.querySelector("#map .map-canvas");
      const box = canvas.getBoundingClientRect();
      const core = () => document.querySelector('#map .plate[data-id="core"]')?.getBoundingClientRect();
      const panelRight = document.getElementById("map-panel").getBoundingClientRect().right;
      const inView = () => core().right > panelRight && core().left < box.right;
      // Pan Core behind the panel. Holding the zoom fixed keeps the turn's two Parts narrow enough to reveal together.
      const x = box.right - 8, y = box.top + 8;
      if (!document.elementFromPoint(x, y)?.matches(".map-world, .map-canvas")) return log("snap:fail no empty background at the canvas corner");
      await __snapDrag({ getBoundingClientRect: () => ({ left: x, top: y, width: 0, height: 0 }) }, panelRight - core().right - 32, 0);
      if (inView()) return log("snap:fail the drag left Core in view, so the return pan is not tested");
      panelNow().querySelector(".since-timeline").click();
      await wait(400);
      if (!panelNow()?.querySelector(".tl-card")) return log("snap:fail ▶ did not enter again");
      if (!inView()) log("snap:fail the map did not pan to the turn's parts again: Core at " + core().left + "-" + core().right);
      // A firm wheel push while the card is scrolled partway, in a short window's panel, stays on the turn: only a push past the panel's
      // edge moves one.
      body.style.maxBlockSize = "180px";
      story().scrollTop = 40;
      if (story().scrollTop !== 40) log("snap:fail the card does not scroll, so the wheel inside it is not tested");
      for (let i = 0; i < 6; i++) panelNow().querySelector(".tl-card").dispatchEvent(new WheelEvent("wheel", { deltaY: 100, bubbles: true }));
      await wait(200);
      if (!where().startsWith("Turn 4 of 9 · ")) log("snap:fail a wheel push inside the scroll moved to " + where());
      body.style.maxBlockSize = "";
      await __snapKey("Escape");
      await wait(300);`, {
    map_state: mapState({ source: zonesFile(), fog: { hook: "thin" }, stale: { core: 1 }, user: { ...base.user, open: ["engine"] }, ready: readyBrief }),
    realKeys: true, realPointer: true,
  });
};

/** An agent with no ledger and no turn trees gets its turns only: the card and the strip, with no failure count and no marks. */
export const panelTimelineNoLedger = (): Fixture => {
  const agy = { ...panelSession().capabilities, agent: "agy", turn_trees: false };
  const turns = panelTurns().map((t) => ({ ...t, files: null }));
  return panelTimeline(panelSession({ capabilities: agy, turns, seen: 3, seen_at_selection: 3 }), `
      if (!where().startsWith("Turn 4 of 9 · ") || where().includes("failed")) log("snap:fail the card says " + where());
      if (!document.getElementById("map-timeline")?.querySelector(".tl-seg")) log("snap:fail no turns on the strip");
      if (marks()) log("snap:fail marks with no ledger: " + marks());`, { session_calls: [] });
};

/** A session with 30 subagents: the strip has the agent's lane and the last 5 subagents', then "+25 more". */
export const panelTimelineSubagents = (): Fixture => {
  const agents = Array.from({ length: 30 }, (_, i) => ({ ...subagent(`w${i}`, `Worker ${i + 1}`), started_at: Date.now() - (60 - i) * panelMin, ended_at: Date.now() - (58 - i) * panelMin, status: "completed", turn: 3 }));
  return panelTimeline(panelSession({ agents, seen: 3, seen_at_selection: 3 }), `
      const strip = document.getElementById("map-timeline");
      const names = [...strip.querySelectorAll(".tl-lane-name")].map((n) => n.textContent).join();
      if (names !== "Agent,Worker 26,Worker 27,Worker 28,Worker 29,Worker 30") log("snap:fail the lanes: " + names);
      if (strip.querySelector(".tl-more-lanes")?.textContent !== "+25 more") log("snap:fail the rest: " + strip.querySelector(".tl-more-lanes")?.textContent);`);
};

/** The agent's reply, cleaned of its rule and its lone ellipsis, cut to 4 lines with Read all; Read all shows it whole, then Show less. */
export const panelTimelineReadAll = (): Fixture =>
  panelTimeline(panelSession({ seen: 3, seen_at_selection: 3 }), `
      const said = () => panelNow().querySelector(".tl-said-text");
      const more = () => panelNow().querySelector(".tl-more");
      // Chrome can advance virtual timers before the frame that measures overflow. Hover the reply to drive a real input frame.
      for (let i = 0; i < 20 && !more(); i++) await __snapMove(said() ?? panelNow());
      if (!said() || said().textContent.includes("---") || [...said().querySelectorAll("p")].some((p) => p.textContent.trim() === "…")) log("snap:fail the reply is not clean: " + said()?.textContent);
      if (!more()?.checkVisibility() || more().textContent !== "Read all") return log("snap:fail no Read all");
      if (said().scrollHeight <= said().clientHeight) log("snap:fail the reply is not cut");
      const lines = said().clientHeight / parseFloat(getComputedStyle(said().querySelector("p")).lineHeight);
      if (Math.round(lines) !== 4) log("snap:fail the reply shows " + lines + " lines");
      more().click();
      await wait(300);
      if (more()?.textContent !== "Show less" || more().getAttribute("aria-expanded") !== "true") log("snap:fail Read all did not open: " + more()?.textContent);
      if (said().scrollHeight > said().clientHeight + 1) log("snap:fail the reply is still cut");`, { realPointer: true });
