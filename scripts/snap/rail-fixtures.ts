// Fixtures for the story rail (from the design session for #8, danielrispler/plotkeeper#102): one selected session,
// "#56 · Row controls", in four states (running, at your turn, needing you, idle), with realistic content: 5 turns, summaries as the writer's prompt shapes them (at most 4
// short lines, the first says what the turn did),
// subagents, checks, a permission mode, a model, an estimate, a brief and decision history, and a
// Git line with several tokens. Times are relative to the moment a fixture renders.

import type { Ask, ListedCheck, CheckStatus, Decision, OpenItem, Round, RoundQuestion, Session, SessionState, Subagent, Turn, TurnFile, TurnSummary } from "../../ui/types.ts";
import { base, type Fixture } from "./base.ts";
import { mapState } from "./fixtures-shared.ts";

const MIN = 60e3;

const capabilities = { agent: "claude", asks: true, background_tasks: true, replies: true, permission_mode: true, durations: true, transcript_version: true, transcript_model: true, context: true, turn_trees: true };
const cwd = "/Users/danielrispler/work/plotkeeper/.claude/worktrees/issue-56-row-controls";

// What each turn's summary says; its first line is the turn's Headline (the turn-end intention is the final response's first line).
const summaries: Record<string, TurnSummary["summary"]> = {
  t4: {
    summary:
      "Fixed the two failures `npm run check` found: a clippy lint in a Rust test helper and a UI test that still expected the old row padding.\n" +
      "The row's padding now comes from the fold and delete columns (`--control`), so the test reads the token instead of a hard-coded 12px.\n" +
      "Clippy's `needless_borrow` was unrelated to the UI and is fixed with a one-line change.\n" +
      "`npm run check` passes; nobody looked at the rows in a real window.",
  },
  t3: {
    summary:
      "Made the delete button show on hover and on the selected row, and kept its column empty otherwise.\n" +
      "Keyboard users get it through `:focus-within`, so Tab reaches it.\n" +
      "Not checked: the strip, where rows have no delete.",
  },
  t1: {
    summary:
      "Added a fold toggle to each session row and moved the delete button into its own column.\n" +
      "The toggle sits at the row's start and is drawn only when subagents show under the row.\n" +
      "Both are siblings of the row button, since a button cannot hold a button.",
  },
};

const prompts = [
  "Read issue #56 and plan the row controls",
  "Implement the plan, starting with the fold toggle",
  "worker w1 returned",
  "The delete should show only on hover, and stay on the selected row",
  "Run npm run check and fix what fails",
];

const listed = (statement: string, status: CheckStatus, startedAgo: number, tookMs: number, typical_ms: number | null = null): ListedCheck => ({
  statement, status, started_at: Date.now() - startedAgo, ended_at: status === "running" ? null : Date.now() - startedAgo + tookMs, typical_ms,
});

const file = (path: string, added: number, removed: number, agent: string | null = null): TurnFile => ({ root: cwd, path, from: null, added, removed, agent });
// A check's last run, all the server sends of its runs (#1436).
const lastRun = (call: string, agent: string | null = null) => [{ call, agent }];

const helper = (id: string, name: string, asked: string, type: string, result: string, turn: number, ago: number, running = false): Subagent => ({
  id, parent: "session", kind: "helper", name, asked, agent_type: type, status: running ? "running" : "completed",
  started_at: Date.now() - ago, ended_at: running ? null : Date.now() - ago + 3 * MIN, last_step: running ? { tool: "Grep", detail: "#[0-9a-f]{3,8} ui/style.css" } : null,
  last_touch: null, step_span: null, result: running ? null : result, failed: false, opened: true, faded: !running, turn,
});

const final = [
  "Both failures are fixed and `npm run check` passes.",
  "",
  "**Clippy.** `needless_borrow` in `ui/tests` helper `rail_html`; I dropped the `&`.",
  "",
  "**The test.** `rows.test.mjs` expected 12px of padding on a session row. The row's padding is now `calc(var(--sp-4) + var(--control))`, so the test reads `--control` from `tokens.css`.",
  "",
  "I did not open the window; the rows are checked by their CSS and by the tests only.",
].join("\n");

// The session's turns, the newest one still running unless it `ended`.
const turnsOf = (now: number, running: boolean, ended: boolean): Turn[] => {
  const turnStart = [now - 5 * 60 * MIN, now - 4 * 60 * MIN, now - 3 * 60 * MIN, now - 2 * 60 * MIN, now - 40 * MIN];
  return prompts.map((prompt, i): Turn => ({
    started_at: turnStart[i],
    ended_at: i < 4 ? turnStart[i] + 20 * MIN : ended ? now - 6 * MIN : null,
    prompt,
    id: i < 4 || ended ? `t${i}` : null,
    message: "Done.",
    // The newest turns changed files (#113); the second turn ends with a failed check, which its folded line marks (#117).
    files: i >= 3 ? { files: [file("ui/style.css", 14, 3, "claude"), file("ui/list.ts", 22, 9, "claude"), file("ui/tests/rows.test.mjs", 6, 6)], merged: 0 } : null,
    // The feed lists the newest turn's check that runs or failed (#268).
    listed: i !== 4 ? [] : running
      ? [listed("npm run check", "running", 3 * MIN, 0, 5 * MIN + 40e3)]
      : [listed("cargo clippy --locked --workspace --all-targets -- -D warnings", "failed", 38 * MIN, 41e3)],
    checks: i === 4
      ? [
          { suite: "cargo clippy", worktree: "/r", foreign: false, status: "passed", retries: 1, runs: lastRun("k2", "w1") },
          { suite: "npm run check", worktree: "/r/.claude/worktrees/fix", foreign: true, status: "failed", retries: 0, runs: lastRun("k3") },
        ]
      : [{ suite: "check", worktree: "/r", foreign: false, status: i === 1 ? "failed" : "passed", retries: 0, runs: [] }],
  }));
};

// The open question a `question` session asks.
const questionsOf = (question: boolean): Session["questions"] => question ? [{
  tool_use_id: "toolu_q1", agent: null, turn: 4, answer: "open",
  questions: [{
    question: "Which column should hold the delete button on a row with no subagents?", header: "Delete column", multiSelect: false,
    options: [
      { label: "Keep its column", description: "Reserve the space, so names and glyphs stay aligned on every row." },
      { label: "Collapse the column", description: "Names move left by 20px on rows that cannot be deleted." },
      { label: "Show it in the strip too", description: "The strip gets a delete as well; its buttons are 52px wide." },
    ],
  }],
}] : [];

const session = (state: SessionState, { running = false, question = false } = {}): Session => {
  const now = Date.now();
  const ended = !running && state !== "needs_you";
  const intentions = {
    running: "Reading the delete handler to see why the fold toggle shares its column with the glyph.",
    needs_you: "I need one decision before I change the row layout.",
  };
  const stepTools = { tool: "Edit", detail: `${cwd}/ui/list.ts` };
  const turns = turnsOf(now, running, ended);
  const transcript = {
    intention: ended ? final.split("\n")[0] : intentions[state === "needs_you" ? "needs_you" : "running"],
    steps_ago: ended || state === "needs_you" ? 0 : 7,
    responses: ended ? ["I'll run the full check first.", final] : ["I'll look at how the row lays out its controls."],
    unavailable: null,
    context: { tokens: 85000 },
    branch: "issue-56-row-controls",
    model: "claude-opus-5-5",
    effort: "high",
  };
  return {
    id: "s1", capabilities, model: null, cwd, project: "/Users/danielrispler/work/plotkeeper", folder_name: "issue-56-row-controls", name: null,
    prompt_name: "Row controls", resume_id: "s1", permission_mode: "auto", cleared: [],
    landed: false, off_list: false, last_step: ended ? { tool: "Bash", detail: "Run the full check", command: "npm run check" } : stepTools,
    started_at: now - 5 * 60 * MIN, last_event_at: now - 30e3, turn_span: running ? { start: now - 14 * MIN, end: null } : null,
    last_touch: null, step_span: running ? { start: now - 90e3, end: null } : null, state, agents: (running ? (all: Subagent[]) => all.filter((a) => a.id !== "a2") : (all: Subagent[]) => all)([
      helper("a2", "Write tests for the fold toggle", "Write node tests for the fold toggle in ui/list.ts", "general-purpose", "Added 4 tests; all pass.", 1, 4 * 60 * MIN - 5 * MIN),
      helper("a3", "Find where the delete is styled", "Find every rule that styles `.delete`.", "Explore", "Two rules in `ui/style.css`, none in `ui/list.ts`.", 3, 2 * 60 * MIN),
      helper("a1", "Review the diff", "Review the diff on this branch and list anything that breaks the token rules.", "Explore", "No raw colours; two spacing values bypass the tokens.", 4, 30 * MIN, running),
    ]), asker: state === "needs_you" ? { agent: null, since: now - 3 * MIN } : null,
    prompts: [], turns, blocked_commands: [], returned: null, seen: 3, since_looked: { turns: 2, files: 3, passed: 1, failed: 1, ran: 0 },
    questions: questionsOf(question), stopped_waiting: [],
    transcript,
    identity: { issue: 56, branch: "issue-56-row-controls", pr: 61, worktree: cwd, name: "#56 Row controls" },
    work: {
      kind: "implement", agent_ms: 50 * MIN,
      phases: [{ phase: state === "idle" ? "waiting_on_ci" : "implementing", at: now - 2 * 60 * MIN, agent_ms: 20 * MIN }],
      estimate: { range: state === "idle" ? null : [16 * MIN, 29 * MIN], depends_on_you: state === "needs_you" },
      planning: null,
    },
    unseen: state === "your_turn", line: running ? "Edit ui/list.ts" : "Needs you · 3m",
  };
};

const others = () => {
  const now = Date.now();
  const other = (id: string, name: string, state: SessionState, extra: Partial<Session> = {}): Session => ({
    ...session("your_turn"), id, resume_id: id, prompt_name: name.slice(name.indexOf("·") + 2), identity: { issue: Number(name.slice(1, 3)), branch: null, pr: null, worktree: "", name },
    cwd: `/Users/danielrispler/work/plotkeeper/.claude/worktrees/issue-${name.slice(1, 3)}`, folder_name: `issue-${name.slice(1, 3)}`, state, agents: [], questions: [], turns: [],
    asker: null, unseen: false, line: undefined, landed: false, started_at: now - 3600e3, ...extra,
    transcript: { ...session("your_turn").transcript, context: { tokens: 120000 } },
  });
  return [
    other("s2", "#57 · Name from the prompt", "needs_you", { line: "Which name should a session take from its prompt? · 2m", asker: { agent: null, since: now - 2 * MIN }, questions: [{ tool_use_id: "q", agent: null, turn: 0, answer: "open", questions: [{ question: "Which name should a session take from its prompt?", options: [] }] }] }),
    other("s4", "#55 · Delete default", "running", { line: "Bash cargo test --locked --workspace" }),
    other("s5", "#54 · Subagent terminal", "your_turn", { unseen: true }),
    other("s6", "#48 · Agent deadline", "idle", { landed: true }),
    other("s7", "#41 · Git line in the top bar", "ended"),
  ];
};

const common = {
  ...base,
} satisfies Fixture;

const goal = "Give each session row a fold toggle and a delete, drawn only where a row can use them.";
const answers = [{ question: "Hide the delete with display or visibility?", reply: "visibility" }];
const open: OpenItem[] = [
  { kind: "check", text: "npm run check ended failed" },
  { kind: "open", text: "The strip draws no delete; the History rows show it always." },
  { kind: "unpushed", text: "Uncommitted or unpushed work" },
];

