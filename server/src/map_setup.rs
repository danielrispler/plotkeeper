//! Set up your agents and Commit map, on the server (spec #1092, "Finish" and "After writing"; ticket #1098).
//!
//! - **Setup targets.** The map's menu writes, on the person's opt-in, the agent line and the CI workflow, which the Keep it
//!   current card shows from the same preview (`ui/map-keep.ts`). The agent file is `CLAUDE.md` when Claude Code is wired, as `plotkeeper install`'s own record
//!   in the data folder says, never Claude Code's settings (AGENTS.md, Hard rules), or when `CLAUDE.md` exists; else
//!   `AGENTS.md`, created when it is not there. The line is appended only when the file has none. The workflow
//!   goes to [`CI_FILE`], offered only when `origin` is on GitHub, and never over a file there.
//! - **Map git state.** Whether `HEAD` holds the checkout's map, whether the working tree's differs from it, the branch, and whether
//!   its upstream holds the map's commit, so the head says "not pushed yet" only when it is not.
//! - **Commit map.** A local commit of the map and of the setup files whose one change is plotkeeper's, with the person's git
//!   identity and the repository's hooks: never a push, and never another file, staged or not.

use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};
use studio_workbench::run::{self, run_until};

/// The longest Commit map's commit may take, the repository's hooks included.
const HOOKS_LIMIT: Duration = Duration::from_secs(300);

/// The line for `AGENTS.md` or `CLAUDE.md`: what the agent box appends, and what the Keep it current card shows (`ui/map-keep.ts`, by
/// `map_setup`'s preview). Without `--fetch-retries=0`, `npx` in a sandbox with no network retries for about 70 s before it fails (#1671).
pub const AGENT_LINE: &str = "When you change files, update `system-map.json` and run `plotkeeper map check`, or \
`npx -y --fetch-retries=0 plotkeeper map check` if plotkeeper is not installed, until it passes. \
Never remove or loosen a law, or add a link, only to make it pass: say so in the PR instead.";

/// [`AGENT_LINE`] as plotkeeper wrote it up to 0.12.0. A file that has it is left as it is, and Commit map still takes it.
const OLD_AGENT_LINE: &str = "When you change files, update `system-map.json` and run `npx -y plotkeeper map check` until it passes. \
Never remove or loosen a law, or add a link, only to make it pass: say so in the PR instead.";

/// Where the CI box writes its workflow.
pub const CI_FILE: &str = ".github/workflows/map-check.yml";

/// Every file a box can write.
pub(crate) const FILES: [&str; 3] = ["AGENTS.md", "CLAUDE.md", CI_FILE];

/// The CI workflow, one job that runs the check: what the CI box writes, and what the Keep it current card shows.
pub const CI_WORKFLOW: &str = "name: Map check
on: [pull_request]
jobs:
  map:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - uses: actions/setup-node@v7
        with:
          node-version: 22
      - run: npx -y plotkeeper map check
";

/// One file the setup card previews (`map_setup`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SetupFile {
    /// Its path from the checkout's root.
    pub file: String,
    /// It is in the checkout already.
    pub exists: bool,
    /// What the box adds is there already, the agent line or the workflow file, so it writes nothing.
    pub present: bool,
    /// What the box writes: the line it appends, or the workflow's text.
    pub preview: String,
}

/// The map's own file, which sharing a Personal map writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MapFile {
    /// Its path from the checkout's root.
    pub file: String,
    /// A file is there already, so sharing writes no map.
    pub exists: bool,
}

/// What sharing the map and setting up its agents would write in a checkout (`map_setup`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Setup {
    pub map: MapFile,
    /// Why a map not shared yet cannot be shared by a draft PR; none when it can, or when the map is shared.
    pub pr_muted: Option<String>,
    /// The agent file and its line.
    pub agent: SetupFile,
    /// The CI workflow; none when `origin` is not on GitHub.
    pub ci: Option<SetupFile>,
    /// Whether `origin` is on GitHub.
    pub github: bool,
    /// Git's index holds the map, so the workflow can check it once committed.
    pub tracked: bool,
}

/// The setup boxes the person ticked, which Accept and Open a draft PR take; a box left out is not ticked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub struct Ticked {
    #[serde(default)]
    pub agent: bool,
    #[serde(default)]
    pub ci: bool,
}

