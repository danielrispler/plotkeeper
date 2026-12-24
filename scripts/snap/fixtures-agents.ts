// The Map view's agents (#1561, #1563): the avatars on the parts where agents work, their light and file pixels, the count of those a part has
// no room for and the list it opens, and what the pointer and the keyboard find. `agentFixtures` at the foot is what `fixtures.ts` spreads, so
// a new fixture is added there.

import type { MapDraft, Session, Subagent } from "../../ui/types.ts";
import { base, type Fixture, settledHarness } from "./base.ts";
import { briefOf, busyPlace, busySessions, mapBrief, mapFile, mapOpened, mapScanOf, mapState, openBrief, session, storySteps, subagent } from "./fixtures-shared.ts";

/**
 * What a script asks of the agents on the map: `plateOf(id)`, its `avatars(id)` from left to right and its `count(id)`, without those that are
 * fading out; `avatar(key)`; `stands()`, everybody on the map as "core:+1 s1-editing", from left to right; and `pixels(id)`.
 */
export const crewHarness = `
      const plateOf = (id) => document.querySelector("#map .plate[data-id=" + id + "]");
      const avatars = (id) => [...(plateOf(id)?.querySelectorAll(".avatar:not(.leaving)") ?? [])];
      const avatar = (key) => [...document.querySelectorAll("#map .plate .avatar:not(.leaving)")].find((one) => one.dataset.agent === key) ?? null;
      const count = (id) => plateOf(id)?.querySelector(".crew-count:not(.leaving)") ?? null;
      const pixels = (id) => [...(plateOf(id)?.querySelectorAll(".crew-pixels:not(.leaving) > .crew-pixel") ?? [])];
      const lit = (id) => plateOf(id)?.querySelectorAll(".crew-light:not(.leaving)").length ?? 0;
      const stands = () => [...document.querySelectorAll("#map .plate[data-id]")].flatMap((plate) => {
        const id = plate.dataset.id, all = [count(id)?.textContent, ...avatars(id).map((one) => one.dataset.agent + "-" + one.dataset.look)].filter(Boolean);
        return all.length ? [id + ":" + all.join(" ")] : [];
      }).sort().join("|");
      const standing = (want, when) => { if (stands() !== want) log("snap:fail " + when + ": " + stands() + ", not " + want); };
      const update = async (sessions) => { __snapEmit("sessions", sessions); await wait(500); };
`;
// The file an agent last read or changed, which is where it stands.
const touch = (path: string, changed = true, ago = 60e3) => ({ last_touch: { path: `/w/plotkeeper/${path}`, changed, at: Date.now() - ago } });
// A session's latest turn, with the files it changed: a path, or a path and the subagent whose file it is.
const turnOf = (...paths: (string | [string, string])[]) => [{ started_at: Date.now() - 600e3, ended_at: null, prompt: "", id: null, message: null, checks: [], listed: [], files: { files: paths.map((given) => { const [path, agent] = typeof given === "string" ? [given, null] : given; return { root: "/w/plotkeeper", path, from: null, added: 3, removed: 1, agent }; }), merged: 0 } }];
const by = (agent: string): Partial<Session> => ({ capabilities: { ...session("x", "", "running").capabilities, agent } });
const selects = (sessions: Session[]) => ({ __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) });

export const mapBusy = (): Fixture => {
    const sessions = busySessions();
    const f = mapOpened(`
      ${crewHarness}
      await wait(400);
      // #311 stands on Core, where its last change is, its Worker on Shell; Ship PR 286 needs you on Hook.
      standing("core:s1-editing|hook:s2-needs-you|shell:s1 w1-editing", "the agents");
      if (!plateOf("hook").querySelector(".plate-chips.asks") || document.querySelectorAll("#map .asks").length !== 1) log("snap:fail only Hook has the yellow edge");
      // Of the four sessions no part holds (#313 asks; #312, agy and Codex run), only the one that needs Daniel is on the map, as one line (#694).
      const rest = [...document.querySelectorAll("#map-not-placed .not-placed-line")].map((c) => c.textContent);
      if (rest.join("|") !== "1 needs you · not on the map") log("snap:fail not placed: " + rest.join("|"));
      if (document.querySelector("#map-not-placed details, #map-not-placed .agent-pick")) log("snap:fail the not placed list is still there");
      log("agents ok, not placed " + rest.length);`, {
      map_state: mapState(),
      map_place: busyPlace(),
      select: selects(sessions),
    });
    return { ...f, sessions, selected: { session: sessions[6], agent: null } };
  };

/**
 * A session's background subagents at work (spec #999, ticket #1000): an orchestrator at Your turn, already seen, whose turn spawned four Workers
 * on Core and a Helper that reads in Window. All still run, so each stands on its part, smaller than a session's avatar, and the orchestrator
 * itself does not. The shot ends with Core's list open, each row a subagent's, of its session.
 */
const mapNowSubagents = (): Fixture => {
  const work = (id: string, name: string, path: string, changed = true): Subagent => ({ ...subagent(id, name), turn: 0, ...touch(path, changed) });
  const workers = [work("w1", "Map chips", "core/lib.rs"), work("w2", "Count chips", "core/lib.rs"), work("w3", "Turn files", "core/lib.rs"), work("w4", "Law marks", "core/lib.rs", false)];
  const helper = { ...work("h1", "Read the log", "ui/map.ts", false), kind: "helper" as const };
  const spawning = turnOf(["core/lib.rs", "w1"], ["core/lib.rs", "w2"], ["core/lib.rs", "w3"]);
  const sessions = [session("s1", "#999 · Subagents on the map", "your_turn", { turns: spawning, agents: [...workers, helper] })];
  const f = mapOpened(`
      ${crewHarness}
      const list = document.getElementById("map-badge-list");
      await wait(400);
      standing("core:+1 s1 w3-editing s1 w2-editing s1 w1-editing|window:s1 h1-reading", "the subagents");
      const face = avatar("s1 w1").querySelector(".avatar-face").getBoundingClientRect(), button = avatar("s1 w1").getBoundingClientRect();
      if (face.width < 19.5 || face.width >= button.width || button.width < 23.9) log("snap:fail a subagent's avatar is " + face.width + " px in a press area of " + button.width);
      if (__snapName(avatar("s1 h1")) !== "#999 · Subagents on the map, subagent Read the log: reading") log("snap:fail the Helper is named " + __snapName(avatar("s1 h1")));
      await __snapClick(count("core"));
      await wait(100);
      const rows = [...list.querySelectorAll(".agent-pick")].map((r) => r.querySelector(".agent-pick-name").textContent + ", " + r.querySelector(".agent-pick-look").textContent + ", " + r.querySelector(".agent-pick-line").textContent).join("|");
      const of = "Subagent of #999 · Subagents on the map";
      if (!list.matches(":popover-open") || rows !== ["Map chips, Editing", "Count chips, Editing", "Turn files, Editing", "Law marks, Reading"].map((row) => row + ", " + of).join("|")) log("snap:fail Core's list: " + rows);
      log("now subagents ok");`, { map_state: mapState(), map_place: busyPlace(), select: selects(sessions) });
  return { ...f, sessions, selected: { session: sessions[0], agent: null }, realPointer: true, realKeys: true, snapDone: "now subagents ok" };
};

