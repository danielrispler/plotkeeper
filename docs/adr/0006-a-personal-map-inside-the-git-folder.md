# A Personal map lives inside the repository's Git folder and shows before the team's

First map used to save a Personal map as `system-map.json` at the repository's root and hide it with two lines in Git's common exclude file. That hiding was partial: `git add -f`, a `!*.json` in a `.gitignore`, `git clean -fdx` and `git stash -u` all reach a file at the root, and so do packers, linters and formatters that read the folder themselves. Spec #1713 asks for a map that stays the user's own until they share it.

So a Personal map is `plotkeeper/system-map.json` inside the folder `git rev-parse --path-format=absolute --git-common-dir` names (`personal_map::place`). Git never lists, adds, cleans or stashes what is in there, and the file moves with the repository when its folder is renamed. Every linked worktree has the same common folder, so each one reads the same map. Saving writes no exclude lines and nothing at the root.

This amends [ADR 0005](0005-pending-map-edits-over-the-default-branch.md) for a project with a Personal map. There the Personal map shows first, also when the default branch has a map, unless the user chose the team's (`map_show`, kept in the data folder's `first-map/<project>.shown.json`). Its edits are written to it at once: pending edits exist only over the team's map. ADR 0005 holds unchanged for a project with no Personal map, and whenever the team's map is the one that shows.

## Considered Options

- **Inside the Git folder** (chosen). No Git command names it, it goes where the repository goes, and it is deleted with it.
- **plotkeeper's data folder.** Rejected: files there are named by the project's path, so renaming the project's folder would lose the map, and `map check`, which runs inside a repository, could not find it from the repository alone. The data folder keeps the backup alone, which never supplies the live map.
- **The root, with exclude lines** (until now). Rejected: an ignore rule does not hold against `-f`, a later negation, `clean -x` or `stash -a`, and tools other than Git do not read it. A map saved there by an earlier version moves into the Git folder when its project is opened (`personal_map::move_in`), and reads as Personal until then.

## Consequences

- With both maps present, the one on screen can differ from the default branch's. `MapState.other_map` says that there is another one.
- What is about a commit, a pull request or CI still reads the team's map (`map::read_team`), whichever map shows.
- A past commit's own map is the team's and names other parts, so a Personal map places every commit by its own parts, as today's.
- A fresh clone has no Personal map, and deleting the clone deletes it. The backup offers it again at the same path.
- plotkeeper never writes through a link in there: when the file or its folder is one, the save is refused with the link's path.
- Moving the map back into the project's files, or letting the team's map win over a Personal one by default, reverses this record and needs a new one.
