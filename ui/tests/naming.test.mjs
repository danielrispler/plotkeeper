// The session's name and context tokens (danielrispler/Falinks#480). Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { contextText, contextTitle, sessionName } from "../../dist/list-model.js";

// The cases the server's name of a stored session is tested with too (`server/src/session_files/tests.rs`).
const { base, cases } = JSON.parse(readFileSync("ui/tests/session-names.json", "utf8"));

test("a session is named by Daniel, else its written name, else its first prompt's words, else its identity, else its folder", () => {
  assert.ok(cases.length > 0);
  for (const { case: what, session, name } of cases) assert.equal(sessionName({ ...base, ...session }), name, what);
  assert.equal(sessionName({ ...base, turns: undefined }), "Falinks", "no turns loaded");
});

test("the context shows its tokens, and its hover says them in words (#416)", () => {
  assert.equal(contextText({ tokens: 84_800 }), "85k");
  assert.equal(contextTitle({ tokens: 84_800 }), "85k tokens used");
  assert.equal(contextText(null), "");
  assert.equal(contextTitle(null), "");
});
