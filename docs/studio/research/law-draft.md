# Law draft: which model drafts true laws, and at what cost

The trial of ticket #1213 (spec #1057, "The model (Q19)"). **Status: prepared, not run.** The runs are blocked commands for Daniel and the verdicts are his by hand; the sections marked *to fill* wait on them.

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

*To fill:* per model, the run ids, cost and wall time of each writer, and the counts below.

| Model | Laws | True | False | Filler | Passes |
|---|---|---|---|---|---|
| Haiku | | | | | |
| Sonnet | | | | | |
| Opus | | | | | |

## Picked model

*To fill:* the cheapest model that passes, or "none passes".

## Cost and time per part

*To fill, as `run-cost.md` gives First map's:* dollars per part and seconds per part, as ranges, for the picked model (chery 15 parts, observability-sdk 5).
