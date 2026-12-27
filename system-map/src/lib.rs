//! Checks a repository's `system-map.json` against the files git tracks.
//!
//! `check` is the entry point: a repository's root in, the parts with the files each owns, the
//! links and the problems out. `check_at` reads one commit instead of the working tree.

// Spec #548, Group 3: these two crates document their public API.
#![warn(missing_docs)]

pub mod cli;
mod commit;
mod edges;
mod extract;
pub mod facts;
mod imports;
mod laws;
mod loosen;
mod parts;
mod pattern;
mod scan;
mod touched;

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::Path,
    time::Duration,
};
use studio_workbench::run::{RunError, git, run_until};

use serde::{Deserialize, Serialize};

pub use edges::{Edge, FilePair, Site};
pub use extract::Unsure;
pub use imports::{Across, Count, Hub, Imports, Inside, Share, imports};
pub use laws::{LawReport, LawTest, Tag, attribute_brackets, law_tests, tag_id, test_name_after};
pub use loosen::{loosenings, problems_against_map};
pub use parts::{PURPOSE_CAP, convert, convert_value, part_text};
use pattern::Pattern;
pub use pattern::covers as path_covers;
pub use scan::{
    FolderPlacement, IgnoreCandidate, Place, Scan, Unrecognised, folder_title, id_words, is_code,
    is_test, is_vendor_folder, placeholder_part, placements, recounted, scan, scan_files,
};
pub use touched::{PartPaths, Touched, held_reached, touched, touched_for_map};

/// The map file's name, at the repository's root.
pub const MAP_FILE: &str = "system-map.json";

/// What `check` found.
#[derive(Debug, Default, Serialize)]
pub struct Report {
    /// The parts, in the file's order, each with the tracked files it owns.
    pub parts: Vec<PartFiles>,
    /// The links, in the file's order.
    pub links: Vec<Link>,
    /// The edges the named extractors compute between parts, sorted, each with its file pairs and their import sites.
    pub edges: Vec<Edge>,
    /// Each law with its backing and the tags that name it.
    pub laws: Vec<LawReport>,
    /// One line per problem; the check fails when there is any.
    pub problems: Vec<String>,
    /// The Unsure files the parts own, each with its owned candidates; never a failure. Left out of the JSON when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unsure: Vec<Unsure>,
    /// What the extractors did not read and say so, such as a layout key of a build config; never a failure. Left out of
    /// the JSON when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// What the check covered, for the line a pass prints.
    pub counts: Counts,
    /// The problem lines the head's map change cleared against the base's map, which `check --base` fills; never a failure.
    /// Left out of the JSON when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub loosenings: Vec<String>,
    /// Why the loosenings were not checked, when a base was asked for or implied and could not be read. Left out of the JSON
    /// when none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loosenings_unchecked: Option<String>,
    /// The registered extractors the map does not name that could read the repository, which `check` notes.
    pub suggested: Vec<String>,
}

impl Report {
    /// The notes on the Unsure findings whose candidates another part owns, one per pair of the file's part and the parts
    /// its links to pass as unproven (spec #569, "Unsure"; #631): a group of one finding names its file and name, a larger
    /// one counts its files and names and names the first three. Sorted by part, then by the relaxed parts.
    pub fn unsure_notes(&self) -> Vec<String> {
        let owner: std::collections::HashMap<&str, &str> = self
            .parts
            .iter()
            .flat_map(|part| part.files.iter().map(|f| (f.as_str(), part.id.as_str())))
            .collect();
        let mut groups: BTreeMap<(&str, Vec<&str>), Vec<&Unsure>> = BTreeMap::new();
        for u in &self.unsure {
            let own = owner.get(u.file.as_str()).copied();
            let parts: BTreeSet<&str> = u
                .candidates
                .iter()
                .filter_map(|c| owner.get(c.as_str()).copied())
                .filter(|part| Some(*part) != own)
                .collect();
            if !parts.is_empty() {
                let key = (own.unwrap_or_default(), parts.into_iter().collect());
                groups.entry(key).or_default().push(u);
            }
        }
        let plural = |n: usize, noun: &str| format!("{n} {noun}{}", if n == 1 { "" } else { "s" });
        groups
            .into_iter()
            .map(|((part, parts), findings)| {
                let parts = parts.join(", ");
                if let [u] = findings[..] {
                    return format!(
                        "{} is unsure of {}; its links to {parts} pass as unproven",
                        u.file, u.name
                    );
                }
                let files: BTreeSet<&str> = findings.iter().map(|u| u.file.as_str()).collect();
                let names: BTreeSet<&str> = findings.iter().map(|u| u.name.as_str()).collect();
                let mut shown: Vec<&str> = names.iter().take(3).copied().collect();
                if names.len() > 3 {
                    shown.push("…");
                }
                format!(
                    "{} of {part} {} unsure of {} ({}); its links to {parts} pass as unproven; --json lists them",
                    plural(files.len(), "file"),
                    if files.len() == 1 { "is" } else { "are" },
                    plural(names.len(), "name"),
                    shown.join(", ")
                )
            })
            .collect()
    }
}

