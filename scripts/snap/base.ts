// What a snap fixture is, and the replies every fixture starts from (#144). A fixture maps a command of the window's
// `Commands` (ui/types.ts) to its `reply`, typed by that map, so `tsc -p scripts/snap` fails on a reply that lacks a field.
// The stub answers a command a fixture leaves out with `null`, which only a `void` command takes: `base` answers every
// other command, and adding one to the map without a reply here fails `tsc` too.

import type { Platform } from "../../ui/settings.ts";
import type { Command, HistoryRow, Reply, Selection } from "../../ui/types.ts";

// A reply that depends on one argument: { __by: "id", values: { <id>: reply } }.
type ByArg<T> = { __by: string; values: Record<string, T> };
// `history`'s reply over the fixture's own sessions, with these rows beside them: the stored and the hidden ones (page.mjs).
type Kept = { __kept: HistoryRow[] };

// The commands whose reply the window reads.
type ReadCommand = { [C in Command]: Reply<C> extends void ? (void extends Reply<C> ? never : C) : C }[Command];

// Beside the replies, the harness's own keys: errors for the log and a script that runs once the UI has drawn (page.mjs). `motion`
// pins `prefers-reduced-motion` for a fixture that tests motion, since the machine's own setting differs (CI's macOS runner asks for reduce).
// `touch` draws the page as on a device with no hover and a coarse pointer.
// `realTime` puts a fixture on the real clock and says why virtual time does not do: it takes seconds of real time, and a loaded machine can
// upset it. Its script starts once the page is ready (page.mjs), not after a set time. Without it a fixture runs on virtual time.
// `budget` is the page's virtual time in ms, for a fixture whose script runs past the default 5 s (snap.mjs).
// `readyWithin`, for the self-check alone, is how many ms its page may take to be ready.
// `heldAnswer`, for the self-check alone, stops the page's virtual time at its first real input, as GitHub's Macs can (shared.mjs).
export type Fixture = { [C in Command]?: Reply<C> | ByArg<Reply<C>> | (C extends "history" ? Kept : never) } & { appErrors?: { message: string; save: boolean }[]; snapSetup?: string; snapScript?: string; snapDone?: string; realPointer?: boolean; realKeys?: boolean; realTime?: string | false; platform?: Platform; motion?: "full" | "reduce"; contrast?: boolean; touch?: boolean; budget?: number; heldAnswer?: boolean; readyWithin?: number; portLine?: boolean; storage?: Record<string, string> };

/**
 * `settled(node)` waits until every transition and scripted movement under the node has ended, the camera's glide included, however slow the
 * machine is; not a CSS animation, such as a spinner or the slide of a sheet. A transition of more than half
 * a second fails: the wait would hide that it became slow. It needs drawn frames, so its fixture is on the real clock (`realTime`).
 */
export const settledHarness = `
    const settled = async (node) => {
      const running = () => node.getAnimations({ subtree: true }).filter((each) => !(each instanceof CSSAnimation) && each.playState === "running");
      for (let left = running(); left.length; left = running()) {
        for (const each of left) if (each instanceof CSSTransition && each.effect.getComputedTiming().activeDuration > 500) log("snap:fail " + each.transitionProperty + " takes " + each.effect.getComputedTiming().activeDuration + " ms on " + each.effect.target.className);
        await Promise.allSettled(left.map((each) => each.finished));
      }
    };`;

/**
 * `until(shown, limit)` waits for what comes next, drawn frame by drawn frame, for `limit` ms at most; the check after it says
 * what is wrong if it never came. It needs drawn frames, as `settled` does.
 */
export const untilHarness = `
    const until = async (shown, limit = 5000) => {
      const end = performance.now() + limit;
      while (!shown() && performance.now() < end) await new Promise(requestAnimationFrame);
    };`;

/**
 * `await foldHolds(what, fold, redraw)`: a press on the `<details>` that `fold()` finds holds, for opening and for shutting, when the page
 * redraws right after it and right before it, before the browser's `toggle` event tells of either (#1616, #1621); and the fold stays open
 * over a redraw when it was opened without a press, as the browser opens it for a word it finds in it. `redraw` draws the fold's region
 * again, at once or within a few awaits; one that never reached the fold fails too. The fold is left as it was. `flipExplanations` is such a
 * redraw for the brief's step and an open part's sheet: off and on again, as `settings.json` read anew.
 */
