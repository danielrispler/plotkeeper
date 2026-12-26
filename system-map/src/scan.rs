//! The free scan: a repository's first map proposed from its folders and build manifests, with no model (spec #753,
//! "The free scan"). It lists the tracked files and reads only manifests and Go files, never an import.
//!
//! The rule is the part budget (`budget.rs`, #1403): declared boundaries (the members of a tracked workspace manifest, each folder
//! holding a Go `package main` and each .NET project's folder), the code of each top-level folder and the root's code are cut into
//! parts by size; the scan reports the loose files (code or not) and tests no part owns, and lists the folders that look like
//! reference copies.

mod budget;

pub use budget::recounted;

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    path::Path,
};

use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    extract::{Repo, dotnet_reads_source, folder_of, is_project_file, registry::EXTRACTORS},
    pattern::{covers, segment_matches},
};

/// What the scan proposes.
#[derive(Debug, Serialize)]
pub struct Scan {
    /// A version 2 map: ids, `paths`, `tier: "core"`, `holds: []`, placeholder text, the detected extractors and the
    /// ticked ignore candidates in `ignored`.
    pub map: Value,
    /// Folders that look like copies or vendored code, ticked when the scan is sure.
    pub ignore_candidates: Vec<IgnoreCandidate>,
    /// Tracked files no part owns and no ignored folder holds, code or not, tests apart.
    pub loose_files: Vec<String>,
    /// Test files no part owns and no ignored folder holds.
    pub loose_tests: Vec<String>,
    /// Languages of the code (tests apart) that an extractor reads, so the scan's links cover them.
    pub read_languages: Vec<String>,
    /// Languages of the parts' code that no extractor reads.
    pub unread_languages: Vec<String>,
    /// Where each loose folder goes, and why (spec #1092, "Placement"): one per top-level folder of loose files and tests, the
    /// root's own files as `""`, then one per copy the scan asks about.
    pub placements: Vec<FolderPlacement>,
    /// What the scan saw and did not recognise when it proposes no part, the most files first (#1403, "No part"); else empty.
    pub unrecognised: Vec<Unrecognised>,
}

/// A folder of files the scan does not recognise as code.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unrecognised {
    /// The top-level folder with its trailing slash, `""` for the root's own files: a [`FolderPlacement`]'s.
    pub folder: String,
    /// The extension most of them have, with no dot.
    pub extension: String,
    /// How many files have it.
    pub count: usize,
}

/// Where the placement rule puts a folder of loose files (`placements` in [`Scan`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FolderPlacement {
    /// The top-level folder with its trailing slash, `""` for the root's own files, or the folder of a copy.
    pub folder: String,
    /// The loose files and tests it places.
    pub files: Vec<String>,
    /// Off the map, a new part, or kept as scanned.
    pub place: Place,
    /// One line saying why.
    pub reason: String,
    /// Whether a part's path is inside the folder, so leaving it off leaves out its files, not the folder.
    pub holds_parts: bool,
    /// Whether it is a folder the scan asks about as a copy, left off by ignoring it.
    pub copy: bool,
}

/// Where a placement puts its files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// Off the map.
    Off,
    /// A new part of their own.
    New,
    /// Keep the candidate as scanned.
    Keep,
}

/// A folder that may be a reference copy.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IgnoreCandidate {
    /// The folder, with its trailing slash.
    pub path: String,
    /// Whether the scan is sure enough to ignore it already.
    pub ticked: bool,
}

/// Scans the repository at `root`.
///
/// # Errors
/// When git cannot list the tracked files.
pub fn scan(root: &Path) -> Result<Scan, String> {
    let files = crate::tracked_files(root)?;
    Ok(scan_files(root, &files))
}

