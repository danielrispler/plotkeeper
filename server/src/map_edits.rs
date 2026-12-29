//! Map edits on the shown map (spec #1092, "Pending edits" and "Light edits"; ADR 0005): one command makes a scan edit
//! (`map_scan::Edit`) or a set text edit on the map the Map view shows, its import links recomputed.
//!
//! - **A checkout map.** The edit rewrites the file it was read from (`MapState::file`), the Personal map or `system-map.json` in the main
//!   checkout, and Undo puts back the text from before it, byte for byte, while the file still holds what the edit wrote.
//! - **A default-branch map.** The edit is kept as a **pending edit**, in `<data>/first-map/<project>.edits.json`: an edit list over
//!   the default-branch commit it started from, and the map that list makes. The Map view draws that map (`map::read_shown`); fog,
//!   history and laws keep reading the default branch's. Undo pops the list, Discard deletes it, Write to checkout writes the map
//!   into the checkout, and Open a PR proposes it on a draft PR (`MapDrafts::edits_pr`), which is followed as First map's is: once it
//!   merges, the edits it carried go; one made after it opened, or one it left out as it did not apply on the default branch's files,
//!   stays pending, the latter with a note.
//! - **A moved base.** When the default branch's map changes under the pending edits, they are made again on the new map; an edit
//!   that no longer applies is dropped, with a note the bar shows.
//!
//! Every map this writes is in the accept writer's key order (`map_draft::ordered`), so a one-line edit makes a one-line diff.

use crate::map::ReadFrom;
use crate::map_scan::Edit;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

/// The most checkout edits Undo can step back through.
const UNDO_STEPS: usize = 20;

/// What a map edit, or its Undo, did (`MapEdited` in `ui/types.ts`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Edited {
    /// The map as it is now shown, as text.
    pub map: String,
    /// Where the edit went: the checkout's file, or the pending edits over the default branch.
    pub from: ReadFrom,
    /// The parts the edit made, by id, for drift.
    pub created: Vec<String>,
    /// The parts whose paths the edit changed, by id, for drift.
    pub reshaped: Vec<String>,
    /// How many edits are pending over the default branch; none for a checkout map.
    pub pending: usize,
}

/// A project's map edits as plotkeeper keeps them. A reader ignores a field it does not know.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    /// The pending edits over the default branch's map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending: Option<Pending>,
    /// The checkout map's edits Undo can step back through, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    checkout: Vec<Step>,
}

/// One edit of the checkout's `system-map.json`: the file's text before it and after it, and the parts whose drift mark it set, which
/// its Undo takes back.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Step {
    before: String,
    after: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    marked: Vec<String>,
    /// The pass Update map's Keep recorded with it, which its Undo takes back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    passed: Option<Passed>,
}

/// A still-true pass Update map's Keep recorded with its set text edit (`map_drift::pass_kept`): among pending edits, the edit's place
/// in their list (`at`), which follows it as edits before it go ([`reindex`]); the part; and its marks before, which an Undo or Discard
/// of that edit puts back (`map_drift::put_back`).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Passed {
    #[serde(default)]
    at: usize,
    part: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before: Option<crate::map_drift::Marks>,
}

/// The pending edits over the default branch's map.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pending {
    /// The default-branch commit the edits are over.
    base: String,
    /// The edits, in the order they were made.
    edits: Vec<Edit>,
    /// The map they make over `base`'s, as last made.
    map: String,
    /// The edits dropped because they no longer applied on a moved base, a line each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
    /// The draft PR Open a PR opened for them, while it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pr: Option<Pr>,
    /// The Open a PR that pushed and stopped short, so a press again finds its PR or reuses its branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opening: Option<crate::map_draft::Opening>,
    /// The parts whose drift mark the edits set, which an Undo or Discard takes back once no edit left makes or reshapes them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    marked: BTreeSet<String>,
    /// The map Write to checkout wrote into the checkout's `system-map.json`: the edits stay drawn over the default branch's map, which
    /// wins the read order, until that map holds it ([`drawn`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    written: Option<String>,
    /// The map Write to checkout last wrote there for these edits, also once another edit made `written` none: over that text the next
    /// write keeps no copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_written: Option<String>,
    /// Where each older map that a write replaced is kept (`personal_map::keep_replaced`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    kept: Vec<String>,
    /// The passes Update map's Keep recorded with its edits, oldest first, which an Undo of the edit or a Discard takes back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    passed: Vec<Passed>,
}

/// The draft PR proposing the pending edits: the first `asked` of them, of which it holds `carried`, those that applied on the default
/// branch's files. Edits made after it opened are not on it.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pr {
    number: u64,
    branch: String,
    #[serde(default)]
    asked: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    carried: Vec<Edit>,
}

/// What [`replay`] made.
pub(crate) struct Replayed {
    /// The map, in the accept writer's key order.
    pub map: String,
    /// The edits that applied, in order.
    pub kept: Vec<Edit>,
    /// The place of each of those in the edits given.
    pub kept_at: Vec<usize>,
    /// Each edit that did not apply, and why.
    pub dropped: Vec<(Edit, String)>,
    /// The parts the edits made.
    pub created: Vec<String>,
    /// The parts whose paths the edits changed.
    pub reshaped: Vec<String>,
}

