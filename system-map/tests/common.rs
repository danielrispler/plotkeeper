//! Temporary folders with a map in them. A folder is plain, with no git: the files a test tracks are listed here and
//! handed to `check_files`, and a file written but not tracked is one the list leaves out. A folder becomes a real git
//! repository, tracking the listed files, only where git or the binary reads it: `run`, `imports_json` and `commit`.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

use serde_json::{Value, json};
use studio_test_support::git;

/// The files each folder tracks, by its real path.
static TRACKED: Mutex<BTreeMap<PathBuf, BTreeSet<String>>> = Mutex::new(BTreeMap::new());

/// The registry's key for the folder at `root`: its real path, however the test spells it.
fn key(root: &Path) -> PathBuf {
    root.canonicalize().unwrap()
}

/// A new plain folder, and its real path.
pub(crate) fn folder() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let root = key(dir.path());
    TRACKED
        .lock()
        .unwrap()
        .insert(root.clone(), BTreeSet::new());
    (dir, root.display().to_string())
}

/// Tracks `files` in the folder at `root`, as `git add` would.
pub(crate) fn track(root: &Path, files: &[&str]) {
    TRACKED
        .lock()
        .unwrap()
        .entry(key(root))
        .or_default()
        .extend(files.iter().map(ToString::to_string));
    if root.join(".git").exists() && !files.is_empty() {
        git(root, &[&["add", "--"], files].concat());
    }
}

/// Tracks every file on disk in the folder at `root`, as `git add -A` would.
pub(crate) fn track_all(root: &Path) {
    fn walk(dir: &Path, prefix: &str, found: &mut BTreeSet<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{prefix}{name}");
            if entry.file_type().unwrap().is_dir() {
                if name != ".git" {
                    walk(&entry.path(), &format!("{path}/"), found);
                }
            } else {
                found.insert(path);
            }
        }
    }
    let mut found = BTreeSet::new();
    walk(root, "", &mut found);
    TRACKED.lock().unwrap().insert(key(root), found);
    if root.join(".git").exists() {
        git(root, &["add", "-A"]);
    }
}

/// The files the folder at `root` tracks.
fn tracked(root: &Path) -> Vec<String> {
    let tracked = TRACKED.lock().unwrap();
    tracked[&key(root)].iter().cloned().collect()
}

/// Makes the folder at `root` a git repository whose index holds its tracked files, with no commit: `git ls-files` reads
/// the index.
pub(crate) fn git_repo(root: &str) {
    let root = Path::new(root);
    if root.join(".git").exists() {
        return;
    }
    git(root, &["init", "-q", "-b", "main"]);
    let files = tracked(root);
    if !files.is_empty() {
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        git(root, &[&["add", "--"], &files[..]].concat());
    }
}

/// Commits the tracked files of the folder at `root`, making it a repository first: for a case that reads a commit.
pub(crate) fn commit(root: &str) {
    git_repo(root);
    git(
        Path::new(root),
        &["commit", "-q", "--allow-empty", "-m", "Files"],
    );
}

/// A valid map: two parts, an actor, an import link (unproven, since the map names no extractor), an ignored folder and
/// a law.
pub(crate) fn base() -> Value {
    json!({
        "version": 2,
        "parts": [
            { "id": "alpha", "name": "Alpha", "caption": "First", "purpose": "The first part.", "holds": [],
              "tier": "core", "paths": ["alpha/"] },
            { "id": "beta", "name": "Beta", "caption": "Second", "purpose": "The second part.", "holds": [],
              "tier": "interface", "paths": ["beta/"] }
        ],
        "actors": [{ "id": "writer", "name": "Writer" }],
        "links": [{ "id": "alpha-beta", "from": "alpha", "to": "beta", "kind": "import" }],
        "ignored": ["docs/", "system-map.json"],
        "laws": [{ "id": "stay-true", "on": "alpha", "backing": "trust", "text": "It stays true." }]
    })
}

