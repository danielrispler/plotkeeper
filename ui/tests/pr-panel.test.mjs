// The PR panel (spec #957, ticket #961), run on the `tsc` output: the sections its pure function builds from `pr_panel`'s answer, the
// stored brief and its Ratify rows, and its one open, which plays a chapter when given one.
import { test } from "node:test";
import assert from "node:assert/strict";
import { writtenBy } from "./brief-writers.mjs";
import { El, Live, connect, fakeDocument, tauri } from "./dom.mjs";

const { prPanelView, writesOnOpen } = await import("../../dist/pr-panel-model.js");

const step = (k, on = []) => ({ k, h: k, b: "", on, hops: [], law: null, covered_by: null, list: [], risks: [], fig: null, check: null, cites: [], flags: [] });
const chapter = (title, ...steps) => ({ behaviour: title, parts: [], title, steps, flags: [] });
const three = [chapter("Hook reads names as text", step("Where", ["hook"]), step("Now", ["hook", "server"])), chapter("Linux code named Linux", step("Before", ["platform"])), chapter("Keys over rustls", step("Where", ["keys"]), step("Could break", ["keys", "platform"]), step("Your turn"))];
const stored = (brief = {}, extra = {}) => ({
  partial: false,
  brief: { version: 1, pr: 955, head: "h2", written_at: 1, stale: false, model: "opus", brief: { title: "T", overview: [], chapters: three, also: [], unseen: [], decisions: [], flags: [], ...brief }, ...extra },
});
const answer = (extra = {}) => ({ number: 955, title: "Windows prep", branch: "issue-937-windows", head: "abcdef0123456789", merged: false, brief_head: "h2", chapters_read: [], since_chapters: [], map_changes: null, files: [], ...extra });
const names = { hook: "Hook", server: "Server", platform: "Platform", keys: "API keys" };
const nameOf = (id) => names[id] ?? id;
const decided = (id, status) => ({ pr: 955, kind: "decision", id, text: id, change: "added", status, detail: null });
// `info`: the ready PR's brief info from the map's state, null once merged; `briefs`: whether `claude` writes briefs; `consent`: the
// project's answer to automatic briefs; `asking`: the panel asked for a write the map has not shown yet.
// `review`: the PR's Map text review, null when its head changed no map text.
const view = ({ panel = answer(), brief = stored(), rows = [], review = null, playing = null, info = null, who = writtenBy("claude"), consent = /** @type {"on" | "off" | "ask" | "again"} */ ("on"), asking = false, gh = null, map = null } = {}) => prPanelView({ panel, brief, rows, review, playing, nameOf, info, who, consent, asking, gh, map });
// The live map's state as Guard with a law reads it: its source, with `laws`, and the project's law patches.
const mapOf = (laws = [], patches = []) => ({ source: JSON.stringify({ parts: [], actors: [], links: [], laws }), law_patches: /** @type {any[]} */ (patches) });
const elsewhere = { id: "server-law", on: "server", backing: "check", text: "On a part the PR did not touch." };
const newLaw = (state, extra = {}) => ({ id: "n1", project: "/p", law: "hook-new", state, line: null, at: 1, diff: null, proof: null, text: "A new one.", guards: 955, ...extra });
const guarded = stored({}, { guard: { parts: ["hook"] } });
const info = (extra = {}) => ({ stale: false, writing: false, chapters: [], quiet: false, ...extra });
const titles = three.map((c) => c.title);
const chapters = (got) => got.chapters.map((c) => [c.title, c.read, c.playing]);

/** @type {[string, Parameters<typeof view>[0], (got: ReturnType<typeof view>) => unknown, unknown][]} */
const cases = [
  ["an open PR's header: its number, title, branch and short head", {}, (got) => got.header, { number: 955, title: "Windows prep", line: "issue-937-windows · head abcdef0", merged: false, note: null }],
  ["a merged PR's header says merged, with its squash commit", { panel: answer({ merged: true, branch: null }) }, (got) => got.header, { number: 955, title: "Windows prep", line: "merged · abcdef0", merged: true, note: null }],
  ["each chapter's steps and the parts its steps light, by name, in order", {}, (got) => got.chapters.map((c) => [c.index, c.steps, c.lights]), [[0, "2 steps", "Hook, Server"], [1, "1 step", "Platform"], [2, "3 steps", "API keys, Platform"]]],
  ["none read: no read mark, Continue reading from the first", {}, (got) => [chapters(got), got.read, got.next], [[["Hook reads names as text", false, false], ["Linux code named Linux", false, false], ["Keys over rustls", false, false]], "0 of 3 read", { chapter: 0, label: "Continue reading" }]],
  ["some read: their marks, and Continue reading from the first unread", { panel: answer({ chapters_read: [0, 2] }) }, (got) => [got.chapters.map((c) => c.read), got.read, got.next], [[true, false, true], "2 of 3 read", { chapter: 1, label: "Continue reading" }]],
  ["all read: Read again from the first", { panel: answer({ chapters_read: [0, 1, 2] }) }, (got) => [got.read, got.next], ["3 of 3 read", { chapter: 0, label: "Read again" }]],
  ["reads at another head than the stored brief's count none", { panel: answer({ chapters_read: [0], brief_head: "h1" }) }, (got) => [got.chapters.map((c) => c.read), got.read], [[false, false, false], "0 of 3 read"]],
  ["the chapter playing is marked, and no What's new entry", { panel: answer({ since_chapters: ["The new push"] }), playing: { chapter: 1, since: false } }, (got) => [got.chapters.map((c) => c.playing), got.whatsNew.map((n) => n.playing)], [[false, true, false], [false]]],
  ["no since story: no What's new", {}, (got) => got.whatsNew, []],
  ["a since story of one chapter: one What's new entry", { panel: answer({ since_chapters: ["Keys now go over rustls"] }) }, (got) => got.whatsNew, [{ index: 0, title: "Keys now go over rustls", playing: false }]],
  ["a since story of two chapters: one entry each, the one playing marked", { panel: answer({ since_chapters: ["Names", "Keys"] }), playing: { chapter: 1, since: true } }, (got) => [got.whatsNew, got.chapters.some((c) => c.playing)], [[{ index: 0, title: "Names", playing: false }, { index: 1, title: "Keys", playing: true }], false]],
  ["a short brief: its one chapter of one step, and the Map changes line", { brief: stored({ chapters: [chapter("The map in this PR", step("Now", ["hook"]))] }, { short: true }), panel: answer({ map_changes: "2 parts edited, 1 link added, and 1 change with no mark on the map." }) }, (got) => [got.chapters.map((c) => [c.title, c.steps]), got.read, got.map], [[["The map in this PR", "1 step"]], "0 of 1 read", "2 parts edited, 1 link added, and 1 change with no mark on the map."]],
  ["a PR that changed no map says so", {}, (got) => got.map, "The map did not change."],
  ["no Also touched: none", {}, (got) => got.also, { groups: [], lines: [] }],
  ["Also touched: the groups by kind, and an older brief's lines", { brief: stored({ also: [{ part: "hook", line: "A wording change.", flags: [] }], also_groups: [{ kind: "docs", files: [{ path: "docs/a.md", lines: 3 }], lines: 3 }] }) }, (got) => [got.also.groups.map((g) => [g.name, g.counts, g.paths]), got.also.lines], [[["Docs", "1 file · 3 lines", ["docs/a.md"]]], ["A wording change."]]],
  ["decisions: ratified, not yet, and flagged; one Ratify does not offer shows no status; only one Ratify shows opens it", { brief: stored({ decisions: [{ id: "d1", text: "Read names lossily", flags: [] }, { id: "d2", text: "rustls everywhere", flags: ["claim check: no quote", "not confirmed from the facts"] }, { id: null, text: "Kept the old gate", flags: [] }] }), rows: [decided("d1", "ratified"), decided("d2", "not-yet")] }, (got) => got.decisions, [
    { text: "Read names lossily", status: "Ratified", flags: [], ratify: false },
    { text: "rustls everywhere", status: "Not yet ratified", flags: ["claim check: no quote", "not confirmed from the facts"], ratify: true },
    { text: "Kept the old gate", status: null, flags: [], ratify: false },
  ]],
  // Ratify on its own (#963): Map changes offers it while the Ratify step has something to show, as the last chapter's end would.
  ["Ratify: a row not yet ratified offers it", { rows: [decided("d1", "ratified"), decided("d2", "accepted")] }, (got) => got.ratify, { offered: true, playing: false }],
  ["Ratify: everything ratified, no Guard, no head line: not offered", { rows: [decided("d1", "ratified")] }, (got) => got.ratify, { offered: false, playing: false }],
  // Guard with a law shows only to who uses laws (#1273): a law on the map, or a new-law run this PR started.
  ["Ratify: Guard with a law alone offers it, with any law on the map", { brief: guarded, map: mapOf([elsewhere]) }, (got) => got.ratify?.offered, true],
  ["Ratify: Guard with a law alone, on a map with no laws: not offered", { brief: guarded, map: mapOf() }, (got) => got.ratify?.offered, false],
  ["Ratify: Guard with a law alone, with no map: not offered", { brief: guarded }, (got) => got.ratify?.offered, false],
  ["Ratify: a hidden Guard with a law leaves the rows' offer", { brief: guarded, map: mapOf(), rows: [decided("d1", "not-yet")] }, (got) => got.ratify?.offered, true],
  ...["proving", "rejected", "proven", "opened", "out-of-date"].map((state) => /** @type {any} */ ([`Ratify: no laws, this PR's new-law run ${state}: offered`, { brief: guarded, map: mapOf([], [newLaw(state)]) }, (got) => got.ratify?.offered, true])),
  ["Ratify: no laws, another PR's new-law run: not offered", { brief: guarded, map: mapOf([], [newLaw("proven", { guards: 7 })]) }, (got) => got.ratify?.offered, false],
  ["Ratify: no laws, a run this PR started to back a law since removed: not offered", { brief: guarded, map: mapOf([], [newLaw("proven", { text: null })]) }, (got) => got.ratify?.offered, false],
  ["Ratify: the map check failing at the head offers it", { brief: stored({}, { map_problems: ["stray.ts is tracked but no part owns it"] }) }, (got) => got.ratify?.offered, true],
  ["Ratify: the Map text review's line or a Still true? flag offers it", { review: { head: "h2", state: "done", checked: 0, flagged: 0, line: null, left_out: 0, items: [], changed: false, still_true: [{ id: "part:hook/purpose", verdict: "overreach", why: "", cites: [], name: "Hook", text: "Hooks.", ratify_id: "part:hook/purpose@h2", decided: false }] } }, (got) => got.ratify?.offered, true],
  ["Ratify: no stored brief offers none", { brief: null, panel: answer({ brief_head: null }), rows: [{ ...decided("d1", "not-yet"), kind: "part" }] }, (got) => got.ratify?.offered, false],
  ["Ratify playing alone is marked, and no chapter is", { rows: [decided("d2", "not-yet")], playing: { chapter: -1, since: false } }, (got) => [got.ratify, got.chapters.some((c) => c.playing)], [{ offered: true, playing: true }, false]],
  ["All files: each with its lines, a binary one says so, and the total", { panel: answer({ files: [{ path: "server/src/hook.rs", added: 18, removed: 6 }, { path: "docs/logo.png", added: null, removed: null }, { path: "ui/map.ts", added: 0, removed: 4 }] }) }, (got) => got.files, { total: "3 files · +18 −10", rows: [{ path: "server/src/hook.rs", lines: "+18 −6" }, { path: "docs/logo.png", lines: "binary" }, { path: "ui/map.ts", lines: "+0 −4" }] }],
  ["a current brief has nothing to wait on", { info: info({ chapters: titles }) }, (got) => got.wait, null],
  ["a merged PR with no brief says none is stored", { brief: null, panel: answer({ merged: true, branch: null, brief_head: null }) }, (got) => got.wait, { kind: "none", line: "No brief is stored for this PR" }],
  ["writing, none stored: the waiting card, no chapters", { brief: null, panel: answer({ brief_head: null }), info: info({ writing: true, asked: true }) }, (got) => [got.wait, got.chapters, got.next], [{ kind: "writing", line: "Writing the brief…" }, [], null]],
  ["a write the panel asked for waits before the map says so, past a failure", { brief: null, panel: answer({ brief_head: null }), info: info({ failed: true }), asking: true }, (got) => got.wait, { kind: "writing", line: "Writing the brief…" }],
  ["stale, rewritten: the waiting card, the stored chapters readable beside it", { panel: answer({ chapters_read: [0] }), info: info({ stale: true, writing: true, chapters: titles }) }, (got) => [got.wait, got.chapters.map((c) => [c.title, c.read]), got.next], [{ kind: "writing", line: "Writing the brief again for the newest push…" }, [["Hook reads names as text", true], ["Linux code named Linux", false], ["Keys over rustls", false]], { chapter: 1, label: "Continue reading" }]],
  ["its writer missing, none stored: what explanations need, its files and Map changes still shown", { brief: null, who: writtenBy("claude", ["codex"]), panel: answer({ brief_head: null, files: [{ path: "a.rs", added: 1, removed: 0 }], map_changes: "1 part edited." }), info: info() }, (got) => [got.wait, got.files.total, got.map], [{ kind: "needs-writer", line: "PR explanations need Claude Code, which was not found. Install it, then restart plotkeeper." }, "1 file · +1 −0", "1 part edited."]],
  ["no claude, stale: the stored brief readable, marked behind", { who: writtenBy("claude", ["codex"]), info: info({ stale: true, chapters: titles }) }, (got) => [got.wait, got.chapters.length], [{ kind: "behind", line: "This brief is of an older push. PR explanations need Claude Code, which was not found. Install it, then restart plotkeeper." }, 3]],
  ["a quiet PR has no brief, and says why", { brief: null, panel: answer({ brief_head: null }), info: info({ quiet: true }) }, (got) => got.wait, { kind: "none", line: "Nothing you track changed in this PR, so it has no brief." }],
  ["no stored brief: no chapters and nothing to continue, its files and map still shown", { brief: null, panel: answer({ brief_head: null, files: [{ path: "a.rs", added: 1, removed: 0 }] }) }, (got) => [got.chapters, got.read, got.next, got.decisions, got.files.total], [[], null, null, [], "1 file · +1 −0"]],
];