/// The languages the scan knows by file extension.
const LANGUAGES: &[(&str, &str)] = &[
    ("ts", "TypeScript"),
    ("tsx", "TypeScript"),
    ("mts", "TypeScript"),
    ("cts", "TypeScript"),
    ("js", "JavaScript"),
    ("jsx", "JavaScript"),
    ("mjs", "JavaScript"),
    ("cjs", "JavaScript"),
    ("go", "Go"),
    ("py", "Python"),
    ("rs", "Rust"),
    ("dart", "Dart"),
    ("java", "Java"),
    ("kt", "Kotlin"),
    ("php", "PHP"),
    ("cs", "C#"),
    ("rb", "Ruby"),
    ("swift", "Swift"),
    ("c", "C"),
    ("h", "C"),
    ("cpp", "C++"),
    ("cc", "C++"),
    ("hpp", "C++"),
    ("cxx", "C++"),
    ("c++", "C++"),
    ("hh", "C++"),
    ("hxx", "C++"),
    ("h++", "C++"),
    ("inl", "C++"),
    ("ipp", "C++"),
    ("tcc", "C++"),
    ("sql", "SQL"),
    ("sh", "Shell"),
    ("proto", "Protobuf"),
    ("html", "HTML"),
    ("css", "CSS"),
    ("vue", "Vue"),
    ("svelte", "Svelte"),
    ("scala", "Scala"),
    ("ex", "Elixir"),
    ("exs", "Elixir"),
    ("erl", "Erlang"),
    ("hrl", "Erlang"),
    ("lua", "Lua"),
    ("zig", "Zig"),
    ("hs", "Haskell"),
    ("ml", "OCaml"),
    ("mli", "OCaml"),
    ("clj", "Clojure"),
    ("cljs", "Clojure"),
    ("cljc", "Clojure"),
    ("fs", "F#"),
    ("fsi", "F#"),
    ("fsx", "F#"),
    ("groovy", "Groovy"),
    ("pl", "Perl"),
    ("pm", "Perl"),
    ("r", "R"),
    ("R", "R"),
    ("jl", "Julia"),
    ("nim", "Nim"),
    ("cr", "Crystal"),
    ("gleam", "Gleam"),
    ("elm", "Elm"),
    ("m", "Objective-C"),
    ("mm", "Objective-C"),
    ("vb", "Visual Basic"),
    ("ps1", "PowerShell"),
    ("psm1", "PowerShell"),
    ("sol", "Solidity"),
    ("astro", "Astro"),
];

fn language(file: &str) -> Option<&'static str> {
    let ext = file.rsplit_once('.')?.1;
    LANGUAGES.iter().find(|(e, _)| *e == ext).map(|(_, l)| *l)
}

/// Extensions, lowercased, of text, data, images and lockfiles: a folder of these alone is not code in an unknown language.
const NOT_CODE: &[&str] = &[
    "md", "mdx", "markdown", "rst", "adoc", "txt", "text", "json", "jsonc", "json5", "jsonl",
    "yaml", "yml", "toml", "png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "ico", "bmp",
    "lock", "lockb", "sum",
];

/// The extension of a file that may be code in a language the scan does not know: none for a hidden file, a file with no
/// extension, code the scan knows, and [`NOT_CODE`].
fn unknown_extension(file: &str) -> Option<&str> {
    if is_hidden(file) || language(file).is_some() {
        return None;
    }
    let name = file.rsplit('/').next()?;
    let (_, extension) = name.rsplit_once('.')?;
    (!extension.is_empty() && !NOT_CODE.contains(&extension.to_lowercase().as_str()))
        .then_some(extension)
}

fn is_hidden(file: &str) -> bool {
    file.split('/').any(|part| part.starts_with('.'))
}

/// Whether `file` is code the scan proposes parts from: in a language it knows, in no hidden folder.
pub fn is_code(file: &str) -> bool {
    language(file).is_some() && !is_hidden(file)
}

/// Whether `file` is a test: in a folder of tests, or named as one.
pub fn is_test(file: &str) -> bool {
    let (dirs, name) = file.rsplit_once('/').map_or(("", file), |(d, n)| (d, n));
    dirs.split('/').any(|d| {
        matches!(
            d,
            "__tests__" | "tests" | "test" | "spec" | "specs" | "__mocks__"
        )
    }) || name.contains(".test.")
        || name.contains(".spec.")
        || name.contains("_test.")
        || name.starts_with("test_")
}