export const foldHarness = `
    const foldHolds = async (what, fold, redraw) => {
      const settle = () => new Promise((done) => setTimeout(done, 20));
      const press = () => fold().querySelector("summary").click();
      // A redraw either builds the fold anew or takes away what the page's code did not put on it.
      const drawn = async () => {
        fold().dataset.before = "";
        redraw();
        for (let i = 0; i < 200 && fold()?.hasAttribute("data-before"); i++) await null;
        if (!fold() || fold().hasAttribute("data-before")) throw new Error("no redraw reached " + what);
      };
      const leave = async (open) => {
        for (let i = 0; i < 4; i++) {
          await settle();
          await drawn();
          await settle();
          if (fold().open === open) return;
          press();
        }
        throw new Error(what + " could not be " + (open ? "opened" : "shut"));
      };
      const was = fold().open;
      for (const open of [true, false]) {
        const verb = open ? "opens" : "shuts";
        const check = async (when) => {
          await settle();
          const at = fold().open;
          await drawn();
          await settle();
          if (at !== open || fold().open !== open) log("snap:fail " + what + ": the press that " + verb + " it is lost to a redraw " + when + (at === open ? ", at the next redraw" : ""));
        };
        await leave(!open);
        press();
        await drawn();
        await check("right after it");
        await leave(!open);
        await drawn();
        press();
        await check("right before it");
        // The second redraw comes in a task of its own, after the event of what the first one built.
        await leave(!open);
        const { port1, port2 } = new MessageChannel();
        await drawn();
        const again = new Promise((done, failed) => { port1.onmessage = () => drawn().then(done, failed); });
        port2.postMessage(null);
        press();
        await again;
        await check("on each side of it");
      }
      await leave(false);
      fold().open = true;
      await settle();
      await drawn();
      await settle();
      if (!fold().open) log("snap:fail " + what + ": opened without a press, it shuts at a redraw");
      await leave(was);
    };
    const flipExplanations = () => { for (const on of [false, true]) __snapEmit("settings-files", { settings: JSON.stringify({ explanations: on }), keymap: null }); };`;

const noSelection: Selection | null = null;

// The free scan of a repository with no map (#760), which `base`'s map state is: three grey parts, the computed links from App and Cli to Lib,
// two read languages and one not, two folders that look like copies (one ticked), two loose files and a loose test, and Lib split by its
// subfolders (#761).
const scanPart = (id: string, name: string, path: string) => ({ id, name, caption: "Not yet described", purpose: "Not yet described.", holds: [], tier: "interface", paths: [path] });
const scanFile = JSON.stringify({
  version: 2,
  extractors: ["typescript-imports", "go-imports"],
  parts: [scanPart("app", "App", "src/app/"), scanPart("cli", "Cli", "src/cli/"), scanPart("lib", "Lib", "src/lib/")],
  actors: [],
  links: [{ id: "app-lib", from: "app", to: "lib", kind: "import" }, { id: "cli-lib", from: "cli", to: "lib", kind: "import" }],
  ignored: [],
  laws: [],
});

/** Who writes PR explanations and Catch up (#1774): `writer`, Claude Code unless given, with Codex beside it; `found` says which are installed. Claude Code checks the map's text where it is. */
export const briefWritersOf = ({ found = ["claude", "codex"], writer = "claude" }: { found?: string[]; writer?: "claude" | "codex" } = {}): Reply<"brief_writers"> => {
  const claude = { kind: "claude" as const, name: "Claude Code", provider: "Anthropic", model: "opus", effort: "low", found: found.includes("claude") };
  const choices = [
    claude,
    { kind: "claude" as const, name: "Claude Code", provider: "Anthropic", model: "sonnet", effort: "medium", found: found.includes("claude") },
    { kind: "codex" as const, name: "Codex", provider: "OpenAI", model: "gpt-6.2-sol", effort: "medium", found: found.includes("codex") },
  ];
  const by = choices.find((each) => each.kind === writer) ?? claude;
  const reviewer = claude.found ? { kind: claude.kind, name: claude.name, provider: claude.provider } : null;
  return { by, needs: by.found ? null : `${by.name}, which was not found. Install it, then restart plotkeeper.`, choices, reviewer };
};

const setup = {
  map: "system-map.json",
  pr_muted: null,
  agents: [{ file: "CLAUDE.md", present: false, preview: "When you change files, update `system-map.json` and run `plotkeeper map check`, or `npx -y --fetch-retries=0 plotkeeper map check` if plotkeeper is not installed, until it passes. Never remove or loosen a law, or add a link, only to make it pass: say so in the PR instead.\n" }],
  ci: {
    file: ".github/workflows/map-check.yml",
    present: false,
    preview:
      "name: Map check\non: [pull_request]\njobs:\n  map:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v7\n        with:\n          fetch-depth: 0\n      - uses: actions/setup-node@v7\n        with:\n          node-version: 22\n      - run: npx -y plotkeeper map check\n",
  },
};