// #1487: an open PR with no current story shows, by the project's answer, the question or its first button alone, with what a press uses
// and sends. The words are the spec's (#1485, "The question").
const SENT = "Sends Claude Code the PR's description, linked issue and check results, up to 64 KB of its diff, and your map. They go to the provider your Claude Code uses, normally Anthropic.";
const SENT_CODEX = "Sends Codex the PR's description, linked issue and check results, up to 64 KB of its diff, and your map. They go to OpenAI.";
const SENT_COMMIT = "Sends Claude Code the commit's message, up to 64 KB of its diff, and your map. They go to the provider your Claude Code uses, normally Anthropic.";
const usage = { text: "1–3% of the 5-hour window", measured: "2026-12-01" };
const openPr = (extra = {}) => answer({ brief_head: null, usage: { estimate: usage, median_ms: 60000 }, ...extra });
const block = (extra = {}) => ({ question: true, again: false, lead: null, failed: false, label: "Explain this PR", cost: { figure: usage, ms: 60000 }, sent: SENT, ...extra });
const unwritten = { brief: null, panel: openPr() };
const behind = { panel: openPr({ brief_head: "h2" }), info: info({ stale: true, chapters: titles }) };
const loosened = { brief: stored({ chapters: [chapter("The map in this PR", step("Now", ["hook"]))] }, { short: true, loosenings: [{ problem: "p", owners: [] }] }), panel: openPr({ brief_head: "h2" }), info: info({ chapters: ["The map in this PR"], short: true }) };
/** @type {[string, any, (got: any) => unknown, unknown][]} */
const askCases = [
  ["not asked: the question, with what it uses and sends", { ...unwritten, info: info(), consent: "ask" }, (got) => [got.ask, got.wait], [block(), null]],
  ["a yes from before another writer was picked: the question again, and why", { ...unwritten, info: info(), consent: "again" }, (got) => [got.ask, got.wait], [block({ again: true }), null]],
  ["off: the first button alone", { ...unwritten, info: info(), consent: "off" }, (got) => [got.ask, got.wait], [block({ question: false }), null]],
  ["turned on elsewhere while it is open: a press writes it, no question", { ...unwritten, info: info(), consent: "on" }, (got) => [got.ask, got.wait], [block({ question: false }), null]],
  ["stale: above its chapters, which stay readable", { ...behind, consent: "ask" }, (got) => [got.ask, got.wait, got.chapters.length], [block({ lead: "This brief is of an older push.", label: "Explain it again" }), null, 3]],
  ["failed, none stored: it says so, to try again", { ...unwritten, info: info({ failed: true }), consent: "off" }, (got) => [got.ask, got.wait], [block({ question: false, failed: true, lead: "The brief could not be written.", label: "Try again" }), null]],
  ["failed for a newer push: it says so, the older brief readable", { ...behind, info: info({ stale: true, failed: true, chapters: titles }), consent: "ask" }, (got) => [got.ask, got.chapters.length], [block({ failed: true, lead: "The brief could not be written for the newest push; the one below is of an older push.", label: "Try again" }), 3]],
  ["not sent: the secret check's words in place of the failure's, with the same Try again", { ...unwritten, info: info({ failed: true, refused: "Not sent: the secret check failed." }), consent: "off" }, (got) => [got.ask?.lead, got.ask?.label, got.sinceRefused], ["Not sent: the secret check failed.", "Try again", null]],
  ["a Codex that did not confirm its locks: its words, with the same Try again", { ...unwritten, info: info({ failed: true, refused: "Codex 0.180.0 can't confirm that its tools are off, so nothing was sent. Update Codex, or pick another program." }), consent: "off" }, (got) => [got.ask?.lead, got.ask?.label, got.sinceRefused], ["Codex 0.180.0 can't confirm that its tools are off, so nothing was sent. Update Codex, or pick another program.", "Try again", null]],
  ["not sent for a newer push: the older brief is said to be of an older push", { ...behind, info: info({ stale: true, failed: true, refused: "Not sent: the secret check failed.", chapters: titles }), consent: "off" }, (got) => [got.ask?.lead, got.ask?.label], ["Not sent: the secret check failed. The brief below is of an older push.", "Try again"]],
  ["only the Since you read story was not sent: said on that story, not on the brief", { info: info({ chapters: titles, refused: "Not sent: the secret check failed." }), consent: "on" }, (got) => [got.ask, got.wait, got.sinceRefused], [null, null, "Not sent: the secret check failed."]],
  ["what the secret check took out of the stored brief's requests", { brief: stored({}, { removed: [{ kind: "GitHub token", count: 1 }, { kind: "private key", count: 1 }] }), info: info({ chapters: titles }) }, (got) => got.removed, "2 secrets removed before sending: GitHub token, private key"],
  ["a law-loosening PR's short brief is not its story: the question above it", { ...loosened, consent: "ask" }, (got) => [got.ask, got.chapters.length], [block(), 1]],
  ["without claude that short brief stands in for the story", { ...loosened, consent: "ask", who: writtenBy("claude", ["codex"]) }, (got) => got.ask, null],
  ...["on", "off", "ask", "again"].map((consent) => /** @type {any} */ ([`${consent}: nothing to explain at the newest push: it says why and asks nothing, the older brief readable`, { ...behind, info: info({ stale: true, quiet: true, chapters: titles }), consent }, (got) => [got.ask, got.wait, got.chapters.length], [null, { kind: "none", line: "Nothing you track changed in this PR as of the newest push. The brief below is of an older push." }, 3]])),
  ["a law-loosening PR's short brief of an older push: explained again", { ...loosened, info: { ...loosened.info, stale: true }, consent: "off" }, (got) => got.ask?.label, "Explain it again"],
  ["another short brief is all the PR gets", { ...loosened, brief: { ...loosened.brief, brief: { ...loosened.brief.brief, loosenings: [] } }, consent: "ask" }, (got) => got.ask, null],
  ["a current brief: no question", { info: info({ chapters: titles }), consent: "ask" }, (got) => got.ask, null],
  ["a quiet PR: no question", { ...unwritten, info: info({ quiet: true }), consent: "ask" }, (got) => got.ask, null],
  ["without claude: no question", { ...unwritten, info: info(), who: writtenBy("claude", ["codex"]), consent: "ask" }, (got) => [got.ask, got.wait?.kind], [null, "needs-writer"]],
  ["Codex writes: the press names it and OpenAI, with no figure", { ...unwritten, info: info(), consent: "ask", who: writtenBy("codex"), panel: openPr({ usage: { estimate: null, median_ms: null } }) }, (got) => got.ask, block({ cost: { figure: null, ms: null }, sent: SENT_CODEX })],
  ["Codex chosen and missing: it is named, and nothing is offered to Claude Code by itself", { ...unwritten, info: info(), who: writtenBy("codex", ["claude"]), consent: "on" }, (got) => [got.ask, got.wait], [null, { kind: "needs-writer", line: "PR explanations need Codex, which was not found. Install it, then restart plotkeeper." }]],
  ["a merged PR: no question", { ...unwritten, panel: openPr({ merged: true }), info: null, consent: "ask" }, (got) => got.ask, null],
  ...["ask", "again", "off"].map((consent) => /** @type {any} */ ([`${consent}: a write nobody pressed for is not said to run`, { ...unwritten, info: info({ writing: true }), consent }, (got) => [got.wait, got.ask?.label], [null, "Explain this PR"]])),
  ["off: a write he pressed for shows as today", { ...unwritten, info: info({ writing: true, asked: true }), consent: "off" }, (got) => [got.wait, got.ask], [{ kind: "writing", line: "Writing the brief…" }, null]],
  ["off: his press waits before the map says so", { ...unwritten, info: info(), consent: "off", asking: true }, (got) => [got.wait?.kind, got.ask], ["writing", null]],
];
for (const [name, input, pick, want] of askCases) test(`the PR panel asks: ${name}`, () => assert.deepEqual(pick(view(input)), want));