const design = [
  { text: "Hide the delete with visibility, because display would move the row's text.", cite: "" },
];

const decisions: Decision[] = [
  { call: "c1", agent: null, tool: "AskUserQuestion", input: { questions: [{ question: "Hide the delete with display or visibility?", options: [] }] }, answer: { "Hide the delete with display or visibility?": "visibility" }, at: Date.now() - 3 * 60 * MIN, source: "card", mode: null, message: null },
  { call: "c2", agent: null, tool: "ExitPlanMode", input: { plan: "Add a fold toggle and a delete column to each row." }, answer: "allow", at: Date.now() - 4 * 60 * MIN, source: "card", mode: "auto", message: null },
  { call: "c3", agent: null, tool: "Bash", input: { command: "git push -u origin issue-56-row-controls" }, answer: "allow", at: Date.now() - 90 * MIN, source: "terminal", mode: null, message: null },
];

// The answer hook's request for the open question, matched to it by its questions (#892).
const questionAsk: Ask = { nonce: "n1", hook_event_name: "PermissionRequest", tool_name: "AskUserQuestion", agent_id: null, tool_input: { questions: questionsOf(true)[0]?.questions }, asked_ms: Date.now() - 2 * MIN };

// The fixture for a state: its session, the list around it and its brief.
const build = (state: SessionState, { ask = null as Ask | null, withBrief = false } = {}) => {
  const running = state === "running";
  const s = session(state, { running, question: ask === questionAsk });
  const sessions = [s, ...others()].sort((a, b) => ["needs_you", "running", "your_turn", "idle", "ended"].indexOf(a.state) - ["needs_you", "running", "your_turn", "idle", "ended"].indexOf(b.state));
  const turnSummaries = { ...summaries };
  if (running) delete turnSummaries.t4;
  return {
    ...common,
    sessions,
    selected: { session: s, agent: null },
    cards: { brief: null, goal: withBrief ? goal : null, answers: withBrief ? answers : [], open: withBrief ? open : [], design: withBrief ? design.map((line) => ({ ...line, cite: "t1" })) : [], decisions: withBrief ? decisions : [], risk_notes: [], decision_notes: [] },
    watch: ask === null ? [] : [ask],
    ask_facts: {
      sections: [
        { label: "Daniel asked", facts: [{ at: null, text: "Implement the plan, starting with the fold toggle" }] },
        { label: "Steps that edited it", facts: [{ at: Date.now() - 40 * MIN, text: "Edit by the session's agent" }, { at: Date.now() - 38 * MIN, text: "Edit by Explore the rows" }] },
        { label: "Read or searched before the first edit", facts: [{ at: Date.now() - 45 * MIN, text: "Read ui/list.ts" }, { at: Date.now() - 44 * MIN, text: "Grep fold" }] },
      ],
    },
    check_output: { exit_code: 1, tail: "error: test failed, to rerun pass `-p studio-core --lib`\n\nfailures:\n    rows::fold_toggle_is_a_sibling" },
    turn_file_hunk: { text: ["diff --git a/ui/style.css b/ui/style.css", "--- a/ui/style.css", "+++ b/ui/style.css", "@@ -10,4 +10,6 @@", " .rail {", "-  gap: 4px;", "+  gap: var(--sp-3);", "+  padding: 0;", " }", ""].join("\n"), left_out: 0, binary: false, first_line: 11 },
    turn_summary: { __by: "id", values: Object.fromEntries(Object.entries(turnSummaries).map(([id, summary]) => [id, { summary }])) },
    turn_reply: { __by: "index", values: { 0: "Plan: a fold toggle and a delete column.\n\nThe toggle is drawn only when subagents show under the row.", 1: "Implemented the toggle and the delete." } },
    agent_summary: { __by: "agentId", values: { a1: "Reviewed the diff: no raw colours, two spacing values bypass the tokens." } },
  } satisfies Fixture;
};

// The top bar (#127, #386): no item is cut. Every item in the bar sits whole inside it; the project's name is the one that may ellipsize.
const barScript = `
  const top = document.querySelector(".top");
  const room = top.getBoundingClientRect().right;
  for (const item of top.children) {
    if (item.hidden || item.classList.contains("sp") || item.classList.contains("menu")) continue;
    const box = item.getBoundingClientRect();
    if (box.right > room + 0.5) log("snap:fail the bar cuts #" + item.id + " at " + innerWidth);
    if (item.scrollWidth > item.clientWidth + 1 && item.id !== "bar-project") log("snap:fail #" + item.id + " is clipped at " + innerWidth);
  }
  const gear = document.getElementById("settings-button").getBoundingClientRect();
  if (gear.width < 24 || gear.height < 24) log("snap:fail the Settings button is " + gear.width + " x " + gear.height + ", under 24 x 24");
  if (document.getElementById("bar-project").hidden) log("snap:fail the project's name is missing");
  log("bar at " + innerWidth + ": " + [...top.children].filter((i) => !i.hidden && i.id).map((i) => i.id).join(" "));`;

// #892, #899: a plan the answer hook waits on, shown in the plan view in place of the story (B3, D21): the step rail, the first step's
// sections, its files by part (a link and a `new` file), the laws on its part (one named in the plan) and the decision bar. One whose
// wait ended has the timed-out line and the Jump in the bar. Back to the story, the dock holds one row that opens the view again (D34).
const plan = [
  "# Row controls",
  "",
  "## Fold toggle",
  "Add a fold toggle to each row that has subagents, in `ui/list.ts`. Draw the toggle in `ui/fold.ts` with CSS instead of a canvas, so it follows the tokens. Only needs-you has colour, so the toggle stays grey.",
  "- Keep the row's height when it folds.",
  "- Keep the fold state in the core: `core/src/rows.rs`.",
  "",
  "## Delete column",
  "Move the delete into its own column, so the names line up.",
  "",
  "## Verification",
  "- Run `npm run check`.",
  "- Fold a row with two subagents and check its height.",
  "",
  "## Files to modify",
  "- `docs/studio/behaviour/rail.md`",
].join("\n");
const planAsk: Ask = { nonce: "n2", hook_event_name: "PermissionRequest", tool_name: "ExitPlanMode", agent_id: null, tool_input: { plan }, asked_ms: Date.now() - 2 * MIN };
const placed = (path: string, part: string | null, exists = true) => ({ path, relative: path, place: part ? ("part" as const) : ("unowned" as const), part, exists, file: true });
// The plan's files as the server places them, and the map its parts and laws come from.
const planned = (fixture: ReturnType<typeof build>, files = [placed("ui/list.ts", "window"), placed("ui/fold.ts", "window", false), placed("core/src/rows.rs", "core"), placed("docs/studio/behaviour/rail.md", null)]) => ({
  ...fixture,
  plan_files: { root: cwd, files },
  map_state: mapState({ project: fixture.selected.session.project }),
});
/**
 * The session "#56 · Row controls" needing Daniel on the plan `text`, shown in the plan view, its files on the parts of `files`
 * (`[path, part, exists]`), and the map's plan light reading it (#900).
 */
export const planWaiting = (text: string, files: [string, string | null, boolean][]) =>
  planned(build("needs_you", { ask: { ...planAsk, tool_input: { plan: text } } }), files.map(([path, part, exists]) => placed(path, part, exists)));
// The plan view shows in place of the story, the dock above it only while it holds another ask (story 7), and nothing in it is cut
// sideways.
const planViewChecks = `
  const view = document.getElementById("plan-view");
  if (!view.checkVisibility()) throw new Error("no plan view");
  if (document.getElementById("story").checkVisibility()) log("snap:fail #story shows beside the plan view");
  const dock = document.getElementById("dock");
  const others = [...dock.children].filter((node) => !node.classList.contains("plan-row"));
  if (dock.checkVisibility() !== others.length > 0) log("snap:fail #dock shows " + dock.checkVisibility() + " holding " + others.length + " other asks");
  if (document.querySelector("#dock .plan-row")?.checkVisibility()) log("snap:fail the dock shows a row for the plan the view shows");
  if (view.scrollWidth > view.clientWidth + 1) log("snap:fail the plan view scrolls sideways: " + view.scrollWidth + " > " + view.clientWidth);
  const numbers = [...view.querySelectorAll(".plan-steps button")].map((b) => b.textContent);
  if (numbers.join() !== "1,2,3") log("snap:fail the step rail holds " + numbers.join());
  const bar = view.querySelector(".plan-bar").getBoundingClientRect();
  if (bar.bottom > view.getBoundingClientRect().bottom + 0.5) log("snap:fail the decision bar is below the panel's foot");`;
const planScript = `${planViewChecks}
  const labels = [...view.querySelectorAll(".plan-bar .answer-buttons button")].map((b) => b.textContent);
  if (labels.join("|") !== "Approve · auto mode|Approve · I review edits|Change…") log("snap:fail the plan's answers are " + labels.join(", "));
  if (view.querySelector(".plan-bar .change")?.checkVisibility()) log("snap:fail the Change box is open before Change…");
  if (!view.querySelector(".plan-files .editor-link")) log("snap:fail no file opens in the editor");
  if (!view.querySelector(".plan-new")?.textContent.endsWith("new")) log("snap:fail no new file tagged new");
  if (!view.querySelector(".plan-law.named .tag.light")) log("snap:fail no law named in the plan");
  log("plan view: " + [...view.querySelectorAll(".plan-section > .label")].map((l) => l.textContent).join(" | "));`;
// #892, story 7: a watched permission of the same session, while its plan waits, docks above the plan view, its answers pressable.
const permissionAsk: Ask = { nonce: "n3", hook_event_name: "PermissionRequest", tool_name: "Bash", agent_id: null, tool_input: { command: "npm run check", description: "Run the checks" }, asked_ms: Date.now() - MIN };
const withPermission = () => {
  const fixture = planned(build("needs_you", { ask: planAsk }));
  return { ...fixture, watch: [planAsk, permissionAsk] };
};
const withPermissionScript = `${planScript}
  const card = dock.querySelector(".decision");
  const allow = [...(card?.querySelectorAll(".answer-buttons button") ?? [])].map((b) => b.textContent);
  if (allow.join("|") !== "Allow|Deny") log("snap:fail the dock's permission answers are " + allow.join(", "));
  if (dock.getBoundingClientRect().bottom > view.getBoundingClientRect().top + 0.5) log("snap:fail the dock is not above the plan view");`;
// #892: the server refuses the bar's answer, the terminal having answered first. The plan stays read-only, "Answered in the terminal",
// the focus on that line, and the refusal shows in the reply toast, though the story is hidden.
const refusedScript = `
  const approve = [...document.querySelectorAll("#plan-view .plan-bar .answer-buttons button")].find((b) => b.textContent === "Approve · auto mode");
  if (!approve) throw new Error("no Approve · auto mode");
  approve.focus();
  approve.click();
  for (let i = 0; i < 20 && !document.getElementById("reply-toast").checkVisibility(); i++) await new Promise((resolve) => setTimeout(resolve, 50));
  ${planViewChecks}
  const notice = document.getElementById("reply-toast");
  if (!notice.checkVisibility()) log("snap:fail the refusal is not visible while the plan view shows");
  if (!notice.textContent.includes("Answered in the terminal")) log("snap:fail the notice reads " + JSON.stringify(notice.textContent));
  const said = view.querySelector(".plan-bar .plan-answered");
  if (said?.textContent !== "Answered in the terminal") log("snap:fail the bar reads " + JSON.stringify(said?.textContent));
  if (document.activeElement !== said) log("snap:fail the focus is not on the bar's line");`;
