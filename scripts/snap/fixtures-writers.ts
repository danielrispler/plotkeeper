// The writer's section of Settings: the writers found, their Test, and API keys.

import { briefWritersOf, type Fixture } from "./base.ts";
import { draftOf, group } from "./fixtures-map.ts";
import { busySessions, confirmFirst, list, mapScanOf, mapState } from "./fixtures-shared.ts";

// The writer section (#363) in the Settings panel (#387), opened by the top bar's gear: Claude and agy, plus Cursor refused in `writersList`; `check` runs
// after it has drawn, and a script that presses Test waits for its outcome. The list runs at 1000x800 too (`writersListNarrow`).
const claudeWriter = { kind: "claude" as const, name: "Claude", found: true, models: ["haiku", "sonnet", "opus", "fable"], efforts: ["", "low", "medium", "high"] };
const agyWriter = { kind: "agy" as const, name: "Antigravity", found: true, models: ["gemini-4-neon-low"], efforts: [] };
// What the server sends for Cursor on native Windows: listed, never found, with why.
const cursorWriter = { kind: "cursor" as const, name: "Cursor", found: false, reason: "not on native Windows yet", models: ["auto"], efforts: [] };
const codexWriter = { kind: "codex" as const, name: "Codex", found: true, models: ["gpt-6-luna", "gpt-5.6-luna", "gpt-5.6-terra"], efforts: ["", "low", "medium", "high"] };
const anthropicWriter = { kind: "anthropic" as const, name: "Anthropic API key", found: false, models: ["claude-haiku-5-5", "claude-sonnet-5-5", "claude-opus-5-5"], efforts: ["", "low", "medium", "high"] };
const openaiWriter = { kind: "openai" as const, name: "OpenAI-compatible API", found: false, models: ["gpt-6-luna", "gpt-5.6-luna", "gpt-5.6-terra"], efforts: ["", "low", "medium", "high"] };
// The writer section's one status region (#452's review): before an action, the region and a watch on the section that fails when the
// region leaves it; after, the same region, still in the section, holding `words`.
const writerStatusBefore = `
      const section = document.getElementById("writers");
      const live = [...section.children].filter((node) => node.getAttribute("role") === "status");
      if (live.length !== 1 || live[0].textContent !== "") log("snap:fail the writer section has " + live.length + " status regions before the action, not one empty: " + live.map((node) => node.textContent));
      let left = false;
      new MutationObserver((changes) => (left ||= changes.some((change) => [...change.removedNodes].includes(live[0])))).observe(section, { childList: true });`;
const writerStatusAfter = (words: string) => `
      const now = [...section.children].filter((node) => node.getAttribute("role") === "status");
      if (now.length !== 1 || now[0] !== live[0] || left) log("snap:fail the status region did not stay in the section across the redraw");
      if (!now[0]?.textContent.includes(${JSON.stringify(words)})) log("snap:fail the status region says " + JSON.stringify(now[0]?.textContent));
      if (section.querySelectorAll("[role=status], [aria-live]").length !== 1) log("snap:fail another line of the section is live");`;

const writersOpen = (extra: Partial<Fixture>, check: string, press = false): Fixture => ({
  ...list(),
  map_state: mapState(),
  ...extra,
  snapScript: `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    await wait(200);
    if (document.getElementById("writer-button")) log("snap:fail the top bar still has a Writer entry");
    document.getElementById("settings-button").click();
    await wait(400);
    const panel = document.querySelector("#map-panel:not([hidden]) #panel-body #writers");
    if (!panel) return log("snap:fail the writer section is not in the Settings panel");
    ${press ? `document.getElementById("writer-test").click(); await wait(300);` : ""}
    ${check}
    await wait(300);
    log("writers ok");`,
  snapDone: "writers ok",
});

