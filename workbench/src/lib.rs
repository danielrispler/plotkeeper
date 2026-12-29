//! Workbench git (danielrispler/Falinks#328, module 7; danielrispler/Falinks#461, decision 8): a folder's main
//! checkout, `origin`'s fetch and what removing a task's worktree would lose, with no call passing git's force
//! option; the PR a landed commit names; the `gh` to run; the agy plugin; and the one atomic write of a whole stored
//! file (#728). What only its own tests used is in `archive/workbench/` (#415), with the `claude` command and status line wrapper
//! a studio terminal ran and the context window its snapshots held (#416).

// Spec #548, Group 3: these two crates document their public API.
#![warn(missing_docs)]

pub mod clock;
pub mod kept;
pub mod run;

use serde::Serialize;
use std::{
    ffi::OsStr,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

/// Writes `contents` as `file` whole, the one way every store saves a whole JSON file (#728): into a temporary
/// file beside it, synced, then renamed over it, so a crash leaves the old file or the new one, never a part
/// of either. The folder must exist; a failed write returns its error and leaves the old file and no temporary one.
pub fn write_atomic(file: &Path, contents: &[u8]) -> io::Result<()> {
    temp_beside(file, contents)?.persist(file)?;
    Ok(())
}

/// [`write_atomic`] for the JSON text of `value`, which goes to the file as it is made: the text of a store can be tens of
/// megabytes, and the allocator keeps the memory of each such text after it is freed (#1718).
pub fn write_json(file: &Path, value: &impl Serialize) -> io::Result<()> {
    let temp = temp_holding(file, |temp| {
        let mut out = io::BufWriter::new(temp);
        serde_json::to_writer(&mut out, value)?;
        out.flush()
    })?;
    temp.persist(file)?;
    Ok(())
}

/// [`write_atomic`] for a file that is the only copy of what it holds (#1540): the new file is read back, and takes the old
/// one's place only when `check` passes what was read.
pub fn write_checked(
    file: &Path,
    contents: &[u8],
    check: impl FnOnce(&[u8]) -> bool,
) -> io::Result<()> {
    let temp = temp_beside(file, contents)?;
    if !check(&std::fs::read(temp.path())?) {
        return Err(io::Error::other("what was written does not read back"));
    }
    temp.persist(file)?;
    Ok(())
}

/// A temporary file beside `file` that holds `contents`, synced; dropping it deletes it.
fn temp_beside(file: &Path, contents: &[u8]) -> io::Result<tempfile::NamedTempFile> {
    temp_holding(file, |temp| temp.write_all(contents))
}

/// [`temp_beside`] for what `write` writes.
fn temp_holding(
    file: &Path,
    write: impl FnOnce(&mut tempfile::NamedTempFile) -> io::Result<()>,
) -> io::Result<tempfile::NamedTempFile> {
    let folder = file.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} has no folder", file.display()),
        )
    })?;
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    write(&mut temp)?;
    temp.as_file().sync_all()?;
    Ok(temp)
}

/// The number and title GitHub left on a squash (`Title (#N)`) or a merge commit (`Merge pull request #N …`), whose title is
/// the first line of its body, else its subject.
pub fn landed_pr<'a>(subject: &'a str, body: &'a str) -> Option<(u64, &'a str)> {
    let subject = subject.trim();
    let (number, title) = if let Some(rest) = subject.strip_prefix("Merge pull request #") {
        let title = body
            .lines()
            .next()
            .filter(|line| !line.is_empty())
            .unwrap_or(subject);
        (rest.split(' ').next()?, title)
    } else {
        let (title, number) = subject.strip_suffix(')')?.rsplit_once(" (#")?;
        (number, title)
    };
    if !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((number.parse().ok()?, title))
}

/// The main checkout of the repository that holds `folder`, which may be any of its worktrees: the parent
/// of git's common dir. A folder git does not recognise is refused with a message.
pub fn main_checkout(folder: &Path) -> Result<String, String> {
    common_dir(folder)?
        .parent()
        .map(|main| main.display().to_string())
        .ok_or_else(|| format!("{} is not in a git repository", folder.display()))
}

/// Git's common dir of the repository that holds `folder`: where its refs are, whichever of its worktrees `folder` is. Asked of git once
/// while the folder's `.git` stands as it was; a folder inside a checkout has none of its own, so git is asked each time.
pub fn common_dir(folder: &Path) -> Result<PathBuf, String> {
    static DIRS: kept::Kept<PathBuf, PathBuf, PathBuf> = kept::Kept::new(64);
    DIRS.get(
        &folder.to_path_buf(),
        || git_link(folder),
        || {
            let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
            git(folder, &args, GIT_READ_LIMIT)
                .map(PathBuf::from)
                .map_err(|e| format!("{} is not in a git repository: {e}", folder.display()))
        },
    )
}

