//! The part budget of the free scan (#1403, "Stage 2"): the scan's code is cut into **units**, which become the parts. Declared
//! boundaries, the code of each top-level folder and the root's code start as units; the biggest unit with a subfolder of code gives
//! that subfolder its own unit while there are fewer than [`TARGET_PARTS`]; above the target the one-file folders gather in one unit;
//! past [`CEILING_PARTS`] the smallest gather until the count is held.
//!
//! A unit owns code files (tests included). Its parts' paths are worked out last, from who owns the code in each folder, so no two
//! parts' paths overlap and no code file is left out.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, HashMap},
};

use super::{OFF_NAMES, folder_title, is_test};

/// The count of parts the scan splits up to.
const TARGET_PARTS: usize = 15;
/// The most parts the scan proposes.
const CEILING_PARTS: usize = 40;
/// The fewest code files a subfolder holds to become a unit of its own.
const MIN_PART_FILES: usize = 2;

/// What a unit is, which says its name and whether it may be gathered.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The code of a folder.
    Folder,
    /// The code at the root, owned by one pattern a language.
    Root,
    /// "N small folders".
    Small,
    /// Units gathered under their parent folder, or at the root ("N top-level parts") when its `title` is empty.
    Merged,
}

/// A part in the making.
struct Unit<'a> {
    /// The code files it owns, tests included.
    files: Vec<&'a str>,
    /// The folders its paths start from.
    anchors: Vec<String>,
    /// Where its subfolders are looked for: its anchor, or the folder its code all sits in.
    base: String,
    /// The folder whose title names it and gives its id.
    title: String,
    kind: Kind,
    /// A workspace member or a Go `main` folder, or a split of one.
    declared: bool,
    /// An unticked reference copy: never split, and not counted toward the target.
    copy: bool,
    /// The folders it gathers.
    members: usize,
}

/// A part the scan proposes: the folder its id comes from, its name and its paths.
pub(super) struct Part {
    pub id_from: String,
    pub name: String,
    pub paths: Vec<String>,
}

impl<'a> Unit<'a> {
    fn of_folder(base: &str, files: Vec<&'a str>, declared: bool, copy: bool) -> Self {
        let mut unit = Unit {
            files,
            anchors: vec![base.to_string()],
            base: base.to_string(),
            title: base.to_string(),
            kind: Kind::Folder,
            declared,
            copy,
            members: 1,
        };
        unit.descend();
        unit
    }

    /// Its count of code files, tests apart.
    fn size(&self) -> usize {
        self.files.iter().filter(|f| !is_test(f)).count()
    }

    /// The one subfolder of its base that holds all its code, when there is one.
    fn only_child(&self) -> Option<String> {
        let mut found: Option<&str> = None;
        for file in &self.files {
            let (child, _) = file.strip_prefix(self.base.as_str())?.split_once('/')?;
            if found.is_some_and(|f| f != child) {
                return None;
            }
            found = Some(child);
        }
        found.map(|child| format!("{}{child}/", self.base))
    }

    /// Wrapper descent: its base moves into the one subfolder that holds all its code, as far as that goes. No file changes owner.
    fn descend(&mut self) {
        while let Some(next) = self.only_child() {
            self.base = next;
        }
    }

