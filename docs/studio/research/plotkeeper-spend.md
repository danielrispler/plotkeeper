# What a week of plotkeeper costs

Ticket #1053, measured on 16 December 2026 on Daniel's account. Question: what does a week of full plotkeeper use cost, and what share of a Claude plan is that?

The main figure is **API-price dollars**, not plan percent (Daniel's decision, 16 December): dollars also answer the question for API-key users, and a plan's share follows from them. Dollars are what `claude` reports as `total_cost_usd`. On a plan they are not billed.

Claims are marked **verified** (with their source) or **unverified**. The raw run and the week's counts are in `local-evidence/2026-12-16-plotkeeper-spend/` on Daniel's machine.

## Result

The week is 25 November to 1 December 2026 (UTC), a heavy one.

| Spender | Count | Week | Each (mean) | Share | Model |
|---|---|---|---|---|---|
| Part catch-ups | 137 | $59.96 | $0.44 (range $0.14–0.71) | 63% | Opus 5.5 |
| Background runs | 56 | at least $18.88 | $0.42 a costed run | 20% | not recorded |
| PR briefs | 38 | $15.26 | $0.40 (range $0.25–0.67) | 16% | Opus 5.5 |
| Turn summaries | 624 | $0.59 ± $0.05 | $0.00095 | 0.6% | Haiku 5.5, the default |
| **Total** | | **about $95** | | | |

- **Part catch-ups and PR briefs** are the recorded costs of their calls, with their claim checks and retries (verified, `part-catch-up-records.jsonl` and `pr-brief-records.jsonl` in the data folder).
- **Background runs** are 31 map reviews ($15.48) and 25 First map runs ($3.40). 11 of the 56 have no recorded cost, so the sum is a lower bound (verified, `background-runs.jsonl`).
- **Turn summaries** record no cost, so 96 of the week's 624, spread over the week, were replayed on Haiku at effort `low` with the app's own prompts: $0.091 in all, every run `claude-haiku-5-5`, none failed. The week is that mean times 624; the ± is the 95% sampling error. The token counts times the [published prices](https://platform.claude.com/docs/en/about-claude/pricing) give the same $0.091 (verified).

| Opus calls | Writer | Claim check | Retry |
|---|---|---|---|
| Part catch-ups | $38.45 | $14.41 | $7.10 (112 of 137) |
| PR briefs | $10.45 | $2.91 | $1.90 (26 of 38) |

## Share of a plan

Derived, not measured: no `/usage` reading was taken around these runs.

| | Max, a week | Max, in full 5-hour windows | Pro, a week |
|---|---|---|---|
| Part catch-ups | about 7.5% | 0.46–0.60 | about 37% |
| Background runs | about 2.4% (6.5% if on Sonnet) | 0.15–0.19 (0.46 if on Sonnet) | about 12% (33%) |
| PR briefs | about 1.9% | 0.12–0.15 | about 10% |
| Turn summaries | under 1% | under 0.02 | under 1% |
| **Total** | **about 12%, up to 16%** | **0.7–1.2 windows** | **about 60%, up to 80%** |

One part catch-up takes about 0.3–0.4% of a Max 5-hour window, and about 2% of a Pro one.

The rates behind it, in API-price dollars per percent on Max. Pro's are a fifth of them, by the published 5x ratio.

| Model | 5-hour | Week | Basis |
|---|---|---|---|
| Opus | $1.0–1.3 | about $8 | old status-line snapshots, mostly Opus, plan assumed to be Max ([run-cost.md](run-cost.md), "The week"; unverified) |
| Sonnet | $0.41 | about $2.9 | 5-hour measured once, week derived ([run-cost.md](run-cost.md), "Result") |
| Haiku | unknown | unknown | never measured; Sonnet's rate is used as a stand-in |

Confidence in the plan shares is low. The trial that would measure Opus and Haiku is written but has not run: `run-spend-trial.py` in the evidence folder, which needs every other Claude session idle.

## The biggest spender, and the cut

Part catch-ups are 63% of the spend. They are written ahead, at a session's turn end and when the map shows, whether or not anyone opens them. In this week 137 were written and the usage log has 5 opened (verified, `catch-up-opened` in `stop-rules.jsonl`): about $12 per catch-up opened.

**The one change: write a part catch-up when it is opened, not ahead.** At this week's 5 opens that is about $2 instead of $60, 61% off the total. The price is a wait on opening while it is written (the last one recorded took about 33 s for its writer and claim check). The saving is arithmetic on one person's week, not a trial (unverified).

Moving catch-ups to Sonnet is the weaker cut. On First map drafts Sonnet cost 2.5–3.3 times less than Opus, so API-key dollars would fall. But by the rates above a Sonnet dollar takes nearly three times as much of a plan's week, so a plan's share might hardly move (unverified).

## Limits

- One person, one heavy week, mostly one repository.
- Daniel's `summaries.model` was `sonnet` in `settings.json` on 16 December; the summary figure is for the default, Haiku.
- Not counted: the writer's smaller calls, which record no cost. These are rounds (94 that week), Goals, Design so far, names, risk notes, ruled-out notes and subagent summaries. A summary that was asked for twice counts once.
- PR briefs and part catch-ups run `claude -p` with `ANTHROPIC_API_KEY` removed, so their cost lands on whatever `claude` is logged in to, even when an API key writes the summaries.