/// The git dir of the checkout at `folder`, its links followed: which repository it is of, and which worktree. None when git would not take
/// it for a checkout, or `folder` is not the top of one.
fn git_link(folder: &Path) -> Option<PathBuf> {
    let link = folder.join(".git");
    let dir = if link.is_dir() {
        link
    } else {
        let text = std::fs::read_to_string(&link).ok()?;
        folder.join(text.strip_prefix("gitdir: ")?.trim_end())
    };
    dir.join("HEAD").is_file().then_some(())?;
    dir.canonicalize().ok()
}

/// Fetches `origin` once for the repository that holds `repo` (#33), whichever of its worktrees that
/// is: the refs are shared. A failure returns git's message and leaves the refs as they were. It
/// writes `refs/remotes/*` and `FETCH_HEAD` only, never a branch, the index or a worktree's files.
pub fn fetch(repo: &Path) -> Result<(), String> {
    git(repo, &["fetch", "--quiet", "origin"], FETCH_LIMIT).map(drop)
}

/// Finds a program on native Windows without starting a shell.
pub fn windows_path_program(program: &str) -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    let path = std::env::var_os("PATH")?;
    let pathext = std::env::var("PATHEXT").ok();
    windows_path_program_in(program, &cwd, &path, pathext.as_deref(), Path::is_file)
}