// #1422: a merged PR's story button, from the server's `past` offer and what `past_story_gh` said.
const figure = { text: "1–3% of the 5-hour window", measured: "2026-12-01" };
const offer = (extra = {}) => ({ reason: null, rewrite_with_gh: false, estimate: figure, median_ms: null, state: "ready", ...extra });
const merged = (past, brief = null) => ({ brief, panel: answer({ merged: true, branch: null, brief_head: null, past }) });
const WRITE = "Write this PR's story";
const button = (extra = {}) => ({ kind: "button", label: WRITE, why: null, note: null, again: false, cost: { figure, ms: null }, sent: SENT, ...extra });
const withCommitOnly = (commit_only) => stored({}, { partial_facts: { commit_only } });
/** @type {[string, any, (got: any) => unknown, unknown][]} */
const storyCases = [
  ["a merged PR with no story: the button, its cost and no waiting line", { ...merged(offer()) }, (got) => [got.story, got.wait], [button(), null]],
  ["the button's time is the median of the same runs", { ...merged(offer({ median_ms: 90000 })) }, (got) => got.story?.cost, { figure, ms: 90000 }],
  ["a short brief is no story: the button, and its chapters stay", { ...merged(offer(), stored({}, { short: true })) }, (got) => [got.story, got.chapters.length], [button(), 3]],
  ["an open PR has no story button", { panel: answer({ past: offer() }) }, (got) => got.story, null],
  ["gh is not installed: said before the press, the button still works", { ...merged(offer()), gh: "missing" }, (got) => got.story, button({ note: "From the commit and diff only: gh isn't installed", sent: SENT_COMMIT })],
  ["gh has no account: said before the press", { ...merged(offer()), gh: "installed" }, (got) => [got.story?.note, got.story?.sent], ["From the commit and diff only: gh isn't signed in", SENT_COMMIT]],
  ["gh has an account: nothing said of it", { ...merged(offer()), gh: "account" }, (got) => [got.story?.note, got.story?.sent], [null, SENT]],
  ["gh could not be asked: nothing claimed about it", { ...merged(offer()), gh: "failed" }, (got) => [got.story?.note, got.story?.sent], [null, SENT]],
  ...[["no-writer", "Stories need another writer"], ["no-part", "None of its files belong to a part on today's map"], ["untracked", "It changed nothing you track"], ["map-only", "Only the map changed, see Map changes"], ["moved", "Most files have moved since this PR"]].map(([reason, why]) => /** @type {any} */ ([
    `muted, never hidden, for ${reason}: its reason beside it, no cost, nothing sent, nothing said of gh`, { ...merged(offer({ reason })), gh: "missing" }, (got) => got.story, button({ why, cost: null, sent: null }),
  ])),
  ["the writer is missing: the story says which", { ...merged(offer({ reason: "no-writer" })), who: writtenBy("codex", []) }, (got) => got.story?.why, "Stories need Codex, which was not found. Install it, then restart plotkeeper."],
  ["writing: the waiting card, the stage's words", { ...merged(offer({ state: "writing", stage: { kind: "writing" } })) }, (got) => [got.story, got.wait], [{ kind: "writing", line: "Writing the story…" }, null]],
  ["checking claims", { ...merged(offer({ state: "writing", stage: { kind: "checking" } })) }, (got) => got.story?.line, "Checking claims…"],
  ["fixing problems", { ...merged(offer({ state: "writing", stage: { kind: "fixing", claims: 2 } })) }, (got) => got.story?.line, "Fixing 2 problems…"],
  ["a press the server has not answered yet waits at once", { ...merged(offer()), asking: true }, (got) => got.story, { kind: "writing", line: "Writing the story…" }],
  ["failed: it says so, to try again, with what that uses and sends", { ...merged(offer({ state: "failed" })), gh: "account" }, (got) => got.story, { kind: "failed", line: "The story could not be written.", why: null, cost: { figure, ms: null }, sent: SENT }],
  ["not sent: the secret check's words in place of the failure's", { ...merged(offer({ state: "failed", refused: "Not sent: the secret check failed." })), gh: "account" }, (got) => got.story, { kind: "failed", line: "Not sent: the secret check failed.", why: null, cost: { figure, ms: null }, sent: SENT }],
  ["failed without gh: Try again sends the commit's message", { ...merged(offer({ state: "failed" })), gh: "missing" }, (got) => got.story?.sent, SENT_COMMIT],
  ["failed, and a reason holds now: Try again is muted with it", merged(offer({ state: "failed", reason: "untracked" })), (got) => got.story, { kind: "failed", line: "The story could not be written.", why: "It changed nothing you track", cost: null, sent: null }],
  ["a stored story offers nothing", { ...merged(offer({ state: "stored" }), stored()) }, (got) => got.story, null],
  ["a commit-only story with an account: Write it again with the PR's description, the same cost", { ...merged(offer({ state: "stored", rewrite_with_gh: true, median_ms: 30000 }), withCommitOnly("no_gh")), gh: "account" }, (got) => got.story, button({ label: "Write it again with the PR's description", again: true, cost: { figure, ms: 30000 } })],
  ["a reason holds now: Write it again is muted with it, no cost", { ...merged(offer({ state: "stored", rewrite_with_gh: true, reason: "moved" }), withCommitOnly("no_gh")), gh: "account" }, (got) => got.story, button({ label: "Write it again with the PR's description", again: true, why: "Most files have moved since this PR", cost: null, sent: null })],
  ["a commit-only story waits for an account answer before offering it again", { ...merged(offer({ state: "stored", rewrite_with_gh: true }), withCommitOnly("no_gh")), gh: "installed" }, (got) => got.story, null],
  ["no account answer yet: no rewrite offered", { ...merged(offer({ state: "stored", rewrite_with_gh: true }), withCommitOnly("no_gh")) }, (got) => got.story, null],
  ["a story with the description is not offered again", { ...merged(offer({ state: "stored" }), stored()), gh: "account" }, (got) => got.story, null],
  ["no commit-only story: no line under its title", { ...merged(offer({ state: "stored" }), stored()) }, (got) => got.header.note, null],
  ["no_gh: the line under the title", { ...merged(offer({ state: "stored" }), withCommitOnly("no_gh")) }, (got) => got.header.note, "Written from the commit and diff only, without the PR's description or linked issue"],
  ["no_account: the same line", { ...merged(offer({ state: "stored" }), withCommitOnly("no_account")) }, (got) => got.header.note, "Written from the commit and diff only, without the PR's description or linked issue"],
  ["no_pr: GitHub has no such PR", { ...merged(offer({ state: "stored" }), withCommitOnly("no_pr")) }, (got) => got.header.note, "Written from the commit and diff only: GitHub has no PR #955 in this repository"],
  ["different_pr: that number is another PR", { ...merged(offer({ state: "stored" }), withCommitOnly("different_pr")) }, (got) => got.header.note, "Written from the commit and diff only: GitHub's #955 is another PR"],
];
for (const [name, input, pick, want] of storyCases) test(`the PR panel's story button: ${name}`, () => assert.deepEqual(pick(view(input)), want));

for (const [name, input, pick, want] of cases) test(`the PR panel: ${name}`, () => assert.deepEqual(pick(view(input)), want));

// Opening the panel writes the brief (#962) for an open PR with none stored, a failed write, or a stale brief, with `claude` and the
// project "on" (#1487); never a merged PR, a quiet one, or one already being written.
/** @type {[string, any, boolean, boolean, ("on" | "off" | "ask")?, any?][]} */
const writes = [
  ["none stored", info(), true, true],
  ["a failed write", info({ failed: true }), true, true],
  ["a stale brief", info({ stale: true, chapters: titles }), true, true],
  ["a current brief", info({ chapters: titles }), true, false],
  ["one being written", info({ writing: true }), true, false],
  ["a quiet PR", info({ quiet: true }), true, false],
  ["a merged PR", null, true, false],
  ["without claude", info(), false, false],
  ["not asked", info(), true, false, "ask"],
  ["a stale brief with nothing to explain now", info({ stale: true, quiet: true, chapters: titles }), true, false],
  ["off, a stale brief", info({ stale: true, chapters: titles }), true, false, "off"],
  ["a law-loosening PR's short brief", loosened.info, true, true, "on", loosened.brief],
];
for (const [name, given, briefs, want, consent = "on", brief = null] of writes) test(`the PR panel writes on open: ${name}`, () => assert.equal(writesOnOpen(given, briefs, consent, brief), want));

// The one open (#961), the ways in (#964) and the panel while a brief is written (#962), drawn on the tests' small DOM (`dom.mjs`), as
// `map-zone-hooks.test.mjs` draws a map. One page for all: the modules keep their state between the tests. `reply` answers each
// command, which a test changes (`answers` by default, its map's ready PRs `trayReady`); `heard` keeps each event's listeners, so a test
// can send `map-landed`.
const els = new Map();
/** @type {any[][]} */
const calls = [];
/** @type {Record<string, ((event: { payload: unknown }) => void)[]>} */
const heard = {};
/** @type {(command: string, args: any) => unknown} */
let reply = () => null;
const later = () => new Promise((done) => setTimeout(done, 20));
const asked = (command) => calls.filter(([name]) => name === command).map(([, args]) => args);
const state = (project, ready = [], laws = /** @type {any[]} */ ([]), patches = /** @type {any[]} */ ([])) => ({ project, law_patches: patches, status: "loaded", source: JSON.stringify({ version: 2, zones: [], parts: [{ id: "hook", name: "Hook", caption: "", purpose: "", holds: [], tier: "core", paths: [] }], actors: [], links: [], laws }), from: "default-branch", pending: null, problems: [], reference: null, commit: null, note: null, user: { tiers: {}, positions: { hook: [300, 200] } }, fog: {}, ci: null, ready, ratify: [], runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {}, pr_consent: "on" });
/** The PRs the tray lists under `answers`; a test sets them. @type {any[]} */
const trayReady = [];
/** @type {(command: string, args: any) => unknown} */
const answers = (command, args) =>
  command === "map_state" ? state(args.project, trayReady) : command === "pr_panel" ? answer({ number: args.number }) : command === "pr_ratify" ? [] : command === "map_history" ? { history: null, cursor: null, stop: "start", reached: 100, entries: [{ placement: "own", commit: "2".repeat(40), short: "2222222", label: "Merge #8", fogged: false, pr: 8, brief: 8 },
    { placement: "today", commit: "1".repeat(40), short: "1111111", label: "#8 Earlier", fogged: false, pr: 8 }] } : null;
const find = (node) => [node, ...(node.childNodes ?? []).flatMap(find)];
// Who writes explanations, as the server says it now (#1774).
let writers = writtenBy("claude");
const page = (async () => {
  const get = (id) => {
    if (!els.has(id)) els.set(id, connect(Object.assign(new Live("div"), { hidden: false })));
    return els.get(id);
  };
  for (const className of ["banner-text", "banner-actions"]) {
    get("map-banner").append(Object.assign(new El("span"), { className }));
  }
  const rail = new El("aside");
  const body = Object.assign(new El("body"), { dataset: {} });
  body.classList.add("map-open");
  globalThis.document = fakeDocument({ getElementById: get, body, querySelector: (selector) => (selector === ".rail" ? rail : null), createElementNS: (_ns, tag) => new Live(tag) }, Live);
  globalThis.history = /** @type {any} */ ({ replaceState() {} });
  globalThis.location = /** @type {any} */ ({ hash: "", pathname: "/", search: "" });
  globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false }));
  globalThis.requestAnimationFrame = /** @type {any} */ (() => 0);
  // A brief played on the page listens for the window's resize.
  globalThis.addEventListener = /** @type {any} */ (() => {});
  globalThis.CSS = /** @type {any} */ ({ escape: (/** @type {string} */ id) => id });
  tauri(calls, (command, args) => (command === "brief_writers" ? writers : reply(command, args)));
  const window = /** @type {any} */ (globalThis.window);
  Object.assign(window, { addEventListener() {}, innerWidth: 1900, setTimeout, clearTimeout });
  window.__TAURI__.event = {
    listen: (/** @type {string} */ name, /** @type {(event: { payload: unknown }) => void} */ run) => {
      heard[name] = [...(heard[name] ?? []), run];
      return Promise.resolve(() => {});
    },
  };
  const { openMap, startMap } = await import("../../dist/map.js");
  const { startPanel, panelShown } = await import("../../dist/panel.js");
  const { followProject, openPrPanel, prPanelIn } = await import("../../dist/pr-panel.js");
  startPanel({ history() {}, diff() {}, log: async () => {}, deselect() {}, pr: prPanelIn });
  // A project switch closes a PR panel of the project left, as `main.ts` wires it.
  const { shownProject } = await import("../../dist/map.js");
  startMap({ selectedProject: () => null, removeProject() {}, shown: () => followProject(shownProject()), select() {}, history() {} });
  const { startMapTray } = await import("../../dist/map-tray.js");
  startMapTray();
  // A brief played on the page paints the sessions' badges, of which there are none.
  const { startMapAgents } = await import("../../dist/map-agents.js");
  (await import("../../dist/brief-writer.js")).startBriefWriter();
  startMapAgents({ sessions: () => [], select() {}, briefOpen: () => false, name: () => "", line: () => null, placed() {} });
  return { openMap, openPrPanel, panelShown, box: () => get("panel-body") };
})();

test("openPrPanel opens the PR panel once the project's map is drawn, and plays the chapter it is given, and none without", async () => {
  const { openMap, openPrPanel, panelShown } = await page;
  reply = answers;
  calls.length = 0;
  openMap("/p");
  await later();
  openPrPanel("/p", 7);
  await later();
  assert.deepEqual(panelShown(), { kind: "pr", project: "/p", number: 7 });
  assert.deepEqual(asked("pr_panel"), [{ project: "/p", number: 7 }], "the panel reads the PR");
  assert.deepEqual(asked("pr_brief"), [], "nothing plays without a chapter");

  openPrPanel("/p", 7, 2);
  await later();
  assert.deepEqual(asked("pr_brief"), [{ project: "/p", number: 7, full: true }], "the chapter plays through the brief's own open, past a since story");

  // A panel open across the merge learns the landed commit. Later reads stay there.
  const landed = "a".repeat(40);
  reply = (name, args) => name === "pr_panel" ? answer({ number: 7, merged: true, branch: null, head: landed }) : answers(name, args);
  for (const run of heard["map-landed"] ?? []) run({ payload: "/p" });
  await later();
  calls.length = 0;
  for (const run of heard["map-landed"] ?? []) run({ payload: "/p" });
  await later();
  assert.deepEqual(asked("pr_panel"), [{ project: "/p", number: 7, landed }]);
  reply = answers;

  // Another project's PR waits for its map: it opens, and its chapter plays, once that map is drawn.
  calls.length = 0;
  openPrPanel("/q", 9, 0);
  await later();
  assert.deepEqual(asked("pr_brief"), [], "nothing plays before /q's map is drawn");
  openMap("/q");
  await later();
  assert.deepEqual(panelShown(), { kind: "pr", project: "/q", number: 9 });
  assert.deepEqual(asked("pr_brief"), [{ project: "/q", number: 9, full: true }]);

  // A PR waiting for a map that is not drawn is dropped when another project is shown: it never opens later by surprise.
  calls.length = 0;
  openPrPanel("/v", 20, 1);
  openMap("/w");
  await later();
  openMap("/v");
  await later();
  assert.equal(panelShown(), null, "the PR left behind does not open");
  assert.deepEqual(asked("pr_brief"), [], "nor does its chapter play");
});