const timedOut = () => {
  const fixture = build("needs_you");
  const herdr = { bundle: "dev.herdr.app", program: null, herdr: "t1", app: "Herdr" };
  const s: Session = { ...fixture.selected.session, terminal: herdr, stopped_waiting: [{ tool: "ExitPlanMode", input: { plan }, agent: null }] };
  return planned({ ...fixture, sessions: fixture.sessions.map((other) => (other.id === s.id ? s : other)), selected: { session: s, agent: null } });
};
const timedOutScript = `${planViewChecks}
  const line = view.querySelector(".plan-bar .timed-out");
  if (!line) throw new Error("no timed-out line in the bar");
  if (!line.textContent.startsWith("Timed out: plotkeeper stopped waiting. Answer in the terminal.")) log("snap:fail the line reads " + line.textContent);
  if (/^Mac/.test(navigator.platform) && line.querySelector("button")?.textContent !== "Open in Herdr") log("snap:fail no Jump beside the line");
  if (view.querySelector(".answer-buttons")) log("snap:fail a timed-out plan has answers");`;
// Back to the story: the dock's one row for the plan, which opens the plan view again.
const rowScript = `
  const view = document.getElementById("plan-view");
  [...view.querySelectorAll("button")].find((b) => b.textContent === "Back to the story")?.click();
  // Ended here, not waited for: under virtual time their frames can come only after the script's budget (#1570). A spinner turns for
  // ever, and an animation driven by scrolling has no end in time.
  const ends = (a) => a.timeline instanceof DocumentTimeline && a.effect.getComputedTiming().iterations !== Infinity;
  for (const animation of document.getAnimations().filter(ends)) animation.finish();
  if (view.checkVisibility()) log("snap:fail the plan view still shows");
  if (!document.getElementById("story").checkVisibility()) log("snap:fail the story does not show");
  const row = document.querySelector("#dock .plan-row");
  if (!row?.checkVisibility() || row.textContent !== "Plan waiting: open the plan view") log("snap:fail no plan row in the dock");
  if (document.querySelector("#dock .decision")) log("snap:fail the dock still holds a plan card");
  log("plan row ok");`;
// #901: an answered plan, read-only in the plan view, opened from the story: the latest through the header's Plan link (approved on the
// card in auto mode, or in the terminal), an earlier one through "Earlier plans" (sent back with a note). The bar is one quiet line.
const planDecision = (fields: Partial<Decision>): Decision => ({
  call: "p1", agent: null, tool: "ExitPlanMode", input: { plan }, answer: "allow", at: Date.now() - 20 * MIN, source: "card", mode: "auto", message: null, ...fields,
});
const answered = (decisions: Decision[]) => {
  const fixture = planned(build("your_turn"));
  return { ...fixture, cards: { ...fixture.cards, decisions } };
};
const answeredScript = (open: string, line: string) => `
  ${open}
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  ${planViewChecks}
  const said = view.querySelector(".plan-bar .plan-answered")?.textContent;
  if (said !== ${JSON.stringify(line)}) log("snap:fail the bar reads " + JSON.stringify(said));
  if (view.querySelector(".plan-bar .answer-buttons, .plan-bar .plan-status")) log("snap:fail an answered plan still waits");
  if (document.getElementById("plan-link").checkVisibility()) log("snap:fail the Plan link shows beside the plan view");`;
const byLink = `
  const link = document.getElementById("plan-link");
  if (!link.checkVisibility()) throw new Error("no Plan link");
  link.click();`;
const byEarlier = `
  const rows = [...document.querySelectorAll("#earlier-plans-list button")];
  if (rows.length !== 1) log("snap:fail Earlier plans hold " + rows.length + " plans");
  rows[0]?.click();`;

// One fixture per state of the rail. `railStates` is what `npm run snap:rail` renders.
export const railStates = {
  railRunning: () => build("running"),
  railYourTurn: () => ({ ...build("your_turn"), snapScript: barScript }),
  // The contrast pass (#455) runs here too.
  railNeeds: () => ({ ...build("needs_you", { ask: questionAsk }), snapScript: barScript, contrast: true }),
  railIdle: () => build("idle", { withBrief: true }),
  railPlanAsk: () => ({ ...planned(build("needs_you", { ask: planAsk })), snapScript: planScript }),
  railPlanTimedOut: () => ({ ...timedOut(), snapScript: timedOutScript }),
  railPlanRow: () => ({ ...planned(build("needs_you", { ask: planAsk })), snapScript: rowScript, snapDone: "plan row ok" }),
  railPlanWithPermission: () => ({ ...withPermission(), snapScript: withPermissionScript }),
  railPlanRefused: () => ({ ...planned(build("needs_you", { ask: planAsk })), answer: { __throw: "Answered in the terminal" } as never, snapScript: refusedScript }),
  railPlanApproved: () => ({ ...answered([planDecision({})]), snapScript: answeredScript(byLink, "Approved · auto mode") }),
  railPlanTerminal: () => ({ ...answered([planDecision({ source: "terminal", mode: null })]), snapScript: answeredScript(byLink, "Approved in the terminal") }),
  railPlanSentBack: () => ({
    ...answered([
      planDecision({ call: "p0", at: Date.now() - 50 * MIN, answer: "deny", mode: null, message: "Split the fold toggle into its own step.\nThen the delete." }),
      planDecision({ input: { plan: "# Row controls, again\n\n## Fold toggle\nAdd the toggle." } }),
    ]),
    snapScript: answeredScript(byEarlier, "Sent back: Split the fold toggle into its own step."),
  }),
};

// #444: the rail's header in two lines, at a narrow rail. Line 1 the logo, then the name on one line with an ellipsis, its full text
// in the page and scrolling in place on hover; line 2 the verdict, the mode and the phase, the needs-you verdict in its colour.
const longName = "Check that every snap fixture of the rail renders in…";
const headerScript = (phase: boolean) => `
  ${phase ? 'document.getElementById("session-details").click();' : 'if (document.getElementById("session-details").checkVisibility()) log("snap:fail Decision mode shows Details");'}
  document.querySelector(".map-stage").style.setProperty("--panel-w", "320px");
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  const name = document.getElementById("session-name");
  const full = "#56 · ${longName}";
  const box = (id) => document.getElementById(id).getBoundingClientRect();
  const nameBox = name.getBoundingClientRect();
  if (name.textContent !== full) log("snap:fail the name's text is " + JSON.stringify(name.textContent));
  if (name.title || !name.classList.contains("cut")) log("snap:fail the name is not cut text that scrolls in place: " + JSON.stringify(name.title));
  if (nameBox.height >= 2 * parseFloat(getComputedStyle(name).fontSize)) log("snap:fail the name's line is " + nameBox.height + "px high, more than one line");
  if (name.scrollWidth <= name.clientWidth) log("snap:fail the name does not overflow its line: " + name.scrollWidth + " <= " + name.clientWidth);
  const mark = box("mark");
  if (!(document.getElementById("mark").compareDocumentPosition(name) & Node.DOCUMENT_POSITION_FOLLOWING) || mark.right > nameBox.left + 0.5
      || mark.bottom <= nameBox.top || mark.top >= nameBox.bottom) log("snap:fail the logo does not precede the name on its line");
  for (const id of ["state", "mode"${phase ? ', "phase"' : ""}]) {
    const item = box(id);
    if (!document.getElementById(id).textContent) log("snap:fail line 2 has no " + id);
    if (item.top < nameBox.bottom - 0.5) log("snap:fail #" + id + " is not on the line under the name");
  }
  const [state, mode] = [box("state"), box("mode")];
  if (mode.top >= state.bottom || mode.bottom <= state.top) log("snap:fail the verdict and the mode are not on one line");
  ${phase ? 'const p = box("phase"); if (p.top >= state.bottom || p.bottom <= state.top) log("snap:fail the phase is not on the verdict\'s line");' : `
  const probe = document.createElement("span");
  probe.style.color = "var(--needs-you)";
  document.body.append(probe);
  const want = getComputedStyle(probe).color;
  probe.remove();
  const got = getComputedStyle(document.getElementById("state")).color;
  if (got !== want) log("snap:fail the needs-you verdict is " + got + ", not " + want);`}
  log("header: " + [...document.querySelectorAll(".rail-h p")].map((p) => p.textContent.trim()).join(" | "));`;
const withHeader = (fixture: ReturnType<typeof build>, phase: boolean) => {
  fixture.selected.session.prompt_name = longName;
  return { ...fixture, snapScript: headerScript(phase) };
};

// #447: the "⋯" menu opens at its button, under it and inside the window, and flips over it when the button is near the window's
// bottom edge; it lists only Rename, Mark unseen and Delete, as they apply. The rail's header does not scroll in the panel, so the
// flipped case moves the panel down until the button is near the bottom edge, as a rail scrolled there would put it.
// Near the bottom, the panel's slide-in is turned off too: a render that starts late under load would otherwise animate its transform
// up from 0 while the menu is measured.
const menuScript = (want: string[], nearBottom: boolean) => `
  const frame = () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  ${nearBottom ? 'Object.assign(document.getElementById("map-panel").style, { top: "auto", bottom: "auto", height: "120px", animation: "none", transform: "translateY(" + (innerHeight - 90) + "px)" }); await frame();' : ""}
  const more = document.getElementById("rail-more");
  const menu = document.getElementById("rail-actions");
  more.click();
  await frame();
  if (!menu.matches(":popover-open")) return log("snap:fail the menu did not open");
  const b = more.getBoundingClientRect(), m = menu.getBoundingClientRect();
  const labels = [...menu.querySelectorAll("button")].filter((x) => x.checkVisibility()).map((x) => x.textContent);
  if (labels.join() !== ${JSON.stringify(want.join())}) log("snap:fail the menu lists " + labels.join(", "));
  if (m.left < 0 || m.top < 0 || m.right > innerWidth || m.bottom > innerHeight) log("snap:fail the menu leaves the window: " + JSON.stringify(m));
  if (m.right < b.left || m.left > b.right) log("snap:fail the menu is not in line with its button: menu " + m.left + "–" + m.right + ", button " + b.left + "–" + b.right);
  ${nearBottom
    ? 'if (m.bottom > b.top + 0.5 || b.top - m.bottom > 16) log("snap:fail the menu is not right over its button: menu bottom " + m.bottom + ", button top " + b.top);'
    : 'if (m.top < b.bottom - 0.5 || m.top - b.bottom > 16) log("snap:fail the menu is not right under its button: menu top " + m.top + ", button bottom " + b.bottom);'}
  log("menu " + labels.join(", ") + " at " + [m.left, m.top, m.right, m.bottom].map(Math.round) + "; button at " + [b.left, b.top, b.right, b.bottom].map(Math.round));`;

// A session at Daniel's turn that he has already seen, so Mark unseen applies.
const seen = (fixture: ReturnType<typeof build>) => {
  fixture.selected.session.unseen = false;
  return fixture;
};