/** Unconfigured, with Claude and agy found and Cursor refused: preset to Claude, summaries off until a Test passes; picking agy tells of its copies and of Google's terms. */
export const writersList = () =>
  writersOpen({ writers: { writers: [claudeWriter, agyWriter, cursorWriter], summaries_on: false, keys: [], base_url: null, key_store: "the Windows Credential Manager" } }, `
    const picks = [...document.querySelectorAll("#writer-pick option")].map((o) => o.textContent + (o.disabled ? "!" : ""));
    if (picks.join() !== "Claude,Antigravity,Cursor (not on native Windows yet)!") log("snap:fail the writers listed: " + picks.join());
    if (document.getElementById("writer-pick").value !== "claude") log("snap:fail the preset is not Claude");
    if (document.getElementById("writer-model").value !== "haiku") log("snap:fail the preset model is not haiku");
    if (!document.querySelector("#writer-toast p")?.textContent.startsWith("Summaries are off: ")) log("snap:fail the gate's notice is not shown");
    // Picking agy shows that it may keep a copy of what it is sent, as the picker's description too (#1526).
    if (document.getElementById("writer-copies")) log("snap:fail Claude is said to keep a copy");
    const pick = document.getElementById("writer-pick");
    pick.value = "agy";
    pick.dispatchEvent(new Event("change"));
    await wait(100);
    const note = document.getElementById("writer-copies");
    if (!note?.textContent.startsWith("Antigravity may keep its own copy")) log("snap:fail agy's copies are not told");
    if (note?.querySelector("a")?.href !== "https://antigravity.google/terms") log("snap:fail Google's terms are not linked");
    if (!document.getElementById("writer-pick").getAttribute("aria-describedby")?.split(" ").includes("writer-copies")) log("snap:fail the note does not describe the picker");`);
/** A passed Test of Codex, the first writer found. */
export const writersPassed = () =>
  writersOpen({
    writers: { writers: [{ ...claudeWriter, found: false }, codexWriter, agyWriter], summaries_on: false, keys: [], base_url: null, key_store: "the macOS Keychain" },
    test_writer: { outcome: "passed", line: "Passed: `codex` answered. Summaries are written with it.", settings: null },
  }, `
    if (document.getElementById("writer-pick").value !== "codex") log("snap:fail the preset is not codex, the first found");
    const outcome = document.getElementById("writer-outcome");
    if (!outcome?.classList.contains("passed") || !outcome.textContent.startsWith("Passed")) log("snap:fail no passed outcome: " + outcome?.textContent);`, true);
/** A failed Test with its reason and the writer's own fix. */
export const writersFailed = () =>
  writersOpen({
    writers: { writers: [claudeWriter, agyWriter], summaries_on: true, keys: [], base_url: null, key_store: "the macOS Keychain" },
    test_writer: { outcome: "not_logged_in", line: "`claude` is not logged in. Run `claude` in a terminal and log in with /login.", settings: null },
  }, `${writerStatusBefore}
    document.getElementById("writer-test").click();
    await wait(300);
    const outcome = document.getElementById("writer-outcome");
    if (!outcome?.classList.contains("failed") || !outcome.textContent.includes("/login")) log("snap:fail no failed outcome with its fix: " + outcome?.textContent);${writerStatusAfter("/login")}`);
/** No API key set (#366): the writer is listed but cannot be picked, and the key row offers to add one. */
export const writersKeyNotSet = () =>
  writersOpen({ writers: { writers: [anthropicWriter, claudeWriter, agyWriter], summaries_on: false, keys: [], base_url: null, key_store: "the macOS Keychain" } }, `
    const first = document.querySelector("#writer-pick option");
    if (first?.textContent !== "Anthropic API key (not set)" || !first.disabled) log("snap:fail the unset key is not listed first and unpickable: " + first?.textContent);
    if (!document.getElementById("writer-key-state")?.textContent.includes("not set")) log("snap:fail the key row does not say not set");
    if (document.getElementById("writer-key")?.placeholder !== "Add an API key…") log("snap:fail no field to add an API key");
    if (document.getElementById("writer-key-remove")) log("snap:fail Remove shown with no key set");
    // An empty base URL's placeholder reads as an example, not as part of the URL (#452's review).
    const example = document.getElementById("writer-base-url")?.placeholder;
    if (example !== "e.g. https://api.openai.com/v1…") log("snap:fail the base URL's placeholder is " + JSON.stringify(example));`);
