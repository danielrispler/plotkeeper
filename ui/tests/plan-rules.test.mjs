// The plan view's rules (spec #892, "The rules (no model)"): a plan's Markdown to steps, by rules only. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { namedInStep, planRules } from "../../dist/plan-rules.js";

const where = { root: "/Users/d/work/repo" };
const plan = (name) => planRules(readFileSync(new URL(`./fixtures/plans/${name}.md`, import.meta.url), "utf8"), where);
/** A step without its raw text, for comparing the rest. */
const view = ({ text, ...rest }) => rest;
const step = (title, o = {}) => ({ title, lead: null, points: [], changes: [], runs: [], checks: [], files: [], code: [], ...o });

test("the grilling's mock plan: six steps, with sessions.md only under Files to modify", () => {
  const { steps, alsoNamed } = plan("mock-plan");
  assert.deepEqual(steps.map(view), [
    step("Context", {
      lead: "Sessions started in Herdr.app can't be reached from plotkeeper.",
      points: [
        "The page shows that a session needs you, but to answer you still have to find its pane by hand.",
        "Herdr gives every terminal an `HC_TERMINAL_ID`, and `herdr-app do agent.focus --terminal <id>` followed by `open -a Herdr` brings that exact pane forward (I checked this by hand).",
        "This change records the terminal when a session starts and adds a jump to the page.",
      ],
      runs: ["open -a Herdr"],
    }),
    step("Record the terminal in the hook", {
      lead: "Add `hook/src/terminal.rs` with a small `Terminal { app, id }` read from the environment (`HC_TERMINAL_ID`, `TERM_PROGRAM`).",
      points: ["The hook already writes the session's start line; attach the terminal there, so no new event type is needed."],
      files: ["hook/src/terminal.rs"],
    }),
    step("Move plan and question waits to PermissionRequest", {
      lead: "In `hook/src/answer.rs`, `waits_for` waits at `PreToolUse` for `ExitPlanMode` and `AskUserQuestion`, which keeps the terminal's dialog hidden until the hook returns.",
      points: [
        "Update `plugin/hooks/hooks.json` so its `PermissionRequest` entry matches both tools.",
        "This touches the hook's promise that it never makes the agent wait except for your answer: the agent still waits only for you, and the terminal dialog stays usable the whole time.",
      ],
      changes: ["Wait at `PermissionRequest` instead, and keep waiting while the server runs rather than only while the tab shows the session."],
      files: ["hook/src/answer.rs", "plugin/hooks/hooks.json"],
    }),
    step("The switchboard in the server", {
      lead: "New `server/src/switchboard.rs`: `jump(session)` looks up the recorded terminal.",
      points: [
        "For Herdr it runs `herdr-app do agent.focus --terminal <id>` and then `open -a Herdr`; for any other detected terminal, `open -a <app>`.",
        "Expose it as `POST /api/jump` in `server/src/web.rs`, behind the same token check as the other commands.",
      ],
      runs: ["open -a Herdr", "open -a <app>"],
      files: ["server/src/switchboard.rs", "server/src/web.rs"],
    }),
    step("The page", {
      lead: "`ui/story.ts`: an \"Open in Herdr\" button in the session's header, named for the detected app, and hidden when none is known.",
      points: [
        "`ui/toast.ts`: the same action on the needs-you toast.",
        "`ui/answer.ts`: say \"Answered in the terminal\" when the session moved on before the page answered, and \"Timed out\" when the hook stopped waiting.",
      ],
      files: ["ui/story.ts", "ui/toast.ts", "ui/answer.ts"],
    }),
    step("Verification", {
      checks: [
        "`cargo nextest run -p studio-hook` for the new `waits_for` rows.",
        "A fake `herdr-app` in `test-support` that records its arguments, for `switchboard::jump`.",
        "By hand: start Claude in Herdr, enter plan mode, and approve from the page while the terminal dialog is open. Then do it again, answering in the terminal first, and check that the page says so.",
      ],
      runs: ["cargo nextest run -p studio-hook"],
    }),
  ]);
  assert.deepEqual(alsoNamed, ["docs/studio/behaviour/sessions.md"]);
});