/// What a check covered: parts, the tracked files they own and the ones ignored, links, and laws
/// by backing.
#[derive(Debug, Default, Serialize)]
pub struct Counts {
    /// The parts.
    pub parts: usize,
    /// The tracked files the parts own.
    pub files: usize,
    /// The tracked files no part owns on purpose.
    pub ignored: usize,
    /// The links, by kind.
    pub links: LinkCounts,
    /// The laws, by backing.
    pub laws: LawCounts,
}

/// The links by kind, and the import links proven by a computed edge or passed unproven.
#[derive(Debug, Default, Serialize)]
pub struct LinkCounts {
    /// Every link.
    pub total: usize,
    /// The `import` links.
    pub import: usize,
    /// The `http` links.
    pub http: usize,
    /// The `spawn` links.
    pub spawn: usize,
    /// The `file` links.
    pub file: usize,
    /// The import links a computed edge runs the way of.
    pub proven: usize,
    /// The import links passed unproven: with an end that no extractor reads, while an extractor is unknown or cannot run,
    /// or from a part that owns an Unsure file to a part that owns one of its candidates.
    pub unproven: usize,
}

/// The laws by backing.
#[derive(Debug, Default, Serialize)]
pub struct LawCounts {
    /// Those with a test behind them.
    pub check: usize,
    /// Those with none.
    pub trust: usize,
}

/// A part with the files it owns or touches.
#[derive(Debug, Serialize)]
pub struct PartFiles {
    /// The part's id.
    pub id: String,
    /// The files' paths from the repository's root.
    pub files: Vec<String>,
}

/// A link of the map, from one end to another.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    /// The link's id.
    pub id: String,
    /// The id of the link's first end.
    pub from: String,
    /// The id of the link's second end.
    pub to: String,
    /// What the link carries; the check requires it, and a converted version 1 map's links have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Kind>,
    /// One sentence on what crosses a run-time link; required for every kind but `import`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// A link's kind (spec #473): `import`, a code dependency the readers can prove, or one of three run-time kinds they cannot
/// see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A code dependency, which the readers can prove.
    Import,
    /// An HTTP call at run time.
    Http,
    /// A process started at run time.
    Spawn,
    /// A file the two ends share at run time.
    File,
}

impl Kind {
    /// The kind as the map writes it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Import => "import",
            Kind::Http => "http",
            Kind::Spawn => "spawn",
            Kind::File => "file",
        }
    }
}