// Every way into a PR opens its panel (#964), each a row: the map shown first (`start`), the press (`act`), the panel open right after it
// (`now`, when checked), then the panel, the briefs `pr_brief` was asked for, and the chapter playing. A brief is stored for every PR
// (`replies` adds to it), so a way in that played one by mistake would show. The rail's row (and the session row's
// mark, the same open) waits for another project's map to draw; a part sheet's chapter plays that chapter, a stale brief's as stored, so
// only the panel's own rewrite is asked for and nothing waits on it.
const sheetChapter = (tools, pr, chapter, commit = "") => {
  const now = /** @type {any} */ (tools.currentMap());
  const withFog = { ...now, state: { ...now.state, catch_ups: { hook: { kind: "chapter", pr, chapter } }, user: { ...now.state.user, fog: { parts: { hook: [{ commit: "1".repeat(40), strength: "thin", pr, why: ["paths"] }] } } }, fog: { hook: "thin" } } };
  if (commit) withFog.state.unread = { hook: { commits: [{ commit, strength: "thin", pr, why: ["paths"], lines: 1 }], lines: 1 } };
  const { card } = tools.sheetCard(withFog, now.doc.parts[0]);
  /** @type {any} */ (find(card).find((each) => (each.className ?? "").split(" ").includes("sheet-catch-up"))).listeners.click();
};
const staleReady = [{ number: 7, title: "Windows prep", head: "h3", branch: "issue-937-windows", brief: info({ stale: true, chapters: titles }) }];
/** @type {{ name: string, start: string, ready?: any[], replies?: Record<string, unknown>, act: (tools: any) => unknown, now?: unknown, panel: unknown, briefs: unknown[], playing: unknown }[]} */
const waysIn = [
  { name: "the rail's row, after the map's draw", start: "/p", act: (tools) => tools.openBriefOnMap("/r", 5), now: null, panel: { kind: "pr", project: "/r", number: 5 }, briefs: [], playing: null },
  { name: "a tray row", start: "/r", ready: [{ number: 6, title: "Fog", head: "a".repeat(40), brief: info({ chapters: ["Fog"] }) }], act: () => /** @type {any} */ (els.get("map-tray").querySelectorAll(".tray-row")[0]).listeners.click(), panel: { kind: "pr", project: "/r", number: 6 }, briefs: [], playing: null },
  { name: "a part sheet's chapter plays it, past a since story", start: "/r", act: (tools) => sheetChapter(tools, 7, 2), panel: { kind: "pr", project: "/r", number: 7 }, briefs: [{ project: "/r", number: 7, full: true }], playing: { pr: 7, chapter: 2 } },
  { name: "a part sheet's chapter of a stale brief plays it as stored", start: "/r", ready: staleReady, replies: { pr_brief: { writing: true } }, act: (tools) => sheetChapter(tools, 7, 2), panel: { kind: "pr", project: "/r", number: 7 }, briefs: [{ project: "/r", number: 7, full: true }], playing: { pr: 7, chapter: 2 } },
  { name: "This week opens a landing even before the project has a live map", start: "/r",
    act: async () => {
      const { openMap, openPrPanel, panelShown } = await page;
      openMap("/building");
      assert.equal((await ways).currentMap(), null);
      openPrPanel("/building", 9, undefined, "a".repeat(40));
      assert.equal(panelShown()?.kind, "pr");
    }, panel: { kind: "pr", project: "/building", number: 9, landed: "a".repeat(40) }, briefs: [], playing: null },
  { name: "This week's PR heading keeps the commit links and opens the newest landing", start: "/r",
    act: async () => {
      const { weekList } = await import("../../dist/map-week.js");
      const commits = ["a", "b"].map((letter) => ({
        sha: letter.repeat(40), subject: "Edit " + letter, at: 100, lines: 2, files: [], pr: 9, co_wrote: null, url: "https://github.com/o/r/commit/" + letter,
      }));
      const list = /** @type {any} */ (weekList("/r", commits));
      assert.deepEqual(list.querySelectorAll("a").map((a) => a.href), commits.map((c) => c.url));
      assert.deepEqual(list.querySelectorAll("button").map((b) => b.text), ["#9, from the commit message"]);
      list.querySelector("button").click();
    }, panel: { kind: "pr", project: "/r", number: 9, landed: "a".repeat(40) }, briefs: [], playing: null },
  { name: "a part sheet's merged chapter follows the one unread landing", start: "/r",
    replies: { pr_panel: answer({ merged: true, branch: null, head: "1".repeat(40), number: 7 }), pr_brief_stored: stored({}, { pr: 7 }) },
    act: (tools) => sheetChapter(tools, 7, 0, "1".repeat(40)), panel: { kind: "pr", project: "/r", number: 7, landed: "1".repeat(40) }, briefs: [], playing: { pr: 7, chapter: 0 } },
  { name: "the history strip and banner open the PR by landing, playing no chapter", start: "/r",
    ready: [{ ...staleReady[0], number: 8 }],
    replies: {
      map_state: state("/r", [{ ...staleReady[0], number: 8 }], [elsewhere]),
      map_at: { pr: 8, placement: "own", parts: ["hook"], removed: 0, unowned: 0, commit: "1".repeat(40), short: "1111111", label: "#8 Earlier", source: state("/r").source },
      map_commit: { commit: "1".repeat(40), short: "1111111", label: "#8 Earlier", files: [{ path: "hook.rs", diff: "+older" }] },
      pr_panel: answer({ merged: true, branch: null, head: "2".repeat(40), number: 8 }), pr_brief_stored: stored({}, { pr: 8, guard: { parts: ["hook"] } }), guard_draft: { on: "hook", id: "law", text: "A law." } },
    act: async (tools) => {
      const slot = new El("div");
      // The first draw reads the history and keeps it; the second draws its rows.
      tools.drawStrip(tools.currentMap(), "hook", slot);
      await later();
      tools.drawStrip(tools.currentMap(), "hook", slot);
      const rows = slot.querySelectorAll(".hist-row");
      const { hintOf } = await import("../../dist/dom.js");
      for (const [i, label, short] of [[0, "Merge #8", "2222222"], [1, "#8 Earlier", "1111111"]]) {
        const buttons = rows[i].querySelectorAll("button");
        assert.deepEqual(buttons.map((b) => b.text), [label, "Open PR", "Files"]);
        assert.deepEqual(buttons.map((b) => b.getAttribute("aria-label")), [
          `Show ${label} on the map at ${short}`, `Open PR #8 at ${short}`, `Files changed in ${short}`,
        ]);
        assert.deepEqual(buttons.map((b) => hintOf(b)?.textContent), [
          `${short}\nShow this commit on the map`, `Open PR #8 at ${short}`, `Show the files and diff of ${short}`,
        ]);
      }
      const target = { project: "/r", commit: "1".repeat(40) };
      rows[1].querySelector(".hist-files").click();
      await later();
      assert.deepEqual(asked("map_commit"), [target]);
      assert.match(tools.currentMap().slots.drawer.textContent, /older/);
      const { closeDrawer } = await import("../../dist/map-drawer.js");
      closeDrawer();
      rows[1].querySelector(".hist-commit").click();
      await later();
      assert.deepEqual(asked("map_at"), [target]);
      assert.equal(tools.currentMap().scrub.commit, target.commit);
      const earlier = { project: "/r", number: 8, landed: "1".repeat(40) };
      tools.currentMap().slots.banner.querySelector(".banner-actions").querySelector("button").click();
      await later();
      assert.deepEqual((await page).panelShown(), { kind: "pr", ...earlier });
      assert.deepEqual(asked("pr_panel"), [earlier]);
      assert.deepEqual(asked("pr_brief"), []);
      calls.length = 0;
      rows[0].querySelector(".hist-pr").click();
  }, panel: { kind: "pr", project: "/r", number: 8, landed: "2".repeat(40) }, briefs: [], playing: null },
];
const ways = (async () => {
  await page;
  const { panelShown } = await import("../../dist/panel.js");
  const { openPrPanel } = await import("../../dist/pr-panel.js");
  const { sheetCard, startMapSheet } = await import("../../dist/map-sheet.js");
  const { drawStrip, startMapHistory } = await import("../../dist/map-history.js");
  startMapSheet({ besideSheet() {}, panelShown, headline: () => null, show() {}, openPrPanel });
  startMapHistory({ openPrPanel });
  const { currentMap } = await import("../../dist/map.js");
  const { openBriefOnMap } = await import("../../dist/rail-brief.js");
  return { sheetCard, drawStrip, currentMap, openBriefOnMap };
})();
for (const way of waysIn) {
  test(`each way into a brief opens the PR panel: ${way.name}`, async () => {
    const tools = await ways;
    const { openMap, panelShown } = await page;
    const { showPanel } = await import("../../dist/panel.js");
    const { player } = await import("../../dist/map-brief-player.js");
    trayReady.splice(0, trayReady.length, ...(way.ready ?? []));
    const replies = { pr_brief: stored(), pr_brief_stored: stored(), ...way.replies };
    reply = (command, args) => replies[command] ?? answers(command, args);
    openMap(way.start);
    await later();
    showPanel(null);
    calls.length = 0;
    await way.act(tools);
    if ("now" in way) assert.deepEqual(panelShown(), way.now, "nothing opens before the map is drawn");
    await later();
    assert.deepEqual(panelShown(), way.panel);
    assert.deepEqual(asked("pr_brief"), way.briefs);
    const playing = player.current();
    assert.deepEqual(playing && { pr: playing.pr, chapter: playing.chapter }, way.playing);
    const panel = panelShown();
    if (panel?.kind === "pr" && panel.landed && playing) {
      const { gateOf } = await import("../../dist/map-brief-player.js");
      gateOf()?.sawLast();
      assert.deepEqual(asked("brief_chapter_done"), [{ project: "/r", number: 7, chapter: 0, head: "h2", landed: "1".repeat(40), writtenAt: 1 }]);
    } else if (panel?.kind === "pr" && panel.landed && way.replies?.guard_draft) {
      const target = { project: "/r", number: 8, landed: "2".repeat(40) };
      for (const name of ["pr_panel", "pr_brief_stored", "pr_ratify"]) assert.deepEqual(asked(name), [target]);
      const { box } = await page;
      box().querySelector(".pr-continue").click();
      await later();
      assert.deepEqual(asked("pr_brief"), [], "a merged chapter plays the stored brief");
      assert.deepEqual(asked("pr_map_diff"), [target]);
      assert.deepEqual(asked("pr_ratify").at(-1), target);
      const { gateOf } = await import("../../dist/map-brief-player.js");
      gateOf()?.sawLast();
      assert.deepEqual(asked("brief_chapter_done"), [{ ...target, chapter: 0, head: "h2", writtenAt: 1 }]);
      player.close();
      box().querySelector(".pr-ratify").click();
      await later();
      const add = find(els.get("map-brief")).find((node) => node.textContent === "Add a new law");
      add.click();
      assert.deepEqual(asked("guard_draft"), [{ ...target, writer: "claude" }]);
    }
    player.close();
  });
}

