//! Behaviour lines, the shell's side (spec #1019, "Behaviour lines"; ticket #1024): the turns' changed paths placed with the map's
//! placement and grouped by part, which the understanding layer cannot do, and the `part_lines` command, which sends a session's
//! stored lines to the page.

use crate::App;
use std::{collections::BTreeMap, path::Path};
use studio_core::TurnPath;
use studio_understanding::{PartGroup, PartLine, TurnPaths};

/// A placement: the parts that own each of a worktree's paths, given its root and the paths. The map's is [`placed`]; a test's may be
/// fake.
pub trait Place: Fn(&str, &[String]) -> BTreeMap<String, Vec<String>> {}
impl<F: Fn(&str, &[String]) -> BTreeMap<String, Vec<String>>> Place for F {}

/// Groups `changed` by part: each part with its changed paths and the turns that changed them, in order, parts by id. `place` gives
/// the parts of each path of a worktree's root; a path no part owns is left out.
pub fn groups(changed: &[TurnPaths], place: impl Place) -> Vec<PartGroup> {
    // Each root's paths are placed in one call.
    let mut by_root: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for turn in changed {
        by_root
            .entry(&turn.root)
            .or_default()
            .extend(turn.paths.iter().cloned());
    }
    let parts_of: BTreeMap<&str, BTreeMap<String, Vec<String>>> = by_root
        .into_iter()
        .map(|(root, mut paths)| {
            paths.sort();
            paths.dedup();
            (root, place(root, &paths))
        })
        .collect();
    let mut groups: BTreeMap<String, PartGroup> = BTreeMap::new();
    for turn in changed {
        for path in &turn.paths {
            let parts = parts_of.get(turn.root.as_str()).and_then(|p| p.get(path));
            for part in parts.into_iter().flatten() {
                let group = groups.entry(part.clone()).or_insert_with(|| PartGroup {
                    part: part.clone(),
                    paths: Vec::new(),
                    turns: Vec::new(),
                });
                if !group.paths.contains(path) {
                    group.paths.push(path.clone());
                }
                if !group.turns.contains(&turn.turn) {
                    group.turns.push(turn.turn);
                }
            }
        }
    }
    let mut groups: Vec<PartGroup> = groups.into_values().collect();
    for group in &mut groups {
        group.turns.sort_unstable();
    }
    groups
}

/// The files of `changed`, one per turn, worktree and path in turn order, that part `part` owns by `place`; `None` when it owns none. A
/// file is the part's by its path: the same path in two worktrees of one project places the same, by the main checkout's map.
pub fn part_files(changed: Vec<TurnPath>, part: &str, place: impl Place) -> Option<Vec<TurnPath>> {
    let mut by_turn: Vec<TurnPaths> = Vec::new();
    for file in &changed {
        match by_turn.last_mut() {
            Some(last) if last.turn == file.turn && last.root == file.root => {
                last.paths.push(file.path.clone());
            }
            _ => by_turn.push(TurnPaths {
                turn: file.turn,
                root: file.root.clone(),
                paths: vec![file.path.clone()],
            }),
        }
    }
    let group = groups(&by_turn, place)
        .into_iter()
        .find(|g| g.part == part)?;
    let kept = changed.into_iter();
    Some(
        kept.filter(|f| group.turns.contains(&f.turn) && group.paths.contains(&f.path))
            .collect(),
    )
}

/// The parts that own each of `paths`, relative to the worktree at `root`, by the map of its project's main checkout, the one the page
/// places them with (`map_place`).
pub fn placed(root: &str, paths: &[String]) -> BTreeMap<String, Vec<String>> {
    let project = studio_workbench::main_checkout(Path::new(root)).unwrap_or_else(|_| root.into());
    let one_each = paths.iter().map(|p| (p.clone(), vec![p.clone()])).collect();
    crate::map::place(Path::new(&project), &one_each)
}

/// Session `id`'s behaviour lines, one per part, as the store keeps them.
pub fn part_lines(app: &App, id: &str) -> Vec<PartLine> {
    let row = app.core().session(id).map(|s| s.agent.id.clone());
    app.cards()
        .part_lines(row.as_deref().unwrap_or(id))
        .to_vec()
}
