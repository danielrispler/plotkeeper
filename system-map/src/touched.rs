//! Which parts a list of paths touches, and which of a part's held items it reaches, by pattern alone.

use std::{collections::BTreeSet, path::Path};

use serde::{Deserialize, Serialize};

use crate::{Map, Owners, PartFiles, Placement, pattern::Pattern};

/// What `touched` found.
#[derive(Debug, Default, Serialize)]
pub struct Touched {
    /// The parts the paths touch, in the map's order, each with its paths.
    pub parts: Vec<PartFiles>,
    /// The paths an ignore pattern places.
    pub ignored: Vec<String>,
    /// The paths no part owns and no pattern ignores.
    pub unowned: Vec<String>,
}

/// Places `paths` by the map in `root`, by pattern alone: a path need not exist or be tracked.
/// Fails with the problems of a map file that cannot be read or fails the shape check, as `check`
/// would report them.
pub fn touched(root: &Path, paths: &[String]) -> Result<Touched, Vec<String>> {
    Ok(touched_for_map(&crate::load_checked(root)?, paths))
}

/// Places `paths` by an already parsed `map`, with no file read and no check of the map.
pub fn touched_for_map(map: &Map, paths: &[String]) -> Touched {
    let owners = Owners::new(map);
    let mut found = Touched::default();
    let mut parts: Vec<Vec<String>> = vec![Vec::new(); map.parts.len()];
    for path in paths.iter().collect::<BTreeSet<_>>() {
        match owners.place(path) {
            Placement::Ignored => found.ignored.push(path.clone()),
            Placement::Part(index) => parts[index].push(path.clone()),
            Placement::Unowned => found.unowned.push(path.clone()),
        }
    }
    found.parts = map
        .parts
        .iter()
        .zip(parts)
        .filter(|(_, files)| !files.is_empty())
        .map(|(part, files)| PartFiles {
            id: part.id.clone(),
            files,
        })
        .collect();
    found
}

/// The paths deciding ownership for one part, including patterns that take precedence over it.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct PartPaths {
    paths: Vec<String>,
    excluded: Vec<String>,
}

impl Map {
    /// Every part and the distinct other parts with a link to it.
    pub fn part_dependents(&self) -> impl Iterator<Item = (&str, usize)> {
        let ids: BTreeSet<_> = self.parts.iter().map(|part| part.id.as_str()).collect();
        let mut incoming = std::collections::BTreeMap::<_, BTreeSet<_>>::new();
        for link in &self.links {
            if link.from != link.to && ids.contains(link.from.as_str()) {
                incoming
                    .entry(link.to.as_str())
                    .or_default()
                    .insert(link.from.as_str());
            }
        }
        self.parts.iter().map(move |part| {
            let id = part.id.as_str();
            (id, incoming.get(id).map_or(0, BTreeSet::len))
        })
    }

    /// The rules a check of this part saw. A later part wins an overlap in map order.
    pub fn part_paths(&self, id: &str) -> Option<PartPaths> {
        let index = self.parts.iter().position(|part| part.id == id)?;
        Some(PartPaths {
            paths: self.parts[index].paths.clone(),
            excluded: self
                .ignored
                .iter()
                .chain(self.parts[index + 1..].iter().flat_map(|p| &p.paths))
                .cloned()
                .collect(),
        })
    }
}

impl PartPaths {
    /// Applies the saved paths to the same tree as the shown map.
    pub fn owned(&self, files: &[String]) -> BTreeSet<String> {
        let paths: Vec<_> = self.paths.iter().map(|p| Pattern::new(p)).collect();
        let exclusions = Owners {
            ignored: self.excluded.iter().map(|p| Pattern::new(p)).collect(),
            parts: Vec::new(),
        };
        files
            .iter()
            .filter(|file| {
                paths.iter().any(|p| p.matches(file))
                    && matches!(exclusions.place(file), Placement::Unowned)
            })
            .cloned()
            .collect()
    }
}

/// The places, counting from 0, of part `part`'s held items in `map` whose `paths` match one of `files`, by the map's own path
/// patterns; a held item with no paths is reached by none. Empty for a part the map does not hold.
pub fn held_reached(map: &Map, part: &str, files: &[String]) -> Vec<usize> {
    let Some(part) = map.parts.iter().find(|p| p.id == part) else {
        return Vec::new();
    };
    part.holds
        .iter()
        .enumerate()
        .filter(|(_, held)| {
            let patterns: Vec<Pattern> = held
                .paths
                .iter()
                .flatten()
                .map(|p| Pattern::new(p))
                .collect();
            files
                .iter()
                .any(|file| patterns.iter().any(|p| p.matches(file)))
        })
        .map(|(n, _)| n)
        .collect()
}