// Spec #967, ticket #977: Context mode, in place of Where we were and the folded Brief, and the header's chip and issue link. #56's issue
// title comes from the server's `gh`; one round of the session's was answered on the page.
const issueTitles = { __by: "issue", values: { 56: { title: "Studio: row controls, a fold toggle and a delete on each row", url: "https://github.com/danielrispler/plotkeeper/issues/56" } } };
// The writer's own words, which a round stored before spec #998 has empty.
const unwritten = { context: "", title: "", kind: "", dilemma: "", example: "", why: "", added: false };
const answeredRound: Round = {
  session_id: "s1", turn: "s1@1", added_at: Date.now() - 100 * MIN, accept_all: true, copied: null, copied_form: null, status: "answered", joined: false,
  questions: [
    { label: "Q3", question: "Should the strip draw a delete too?", recommendation: "No: the strip's rows are too narrow.", recommended: null, options: [{ name: "No delete in the strip", hint: "Rows stay 52px", quote: "No delete in the strip.", outcome: "" }, { name: "A delete in the strip", hint: "Wider rows", quote: "A delete in the strip.", outcome: "" }], terminal: false, dropped: 0, ...unwritten },
    { label: "Q4", question: "Fold the subagents by default?", recommendation: null, recommended: null, options: [], terminal: false, dropped: 0, ...unwritten },
  ],
  answer: { source: "form", picks: [{ kind: "recommended" }, { kind: "own", text: "Only past the third subagent." }], raw: null, note: null },
};
const withContext = (fixture: ReturnType<typeof build>, edit: (s: Session) => void = () => {}) => {
  edit(fixture.selected.session);
  return { ...fixture, issue_title: issueTitles, rounds: [answeredRound] };
};
// What every Context mode fixture checks: the session panel at the story's top (#1023), nothing of the banner or the Brief fold, nothing
// cut sideways; its purpose opens the Goal, the last decision and the facts' fold.
const contextChecks = `
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  await wait(200);
  const context = document.getElementById("session-panel");
  if (!context?.checkVisibility()) throw new Error("no Context mode");
  if (document.getElementById("banner") || document.getElementById("brief-fold")) log("snap:fail Where we were or the Brief fold is still drawn");
  if (context.parentElement.nextElementSibling?.id !== "now-asked") log("snap:fail Context mode is not at the story's top");
  if (context.scrollWidth > context.clientWidth + 1) log("snap:fail Context mode scrolls sideways");
  if (document.getElementById("feed").checkVisibility() || document.getElementById("decisions").checkVisibility()) log("snap:fail the feed or the Decisions fold shows beside the session panel");
  const purpose = context.querySelector(".card-purpose");
  const state = context.querySelector(".card-state")?.textContent;
  purpose.click();
  await wait(100);
  const said = (cls) => context.querySelector(".card-goal > ." + cls)?.textContent ?? null;
  const fold = context.querySelector(".context-fold");
  // The issue shows once (spec #998): in the title when the name leads with "#N · ", else on line 2.
  const link = document.querySelector("#session-name a") ?? document.querySelector("#issue a");`;
const contextIdleScript = `${contextChecks}
  if (purpose.querySelector(".card-purpose-text").textContent !== "#56 · Studio: row controls, a fold toggle and a delete on each row") log("snap:fail the purpose reads " + purpose.textContent);
  if (purpose.getAttribute("aria-expanded") !== "true") log("snap:fail the purpose's press did not open it");
  if (!said("context-goal")?.startsWith("Goal Give each session row")) log("snap:fail the Goal reads " + said("context-goal"));
  if (said("context-decided") !== "You decided: Only past the third subagent. · Q4 Fold the subagents by default?") log("snap:fail the last decision reads " + said("context-decided"));
  if (!/^Idle · \\d+m ago$/.test(state)) log("snap:fail the state reads " + state);
  if (context.querySelector(".since-lead")?.textContent !== "Since you looked · 2") log("snap:fail the timeline's label reads " + context.querySelector(".since-lead")?.textContent);
  // Started as /implement, now in triage: the chip says triage (Q41).
  document.getElementById("session-details").click();
  if (!document.getElementById("chip").checkVisibility() || document.getElementById("chip").textContent !== "triage") log("snap:fail the chip reads " + document.getElementById("chip").textContent);
  if (link?.textContent !== "#56" || link.href !== "https://github.com/danielrispler/plotkeeper/issues/56") log("snap:fail the issue link is " + link?.outerHTML);
  if (!link.closest("#session-name") || document.getElementById("issue").textContent !== "") log("snap:fail the issue does not show once, in the title: " + document.getElementById("issue").outerHTML);
  const summary = fold.querySelector("summary");
  if (summary.textContent !== "4 decided · 19 facts · #56") log("snap:fail the fold reads " + summary.textContent);
  summary.click();
  await wait(100);
  const body = fold.textContent;
  for (const words of ["Studio: row controls, a fold toggle and a delete on each row", "Decisions", "Q3 Should the strip draw a delete too? No: the strip's rows are too narrow. · on the page", "Open", "Design so far", "Facts", "Checked", "Agent's claim"]) {
    if (!body.includes(words)) log("snap:fail the open fold lacks " + JSON.stringify(words));
  }
  if (fold.querySelector(".copy-icon")?.getAttribute("aria-label") !== "Copy the decisions as Markdown") log("snap:fail Decisions has no Copy as Markdown");
  log("context: " + [...context.querySelectorAll(".card-goal > p")].map((p) => p.textContent).join(" | "));`;
const contextRunningScript = `${contextChecks}
  if (!/^Running · \\d+[mh]( · \\d+ subagents?)?$/.test(state)) log("snap:fail the state reads " + state);
  const live = context.querySelector(".since-turn.live");
  if (live?.querySelector(".since-h")?.textContent !== "Reading the delete handler to see why the fold toggle shares its column with the glyph.") log("snap:fail the live row is not the Intention: " + live?.querySelector(".since-h")?.textContent);
  if (!live?.querySelector(".since-step")?.textContent.startsWith("Edit · ")) log("snap:fail the live row has no step: " + live?.querySelector(".since-step")?.textContent);
  if (document.getElementById("intention-line").checkVisibility() || document.getElementById("step").checkVisibility()) log("snap:fail the Intention or the step shows twice");
  if (document.getElementById("chip").checkVisibility()) log("snap:fail the chip shows with Details closed");
  document.getElementById("session-details").click();
  if (!document.getElementById("chip").checkVisibility() || document.getElementById("chip").textContent !== "implement") log("snap:fail the chip reads " + document.getElementById("chip").textContent);`;
const contextNoIssueScript = `${contextChecks}
  if (link || document.getElementById("issue").textContent) log("snap:fail a session with no issue shows " + document.getElementById("issue").outerHTML);
  if (!purpose.textContent.startsWith("Give each session row")) log("snap:fail with no issue the purpose is not the Goal: " + purpose.textContent);
  if (fold.querySelector("summary").textContent.includes("#")) log("snap:fail the fold names an issue: " + fold.querySelector("summary").textContent);`;

// The hold (ticket #977): the mode decided when the session was selected stays while Daniel reads; only the layout waits, so a new ask
// still docks at once. Selecting the session again decides it afresh.
const holdRead = `
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  await wait(200);
  const context = () => document.getElementById("session-panel");
  const shows = (id) => document.getElementById(id).checkVisibility();
  const update = async (session) => { __snapEmit("sessions", [session]); __snapEmit("selected", { session, agent: null }); await wait(200); };`;
const holdToNeeds = () => {
  const fixture = withContext(build("your_turn"));
  const s = fixture.selected.session;
  const needs: Session = { ...s, state: "needs_you", asker: { agent: null, since: Date.now() }, turns: s.turns.map((t, i) => (i === 4 ? { ...t, ended_at: null } : t)) };
  return {
    ...fixture,
    snapScript: `${holdRead}
  if (!context()) throw new Error("no Context mode at the start");
  if (shows("state") || shows("block")) log("snap:fail the ordinary header facts show while Details is closed");
  await update(${JSON.stringify(needs)});
  __snapEmit("ask", ${JSON.stringify([permissionAsk])});
  await wait(200);
  if (!context()?.checkVisibility()) log("snap:fail a change to Needs you while Context mode shows left it");
  if (!shows("state") || !shows("block") || document.getElementById("block").textContent !== "permission") log("snap:fail the closed header lost Needs you or its block");
  if (shows("intention-label")) log("snap:fail the layout went to Decision mode's Why it asks");
  // The card says the session needs Daniel, with ↑ to what it asks (#1023).
  const needsLine = context().querySelector(".card-state");
  if (!needsLine?.textContent.startsWith("Needs you") || !needsLine.querySelector(".card-up")) log("snap:fail the card's state is not Needs you with ↑: " + needsLine?.textContent);
  const card = document.querySelector("#dock .decision");
  const answers = [...(card?.querySelectorAll(".answer-buttons button") ?? [])].map((b) => b.textContent);
  if (!shows("dock") || answers.join("|") !== "Allow|Deny") log("snap:fail the permission is not in the dock at once: " + answers.join(", "));
  for (const answer of card.querySelectorAll(".answer-buttons button")) {
    const look = getComputedStyle(answer);
    if (look.backgroundColor === "rgba(0, 0, 0, 0)" || look.color !== getComputedStyle(card.querySelector(".asked") ?? card).color) log("snap:fail " + answer.textContent + " is quiet while it needs Daniel: " + look.color + " on " + look.backgroundColor);
  }
  log("held: Context mode, the dock asks " + answers.join(", "));`,
  } satisfies Fixture;
};
const holdToRunning = () => {
  const fixture = withContext(build("needs_you", { ask: questionAsk }));
  const s = fixture.selected.session;
  const running: Session = { ...s, state: "running", asker: null, questions: s.questions.map((q) => ({ ...q, answer: { answered: { [q.questions[0]?.question ?? ""]: "Keep its column" } } })) };
  return {
    ...fixture,
    watch: [],
    select: { __by: "id", values: { s1: { session: running, agent: null } } },
    snapScript: `${holdRead}
  if (context()) throw new Error("Context mode shows at the start");
  const label = () => shows("intention-label") && document.getElementById("intention-label").textContent;
  if (label() !== "Why it asks") throw new Error("no Why it asks at the start");
  await update(${JSON.stringify(running)});
  if (context()) log("snap:fail a change away from Needs you while Decision mode shows left it");
  if (label() !== "Latest from the agent") log("snap:fail the answered request's label reads " + label());
  // Selecting the session again: its row's press closes its story, and a second opens it, decided afresh.
  const row = () => document.querySelector('#groups .session-row[data-key="s1 "]');
  const press = async () => { row().dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, buttons: 1 })); await wait(300); };
  await press();
  await press();
  if (!context()?.checkVisibility()) log("snap:fail selected again, the session is not in Context mode");
  if (shows("intention-label") || [...document.querySelectorAll("#feed .label")].some((l) => l.textContent === "So far this turn")) log("snap:fail Decision mode's layout is left over");
  if (shows("dock")) log("snap:fail the dock still holds the answered question");
  log("reselected: Context mode");`,
  } satisfies Fixture;
};

