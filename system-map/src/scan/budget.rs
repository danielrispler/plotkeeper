//! The part budget of the free scan (#1403, "Stage 2"): the scan's code is cut into **units**, which become the parts. Declared
//! boundaries, the code of each top-level folder and the root's code start as units; the biggest unit with a subfolder of code gives
//! that subfolder its own unit while there are fewer than [`TARGET_PARTS`], an example folder staying whole; above the target the
//! one-file folders gather in one unit; past [`CEILING_PARTS`] the smallest gather until the count is held.
//!
//! A unit owns code files (tests included). Its parts' paths are worked out last, from who owns the code in each folder, so no two
//! parts' paths overlap and no code file is left out.

use std::{
    cmp::{Ordering, Reverse},
    collections::{BTreeMap, BTreeSet, HashMap},
};

use super::{OFF_NAMES, folder_title, is_test};

/// The count of parts the scan splits up to.
const TARGET_PARTS: usize = 15;
/// The most parts the scan proposes: it keeps the page's layout of hugo's map, about 180 links, under 300 ms (#1409).
const CEILING_PARTS: usize = 28;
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
    /// Its count of code files, tests apart, kept with `files`: the merges past the ceiling compare it over and over.
    size: usize,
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
    /// Split off as an example folder ([`in_examples`]): never split further.
    example: bool,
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
            size: size_of(&files),
            files,
            anchors: vec![base.to_string()],
            base: base.to_string(),
            title: base.to_string(),
            kind: Kind::Folder,
            declared,
            copy,
            example: false,
            members: 1,
        };
        unit.descend();
        unit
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

    /// Its largest subfolder of at least [`MIN_PART_FILES`] code files, tests apart, ties by path.
    fn biggest_child(&self) -> Option<String> {
        if self.example {
            return None;
        }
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
            .map(|(child, _)| format!("{}{child}/", self.base))
    }

    /// What it weighs when the target is spent: its size, a declared boundary counting half.
    fn weight(&self) -> usize {
        self.size * if self.declared { 1 } else { 2 }
    }

    /// Splits `child` off: a unit of its own, while this one keeps its name and the rest. A remainder whose code all sits in one
    /// subfolder takes that subfolder's base and name.
    fn split_off(&mut self, child: &str) -> Unit<'a> {
        let (inside, outside): (Vec<&str>, Vec<&str>) =
            self.files.iter().partition(|f| f.starts_with(child));
        self.size = size_of(&outside);
        self.files = outside;
        if let Some(next) = self.only_child() {
            self.title.clone_from(&next);
            self.base = next;
            self.descend();
            self.example = in_examples(&self.base);
        }
        let mut unit = Unit::of_folder(child, inside, self.declared, false);
        unit.example = in_examples(&unit.base);
        unit
    }

    fn absorb(&mut self, other: Unit<'a>) {
        self.files.extend(other.files);
        self.size += other.size;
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
            Kind::Small => counted_name(self.members, SMALL),
            Kind::Merged if self.title.is_empty() => counted_name(self.members, TOP_LEVEL),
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

/// The fixed names of the gathered parts, after their count of folders.
const SMALL: &str = "small folders";
const TOP_LEVEL: &str = "top-level parts";

fn counted_name(n: usize, words: &str) -> String {
    let words = if n == 1 {
        &words[..words.len() - 1]
    } else {
        words
    };
    format!("{n} {words}")
}

/// The name of a part whose paths were `before` and are now `after`, when it is still "N small folders" or "N top-level parts" with
/// the count of `before` and that count changed. A name the person or a writer gave stays: none.
pub fn recounted<'a>(
    name: &str,
    before: impl Iterator<Item = &'a str>,
    after: impl Iterator<Item = &'a str>,
) -> Option<String> {
    let was = top_folders(before);
    let words = [SMALL, TOP_LEVEL]
        .into_iter()
        .find(|words| name == counted_name(was, words))?;
    let now = top_folders(after);
    (now > 0 && now != was).then(|| counted_name(now, words))
}

fn top_folders<'a>(paths: impl Iterator<Item = &'a str>) -> usize {
    let tops: BTreeSet<&str> = paths
        .filter_map(|p| p.split_once('/'))
        .map(|(top, _)| top)
        .collect();
    tops.len()
}