// #1273: the open reader and panel follow the live map's laws. The brief's Map diff holds `hookLaw`, which the PR adds, so it is not on the
// live map until `redraw` puts it there. `guardPage` shows such a brief's panel, with no laws and `patches` on the map.
const hookLaw = { id: "hook-law", on: "hook", backing: "trust", text: "Hooks stay small." };
// A step's words cross over in 130 ms.
const crossed = () => new Promise((done) => setTimeout(done, 200));
async function guardPage(/** @type {string} */ project, /** @type {any[]} */ patches) {
  const { openMap, openPrPanel, box } = await page;
  const { reloadMap } = await import("../../dist/map.js");
  let shown = state(project, [], [], patches);
  const diff = { pr: 955, base: "h1", head: "h2", source: state(project, [], [hookLaw]).source, parts: {}, zones: {}, actors: {}, lines: [], laws: { "hook-law": "added" } };
  const replies = { pr_panel: answer({ number: 955, merged: true, branch: null, head: "1".repeat(40) }), pr_brief_stored: guarded, pr_map_diff: diff };
  reply = (command, args) => (command === "map_state" ? shown : (replies[command] ?? answers(command, args)));
  calls.length = 0;
  openMap(project);
  await later();
  const open = async (/** @type {number | undefined} */ chapter) => {
    openPrPanel(project, 955, chapter, "1".repeat(40));
    await crossed();
  };
  const redraw = async (/** @type {any[]} */ laws, /** @type {any[]} */ next) => {
    shown = state(project, [], laws, next);
    await reloadMap();
    await later();
  };
  return { open, redraw, box };
}
const hasGuardRow = (node) => find(node).some((each) => each.className === "guard-row");

test("Guard with a law comes and goes with the live map's laws and the PR's new-law run, while its brief is open", async () => {
  const { open, redraw, box } = await guardPage("/g", []);
  const { player, steps } = await import("../../dist/map-brief-player.js");
  const { currentMap } = await import("../../dist/map.js");
  const { stepNode } = await import("../../dist/map-brief.js");
  await open(2);
  const shows = () => ({ kinds: steps().map((step) => step.k), at: player.current()?.step, row: hasGuardRow(els.get("map-brief")), ratify: box().querySelectorAll(".pr-ratify").length });
  const offers = () => asked("stop_log").filter((args) => args.kind === "guard-offered").length;
  const chapterSteps = ["Where", "Could break", "Your turn"];
  player.go(2, 3);
  assert.deepEqual(shows(), { kinds: chapterSteps, at: 2, row: false, ratify: 0 }, "no laws: no step, no row, no Ratify");
  assert.equal(offers(), 0, "a hidden offer is not logged");
  await redraw([hookLaw], []);
  assert.deepEqual(shows(), { kinds: [...chapterSteps, "Ratify"], at: 2, row: false, ratify: 1 }, "a first law brings the step");
  const ratifyStep = /** @type {any} */ (steps().at(-1));
  player.go(1, 4);
  await redraw([], [newLaw("proving", { project: "/g" })]);
  assert.deepEqual(shows(), { kinds: [...chapterSteps, "Ratify"], at: 3, row: true, ratify: 1 }, "with no laws, this PR's run keeps the row");
  assert.equal(offers(), 1);
  await redraw([], []);
  assert.deepEqual(shows(), { kinds: chapterSteps, at: 2, row: false, ratify: 0 }, "the last run dismissed: the reader goes to the step before");
  // Ratify's own rows still bring the step, which then holds no Guard with a law.
  assert.equal(hasGuardRow(stepNode(/** @type {any} */ (currentMap()), ratifyStep, 955)), false, "a step the rows bring has no row either");
  player.close();
});

// Closing draws the map again inside the draw, and what draws after the brief (a part's sheet) must end on the live map.
test("Ratify alone closes when the new-law run that held it goes, and the page ends on the live map, not the brief's Map diff", async () => {
  const { open, redraw, box } = await guardPage("/h", [newLaw("proven", { project: "/h" })]);
  const { player, steps } = await import("../../dist/map-brief-player.js");
  const { currentMap, onDraw } = await import("../../dist/map.js");
  await open(undefined);
  box().querySelector(".pr-ratify").click();
  await crossed();
  assert.deepEqual(steps().map((step) => step.h), ["Guard with a law"]);
  assert.equal(currentMap()?.doc.laws.length, 1, "the brief draws the law its PR adds");
  let last = /** @type {any} */ (null);
  onDraw((view) => (last = view));
  await redraw([], []);
  assert.equal(player.current(), null);
  assert.equal(last.doc.laws.length, 0);
});

// #962: opening a PR with no brief stored writes it, and the panel's chapters section shows the waiting card; when the brief lands
// (`map-landed`) the panel fills in with its chapters, and nothing plays.
test("the PR panel writes an unwritten brief on open, waits, and fills in without playing when it lands", async () => {
  const { openMap, openPrPanel, panelShown, box } = await page;
  let landed = false;
  const ready = () => [{ number: 12, title: "Windows prep", head: "h2", branch: "issue-937-windows", brief: landed ? info({ chapters: titles }) : info({ writing: calls.some(([name]) => name === "pr_brief"), asked: true }) }];
  reply = (command, args) => {
    if (command === "map_state") return state(args.project, ready());
    if (command === "pr_panel") return answer({ number: 12, brief_head: landed ? "h2" : null });
    if (command === "pr_brief_stored") return landed ? stored() : null;
    if (command === "pr_brief") return { writing: true };
    if (command === "pr_ratify") return [];
    return null;
  };
  calls.length = 0;
  openMap("/r");
  await later();
  openPrPanel("/r", 12);
  await later();
  assert.deepEqual(panelShown(), { kind: "pr", project: "/r", number: 12 });
  assert.deepEqual(asked("pr_brief"), [{ project: "/r", number: 12, full: true }], "opening it writes the full brief");
  const wait = box().querySelector(".brief-writing");
  assert.ok(wait, "the chapters section shows the waiting card");
  assert.equal(wait.querySelector(".brief-writing-stage")?.textContent, "Writing the brief…");
  assert.equal(box().querySelectorAll(".pr-row").length, 0, "no chapter yet");

  landed = true;
  for (const run of heard["map-landed"] ?? []) run({ payload: "/r" });
  await later();
  assert.equal(box().querySelector(".brief-writing"), null, "the waiting card goes");
  assert.equal(box().querySelector(".pr-chapters")?.querySelectorAll(".pr-row").length, 3, "the panel fills in with the brief's chapters");
  assert.deepEqual(asked("pr_brief"), [{ project: "/r", number: 12, full: true }], "nothing plays: the brief is not opened again");
  assert.deepEqual(panelShown(), { kind: "pr", project: "/r", number: 12 });
});

// #962: a write ahead fails while the panel waits on it; Try again writes it again, and the keyboard's focus, on the button the waiting
// card replaces, moves to the Chapters heading rather than the page.
test("Try again on a failed write writes it again and moves the focus to the Chapters heading", async () => {
  const { openMap, openPrPanel, box } = await page;
  let failed = false;
  reply = (command, args) => {
    // Try again's write is claimed before it is answered, as the server does: the map's state says it is written.
    const again = asked("pr_brief").length > 0;
    if (command === "map_state") return state(args.project, [{ number: 14, title: "Keys", head: "h3", branch: "keys", brief: info(failed && !again ? { failed: true } : { writing: true, asked: again }) }]);
    if (command === "pr_panel") return answer({ number: 14, brief_head: null });
    if (command === "pr_brief") return { writing: true };
    if (command === "pr_ratify") return [];
    return null;
  };
  calls.length = 0;
  openMap("/s");
  await later();
  openPrPanel("/s", 14);
  await later();
  assert.deepEqual(asked("pr_brief"), [], "a write ahead runs already: opening it writes nothing");
  assert.ok(box().querySelector(".brief-writing"), "the panel waits on it");

  failed = true;
  for (const run of heard["map-landed"] ?? []) run({ payload: "/s" });
  await later();
  const again = story(box());
  assert.equal(again?.textContent, "Try again", "a failed write offers Try again");
  const heading = box().querySelector(".pr-chapters")?.querySelector(".pr-section-title");
  let focused = null;
  heading.focus = () => (focused = heading);
  again.click();
  await later();
  assert.deepEqual(asked("pr_brief"), [{ project: "/s", number: 14, full: true, press: true, writer: "claude" }], "Try again presses for the full brief");
  assert.ok(box().querySelector(".brief-writing"), "the waiting card takes the button's place");
  assert.equal(focused, heading, "the focus moves to the Chapters heading");
  assert.equal(heading.getAttribute("tabindex"), "-1", "the heading takes the focus without joining the tab order");
});

// #962: a write that fails at once can reach the map before the open's answer does; the panel's state follows the map's state read after
// that answer, so the failure shows, not a waiting card for a write that ended.
test("a write that fails before the open's answer comes shows the failure, not the waiting card", async () => {
  const { openMap, openPrPanel, box } = await page;
  let failed = false;
  /** @type {(value: unknown) => void} */
  let answerBrief = () => {};
  const answered = new Promise((done) => (answerBrief = done));
  reply = (command, args) => {
    if (command === "map_state") return state(args.project, [{ number: 22, title: "Keys", head: "h4", branch: "keys", brief: info(failed ? { failed: true } : {}) }]);
    if (command === "pr_panel") return answer({ number: 22, brief_head: null });
    if (command === "pr_brief") return answered;
    if (command === "pr_ratify") return [];
    return null;
  };
  openMap("/x");
  await later();
  openPrPanel("/x", 22);
  await later();
  assert.ok(box().querySelector(".brief-writing"), "the panel waits on the write it asked for");
  failed = true;
  for (const run of heard["map-landed"] ?? []) run({ payload: "/x" });
  await later();
  answerBrief({ writing: true });
  await later();
  assert.equal(story(box())?.textContent, "Try again", "the failure shows, with Try again");
  assert.equal(box().querySelector(".brief-writing"), null, "no waiting card over the failed write");
});

// A rewrite lands while the panel shows: its draw keeps the keyed buttons and their listeners (`patch`), and a press plays the brief read
// last, not the one of the draw that made the button. Here the rewrite is of a push that is behind again, so it too plays as stored.
test("after a rewrite lands, the panel's chapter and Ratify play the newly stored brief, not the one the panel showed first", async () => {
  const { openMap, openPrPanel, box } = await page;
  const { player, playingBrief } = await import("../../dist/map-brief-player.js");
  const decisions = [{ id: "d1", text: "Read names lossily", flags: [] }];
  let landed = false;
  reply = (command, args) => {
    if (command === "map_state") return state(args.project, [{ number: 26, title: "Windows prep", head: "h3", branch: "issue-937-windows", brief: info({ stale: true, writing: true, asked: true, chapters: titles }) }]);
    if (command === "pr_panel") return answer({ number: 26, brief_head: landed ? "h2" : "h1" });
    if (command === "pr_brief_stored") return stored({ decisions }, { head: landed ? "h2" : "h1" });
    if (command === "pr_ratify") return [decided("d1", "not-yet")];
    return null;
  };
  openMap("/y");
  await later();
  openPrPanel("/y", 26);
  await later();
  const chapter = box().querySelector(".pr-chapters")?.querySelector(".pr-row");
  const ratify = box().querySelector(".pr-map")?.querySelector(".pr-ratify");
  landed = true;
  for (const run of heard["map-landed"] ?? []) run({ payload: "/y" });
  await later();
  assert.equal(box().querySelector(".pr-chapters")?.querySelector(".pr-row"), chapter, "the redraw keeps the chapter's button");
  chapter.click();
  await later();
  assert.equal(playingBrief()?.brief.head, "h2", "the chapter plays the brief stored last");
  player.close();
  ratify.click();
  await later();
  assert.equal(playingBrief()?.brief.head, "h2", "Ratify plays the brief stored last");
  player.close();
});