// The crowd fixtures' sessions (#562): the busy ones, with Ship PR 286 on Core, #313 asking on Hook and #311 telling its Intention, an unseen
// session on Core with a Worker on Understanding, and one that reads Core: four on Core, one of whom needs the user.
export const crowdPlace = () => ({ ...busyPlace(), "understanding/u.rs": ["understanding"] });
export const crowdSessions = () => {
  const sessions = busySessions().map((s) => {
    if (s.id === "s1") return { ...s, transcript: { ...s.transcript, intention: "Drawing the agents on the parts" } };
    if (s.id === "s2") return { ...s, ...touch("core/lib.rs"), turns: turnOf("hook/src/main.rs", "core/lib.rs") };
    if (s.id === "s6") return { ...s, ...touch("hook/src/main.rs") };
    return s;
  });
  const reviewed = [{ ...turnOf("core/lib.rs", "understanding/u.rs")[0], ended_at: Date.now() - 60e3, message: "Reviewed how the core reads a turn" }] as Session["turns"];
  return [...sessions,
    session("s8", "#410 · Reading review", "your_turn", { unseen: true, ...touch("core/lib.rs"), agents: [{ ...subagent("w8", "Check the readers"), ...touch("understanding/u.rs") }], turns: reviewed }),
    session("s10", "#412 · Core tests", "running", { ...by("codex"), ...touch("core/lib.rs", false) })];
};
// `sessions` with session `id` done, looked at and its Workers ended, so its agents leave the map.
const rested = (sessions: Session[], id: string) => sessions.map((s) => (s.id === id ? { ...s, state: "your_turn" as const, unseen: false, agents: [] } : s));
export const crowdFixture = (check: string, done: string): Fixture => {
  const sessions = crowdSessions();
  const f = mapOpened(`
      ${crewHarness}
      const list = document.getElementById("map-badge-list");
      const listOpen = () => list.matches(":popover-open");
      const names = () => [...list.querySelectorAll(".agent-pick-name")].map((r) => r.textContent).join("|");
      const sheetOpen = () => document.getElementById("map-sheet").childElementCount > 0;
      const focusName = () => document.activeElement === document.body ? "the body" : document.activeElement?.className + " " + document.activeElement?.closest(".plate")?.dataset.id;
      await wait(300);
      ${check}
      log(${JSON.stringify(done)});`, { map_state: mapState(), map_place: crowdPlace(), select: selects(sessions) });
  return { ...f, sessions, selected: { session: sessions[6], agent: null }, realPointer: true, realKeys: true, snapDone: done };
};

// A crowded part, its count and its open list (#562): real presses, as a mouse and keys give them. The count's press opens the list under the part
// and never the sheet; a row's press opens its story; Esc, a click outside and a zoom close it; the shot ends with Core's list open.
const mapAgentList = (): Fixture => {
  const sessions = crowdSessions();
  const f = crowdFixture(`
      const sent = [];
      const fetched = window.fetch;
      window.fetch = (url, init) => {
        if (String(url).endsWith("/stop_log")) sent.push(JSON.parse(init.body).kind);
        return fetched(url, init);
      };
      standing("core:+1 s10-reading s1-editing s2-needs-you|hook:s6-needs-you|shell:s1 w1-editing|understanding:s8 w8-editing", "the crowd");
      const more = count("core");
      if (!more) return;
      if (__snapName(more) !== "1 more agent on this part" || !document.getElementById(more.getAttribute("interestfor"))?.textContent.includes("#410 · Reading review · Finished")) log("snap:fail Core's count says " + __snapName(more) + " / " + document.getElementById(more.getAttribute("interestfor"))?.textContent);
      await __snapClick(more);
      await wait(60);
      if (!listOpen()) return log("snap:fail the count's press did not open its list");
      if (sheetOpen()) log("snap:fail the count's press opened the part's sheet");
      if (!sent.includes("map-action")) log("snap:fail the count's press logged no map-action: " + sent);
      if (more.getAttribute("aria-expanded") !== "true") log("snap:fail the open count is not expanded");
      // Everybody on the part, the one that needs you first, then the session list's order.
      if (names() !== "Ship PR 286|#311 · Live agents|#412 · Core tests|#410 · Reading review") log("snap:fail Core's list: " + names());
      const looks = [...list.querySelectorAll(".agent-pick-look")].map((r) => r.textContent).join("|");
      if (looks !== "Needs you|Editing|Reading|Finished") log("snap:fail the list's looks: " + looks);
      const lines = [...list.querySelectorAll(".agent-pick-line")].map((r) => r.textContent).join("|");
      if (lines !== "Drawing the agents on the parts|Reviewed how the core reads a turn") log("snap:fail the list's lines: " + lines);
      if (list.querySelectorAll(".agent-pick .avatar-face .logo").length !== 4) log("snap:fail a row lacks its logo");
      const under = (when) => {
        const [b, l] = [plateOf("core").getBoundingClientRect(), list.getBoundingClientRect()];
        if (!listOpen() || Math.abs(l.right - b.right) > 1 || l.top < b.bottom || l.top - b.bottom > 12) log("snap:fail " + when + " the list is not under its part: " + JSON.stringify([b, l]));
      };
      under("open");
      // An update and a hover of a list's row keep the count and the list where they are, and the row's session is found: here in the count.
      await update(${JSON.stringify(sessions.map((s) => (s.id === "s1" ? { ...s, transcript: { ...s.transcript, intention: "Seating them" } } : s)))});
      if (count("core") !== more || !list.textContent.includes("Seating them")) log("snap:fail an update replaced the count or left the row's line");
      under("after an update");
      await __snapMove(list.querySelectorAll(".agent-pick")[3]);
      await wait(300);
      if (!more.matches(".found") || getComputedStyle(more).opacity !== "1" || !(Number(getComputedStyle(avatar("s1")).opacity) < 0.3)) log("snap:fail a row's hover did not mark the count its agent waits in and step the others back");
      under("with a row hovered");
      // Esc closes the list alone, the hover with it, and the keyboard is back on the count.
      await __snapKey("Escape");
      await wait(60);
      if (listOpen()) log("snap:fail Esc did not close the list");
      if (document.querySelector("#map .found")) log("snap:fail the closed list's row stayed found");
      if (document.activeElement !== more) log("snap:fail after Esc the focus is on " + focusName());
      // A second press closes it, and so do a click outside and a zoom.
      await __snapClick(more);
      await __snapClick(more);
      await wait(60);
      if (listOpen()) log("snap:fail a second press on the count left its list open");
      await __snapClick(more);
      await __snapClick(document.querySelector("#map .actor"));
      await wait(60);
      if (listOpen()) log("snap:fail a click outside left the list open");
      await __snapClick(more);
      await wait(60);
      document.querySelector("#map .map-canvas").dispatchEvent(new WheelEvent("wheel", { deltaY: 40, clientX: 400, clientY: 300, bubbles: true, cancelable: true }));
      await wait(60);
      if (listOpen()) log("snap:fail a zoom left the list open");
      // A list open from the keyboard whose count goes away (nobody waits any more) closes, and the keyboard lands on its part's button, never
      // on the page's body (#1045).
      more.focus();
      await __snapKey("Enter");
      await wait(60);
      if (!list.contains(document.activeElement)) log("snap:fail Enter on Core's count left the keyboard on " + focusName());
      await update(${JSON.stringify(rested(sessions, "s1"))});
      if (count("core") || listOpen()) log("snap:fail Core's count or its list stayed with nobody waiting");
      if (document.activeElement !== plateOf("core").querySelector(".plate-open")) log("snap:fail with the count gone the keyboard is on " + focusName());
      await update(${JSON.stringify(sessions)});
      // A row's press opens its story and closes the list, never the sheet.
      await __snapClick(count("core"));
      await wait(60);
      await __snapClick(list.querySelector(".agent-pick"));
      await wait(300);
      if (listOpen()) log("snap:fail the row's press left the list open");
      if (document.getElementById("session-name").textContent !== "Ship PR 286") log("snap:fail the row opened the story of " + JSON.stringify(document.getElementById("session-name").textContent));
      if (sheetOpen()) log("snap:fail the row's press opened the part's sheet");
      document.getElementById("panel-close").click();
      await wait(300);
      await __snapClick(count("core"));
      await wait(200);
      if (!listOpen()) log("snap:fail the list did not open again");`, "agent list ok");
  return { ...f, sessions, realTime: "it reads a fade's end, and a fade moves only when a frame is drawn" };
};

/**
 * Finding and opening (#1563). The pointer on #311's avatar lights its row, keeps its own avatars, steps the others back and says its name and
 * state over it; the row's hover does the same, and the keyboard's focus, with a ring. A press opens the story, a Worker's its log; the open
 * session keeps its footprint and steps nobody back. A drag that starts on an avatar moves the part and opens nothing. The shot keeps the pointer
 * on the avatar.
 */
