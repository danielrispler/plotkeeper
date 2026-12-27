// The page's frame: the session list and its projects, a worker's log, toasts, the palette, real keys and the skip link.

import type { LogEntry, Reply, Session } from "../../ui/types.ts";
import { base, type Fixture, foldHarness } from "./base.ts";
import { list, mapState, session, subagent, withSaved } from "./fixtures-shared.ts";

/** A subagent's log pane: the subagent's line selected, its log from the stubbed `subagent_log`. */
export const logFixture = (status: string): Fixture => {
  const agent = { ...subagent("a1", "Review the diff"), agent_type: "Explore", status, ended_at: status === "running" ? null : Date.now() - 60e3 };
  const sessions = [session("s1", "#56 · Row controls", "running", { agents: [agent] })];
  const entries: LogEntry[] = [
    { kind: "prompt", text: "Review the diff on this branch and list anything that breaks the token rules.\nReport file and line." },
    { kind: "reply", text: "I'll start with the changed files, then check each style rule against the tokens." },
    { kind: "call", id: "c1", tool: "Bash", detail: "git diff --stat" },
    { kind: "result", id: "c1", text: " ui/log.ts | 30 ++++\n ui/style.css | 26 ++++\n 2 files changed", failed: false, cut: false },
    { kind: "call", id: "c2", tool: "Read", detail: "ui/missing.ts" },
    { kind: "result", id: "c2", text: "File does not exist.", failed: true, cut: false },
    { kind: "reply", text: "The diff is small. Checking the stylesheet for raw colours next." },
    { kind: "call", id: "c3", tool: "Grep", detail: "#[0-9a-f]{3,8} ui/style.css" },
    ...(status === "running" ? [] : [
      { kind: "result", id: "c3", text: Array.from({ length: 30 }, (_, i) => `ui/style.css:${i + 1}: no match`).join("\n"), failed: false, cut: false },
      { kind: "reply", text: "No raw colours: every colour in the diff is a theme token." },
    ] satisfies LogEntry[]),
  ];
  return { ...base, sessions, selected: { session: sessions[0], agent: agent.id }, subagent_log: { entries, offset: 1 } };
};

/**
 * #458: the project "⋯" menu, placed through the popover's implicit anchor as the rail's (#447): under its button and inside the window, and
 * right over it when the button is near the window's bottom edge, where the flipped case pads the list until the header sits there.
 */
export const projectMenuScript = (nearBottom: boolean) => `
    const more = named("falinks").querySelector(".project-more");
    // The list is padded until the button's bottom is 16 px over the window's, too near for the menu under it. In \`vh\`, as headless
    // Chrome's window takes its full height only at its first frame; in a style sheet, as the list's redraws reset its own style.
    ${nearBottom ? 'document.head.appendChild(document.createElement("style")).textContent = "#groups { padding-top: calc(100vh - 16px - " + more.getBoundingClientRect().bottom + "px); }"; await wait(50);' : ""}
    const menu = document.getElementById("project-actions");
    more.click();
    await wait(50);
    if (!menu.matches(":popover-open")) return log("snap:fail the menu did not open");
    const b = more.getBoundingClientRect(), m = menu.getBoundingClientRect();
    if (b.bottom > innerHeight) return log("snap:fail the button is outside the window: " + b.bottom);
    if (m.left < 0 || m.top < 0 || m.right > innerWidth || m.bottom > innerHeight) log("snap:fail the menu leaves the window: " + JSON.stringify(m));
    if (m.right < b.left || m.left > b.right) log("snap:fail the menu is not in line with its button: menu " + m.left + "–" + m.right + ", button " + b.left + "–" + b.right);
    ${nearBottom
      ? 'if (m.bottom > b.top + 0.5 || b.top - m.bottom > 16) log("snap:fail the menu is not right over its button: menu bottom " + m.bottom + ", button top " + b.top);'
      : 'if (m.top < b.bottom - 0.5 || m.top - b.bottom > 16) log("snap:fail the menu is not right under its button: menu top " + m.top + ", button bottom " + b.bottom);'}
    log("project menu at " + [m.left, m.top, m.right, m.bottom].map(Math.round) + "; button at " + [b.left, b.top, b.right, b.bottom].map(Math.round));
    // A real second click on its "⋯" closes it, as the rail's "⋯" does (#452's review).
    await __snapClick(more);
    await wait(50);
    if (menu.matches(":popover-open")) log("snap:fail a second click on its ⋯ left the menu open");
    log("project menu ok");`;

// The session list holding what Home held (#382): second lines on needs-you (its question), running (its Intention) and unseen (its last
// Headline) rows only, and "Clear landed" at the list's end while a session has landed. s2 ran `cd ui`: its folder is plotkeeper's `ui`,
// its project still plotkeeper (spec #659).
const listLines = (): Fixture => {
  const now = Date.now();
  const intention = (text: string) => ({ ...session("x", "x", "idle").transcript, intention: text });
  const sessions = [
    session("s1", "Ship PR 286", "needs_you", {
      cwd: "/w/plotkeeper", project: "/w/plotkeeper", line: "Bash gh pr merge 286",
      questions: [{ tool_use_id: "q1", agent: null, answer: "open", turn: null, questions: [{ question: "Merge PR 286 now, or wait for the snap job?", options: [] }] }],
    }),
    session("s2", "Correctness pass, #285", "running", { cwd: "/w/plotkeeper/ui", project: "/w/plotkeeper", folder_name: "ui", line: "Read ui/list.ts", transcript: intention("Checking each claim in the brief against the code it cites.") }),
    session("s3", "Snap fails in Chrome, #282", "running", { cwd: "/w/plotkeeper", project: "/w/plotkeeper", line: "Bash npm run snap", transcript: intention("Printing Chrome's own error to the snap log so a failure says why.") }),
    session("s4", "Stored fixtures, #280", "your_turn", {
      cwd: "/w/plotkeeper", project: "/w/plotkeeper", unseen: true,
      turns: [{ started_at: now - 40 * 60e3, ended_at: now - 22 * 60e3, prompt: "Load the older briefs", id: null, message: "Older stored briefs load again; the reader accepts both shapes.", checks: [], listed: [], files: null }],
    }),
    session("s5", "Archive the Tauri app, #332", "your_turn", { cwd: "/w/plotkeeper", project: "/w/plotkeeper", landed: true }),
    session("s6", "Strava-style running tracker", "your_turn", { cwd: "/w/timburr", project: "/w/timburr", line: "Done." }),
    session("s7", "Night Out Mode", "running", { cwd: "/w/fluffy", project: "/w/fluffy", line: "Edit probe.ts", transcript: intention("Building the probe for the venue list.") }),
    session("s8", "#48 · Agent deadline", "ended", { cwd: "/w/plotkeeper", project: "/w/plotkeeper", landed: true }),
  ];
  return { ...base, sessions, selected: null };
};
const listChecks = `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      const line = (id) => document.querySelector('#groups .session-row[data-key="' + id + ' "] .l2')?.textContent ?? null;
      const want = { s1: "Merge PR 286 now, or wait for the snap job?", s2: "Checking each claim in the brief against the code it cites.", s4: "Older stored briefs load again; the reader accepts both shapes.", s5: null, s6: null };
      for (const [id, text] of Object.entries(want)) if (line(id) !== text) log("snap:fail " + id + "'s second line: " + line(id));
      const second = document.querySelector('#groups .session-row[data-key="s2 "] .l2');
      if (getComputedStyle(second).fontSize !== "11.5px" || getComputedStyle(second.querySelector(".row-step")).textOverflow !== "ellipsis") log("snap:fail a second line is not 11.5px cut with an ellipsis");
      if (getComputedStyle(document.querySelector("#groups .logo")).width !== "12px") log("snap:fail the list's logo is not 12px");
      const clear = () => document.querySelector(".list .clear-landed");`;
export const listSecondLines = (): Fixture => ({
  ...listLines(),
  snapScript: `${listChecks}
      if (!clear() || clear().textContent !== "Clear landed") log("snap:fail no Clear landed at the list's end");
      // A session whose folder changed to a subfolder stays under its project (spec #659).
      const heads = [...document.querySelectorAll("#groups .project-head .name")].map((name) => name.textContent).join();
      if (heads !== "plotkeeper,timburr,fluffy") log("snap:fail the project headers: " + heads);
      const group = document.querySelector('#groups .session-row[data-key="s2 "]')?.closest(".project");
      if (group?.querySelector(".project-head .name")?.textContent !== "plotkeeper") log("snap:fail the session that ran cd ui left plotkeeper");
      const probe = document.body.appendChild(document.createElement("span"));
      probe.style.color = "var(--faint)";
      const faint = getComputedStyle(probe).color;
      probe.remove();
      if (clear() && getComputedStyle(clear()).color !== faint) log("snap:fail Clear landed is not faint, " + faint + ": " + getComputedStyle(clear()).color);`,
});
/**
 * Clear landed pressed: the landed row is hidden, the toast offers Undo, and Undo brings it back; pressed again for the screenshot.
 * The strip and the tab's title follow at once too: the cleared session, unseen here, leaves both.
 */
export const listClearLanded = (): Fixture => ({
  ...listLines(),
  sessions: (listLines().sessions as Session[]).map((s) => (s.id === "s5" ? { ...s, unseen: true } : s)),
  snapScript: `${listChecks}
      const title = document.title;
      if (!document.querySelector('#strip [data-key="strip s5"]')) log("snap:fail the landed session is not in the strip before Clear landed");
      clear().click();
      await wait(100);
      if (line("s5") !== null || document.querySelector('#groups .session-row[data-key="s5 "]')) log("snap:fail the landed row is still shown after Clear landed");
      if (document.querySelector('#strip [data-key="strip s5"]')) log("snap:fail the landed session is still in the strip after Clear landed");
      if (document.title === title) log("snap:fail the tab's title still counts the cleared session: " + title);
      if (clear()) log("snap:fail Clear landed shows with nothing landed left");
      const toast = document.getElementById("clear-toast");
      if (toast.hidden || !/Cleared 1 landed/.test(toast.textContent) || !/Undo/.test(toast.textContent)) log("snap:fail the toast: " + toast.textContent);
      toast.querySelector("button").click();
      await wait(100);
      if (!document.querySelector('#groups .session-row[data-key="s5 "]') || !clear()) log("snap:fail Undo did not bring the landed row back");
      clear().click();
      await wait(100);
      log("cleared ok");`,
});
/**
 * Frame mode (spec #893): \`await __snapFrame(holdMs)\` keeps the page as it is now as a frame that holds \`holdMs\` when the run has a frames
 * folder (SNAP_FRAMES), and resolves at once, capturing nothing, when it has none. The demo draws two frames, a mark's colour changed between.
 */
export const snapFrames = (): Fixture => ({
  ...base,
  snapScript: `
      const mark = Object.assign(document.createElement("div"), { textContent: "frame" });
      mark.style.cssText = "position:fixed;top:0;left:0;padding:40px;background:#c33;color:#fff;font:32px sans-serif";
      document.body.append(mark);
      await __snapFrame(500);
      mark.style.background = "#36c";
      await __snapFrame(1500);
      mark.remove();
      log("frames ok");`,
  snapDone: "frames ok", budget: 8000,
});

/**
 * Real keys (#454): \`await __snapKey(key)\` presses a key as Chrome's own input, so Tab moves focus and Esc closes a native popover, which a
 * synthetic KeyboardEvent does neither of. From the page's start, Tab reaches the page's first control and Shift+Tab leaves it; Enter
 * and Space press a focused button; the arrows and modified keys and pointer gestures reach the page as trusted events; Esc closes an open popover.
 */
