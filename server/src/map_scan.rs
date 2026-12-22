//! The free scan as the Map view shows it (spec #753, "The free scan", ticket #760): a git repository with no map gets the scan's
//! proposed parts as grey plates, the import links the readers compute between them, and the languages line. It is worked out in
//! memory on each ask (`system_map::scan`, then `system_map::check_text` on the skeleton), so only the person’s choices are saved and no token is spent.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// What the scan screen draws for one project (`MapScan` in `ui/types.ts`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapScan {
    /// Saved changes for the page to replay over a fresh scan. Empty on an edit reply.
    pub choices: Choices,
    /// The skeleton: the scan's version 2 map, with the computed edges as `import` links, as text the page parses.
    pub map: String,
    /// The tracked files each part owns, by part id.
    pub files: BTreeMap<String, usize>,
    /// At least one group needs the slower reading runs.
    pub fallback: bool,
    /// The languages of the code that a reader reads, so the links cover them.
    pub read_languages: Vec<String>,
    /// The languages of the parts' code that no reader reads yet.
    pub unread_languages: Vec<String>,
    /// What the scan did not recognise when it proposes no part, else empty: the scan's own, so parts made since leave it.
    pub unrecognised: Vec<system_map::Unrecognised>,
    /// Why Draft the map cannot run, or none when it can.
    pub run_unavailable: Option<&'static str>,
    /// The folders that look like copies or vendored code, each ticked while the skeleton ignores it.
    pub ignore_candidates: Vec<system_map::IgnoreCandidate>,
    /// The tracked files no part owns and no ignored folder holds, code or not, tests apart: the check asks a home for each.
    pub loose_files: Vec<String>,
    /// The tests no part owns and no ignored folder holds.
    pub loose_tests: Vec<String>,
    /// Where each folder of loose files and tests goes, and why, by the scan's placement rule (`system_map::placements`).
    pub placements: Vec<system_map::FolderPlacement>,
    /// The subfolders each part that Split by subfolders can split would split into, by part id.
    pub splits: BTreeMap<String, Vec<String>>,
    /// The zones the edit removed because fewer than two parts were left in them (#855); none for the scan.
    pub dissolved: Vec<Dissolved>,
    /// What Build my map is estimated to cost for the skeleton's parts, its reviewers and redrafts included (`run_cost.rs`).
    pub estimate: Option<crate::run_cost::Figure>,
    pub ms_per_part: Option<u64>,
}

/// A zone an edit removed (`MapScan.dissolved` in `ui/types.ts`): its name, and how many parts were left in it, one or none.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dissolved {
    pub name: String,
    pub left: usize,
}

/// One change of the skeleton on the scan screen (`ScanEdit` in `ui/types.ts`; #753, stories 7-9), or of a written map through the
/// map-edit command (`map_edits.rs`, `MapEdit` in `ui/types.ts`), which keeps it as a pending edit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Edit {
    /// Ignore `folder` (a reference-copy candidate), or stop ignoring it.
    Ignore { folder: String, ignored: bool },
    /// Ignore `folder`, a folder of loose files, or stop ignoring it.
    IgnoreFolder { folder: String, ignored: bool },
    /// Give the loose `files` to the part `part`, or to a new part when it is none.
    Home {
        files: Vec<String>,
        part: Option<String>,
    },
    /// Merge the part `part` into the part `into`.
    Merge { part: String, into: String },
    /// Split the part `part` by its subfolders: a part in no zone makes a zone of the parts that result, one in a zone adds them to it.
    Split { part: String },
    /// Back to one part: merge the parts of the zone `zone` into its first part and remove the zone.
    Fold { zone: String },
    /// Leave the loose `files` off the map: the root's own, or the leftover of a folder that holds parts, which ignoring the folder
    /// would leave out with them (#1092, "Placement").
    OffFiles { files: Vec<String> },
    /// Rename the part `part` to `name`.
    Rename { part: String, name: String },
    /// Leave the part `part` off the map: it goes, and its paths are ignored.
    LeaveOff { part: String },
    /// Set the part `part`'s name, caption or purpose, a field left out kept: the text Update map's kept rewrite gives (#1092).
    SetText {
        part: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        purpose: Option<String>,
    },
}

/// `map_scan_edit`: the skeleton `map` the page holds with `edit` made, and the scan screen for it, its lines computed again.
pub fn map_scan_edit(
    runner: &crate::runner::Runner,
    drafts: &crate::map_draft::MapDrafts,
    project: String,
    map: String,
    edit: Edit,
) -> Result<MapScan, String> {
    edit_of(Path::new(&project), &map, edit).map(|scan| {
        with_draft_options(runner, scan, claude_found, |project, id| {
            drafts.unfinished(project, id)
        })
    })
}

/// Whether the login shell finds `claude`, so a run can start; else the copy-prompt leads.
pub(crate) fn claude_found() -> bool {
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
    studio_understanding::find(shell.as_ref(), "claude").is_some()
}

/// The runner's refusal of a First map run takes precedence over looking for the CLI.
pub(crate) fn run_unavailable(
    runner: &crate::runner::Runner,
    find_claude: impl FnOnce() -> bool,
    missing: &'static str,
) -> Option<&'static str> {
    runner
        .require_sandbox(crate::runner::Kind::FirstMap)
        .err()
        .or_else(|| (!find_claude()).then_some(missing))
}

/// Adds why Draft the map cannot start and the estimate for its parts.
fn with_draft_options(
    runner: &crate::runner::Runner,
    scan: MapScan,
    find_claude: impl FnOnce() -> bool,
    unfinished: impl Fn(&str, &str) -> bool,
) -> MapScan {
    let parts = u32::try_from(scan.files.len()).unwrap_or(u32::MAX);
    let costs = runner.costs().first_map(unfinished);
    MapScan {
        ms_per_part: costs.ms_per_part,
        run_unavailable: run_unavailable(
            runner,
            find_claude,
            "Needs the claude CLI, which is not on your PATH.",
        ),
        estimate: Some(costs.estimate(parts, false)),
        ..scan
    }
}

/// The skeleton `map` of the main checkout of `repo` with `edit` made, and its scan screen.
fn edit_of(repo: &Path, map: &str, edit: Edit) -> Result<MapScan, String> {
    let main = studio_workbench::main_checkout(repo)?;
    let root = Path::new(&main);
    let found = system_map::scan(root)?;
    let files = system_map::tracked_files(root)?;
    let mut map: Value =
        serde_json::from_str(map).map_err(|e| format!("the skeleton does not read: {e}"))?;
    let candidates: Vec<String> = found
        .ignore_candidates
        .iter()
        .map(|c| c.path.clone())
        .collect();
    let dissolved = change(&mut map, &edit, &files, || Ok(candidates))?;
    let mut screen = screen_of(root, map, found, files);
    screen.dissolved = dissolved;
    Ok(screen)
}

/// Makes `edit` in the map `map` over the `files` its checks list, and gives the zones it dissolved; `candidates` gives the folders
/// the scan asks about, which only Ignore reads. The parts' paths stay apart (none inside another), so which part owns a file never
/// hangs on the parts' order: Ignore drops the paths inside the folder, a loose folder is given whole only when no part's path is
/// inside it, and Split leaves the folder's other files to the part by their own paths. Refused, `map` as it was, when the edit
/// does not apply.
pub(crate) fn change(
    map: &mut Value,
    edit: &Edit,
    files: &[String],
    candidates: impl FnOnce() -> Result<Vec<String>, String>,
) -> Result<Vec<Dissolved>, String> {
    if !map["parts"].is_array() {
        return Err("the skeleton has no parts".into());
    }
    if !parts_of(map).iter().all(Value::is_object) {
        return Err("a part of the skeleton is not an object".into());
    }
    if !zones_of(map).iter().all(|zone| zone["id"].is_string()) {
        return Err("a zone of the skeleton has no id".into());
    }
    let mut changed = map.clone();
    make(&mut changed, edit, files, candidates)?;
    recount(map, &mut changed);
    let dissolved = dissolve(&mut changed);
    *map = changed;
    Ok(dissolved)
}

/// [`change`]'s edit itself, on a map whose parts and zones were checked.
fn make(
    map: &mut Value,
    edit: &Edit,
    files: &[String],
    candidates: impl FnOnce() -> Result<Vec<String>, String>,
) -> Result<(), String> {
    match edit.clone() {
        Edit::Ignore { folder, ignored } => {
            if !candidates()?.contains(&folder) {
                return Err(format!("{folder} is not a folder the scan asks about"));
            }
            ignore(map, &folder, ignored, files);
        }
        Edit::IgnoreFolder { folder, ignored } => {
            ignore_folder(map, &folder, ignored, files)?;
        }
        Edit::Home { files: loose, part } => home(map, &loose, part.as_deref(), files)?,
        Edit::Merge { part, into } => {
            if part == into || index(map, &into).is_none() {
                return Err(format!("{part} cannot merge into {into}"));
            }
            let at = index(map, &part).ok_or_else(|| format!("no part {part}"))?;
            let gone = parts_mut(map).remove(at);
            let to = index(map, &into).unwrap_or_default();
            let paths = parts_mut(map)[to]["paths"]
                .as_array_mut()
                .ok_or("a part has no paths")?;
            paths.extend(gone["paths"].as_array().cloned().unwrap_or_default());
        }
        Edit::Split { part } => split(map, &part, files)?,
        Edit::Fold { zone } => fold(map, &zone)?,
        Edit::OffFiles { files: chosen } => {
            if chosen.is_empty() {
                return Err("no loose files to leave off".into());
            }
            loose_only(map, &chosen, files)?;
            leave_out_loose(map, files, &chosen);
        }
        Edit::Rename { part, name } => {
            let at = index(map, &part).ok_or_else(|| format!("no part {part}"))?;
            let name = name.trim();
            if name.is_empty() {
                return Err("a part needs a name".into());
            }
            parts_mut(map)[at]["name"] = name.into();
        }
        Edit::LeaveOff { part } => {
            let at = index(map, &part).ok_or_else(|| format!("no part {part}"))?;
            let gone = parts_mut(map).remove(at);
            let paths: Vec<&str> = strings(&gone["paths"]).collect();
            // A pattern inside a folder now ignored goes, as Ignore drops it.
            let mut list: Vec<String> = strings(&map["ignored"])
                .filter(|p| {
                    !paths
                        .iter()
                        .any(|path| path.ends_with('/') && p.starts_with(path))
                })
                .map(String::from)
                .collect();
            list.extend(paths.into_iter().map(String::from));
            list.sort();
            list.dedup();
            map["ignored"] = list.into();
        }
        Edit::SetText {
            part,
            name,
            caption,
            purpose,
        } => {
            let at = index(map, &part).ok_or_else(|| format!("no part {part}"))?;
            let given = [("name", name), ("caption", caption), ("purpose", purpose)];
            if given.iter().all(|(_, text)| text.is_none()) {
                return Err("no text to set".into());
            }
            for (field, text) in given {
                let Some(text) = text else { continue };
                let text = text.trim();
                if text.is_empty() {
                    return Err(format!("a part's {field} cannot be blank"));
                }
                parts_mut(map)[at][field] = text.into();
            }
        }
    }
    Ok(())
}