/// A parsed `system-map.json`. Its fields are private: build one with `parse` or `parse_lenient`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(
    dead_code,
    reason = "fields the map must hold, which `deny_unknown_fields` checks; later checks and screens read them"
)]
pub struct Map {
    version: u32,
    extractors: Option<Vec<String>>,
    parts: Vec<Part>,
    actors: Vec<Actor>,
    links: Vec<Link>,
    ignored: Vec<String>,
    laws: Vec<Law>,
    flows: Option<Vec<Flow>>,
    zones: Option<Vec<parts::Zone>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(
    dead_code,
    reason = "fields the map must hold, which `deny_unknown_fields` checks"
)]
struct Part {
    id: String,
    name: String,
    caption: String,
    purpose: String,
    holds: Vec<parts::Held>,
    tier: Tier,
    paths: Vec<String>,
    zone: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Tier {
    Core,
    Interface,
    BlackBox,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(
    dead_code,
    reason = "fields the map must hold, which `deny_unknown_fields` checks"
)]
struct Actor {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(
    dead_code,
    reason = "fields the map must hold, which `deny_unknown_fields` checks"
)]
struct Law {
    id: String,
    on: String,
    backing: Backing,
    text: String,
}

/// What stands behind a law.
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Backing {
    /// A test tagged `@law: <id>` holds it.
    Check,
    /// No test does: it is taken on trust.
    Trust,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(
    dead_code,
    reason = "fields the map must hold, which `deny_unknown_fields` checks"
)]
struct Flow {
    id: String,
    name: String,
    hops: Vec<Hop>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(
    dead_code,
    reason = "fields the map must hold, which `deny_unknown_fields` checks"
)]
struct Hop {
    link: String,
    text: String,
}

/// Reads the map in `root` and checks it against the files git tracks there.
pub fn check(root: &Path) -> Report {
    check_with(root, tracked_files(root), None, None, &BTreeSet::new())
}

/// `check` against `files`, the tracked files as a caller listed them: plotkeeper lists a clone's inside its sandbox, since
/// git outside it would read the clone's own config (back a law, #398).
pub fn check_files(root: &Path, files: Vec<String>) -> Report {
    let files: BTreeSet<String> = files.into_iter().collect();
    check_with(
        root,
        Ok(files.into_iter().collect()),
        None,
        None,
        &BTreeSet::new(),
    )
}

/// `check` of the map `map_text` as if `system-map.json` in `root` held it, against `files`, the tracked files as a caller
/// listed them: for a map not on disk yet, such as a scan's draft or one not yet accepted. The files' texts are read from
/// the working tree at `root`.
pub fn check_text(root: &Path, files: Vec<String>, map_text: &str) -> Report {
    let files: BTreeSet<String> = files.into_iter().collect();
    check_with(
        root,
        Ok(files.into_iter().collect()),
        None,
        Some(map_text),
        &BTreeSet::new(),
    )
}

/// `check` of the map `map_text`, a map kept outside the checkout (#1744), against the tracked files of `root`: the report
/// `check` gives for that map at `root`'s `system-map.json`.
pub fn check_map_text(root: &Path, map_text: &str) -> Report {
    check_with(
        root,
        tracked_files(root),
        None,
        Some(map_text),
        &BTreeSet::new(),
    )
}

/// `check` of the commit `commit` of the repository at `root`, read from git with nothing checked out (spec #477, "Reading
/// a commit without checking it out"): its map, its tracked files and their texts are the commit's, and the working tree
/// is never read. A name that is no commit is the one problem. An untrusted commit, such as the head of a PR by someone else, has
/// its toolchain file left out of the folder `cargo metadata` runs in, so it cannot choose the toolchain `cargo` resolves (#641).
pub fn check_at(root: &Path, commit: &str, trusted: bool) -> Report {
    match commit::read(root, commit) {
        Ok(snapshot) => check_with(
            root,
            Ok(snapshot.files.clone()),
            Some((&snapshot.texts, trusted)),
            None,
            &BTreeSet::new(),
        ),
        Err(problem) => Report {
            problems: vec![problem],
            ..Report::default()
        },
    }
}

/// The laws of the map in `root` with their backing and tags, and the laws' problems, read leniently, so a version 1 map
/// answers too; the load's problem when the map does not read. `files` are the tracked files, as for `check_files`.
pub fn law_reports(
    root: &Path,
    files: Vec<String>,
) -> Result<(Vec<LawReport>, Vec<String>), String> {
    let path = root.join(MAP_FILE);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("{MAP_FILE}: cannot read it ({error})"))?;
    let map = parse_lenient(&text)?;
    let files: BTreeSet<String> = files.into_iter().collect();
    let files: Vec<String> = files.into_iter().collect();
    Ok(laws::check(&|file| read_tracked(root, file), &map, &files))
}

/// `check` of the tracked `files`, their texts read from the working tree at `root`, or in commit mode from the commit's
/// texts, with whether the commit is trusted. `map_text` is the map when it is given as text rather than read. The files in
/// `left_out` count as ignored, as if the map listed them (the loosening check's run B).
fn check_with(
    root: &Path,
    files: Result<Vec<String>, String>,
    commit: Option<(&BTreeMap<String, String>, bool)>,
    map_text: Option<&str>,
    left_out: &BTreeSet<String>,
) -> Report {
    let texts = commit.map(|(texts, _)| texts);
    let loaded = match (map_text, texts) {
        (Some(text), _) => parse(text),
        (None, Some(texts)) => texts
            .get(MAP_FILE)
            .ok_or_else(missing_map)
            .and_then(|text| parse(text)),
        (None, None) => load(root),
    };
    match loaded {
        Ok(map) => check_map(root, files, commit, &map, left_out),
        Err(problem) => Report {
            problems: vec![problem],
            ..Report::default()
        },
    }
}