export const snapRealKeys = (): Fixture => ({
  ...base,
  realTime: "on GitHub's Macs its virtual time can stop in the middle of a press",
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      const press = async (key) => { await __snapKey(key); await wait(50); };
      const named = (node) => node?.id || node?.tagName;
      document.activeElement?.blur();
      // The page's first control is the skip link (#461).
      const first = document.querySelector("a.skip-link");
      if (!first) return log("snap:fail the page has no skip link");
      await press("Tab");
      if (document.activeElement !== first) log("snap:fail Tab from the page's start focused " + named(document.activeElement) + ", not the skip link");
      await press("Shift+Tab");
      if (document.activeElement === first) log("snap:fail Shift+Tab left focus on the skip link");
      // A button made for the check, taken out again before the hover check runs.
      const button = Object.assign(document.createElement("button"), { type: "button", textContent: "Pressed" });
      const clicks = [];
      button.addEventListener("click", (event) => clicks.push(event.isTrusted));
      document.body.append(button);
      button.focus();
      await press("Enter");
      await press("Space");
      button.remove();
      if (clicks.join() !== "true,true") log("snap:fail Enter and Space on a focused button clicked it " + clicks.join() + " (trusted per click)");
      const flags = (event) => [event.isTrusted, event.metaKey, event.ctrlKey, event.shiftKey].join("/");
      const keys = [];
      const heard = (event) => keys.push([event.type, event.key, flags(event)].join(":"));
      document.addEventListener("keydown", heard);
      document.addEventListener("keyup", heard);
      const keyChecks = [
        ["ArrowUp", "ArrowUp", "true/false/false/false"],
        ["ArrowDown", "ArrowDown", "true/false/false/false"],
        ["ArrowLeft", "ArrowLeft", "true/false/false/false"],
        ["ArrowRight", "ArrowRight", "true/false/false/false"],
        ["Cmd+A", "a", "true/true/false/false"],
        ["Ctrl+A", "a", "true/false/true/false"],
        ["ArrowRight", "ArrowRight", "true/false/false/false"],
      ];
      for (const [input, key, expected] of keyChecks) {
        keys.length = 0;
        try { await press(input); }
        catch (error) { log("snap:fail " + input + " did not reach Chrome: " + error.message); continue; }
        if (keys.join() !== "keydown:" + key + ":" + expected + ",keyup:" + key + ":" + expected) {
          log("snap:fail " + input + " reached the page as " + keys.join());
        }
      }
      document.removeEventListener("keydown", heard);
      document.removeEventListener("keyup", heard);
      const menu = document.getElementById("project-actions");
      menu.showPopover();
      if (!menu.matches(":popover-open")) return log("snap:fail the popover did not open");
      await press("Escape");
      if (menu.matches(":popover-open")) log("snap:fail Esc left the popover open");
      const target = document.createElement("button");
      target.type = "button";
      target.textContent = "Pointer input";
      target.style.cssText = "position:fixed;top:100px;left:100px;width:160px;height:80px;z-index:10000";
      document.body.append(target);
      const pointer = [];
      const events = ["pointermove", "pointerdown", "pointerup", "click"];
      for (const type of events) {
        target.addEventListener(type, (event) => {
          if (event.type !== "pointermove" || event.buttons) pointer.push([event.type, flags(event)].join(":"));
        });
      }
      const checkPointer = async (name, gesture, types, expected) => {
        pointer.length = 0;
        try { await gesture(); }
        catch (error) { log("snap:fail " + name + " did not complete: " + error.message); return; }
        const received = pointer.map((event) => event.split(":")[0]);
        if (received.join() !== types.join() || pointer.some((event) => !event.endsWith(":" + expected))) {
          log("snap:fail " + name + " reached the page as " + pointer.join());
        }
      };
      const click = ["pointerdown", "pointerup", "click"];
      await checkPointer("Cmd-click", () => __snapClick(target, { metaKey: true }), click, "true/true/false/false");
      // macOS Chromium treats Ctrl-click as a context-menu gesture after sending the pointer events.
      const ctrlClick = navigator.userAgent.includes("Macintosh") ? click.slice(0, 2) : click;
      await checkPointer("Ctrl-click", () => __snapClick(target, { ctrlKey: true }), ctrlClick, "true/false/true/false");
      const drag = ["pointerdown", ...Array(8).fill("pointermove"), "pointerup", "click"];
      await checkPointer("Shift-drag", () => __snapDrag(target, 32, 0, { shiftKey: true }), drag, "true/false/false/true");
      await checkPointer("split Shift-drag", () => __snapDrag(target, 32, 0, { shiftKey: true }, async () => {}), drag, "true/false/false/true");
      await checkPointer("unmodified click", () => __snapClick(target), click, "true/false/false/false");
      target.remove();
      if (navigator.platform !== "Linux x86_64" || (navigator.userAgentData && navigator.userAgentData.platform !== "Linux")) {
        log("snap:fail the fixture did not override the app's shortcut platform");
      }
      log("keys ok");`,
  realKeys: true, realPointer: true, platform: "linux", snapDone: "keys ok",
});

/**
 * What's new (#527): a page that last showed 0.1.2 opens on 0.2.0, so one toast says "Updated to 0.2.0" with a link to that
 * version's GitHub Release, and the new version is stored; its × closes it. The screenshot is the toast open.
 */
export const whatsNewToast = (): Fixture => ({
  ...list(),
  storage: { "shown-version": "0.1.2" },
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      await wait(300);
      const toast = document.getElementById("whats-new-toast");
      if (!toast.matches(":popover-open") || !document.getElementById("toasts").contains(toast)) return log("snap:fail the what's-new toast is not an open popover in the region");
      if (!toast.textContent.includes("Updated to 0.2.0")) log("snap:fail the toast says " + toast.textContent);
      const link = toast.querySelector("a");
      if (link?.textContent !== "What's new" || link.href !== "https://github.com/danielrispler/plotkeeper/releases/tag/v0.2.0") log("snap:fail the link: " + link?.outerHTML);
      if (!toast.querySelector("[aria-label=Dismiss]")) log("snap:fail the toast has no ×");
      if (localStorage.getItem("shown-version") !== "0.2.0") log("snap:fail the shown version is " + localStorage.getItem("shown-version"));
      log("whats new ok");`,
  snapDone: "whats new ok",
});
/**
 * The saved diffs' question: a notice with both buttons, neither focused, for the project on screen, which stays until answered. The
 * screenshot is the question.
 */
export const savedDiffsQuestion = (): Fixture => ({
  ...list(),
  // A loaded map: the question waits while a first map's screen shows.
  map_state: mapState(),
  saved_diffs: { ask: true, found: true },
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      await wait(600);
      const toast = document.getElementById("saved-diffs-toast");
      if (!toast.matches(":popover-open")) return log("snap:fail the question is not open");
      const said = toast.querySelector("p").textContent;
      if (!said.startsWith("Delete the diffs plotkeeper saved in ")) return log("snap:fail the question says " + said);
      const buttons = [...toast.querySelectorAll("button")].filter((button) => button.checkVisibility());
      if (buttons.map((button) => button.textContent).join("/") !== "Delete saved diffs/Keep them") return log("snap:fail the buttons: " + buttons.map((button) => button.textContent));
      if (buttons.includes(document.activeElement)) log("snap:fail a button was focused");
      log("saved diffs ok");`,
  snapDone: "saved diffs ok",
});
/**
 * The install line (#885): before Chrome says it can install (`beforeinstallprompt`) the top bar has none; after it, from the second day of use, one quiet line with
 * Install and ×. The screenshot is the line shown. Its presses are the page test's (`app-window.test.mjs`).
 */
export const installHint = (): Fixture => ({
  ...list(),
  storage: { "first-day": "2026-01-01" },
  contrast: true,
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      const line = document.getElementById("install-hint");
      if (!line.hidden) return log("snap:fail the install line shows before Chrome offers it");
      await wait(300);
      const first = Object.assign(new Event("beforeinstallprompt", { cancelable: true }), { prompt: async () => {} });
      window.dispatchEvent(first);
      await wait(50);
      if (!first.defaultPrevented || line.hidden) return log("snap:fail the line did not show after the offer");
      if (!line.textContent.startsWith("Install plotkeeper as an app: its own window and a Dock badge")) log("snap:fail the line says " + line.textContent);
      const box = line.getBoundingClientRect();
      if (box.height > 34) log("snap:fail the line is " + box.height + " px tall, over the bar's 34");
      if (document.querySelector(".top").scrollWidth > document.querySelector(".top").clientWidth) log("snap:fail the bar overflows");
      log("install hint ok");`,
  snapDone: "install hint ok",
});
/** The port line (#885): the page is on a port other than 47800, so the top bar says an installed app window opens 47800. */
export const portLine = (): Fixture => ({
  ...list(),
  portLine: true,
  contrast: true,
  snapScript: `
      const line = document.getElementById("port-line");
      if (line.hidden || line.textContent !== "plotkeeper is on port " + location.port + ": an installed app window opens 47800") return log("snap:fail the port line is " + line.hidden + " " + line.textContent);
      log("port line ok");`,
  snapDone: "port line ok",
});
/**
 * The toasts from the keyboard (#457): the needs-you, the note and the Clear toasts open at once in the Notifications region, apart.
 * A real press on Undo leaves the focus where it was. From the control before the region, a real Tab reaches each main action and
 * each ×; a real Enter on a × closes its toast and puts the focus on the next toast, and the last one hands it back. A modal dialog
 * holds the toasts back until it closes. A real Enter on the note and on the needs-you toast runs their action.
 */