    /// Its largest subfolder of at least [`MIN_PART_FILES`] code files, tests apart, with its size (ties by path).
    fn biggest_child(&self) -> Option<(String, usize)> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for file in self.files.iter().filter(|f| !is_test(f)) {
            if let Some((child, _)) = file.strip_prefix(self.base.as_str())?.split_once('/') {
                *counts.entry(child).or_default() += 1;
            }
        }
        counts
            .into_iter()
            .filter(|(_, n)| *n >= MIN_PART_FILES)
            .max_by_key(|(child, n)| (*n, Reverse(*child)))
            .map(|(child, n)| (format!("{}{child}/", self.base), n))
    }

    /// What it weighs when the target is spent: its size, a declared boundary counting half.
    fn weight(&self) -> usize {
        self.size() * if self.declared { 1 } else { 2 }
    }

    /// Splits `child` off: a unit of its own, while this one keeps its name and the rest. A remainder whose code all sits in one
    /// subfolder takes that subfolder's base and name.
    fn split_off(&mut self, child: &str) -> Unit<'a> {
        let (inside, outside): (Vec<&str>, Vec<&str>) =
            self.files.iter().partition(|f| f.starts_with(child));
        self.files = outside;
        if let Some(next) = self.only_child() {
            self.title.clone_from(&next);
            self.base = next;
            self.descend();
        }
        Unit::of_folder(child, inside, self.declared, false)
    }

    fn absorb(&mut self, other: Unit<'a>) {
        self.files.extend(other.files);
        self.anchors.extend(other.anchors);
        self.declared |= other.declared;
        self.members += other.members;
    }

    /// Whether it is an undeclared top-level folder's unit, which may be gathered.
    fn gatherable(&self) -> bool {
        self.kind == Kind::Folder
            && !self.declared
            && self.anchors.len() == 1
            && is_top_level(&self.anchors[0])
    }

    fn name(&self) -> String {
        match self.kind {
            Kind::Root => "Root files".into(),
            Kind::Small => format!("{} small folders", self.members),
            Kind::Merged if self.title.is_empty() => format!("{} top-level parts", self.members),
            _ => folder_title(&self.title),
        }
    }

    fn id_from(&self) -> String {
        match self.kind {
            Kind::Root => "root-files".into(),
            Kind::Small => "small-folders".into(),
            Kind::Merged if self.title.is_empty() => "top-level-parts".into(),
            _ => self.title.clone(),
        }
    }
}

fn is_top_level(folder: &str) -> bool {
    let name = folder.trim_end_matches('/');
    !name.is_empty() && !name.contains('/')
}

fn counted(units: &[Unit]) -> usize {
    units.iter().filter(|u| !u.copy).count()
}

/// The parts of the repository whose tracked files are `files`, cut from its `code` (tests included), around the `declared` folders
/// and with the top-level folders in `copies` never split.
pub(super) fn parts(
    files: &[String],
    code: &[&str],
    declared: &[String],
    copies: &BTreeSet<String>,
) -> Vec<Part> {
    let mut units = start(code, declared, copies);
    split_big(&mut units);
    if counted(&units) > TARGET_PARTS {
        gather_small(&mut units);
    }
    hold_ceiling(&mut units);
    let tree = Tree::of(files, &units);
    let mut parts: Vec<Part> = units
        .iter()
        .enumerate()
        .map(|(at, unit)| Part {
            id_from: unit.id_from(),
            name: unit.name(),
            paths: tree.paths_of(&units, at),
        })
        .collect();
    parts.sort_by(|a, b| a.paths.cmp(&b.paths));
    parts
}

/// The units to start from: each declared boundary; each top-level folder's code outside them, but not a folder placed off by name;
/// the root's code.
fn start<'a>(code: &[&'a str], declared: &[String], copies: &BTreeSet<String>) -> Vec<Unit<'a>> {
    // A copy below the top level is a unit of its own, which takes its code from whoever would own it. The outermost counts, and
    // one in a folder placed off by name stays with it.
    let mut nested: Vec<&String> = Vec::new();
    for copy in copies.iter().filter(|c| !is_top_level(c)) {
        let top = copy.split('/').next().unwrap_or("").to_lowercase();
        if !OFF_NAMES.contains(&top.as_str())
            && !nested.iter().any(|n| copy.starts_with(n.as_str()))
        {
            nested.push(copy);
        }
    }
    let mut units: Vec<Unit> = Vec::new();
    let mut rest: Vec<&'a str> = code.to_vec();
    for copy in nested {
        let (held, others): (Vec<&str>, Vec<&str>) =
            rest.iter().partition(|f| f.starts_with(copy.as_str()));
        rest = others;
        if !held.is_empty() {
            units.push(Unit::of_folder(copy, held, false, true));
        }
    }
    let code = rest.as_slice();
    units.extend(declared.iter().map(|folder| {
        let held = code
            .iter()
            .copied()
            .filter(|f| f.starts_with(folder.as_str()));
        Unit::of_folder(folder, held.collect(), true, false)
    }));
    let mut by_folder: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut root: Vec<&str> = Vec::new();
    for file in code
        .iter()
        .copied()
        .filter(|f| !declared.iter().any(|d| f.starts_with(d.as_str())))
    {
        match file.split_once('/') {
            Some((top, _)) => by_folder.entry(top).or_default().push(file),
            None => root.push(file),
        }
    }
    for (top, held) in by_folder {
        if !OFF_NAMES.contains(&top.to_lowercase().as_str()) {
            let folder = format!("{top}/");
            let copy = copies.contains(&folder);
            units.push(Unit::of_folder(&folder, held, false, copy));
        }
    }
    if !root.is_empty() {
        units.push(Unit {
            files: root,
            anchors: vec![String::new()],
            base: String::new(),
            title: String::new(),
            kind: Kind::Root,
            declared: false,
            copy: false,
            members: 1,
        });
    }
    units
}