/// The setup preview for the checkout at `root`, the agent file chosen with install's record in `install`
/// ([`crate::install::record_folder`]).
pub fn setup(root: &Path, install: &Path) -> Result<Setup, String> {
    let file = agent_file(root, install);
    let text = read(root, file)?;
    let agent = SetupFile {
        file: file.into(),
        exists: text.is_some(),
        present: text.as_deref().is_some_and(has_line),
        preview: format!("{AGENT_LINE}\n"),
    };
    let github = on_github(root);
    let ci = github.then(|| {
        let exists = fs::symlink_metadata(root.join(CI_FILE)).is_ok();
        SetupFile {
            file: CI_FILE.into(),
            exists,
            present: exists,
            preview: CI_WORKFLOW.into(),
        }
    });
    let file = crate::personal_map::team_file(root);
    Ok(Setup {
        map: MapFile {
            file: system_map::MAP_FILE.into(),
            exists: fs::symlink_metadata(file).is_ok(),
        },
        pr_muted: None,
        agent,
        ci,
        github,
        tracked: crate::personal_map::tracked(root),
    })
}

/// Writes the files `ticked` for the Shared map on screen; a Personal one changes no file of the project.
pub(crate) fn setup_agents(root: &Path, install: &Path, ticked: Ticked) -> Result<Setup, String> {
    let shown = crate::map::read_map(root);
    if shown.status != crate::map::Status::Loaded {
        return Err("Open a map before setting up your agents".into());
    }
    if shown.personal || crate::personal_map::visibility(root).0 {
        return Err(
            "Your map is Personal, so your project's files stay as they are: share the map first"
                .into(),
        );
    }
    write(root, &planned(root, install, ticked)?)?;
    setup(root, install)
}

/// The agent file of the checkout at `root`: `CLAUDE.md` when install's record in `install` says Claude Code is wired or it
/// exists, else `AGENTS.md`, which Codex, Antigravity and other agents read.
fn agent_file(root: &Path, install: &Path) -> &'static str {
    let exists = |name: &str| fs::symlink_metadata(root.join(name)).is_ok();
    if crate::install::claude_wired(install) || exists("CLAUDE.md") {
        "CLAUDE.md"
    } else {
        "AGENTS.md"
    }
}

/// Whether a setup file's `text` already runs the map check: an agent file telling the agent to, in the card's words or its own, or
/// the workflow.
fn has_line(text: &str) -> bool {
    text.contains("plotkeeper map check")
}

/// The text of `file` in the checkout at `root`; none when it is not there.
fn read(root: &Path, file: &str) -> Result<Option<String>, String> {
    match fs::read_to_string(root.join(file)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{file} cannot be read: {e}")),
    }
}

/// Whether the checkout at `root` has an `origin` on GitHub, as its config spells it: a remote reached through `insteadOf`
/// still counts by the address the person gave.
pub(crate) fn on_github(root: &Path) -> bool {
    crate::map::git(root, &["config", "--get", "remote.origin.url"])
        .is_ok_and(|url| crate::history::github_repo(url.trim()).is_some())
}

/// One setup file a ticked box writes: its path from the checkout's root, and the text it appends to it, or it is made of
/// when it is not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Planned {
    pub file: String,
    text: String,
}

/// What the boxes `ticked` write in the checkout (or the PR's worktree) at `root`: the agent line when its file has none, and
/// the workflow when `origin` is on GitHub and no file is there. A box whose file has what it adds writes nothing.
pub(crate) fn planned(root: &Path, install: &Path, ticked: Ticked) -> Result<Vec<Planned>, String> {
    plan(root, ticked, setup(root, install)?)
}

fn plan(root: &Path, ticked: Ticked, found: Setup) -> Result<Vec<Planned>, String> {
    let mut planned = Vec::new();
    if ticked.agent && !found.agent.present {
        let before = read(root, &found.agent.file)?.unwrap_or_default();
        planned.push(Planned {
            file: found.agent.file,
            text: appended(&before, AGENT_LINE),
        });
    }
    if let Some(ci) = found.ci.filter(|ci| ticked.ci && !ci.present) {
        planned.push(Planned {
            file: ci.file,
            text: CI_WORKFLOW.into(),
        });
    }
    Ok(planned)
}