export const toastKeys = (): Fixture => {
  // The needs-you toast's session has a terminal, so its toast carries "Open in Herdr" beside its main button (#881).
  const herdr = { bundle: "dev.herdr.app", program: "ghostty", herdr: "t10y", app: "Herdr" };
  const sessions = (list().sessions as Session[]).map((s) => (s.state === "needs_you" ? { ...s, terminal: herdr } : s));
  const blocked = { ...sessions[1], id: "s5" };
  return {
    ...list(),
    sessions,
    select: { __by: "id", values: Object.fromEntries([...sessions, blocked].map((s) => [s.id, { session: s, agent: null }])) },
    snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      const press = async (key) => { await __snapKey(key); await wait(30); };
      const byId = (id) => document.getElementById(id);
      const open = (id) => byId(id).matches(":popover-open");
      const name = (node) => (node?.closest(".toast")?.id ?? node?.id ?? node?.tagName) + " " + (node?.getAttribute?.("aria-label") ?? node?.textContent);
      document.querySelector(".list .clear-landed").click();
      await wait(50);
      document.dispatchEvent(new KeyboardEvent("keydown", { code: "Enter", key: "Enter", metaKey: true, shiftKey: true, bubbles: true }));
      await wait(100);
      window.__snapEmit("finished", ["s4"]);
      await wait(50);
      const region = byId("toasts");
      if (region.tagName !== "SECTION" || region.getAttribute("aria-label") !== "Notifications") log("snap:fail the toasts' region is not named Notifications");
      for (const id of ["toast", "note-toast", "clear-toast"]) if (!open(id) || !region.contains(byId(id))) return log("snap:fail #" + id + " is not an open popover in the region");
      const boxes = ["toast", "note-toast", "clear-toast"].map((id) => byId(id).getBoundingClientRect());
      const apart = (a, b) => a.bottom <= b.top || b.bottom <= a.top || a.right <= b.left || b.right <= a.left;
      if (!apart(boxes[0], boxes[1]) || !apart(boxes[0], boxes[2]) || !apart(boxes[1], boxes[2])) log("snap:fail two toasts overlap: " + boxes.map((b) => [b.left, b.top, b.right, b.bottom].map(Math.round)).join(" | "));
      const [main, jumpBox, close] = ["toast-main", "toast-jump", "[aria-label=Dismiss]"].map((c) => byId("toast").querySelector(c[0] === "[" ? c : "." + c)?.getBoundingClientRect());
      if (!jumpBox || !(main.right <= jumpBox.left + 0.5 && jumpBox.right <= close.left + 0.5) || jumpBox.top < boxes[0].top || jumpBox.bottom > boxes[0].bottom) log("snap:fail the toast's jump is not between its main button and its ×: " + [main.right, jumpBox?.left, jumpBox?.right, close.left].map(Math.round));
      if (boxes[1].top < boxes[0].bottom) log("snap:fail the note is not under the needs-you toast");
      const before = Object.assign(document.createElement("button"), { type: "button", textContent: "Before" });
      // The probe's own hint, as the hover rule asks of every control (spec #582).
      const beforeHint = Object.assign(document.createElement("div"), { id: "before-hint", textContent: "Where the focus was" });
      beforeHint.setAttribute("popover", "hint");
      document.body.append(beforeHint);
      before.setAttribute("interestfor", "before-hint");
      region.before(before);
      // A real press on Undo acts and leaves the focus where it was; Clear landed again brings the toast back.
      before.focus();
      await __snapClick(byId("clear-toast").querySelector("button"));
      await wait(50);
      if (open("clear-toast")) log("snap:fail the press on Undo did not undo");
      if (document.activeElement !== before) log("snap:fail a press on Undo moved the focus to " + name(document.activeElement));
      document.querySelector(".list .clear-landed").click();
      await wait(50);
      for (const id of ["toast", "note-toast", "clear-toast"]) if (!open(id)) return log("snap:fail #" + id + " is not open once the Clear toast shows again");
      before.focus();
      // The open toasts' buttons: a toast with nothing to say stays hidden with its × in it, and Tab passes it by.
      const buttons = [...region.querySelectorAll(".toast:popover-open button")];
      const reached = [];
      for (let i = 0; i < buttons.length; i++) {
        await press("Tab");
        reached.push(document.activeElement);
      }
      if (reached.some((node, i) => node !== buttons[i])) log("snap:fail Tab reached " + reached.map(name).join(", ") + ", not " + buttons.map(name).join(", "));
      // The note's × from the keyboard: the focus goes to the next toast, the Clear toast's Undo.
      byId("note-toast").querySelector("[aria-label=Dismiss]").focus();
      await press("Enter");
      if (open("note-toast")) log("snap:fail Enter on the note's × left it open");
      if (document.activeElement !== byId("clear-toast").querySelector("button")) log("snap:fail after the note's × the focus is on " + name(document.activeElement));
      byId("clear-toast").querySelector("[aria-label=Dismiss]").focus();
      await press("Enter");
      if (open("clear-toast")) log("snap:fail Enter on the Clear toast's × left it open");
      if (document.activeElement !== byId("toast").querySelector("button")) log("snap:fail after the Clear toast's × the focus is on " + name(document.activeElement));
      await press("Tab");
      const jump = document.activeElement;
      if (jump !== byId("toast").querySelector(".toast-jump") || jump.textContent !== "Open in Herdr") log("snap:fail the needs-you toast's second stop is " + name(jump));
      await press("Tab");
      await press("Enter");
      if (open("toast")) log("snap:fail Enter on the needs-you toast's × left it open");
      if (document.activeElement !== before) log("snap:fail after the last toast's × the focus is on " + name(document.activeElement) + ", not where it was");
      // A modal dialog holds a new note back until it closes.
      const dialog = byId("hide-dialog");
      dialog.showModal();
      window.__snapEmit("finished", ["s4"]);
      await wait(50);
      if (open("note-toast")) log("snap:fail the note showed over a modal dialog");
      dialog.close();
      await wait(50);
      if (!open("note-toast")) return log("snap:fail the note did not show once the dialog closed");
      // Enter on the note selects its session.
      before.focus();
      await press("Tab");
      await press("Enter");
      if (open("note-toast") || document.body.dataset.panel !== "story") log("snap:fail Enter on the note did not open its session: panel " + document.body.dataset.panel);
      // A real Esc in Hide's question closes the question alone, and the story under it stays.
      byId("hide").click();
      await wait(50);
      await press("Escape");
      await wait(50);
      if (dialog.open) log("snap:fail a real Esc did not close Hide's question");
      if (document.body.dataset.panel !== "story") log("snap:fail a real Esc in Hide's question also closed the story: panel " + document.body.dataset.panel);
      // Enter on the needs-you toast of a new block jumps to it and leaves focus mode.
      window.__snapEmit("sessions", ${JSON.stringify([...sessions, blocked])});
      await wait(50);
      if (!open("toast")) return log("snap:fail no needs-you toast for the new block");
      before.focus();
      await press("Tab");
      await press("Enter");
      if (document.body.dataset.layout === "focus") log("snap:fail Enter on the needs-you toast did not leave focus mode");
      log("toasts ok");`,
    realKeys: true,
    realPointer: true,
    snapDone: "toasts ok",
  };
};

/**
 * The palette (#458): a real Esc, a real click outside it and its close button each close it with focus back on the element that had it
 * before ⌘⇧P; its filter is a combobox whose real ↓ moves `aria-activedescendant` to an option, and no row is a pressed button.
 */
export const paletteFocus = (): Fixture => ({
  ...list(),
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      const palette = document.getElementById("palette");
      const before = document.getElementById("settings-button");
      const named = (node) => node?.id || node?.className || node?.tagName;
      const open = async () => {
        before.focus();
        document.dispatchEvent(new KeyboardEvent("keydown", { code: "KeyP", key: "P", metaKey: true, shiftKey: true, bubbles: true }));
        await wait(100);
        if (!palette.matches(":popover-open")) log("snap:fail the palette did not open as a popover");
      };
      const back = (how) => {
        if (palette.checkVisibility()) log("snap:fail " + how + " left the palette open");
        if (document.activeElement !== before) log("snap:fail after " + how + " focus is on " + named(document.activeElement) + ", not the settings button");
      };
      await open();
      const field = palette.querySelector("input");
      if (field?.getAttribute("role") !== "combobox") log("snap:fail the filter's role is " + field?.getAttribute("role"));
      const list = document.getElementById(field?.getAttribute("aria-controls"));
      if (list?.getAttribute("role") !== "listbox") log("snap:fail the filter controls " + named(list) + ", not a listbox");
      if (palette.querySelector("[aria-pressed]")) log("snap:fail a palette row carries aria-pressed");
      await __snapKey("ArrowDown");
      await wait(50);
      const active = document.getElementById(field?.getAttribute("aria-activedescendant"));
      if (active?.getAttribute("role") !== "option") log("snap:fail after ↓ the active descendant is " + named(active) + ", not an option");
      if (active && active !== list?.children[1]) log("snap:fail ↓ did not move to the second row");
      await __snapKey("Escape");
      await wait(100);
      back("a real Esc");
      await open();
      await __snapClick(document.querySelector(".bar-project") ?? document.querySelector("header.top"));
      await wait(100);
      back("an outside click");
      // A real click on a focusable control outside closes it and leaves the focus on that control (#452's review).
      await open();
      const outside = Object.assign(document.createElement("input"), { name: "outside", autocomplete: "off" });
      outside.setAttribute("aria-label", "A field outside the palette");
      document.querySelector("header.top").append(outside);
      await __snapClick(outside);
      await wait(100);
      if (palette.checkVisibility()) log("snap:fail a click on a field outside left the palette open");
      if (document.activeElement !== outside) log("snap:fail after a click on a field outside focus is on " + named(document.activeElement) + ", not the field");
      outside.remove();
      await open();
      const close = palette.querySelector('button[aria-label="Close"]');
      if (!close?.checkVisibility()) return log("snap:fail the palette has no visible close button");
      await __snapClick(close);
      await wait(100);
      back("the close button");
      log("palette ok");`,
  realKeys: true, realPointer: true, snapDone: "palette ok",
});

/**
 * The page's structure (#461): from the page's start the first real Tab reaches "Skip to the map", shown, and a real Enter on it puts
 * the focus in the map, the page's one `main`.
 */
export const skipLink = (): Fixture => ({
  ...list(),
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      const named = (node) => node ? node.tagName + (node.id ? "#" + node.id : "") + " " + JSON.stringify((node.textContent ?? "").trim().slice(0, 30)) : "nothing";
      await __snapKey("Tab");
      await wait(50);
      const link = document.activeElement;
      if (link?.textContent !== "Skip to the map") return log("snap:fail the first Tab focused " + named(link) + ", not the skip link");
      const box = link.getBoundingClientRect();
      if (box.bottom <= 0 || box.top >= innerHeight || box.width < 24) log("snap:fail the focused skip link is not on screen: " + JSON.stringify(box));
      await __snapKey("Enter");
      await wait(50);
      const main = document.querySelector("main");
      if (!main?.contains(document.activeElement)) return log("snap:fail Enter on the skip link focused " + named(document.activeElement) + ", not the map");
      log("skip link ok");`,
  realKeys: true, snapDone: "skip link ok",
});

/** At 1000x800 (`…Narrow`) with the story panel open, the empty map's prompt sits beside the panel, not under it (#462). */
export const listNarrow = (): Fixture => ({
  ...list(),
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      await wait(500);
      const panel = document.getElementById("map-panel"), draft = document.querySelector("#map .map-draft");
      if (panel.hidden || !draft) return log("snap:fail the story panel or the empty map's prompt is not shown");
      const a = panel.getBoundingClientRect(), b = draft.getBoundingClientRect();
      if (a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom) log("snap:fail the prompt (" + Math.round(b.left) + "–" + Math.round(b.right) + ") is under the left panel (" + Math.round(a.left) + "–" + Math.round(a.right) + ")");
      log("narrow ok");`,
  snapDone: "narrow ok",
});

/** A call's result scrolls on its own, so it takes focus with a name (#462). */
export const logDone = () => ({
  ...logFixture("completed"),
  snapScript: `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    await wait(300);
    const results = [...document.querySelectorAll(".log-result")];
    if (!results.length) return log("snap:fail the log shows no call's result");
    for (const result of results) if (result.tabIndex !== 0 || !result.getAttribute("aria-label")) log("snap:fail a call's result takes no focus or has no name: " + result.outerHTML.slice(0, 80));
    ${foldHarness}
    const again = await (await fetch("/api/selected")).json();
    // Each read on brings one new reply, as a running log's does.
    const real = window.fetch;
    let offset = 1;
    window.fetch = async (url, init) => String(url).endsWith("/api/subagent_log")
      ? { ok: true, status: 200, json: async () => ({ entries: [{ kind: "reply", text: "Still reading." }], offset: ++offset }) }
      : real(url, init);
    // The server sends the selection again, and the panel's log reads on.
    const readOn = () => __snapEmit("selected", again);
    await foldHolds("a call's result", () => document.querySelector(".subagent-log details.log-call"), readOn);
    window.fetch = real;
    log("log ok");`,
  snapDone: "log ok",
});
/**
 * A running subagent's log in the left panel reads on when the server sends the selection again (#1643): it opens at its bottom and follows
 * it, stays where it was scrolled to, keeps an open result as it was left, misses nothing when two sends come close together, and says so
 * when the subagent ends.
 */
