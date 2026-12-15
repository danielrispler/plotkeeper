//! Attribute a loosening to each Ratify item whose change clears the check's problem.

use super::{KINDS, MapItem, field, git};
use serde_json::Value;
use std::{collections::BTreeSet, path::Path};
use studio_understanding::pr_brief::{Loosening, LooseningOwner};

/// The base map with just this Ratify item added, replaced or removed. Insert an addition in head order:
/// when two parts claim a path the later part owns it.
fn with_change(mut base: Value, head: &Value, item: &MapItem) -> Value {
    let (key, _) = KINDS
        .iter()
        .find(|(_, kind)| *kind == item.kind)
        .expect("Ratify map kind");
    let after = head[*key].as_array().map_or(&[][..], Vec::as_slice);
    let matches = |v: &Value| field(v, "id") == item.id;
    let new_index = after.iter().position(matches);
    let Some(list) = base[*key].as_array_mut() else {
        if let Some(index) = new_index {
            base[*key] = Value::Array(vec![after[index].clone()]);
        }
        return base;
    };
    match (list.iter().position(matches), new_index) {
        (Some(before), Some(now)) => list[before] = after[now].clone(),
        (Some(before), None) => {
            list.remove(before);
        }
        (None, Some(now)) => {
            let next = after[now + 1..]
                .iter()
                .find_map(|next| list.iter().position(|v| v["id"] == next["id"]));
            list.insert(next.unwrap_or(list.len()), after[now].clone());
        }
        (None, None) => {}
    }
    base
}

fn owner(item: &MapItem) -> LooseningOwner {
    LooseningOwner {
        kind: item.kind.clone(),
        id: item.id.clone(),
    }
}

/// A missing tag is cleared by its law alone, and an unowned file by any part that claims it.
/// A dependency can have several independent import sites: when changes must work together,
/// use the two parts in the check's line to find the changed parts, laws and links on them.
fn on_dependency(item: &MapItem, old: &Value, new: &Value, problem: &str) -> bool {
    let Some((from, rest)) = problem
        .strip_prefix("part ")
        .and_then(|s| s.split_once(" depends on part "))
    else {
        return false;
    };
    let Some((to, _)) = rest.split_once(" in the code, and no import link runs from ") else {
        return false;
    };
    [old, new]
        .iter()
        .flat_map(|map| studio_understanding::pr_brief::map_item_lights(map, &item.kind, &item.id))
        .any(|id| [from, to].contains(&format!("{id:?}").as_str()))
}

pub(super) fn attributed(
    repo: &Path,
    base: &str,
    head: &str,
    trusted: bool,
    old: Option<&str>,
    new: &Value,
    items: &[MapItem],
) -> Vec<Loosening> {
    let Some(old) = old.and_then(|text| serde_json::from_str::<Value>(text).ok()) else {
        return vec![];
    };
    if old == *new {
        return vec![];
    }
    let mut found: Vec<_> = system_map::loosenings(repo, base, Some(head), trusted)
        .unwrap_or_default()
        .into_iter()
        .map(|problem| Loosening {
            problem,
            owners: vec![],
        })
        .collect();
    if found.is_empty() || items.is_empty() {
        return found;
    }
    // Just as in run B, renames count as added and paths are kept verbatim, including newlines.
    let Ok(names) = git(
        repo,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=A",
            base,
            head,
            "--",
        ],
    ) else {
        return found;
    };
    let added: BTreeSet<_> = names.split_terminator('\0').map(String::from).collect();
    let check = |map: &Value| {
        system_map::problems_against_map(repo, Some(head), trusted, &map.to_string(), &added)
    };
    for item in items {
        let map = with_change(old.clone(), new, item);
        let Ok(problems) = check(&map) else {
            continue;
        };
        for loosening in &mut found {
            if !problems.contains(&loosening.problem) {
                loosening.owners.push(owner(item));
            }
        }
    }
    // Keep a problem map-level if changing ignored or extractors alone clears it, even
    // when the PR also edits a Ratify item on one of its parts.
    if found.iter().any(|l| l.owners.is_empty()) {
        let mut globals = old.clone();
        for key in ["ignored", "extractors"] {
            if let Some(value) = new.get(key) {
                globals[key] = value.clone();
            } else if let Some(map) = globals.as_object_mut() {
                map.remove(key);
            }
        }
        let remaining = if globals == old {
            None
        } else {
            Some(check(&globals).unwrap_or_default())
        };
        for l in found.iter_mut().filter(|l| l.owners.is_empty()) {
            if remaining
                .as_ref()
                .is_none_or(|lines| lines.contains(&l.problem))
            {
                l.owners.extend(
                    items
                        .iter()
                        .filter(|item| on_dependency(item, &old, new, &l.problem))
                        .map(owner),
                );
            }
        }
    }
    found
}
