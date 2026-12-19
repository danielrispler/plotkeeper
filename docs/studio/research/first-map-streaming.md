# First map: streaming writers, the spike (#1274)

Spec #1268, "Per-part words (Q6), after a spike", asks whether First map's writers can stream their parts without losing the cache, cost or quality. It sets four go criteria. This note answers them from 8 measured builds, run on 19 December 2026 on Daniel's Claude login, Opus 5.5 (`claude-opus-5-5`), Claude Code 2.1.352. Daniel approved the estimate and a $20 cap first (#1274, comment 7874416079). Measured: **$12.32 at API price** for the 8 builds. The two Codex judge pools ran on Daniel's Codex login and are not in that figure.

Measured figures and projections are kept apart: everything up to "Reading the figures" is measured, and each figure names the file it comes from. The raw files are on Daniel's machine, in `local-evidence/2026-12-19-first-map-streaming-spike/`. `python3 -I harness/score.py` prints every build figure below, and `harness/judge.py score <repo>` prints the judge figures. No scored run and no credential file was opened.

## Verdict

| Go criterion | Result | Measured |
|---|---|---|
| 1. Parts land early | **met** | In every streamed group with 2 or more parts, every part landed before its writer ended: 40 of 40 parts, 0.7 to 7.4 s early. |
| 2. Cache reuse holds | **met** | Every reviewer and redraft of the streamed builds read its group's facts from the cache: 18 of 18 by the run fingerprint (json builds: 10 of 10). |
| 3. Cost holds (streamed ≤ 1.10 × its paired json build) | **not met** | +4.0% and +17.2% on chery, −5.5% and +37.1% on observability-sdk. Both misses come from redraft rounds; the writers' own cost was −3.6% to +1.6%. |
| 4. Quality holds | **not met on chery** | Reviewer flags: chery 3 streamed against 0 json (the limit is 1 more); observability-sdk 1 against 0 (met). Judge: no worse on either repository by the rule fixed beforehand (chery 11.5 against 12.0 correct of 15; observability-sdk 1.0 against 1.0 of 5). |
| Time to first words (target < 5 s, not a gate) | **missed** | 9.1 to 12.4 s after the first writer started, against 12.9 to 20.4 s for json. Counted from Draft the map, 10.3 to 41.1 s. |

**Recommendation: no-go.** Criteria 3 and 4 fail as written. Each failure comes from reviewer flags and their redrafts, which may be run-to-run spread and not streaming (see "Reading the figures"). Even so, streaming moves each group's words only 1 to 7 s earlier, since the writer writes its answer's JSON only at the very end of its run. The under-5 s target stays out of reach.

## Method

- **The prototype**, on the unmerged branch `issue-1274-studio-map-spike-streaming` (3becc4afa), is switched by `PLOTKEEPER_SPIKE_STREAM=1` in the server's environment:
  - First map's writer runs (group writers, redrafts, the zone writer: a `first-map` run whose prompt starts "You write the ") run `--output-format stream-json --verbose --include-partial-messages`. Reviewers keep `json` (`server/src/runner.rs`, `spike_stream`).
  - A server thread reads each running writer's `stdout` every 200 ms. It takes the last message's text deltas, and every entry of the answer's `parts` (or `zones`) object that has closed. It lands those in the draft through `read_writing`'s limits, and tells the page (`map-landed`), as the spec describes (`server/src/map_draft.rs`, `land_streamed`, `closed_objects`).
  - The run's end and its fingerprint read the stream's last `result` line (`output_json`).
  - The draft keeps two new fields per group: `landed`, the Unix ms at which each part landed, and `wrote_at`, when the server read the writer's end. A json build lands every part at `wrote_at`.
- **The drive** is #1243's (`local-evidence/2026-12-17-first-map-cost-trial/product/`), with these changes:
  - The release build of the spike branch, its own data folder, and #1243's skeletons (chery 124ebdb, 15 parts in 4 groups; observability-sdk 7894bdf, 5 parts in 1 group; no zones).
  - The draft is started through `map_draft_start`, and the build stops at Finish unlocked: no Save, no laws.
  - The `claude` wrapper passes output on as it comes (`tee`). #1243's wrapper printed it only at the end.
  - `CLI_DIR=$HOME/.claude`, so the run fingerprint reads each run's transcript.
