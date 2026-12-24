# Domain Docs

## Layout

The studio, a control room for understanding agent work, keeps its vocabulary in `docs/studio/CONTEXT.md`. The engine it was split from (`danielrispler/Falinks`) has its own `CONTEXT.md`; a term defined in both means what this repo's context says here.

## Before exploring

Look up what the task needs; these files are too long to read whole.

- **Terms:** list them with `grep -n '^\*\*' docs/studio/CONTEXT.md` and read the entries the task uses. When a word is missing, search the `_Avoid_` lines, which name the synonyms.
- **ADRs:** read those in `docs/adr/` relevant to the area you are exploring.

If they do not exist, proceed silently. The domain-modeling skill creates them when terms or decisions are resolved.
To measure the real event log, use its day files, `events/YYYY-MM-DD.jsonl` (and a day's `YYYY-MM-DD.migrated.jsonl`, read before it), in `~/Library/Application Support/plotkeeper/` on macOS, and on Linux in `$XDG_DATA_HOME/plotkeeper/`, else `~/.local/share/plotkeeper/`. A day's files are deleted once it is more than 30 days old and the saved state has read it. plotkeeper writes what it reports itself (errors, warnings, panics, and the page's log lines) to the stderr of the terminal it was started in; it keeps no log file.

## Behaviour docs

What the app does is written in `docs/studio/behaviour/`, one file per area: sessions, rail, cards, brief, checks, terminal, storage, map, pr-briefs, background-runs, plotkeeper. Before changing an area's behaviour, print its doc's outline and read the passages for what the change touches:

```sh
grep -noE '^#+ .*|^ *- (\*\*[^*]+\*\*|`[a-z-]+`)|^\*\*[^*]+\*\*' docs/studio/behaviour/<area>.md
```

This is done when each behaviour the change touches has its passage read, or is reported as not described.

`docs/studio/plugin.md`, `settings.md` and `development.md` hold the setup guides and the crate and test list. The README only links them.

## Vocabulary

Use the terms defined in `docs/studio/CONTEXT.md` when naming domain concepts in issues, proposals, hypotheses, and tests. If a needed term is missing, reconsider whether it fits the project or note the gap for domain-modeling.

## ADR conflicts

If a proposal contradicts an existing ADR, explicitly identify that ADR and explain why the decision should be reopened.