export const logFollows = (): Fixture => {
  const running = logFixture("running");
  const replies = (from: string, count: number): LogEntry[] => Array.from({ length: count }, (_, i) => ({ kind: "reply", text: `${from} ${i + 1}` }));
  const listed = running.sessions as Session[];
  const ended = listed.map((each) => ({ ...each, agents: each.agents.map((agent) => ({ ...agent, status: "completed", ended_at: Date.now() })) }));
  const reads = {
    // The first call's title wraps while it runs and takes one line once it has its result, in the third read.
    0: { entries: [{ kind: "call", id: "c0", tool: "Bash", detail: "grep -rn a-long-pattern ".repeat(12) }, ...replies("Opening reply", 60), { kind: "call", id: "c1", tool: "Bash", detail: "npm test" }], offset: 1 },
    1: { entries: [{ kind: "result", id: "c1", text: Array.from({ length: 60 }, (_, i) => `line ${i + 1}`).join("\n"), failed: false, cut: false }, ...replies("Second read", 5)], offset: 2 },
    2: { entries: [{ kind: "result", id: "c0", text: "none", failed: false, cut: false }, ...replies("Third read", 5)], offset: 3 },
    3: { entries: replies("Fourth read", 5), offset: 4 },
    // The server is slow here, so the next send comes before this read's answer.
    4: { __delay: 100, value: { entries: replies("Fifth read", 1), offset: 5 } },
    5: { entries: replies("Sixth read", 1), offset: 6 },
    6: { entries: [], offset: 6 },
  };
  return {
    ...running,
    subagent_log: { __by: "offset", values: reads } as unknown as Reply<"subagent_log">,
    snapScript: `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    const again = await (await fetch("/api/selected")).json();
    const box = () => document.querySelector("#map-panel .subagent-log");
    const has = (words) => box().textContent.includes(words);
    const scroller = () => { for (let at = box(); at; at = at.parentElement) if (at.scrollHeight > at.clientHeight && getComputedStyle(at).overflowY === "auto") return at; };
    const atBottom = () => box().lastElementChild.getBoundingClientRect().bottom <= document.getElementById("map-panel").getBoundingClientRect().bottom;
    const sent = async () => { __snapEmit("selected", again); await wait(50); };
    await wait(300);
    if (!scroller()) return log("snap:fail the log does not scroll in the panel");
    if (!atBottom()) log("snap:fail a running log does not open at its bottom");
    // A computed colour names its alpha only when it is not opaque.
    if (/rgba|\\//.test(getComputedStyle(box().querySelector("header")).backgroundColor)) log("snap:fail the log's entries show through its header");
    scroller().scrollTop = scroller().scrollHeight;
    await sent();
    if (!has("Second read 5")) return log("snap:fail the selection sent again shows no new entries");
    if (!atBottom()) log("snap:fail a log at its bottom does not follow the new entries");
    // An open result, scrolled and holding the focus, is left as it is.
    const fold = () => [...box().querySelectorAll("details.log-call")].find((each) => each.textContent.includes("npm test")), result = () => fold().querySelector(".log-result");
    fold().querySelector("summary").click();
    await wait(20);
    result().scrollTop = 30;
    result().focus();
    scroller().scrollTop = 600;
    await wait(50);
    const beside = [...box().querySelectorAll(".log-reply")].find((each) => each.textContent === "Opening reply 20");
    const at = beside.getBoundingClientRect().top;
    await sent();
    if (!has("Third read 5")) log("snap:fail the third read's entries do not show");
    const moved = beside.getBoundingClientRect().top - at;
    if (!beside.isConnected || Math.abs(moved) > 1) log("snap:fail the text read in a log scrolled up moved by " + moved + " px");
    if (!fold().open) log("snap:fail an open result shut when the log read on");
    if (result().scrollTop !== 30) log("snap:fail an open result scrolled from 30 to " + result().scrollTop + " when the log read on");
    if (document.activeElement !== result()) log("snap:fail an open result lost the focus when the log read on");
    // A row that takes the focus comes out from under the header.
    const summary = box().querySelector("details.log-call summary");
    scroller().scrollTop += summary.getBoundingClientRect().top - box().getBoundingClientRect().top - 20;
    summary.focus();
    if (summary.getBoundingClientRect().top < box().querySelector("header").getBoundingClientRect().bottom) log("snap:fail the header hides the row that has the focus");
    scroller().scrollTop = scroller().scrollHeight;
    await sent();
    if (!has("Fourth read 5") || !atBottom()) log("snap:fail a log back at its bottom does not follow again");
    // Two sends, the second before the first one's read is back.
    __snapEmit("selected", again);
    await sent();
    await wait(200);
    if (!has("Fifth read 1") || !has("Sixth read 1")) log("snap:fail the later of two close sends is lost");
    if (box().textContent.split("Fifth read 1").length !== 2) log("snap:fail an entry shows twice");
    // The subagent ends with nothing more in its log.
    const ended = ${JSON.stringify(ended)};
    __snapEmit("sessions", ended);
    __snapEmit("selected", { session: ended[0], agent: again.agent });
    await wait(50);
    if (!box().querySelector(".log-meta").textContent.endsWith("done")) log("snap:fail the header of an ended subagent says " + box().querySelector(".log-meta").textContent);
    // The log opened twice in a row: the panel's second box is filled too.
    const { showPanel } = await import("./panel.js");
    for (let i = 0; i < 2; i++) showPanel({ kind: "log", session: again.session.id, agent: again.agent });
    await wait(100);
    if (!has("Opening reply 1")) log("snap:fail a log opened twice in a row is empty");
    else if (scroller().scrollTop !== 0) log("snap:fail an ended log does not open at its top");
    log("log follows ok");`,
    snapDone: "log follows ok",
  };
};
/** The palette open (#220), so the hover check reaches its rows. */
export const paletteOpen = () => {
  const snapScript = `document.dispatchEvent(new KeyboardEvent("keydown", { code: "KeyP", key: "P", metaKey: true, shiftKey: true, bubbles: true }));
    await new Promise((done) => setTimeout(done, 300));
    if (!document.querySelector("#palette .row")) log("snap:fail the palette did not open");`;
  return { ...list(), snapScript };
};
/** The list with each agent's logo in each state (#158): Claude, agy, Codex and an agent with no mark of its own. */
export const logos = () => {
  const agy = { capabilities: { agent: "agy", asks: false, background_tasks: false, replies: false, permission_mode: false, durations: false, transcript_version: false, transcript_model: false, context: false, turn_trees: false }, model: "gemini-3.8-flash-high" };
  const other = (agent: string): Partial<Session> => ({ capabilities: { ...agy.capabilities, agent } });
  const sessions = [
    session("s1", "#56 · Row controls", "running", { transcript: { ...session("x", "x", "idle").transcript, context: { tokens: 90000 } } }),
    session("s2", "agy · Name from the prompt", "needs_you", agy),
    session("s3", "#54 · Subagent terminal", "your_turn", { unseen: true }),
    session("s4", "codex · plotkeeper", "running", other("codex")),
    session("s5", "aider · plotkeeper", "your_turn", other("aider")),
    session("s7", "#55 · Delete default", "idle", agy),
  ];
  // The idle group is folded by default: open it, so the idle rows show.
  const snapScript = `[...document.querySelectorAll("summary, button")].find((el) => /^Idle/.test(el.textContent.trim()))?.click();
    ${foldHarness}
    const again = await (await fetch("/api/sessions")).json();
    await foldHolds("the idle sessions", () => document.querySelector("#groups details"), () => __snapEmit("sessions", again));`;
  return { ...base, sessions, selected: { session: sessions[1], agent: null }, snapScript };
};
/** The main-page settings and server toasts, with the session rail closed. */
export const noticeErrors = (): Fixture => ({
  ...list(),
  selected: null,
  settings_files: { settings: "{ bad", keymap: "{ bad" },
  appErrors: [{ message: "session metadata could not be read", save: false }],
  snapScript: `
    await new Promise((r) => setTimeout(r, 200));
    const settings = document.getElementById("settings-toast");
    const server = document.getElementById("server-toast");
    if (!settings.matches(":popover-open") || !settings.textContent.includes("settings.json: ") || !settings.textContent.includes("keymap.json: ")) log("snap:fail missing settings or keymap error");
    if (!server.matches(":popover-open") || server.querySelector("p")?.textContent !== "Something went wrong in plotkeeper.") log("snap:fail missing server error");
    if (server.querySelector("pre")?.textContent !== "session metadata could not be read") log("snap:fail missing diagnostic");
    log("notice errors ok");`,
  snapDone: "notice errors ok",
});