// Spec #967, ticket #978: the planning view. A grilling turn of #56's session asks two questions, Q8 and Q9; the round opens in the plan
// view's place, one question per step, and the bar answers the whole round. Its buttons follow where the session runs.
const grillMessage = [
  "The fold toggle is in; two things decide the delete.",
  "",
  "## Where it stands",
  "Rows fold, and the delete has its own column.",
  "",
  "## Q8: Delete in the strip",
  "Should the strip's rows get a delete too?",
  "- **(a) No delete in the strip.** The strip's rows stay 52px and only the list deletes.",
  "- **(b) A delete in the strip.** Rows widen to 72px, so fewer fit.",
  "",
  "➡️ Recommended: (a), the strip stays narrow.",
  "",
  "## Q9: Confirm",
  "Should a delete ask first?",
  "- **(a) Ask every time.** A dialog names the session.",
  "- **(b) Undo instead.** A toast offers Undo for 5 seconds.",
  "",
  "➡️ Recommended: (b), an undo toast, since a dialog slows every delete.",
].join("\n");
const grillRound = (fields: Partial<Round> = {}): Round => ({
  session_id: "s1", turn: "t4", status: "open", added_at: Date.now() - MIN, accept_all: true, answer: null, copied: null, copied_form: null,
  questions: [
    {
      label: "Q8", question: "Should the strip's rows get a delete too?", recommendation: "(a), the strip stays narrow.", recommended: 0, terminal: false, dropped: 0,
      options: [
        { name: "No delete in the strip", hint: "Rows stay 52px", quote: "(a) No delete in the strip. The strip's rows stay 52px and only the list deletes." },
        { name: "A delete in the strip", hint: "Rows widen to 72px", quote: "(b) A delete in the strip. Rows widen to 72px, so fewer fit." },
      ],
    },
    {
      label: "Q9", question: "Should a delete ask first?", recommendation: "(b), an undo toast, since a dialog slows every delete.", recommended: 1, terminal: false, dropped: 0,
      options: [
        { name: "Ask every time", hint: "A dialog names it", quote: "(a) Ask every time. A dialog names the session." },
        { name: "Undo instead", hint: "A toast for 5 seconds", quote: "(b) Undo instead. A toast offers Undo for 5 seconds." },
      ],
    },
  ],
  ...fields,
}) as Round;
const herdrTerminal = { bundle: "dev.herdr.app", program: null, herdr: "t1", app: "Herdr" };
const ghosttyTerminal = { bundle: "com.mitchellh.ghostty", program: "ghostty", herdr: null, app: "Ghostty" };
const unknownTerminal = { bundle: null, program: "xterm", herdr: null, app: null };
type Grilling = { round?: Round; terminal?: Session["terminal"]; state?: SessionState; guard?: { passes: boolean; reason: string | null }; ask?: Ask | null };
// #56's session ending a grilling turn that asks the round: its last turn ended, its message the agent's, in `terminal`.
export const grilling = ({ round = grillRound(), terminal = herdrTerminal, state = "needs_you", guard = { passes: true, reason: null }, ask = null }: Grilling = {}) => {
  const fixture = build(state, { ask, withBrief: true });
  const s = fixture.selected.session;
  s.work.planning = "planning";
  s.terminal = terminal;
  s.asker = state === "needs_you" ? { agent: null, since: Date.now() - MIN } : null;
  const last = s.turns[4];
  if (last) Object.assign(last, { id: "t4", ended_at: Date.now() - MIN, prompt: "/grilling 56" });
  s.transcript = { ...s.transcript, responses: [grillMessage], intention: "The fold toggle is in; two things decide the delete." };
  return { ...fixture, rounds: [round], send_guard: guard, round_reply: "Q8: (a), the strip stays narrow.\nQ9: Undo instead", round_copied: "Q8: (a), the strip stays narrow.\nQ9: Undo instead" } satisfies Fixture;
};
// What every planning view fixture checks: the view in place of the story, nothing cut sideways.
const roundChecks = `
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  await wait(200);
  const view = document.getElementById("plan-view");
  if (!view.checkVisibility()) throw new Error("no planning view");
  if (document.getElementById("story").checkVisibility()) log("snap:fail #story shows beside the planning view");
  if (view.getAttribute("aria-label") !== "Questions") log("snap:fail the view is labelled " + view.getAttribute("aria-label"));
  if (view.scrollWidth > view.clientWidth + 1) log("snap:fail the planning view scrolls sideways: " + view.scrollWidth + " > " + view.clientWidth);
  const bar = () => [...view.querySelectorAll(".plan-bar .answer-buttons button")].map((b) => b.textContent + (b.getAttribute("aria-disabled") === "true" ? " (off)" : "") + (b.classList.contains("primary") ? " (main)" : ""));
  const said = (selector) => view.querySelector(selector)?.textContent ?? null;
  const status = () => said(".plan-bar .plan-status");
  const dialog = document.getElementById("round-full");`;
// The round opened full size with ⤢ (spec #998, ticket #1005): the card's checks read the modal dialog from then on.
const fullChecks = `${roundChecks}
  view.querySelector(".round-expand").click();
  await wait(200);
  const card = dialog;
  if (!card.matches(":modal")) log("snap:fail ⤢ did not open the full-size view");
  if (card.scrollWidth > card.clientWidth + 1) log("snap:fail the full-size view scrolls sideways: " + card.scrollWidth + " > " + card.clientWidth);
  const inCard = (selector) => card.querySelector(selector)?.textContent ?? null;`;
// Spec #998, ticket #1004: card B, "side by side". Four questions with the writer's own words, the fourth added by a wake-up turn.
const written = (fields: Partial<RoundQuestion> & Pick<RoundQuestion, "label" | "question" | "options">): RoundQuestion =>
  ({ recommendation: null, recommended: null, terminal: false, dropped: 0, ...unwritten, ...fields }) as RoundQuestion;
export const cardRound = (fields: Partial<Round> = {}): Round =>
  grillRound({
    questions: [
      written({
        label: "Q8", question: "Should the strip's rows get a delete too?", title: "A delete in the strip", kind: "ux", recommendation: "(a), the strip stays narrow.", recommended: 0,
        dilemma: "The strip's rows are 52px; a delete button would make them wider.", example: "Daniel deletes a finished session straight from the strip.",
        why: "Rows keep their size, and the list already deletes.",
        options: [
          { name: "No delete", hint: "Only the list deletes", outcome: "He opens the list and deletes it there.", quote: "(a) No delete in the strip. The strip's rows stay 52px and only the list deletes." },
          { name: "Delete in strip", hint: "Rows widen to 72px", outcome: "One click deletes it, but fewer rows fit.", quote: "(b) A delete in the strip. Rows widen to 72px, so fewer fit." },
        ],
      }),
      written({
        label: "Q9", question: "Should a **delete** ask first?", title: "Does a **delete** ask first?", kind: "workflow", recommendation: "(b), an undo toast, since a dialog slows every delete.", recommended: 1,
        dilemma: "A delete cannot be taken back once it is done.", example: "Daniel deletes the wrong session by mistake.",
        why: "A dialog slows every delete; an undo costs nothing when he is right.",
        options: [
          { name: "Ask every time", hint: "A dialog names the session", outcome: "A dialog stops him; he cancels.", quote: "(a) Ask every time. A dialog names the session." },
          { name: "Undo instead", hint: "A toast for 5 seconds", outcome: "The row goes; a toast offers Undo for 5 seconds.", quote: "(b) Undo instead. A toast offers Undo for 5 seconds." },
          { name: "Both", hint: "Dialog, then toast", outcome: "He confirms, and still has 5 seconds to undo.", quote: "(c) Both." },
        ],
      }),
      written({
        label: "Q10", question: "Where does the fold toggle live?", title: "Fold toggle's place", kind: "product", recommendation: "(a), on the row.", recommended: 0,
        dilemma: "The toggle can sit on each row or in the header.", example: "Daniel folds one session's subagents and leaves another open.",
        why: "A toggle per row folds one session at a time.",
        options: [
          { name: "On the row", hint: "One toggle per row", outcome: "Only that row folds.", quote: "(a) On the row." },
          { name: "In the header", hint: "One toggle for all", outcome: "Every row folds together.", quote: "(b) In the header." },
        ],
      }),
      written({
        label: "Q11", question: "Should the toggle remember its state?", title: "Remember the fold?", kind: "scope", added: true,
        recommendation: "Remember it per session, and forget it after a restart of plotkeeper.", recommended: null,
        dilemma: "A subagent finished and the agent raised this after the first round.", example: "Daniel restarts plotkeeper and opens the same session.",
        why: "A per-session memory is small and never wrong.",
        options: [
          { name: "Remember", hint: "Kept across restarts", outcome: "The row opens as he left it.", quote: "(a) Remember." },
          { name: "Forget", hint: "Opens folded", outcome: "The row opens folded again.", quote: "(b) Forget." },
        ],
      }),
    ],
    ...fields,
  });
const cardChecks = `${fullChecks}
  const tags = () => [...card.querySelectorAll(".plan-tags .tag")].map((t) => t.textContent);
  const cols = [...card.querySelectorAll(".round-option")];
  for (const empty of card.querySelectorAll(".round-dilemma, .round-example, .round-outcome, .round-hint, .round-why-line")) if (!empty.textContent.trim()) log("snap:fail an empty line: " + empty.className);`;
// Step 1 of the four, then step 4 (added, its recommendation held by no option).
const cardBScript = `${cardChecks}
  if (card.querySelector(".plan-title").textContent !== "A delete in the strip") log("snap:fail the title is " + card.querySelector(".plan-title").textContent);
  if (tags().includes("new")) log("snap:fail step 1 is marked new");
  if (cols.length !== 2 || cols.some((c) => !c.querySelector(".round-outcome"))) log("snap:fail a column has no outcome");
  if (cols[0].querySelector(".round-pill")?.textContent !== "recommended") log("snap:fail the recommended chip is not on the first column");
  if (!card.querySelector(".round-why-line")?.textContent.startsWith("Why No delete: ")) log("snap:fail the why line is " + inCard(".round-why-line"));
  if (card.textContent.includes("Pre-selected")) log("snap:fail the Pre-selected hint is still there");
  log("card B: " + tags().join(" | ") + "; " + cols.length + " columns");`;
const cardUnmatchedScript = `${cardChecks}
  [...card.querySelectorAll(".plan-steps button")][3].click();
  await wait(100);
  if (!tags().includes("new")) log("snap:fail the added question is not marked new: " + tags());
  const line = card.querySelector(".round-agent-says");
  if (!line?.textContent.startsWith("Agent recommends: Remember it per session")) log("snap:fail the unmatched line is " + line?.textContent);
  if (card.querySelectorAll(".round-option").length !== 2) log("snap:fail the unmatched recommendation made a column");
  if (card.querySelector(".round-agent-says").getBoundingClientRect().width < card.querySelector(".round-rows").getBoundingClientRect().width - 2) log("snap:fail the unmatched line is not one full line");
  log("unmatched: " + tags().join(" | "));`;
// A round stored before ticket 03: the question text and the hints, with no empty line.
const cardEmptyScript = `${cardChecks}
  if (card.querySelector(".plan-title").textContent !== "Should the strip's rows get a delete too?") log("snap:fail the title is " + card.querySelector(".plan-title").textContent);
  if (card.querySelector(".round-dilemma, .round-example, .round-outcome, .round-why-line")) log("snap:fail an empty-fields round draws a line it has no words for");
  if (!cols.every((c) => c.querySelector(".round-hint"))) log("snap:fail a column lacks its hint");
  log("empty fields: " + tags().join(" | "));`;
