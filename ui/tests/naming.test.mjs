// The session's name and context tokens (danielrispler/Falinks#480). Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { contextText, contextTitle, sessionName } from "../../dist/list-model.js";

const identity = { issue: 480, branch: "issue-480-naming", pr: 490, worktree: "agent-a1b2", name: "#480 · PR #490 · agent-a1b2" };

// The turns of a session's prompts, as the session list sends them: each its prompt's first line, a wake-up's marked.
const daniels = (prompt) => ({ prompt, wake_up: false });
const wakeUp = { prompt: "worker Fix the hook returned", wake_up: true };

test("a session is named by Daniel, else its written name, else its first prompt's words, else its identity, else its folder", () => {
  const free = { issue: null, branch: "main", pr: null, worktree: "Falinks", name: "Falinks" };
  const none = { issue: null, branch: null, pr: null, worktree: "", name: "" };
  const first = [daniels("Smooth the laser trail"), daniels("Now test it")];
  for (const [what, session, name] of /** @type {const} */ ([
    ["a given name", { name: "Naming", prompt_name: "One event internal", turns: first }, "Naming"],
    ["a written name", { prompt_name: "Fix the typo", turns: first }, "Fix the typo"],
    ["a written name, its identity's issue in front", { prompt_name: "One event internal", identity, turns: first }, "#480 · One event internal"],
    // The issue comes from the identity as it is now, so a change of it changes the name.
    ["a written name, the issue changed", { prompt_name: "One event internal", identity: { ...identity, issue: 37 } }, "#37 · One event internal"],
    ["a prompt", { turns: first }, "Smooth the laser trail"],
    ["a prompt, its identity's issue in front", { identity, turns: first }, "#480 · Smooth the laser trail"],
    ["a prompt of 40 characters", { turns: [daniels("Stop sending the deleted shapes to peers")] }, "Stop sending the deleted shapes to peers"],
    ["a long prompt, cut at a word", { turns: [daniels("Stop sending the deleted shapes to everyone in the room")] }, "Stop sending the deleted shapes to"],
    ["a long prompt with no word to cut at", { turns: [daniels(`${"🙂".repeat(39)}ab`)] }, `${"🙂".repeat(39)}a`],
    // The core sends a prompt's first line without its paste tags (`prompt_line`, whose table is in `core/tests/turns.rs`).
    ["a pasted prompt", { turns: [daniels("First pasted line")] }, "First pasted line"],
    ["a prompt of several lines", { turns: [daniels("Look at this:")] }, "Look at this:"],
    ["a prompt with runs of spaces", { turns: [daniels("Fix\t the   list")] }, "Fix the list"],
    ["a wake-up first", { turns: [wakeUp, daniels("Smooth the laser trail")] }, "Smooth the laser trail"],
    ["a turn whose prompt has not come", { turns: [daniels(""), daniels("Smooth the laser trail")] }, "Smooth the laser trail"],
    ["only a wake-up", { identity, turns: [wakeUp] }, "#480 · PR #490 · agent-a1b2"],
    ["no prompt", { identity, turns: [] }, "#480 · PR #490 · agent-a1b2"],
    ["no turns loaded", { identity }, "#480 · PR #490 · agent-a1b2"],
    ["no identity yet", { identity: none, folder_name: "demo" }, "demo"],
  ])) {
    assert.equal(sessionName({ name: null, prompt_name: null, identity: free, folder_name: "agent-a1b2", ...session }), name, what);
  }
});

test("the context shows its tokens, and its hover says them in words (#416)", () => {
  assert.equal(contextText({ tokens: 84_800 }), "85k");
  assert.equal(contextTitle({ tokens: 84_800 }), "85k tokens used");
  assert.equal(contextText(null), "");
  assert.equal(contextTitle(null), "");
});
