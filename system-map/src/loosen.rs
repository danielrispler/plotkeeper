//! Loosenings (spec #1141, "Computing loosenings"): a change to the map in a PR that clears a problem the map check finds in
//! the PR's code against the base's map. Three runs: A, the head's files against the head's map; B, the head's files against
//! the base's map with the files the head adds left out as ignored; C, the base's files against the base's map. A loosening is
//! a problem line of one of three kinds that B reports and A and C do not.

use std::collections::BTreeSet;
use std::path::Path;

use crate::{MAP_FILE, check_with, commit, load, missing_map, parse, tracked_files};

/// The problem kinds that count: a part depending on another with no import link, a law that says `check` with no tagged
/// test, and a tracked file no part owns. Any other kind (stale links, unmatched patterns, held items) is a cleanup or a
/// tightening, never a loosening.
fn is_loosening_kind(line: &str) -> bool {
    line.contains("in the code, and no import link runs from")
        || (line.starts_with("law ") && line.contains(" says check, but no test is tagged"))
        || line.contains(": tracked, but no part owns it")
}

/// The head a run reads: the working tree, or a commit's snapshot.
struct Head {
    snapshot: Option<commit::Snapshot>,
    files: Vec<String>,
}

impl Head {
    fn read(root: &Path, commit: Option<&str>) -> Result<Head, String> {
        match commit {
            Some(commit) => {
                let snapshot = commit::read(root, commit)?;
                Ok(Head {
                    files: snapshot.files.clone(),
                    snapshot: Some(snapshot),
                })
            }
            None => Ok(Head {
                files: tracked_files(root)?,
                snapshot: None,
            }),
        }
    }

    /// Whether this head's own map parses: run A of a map that does not finds only that, so nothing can be a loosening.
    fn map_parses(&self, root: &Path) -> bool {
        match &self.snapshot {
            Some(snapshot) => snapshot
                .texts
                .get(MAP_FILE)
                .ok_or_else(missing_map)
                .and_then(|text| parse(text))
                .is_ok(),
            None => load(root).is_ok(),
        }
    }

    /// The problems of this head's files against `map_text` (its own map when none), with `left_out` ignored.
    fn problems(
        &self,
        root: &Path,
        trusted: bool,
        map_text: Option<&str>,
        left_out: &BTreeSet<String>,
    ) -> Vec<String> {
        let commit = self.snapshot.as_ref().map(|s| (&s.texts, trusted));
        check_with(root, Ok(self.files.clone()), commit, map_text, left_out).problems
    }
}

/// The problem lines of the head (the working tree, or `head`'s commit) against `map_text`, with the files in `left_out`
/// counted as ignored, of the three kinds that can be loosenings (run B). `trusted` is as for `check_at`: an untrusted head
/// keeps its toolchain file out of the run.
///
/// # Errors
/// When `map_text` does not parse, or git cannot read the head.
pub fn problems_against_map(
    root: &Path,
    head: Option<&str>,
    trusted: bool,
    map_text: &str,
    left_out: &BTreeSet<String>,
) -> Result<Vec<String>, String> {
    parse(map_text)?;
    let head = Head::read(root, head)?;
    let mut lines = head.problems(root, trusted, Some(map_text), left_out);
    lines.retain(|line| is_loosening_kind(line));
    Ok(lines)
}

/// The loosenings of the head (the working tree, or `head`'s commit) against the commit `base`, as the check's own problem
/// lines. A base with no map has none, and so has a head whose own map does not parse.
///
/// # Errors
/// When `base` or `head` is no commit in `root`, or git cannot read them.
pub fn loosenings(
    root: &Path,
    base: &str,
    head: Option<&str>,
    trusted: bool,
) -> Result<Vec<String>, String> {
    let base = commit::read(root, base)?;
    let Some(base_map) = base.texts.get(MAP_FILE) else {
        return Ok(Vec::new());
    };
    let head = Head::read(root, head)?;
    if !head.map_parses(root) {
        return Ok(Vec::new());
    }
    let had: BTreeSet<&String> = base.files.iter().collect();
    let added: BTreeSet<String> = head
        .files
        .iter()
        .filter(|file| !had.contains(file))
        .cloned()
        .collect();
    let none = BTreeSet::new();
    let a = head.problems(root, trusted, None, &none);
    let b = head.problems(root, trusted, Some(base_map), &added);
    let c = check_with(
        root,
        Ok(base.files.clone()),
        Some((&base.texts, trusted)),
        None,
        &none,
    )
    .problems;
    Ok(b.into_iter()
        .filter(|line| is_loosening_kind(line) && !a.contains(line) && !c.contains(line))
        .collect())
}
