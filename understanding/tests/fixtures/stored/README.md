# Frozen stored-file samples

Never edit a sample in this folder once it has landed. Each one is a file as some build of Studio wrote it, and a test
checks that today's code still loads it, so a change that can no longer read an older file fails
`cargo nextest` before any review. They are hand-made, never copied from a real data folder.

- `full/` holds the seven files `CardStore::open` reads, written as today's types write them, every field set.
- `minimal/` holds the same seven with only the fields that are required today.

A sample that fails is fixed in the reading code (a `#[serde(default)]`, an `Option`, a tolerant enum), never by
rewriting the sample. The saved state has a format of its own, `FORMAT` in `core/src/saved.rs`, and a start refuses another one and
keeps it as a backup (#1522). So a change that bumps `FORMAT` adds, in the same PR, a sample of the new format (`state-v20/`) and
the code that reads a session of the format before, which its sample's test then calls: no format's sessions become unreadable.

When a stored type changes (a field added, renamed or made required), add a new folder here (for example
`full-2/` and `minimal-2/`) with samples written in the new shape, add a test for it beside the existing ones, and keep the
old folders: every format the app ever wrote stays covered. The card store's, the risk notes' and the rounds' samples (`full*/`,
`minimal*/`) are loaded in `understanding/tests/stored_fixtures.rs`; the PR brief's (`pr-brief-v*/`) in
`understanding/tests/pr_brief.rs`.