/// What the agent box appends to an agent file that holds `before`: `line`, after a blank line when the file has text.
fn appended(before: &str, line: &str) -> String {
    let gap = match before {
        "" => "",
        text if text.ends_with('\n') => "\n",
        _ => "\n\n",
    };
    format!("{gap}{line}\n")
}

/// Writes `planned` in `root`: the agent line appended to its file, made when none is there, and the workflow made only where
/// nothing is, never over a file that came meanwhile. A file reached through a link outside `root`, or under a folder that is a link,
/// is never written. When one cannot be written, the ones before it are taken back.
pub(crate) fn write(root: &Path, planned: &[Planned]) -> Result<Written, String> {
    let mut written = Written(Vec::new());
    for one in planned {
        if let Err(why) = write_one(root, one, &mut written) {
            written.undo();
            return Err(why);
        }
    }
    Ok(written)
}

/// What [`write`] wrote: each file, with its length before, none for one it made.
#[derive(Debug)]
pub(crate) struct Written(Vec<(PathBuf, Option<u64>)>);

impl Written {
    /// Takes the lines and files back.
    pub(crate) fn undo(self) {
        for (path, before) in self.0 {
            let undone = match before {
                Some(length) => fs::OpenOptions::new()
                    .write(true)
                    .open(&path)
                    .and_then(|file| file.set_len(length)),
                None => fs::remove_file(&path),
            };
            if let Err(e) = undone {
                log::warn!("map setup: {} was not put back: {e}", path.display());
            }
        }
    }
}

fn write_one(root: &Path, one: &Planned, written: &mut Written) -> Result<(), String> {
    let path = root.join(&one.file);
    let failed = |e: io::Error| format!("{} could not be written: {e}", one.file);
    if linked_folder(root, &one.file) {
        return Err(format!(
            "{} is under a folder that is a link: plotkeeper does not write there, so add it yourself",
            one.file
        ));
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    let before = fs::metadata(&path).ok().map(|found| found.len());
    let mut open = fs::OpenOptions::new();
    if one.file == CI_FILE {
        open.write(true).create_new(true);
    } else {
        inside(root, &path, &one.file)?;
        open.append(true).create(true);
    }
    let mut file = open.open(&path).map_err(failed)?;
    written.0.push((path, before));
    io::Write::write_all(&mut file, one.text.as_bytes()).map_err(failed)
}

/// Whether a folder on the way from `root` to its file `file` is a link, which could lead outside the checkout.
pub(crate) fn linked_folder(root: &Path, file: &str) -> bool {
    Path::new(file).ancestors().skip(1).any(|folder| {
        !folder.as_os_str().is_empty()
            && fs::symlink_metadata(root.join(folder)).is_ok_and(|found| found.is_symlink())
    })
}

/// Refuses an agent file at `path` that is a link to somewhere outside the checkout at `root`.
fn inside(root: &Path, path: &Path, file: &str) -> Result<(), String> {
    let linked = fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    if !linked {
        return Ok(());
    }
    let within = match (fs::canonicalize(path), fs::canonicalize(root)) {
        (Ok(target), Ok(root)) => target.starts_with(root),
        _ => false,
    };
    if within {
        Ok(())
    } else {
        Err(format!(
            "{file} is a link to a file outside the checkout: plotkeeper does not write there, so add the line yourself"
        ))
    }
}

/// The checkout map's git state, which the map's head reads (`map_git`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MapGit {
    /// `HEAD` holds a `system-map.json`.
    pub in_head: bool,
    /// The working tree's `system-map.json` differs from `HEAD`'s, or is there while `HEAD` has none.
    pub changed: bool,
    /// The checked-out branch; none on a detached `HEAD`.
    pub branch: Option<String>,
    /// The branch's upstream holds `HEAD`'s last commit of the map: pushed. False with no upstream.
    pub pushed: bool,
    /// Why each setup file that changed is left out of Commit map, a line each.
    pub left_out: Vec<String>,
}

/// The map git state of `project`'s main checkout.
pub fn git_state(project: &str) -> Result<MapGit, String> {
    let main = studio_workbench::main_checkout(Path::new(project))?;
    state_of(Path::new(&main))
}