/// Serialises the read, change and write of every project's map edits.
static WRITING: Mutex<()> = Mutex::new(());

pub(crate) fn lock() -> std::sync::MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where the map edits of the project whose main checkout is `main` are kept: `first-map/<project>.edits.json` in the data folder,
/// beside the map waiting on a draft PR.
pub fn edits_file(main: &str) -> Option<PathBuf> {
    crate::pr_briefs::project_path("first-map", main).map(|path| path.with_extension("edits.json"))
}

fn read_stored(file: &Path) -> Stored {
    let Ok(text) = fs::read(file) else {
        return Stored::default();
    };
    let mut stored: Stored = serde_json::from_slice(&text).unwrap_or_else(|why| {
        log::warn!("map edits: {} does not read: {why}", file.display());
        Stored::default()
    });
    // An earlier version keeps only `written`.
    if let Some(pending) = &mut stored.pending
        && pending.last_written.is_none()
    {
        pending.last_written = pending.written.clone();
    }
    stored
}

fn write_stored(file: &Path, stored: &Stored) -> Result<(), String> {
    let saved = (|| {
        if stored.pending.is_none() && stored.checkout.is_empty() {
            return match fs::remove_file(file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        fs::create_dir_all(file.parent().unwrap_or(Path::new("")))?;
        let text = serde_json::to_vec(stored).map_err(io::Error::other)?;
        studio_workbench::write_atomic(file, &text)
    })();
    saved.map_err(|e| format!("the map edits could not be saved: {e}"))
}

/// The map `text` with `edits` made in order over the files of the checkout at `root` (`map::checkout_files`): an edit that does
/// not apply is dropped, with why, and the import links are recomputed once at the end ([`relink`]).
pub(crate) fn replay(root: &Path, text: &str, edits: &[Edit]) -> Result<Replayed, String> {
    let mut map: Value =
        serde_json::from_str(text).map_err(|e| format!("the map does not read: {e}"))?;
    let files = crate::map::checkout_files(root)?;
    let before = paths_by_part(&map);
    let mut candidates: Option<Vec<String>> = None;
    let (mut kept, mut kept_at, mut dropped) = (Vec::new(), Vec::new(), Vec::new());
    for (at, edit) in edits.iter().enumerate() {
        let found = || -> Result<Vec<String>, String> {
            if candidates.is_none() {
                let scan = system_map::scan(root)?;
                candidates = Some(scan.ignore_candidates.into_iter().map(|c| c.path).collect());
            }
            Ok(candidates.clone().unwrap_or_default())
        };
        match crate::map_scan::change(&mut map, edit, &files, found) {
            Ok(_) => {
                kept.push(edit.clone());
                kept_at.push(at);
            }
            Err(why) => dropped.push((edit.clone(), why)),
        }
    }
    let after = paths_by_part(&map);
    let created: Vec<String> = (after.iter())
        .filter(|(id, _)| !before.iter().any(|(was, _)| was == id))
        .map(|(id, _)| id.clone())
        .collect();
    let reshaped: Vec<String> = (after.iter())
        .filter(|(id, paths)| before.iter().any(|(was, old)| was == id && old != paths))
        .map(|(id, _)| id.clone())
        .collect();
    let touched: BTreeSet<&str> = created
        .iter()
        .chain(&reshaped)
        .map(String::as_str)
        .collect();
    relink(root, &mut map, files, &touched);
    Ok(Replayed {
        map: crate::map_draft::ordered(&map)?,
        kept,
        kept_at,
        dropped,
        created,
        reshaped,
    })
}

/// Each part's id and paths, in the map's order.
fn paths_by_part(map: &Value) -> Vec<(String, Value)> {
    (map["parts"].as_array().into_iter().flatten())
        .filter_map(|part| Some((part["id"].as_str()?.to_string(), part["paths"].clone())))
        .collect()
}

/// Recomputes `map`'s import links over `files` in `root`: a link whose end is gone goes; an import link the code no longer proves
/// goes when an end of it is a part in `touched`, whose files changed (one between parts the edits left alone is as it was); and each
/// edge the code shows that no import link runs along gets one, with no reason, as Accept writes them. The other links stay, in
/// their order, so an edit that moves no file changes no link. A map the check does not read, such as a newer plotkeeper's
/// (#1520), loses only the links whose end is gone.
pub(crate) fn relink(root: &Path, map: &mut Value, files: Vec<String>, touched: &BTreeSet<&str>) {
    let ends: HashSet<String> = ["parts", "actors", "zones"]
        .iter()
        .flat_map(|kind| map[kind].as_array().into_iter().flatten())
        .filter_map(|each| each["id"].as_str().map(String::from))
        .collect();
    let end = |link: &Value, key: &str| link[key].as_str().unwrap_or_default().to_string();
    let mut links: Vec<Value> = (map["links"].as_array().into_iter().flatten())
        .filter(|link| ends.contains(&end(link, "from")) && ends.contains(&end(link, "to")))
        .cloned()
        .collect();
    map["links"] = links.clone().into();
    // `check_text` computes no edge for a map it does not read, so no link could be judged by them.
    if system_map::parse(&map.to_string()).is_err() {
        return;
    }
    let report = system_map::check_text(root, files, &map.to_string());
    let computed: BTreeSet<(String, String)> = (report.edges.iter())
        .map(|edge| (edge.from.clone(), edge.to.clone()))
        .collect();
    links.retain(|link| {
        let pair = (end(link, "from"), end(link, "to"));
        link["kind"] != "import"
            || computed.contains(&pair)
            || !(touched.contains(pair.0.as_str()) || touched.contains(pair.1.as_str()))
    });
    let mut taken: HashSet<String> = ["parts", "actors", "laws", "flows", "zones"]
        .iter()
        .flat_map(|kind| map[kind].as_array().into_iter().flatten())
        .chain(&links)
        .filter_map(|each| each["id"].as_str().map(String::from))
        .collect();
    for (from, to) in computed {
        let linked = links.iter().any(|link| {
            link["kind"] == "import" && end(link, "from") == from && end(link, "to") == to
        });
        if linked {
            continue;
        }
        let base = format!("{from}-{to}");
        let id = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base}-{n}")))
            .find(|id| !taken.contains(id))
            .unwrap_or_default();
        taken.insert(id.clone());
        links.push(serde_json::json!({ "id": id, "from": from, "to": to, "kind": "import" }));
    }
    map["links"] = links.into();
}

/// The map `project` shows, and where it is: its main checkout and the source the edit goes to; else why it cannot be edited.
fn shown(project: &str) -> Result<(String, crate::map::MapState), String> {
    let main = studio_workbench::main_checkout(Path::new(project))?;
    let read = crate::map::read_map(Path::new(&main));
    match (read.from, &read.status) {
        (Some(ReadFrom::PendingPr), _) => {
            Err("The map waits on its draft PR: edit it once the PR merges".into())
        }
        (Some(_), crate::map::Status::Loaded) => Ok((main, read)),
        (Some(_), _) => Err(read.note.unwrap_or_else(|| "The map does not read".into())),
        (None, _) => Err("This repository has no map to edit".into()),
    }
}

/// `map_edit`: `edit` made on `project`'s shown map: on a checkout map the file is rewritten; on a default-branch map it is added to
/// the pending edits. Refused, changing nothing, when the edit does not apply.
pub fn map_edit(project: String, edit: Edit) -> Result<Edited, String> {
    edit_shown(&project, edit, None)
}

/// Update map's Keep of a text its reviewer supported: the set text `edit` made as [`map_edit`] makes it, and its part recorded as a
/// still-true pass at the default-branch commit `commit` (`map_drift::pass_kept`), which an Undo or Discard of the edit takes back.
pub fn map_edit_passed(
    project: String,
    edit: Edit,
    commit: &str,
    checked: &str,
) -> Result<Edited, String> {
    edit_shown(&project, edit, Some((commit, checked)))
}

/// The pass of `edit`'s part at `commit`, when there is one to record: what to keep with the edit. The edit is made, so a pass left
/// unrecorded is logged.
fn pass_of(main: &str, edit: &Edit, at: usize, pass: Option<(&str, &str)>) -> Option<Passed> {
    let (Edit::SetText { part, purpose, .. }, Some((commit, checked))) = (edit, pass) else {
        return None;
    };
    match crate::map_drift::pass_kept(main, commit, checked, part, purpose.as_deref()) {
        Ok(before) => Some(Passed {
            at,
            part: part.clone(),
            before,
        }),
        Err(why) => {
            log::warn!("map edits: the kept text of {part} was not recorded as a pass: {why}");
            None
        }
    }
}

/// Puts back each of `passed`, newest first: the edits they came with are undone or discarded.
fn put_back(main: &str, passed: &[Passed]) {
    for one in passed.iter().rev() {
        if let Err(why) = crate::map_drift::put_back(main, &one.part, one.before.clone()) {
            log::warn!(
                "map edits: the pass of {} was not taken back: {why}",
                one.part
            );
        }
    }
}

// Keep Undo and Update map's Keep on the same checkout write path as a light edit.
fn write_edit(root: &Path, path: &Path, edits: &Path, map: &str) -> Result<(), String> {
    crate::personal_map::follow_answer(root, path, map);
    studio_workbench::write_atomic(path, map.as_bytes())
        .map_err(|e| crate::map_draft::write_failed(path, e))?;
    let backup = crate::personal_map::backup_file(&edits.with_extension(""));
    if !crate::personal_map::backs_up(root, path) {
        return Ok(());
    }
    if let Err(why) = crate::personal_map::backup(&backup, map) {
        // The edit landed. Keep the undo step even when the recovery copy could not be refreshed.
        log::warn!("map edits: {why}");
    }
    Ok(())
}

fn edit_shown(project: &str, edit: Edit, pass: Option<(&str, &str)>) -> Result<Edited, String> {
    let (main, read) = shown(project)?;
    let root = Path::new(&main);
    let file = edits_file(&main).ok_or("no home folder")?;
    let _guard = lock();
    let mut stored = read_stored(&file);
    let changed = match &edit {
        Edit::SetText { part, purpose, .. } if pass.is_none() => {
            purpose.as_ref().map(|_| part.clone())
        }
        _ => None,
    };
    let result = match read.file {
        Some(path) => {
            let before = checkout_text(&path)?;
            let made = replay(
                root,
                &crate::map::readable(&before)?,
                std::slice::from_ref(&edit),
            )?;
            if let Some((_, why)) = made.dropped.into_iter().next() {
                return Err(why);
            }
            write_edit(root, &path, &file, &made.map)?;
            let marked = mark_drifted(&main, &made.created, &made.reshaped);
            stored.checkout.push(Step {
                before,
                after: made.map.clone(),
                marked,
                passed: pass_of(&main, &edit, 0, pass),
            });
            let extra = stored.checkout.len().saturating_sub(UNDO_STEPS);
            stored.checkout.drain(..extra);
            // The file is written: an Undo left unsaved only stops short.
            if let Err(why) = write_stored(&file, &stored) {
                log::warn!("map edits: {why}");
            }
            Edited {
                map: made.map,
                from: ReadFrom::Checkout,
                created: made.created,
                reshaped: made.reshaped,
                pending: 0,
            }
        }
        None => {
            let commit = read
                .commit
                .ok_or("The default branch has no commit to edit over")?;
            let committed = read.source.unwrap_or_default();
            let mut pending = stored.pending.take().unwrap_or_else(|| Pending {
                base: commit.clone(),
                edits: Vec::new(),
                map: committed.clone(),
                notes: Vec::new(),
                pr: None,
                opening: None,
                marked: BTreeSet::new(),
                written: None,
                last_written: None,
                kept: Vec::new(),
                passed: Vec::new(),
            });
            catch_up(root, &mut pending, &commit, &committed)?;
            let over = if pending.edits.is_empty() {
                &committed
            } else {
                &pending.map
            };
            let made = replay(root, over, std::slice::from_ref(&edit))?;
            if let Some((_, why)) = made.dropped.into_iter().next() {
                return Err(why);
            }
            let passed = pass_of(&main, &edit, pending.edits.len(), pass);
            pending.passed.extend(passed.clone());
            pending.edits.push(edit);
            pending.map = made.map.clone();
            // The checkout's file no longer holds what the edits make.
            pending.written = None;
            let count = pending.edits.len();
            let marked = mark_drifted(&main, &made.created, &made.reshaped);
            pending.marked.extend(marked.iter().cloned());
            stored.pending = Some(pending);
            // An edit left unsaved is not made, so the marks it set go with it.
            if let Err(why) = write_stored(&file, &stored) {
                unmark_drifted(&main, &marked);
                put_back(&main, passed.as_slice());
                return Err(why);
            }
            Edited {
                map: made.map,
                from: ReadFrom::DefaultBranch,
                created: made.created,
                reshaped: made.reshaped,
                pending: count,
            }
        }
    };
    if let Some(part) = changed
        && let Err(why) = crate::map_drift::keep_text(&main, &part)
    {
        log::warn!("map edits: could not clear Not verified for {part}: {why}");
    }
    Ok(result)
}

/// Marks the parts an edit `created` or `reshaped` drifted (`map_drift.rs`): the ones it marked anew. The edit is made, so a mark left
/// unsaved is logged.
fn mark_drifted(main: &str, created: &[String], reshaped: &[String]) -> Vec<String> {
    let parts: Vec<String> = created.iter().chain(reshaped).cloned().collect();
    crate::map_drift::mark_edited(main, &parts).unwrap_or_else(|why| {
        log::warn!("map edits: {why}");
        Vec::new()
    })
}

/// Takes back the drift marks of `parts`, whose edit is undone or discarded; the edit is gone, so a mark left behind is logged.
fn unmark_drifted<'a>(main: &str, parts: impl IntoIterator<Item = &'a String>) {
    let parts: Vec<String> = parts.into_iter().cloned().collect();
    if let Err(why) = crate::map_drift::unmark_edited(main, &parts) {
        log::warn!("map edits: {why}");
    }
}