`full-2/` and `minimal-2/` each hold one file, `risk-notes.json`, the store of the risk notes (#298), which `RiskNotes::open`
reads on its own beside the card store: the full one with two sessions and two levels, the minimal one with one note and only
its required fields. They also freeze the hash that keys a note (the command, a NUL and its folder, hashed with FNV-1a).

`full-3/` and `minimal-3/` each hold one file, `decisions.json`, as written once a plan answered on the card keeps how (#892): its
`mode` (`auto` or `review`) when approved, its `message` when sent back. The full one, as today's types write it, with every field
set, `null` included; the minimal one with only the required fields and the one new field each decision has. The store reads the
other files as missing. The older samples, with neither field, read with none.

`full-4/` holds one file, `rounds.json`, the store of each planning or triage turn's round (spec #967): five rounds of one
session with every field set, one per status but `extracting` (answered from the form, with each kind of pick and the copied
reply; closed, with a question answered in the terminal, a dropped option and the raw prompt; failed, with its reason;
answered by the terminal's rules; open). The store reads the other files as missing; the older samples, with no
`rounds.json`, read with no rounds.

`full-5/` holds one file, `rounds.json`, as written once a round keeps the form's answers that made its copied reply
(`copied_form`, its picks and note) and an answer keeps the round's note (#976): two rounds of one session, one answered from
the form with its note, one open with a copied reply. The store reads the other files as missing; `full-4/`, with neither
field, reads with none.

`full-6/` holds one file, `rounds.json`, as written once a question keeps the option its recommendation names (`recommended`,
counting from 0, `null` when it names none), which the reply writes by that option's name (spec #967's final review): one
answered round with a question whose recommendation names its second option and one whose recommendation names none. The
store reads the other files as missing; `full-4/` and `full-5/`, with no `recommended`, read with none.

`full-7/` holds one file, `rounds.json`, as written once a wake-up's turn joins the open round and a round keeps the writer's own
words (spec #998): a closed round with `joined` set, and the open round that joined it, whose carried question keeps its place and
whose new question has `added`; each question with its `title`, `kind`, `dilemma`, `example` and `why`, each option with its
`outcome`. The store reads the other files as missing; `full-4/` to `full-6/`, with none of these fields, read with none.

`full-8/` holds one file, `part-lines.json`, the store of each session's behaviour lines (spec #1019, ticket #1024): two sessions,
one with two parts, each line with the last turn it covers. The store reads the other files as missing; the older samples, with no
`part-lines.json`, read with no lines.

`full-9/` holds one file, `rounds.json`, as written once a question keeps the part of the reply it builds on (`context`, ticket #1054): an
open round whose first question quotes a context and has no recommendation, and whose second has an empty one. The store reads the other
files as missing; `full-4/` to `full-7/`, with no `context`, read with an empty one.

`full-10/` holds one file, `summaries.json`, as written once a turn summary keeps the turn card's lists and reply prompts (spec
#1062, ticket #1067): one summary with `next`, `did` (a claim read as "Agent says:") and `prompts`, an `agent` one with its quote
and a `suggested` one with none, and one of a turn that asks nothing, with empty lists. The store reads the other files as missing;
the older samples, with none of these fields, read with `None`.

`full-11/` holds one file, `ruled-out.json`, the store of each session's ruled-out notes (spec #1134, ticket #1135): a session with an Agent
said note that was dismissed, a You picked note that replaced another, with its raw reply, and a You agreed note; a session of another
project with a You said and a You sent back note; and a session with only its project. The store reads the other files as missing; the
older samples, with no `ruled-out.json`, read with no notes.

`full-12/` holds one file, `summaries.json`, as written once a summary's request keeps the questions answered in its turn (`answers`, spec
#1428, ticket #1431): one summary whose request has two, one answered with an option and one in the developer's own words. The store reads
the other files as missing; the older samples, with no `answers`, read with none.

`full-13/` holds one file, `summaries.json`, as written once a summary is kept without the diff it was written from (#1546): one summary
with every field set and no `hunk`. The store reads the other files as missing; the older samples, with a `hunk`, read without it and
lose it at the file's next write.

`full-14/` holds one file, `live-facts.json`, as written once the turns Daniel has seen are kept by when the last of them started
(`seen_at`, #1528), beside their count, which an older build reads: a session with 35 turns seen, one with none, which has no time, and
one with two. The store reads the other files as missing; the older samples, with no `seen_at`, read with none and keep their count,
which `Session::restore` turns into that time.

`full-15/` holds one file, `summaries.json`, as written once a summary keeps what the secret check removed from its request before it
was sent (`removed`: how many of each kind, never a value; left out when empty): one summary with every field set. The store reads the
other files as missing; the older samples, with no `removed`, read with none. `understanding/tests/stored_fixtures.rs` loads it.

`pr-brief-v4/` holds a stored PR brief and a stored part catch-up as written once chapters carry a gist (#397): `gist` and its
`gist_flags` on a Core chapter, an empty gist on a chapter of no Core part. `understanding/tests/pr_brief.rs` loads them beside
`pr-brief-v3/`, whose replies and stored briefs have no gist and still read.

`pr-brief-v5/` holds a stored PR brief as written once a bug fix's brief carries Guard with a law's offer (#401): `guard` with the parts
the PR touched. `understanding/tests/pr_brief.rs` loads it; the older samples, with no `guard`, read with none.

`pr-brief-v6/` holds `pr-brief-records.jsonl`, the PR brief records `BriefStore::records` reads, as written once each call's usage
carries the tokens read from and written to the cache (#450): the first record from before, its calls with no
`cache_read_tokens` or `cache_write_tokens`, which read as 0; the second with both on each call. `understanding/tests/pr_brief.rs`
loads it.

`pr-brief-v7/` holds a stored PR brief as written once a brief stores what it was written without (#488, spec #477's "Partial
facts"): `partial_facts` with a cut diff's cut and partial files and its bytes sent and cut, the claim check's error and the
extensions no extractor reads. `understanding/tests/pr_brief.rs` loads it; the older samples, with no `partial_facts`, read with
nothing missing.

`pr-brief-v8/` holds a stored PR brief as written once code sorts Also touched by kind (#489, spec #477): `also_groups` with a No part,
a Tests, an Ignored and an Other group, a file with its part, an ignored one and a tagged test with its law, and no model `also` lines.
`understanding/tests/pr_brief.rs` loads it; the older samples, with `also` lines or none, read with no groups.

`pr-brief-v9/` holds a stored PR brief as written once a brief stores the import sites behind each link its PR adds (#499, spec #477
"Link evidence"): `link_evidence` with an import link whose sites sit on three lines of two files, and a cargo link whose one site has no
line. `understanding/tests/pr_brief.rs` loads it; the older samples, with no `link_evidence`, read with none.

`pr-brief-v10/` holds a stored PR brief as written once a brief stores the map check's problems at its PR's head (#641, spec #634 "The
head's map check"): `map_problems` with two problems. `understanding/tests/pr_brief.rs` loads it; the older samples, with no
`map_problems`, read with none.

`pr-brief-v11/` holds a short brief (#644, spec #634 "Short brief"), made by code for a PR that changes the map but fogs nothing:
`short` set, one chapter of one step, "The map in this PR", whose body counts the Map diff and which lights the parts its marks are on,
no model, and the head's `map_problems`.
`understanding/tests/pr_brief.rs` loads it; the older samples, with no `short`, read as written by the writer.

`pr-brief-v12/` holds a brief with `loosenings` (#1144). Each entry keeps the map check's problem line and the owning Ratify
items by kind and id. A map-level loosening has an empty list of owners. Older samples load with no loosenings.

`map-drift-v1/` holds `map-drift.json`, a project's drift file (`map-drift/<project>.json`) as written once it keeps flags and a pass
keeps its paths (spec #1180), every field set: a pass with an edit's mark and one with a path not yet landed, a flag with the text a
check supported after it, a support given before a first flag, and the receipts of two merged PRs, one whose reviewed head was applied
and one saved before its verdicts were. `server/tests/map_free_check.rs` loads it; the older marks-only file, which that suite writes
by hand, reads with no flags.

`map-drift-v2/` adds First map’s `not_verified` marks for a shortened purpose and a reviewer flag (#1279).
`server/tests/map_free_check.rs` loads both versions.

`background-runs-v2/` holds `background-runs.jsonl` with one First map writer’s record (spec #1243, ticket #1246).
It has `fallback` set to false and a `fingerprint` with the CLI result and transcript measurements.
`server/tests/runner.rs` loads its cost beside older lines that lack both fields. `server/tests/map_draft.rs` compares
the fingerprints from a draft’s group runs with the stored one.

`pr-brief-v13/` holds a past PR story written without a signed-in account and its `past` record (#1415).
`understanding/tests/pr_brief.rs` loads both, and reads an unmarked record as `full`.

`map-state-v1/map-state.json` holds one project’s chapter reads by PR number and by landed commit (#1415).
`server/src/pr_briefs/tests.rs` reads it through the map state loader.

`map-state-v2/map-state.json` holds one project’s layout as written once a resized plate keeps its height (`heights`, spec #1498, ticket
#1504): one plate with a width and a height, and one with only the width an earlier build saved. `server/src/map/tests.rs` reads it through
the map state loader; `map-state-v1/`, with no `heights`, reads with none.

`state-v19/` holds `studio-state.json`, the saved state as `Studio::save` writes it at format 19 (spec #1521, ticket #1522), its header
line first. It is the replay of a made-up log: a Claude Code session with two turns, a worker, a failed and a passed check, an answered
question, an accepted plan, a command auto mode blocked and an open permission; one in a task's worktree that triages, asks a round and
was cleared; a Codex session waiting on its question; an agy session; and an ended one, hidden. `understanding/tests/stored_fixtures.rs`
loads it.

`state-v19-2/` holds `studio-state.json`, the saved state at format 19 as written once a command can end with no exit code known
(`code_unknown`, #1670): one Codex session whose turn ran a failed, a passed and such a check. `FORMAT` stayed 19, as every state saved
before still reads; an older build can't read a state that holds the new outcome, and keeps it as a backup (#1522).
`understanding/tests/stored_fixtures.rs` loads it.

`state-v19-3/` holds `studio-state.json`, the saved state at format 19 as written once a turn keeps the error it ended on (`error`) and a
transcript whether its agent waits for the usage limit to reset (`limit_wait`, and `limit_wait_over`, when a hook event last ended such a
wait; #1672): two Claude Code sessions, one at your turn after an API error, one that waits. `FORMAT` stayed 19: the older samples, with
none of the three, read with none. `understanding/tests/stored_fixtures.rs` loads it.

`state-v19-5/` holds `studio-state.json`, the saved state at format 19 as written once a turn's file says that its contents are not kept
(`not_kept`, left out when false): one Claude Code session whose turn changed such a file, a binary one and an ordinary one. `FORMAT`
stayed 19: a file's row written before (in `full/`'s summary) reads with false. `understanding/tests/stored_fixtures.rs` loads it.

`state-v19-6/` holds `studio-state.json`, the saved state at format 19 as written once an agy conversation keeps the one it works for
(`root`, left out when it has none, #1786): one agy session with a worker, whose id names its session in `rows`, and a worker whose root
was not seen yet, a session of its own. `FORMAT` stayed 19: the older samples' agy sessions, with no `root`, work for none.
`understanding/tests/stored_fixtures.rs` loads it.

`state-v19-7/` holds `studio-state.json`, the saved state at format 19 as written once a call's row keeps every file a patch names (the
first in `file`, the others in `more_files`, left out when there are none, #1784): one Codex session whose turn read a file by a command
and patched three, one of them moved. `FORMAT` stayed 19: the older samples' rows, with no `more_files`, are on their one file.
`understanding/tests/stored_fixtures.rs` loads it.

`state-v19-8/` holds `studio-state.json`, the saved state at format 19 as written once a Codex session keeps its subagents (#1785): the calls
that started one and name only its task (`spawns`), and on a subagent its own session file and turn (`file`, `file_turn`). One Codex session
that started two, of which one is known. `FORMAT` stayed 19: the older samples read with none, and an older build passes over the fields.
`understanding/tests/stored_fixtures.rs` loads it.

`state-v19-9/` holds `studio-state.json`, the saved state at format 19 as written once a subagent keeps when the turn of its own that it is
in began (`file_turn_at`, #1785): `state-v19-8/`'s session, whose known subagent is in its second turn. `FORMAT` stayed 19: in the older
samples, with no such time, no end counts as one of an earlier turn. `understanding/tests/stored_fixtures.rs` loads it.

`pr-brief-v14/` holds a stored PR brief and a stored part catch-up as written once each keeps what the secret check removed from its
requests (`removed`, left out when empty). `understanding/tests/pr_brief.rs` loads both; the older samples read with none.

`session-v1/` holds two files of `sessions/` at version 1, each a session that left memory (#1529): `sample.session`, a Claude Code
session of two turns with a `/clear` between them, a worker, an answered question, a name of its own and the first turn's file list; and
`agy.session`, an agy session with the conversation state its adapter keeps. `server/tests/session_files.rs` loads them.

`session-v1-2/` holds one file of `sessions/`, also at version 1, `agy-worker.session`: an agy session as written once it keeps its
subagents' conversations beside its own (`subagent_conversations`, left out when it has none, #1786). `session-v1/`, without the field, reads
with none. `server/tests/session_files.rs` loads it.

`state-v19-4/` holds `studio-state.json`, the saved state at format 19 as written once a session keeps that its first event was a resume
or a fork (`resumed`, #1537): one Claude Code session resumed a minute before its first prompt. `FORMAT` stayed 19: the older samples,
with no `resumed`, read as not resumed, and an older build passes over the field. `understanding/tests/stored_fixtures.rs` loads it.

`deletion-v1/` holds one file of `deleting/` at version 1, a deletion for good that is not finished (#1540): `sample.1796180400000`, whose
first line has the session's two ids, its worker, the step the deletion came to (`logged`), its project and two repositories, one whose git
refs were looked up; then, gzipped, a list of the session's copies, here the one of `session-v1/`. `server/tests/erase.rs` loads it.

`deletion-v1-2/` holds one that waits for its git refs alone (#1541), also at version 1: its step is `data`, its project is empty, its
one repository has the two refs of a turn, and the list of copies is empty. The build before #1541 reads it too, with the same
fields. `server/tests/erase.rs` loads it.

`law-draft-v1/` holds `law-draft.json`, a project's Law draft (`law-drafts/<project>.json`) as written once each fill and law keeps the map it was
drafted on (`map`, and `drafted` on a law; spec #1713): a fill of the team's map and a failed one of the Personal map, a law of each and one
with no map, and a Keep whose pull request did not open. `server/tests/law_draft.rs` loads it; an older build's file, which that suite makes by
taking the two fields away, reads with none.

`map-update-v1/` holds `update.json`, an unfinished Update map run (`first-map/<project>.update.json`) as written once it keeps the map it began
on (`map` in `update`, spec #1713): a check, a rewrite and a new part's text, both waiting to be kept. `server/tests/map_draft.rs` loads it, and
an older build's, with no `map`.

`map-shown-v1/` holds `shown.json`, what is kept about a project's two maps (`first-map/<project>.shown.json`, spec #1713), every field set:
the one that shows, that it moved, the answers, a sharing under way, what the agent's copy is compared with, and the hidden map Start over left at the root.
`server/tests/personal_map.rs` loads it.

`versions-v1/` holds `claude-versions.txt` and `agy-versions.txt`, the versions of the two agents as every build up to 0.14.0 keeps them
beside the event log: a line `<Unix ms> <version>` for each when first seen. `versions-v2/` holds the same two, in the same shape, with
`codex-versions.txt` and `codex-unknown-lines.txt` (`<Unix ms> <version> <count>`, `-` for a version not known) as written once Codex's
session file is counted (#1787); a build from before them never opens them. `understanding/tests/stored_fixtures.rs` loads both.
