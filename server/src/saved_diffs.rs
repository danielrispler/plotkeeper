//! The clean-up of the saved diffs, the refs under `refs/plotkeeper/turns/` (`understanding/src/turn_trees.rs`): the page asks
//! once per repository whether to delete those an earlier version saved, and Settings deletes them at any time.
//!
//! `saved-diffs.json` in the data folder says whether an earlier version used the folder, which the first start decides
//! ([`CleanUp::mark`]), and keeps each repository's answer by its shared Git folder, so its worktrees have one between them.
//! A turn that began before its repository's last deletion saves no diff, whenever it is read ([`CleanUp::save`]). A deletion
//! that plotkeeper stopped in leaves a mark, and the question is asked again.

use crate::{App, json_file::write_json};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Mutex,
};
use studio_core::{Studio, TurnDiff};
use studio_understanding::{SavedDiffs, anchor_turn, millis, shared_git_folder};
use studio_workbench::run::RunError;

/// The answers' file in the data folder.
const FILE: &str = "saved-diffs.json";

/// Why a deletion that met another program's change did nothing.
const MOVED: &str = "A diff was being saved just now, so nothing was deleted. Press again.";

/// What the page asks about a project's saved diffs.
#[derive(Serialize)]
pub struct State {
    /// Whether to put the question: there is something to delete, and either the repository has no answer yet and an earlier
    /// version used this data folder, or its last deletion was stopped.
    pub ask: bool,
    /// Whether the repository has saved diffs, which the button in Settings deletes.
    pub found: bool,
}

/// What `saved-diffs.json` holds.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Kept {
    /// Whether the data folder held a saved state before the first start that keeps this file.
    #[serde(default)]
    earlier_version: bool,
    /// The answers, by the repository's shared Git folder.
    #[serde(default)]
    repositories: BTreeMap<String, Answer>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Answer {
    /// When its saved diffs were last deleted, in Unix milliseconds by this machine's clock, as a turn's start is; none after a no.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deleted_at: Option<u64>,
    /// Whether that deletion has not ended, so refs may be left and the repository counts as not answered. One that
    /// plotkeeper stopped in leaves it behind.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unfinished: bool,
}

/// The answers, and the lock that keeps a deletion and the read loop's saves apart: a save under way ends before a deletion
/// lists the refs, and one that waited finds the deletion remembered.
pub struct CleanUp {
    file: PathBuf,
    one: Mutex<()>,
}

impl CleanUp {
    /// The answers in the data folder that holds the event log `log`.
    pub fn beside(log: &Path) -> Self {
        CleanUp {
            file: log.with_file_name(FILE),
            one: Mutex::default(),
        }
    }

    /// Decides once, at the first start, whether an earlier version used the data folder: it then holds a saved state, or one
    /// set aside. Call it before anything of the start moves or writes a state.
    pub fn mark(&self) -> Result<(), String> {
        let _one = self.one.lock().unwrap();
        let failed = |e| format!("{}: {e}", self.file.display());
        if self.file.try_exists().map_err(failed)? {
            return Ok(());
        }
        let folder = self.file.parent().unwrap_or(Path::new(""));
        let mut earlier_version = false;
        for entry in folder.read_dir().map_err(failed)? {
            let name = entry.map_err(failed)?.file_name();
            earlier_version |= name.to_string_lossy().starts_with("studio-state.");
        }
        self.write(&Kept {
            earlier_version,
            ..Kept::default()
        })
    }

    /// Saves the diff of the ended turn `ask`, but in a repository whose saved diffs were deleted after the turn began, or in
    /// the same millisecond, nor of a turn whose session was deleted for good since (`state`). When the answers can't be read it
    /// saves nothing.
    pub(crate) fn save(&self, state: &Mutex<Studio>, ask: &TurnDiff) {
        if !ask.ended {
            return;
        }
        let _one = self.one.lock().unwrap();
        let kept = match self.read() {
            Ok(kept) => kept,
            Err(e) => {
                log::error!("a turn's diff was not saved: {e}");
                return;
            }
        };
        let (began, _) = ask.window;
        anchor_turn(state, ask, |root| {
            kept.repositories.is_empty()
                || shared_git_folder(root).is_some_and(|git| {
                    let answer = kept.repositories.get(&key(&git));
                    let deleted = answer.and_then(|answer| answer.deleted_at);
                    deleted.is_none_or(|at| began > at)
                })
        });
    }