/// Puts right the count in the name of each part of `changed` that still has the scan's own "N small folders" or "N top-level parts",
/// when its folders are no longer the ones it had in `map`.
fn recount(map: &Value, changed: &mut Value) {
    for part in parts_mut(changed) {
        let was = parts_of(map).iter().find(|was| was["id"] == part["id"]);
        if let Some(was) = was
            && was["name"] == part["name"]
            && let Some(name) = part["name"].as_str()
            && let Some(name) =
                system_map::recounted(name, strings(&was["paths"]), strings(&part["paths"]))
        {
            part["name"] = name.into();
        }
    }
}

/// The one-part rule (#855): removes each zone that fewer than two parts name, drops its remaining part's `zone`, and gives the removed
/// zones with how many parts were left in each. A skeleton left with no zones has no `zones`.
fn dissolve(map: &mut Value) -> Vec<Dissolved> {
    let held = |id: &Value| {
        parts_of(map)
            .iter()
            .filter(|part| &part["zone"] == id)
            .count()
    };
    // Each zone with how many parts name it.
    type Held = Vec<(Value, usize)>;
    let (kept, gone): (Held, Held) = zones_of(map)
        .iter()
        .map(|zone| (zone.clone(), held(&zone["id"])))
        .partition(|(_, left)| *left >= 2);
    for part in parts_mut(map) {
        if gone.iter().any(|(zone, _)| zone["id"] == part["zone"])
            && let Some(fields) = part.as_object_mut()
        {
            fields.remove("zone");
        }
    }
    if kept.is_empty() {
        if let Some(fields) = map.as_object_mut() {
            fields.remove("zones");
        }
    } else {
        map["zones"] = kept.into_iter().map(|(zone, _)| zone).collect();
    }
    gone.into_iter()
        .filter_map(|(zone, left)| {
            Some(Dissolved {
                name: zone["name"].as_str()?.to_string(),
                left,
            })
        })
        .collect()
}

/// Whether the path `pattern` of a skeleton (a folder ending in a slash, a file, or a pattern such as Root files' `*.go`) covers `file`,
/// as the map reads it.
fn covers(pattern: &str, file: &str) -> bool {
    system_map::path_covers(pattern, file)
}

fn strings(value: &Value) -> impl Iterator<Item = &str> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

fn parts_of(map: &Value) -> &[Value] {
    map["parts"].as_array().map_or(&[], Vec::as_slice)
}

fn parts_mut(map: &mut Value) -> &mut Vec<Value> {
    map["parts"]
        .as_array_mut()
        .expect("the skeleton's parts were checked")
}

fn zones_of(map: &Value) -> &[Value] {
    map["zones"].as_array().map_or(&[], Vec::as_slice)
}

/// The skeleton's zones, made a list when it has none.
fn zones_mut(map: &mut Value) -> &mut Vec<Value> {
    if !map["zones"].is_array() {
        map["zones"] = Value::Array(Vec::new());
    }
    map["zones"]
        .as_array_mut()
        .expect("the zones were made a list")
}

fn index(map: &Value, id: &str) -> Option<usize> {
    parts_of(map).iter().position(|part| part["id"] == id)
}

/// Whether `file` is ignored by `check`'s rule: the map file always, else a pattern of the skeleton's `ignored` covers it.
fn ignored(map: &Value, file: &str) -> bool {
    file == system_map::MAP_FILE || strings(&map["ignored"]).any(|pattern| covers(pattern, file))
}

/// The id of the part that owns `file`, by `check`'s rule: none when it is ignored, else the last part with a path covering it.
fn owner<'a>(map: &'a Value, file: &str) -> Option<&'a str> {
    if ignored(map, file) {
        return None;
    }
    let part = parts_of(map)
        .iter()
        .rev()
        .find(|part| strings(&part["paths"]).any(|path| covers(path, file)))?;
    part["id"].as_str()
}

/// The tracked `files` that no part of `map` owns and its `ignored` does not hold, tests among them: the files `check` asks a home for.
pub(crate) fn loose_of(map: &Value, files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|file| !ignored(map, file) && owner(map, file).is_none())
        .cloned()
        .collect()
}

/// Keeps the loose files of `map` among `chosen` off the map, adding to its `ignored`: a top-level folder whose every tracked file is
/// chosen or ignored goes by the folder, so the patterns inside it go, and any other chosen file by its own path.
pub(crate) fn leave_out_loose(map: &mut Value, files: &[String], chosen: &[String]) {
    let loose: std::collections::HashSet<String> = loose_of(map, files)
        .into_iter()
        .filter(|file| chosen.contains(file))
        .collect();
    let whole = |folder: &str| {
        files
            .iter()
            .filter(|file| file.starts_with(folder))
            .all(|file| loose.contains(file) || ignored(map, file))
    };
    let mut added: Vec<String> = loose
        .iter()
        .map(|file| match file.split_once('/') {
            Some((top, _)) if whole(&format!("{top}/")) => format!("{top}/"),
            _ => file.clone(),
        })
        .collect();
    let mut list: Vec<String> = strings(&map["ignored"])
        .filter(|pattern| {
            !added.iter().any(|folder| {
                folder.ends_with('/') && pattern.starts_with(folder.as_str()) && pattern != folder
            })
        })
        .map(String::from)
        .collect();
    added.retain(|pattern| !list.contains(pattern));
    list.extend(added);
    list.sort();
    list.dedup();
    map["ignored"] = list.into();
}

/// An id for a new part or zone at `path`, as the scan gives one: its last folder's words, with its parents' added while the id is
/// taken by a part, zone or link of `map` or a part of `new`, then a number.
fn fresh_id(map: &Value, new: &[Value], path: &str) -> String {
    let links = map["links"].as_array().map_or(&[][..], Vec::as_slice);
    let taken = |id: &str| {
        parts_of(map)
            .iter()
            .chain(zones_of(map))
            .chain(links)
            .chain(new)
            .any(|each| each["id"] == id)
    };
    let words = system_map::id_words(path);
    (1..=words.len())
        .map(|take| words[words.len() - take..].join("-"))
        .chain((2..).map(|n| format!("{}-{n}", words.join("-"))))
        .find(|id| !taken(id))
        .unwrap_or_default()
}

/// Ignores `folder` and drops the paths inside it, a part left with none going; or stops ignoring it, and a folder no part covers that
/// holds code becomes a part of its own.
fn ignore(map: &mut Value, folder: &str, on: bool, files: &[String]) {
    let mut list: Vec<String> = strings(&map["ignored"])
        .filter(|p| *p != folder && !(on && p.starts_with(folder)))
        .map(String::from)
        .collect();
    if on {
        list.push(folder.to_string());
        list.sort();
        map["ignored"] = list.into();
        for part in parts_mut(map).iter_mut() {
            let kept: Vec<String> = strings(&part["paths"])
                .filter(|path| !path.starts_with(folder))
                .map(String::from)
                .collect();
            part["paths"] = kept.into();
        }
        parts_mut(map).retain(|part| {
            part["paths"]
                .as_array()
                .is_some_and(|paths| !paths.is_empty())
        });
        return;
    }
    map["ignored"] = list.into();
    let covered = parts_of(map)
        .iter()
        .any(|part| strings(&part["paths"]).any(|path| covers(path, folder)));
    let code = files
        .iter()
        .any(|file| file.starts_with(folder) && system_map::is_code(file) && !ignored(map, file));
    if !covered && code {
        let id = fresh_id(map, &[], folder);
        parts_mut(map).push(system_map::placeholder_part(
            &id,
            &system_map::folder_title(folder),
            vec![folder.to_string()],
        ));
    }
}

/// Ignores `folder`, a folder of loose files, or stops ignoring it, its files loose again. Ignoring drops the patterns inside the folder, which it covers. A folder that holds a part's files is refused, so
/// no part loses files to `ignored`, which the check reads before the parts' paths.
fn ignore_folder(map: &mut Value, folder: &str, on: bool, files: &[String]) -> Result<(), String> {
    let mut list: Vec<String> = strings(&map["ignored"])
        .filter(|p| *p != folder && !(on && p.starts_with(folder)))
        .map(String::from)
        .collect();
    if on {
        let inside: Vec<&String> = files
            .iter()
            .filter(|file| file.starts_with(folder))
            .collect();
        if !folder.ends_with('/') || inside.iter().all(|file| ignored(map, file)) {
            return Err(format!("{folder} is not a folder of loose files"));
        }
        if let Some(part) = inside.iter().find_map(|file| owner(map, file)) {
            return Err(format!("{folder} holds files of the part {part}"));
        }
        list.push(folder.to_string());
        list.sort();
    } else if !strings(&map["ignored"]).any(|p| p == folder) {
        return Err(format!("{folder} is not ignored"));
    }
    map["ignored"] = list.into();
    Ok(())
}