/// Whether `file` is in `folder` (which ends in a slash).
fn under(file: &str, folder: &str) -> bool {
    file.starts_with(folder)
}

/// A folder name the scan treats as vendored without asking.
pub fn is_vendor_folder(name: &str) -> bool {
    ["vendor", "third_party", "third-party"]
        .iter()
        .any(|vendor| name.eq_ignore_ascii_case(vendor))
}

/// The folder a reference copy would be, when `name` says so: `Some(true)` when the scan is sure.
fn reference_copy(name: &str) -> Option<bool> {
    if is_vendor_folder(name) {
        return Some(true);
    }
    let lower = name.to_lowercase();
    let named = matches!(lower.as_str(), "external" | "deps")
        || ["copy", "reference", "snapshot"]
            .iter()
            .any(|word| lower.contains(word));
    named.then_some(false)
}

/// A file read from the working tree, never through a symlink.
fn read_regular(root: &Path, file: &str) -> Option<String> {
    let path = root.join(file);
    fs::symlink_metadata(&path).ok()?.is_file().then_some(())?;
    fs::read_to_string(path).ok()
}

/// The workspace member patterns the root manifests tracked in `files` list, each with the manifest a member must hold, and
/// the patterns they exclude.
fn workspace_patterns(root: &Path, files: &[String]) -> (Vec<(String, &'static str)>, Vec<String>) {
    let (mut include, mut exclude) = (Vec::new(), Vec::new());
    let mut add = |pattern: &str, manifest: &'static str| {
        let pattern = pattern
            .trim()
            .trim_start_matches("./")
            .trim_end_matches('/');
        match pattern.strip_prefix('!') {
            Some(rest) => exclude.push(rest.trim_start_matches("./").trim_end_matches('/').into()),
            None if !pattern.is_empty() => include.push((pattern.to_string(), manifest)),
            None => {}
        }
    };
    let has = |name: &str| files.iter().any(|f| f == name);
    if has("package.json")
        && let Some(text) = read_regular(root, "package.json")
        && let Ok(json) = serde_json::from_str::<Value>(&text)
    {
        let list = match &json["workspaces"] {
            Value::Array(list) => Some(list),
            Value::Object(object) => object.get("packages").and_then(Value::as_array),
            _ => None,
        };
        for pattern in list.into_iter().flatten().filter_map(Value::as_str) {
            add(pattern, "package.json");
        }
    }
    if has("pnpm-workspace.yaml")
        && let Some(text) = read_regular(root, "pnpm-workspace.yaml")
    {
        let mut in_packages = false;
        for line in text.lines() {
            if line.trim_end() == "packages:" {
                in_packages = true;
            } else if in_packages {
                let item = line.trim_start().strip_prefix('-');
                match item {
                    Some(item) => add(item.trim().trim_matches(['\'', '"']), "package.json"),
                    None if line.starts_with(char::is_whitespace) || line.trim().is_empty() => {}
                    None => in_packages = false,
                }
            }
        }
    }
    if has("go.work")
        && let Some(text) = read_regular(root, "go.work")
    {
        let mut in_block = false;
        for line in text.lines().map(str::trim) {
            if in_block {
                if line == ")" {
                    in_block = false;
                } else {
                    add(line, "go.mod");
                }
            } else if let Some(rest) = line.strip_prefix("use") {
                let rest = rest.trim();
                if rest == "(" {
                    in_block = true;
                } else {
                    add(rest, "go.mod");
                }
            }
        }
    }
    if has("Cargo.toml")
        && let Some(text) = read_regular(root, "Cargo.toml")
        && let Ok(toml) = toml::from_str::<toml::Value>(&text)
    {
        let members = toml.get("workspace").and_then(|w| w.get("members"));
        for pattern in members.and_then(|m| m.as_array()).into_iter().flatten() {
            if let Some(pattern) = pattern.as_str() {
                add(pattern, "Cargo.toml");
            }
        }
    }
    (include, exclude)
}