    /// The file's content; a missing one has no answers. One that can't be read is an error, as it may hold a deletion.
    fn read(&self) -> Result<Kept, String> {
        let failed = |e: String| format!("{} could not be read: {e}", self.file.display());
        match std::fs::read(&self.file) {
            Ok(text) => serde_json::from_slice(&text).map_err(|e| failed(e.to_string())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Kept::default()),
            Err(e) => Err(failed(e.to_string())),
        }
    }

    fn write(&self, kept: &Kept) -> Result<(), String> {
        write_json(&self.file, FILE, kept).map_err(Into::into)
    }

    fn state(&self, project: &str) -> Result<State, String> {
        let Some(git) = shared_git_folder(Path::new(project)) else {
            return Ok(State {
                ask: false,
                found: false,
            });
        };
        let found = SavedDiffs::find(Path::new(project))?.is_some();
        let one = self.one.lock().unwrap();
        let kept = self.read()?;
        drop(one);
        let answer = kept.repositories.get(&key(&git));
        let asks = answer.map_or(kept.earlier_version, |answer| answer.unfinished);
        Ok(State {
            ask: found && asks,
            found,
        })
    }

    fn delete(&self, project: &str) -> Result<(), String> {
        let git = repository(project)?;
        let _one = self.one.lock().unwrap();
        let before = self.read()?;
        let mut kept = before.clone();
        // Before the listing, so a turn whose diff is not in it began later and is saved.
        let answer = kept.repositories.entry(git.clone()).or_default();
        answer.deleted_at = Some(millis());
        answer.unfinished = true;
        let found = SavedDiffs::find(Path::new(project))?;
        // Remembered first: a deletion that could not be remembered would let its diffs come back.
        self.write(&kept)?;
        let Some(Err(why)) = found.as_ref().map(SavedDiffs::delete) else {
            kept.repositories.entry(git).or_default().unfinished = false;
            // The diffs are gone. A mark that stays only has the question asked again once there are new ones.
            if let Err(why) = self.write(&kept) {
                log::warn!("a deletion of saved diffs is still marked as not ended: {why}");
            }
            return Ok(());
        };
        self.write(&before)?;
        let moved = SavedDiffs::find(Path::new(project))? != found;
        Err(match why {
            RunError::Failed(_) if moved => MOVED.into(),
            why => why.to_string(),
        })
    }

    /// Remembers a no, and an earlier deletion with it.
    fn keep(&self, project: &str) -> Result<(), String> {
        let git = repository(project)?;
        let _one = self.one.lock().unwrap();
        let mut kept = self.read()?;
        kept.repositories.entry(git).or_default().unfinished = false;
        self.write(&kept)
    }
}

/// The key of the repository of `project`, refused for a folder that is no checkout.
fn repository(project: &str) -> Result<String, String> {
    let git = shared_git_folder(Path::new(project));
    git.map(|git| key(&git))
        .ok_or_else(|| format!("{project} is not a Git repository"))
}

fn key(git: &Path) -> String {
    git.display().to_string()
}

/// Whether to ask about the saved diffs of `project`'s repository, and whether it has any.
pub fn saved_diffs(app: &App, project: &str) -> Result<State, String> {
    app.clean_up.state(project)
}

/// Deletes every saved diff of `project`'s repository and remembers when, then tells the open pages.
pub fn delete_saved_diffs(app: &App, project: &str) -> Result<(), String> {
    app.clean_up.delete(project)?;
    app.events.emit("saved-diffs", project.into());
    Ok(())
}

/// Remembers that the saved diffs of `project`'s repository stay, then tells the open pages.
pub fn keep_saved_diffs(app: &App, project: &str) -> Result<(), String> {
    app.clean_up.keep(project)?;
    app.events.emit("saved-diffs", project.into());
    Ok(())
}