/** An API key set: it comes first in the preset order, and a Test of the Anthropic writer passes. */
export const writersKeySet = () =>
  writersOpen({
    writers: { writers: [{ ...anthropicWriter, found: true }, claudeWriter, agyWriter], summaries_on: false, keys: ["anthropic"], base_url: null, key_store: "the macOS Keychain" },
    test_writer: { outcome: "passed", line: "Passed: `anthropic` answered. Summaries are written with it.", settings: null },
  }, `
    if (document.getElementById("writer-pick").value !== "anthropic") log("snap:fail the preset is not the API key");
    if (document.getElementById("writer-model").value !== "claude-haiku-5-5") log("snap:fail the preset model is not the first");
    if (!document.getElementById("writer-key-state")?.textContent.includes(": set")) log("snap:fail the key row does not say set");
    if (document.getElementById("writer-key")?.placeholder !== "Replace the API key…" || !document.getElementById("writer-key-remove")) log("snap:fail no replace or remove");
    const outcome = document.getElementById("writer-outcome");
    if (!outcome?.classList.contains("passed")) log("snap:fail no passed outcome: " + outcome?.textContent);
    ${confirmFirst(`document.getElementById("writer-key-remove").click()`, "remove_api_key", "Remove key", ["Keychain"])}`, true);
/**
 * A local Ollama set by its base URL alone (#367): the OpenAI-compatible API is preset before Claude, its model is typed,
 * its row shows the base URL and no key, and a Test of it passes.
 * The contrast pass (#455) runs here too: its fields' borders.
 */
export const writersOpenAI = (): Fixture => ({
  ...writersOpen({
    writers: { writers: [anthropicWriter, { ...openaiWriter, found: true }, claudeWriter, agyWriter], summaries_on: false, keys: [], base_url: "http://localhost:11434/v1", key_store: "the macOS Keychain" },
    test_writer: { outcome: "passed", line: "Passed: `openai` answered. Summaries are written with it.", settings: null },
  }, `
    if (document.getElementById("writer-pick").value !== "openai") log("snap:fail the preset is not the OpenAI-compatible API");
    const model = document.getElementById("writer-model");
    if (model?.tagName !== "INPUT" || model.value !== "gpt-6-luna") log("snap:fail the model is not a typed field at the first model: " + model?.tagName);
    if (document.getElementById("writer-base-url")?.value !== "http://localhost:11434/v1") log("snap:fail the base URL field does not hold the base URL");
    if (!document.getElementById("writer-openai-state")?.textContent.includes("no key")) log("snap:fail the row does not say no key");
    if (!document.getElementById("writer-openai-remove")) log("snap:fail no Remove with a base URL set");
    const outcome = document.getElementById("writer-outcome");
    if (!outcome?.classList.contains("passed")) log("snap:fail no passed outcome: " + outcome?.textContent);
    ${confirmFirst(`document.getElementById("writer-openai-remove").click()`, "remove_api_key", "Remove", ["http://localhost:11434/v1", "Keychain"])}`, true),
  contrast: true,
});
/** Only Codex: it writes the summaries, PR explanations need Claude Code until Codex is picked, and the plan row and the status line are gone (#1673, #1774). */
export const writersOnlyCodex = () =>
  writersOpen({
    writers: { writers: [{ ...claudeWriter, found: false }, codexWriter, { ...agyWriter, found: false }], summaries_on: true, keys: [], base_url: null, key_store: "the macOS Keychain" },
    brief_writers: briefWritersOf({ found: ["codex"] }),
    settings_files: { settings: '{ "summaries": { "writer": "codex", "model": "gpt-5.6-terra" } }', keymap: null },
  }, `
    const who = document.getElementById("brief-writers");
    if (!who?.textContent.includes("They need Claude Code, which was not found.")) log("snap:fail the setting does not say what is missing");
    const pick = document.getElementById("brief-writer-pick");
    if ([...pick.options].filter((o) => !o.disabled).map((o) => o.value).join() !== "codex/gpt-6.2-sol/medium") log("snap:fail what can be picked: " + [...pick.options].map((o) => o.value + o.disabled).join());
    pick.value = "codex/gpt-6.2-sol/medium";
    pick.dispatchEvent(new Event("change", { bubbles: true }));
    if (!document.getElementById("brief-writer-says")?.textContent.includes("they go to OpenAI.")) log("snap:fail the pick does not name OpenAI");
    if (document.getElementById("brief-writer-use")?.textContent !== "Use Codex") log("snap:fail no button saves the pick");
    if (document.activeElement !== document.getElementById("brief-writer-pick")) log("snap:fail the pick lost the focus");
    if (who.scrollWidth > who.clientWidth) log("snap:fail the setting is wider than the panel");
    who.scrollIntoView({ block: "start" });
    if (document.getElementById("writer-plan-state") || document.getElementById("writer-plan-pick")) log("snap:fail the plan row shows without Claude Code");
    if (document.querySelector(".switchboard-status-line")?.checkVisibility() ?? true) log("snap:fail Claude Code's status line shows without Claude Code");
    if (!document.getElementById("open-files-in")?.checkVisibility()) log("snap:fail the rest of the Switchboard is gone too");
    if (document.getElementById("writer-model").value !== "gpt-5.6-terra") log("snap:fail the model in effect is not shown");`);