const mapAgentFound = (): Fixture => ({
  realTime: "it reads a fade's end, and a fade moves only when a frame is drawn",
  ...crowdFixture(`
      ${settledHarness}
      // The page has answered, and its fades have ended.
      const ended = async (ms) => { await wait(ms); await settled(document.getElementById("map")); };
      const row = document.querySelector('#groups .session-row[data-key="s1 "]');
      const tag = document.getElementById("map-crew-tag");
      const faint = () => [...document.querySelectorAll("#map :is(.avatar, .crew-count)")].filter((one) => Number(getComputedStyle(one).opacity) < 0.3).map((one) => one.dataset.agent ?? one.textContent).sort().join();
      const finds = (when, words) => {
        if (faint() !== "+1,s10,s2,s6,s8 w8") log("snap:fail " + when + " steps back " + faint());
        const mine = document.querySelector('#groups .session-row[data-key="s1 "]');
        if (!mine.matches(".found") || document.querySelectorAll("#groups .session-row.found").length !== 1) log("snap:fail " + when + " lights no row, or another's");
        if (!tag.matches(":popover-open") || [...tag.children].map((one) => one.textContent).join(": ") !== words) log("snap:fail " + when + " the tag says " + tag.textContent);
        const [t, a] = [tag, document.querySelector("#map .avatar.tagged")].map((one) => one?.getBoundingClientRect());
        if (!a || t.bottom > a.top || a.top - t.bottom > 24 || t.left > a.right || t.right < a.left) log("snap:fail " + when + " the tag is not over its avatar: " + JSON.stringify([t, a]));
      };
      const lost = (when) => { if (faint() || tag.matches(":popover-open") || document.querySelector("#groups .found, #map .found")) log("snap:fail " + when + " something stays found: " + faint() + " " + tag.matches(":popover-open")); };
      await __snapMove(avatar("s1"));
      await ended(300);
      finds("the pointer on an avatar", "#311 · Live agents: Editing");
      await __snapMove(avatar("s1 w1"));
      await ended(300);
      finds("the pointer on its Worker's", "#311 · Live agents, subagent Map chips: Editing");
      await __snapMove(row);
      await ended(300);
      finds("the pointer on its row", "#311 · Live agents: Editing");
      if (!document.querySelector("#map .foot-firm")) log("snap:fail the found session has no footprint");
      await __snapMove(document.querySelector("#map .actor"));
      await ended(300);
      lost("with the pointer away");
      // The keyboard: after the part's button, the avatars from left to right.
      plateOf("shell").querySelector(".plate-open").focus();
      await __snapKey("Tab");
      await ended(300);
      if (document.activeElement !== avatar("s1 w1") || getComputedStyle(avatar("s1 w1").querySelector(".avatar-face")).outlineStyle === "none") log("snap:fail Tab from Shell's button is on " + focusName() + ", or shows no ring");
      finds("the focus on an avatar", "#311 · Live agents, subagent Map chips: Editing");
      await __snapKey("Enter");
      await ended(400);
      if (!document.querySelector("#panel-body .subagent-log")) log("snap:fail Enter on a Worker's avatar did not open its log");
      document.getElementById("panel-close").click();
      await ended(300);
      document.activeElement?.blur();
      await wait(100);
      await __snapClick(avatar("s1"));
      await ended(400);
      if (document.getElementById("session-name").textContent !== "#311 · Live agents") log("snap:fail an avatar's press opened " + document.getElementById("session-name").textContent);
      if (sheetOpen()) log("snap:fail an avatar's press opened the part's sheet");
      await __snapMove(document.getElementById("session-name"));
      await ended(300);
      lost("with the story open and the pointer on it");
      if (!plateOf("core").matches(".foot-firm")) log("snap:fail the open session lost its footprint");
      document.getElementById("panel-close").click();
      await ended(400);
      // A drag from an avatar, and from the count, moves the part with its agents, by a session's update too, and is no press.
      for (const [words, from] of [["an avatar", () => avatar("s1")], ["the count", () => count("core")]]) {
        const [was, on] = [plateOf("core").getBoundingClientRect(), from()];
        const at = on.getBoundingClientRect();
        await __snapDrag(on, 40, 60, {}, async () => update(${JSON.stringify(crowdSessions())}));
        await ended(300);
        const [now, then] = [plateOf("core").getBoundingClientRect(), from().getBoundingClientRect()];
        if (Math.abs(now.left - was.left - 40) > 2 || Math.abs(now.top - was.top - 60) > 2 || Math.abs(now.width - was.width) > 1) log("snap:fail a drag from " + words + " put Core at " + JSON.stringify([was, now]));
        if (from() !== on || Math.abs(then.left - at.left - 40) > 2 || Math.abs(then.top - at.top - 60) > 2) log("snap:fail " + words + " did not follow its part");
        if (listOpen() || sheetOpen() || !document.getElementById("map-panel").hidden) log("snap:fail a drag from " + words + " opened something");
        document.activeElement?.blur();
      }
      await __snapMove(avatar("s1"));
      await ended(400);
      finds("the pointer on an avatar again", "#311 · Live agents: Editing");`, "agent found ok"),
  open: { session: crowdSessions()[0], agent: "w1" },
});

/**
 * One session's work as the page's own updates bring it (#1563): it reads, edits, asks and ends, and each shows as the spec's table says. An
 * update that changes no agent changes nothing in the map, seen by an observer over the canvas; an update, a redraw and a change of seat keep
 * its avatar and the keyboard's focus on it. The shot is of every look, a subagent's among them, in the agents' colours.
 */