test("a plan with no headings is one step holding all its text; its title line is not a step", () => {
  const { steps, alsoNamed } = plan("no-headings");
  assert.deepEqual(steps.map(view), [
    step("Overview", {
      lead: "Fix the flaky snap shard.",
      points: ["Then check `ui/snap.ts`."],
      changes: ["Rerun the failed job with `gh run rerun <id> --failed` instead of rebuilding the page."],
      runs: ["gh run rerun <id> --failed"],
      files: ["ui/snap.ts"],
    }),
  ]);
  assert.deepEqual(alsoNamed, []);
});

test("text before the first heading is a first step titled Overview", () => {
  const { steps } = plan("text-before-heading");
  assert.deepEqual(steps.map(view), [
    step("Overview", { lead: "The change is small and touches one file." }),
    step("Steps", { lead: "Edit `ui/list.ts`.", points: ["Done."], files: ["ui/list.ts"] }),
  ]);
});

test("a plan with no files has none, and a step titled Check it lists its bullets as checks", () => {
  const { steps, alsoNamed } = plan("no-files");
  assert.deepEqual(steps.map(view), [
    step("Rename", { lead: "Rename the label.", points: ["Update the copy."] }),
    step("Check it", { checks: ["Looks right"] }),
  ]);
  assert.deepEqual(alsoNamed, []);
});

test("fenced shell lines are runs, unmarked too; another language is a code block; inline code in a fence is not read", () => {
  const { steps } = plan("fenced-bash");
  assert.deepEqual(steps.map(view), [
    step("Build", {
      lead: "Build the page first.",
      points: ["Then look at the config:"],
      runs: ["npm run build", "cargo test -p studio-hook"],
      code: [{ lang: "json", text: '{ "a": "`not/run.sh`" }' }],
    }),
    step("Wrap up", { lead: "Run the lot.", runs: ["make all"] }),
  ]);
});

test("file candidates drop :line suffixes, become relative to the checkout, and drop when outside it; `~/` ones are kept for the server, which knows the home", () => {
  const { steps } = plan("paths");
  assert.equal(steps[0].lead, "Change `/Users/d/work/repo/ui/main.ts:120` and `~/work/repo/ui/list.ts:10-20`.");
  const windows = planRules("Change `c:/Work/Repo/ui/main.ts:120`, `C:/work/repository/no.ts` and `D:/work/repo/no.ts`.", { root: "C:/work/repo" });
  for (const [files, expected] of [
    [steps[0].files, ["ui/main.ts", "~/work/repo/ui/list.ts", "~/notes/a.md", "server/src/web.rs", "docs/"]],
    [windows.steps[0].files, ["ui/main.ts"]],
  ]) assert.deepEqual(files, expected);
});

test("check titles are whole words: Latest status and Checkout the branch are not checks", () => {
  const { steps } = plan("check-titles");
  assert.deepEqual(steps.map(view), [
    step("Latest status", { lead: "The tests are green.", points: ["Ship it."] }),
    step("Checkout the branch", { lead: "Run `git checkout main`.", runs: ["git checkout main"] }),
    step("Tests", { checks: ["Run `npm test`."], runs: ["npm test"] }),
    step("Verify the page", { checks: ["Open it.", "Look at the rail."] }),
  ]);
});

test("a law is named in a step when they share four words in a row, ignoring case and punctuation", () => {
  const { steps } = plan("names-a-law");
  const text = steps[0].text;
  assert.deepEqual(steps.map(view), [
    step("Lock", {
      lead: "The ratify step must never write the map file without asking.",
      points: ["Edit `ui/map-ratify.ts`."],
      files: ["ui/map-ratify.ts"],
    }),
  ]);
  /** @type {[string, boolean][]} */
  const rows = [
    ["Never WRITE the map file, without asking Daniel.", true],
    ["A step must never write maps.", true],
    ["Never write the plan file.", false],
    ["The ratify step may write files freely.", false],
    ["Too short", false],
  ];
  for (const [law, named] of rows) assert.equal(namedInStep(law, text), named, law);
});