fn check_map(
    root: &Path,
    files: Result<Vec<String>, String>,
    commit: Option<(&BTreeMap<String, String>, bool)>,
    map: &Map,
    left_out: &BTreeSet<String>,
) -> Report {
    let texts = commit.map(|(texts, _)| texts);
    let mut report = Report {
        links: map.links.clone(),
        ..Report::default()
    };
    report.problems.extend(check_ids_and_references(map));
    // A part's purpose and held items, their caps and the zones are `check`'s alone: `touched` and `imports` still answer a
    // map over a cap or with an old free-text zone.
    report.problems.extend(parts::check(map));
    report.problems.extend(parts::check_zones(map));
    let actors: HashSet<&str> = map.actors.iter().map(|a| a.id.as_str()).collect();
    report
        .problems
        .extend(edges::check_link_fields(&map.links, &actors));
    match files {
        Ok(files) => {
            let (parts, ignored, problems) = ownership(map, &files, left_out);
            report.problems.extend(problems);
            report.problems.extend(parts::check_paths(map, &parts));
            let read = |file: &str| match texts {
                Some(texts) => texts.get(file).cloned(),
                None => read_tracked(root, file),
            };
            let (laws, problems) = laws::check(&read, map, &files);
            report.laws = laws;
            report.problems.extend(problems);
            let names = map.extractors.as_deref().unwrap_or_default();
            let repo = repo(root, map, &files, left_out);
            let repo = match commit {
                Some((texts, trusted)) => repo.at_commit(texts, trusted),
                None => repo,
            };
            let found = edges::check_links(
                extract::registry::EXTRACTORS,
                names,
                &repo,
                &parts,
                &map.links,
            );
            report.problems.extend(found.problems);
            report.edges = found.edges;
            report.unsure = found.unsure;
            report.notes = found.notes;
            report.suggested = extract::registry::EXTRACTORS
                .iter()
                .filter(|e| !names.iter().any(|n| n == e.name()) && e.detect(&repo))
                .map(|e| e.name().to_string())
                .collect();
            let kinds = |kind: Kind| map.links.iter().filter(|l| l.kind == Some(kind)).count();
            report.counts = Counts {
                parts: parts.len(),
                files: parts.iter().map(|p| p.files.len()).sum(),
                ignored,
                links: LinkCounts {
                    total: map.links.len(),
                    import: kinds(Kind::Import),
                    http: kinds(Kind::Http),
                    spawn: kinds(Kind::Spawn),
                    file: kinds(Kind::File),
                    proven: found.proven,
                    unproven: found.unproven,
                },
                laws: LawCounts {
                    check: map
                        .laws
                        .iter()
                        .filter(|l| l.backing == Backing::Check)
                        .count(),
                    trust: map
                        .laws
                        .iter()
                        .filter(|l| l.backing == Backing::Trust)
                        .count(),
                },
            };
            report.parts = parts;
        }
        Err(problem) => report.problems.push(problem),
    }
    report
}

/// The map, when it has the shape and no problem of ids or references; else every problem.
fn load_checked(root: &Path) -> Result<Map, Vec<String>> {
    let map = load(root).map_err(|problem| vec![problem])?;
    let problems = check_ids_and_references(&map);
    if problems.is_empty() {
        Ok(map)
    } else {
        Err(problems)
    }
}

fn load(root: &Path) -> Result<Map, String> {
    let path = root.join(MAP_FILE);
    let text = std::fs::read_to_string(&path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => missing_map(),
        _ => format!("{MAP_FILE}: cannot read it ({error})"),
    })?;
    parse(&text)
}

fn missing_map() -> String {
    format!("{MAP_FILE}: missing; add a {MAP_FILE} at the repository's root")
}

