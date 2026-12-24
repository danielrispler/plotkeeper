# Run cost: dollars per percent of a plan's windows

The calibration trial of spec #1056 (ticket #1058), run on 2 December 2026 on Daniel's account. Question: how many API-price dollars (the CLI's `total_cost_usd`) make one percent of a Claude plan's 5-hour window and of its week? Run cost's estimates and actual figures rest on this factor (#1056, "The calibration trial comes first").

Every claim is marked **verified** (with the command output or file that settled it) or **unverified**. No credential or token file was read. The raw run (every `claude -p` result, the `/usage` and `/status` outputs, the script and its log) is in `local-evidence/2026-12-02-run-cost-trial/` on Daniel's machine.

## Result

| | Factor | Plan | How settled |
|---|---|---|---|
| 5-hour window | **$0.41 per percent** (range $0.36–0.50) | Max | measured: $2.49 over 6 points |
| Week | **about $2.9 per percent** (at least $2.5) | Max | lower bound measured; value derived, see "The week" |

From the published ratios (#1056, "The plan"): Pro's percent is a fifth of Max's dollars ($0.08 per 5-hour percent, about $0.58 per weekly percent); Ultra has no 5-hour window, and its weekly percent is twice Max's dollars (about $5.8).

Measured on: Max (Daniel's answer; `/usage` does not name the plan, see fact 2), Claude Code 2.1.331, every run on `claude-sonnet-5-5`, the CLI's default model (verified: each result's `modelUsage` names only that model, and the stream's `init` line says `"model":"claude-sonnet-5-5"`).

## Method

`run-cost-trial.sh` (in the evidence folder), with every other Claude session idle, this one included:

1. Clones of chery-platform at `124ebdb` and observability-sdk at `7894bdf`, made from Daniel's checkouts into the scratchpad.
2. `/usage` and `/status` sent through `claude -p`, twice back to back, at 10:25:03Z and 10:25:11Z.
3. Five First map drafts, with the 2026-11-27 trial's prompts, skeletons and runner flags (`local-evidence/2026-11-27-onboarding-grilling/trial/`, `scripts/run.sh`): chery three times (4 writers in parallel, then the reviewer), observability-sdk twice (1 writer, then the reviewer). 10:25:19Z to 10:36:18Z.
4. `/usage` right after (10:36:18Z) and 3 minutes later (10:39:26Z).

Every run used the runner's flags minus the sandbox settings: `--restricted --safe-mode --strict-mcp-config --permission-mode dontAsk --permission-prompts none --tools Read,Glob,Grep`, API key variables removed, `PLOTKEEPER_INTERNAL=1`, on the CLI login.

## The runs

All 19 runs ended `success` (verified, each result's `subtype`).

| Draft | Parts | Runs (session ids) | Cost | Per part |
|---|---|---|---|---|
| chery 1 | 15 | writers `ee8d24c1` $0.148, `12ca069c` $0.146, `c1c969ed` $0.074, `45b29a8a` $0.122; reviewer `58a2852b` $0.392 | $0.883 | $0.059 |
| chery 2 | 15 | writers `3e8d403b` $0.106, `1132a07b` $0.084, `43bdce90` $0.044, `03b20141` $0.053; reviewer `d48c2ba0` $0.343 | $0.630 | $0.042 |
| chery 3 | 15 | writers `e812caac` $0.103, `2c0f3eae` $0.079, `0b8f5c3c` $0.050, `bd18ebce` $0.084; reviewer `8cffa07d` $0.322 | $0.639 | $0.043 |
| observability-sdk 1 | 5 | writer `cc489dbe` $0.091; reviewer `c506da08` $0.123 | $0.214 | $0.043 |
| observability-sdk 2 | 5 | writer `ff26cc77` $0.068; reviewer `44f8f3b0` $0.055 | $0.123 | $0.025 |
| **Total** | | 19 runs | **$2.489** | |

On Sonnet a chery draft cost $0.63–0.88, against $2.17 on Opus in the 2026-11-27 trial (its `README.md`, Results).

## The 5-hour window

`/usage`'s `session` row (verified, the stream's `usage_report.rate_limits.limits[]`):

| Read | Time | `session` | `weekly_all` |
|---|---|---|---|
| before-1 | 10:25:03Z | 24 | 64 |
| before-2 | 10:25:11Z | 24 | 64 |
| after-1 | 10:36:18Z | 29 | 64 |
| after-2 | 10:39:26Z | 30 | 64 |

The share rose 6 points, 24 to 30, of which 1 point arrived in the 3 minutes after the last run, when nothing ran. That reads as the meter lagging the runs, so after-2 is the end reading: $2.489 / 6 = **$0.41 per percent**.

Uncertainty: the percentages are whole numbers, so the true rise is between 5 and 7 points, which puts the factor between $0.36 and $0.50. A session Daniel could not keep idle (another device, claude.ai) would add points the runs did not spend, so the factor leans low. One trial, one model.

## The week

`weekly_all` stayed at 64 through the trial, so the runs' $2.49 moved the week by less than one point: the weekly factor is **at least $2.5 per percent** (verified, table above). A value needs a batch about ten times larger.

Until a larger trial runs, the value is derived from the ratio of the two windows in the old status-line snapshots (`local-evidence/2026-12-02-first-map-depth/reports/research-cost.md`, section 4): about $8 per weekly percent against $1.0–1.3 per 5-hour percent, a ratio of 6 to 8. Seven times $0.41 gives **about $2.9 per weekly percent**, inside the measured bound (unverified as a measurement; low–medium confidence).

## What the factor depends on

The old snapshots, mostly on Opus 5.5, gave $1.0–1.3 per 5-hour percent; this trial, all on Sonnet 5.5, gives $0.41. If both are right, a plan's percent is not a fixed number of API-price dollars across models: Opus's dollars buy more of the window than Sonnet's (unverified; the snapshot method smears cost across windows and assumed Max). Background runs run on the CLI's default model unless `backgroundRuns.model` says otherwise, and the run record's `model` field (#1056, "The run record") keeps which one ran. The factor here is Sonnet's.

## The three open facts

### 1. `claude -p "/usage"` spends no model tokens (verified)

Each of the eight `/usage` reads ran as a local command: the result has `"local_command":"usage"`, `"num_turns":0`, `"duration_api_ms":0`, `"total_cost_usd":0` and zero input and output tokens, and the assistant line's message has `"model":"<synthetic>"` (`usage/before-1-usage.json`, `usage/*-usage.stream.jsonl`). Each took 3–4 s.

`/usage` gives its figures on a `-p` run only with `--output-format stream-json --verbose`: the assistant line carries `usage_report` (shape below). With `--output-format json` the result holds only the text ("Current session: 24% used · resets Dec 2 at 2:10pm …"), with no `usage_report`.

So the spec's fallback (status line only) is not needed.

### 2. Neither `/usage` nor `/status` names the plan (verified)

`/usage`'s text says only "You are currently using your subscription to power your Claude Code usage", and `usage_report` has no plan field: its keys are `session` (this run's own totals) and `rate_limits` (`limits[]` and `extra_usage`). `/status` on a `-p` run answers "/status isn't available in this environment." (`usage/before-1-status.json`).

What can be read instead:

- **Subscription or API key.** The stream's `init` line has `apiKeySource`, `"none"` on the CLI login. The text's first line says "using your subscription".
- **Ultra.** A `session` row is present on Max; the spec reads weekly rows with no `session` row as Ultra (not produced by this trial).
- **Pro or Max.** Nothing tells them apart. `extra_usage.monthly_limit` is 1000 here, which is a spending cap Daniel set, not the plan. The spec's guess from the change around the first runs stands.

### 3. How often the plan-limit request may be made (verified in part)

The trial sent eight `/usage` requests in 14 minutes (two per read: stream-json and json). None failed or said it fell back to cached bars. The two reads 8 s apart returned the same `resets_at` to the microsecond (`2026-12-02T12:10:00.015059+00:00`), so the second was served from the first's fetch; the reads 3 minutes apart and after the runs each returned new microseconds (`.286838`, `.426517`), so they were fresh. The limit that triggers the 60-minute cached fallback (https://code.claude.com/docs/en/costs, "When the usage request fails") was not reached, so its size is unknown (unverified). The spec's rule, at most one `/usage` per run and at most one in 10 minutes, stays well under the rate seen here.

A reading right after a run can lag it by a point (the 5-hour window above). A before/after pair should read "after" a few minutes after the run ends, or accept the lag in its uncertainty.

## The `usage_report` shape

Captured from a Max subscriber, `server/tests/fixtures/usage/subscriber-max.jsonl` (the after-2 read; the `init` line cut to its type, session, model, permission mode, `apiKeySource` and version, the text cut before its "What's contributing to your usage?" section, and the result's `credential_expires_at` timestamp removed):

```json
"usage_report": {
  "session": { "total_cost_usd": 0, "total_api_duration_ms": 0, "total_duration_ms": 2616, "total_lines_added": 0, "total_lines_removed": 0, "model_usage": {} },
  "rate_limits": {
    "limits": [
      { "kind": "session", "group": "session", "percent": 30, "resets_at": "2026-12-02T12:10:00.426517+00:00", "scope": null, "severity": "normal", "is_active": false },
      { "kind": "weekly_all", "group": "weekly", "percent": 64, "resets_at": "2026-12-07T03:00:00.426538+00:00", "scope": null, "severity": "normal", "is_active": true },
      { "kind": "weekly_scoped", "group": "weekly", "percent": 0, "resets_at": "2026-12-07T03:00:00+00:00", "scope": { "model": { "display_name": "Fable" }, "surface": null }, "severity": "normal", "is_active": false }
    ],
    "extra_usage": { "is_enabled": false, "monthly_limit": 1000, "used_credits": 0, "utilization": 0, "currency": "USD" }
  }
}
```

`percent` is a whole number and `resets_at` an ISO time, not the status line's epoch seconds.

Shapes the trial could not produce, which the plan-detection ticket (#1061) writes by hand from the documented `SDKUsageReport` (https://code.claude.com/docs/en/agent-sdk/typescript.md):

- **Ultra:** `weekly_all` (and `weekly_scoped`) rows with no `session` row.
- **API key:** no `rate_limits`, and `apiKeySource` other than `"none"`.
- **`null` report:** `"usage_report": null`, when the OAuth token lacks the `user:profile` scope.

## The Opus trial

Run on 8 December 2026 for #1111, after the #1108 real run on Opus cost $0.164 a part against an estimate of $0.034–0.051 (`local-evidence/2026-12-04-first-map-real-run-1108/`, `background-runs.jsonl`). It ran the same chery drafts as above, with the same skeletons, prompts and flags, plus `--model claude-opus-5-5`. It measured dollars per part only, not the plan factor, so other sessions were not kept idle. The raw runs are in `local-evidence/2026-12-08-run-cost-opus-trial/` (`run-opus-trial.sh`, `log.txt`, `runs/`).

All 15 runs ended `success` on `claude-opus-5-5` alone (verified, each result's `subtype` and `modelUsage`). The two observability-sdk drafts did not run: Daniel's checkout at `~/work/observability-sdk` no longer exists, so the clone failed and both drafts wrote nothing (verified, `runs/obs*.wall` with no results).

| Draft | Parts | Runs (session ids) | Cost | Per part |
|---|---|---|---|---|
| chery 1 | 15 | writers `0fe8484c` $0.270, `653e7fb4` $0.377, `8cbed392` $0.233, `df75af2b` $0.398; reviewer `584ad28d` $0.908 | $2.185 | $0.146 |
| chery 2 | 15 | writers `d61d7a1b` $0.311, `93785e7f` $0.272, `894bef14` $0.217, `d3e64e42` $0.216; reviewer `abe5fd82` $1.073 | $2.088 | $0.139 |
| chery 3 | 15 | writers `fe73eebd` $0.222, `42b3cf75` $0.216, `4584b100` $0.163, `bb50ae7a` $0.250; reviewer `c64122ef` $0.996 | $1.847 | $0.123 |

On chery, Opus cost about 2.5–3.3 times as much a part as Sonnet ($0.123–0.146 against $0.042–0.059, draft for draft), close to the 2026-11-27 trial's $2.17 Opus draft. The reviewers took 42–54% of each draft, inside the 44–57% that sets the reviewer's Retry share. The range rests on chery alone. Sonnet's smaller observability-sdk drafts cost less a part than its chery ones, so the Opus range may run a little high for small projects (unverified).

Replayed on #1108's inputs (Opus, 4 parts, no records), the estimate becomes $0.49–$0.58 against the $0.655 actual. The draft's actual cost included a redraft and a writer run recorded `denied`, so it sat above a clean draft's cost.

## The scan builds

Spec #1428 (F11) uses 20 Opus builds from #1403’s baseline and #1409’s acceptance. The local sources are `local-evidence/2026-12-21-scan-baseline/results.json` and `local-evidence/2026-12-21-scan-acceptance/results.json`. Divide each build’s `cost` and `ready_s` by `parts`. The spec rounds the range to $0.04–$0.25 and 3.3–8 seconds per part. The files also include comparison runs, so taking the minimum across all 29 rows would include an older `obs-old` build at $0.018 per part.

First map starts at five seconds per part with a 30-second minimum. Local Ready builds supply the median time per part of the latest five. From three priced Ready builds in the model family, the lowest and highest per-part costs of the latest 20 replace the starting range for Explain my map and Retry.

## The trial's figures for the cost estimate

Under 3 records of a kind, the estimate uses these (#1056, "The cost estimate"). All are API price on Sonnet 5.5 unless said otherwise.

The estimate first picks a model (#1111): `backgroundRuns.model` when set, otherwise the newest recorded run's model, otherwise Opus. A model with no figures of its own (Haiku, Fable) gets Opus's, the dearest measured. Names are matched by family, so `opus` and `claude-opus-5-5` are one model. Only recorded runs of that family count toward the 3 records and the range, and a run that names no model (a line from before #1060) counts for none.

| Kind | Unit | Range | Source |
|---|---|---|---|
| `first-map` | a part | $0.034–0.051 on Sonnet | this trial, the five drafts' per-part figures ($0.025–0.059) |
| `first-map` | a part | $0.04–0.25 on Opus | [The scan builds](#the-scan-builds) |
| `map-review` | a run | $0.35–0.82 | the 26 costed `map-review` lines in Daniel's `background-runs.jsonl` (median $0.41; model not recorded, mostly the Opus-default era) |
| `back-law` | a run | $0.32–0.39 | no run of the kind recorded; the lowest and highest of this trial's three chery reviewer runs, a read-heavy single run, as a stand-in (unverified as Back a law's cost) |
| `micro-world` | a run | $0.32–0.39 | no run of the kind recorded; the same stand-in (unverified) |
| a past PR's story | a story | $0.19–0.34 on Opus | #1416's trial, the quartiles of five stories only ($0.19, $0.19, $0.28, $0.34, $0.34; two calls each, no retry) |

The Sonnet trial quartiles of `first-map` are of the five per-part figures (0.025, 0.042, 0.043, 0.043, 0.059) by the exclusive method (Python's `statistics.quantiles` default). Daniel's 20 costed `first-map` lines (quartiles $0.11–0.23 per run, all on `dsh`) have no `units`, so they give no per-part figure.

## Re-running

The factor drifts when Anthropic changes limits, and the hover shows its date. To re-run: the evidence folder's `run-cost-trial.sh`, in a quiet hour; for the weekly factor, about ten times the batch (some 50 drafts, about $25 API price), or `run-opus-trial.sh` in the Opus trial's evidence folder for Opus's per-part figure, with an observability-sdk checkout restored for its two small drafts.