/// Splits the part `id` by its subfolders (`split_of`): a part of each subfolder of code after it, and it keeps the rest or goes. The
/// parts that result join its zone, or, when it is in none, a new zone named after its first folder path (#855).
fn split(map: &mut Value, id: &str, files: &[String]) -> Result<(), String> {
    let at = index(map, id).ok_or_else(|| format!("no part {id}"))?;
    let (keep, folders) =
        split_of(map, id, files).ok_or_else(|| format!("{id} has no subfolders to split by"))?;
    // A part of several folders names its zone after itself, as its folders have no one name.
    let coded = code_folders(map, at, files);
    let several = coded.len() >= 2;
    let first = coded.into_iter().next().unwrap_or_default();
    let own_name = parts_of(map)[at]["name"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let zone = parts_of(map)[at]["zone"].as_str().map(String::from);
    let mut new: Vec<Value> = Vec::new();
    for folder in &folders {
        let id = fresh_id(map, &new, folder);
        new.push(system_map::placeholder_part(
            &id,
            &system_map::folder_title(folder),
            vec![folder.clone()],
        ));
    }
    let after = if keep.is_empty() {
        parts_mut(map).remove(at);
        at
    } else {
        parts_mut(map)[at]["paths"] = keep.into();
        at + 1
    };
    // The parts that result: the kept part, when it stays, and the new ones after it.
    let made = at..after + new.len();
    parts_mut(map).splice(after..after, new);
    let zone = zone.unwrap_or_else(|| {
        // A zone's text is a part's placeholder text, which the check passes until First map writes it.
        let (named, name) = if several {
            (own_name.clone(), own_name)
        } else {
            (first.clone(), system_map::folder_title(&first))
        };
        let id = fresh_id(map, &[], &named);
        let part = system_map::placeholder_part(&id, &name, Vec::new());
        zones_mut(map).push(serde_json::json!({
            "id": part["id"],
            "name": part["name"],
            "caption": part["caption"],
            "purpose": part["purpose"],
        }));
        id
    });
    for part in &mut parts_mut(map)[made] {
        part["zone"] = zone.clone().into();
    }
    Ok(())
}

/// Back to one part: merges the parts of the zone `zone` into its first part in the skeleton's order, as Merge joins paths, and removes
/// the zone (#855).
fn fold(map: &mut Value, zone: &str) -> Result<(), String> {
    let members: Vec<usize> = (0..parts_of(map).len())
        .filter(|&at| parts_of(map)[at]["zone"] == zone)
        .collect();
    let (Some((&first, rest)), true) = (
        members.split_first(),
        zones_of(map).iter().any(|each| each["id"] == zone),
    ) else {
        return Err(format!("no zone {zone}"));
    };
    let parts = parts_mut(map);
    let paths: Vec<Value> = rest
        .iter()
        .flat_map(|&at| parts[at]["paths"].as_array().cloned().unwrap_or_default())
        .collect();
    for &at in rest.iter().rev() {
        parts.remove(at);
    }
    let kept = parts[first]
        .as_object_mut()
        .ok_or("a part is not an object")?;
    kept.remove("zone");
    kept.get_mut("paths")
        .and_then(Value::as_array_mut)
        .ok_or("a part has no paths")?
        .extend(paths);
    zones_mut(map).retain(|each| each["id"] != zone);
    Ok(())
}

/// Refuses any of `chosen` that is not a loose file of `map` among the tracked `files`.
fn loose_only(map: &Value, chosen: &[String], files: &[String]) -> Result<(), String> {
    match chosen
        .iter()
        .find(|file| !files.contains(file) || ignored(map, file) || owner(map, file).is_some())
    {
        Some(file) => Err(format!("{file} is not a loose file")),
        None => Ok(()),
    }
}

/// Gives the loose files `loose` to the part `to`, or to a new part when it is none: the deepest folder holding them whole when it
/// would own only them, else each by its own path. A new part is named after that folder's top-level folder (Root at the root).
pub(crate) fn home(
    map: &mut Value,
    loose: &[String],
    to: Option<&str>,
    files: &[String],
) -> Result<(), String> {
    if loose.is_empty() {
        return Err("no loose files to give".into());
    }
    loose_only(map, loose, files)?;
    // The deepest folder that holds every file, none when it is the root.
    let mut folder = loose[0]
        .rsplit_once('/')
        .map_or(String::new(), |(dir, _)| format!("{dir}/"));
    while !loose.iter().all(|file| file.starts_with(&folder)) {
        folder = folder
            .trim_end_matches('/')
            .rsplit_once('/')
            .map_or(String::new(), |(dir, _)| format!("{dir}/"));
    }
    let shared = !folder.is_empty();
    // Whole when it would own only these files: no part's path is inside it, and each other file in it is ignored.
    let whole = shared
        && !parts_of(map)
            .iter()
            .any(|part| strings(&part["paths"]).any(|path| path.starts_with(&folder)))
        && files
            .iter()
            .filter(|file| file.starts_with(&folder))
            .all(|file| loose.contains(file) || ignored(map, file));
    let paths: Vec<String> = if whole {
        vec![folder.clone()]
    } else {
        loose.to_vec()
    };
    match to {
        Some(id) => {
            let at = index(map, id).ok_or_else(|| format!("no part {id}"))?;
            let list = parts_mut(map)[at]["paths"]
                .as_array_mut()
                .ok_or("a part has no paths")?;
            list.extend(paths.into_iter().map(Value::from));
        }
        None => {
            // Named after its top-level folder, so `bench/truce/` and `plugins/truce/` are Bench and Plugins, not two Truces.
            let (at, name) = if shared {
                let top = folder.split_once('/').map_or("", |(top, _)| top);
                (folder.as_str(), system_map::folder_title(top))
            } else {
                ("root", "Root".to_string())
            };
            let id = fresh_id(map, &[], at);
            parts_mut(map).push(system_map::placeholder_part(&id, &name, paths));
        }
    }
    Ok(())
}

/// The folders the paths of the part at `at` name (those ending in a slash, with no `*`) that hold code of its own.
fn code_folders(map: &Value, at: usize, files: &[String]) -> Vec<String> {
    let part = &parts_of(map)[at];
    let holds_code = |folder: &&str| {
        files.iter().any(|file| {
            file.starts_with(folder)
                && system_map::is_code(file)
                && owner(map, file) == part["id"].as_str()
        })
    };
    strings(&part["paths"])
        .filter(|path| path.ends_with('/') && !path.contains('*'))
        .filter(holds_code)
        .map(String::from)
        .collect()
}

/// How the part `id` splits by subfolders, when it does: the paths it keeps and the folders of code that become parts. A part with
/// code in one of its folders keeps its other paths and, of that folder, the files right in it and the subfolders with no code, and
/// each subfolder of code becomes a part; a part with code in several folders (a remainder, "N small folders") keeps its other paths
/// and each of its folders of code becomes a part, not their subfolders. None unless that leaves two parts owning code.
fn split_of(map: &Value, id: &str, files: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    let at = index(map, id)?;
    let owned: Vec<&String> = files
        .iter()
        .filter(|file| owner(map, file) == Some(id))
        .collect();
    let (mut keep, mut folders) = (Vec::new(), Vec::new());
    let coded = code_folders(map, at, files);
    for path in strings(&parts_of(map)[at]["paths"]) {
        if !coded.iter().any(|folder| folder == path) {
            keep.push(path.to_string());
            continue;
        }
        if coded.len() >= 2 {
            folders.push(path.to_string());
            continue;
        }
        let mut children: BTreeMap<String, bool> = BTreeMap::new();
        for file in owned.iter().filter(|file| file.starts_with(path)) {
            match file[path.len()..].split_once('/') {
                Some((child, _)) => {
                    *children.entry(format!("{path}{child}/")).or_default() |=
                        system_map::is_code(file);
                }
                None => keep.push(file.to_string()),
            }
        }
        for (child, code) in children {
            if code {
                folders.push(child);
            } else {
                keep.push(child);
            }
        }
    }
    let keeps_code = owned
        .iter()
        .any(|file| system_map::is_code(file) && keep.iter().any(|path| covers(path, file)));
    (folders.len() + usize::from(keeps_code) >= 2).then_some((keep, folders))
}

/// Only the person's choices survive the scan (#1277). The page replays them over today's tracked files.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Choices {
    pub placed: BTreeMap<String, String>,
    pub own: Vec<Edit>,
}

fn choices_file(main: &str) -> Result<PathBuf, String> {
    crate::pr_briefs::project_path("first-map", main)
        .map(|path| path.with_extension("scan.json"))
        .ok_or_else(|| "no data folder for scan choices".into())
}

/// None when the file is missing or does not read, broken or from a newer plotkeeper: the scan opens anyway, and the file is kept.
fn read_choices(main: &str) -> Result<Choices, String> {
    let file = choices_file(main)?;
    let _guard = crate::map_edits::lock();
    let read = fs::read(&file)
        .map_err(|e| e.to_string())
        .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|e| e.to_string()));
    Ok(read.unwrap_or_else(|why| {
        if file.exists() {
            log::warn!("scan choices: {} does not read: {why}", file.display());
        }
        Choices::default()
    }))
}

/// Keep changes separately from the build, so ending or discarding it leaves them intact.
pub fn map_scan_save(project: String, choices: Choices) -> Result<(), String> {
    let main = studio_workbench::main_checkout(Path::new(&project))?;
    let file = choices_file(&main)?;
    let _guard = crate::map_edits::lock();
    fs::create_dir_all(file.parent().expect("first-map folder"))
        .and_then(|()| studio_workbench::write_atomic(&file, &serde_json::to_vec(&choices)?))
        .map_err(|e| format!("cannot save scan choices: {e}"))
}

/// `map_scan`: the fresh scan of `project`'s main checkout, its saved choices and drafting options.
pub fn map_scan(
    runner: &crate::runner::Runner,
    drafts: &crate::map_draft::MapDrafts,
    project: String,
) -> Result<MapScan, String> {
    let main = studio_workbench::main_checkout(Path::new(&project))?;
    let mut scan = scan_main(Path::new(&main))?;
    scan.choices = read_choices(&main)?;
    Ok(with_draft_options(
        runner,
        scan,
        claude_found,
        |project, id| drafts.unfinished(project, id),
    ))
}