const mapAgentStates = (): Fixture => {
  const mine = (state: Session["state"], extra: Partial<Session> = {}) => session("a1", "Smoother laser trail", state, extra);
  const reads = mine("running", touch("core/lib.rs", false));
  const edits = mine("running", { ...touch("core/lib.rs"), turns: turnOf("core/lib.rs", "core/turn.rs") });
  const other = session("a2", "Undo and redo", "running", { ...by("codex"), ...touch("core/lib.rs", false) });
  // Its step, its line and its clock move on: nothing about where it stands or how it looks.
  const stepped = { ...edits, last_event_at: Date.now(), last_step: { tool: "Bash", detail: "cargo test" }, transcript: { ...edits.transcript, intention: "Running the tests" } } as Session;
  const asks = { ...edits, state: "needs_you" as const };
  const ended = { ...edits, state: "your_turn" as const, unseen: true };
  const rest = session("a0", "#55 · Delete default", "your_turn");
  const all = [
    mine("running", { ...touch("shell/run.rs"), turns: turnOf("shell/run.rs", "core/lib.rs", ["ui/map.ts", "k1"], ["ui/dom.ts", "k1"]), agents: [{ ...subagent("k1", "Pointer events"), ...touch("ui/map.ts") }] }),
    { ...other, ...touch("understanding/u.rs", false) },
    session("a3", "Which Ruby?", "needs_you", { ...by("agy"), ...touch("hook/src/main.rs"), turns: turnOf("hook/src/main.rs") }),
    session("a4", "Clean up the plugins", "your_turn", { ...by("cursor"), unseen: true, ...touch("plugin/a.json"), turns: turnOf("plugin/a.json", "plugin/b.json") }),
    session("a5", "Pty on resize", "running", { ...by("opencode"), ...touch("terminal-daemon/pty.rs"), turns: turnOf("terminal-daemon/pty.rs") }),
    session("a6", "Why is it slow?", "running", { ...by("copilot"), ...touch("terminal-daemon/pty.rs", false) }),
  ];
  const f = mapOpened(`
      ${crewHarness}
      ${settledHarness}
      // Each look is read once its fades and slides have ended.
      const shown = async (sessions) => { await update(sessions); await settled(document.getElementById("map")); };
      const shows = (when, want) => {
        const one = avatar("a1"), face = one?.querySelector(".avatar-face");
        const got = one ? { name: __snapName(one), filled: getComputedStyle(face, "::before").opacity, mark: getComputedStyle(one, "::after").content !== "none", light: lit("core"), edge: getComputedStyle(plateOf("core").querySelector(".plate-chips"), "::after").opacity, pixels: pixels("core").map((p) => getComputedStyle(p).opacity).join() } : null;
        if (JSON.stringify(got) !== JSON.stringify(want)) log("snap:fail " + when + " it shows " + JSON.stringify(got) + ", not " + JSON.stringify(want));
      };
      const name = (state) => "Smoother laser trail: " + state;
      standing("", "before it read a file");
      await shown(${JSON.stringify([reads])});
      shows("reading", { name: name("reading"), filled: "0", mark: false, light: 0, edge: "0", pixels: "" });
      const first = avatar("a1");
      if (!first) return;
      await shown(${JSON.stringify([edits])});
      shows("editing", { name: name("editing"), filled: "1", mark: false, light: 1, edge: "0", pixels: "1,1" });
      const box = first.getBoundingClientRect(), plate = plateOf("core").getBoundingClientRect();
      if (Math.abs(box.right - plate.right - 5) > 1 || Math.abs(box.top + box.height / 2 - (plate.top - box.height * 0.2)) > 1) log("snap:fail the first seat is at " + JSON.stringify([box, plate]));
      // Nothing about the agents changed: nothing in the map does.
      const seen = [];
      const watch = new MutationObserver((records) => seen.push(...records));
      watch.observe(document.querySelector("#map .map-canvas"), { subtree: true, childList: true, attributes: true, characterData: true });
      await shown(${JSON.stringify([stepped])});
      watch.takeRecords().forEach((record) => seen.push(record));
      if (!document.querySelector("#groups").textContent.includes("Running the tests")) log("snap:fail the update did not reach the page");
      if (seen.length) log("snap:fail an update that changes no agent changed the map: " + seen.map((r) => r.type + " " + (r.attributeName ?? "") + " " + r.target.className).join("|"));
      watch.disconnect();
      // The keyboard on it stays through an update, a redraw and a change of seat.
      plateOf("core").querySelector(".plate-open").focus();
      await __snapKey("Tab");
      const holds = (when) => { if (avatar("a1") !== first || document.activeElement !== first || !first.matches(":focus-visible")) log("snap:fail " + when + " the keyboard is on " + document.activeElement?.className + (avatar("a1") === first ? "" : ", its avatar another node")); };
      holds("after Tab");
      await shown(${JSON.stringify([other, asks])});
      holds("at its question");
      shows("asking", { name: name("needs you"), filled: "1", mark: true, light: 1, edge: "1", pixels: "1,1" });
      const drawn = plateOf("core");
      __snapEmit("map-landed", "/w/plotkeeper");
      await wait(500);
      if (plateOf("core") === drawn) log("snap:fail the landed push did not draw the map again");
      holds("after a redraw");
      await shown(${JSON.stringify([ended, other])});
      holds("at its end");
      shows("ended", { name: name("finished"), filled: "0", mark: true, light: 0, edge: "0", pixels: "0.5,0.5" });
      const seat = avatar("a2").getBoundingClientRect().left;
      await shown(${JSON.stringify([{ ...ended, unseen: false }, other])});
      if (avatar("a1") || pixels("core").length) log("snap:fail once looked at it stays: " + stands());
      if (document.activeElement !== plateOf("core").querySelector(".plate-open")) log("snap:fail once it left the keyboard is on " + document.activeElement?.className);
      // The other closed up into the corner, and the first one's return takes the next seat.
      if (!(avatar("a2").getBoundingClientRect().left > seat + 20)) log("snap:fail the other did not close up");
      await shown(${JSON.stringify([edits, other])});
      standing("core:a1-editing a2-reading", "come back");
      document.activeElement?.blur();
      await shown(${JSON.stringify(all)});
      await wait(900);
      if (document.querySelector("#map .leaving")) log("snap:fail something still fades");
      standing("daemon:a6-reading a5-editing|hook:a3-needs-you|plugins:a4-finished|shell:a1-editing|understanding:a2-reading|window:a1 k1-editing", "all looks");
      log("agent states ok");`, {
    map_state: { __by: "fetch", values: { true: mapState(), false: mapState({ fog: { core: "thin" } }) } } as never,
    map_place: { "core/lib.rs": ["core"], "core/turn.rs": ["core"], "ui/map.ts": ["window"], "ui/dom.ts": ["window"], "shell/run.rs": ["shell"], "hook/src/main.rs": ["hook"], "understanding/u.rs": ["understanding"], "plugin/a.json": ["plugins"], "plugin/b.json": ["plugins"], "terminal-daemon/pty.rs": ["daemon"] },
    select: selects(all),
  });
  // One idle session, which stands nowhere, so the page is on its project's map from the start.
  return { ...f, sessions: [rest], selected: { session: rest, agent: null }, realPointer: true, realKeys: true, realTime: "it reads fades' ends, and a fade moves only when a frame is drawn", motion: "full", snapDone: "agent states ok" };
};

// 28 parts of a repository with short folder names, as a scan names them, and agents on eleven of them: every look, a crowd on one part, and
// Workers. The parts have no saved places, so each map lays itself out.
const denseNames = ["Configs", "Signup Form", "Api Framework", "Clients", "Comments Ui", "Foundation", "Support", "Metafield Types", "Portal", "Packages", "App Contracts", "Ghost", "Gx", "Scripts", "Admin X Framework", "App Sdk", "E2e", "Kg Lexical Html Renderer", "Kg Default Cards", "4 small folders", "Root files", "Admin", "Activitypub", "Shade", "Kg Default Nodes", "Kg Unsplash Selector", "Koenig", "Koenig Lexical"];
const denseLinks = [[0, 1], [0, 2], [0, 3], [0, 5], [0, 6], [2, 11], [3, 9], [4, 9], [6, 12], [6, 13], [7, 8], [7, 14], [8, 11], [9, 11], [10, 15], [11, 16], [11, 17], [11, 18], [12, 13], [14, 21], [15, 21], [16, 19], [17, 24], [18, 26], [19, 21], [21, 22], [21, 23], [21, 25], [24, 27], [25, 27], [26, 27]];
export const denseMap = () => {
  const doc = JSON.parse(mapScanOf().map);
  const parts = denseNames.map((name, i) => ({ ...doc.parts[0], id: "d" + i, name, caption: "One folder of the project", purpose: "Does the work of this folder.", paths: [`d${i}/`] }));
  return JSON.stringify({ ...doc, parts, zones: [], laws: [], actors: [], links: denseLinks.map(([from, to], i) => ({ id: "l" + i, from: "d" + from, to: "d" + to, kind: "import" })) });
};
const denseSessions = () => {
  const at = (part: number, file = "a") => `d${part}/${file}.ts`;
  const one = (id: string, name: string, state: Session["state"], agent: string, part: number, more: Partial<Session> = {}) =>
    session(id, name, state, { ...by(agent), ...touch(at(part)), turns: turnOf(at(part)), ...more });
  return [
    one("d1", "Portal keeps the cart", "needs_you", "codex", 8),
    one("d2", "Members can pause", "running", "claude", 11, { turns: turnOf(at(11), at(21), [at(23), "k1"]), agents: [{ ...subagent("k1", "Shade tokens"), ...touch(at(23)) }] }),
    one("d3", "Tables in the editor", "running", "claude", 11, { turns: turnOf(at(11, "b"), at(11, "c"), at(24), at(27)) }),
    one("d4", "Checkout tests", "running", "agy", 11, { turns: turnOf(at(11, "d"), at(16)) }),
    one("d5", "Dark mode for cards", "running", "codex", 11, { turns: turnOf(at(11, "e"), at(15), at(22)) }),
    one("d6", "Shared date helpers", "your_turn", "claude", 9, { unseen: true }),
    one("d7", "Which nodes render?", "running", "opencode", 17, { ...touch(at(17), false), turns: [] }),
    one("d8", "Koenig on touch", "running", "copilot", 26),
    one("d9", "Clients by plan", "running", "cursor", 3, { ...touch(at(3), false), turns: [] }),
  ];
};
/**
 * Agents over 28 parts (#1563): the live map as it opens and pulled out to its overview, the free map, and a draft whose plates say their stage.
 * At each scale an avatar is one size, 24 to 33 px, a press area of 24 px at the least, and meets no name, no stage word and no other agent. A file
 * pixel is half under its plate's lower edge, and wholly under it in the overview.
 */
