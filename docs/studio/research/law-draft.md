# Law draft: which model drafts true laws, and at what cost

The trial of ticket #1213 (spec #1057, "The model (Q19)"). **Result: Opus is the pick. It is the only model that passed every draft; Haiku at `--effort xhigh` passed once by one law and failed a second draft.** Run on 17 December 2026 on Daniel's Max login, Claude Code on the CLI's default effort. Daniel judged the laws by having Codex review each against the code and accepting its verdicts; Gemini cross-checked Haiku's and Sonnet's. Raw runs, every law with its verdict and the scripts are in `local-evidence/2026-12-17-law-draft-trial/` on Daniel's machine (`README.md` index row).

## Method

- Repositories: chery-platform `124ebdb` and observability-sdk `7894bdf`, the 2026-11-27 trial's commits. Each folder holds the accepted map (`trial/review/chery-final-map.json`, 15 parts and 25 links; `obs-final-map.json`, 5 parts and 11 links, in `local-evidence/2026-11-27-onboarding-grilling/`).
- Groups, First map's: chery in 4 writers in parallel (chat 4 parts, graph 5, plan 2, ui 4), observability-sdk in 1. A link goes to the writer of its `from` part.
- Flags, the runner's minus the sandbox settings: `--restricted --safe-mode --strict-mcp-config --permission-mode dontAsk --permission-prompts none --tools Read,Glob,Grep --output-format json`, API key variables removed, `PLOTKEEPER_INTERNAL=1`, on the CLI login, plus `--model`.
- Models cheapest first: Haiku, Sonnet, Opus. Daniel marks each law true, false or filler. Stop at the first model with at most 1 false law in 10 and at most 1 filler in 5. If none passes, nothing is picked and the ticket goes to Daniel.

## The prompt