/// The folders of `dirs` that the member `pattern` names.
fn matching(dirs: &BTreeSet<String>, pattern: &str) -> Vec<String> {
    let segments: Vec<&str> = pattern.split('/').collect();
    dirs.iter()
        .filter(|dir| {
            let parts: Vec<&str> = dir.trim_end_matches('/').split('/').collect();
            parts.len() == segments.len()
                && parts
                    .iter()
                    .zip(&segments)
                    .all(|(part, pattern)| segment_matches(pattern, part))
        })
        .cloned()
        .collect()
}

/// Every folder, with its trailing slash, that holds one of `files` at any depth.
fn folders_of<'a>(files: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    let mut dirs = BTreeSet::new();
    for file in files {
        for (at, _) in file.match_indices('/') {
            dirs.insert(file[..=at].to_string());
        }
    }
    dirs
}

/// The child folders of `prefix` among `files`, each with its file count.
fn children<'a>(prefix: &str, files: impl Iterator<Item = &'a str>) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for file in files {
        if let Some(rest) = file.strip_prefix(prefix)
            && let Some((first, _)) = rest.split_once('/')
        {
            *found.entry(format!("{prefix}{first}/")).or_insert(0) += 1;
        }
    }
    found
}

/// Whether the Go tool leaves `file`'s folder out: a `testdata` or `vendor` folder, or one starting with `_` or `.`, as
/// `go-imports` does.
fn go_looks_away(file: &str) -> bool {
    file.split('/')
        .any(|e| e == "testdata" || e == "vendor" || e.starts_with(['_', '.']))
}

/// The boundaries .NET projects declare: the folders over `code` (tests apart) that hold a tracked project file, the innermost where
/// one holds another, and none under a top-level folder placed off by name ([`OFF_NAMES`]).
fn dotnet_projects(files: &[String], code: &[&str]) -> Vec<String> {
    let dirs = folders_of(code.iter().copied().filter(|f| !is_test(f)));
    let projects: BTreeSet<&str> = files
        .iter()
        .filter(|file| is_project_file(file))
        .map(|file| folder_of(file))
        .filter(|folder| dirs.contains(*folder))
        .filter(|folder| {
            let top = folder.split('/').next().unwrap_or("");
            !OFF_NAMES.contains(&top.to_lowercase().as_str())
        })
        .collect();
    projects
        .iter()
        .filter(|p| !projects.iter().any(|o| o != *p && under(o, p)))
        .map(ToString::to_string)
        .collect()
}

/// The boundaries declared by a tracked workspace manifest (its members) and by Go `main` packages (their folders).
fn boundaries_of(root: &Path, files: &[String], pool: &[&str]) -> BTreeSet<String> {
    let (include, exclude) = workspace_patterns(root, files);
    let dirs = folders_of(pool.iter().copied());
    let excluded: BTreeSet<String> = exclude.iter().flat_map(|p| matching(&dirs, p)).collect();
    let tracked: &HashSet<&str> = &files.iter().map(String::as_str).collect();
    let mut declared: BTreeSet<String> = include
        .iter()
        .flat_map(|(p, manifest)| {
            matching(&dirs, p)
                .into_iter()
                .filter(move |d| tracked.contains(format!("{d}{manifest}").as_str()))
        })
        .filter(|d| !excluded.contains(d))
        .collect();
    for file in pool {
        if file.ends_with(".go")
            && !go_looks_away(file)
            && let Some((dir, _)) = file.rsplit_once('/')
            && read_regular(root, file).is_some_and(|text| {
                text.lines()
                    .any(|l| l.trim() == "package main" || l.starts_with("package main "))
            })
        {
            declared.insert(format!("{dir}/"));
        }
    }
    declared
}

/// The folders of `declared` inside no other.
fn outermost(declared: &BTreeSet<String>) -> Vec<String> {
    declared
        .iter()
        .filter(|d| !declared.iter().any(|o| o != *d && under(d, o)))
        .cloned()
        .collect()
}