// #963: Map changes' Ratify and a decision's press play the Ratify step alone from the stored brief, writing nothing, the panel staying
// open beside it; a ratified decision is not pressable. When the brief closes the panel reads the PR again, for the decisions' status.
test("Map changes' Ratify and a decision play Ratify alone from the stored brief, writing nothing, and the panel reads the PR again after", async () => {
  const { openMap, openPrPanel, panelShown, box } = await page;
  const { player } = await import("../../dist/map-brief-player.js");
  const { RATIFY_ALONE } = await import("../../dist/map-brief-model.js");
  const decisions = [{ id: "d1", text: "Read names lossily", flags: [] }, { id: "d2", text: "rustls everywhere", flags: [] }];
  reply = (command, args) => {
    if (command === "map_state") return state(args.project, [{ number: 16, title: "Windows prep", head: "h2", branch: "issue-937-windows", brief: info({ chapters: titles }) }]);
    if (command === "pr_panel") return answer({ number: 16, map_changes: "1 part edited." });
    if (command === "pr_brief_stored") return stored({ decisions });
    if (command === "pr_ratify") return [decided("d1", "ratified"), decided("d2", "not-yet")];
    return null;
  };
  openMap("/t");
  await later();
  openPrPanel("/t", 16);
  await later();
  const ratify = box().querySelector(".pr-map")?.querySelector(".pr-ratify");
  assert.ok(ratify, "Map changes offers Ratify");
  calls.length = 0;
  ratify.click();
  await later();
  assert.deepEqual(asked("pr_brief"), [], "it writes nothing");
  assert.equal(player.current()?.chapter, RATIFY_ALONE, "the Ratify step plays alone");
  assert.deepEqual(panelShown(), { kind: "pr", project: "/t", number: 16 }, "the panel stays open");
  assert.equal(box().querySelector(".pr-map")?.querySelector(".pr-ratify")?.getAttribute("aria-current"), "true", "Map changes' Ratify is marked while it plays");

  const pressable = box().querySelector(".pr-decisions")?.querySelectorAll(".pr-decision-open") ?? [];
  assert.equal(pressable.length, 1, "only the decision Ratify shows is pressable");
  // The step card's Leave closes it, as its Esc does, and the panel reads the PR again.
  calls.length = 0;
  /** @type {any} */ (els.get("map-brief")).querySelector(".brief-leave").click();
  await later();
  assert.equal(player.current(), null, "Ratify closed");
  assert.ok(asked("pr_panel").length > 0 && asked("pr_ratify").length > 0, "the panel reads the PR again once Ratify closes");
  calls.length = 0;
  pressable[0].click();
  await later();
  assert.deepEqual(asked("pr_brief"), [], "a decision writes nothing either");
  assert.equal(player.current()?.chapter, RATIFY_ALONE, "a decision plays Ratify alone");
  player.close();
});

test("three pages, the focused Files action and both scroll positions survive a sheet redraw during a write", async (t) => {
  const { openMap } = await page;
  const { currentMap } = await ways;
  const original = document;
  const { closeSheet } = await import("../../dist/map-sheet.js");
  t.after(() => { closeSheet(); globalThis.document = original; reply = answers; });
  const history = { head: "main", map_hash: "same" };
  let stage = "first";
  reply = (name, args) => {
    if (name === "map_state") return { ...state(args.project), history,
      unread: stage === "first" ? { hook: { commits: [{ commit: "1000000" }] } } : {}, stale_why: { hook: stage } };
    if (name !== "map_history") return answers(name, args);
    const from = args.cursor ?? 0;
    return { history, cursor: from === 40 ? null : from + 20, stop: from === 40 ? "start" : "rows", reached: 100,
      entries: Array.from({ length: 20 }, (_, i) => {
        const commit = String(1000000 - from - i);
        return { commit, short: commit, label: "Edit " + commit, placement: "own", pr: null, fogged: commit === "1000000" };
      }) };
  };
  els.set("map-sheet", connect(new Live("div")));
  openMap("/redraw");
  await later();
  const { sheet, side, canvas } = /** @type {any} */ (currentMap().slots);
  globalThis.HTMLElement = El;
  globalThis.document = fakeDocument({ ...original, createElement: (tag) => new Live(tag) });
  canvas.querySelector('.plate[data-id="hook"]').click();
  await later();
  for (const n of [20, 40]) {
    assert.equal(sheet.querySelectorAll(".hist-row").length, n);
    sheet.querySelector(".hist-more").click();
    await later();
  }
  assert.equal(sheet.querySelectorAll(".hist-row.fogged").length, 1);
  const action = () => sheet.querySelectorAll(".hist-files")[47];
  const old = action();
  old.focus();
  sheet.querySelector(".hist").scrollTop = 2300;
  side.scrollTop = 120;
  stage = "second";
  for (const run of heard["map-landed"] ?? []) run({ payload: "/redraw" });
  await later();
  assert.equal(sheet.querySelectorAll(".hist-row").length, 60);
  assert.equal(sheet.querySelectorAll(".hist-row.fogged").length, 0);
  const { hintOf } = await import("../../dist/dom.js");
  assert.doesNotMatch(hintOf(sheet.querySelector(".hist-commit")).textContent, /not caught up/);
  assert.notEqual(action(), old);
  assert.equal(document.activeElement, action());
  assert.equal(sheet.querySelector(".hist").scrollTop, 2300);
  assert.equal(side.scrollTop, 120);
});

test("a past story and its panel keep the opening Ratify offer until the reader closes", async () => {
  const { openMap, openPrPanel, box } = await page;
  const { gateOf, steps } = await import("../../dist/map-brief-player.js");
  const commit = "b".repeat(40);
  const project = "/past";
  const decisions = [{ id: "d1", text: "Read names lossily", flags: [] }];
  let unread = true;
  reply = (command, args) => {
    if (command === "map_state") return state(args.project);
    if (command === "pr_panel") return answer({ merged: true, branch: null, head: commit, brief_head: commit, chapters_read: unread ? [] : [0] });
    if (command === "pr_brief_stored") return stored({ decisions, chapters: [three[0]] }, { head: commit, guard: { parts: ["hook"] }, map_problems: ["Check failed"] });
    if (command === "pr_ratify") return unread ? [decided("d1", "not-yet")] : null;
    if (command === "brief_chapter_done") unread = false;
    return null;
  };
  openMap(project);
  await later();
  openPrPanel(project, 955, undefined, commit);
  await later();
  const offered = () => !!box().querySelector(".pr-ratify");
  assert.ok(offered());
  box().querySelector(".pr-continue").click();
  await later();
  gateOf()?.sawLast();
  assert.equal(unread, false);
  for (const run of heard["map-landed"] ?? []) run({ payload: project });
  await later();
  assert.equal(steps().at(-1)?.k, "Ratify");
  assert.ok(offered(), "the panel follows the reading after the mist clears");
  box().querySelector(".pr-ratify").click();
  await later();
  assert.deepEqual(steps().map((s) => s.k), ["Ratify"]);
  els.get("map-brief").querySelector(".brief-leave").click();
  await later();
  assert.equal(offered(), false);
  box().querySelector(".pr-continue").click();
  await later();
  assert.equal(steps().some((s) => s.k === "Ratify"), false);
  els.get("map-brief").querySelector(".brief-leave").click();
});

// #1487: the panel of an open PR with no current story, by the project's answer. `askPage` is a small server: it keeps the answer, claims
// a write as the real one does, and tells the page of both (`map-landed`); `slow` holds a command's answer until `release`, `refuses`
// makes it fail.
/** @param {string} project @param {any} [opts] */
const askPage = async (project, { consent = "ask", brief = info(), story = null, panel = {}, numbers = [40] } = {}) => {
  const { openMap, openPrPanel, box } = await page;
  const server = /** @type {any} */ ({ consent, brief, story, slow: null, refuses: null, release() {} });
  const land = () => {
    for (const run of heard["map-landed"] ?? []) run({ payload: project });
  };
  const held = async (command) => {
    if (server.slow === command) await new Promise((done) => (server.release = () => done(null)));
    if (server.refuses === command) throw new Error("the settings changed on disk");
  };
  reply = async (command, args) => {
    if (command === "map_state") return { ...state(args.project, numbers.map((number) => ({ number, title: "Keys", head: "h3", branch: "keys", brief: server.brief }))), pr_consent: server.consent };
    if (command === "pr_panel") {
      await held(command);
      return openPr({ number: args.number, brief_head: server.story ? "h2" : null, ...panel });
    }
    if (command === "pr_brief_stored") return server.story;
    if (command === "pr_ratify") return [];
    if (command === "set_pr_briefs_auto") {
      if (server.early) {
        server.consent = args.on ? "on" : "off";
        land();
      }
      await held(command);
      if (!server.lags) server.consent = args.on ? "on" : "off";
      land();
      return "SAVED";
    }
    if (command === "pr_brief") {
      await held(command);
      if (!args.press && server.consent !== "on") return server.story;
      server.brief = { ...server.brief, writing: true, asked: true };
      land();
      return { writing: true };
    }
    return null;
  };
  calls.length = 0;
  openMap(project);
  await later();
  const show = async (number = numbers[0]) => {
    openPrPanel(project, number);
    await later();
  };
  await show();
  const button = (words) => box().querySelectorAll("button").find((each) => each.textContent === words);
  const press = async (words) => {
    button(words).focus();
    button(words).click();
    await later();
  };
  return { server, box, show, button, press, land, sent: () => calls.filter(([name]) => name === "pr_brief" || name === "set_pr_briefs_auto") };
};
const EXPLAIN = "Explain this PR", AUTO = "Explain PRs automatically", NOT_NOW = "Not now";
const shortStory = stored({ chapters: [chapter("The map in this PR", step("Now", ["hook"]))] }, { short: true, loosenings: [{ problem: "p", owners: [] }] });
const written = (project, press) => ["pr_brief", { project, number: 40, full: true, ...(press && { press: true, writer: "claude" }) }];
const saved = (project, on, expected = null, named = ["claude"]) => ["set_pr_briefs_auto", { project, on, ...(on && { named }), expected }];

for (const [name, opts] of /** @type {[string, any][]} */ ([
  ["none stored", {}],
  ["a stale brief", { brief: info({ stale: true, chapters: titles }), story: stored() }],
  ["a failed write", { brief: info({ failed: true }) }],
  ["a law-loosening PR's short brief", { brief: info({ chapters: ["The map in this PR"], short: true }), story: shortStory }],
])) test(`opening an open PR sends pr_brief only when the project is on: ${name}`, async () => {
  for (const consent of ["ask", "again", "off", "on"]) {
    const project = `/open-${consent}-${name}`;
    const { sent, box, button, land } = await askPage(project, { ...opts, consent });
    land();
    await later();
    assert.deepEqual(sent(), consent === "on" ? [written(project, false)] : [], consent);
    assert.equal(box().querySelectorAll(".brief-writing").length, consent === "on" ? 1 : 0, consent);
    assert.equal(!!button(NOT_NOW), consent === "ask" || consent === "again", consent);
    assert.equal(box().querySelectorAll(".pr-ask").length, consent === "on" ? 0 : 1, consent);
  }
});

test("the question says what a press sends, to whom and what it uses, and each button is described by the line under it", async () => {
  const { box, button } = await askPage("/words/acme-web");
  const ask = box().querySelector(".pr-ask");
  const nodes = ask.childNodes.filter((node) => node.nodeType === 1);
  const lines = nodes.map((node) => node.textContent);
  assert.deepEqual(lines, [
    "Explain this PR?",
    SENT,
    EXPLAIN,
    "Uses your Claude subscription · about 1 min",
    AUTO,
    "New PRs in acme-web, whoever wrote them, and again after each push. They go to the provider your Claude Code uses, normally Anthropic. Each explanation uses about the same. Change this in Settings.",
    NOT_NOW,
  ]);
  const { hintOf } = await import("../../dist/dom.js");
  const described = (node) => (node.getAttribute("aria-describedby") ?? "").split(" ");
  assert.deepEqual(described(nodes[2]), [nodes[3].id, nodes[1].id]);
  assert.deepEqual(described(nodes[4]), [nodes[5].id]);
  assert.deepEqual(described(nodes[6]), [hintOf(button(NOT_NOW))?.getAttribute("id")], "Not now has no line: its hint says what it does");
  assert.ok(nodes[3].id && nodes[1].id && nodes[5].id);
  assert.deepEqual(ask.querySelectorAll("button").map((each) => each.classList.contains("primary")), [true, false, false], "one primary button");
  assert.equal(ask.querySelectorAll(".quiet").length, 0, "each choice looks like a button before it is pointed at");
  assert.equal(new Set(ask.querySelectorAll("button").map((each) => each.dataset.key)).size, 3, "a key each, so a redraw keeps the focus");
  assert.equal(ask.getAttribute("role"), "group");
  assert.equal(ask.getAttribute("aria-labelledby"), nodes[0].id);
});

