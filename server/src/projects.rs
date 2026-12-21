//! The saved project list (spec danielrispler/plotkeeper#380, "Projects"; ticket #381): the repositories plotkeeper keeps, in
//! `projects.json` in the data folder. A repository joins the first time a session is seen in it, as the session's project
//! folder (spec #659: the root of the folder it started in, a task's worktree's main checkout, set once by the core). It stays
//! after its sessions end or are deleted, and leaves only through Remove project. A removed project comes back only for a
//! session active after its removal, so the ended sessions still listed never bring it back.
//!
//! A list an earlier build saved may hold a folder inside a repository, as a build before #692 saved the folder a session started in;
//! the start-up tidy replaces it by the repository's project ([`Projects::tidy`]).
//!
//! A repository also joins when `plotkeeper` starts in it (spec #753, "Projects"; #756), with no session: [`Projects::register`].
//!
//! A saved folder that no longer exists is listed as gone, never as an error, and Remove project works on it.
//!
//! A folder under one of the system's temporary folders is temporary (spec #659): it is never saved, and one an earlier build saved is
//! listed as temporary, as a gone one is listed as gone, and stays in the file, so it too leaves only through Remove project. The page
//! hides both while they have no live session.

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::Mutex,
};
use studio_core::{Session, paths};

/// The list's file in the data folder.
const FILE: &str = "projects.json";

/// The folders under which a folder is temporary: `/tmp` and macOS's per-user temporary folders under `/var/folders`, each also by
/// the `/private` path macOS resolves it to.
const TEMPORARY: [&str; 4] = [
    "/tmp",
    "/private/tmp",
    "/var/folders",
    "/private/var/folders",
];

/// Whether `path` is under one of the system's temporary folders, where no folder is saved as a project.
pub fn is_temporary(path: &Path) -> bool {
    under_temporary(
        &paths::read(&path.to_string_lossy(), false),
        &temporary_folders(),
    )
}

fn temporary_folders() -> Vec<String> {
    let temp = std::env::temp_dir();
    // Git uses the long spelling even when TEMP gives its 8.3 alias.
    let resolved = temp.canonicalize().ok();
    TEMPORARY
        .iter()
        .map(Path::new)
        .chain([temp.as_path()])
        .chain(resolved.as_deref())
        .map(|path| paths::read(&path.to_string_lossy(), false).into_owned())
        .collect()
}

fn under_temporary(path: &str, folders: &[String]) -> bool {
    folders
        .iter()
        .any(|folder| paths::inside(path, folder).is_some())
}

/// A saved project, as the page reads it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Project {
    /// The repository's main checkout.
    pub path: String,
    /// Its folder was moved or deleted.
    pub gone: bool,
    /// Its folder is under one of the system's temporary folders.
    pub temporary: bool,
}

/// What `projects.json` holds: the projects in the order they joined, and when each removed one was removed, in ms.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    projects: Vec<String>,
    #[serde(default)]
    removed: BTreeMap<String, u64>,
}

impl Saved {
    fn removed_at(&self, path: &str) -> Option<u64> {
        self.removed
            .iter()
            .filter(|(p, _)| paths::same(&paths::read(p, false), path))
            .map(|(_, &at)| at)
            .max()
    }

    fn clear_removal(&mut self, path: &str) {
        self.removed
            .retain(|p, _| !paths::same(&paths::read(p, false), path));
    }
}

/// What [`Projects::see`] reads of a session, copied out so the core is not locked while it runs `git`.
pub struct Seen {
    /// Its project folder.
    pub project: String,
    /// When its latest event came, in ms.
    pub last_event_at: u64,
}

impl Seen {
    /// What `see` reads of each of `sessions`.
    pub fn of(sessions: &[&Session]) -> Vec<Seen> {
        sessions
            .iter()
            .map(|session| Seen {
                project: session.project.clone(),
                last_event_at: session.agent.last_event_at,
            })
            .collect()
    }
}

/// The saved list, read from its file once and kept in memory.
pub struct Projects {
    file: PathBuf,
    saved: Mutex<Option<Saved>>,
    /// The folders under which a folder is temporary.
    temporary: Vec<String>,
    /// Each folder's git root as `project_of` looked it up, `None` for a failed lookup, kept for the server's life (#1082).
    roots: Mutex<HashMap<String, Option<String>>>,
}