/// The checkout map in `path`, never through a symbolic link.
pub(crate) fn checkout_text(path: &Path) -> Result<String, String> {
    let link = fs::symlink_metadata(path).is_ok_and(|found| found.file_type().is_symlink());
    if link {
        return Err("system-map.json in the checkout is a symbolic link: plotkeeper edits only a plain file".into());
    }
    fs::read_to_string(path)
        .map_err(|e| format!("system-map.json in the checkout cannot be read: {e}"))
}

/// Adds the setup `files` that Commit map's commit will hold to `ignored` in the checkout map of the project whose main checkout is `main`,
/// each by its own path and only when nothing in the map places it, as a draft PR does (`map_draft::shared_map`). Not when setup writes
/// them: the check refuses an ignored pattern that matches no tracked file. A map that does not read is left as it is.
pub(crate) fn leave_off(main: &str, files: &[String]) -> Result<(), String> {
    let path = crate::personal_map::team_file(Path::new(main));
    let _guard = lock();
    let Ok(before) = checkout_text(&path).and_then(|text| crate::map::readable(&text)) else {
        return Ok(());
    };
    let mut map: Value = serde_json::from_str(&before).map_err(|e| e.to_string())?;
    let loose = crate::map_scan::loose_of(&map, files);
    if loose.is_empty() {
        return Ok(());
    }
    let mut ignored = crate::map_draft::ignored_of(&map);
    ignored.extend(loose);
    map["ignored"] = ignored.into();
    let after = crate::map_draft::ordered(&map)?;
    let file = edits_file(main).ok_or("no home folder")?;
    write_edit(Path::new(main), &path, &file, &after)?;
    // The edits Write to checkout wrote, and the one Undo takes back, are known by the file's text, so it follows in both.
    let mut stored = read_stored(&file);
    let written = (stored.pending.iter_mut())
        .flat_map(|pending| [pending.written.as_mut(), pending.last_written.as_mut()])
        .flatten();
    let undone = stored.checkout.last_mut().map(|step| &mut step.after);
    for known in written.chain(undone) {
        if same_map(known, &before) {
            known.clone_from(&after);
        }
    }
    if let Err(why) = write_stored(&file, &stored) {
        log::warn!("map edits: {why}");
    }
    Ok(())
}