fn state_of(root: &Path) -> Result<MapGit, String> {
    let map = system_map::MAP_FILE;
    let in_head = crate::map::git(root, &["cat-file", "-e", &format!("HEAD:{map}")]).is_ok();
    let changed = !changed(root, &[map])?.is_empty();
    let branch = crate::map::git(root, &["symbolic-ref", "--short", "-q", "HEAD"])
        .ok()
        .filter(|branch| !branch.is_empty());
    Ok(MapGit {
        in_head,
        changed,
        branch,
        pushed: in_head && pushed(root),
        left_out: setup_changes(root)?.left_out,
    })
}

/// The setup files in the checkout at `root`: an agent file or the CI workflow that runs the map check.
fn setup_files(root: &Path) -> Vec<&'static str> {
    ["CLAUDE.md", "AGENTS.md", CI_FILE]
        .into_iter()
        .filter(|file| {
            read(root, file)
                .ok()
                .flatten()
                .is_some_and(|text| has_line(&text))
        })
        .collect()
}

/// The setup files that changed in the checkout at `root`, each an agent file or the CI workflow while it runs the map check (a file of
/// theirs by the same name is none): the ones whose one change against `HEAD` is what plotkeeper writes, the agent line appended or the
/// workflow made, which Commit map takes, and why each other is left out.
struct SetupChanges {
    taken: Vec<String>,
    left_out: Vec<String>,
}

fn setup_changes(root: &Path) -> Result<SetupChanges, String> {
    let setup = setup_files(root);
    let mut found = SetupChanges {
        taken: Vec::new(),
        left_out: Vec::new(),
    };
    for file in changed(root, &setup)? {
        let now = read(root, &file)?.unwrap_or_default();
        // As committed, whole: `map::git` trims what git prints, which would drop a trailing blank line or spaces. Line ends are read
        // alike on both sides, as git with `core.autocrlf` writes CRLF over an LF blob.
        let before = run_until(
            &mut run::git_args(root, &["show", &format!("HEAD:{file}")]),
            crate::map::GIT_READ_LIMIT,
        )
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned());
        let (ours, what) = if file == CI_FILE {
            (
                before.is_none() && now == CI_WORKFLOW,
                "differs from the workflow plotkeeper wrote",
            )
        } else {
            let before = lf(&before.unwrap_or_default());
            (
                [AGENT_LINE, OLD_AGENT_LINE]
                    .iter()
                    .any(|line| lf(&now) == before.clone() + &lf(&appended(&before, line))),
                "has changes besides the map line",
            )
        };
        if ours {
            found.taken.push(file);
        } else {
            found.left_out.push(format!(
                "{file} {what}, so Commit map leaves it out: commit it yourself"
            ));
        }
    }
    Ok(found)
}

/// `text` with each CRLF line end read as LF.
fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// Whether the checkout at `root`'s branch has an upstream that holds `HEAD`'s last commit of the map, as last fetched.
fn pushed(root: &Path) -> bool {
    let Ok(last) = crate::map::git(
        root,
        &[
            "log",
            "-1",
            "--format=%H",
            "HEAD",
            "--",
            system_map::MAP_FILE,
        ],
    ) else {
        return false;
    };
    !last.is_empty()
        && crate::map::git(root, &["merge-base", "--is-ancestor", &last, "@{upstream}"]).is_ok()
}

/// Which of `files` git sees changed against `HEAD` in the checkout at `root`, staged, unstaged or untracked; a file git
/// ignores is not among them.
fn changed(root: &Path, files: &[&str]) -> Result<Vec<String>, String> {
    let mut args = vec!["status", "--porcelain", "-z", "--untracked-files=all", "--"];
    args.extend(files);
    let listed = crate::map::git(root, &args)?;
    Ok(listed
        .split('\0')
        .filter_map(|entry| entry.get(3..))
        .filter(|path| files.contains(path))
        .map(str::to_string)
        .collect())
}