/// While there are fewer units than the target, the heaviest unit with a subfolder to split gives its largest one its own unit.
fn split_big(units: &mut Vec<Unit>) {
    while counted(units) < TARGET_PARTS {
        let pick = units
            .iter()
            .enumerate()
            .filter(|(_, u)| !u.copy)
            .filter_map(|(at, u)| u.biggest_child().map(|(child, _)| (at, child)))
            .max_by_key(|(at, _)| (units[*at].weight(), Reverse(units[*at].base.clone())));
        let Some((at, child)) = pick else { return };
        let before = units.len();
        let made = units[at].split_off(&child);
        units.push(made);
        debug_assert!(units.len() == before + 1, "a split adds one part");
        debug_assert!(!units[at].files.is_empty(), "a split leaves code behind");
    }
}

/// The undeclared top-level folders of one code file join one unit, when at least two do.
fn gather_small(units: &mut Vec<Unit>) {
    let small: Vec<usize> = (0..units.len())
        .filter(|&at| units[at].gatherable() && !units[at].copy && units[at].size() == 1)
        .collect();
    if small.len() >= 2 {
        gather(units, small, None, || fresh(Kind::Small, String::new()));
    }
}

fn fresh<'a>(kind: Kind, title: String) -> Unit<'a> {
    Unit {
        files: Vec::new(),
        anchors: Vec::new(),
        base: title.clone(),
        title,
        kind,
        declared: false,
        copy: false,
        members: 0,
    }
}

/// Merges the units at `picks` into the one at `into`, or into a `new` one.
fn gather<'a>(
    units: &mut Vec<Unit<'a>>,
    picks: Vec<usize>,
    into: Option<usize>,
    new: impl FnOnce() -> Unit<'a>,
) {
    let mut all: BTreeSet<usize> = picks.into_iter().collect();
    all.extend(into);
    let mut taken: BTreeMap<usize, Unit> =
        all.iter().rev().map(|&at| (at, units.remove(at))).collect();
    let mut gathered = match into.and_then(|at| taken.remove(&at)) {
        Some(unit) => unit,
        None => new(),
    };
    for (_, unit) in taken {
        gathered.absorb(unit);
    }
    units.push(gathered);
}

/// While the count passes the ceiling: the smallest undeclared top-level unit joins "N small folders" (made of the two smallest
/// when there is none); when none is left to join, the two smallest siblings under one parent merge.
fn hold_ceiling(units: &mut Vec<Unit>) {
    while units.len() > CEILING_PARTS {
        let before = units.len();
        let mut loose: Vec<usize> = (0..units.len())
            .filter(|&at| units[at].gatherable())
            .collect();
        loose.sort_by_key(|&at| (units[at].size(), units[at].anchors[0].clone()));
        let small = units.iter().position(|u| u.kind == Kind::Small);
        match (small, loose.len()) {
            (Some(_), 1..) => gather(units, loose[..1].to_vec(), small, || {
                fresh(Kind::Small, String::new())
            }),
            (None, 2..) => gather(units, loose[..2].to_vec(), None, || {
                fresh(Kind::Small, String::new())
            }),
            _ => merge_siblings(units),
        }
        debug_assert!(units.len() < before, "a merge lowers the count");
    }
}

/// The folder above `folder`, `""` at the top.
fn parent(folder: &str) -> String {
    folder
        .trim_end_matches('/')
        .rsplit_once('/')
        .map_or(String::new(), |(above, _)| format!("{above}/"))
}