- **Order:** chery json r1, stream r1, json r2, stream r2, then observability-sdk in the same order (`run-spike-builds.sh`). There was a 400 s gap before each build, so each started with a cold 5-minute cache. The script stopped itself before any build whose reserve would pass the $20 cap.
- **Free rehearsal:** before any paid build, a stand-in `claude` (`harness/fake/claude`) ran both arms through the same drive. It found two bugs: the drive's own variable clash, and a result line matched by text.
- **Judge:** #1243's map-text method (`judge/s3judge.py`, its text pool), on the purposes alone:
  - one blind Codex pool per repository, holding every build's shown purposes at Finish unlocked, unmarked and shuffled;
  - #1243's prompt and schema;
  - two passes, and a third on the items where they split;
  - Codex CLI 0.179.0 at its default model, effort high, read-only, in #1243's judging copy of each repository (no `system-map.json`).

  The rule was fixed before any answer was read: the streamed text is no worse when its arm's mean count of `correct` purposes is at least the json arm's minus 1, #1243's gate 4 tolerance. The strict comparison is given beside it.

## Measured, per build

Times are seconds from `map_draft_start` (`draft start ms` in `times.txt`), except "from writer", which counts from the first writer's start in `background-runs.jsonl`. That start is computed from `at` and `duration_ms`, so it is within 1 s.

| Build | Cost | Runs | Flags (writer groups) | First words | From writer | Finish unlocked |
|---|---|---|---|---|---|---|
| chery json r1 | $2.738 | 4 writers, 4 reviewers | 0 | 31.2 | 15.4 | 76.0 |
| chery stream r1 | $2.848 | 4 writers, 5 reviewers, 1 redraft | 1 | 41.1 | 12.2 | 85.2 |
| chery json r2 | $2.712 | 4 writers, 4 reviewers | 0 | 13.8 | 12.9 | 49.1 |
| chery stream r2 | $3.177 | 4 writers, 6 reviewers, 2 redrafts | 2 | 10.3 | 9.1 | 78.4 |
| observability-sdk json r1 | $0.186 | 1 writer, 1 reviewer | 0 | 19.4 | 19.5 | 34.7 |
| observability-sdk stream r1 | $0.176 | 1 writer, 1 reviewer | 0 | 12.7 | 12.2 | 35.4 |
| observability-sdk json r2 | $0.205 | 1 writer, 1 reviewer | 0 | 20.1 | 20.4 | 39.8 |
| observability-sdk stream r2 | $0.281 | 1 writer, 2 reviewers, 1 redraft | 1 | 11.7 | 12.4 | 57.3 |

Both r1 builds of chery waited 16 to 29 s between Draft the map and their writers' start; the other builds started their writers within about 1 s. The cause was not looked into. "From writer" leaves that wait out.

### Parts landed against their writer's end

The seconds each part landed before its writer ended (`wrote_at` − `landed`), from the draft file:

| Build | Groups (parts: seconds early) |
|---|---|
| chery stream r1 | 2: 1.6, 3.7 · 5: 1.4, 3.7, 4.6, 4.6, 4.6 · 4: 1.3, 2.5, 3.6, 3.6 · 4: 1.3, 3.1, 4.0, 4.0 · redraft 1: 1.3 |
| chery stream r2 | 2: 1.0, 2.8 · 5: 1.8, 3.9, 5.1, 5.1, 5.1 · 4: 1.4, 2.4, 4.1, 4.1 · 4: 1.1, 2.6, 2.6, 2.6 · redrafts 1: 1.9 and 1: 0.0 |
| observability-sdk stream r1 | 5: 1.8, 3.7, 5.0, 6.1, 7.4 |
| observability-sdk stream r2 | 5: 0.7, 2.1, 3.2, 4.7, 5.9 · redraft 1: 1.5 |
| every json build | every part at 0.0: it lands when its writer ends |

Several parts often share one time, as in 4.6, 4.6, 4.6. They closed within one 200 ms read.

### Cache reads, by the run fingerprint

`facts_cache_hit` in each run's `fingerprint.transcript` in `background-runs.jsonl` is #1243's gate 8 test: the first request read more than half the facts from the cache. A run's role comes from matching its cost to the wrapper's copy of its result and reading the prompt.