/** One failed save, toggling its native disclosure for the Details picture. */
export const failedSave = (open: boolean): Fixture => {
  const error = { message: "save_cards: the card store did not save\nNo space left on device (os error 28)", save: true };
  return {
    ...list(),
    selected: null,
    map_state: mapState(),
    appErrors: [error],
    snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      await wait(200);
      const toast = document.getElementById("server-toast");
      const details = toast.querySelector("details");
      if (!toast.matches(":popover-open") || toast.querySelector("p")?.textContent !== "plotkeeper could not save some data. Check disk space and folder permissions.") return log("snap:fail missing failed save");
      if (details.open || details.querySelector("pre").textContent !== ${JSON.stringify(error.message)}) return log("snap:fail wrong failed-save details");
      ${open ? 'details.querySelector("summary").click();' : ""}
      __snapEmit("server-error", ${JSON.stringify(error)});
      await wait(50);
      if (details.open !== ${open} || toast.querySelectorAll("details").length !== 1) log("snap:fail a repeat changed the disclosure");
      if (document.body.dataset.panel === "story") log("snap:fail the story is open");
      const box = toast.getBoundingClientRect();
      if (box.left < 0 || box.right > innerWidth || box.bottom > innerHeight) log("snap:fail the failed save is clipped");
      log("failed save ok");`,
    snapDone: "failed save ok",
  };
};
/** A store file did not read at the start (#912): the page asks for the notice at load and shows it in the reply toast. */
export const storeMoved = () => {
  const notice = "plotkeeper could not read a store file and started with it empty. It is kept as /Users/daniel/Library/Application Support/plotkeeper/summaries.unreadable-1764424800000.json: to restore it, stop plotkeeper, mend it and take `.unreadable-<ms>` out of its name.";
  const snapScript = `
    await new Promise((r) => setTimeout(r, 100));
    const line = document.querySelector("#reply-toast p");
    if (!line.checkVisibility() || line.textContent !== ${JSON.stringify(notice)}) log("snap:fail the store notice: " + line.textContent);
    log("store moved ok");`;
  return { ...list(), store_notice: notice, snapScript, snapDone: "store moved ok" };
};
/**
 * No harness wired (#437): a first start declined, so no sessions and no story open; the base Map view still shows the
 * not-recording line, naming `plotkeeper install`.
 */
export const notRecording = () => ({
  ...base,
  wired: { wired: false, blocked: null, agents: [] },
  snapScript: recordingLine("Not recording: no agent is connected. Run plotkeeper install in a terminal."),
});

function recordingLine(expected: string) {
  return `
    await new Promise((r) => setTimeout(r, 100));
    const shown = [...document.querySelectorAll('[role="status"]')].filter((el) => el.checkVisibility() && el.textContent.startsWith("Not recording:"));
    if (shown.length !== 1 || shown[0].id !== "map-wiring" || shown[0].textContent !== ${JSON.stringify(expected)}) log("snap:fail recording status: " + shown.map((el) => el.textContent).join(", "));`;
}

// The connected agents' part of the `wired` reply, as the server words it (`Harness::next_step`).
const connected = (...ids: ("claude" | "codex" | "copilot")[]): Reply<"wired"> => {
  const all = {
    claude: { id: "claude", name: "Claude Code", next: "Send your next prompt there, and the session shows in plotkeeper.", step: false },
    codex: { id: "codex", name: "Codex", next: "Codex runs new hooks only after you trust them.\nNew session: when Codex asks, choose \"Review hooks\" and trust the 8 that run plotkeeper-hook.\nSession already open: /fork, then /hooks, and trust the same 8. This keeps the conversation.\nOne at a time: Enter on its event, then t. In the list of events, t trusts every hook, not only these.\nThen send a prompt, and the session shows in plotkeeper.", step: true },
    copilot: { id: "copilot", name: "Copilot", next: "Copilot session already open: /new, then a prompt. A new session needs nothing.", step: true },
  };
  return { wired: true, blocked: null, agents: ids.map((id) => ({ ...all[id], connected_at: Date.now() - 60_000, tried: true })) };
};
const connectScript = (words: string, body: string) => `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    await wait(500);
    const line = document.getElementById("map-connect");
    const summary = document.getElementById("map-connect-line");
    const status = document.getElementById("map-connect-status");
    const rows = () => [...document.querySelectorAll("#map-connect-rows > li strong")].map((name) => name.textContent).join(", ");
    const expect = (want, when) => {
      const said = [...summary.children].filter((node) => !node.matches("[aria-hidden]")).map((node) => node.textContent).join("");
      if (!line.checkVisibility() || said !== want) log("snap:fail " + when + " the line says " + said);
      if (status.textContent !== want) log("snap:fail " + when + " the status says " + status.textContent);
    };
    expect(${JSON.stringify(words)}, "at first");
    if (document.getElementById("map-wiring").checkVisibility()) log("snap:fail Not recording shows beside the line");
    if (line.open) log("snap:fail the line starts open");
    const head = document.querySelector(".map-head");
    const at = summary.getBoundingClientRect();
    if (Math.abs(at.left - head.getBoundingClientRect().left - parseFloat(getComputedStyle(head).paddingLeft)) > 1) log("snap:fail the line is off the head's left edge");
    if (document.getElementById("fit-map-button").getBoundingClientRect().bottom > at.top) log("snap:fail the line is not in a row of its own");
${body}
    // An opened line makes the head taller, and the map fits again only once Chrome draws, which a shot makes it do before the contrast pass.
    await __snapShot();
    await wait(100);
    log("connect ok");`;
/** After connecting Claude Code and Codex, with no agent seen yet (#1552): the closed line under the head, on a map. */
export const connectClosed = (): Fixture => ({
  ...base,
  projects: [{ path: "/w/plotkeeper", gone: false, temporary: false }],
  map_state: mapState(),
  wired: connected("claude", "codex"),
  contrast: true,
  snapScript: connectScript("Connected. Send your next prompt in Claude Code to see it in the session list. Codex needs one step", ""),
  snapDone: "connect ok",
});
/**
 * Opened from the keyboard on a map: a session of Claude Code arrives, its row goes, and the line stays open with the focus on Codex's
 * Dismiss, muted now, which is the picture. With `gone`, each Dismiss is pressed too: the first leaves the focus on the line, and the last
 * takes the line away and puts the focus on the map.
 */
export const connectOpen = (gone = false): Fixture => ({
  ...base,
  projects: [{ path: "/w/plotkeeper", gone: false, temporary: false }],
  map_state: mapState(),
  wired: connected("claude", "codex", "copilot"),
  contrast: true,
  realKeys: true,
  snapScript: connectScript("Connected. Send your next prompt in Claude Code to see it in the session list. Codex and Copilot each need a step", `
    summary.focus();
    await __snapKey("Enter");
    if (!line.open || rows() !== "Claude Code, Codex, Copilot") return log("snap:fail Enter opened " + line.open + ", " + rows());
    await __snapKey("Tab");
    await __snapKey("Tab");
    const on = () => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.id;
    if (on() !== "Dismiss Codex") return log("snap:fail two Tabs reach " + on());
    __snapEmit("sessions", ${JSON.stringify([session("s1", "#56 · Row controls", "running", { started_at: Date.now(), last_event_at: Date.now() + 60_000 })])});
    await wait(100);
    expect("One step left. Codex and Copilot each need a step", "after Claude Code's session");
    if (!line.open || rows() !== "Codex, Copilot" || on() !== "Dismiss Codex") log("snap:fail the session left the line " + line.open + ", " + rows() + ", the focus on " + on());
    if (${gone}) {
      await __snapKey("Enter");
      await wait(100);
      if (!line.open || rows() !== "Copilot" || on() !== "map-connect-line") log("snap:fail Dismiss left the line " + line.open + ", " + rows() + ", the focus on " + on());
      expect("One step left. Open Copilot sessions need /new", "after Dismiss");
      await __snapKey("Tab");
      await __snapKey("Enter");
      await wait(100);
      if (line.checkVisibility() || status.textContent || document.activeElement?.id !== "map") log("snap:fail the last Dismiss left the line " + line.checkVisibility() + ", the focus on " + on());
    }`),
  snapDone: "connect ok",
});
/** The same on the free map from the scan, closed, or opened with a row for each agent. */
export const connectScan = (open = false): Fixture => ({
  ...connectClosed(),
  map_state: mapState({ status: "none", source: null, from: null }),
  snapScript: connectScript("Connected. Send your next prompt in Claude Code to see it in the session list. Codex needs one step", `
    if (!document.querySelector("#map .map-scan")) log("snap:fail the page is not on the scan");
    ${open ? "summary.click(); await wait(100);" : ""}
    if (line.open !== ${open} || rows() !== "Claude Code, Codex") log("snap:fail the line is open " + line.open + " with " + rows());`),
});

// The tab across a drop or a restart (#909): the top bar's line, and what the page asks for, from the moment the script starts; `before` runs
// before the stream's first open, the load's.
const streamScript = (body: string, before = "") => `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    await wait(200);
    const line = document.getElementById("connection");
    const reload = document.getElementById("connection-reload");
    const rows = () => document.querySelectorAll("#groups .session-row").length;
    // The reads of data the page makes at load and again at a reopen to the same start; the heartbeat, the focus report and the store notice,
    // which only the load shows (#912), are not among them.
    const reads = ["about", "settings_files", "projects", "sessions", "selected", "writer_notice", "wired", "cards"];
    const asked = [];
    const answered = window.fetch;
    window.fetch = (url, init) => {
      const command = String(url).replace("/api/", "");
      if (reads.includes(command)) asked.push(command);
      return answered(url, init);
    };
${before}
    __snapStream("open");
${body}`;
/**
 * The stream drops and comes back to the same start (#909): the top bar says it is retrying, the line clears on the reopen, and the page
 * reads its data again with no word, leaving the view where it was: the story closed stays closed, and the store notice dismissed (#912)
 * stays dismissed. An unreachable error drawn while the stream was live goes when it drops (#1046). An error before the first open says it is retrying too, and the first open clears the line and reads the data (#1078). It drops again,
 * for the picture.
 */
/** The sessions' first read fails (spec #1035, "Errors and loading"): the list says so, with Try again, not as if there were none. */
export const listUnread = (): Fixture => ({
  ...base,
  sessions: { __throw: "the server is down" } as never,
  selected: null,
  snapScript: `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    await wait(300);
    const line = document.querySelector("#groups [role=alert]");
    if (!line?.textContent.startsWith("The sessions could not be read.")) return log("snap:fail no failed-read line: " + document.getElementById("groups").textContent);
    if (![...line.querySelectorAll("button")].some((b) => b.textContent === "Try again")) log("snap:fail the failed read has no Try again");
    log("list unread ok");`,
  snapDone: "list unread ok",
});
/**
 * After a failed first read the sessions arrive by the stream: the error goes and the list shows them. A reopen's re-read that fails then
 * says nothing over the list it holds: only the first read's failure is shown (spec #1035, story 33).
 */
export const listUnreadHealed = (): Fixture => ({
  ...base,
  sessions: { __throw: "the server is down" } as never,
  selected: null,
  snapScript: `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    await wait(300);
    const alert = () => document.querySelector("#groups [role=alert]");
    const rows = () => document.querySelectorAll("#groups .session-row").length;
    if (!alert()) return log("snap:fail no failed-read line at the start");
    __snapEmit("sessions", ${JSON.stringify([session("s1", "#56 · Row controls", "running")])});
    await wait(100);
    if (alert()) log("snap:fail the failed-read line stayed after the sessions arrived: " + alert().textContent);
    if (rows() !== 1) log("snap:fail the streamed session is not listed: " + rows());
    // The stream's first open and the reopen after a drop read the data again, the sessions failing.
    __snapStream("open");
    __snapStream("error");
    __snapStream("open");
    await wait(300);
    if (alert()) log("snap:fail a reopen's failed re-read showed the error over the list: " + alert().textContent);
    if (rows() !== 1) log("snap:fail the reopen dropped the list: " + rows());
    log("list unread healed ok");`,
  snapDone: "list unread healed ok",
});
/**
 * No session and no saved project: the list says so in one line, only once the sessions are read. The projects answer first, empty, and
 * the list stays blank until the sessions do.
 */
export const listEmpty = (): Fixture => ({
  ...base,
  sessions: { __delay: 3500, value: [] } as never,
  projects: [],
  selected: null,
  budget: 7000,
  snapScript: `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    await wait(100);
    if (document.querySelector("#groups .status-empty")) log("snap:fail the list says no sessions before they are read");
    await wait(1800);
    const line = document.querySelector("#groups .status-empty");
    if (line?.textContent !== "No sessions") return log("snap:fail no empty line: " + document.getElementById("groups").textContent);
    if (document.querySelector("#groups [role=alert]")) log("snap:fail an empty list shows an error");
    log("list empty ok");`,
  snapDone: "list empty ok",
});
export const streamRetrying = (): Fixture => ({
  ...list(),
  store_notice: "plotkeeper could not read a store file and started with it empty.",
  select: { __throw: "plotkeeper is not reachable" } as never,
  snapScript: streamScript(`
    await wait(100);
    if (line.textContent !== "") log("snap:fail the first open left the retrying line: " + line.textContent);
    const unread = reads.filter((c) => !asked.includes(c));
    if (unread.length) log("snap:fail the first open did not read " + unread.join(", "));
    const notice = document.getElementById("reply-toast");
    if (notice.hidden) log("snap:fail no store notice at the load");
    notice.querySelector('button[aria-label="Dismiss"]').click();
    // An unreachable error drawn before the line showed goes once the connection changes (#1046), and stays gone after the reopen.
    document.querySelector('#groups .session-row[data-key="s2 "]').click();
    await wait(50);
    if (notice.querySelector("p")?.textContent !== "select: plotkeeper is not reachable") log("snap:fail the unreachable error before the drop: " + notice.textContent);
    __snapStream("error");
    if (notice.textContent.includes("not reachable")) log("snap:fail the unreachable error stays beside the retrying line: " + notice.textContent);
    if (!line.checkVisibility() || line.textContent !== "Lost connection to plotkeeper — retrying") log("snap:fail the retrying line: " + line.textContent);
    if (!reload.hidden) log("snap:fail Reload shows while the stream retries");
    document.getElementById("panel-close").click();
    await wait(100);
    const panel = document.body.dataset.panel;
    asked.length = 0;
    __snapStream("open");
    await wait(200);
    if (line.textContent !== "") log("snap:fail the retrying line stays after the reopen: " + line.textContent);
    const missed = reads.filter((c) => !asked.includes(c));
    if (missed.length) log("snap:fail the reopen did not read " + missed.join(", "));
    if (document.body.dataset.panel !== panel) log("snap:fail the reopen moved the view: " + panel + " → " + document.body.dataset.panel);
    if (!notice.hidden) log("snap:fail the reopen showed the dismissed store notice again: " + notice.textContent);
    __snapStream("error");
    log("stream retrying ok");`, `
    __snapStream("error");
    if (line.textContent !== "Lost connection to plotkeeper — retrying") log("snap:fail no retrying line before the first open: " + line.textContent);`),
  snapDone: "stream retrying ok",
});
/**
 * The stream comes back to another start (#909): the top bar's notice stays, with Reload, the stream is closed so the new build's events are
 * not applied, and the page reads nothing more.
 */
export const streamRestarted = (): Fixture => ({
  ...list(),
  snapScript: streamScript(`
    const ask = window.fetch;
    window.fetch = (url, init) =>
      String(url) === "/api/about" ? Promise.resolve({ ok: true, status: 200, json: async () => ({ version: "0.2.0", start: 2 }) }) : ask(url, init);
    __snapStream("error");
    __snapStream("open");
    await wait(200);
    if (!line.checkVisibility() || line.textContent !== "plotkeeper restarted — this tab is out of date") log("snap:fail the restart notice: " + line.textContent);
    if (!reload.checkVisibility() || reload.textContent !== "Reload") log("snap:fail no Reload beside the notice");
    const before = rows();
    asked.length = 0;
    __snapEmit("sessions", []);
    __snapStream("open");
    await wait(100);
    if (rows() !== before) log("snap:fail an event reached the page after the restart: " + before + " → " + rows() + " rows");
    if (asked.length) log("snap:fail the page read after the restart: " + asked.join(", "));
    log("stream restarted ok");`),
  snapDone: "stream restarted ok",
});
/**
 * The load's `about` failed, so the page holds no start (#909): a reopen whose `about` fails too is not live, so the top bar says it is
 * retrying again; one whose `about` answers takes its start and reads the data again, with no word; a later reopen to another start is a
 * restart.
 */
export const streamAboutFailed = (): Fixture => ({
  ...list(),
  about: { __throw: "about: the server did not answer" } as never,
  snapScript: streamScript(`
    let about = null;
    const ask = window.fetch;
    window.fetch = (url, init) => (String(url) === "/api/about" && about ? ask(url, init).then(() => ({ ok: true, status: 200, json: async () => about })) : ask(url, init));
    __snapStream("error");
    __snapStream("open");
    await wait(200);
    if (line.textContent !== "Lost connection to plotkeeper — retrying") log("snap:fail a reopen whose about failed says nothing: " + line.textContent);
    about = { version: "0.2.0", start: 1 };
    asked.length = 0;
    __snapStream("open");
    await wait(200);
    if (line.textContent !== "") log("snap:fail a reopen with no start held: " + line.textContent);
    const missed = reads.filter((c) => !asked.includes(c));
    if (missed.length) log("snap:fail the reopen did not read " + missed.join(", "));
    about = { version: "0.2.0", start: 2 };
    __snapStream("open");
    await wait(200);
    if (line.textContent !== "plotkeeper restarted — this tab is out of date") log("snap:fail the reopen to another start: " + line.textContent);
    log("stream about failed ok");`),
  snapDone: "stream about failed ok",
});
/**
 * The stream opens only after the start's read is done (#1078): the load read the sessions halfway through the read, and the list the read
 * sent at its end reached no stream, since the browser opens the stream after the load's reads (six connections to a host). The first open
 * reads the data again, so the page shows every session with no refresh.
 */
export const streamOpenedAfterTheRead = (): Fixture => {
  const { sessions } = list();
  return {
    ...list(),
    sessions: sessions.slice(0, 1),
    snapScript: streamScript(
      `
    await wait(200);
    if (rows() !== ${sessions.length}) log("snap:fail the first open after the read left the list at " + rows() + " sessions");
    log("stream opened after the read ok");`,
      `
    if (rows() !== 1) log("snap:fail the load did not read the halfway list: " + rows());
    const ask = window.fetch;
    window.fetch = (url, init) =>
      String(url) === "/api/sessions" ? ask(url, init).then(() => ({ ok: true, status: 200, json: async () => ${JSON.stringify(sessions)} })) : ask(url, init);`,
    ),
    snapDone: "stream opened after the read ok",
  };
};
/** The stream is refused, so the browser closes it for good (#909): the same notice, with Reload. */
export const streamRefused = (): Fixture => ({
  ...list(),
  snapScript: streamScript(`
    // The first open's reads (#1078) are the load's, not the page's after the refusal.
    await wait(100);
    asked.length = 0;
    __snapStream("refused");
    await wait(50);
    if (!line.checkVisibility() || line.textContent !== "plotkeeper restarted — this tab is out of date") log("snap:fail the restart notice: " + line.textContent);
    if (!reload.checkVisibility()) log("snap:fail no Reload beside the notice");
    if (asked.length) log("snap:fail the page read after the refusal: " + asked.join(", "));
    log("stream refused ok");`),
  snapDone: "stream refused ok",
});
/** Alerts: two sessions' turns ended off screen (the note toast). The contrast pass (#455) runs here too: the toast's buttons. */
export const alerts = () => {
  const context = (k: number) => ({ ...session("x", "x", "idle").transcript, context: { tokens: k * 1000 } });
  const sessions = [
    session("s1", "#56 · Row controls", "running", { transcript: context(34) }),
    session("s2", "#57 · Name from the prompt", "running", { transcript: context(12) }),
    session("s3", "#54 · Subagent terminal", "your_turn", { unseen: true, transcript: { ...context(20), intention: "The subagent's terminal opens beside its parent's" } }),
    session("s4", "#55 · Delete default", "your_turn", { unseen: true }),
  ];
  const snapScript = `
    window.__snapEmit("finished", ["s3", "s4"]);
    await new Promise((done) => setTimeout(done, 50));
    const note = document.getElementById("note-toast");
    if (note.hidden || !note.textContent.includes("2 finished")) log("snap:fail the note toast should say 2 finished");
    // The top bar has no unseen chip (#386): the unseen rows carry their mark in the list.
    if (document.getElementById("unseen")) log("snap:fail the top bar still has an unseen chip");
    log("note: " + note.textContent);`;
  return { ...base, sessions, selected: { session: sessions[1], agent: null }, snapScript, contrast: true };
};
/**
 * The saved project list (#381): a project with no sessions keeps its header, after the one with sessions; a gone or temporary one with no
 * live session has none, so nothing is struck through (spec #659); a header's "⋯" offers Remove project.
 */
export const projectsSaved = () =>
  withSaved(`
    const order = heads().map((head) => head.querySelector(".name").textContent).join();
    if (order !== "plotkeeper,falinks") log("snap:fail the headers' order: " + order);
    if (named("falinks")?.closest(".project").querySelector(".row")) log("snap:fail a project with no sessions shows rows");
    const struck = heads().filter((head) => head.classList.contains("gone") || getComputedStyle(head.querySelector(".name")).textDecorationLine.includes("line-through"));
    if (struck.length) log("snap:fail a header is struck through: " + struck.map((head) => head.dataset.project).join());
    // Remove project is offered only for a project with no live session: one with sessions would come back with their next event.
    if (named("plotkeeper").querySelector(".project-more")) log("snap:fail a project with live sessions offers Remove project");
    named("falinks").querySelector(".project-more").click();
    await wait(100);
    const menu = document.getElementById("project-actions");
    if (!menu.matches(":popover-open") || menu.textContent.trim() !== "Remove project") log("snap:fail the header's menu does not offer Remove project");
    log("headers " + order);`);

/**
 * A project header's chevron (#674): it folds and unfolds its group and the fold survives a redraw; the name always opens the map, the
 * shown project's included, and has no `aria-expanded`; the chevron's name and `aria-expanded` are its own; a project with no live
 * session has no chevron.
 */
export const projectChevron = () =>
  withSaved(`
    const group = (name) => named(name).closest(".project");
    const chevron = (name) => named(name).querySelector(".fold");
    const button = chevron("plotkeeper");
    if (!button) return log("snap:fail a project with live sessions has no chevron");
    if (button.getAttribute("aria-label") !== "Sessions of plotkeeper") log("snap:fail the chevron is named " + button.getAttribute("aria-label"));
    if (window.__snapName(button) !== "Sessions of plotkeeper") log("snap:fail the chevron's accessible name is " + window.__snapName(button));
    if (button.getAttribute("aria-expanded") !== "true" || !group("plotkeeper").querySelector(".row")) log("snap:fail the group starts folded");
    if (chevron("falinks")) log("snap:fail a project with no live session has a chevron");
    const toggle = named("plotkeeper").querySelector(".project-toggle");
    if (toggle.hasAttribute("aria-expanded")) log("snap:fail the project's name carries aria-expanded");
    chevron("plotkeeper").click();
    await wait(100);
    if (chevron("plotkeeper").getAttribute("aria-expanded") !== "false" || group("plotkeeper").querySelector(".row")) log("snap:fail the chevron did not fold the group");
    // The fold survives the list being drawn again, by pressing another project's name and back.
    named("falinks").querySelector(".project-toggle").click();
    await wait(200);
    if (chevron("plotkeeper").getAttribute("aria-expanded") !== "false" || group("plotkeeper").querySelector(".row")) log("snap:fail the fold did not survive an update");
    named("plotkeeper").querySelector(".project-toggle").click();
    await wait(200);
    if (!named("plotkeeper").classList.contains("current") || group("plotkeeper").querySelector(".row")) log("snap:fail the name did not open the map without unfolding");
    chevron("plotkeeper").click();
    await wait(100);
    if (chevron("plotkeeper").getAttribute("aria-expanded") !== "true" || !group("plotkeeper").querySelector(".row")) log("snap:fail the chevron did not unfold the group");
    log("chevron ok");`);

/**
 * The hints (spec #582, ticket 1), with real input: the pointer on the top bar's gear opens its hint after the delay, beside the gear, and
 * on the hint it stays open; Esc closes it; Tab to the gear opens it too; and sliding from one session row to the next opens the next
 * row's hint at once, closing the first. While any hint is open any other hinted control shows its hint at once, by either path and
 * wherever it sits (#603); with none open the first waits the delay.
 */
export const hints = (): Fixture => ({
  ...list(),
  map_state: mapState(),
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      const open = (hint) => hint.matches(":popover-open");
      const hintOf = (node) => document.getElementById(node.getAttribute("interestfor"));
      // The hint sits beside its trigger: clear of it, within a few lines of it, on the side the window leaves room for.
      const beside = (hint, trigger) => {
        const [h, t] = [hint.getBoundingClientRect(), trigger.getBoundingClientRect()];
        const apart = Math.max(h.top - t.bottom, t.top - h.bottom);
        return apart >= 0 && apart <= 24 && h.right > t.left && h.left < t.right;
      };
      const gear = document.getElementById("settings-button");
      const gearHint = hintOf(gear);
      if (!gearHint?.matches('[popover="hint"]')) return log("snap:fail the gear has no hint");
      await __snapMove(gear);
      await wait(100);
      if (open(gearHint)) log("snap:fail the gear's hint was open before its delay");
      await wait(450);
      if (!open(gearHint)) return log("snap:fail the gear's hint did not open after hovering");
      if (!beside(gearHint, gear)) log("snap:fail the gear's hint is not beside the gear " + JSON.stringify([gearHint.getBoundingClientRect(), gear.getBoundingClientRect()]));
      await __snapMove(gearHint);
      await wait(300);
      if (!open(gearHint)) log("snap:fail the gear's hint closed with the pointer on it");
      await __snapKey("Escape");
      await wait(50);
      if (open(gearHint)) log("snap:fail Esc left the gear's hint open");
      // Tab: the skip link first, then the gear (the Needs you chip is a button too, so the Tab may take two more).
      const rows = [...document.querySelectorAll(".list .row")].slice(0, 2);
      await __snapMove(document.body);
      for (let tab = 0; tab < 4 && document.activeElement !== gear; tab++) await __snapKey("Tab");
      if (document.activeElement !== gear) return log("snap:fail Tab did not reach the gear");
      await wait(600);
      if (!open(gearHint)) log("snap:fail Tab to the gear did not open its hint");
      await __snapKey("Escape");
      document.activeElement.blur();
      // Sliding from one row to the next: the second shows at once, the first closes.
      const [first, second] = rows;
      await __snapMove(first);
      await wait(600);
      if (!open(hintOf(first))) return log("snap:fail the first row's hint did not open");
      await __snapMove(second);
      await wait(120);
      if (!open(hintOf(second))) log("snap:fail the neighbouring row's hint did not open at once");
      if (open(hintOf(first))) log("snap:fail the first row's hint stayed open beside the second's");
      await __snapKey("Escape");
      // Any two hinted controls while a hint is open (#603): sliding from a trigger to another shows the second's at once, wherever the
      // two sit and by whichever path each is wired; with no hint open, a first hint still waits the delay. A listener-path trigger is
      // a summary the page's own hint() wires, made here in two separate details.
      const { hint } = await import("./dom.js");
      const made = [1, 2].map((n) => {
        const fold = document.createElement("details");
        const summary = document.createElement("summary");
        summary.textContent = "Fold " + n;
        fold.append(summary);
        Object.assign(fold.style, { position: "fixed", left: "40%", top: n * 120 + "px", zIndex: "50", background: "var(--raised)" });
        document.body.append(fold);
        return hint(summary, "Fold hint " + n);
      });
      // Two interestfor buttons, each in a container of its own outside the top bar and the list.
      const boxed = [1, 2].map((n) => {
        const box = document.createElement("div");
        const button = document.createElement("button");
        button.type = "button";
        button.textContent = "Box " + n;
        box.append(button);
        Object.assign(box.style, { position: "fixed", left: "60%", top: n * 120 + "px", zIndex: "50", background: "var(--raised)" });
        document.body.append(box);
        return hint(button, "Box hint " + n);
      });
      const hintFor = (node) => document.getElementById(node.getAttribute("interestfor") ?? node.getAttribute("data-hint"));
      const preFlight = document.getElementById("pre-flight-button");
      const fit = document.getElementById("fit-map-button");
      const settle = async () => {
        await __snapKey("Escape");
        await __snapMove(document.body);
        await wait(400);
      };
      const slides = [
        ["one map head button to another", preFlight, fit],
        ["a button to a button in another container", boxed[0], boxed[1]],
        ["a top bar button to a map head button", gear, preFlight],
        ["a summary to a summary in another details", made[0], made[1]],
        ["a summary to a button", made[0], preFlight],
        ["a button to a summary", preFlight, made[1]],
      ];
      for (const [what, from, to] of slides) {
        await settle();
        await __snapMove(from);
        await wait(650);
        if (!open(hintFor(from))) { log("snap:fail the first hint of " + what + " did not open"); continue; }
        await __snapMove(to);
        await wait(120);
        if (!open(hintFor(to))) log("snap:fail the hint did not open at once, sliding from " + what);
      }
      // No hint open: the first waits about the whole delay, by either path.
      for (const [what, trigger] of [["a button", preFlight], ["a summary", made[0]]]) {
        await settle();
        const started = performance.now();
        await __snapMove(trigger);
        await wait(250);
        if (open(hintFor(trigger))) log("snap:fail the first hint of " + what + " opened before the delay");
        while (!open(hintFor(trigger)) && performance.now() - started < 1500) await wait(20);
        const waited = performance.now() - started;
        if (!open(hintFor(trigger))) log("snap:fail the first hint of " + what + " never opened");
        else if (waited < 400) log("snap:fail the first hint of " + what + " opened after only " + Math.round(waited) + " ms");
      }
      log("hints ok");`,
  realKeys: true, realPointer: true, budget: 16000, snapDone: "hints ok",
});