const mapAgentDense = (on: "live" | "overview" | "free" | "draft"): Fixture => {
  const map = denseMap(), ids = denseNames.map((_, i) => "d" + i), sessions = denseSessions();
  const scan = mapScanOf({ placements: [], map, files: Object.fromEntries(ids.map((id) => [id, 3])) });
  const draft: MapDraft = { map, verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/plotkeeper/system-map.json", groups: [
    { parts: ids.slice(0, 10), zones: [], state: "done", why: null, redraft: false, undone: false },
    { parts: ids.slice(10, 20), zones: [], state: "checking", why: null, redraft: false, undone: false },
    { parts: ids.slice(20), zones: [], state: "writing", why: null, redraft: false, undone: false }] };
  const f = mapOpened(`
      ${crewHarness}
      await wait(500);
      const canvas = document.querySelector("#map .map-canvas"), world = canvas.firstElementChild;
      if (document.querySelectorAll("#map .plate").length !== 28) return log("snap:fail the plates drawn: " + document.querySelectorAll("#map .plate").length);
      const scale = () => new DOMMatrixReadOnly(getComputedStyle(world).transform).a;
      const zoom = async (to) => {
        const at = canvas.getBoundingClientRect();
        canvas.dispatchEvent(new WheelEvent("wheel", { ctrlKey: true, cancelable: true, deltaY: -Math.log(to / scale()) / 0.012, clientX: at.x + at.width / 2, clientY: at.y + at.height / 2 }));
        await wait(300);
      };
      const meets = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 0.5 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 0.5;
      const text = (node) => { const range = document.createRange(); range.selectNodeContents(node); return range.getBoundingClientRect(); };
      const check = () => {
        const say = (words) => log("snap:fail at " + scale().toFixed(2) + " " + words);
        const seated = avatars("d11").length;
        if (seated < 1 || seated > 3 || count("d11")?.textContent !== "+" + (4 - seated)) say("Ghost seats " + seated + " beside " + count("d11")?.textContent);
        const crew = [...document.querySelectorAll("#map :is(.avatar, .crew-count):not(.leaving)")].map((node) => ({ node, id: node.dataset.agent ?? "count", box: node.getBoundingClientRect() }));
        const words = [...document.querySelectorAll("#map :is(.plate-name, .plate-state)")].filter((node) => node.checkVisibility() && !node.matches(".visually-hidden"));
        const full = crew.filter((one) => one.node.matches(".avatar:not(.sub)")).map((one) => one.box.width);
        if (Math.min(...full) < 23.9 || Math.max(...full) > 33.1 || Math.max(...full) - Math.min(...full) > 0.2) say("avatars are " + full.join());
        crew.forEach((one, i) => {
          if (one.box.width < 23.9 || one.box.height < 23.9) say(one.id + "'s press area is " + one.box.width + " by " + one.box.height);
          for (const other of crew.slice(i + 1)) if (meets(one.box, other.box)) say(one.id + " meets " + other.id);
          for (const word of words) if (meets(one.box, text(word))) say(one.id + " covers " + word.textContent);
        });
        // Far out a name may fill its plate, in another system's font too, so a part's file pixels hang under the plate (#1595).
        const far = world.dataset.zoomBand.startsWith("overview");
        for (const pixel of document.querySelectorAll("#map .crew-pixel")) {
          const box = pixel.getBoundingClientRect(), plate = pixel.closest(".plate").getBoundingClientRect();
          if (Math.abs(box.top + (far ? 0 : box.height / 2) - plate.bottom) > 0.5) say("a file pixel is at " + box.top + " on a plate that ends at " + plate.bottom);
          for (const one of crew) if (meets(box, one.box)) say(one.id + " covers a file pixel");
        }
      };
      check();
      if (document.querySelectorAll("#map .asks").length !== 1 || !plateOf("d8").querySelector(".asks")) log("snap:fail only Portal has the yellow edge");
      ${on === "draft" ? `if (![...document.querySelectorAll("#map .plate-state")].some((node) => node.checkVisibility())) await zoom(0.95);
      if (![...document.querySelectorAll("#map .plate-state")].some((node) => node.checkVisibility())) log("snap:fail no plate says its stage");
      check();` : ""}
      ${on === "overview" ? `for (const to of [1, 0.66, 0.33]) { await zoom(to); check(); }` : ""}
      log("dense agents ok");`, {
    map_state: on === "live" || on === "overview" ? { ...mapState({ source: map }), user: { tiers: {}, positions: {} } } : mapState({ status: "none", source: null, from: null }),
    map_place: Object.fromEntries(ids.flatMap((id) => ["a", "b", "c", "d", "e"].map((file) => [`${id}/${file}.ts`, [id]]))),
    ...(on === "free" || on === "draft" ? { map_scan: scan } : {}),
    ...(on === "draft" ? { map_draft: draft } : {}),
    select: selects(sessions),
  });
  return { ...f, sessions, selected: { session: sessions[6], agent: null }, contrast: true, snapDone: "dense agents ok" };
};

/**
 * Agents on the topmost part, one that needs the user among them (#1591): they are seen whole, "!" bubble included, as the map opens, after Fit
 * and after a window resize, with a line above the map from the start and with one that comes later.
 */
const mapAgentTop = (lined = false): Fixture => {
  const map = denseMap(), ids = denseNames.map((_, i) => "d" + i);
  const on = (id: string, state: Session["state"], agent: string) =>
    session(id, "Signup asks once", state, { ...by(agent), ...touch("d1/a.ts"), turns: turnOf("d1/a.ts") });
  const sessions = [on("t1", "needs_you", "codex"), on("t2", "running", "claude")];
  const week = { ...base.map_week, areas_changed: 28 };
  const past = JSON.parse(map), old = new Set(ids.slice(0, 6));
  past.parts = past.parts.filter(({ id }: { id: string }) => old.has(id));
  past.links = past.links.filter(({ from, to }: { from: string; to: string }) => old.has(from) && old.has(to));
  const f = mapOpened(`
      ${crewHarness}
      await wait(500);
      const canvas = () => document.querySelector("#map .map-canvas");
      const scale = () => Number(canvas().style.getPropertyValue("--cam-scale"));
      const line = document.getElementById("map-week");
      const check = (when) => {
        const area = canvas().getBoundingClientRect();
        const tops = [...document.querySelectorAll("#map .plate")].map((plate) => plate.getBoundingClientRect().top);
        if (plateOf("d1").getBoundingClientRect().top > Math.min(...tops) + 1) log("snap:fail Signup Form is not the topmost part");
        if (avatars("d1").length !== 2) log("snap:fail " + when + " the part seats " + avatars("d1").length);
        for (const one of avatars("d1")) {
          const box = one.getBoundingClientRect(), bubble = getComputedStyle(one, "::after");
          const top = box.top + (one.dataset.look === "needs-you" ? Math.min(0, parseFloat(bubble.top)) : 0);
          log(when + " " + one.dataset.look + " at " + scale().toFixed(2) + ": " + (top - area.top).toFixed(1) + " px under the canvas's top, line " + !line.hidden);
          if (top < area.top) log("snap:fail " + when + " " + one.dataset.look + " is cut off by " + (area.top - top).toFixed(1) + " px");
        }
      };
      const fit = async () => { document.getElementById("fit-map-button").click(); await wait(600); };
      if (line.hidden === ${lined}) log("snap:fail the line above the map is " + (line.hidden ? "hidden" : "shown"));
      check("as it opens");
      await fit();
      check("after Fit");
      // The window gets lower and higher again, as the page sees it.
      const high = innerHeight;
      for (const height of [high - 200, high]) {
        Object.defineProperty(window, "innerHeight", { value: height, configurable: true });
        document.querySelector(".app").style.height = height + "px";
        await wait(300);
        check("in a window " + height + " high");
      }
      // The line comes, or goes and comes again, while the map is open.
      const place = () => plateOf("d1").getBoundingClientRect().top;
      const before = place();
      line.hidden = true;
      await wait(300);
      if (Math.abs(place() - before) > 1) log("snap:fail the plates moved as the line went");
      check("with no line");
      line.textContent = "28 areas changed this week";
      line.hidden = false;
      await wait(300);
      check("as the line comes");
      // What the user opens over the map, and a past commit, give back the view they found.
      const seen = () => scale().toFixed(3) + " " + place().toFixed(0);
      let found = seen();
      const same = (when) => { if (seen() !== found) log("snap:fail " + when + " left the view at " + seen() + ", not " + found); };
      document.getElementById("map-more").click();
      await wait(80);
      document.getElementById("keep-current-button").click();
      await wait(300);
      if (!document.getElementById("map-keep").offsetHeight) log("snap:fail Set up your agents did not open");
      [...document.querySelectorAll("#map-keep button")].find((one) => one.textContent === "Close").click();
      await wait(300);
      same("Set up your agents");
      plateOf("d1").click();
      await wait(300);
      await fit();
      found = seen();
      document.querySelectorAll("#map-sheet .hist-row")[1].querySelector(".hist-commit").click();
      await wait(400);
      if (document.querySelectorAll("#map .plate").length !== 6) log("snap:fail the past commit did not show");
      document.querySelector(".banner-back").click();
      await wait(400);
      same("a past commit");
      document.getElementById("arrange-map-button").click();
      await wait(600);
      const top = Math.min(...[...document.querySelectorAll("#map .plate")].map((plate) => plate.getBoundingClientRect().top)) - canvas().getBoundingClientRect().top;
      if (top < 51) log("snap:fail Arrange map left " + top.toFixed(1) + " px over the topmost part");
      document.getElementById("undo-arrangement-button").click();
      await wait(600);
      // A map the user moved stays where it is.
      canvas().dispatchEvent(new WheelEvent("wheel", { ctrlKey: true, cancelable: true, deltaY: -20, clientX: 700, clientY: 400 }));
      await wait(300);
      line.hidden = true;
      await wait(300);
      const mine = place();
      line.hidden = false;
      await wait(300);
      if (Math.abs(place() - mine) > 1) log("snap:fail the line moved the plates of a map the user zoomed");
      await fit();
      line.hidden = ${!lined};
      await wait(300);
      log("top agents ok");`, {
    map_state: { ...mapState({ source: map }), user: { tiers: {}, positions: {} } },
    map_place: Object.fromEntries(ids.map((id) => [`${id}/a.ts`, [id]])),
    ...(lined ? { map_week: week } : {}),
    map_history: { history: mapState().history, stop: "start", cursor: null, reached: 1800000000, entries: [2, 1].map((n) => ({ commit: `${n}`.repeat(40), short: `${n}`.repeat(7), label: `#15${n} Plates and links`, fogged: false, pr: 150 + n, placement: "own" as const })) },
    map_at: { pr: 151, placement: "own", parts: ["d1"], removed: 0, unowned: 0, commit: "1".repeat(40), short: "1111111", label: "#151 Plates and links", source: JSON.stringify(past) },
    storage: { "map-sheet-folds": JSON.stringify(["history"]) },
    select: selects(sessions),
  });
  return { ...f, sessions, selected: { session: sessions[1], agent: null }, motion: "reduce", realTime: "the map fits itself again when its size changes, which it hears with a drawn frame", snapDone: "top agents ok" };
};