export const base = {
  agent_summary: null,
  ask: "",
  ask_anchor: { text: "" },
  ask_facts: null,
  ask_why_not: { facts: { sections: [] }, reasons: null },
  cards: { brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] },
  check_output: null,
  failed_check_name: "",
  map_place: {},
  map_save_layout: { positions: {}, tiers: {} },
  map_save_positions: { positions: {}, tiers: {} },
  map_set_tier: { positions: {}, tiers: {} },
  map_set_open: { positions: {}, tiers: {}, open: [], inside: {} },
  map_save_inside: { positions: {}, tiers: {}, open: [], inside: {} },
  map_know: { positions: {}, tiers: {} },
  map_refresher: { positions: {}, tiers: {} },
  map_history: { history: null, entries: [], cursor: null, stop: "start", reached: null },
  map_at: { pr: null, placement: "own", parts: [], removed: 0, unowned: 0, commit: "", short: "", label: "", source: "" },
  map_commit: { commit: "", short: "", label: "", url: null, files: [] },
  map_marks: [],
  stop_log: null,
  map_proof: [],
  map_week: { parts: {}, areas_changed: 0, commits_co_written: 0, session_parts_changed: 0, start: null },
  map_scan: {
    choices: { placed: {}, own: [] },
    map: scanFile,
    files: { app: 12, cli: 1, lib: 30 },
    read_languages: ["TypeScript", "Go"],
    unread_languages: ["Ruby"],
    unrecognised: [],
    run_unavailable: null,
    ignore_candidates: [{ path: "reference-copy/", ticked: false }, { path: "vendor/", ticked: true }],
    loose_files: ["src/index.ts", "src/main.ts"],
    loose_tests: ["tests/app.test.ts"],
    placements: [
      { folder: "src/", files: ["src/index.ts", "src/main.ts"], place: "new", reason: "Code beside src's parts, so its own part", holds_parts: true, copy: false },
      { folder: "tests/", files: ["tests/app.test.ts"], place: "new", reason: "Code no part holds, so its own part", holds_parts: false, copy: false },
      { folder: "reference-copy/", files: [], place: "keep", reason: "May be a copy: leave it out if it is", holds_parts: true, copy: true },
    ],
    splits: { lib: ["src/lib/core/", "src/lib/net/"] },
    dissolved: [],
  },
  map_scan_edit: { choices: { placed: {}, own: [] }, map: scanFile, files: { app: 12, cli: 1, lib: 30 }, read_languages: [], unread_languages: [], unrecognised: [], run_unavailable: null, ignore_candidates: [], loose_files: [], loose_tests: [], placements: [], splits: {}, dissolved: [] },
  law_draft_keep: null,
  law_draft_keep_all: null,
  law_draft: { fills: [], laws: [], dropped: 0, gone: 0, all_failed: false, muted: null, muted_parts: {}, opens_pr: false, estimate: { text: "$0.05–$0.46", measured: null } },
  map_draft: null,
  map_draft_stop: null,
  map_draft_start: { map: scanFile, groups: [{ parts: ["app", "cli", "lib"], zones: [], state: "writing", why: null, redraft: false, undone: false }], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/plotkeeper/system-map.json" },
  map_draft_retry: { map: scanFile, groups: [{ parts: ["app", "cli", "lib"], zones: [], state: "writing", why: null, redraft: false, undone: false }], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/plotkeeper/system-map.json" },
  map_draft_edit: { map: scanFile, groups: [{ parts: ["app", "cli", "lib"], zones: [], state: "writing", why: null, redraft: false, undone: false }], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/plotkeeper/system-map.json" },
  map_draft_undo: { map: scanFile, groups: [{ parts: ["app", "cli", "lib"], zones: [], state: "writing", why: null, redraft: false, undone: false }], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/plotkeeper/system-map.json" },
  map_draft_keep: { map: scanFile, groups: [{ parts: ["app", "cli", "lib"], zones: [], state: "writing", why: null, redraft: false, undone: false }], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/plotkeeper/system-map.json" },
  map_draft_retry_save: { map: scanFile, groups: [{ parts: ["app", "cli", "lib"], zones: [], state: "writing", why: null, redraft: false, undone: false }], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/plotkeeper/system-map.json" },
  map_setup: setup,
  map_setup_agents: setup,
  map_share_pr: { number: 9, url: "https://github.com/someone/plotkeeper/pull/9" },
  map_git: { in_head: false, changed: true, branch: "main", pushed: false, left_out: [] },
  map_git_commit: { in_head: true, changed: false, branch: "main", pushed: false, left_out: [] },
  map_pending_write: { kind: "written", path: "/w/plotkeeper/system-map.json" },
  map_pending_pr: { number: 8, url: "https://github.com/someone/plotkeeper/pull/8" },
  map_edit: { map: scanFile, from: "checkout", created: [], reshaped: [], pending: 0 },
  map_edits_undo: { map: scanFile, from: "checkout", created: [], reshaped: [], pending: 0 },
  map_update_scope: { parts: [], estimate: null, plan: "unknown", run_unavailable: null, prompt: "", leftover: false },
  map_update_start: { map: scanFile, groups: [], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: true, path: "/w/plotkeeper/system-map.json", update: true, proposals: [] },
  map_update_keep: { map: scanFile, from: "checkout", created: [], reshaped: [], pending: 0 },
  map_edits_write: { kind: "written", path: "/w/plotkeeper/system-map.json" },
  map_edits_pr: { number: 9, url: "https://github.com/someone/plotkeeper/pull/9" },
  map_state: { history: null, project: "/w/plotkeeper", main: "/w/plotkeeper", status: "none", source: null, from: null, personal: false, other_map: null, moved: false, root_map: null, import: null, pending: null, problems: [], reference: "origin/main", commit: null, note: null, user: { positions: {}, tiers: {} }, fog: {}, ci: null, ready: [], ratify: [], runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {}, pr_consent: "on", reviews_alone: true },
  open: noSelection,
  pr_brief: null,
  pr_brief_stored: null,
  past_story_gh: "missing",
  pr_to_try: null,
  write_past_story: { kind: "started" },
  pr_panel: { number: 0, title: "", branch: null, head: "", merged: false, brief_head: null, chapters_read: [], since_chapters: [], map_changes: null, files: [] },
  part_catch_up: null,
  pr_diff: { commit: "", short: "", label: "", url: null, files: [] },
  pre_flight_issues: [{ number: 394, title: "Studio: pre-flight — predicted parts, and the brief's expected-against-touched line" }],
  pre_flight_predict: { issue: 394, title: "Studio: pre-flight", parts: ["core"], predicted: true, at: 0 },
  pre_flight_pick: { issue: null, title: "", parts: ["core"], predicted: false, at: 0 },
  pre_flight_clear: null,
  micro_world_explore: { started: true, line: null, prompt: null },
  micro_world_page: "",
  briefs_waiting: null,
  pr_ratify: [],
  pr_map_review: null,
  map_review_start: null,
  pr_map_diff: null,
  ratify_site: { file: "", first: 1, lines: [] },
  projects: [],
  remove_project: [],
  select: noSelection,
  selected: noSelection,
  sessions: [],
  history: { __kept: [] },
  history_row: null,
  erase_facts: { retired_cards: false, unreadable: [] },
  unfinished_deletions: [],
  remove_api_key: null,
  set_api_key: null,
  set_explanations: "{}",
  set_pr_briefs_auto: "{}",
  set_open_files_in: '{ "openFilesIn": "auto" }',
  set_plan: '{ "plan": { "kind": "max", "confirmed": true } }',
  detect_plan: { plan: { kind: "unknown", confirmed: false }, line: "/usage named no plan limits.", settings: null },
  open_in_editor: "main",
  send_guard: { passes: true, reason: null },
  issue_title: { title: "", url: "" },
  rounds: [],
  round_reply: "",
  round_copied: "",
  round_follow_up: "What do you recommend for Q7?",
  plan_files: { root: "/w/plotkeeper", files: [] },
  saved_diffs: { ask: false, found: false },
  settings_files: { settings: null, keymap: null },
  subagent_log: null,
  back_a_law: { kind: "run", id: "19a2f-9" },
  law_patch_open: { kind: "pr", number: 412, url: "https://github.com/someone/app/pull/412" },
  new_law: { kind: "run", id: "19a2f-12" },
  guard_draft: { id: "shell-keeps-order", on: "shell", text: "The shell applies events in the order they were made." },
  turn_file_hunk: null,
  turn_reply: null,
  session_calls: [],
  turn_summary: null,
  part_lines: [],
  ruled_out: [],
  watch: [],
  wired: { wired: true, blocked: null, agents: [] },
  about: { version: "0.2.0", start: 1 },
  writer_notice: null,
  store_notice: null,
  map_restore: { state: "saved", exclude_failed: false },
  writers: { writers: [{ kind: "claude", name: "Claude", found: true, models: ["haiku", "sonnet", "opus", "fable"], efforts: ["", "low", "medium", "high"] }, { kind: "agy", name: "Antigravity", found: true, models: ["gemini-4-neon-low"], efforts: [] }], summaries_on: true, keys: [], base_url: null, key_store: "the macOS Keychain" },
  brief_writers: briefWritersOf(),
  set_brief_writer: "{}",
  test_writer: { outcome: "passed", line: "Passed: `claude` answered. Summaries are written with it.", settings: null },
} satisfies { [C in ReadCommand]: Reply<C> | (C extends "history" ? Kept : never) };