/**
 * The list's hints open left of the list (spec #658), with the real pointer: a session row's and a project header's sit past the list's
 * left edge, level with their trigger, while a hint elsewhere, the map head's Pre-flight, sits above or below its trigger as before.
 */
export const listHints = (): Fixture => ({
  ...list(),
  map_state: mapState(),
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      const hintOf = (node) => document.getElementById(node.getAttribute("interestfor"));
      const list = document.querySelector(".list").getBoundingClientRect();
      const shown = async (trigger, what) => {
        await __snapMove(trigger);
        await wait(650);
        const hint = hintOf(trigger);
        if (!hint?.matches(":popover-open")) return log("snap:fail the " + what + " hint did not open"), null;
        return [hint.getBoundingClientRect(), trigger.getBoundingClientRect()];
      };
      const leftOfList = ([h, t]) => h.right <= list.left + 1 && h.bottom > t.top && h.top < t.bottom;
      const row = await shown(document.querySelector(".list .row"), "row's");
      if (!row) return;
      if (!leftOfList(row)) log("snap:fail the row's hint is not left of the list " + JSON.stringify([...row, list]));
      await __snapKey("Escape");
      const head = await shown(document.querySelector(".list .project-toggle"), "project header's");
      if (!head) return;
      if (!leftOfList(head)) log("snap:fail the project header's hint is not left of the list " + JSON.stringify([...head, list]));
      await __snapKey("Escape");
      const preFlight = await shown(document.getElementById("pre-flight-button"), "Pre-flight's");
      if (!preFlight) return;
      const [h, t] = preFlight;
      const apart = Math.max(h.top - t.bottom, t.top - h.bottom);
      if (!(apart >= 0 && apart <= 24 && h.right > t.left && h.left < t.right)) log("snap:fail the Pre-flight hint is not above or below it " + JSON.stringify(preFlight));
      log("list hints ok");`,
  realKeys: true, realPointer: true, snapDone: "list hints ok",
});

/**
 * Cut text scrolls in place (spec #582, ticket 3), with real input: the pointer on a second line the row cuts moves its text inside its
 * own box, and on one that fits it moves nothing. The text stays the element's own, whole.
 */
export const cutText = (): Fixture => ({
  ...listLines(),
  sessions: (listLines().sessions as Session[]).map((s) => (s.id === "s7" ? { ...s, transcript: { ...s.transcript, intention: "Probing." } } : s)),
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      const steps = [...document.querySelectorAll(".list .row-step.cut")];
      const cuts = steps.filter((node) => node.scrollWidth > node.clientWidth);
      const fits = steps.filter((node) => node.scrollWidth <= node.clientWidth);
      if (!cuts.length || !fits.length) return log("snap:fail the list shows no cut second line or no fitting one: " + cuts.length + ", " + fits.length);
      const moved = (node) => getComputedStyle(node.firstElementChild).translate !== "none";
      if (steps.some((node) => node.hasAttribute("title") || node.textContent !== node.firstElementChild.textContent)) log("snap:fail a second line holds its text outside its box or has a title");
      await __snapMove(cuts[0]);
      await wait(600);
      // Said with what this Chrome sees, so a run elsewhere (CI's runner) shows why: its version, reduced motion, and the overflow flag.
      if (!moved(cuts[0])) log("snap:fail a cut second line did not scroll on hover " + JSON.stringify({
        chrome: navigator.userAgent.split(" ").find((part) => part.startsWith("Chrome/")), reduce: matchMedia("(prefers-reduced-motion: reduce)").matches,
        truncated: getComputedStyle(cuts[0]).getPropertyValue("--truncated"), timeline: CSS.supports("animation-timeline: scroll(self inline)"),
        hovered: cuts[0].matches(":hover"), widths: [cuts[0].scrollWidth, cuts[0].clientWidth] }));
      await __snapMove(fits[0]);
      await wait(600);
      if (moved(fits[0])) log("snap:fail a second line that fits scrolled on hover");
      if (moved(cuts[0])) log("snap:fail a cut second line stayed scrolled after the pointer left");
      log("cut text ok");`,
  realPointer: true, motion: "full", snapDone: "cut text ok",
});
/** With reduced motion asked for, a cut second line stays still on hover (#587). */
export const cutTextStill = (): Fixture => ({
  ...cutText(),
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      if (!matchMedia("(prefers-reduced-motion: reduce)").matches) return log("snap:fail the page does not ask for reduced motion");
      const cut = [...document.querySelectorAll(".list .row-step.cut")].find((node) => node.scrollWidth > node.clientWidth);
      if (!cut) return log("snap:fail the list shows no cut second line");
      await __snapMove(cut);
      await wait(600);
      if (getComputedStyle(cut.firstElementChild).translate !== "none") log("snap:fail a cut second line scrolled with reduced motion asked for");
      log("cut text still ok");`,
  motion: "reduce", snapDone: "cut text still ok",
});

/**
 * The held order (spec #659): while the pointer is in the list, a session that changed state keeps its row, with its new glyph, its group
 * keeps its place, a new session joins the end of its project's group, and the strip holds the same way; ⌘] and ↓ follow the order on
 * screen. The strip's flat list reads the sidebar's order, held or not. The pointer on a hint of the list's, which opens outside `.list`,
 * is still in the list, also once the hint's row is gone; when it leaves the hint for the map, the list and the strip take the real order. A
 * subagent that starts under a session while held waits, so the row below it keeps its place, and shows once the pointer leaves (spec #820,
 * item F). The pointer's moves are synthetic events on `.list` and the hint.
 */
export const listHeld = (): Fixture => {
  const plotkeeper = { cwd: "/w/plotkeeper", project: "/w/plotkeeper" };
  const timburr = { cwd: "/w/timburr", project: "/w/timburr", folder_name: "timburr" };
  // s2 runs one subagent from the start; a second starts under it once the pointer is back in the list.
  const docs = { ...plotkeeper, agents: [subagent("w1", "Read the docs")] };
  const sessions = [
    session("s1", "Fix the hook", "running", plotkeeper),
    session("s3", "Running tracker", "running", timburr),
    session("s2", "Write the docs", "your_turn", docs),
  ];
  // s3 and s2 now need you and s4 started: unheld, timburr's group goes first and s2 above s1. In the server's order, which is not the
  // sidebar's, so the strip shows which one it reads.
  const later = [
    session("s3", "Running tracker", "needs_you", timburr),
    session("s1", "Fix the hook", "running", plotkeeper),
    session("s4", "Review the PR", "running", plotkeeper),
    session("s2", "Write the docs", "needs_you", docs),
  ];
  const spawned = later
    .filter(({ id }) => id !== "s1")
    .map((s) => (s.id === "s2" ? { ...s, agents: [...s.agents, subagent("w2", "Check the links")] } : s));
  return {
    ...base,
    sessions,
    selected: { session: sessions[0], agent: null },
    snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      await wait(300);
      const rows = () => [...document.querySelectorAll("#groups .session-row")].map((row) => row.dataset.key.trim()).join();
      const heads = () => [...document.querySelectorAll("#groups .project-head .name")].map((name) => name.textContent).join();
      const strip = () => [...document.querySelectorAll("#strip button")].map((button) => button.dataset.key).filter((key) => key.startsWith("strip s")).map((key) => key.slice(6)).join();
      const word = (id) => document.querySelector('#groups .session-row[data-key="' + id + ' "] .glyph')?.getAttribute("aria-label");
      const selected = () => document.querySelector("#groups .session-row[aria-pressed=true]")?.dataset.key.trim();
      const expect = (what, got, want) => got !== want && log("snap:fail " + what + ": " + got + ", not " + want);
      expect("the rows before", rows(), "s1,s2,s3");
      expect("the strip before", strip(), "s1,s2,s3");
      const list = document.querySelector(".list");
      list.dispatchEvent(new PointerEvent("pointerenter"));
      window.__snapEmit("sessions", ${JSON.stringify(later)});
      await wait(200);
      expect("the held rows", rows(), "s1,s2,s4,s3");
      expect("the held headers", heads(), "plotkeeper,timburr");
      expect("the held strip", strip(), "s1,s2,s3,s4");
      expect("s2's glyph while held", word("s2"), "Needs you");
      expect("s3's glyph while held", word("s3"), "Needs you");
      // A press shows its row selected at once, before the stub's empty \`select\` reply clears the selection, so it is read at once.
      document.dispatchEvent(new KeyboardEvent("keydown", { code: "BracketRight", key: "]", metaKey: true, bubbles: true }));
      expect("the session after s1 by ⌘] while held", selected(), "s2");
      await wait(200);
      expect("the rows after ⌘]", rows(), "s1,s2,s4,s3");
      // ↓ moves in the list from the row that has the focus, so it is pressed there.
      const fourth = document.querySelector('#groups .session-row[data-key="s4 "]');
      fourth.focus();
      fourth.dispatchEvent(new KeyboardEvent("keydown", { code: "ArrowDown", key: "ArrowDown", bubbles: true }));
      expect("the row after s4 by ↓ while held", document.activeElement?.dataset.key?.trim(), "s3");
      await wait(200);
      // A row's hint opens in \`#hints\`, outside \`.list\`: the pointer moving onto it leaves \`.list\` and stays in the list.
      const owner = document.querySelector('#groups .session-row[data-key="s1 "]');
      const onHint = document.getElementById(owner.getAttribute("interestfor") ?? owner.getAttribute("data-hint"));
      if (!onHint) return log("snap:fail s1's row has no hint");
      list.dispatchEvent(new PointerEvent("pointerleave", { relatedTarget: onHint }));
      await wait(200);
      expect("the rows with the pointer on a row's hint", rows(), "s1,s2,s4,s3");
      // s1 ends while the pointer rests on its hint: its row leaves at once, and leaving the hint still ends the hold.
      window.__snapEmit("sessions", ${JSON.stringify(later.filter(({ id }) => id !== "s1"))});
      await wait(200);
      expect("the rows once s1 ended under its hint", rows(), "s2,s4,s3");
      onHint.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.querySelector("#map") }));
      await wait(200);
      expect("the rows once the pointer left", rows(), "s3,s2,s4");
      expect("the headers once the pointer left", heads(), "timburr,plotkeeper");
      expect("the strip once the pointer left", strip(), "s3,s2,s4");
      // Held again, w2 starts under s2: it waits, so s4, the row below s2's subagents, stays where it is; it shows once the pointer leaves.
      const agents = () => [...document.querySelectorAll("#groups .row:not(.session-row)")].map((row) => row.dataset.key.trim()).join();
      const top = () => document.querySelector('#groups .session-row[data-key="s4 "]')?.getBoundingClientRect().top;
      expect("the subagents before", agents(), "s2 w1");
      list.dispatchEvent(new PointerEvent("pointerenter"));
      const before = top();
      window.__snapEmit("sessions", ${JSON.stringify(spawned)});
      await wait(200);
      expect("the subagents while held", agents(), "s2 w1");
      expect("s4's top once w2 started under the pointer", top(), before);
      list.dispatchEvent(new PointerEvent("pointerleave"));
      await wait(200);
      expect("the subagents once the pointer left", agents(), "s2 w1,s2 w2");
      if (!(top() > before)) log("snap:fail s4 did not move below w2 once the pointer left: " + top() + ", " + before);
      log("held ok");`,
    snapDone: "held ok",
  };
};