/// `map` with one zone, `pair`, holding its parts `alpha` and `beta`.
pub(crate) fn zoned(mut map: Value) -> Value {
    map["zones"] = json!([{ "id": "pair", "name": "Pair", "caption": "Both parts", "purpose": "The two parts together." }]);
    for part in map["parts"].as_array_mut().unwrap() {
        if part["id"] == "alpha" || part["id"] == "beta" {
            part["zone"] = json!("pair");
        }
    }
    map
}

/// `base` as a version 1 map holds it: each part's text is one `description`, with no `holds`.
pub(crate) fn base_v1() -> Value {
    json!({
        "version": 1,
        "parts": [
            { "id": "alpha", "name": "Alpha", "caption": "First", "description": "The first part.",
              "tier": "core", "paths": ["alpha/"] },
            { "id": "beta", "name": "Beta", "caption": "Second", "description": "The second part.",
              "tier": "interface", "paths": ["beta/"] }
        ],
        "actors": [{ "id": "writer", "name": "Writer" }],
        "links": [{ "id": "alpha-beta", "from": "alpha", "to": "beta" }],
        "ignored": ["docs/", "system-map.json"],
        "laws": [{ "id": "stay-true", "on": "alpha", "backing": "trust", "text": "It stays true." }]
    })
}

/// The files `base` places: one per part and one ignored.
pub(crate) const FILES: [&str; 3] = ["alpha/a.rs", "beta/b.rs", "docs/d.md"];

/// A folder that tracks `files` and `system-map.json` holding `map`, and its root.
pub(crate) fn project(map: &Value, files: &[&str]) -> (tempfile::TempDir, String) {
    project_text(&map.to_string(), files)
}

pub(crate) fn project_text(map: &str, files: &[&str]) -> (tempfile::TempDir, String) {
    let (dir, root) = folder();
    write(dir.path(), "system-map.json", map);
    for file in files {
        write(dir.path(), file, "x\n");
    }
    track(dir.path(), &[&["system-map.json"], files].concat());
    (dir, root)
}

pub(crate) fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The problems `check` reports for a folder.
pub(crate) fn problems(root: &str) -> Vec<String> {
    report(root).problems
}

/// Whether some problem mentions every one of `needles`.
pub(crate) fn has(problems: &[String], needles: &[&str]) -> bool {
    problems
        .iter()
        .any(|line| needles.iter().all(|needle| line.contains(needle)))
}

/// A map naming `extractor` whose parts are `parts`, each an id with its paths, whose import links are `links`, and
/// which ignores `ignored` besides its own file.
pub(crate) fn extractor_map(
    extractor: &str,
    parts: &[(&str, &[&str])],
    links: &[(&str, &str)],
    ignored: &[&str],
) -> Value {
    let mut ignored = ignored.to_vec();
    ignored.push("system-map.json");
    json!({
        "version": 2,
        "extractors": [extractor],
        "parts": parts.iter().map(|(id, paths)| json!({
            "id": id, "name": id, "caption": id, "purpose": "A part.", "holds": [], "tier": "core", "paths": paths
        })).collect::<Vec<_>>(),
        "actors": [],
        "links": links.iter().map(|(from, to)| json!({
            "id": format!("{from}-{to}"), "from": from, "to": to, "kind": "import"
        })).collect::<Vec<_>>(),
        "ignored": ignored,
        "laws": []
    })
}

/// A folder tracking `map` and `files` with their texts.
pub(crate) fn repo(map: &Value, files: &[(&str, &str)]) -> (tempfile::TempDir, String) {
    let (dir, root) = project_text(&map.to_string(), &[]);
    for (file, text) in files {
        write(dir.path(), file, text);
    }
    let names: Vec<&str> = files.iter().map(|(file, _)| *file).collect();
    track(dir.path(), &names);
    (dir, root)
}

/// What `check` reports for a folder, against its tracked files.
pub(crate) fn report(root: &str) -> system_map::Report {
    let root = Path::new(root);
    system_map::check_files(root, tracked(root))
}