/// Notes the reference copies among the child folders of `prefix`: each is a candidate, and ticked when the scan is sure.
fn note_copies(
    prefix: &str,
    all: &[&str],
    candidates: &mut BTreeMap<String, bool>,
    ticked: &mut Vec<String>,
) {
    for folder in children(prefix, all.iter().copied()).into_keys() {
        let name = folder
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("");
        if let Some(sure) = reference_copy(name)
            && candidates.insert(folder.clone(), sure).is_none()
            && sure
        {
            ticked.push(folder);
        }
    }
}

/// Walks down the folder that holds four fifths of the `pool`'s code (the scan's old descent), noting the reference copies among
/// the folders of each step. It only finds copies, never chooses parts.
fn look_for_nested_copies(
    mut pool: Vec<&str>,
    all: &[&str],
    candidates: &mut BTreeMap<String, bool>,
    ticked: &mut Vec<String>,
) {
    let mut prefix = String::new();
    loop {
        let counts = children(&prefix, pool.iter().copied());
        let top = counts
            .iter()
            .max_by_key(|(path, n)| (**n, Reverse((*path).clone())));
        let Some((path, n)) = top else { return };
        if n * 5 < pool.len() * 4 {
            return;
        }
        prefix.clone_from(path);
        pool.retain(|f| under(f, &prefix));
        note_copies(&prefix, all, candidates, ticked);
        pool.retain(|f| !ticked.iter().any(|t| under(f, t)));
        if children(&prefix, pool.iter().copied()).is_empty() {
            return;
        }
    }
}

/// The build manifests that mark a folder as built on its own.
const MANIFESTS: &[&str] = &[
    "package.json",
    "go.mod",
    "Cargo.toml",
    "pubspec.yaml",
    "pyproject.toml",
    "setup.py",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "composer.json",
    "Gemfile",
];

/// The top-level folders that look like reference copies though no name says so: a folder holding at least a fifth of the
/// code, with no build manifest at any depth, that no code file outside it names, beside at least a fifth of the code outside
/// it. A folder holding more is the repository's own code, which too little code is left to name (#1356). Only in a repository that tracks a
/// manifest somewhere, since with none every folder would qualify. "Names" is a text search of the code files outside the
/// folder for its folder name, not the extractors, which need a map to run.
fn unbuilt_unimported(
    root: &Path,
    files: &[String],
    code: &[&str],
    known: &BTreeMap<String, bool>,
) -> Vec<String> {
    let is_manifest = |f: &str| {
        let name = f.rsplit('/').next().unwrap_or(f);
        MANIFESTS.contains(&name) || is_project_file(name)
    };
    if !files.iter().any(|f| is_manifest(f) && !is_hidden(f)) {
        return vec![];
    }
    let mut found = Vec::new();
    for (folder, count) in children("", code.iter().copied()) {
        if known.contains_key(&folder)
            || count * 5 < code.len()
            || (code.len() - count) * 5 < code.len()
            || files.iter().any(|f| under(f, &folder) && is_manifest(f))
        {
            continue;
        }
        let name = folder.trim_end_matches('/');
        let named = code
            .iter()
            .filter(|f| !under(f, &folder))
            .any(|f| read_regular(root, f).is_some_and(|text| text.contains(name)));
        if !named {
            found.push(folder);
        }
    }
    found
}

/// The languages of a scan's code (tests apart): those an extractor reads, and those none does.
struct Languages {
    read: Vec<String>,
    unread: Vec<String>,
}

/// The extractors that detect a file they read, and the languages of the code (tests apart), read and not: an unread one only when a
/// part owns a file of it (`owned`), since what is off the map is not missing its links.
fn readers(
    root: &Path,
    files: &[String],
    code: &[&str],
    ticked: &[String],
    owned: impl Fn(&str) -> bool,
) -> (Vec<&'static str>, Languages) {
    let ignored = |f: &str| ticked.iter().any(|t| under(f, t));
    let repo = Repo::new(root, files, ignored);
    let extractors: Vec<&'static str> = EXTRACTORS
        .iter()
        .filter(|e| e.detect(&repo))
        .map(|e| e.name())
        .collect();
    // A language is read when an extractor reads any of its files, or `dotnet-projects` reads a project file; else unread.
    let (mut read, mut seen) = (BTreeSet::new(), BTreeSet::new());
    for file in code.iter().filter(|f| !is_test(f) && !ignored(f)) {
        if let Some(language) = language(file) {
            if !seen.contains(language) && owned(file) {
                seen.insert(language);
            }
            if EXTRACTORS.iter().any(|e| e.reads(file))
                || dotnet_reads_source(file, |name| extractors.contains(&name))
            {
                read.insert(language);
            }
        }
    }
    let unread: BTreeSet<&str> = seen.difference(&read).copied().collect();
    let list = |set: BTreeSet<&str>| set.into_iter().map(String::from).collect();
    (
        extractors,
        Languages {
            read: list(read),
            unread: list(unread),
        },
    )
}