/**
 * Jump (spec #873, ticket #880): the selected session runs in Herdr.app, so its header has "Open in Herdr" with its key, between the
 * headline and the "⋯", on the name's line, with a hint; the name gives way, the button never shrinks.
 */
export const railJumpHerdr = (): Fixture => {
  const sessions = [...(list().sessions as Session[])];
  const herdr = { ...sessions[0], terminal: { bundle: "dev.herdr.app", program: "ghostty", herdr: "t10y", app: "Herdr" } } satisfies Session;
  sessions[0] = herdr;
  return {
    ...list(),
    sessions,
    selected: { session: herdr, agent: null },
    snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      await wait(300);
      const jump = document.getElementById("jump");
      if (!jump.checkVisibility()) return log("snap:fail the header has no jump button");
      // Its label, then its key cap: the label is the text beside the kbd.
      const kbd = jump.querySelector("kbd");
      const label = [...jump.childNodes].filter((node) => node !== kbd).map((node) => node.textContent).join("");
      if (label !== "Open in Herdr" || kbd?.textContent !== "J") log("snap:fail the jump reads " + JSON.stringify(label) + " with the key " + JSON.stringify(kbd?.textContent));
      const hint = document.getElementById(jump.getAttribute("interestfor"));
      if (!hint?.textContent.startsWith("Bring this session's terminal to the front")) log("snap:fail the jump's hint is " + JSON.stringify(hint?.textContent));
      const [head, button, more] = ["headline", "jump", "rail-more"].map((id) => document.getElementById(id).getBoundingClientRect());
      if (!(head.right <= button.left + 0.5 && button.right <= more.left + 0.5)) log("snap:fail the jump is not between the headline and the ⋯: " + [head.right, button.left, button.right, more.left].map(Math.round));
      const name = document.getElementById("session-name").getBoundingClientRect();
      if (button.bottom <= name.top || button.top >= name.bottom) log("snap:fail the jump is not on the name's line");
      if (jump.scrollWidth > jump.clientWidth) log("snap:fail the jump's label is cut");
      log("jump ok");`,
    snapDone: "jump ok",
  };
};

/**
 * Esc and the list (#1047), with the real pointer and keys. In the full layout the list is a column, so a story opened from a row with
 * the pointer left on the list closes at the first Esc: the hover's peek class on the body is not an overlay there. `…Narrow` is the strip
 * layout (snap:all draws it at 1000x800), where the list opened over the map is the first thing Esc closes, and the story stays.
 */
const escList = (narrow: boolean): Fixture => {
  const sessions = list().sessions as Session[];
  return {
    ...list(),
    select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) },
    snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      const panel = () => document.body.dataset.panel;
      const layout = document.body.dataset.layout;
      if (layout !== ${JSON.stringify(narrow ? "strip" : "full")}) return log("snap:fail the layout is " + layout);
      await wait(300);
      ${
        narrow
          ? `// The story is open; the strip's list opens over the map and Esc closes it first.
      await __snapClick(document.querySelector("#strip .open"));
      await wait(100);
      if (!document.body.classList.contains("list-open")) return log("snap:fail the strip's button did not open the list: " + document.body.className);
      await __snapKey("Escape");
      await wait(100);
      if (document.body.classList.contains("list-open") || document.body.classList.contains("list-peek")) log("snap:fail the first Esc left the list open: " + document.body.className);
      if (panel() !== "story") log("snap:fail the first Esc also closed the story: panel " + panel());
      await __snapKey("Escape");
      await wait(100);
      if (panel() === "story") log("snap:fail the second Esc left the story open");`
          : `// A press on a row that is not selected opens its story, and the pointer stays on the list.
      const row = document.querySelector('#groups .session-row[data-key="s3 "]');
      await __snapClick(row);
      // The pointer rests on the list's foot, which has no hint, since an open hint takes the first Esc alone (spec #582).
      await __snapMove(document.querySelector(".list-foot"));
      await wait(900);
      if (document.querySelector("#hints :popover-open")) return log("snap:fail a hint is open, so Esc would close it alone");
      if (!document.body.classList.contains("list-peek")) return log("snap:fail the pointer on the list did not peek it: " + document.body.className);
      if (panel() !== "story") return log("snap:fail the row's press did not open a story: panel " + panel() + " body " + document.body.className);
      await __snapKey("Escape");
      await wait(100);
      if (panel() === "story") log("snap:fail the first Esc left the story open: body " + document.body.className);`
      }
      log("esc list ok");`,
    realKeys: true,
    realPointer: true,
    snapDone: "esc list ok",
  };
};
export const listEsc = (): Fixture => escList(false);
export const listEscNarrow = (): Fixture => escList(true);

/**
 * The top bar keeps its buttons in a narrow window (#1047): with the install hint, a restart notice with Reload and Needs you showing,
 * every button lies wholly inside the window and is the element at its own centre; the text gives way and ends in "…". Before the restart,
 * while the stream retries, the connection line is the text that gives way last, so it still reads "Lost connection…". `…Phone` is drawn at
 * 390x800, `…Small` at 640x800 and `…Narrow` at 1000x800 (snap:all's sizes for those suffixes).
 */