| Build | Reviewers and redrafts reading the facts from the cache | Writers' cache writes |
|---|---|---|
| chery json r1, r2 | 4/4, 4/4 | 91.7k–104.6k tokens each |
| chery stream r1, r2 | 6/6 (5 reviewers, 1 redraft), 8/8 (6 reviewers, 2 redrafts) | 91.7k–106.9k |
| observability-sdk json r1, r2 | 1/1, 1/1 | 16.8k |
| observability-sdk stream r1, r2 | 1/1, 3/3 (2 reviewers, 1 redraft) | 16.8k |

No group fell back (`fallback: false` on all 48 runs). The streamed writers' requests wrote the same cache prefix that the reviewers read, so the changed thinking display did not break the cache. #1243 kept `json` because it might.

### Cost, paired

| Pair | json | stream | Change | Writers alone: json → stream |
|---|---|---|---|---|
| chery r1 | $2.738 | $2.848 | +4.0% | $2.248 → $2.284 (+1.6%) |
| chery r2 | $2.712 | $3.177 | **+17.2%** | $2.239 → $2.212 (−1.2%) |
| observability-sdk r1 | $0.186 | $0.176 | −5.5% | $0.131 → $0.127 (−2.5%) |
| observability-sdk r2 | $0.205 | $0.281 | **+37.1%** | $0.131 → $0.127 (−3.6%) |

The rest of each streamed build's extra cost is the redrafts and their reviewers: chery r2 $0.185 redrafts and $0.308 more reviewing, and observability-sdk r2 $0.036 and $0.045.

### Reviewer flags

All flags were `overreach`, on the writer groups' first review, from the draft's `verdicts`:
- chery stream r1: `build-setup`;
- chery stream r2: `plan-pipeline` and `build-setup`;
- observability-sdk stream r2: `fastify-plugin`.

The json builds had none. Each redraft's reviewer supported its new text. Per repository: chery 3 streamed against 0 json, observability-sdk 1 against 0.

### Judge, blind, on the purposes

| Build | correct | overgeneralized |
|---|---|---|
| chery json r1 | 13 of 15 | 2 |
| chery json r2 | 11 of 15 | 4 |
| chery stream r1 | 11 of 15 | 4 |
| chery stream r2 | 12 of 15 | 3 |
| observability-sdk, each of the 4 builds | 1 of 5 | 4 |

- **chery:** the two passes agreed on 54 of 60 purposes, and the third pass settled the other 6. The json mean is 12.0, the streamed mean 11.5. That is no worse by the rule (≥ 11.0), but lower on the strict comparison.
- **observability-sdk:** the passes agreed on 20 of 20. Both means are 1.0, so it is no worse either way.

The pools and frozen labels are in `judge-chery/` and `judge-obs/`.

## Reading the figures (not measured)

- **The cost and quality misses may be spread, not streaming.** Writers cost the same in both arms, within ±4%. Every extra dollar came from reviewer flags and the redrafts they start. Two observations point that way, though neither is verified:
  - #1243's post-merge check flagged 1 to 3 parts in each of three json builds of the same chery skeleton (3, 1 and 2 redrafts; `runs/s3/post/`), and 1 in one of its two observability-sdk builds. This spike's 0 json flags may be the low end of that spread.
  - The flagged parts are ordinary overreaches. The reviewer saw the final text, as `wrote` replaces the landed text with the whole answer.

  On the other hand, all 4 flags fell in the streamed arm. If each flag were equally likely in either arm, that would happen about 1 time in 16. Separating the two would take more pairs.
- **The payoff is small.** The writer writes its answer's JSON after all its reading, as its final message, so streaming moves each part forward by only the seconds that message takes, 1 to 7 s.
  - First words came 9 to 12 s after the first writer started, against 13 to 20 s for json: about 3 to 8 s sooner.
  - The under-5 s target would need the writer to answer part by part as it reads, a prompt change this spike did not try.
  - #1267, which owns speed, gets this figure.

## Raw files

`local-evidence/2026-12-19-first-map-streaming-spike/` (index row in `local-evidence/README.md`):
- `builds/run-<repo>-<arm>-r<n>/` holds the draft file, `background-runs.jsonl`, every `claude -p` result with its arguments and facts, `times.txt`, the screenshots and the server log;
- `builds.log` holds the script's per-build cost log;
- `score.json`;
- `judge-chery/` and `judge-obs/`;
- `harness/`.