/// `map_edits_undo`: the last edit of `project`'s shown map undone: the checkout's file put back as it was before it, while it still
/// holds what the edit wrote; or the last pending edit popped.
pub fn map_edits_undo(project: String) -> Result<Edited, String> {
    let (main, read) = shown(&project)?;
    let root = Path::new(&main);
    let file = edits_file(&main).ok_or("no home folder")?;
    let _guard = lock();
    let mut stored = read_stored(&file);
    match read.file {
        Some(path) => {
            let step = (stored.checkout.last().cloned()).ok_or("There is no map edit to undo")?;
            if checkout_text(&path)? != step.after {
                return Err(
                    "system-map.json changed since the edit, so it is not undone over".into(),
                );
            }
            write_edit(root, &path, &file, &step.before)?;
            stored.checkout.pop();
            if let Err(why) = write_stored(&file, &stored) {
                log::warn!("map edits: {why}");
            }
            unmark_drifted(&main, &step.marked);
            put_back(&main, step.passed.as_slice());
            Ok(Edited {
                map: step.before,
                from: ReadFrom::Checkout,
                created: Vec::new(),
                reshaped: Vec::new(),
                pending: 0,
            })
        }
        None => {
            let mut pending = stored
                .pending
                .take()
                .ok_or("There is no map edit to undo")?;
            if let (Some(commit), Some(committed)) = (&read.commit, &read.source) {
                catch_up(root, &mut pending, commit, committed)?;
            }
            pending.edits.pop().ok_or("There is no map edit to undo")?;
            let at = pending.edits.len();
            let passed = (pending.passed.iter())
                .position(|one| one.at == at)
                .map(|found| pending.passed.remove(found));
            pending.written = None;
            let committed = committed_at(root, &pending.base)?;
            // The parts an edit left still makes or reshapes keep their marks; the others' go.
            let mut touched = BTreeSet::new();
            let map = if pending.edits.is_empty() {
                committed
            } else {
                let made = replay(root, &committed, &pending.edits)?;
                pending
                    .notes
                    .extend(made.dropped.iter().map(|(edit, why)| note(edit, why)));
                pending.edits = made.kept;
                reindex(&mut pending.passed, &made.kept_at);
                touched.extend(made.created.into_iter().chain(made.reshaped));
                made.map
            };
            let (kept, gone): (BTreeSet<String>, BTreeSet<String>) = (pending.marked.iter())
                .cloned()
                .partition(|part| touched.contains(part));
            pending.marked = kept;
            pending.map = map.clone();
            let count = pending.edits.len();
            stored.pending = (count > 0 || !pending.notes.is_empty()).then_some(pending);
            write_stored(&file, &stored)?;
            unmark_drifted(&main, &gone);
            put_back(&main, passed.as_slice());
            Ok(Edited {
                map,
                from: ReadFrom::DefaultBranch,
                created: Vec::new(),
                reshaped: Vec::new(),
                pending: count,
            })
        }
    }
}