/** The writer list cannot be read (spec #1035): the section says so, with Try again, in place of "Looking for writers…". */
export const writersUnread = () =>
  writersOpen({ writers: { __throw: "the server is down" } as never }, `
    const line = document.querySelector("#writers [role=alert]");
    if (!line?.textContent.startsWith("The writers could not be read.")) return log("snap:fail no failed-read line: " + document.getElementById("writers").textContent);
    if (document.getElementById("writers").textContent.includes("Looking for writers")) log("snap:fail the loading line stays beside the error");
    if (![...line.querySelectorAll("button")].some((b) => b.textContent === "Try again")) log("snap:fail the failed read has no Try again");`);
/** #456: a key the Keychain refuses: its error is said in the section's status region, and tied to the key's field. */
export const writersKeyError = () =>
  writersOpen({
    writers: { writers: [anthropicWriter, claudeWriter, agyWriter], summaries_on: false, keys: [], base_url: null, key_store: "the macOS Keychain" },
    set_api_key: { __throw: "the Keychain refused the key" } as never,
  }, `${writerStatusBefore}
    document.getElementById("writer-key").value = "sk-ant-not-a-key";
    document.getElementById("writer-key-save").click();
    await wait(300);
    const error = document.getElementById("writer-key-error");
    if (!error?.textContent.includes("Keychain refused")) return log("snap:fail no key error: " + error?.textContent);
${writerStatusAfter("Keychain refused")}
    const field = document.getElementById("writer-key");
    if (field.getAttribute("aria-invalid") !== "true" || !(field.getAttribute("aria-describedby") ?? "").split(" ").includes("writer-key-error")) log("snap:fail the key error is not tied to its field");`);
/**
 * #510: on Linux the keys are kept in the Secret Service, which the key row, the hints and Remove's dialog name; a save on a
 * machine with no secret store shows the server's words as they are, tied to the key's field.
 */
export const writersSecretService = () =>
  writersOpen({
    writers: { writers: [{ ...anthropicWriter, found: true }, claudeWriter, agyWriter], summaries_on: true, keys: ["anthropic"], base_url: null, key_store: "the Secret Service" },
    set_api_key: { __throw: "No secret store on this machine; install a keyring and libsecret-tools, or pick a CLI writer." } as never,
  }, `${writerStatusBefore}
    if (document.getElementById("writer-key-state")?.textContent !== "Anthropic API key: set, kept in the Secret Service.") log("snap:fail the key row does not name the Secret Service: " + document.getElementById("writer-key-state")?.textContent);
    const field = document.getElementById("writer-key");
    const fieldHint = document.getElementById(field.getAttribute("interestfor") ?? field.dataset.hint ?? "");
    if (!fieldHint?.textContent.includes("kept in the Secret Service")) log("snap:fail the key field's hint does not name the Secret Service: " + fieldHint?.textContent);
    if (document.body.textContent.includes("Keychain")) log("snap:fail the Keychain is named on Linux");
    document.getElementById("writer-key").value = "sk-ant-linux-0001";
    document.getElementById("writer-key-save").click();
    await wait(300);
    const error = document.getElementById("writer-key-error");
    if (error?.textContent !== "No secret store on this machine; install a keyring and libsecret-tools, or pick a CLI writer.") return log("snap:fail no store error: " + error?.textContent);
${writerStatusAfter("pick a CLI writer")}
    ${confirmFirst(`document.getElementById("writer-key-remove").click()`, "remove_api_key", "Remove key", ["Secret Service"])}`);