// The two-question round on step 2: step 1 answered by a pick and ringed, the default of step 2 dashed, a row's + open, the bar's one Send.
const roundStepScript = `${fullChecks}
  const numbers = () => [...card.querySelectorAll(".plan-steps button")];
  if (numbers().map((b) => b.textContent).join() !== "8,9") log("snap:fail the stepper holds " + numbers().map((b) => b.textContent).join());
  card.querySelectorAll(".round-pick")[1].click();
  await wait(100);
  if (!card.querySelectorAll(".round-option")[1].classList.contains("mine")) log("snap:fail a picked option is not marked as Daniel's");
  [...card.querySelectorAll(".plan-moves button")].find((b) => b.textContent === "Next: Q9").click();
  await wait(100);
  if (!numbers()[0].classList.contains("answered") || numbers()[1].classList.contains("answered")) log("snap:fail step 1 is not ringed alone");
  if (numbers()[1].getAttribute("aria-current") !== "step") log("snap:fail step 2 is not the current one");
  const rows = [...card.querySelectorAll(".round-option")];
  if (!rows[1]?.classList.contains("default") || rows[1].classList.contains("mine")) log("snap:fail the recommendation is not the untouched default");
  if (rows[1]?.querySelector(".round-pill")?.textContent !== "recommended") log("snap:fail no recommended pill");
  const outline = getComputedStyle(rows[1]).borderStyle, edge = getComputedStyle(rows[1]).borderColor;
  if (outline !== "dashed") log("snap:fail the default's border is " + outline);
  card.querySelectorAll(".round-more")[0].click();
  await wait(100);
  if (!inCard(".round-quote")?.includes("Ask every time. A dialog names the session.")) log("snap:fail the + does not open the agent's words");
  if (bar().join("|") !== "Copy & Jump|Send in Herdr (main)|Accept all") log("snap:fail the bar is " + bar().join(", "));
  log("round: " + bar().join(" | ") + "; default " + outline + ", " + edge);`;
// Back to the story: the dock's one row for the round.
const roundRowScript = `${roundChecks}
  [...view.querySelectorAll("button")].find((b) => b.textContent === "Back to the story").click();
  await wait(100);
  if (view.checkVisibility()) log("snap:fail the planning view still shows");
  const row = document.querySelector("#dock .round-row");
  if (!row?.checkVisibility() || row.textContent !== "2 questions waiting: open the planning view") log("snap:fail no round row in the dock: " + row?.textContent);`;
// A permission and the round pending together stack in the dock.
const roundStackScript = `${roundRowScript}
  const dock = document.getElementById("dock");
  if (!dock.querySelector(".decision")?.checkVisibility()) log("snap:fail the permission is not in the dock beside the round");
  log("dock: " + [...dock.children].filter((n) => n.checkVisibility()).map((n) => n.textContent.slice(0, 40)).join(" | "));`;
const roundBarScript = (want: string, why: string) => `${roundChecks}
  await wait(100);
  if (bar().join("|") !== ${JSON.stringify(want)}) log("snap:fail the bar is " + bar().join(", "));
  if (status() !== ${JSON.stringify(why)}) log("snap:fail the status line is " + status());
  log("bar: " + bar().join(" | ") + " — " + status());`;
const roundPartialScript = `${fullChecks}
  const notice = inCard(".round-notice");
  if (!notice?.startsWith("1 question could not be checked against the message")) log("snap:fail the partial notice is " + notice);
  if (bar().join("|") !== "Copy & Jump|Send in Herdr (main)|Accept all (off)") log("snap:fail the bar is " + bar().join(", "));
  log("partial: " + notice);`;
const roundExtractingScript = `${roundChecks}
  const folds = [...view.querySelectorAll(".round-section")].map((f) => f.querySelector("summary").textContent + (f.open ? " (open)" : ""));
  if (folds.join("|") !== "Where it stands|Q8: Delete in the strip|Q9: Confirm (open)") log("snap:fail the folds are " + folds.join(", "));
  if (said(".plan-bar .status-loading") !== "Reading the questions…") log("snap:fail the status is " + said(".plan-bar .status-loading"));
  if (view.querySelector(".plan-steps")) log("snap:fail a stepper while the questions are read");
  log("extracting: " + folds.join(" | "));`;
const roundFailedScript = `${roundChecks}
  if (said(".round-notice") !== "The questions could not be read: The writer's reply wasn't JSON") log("snap:fail the reason is " + said(".round-notice"));
  const jump = [...view.querySelectorAll(".plan-bar button")].map((b) => b.textContent);
  if (jump.join() !== "Open in Ghostty") log("snap:fail the failed bar holds " + jump.join(", "));`;
const roundCopiedScript = `${roundChecks}
  [...view.querySelectorAll(".plan-bar button")].find((b) => b.textContent === "Copy & Jump").click();
  await wait(200);
  if (status() !== "Copied: paste it in the terminal") log("snap:fail after Copy the status is " + status());`;
// The round the view shows is closed by a later prompt: the server's rounds say so once the store changes.
const roundClosedScript = `${roundChecks}
  const asked = window.fetch;
  window.fetch = (url, init) => (String(url).endsWith("/api/rounds") ? Promise.resolve({ ok: true, status: 200, json: async () => [${JSON.stringify(grillRound({ status: "closed" }))}] }) : asked(url, init));
  __snapEmit("cards", ${JSON.stringify(base.cards)});
  await wait(300);
  if (said(".plan-answered") !== "Closed: a later prompt or round came first") log("snap:fail the closed round says " + said(".plan-answered"));
  if (view.querySelector(".answer-buttons")) log("snap:fail a closed round has answers");`;
// Spec #998, ticket #1005: the minimized view and the full-size view. The minimized view of card B's four questions: one line each, its
// current answer, ★ on an untouched recommendation, the footer, and no scroller: the panel ends under it.
const roundMiniScript = `${roundChecks}
  const lines = [...view.querySelectorAll(".round-line")];
  if (lines.length !== 4) log("snap:fail the minimized view holds " + lines.length + " lines");
  if (view.querySelector(".plan-steps, .round-option")) log("snap:fail the minimized view holds the card");
  if (dialog.open) log("snap:fail the round opened full size by itself");
  const answers = lines.map((l) => l.querySelector(".round-line-answer").textContent);
  if (answers.join("|") !== "No delete ★|Undo instead ★|On the row ★|Remember it per session, and forget it after a restart of plotkeeper. ★") log("snap:fail the answers are " + answers.join(", "));
  if (lines.some((l) => l.getBoundingClientRect().height > 40)) log("snap:fail a line wraps: " + lines.map((l) => Math.round(l.getBoundingClientRect().height)));
  if (!view.querySelector(".plan-bar .answer-buttons")) log("snap:fail no footer in the minimized view");
  // No scroller: the panel and the view hold all they show.
  for (const box of [document.querySelector(".map-panel"), document.querySelector(".panel-body"), view]) {
    if (box && box.scrollHeight > box.clientHeight + 1) log("snap:fail " + (box.id || box.className) + " scrolls: " + box.scrollHeight + " > " + box.clientHeight);
  }
  log("minimized: " + answers.join(" | ") + "; panel " + Math.round(document.querySelector(".map-panel").getBoundingClientRect().height) + " px");`;
// Full size: ⤢ opens the modal over the map at the current question, the focus in it, the panel under it inert. Closed (Esc and a click
// outside are the browser's), the minimized view is back.
const roundFullScript = `${fullChecks}
  if (card.querySelectorAll(".plan-steps button").length !== 4) log("snap:fail the stepper holds " + card.querySelectorAll(".plan-steps button").length);
  if (document.activeElement?.closest("#round-full") === null) log("snap:fail the focus is not in the full-size view");
  if (!view.closest("[inert]") && document.elementFromPoint(view.getBoundingClientRect().left + 5, view.getBoundingClientRect().bottom - 5)?.closest("#plan-view")) log("snap:fail the panel under the full-size view takes the pointer");
  const box = card.getBoundingClientRect(), panel = document.querySelector(".map-panel").getBoundingClientRect();
  if (box.width <= panel.width) log("snap:fail the full-size view is no wider than the panel: " + box.width);
  if (inCard(".round-full-title") === null || !inCard(".round-full-meta")?.includes("4 questions")) log("snap:fail the head is " + inCard(".round-full-head"));
  if (card.querySelector(".plan-bar .answer-buttons button") === null) log("snap:fail no footer full size");
  log("full size: " + Math.round(box.width) + "x" + Math.round(box.height) + "; " + inCard(".round-full-meta"));`;
const roundFullClosedScript = `${roundFullScript}
  card.close();
  await wait(200);
  if (view.querySelectorAll(".round-line").length !== 4) log("snap:fail closed, the minimized view is not back");`;
// A refused send while full size: its reason on the footer's status line, as the notice line is inert behind the modal.
const roundFullErrorScript = `${fullChecks}
  [...card.querySelectorAll(".plan-bar button")].find((b) => b.textContent === "Send in Herdr").click();
  await wait(300);
  if (!card.open) log("snap:fail a refused send closed the full-size view");
  if (inCard(".plan-bar .plan-status") !== "Not sent: The agent is busy") log("snap:fail the status line is " + inCard(".plan-bar .plan-status"));
  if (document.getElementById("reply-toast").checkVisibility()) log("snap:fail the notice line shows the error behind the modal");
  log("send refused: " + inCard(".plan-bar .plan-status"));`;
// A round that arrives while the session is selected in Decision mode shows the minimized view; nothing opens full size by itself. The
// top bar's Needs you then opens it full size.
const roundArrivesScript = `
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  await wait(200);
  const view = document.getElementById("plan-view"), dialog = document.getElementById("round-full");
  if (view.checkVisibility()) log("snap:fail a planning view before the round came");
  const asked = window.fetch;
  window.fetch = (url, init) => (String(url).endsWith("/api/rounds") ? Promise.resolve({ ok: true, status: 200, json: async () => [${JSON.stringify(cardRound())}] }) : asked(url, init));
  __snapEmit("cards", ${JSON.stringify(base.cards)});
  await wait(300);
  if (!view.checkVisibility()) log("snap:fail the round that came shows no minimized view");
  if (view.querySelectorAll(".round-line").length !== 4) log("snap:fail the minimized view holds " + view.querySelectorAll(".round-line").length + " lines");
  if (dialog.open) log("snap:fail the round that came opened full size by itself");
  log("arrived: minimized, " + view.querySelectorAll(".round-line").length + " lines");
  document.getElementById("needs-you").click();
  await wait(500);
  if (!dialog.matches(":modal")) log("snap:fail the top bar's Needs you did not open the round full size");
  log("Needs you: " + (dialog.open ? "full size" : "closed") + " on " + document.getElementById("session-name").textContent + "; lines " + view.querySelectorAll(".round-line").length);`;
// The hold's release: Send (stubbed) or Accept all answers the round, and once the server moves the session on, Context mode shows, with no
// form left. The session's turns are the same until the sent prompt lands, so only the release decides the mode again.
const roundReleaseScript = (press: string, moved: Session) => `${roundChecks}
  [...view.querySelectorAll(".plan-bar button")].find((b) => b.textContent === ${JSON.stringify(press)}).click();
  await wait(300);
  __snapEmit("sessions", [${JSON.stringify(moved)}]);
  __snapEmit("selected", { session: ${JSON.stringify(moved)}, agent: null });
  await wait(300);
  if (view.checkVisibility()) log("snap:fail the planning view is left after ${press}");
  if (!document.getElementById("session-panel")?.checkVisibility()) log("snap:fail no Context mode after ${press}");
  if (document.querySelector("#dock .round-row")?.checkVisibility()) log("snap:fail the round is left in the dock after ${press}");
  log("released by ${press}: Context mode");`;
const roundRelease = (press: string) => {
  const fixture = grilling();
  const moved: Session = { ...fixture.selected.session, state: "running", asker: null };
  return { ...fixture, snapScript: roundReleaseScript(press, moved) } satisfies Fixture;
};

// Sample scripts for a fixture's `snapScript` (see page.mjs): the first scrolls the rail of the five-turn fixture and logs
// where it stands, the second fails on purpose.
const scrollScript = `
  const story = document.getElementById("story");
  story.scrollTop = 120;
  log("rail scrollTop " + story.scrollTop + " of " + (story.scrollHeight - story.clientHeight));`;