/** While a PR brief plays its parts have the light (#1563): the avatars stay, with no light, no file pixels and no yellow edge, and get them back. */
const mapAgentBrief = (): Fixture => {
  const sessions = crowdSessions();
  const f = mapBrief(briefOf(storySteps()), 0, `
      ${crewHarness}
      const all = "core:+1 s10-reading s1-editing s2-needs-you|hook:s6-needs-you|shell:s1 w1-editing|understanding:s8 w8-editing";
      const lights = () => document.querySelectorAll("#map :is(.crew-light, .crew-pixels, .asks):not(.leaving)").length;
      standing(all, "in the brief");
      if (lights()) log("snap:fail the agents light " + lights() + " things in the brief");
      await update(${JSON.stringify(sessions)});
      if (lights()) log("snap:fail an update lights " + lights() + " things in the brief");`);
  return { ...f, sessions, selected: { session: sessions[6], agent: null }, map_place: crowdPlace(), select: selects(sessions), budget: 9000 } as Fixture;
};

/**
 * Steps the map's animations frame by frame, 60 a second, on no clock but its own (#1565): `frame()` moves each on by one and ends what is
 * over; `play(seconds, each)` runs `each` after every frame, and `settled(each)` until nothing moves, three seconds at most.
 */
const stepper = `
      const canvas = () => document.querySelector("#map .map-canvas");
      const running = () => canvas().getAnimations({ subtree: true });
      const frame = async () => {
        let ended = false;
        for (const one of running()) {
          if (one.playState !== "paused") one.pause();
          const at = Number(one.currentTime ?? 0) + 1000 / 60;
          if (at < one.effect.getComputedTiming().endTime) one.currentTime = at;
          else { one.finish(); ended = true; }
        }
        // Chrome tells of an end with its next frame.
        if (ended) await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      };
      const play = async (seconds, each = () => {}) => { for (let i = 0; i < Math.round(seconds * 60); i++) { await frame(); each(); } };
      const settled = async (each) => {
        for (let i = 0; i < 180 && running().length; i++) { await frame(); each?.(); }
        if (running().length) log("snap:fail still animated: " + running().map((one) => one.effect.target?.className + (one.effect.pseudoElement ?? "")).join("|"));
        if (document.querySelector("#map :is(.leaving, .crew-trip)")) log("snap:fail something is left of what went");
      };
      // An agent on its way, by its key, and how many trips are drawn, those whose line still fades included.
      const trip = (key) => [...document.querySelectorAll("#map .crew-trip")].find((one) => one.dataset.agent === key && one.querySelector(".avatar, .trip-dot")) ?? null;
      const trips = () => document.querySelectorAll("#map .crew-trip").length;
      const middle = (node) => { const box = node.getBoundingClientRect(); return { x: box.x + box.width / 2, y: box.y + box.height / 2 }; };
`;
/** What a scene's script tells the page: its sessions after each event, `[seconds, sessions]`. */
type Scene = { before: Session[]; events: [number, Session[]][] };
/**
 * Seven agents of one kind of day over the 28 parts: they come to one part along lines (b, c, f) and with none (e, g), two of them together, wait
 * in its count, one there asks, and they leave again, the first three while others wait for their seats: b for a part drawn before that one,
 * e, with no line, and a for parts drawn after it. a is called on to a third part while it travels to the second.
 */
const denseScene = (): Scene => {
  const from = Date.now() - 600e3;
  let changes = 0;
  const names = { a: "Tables in the editor", b: "Portal keeps the cart", c: "Shared date helpers", e: "Koenig on touch", f: "Which nodes render?", g: "Members can pause" };
  const agents = { a: "claude", b: "codex", c: "claude", e: "agy", f: "codex", g: "claude" };
  type Id = keyof typeof names;
  const now = {} as Record<Id, Session>;
  const goes = (id: Id, part: number, changed = true, state: Session["state"] = "running") => {
    const path = `d${part}/${id}.ts`;
    changes += 1;
    const had = now[id]?.turns[0]?.files?.files.map((file) => file.path) ?? [];
    now[id] = session(id, names[id], state, { ...by(agents[id]), last_touch: { path: `/w/plotkeeper/${path}`, changed, at: from + changes * 1000 }, turns: turnOf(...new Set([...had, ...(changed ? [path] : [])])) });
  };
  goes("a", 11); goes("b", 8); goes("c", 9); goes("e", 26); goes("f", 17); goes("g", 21, false);
  const scene: Scene = { before: Object.values(now), events: [] };
  const then = (seconds: number, ...given: Parameters<typeof goes>) => { goes(...given); scene.events.push([seconds, Object.values(now)]); };
  then(0.6, "b", 11); then(2, "c", 11); then(3.3, "e", 11); then(3.45, "f", 11); then(4.8, "g", 11, false);
  then(6.4, "e", 11, true, "needs_you"); then(7.2, "a", 11); then(8, "b", 8); then(8.8, "e", 26); then(9.8, "a", 16); then(9.95, "c", 9); then(10.3, "a", 18);
  return scene;
};
/**
 * The scene stepped frame by frame (#1565): over the parts no two agents meet, none covers a count or a part's name, and nothing moves once it is
 * over. A traveller is under every part. With reduced motion (`still`) nothing travels and nothing slides.
 */