impl Projects {
    /// The list kept in `file`, with no temporary folders, as the tests' folders are under the system's.
    pub fn at(file: PathBuf) -> Self {
        Projects {
            file,
            saved: Mutex::new(None),
            temporary: Vec::new(),
            roots: Mutex::default(),
        }
    }

    /// The list in the data folder that holds the event log `log`, with the system's temporary folders.
    pub fn beside(log: &Path) -> Self {
        Projects {
            temporary: temporary_folders(),
            ..Self::at(log.with_file_name(FILE))
        }
    }

    /// Whether `path` is under one of the temporary folders.
    fn temporary(&self, path: &str) -> bool {
        under_temporary(path, &self.temporary)
    }

    /// Adds the project folder of each session not yet saved, unless it is temporary; returns whether the list changed. A removed
    /// project is added again only for a session whose latest event came after its removal.
    #[allow(
        clippy::significant_drop_tightening,
        reason = "the list is changed and written under one lock, so two changes never lose one"
    )]
    pub fn see(&self, sessions: &[Seen]) -> Result<bool, String> {
        let mut held = self.saved.lock().unwrap();
        let saved = held.get_or_insert_with(|| read(&self.file));
        let mut changed = false;
        for session in sessions {
            let own = session.project.as_str();
            if own.is_empty()
                || self.temporary(own)
                || saved.projects.iter().any(|p| paths::same(p, own))
            {
                continue;
            }
            // A session whose git lookup failed once has its folder for its project (the lookup's answer is kept); it joins as the
            // repository holding it, so the start-up tidy's work is not undone.
            let repo = self.enclosing(own).unwrap_or_else(|| own.to_string());
            if saved.projects.iter().any(|p| paths::same(p, &repo)) {
                continue;
            }
            if saved
                .removed_at(&repo)
                .is_some_and(|at| session.last_event_at <= at)
            {
                continue;
            }
            saved.clear_removal(&repo);
            saved.projects.push(repo);
            changed = true;
        }
        if changed {
            write(&self.file, saved)?;
        }
        Ok(changed)
    }

    /// The project of `folder` as a session's is: its git root, a task's worktree's main checkout; `None` for a folder in no git
    /// repository and for a temporary project, which is never saved. Git is asked once per folder.
    fn project_of(&self, folder: &str) -> Option<String> {
        let known = self.roots.lock().unwrap().get(folder).cloned();
        let root = match known {
            Some(root) => root,
            None => {
                let root = studio_understanding::worktree_root(folder);
                (self.roots.lock().unwrap()).insert(folder.to_string(), root.clone());
                root
            }
        }?;
        let root = paths::read(&root, false);
        let project = studio_core::project_of(&root);
        (!self.temporary(project)).then(|| project.to_string())
    }

    /// The project that holds `folder` as a proper part of it: the repository a subfolder is in, a task's worktree's main checkout.
    /// `None` when `folder` is its own project, is in no repository or the project is temporary.
    fn enclosing(&self, folder: &str) -> Option<String> {
        let project = self.project_of(folder)?;
        paths::inside(folder, &project)
            .filter(|rest| !rest.is_empty())
            .map(|_| project)
    }

    /// Start-up registration (spec #753, "Projects"): adds the project of `folder`, the one plotkeeper started in, with no session. Its
    /// project is its git root, found by the lookup sessions use, mapped as a session's is: a task's worktree to its main checkout. A
    /// removed project comes back, as starting plotkeeper in it asks for it. Returns the project when it is on the list, `None` for a
    /// folder with no git root or a temporary project.
    #[allow(
        clippy::significant_drop_tightening,
        reason = "the list is changed and written under one lock, so two changes never lose one"
    )]
    pub fn register(&self, folder: &str) -> Result<Option<String>, String> {
        let Some(repo) = self.project_of(folder) else {
            return Ok(None);
        };
        let mut held = self.saved.lock().unwrap();
        let saved = held.get_or_insert_with(|| read(&self.file));
        if let Some(path) = saved.projects.iter().find(|p| paths::same(p, &repo)) {
            return Ok(Some(path.clone()));
        }
        saved.clear_removal(&repo);
        saved.projects.push(repo.clone());
        write(&self.file, saved)?;
        Ok(Some(repo))
    }

    /// Start-up tidy (#659): replaces each saved folder that lies inside a git repository by that repository's project, as a build
    /// before #692 saved the folder a session started in; a project joined twice that way is one. A folder in no repository, a
    /// repository inside another, a main checkout and a temporary one stay as they are, and so does a folder whose project is a
    /// removed one, which just goes. Returns whether the list changed.
    #[allow(
        clippy::significant_drop_tightening,
        reason = "the list is changed and written under one lock, so two changes never lose one"
    )]
    pub fn tidy(&self) -> Result<bool, String> {
        let mut held = self.saved.lock().unwrap();
        let saved = held.get_or_insert_with(|| read(&self.file));
        let mut tidied: Vec<String> = Vec::new();
        for path in &saved.projects {
            let project = match self.enclosing(path) {
                // A repository Daniel removed does not come back for its subfolder: the subfolder just goes.
                Some(project) if saved.removed_at(&project).is_some() => continue,
                Some(project) => project,
                None => path.clone(),
            };
            if !tidied.iter().any(|p| paths::same(p, &project)) {
                tidied.push(project);
            }
        }
        if tidied == saved.projects {
            return Ok(false);
        }
        // Written first, so a write that fails leaves the list in memory as it is in the file.
        let next = Saved {
            projects: tidied,
            ..saved.clone()
        };
        write(&self.file, &next)?;
        *saved = next;
        Ok(true)
    }

    /// The saved projects, in the order they joined, each marked gone when its folder is not there and temporary when it is under a
    /// temporary folder.
    pub fn list(&self) -> Vec<Project> {
        let mut held = self.saved.lock().unwrap();
        let paths = held
            .get_or_insert_with(|| read(&self.file))
            .projects
            .clone();
        drop(held);
        paths
            .into_iter()
            .map(|path| Project {
                gone: !Path::new(&path).is_dir(),
                temporary: self.temporary(&path),
                path,
            })
            .collect()
    }

    /// Remove project: takes `path` off the list at `at` ms; returns the list as it is now.
    #[allow(
        clippy::significant_drop_tightening,
        reason = "the list is changed and written under one lock, so two changes never lose one"
    )]
    pub fn remove(&self, path: &str, at: u64) -> Result<Vec<Project>, String> {
        {
            let mut held = self.saved.lock().unwrap();
            let saved = held.get_or_insert_with(|| read(&self.file));
            let path = paths::read(path, false);
            saved.projects.retain(|p| !paths::same(p, &path));
            saved.clear_removal(&path);
            saved.removed.insert(path.into_owned(), at);
            write(&self.file, saved)?;
        }
        Ok(self.list())
    }
}