const topBar = (): Fixture => ({
  ...list(),
  storage: { "first-day": "2026-01-01" },
  snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      await wait(300);
      // The load's first open asks the load's start; the reopen after the drop meets another.
      __snapStream("open");
      const answered = window.fetch;
      window.fetch = (url, init) =>
        String(url) === "/api/about" ? Promise.resolve({ ok: true, status: 200, json: async () => ({ version: "0.2.0", start: 2 }) }) : answered(url, init);
      window.dispatchEvent(Object.assign(new Event("beforeinstallprompt", { cancelable: true }), { prompt: async () => {} }));
      __snapStream("error");
      await wait(300);
      // The connection line, which quiets the unreachable notice while it shows (#1046), stays readable: the text beside it gives way
      // first, so it keeps at least "Lost connection" and its "…" in view.
      const connection = document.getElementById("connection");
      const words = connection.firstElementChild?.firstChild;
      if (!words || words.textContent !== "Lost connection to plotkeeper — retrying") return log("snap:fail no retrying line: " + connection.textContent);
      const head = document.createRange();
      head.setStart(words, 0);
      head.setEnd(words, "Lost connection".length);
      const need = head.getBoundingClientRect().width + 12;
      if (connection.clientWidth < need) log("snap:fail the retrying line is " + connection.clientWidth + " px wide, under the " + Math.round(need) + " px 'Lost connection…' takes");
      __snapStream("open");
      await wait(300);
      const bar = document.querySelector(".top");
      const buttons = [...bar.querySelectorAll("button")].filter((b) => b.checkVisibility());
      const names = buttons.map((b) => b.id || b.textContent || b.getAttribute("aria-label"));
      for (const want of ["Install", "×", "connection-reload", "needs-you", "settings-button"])
        if (!names.some((n) => n.startsWith(want))) log("snap:fail the bar shows no " + want + ": " + names.join(", "));
      const win = [innerWidth, innerHeight];
      for (const b of buttons) {
        const r = b.getBoundingClientRect();
        const name = b.id || b.textContent;
        if (r.left < 0 || r.top < 0 || r.right > win[0] || r.bottom > win[1]) log("snap:fail " + name + " is outside the window: " + JSON.stringify(r) + " in " + win);
        const at = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        if (!b.contains(at)) log("snap:fail " + name + " is not at its own centre; " + (at?.id || at?.tagName) + " is");
      }
      if (bar.scrollWidth > bar.clientWidth) log("snap:fail the bar overflows: " + bar.scrollWidth + " over " + bar.clientWidth);
      if (bar.getBoundingClientRect().height > 34) log("snap:fail the bar is " + bar.getBoundingClientRect().height + " px tall");
      log("top bar ok");`,
  snapDone: "top bar ok",
});
export const topBarPhone = (): Fixture => topBar();
export const topBarSmall = (): Fixture => topBar();
export const topBarNarrow = (): Fixture => topBar();

/** `list()` with its session s3 selected and its story open, `extra` over it; `name` and `change`, when given, change s3. */
const storyOf = (extra: Partial<Fixture> = {}, name?: string, change: Partial<Session> = {}): Fixture => {
  const sessions = (list().sessions as Session[]).map((s) => (s.id === "s3" ? { ...s, ...(name !== undefined && { name }), ...change } : s));
  const own = sessions.find((s) => s.id === "s3") as Session;
  return { ...list(), sessions, select: { __by: "id", values: Object.fromEntries(sessions.map((s) => [s.id, { session: s, agent: null }])) }, ...extra, selected: { session: own, agent: null } } as Fixture;
};

/**
 * A permission's command is shown whole (#1049): in the dock a two-line command, a 300-character one and a 30-line one are blocks inside the
 * card's width, the two-line one two or more lines tall, the 30-line one capped (about twelve lines) with its own scroll, and Allow under
 * each box. The decision history's entry for the two-line command keeps its line break, with no height cap.
 */
export const permissionCommand = (): Fixture => {
  const ask = (nonce: string, command: string, description?: string) => ({ nonce, hook_event_name: "PermissionRequest", tool_name: "Bash", agent_id: null, tool_input: { command, description }, asked_ms: Date.now() - 60e3 });
  const two = 'echo "done"\nrm -rf ~/Documents';
  const long = "echo " + "a".repeat(295);
  const many = Array.from({ length: 30 }, (_, n) => "echo line " + (n + 1)).join("\n");
  const decision = { call: "c9", agent: null, tool: "Bash", input: { command: two }, answer: "allow" as const, at: Date.now() - 600e3, source: "card" as const, mode: null, message: null };
  return storyOf({
    watch: [ask("p1", two, "Say it is done"), ask("p2", long), ask("p3", many)],
    cards: { brief: null, goal: null, answers: [], open: [], design: [], decisions: [decision], risk_notes: [], decision_notes: [] },
    snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      await wait(500);
      const cards = [...document.querySelectorAll("#dock .decision")];
      if (cards.length !== 3) return log("snap:fail the dock holds " + cards.length + " permission cards");
      // The lines a text is drawn on: one box per line fragment, the distinct tops of its range's rects.
      const linesOf = (node) => {
        const range = document.createRange();
        range.selectNodeContents(node);
        return new Set([...range.getClientRects()].map((r) => Math.round(r.top))).size;
      };
      const rowHeight = (node) => { const lh = parseFloat(getComputedStyle(node).lineHeight); return Number.isNaN(lh) ? parseFloat(getComputedStyle(node).fontSize) * 1.5 : lh; };
      cards.forEach((card, i) => {
        const box = card.querySelector("code");
        const [c, b] = [card.getBoundingClientRect(), box.getBoundingClientRect()];
        const allow = [...card.querySelectorAll("button")].find((x) => x.textContent === "Allow").getBoundingClientRect();
        const lines = linesOf(box);
        if (b.left < c.left - 0.5 || b.right > c.right + 0.5) log("snap:fail command " + i + " is outside the card: " + [b.left, b.right] + " in " + [c.left, c.right]);
        if (box.scrollWidth > box.clientWidth + 1) log("snap:fail command " + i + " scrolls sideways");
        if (allow.top < b.bottom - 0.5) log("snap:fail Allow is not below command " + i);
        if (i === 0 && lines < 2) log("snap:fail the two-line command is " + lines + " lines tall");
        if (i === 1 && lines < 2) log("snap:fail the 300-character command is " + lines + " lines tall");
        if (i === 2) {
          if (b.height > rowHeight(box) * 14) log("snap:fail the 30-line command is " + b.height + " px tall, not capped");
          if (box.scrollHeight <= box.clientHeight + 1) log("snap:fail the capped command does not scroll");
        }
      });
      // The description is the element right after the command, drawn under it.
      const command = cards[0].querySelector("code");
      const description = command.nextElementSibling;
      if (!description?.classList.contains("description") || description.textContent !== "Say it is done") log("snap:fail the command is not followed by its description: " + description?.outerHTML.slice(0, 80));
      else if (description.getBoundingClientRect().top < command.getBoundingClientRect().bottom - 0.5) log("snap:fail the description is not under the command");
      const fold = document.getElementById("decisions");
      if (fold.hidden) return log("snap:fail the decision history is not shown");
      fold.open = true;
      await wait(100);
      const entry = fold.querySelector("li code");
      if (!entry) return log("snap:fail the history has no command");
      if (entry.textContent !== ${JSON.stringify(two)}) log("snap:fail the entry's text is " + JSON.stringify(entry.textContent));
      if (linesOf(entry) < 2) log("snap:fail the history entry lost its line break: " + entry.getBoundingClientRect().height);
      if (getComputedStyle(entry).maxHeight !== "none") log("snap:fail the history entry is capped: " + getComputedStyle(entry).maxHeight);
      log("command ok");`,
    snapDone: "command ok",
  }, undefined, { state: "needs_you", landed: false });
};

/**
 * The rename dialog counts characters as the server does (#1049, #1048): 201 emoji are 201 characters, though 402 UTF-16 units, so Save is
 * unavailable (`aria-disabled`, never `disabled`) and a note gives the limit; 200 are accepted, and the field has no `maxlength`. It trims
 * as the server's `str::trim` does, Unicode White_Space, before it counts: the spaces and next-line characters (U+0085) around 200 emoji
 * go, and a byte-order mark (U+FEFF), which the server keeps, counts.
 */
export const renameCap = (): Fixture =>
  storyOf({
    snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      await wait(300);
      document.getElementById("rename").click();
      const dialog = document.getElementById("rename-dialog");
      const field = document.getElementById("rename-field");
      const save = document.getElementById("rename-dialog-save");
      const note = () => [...dialog.querySelectorAll("p")].find((p) => p.textContent === "Names are at most 200 characters." && p.checkVisibility());
      const type = async (words) => { field.value = words; field.dispatchEvent(new Event("input", { bubbles: true })); await wait(50); };
      if (!dialog.open) return log("snap:fail the rename dialog did not open");
      if (field.hasAttribute("maxlength")) log("snap:fail the field has a maxlength");
      const most = "😀".repeat(200);
      // Each name typed, and whether Save takes it.
      const cases = [
        ["201 emoji", most + "😀", false],
        ["200 emoji", most, true],
        ["200 emoji with spaces around them", "  " + most + "  ", true],
        ["200 emoji and a next-line character", most + "\u0085", true],
        ["200 emoji and a byte-order mark", most + "\ufeff", false],
      ];
      for (const [what, words, takes] of cases) {
        await type(words);
        if (field.value !== words) log("snap:fail the field cut " + what + " to " + [...field.value].length);
        if (takes && save.hasAttribute("aria-disabled")) log("snap:fail Save is unavailable with " + what);
        if (!takes && save.getAttribute("aria-disabled") !== "true") log("snap:fail Save is available with " + what);
        if (save.disabled) log("snap:fail Save is disabled, not aria-disabled, with " + what);
        if (takes === Boolean(note())) log("snap:fail the note " + (takes ? "shows" : "is missing") + " with " + what);
      }
      await type(most + "😀");
      save.click();
      await wait(100);
      if (!dialog.open) log("snap:fail a press on the unavailable Save closed the dialog");
      log("rename ok");`,
    snapDone: "rename ok",
  });

/**
 * A name stored before the cap (#1049): 4,800 characters, a long word among them. The rename and Hide dialogs wrap it and keep inside the
 * window, their buttons visible, scrolling the name inside the dialog. `…Phone` is drawn at 390x800.
 */
const longName = (): Fixture => {
  const name = ("Long words wrap " + "w".repeat(600) + " ").repeat(7).slice(0, 4800);
  return storyOf({
    snapScript: `
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      await wait(300);
      const inside = (dialog, what) => {
        const r = dialog.getBoundingClientRect();
        if (r.left < -0.5 || r.top < -0.5 || r.right > innerWidth + 0.5 || r.bottom > innerHeight + 0.5) log("snap:fail the " + what + " dialog is outside the window: " + JSON.stringify(r) + " in " + [innerWidth, innerHeight]);
        if (dialog.scrollWidth > dialog.clientWidth + 1) log("snap:fail the " + what + " dialog scrolls sideways");
        for (const button of dialog.querySelectorAll(".ask-buttons button")) {
          const b = button.getBoundingClientRect();
          if (!button.checkVisibility() || b.bottom > r.bottom + 0.5 || b.right > r.right + 0.5 || b.top < r.top - 0.5) log("snap:fail " + what + "'s " + button.textContent + " is not in view");
          const at = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
          if (!button.contains(at)) log("snap:fail " + what + "'s " + button.textContent + " is covered");
        }
      };
      document.getElementById("rename").click();
      const rename = document.getElementById("rename-dialog");
      await wait(100);
      if (!rename.open) return log("snap:fail the rename dialog did not open");
      inside(rename, "rename");
      rename.close("cancel");
      document.getElementById("hide").click();
      const hide = document.getElementById("hide-dialog");
      await wait(100);
      if (!hide.open) return log("snap:fail the Hide dialog did not open");
      inside(hide, "Hide");
      const words = hide.textContent.replace(/\\s+/g, " ");
      for (const want of ["Hide session?", " leaves the list and History. Its data stays on this computer, and it comes back if the session starts again, or with Unhide, in History’s Hidden view."]) if (!words.includes(want)) log("snap:fail the Hide dialog does not say " + want);
      const said = hide.querySelector("form > p");
      if (said.scrollHeight <= said.clientHeight + 1) log("snap:fail the Hide dialog's text does not scroll its long name");
      if (hide.scrollHeight > hide.clientHeight + 1) log("snap:fail the whole Hide dialog scrolls, so its buttons can leave the view");
      log("long name ok");`,
    snapDone: "long name ok",
  }, name);
};
export const longNameDialogs = (): Fixture => longName();
export const longNameDialogsPhone = (): Fixture => longName();