const mapAgentTrip = (on: "live" | "free", still = false): Fixture => {
  const map = denseMap(), ids = denseNames.map((_, i) => "d" + i), { before, events } = denseScene();
  const f = mapOpened(`
      ${crewHarness}
      ${stepper}
      await wait(500);
      const said = new Set();
      const say = (words) => { if (!said.has(words)) { said.add(words); log("snap:fail " + words + ", first at " + clock.toFixed(2) + " s"); } };
      const seen = (node) => { let o = 1; for (let at = node; at && !at.matches(".plate"); at = at.parentElement) o *= Number(getComputedStyle(at).opacity); return o; };
      const text = (node) => { const range = document.createRange(); range.selectNodeContents(node); return range.getBoundingClientRect(); };
      const travelled = new Map(), kinds = { line: new Set(), dot: new Set() };
      let clock = 0;
      const check = () => {
        clock += 1 / 60;
        const names = [...document.querySelectorAll("#map .plate-name")].map((node) => ({ words: node.textContent, box: text(node) }));
        const discs = [...document.querySelectorAll("#map .plate .avatar")].filter((node) => seen(node) > 0.35).map((node) => ({ id: node.dataset.agent, node, r: node.querySelector(".avatar-face").getBoundingClientRect() }));
        const over = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 0.5 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 0.5;
        discs.forEach((one, i) => {
          for (const other of discs.slice(i + 1)) {
            const [p, q] = [middle(one.node.querySelector(".avatar-face")), middle(other.node.querySelector(".avatar-face"))];
            if (one.id !== other.id && (one.r.width + other.r.width) / 2 - Math.hypot(p.x - q.x, p.y - q.y) > 0.5) say(one.id + " meets " + other.id);
          }
          for (const node of document.querySelectorAll("#map .crew-count")) if (seen(node) > 0.35 && over(one.r, node.getBoundingClientRect())) say(one.id + " covers the count");
          for (const name of names) if (over(one.r, name.box)) say(one.id + " covers " + name.words);
          if (${still} && getComputedStyle(one.node).transform !== "none") say(one.id + " slides with reduced motion");
        });
        for (const box of document.querySelectorAll("#map .crew-trip")) {
          const key = box.dataset.agent;
          if (box.closest(".plate") || getComputedStyle(box.parentElement).zIndex !== "auto" || getComputedStyle(box.parentElement).isolation !== "isolate" || !(box.compareDocumentPosition(document.querySelector("#map .plate")) & Node.DOCUMENT_POSITION_FOLLOWING)) say(key + " does not travel under the parts");
          if (box.querySelector(".trip-tail")) kinds.line.add(key);
          if (box.querySelector(".trip-dot")) kinds.dot.add(key);
          if (box.querySelector(".avatar, .trip-dot")) travelled.set(box, (travelled.get(box) ?? 0) + 1 / 60);
        }
      };
      const events = ${JSON.stringify(events)};
      events.push([13, null]);
      for (const [then, sessions] of events) {
        await play(then - clock, check);
        if (sessions) { __snapEmit("sessions", sessions); await wait(20); }
      }
      await settled();
      standing("d11:f-editing g-reading|d18:a-editing|d26:e-editing|d8:b-editing|d9:c-editing", "at the end");
      const times = [...travelled.values()].map((time) => time.toFixed(2));
      if (${still} ? travelled.size : travelled.size !== 10 || times.some((time) => time < 0.72 || time > 1.32)) log("snap:fail the trips took " + times.join());
      if (${!still} && ([...kinds.line].sort().join() !== "a,b,c,f" || [...kinds.dot].sort().join() !== "a,e,g")) log("snap:fail along a line " + [...kinds.line].sort().join() + ", as a dot " + [...kinds.dot].sort().join());
      log("agent trips ok");`, {
    map_state: on === "live" ? { ...mapState({ source: map }), user: { tiers: {}, positions: {} } } : mapState({ status: "none", source: null, from: null }),
    map_place: Object.fromEntries(ids.flatMap((id) => Object.keys({ a: 0, b: 0, c: 0, e: 0, f: 0, g: 0 }).map((file) => [`${id}/${file}.ts`, [id]]))),
    ...(on === "free" ? { map_scan: mapScanOf({ placements: [], map, files: Object.fromEntries(ids.map((id) => [id, 3])) }) } : {}),
    select: selects(before),
  });
  return { ...f, sessions: before, selected: { session: before[0] as Session, agent: null }, motion: still ? "reduce" : "full", realTime: "it steps the trip, and Chrome tells of an animation's end with a drawn frame", snapDone: "agent trips ok" };
};

/**
 * What can cut a trip short or outlive it (#1565), one agent's, held still by the stepper: a redraw lets it arrive; a zoom, a drag, a zone that
 * closes on it, a hidden window and reduced motion end it at once where the agent goes; called on, it finishes and then goes to the last place
 * alone; and it goes with an agent that leaves. The light and the file's pixel are never there before the agent, and always once it is.
 */