/// What `projects.json` may hold: the list as this build writes it, or the plain array of paths earlier builds wrote
/// (`workbench::projects`, #93, now in `archive/workbench/`), read as the saved list.
#[derive(Deserialize)]
#[serde(untagged)]
enum Stored {
    Saved(Saved),
    Paths(Vec<String>),
}

/// The list in `file`; a missing or unreadable file is an empty list.
fn read(file: &Path) -> Saved {
    let stored = std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let mut saved = match stored {
        Some(Stored::Saved(saved)) => saved,
        Some(Stored::Paths(projects)) => Saved {
            projects,
            removed: BTreeMap::new(),
        },
        None => Saved::default(),
    };
    for path in &mut saved.projects {
        *path = paths::read(path, false).into_owned();
    }
    saved
}

/// All project folders uninstall should check for saved diffs, including removed projects.
pub fn recorded_projects(log: &Path) -> impl Iterator<Item = String> {
    let saved = read(&log.with_file_name(FILE));
    saved.projects.into_iter().chain(saved.removed.into_keys())
}

/// Writes the list by a temporary file and a rename.
fn write(file: &Path, saved: &Saved) -> Result<(), String> {
    Ok(crate::json_file::write_json(file, "projects.json", saved)?)
}

#[cfg(test)]
mod tests;
