// The Map view's agents (#1561): the badges on the parts sessions work on, their list, and the spotlit session's chips. `agentFixtures` at
// the foot is what `fixtures.ts` spreads, so a new fixture is added there.

import type { Session } from "../../ui/types.ts";
import type { Fixture } from "./base.ts";
import { busyPlace, busySessions, mapFile, mapOpened, mapState, session, subagent } from "./fixtures-shared.ts";

export const mapBusy = (): Fixture => {
    const sessions = busySessions();
    const f = mapOpened(`
      const badge = (id) => document.querySelector("#map .plate[data-id=" + id + "] .session-badge");
      await wait(400);
      const counts = [...document.querySelectorAll("#map .plate .session-badge")].map((b) => b.closest(".plate").dataset.id + ":" + b.textContent).sort().join();
      // #311 stands on Core, where its last change is, its Worker on Shell; Ship PR 286 needs you on Hook.
      if (counts !== "core:1,hook:1,shell:1") log("snap:fail the badges: " + counts);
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
 * A session's background subagents at work (spec #999, ticket #1000): an orchestrator at Your turn, already seen, whose turn spawned two Workers
 * on Core and a Helper that reads in Window. All still run, so Core and Window carry a badge in normal colours, and Core's open list holds the
 * orchestrator with its two Workers under it, each reading "Read this subagent's log", and Window's the Helper alone. The shot ends with Core's
 * list open.
 */
const mapNowSubagents = (): Fixture => {
  const at = (path: string, agent: string) => ({ root: "/w/plotkeeper", path, from: null, added: 3, removed: 1, agent });
  const spawning = { started_at: Date.now() - 600e3, ended_at: Date.now() - 300e3, prompt: "", id: null, message: null, checks: [], listed: [], files: { files: [at("core/lib.rs", "w1"), at("core/lib.rs", "w2")], merged: 0 } };
  const on = (path: string, changed: boolean) => ({ turn: 0, last_touch: { path: `/w/plotkeeper/${path}`, changed, at: Date.now() - 60e3 } });
  const worker = { ...subagent("w1", "Map chips"), ...on("core/lib.rs", true) };
  const second = { ...subagent("w2", "Count chips"), ...on("core/lib.rs", true) };
  const helper = { ...subagent("h1", "Read the log"), kind: "helper" as const, ...on("ui/map.ts", false) };
  const sessions = [session("s1", "#999 · Subagents on the map", "your_turn", { turns: [spawning], agents: [worker, second, helper] })];
  const f = mapOpened(`
      const badge = (id) => document.querySelector("#map .plate[data-id=" + id + "] .session-badge");
      const list = document.getElementById("map-badge-list");
      await wait(400);
      const counts = [...document.querySelectorAll("#map .plate .session-badge")].map((b) => b.closest(".plate").dataset.id + ":" + b.textContent).sort().join();
      if (counts !== "core:1,window:1") return log("snap:fail the badges: " + counts);
      if (document.querySelector("#map .session-badge.needs-you")) log("snap:fail a badge for background work carries the accent");
      // A running subagent, Helper or Worker, is in the list of the part it stands on, and only there.
      const rows = () => [...list.querySelectorAll(".session-pick")].map((r) => (r.matches(".worker") ? "\u21B3 " : "") + r.querySelector(".session-pick-name").textContent).join("|");
      await __snapClick(badge("window"));
      await wait(100);
      if (!list.matches(":popover-open") || rows() !== "#999 · Subagents on the map|\u21B3 Read the log") log("snap:fail Window's list: " + rows());
      await __snapClick(badge("core"));
      await wait(100);
      if (!list.matches(":popover-open") || rows() !== "#999 · Subagents on the map|\u21B3 Map chips|\u21B3 Count chips") log("snap:fail Core's list: " + rows());
      if (!list.querySelector(".session-pick-state")?.textContent.startsWith("Your turn")) log("snap:fail the orchestrator's state: " + list.querySelector(".session-pick-state")?.textContent);
      log("now subagents ok");`, {
    map_state: mapState(),
    map_place: busyPlace(),
    select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
  });
  return { ...f, sessions, selected: { session: sessions[0], agent: null }, realPointer: true, realKeys: true, snapDone: "now subagents ok" };
};

// The badge fixtures' sessions (#562): the busy ones, with Ship PR 286 on Core and #313 asking on Hook, #311 telling its Intention, and an
// unseen session on Core with a Worker on Understanding, so Core's badge counts three and carries the accent.
export const badgePlace = () => ({ ...busyPlace(), "understanding/u.rs": ["understanding"] });
export const badgeSessions = () => {
  const touched = (message: string | null, ...paths: (string | [string, string])[]) => [{ started_at: Date.now() - 600e3, ended_at: Date.now() - 60e3, prompt: "", id: null, message, checks: [], listed: [], files: { files: paths.map((given) => { const [path, agent] = typeof given === "string" ? [given, null] : given; return { root: "/w/plotkeeper", path, from: null, added: 3, removed: 1, agent }; }), merged: 0 } }];
  const on = (path: string) => ({ last_touch: { path: `/w/plotkeeper/${path}`, changed: true, at: Date.now() - 60e3 } });
  const sessions = busySessions().map((s) => {
    if (s.id === "s1") return { ...s, transcript: { ...s.transcript, intention: "Drawing the session badges on the plates" } };
    if (s.id === "s2") return { ...s, ...on("core/lib.rs"), turns: touched(null, "hook/src/main.rs", "core/lib.rs") };
    if (s.id === "s6") return { ...s, ...on("hook/src/main.rs") };
    return s;
  });
  return [...sessions, session("s8", "#410 · Reading review", "your_turn", { unseen: true, ...on("core/lib.rs"), agents: [{ ...subagent("w8", "Check the readers"), ...on("understanding/u.rs") }], turns: touched("Reviewed how the core reads a turn", "core/lib.rs", "understanding/u.rs") })];
};
// `sessions` with session `id` done, looked at and its Workers ended, so its badges go.
const rested = (sessions: Session[], id: string) => sessions.map((s) => (s.id === id ? { ...s, state: "your_turn" as const, agents: [] } : s));
export const badgeFixture = (check: string, done: string): Fixture => {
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
const mapBadgeList = (): Fixture => {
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
        __snapEmit("sessions", ${JSON.stringify(rested(sessions, "s1"))});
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
      // A list open from the keyboard whose badge goes away (its session is done and looked at) closes, and the
      // keyboard lands on its part's button, never on the page's body (#1045).
      const focusName = () => document.activeElement === document.body ? "the body" : document.activeElement?.className + " " + document.activeElement?.closest(".plate")?.dataset.id;
      badge("shell").focus();
      await __snapKey("Enter");
      await wait(60);
      if (!list.contains(document.activeElement)) log("snap:fail Enter on Shell's badge left the keyboard on " + focusName());
      __snapEmit("sessions", ${JSON.stringify(rested(sessions, "s1"))});
      await wait(250);
      if (badge("shell") || listOpen()) log("snap:fail Shell's badge or its list stayed once its session was done");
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
      __snapEmit("sessions", ${JSON.stringify(rested([...sessions, daemon], "s9"))});
      await wait(250);
      if (terminals()?.querySelector(".session-badge") || listOpen()) log("snap:fail Terminals' badge or its list stayed once its session was done");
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
const mapSpotlight = (): Fixture =>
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

export const agentFixtures = {
  // The Map view busy (#311, #562): a badge on each part a session's latest turn touched, a Worker's part counting its session, a Needs-you
  // badge, and the not placed line for the one that needs Daniel (the others have no files yet, are agy, status-only Codex or ignored-only edits); a Helper and a finished session never show.
  mapBusy,
  // Session badges (#562): an accented badge and its open list, and the spotlight's view with a dimmed and a full Needs-you badge.
  mapBadgeList,
  // A seen Your-turn orchestrator whose Worker and Helper still run (spec #999): their parts badged in normal colours, the open list under them.
  mapNowSubagents,
  mapSpotlight,
} satisfies Record<string, () => Fixture>;