/// The scan of the main checkout of `repo`: the skeleton gets the edges `check_text` computes on it as
/// `import` links, one per pair of parts in the edge's direction, with no reason, as Accept writes them (#753, "The map written").
pub(crate) fn scan_of(repo: &Path) -> Result<MapScan, String> {
    let main = studio_workbench::main_checkout(repo)?;
    scan_main(Path::new(&main))
}

fn scan_main(root: &Path) -> Result<MapScan, String> {
    let found = system_map::scan(root)?;
    let files = system_map::tracked_files(root)?;
    let map = found.map.clone();
    Ok(screen_of(root, map, found, files))
}

/// The edges `report` computed on `map`, as `import` links: one per pair of parts in the edge's direction, `<from>-<to>`, with no
/// reason, which an `import` link needs none of (`system-map/src/edges.rs`). A link's id gives way when it is taken by another of the
/// map's ids or an earlier link's, a zone made before the line was drawn among them (#855), and gets the first free number.
pub(crate) fn import_links(report: &system_map::Report, map: &Value) -> Value {
    let mut taken: std::collections::HashSet<String> =
        ["parts", "actors", "laws", "flows", "zones"]
            .iter()
            .flat_map(|kind| map[kind].as_array().into_iter().flatten())
            .filter_map(|each| each["id"].as_str().map(String::from))
            .collect();
    report
        .edges
        .iter()
        .map(|edge| {
            let base = format!("{}-{}", edge.from, edge.to);
            let id = std::iter::once(base.clone())
                .chain((2..).map(|n| format!("{base}-{n}")))
                .find(|id| !taken.contains(id))
                .unwrap_or_default();
            taken.insert(id.clone());
            serde_json::json!({
                "id": id,
                "from": edge.from,
                "to": edge.to,
                "kind": "import",
            })
        })
        .collect()
}