test("after another writer was picked the panel says why it asks again, names every company a yes sends code to, and a yes names them", async () => {
  const { startBriefWriter } = await import("../../dist/brief-writer.js");
  const pick = async (...who) => {
    writers = writtenBy(.../** @type {[string, string[], string]} */ (who));
    startBriefWriter();
    await later();
  };
  const both = ["claude", "codex"];
  await pick("codex", both, "claude");
  const { server, box, button, press, land, sent } = await askPage("/again/acme-web", { consent: "again" });
  const ask = box().querySelector(".pr-ask");
  const why = ask.querySelectorAll("p").find((line) => line.textContent.startsWith("You changed"));
  assert.equal(why?.textContent, "You changed who writes explanations. Nothing runs by itself here until you say yes.");
  assert.equal(ask.getAttribute("aria-describedby"), why.id, "read with the question's name");
  const described = button(AUTO).getAttribute("aria-describedby");
  const says = () => box().querySelectorAll("p").find((line) => line.id === described).textContent;
  const CHECK = "When your own PR changes the map's text, Claude Code also gets a read-only copy of the project's files to check it";
  assert.equal(says(), `New PRs in acme-web, whoever wrote them, and again after each push. They go to OpenAI. Each explanation uses about the same. ${CHECK}, and it goes to the provider your Claude Code uses, normally Anthropic. Change this in Settings.`);
  // A refused yes keeps the question and its reason.
  server.refuses = "set_pr_briefs_auto";
  await press(AUTO);
  assert.match(box().querySelector(".status-error").textContent, /could not be saved/);
  assert.match(box().textContent, /You changed who writes explanations\./);
  server.refuses = null;
  await press(AUTO);
  const yes = saved("/again/acme-web", true, null, ["codex", "claude"]);
  assert.deepEqual(sent(), [yes, yes, ["pr_brief", { project: "/again/acme-web", number: 40, full: true, press: true, writer: "codex" }]]);

  // The answer was drawn, and another tab picks Claude Code: the question is back, for its one company.
  Object.assign(server, { consent: "again", brief: info() });
  await pick("claude", both, "claude");
  land();
  await later();
  assert.match(box().textContent, /You changed who writes explanations\./);
  assert.ok(says().includes(`${CHECK}. Change this`), says());
  await press(AUTO);
  assert.deepEqual(sent().at(-2), saved("/again/acme-web", true));
  await pick("claude", both);
});

test("a yes refused because others get the code by now leaves its reason, shows who they are, and the next yes names them", async () => {
  const { startBriefWriter } = await import("../../dist/brief-writer.js");
  writers = writtenBy("codex", undefined, "claude");
  startBriefWriter();
  await later();
  const { server, box, press, sent } = await askPage("/refused-yes");
  assert.match(box().textContent, /Claude Code also gets a read-only copy/);
  // Claude Code is removed while the page is open: no settings change tells the page.
  writers = writtenBy("codex", ["codex"]);
  server.refuses = "set_pr_briefs_auto";
  await press(AUTO);
  await later();
  assert.equal(box().querySelector(".status-error")?.textContent, "Your answer could not be saved: the settings changed on disk");
  assert.doesNotMatch(box().querySelector(".pr-ask").textContent, /Claude Code/);
  server.refuses = null;
  await press(AUTO);
  assert.deepEqual(sent().slice(0, 2), [saved("/refused-yes", true, null, ["codex", "claude"]), saved("/refused-yes", true, null, ["codex"])]);
  writers = writtenBy("claude");
  startBriefWriter();
  await later();
});