/// Parses map text strictly, as `check` does: an unknown field is an error, and so is a version above 2, whatever else the
/// file holds, since the fields of a newer map are a newer plotkeeper's to read (#1520).
pub fn parse(text: &str) -> Result<Map, String> {
    let version = serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|map| map["version"].as_u64());
    match version {
        Some(1) => Err(format!(
            "{MAP_FILE}: version 1 is not one this checker reads; it reads version 2, so set \"version\" to 2 and give each \
             part a \"purpose\" and \"holds\" in place of its \"description\""
        )),
        Some(newer @ 3..) => Err(format!(
            "{MAP_FILE}: version {newer} needs a newer plotkeeper; this one reads version 2. Update plotkeeper and run the \
             check again; leave the map as it is"
        )),
        _ => read(text),
    }
}

/// Reads map text in version 2's shape, whatever version it names.
fn read(text: &str) -> Result<Map, String> {
    serde_json::from_str(text).map_err(|error: serde_json::Error| {
        let kind = if error.is_syntax() || error.is_eof() {
            "is not valid JSON"
        } else {
            "does not match the map's shape"
        };
        let error = error.to_string();
        let advice = if error.starts_with("unknown field") {
            "fix the name if it is a typo, or update plotkeeper if a newer one wrote it"
        } else {
            "fix the file"
        };
        format!("{MAP_FILE}: {kind}: {error}; {advice}")
    })
}

/// The fields each kind of object in the map holds, for `parse_lenient` to tell the unknown ones.
const MAP_FIELDS: &[&str] = &[
    "version",
    "extractors",
    "parts",
    "actors",
    "links",
    "ignored",
    "laws",
    "flows",
    "zones",
];
const PART_FIELDS: &[&str] = &[
    "id", "name", "caption", "purpose", "holds", "tier", "paths", "zone",
];
const ACTOR_FIELDS: &[&str] = &["id", "name"];
const LINK_FIELDS: &[&str] = &["id", "from", "to", "kind", "reason"];
const LAW_FIELDS: &[&str] = &["id", "on", "backing", "text"];
const FLOW_FIELDS: &[&str] = &["id", "name", "hops"];
const HOP_FIELDS: &[&str] = &["link", "text"];

impl Map {
    /// Parts whose code consists entirely of tests skipped by their named extractors.
    /// Uses the same ownership as the free check, without extracting any imports.
    pub fn skipped_test_parts(
        &self,
        root: &Path,
        files: &[String],
        touched: &Touched,
    ) -> Vec<String> {
        let names = self.extractors.as_deref().unwrap_or_default();
        let named: Vec<_> = extract::registry::EXTRACTORS
            .iter()
            .filter(|e| names.iter().any(|n| n == e.name()))
            .collect();
        let repo = std::cell::LazyCell::new(|| {
            let ignored: HashSet<_> = touched.ignored.iter().map(String::as_str).collect();
            extract::Repo::new(root, files, |path| ignored.contains(path))
        });
        let skipped = |file: &str| {
            let mut readers = named.iter().filter(|e| e.reads(file)).peekable();
            readers.peek().is_some() && readers.all(|e| e.skips_test(&repo, file))
        };
        touched
            .parts
            .iter()
            .filter(|part| {
                let mut code = part.files.iter().filter(|file| is_code(file)).peekable();
                code.peek().is_some() && code.all(|file| skipped(file))
            })
            .map(|part| part.id.clone())
            .collect()
    }

    /// Whether a named extractor covers this file's language, including .NET coverage through project references.
    /// This checks file types without reading the repository or applying extractors' test-file exclusions.
    pub fn extractor_reads_source(&self, file: &str) -> bool {
        let names = self.extractors.as_deref().unwrap_or_default();
        let named = |name: &str| names.iter().any(|n| n == name);
        extract::registry::EXTRACTORS
            .iter()
            .any(|e| named(e.name()) && e.reads(file))
            || extract::dotnet_reads_source(file, named)
    }
}