/// The scan of the repository at `root` whose tracked files are `files`, in any order.
pub fn scan_files(root: &Path, files: &[String]) -> Scan {
    let code: Vec<&str> = files
        .iter()
        .map(String::as_str)
        .filter(|f| is_code(f))
        .collect();
    let all: Vec<&str> = files
        .iter()
        .map(String::as_str)
        .filter(|f| !is_hidden(f))
        .collect();

    // Reference copies, among the top-level folders and, with no workspace member or Go program, at each step of the walk below.
    let mut candidates: BTreeMap<String, bool> = BTreeMap::new();
    let mut ticked: Vec<String> = Vec::new();
    note_copies("", &all, &mut candidates, &mut ticked);

    let in_play = |file: &str, ticked: &[String]| !ticked.iter().any(|t| under(file, t));
    let playing_now = |ticked: &[String]| -> Vec<&str> {
        code.iter()
            .copied()
            .filter(|f| in_play(f, ticked))
            .collect()
    };
    let pool: Vec<&str> = playing_now(&ticked)
        .into_iter()
        .filter(|f| !is_test(f))
        .collect();
    let mut declared = boundaries_of(root, files, &pool);
    if declared.is_empty() {
        look_for_nested_copies(pool, &all, &mut candidates, &mut ticked);
    }
    let playing = playing_now(&ticked);
    // After the walk, so a repository whose only boundaries are .NET projects still has its nested copies found.
    declared.extend(dotnet_projects(files, &playing));
    let declared = outermost(&declared);

    let unbuilt = unbuilt_unimported(root, files, &code, &candidates);
    candidates.extend(unbuilt.into_iter().map(|folder| (folder, false)));
    let copies: BTreeSet<String> = candidates
        .iter()
        .filter(|(_, sure)| !**sure)
        .map(|(folder, _)| folder.clone())
        .collect();
    // A ticked folder's files are no part's, the ones that are no code included.
    let in_play_files: Vec<String> = files
        .iter()
        .filter(|f| in_play(f, &ticked))
        .cloned()
        .collect();
    let parts = budget::parts(&in_play_files, &playing, &declared, &copies);

    // Every tracked file no part owns and no ignored folder holds, code or not, hidden or not: the check asks a home for each,
    // the map file apart, which it ignores with no entry for it.
    let paths: Vec<&str> = parts
        .iter()
        .flat_map(|part| part.paths.iter().map(String::as_str))
        .collect();
    let owned = |file: &str| file == crate::MAP_FILE || paths.iter().any(|p| covers(p, file));
    let loose = |tests: bool| -> Vec<String> {
        files
            .iter()
            .filter(|f| is_test(f) == tests && !owned(f) && in_play(f, &ticked))
            .cloned()
            .collect()
    };
    let (loose_files, loose_tests) = (loose(false), loose(true));

    ticked.sort();
    let (extractors, languages) = readers(root, files, &code, &ticked, owned);

    let map = draft_map(&extractors, &parts, &ticked);
    let ignore_candidates: Vec<IgnoreCandidate> = candidates
        .into_iter()
        .map(|(path, ticked)| IgnoreCandidate { path, ticked })
        .collect();
    let loose = [loose_files.as_slice(), &loose_tests].concat();
    let placements = placements(&map, &loose, &ignore_candidates, files);
    Scan {
        unrecognised: unrecognised(!parts.is_empty(), &placements),
        placements,
        map,
        ignore_candidates,
        loose_files,
        loose_tests,
        read_languages: languages.read,
        unread_languages: languages.unread,
    }
}