const mapAgentTripCut = (): Fixture => {
  const paths = { core: "core/lib.rs", window: "ui/map.ts", shell: "shell/run.rs", hook: "hook/src/main.rs", plugins: "plugin/a.json" };
  const on = Object.fromEntries(Object.entries(paths).map(([part, path]) => [part, session("a1", "Smoother laser trail", "running", { ...touch(path), turns: turnOf(path) })]));
  const rest = session("a0", "#55 · Delete default", "your_turn");
  const map = JSON.parse(mapFile);
  map.zones = [{ id: "engine", name: "Engine", caption: "Events into what you read", purpose: "Holds the rules." }];
  map.parts = map.parts.map((part: { id: string }) => (part.id === "core" || part.id === "understanding" ? { ...part, zone: "engine" } : part));
  const source = JSON.stringify(map);
  const f = mapOpened(`
      ${crewHarness}
      ${stepper}
      const on = ${JSON.stringify(on)}, rest = ${JSON.stringify(rest)};
      let changes = Date.now();
      const tell = async (...sessions) => { __snapEmit("sessions", [rest, ...sessions]); await wait(30); };
      const go = (part) => tell({ ...on[part], last_touch: { ...on[part].last_touch, at: ++changes } });
      const shows = (when, part, there) => {
        const got = [stands(), lit(part), pixels(part).length].join(" "), want = there ? part + ":a1-editing 1 1" : part + ":a1-editing 0 0";
        if (got !== want) log("snap:fail " + when + " it shows " + got + ", not " + want);
      };
      // Settled on one part and half way to the next.
      const half = async (from, to, when) => {
        await go(from);
        await settled();
        shows(when + ", before", from, true);
        await go(to);
        await play(0.4);
        if (!trip("a1")) log("snap:fail " + when + ": it does not travel");
        shows(when + ", half way", to, false);
        if (lit(from)) log("snap:fail " + when + ": the light it left still shines");
      };
      const over = (when, part) => {
        if (trips()) log("snap:fail " + when + " leaves the trip under way");
        if (avatar("a1")?.getAnimations().length) log("snap:fail " + when + " leaves its avatar moving");
        shows(when, part, true);
      };
      // The list's spinners step together, whenever each row came: every step is a drawing of the page, and theirs is one.
      await go("hook");
      await wait(130);
      await tell(on.hook, { ...on.hook, id: "a2" });
      await wait(130);
      const spins = document.getAnimations().filter((one) => one.animationName === "spin");
      // The page lines a new one up as it starts, which a slow machine does late.
      await Promise.all(spins.map((one) => one.ready));
      await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      if (spins.length < 3 || new Set(spins.map((one) => Math.round(one.currentTime % 900))).size > 1) log("snap:fail the list's spinners turn apart: " + spins.map((one) => Math.round(one.currentTime % 900)).join());
      await go("hook");
      await settled();
      await half("hook", "shell", "a redraw");
      const [box, plate] = [trip("a1"), plateOf("shell")];
      __snapEmit("map-landed", "/w/plotkeeper");
      await wait(300);
      if (plateOf("shell") === plate) log("snap:fail the landed push did not draw the map again");
      if (trip("a1") !== box || !box.isConnected) log("snap:fail a redraw ended the trip");
      shows("after a redraw", "shell", false);
      await play(0.9);
      if (trip("a1")) log("snap:fail a trip that was drawn again does not arrive");
      shows("arrived", "shell", true);
      if (!plateOf("shell").querySelector(".plate-chips").getAnimations({ subtree: true }).some((one) => one.effect.pseudoElement === "::before")) log("snap:fail the change does not brighten its part as the agent lands");
      await settled();
      await half("shell", "window", "a zoom");
      canvas().dispatchEvent(new WheelEvent("wheel", { ctrlKey: true, cancelable: true, deltaY: 10, clientX: 700, clientY: 400 }));
      over("a zoom", "window");
      await half("window", "shell", "a drag");
      await __snapDrag(plateOf("shell").querySelector(".plate-open"), 40, 20, async () => over("a drag", "shell"));
      await wait(300);
      // A neighbour leaves meanwhile and the seats close up: it lands where it was going, and closes up from there.
      const neighbour = { ...on.shell, id: "a2" };
      await tell(on.hook, neighbour);
      await settled();
      await tell(on.shell, neighbour);
      await play(0.4);
      if (!trip("a1")) log("snap:fail to a part with a neighbour it does not travel");
      await tell(on.shell);
      let [last, apart] = [null, null];
      await settled(() => {
        const going = trip("a1")?.querySelector(".avatar, .trip-dot");
        if (going) return void (last = middle(going));
        const at = middle(avatar("a1").querySelector(".avatar-face"));
        apart ??= Math.hypot(at.x - last.x, at.y - last.y);
      });
      if (!(apart < 8)) log("snap:fail its neighbour gone, it lands " + Math.round(apart) + " px from where it travelled to");
      if (avatar("a1").style.getPropertyValue("--seat") !== "0") log("snap:fail its neighbour gone, it does not close up");
      // Called on twice: the first goal, then the last alone.
      await half("hook", "shell", "called on");
      await go("window");
      await go("plugins");
      const visits = new Set();
      await play(3, () => visits.add(avatar("a1").closest(".plate").dataset.id + (trip("a1") ? "" : " there")));
      if ([...visits].join() !== "shell,shell there,plugins,plugins there" && [...visits].join() !== "shell,plugins,plugins there") log("snap:fail called on, it goes " + [...visits].join());
      await settled();
      shows("called on, at the end", "plugins", true);
      // The zone opens for the trip, and closes on it.
      const toggle = () => document.querySelector("#map [data-id=engine] .zone-toggle").click();
      toggle();
      await wait(400);
      await half("shell", "core", "a zone that closes");
      toggle();
      await wait(30);
      over("a zone that closes", "engine");
      await settled();
      // The keyboard stays with it on its way, and goes to the part it was going to when it leaves.
      await go("hook");
      await settled();
      avatar("a1").focus();
      await go("shell");
      await play(0.4);
      if (document.activeElement !== avatar("a1") || !trip("a1")) log("snap:fail on its way it lost the keyboard to " + document.activeElement?.className);
      await tell();
      if (stands() || trip("a1")?.inert !== true) log("snap:fail an agent that left half way still travels: " + stands());
      if (document.activeElement !== plateOf("shell").querySelector(".plate-open")) log("snap:fail once it left the keyboard is on " + document.activeElement?.className);
      await settled();
      document.activeElement.blur();
      // Hidden half way: there at once, and nothing is drawn but the tab's title until it shows again, nor does anything move then.
      let hidden = false;
      Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
      const hide = (now) => { hidden = now; document.dispatchEvent(new Event("visibilitychange")); };
      await half("hook", "shell", "a hidden window");
      hide(true);
      over("a hidden window", "shell");
      await settled();
      const [title, sent, drew] = [document.title, window.fetch, []];
      window.fetch = (url, init) => { if (String(url).endsWith("/map_place")) drew.push("an ask for places"); return sent(url, init); };
      const drawing = new MutationObserver((all) => drew.push(...all.map(({ target }) => target.id || target.className || target.nodeName)));
      for (const id of ["groups", "strip", "map", "map-panel", "toasts"]) drawing.observe(document.getElementById(id), { subtree: true, childList: true, attributes: true, characterData: true });
      await go("window");
      __snapEmit("selected", { session: { ...rest, unseen: true }, agent: null });
      __snapEmit("sessions", [{ ...rest, unseen: true }, { ...on.window, last_touch: { ...on.window.last_touch, at: ++changes } }]);
      await wait(30);
      if (drew.length) log("snap:fail a hidden window draws " + drew.slice(0, 5).join());
      if (title !== "plotkeeper" || document.title !== "(1) plotkeeper") log("snap:fail a hidden window's title goes from " + title + " to " + document.title);
      window.fetch = sent;
      drawing.disconnect();
      hide(false);
      await wait(30);
      if (running().some((one) => !(one instanceof CSSTransition))) log("snap:fail shown again, the window animates what it missed");
      over("shown again", "window");
      await half("hook", "shell", "reduced motion");
      __still(true);
      over("reduced motion", "shell");
      await settled();
      await go("window");
      if (trips()) log("snap:fail with reduced motion it travels");
      await settled();
      over("with reduced motion", "window");
      __still(false);
      await half("hook", "shell", "a brief");
      ${openBrief()}
      await wait(30);
      if (trips() || lit("shell") || pixels("shell").length) log("snap:fail a brief leaves a trip or a light");
      log("agent trips cut ok");`, {
    map_state: { __by: "fetch", values: { true: mapState({ source }), false: mapState({ source, fog: { hook: "thin" } }) } } as never,
    map_place: Object.fromEntries(Object.entries(paths).map(([part, path]) => [path, [part]])),
    pr_brief: briefOf(storySteps()),
    select: selects([rest]),
  });
  // What the system says of motion, changed under the page.
  const snapSetup = `
    const read = window.matchMedia.bind(window), told = [];
    let still = false;
    window.matchMedia = (query) => query.includes("prefers-reduced-motion") ? { matches: still, addEventListener: (_, hook) => told.push(hook) } : read(query);
    window.__still = (now) => { still = now; told.forEach((hook) => hook()); };`;
  // The map's one-time lines are seen already: each goes away by a timer of its own, which can run out while the window is hidden.
  return { ...f, sessions: [rest], selected: { session: rest, agent: null }, storage: { "introduced-turn": "1", "introduced-mist": "1" }, snapSetup, realPointer: true, realTime: "it steps the trip, and Chrome tells of an animation's end with a drawn frame", motion: "full", snapDone: "agent trips cut ok" };
};

export const agentFixtures = {
  // The Map view busy (#311, #562): an agent on each part one works on, a Worker's among them, one that needs you, and the not placed line for
  // the one that needs Daniel (the others have no files yet, are agy, status-only Codex or ignored-only edits); a Helper with no file and a finished session never show.
  mapBusy,
  // Every look, driven through a session's own updates, and what stays the same node (#1563).
  mapAgentStates,
  // A part with more agents than seats, its count and its open list (#562).
  mapAgentList,
  // What the pointer, the keyboard, a press and a drag do on an avatar (#1563).
  mapAgentFound,
  // 28 parts with agents on eleven (#1563): the live map, its overview, the free map, and a draft's stage words beside them.
  mapAgentDense: () => mapAgentDense("live"),
  mapAgentOverview: () => mapAgentDense("overview"),
  mapAgentFree: () => mapAgentDense("free"),
  mapAgentDraft: () => mapAgentDense("draft"),
  // Agents on the topmost part, whole after Fit (#1591), without and with a line above the map.
  mapAgentTop: () => mapAgentTop(),
  mapAgentTopLine: () => mapAgentTop(true),
  // A scene of agents that move, stepped frame by frame (#1565): on the live map, on the free map, and with reduced motion.
  mapAgentTrip: () => mapAgentTrip("live"),
  mapAgentTripFree: () => mapAgentTrip("free"),
  mapAgentTripStill: () => mapAgentTrip("live", true),
  // What ends a trip, and what does not (#1565).
  mapAgentTripCut,
  // The avatars while a PR brief plays: no light, no pixels (#1563).
  mapAgentBrief,
  // A seen Your-turn orchestrator whose Workers and Helper still run (spec #999), the open list over them.
  mapNowSubagents,
} satisfies Record<string, () => Fixture>;