/// The map file's text at `commit` of the repository at `root`, as version 2.
fn committed_at(root: &Path, commit: &str) -> Result<String, String> {
    let text = crate::map::git(
        root,
        &["show", &format!("{commit}:{}", system_map::MAP_FILE)],
    )?;
    crate::map::readable(&text)
}

/// Brings `pending` onto the default branch's map at `commit`, whose text is `committed`: when the map changed since its base, its
/// edits are made again on the new map, and each that no longer applies is dropped with its note; when every one applies and making
/// them again gives back the new map, it holds them already (written to the checkout and merged, or made by hand), and they all go, with
/// the drift marks and passes kept for their Undo, since they are not undone. Whether it changed.
fn catch_up(
    root: &Path,
    pending: &mut Pending,
    commit: &str,
    committed: &str,
) -> Result<bool, String> {
    if pending.base == commit {
        return Ok(false);
    }
    let was = committed_at(root, &pending.base).ok();
    if was.as_deref() != Some(committed) {
        let made = replay(root, committed, &pending.edits)?;
        if made.dropped.is_empty() && same_map(&made.map, committed) {
            pending.edits.clear();
            pending.marked.clear();
            pending.passed.clear();
            pending.map = committed.to_string();
            pending.base = commit.to_string();
            return Ok(true);
        }
        pending
            .notes
            .extend(made.dropped.iter().map(|(edit, why)| note(edit, why)));
        pending.edits = made.kept;
        reindex(&mut pending.passed, &made.kept_at);
        pending.map = if pending.edits.is_empty() {
            committed.to_string()
        } else {
            made.map
        };
    }
    pending.base = commit.to_string();
    Ok(true)
}