/// The scan screen of the skeleton `map`: it gets the edges `check_text` computes on it as `import` links, one per pair of parts in the
/// edge's direction, with no reason, as Accept writes them (#753, "The map written"); its loose files, ticks and splits are its own.
fn screen_of(root: &Path, mut map: Value, found: system_map::Scan, files: Vec<String>) -> MapScan {
    let mut report = system_map::check_text(root, files.clone(), &map.to_string());
    map["links"] = import_links(&report, &map);
    report.links = serde_json::from_value(map["links"].clone()).expect("computed import links");
    let loose = |tests: bool| -> Vec<String> {
        let free = |file: &&String| {
            system_map::is_test(file) == tests
                && !ignored(&map, file)
                && owner(&map, file).is_none()
        };
        files.iter().filter(free).cloned().collect()
    };
    let ids = parts_of(&map).iter().filter_map(|part| part["id"].as_str());
    let splits = ids
        .filter_map(|id| split_of(&map, id, &files).map(|(_, folders)| (id.to_string(), folders)))
        .collect();
    let ignore_candidates: Vec<system_map::IgnoreCandidate> = found
        .ignore_candidates
        .into_iter()
        .map(|c| system_map::IgnoreCandidate {
            ticked: strings(&map["ignored"]).any(|p| p == c.path),
            path: c.path,
        })
        .collect();
    let (loose_files, loose_tests) = (loose(false), loose(true));
    let placements = system_map::placements(
        &map,
        &[loose_files.as_slice(), &loose_tests].concat(),
        &ignore_candidates,
        &files,
    );
    let sizes = report
        .parts
        .iter()
        .map(|part| (part.id.clone(), part.files.len()))
        .collect();
    let fallback = crate::map_draft::groups_by_size(&map, &report)
        .iter()
        .any(|group| system_map::facts::would_fallback(root, &report, group));
    MapScan {
        choices: Choices::default(),
        fallback,
        files: sizes,
        read_languages: found.read_languages,
        unread_languages: found.unread_languages,
        unrecognised: found.unrecognised,
        run_unavailable: None,
        ignore_candidates,
        loose_files,
        loose_tests,
        placements,
        splits,
        map: map.to_string(),
        dissolved: Vec::new(),
        estimate: None,
        ms_per_part: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_test_support::{git, repo};

    fn write(root: &Path, file: &str, text: &str) {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn check_build_history(dir: &Path, scan: MapScan) {
        // Three drafts per stage, each with one facts group and one much dearer fallback.
        let mut lines = Vec::new();
        for kind in ["first-map", "law-draft"] {
            for draft in 1..=3 {
                for fallback in [false, true] {
                    lines.push(
                        serde_json::json!({
                            "id":format!("{kind}-{draft}-{fallback}"), "at":draft, "project":"app",
                            "kind":kind, "subject":format!("draft-{draft}"), "outcome":"done",
                            "model":"opus", "units":1, "fallback":fallback,
                            "cost":if fallback { 10.0 } else { 0.20 }
                        })
                        .to_string(),
                    );
                }
            }
        }
        write(dir, "background-runs.jsonl", &lines.join("\n"));
        let runner =
            crate::runner::Runner::new(crate::runner::Config::beside(&dir.join("events.jsonl")));
        let measured = with_draft_options(&runner, scan.clone(), || true, |_, _| false);
        assert_eq!(measured.estimate.unwrap().text, "$10.20 API price");
        // A cancelled run disqualifies the whole batch even with a later success.
        // A denied tool still permits writer text, just as in map_draft.
        for (draft, outcomes, price) in [
            ("stopped", vec!["cancelled", "done"], 100.0),
            ("unrecovered", vec!["failed"], 200.0),
            // A run already in progress cannot have retried this failure.
            ("parallel", vec!["failed", "done"], 50.0),
            ("retry", vec!["failed", "done"], 4.0),
            ("denials", vec!["denied"], 1.0),
            ("active", vec!["done"], 300.0),
        ] {
            for (n, outcome) in outcomes.into_iter().enumerate() {
                lines.push(serde_json::json!({
                    "id":format!("{draft}-{n}"), "at":10+n, "project":"app", "kind":"first-map",
                    "duration_ms":if draft == "parallel" { 5000 } else { 500 },
                    "subject":draft,"outcome":outcome,"model":"opus","units":(n==0).then_some(1),"cost":price
                }).to_string());
            }
        }
        write(dir, "background-runs.jsonl", &lines.join("\n"));
        let measured = with_draft_options(&runner, scan, || true, |_, id| id == "active");
        assert_eq!(measured.estimate.unwrap().text, "$2.00–$16.00 API price");
    }

    #[test]
    fn the_scan_screen_gets_the_parts_their_file_counts_the_computed_links_and_the_languages() {
        let (dir, _main) = repo();
        write(
            dir.path(),
            "src/app/main.ts",
            "import { b } from \"../lib/b\";\n",
        );
        write(dir.path(), "src/app/more.ts", "export const x = 1;\n");
        write(dir.path(), "src/lib/b.ts", "export const b = 1;\n");
        write(dir.path(), "src/lib/tool.rb", "puts 1\n");
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-q", "-m", "Code"]);
        let scan = scan_of(dir.path()).unwrap();
        let map: serde_json::Value = serde_json::from_str(&scan.map).unwrap();
        let paths: Vec<&str> = map["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|part| part["paths"][0].as_str().unwrap())
            .collect();
        assert_eq!(paths, ["src/app/", "src/lib/"]);
        assert_eq!(
            scan.files,
            BTreeMap::from([("app".to_string(), 2), ("lib".to_string(), 2)])
        );
        assert_eq!(
            map["links"],
            serde_json::json!([{ "id": "app-lib", "from": "app", "to": "lib", "kind": "import" }])
        );
        assert_eq!(scan.read_languages, ["TypeScript"]);
        assert_eq!(scan.unread_languages, ["Ruby"]);
        for (supported, found, reason) in [
            (false, false, Some(crate::runner::RUNS_NEED_A_SANDBOX)),
            (
                true,
                false,
                Some("Needs the claude CLI, which is not on your PATH."),
            ),
            (true, true, None),
        ] {
            let runner = crate::runner::Runner::new(crate::runner::Config {
                runs_supported: supported,
                file_tool_runs: false,
                ..crate::runner::Config::beside(&dir.path().join("events.jsonl"))
            });
            let scan = with_draft_options(
                &runner,
                scan.clone(),
                || {
                    assert!(supported, "an unsupported runner must skip Claude lookup");
                    found
                },
                |_, _| false,
            );
            let answer = serde_json::to_value(scan).unwrap();
            assert_eq!(answer["estimate"]["text"], "$0.08–$0.50 API price");
            assert_eq!(answer["fallback"], false);
            assert_eq!(
                answer.get("run_unavailable"),
                Some(&serde_json::json!(reason))
            );
        }
        check_build_history(dir.path(), scan);
        write(
            dir.path(),
            "src/app/main.ts",
            &format!(
                "import {{ b }} from \"../lib/b\";\n// {}",
                "0".repeat(240_000)
            ),
        );
        let scan = scan_of(dir.path()).unwrap();
        assert_eq!(serde_json::to_value(scan).unwrap()["fallback"], true);
    }

    /// The skeleton's zones as (id, name, the ids of the parts naming it), and the zones the edit dissolved as (name, parts left).
    type Zoned = (Vec<(String, String, Vec<String>)>, Vec<(String, usize)>);
    /// The skeleton's parts as (id, name, paths), its links as (from, to), the loose files and tests, the ticked candidates, the
    /// splits and the zones.
    type Seen = (
        Vec<(String, String, Vec<String>)>,
        Vec<(String, String)>,
        Vec<String>,
        Vec<String>,
        Vec<String>,
        BTreeMap<String, Vec<String>>,
        Zoned,
    );
    fn seen(scan: &MapScan) -> Seen {
        let map: serde_json::Value = serde_json::from_str(&scan.map).unwrap();
        let strings = |value: &serde_json::Value| -> Vec<String> {
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect()
        };
        let parts = map["parts"].as_array().unwrap().iter();
        let ends = |link: &serde_json::Value| {
            (
                link["from"].as_str().unwrap().to_string(),
                link["to"].as_str().unwrap().to_string(),
            )
        };
        let text = |value: &serde_json::Value| value.as_str().unwrap().to_string();
        let zones = map["zones"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|zone| {
                let members = map["parts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|part| part["zone"] == zone["id"])
                    .map(|part| text(&part["id"]))
                    .collect();
                (text(&zone["id"]), text(&zone["name"]), members)
            })
            .collect();
        (
            parts
                .map(|part| {
                    (
                        text(&part["id"]),
                        text(&part["name"]),
                        strings(&part["paths"]),
                    )
                })
                .collect(),
            map["links"].as_array().unwrap().iter().map(ends).collect(),
            scan.loose_files.clone(),
            scan.loose_tests.clone(),
            scan.ignore_candidates
                .iter()
                .filter(|c| c.ticked)
                .map(|c| c.path.clone())
                .collect(),
            scan.splits.clone(),
            (
                zones,
                scan.dissolved
                    .iter()
                    .map(|zone| (zone.name.clone(), zone.left))
                    .collect(),
            ),
        )
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "a table test: the fixture repository, then one row an edit with all it changes"
    )]
    fn each_edit_of_the_skeleton_changes_its_parts_and_the_lines_are_computed_again() {
        let (dir, _main) = repo();
        let code = [
            (
                "src/app/main.ts",
                "import { b } from \"../lib/b\";\nimport { c } from \"../lib/core/c\";\n",
            ),
            ("src/app/more.ts", "export const x = 1;\n"),
            ("src/lib/b.ts", "export const b = 1;\n"),
            ("src/lib/core/c.ts", "export const c = 1;\n"),
            ("src/lib/core/deep/d.ts", "export const d = 1;\n"),
            ("src/lib/edge/e.ts", "export const e = 1;\n"),
            (
                "src/snapshot-copy/s.ts",
                "import { b } from \"../lib/b\";\n",
            ),
            ("src/index.ts", "import { b } from \"./lib/b\";\n"),
            ("docs/guide.md", "# Guide\n"),
            ("docs/src/lib/notes.md", "# Notes\n"),
            ("plugins/truce/hooks/hook.md", "# Hook\n"),
            ("plugins/truce/readme.md", "# Truce\n"),
            ("tests/b.test.ts", "import { b } from \"../src/lib/b\";\n"),
            ("vendor/x/v.ts", "import { b } from \"../../src/lib/b\";\n"),
            ("vendor/y/w.ts", "export const w = 1;\n"),
        ];
        for (file, text) in code {
            write(dir.path(), file, text);
        }
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-q", "-m", "Code"]);
        // The skeleton the page holds before the person's edits, cut by hand into the parts the edits below work on: the scan's own
        // cut splits a folder by size, so no part would be left to split by subfolders.
        let found = system_map::scan(dir.path()).unwrap();
        let mut skeleton = found.map.clone();
        skeleton["parts"] = ["app", "lib", "snapshot-copy"]
            .iter()
            .zip(["src/app/", "src/lib/", "src/snapshot-copy/"])
            .map(|(id, path)| {
                system_map::placeholder_part(id, &system_map::folder_title(id), vec![path.into()])
            })
            .collect();
        let files = system_map::tracked_files(dir.path()).unwrap();
        let scan = screen_of(dir.path(), skeleton, found, files);
        let s = |items: &[&str]| -> Vec<String> { items.iter().map(ToString::to_string).collect() };
        let named =
            |id: &str, name: &str, paths: &[&str]| (id.to_string(), name.to_string(), s(paths));
        // A part named as the scan names a folder's: its id's words, capitalised.
        let part = |id: &str, paths: &[&str]| named(id, &system_map::folder_title(id), paths);
        let link = |from: &str, to: &str| (from.to_string(), to.to_string());
        let lib_splits =
            BTreeMap::from([("lib".to_string(), s(&["src/lib/core/", "src/lib/edge/"]))]);
        let (app, lib, copy) = (
            part("app", &["src/app/"]),
            part("lib", &["src/lib/"]),
            part("snapshot-copy", &["src/snapshot-copy/"]),
        );
        let first_links = vec![link("app", "lib"), link("snapshot-copy", "lib")];
        let zone =
            |id: &str, name: &str, parts: &[&str]| (id.to_string(), name.to_string(), s(parts));
        let lib_kept = part("lib", &["src/lib/b.ts"]);
        let split_lib = vec![
            app.clone(),
            lib_kept.clone(),
            part("core", &["src/lib/core/"]),
            part("edge", &["src/lib/edge/"]),
            copy.clone(),
        ];
        let split_links = vec![
            link("app", "core"),
            link("app", "lib"),
            link("snapshot-copy", "lib"),
        ];
        let core_splits = BTreeMap::from([("core".to_string(), s(&["src/lib/core/deep/"]))]);
        let loose = s(&[
            "docs/guide.md",
            "docs/src/lib/notes.md",
            "plugins/truce/hooks/hook.md",
            "plugins/truce/readme.md",
            "src/index.ts",
        ]);
        let flat = || -> Zoned { (vec![], vec![]) };
        let cases: Vec<(&str, Vec<Edit>, Seen)> = vec![
            (
                "the scan as it came: a sure candidate ticked, a loose file and a loose test, lib splittable",
                vec![],
                (
                    vec![app.clone(), lib.clone(), copy.clone()],
                    first_links.clone(),
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "ignoring a candidate drops its part and its line",
                vec![Edit::Ignore {
                    folder: "src/snapshot-copy/".into(),
                    ignored: true,
                }],
                (
                    vec![app.clone(), lib.clone()],
                    vec![link("app", "lib")],
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["src/snapshot-copy/", "vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "no longer ignoring a candidate makes it a part, with its lines",
                vec![Edit::Ignore {
                    folder: "vendor/".into(),
                    ignored: false,
                }],
                (
                    vec![
                        app.clone(),
                        lib.clone(),
                        copy.clone(),
                        part("vendor", &["vendor/"]),
                    ],
                    vec![
                        link("app", "lib"),
                        link("snapshot-copy", "lib"),
                        link("vendor", "lib"),
                    ],
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&[]),
                    BTreeMap::from([
                        ("lib".to_string(), s(&["src/lib/core/", "src/lib/edge/"])),
                        ("vendor".to_string(), s(&["vendor/x/", "vendor/y/"])),
                    ]),
                    flat(),
                ),
            ),
            (
                "ignoring the folders of a loose file and a loose test leaves them out of the loose lists, and the check",
                vec![
                    Edit::IgnoreFolder {
                        folder: "docs/".into(),
                        ignored: true,
                    },
                    Edit::IgnoreFolder {
                        folder: "tests/".into(),
                        ignored: true,
                    },
                ],
                (
                    vec![app.clone(), lib.clone(), copy.clone()],
                    first_links.clone(),
                    s(&[
                        "plugins/truce/hooks/hook.md",
                        "plugins/truce/readme.md",
                        "src/index.ts",
                    ]),
                    s(&[]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "a loose folder ignored, then no longer, is loose again, with no part made of it",
                vec![
                    Edit::IgnoreFolder {
                        folder: "docs/".into(),
                        ignored: true,
                    },
                    Edit::IgnoreFolder {
                        folder: "docs/".into(),
                        ignored: false,
                    },
                ],
                (
                    vec![app.clone(), lib.clone(), copy.clone()],
                    first_links.clone(),
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "a loose file given to a part joins it by name, since its folder holds other parts",
                vec![Edit::Home {
                    files: s(&["src/index.ts"]),
                    part: Some("app".into()),
                }],
                (
                    vec![
                        part("app", &["src/app/", "src/index.ts"]),
                        lib.clone(),
                        copy.clone(),
                    ],
                    first_links.clone(),
                    s(&[
                        "docs/guide.md",
                        "docs/src/lib/notes.md",
                        "plugins/truce/hooks/hook.md",
                        "plugins/truce/readme.md",
                    ]),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "a loose file that is not code given a new part makes a part named after its folder, of that file alone while the \
                 folder holds other loose files",
                vec![Edit::Home {
                    files: s(&["docs/guide.md"]),
                    part: None,
                }],
                (
                    vec![
                        app.clone(),
                        lib.clone(),
                        copy.clone(),
                        part("docs", &["docs/guide.md"]),
                    ],
                    first_links.clone(),
                    s(&[
                        "docs/src/lib/notes.md",
                        "plugins/truce/hooks/hook.md",
                        "plugins/truce/readme.md",
                        "src/index.ts",
                    ]),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "a loose test given a new part makes one of its folder; a test's imports draw no line",
                vec![Edit::Home {
                    files: s(&["tests/b.test.ts"]),
                    part: None,
                }],
                (
                    vec![
                        app.clone(),
                        lib.clone(),
                        copy.clone(),
                        part("tests", &["tests/"]),
                    ],
                    first_links.clone(),
                    loose.clone(),
                    s(&[]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "a merge leaves one part with both folders, and the line between them goes",
                vec![Edit::Merge {
                    part: "app".into(),
                    into: "lib".into(),
                }],
                (
                    vec![part("lib", &["src/lib/", "src/app/"]), copy.clone()],
                    vec![link("snapshot-copy", "lib")],
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    BTreeMap::from([("lib".to_string(), s(&["src/lib/", "src/app/"]))]),
                    flat(),
                ),
            ),
            (
                "a split of a part in no zone makes a part of each subfolder of code, the folder's own files staying, and a zone of \
                 them named after the folder, by the new-part id rule; the lines follow",
                vec![Edit::Split { part: "lib".into() }],
                (
                    split_lib.clone(),
                    split_links.clone(),
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    core_splits.clone(),
                    (
                        vec![zone("src-lib", "Lib", &["lib", "core", "edge"])],
                        vec![],
                    ),
                ),
            ),
            (
                "a split of a part in a zone adds its new parts to that zone and makes no zone",
                vec![
                    Edit::Split { part: "lib".into() },
                    Edit::Split {
                        part: "core".into(),
                    },
                ],
                (
                    vec![
                        app.clone(),
                        lib_kept.clone(),
                        part("core", &["src/lib/core/c.ts"]),
                        part("deep", &["src/lib/core/deep/"]),
                        part("edge", &["src/lib/edge/"]),
                        copy.clone(),
                    ],
                    split_links.clone(),
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    BTreeMap::new(),
                    (
                        vec![zone("src-lib", "Lib", &["lib", "core", "deep", "edge"])],
                        vec![],
                    ),
                ),
            ),
            (
                "a part of several folders splits into those folders, not their subfolders, and its zone is named after the part",
                vec![
                    Edit::Merge {
                        part: "lib".into(),
                        into: "app".into(),
                    },
                    Edit::Split { part: "app".into() },
                ],
                (
                    vec![
                        named("src-app", "App", &["src/app/"]),
                        lib.clone(),
                        copy.clone(),
                    ],
                    vec![link("snapshot-copy", "lib"), link("src-app", "lib")],
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    (vec![zone("app", "App", &["src-app", "lib"])], vec![]),
                ),
            ),
            (
                "merging a zone's parts out until one is left dissolves the zone; the merged part joins its target's zone, here none",
                vec![
                    Edit::Split { part: "lib".into() },
                    Edit::Merge {
                        part: "core".into(),
                        into: "app".into(),
                    },
                    Edit::Merge {
                        part: "edge".into(),
                        into: "app".into(),
                    },
                ],
                (
                    vec![
                        part("app", &["src/app/", "src/lib/core/", "src/lib/edge/"]),
                        lib_kept.clone(),
                        copy.clone(),
                    ],
                    first_links.clone(),
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    BTreeMap::from([(
                        "app".to_string(),
                        s(&["src/app/", "src/lib/core/", "src/lib/edge/"]),
                    )]),
                    (vec![], vec![("Lib".to_string(), 1)]),
                ),
            ),
            (
                "merging a zone's last two parts together dissolves it",
                vec![
                    Edit::Split { part: "lib".into() },
                    Edit::Merge {
                        part: "core".into(),
                        into: "app".into(),
                    },
                    Edit::Merge {
                        part: "edge".into(),
                        into: "lib".into(),
                    },
                ],
                (
                    vec![
                        part("app", &["src/app/", "src/lib/core/"]),
                        part("lib", &["src/lib/b.ts", "src/lib/edge/"]),
                        copy.clone(),
                    ],
                    first_links.clone(),
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    BTreeMap::from([("app".to_string(), s(&["src/app/", "src/lib/core/"]))]),
                    (vec![], vec![("Lib".to_string(), 1)]),
                ),
            ),
            (
                "leaving out a folder that held a zone's parts dissolves the zone, none of its parts left",
                vec![
                    Edit::Ignore {
                        folder: "vendor/".into(),
                        ignored: false,
                    },
                    Edit::Split {
                        part: "vendor".into(),
                    },
                    Edit::Ignore {
                        folder: "vendor/".into(),
                        ignored: true,
                    },
                ],
                (
                    vec![app.clone(), lib.clone(), copy.clone()],
                    first_links.clone(),
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    (vec![], vec![("Vendor".to_string(), 0)]),
                ),
            ),
            (
                "back to one part merges the zone's parts into its first one and removes the zone",
                vec![
                    Edit::Split { part: "lib".into() },
                    Edit::Fold {
                        zone: "src-lib".into(),
                    },
                ],
                (
                    vec![
                        app.clone(),
                        part("lib", &["src/lib/b.ts", "src/lib/core/", "src/lib/edge/"]),
                        copy.clone(),
                    ],
                    first_links.clone(),
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "a new part's id passes over a zone's id and a link's: here src-lib, the zone's",
                vec![
                    Edit::Split { part: "lib".into() },
                    Edit::Home {
                        files: s(&["docs/src/lib/notes.md"]),
                        part: None,
                    },
                ],
                (
                    [
                        split_lib.clone(),
                        vec![named("docs-src-lib", "Docs", &["docs/src/lib/"])],
                    ]
                    .concat(),
                    split_links.clone(),
                    s(&[
                        "docs/guide.md",
                        "plugins/truce/hooks/hook.md",
                        "plugins/truce/readme.md",
                        "src/index.ts",
                    ]),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    core_splits.clone(),
                    (
                        vec![zone("src-lib", "Lib", &["lib", "core", "edge"])],
                        vec![],
                    ),
                ),
            ),
            (
                "a new part's id passes over a zone's id and a link's: here src-lib, the link's",
                vec![
                    Edit::Home {
                        files: s(&["src/index.ts"]),
                        part: None,
                    },
                    Edit::Home {
                        files: s(&["docs/src/lib/notes.md"]),
                        part: None,
                    },
                ],
                (
                    vec![
                        app.clone(),
                        lib.clone(),
                        copy.clone(),
                        part("src", &["src/index.ts"]),
                        named("docs-src-lib", "Docs", &["docs/src/lib/"]),
                    ],
                    [first_links.clone(), vec![link("src", "lib")]].concat(),
                    s(&[
                        "docs/guide.md",
                        "plugins/truce/hooks/hook.md",
                        "plugins/truce/readme.md",
                    ]),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "a link's id passes over a zone's id: the line src to lib, drawn after the zone src-lib was made",
                vec![
                    Edit::Split { part: "lib".into() },
                    Edit::Home {
                        files: s(&["src/index.ts"]),
                        part: None,
                    },
                ],
                (
                    [split_lib.clone(), vec![part("src", &["src/index.ts"])]].concat(),
                    [split_links.clone(), vec![link("src", "lib")]].concat(),
                    s(&[
                        "docs/guide.md",
                        "docs/src/lib/notes.md",
                        "plugins/truce/hooks/hook.md",
                        "plugins/truce/readme.md",
                    ]),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    core_splits.clone(),
                    (
                        vec![zone("src-lib", "Lib", &["lib", "core", "edge"])],
                        vec![],
                    ),
                ),
            ),
            (
                "files only in subfolders given a new part make one of their deepest folder, named after its top-level folder, not Root",
                vec![Edit::Home {
                    files: s(&["plugins/truce/hooks/hook.md", "plugins/truce/readme.md"]),
                    part: None,
                }],
                (
                    vec![
                        app.clone(),
                        lib.clone(),
                        copy.clone(),
                        named("truce", "Plugins", &["plugins/truce/"]),
                    ],
                    first_links.clone(),
                    s(&["docs/guide.md", "docs/src/lib/notes.md", "src/index.ts"]),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "off files leave the leftover of a folder that holds parts off the map, by its own paths",
                vec![Edit::OffFiles {
                    files: s(&["src/index.ts"]),
                }],
                (
                    vec![app.clone(), lib.clone(), copy.clone()],
                    first_links.clone(),
                    s(&[
                        "docs/guide.md",
                        "docs/src/lib/notes.md",
                        "plugins/truce/hooks/hook.md",
                        "plugins/truce/readme.md",
                    ]),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "a rename changes only the part's name",
                vec![Edit::Rename {
                    part: "app".into(),
                    name: " Front end ".into(),
                }],
                (
                    vec![
                        named("app", "Front end", &["src/app/"]),
                        lib.clone(),
                        copy.clone(),
                    ],
                    first_links.clone(),
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "leave off drops the part and its line, its folder ignored",
                vec![Edit::LeaveOff {
                    part: "snapshot-copy".into(),
                }],
                (
                    vec![app.clone(), lib.clone()],
                    vec![link("app", "lib")],
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["src/snapshot-copy/", "vendor/"]),
                    lib_splits.clone(),
                    flat(),
                ),
            ),
            (
                "leave off of a zone's part dissolves the zone left with one",
                vec![
                    Edit::Split { part: "lib".into() },
                    Edit::LeaveOff {
                        part: "core".into(),
                    },
                    Edit::LeaveOff {
                        part: "edge".into(),
                    },
                ],
                (
                    vec![app.clone(), lib_kept.clone(), copy.clone()],
                    vec![link("app", "lib"), link("snapshot-copy", "lib")],
                    loose.clone(),
                    s(&["tests/b.test.ts"]),
                    s(&["vendor/"]),
                    BTreeMap::new(),
                    (vec![], vec![("Lib".to_string(), 1)]),
                ),
            ),
        ];
        // The placements, by the rule: docs/ and plugins/ hold no code, src/ holds parts beside its loose code, tests/ is code no part
        // holds, and the suspected copy stays on the map.
        let placed: Vec<(&str, system_map::Place, &str)> = scan
            .placements
            .iter()
            .map(|row| (row.folder.as_str(), row.place, row.reason.as_str()))
            .collect();
        assert_eq!(
            placed,
            [
                ("docs/", system_map::Place::Off, "No code"),
                ("plugins/", system_map::Place::Off, "No code"),
                (
                    "src/",
                    system_map::Place::New,
                    "Code beside src's parts, so its own part"
                ),
                (
                    "tests/",
                    system_map::Place::New,
                    "Code no part holds, so its own part"
                ),
                (
                    "src/snapshot-copy/",
                    system_map::Place::Keep,
                    "May be a copy: leave it out if it is"
                ),
            ]
        );
        let files = system_map::tracked_files(dir.path()).unwrap();
        for (name, edits, want) in cases {
            let mut got = scan.clone();
            for edit in edits {
                got = edit_of(dir.path(), &got.map, edit).unwrap();
            }
            assert_eq!(seen(&got), want, "{name}");
            let map: serde_json::Value = serde_json::from_str(&got.map).unwrap();
            for zone in map["zones"].as_array().into_iter().flatten() {
                let text = (&zone["caption"], &zone["purpose"]);
                assert_eq!(
                    text,
                    (&"Not yet described".into(), &"Not yet described.".into()),
                    "{name}: a new zone's text"
                );
            }
            // The check reads the skeleton as the scan screen does: the files it finds no owner for are the loose ones.
            let report = system_map::check_text(dir.path(), files.clone(), &got.map);
            let mut unowned: Vec<String> = report
                .problems
                .iter()
                .filter_map(|problem| problem.split_once(": tracked, but no part owns it"))
                .map(|(file, _)| file.to_string())
                .collect();
            unowned.sort();
            let mut loose = [got.loose_files.clone(), got.loose_tests.clone()].concat();
            loose.sort();
            assert_eq!(unowned, loose, "{name}: the check's unowned files");
            // Every loose file is placed, once.
            let mut placed: Vec<String> = got
                .placements
                .iter()
                .flat_map(|row| row.files.clone())
                .collect();
            placed.sort();
            assert_eq!(placed, loose, "{name}: the placed files");
            // Every skeleton answered passes the check's zone rules: no part names a missing zone, none holds fewer than two parts,
            // none has blank text; and no id of a part, zone or link is another's.
            let zoned: Vec<&String> = report
                .problems
                .iter()
                .filter(|problem| {
                    problem.starts_with("zone ")
                        || problem.contains("names zone")
                        || problem.contains("is used more than once")
                })
                .collect();
            assert!(zoned.is_empty(), "{name}: {zoned:?}");
        }
    }

    /// The (id, name, paths) of each of the skeleton's parts and the (id, name) of its zones.
    type Cut = (Vec<(String, String, Vec<String>)>, Vec<(String, String)>);
    fn cut_of(scan: &MapScan) -> Cut {
        let (parts, _, _, _, _, _, (zones, _)) = seen(scan);
        (
            parts,
            zones.into_iter().map(|(id, name, _)| (id, name)).collect(),
        )
    }

    fn committed(files: &[(&str, &str)]) -> tempfile::TempDir {
        let (dir, _main) = repo();
        for (file, text) in files {
            write(dir.path(), file, text);
        }
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-q", "-m", "Code"]);
        dir
    }

    #[test]
    fn a_part_of_several_folders_splits_into_those_folders_under_a_zone_named_after_it() {
        // Twenty one-file folders are gathered in "20 small folders"; each of its folders is a part when it splits, not each of their
        // subfolders (they have none), and a part that keeps one file and two folders keeps the file.
        let tree: Vec<(String, &str)> = (0..20)
            .map(|i| (format!("d{i:02}/f.ts"), "export const x = 1;\n"))
            .collect();
        let tree: Vec<(&str, &str)> = tree.iter().map(|(f, t)| (f.as_str(), *t)).collect();
        let dir = committed(&tree);
        let scan = scan_of(dir.path()).unwrap();
        let folders: Vec<String> = (0..20).map(|i| format!("d{i:02}/")).collect();
        assert_eq!(
            scan.splits,
            BTreeMap::from([("small-folders".to_string(), folders.clone())])
        );
        let split = edit_of(
            dir.path(),
            &scan.map,
            Edit::Split {
                part: "small-folders".into(),
            },
        )
        .unwrap();
        let (parts, zones) = cut_of(&split);
        let got: Vec<&Vec<String>> = parts.iter().map(|part| &part.2).collect();
        let want: Vec<Vec<String>> = folders.iter().map(|f| vec![f.clone()]).collect();
        assert_eq!(got, want.iter().collect::<Vec<_>>());
        assert_eq!(
            zones,
            [(
                "20-small-folders".to_string(),
                "20 small folders".to_string()
            )]
        );

        // A remainder of a file and two folders, cut by hand: the file stays, the folders become parts.
        let dir = committed(&[
            ("lib/a.ts", "export const a = 1;\n"),
            ("lib/q/f.ts", "export const q = 1;\n"),
            ("lib/r/f.ts", "export const r = 1;\n"),
        ]);
        let found = system_map::scan(dir.path()).unwrap();
        let mut skeleton = found.map.clone();
        skeleton["parts"] = serde_json::json!([system_map::placeholder_part(
            "lib",
            "Lib",
            vec!["lib/a.ts".into(), "lib/q/".into(), "lib/r/".into()]
        )]);
        let files = system_map::tracked_files(dir.path()).unwrap();
        let screen = screen_of(dir.path(), skeleton, found, files);
        assert_eq!(
            screen.splits,
            BTreeMap::from([(
                "lib".to_string(),
                vec!["lib/q/".to_string(), "lib/r/".to_string()]
            )])
        );
        let split = edit_of(dir.path(), &screen.map, Edit::Split { part: "lib".into() }).unwrap();
        let (parts, zones) = cut_of(&split);
        let got: Vec<(&str, &Vec<String>)> = parts.iter().map(|p| (p.0.as_str(), &p.2)).collect();
        let (a, q, r) = (
            vec!["lib/a.ts".to_string()],
            vec!["lib/q/".to_string()],
            vec!["lib/r/".to_string()],
        );
        assert_eq!(got, [("lib", &a), ("q", &q), ("r", &r)]);
        assert_eq!(zones, [("lib-2".to_string(), "Lib".to_string())]);
    }

    #[test]
    fn a_part_of_several_folders_with_code_in_one_splits_by_that_folders_subfolders() {
        let dir = committed(&[
            ("web/public/logo.svg", "<svg/>\n"),
            ("web/lib/a/x.ts", "export const x = 1;\n"),
            ("web/lib/b/y.ts", "export const y = 1;\n"),
        ]);
        let found = system_map::scan(dir.path()).unwrap();
        let mut skeleton = found.map.clone();
        let paths = ["web/public/", "web/lib/"].map(String::from);
        skeleton["parts"] =
            serde_json::json!([system_map::placeholder_part("web", "Web", paths.into())]);
        let files = system_map::tracked_files(dir.path()).unwrap();
        let screen = screen_of(dir.path(), skeleton, found, files);
        assert_eq!(
            screen.splits,
            BTreeMap::from([(
                "web".to_string(),
                vec!["web/lib/a/".to_string(), "web/lib/b/".to_string()]
            )])
        );
        let split = edit_of(dir.path(), &screen.map, Edit::Split { part: "web".into() }).unwrap();
        let (parts, zones) = cut_of(&split);
        let got: Vec<(&str, &str)> = parts
            .iter()
            .map(|(id, _, paths)| (id.as_str(), paths[0].as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("web", "web/public/"),
                ("a", "web/lib/a/"),
                ("b", "web/lib/b/")
            ]
        );
        assert_eq!(zones, [("lib".to_string(), "Lib".to_string())]);
    }

    #[test]
    fn a_tooling_folder_that_holds_a_part_goes_off_by_its_leftover_files_and_keeps_the_part() {
        let dir = committed(&[
            ("lib/a.go", "package lib\n"),
            ("lib/b.go", "package lib\n"),
            ("scripts/gen/main.go", "package main\n"),
            ("scripts/util.go", "package scripts\n"),
            ("scripts/notes.md", "# Notes\n"),
        ]);
        let scan = scan_of(dir.path()).unwrap();
        let row = scan
            .placements
            .iter()
            .find(|row| row.folder == "scripts/")
            .unwrap();
        assert_eq!(
            (row.place, row.holds_parts),
            (system_map::Place::Off, true),
            "{row:?}"
        );
        // The page leaves a folder that holds parts off by `off-files`: the part stays, the leftover is ignored by its own paths.
        let off = edit_of(
            dir.path(),
            &scan.map,
            Edit::OffFiles {
                files: row.files.clone(),
            },
        )
        .unwrap();
        let (parts, _) = cut_of(&off);
        let paths: Vec<&Vec<String>> = parts.iter().map(|(_, _, paths)| paths).collect();
        assert!(
            paths.iter().any(|p| p.as_slice() == ["scripts/gen/"]),
            "{parts:?}"
        );
        assert!(off.loose_files.is_empty(), "{:?}", off.loose_files);
        let map: serde_json::Value = serde_json::from_str(&off.map).unwrap();
        assert_eq!(
            map["ignored"],
            serde_json::json!(["scripts/notes.md", "scripts/util.go"])
        );
        assert!(off.placements.iter().all(|row| row.folder != "scripts/"));
    }

    #[test]
    fn a_copy_gathered_at_the_ceiling_leaves_its_part_when_ignored_and_the_count_in_its_name_follows()
     {
        let folders = |n: usize| -> Vec<(String, &str)> {
            (0..45)
                .flat_map(|i| (0..n).map(move |f| (format!("d{i:02}/f{f}.ts"), "x\n")))
                .chain([("old-copy/c.ts".to_string(), "x\n")])
                .collect()
        };
        let mut members = folders(2);
        members.push(("package.json".into(), "{\"workspaces\": [\"d*\"]}"));
        members.extend((0..45).map(|i| (format!("d{i:02}/package.json"), "{}\n")));
        // (files, the part's id, the name the person gave it, its name before and after)
        let cases = [
            (
                folders(2),
                "small-folders",
                None,
                "19 small folders",
                "18 small folders",
            ),
            (folders(2), "small-folders", Some("Bits"), "Bits", "Bits"),
            (
                folders(2),
                "small-folders",
                Some("99 small folders"),
                "99 small folders",
                "99 small folders",
            ),
            (
                members,
                "top-level-parts",
                None,
                "20 top-level parts",
                "19 top-level parts",
            ),
        ];
        for (files, part, given, before, after) in cases {
            let listed: Vec<(&str, &str)> = files.iter().map(|(f, t)| (f.as_str(), *t)).collect();
            let dir = committed(&listed);
            let mut scan = scan_of(dir.path()).unwrap();
            if let Some(name) = given {
                let rename = Edit::Rename {
                    part: part.into(),
                    name: name.into(),
                };
                scan = edit_of(dir.path(), &scan.map, rename).unwrap();
            }
            let gathered = |scan: &MapScan| {
                let (parts, _) = cut_of(scan);
                let found = parts.iter().find(|(id, _, _)| id == part);
                (found.expect("a gathered part").clone(), parts.len())
            };
            let ((_, name, mut paths), count) = gathered(&scan);
            assert_eq!(name, before);
            assert!(paths.contains(&"old-copy/".to_string()), "{paths:?}");
            let ignore = Edit::Ignore {
                folder: "old-copy/".into(),
                ignored: true,
            };
            let ignored = edit_of(dir.path(), &scan.map, ignore).unwrap();
            let ((_, name, kept), left) = gathered(&ignored);
            paths.retain(|path| path != "old-copy/");
            assert_eq!(kept, paths, "{after}");
            assert_eq!(left, count, "{after}: the part stays");
            assert_eq!(ignored.files[part], scan.files[part] - 1, "{after}");
            assert_eq!(ignored.loose_files, scan.loose_files, "{after}");
            assert_eq!(name, after);
        }
    }

    #[test]
    fn root_files_go_through_the_edits_by_their_patterns() {
        let dir = committed(&[
            ("a.go", "package a\n"),
            ("b.go", "package a\n"),
            ("run.sh", "x\n"),
            ("lib/x.ts", "export const x = 1;\n"),
            ("lib/y.ts", "export const y = 1;\n"),
        ]);
        let scan = scan_of(dir.path()).unwrap();
        let (parts, _) = cut_of(&scan);
        let star = |paths: &[&str]| paths.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(
            parts,
            [
                (
                    "root-files".to_string(),
                    "Root files".to_string(),
                    star(&["*.go", "*.sh"])
                ),
                ("lib".to_string(), "Lib".to_string(), star(&["lib/"])),
            ]
        );
        assert_eq!(
            scan.files,
            BTreeMap::from([("root-files".to_string(), 3), ("lib".to_string(), 2)])
        );
        assert!(
            scan.loose_files.is_empty(),
            "no root code is loose: {:?}",
            scan.loose_files
        );
        assert!(
            scan.splits.is_empty(),
            "Root files has no subfolder to split by: {:?}",
            scan.splits
        );
        // Merge, both ways, joins the patterns and the folder.
        let merged = edit_of(
            dir.path(),
            &scan.map,
            Edit::Merge {
                part: "lib".into(),
                into: "root-files".into(),
            },
        )
        .unwrap();
        assert_eq!(cut_of(&merged).0[0].2, star(&["*.go", "*.sh", "lib/"]));
        assert_eq!(
            merged.files,
            BTreeMap::from([("root-files".to_string(), 5)])
        );
        let merged = edit_of(
            dir.path(),
            &scan.map,
            Edit::Merge {
                part: "root-files".into(),
                into: "lib".into(),
            },
        )
        .unwrap();
        assert_eq!(cut_of(&merged).0[0].2, star(&["lib/", "*.go", "*.sh"]));
        assert_eq!(merged.files, BTreeMap::from([("lib".to_string(), 5)]));
        // Leaving it off ignores the patterns, so none of its files is loose or owned; ignoring a pattern again makes no part.
        let off = edit_of(
            dir.path(),
            &scan.map,
            Edit::LeaveOff {
                part: "root-files".into(),
            },
        )
        .unwrap();
        let map: serde_json::Value = serde_json::from_str(&off.map).unwrap();
        assert_eq!(map["ignored"], serde_json::json!(["*.go", "*.sh"]));
        assert_eq!(off.files, BTreeMap::from([("lib".to_string(), 2)]));
        assert!(
            off.loose_files.is_empty(),
            "left off, not loose: {:?}",
            off.loose_files
        );
        let undone = edit_of(
            dir.path(),
            &off.map,
            Edit::IgnoreFolder {
                folder: "*.go".into(),
                ignored: false,
            },
        )
        .unwrap();
        assert_eq!(undone.loose_files, ["a.go", "b.go"]);
        assert_eq!(cut_of(&undone).0.len(), 1, "no part is made of them");
    }

    #[test]
    fn a_scan_with_no_part_says_what_it_did_not_recognise_and_its_folders_can_become_parts() {
        let (dir, _main) = repo();
        for file in ["lib/a.xyz", "lib/deep/b.xyz", "lib/notes.md", "main.xyz"] {
            write(dir.path(), file, "x\n");
        }
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-q", "-m", "Code"]);
        let mut scan = scan_of(dir.path()).unwrap();
        let saw = serde_json::json!([
            { "folder": "lib/", "extension": "xyz", "count": 2 },
            { "folder": "", "extension": "xyz", "count": 1 },
        ]);
        assert_eq!(serde_json::to_value(&scan.unrecognised).unwrap(), saw);
        assert_eq!(seen(&scan).0, []);
        // As the page replays the rows set to Its own part, over the skeleton with nothing ignored.
        for row in scan.placements.clone() {
            let home = Edit::Home {
                files: row.files,
                part: None,
            };
            scan = edit_of(dir.path(), &scan.map, home).unwrap();
            assert_eq!(serde_json::to_value(&scan.unrecognised).unwrap(), saw);
        }
        let paths: Vec<Vec<String>> = seen(&scan).0.into_iter().map(|part| part.2).collect();
        assert_eq!(paths.len(), 2);
        assert!(paths[0].contains(&"main.xyz".to_string()), "{paths:?}");
        assert_eq!(paths[1], ["lib/"]);
        assert_eq!(scan.loose_files, Vec::<String>::new());
    }

    #[test]
    fn an_edit_of_what_the_skeleton_does_not_offer_is_refused() {
        let (dir, _main) = repo();
        write(dir.path(), "src/app/main.ts", "export const a = 1;\n");
        write(dir.path(), "src/lib/b.ts", "export const b = 1;\n");
        write(dir.path(), "src/index.ts", "export const i = 1;\n");
        write(dir.path(), "README.md", "# Readme\n");
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-q", "-m", "Code"]);
        let scan = scan_of(dir.path()).unwrap();
        // Each edit on the scan's own skeleton, then a merge on malformed ones, each with one flaw, so each guard is held by its own row.
        let malformed = [
            (
                "a part that is not an object",
                r#"{"parts": [{"id": "app", "paths": ["src/app/"]}, {"id": "lib", "paths": ["src/lib/"]}, 5], "zones": []}"#,
            ),
            (
                "a zone with no id",
                r#"{"parts": [{"id": "app", "paths": ["src/app/"]}, {"id": "lib", "paths": ["src/lib/"]}], "zones": [{"name": "No id"}]}"#,
            ),
        ];
        for (name, map, edit) in [
            Edit::Merge {
                part: "app".into(),
                into: "nothing".into(),
            },
            Edit::Merge {
                part: "app".into(),
                into: "app".into(),
            },
            Edit::Split {
                part: "nothing".into(),
            },
            Edit::Fold {
                zone: "nothing".into(),
            },
            Edit::Home {
                files: vec!["src/app/main.ts".into()],
                part: Some("lib".into()),
            },
            Edit::Ignore {
                folder: "src/app/".into(),
                ignored: true,
            },
            // A folder of loose files that holds a part's files too, the root, a file, a folder of nothing, and one not ignored.
            Edit::IgnoreFolder {
                folder: "src/".into(),
                ignored: true,
            },
            Edit::IgnoreFolder {
                folder: String::new(),
                ignored: true,
            },
            Edit::IgnoreFolder {
                folder: "README.md".into(),
                ignored: true,
            },
            Edit::IgnoreFolder {
                folder: "nothing/".into(),
                ignored: true,
            },
            Edit::IgnoreFolder {
                folder: "src/".into(),
                ignored: false,
            },
            // A file a part owns, none, a blank name, and parts that are not there.
            Edit::OffFiles {
                files: vec!["src/app/main.ts".into()],
            },
            Edit::OffFiles { files: vec![] },
            Edit::Rename {
                part: "app".into(),
                name: "  ".into(),
            },
            Edit::Rename {
                part: "nothing".into(),
                name: "Nothing".into(),
            },
            Edit::LeaveOff {
                part: "nothing".into(),
            },
        ]
        .into_iter()
        .map(|edit| (format!("{edit:?}"), scan.map.clone(), edit))
        // A part that is not an object, and a zone with no id: refused, not a panic in `dissolve`.
        .chain(malformed.map(|(name, map)| {
            let edit = Edit::Merge {
                part: "app".into(),
                into: "lib".into(),
            };
            (name.to_string(), map.to_string(), edit)
        })) {
            assert!(edit_of(dir.path(), &map, edit).is_err(), "{name}");
        }
    }

    #[test]
    fn ignoring_a_parent_folder_drops_the_patterns_inside_it() {
        let files: Vec<String> = ["a/b/x.md", "a/c/y.md", "d/z.md"]
            .map(String::from)
            .to_vec();
        // (ignored before, folder, ignored after): a pattern inside the folder goes, one beside it stays, and Unignore of the parent leaves none.
        for (before, folder, after) in [
            (&["a/b/", "d/"][..], "a/", &["a/", "d/"][..]),
            (&["a/b/"][..], "a/c/", &["a/b/", "a/c/"][..]),
        ] {
            let mut map = serde_json::json!({ "ignored": before });
            ignore_folder(&mut map, folder, true, &files).unwrap();
            assert_eq!(map["ignored"], serde_json::json!(after), "{folder}");
        }
        let mut map = serde_json::json!({ "ignored": ["a/"] });
        ignore_folder(&mut map, "a/", false, &files).unwrap();
        assert_eq!(map["ignored"], serde_json::json!([]));
    }

    #[test]
    fn leaving_out_the_loose_files_ignores_a_wholly_loose_folder_whole_and_any_other_file_alone() {
        let files: Vec<String> = [
            "README.md",
            "docs/x.md",
            "docs/old/y.md",
            "src/a.ts",
            "src/notes.md",
            "vendor/v.ts",
        ]
        .map(String::from)
        .to_vec();
        let mut map = serde_json::json!({
            "parts": [{ "id": "a", "paths": ["src/a.ts"] }],
            "ignored": ["docs/old/", "vendor/"],
        });
        assert_eq!(
            loose_of(&map, &files),
            ["README.md", "docs/x.md", "src/notes.md"]
        );
        // Only the files chosen go: README.md and src/notes.md stay loose.
        let mut some = map.clone();
        leave_out_loose(&mut some, &files, &["docs/x.md".to_string()]);
        assert_eq!(some["ignored"], serde_json::json!(["docs/", "vendor/"]));
        assert_eq!(loose_of(&some, &files), ["README.md", "src/notes.md"]);
        let loose = loose_of(&map, &files);
        leave_out_loose(&mut map, &files, &loose);
        // `docs/` holds `docs/old/`, which goes; `src/` holds a part's file, so its loose file goes alone.
        assert_eq!(
            map["ignored"],
            serde_json::json!(["README.md", "docs/", "src/notes.md", "vendor/"])
        );
        assert_eq!(loose_of(&map, &files), Vec::<String>::new());
    }

    #[test]
    fn a_folder_in_no_git_repository_has_no_scan() {
        let dir = tempfile::tempdir().unwrap();
        let refused = scan_of(dir.path()).err().unwrap_or_default();
        assert!(refused.contains("not in a git repository"), "{refused:?}");
    }
}