/// Looks for a bare program name in the supplied Windows PATH and PATHEXT with an injected file
/// check. Relative entries are resolved against `cwd`, and quoted entries may contain semicolons.
/// Claude Code's native executable is required, regardless of PATHEXT.
pub fn windows_path_program_in(
    program: &str,
    cwd: &Path,
    path: &OsStr,
    pathext: Option<&str>,
    mut is_file: impl FnMut(&Path) -> bool,
) -> Option<PathBuf> {
    if program.is_empty() || program.contains(['/', '\\', ':']) || matches!(program, "." | "..") {
        return None;
    }
    let pathext = pathext.unwrap_or(".COM;.EXE;.BAT;.CMD");
    let mut quoted = false;
    let folders = path.as_encoded_bytes().split(|&byte| {
        if byte == b'"' {
            quoted = !quoted;
        }
        byte == b';' && !quoted
    });
    for folder in folders {
        let folder = folder.strip_prefix(b"\"").unwrap_or(folder);
        let folder = folder.strip_suffix(b"\"").unwrap_or(folder);
        if folder.is_empty() {
            continue;
        }
        // SAFETY: folder comes from OsStr::as_encoded_bytes and is cut only at ASCII quotes or semicolons.
        let dir = cwd.join(unsafe { OsStr::from_encoded_bytes_unchecked(folder) });
        if !dir.is_absolute() {
            continue;
        }
        if program.eq_ignore_ascii_case("claude") || Path::new(program).extension().is_some() {
            let name = if program.eq_ignore_ascii_case("claude") {
                "claude.exe"
            } else {
                program
            };
            let candidate = dir.join(name);
            if is_file(&candidate) {
                return Some(candidate);
            }
        } else {
            for suffix in pathext
                .split(';')
                .filter(|suffix| suffix.starts_with('.') && !suffix.contains(['/', '\\', ':']))
            {
                let candidate = dir.join(format!("{program}{suffix}"));
                if is_file(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// The `gh` to run: bare `gh` on Windows, or the first on Daniel's login shell's PATH elsewhere.
/// A missing or slow login-shell lookup falls back to bare `gh` (#915).
#[cfg(windows)]
pub fn gh_path() -> &'static str {
    "gh"
}

/// The `gh` to run, looked up once in the login shell on Unix.
#[cfg(unix)]
pub fn gh_path() -> &'static str {
    use std::sync::OnceLock;
    static GH: OnceLock<String> = OnceLock::new();
    GH.get_or_init(|| {
        // An app started from the Dock gets launchd's `PATH`, which lacks Homebrew's folder.
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
        gh_found_by(&shell, GH_LOOKUP_LIMIT)
    })
}

/// The longest the `gh` lookup may take: a login shell's start-up files can wait on anything.
#[cfg(unix)]
const GH_LOOKUP_LIMIT: Duration = Duration::from_secs(5);

/// The path `shell`, as a login shell, finds `gh` at within `deadline`, or bare `gh` when it finds none or does not
/// answer in time. [`gh_path`] runs it once; it takes the shell and the deadline so a test can pass a hanging one.
#[cfg(unix)]
pub fn gh_found_by(shell: &std::ffi::OsStr, deadline: Duration) -> String {
    let found = run::run_until(
        std::process::Command::new(shell).args(["-lc", "command -v gh"]),
        deadline,
    );
    found
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .and_then(|out| out.lines().last().map(str::to_owned))
        .filter(|path| path.starts_with('/'))
        .unwrap_or_else(|| "gh".into())
}

/// What removing a task's worktree would lose: its uncommitted changes as `git status --short`
/// lines, and its commits that no branch at `origin` holds, as `<short hash> <subject>`.
#[derive(Debug, PartialEq, Serialize)]
pub struct Losses {
    /// Its uncommitted changes, as `git status --short` lines.
    pub uncommitted: Vec<String>,
    /// Its commits that no branch at `origin` holds, as `<short hash> <subject>`.
    pub unpushed: Vec<String>,
}

/// What removing the worktree `task` would lose: its uncommitted changes and its unpushed commits.
/// Read-only; the same two checks tell removal and **Landed** that nothing is at risk.
pub fn losses(task: &Path) -> Result<Losses, String> {
    let lines = |text: String| text.lines().map(String::from).collect::<Vec<_>>();
    Ok(Losses {
        uncommitted: lines(git(task, &["status", "--short"], GIT_READ_LIMIT)?),
        unpushed: lines(git(
            task,
            &["log", "--format=%h %s", "HEAD", "--not", "--remotes"],
            GIT_READ_LIMIT,
        )?),
    })
}

/// The longest a read of the repository on this machine may take.
const GIT_READ_LIMIT: Duration = Duration::from_secs(30);
/// The longest a fetch may take: it waits on the network.
const FETCH_LIMIT: Duration = Duration::from_secs(120);

/// Runs `git` in `dir` within `limit` and returns its output, or what went wrong: for a failed git, its own message.
fn git(dir: &Path, args: &[&str], limit: Duration) -> Result<String, String> {
    let output = run::run_until(&mut run::git_args(dir, args), limit).map_err(|e| match e {
        run::RunError::Failed(_) => e.to_string(),
        e => format!("git {}: {e}", args[0]),
    })?;
    // Only the end: a status line may start with a space.
    Ok(String::from_utf8_lossy(&output.stdout).trim_end().into())
}

/// plotkeeper's plugin for agy (#43, decisions 8 and 9; #49). `agy plugin install` copies the
/// folder, so `plotkeeper install` renders the shipped `plugin-agy/`, embedded here, with `plotkeeper-hook`'s path into
/// a folder of its own (#357), and installs that folder.
pub mod agy_plugin {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    /// The plugin's name in `plugin.json`, and its folder under `~/.gemini/config/plugins/`.
    pub const NAME: &str = "plotkeeper";
    const PLACEHOLDER: &str = "__PLOTKEEPER_HOOK__";
    const PLUGIN_JSON: &str = include_str!("../../plugin-agy/plugin.json");
    const HOOKS_JSON: &str = include_str!("../../plugin-agy/hooks.json");
    /// The POSIX wrapper each shipped hook runs, as it sits in `hooks.json`'s JSON strings (#43, decision 9).
    const WRAPPER: &str = r#"p=$(cat); (printf %s \"$p\" | PLOTKEEPER_AGENT_PID=$PPID \"__PLOTKEEPER_HOOK__\" --agent agy >/dev/null 2>&1 &) ; exit 0"#;

    /// Whether the plugin's copy in agy's config is the one for this hook.
    #[derive(Debug, PartialEq, Eq)]
    pub enum Status {
        /// Installed, with the same files.
        Current,
        /// Not installed.
        Missing,
        /// Installed, with files that differ.
        Stale,
    }

    /// The plugin's two files as installed: the shipped ones, with `hook` where the hooks name it. On Windows, where
    /// agy runs a hook through `cmd /s /c`, each hook starts `plotkeeper-hook.exe` directly, which reads stdin, finds
    /// agy and detaches itself, the wrapper's work (spec #1247, "agy"); elsewhere the hooks are the shipped ones.
    pub fn rendered(hook: &Path, windows: bool) -> Result<[(&'static str, String); 2], String> {
        let (hooks, hook) = if windows {
            // `cmd` expands `%NAME%` of a set variable even inside quotes, so each `%` steps out of the quotes behind
            // a caret, which `cmd` drops after expanding (#1263, proved in the VM).
            let exe = format!("{}.exe", hook.display())
                .replace('/', "\\")
                .replace('%', r#""^%""#);
            (
                HOOKS_JSON.replace(WRAPPER, r#"\"__PLOTKEEPER_HOOK__\" --agent agy"#),
                exe,
            )
        } else {
            (HOOKS_JSON.to_owned(), hook.display().to_string())
        };
        // The path sits in a JSON string, so it is escaped as one.
        let path = serde_json::to_string(&hook).map_err(|e| e.to_string())?;
        let path = &path[1..path.len() - 1];
        Ok([
            ("plugin.json", PLUGIN_JSON.to_owned()),
            ("hooks.json", hooks.replace(PLACEHOLDER, path)),
        ])
    }

    /// Writes the plugin for `hook` into `dir`, which is created.
    pub fn render(dir: &Path, hook: &Path, windows: bool) -> Result<(), String> {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("could not make {}: {e}", dir.display()))?;
        for (name, text) in rendered(hook, windows)? {
            std::fs::write(dir.join(name), text)
                .map_err(|e| format!("could not write {}/{name}: {e}", dir.display()))?;
        }
        Ok(())
    }

    /// The folder agy keeps its copy of the plugin `name` in, under `home`.
    pub fn installed(home: &Path, name: &str) -> PathBuf {
        home.join(".gemini/config/plugins").join(name)
    }

    /// Whether the copy in `home`'s agy config is the plugin for `hook`.
    pub fn status(hook: &Path, home: &Path) -> Result<Status, String> {
        let dir = installed(home, NAME);
        if !dir.join("hooks.json").exists() {
            return Ok(Status::Missing);
        }
        let same = rendered(hook, cfg!(windows))?
            .iter()
            .all(|(name, text)| std::fs::read_to_string(dir.join(name)).is_ok_and(|t| &t == text));
        Ok(if same { Status::Current } else { Status::Stale })
    }

    /// Installs the plugin folder `dir` with `agy` (the command), for `home`: validates it first, as install does
    /// not and skips an invalid `hooks.json` silently, then replaces any installed copy of the plugin of `dir`'s name.
    pub fn install(agy: &Path, dir: &Path, home: &Path) -> Result<(), String> {
        let run = |args: &[&str]| {
            Command::new(agy)
                .args(["plugin"])
                .args(args)
                .arg(dir)
                .env("HOME", home)
                .env("USERPROFILE", home)
                .stdin(Stdio::null())
                .output()
                .map_err(|e| format!("could not run `agy`: {e}"))
        };
        let valid = run(&["validate"])?;
        if !valid.status.success() {
            return Err(format!(
                "Antigravity did not validate the plugin in {}: {}",
                dir.display(),
                String::from_utf8_lossy(&valid.stdout)
            ));
        }
        if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
            // An uninstall of what is not there fails, and that is fine.
            uninstall(agy, name, home).ok();
        }
        let done = run(&["install"])?;
        if !done.status.success() {
            return Err(format!(
                "`agy plugin install` failed: {}",
                String::from_utf8_lossy(&done.stderr)
            ));
        }
        Ok(())
    }

    /// Uninstalls the plugin `name` with `agy`, for `home`.
    pub fn uninstall(agy: &Path, name: &str, home: &Path) -> Result<(), String> {
        let out = Command::new(agy)
            .args(["plugin", "uninstall", name])
            .env("HOME", home)
            .env("USERPROFILE", home)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("could not run `agy`: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "`agy plugin uninstall {name}` failed: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        Ok(())
    }
}

/// [DEBUG-oc7e] Appends one line to the throwaway trace: time, program, pid, `text`.
pub fn debug_trace(text: &str) {
    use std::io::Write;
    static PARENT: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    let _ = &PARENT;
    let path = if cfg!(windows) { "C:\\pk-trace\\trace.log" } else { "/tmp/claude/pk-trace.log" };
    let exe = std::env::current_exe().ok();
    let exe = exe.as_ref().and_then(|e| e.file_stem()).map(|e| e.to_string_lossy().into_owned());
    let line = format!("[DEBUG-oc7e] {} {} {} {}\n", clock::now_ms(), exe.unwrap_or_default(), std::process::id(), text.replace(['\n', '\r'], " | "));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        f.write_all(line.as_bytes()).ok();
    }
}