/** The plan row (spec #1056, #1064), detected and not yet confirmed: it says so, and Confirm turns it to confirmed in place. */
export const writersPlanDetected = () =>
  writersOpen({
    writers: { writers: [claudeWriter, agyWriter], summaries_on: true, keys: [], base_url: null, key_store: "the macOS Keychain" },
    settings_files: { settings: '{ "plan": { "kind": "max", "confirmed": false } }', keymap: null },
    set_plan: '{ "plan": { "kind": "max", "confirmed": true } }',
  }, `
    const state = () => document.getElementById("writer-plan-state")?.textContent;
    if (state() !== "Plan: Max, detected, not confirmed.") return log("snap:fail the plan row says " + state());
    const options = [...document.querySelectorAll("#writer-plan-pick option")].map((o) => o.textContent).join();
    if (options !== "Pro,Max,Ultra,API key,not known") log("snap:fail the plan's choices: " + options);
    if (!document.getElementById("writer-plan-detect")) log("snap:fail no Detect again");
    document.getElementById("writer-plan-confirm").click();
    await wait(300);
    if (state() !== "Plan: Max, confirmed.") log("snap:fail Confirm did not turn the row to confirmed: " + state());
    if (document.getElementById("writer-plan-confirm")) log("snap:fail Confirm stays after it was pressed");`);
/** The plan row confirmed: no Confirm; Detect again shows what it found, and Change sends the plan picked, which the row then shows. */
export const writersPlanConfirmed = () =>
  writersOpen({
    writers: { writers: [claudeWriter, agyWriter], summaries_on: true, keys: [], base_url: null, key_store: "the macOS Keychain" },
    settings_files: { settings: '{ "plan": { "kind": "pro", "confirmed": true } }', keymap: null },
    detect_plan: { plan: { kind: "pro", confirmed: true }, line: "/usage says the Pro plan; your confirmed plan is kept.", settings: null },
    set_plan: '{ "plan": { "kind": "max", "confirmed": true } }',
  }, `
    const state = () => document.getElementById("writer-plan-state")?.textContent;
    if (state() !== "Plan: Pro, confirmed.") return log("snap:fail the plan row says " + state());
    if (document.getElementById("writer-plan-confirm")) log("snap:fail Confirm shown for a confirmed plan");
    document.getElementById("writer-plan-detect").click();
    await wait(300);
    if (!document.getElementById("writer-plan-said")?.textContent.includes("/usage says the Pro plan")) log("snap:fail Detect again's line is not shown: " + document.getElementById("writer-plan-said")?.textContent);
    const sent = [];
    const real = window.fetch;
    window.fetch = (url, init) => {
      if (String(url).endsWith("/set_plan")) sent.push(JSON.parse(init.body));
      return real(url, init);
    };
    const pick = document.getElementById("writer-plan-pick");
    pick.value = "max";
    pick.dispatchEvent(new Event("change"));
    await wait(300);
    if (sent.length !== 1 || sent[0].kind !== "max") log("snap:fail Change sent " + JSON.stringify(sent));
    if (state() !== "Plan: Max, confirmed.") log("snap:fail Change did not turn the row to Max: " + state());`);

/** The gate is visible on the main page and its Settings action opens the writer section. */
export const summariesOff = (): Fixture => ({
  ...list(),
  selected: null,
  map_state: mapState(),
  writers: { writers: [claudeWriter], summaries_on: false, keys: [], base_url: null, key_store: "the macOS Keychain" },
  snapScript: `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    await wait(200);
    const toast = document.getElementById("writer-toast");
    if (!toast.matches(":popover-open") || !toast.querySelector("p")?.textContent.startsWith("Summaries are off")) return log("snap:fail no writer toast");
    const settings = toast.querySelector(".message-body button");
    if (settings?.textContent !== "Settings") return log("snap:fail no Settings action");
    settings.click();
    await wait(200);
    if (!document.querySelector("#map-panel:not([hidden]) #writers")) return log("snap:fail the toast did not open Settings");
    document.getElementById("panel-close").click();
    await wait(100);
    if (!toast.matches(":popover-open") || document.body.dataset.panel === "story") log("snap:fail the writer toast did not stay on the main page");
    const box = toast.getBoundingClientRect();
    if (box.left < 0 || box.right > innerWidth || box.bottom > innerHeight) log("snap:fail the writer toast is clipped");
    log("summaries off ok");`,
  snapDone: "summaries off ok",
});