/// Moves each pass to its edit's new place among the edits left, `kept` holding the old place of each; a pass whose edit was dropped
/// goes with it, as its text is not on the map.
fn reindex(passed: &mut Vec<Passed>, kept: &[usize]) {
    passed.retain_mut(|one| match kept.iter().position(|&at| at == one.at) {
        Some(now) => {
            one.at = now;
            true
        }
        None => false,
    });
}

/// The note the bar shows for `edit`, dropped for `why`.
fn note(edit: &Edit, why: &str) -> String {
    format!("{} no longer applies: {why}", what(edit))
}

/// `edit` in a few words, as the bar's notes and an Open a PR's body list it.
pub(crate) fn what(edit: &Edit) -> String {
    match edit {
        Edit::Ignore { folder, .. } | Edit::IgnoreFolder { folder, .. } => {
            format!("Ignoring {folder}")
        }
        Edit::Home { files, .. } => format!("Placing {}", files.join(", ")),
        Edit::Merge { part, into } => format!("Merging {part} into {into}"),
        Edit::Split { part } => format!("Splitting {part}"),
        Edit::Fold { zone } => format!("Folding {zone}"),
        Edit::OffFiles { files } => format!("Leaving {} off", files.join(", ")),
        Edit::Rename { part, name } => format!("Renaming {part} to {name}"),
        Edit::LeaveOff { part } => format!("Leaving {part} off the map"),
        Edit::SetText { part, .. } => format!("The text of {part}"),
    }
}

/// `map_edits_discard`: every pending edit of `project` dropped, so the default branch's map shows as it is.
pub fn map_edits_discard(project: String) -> Result<(), String> {
    let main = studio_workbench::main_checkout(Path::new(&project))?;
    let file = edits_file(&main).ok_or("no home folder")?;
    let _guard = lock();
    let mut stored = read_stored(&file);
    let pending = (stored.pending.take()).ok_or("There are no pending map edits")?;
    write_stored(&file, &stored)?;
    unmark_drifted(&main, &pending.marked);
    put_back(&main, &pending.passed);
    Ok(())
}

/// `map_edits_write`: Write to checkout: the map `project`'s pending edits make is written to `system-map.json` in the main checkout,
/// uncommitted. The edits stay drawn over the default branch's map, which wins the read order, until it holds what was written: the bar
/// then offers Commit map for the file ([`drawn`]). A file there whose text is in no other place is kept first ([`is_only_copy`]).
pub fn map_edits_write(project: String) -> Result<crate::map_draft::Accepted, String> {
    let (main, read) = shown(&project)?;
    let file = edits_file(&main).ok_or("no home folder")?;
    let _guard = lock();
    let mut stored = read_stored(&file);
    let mut pending = stored
        .pending
        .take()
        .ok_or("There are no pending map edits to write")?;
    if let (Some(commit), Some(committed)) = (&read.commit, &read.source) {
        catch_up(Path::new(&main), &mut pending, commit, committed)?;
    }
    if pending.edits.is_empty() {
        return Err("There are no pending map edits to write".into());
    }
    let root = Path::new(&main);
    let path = crate::personal_map::team_file(root);
    let there = replaced_text(&path)?;
    if let Some(there) = &there
        && is_only_copy(root, there, &pending)
    {
        let kept = crate::personal_map::keep_replaced(&main, there)?;
        let kept = kept.display().to_string();
        if !pending.kept.contains(&kept) {
            pending.kept.push(kept);
            // Before the file goes, so that the bar names its copy whatever fails after that.
            stored.pending = Some(pending.clone());
            write_stored(&file, &stored)?;
        }
    }
    // plotkeeper wrote it, so it is no map to ask about.
    crate::personal_map::answer(&main, pending.map.as_bytes())?;
    let revealed = crate::personal_map::unhide(root)?;
    if replaced_text(&path)? != there {
        return Err(
            "system-map.json in the checkout changed meanwhile, so nothing was written. Try again."
                .into(),
        );
    }
    studio_workbench::write_atomic(&path, pending.map.as_bytes())
        .map_err(|e| format!("system-map.json could not be written: {e}"))?;
    revealed.stays();
    pending.written = Some(pending.map.clone());
    pending.last_written = pending.written.clone();
    stored.pending = Some(pending);
    if let Err(why) = write_stored(&file, &stored) {
        // The map is written; the bar only offers Write again.
        log::warn!("map edits: {why}");
    }
    Ok(crate::map_draft::Accepted::Written {
        path: path.display().to_string(),
    })
}