/// The top-level folder names that say tooling or examples, not the running system (rule 4 of [`placements`]).
const OFF_NAMES: &[&str] = &[
    "bench",
    "benchmark",
    "benchmarks",
    "example",
    "examples",
    "demo",
    "demos",
    "fixture",
    "fixtures",
    "sample",
    "samples",
    "doc",
    "docs",
    "script",
    "scripts",
    "tool",
    "tools",
];

/// Where the `loose` files and tests of `map` go, by the placement rule (spec #1092, "Placement"): one row per top-level folder,
/// the root's own files as `""`, in folder order, then one per unticked copy among `candidates`, which takes the loose files inside
/// it. The first rule that fits a row places it:
/// 1. the root's own files go off;
/// 2. a hidden folder goes off;
/// 3. a folder with no code goes off;
/// 4. a folder named like tooling or examples ([`OFF_NAMES`]) goes off, even when it holds a part's path: its leftover files are
///    left off by their own paths, `holds_parts` says so;
/// 5. any other folder that holds a part's path has its leftover code made a new part;
/// 6. any other code becomes a new part;
/// 7. keep a suspected copy with tracked code on the map.
///
/// Code here is what the scan counts as code ([`is_code`]): a test too, a hidden file not.
#[must_use]
pub fn placements(
    map: &Value,
    loose: &[String],
    candidates: &[IgnoreCandidate],
    tracked: &[String],
) -> Vec<FolderPlacement> {
    let copies: Vec<&IgnoreCandidate> = candidates.iter().filter(|c| !c.ticked).collect();
    let paths: Vec<&str> = map["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|part| part["paths"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    let holds_parts = |folder: &str| paths.iter().any(|path| under(path, folder));
    let mut by_folder: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in loose
        .iter()
        .filter(|f| !copies.iter().any(|c| under(f, &c.path)))
    {
        let folder = file
            .split_once('/')
            .map_or(String::new(), |(top, _)| format!("{top}/"));
        by_folder.entry(folder).or_default().push(file.clone());
    }
    let mut rows: Vec<FolderPlacement> = by_folder
        .into_iter()
        .map(|(folder, mut files)| {
            files.sort();
            let name = folder.trim_end_matches('/');
            let holds = holds_parts(&folder);
            let (place, reason) = if folder.is_empty() {
                (Place::Off, "Config files at the root".to_string())
            } else if name.starts_with('.') {
                (Place::Off, "Hidden folder, not the running system".into())
            } else if !files.iter().any(|f| is_code(f)) {
                (Place::Off, "No code".into())
            } else if OFF_NAMES.contains(&name.to_lowercase().as_str()) {
                (Place::Off, "Not part of the system".into())
            } else if holds {
                (
                    Place::New,
                    format!("Code beside {name}'s parts, so its own part"),
                )
            } else {
                (Place::New, "Code no part holds, so its own part".into())
            };
            FolderPlacement {
                folder,
                files,
                place,
                reason,
                holds_parts: holds,
                copy: false,
            }
        })
        .collect();
    rows.extend(copies.into_iter().map(|copy| {
        let mut files: Vec<String> = loose
            .iter()
            .filter(|f| under(f, &copy.path))
            .cloned()
            .collect();
        files.sort();
        let holds_parts = holds_parts(&copy.path);
        // A part can cover a whole outer copy or include a documents-only folder among its paths.
        let has_code = tracked.iter().any(|file| {
            under(file, &copy.path)
                && is_code(file)
                && !candidates.iter().any(|c| c.ticked && under(file, &c.path))
        });
        let (place, reason) = if has_code {
            (Place::Keep, "May be a copy: leave it out if it is")
        } else {
            (Place::Off, "No code")
        };
        FolderPlacement {
            folder: copy.path.clone(),
            files,
            place,
            reason: reason.into(),
            holds_parts,
            copy: true,
        }
    }));
    rows
}

/// With no part, the folders of `placements` that hold files the scan does not recognise, each with its most common extension (the
/// first of two as common) and its count, the most files first. A copy's row can take no part of its own, so it is left out.
fn unrecognised(has_part: bool, placements: &[FolderPlacement]) -> Vec<Unrecognised> {
    if has_part {
        return Vec::new();
    }
    let mut found: Vec<Unrecognised> = placements
        .iter()
        .filter(|row| !row.copy)
        .filter_map(|row| {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for extension in row.files.iter().filter_map(|f| unknown_extension(f)) {
                *counts.entry(extension).or_default() += 1;
            }
            let (extension, count) = counts
                .into_iter()
                .max_by_key(|(extension, n)| (*n, Reverse(*extension)))?;
            Some(Unrecognised {
                folder: row.folder.clone(),
                extension: extension.to_string(),
                count,
            })
        })
        .collect();
    found.sort_by_key(|each| Reverse(each.count));
    found
}

/// The version 2 map for `parts`, ignoring the `ignored` folders.
fn draft_map(extractors: &[&str], parts: &[budget::Part], ignored: &[String]) -> Value {
    let ids = ids_of(&parts.iter().map(|p| p.id_from.clone()).collect::<Vec<_>>());
    json!({
        "version": 2,
        "extractors": extractors,
        "parts": parts
            .iter()
            .zip(&ids)
            .map(|(part, id)| placeholder_part(id, &part.name, part.paths.clone()))
            .collect::<Vec<_>>(),
        "actors": [],
        "links": [],
        "ignored": ignored,
        "laws": [],
    })
}

/// A part as the scan drafts one, `id` and `name` owning `paths`: tier Core, no held items, and the placeholder caption and
/// purpose the writers replace.
#[must_use]
pub fn placeholder_part(id: &str, name: &str, paths: Vec<String>) -> Value {
    json!({
        "id": id,
        "name": name,
        "caption": "Not yet described",
        "purpose": "Not yet described.",
        "holds": [],
        "tier": "core",
        "paths": paths,
    })
}

/// The words a part id for the folder `path` is made of, one for each of its folders: the folder's name lowercased, each run of
/// characters other than letters and digits one `-`, or `part` when nothing is left. A scan's ids and a split's new ones join the
/// last of them.
#[must_use]
pub fn id_words(path: &str) -> Vec<String> {
    path.trim_end_matches('/')
        .split('/')
        .map(|segment| {
            let slug: String = segment
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            let slug = slug
                .split('-')
                .filter(|w| !w.is_empty())
                .collect::<Vec<_>>()
                .join("-");
            if slug.is_empty() { "part".into() } else { slug }
        })
        .collect()
}

/// An id for each part: its last folder's name, with its parents' names added while two parts would share one.
fn ids_of(parts: &[String]) -> Vec<String> {
    let segments: Vec<Vec<String>> = parts.iter().map(|p| id_words(p)).collect();
    let id = |i: usize, take: usize| -> String {
        let s = &segments[i];
        s[s.len().saturating_sub(take)..].join("-")
    };
    let mut takes = vec![1usize; parts.len()];
    loop {
        let ids: Vec<String> = (0..parts.len()).map(|i| id(i, takes[i])).collect();
        let mut changed = false;
        for i in 0..parts.len() {
            let clash = ids
                .iter()
                .enumerate()
                .any(|(j, other)| j != i && *other == ids[i]);
            if clash && takes[i] < segments[i].len() {
                takes[i] += 1;
                changed = true;
            }
        }
        if !changed {
            let mut seen = BTreeSet::new();
            return ids
                .into_iter()
                .map(|id| {
                    let mut unique = id.clone();
                    let mut n = 2;
                    while !seen.insert(unique.clone()) {
                        unique = format!("{id}-{n}");
                        n += 1;
                    }
                    unique
                })
                .collect();
        }
    }
}

/// A part's name: its last folder's words, capitalised.
pub fn folder_title(path: &str) -> String {
    let last = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let words: Vec<String> = last
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            chars
                .next()
                .map(|c| c.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        })
        .collect();
    if words.is_empty() {
        "Part".into()
    } else {
        words.join(" ")
    }
}