const failScript = `log("snap:fail the sample script fails on purpose");`;

// #1023: the session panel opens its earlier turns in place, then the second of them, as a click does, and logs what stands.
const openTurnScript = `
  document.querySelector("#session-panel .since-earlier").click();
  await new Promise((resolve) => setTimeout(resolve, 100));
  document.querySelectorAll("#session-panel .since-turns.earlier .since-line")[1].click();
  await new Promise((resolve) => setTimeout(resolve, 100));
  const lines = [...document.querySelectorAll("#session-panel .since-turns.earlier .since-line")];
  log("earlier turns " + lines.length + ", open " + lines.filter((l) => l.getAttribute("aria-expanded") === "true").length);
  if (lines.length !== 3 || lines[1].getAttribute("aria-expanded") !== "true") log("snap:fail one earlier turn should be open of three");
  if (!document.querySelector("#session-panel .since-turns.earlier .since-detail")) log("snap:fail the open earlier turn shows no detail");`;
// #117: in Decision mode's feed, opens the second earlier turn, as a click does, and logs what stands: one turn open of four folded.
const openFeedTurnScript = `
  document.querySelectorAll(".turn.past .turn-line")[1].click();
  const lines = [...document.querySelectorAll(".turn.past .turn-line")];
  log("folded turns " + lines.length + ", open " + lines.filter((l) => l.getAttribute("aria-expanded") === "true").length);
  if (lines.length !== 4 || lines[1].getAttribute("aria-expanded") !== "true") log("snap:fail one turn should be open of four folded");`;

// #456: a failed row's accessible text says "failed" exactly once, and no ✕ or ✗ mark is read out beside it.
const saysFailedOnce = `
  const failedOnce = (node, what) => {
    const name = __snapName(node);
    if ((name.match(/failed/gi) ?? []).length !== 1 || /[✕✗]/.test(name)) log("snap:fail " + what + " is read as " + JSON.stringify(name));
  };`;

// #345: the evidence line names the failed check by what broke, and keeps the command behind the drill-down.
const namedFailureScript = `
  const wait = () => new Promise((resolve) => setTimeout(resolve, 300));
  await wait();
  const toggle = document.querySelector(".evidence-toggle");
  if (!toggle) log("snap:fail there is no evidence line");
  if (!/✗ Window tests failed: delete keeps a live terminal \\(\\+1 more\\)/.test(toggle.textContent)) log("snap:fail the failed check is not named by its test: " + toggle.textContent);
  toggle.click();
  await wait();
  if (!document.querySelector(".evidence-check .evidence-fail code")) log("snap:fail the command is not behind the drill-down");
  ${saysFailedOnce}
  failedOnce(toggle, "the evidence line");
  failedOnce(document.querySelector(".evidence-check .evidence-fail"), "the failed check's row");
  const folded = document.querySelector(".turn-line .check-failed")?.closest(".turn-line");
  if (!folded) log("snap:fail no folded turn is marked failed");
  else failedOnce(folded, "the folded failed turn");`;

// #113: scrolls the rail, opens the evidence line, then a failed check's output, and fails when the rail's scrollTop moved.
const evidenceScript = `
  const story = document.getElementById("story");
  story.scrollTop = Math.min(80, story.scrollHeight - story.clientHeight);
  const at = story.scrollTop;
  const wait = () => new Promise((resolve) => setTimeout(resolve, 200));
  const toggle = document.querySelector(".evidence-toggle");
  if (!toggle) log("snap:fail there is no evidence line");
  toggle.click();
  await wait();
  // #207: every file counts, an agent is named only where a call or a worker names it, and nothing is "external".
  const shown = toggle.parentElement.querySelectorAll(".evidence-rows li");
  if ([...shown].some((li) => /external/.test(li.textContent))) log("snap:fail the opened line still has an external row");
  if (toggle.parentElement.querySelectorAll(".evidence-file .evidence-agent").length !== 2) log("snap:fail the files' agents are not named");
  // A check whose last run is a worker's names the worker, as a file does.
  if (toggle.parentElement.querySelectorAll(".evidence-check .evidence-agent").length !== 1) log("snap:fail the worker's check does not name its worker");
  const row = document.querySelector(".evidence-check .evidence-fail");
  if (!row) log("snap:fail the opened line has no failed check");
  ${saysFailedOnce}
  failedOnce(row, "the failed check's row");
  row.click();
  await wait();
  const output = document.querySelector(".evidence-output");
  if (!output || output.hidden || !/exit code 1/.test(output.textContent)) log("snap:fail the failed check's output did not open");
  // Only an error is live: the output itself is not read aloud as it loads (#452's review).
  if (output?.closest("[aria-live], [role=status]")) log("snap:fail the failed check's output is in a live region");
  log("rail scrollTop " + at + " -> " + story.scrollTop);
  if (story.scrollTop !== at) log("snap:fail the rail's scrollTop moved from " + at + " to " + story.scrollTop);`;

// #456: a failed check's output and a file's hunk that cannot be read say so in the row's status region, which the row held before the
// read failed; the output's box itself is not live (#452's review).
const unreadScript = `
  const wait = () => new Promise((resolve) => setTimeout(resolve, 200));
  const toggle = document.querySelector(".evidence-toggle");
  if (!toggle) return log("snap:fail there is no evidence line");
  toggle.click();
  await wait();
  const heard = (row, shown, why) => {
    row.click();
    return wait().then(() => {
      const pre = row.parentElement.querySelector(shown);
      if (!pre?.textContent.includes("could not be read")) return log("snap:fail " + why + " shows " + JSON.stringify(pre?.textContent));
      if (pre.closest("[aria-live], [role=status]")) log("snap:fail " + why + "'s box is in a live region");
      const live = row.parentElement.querySelectorAll("[role=status]");
      if (live.length !== 1 || !live[0].textContent.includes("could not be read")) log("snap:fail " + why + "'s error is not said in the row's status region: " + JSON.stringify([...live].map((node) => node.textContent)));
    });
  };
  await heard(document.querySelector(".evidence-check .evidence-fail"), ".evidence-output", "the check's output");
  await heard(document.querySelector(".evidence-file .evidence-fail"), ".evidence-hunk", "the file's hunk");`;

// #208: opens the evidence line of a turn that merged a branch, and fails unless the line counts 3 files and "+2 merged",
// and the opened rows end their files with a "+2 merged" row that is no file.
const mergedScript = `
  const wait = () => new Promise((resolve) => setTimeout(resolve, 200));
  const toggle = document.querySelector(".evidence-toggle");
  if (!toggle) log("snap:fail there is no evidence line");
  if (!/^3 files · \\+2 merged/.test(toggle.textContent)) log("snap:fail the line reads " + toggle.textContent);
  toggle.click();
  await wait();
  const merged = toggle.parentElement.querySelectorAll(".evidence-merged");
  if (merged.length !== 1 || merged[0].textContent !== "+2 merged") log("snap:fail the opened line has no '+2 merged' row");
  if (toggle.parentElement.querySelectorAll(".evidence-file").length !== 3) log("snap:fail the merged files are listed as files");`;

// #114: scrolls the rail, opens the evidence line, then a file's hunk, and fails when the rail's scrollTop moved.
const hunkScript = `
  const story = document.getElementById("story");
  story.scrollTop = Math.min(80, story.scrollHeight - story.clientHeight);
  const at = story.scrollTop;
  const wait = () => new Promise((resolve) => setTimeout(resolve, 200));
  const toggle = document.querySelector(".evidence-toggle");
  if (!toggle) log("snap:fail there is no evidence line");
  toggle.click();
  await wait();
  const row = document.querySelector(".evidence-file .evidence-fail");
  if (!row) log("snap:fail the opened line has no file row");
  row.click();
  await wait();
  const hunk = document.querySelector(".evidence-hunk");
  if (!hunk || hunk.hidden || !/gap: var/.test(hunk.textContent)) log("snap:fail the file's hunk did not open");
  // Only an error is live: the hunk itself is not read aloud as it loads (#452's review).
  if (hunk?.closest("[aria-live], [role=status]")) log("snap:fail the file's hunk is in a live region");
  log("rail scrollTop " + at + " -> " + story.scrollTop);
  if (story.scrollTop !== at) log("snap:fail the rail's scrollTop moved from " + at + " to " + story.scrollTop);`;

// #882: opens the evidence line and a file's hunk, and fails unless every file row has its own underlined "Open in editor ↗" under the
// row's press, and pressing it leaves the hunk open.
const editorLinksScript = `
  const wait = () => new Promise((resolve) => setTimeout(resolve, 200));
  const toggle = document.querySelector(".evidence-toggle");
  if (!toggle) return log("snap:fail there is no evidence line");
  toggle.click();
  await wait();
  const rows = [...toggle.parentElement.querySelectorAll(".evidence-file")];
  if (!rows.length) return log("snap:fail the opened line has no file row");
  for (const row of rows) {
    const link = row.querySelector(".editor-link");
    if (!link?.checkVisibility()) { log("snap:fail a file row has no Open in editor"); continue; }
    if (link.textContent !== "Open in editor↗") log("snap:fail the link reads " + JSON.stringify(link.textContent));
    if (!getComputedStyle(link).textDecorationLine.includes("underline")) log("snap:fail the link is not underlined");
    if (link.closest(".evidence-fail")) log("snap:fail the link is inside the row's press");
    const press = row.querySelector(".evidence-fail").getBoundingClientRect();
    if (link.getBoundingClientRect().top < press.bottom - 0.5) log("snap:fail the link is not under the row's press");
  }
  rows[0].querySelector(".evidence-fail").click();
  await wait();
  rows[0].querySelector(".editor-link").click();
  await wait();
  const hunk = rows[0].querySelector(".evidence-hunk");
  if (!hunk || hunk.hidden) log("snap:fail the link closed the file's hunk");`;

// #131: opens the evidence line, then "Open full diff", and fails when the diff pane does not list a file with its hunk.
const diffScript = `
  const wait = () => new Promise((resolve) => setTimeout(resolve, 300));
  document.querySelector(".evidence-toggle").click();
  await wait();
  const open = [...document.querySelectorAll(".evidence-edit")].find((b) => b.textContent === "Open full diff");
  if (!open) log("snap:fail the opened line has no Open full diff");
  open.click();
  await wait();
  const pane = document.querySelector(".turn-diff");
  if (!pane || pane.hidden) log("snap:fail the diff pane did not open");
  log("diff files " + pane.querySelectorAll(".diff-file").length + ", lines " + pane.querySelectorAll(".diff-line").length);
  if (!pane.querySelector(".diff-line.add") || !pane.querySelector(".diff-line.del")) log("snap:fail the diff has no added and removed lines");`;

// #125: opens the evidence line, a file's Ask, then a failed check's Ask, and fails when the rail's scrollTop moved or no
// facts show.
const askScript = (selectors: string[]) => `
  const story = document.getElementById("story");
  story.scrollTop = Math.min(80, story.scrollHeight - story.clientHeight);
  const at = story.scrollTop;
  const wait = () => new Promise((resolve) => setTimeout(resolve, 200));
  document.querySelector(".evidence-toggle").click();
  await wait();
  const open = async (selector) => {
    const box = document.querySelector(selector + " .ask-about");
    if (!box) return log("snap:fail there is no Ask on " + selector);
    box.open = true;
    await wait();
    if (!box.querySelector(".ask-facts li")) log("snap:fail Ask on " + selector + " shows no facts");
  };
  for (const selector of ${JSON.stringify(selectors)}) await open(selector);
  log("rail scrollTop " + at + " -> " + story.scrollTop);
  if (story.scrollTop !== at) log("snap:fail the rail's scrollTop moved from " + at + " to " + story.scrollTop);`;