test("with only Codex installed the panel offers it, says that OpenAI gets the code, and a press picks it and explains nothing", async () => {
  writers = writtenBy("claude", ["codex"]);
  (await import("../../dist/brief-writer.js")).startBriefWriter();
  const { box, button, press, sent } = await askPage("/instead/acme-web");
  assert.equal(button(EXPLAIN), undefined);
  assert.match(box().textContent, /PR explanations need Claude Code, which was not found\./);
  const use = button("Use Codex instead");
  const says = box().querySelectorAll("p").find((line) => line.id && use.getAttribute("aria-describedby") === line.id);
  assert.match(says.textContent, /^Codex gets the PR's .* go to OpenAI\. Projects that explain PRs automatically stop until you say yes again\./);
  const before = reply;
  reply = (command, args) => {
    if (command !== "set_brief_writer") return before(command, args);
    writers = writtenBy("codex", ["codex"]);
    return "SAVED";
  };
  await press("Use Codex instead");
  await later();
  assert.deepEqual(asked("set_brief_writer"), [{ writer: "codex", model: "gpt-6.2-sol", expected: null }]);
  assert.deepEqual(sent(), [], "picking sends nothing");
  assert.ok(box().textContent.includes(SENT_CODEX));
  assert.ok(button(EXPLAIN));
  assert.equal(button("Use Codex instead"), undefined);
  // A refused save says so and changes nothing.
  writers = writtenBy("codex", ["claude"]);
  const { startBriefWriter } = await import("../../dist/brief-writer.js");
  startBriefWriter();
  reply = (command, args) => (command === "set_brief_writer" ? Promise.reject(new Error("settings.json changed")) : before(command, args));
  await later();
  await press("Use Claude Code instead");
  await later();
  assert.match(box().textContent, /Not saved: settings\.json changed/);
  assert.equal(button("Use Claude Code instead").getAttribute("aria-disabled"), null);
  writers = writtenBy("claude");
  startBriefWriter();
  await later();
});

for (const [words, calls_] of /** @type {const} */ ([
  [EXPLAIN, (project) => [written(project, true)]],
  [AUTO, (project) => [saved(project, true), written(project, true)]],
  [NOT_NOW, (project) => [saved(project, false)]],
])) test(`the question's choice sends its commands in order, once for a double press: ${words}`, async () => {
  const project = `/choice-${words}`;
  const { server, box, button, sent } = await askPage(project);
  const slow = words === EXPLAIN ? "pr_brief" : "set_pr_briefs_auto";
  server.slow = slow;
  const node = button(words);
  node.focus();
  node.click();
  node.click();
  await later();
  if (words !== EXPLAIN) assert.equal(document.activeElement, node, "a slow save leaves the focus where it was");
  // While the answer is on its way no other choice is taken either.
  for (const other of [EXPLAIN, AUTO, NOT_NOW]) button(other)?.click();
  await later();
  assert.deepEqual(sent(), calls_(project).slice(0, 1));
  server.slow = null;
  server.release();
  await later();
  assert.deepEqual(sent(), calls_(project));
  assert.equal(!!box().querySelector(".brief-writing"), words !== NOT_NOW);
});

for (const words of [AUTO, NOT_NOW]) test(`a failed save keeps the question, says so and writes nothing; the next press saves it: ${words}`, async () => {
  const project = `/refused-${words}`;
  const { server, box, button, press, sent } = await askPage(project);
  server.refuses = "set_pr_briefs_auto";
  await press(words);
  assert.deepEqual(sent(), [saved(project, words === AUTO)], "nothing is written");
  const said = box().querySelector(".pr-ask").querySelector(".status-error");
  assert.equal(said?.textContent, "Your answer could not be saved: the settings changed on disk");
  assert.equal(said.getAttribute("role"), "alert");
  assert.equal(document.activeElement, button(words), "the question stays, with the focus where it was");
  assert.equal(button(words).getAttribute("aria-disabled"), null);
  server.refuses = null;
  await press(words);
  assert.equal(sent().filter(([name]) => name === "set_pr_briefs_auto").length, 2);
  assert.equal(box().querySelector(".status-error"), null);
});

test("Not now leaves the first button alone with the focus on it, and saves from the settings' newest text", async () => {
  const { studio } = await import("../../dist/state.js");
  const { startExplanations } = await import("../../dist/explanations.js");
  const applied = /** @type {string[]} */ ([]);
  startExplanations((text) => void applied.push(text));
  const before = studio.texts;
  studio.texts = { settings: "NOW", keymap: null };
  const { server, box, button, press, sent } = await askPage("/not-now");
  server.lags = true; // the answer is drawn before the map's state has it
  const explain = button(EXPLAIN);
  await press(NOT_NOW);
  studio.texts = before;
  assert.deepEqual(sent(), [saved("/not-now", false, "NOW")]);
  assert.deepEqual(applied, ["SAVED"], "the settings' new text applies at once");
  assert.deepEqual(box().querySelector(".pr-ask").querySelectorAll("button").map((each) => each.textContent), [EXPLAIN]);
  assert.equal(document.activeElement, explain, "the same button, focused");
  assert.equal(explain.getAttribute("aria-describedby"), "pr-usage pr-sent");
  assert.ok(box().querySelector(".pr-ask").textContent.includes(SENT), "what a press sends is still said");
});

test("a press that writes moves the focus to the Chapters heading, and one plotkeeper refuses says so", async () => {
  const { server, box, button, press, land, sent } = await askPage("/pressed");
  server.refuses = "pr_brief";
  await press(EXPLAIN);
  assert.equal(box().querySelector(".status-error")?.textContent, "The brief could not be written: the settings changed on disk");
  assert.equal(box().querySelector(".brief-writing"), null);
  assert.ok(button(NOT_NOW), "a refused press answers nothing");
  server.refuses = "set_pr_briefs_auto";
  await press(NOT_NOW);
  server.refuses = null;
  await press(EXPLAIN);
  assert.equal(sent().length, 3);
  assert.ok(box().querySelector(".brief-writing"));
  assert.equal(document.activeElement?.textContent, "Chapters");
  // The brief lands and a push follows: the old refusals are not said again.
  for (const stale of [false, true]) {
    server.brief = info({ stale, chapters: titles });
    server.story = stored();
    land();
    await later();
  }
  assert.ok(button("Explain it again"));
  assert.equal(box().querySelector(".status-error"), null);
});

for (const [consent, buttons] of /** @type {const} */ ([["off", [EXPLAIN]], ["on", [EXPLAIN]]])) test(`an answer given elsewhere changes the open panel, sends nothing and keeps the focus in it: ${consent}`, async () => {
  const { server, box, button, land, sent } = await askPage(`/elsewhere-${consent}`);
  button(NOT_NOW).focus();
  server.consent = consent;
  land();
  await later();
  assert.deepEqual(box().querySelector(".pr-ask").querySelectorAll("button").map((each) => each.textContent), buttons);
  assert.equal(document.activeElement, button(EXPLAIN));
  assert.deepEqual(sent(), [], "a PR already open waits for a press");
});

test("a law-loosening PR's short brief plays as stored, and waits on no write", async () => {
  const { player } = await import("../../dist/map-brief-player.js");
  const { box, sent } = await askPage("/loosened", { consent: "on", brief: info({ chapters: ["The map in this PR"], short: true }), story: shortStory });
  const before = sent().length;
  box().querySelector(".pr-continue").click();
  await later();
  assert.equal(player.current()?.chapter, 0);
  assert.equal(sent().length, before);
  player.close();
});

for (const consent of /** @type {const} */ (["on", "ask", "again", "off"])) test(`the reader's waiting card says a brief is being written only when it can be, however slow the answer: ${consent}`, async () => {
  const { player } = await import("../../dist/map-brief-player.js");
  const { server, box, land } = await askPage(`/reader-${consent}`, { consent, brief: info({ chapters: titles }), story: stored() });
  const card = () => els.get("map-brief").querySelector(".brief-writing");
  server.slow = "pr_brief";
  box().querySelector(".pr-continue").click();
  await new Promise((done) => setTimeout(done, 400));
  assert.equal(!!card(), consent === "on");
  // Turned off before any write started: none is coming, so the wait ends.
  server.brief = info({ stale: true, chapters: titles });
  server.slow = null;
  if (consent === "on") {
    server.release();
    await later();
    assert.ok(card(), "a push came: the open waits on the write");
    server.brief = info({ stale: true, chapters: titles });
    server.consent = "off";
    land();
    await later();
    assert.equal(card(), null);
  } else {
    server.release();
    await later();
    assert.equal(player.current()?.chapter, 0, "the stored brief plays");
  }
  player.close();
});

test("a save still running when its PR is left holds the project's questions, and its yes writes the PR it was pressed for", async () => {
  const project = "/left";
  const { server, box, show, button, press, sent } = await askPage(project, { numbers: [40, 41] });
  server.slow = "set_pr_briefs_auto";
  await press(AUTO);
  for (const number of [41, 40]) {
    await show(number);
    assert.equal(button(NOT_NOW).getAttribute("aria-disabled"), "true", `#${number} waits for the answer`);
    await press(NOT_NOW);
    await press(EXPLAIN);
  }
  await show(41);
  assert.deepEqual(sent(), [saved(project, true)]);
  server.slow = null;
  server.release();
  await later();
  assert.deepEqual(sent(), [saved(project, true), written(project, true)], "#40, not the PR shown now");
  assert.equal(button(NOT_NOW), undefined, "the answer is the project's");
  assert.ok(box().querySelector(".pr-ask") || box().querySelector(".brief-writing"));
});

for (const words of [AUTO, NOT_NOW]) test(`an answer the map's state has before its save replied leaves the question, muted, until the reply: ${words}`, async () => {
  const project = `/early-${words}`;
  const { server, button, press, sent } = await askPage(project);
  Object.assign(server, { early: true, slow: "set_pr_briefs_auto" });
  await press(words);
  const answers = [saved(project, words === AUTO)];
  for (const each of [EXPLAIN, AUTO, NOT_NOW]) assert.equal(button(each)?.getAttribute("aria-disabled"), "true", each);
  assert.deepEqual(sent(), answers);
  server.release();
  await later();
  assert.equal(button(NOT_NOW), undefined);
  assert.deepEqual(sent(), words === AUTO ? [...answers, written(project, true)] : answers);
});

for (const consent of /** @type {const} */ (["on", "off", "ask"])) test(`a PR opened while the project is on is written after its first read only if it still is: ${consent}`, async () => {
  const project = `/changed-${consent}`;
  // Its short brief only stands in for the story, which the first read says.
  const { server, show, land, sent } = await askPage(project, { consent: "on", brief: info({ chapters: ["The map in this PR"], short: true }), story: shortStory, numbers: [41, 40] });
  server.brief = info({ chapters: ["The map in this PR"], short: true });
  land();
  await later();
  const before = sent().length;
  server.slow = "pr_panel";
  await show(40);
  server.consent = consent;
  server.slow = null;
  const { release } = server;
  await (await import("../../dist/map.js")).reloadMap();
  assert.equal(sent().length, before, "nothing before the read");
  release();
  await later();
  assert.deepEqual(sent().slice(before), consent === "on" ? [written(project, false)] : []);
});

test("a save that fails after its PR was left says so when that PR is opened again", async () => {
  const { server, box, show, press } = await askPage("/left-failed", { numbers: [40, 41] });
  Object.assign(server, { slow: "set_pr_briefs_auto", refuses: "set_pr_briefs_auto" });
  await press(NOT_NOW);
  await show(41);
  server.release();
  await later();
  assert.equal(box().querySelector(".status-error"), null, "it is not the other PR's");
  await show(40);
  assert.match(box().querySelector(".status-error").textContent, /^Your answer could not be saved/);
});

test("an open's slow answer stops saying a brief is written once the project is turned off, and the press is free", async () => {
  const project = "/turned-off";
  const { server, box, button, press, land, sent } = await askPage(project, { consent: "on" });
  assert.ok(box().querySelector(".brief-writing"));
  // Opened again, its answer held: the project is turned off meanwhile.
  Object.assign(server, { slow: "pr_brief", brief: info(), consent: "on" });
  await (await page).openMap(project);
  await later();
  (await page).openPrPanel(project, 40);
  await later();
  assert.ok(box().querySelector(".brief-writing"), "on: the open's write is said to run");
  server.consent = "off";
  land();
  await later();
  assert.equal(box().querySelector(".brief-writing"), null);
  assert.ok(button(EXPLAIN));
  const held = server.release;
  await press(EXPLAIN);
  assert.deepEqual(sent().at(-1), written(project, true));
  held();
  await later();
  assert.ok(box().querySelector(".brief-writing"), "the older answer does not end the press's wait");
});

// #1422: a merged PR's panel, drawn on the small DOM. `past` is the server's offer; `gh` what `past_story_gh` answers.
const SHA = "c".repeat(40);
/** @param {number} number @param {any} [opts] */
const pastPage = (number, { past, gh = "account", brief = null, ghFails = false } = /** @type {any} */ ({})) => {
  reply = (command, args) => {
    if (command === "map_state") return state(args.project);
    if (command === "pr_panel") return answer({ number, merged: true, branch: null, head: SHA, brief_head: brief ? SHA : null, past: typeof past === "function" ? past() : past });
    if (command === "pr_brief_stored") return brief;
    if (command === "pr_ratify") return [];
    if (command === "past_story_gh") return ghFails ? Promise.reject(new Error("offline")) : gh;
    if (command === "write_past_story") return { kind: "started" };
    return null;
  };
};
const pastOffer = (extra = {}) => offer(extra);
const open = async (project, number) => {
  const { openMap, openPrPanel } = await page;
  calls.length = 0;
  openMap(project);
  await later();
  openPrPanel(project, number, undefined, SHA);
  await later();
};
const story = (parent) => find(parent).find((node) => node.className?.includes?.("pr-story-button"));

test("a rewritten story is read on its own, with its own Ratify rows, while the older one plays", async () => {
  const { openMap, openPrPanel, box } = await page;
  const { gateOf, player, ratifyRows } = await import("../../dist/map-brief-player.js");
  let written_at = 1;
  reply = (command, args) => {
    if (command === "map_state") return state(args.project);
    if (command === "pr_panel") return answer({ merged: true, branch: null, head: SHA, brief_head: SHA });
    if (command === "pr_brief_stored") return stored({ chapters: [three[0]] }, { head: SHA, written_at });
    if (command === "pr_ratify") return [decided("d" + written_at, "not-yet")];
    return null;
  };
  openMap("/rewritten");
  await later();
  openPrPanel("/rewritten", 955, undefined, SHA);
  await later();
  const play = async () => {
    box().querySelector(".pr-continue").click();
    await later();
  };
  await play();
  gateOf()?.sawLast();
  const reads = () => asked("brief_chapter_done").filter((args) => args.project === "/rewritten").map((args) => args.writtenAt);
  assert.deepEqual(reads(), [1]);
  written_at = 2;
  for (const run of heard["map-landed"] ?? []) run({ payload: "/rewritten" });
  await later();
  calls.length = 0;
  await play();
  assert.deepEqual(ratifyRows(955)?.map((row) => row.id), ["d2"], "the older story's rows are not the new one's");
  gateOf()?.sawLast();
  assert.deepEqual(reads(), [2]);
  player.close();
});

test("opening five merged PRs' panels sends no write command", async () => {
  const { box } = await page;
  for (const n of [1, 2, 3, 4, 5]) {
    pastPage(n, { past: pastOffer() });
    await open("/five", n);
    assert.ok(story(box()), `PR ${n} offers the button`);
  }
  assert.deepEqual([asked("write_past_story"), asked("pr_brief")], [[], []]);
});

test("the story button writes only when pressed, with the landed commit, and the waiting card takes its place with the focus on Chapters", async () => {
  const { box } = await page;
  let state_ = "ready";
  pastPage(310, { past: () => pastOffer({ state: state_, ...(state_ === "writing" ? { stage: { kind: "writing" } } : {}) }) });
  await open("/p1", 310);
  const heading = box().querySelector(".pr-chapters").querySelector(".pr-section-title");
  let focused = null;
  heading.focus = () => (focused = heading);
  story(box()).click();
  state_ = "writing";
  await later();
  assert.deepEqual(asked("write_past_story"), [{ project: "/p1", number: 310, landed: SHA, writer: "claude" }]);
  assert.equal(box().querySelector(".brief-writing-stage")?.textContent, "Writing the story…");
  assert.equal(story(box()), undefined, "the card replaces the button");
  assert.equal(focused, heading);
  state_ = "failed";
  for (const run of heard["map-landed"] ?? []) run({ payload: "/p1" });
  await later();
  const retry = story(box());
  assert.equal(retry?.textContent, "Try again", "a failure offers Try again");
  retry.click();
  await later();
  assert.equal(asked("write_past_story").length, 2, "Try again writes it again");
});

for (const [name, extra, brief] of /** @type {const} */ ([
  ["the first write", {}, null],
  ["Write it again", { state: "stored", rewrite_with_gh: true }, stored({}, { partial_facts: { commit_only: "no_gh" } })],
  ["Try again", { state: "failed" }, null],
])) test(`a muted story button stays focusable, says why for a screen reader, and presses nothing: ${name}`, async () => {
  const { box } = await page;
  pastPage(311, { past: pastOffer({ reason: "no-part", ...extra }), brief });
  await open("/p2" + name, 311);
  const button = story(box());
  assert.equal(button.getAttribute("aria-disabled"), "true");
  assert.equal(button.hasAttribute("disabled"), false, "aria-disabled, not disabled: it takes the focus");
  const why = box().querySelector(".pr-story-why");
  assert.equal(why.textContent, "None of its files belong to a part on today's map");
  assert.ok(button.getAttribute("aria-describedby"), "its reason is its description");
  button.click();
  await later();
  assert.deepEqual(asked("write_past_story"), []);
  assert.equal(asked("past_story_gh").length, brief ? 1 : 0, "gh is asked only to know whether to offer Write it again");
});

for (const [name, extra, brief] of /** @type {const} */ ([
  ["Write this PR's story", {}, null],
  ["Write it again with the PR's description", { state: "stored", rewrite_with_gh: true }, stored({}, { partial_facts: { commit_only: "no_gh" } })],
  ["Try again", { state: "failed" }, null],
])) test(`a merged PR's button is described by what it uses and what it sends: ${name}`, async () => {
  const { box } = await page;
  for (const gh of brief ? ["account"] : ["account", "missing"]) {
    pastPage(316, { past: pastOffer(extra), brief, gh });
    await open(`/sent-${gh}-${name}`, 316);
    const button = story(box());
    assert.equal(button.textContent, name);
    assert.equal(button.getAttribute("aria-describedby"), "pr-usage pr-sent");
    const nodes = find(box());
    assert.equal(nodes.find((node) => node.id === "pr-usage")?.textContent, "Uses your Claude subscription · about 1 min");
    assert.equal(nodes.find((node) => node.id === "pr-sent")?.textContent, gh === "account" ? SENT : SENT_COMMIT);
  }
});

test("gh is asked after the panel drew, its answer says so before the press, and the focused button is kept through the redraw", async () => {
  const { box } = await page;
  pastPage(312, { past: pastOffer(), gh: "installed" });
  const { openMap, openPrPanel } = await page;
  calls.length = 0;
  openMap("/p3");
  await later();
  openPrPanel("/p3", 312, undefined, SHA);
  await later();
  assert.deepEqual(asked("past_story_gh"), [{ project: "/p3" }]);
  assert.equal(box().querySelector(".pr-story-note").textContent, "From the commit and diff only: gh isn't signed in");
  const before = story(box());
  for (const run of heard["map-landed"] ?? []) run({ payload: "/p3" });
  await later();
  assert.equal(story(box()), before, "the same button node, so the focus stays");
});

test("when gh cannot be asked the button stays usable and claims nothing about gh", async () => {
  const { box } = await page;
  pastPage(313, { past: pastOffer(), ghFails: true });
  await open("/p4", 313);
  assert.equal(story(box()).getAttribute("aria-disabled"), null);
  assert.equal(box().querySelector(".pr-story-note"), null);
});

// The cost line is Explain my map's (`buildUsage`): subscription share, API estimate or the plain login.
for (const [name, estimate, want, share] of [
  ["a subscription", { text: "1–3% of the 5-hour window", measured: "2026-12-01" }, "Uses your Claude subscription · about 2 min", true],
  ["an API key", { text: "$0.19–$0.34", measured: null, api: true }, "about $0.19–$0.34 · about 2 min", false],
  ["a plain login", { text: "", measured: null }, "Uses your Claude Code login · about 2 min", false],
]) test(`the story button's cost line, ${name}`, async () => {
  const { box } = await page;
  pastPage(314, { past: pastOffer({ estimate, median_ms: 120000 }) });
  await open("/p5", 314);
  const line = box().querySelector(".pr-story-cost");
  assert.equal(line.textContent, want);
  assert.equal(line.getAttribute("tabindex") === "0", share, "a share is reachable by focus for its hover");
});

test("a story from the commit only says so under its title, and offers Write it again once gh has an account", async () => {
  const { box } = await page;
  pastPage(315, { past: pastOffer({ state: "stored", rewrite_with_gh: true }), brief: { ...stored({}, { partial_facts: { commit_only: "no_account" } }), partial: false } });
  await open("/p6", 315);
  assert.equal(box().querySelector(".pr-source").textContent, "Written from the commit and diff only, without the PR's description or linked issue");
  const again = story(box());
  assert.equal(again.textContent, "Write it again with the PR's description");
  again.click();
  await later();
  assert.deepEqual(asked("write_past_story"), [{ project: "/p6", number: 315, landed: SHA, writer: "claude" }]);
});