/// Parses the text of a historical `system-map.json` read from git: a version 1 map is converted
/// first, and fields this reader does not know are ignored, so a later schema addition never
/// breaks a walk through old commits. Fails only when the text is not JSON or lacks a field the
/// map must hold.
pub fn parse_lenient(text: &str) -> Result<Map, String> {
    let mut value = convert_value(text)?;
    prune(&mut value, MAP_FIELDS);
    for (key, fields, nested) in [
        ("parts", PART_FIELDS, Some(("holds", parts::HELD_FIELDS))),
        ("actors", ACTOR_FIELDS, None),
        ("links", LINK_FIELDS, None),
        ("laws", LAW_FIELDS, None),
        ("flows", FLOW_FIELDS, Some(("hops", HOP_FIELDS))),
        ("zones", parts::ZONE_FIELDS, None),
    ] {
        let Some(items) = value.get_mut(key).and_then(|v| v.as_array_mut()) else {
            continue;
        };
        for item in items {
            prune(item, fields);
            if let Some((inner, inner_fields)) = nested
                && let Some(inner) = item.get_mut(inner).and_then(|v| v.as_array_mut())
            {
                inner.iter_mut().for_each(|each| prune(each, inner_fields));
            }
        }
    }
    read(&value.to_string())
}

/// Drops the keys of an object that are not in `known`; anything else is left as it is.
fn prune(value: &mut serde_json::Value, known: &[&str]) {
    if let Some(object) = value.as_object_mut() {
        object.retain(|key, _| known.contains(&key.as_str()));
    }
}

/// Whether `id` is an id the map takes: lowercase words of letters and digits joined by hyphens.
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('-').all(|word| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

fn check_ids_and_references(map: &Map) -> Vec<String> {
    let mut problems = Vec::new();
    if map.version != 2 {
        problems.push(format!(
            "{MAP_FILE}: version {} is not one this checker reads; it reads version 2, so set \"version\" to 2",
            map.version
        ));
    }
    let flows = map.flows.as_deref().unwrap_or_default();
    let ids = map
        .parts
        .iter()
        .map(|p| ("part", &p.id))
        .chain(map.actors.iter().map(|a| ("actor", &a.id)))
        .chain(map.links.iter().map(|l| ("link", &l.id)))
        .chain(map.laws.iter().map(|l| ("law", &l.id)))
        .chain(flows.iter().map(|f| ("flow", &f.id)))
        .chain(map.zones.iter().flatten().map(|z| ("zone", &z.id)));
    let mut seen = HashSet::new();
    for (kind, id) in ids {
        if !is_id(id) {
            problems.push(format!(
                "{kind} id {id:?} is not lowercase words joined by hyphens; rename it, for example \"my-id\""
            ));
        }
        if !seen.insert(id.as_str()) {
            problems.push(format!(
                "id {id:?} is used more than once ({kind} repeats it); give each part, actor, link, law, flow and zone its own id"
            ));
        }
    }
    let ends: HashSet<&str> = map
        .parts
        .iter()
        .map(|p| p.id.as_str())
        .chain(map.actors.iter().map(|a| a.id.as_str()))
        .collect();
    for link in &map.links {
        for end in [&link.from, &link.to] {
            if !ends.contains(end.as_str()) {
                problems.push(format!(
                    "link {:?} ends at {end:?}, which is neither a part nor an actor; name a part or add the actor",
                    link.id
                ));
            }
        }
    }
    let link_ids: HashSet<&str> = map.links.iter().map(|l| l.id.as_str()).collect();
    let targets: HashSet<&str> = map
        .parts
        .iter()
        .map(|p| p.id.as_str())
        .chain(link_ids.iter().copied())
        .chain(flows.iter().map(|f| f.id.as_str()))
        .collect();
    for law in &map.laws {
        if !targets.contains(law.on.as_str()) {
            problems.push(format!(
                "law {:?} is on {:?}, which is no part, link or flow; point it at one that exists",
                law.id, law.on
            ));
        }
    }
    for flow in flows {
        for hop in &flow.hops {
            if !link_ids.contains(hop.link.as_str()) {
                problems.push(format!(
                    "flow {:?} has a hop on link {:?}, which does not exist; name a declared link",
                    flow.id, hop.link
                ));
            }
        }
    }
    problems
}

/// The longest listing a repository's files may take.
const GIT_LIMIT: Duration = Duration::from_secs(30);

/// The files git tracks in `root`, sorted.
///
/// # Errors
/// When git cannot list them.
pub fn tracked_files(root: &Path) -> Result<Vec<String>, String> {
    let listed = run_until(git(root).args(["ls-files", "-z"]), GIT_LIMIT);
    let output = listed.map_err(|error| match error {
        RunError::Start(error) => format!("cannot run git in {}: {error}", root.display()),
        error => format!("git ls-files failed in {}: {error}", root.display()),
    })?;
    let files: BTreeSet<String> = output
        .stdout
        .split(|&b| b == 0)
        .filter(|name| !name.is_empty())
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .collect();
    Ok(files.into_iter().collect())
}

/// The patterns that place a path: the ignored ones and each part's.
pub(crate) struct Owners {
    ignored: Vec<Pattern>,
    parts: Vec<Vec<Pattern>>,
}

/// Where a path stands in the map.
pub(crate) enum Placement {
    Ignored,
    Part(usize),
    Unowned,
}

impl Owners {
    pub(crate) fn new(map: &Map) -> Owners {
        Owners {
            ignored: map.ignored.iter().map(|p| Pattern::new(p)).collect(),
            parts: map
                .parts
                .iter()
                .map(|part| part.paths.iter().map(|p| Pattern::new(p)).collect())
                .collect(),
        }
    }

    /// The ownership rule, held here for `check` and `touched` alike: the map file needs no owner,
    /// then a match in `ignored` wins, then the last part with a matching pattern.
    pub(crate) fn place(&self, path: &str) -> Placement {
        if path == MAP_FILE || self.ignored.iter().any(|p| p.matches(path)) {
            return Placement::Ignored;
        }
        match self
            .parts
            .iter()
            .rposition(|patterns| patterns.iter().any(|p| p.matches(path)))
        {
            Some(index) => Placement::Part(index),
            None => Placement::Unowned,
        }
    }
}

/// The extractors' view of the repository at `root`, whose tracked files are `files`, the map's ignored ones marked.
fn repo<'a>(
    root: &'a Path,
    map: &Map,
    files: &'a [String],
    left_out: &BTreeSet<String>,
) -> extract::Repo<'a> {
    let owners = Owners::new(map);
    extract::Repo::new(root, files, |file| {
        left_out.contains(file) || matches!(owners.place(file), Placement::Ignored)
    })
}