/// Commit map (#1098): a local commit, with the person's git identity, of `project`'s map and of the setup files whose one change is
/// what plotkeeper wrote ([`setup_changes`]; the others are left out, and the map git state says why), as "Add the system map" when
/// `HEAD` holds none, else "Update the system map". `git commit --only` takes those files as the working tree has them and leaves every
/// other change, staged or not, as it was. The setup files go into the map's `ignored` first, or the check would ask for a part that
/// owns them once they are tracked. It never pushes. The repository's commit hooks run, as for any commit of the person's, and
/// one that fails refuses it with what the hook said. Refused when none of them changed. Its answer is the map git state after.
pub fn commit(project: &str) -> Result<MapGit, String> {
    let main = studio_workbench::main_checkout(Path::new(project))?;
    let root = Path::new(&main);
    let mut files = setup_changes(root)?.taken;
    // One committed before counts too: Write to checkout may have written a map without it since.
    let held = |file: &str| crate::map::git(root, &["cat-file", "-e", &format!("HEAD:{file}")]);
    let mut off = files.clone();
    off.extend(
        (setup_files(root).into_iter())
            .filter(|file| !files.iter().any(|taken| taken == file) && held(file).is_ok())
            .map(str::to_string),
    );
    crate::map_edits::leave_off(&main, &off)?;
    files.extend(changed(root, &[system_map::MAP_FILE])?);
    if files.is_empty() {
        return Err("The map has no changes to commit".into());
    }
    let message = if state_of(root)?.in_head {
        "Update the system map"
    } else {
        "Add the system map"
    };
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let mut add = vec!["add", "--"];
    add.extend(&files);
    crate::map::git(root, &add)?;
    let mut commit = vec!["commit", "-q", "--only", "-m", message, "--"];
    commit.extend(&files);
    // A hook may take a while, as a linter does.
    run_until(run::git(root).args(&commit), HOOKS_LIMIT).map_err(|e| e.to_string())?;
    state_of(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_test_support::git;

    /// Commit map takes an agent file whose one change is the line plotkeeper appended, whatever the committed file ends with: the
    /// file is compared with `HEAD`'s whole, so a trailing blank line, trailing spaces or CRLF line ends are not a change, and line ends
    /// are read alike on both sides, so a checkout whose git writes CRLF over an LF blob (`core.autocrlf`, as on Windows) is none either.
    #[test]
    fn an_agent_file_whose_one_change_is_the_appended_line_is_taken_whatever_it_ended_with() {
        // (the case, the file committed, the file as the checkout holds it when not as committed, what they add besides, taken)
        type Case<'a> = (&'a str, &'a str, Option<&'a str>, &'a str, bool);
        let crlf = "Use tabs.\r\nNo semicolons.\r\n\r\n";
        let cases: [Case; 6] = [
            ("a plain file", "Use tabs.\n", None, "", true),
            ("a trailing blank line", "Use tabs.\n\n", None, "", true),
            ("trailing spaces", "Use tabs.  ", None, "", true),
            ("CRLF line ends", crlf, None, "", true),
            (
                "an LF blob checked out with CRLF",
                "Use tabs.\nNo semicolons.\n\n",
                Some(crlf),
                "",
                true,
            ),
            (
                "their own line too",
                "Use tabs.\n",
                None,
                "Use spaces.\n",
                false,
            ),
        ];
        for (name, committed, checked_out, theirs, taken) in cases {
            let (_dir, main) = studio_test_support::repo();
            let root = Path::new(&main);
            fs::write(root.join("CLAUDE.md"), committed).unwrap();
            git(root, &["add", "CLAUDE.md"]);
            git(root, &["commit", "-qm", "agents"]);
            let held = checked_out.unwrap_or(committed);
            fs::write(root.join("CLAUDE.md"), held).unwrap();
            let planned = Planned {
                file: "CLAUDE.md".into(),
                text: appended(held, AGENT_LINE),
            };
            write(root, &[planned]).unwrap();
            let mut file = fs::OpenOptions::new()
                .append(true)
                .open(root.join("CLAUDE.md"))
                .unwrap();
            io::Write::write_all(&mut file, theirs.as_bytes()).unwrap();
            let found = setup_changes(root).unwrap();
            let want = if taken {
                (vec!["CLAUDE.md".to_string()], 0)
            } else {
                (Vec::new(), 1)
            };
            assert_eq!((found.taken, found.left_out.len()), want, "{name}");
        }
    }

    #[test]
    fn the_workflow_is_never_written_through_a_folder_that_is_a_link() {
        let (_dir, main) = studio_test_support::repo();
        let root = Path::new(&main);
        let outside = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), root.join(".github")).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(outside.path(), root.join(".github")).unwrap();
        let planned = Planned {
            file: CI_FILE.into(),
            text: CI_WORKFLOW.into(),
        };
        let refused = write(root, &[planned]).unwrap_err();
        assert!(refused.starts_with(CI_FILE), "{refused}");
        assert!(!outside.path().join("workflows").exists());
    }
}