/// The bytes of the file in `path` that Write to checkout is about to replace, none when there is none; refused for anything but a
/// plain file.
fn replaced_text(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let unread = |e: io::Error| format!("system-map.json in the checkout cannot be read: {e}");
    let found = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        found => found.map_err(unread)?,
    };
    if found.file_type().is_symlink() {
        return Err("system-map.json in the checkout is a symbolic link: plotkeeper writes only a plain file there, so remove the link first".into());
    }
    // A read of a named pipe would wait for ever.
    if !found.is_file() {
        return Err("system-map.json in the checkout is not a file: remove it first".into());
    }
    fs::read(path).map(Some).map_err(unread)
}

/// Whether `there`, the checkout's `system-map.json`, is in no other place: not what `pending` writes there or wrote last, and not
/// `HEAD`'s, whose LF line ends git with `core.autocrlf` checks out as CRLF.
fn is_only_copy(root: &Path, there: &[u8], pending: &Pending) -> bool {
    let known = [Some(&pending.map), pending.last_written.as_ref()];
    if (known.into_iter().flatten()).any(|text| text.as_bytes() == there) {
        return false;
    }
    let lf = |text: &[u8]| std::str::from_utf8(text).ok().map(crate::map_setup::lf);
    let head = crate::map_setup::committed(root, system_map::MAP_FILE);
    !head.is_some_and(|head| head == there || lf(there).is_some_and(|text| Some(text) == lf(&head)))
}

/// `map_edits_pr`: Open a PR: the map `project`'s pending edits make proposed on a draft PR.
pub fn map_edits_pr(
    drafts: &crate::map_draft::MapDrafts,
    project: String,
) -> Result<crate::map_draft::OpenedPr, String> {
    let (main, read) = shown(&project)?;
    if read.from != Some(ReadFrom::DefaultBranch) {
        return Err("Open a PR proposes pending edits over the default branch's map".into());
    }
    let file = edits_file(&main).ok_or("no home folder")?;
    let pending = {
        let _guard = lock();
        let mut stored = read_stored(&file);
        let mut pending = stored
            .pending
            .take()
            .ok_or("There are no pending map edits")?;
        if let (Some(commit), Some(committed)) = (&read.commit, &read.source)
            && catch_up(Path::new(&main), &mut pending, commit, committed)?
        {
            stored.pending = Some(pending.clone());
            write_stored(&file, &stored)?;
        }
        if pending.edits.is_empty() {
            return Err("There are no pending map edits".into());
        }
        if let Some(pr) = &pending.pr {
            return Err(format!("PR #{} proposes these edits already", pr.number));
        }
        pending
    };
    let keep = |change: &dyn Fn(&mut Pending)| {
        let _guard = lock();
        let mut stored = read_stored(&file);
        let pending = stored
            .pending
            .as_mut()
            .ok_or("The pending map edits are gone")?;
        change(pending);
        write_stored(&file, &stored)
    };
    let asked = pending.edits.len();
    let (opened, opening) =
        drafts.propose_edits(&main, &pending.edits, pending.opening.clone(), |opening| {
            keep(&|pending| pending.opening = Some(opening.clone()))
        })?;
    keep(&|pending| {
        pending.pr = Some(Pr {
            number: opened.number,
            branch: opening.branch.clone(),
            asked: pending.edits.len().min(asked),
            carried: opening.carried.clone(),
        });
        pending.opening = None;
    })
    .map_err(|why| format!("PR #{} is open at {}, but {why}", opened.number, opened.url))?;
    Ok(opened)
}

/// Follows the draft PR proposing `project`'s pending edits (`MapDrafts::follow`), by `gh pr view`: merged, the edits it carried go once
/// the project's last fetch passed (`fetched`), so the default branch's map, which holds them now, takes over ([`merged`]); closed
/// unmerged, the edits stay and Open a PR is offered again; open, or a `gh` that fails, changes nothing.
pub(crate) fn follow(drafts: &crate::map_draft::MapDrafts, project: &str, fetched: bool) {
    use crate::map_draft::PrState;
    let Ok(main) = studio_workbench::main_checkout(Path::new(project)) else {
        return;
    };
    let Some(file) = edits_file(&main) else {
        return;
    };
    let number = {
        let _guard = lock();
        let Some(pr) = read_stored(&file).pending.and_then(|pending| pending.pr) else {
            return;
        };
        pr.number
    };
    let Some(state) = drafts.pr_view(&main, number) else {
        return;
    };
    let guard = lock();
    let mut stored = read_stored(&file);
    // A PR opened meanwhile is followed by the next lookup.
    let Some(pending) = (stored.pending.as_mut())
        .filter(|pending| pending.pr.as_ref().is_some_and(|pr| pr.number == number))
    else {
        return;
    };
    match state {
        PrState::Merged if fetched => {
            merged(Path::new(&main), pending);
            if pending.edits.is_empty() && pending.notes.is_empty() {
                stored.pending = None;
            }
        }
        PrState::Closed => pending.pr = None,
        PrState::Merged | PrState::Open => return,
    }
    if let Err(why) = write_stored(&file, &stored) {
        log::warn!("map edits: PR #{number} of {main}: {why}");
        return;
    }
    drop(guard);
    drafts.tell(&main);
}