`{parts}`, `{links}` and `{ignored}` are filled per group, as `writer_prompt` fills First map's (`{ignored}` is `, and don't read `relevant-code-from-system/` (reference copies, ignored)` for chery and empty for observability-sdk).

````markdown
You write the laws of a repository's system map for a few of its parts and import links. A law is a rule the code keeps true, such as a guard, a lock, one entry point, or types that two parts share. A separate reviewer later checks every law you write against the files it cites.

Your current folder is the repository. Its accepted map is `system-map.json`: each part's `id`, `name`, `purpose` and `paths` (what it owns), and its `links` (`from`, `to`, `kind`). The map is settled; don't change it. Existing laws (`laws`) are listed there; don't repeat one.

Your parts: {parts}
Your import links (ids): {links}

## Rules

- **Read only.** You can only read. Open no `.env` file{ignored}.
- **Caps.** At most 3 laws for each of your parts, at most 1 for each of your import links. Zero is a good answer: a part or link with no law you can show gets none. Don't fill the cap.
- **Evidence in code.** A law needs code that holds it: a guard, a lock, one entry point, shared types, a check that fails. Cite the files you opened that show it. Docs, READMEs, `CLAUDE.md`, ADRs and code comments are not proof. A law about a link rests on files of either end.
- **True, and not filler.** Say something a reader could break by a change: not what a part is for, not a list of what it contains, not how its files are named.
- **Where it rests.** Each cited file is a tracked path that your target part owns (for a link, that either end owns), as the map's `paths` say.
- **One sentence.** A law is one sentence of at most 140 characters, in plain words.

## Answer

Reply with this JSON only, nothing before or after it:

```json
{
  "laws": [
    { "target": "part:<id>", "sentence": "...", "files": ["path/to/file"] },
    { "target": "link:<id>", "sentence": "...", "files": ["path/to/file"] }
  ],
  "files_opened": 0
}
```
````

## The runs

All 40 runs ended `success` on the model asked for (each result's `subtype` and `modelUsage`). Verdicts are Codex's, accepted by Daniel. The limits scale with the set: at most 1 false in 10 and 1 filler in 5.

| Model | Laws | True | False | Filler | Limits (false, filler) | Passes |
|---|---|---|---|---|---|---|
| Haiku 5.5 | 44 | 32 | 12 | 0 | 4, 8 | no |
| Sonnet 5.5 | 29 | 19 | 10 | 0 | 2, 5 | no |
| Sonnet 5.5, `--effort high` | 66 | 53 | 13 | 0 | 6, 13 | no |
| Haiku 5.5, `--effort high` | 79 | 66 | 13 | 0 | 7, 15 | no |
| Haiku 5.5, `--effort xhigh`, draft 1 | 78 | 71 | 7 | 0 | 7, 15 | yes, at the limit |
| Haiku 5.5, `--effort xhigh`, draft 2 | 76 | 62 | 14 | 0 | 7, 15 | no |
| Opus 5.5 | 84 | 81 | 3 | 0 | 8, 16 | **yes** |
| Opus 5.5, `--effort low` | 86 | 83 | 3 | 0 | 8, 17 | yes |

Gemini's cross-check agreed on Haiku (32, 12, 0) and moved Sonnet to 21 true, 7 false, 1 filler: still a fail. Opus was not cross-checked; Codex marked 2 of its verdicts unsure (#44 false, #69 true).

Writers (parts in the group, cost, wall time):

| Group | Parts | Haiku | Haiku high | Haiku xhigh | Sonnet | Sonnet high | Opus | Opus low |
|---|---|---|---|---|---|---|---|---|
| chery chat | 4 | $0.022, 78 s | $0.175, 245 s | $0.197, 262 s | $0.144, 20 s | $0.467, 69 s | $1.074, 59 s | $1.043, 53 s |
| chery graph | 5 | $0.018, 64 s | $0.072, 172 s | $0.279, 315 s | $0.203, 20 s | $0.334, 53 s | $1.367, 69 s | $1.283, 62 s |
| chery plan | 2 | $0.023, 91 s | $0.065, 87 s | $0.111, 152 s | $0.136, 14 s | $0.329, 36 s | $0.914, 41 s | $1.051, 46 s |
| chery ui | 4 | $0.013, 54 s | $0.040, 172 s | $0.086, 212 s | $0.141, 15 s | $0.282, 39 s | $0.943, 43 s | $0.943, 37 s |
| observability-sdk | 5 | $0.007, 34 s | $0.018, 117 s | $0.026, 185 s | $0.087, 13 s | $0.127, 32 s | $0.252, 34 s | $0.252, 33 s |
| **Total** | 20 | $0.084 | $0.370 | $0.700 | $0.711 | $1.539 | $4.550 | $4.572 |

## Picked model

**`claude-opus-5-5`**, at its default effort. It is the only model that passed every draft: 3 false of 84 and 3 of 86 (Opus low), 3.5% each, against the limit of 10%.

Haiku at `--effort xhigh` was the cheapest candidate and the ticket's rule would have taken it after its first draft (7 false of 78, exactly the limit). A second draft failed (14 of 76, 18%), so across both it is 21 of 154 (14%) and not a pass. The rule's "cheapest that passes" needs a pass that holds; one draft at the limit did not. Haiku's false share by effort, one draft each: 27% default, 16% high, 9% and 18% xhigh. Sonnet: 34% default, 20% high. Neither Haiku nor Sonnet reaches Opus's 4%.

Cautions for Daniel:

- **Cost.** Opus is about $0.29 a part against $0.045-0.060 for Haiku xhigh (about 5-6 times as much). Law draft starts on a click and Run cost shows the estimate first.
- **Opus low is no cheaper.** It cost the same as the default ($4.57 against $4.55; 153 turns against 152), so there is nothing to gain from setting it.
- **No effort input is needed.** The runner passes no effort and Opus passes at the default, so spec #1057's model constant is enough.

## Cost and time per part

For Opus, API-price dollars (`total_cost_usd`) and the writer's wall time divided by its parts (writers run in parallel, so a draft's wall time is its slowest writer, 41-69 s for chery):

| | Cost per part | Time per part |
|---|---|---|
| chery (15 parts, 4 writers) | $0.24-0.46 (whole draft $4.30, $0.29 a part) | 11-21 s |
| observability-sdk (5 parts, 1 writer) | $0.05 | 7 s |

One run per repository and model, so the ranges span writer groups, not repeated runs. A group of 2 parts costs most per part ($0.46). For Haiku xhigh, the cheaper option that did not hold: $0.045 and $0.060 a part on chery in its two drafts, with writers taking 152-315 s.

## What the trial does not settle

- Effort: the runner sets none, so the product runs a model at the CLI's default. Sonnet was also run once at `--effort high` (14-30 turns against 6-13): it failed, at about a third of Opus's price ($0.094 a part on chery). Haiku at `--effort xhigh` passed; Opus at `--effort low` cost the same as at its default (86 laws for $4.57 against 84 for $4.55, 153 turns against 152), so the flag changed little for Opus (unverified why).
- Filler: Codex found no filler in 157 laws. If the product's reviewer is as lenient, filler shows up only on Daniel's reading of the list.
- Haiku and Sonnet were each run once; Opus's pass rests on one draft of 84 laws.