/**
 * The page opens on a first map's scan with a session listed: the gate never opens over the free map, nor over a build's; it shows on a drawn
 * map and with the first session, and once dismissed stays so through both screens. A writer's failure shows on the scan too.
 */
export const summariesOffScan = (): Fixture => {
  const sessions = busySessions();
  const none = (project: string) => mapState({ project, status: "none", source: null, from: null });
  return {
    ...summariesOff(),
    sessions,
    projects: ["/w/plotkeeper", "/w/falinks", "/w/timburr"].map((path) => ({ path, gone: false, temporary: false })),
    storage: { project: "/w/falinks" },
    map_state: { __by: "project", values: { "/w/plotkeeper": mapState(), "/w/falinks": none("/w/falinks"), "/w/timburr": none("/w/timburr") } },
    map_scan: mapScanOf({ placements: [] }),
    map_draft: { __by: "project", values: { "/w/timburr": draftOf(["app", "cli", "lib"], { groups: [group(["app", "cli", "lib"], "checking")] }) } },
    snapSetup: `
    window.opened = 0;
    const open = HTMLElement.prototype.showPopover;
    HTMLElement.prototype.showPopover = function (...given) {
      if (this.id === "writer-toast") window.opened++;
      return open.apply(this, given);
    };`,
    snapScript: `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    await wait(500);
    const toast = document.getElementById("writer-toast");
    const says = () => (toast.matches(":popover-open") ? toast.querySelector("p").textContent : null);
    const expect = (want, when) => {
      if (want === null ? says() !== null : !says()?.startsWith(want)) log("snap:fail " + when + " the notice says " + says());
    };
    const { openMap } = await import("./map.js");
    const go = async (project, screen) => {
      openMap(project);
      await wait(300);
      if (!document.querySelector(screen)) log("snap:fail " + project + " shows no " + screen);
    };
    if (!document.querySelector("#map .map-scan:not(.map-drafting)")) return log("snap:fail the page did not open on the scan");
    if (window.opened) log("snap:fail the notice opened over the scan as the page loaded");
    __snapEmit("writer-notice", "Summaries are off: claude did not start.");
    expect("Summaries are off: claude", "after a writer's failure on the scan");
    __snapEmit("writer-notice", null);
    expect(null, "after the failure cleared on the scan");
    await go("/w/plotkeeper", "#map .map-canvas .plate");
    expect("Summaries are off: pick", "on a drawn map");
    __snapEmit("sessions", []);
    expect(null, "with no session listed");
    __snapEmit("sessions", ${JSON.stringify(sessions.map((each) => ({ ...each, state: "ended" })))});
    expect(null, "with every session in History");
    __snapEmit("sessions", ${JSON.stringify(sessions)});
    expect("Summaries are off: pick", "as a session arrives");
    await go("/w/timburr", "#map .map-drafting");
    expect(null, "on a build");
    await go("/w/plotkeeper", "#map .map-canvas .plate");
    expect("Summaries are off: pick", "back from the build");
    await go("/w/falinks", "#map .map-scan:not(.map-drafting)");
    expect(null, "as the scan opens");
    await go("/w/plotkeeper", "#map .map-canvas .plate");
    toast.querySelector("button[aria-label=Dismiss]").click();
    await go("/w/falinks", "#map .map-scan:not(.map-drafting)");
    await go("/w/plotkeeper", "#map .map-canvas .plate");
    expect(null, "dismissed, after a scan opened and closed");
    await go("/w/falinks", "#map .map-scan:not(.map-drafting)");
    log("summaries off ok");`,
    budget: 9000,
  };
};