/// Merges the two smallest siblings under one parent, into a unit named after the parent, or into the parent's own. Siblings are the
/// units whose first anchors share a parent; with none, the parents are lifted one folder until some do.
fn merge_siblings(units: &mut Vec<Unit>) {
    let mut keys: Vec<(usize, String)> = (0..units.len())
        .filter(|&at| units[at].kind != Kind::Root)
        .map(|at| (at, parent(&units[at].anchors[0])))
        .collect();
    let (key, pair) = loop {
        let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (at, key) in &keys {
            groups.entry(key).or_default().push(*at);
        }
        let best = groups
            .into_iter()
            .filter(|(_, held)| held.len() >= 2)
            .map(|(key, mut held)| {
                held.sort_by_key(|&at| (units[at].size(), units[at].anchors[0].clone()));
                held.truncate(2);
                let weight: usize = held.iter().map(|&at| units[at].size()).sum();
                (weight, key.to_string(), held)
            })
            .min_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        if let Some((_, key, pair)) = best {
            break (key, pair);
        }
        for (_, key) in &mut keys {
            *key = parent(key);
        }
    };
    let own = units.iter().position(|u| {
        matches!(u.kind, Kind::Folder | Kind::Merged)
            && (u.anchors.contains(&key) || (u.kind == Kind::Merged && u.title == key))
    });
    let picks: Vec<usize> = pair.into_iter().filter(|&at| Some(at) != own).collect();
    gather(units, picks, own, || fresh(Kind::Merged, key));
}

/// A folder of the repository: the units that own code beneath it, its files and its folders.
#[derive(Default)]
struct Node<'a> {
    owners: BTreeSet<usize>,
    files: Vec<&'a str>,
    folders: BTreeSet<&'a str>,
}

/// The repository's folders with who owns the code in each.
struct Tree<'a> {
    nodes: HashMap<&'a str, Node<'a>>,
}

impl<'a> Tree<'a> {
    fn of(files: &'a [String], units: &[Unit]) -> Self {
        let owner: HashMap<&str, usize> = units
            .iter()
            .enumerate()
            .flat_map(|(at, unit)| unit.files.iter().map(move |f| (*f, at)))
            .collect();
        let mut nodes: HashMap<&str, Node> = HashMap::new();
        nodes.insert("", Node::default());
        for file in files {
            let file = file.as_str();
            let mut above = "";
            for (at, _) in file.match_indices('/') {
                let folder = &file[..=at];
                nodes.entry(above).or_default().folders.insert(folder);
                nodes.entry(folder).or_default();
                above = folder;
            }
            nodes.entry(above).or_default().files.push(file);
            if let Some(&unit) = owner.get(file) {
                for (at, _) in file.match_indices('/') {
                    nodes.entry(&file[..=at]).or_default().owners.insert(unit);
                }
            }
        }
        Tree { nodes }
    }

    /// The unit whose anchor is the closest above `folder`.
    fn region(&self, units: &[Unit], folder: &str) -> Option<usize> {
        (0..units.len())
            .filter(|&at| units[at].kind != Kind::Root)
            .filter_map(|at| {
                let anchor = units[at]
                    .anchors
                    .iter()
                    .filter(|a| folder.starts_with(a.as_str()))
                    .max_by_key(|a| a.len())?;
                Some((anchor.len(), Reverse(at)))
            })
            .max()
            .map(|(_, Reverse(at))| at)
    }

    /// The paths of the unit at `at`: a folder when only its code is beneath it, else its files right in the folders it holds and the
    /// folders under it that it holds.
    fn paths_of(&self, units: &[Unit], at: usize) -> Vec<String> {
        let unit = &units[at];
        if unit.kind == Kind::Root {
            let extensions: BTreeSet<&str> = unit
                .files
                .iter()
                .filter_map(|f| f.rsplit_once('.').map(|(_, e)| e))
                .collect();
            return extensions.into_iter().map(|e| format!("*.{e}")).collect();
        }
        let mut found = BTreeSet::new();
        for anchor in unit.anchors.iter().filter(|a| {
            !unit
                .anchors
                .iter()
                .any(|b| b != *a && a.starts_with(b.as_str()))
        }) {
            self.emit(units, at, anchor, &mut found);
        }
        found.into_iter().collect()
    }

    fn emit(&self, units: &[Unit], at: usize, folder: &str, found: &mut BTreeSet<String>) {
        let node = &self.nodes[folder];
        if node.owners.is_empty() {
            if self.region(units, folder) == Some(at) {
                found.insert(folder.to_string());
            }
        } else if node.owners.len() == 1 && node.owners.contains(&at) {
            found.insert(folder.to_string());
        } else if node.owners.contains(&at) {
            if self.region(units, folder) == Some(at) {
                found.extend(node.files.iter().map(|f| (*f).to_string()));
            }
            for sub in &node.folders {
                self.emit(units, at, sub, found);
            }
        }
    }
}