/// Folder names below the top level that say demo code; [`OFF_NAMES`] places the top-level ones.
const EXAMPLES: &[&str] = &[
    "example", "examples", "demo", "demos", "sample", "samples", "fixture", "fixtures",
];

/// Whether `folder` is, or is inside, a folder of examples below the top level (`src/example/`). The names of a JVM package, below
/// `com`, `org` or a source root such as `src/main/java`, say nothing: Spring's starter puts a whole app in `com/example/demo/`.
fn in_examples(folder: &str) -> bool {
    let mut in_src = false;
    folder
        .split('/')
        .map(str::to_lowercase)
        .take_while(|name| {
            in_src |= name == "src";
            let root = in_src && ["java", "kotlin", "scala", "groovy"].contains(&name.as_str());
            !root && name != "com" && name != "org"
        })
        .skip(1)
        .any(|name| EXAMPLES.contains(&name.as_str()))
}

/// How many of `files` are no tests.
fn size_of(files: &[&str]) -> usize {
    files.iter().filter(|f| !is_test(f)).count()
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
/// the root's code. When none of them would hold code that stays on the map, tests apart (an unticked copy is left off unless the
/// person keeps it), the folders placed off by name are the repository's code, so they start as units too.
fn start<'a>(code: &[&'a str], declared: &[String], copies: &BTreeSet<String>) -> Vec<Unit<'a>> {
    let units = start_without(OFF_NAMES, code, declared, copies);
    let stays =
        |unit: &Unit| unit.size > 0 && !copies.iter().any(|copy| unit.anchors[0].starts_with(copy));
    if units.iter().any(stays) {
        units
    } else {
        start_without(&[], code, declared, copies)
    }
}

/// The units to start from, the code of the top-level folders named in `off` left out unless a declared boundary holds it.
fn start_without<'a>(
    off: &[&str],
    code: &[&'a str],
    declared: &[String],
    copies: &BTreeSet<String>,
) -> Vec<Unit<'a>> {
    let is_off = |top: &str| off.contains(&top.to_lowercase().as_str());
    let mut units: Vec<Unit> = Vec::new();
    let mut rest: Vec<&'a str> = code.to_vec();
    // A copy below the top level is a unit of its own, which takes its code from whoever would own it: the outermost first, as they
    // are in order. One in a folder placed off by name stays with it.
    for copy in copies
        .iter()
        .filter(|c| !is_top_level(c) && !is_off(c.split('/').next().unwrap_or("")))
    {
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
        if !is_off(top) {
            let folder = format!("{top}/");
            let copy = copies.contains(&folder);
            units.push(Unit::of_folder(&folder, held, false, copy));
        }
    }
    if !root.is_empty() {
        units.push(Unit {
            size: size_of(&root),
            files: root,
            anchors: vec![String::new()],
            base: String::new(),
            title: String::new(),
            kind: Kind::Root,
            declared: false,
            copy: false,
            example: false,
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
            .filter_map(|(at, u)| u.biggest_child().map(|child| (at, child)))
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
        .filter(|&at| units[at].gatherable() && !units[at].copy && units[at].size == 1)
        .collect();
    if small.len() >= 2 {
        gather(units, small, None, || fresh(Kind::Small, String::new()));
    }
}

fn fresh<'a>(kind: Kind, title: String) -> Unit<'a> {
    Unit {
        files: Vec::new(),
        size: 0,
        anchors: Vec::new(),
        base: title.clone(),
        title,
        kind,
        declared: false,
        copy: false,
        example: false,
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
        loose.sort_by(|&a, &b| smaller(&units[a], &units[b]));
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

/// The order the ceiling gathers in: by size, ties by path.
fn smaller(a: &Unit, b: &Unit) -> Ordering {
    (a.size, &a.anchors[0]).cmp(&(b.size, &b.anchors[0]))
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
                held.sort_by(|&a, &b| smaller(&units[a], &units[b]));
                held.truncate(2);
                let weight: usize = held.iter().map(|&at| units[at].size).sum();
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