/// Every file pair of the computed edges, as `from>to`.
pub(crate) fn pairs(report: &system_map::Report) -> Vec<String> {
    report
        .edges
        .iter()
        .flat_map(|e| e.pairs.iter().map(|p| format!("{}>{}", p.from, p.to)))
        .collect()
}

/// The `system-map` binary run as `command` with `args` on the folder at `root`, made a repository first.
pub(crate) fn run(root: &str, command: &str, args: &[&str]) -> std::process::Output {
    git_repo(root);
    Command::new(env!("CARGO_BIN_EXE_system-map"))
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_EVENT_NAME")
        .env_remove("GITHUB_BASE_REF")
        .env_remove("GITHUB_STEP_SUMMARY")
        .arg(command)
        .args(args)
        .args(["--root", root])
        .output()
        .unwrap()
}

/// `imports --json` of the repository at `root`.
pub(crate) fn imports_json(root: &str) -> Value {
    let out = run(root, "imports", &["--json"]);
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Each file pair's import sites in `check --json` with `args`, as `from>to file:line`, sorted: from the report itself
/// when there are no `args`, which is what `check --json` prints.
pub(crate) fn sites(root: &str, args: &[&str]) -> Vec<String> {
    let value: Value = if args.is_empty() {
        serde_json::to_value(report(root)).unwrap()
    } else {
        let out = run(root, "check", &[&["--json"], args].concat());
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let mut found = Vec::new();
    for edge in value["edges"].as_array().into_iter().flatten() {
        for pair in edge["pairs"].as_array().unwrap() {
            for site in pair["sites"].as_array().unwrap() {
                found.push(format!(
                    "{}>{} {}:{}",
                    pair["from"].as_str().unwrap(),
                    pair["to"].as_str().unwrap(),
                    site["file"].as_str().unwrap(),
                    site["line"]
                ));
            }
        }
    }
    found.sort();
    found
}

/// Asserts that `check` on `root` notes only `note` on stderr, and that its one problem is the import link `from` to
/// `to` with no dependency behind it: the links to the candidates of an unsure import pass as unproven, any other
/// link of the part still fails.
pub(crate) fn assert_only_candidate_links_relaxed(root: &str, note: &str, from: &str, to: &str) {
    let (stdout, stderr) = printed(&report(root));
    assert_eq!(stderr, note);
    let problems = stdout;
    assert_eq!(problems.lines().count(), 1, "{problems}");
    let link = format!(
        "import link \"{from}-{to}\" runs from \"{from}\" to \"{to}\", but the code shows no dependency"
    );
    assert!(problems.starts_with(&link), "{problems}");
}

/// Asserts that `imports --json` on `root` lists `file` as unsure for a name declared twice, and that `check` passes
/// counting the relaxed link as unproven.
pub(crate) fn assert_unsure_file_listed_and_link_unproven(root: &str, file: &str) {
    let value = imports_json(root);
    assert_eq!(value["unsure"][0]["file"], file);
    assert_eq!(value["unsure"][0]["reason"], "declared twice");
    let report = report(root);
    assert_eq!(report.problems, Vec::<String>::new());
    let links = &report.counts.links;
    assert_eq!(
        (links.import, links.proven, links.unproven),
        (1, 0, 1),
        "{links:?}"
    );
}

/// What `check` without `--json` prints of `report` on standard output, its problems, and on standard error, its notes.
fn printed(report: &system_map::Report) -> (String, String) {
    let stdout = report.problems.iter().map(|p| format!("{p}\n")).collect();
    let stderr = report
        .suggested
        .iter()
        .map(|name| format!("note: {name} could read this repository; add it to extractors\n"))
        .chain(
            report
                .unsure_notes()
                .iter()
                .chain(&report.notes)
                .map(|note| format!("note: {note}\n")),
        )
        .collect();
    (stdout, stderr)
}