// #461: in a file's Ask, Enter that confirms an input method's word in the why-not field asks nothing; a plain Enter then asks once.
const whyNotImeScript = `
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  document.querySelector(".evidence-toggle").click();
  await wait(200);
  const box = document.querySelector(".evidence-file .ask-about");
  if (!box) return log("snap:fail there is no Ask on a file");
  box.open = true;
  await wait(200);
  const field = box.querySelector(".ask-why input");
  if (!field) return log("snap:fail the file's Ask has no why-not field");
  const asked = [];
  const fetched = window.fetch;
  window.fetch = (url, init) => (String(url).endsWith("/api/ask_why_not") && asked.push(url), fetched(url, init));
  field.focus();
  field.value = "main.ts";
  await __snapKey("Composing Enter");
  await wait(200);
  if (asked.length) log("snap:fail Enter mid-composition asked " + asked.length + " time(s)");
  await __snapKey("Enter");
  await wait(200);
  window.fetch = fetched;
  if (asked.length !== 1) log("snap:fail a plain Enter after the composition asked " + asked.length + " time(s), not once");
  log("why-not ime ok");`;

// #523: a Wait tip while running, the Intention box's last line under the step, set apart by a hair line, muted, one line ending in
// "…" when cut, which scrolls in place on hover. The first tip of a fresh history teaches the palette, with its key from the keymap.
const tipScript = `
  const tip = document.getElementById("tip");
  if (tip.hidden || !tip.checkVisibility()) return log("snap:fail no tip shows while running");
  if (tip.parentElement.id !== "intention" || tip.previousElementSibling?.id !== "step") log("snap:fail the tip is not under the step in the Intention box");
  if (tip.textContent !== "Tip: Every action is in the palette (⇧⌘P).") log("snap:fail the tip reads " + JSON.stringify(tip.textContent));
  if (!tip.classList.contains("cut") || tip.hasAttribute("title")) log("snap:fail the tip does not scroll in place, or still has a title");
  const style = getComputedStyle(tip);
  if (style.borderTopStyle !== "solid" || style.whiteSpace !== "nowrap" || style.textOverflow !== "ellipsis") log("snap:fail the tip is not one cut line under a hair line");
  if (tip.getBoundingClientRect().height >= 2 * parseFloat(style.fontSize) + parseFloat(style.paddingTop)) log("snap:fail the tip takes more than one line");
  log("tip: " + tip.textContent);`;

// #825: a subagent's chip keeps its status at its natural width, its purpose and kind line cut text that scrolls in place, and the chip stays inside its card.
const chipScript = `
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  // Unfold the past turns, so a3's chip, in a past turn, is drawn.
  const lines = document.querySelectorAll(".turn.past .turn-line");
  for (const line of lines) line.click();
  for (let i = 0; i < 3; i++) await new Promise((resolve) => requestAnimationFrame(resolve));
  const chips = [...document.querySelectorAll(".turn .subagents button")];
  const long = chips.filter((b) => b.dataset.key?.endsWith("-a1") || b.dataset.key?.endsWith("-a3"));
  // a1 (the newest turn's) has no asked line, three children, its status running; a3 (a past turn's) has one, four, its result a long line. (More than 3 frames after the click stalls snap's page time.)
  if (long.map((b) => b.children.length).sort().join() !== "3,4") return log("snap:fail the long-named chips are " + long.length + " with children " + long.map((b) => b.children.length));
  for (const chip of long) {
    const status = chip.children[chip.children.length - 2];
    if (!status.textContent || status.getBoundingClientRect().width < 20 || (status.textContent === "running" && status.scrollWidth > status.clientWidth + 1)) log("snap:fail the status " + JSON.stringify(status.textContent) + " is squeezed to " + status.getBoundingClientRect().width + "px in a chip of " + chip.children.length);
    const purpose = chip.children[0];
    if (!purpose.classList.contains("cut") || purpose.children.length !== 1 || purpose.children[0].tagName !== "SPAN") log("snap:fail the purpose is not cut text that scrolls in place");
    if (chip.scrollWidth > chip.clientWidth + 1) log("snap:fail the chip overflows: " + chip.scrollWidth + " > " + chip.clientWidth);
    if (chip.getBoundingClientRect().right > chip.closest(".turn").getBoundingClientRect().right + 0.5) log("snap:fail the chip leaves its card");
    log("chip: " + [...chip.children].map((c) => Math.round(c.getBoundingClientRect().width)).join(" "));
  }`;
const withLongChip = () => {
  const fixture = feed();
  for (const agent of fixture.selected.session.agents) if (agent.id === "a1" || agent.id === "a3") agent.name = "Review the whole diff on this branch against every token rule in the stylesheet and the tests that cover them";
  return { ...fixture, snapScript: chipScript };
};

// Decision mode, which keeps the feed of turns, its evidence line, file rows and subagent chips; Context mode is the session panel (#1023).
const feed = () => build("needs_you");

export const railFixtures = {
  railSubagentChip: withLongChip,
  railPlain: () => build("your_turn"),
  railDiff: () => ({ ...feed(), snapScript: diffScript }),
  railAsk: () => ({ ...feed(), snapScript: askScript([".evidence-file", ".evidence-check"]) }),
  railAskCheck: () => ({ ...feed(), snapScript: askScript([".evidence-check"]) }),
  railAskWhyNotIme: () => ({ ...feed(), snapScript: whyNotImeScript, realKeys: true, snapDone: "why-not ime ok" }),
  railHunk: () => ({ ...feed(), snapScript: hunkScript }),
  // The session's project is saved: the server opens files only of a saved one, so only then are the links drawn.
  railEditorLinks: () => ({ ...feed(), projects: [{ path: "/Users/danielrispler/work/plotkeeper", gone: false, temporary: false }], snapScript: editorLinksScript }),
  railMerged: () => {
    const fixture = feed();
    const files = fixture.selected.session.turns[4]?.files;
    if (!files) throw new Error("the rail fixture's fifth turn has files");
    files.merged = 2;
    return { ...fixture, snapScript: mergedScript };
  },
  railNamedFailure: () => ({ ...feed(), failed_check_name: "Window tests failed: delete keeps a live terminal (+1 more)", snapScript: namedFailureScript }),
  railEvidence: () => ({ ...feed(), snapScript: evidenceScript }),
  railEvidenceUnread: () => ({ ...feed(), check_output: { __throw: "the transcript is gone" } as never, turn_file_hunk: { __throw: "the tree is gone" } as never, snapScript: unreadScript }),
  ...railStates,
  railHeaderNeeds: () => withHeader(build("needs_you", { ask: questionAsk }), false),
  railHeaderRunning: () => withHeader(build("running"), true),
  railTip: () => ({ ...build("running"), snapScript: tipScript }),
  railMenu: () => ({ ...seen(build("your_turn")), snapScript: menuScript(["Rename", "Mark unseen", "Hide"], false) }),
  railMenuRunning: () => ({ ...build("running"), snapScript: menuScript(["Rename", "Hide"], false) }),
  railMenuFlip: () => ({ ...seen(build("your_turn")), snapScript: menuScript(["Rename", "Mark unseen", "Hide"], true) }),
  railContextIdle: () => ({ ...withContext(build("idle", { withBrief: true }), (s) => {
    s.work.planning = "triage";
  }), snapScript: contextIdleScript }),
  railContextRunning: () => ({ ...withContext(build("running", { withBrief: true })), snapScript: contextRunningScript }),
  railContextNoIssue: () => ({ ...withContext(build("your_turn", { withBrief: true }), (s) => {
    s.identity = { ...s.identity, issue: null };
  }), snapScript: contextNoIssueScript }),
  railHoldToNeeds: holdToNeeds,
  railHoldToRunning: holdToRunning,
  railRoundStep: () => ({ ...grilling(), snapScript: roundStepScript }),
  railRoundCardB: () => ({ ...grilling({ round: cardRound() }), snapScript: cardBScript }),
  railRoundCardUnmatched: () => ({ ...grilling({ round: cardRound() }), snapScript: cardUnmatchedScript }),
  railRoundCardEmpty: () => ({ ...grilling(), snapScript: cardEmptyScript }),
  railRoundRow: () => ({ ...grilling(), snapScript: roundRowScript }),
  railRoundWithPermission: () => ({ ...grilling({ ask: permissionAsk }), snapScript: roundStackScript }),
  railRoundPartial: () => ({
    ...grilling({ round: grillRound({ accept_all: false, questions: grillRound().questions.map((q, i) => (i === 1 ? { ...q, terminal: true } : { ...q, dropped: 1 })) }) }),
    snapScript: roundPartialScript,
  }),
  railRoundBusy: () => ({ ...grilling({ guard: { passes: false, reason: "The agent is busy" } }), snapScript: roundBarScript("Copy & Jump (main)|Send in Herdr (off)|Accept all", "Send is off: The agent is busy") }),
  railRoundJump: () => ({ ...grilling({ terminal: ghosttyTerminal }), snapScript: roundBarScript("Copy & Jump (main)|Accept all", "Waiting for your answers") }),
  railRoundCopy: () => ({ ...grilling({ terminal: unknownTerminal }), snapScript: roundBarScript("Copy reply (main)|Accept all", "No jump: plotkeeper doesn't know this session's terminal") }),
  railRoundExtracting: () => ({ ...grilling({ state: "your_turn", terminal: ghosttyTerminal, round: grillRound({ status: "extracting", questions: [] }) }), snapScript: roundExtractingScript }),
  railRoundFailed: () => ({
    ...grilling({ state: "your_turn", terminal: ghosttyTerminal, round: { ...grillRound({ questions: [] }), status: "failed", reason: "The writer's reply wasn't JSON" } }),
    snapScript: roundFailedScript,
  }),
  railRoundCopied: () => ({ ...grilling({ terminal: ghosttyTerminal }), snapScript: roundCopiedScript }),
  railRoundClosed: () => ({ ...grilling(), snapScript: roundClosedScript }),
  railRoundSent: () => roundRelease("Send in Herdr"),
  railRoundMini: () => ({ ...grilling({ round: cardRound() }), snapScript: roundMiniScript }),
  railRoundFull: () => ({ ...grilling({ round: cardRound() }), snapScript: roundFullScript }),
  railRoundFullClosed: () => ({ ...grilling({ round: cardRound() }), snapScript: roundFullClosedScript }),
  railRoundFullSendError: () => ({ ...grilling({ round: cardRound() }), round_send: { __throw: "The agent is busy" } as never, snapScript: roundFullErrorScript }),
  railRoundArrives: () => {
    const fixture = grilling({ round: cardRound() });
    // The top bar's Needs you selects the session again: the server answers with it.
    return { ...fixture, rounds: [], select: fixture.selected, snapScript: roundArrivesScript };
  },
  railRoundAcceptAll: () => roundRelease("Accept all"),
  railIdleScroll: () => ({ ...build("idle", { withBrief: true }), snapScript: scrollScript }),
  railIdleOpened: () => ({ ...build("idle", { withBrief: true }), snapScript: openTurnScript }),
  railFeedOpened: () => ({ ...feed(), snapScript: openFeedTurnScript }),
  railIdleFail: () => ({ ...build("idle", { withBrief: true }), snapScript: failScript }),
} satisfies Record<string, () => Fixture>;