/// The text of a tracked file, or none for one the scans do not read: a symlink (its target may lie
/// outside the repository), a file that is gone or a folder. Bytes that are not UTF-8 read lossily.
pub(crate) fn read_tracked(root: &Path, file: &str) -> Option<String> {
    let path = root.join(file);
    if !std::fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    Some(String::from_utf8_lossy(&std::fs::read(path).ok()?).into_owned())
}

/// Which part owns each file, how many files are ignored, and the problems of files nobody owns
/// and patterns that match none.
fn ownership(
    map: &Map,
    files: &[String],
    left_out: &BTreeSet<String>,
) -> (Vec<PartFiles>, usize, Vec<String>) {
    let mut problems = Vec::new();
    let mut ignored = 0;
    let owners = Owners::new(map);
    let mut parts: Vec<PartFiles> = map
        .parts
        .iter()
        .map(|part| PartFiles {
            id: part.id.clone(),
            files: Vec::new(),
        })
        .collect();
    for file in files {
        if left_out.contains(file) {
            ignored += 1;
            continue;
        }
        match owners.place(file) {
            Placement::Ignored => ignored += 1,
            Placement::Part(index) => parts[index].files.push(file.clone()),
            Placement::Unowned => problems.push(format!(
                "{file}: tracked, but no part owns it and no ignored pattern matches it; add it to a part's paths or to ignored"
            )),
        }
    }
    let unmatched = |kind: &str, pattern: &Pattern| {
        (!files.iter().any(|file| pattern.matches(file))).then(|| {
            format!(
                "{kind} pattern {:?} matches no tracked file; fix or remove it",
                pattern.text()
            )
        })
    };
    for (part, patterns) in map.parts.iter().zip(&owners.parts) {
        let kind = format!("part {:?}", part.id);
        for pattern in patterns {
            let only_the_map = pattern.matches(MAP_FILE)
                && !files
                    .iter()
                    .any(|file| file != MAP_FILE && pattern.matches(file));
            if only_the_map {
                problems.push(format!(
                    "{kind} pattern {:?} names only {MAP_FILE}, which needs no owner; remove it",
                    pattern.text()
                ));
            } else {
                problems.extend(unmatched(&kind, pattern));
            }
        }
    }
    problems.extend(
        owners
            .ignored
            .iter()
            .filter(|p| p.text() != MAP_FILE)
            .filter_map(|p| unmatched("ignored", p)),
    );
    (parts, ignored, problems)
}