/// `pending`'s PR merged: the edits it carried go, as the default branch's map holds them now; the edits made after it opened stay, and
/// so do the ones it was asked to carry but left out, as they did not apply on the default branch's files, each with a note. What is
/// left is made again over the base, and over the default branch's map once the next read sees it moved ([`catch_up`]).
fn merged(root: &Path, pending: &mut Pending) {
    let Some(pr) = pending.pr.take() else {
        return;
    };
    let asked = pr.asked.min(pending.edits.len());
    // A PR kept before it said what it carried is taken to carry every edit it was asked to.
    let mut carried = if pr.carried.is_empty() {
        pending.edits[..asked].to_vec()
    } else {
        pr.carried
    };
    let (mut left, mut left_at) = (Vec::new(), Vec::new());
    for (at, edit) in std::mem::take(&mut pending.edits).into_iter().enumerate() {
        if let Some(found) = carried.iter().position(|one| *one == edit) {
            carried.remove(found);
            continue;
        }
        if at < asked {
            let line = format!(
                "{} was not on PR #{}, so it stays pending",
                what(&edit),
                pr.number
            );
            pending.notes.push(line);
        }
        left.push(edit);
        left_at.push(at);
    }
    let made = committed_at(root, &pending.base).and_then(|committed| {
        if left.is_empty() {
            Ok(committed)
        } else {
            replay(root, &committed, &left).map(|made| made.map)
        }
    });
    match made {
        Ok(map) => pending.map = map,
        // Drawn as last made until the next read makes it again.
        Err(why) => log::warn!(
            "map edits: the edits left after PR #{} were not made again: {why}",
            pr.number
        ),
    }
    pending.edits = left;
    reindex(&mut pending.passed, &left_at);
}

/// What the Map view's bar says of a project's pending edits (`MapState.edits`, `PendingEdits` in `ui/types.ts`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PendingEdits {
    /// How many edits are pending.
    pub count: usize,
    /// The edits dropped because they no longer applied on a moved default branch, a line each.
    pub notes: Vec<String>,
    /// The draft PR Open a PR opened for them, while it is open.
    pub pr: Option<u64>,
    /// Write to checkout wrote the map they make into the checkout's `system-map.json`, where it still is.
    pub written: bool,
    /// The checkout's `HEAD` holds that written map: committed, not yet on the default branch.
    pub committed: bool,
    /// The path of plotkeeper's copy of each older map that Write to checkout replaced for these edits.
    pub kept: Vec<String>,
}

/// The pending edits of the project whose main checkout is `main`, over its default branch's map at `commit`, whose text is
/// `committed`, made again on it when it moved ([`catch_up`]): the map they make, none while no edit is left, and what the bar says.
/// None when it has none.
pub(crate) fn drawn(
    main: &str,
    commit: &str,
    committed: &str,
) -> Option<(Option<String>, PendingEdits)> {
    let file = edits_file(main)?;
    let root = Path::new(main);
    let _guard = lock();
    let mut stored = read_stored(&file);
    let mut pending = stored.pending.take()?;
    let save = |stored: &Stored| {
        if let Err(why) = write_stored(&file, stored) {
            log::warn!("map edits: {why}");
        }
    };
    // What Write to checkout wrote: once the default branch's map holds it, the edits are there and go; once neither the checkout's
    // file nor its `HEAD` holds it, it was thrown away, and the edits are pending as before.
    let mut head_holds = false;
    if let Some(written) = pending.written.clone() {
        if same_map(&written, committed) {
            save(&stored);
            return None;
        }
        let file_holds = fs::read_to_string(crate::personal_map::team_file(root))
            .is_ok_and(|text| same_map(&text, &written));
        head_holds = crate::map::git(root, &["show", &format!("HEAD:{}", system_map::MAP_FILE)])
            .is_ok_and(|text| same_map(&text, &written));
        if !file_holds && !head_holds {
            pending.written = None;
            stored.pending = Some(pending.clone());
            save(&stored);
        }
    }
    match catch_up(root, &mut pending, commit, committed) {
        Ok(true)
            if pending.edits.is_empty() && pending.notes.is_empty() && pending.pr.is_none() =>
        {
            stored.pending = None;
            save(&stored);
            return None;
        }
        Ok(true) => {
            stored.pending = Some(pending.clone());
            save(&stored);
        }
        Ok(false) => {}
        // Drawn as last made; the next read tries again.
        Err(why) => log::warn!("map edits: the pending edits of {main} were not made again: {why}"),
    }
    let map = (!pending.edits.is_empty()).then_some(pending.map);
    let view = PendingEdits {
        count: pending.edits.len(),
        notes: pending.notes,
        pr: pending.pr.map(|pr| pr.number),
        written: pending.written.is_some(),
        committed: pending.written.is_some() && head_holds,
        // The user may delete a copy.
        kept: (pending.kept.into_iter())
            .filter(|path| Path::new(path).exists())
            .collect(),
    };
    Some((map, view))
}

/// Whether two maps' texts read as the same map, whatever their spacing or key order.
fn same_map(one: &str, other: &str) -> bool {
    match (
        serde_json::from_str::<Value>(one),
        serde_json::from_str::<Value>(other),
    ) {
        (Ok(one), Ok(other)) => one == other,
        _ => false,
    }
}
