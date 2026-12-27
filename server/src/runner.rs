//! Background runs (spec danielrispler/plotkeeper#378, ticket #390): a headless agent run with scoped tools, started by
//! Daniel's click and never a session. This is the runner; back a law (`back_a_law.rs`), micro-worlds (`micro_worlds.rs`),
//! the map text review (`map_review.rs`, which also starts by itself for Daniel's own PRs) and First map (`map_draft.rs`) start
//! runs.
//!
//! - **The seam.** A [`Request`] (run kind, working folder, prompt, limits) goes in through [`Runner::submit`]; an
//!   [`Outcome`] (result text, denials, cost, exit) comes out through [`Runner::outcome`]. The [`Harness`] builds the
//!   command a run starts: [`Claude`] is the only real one, and the tests' fake is a shell script.
//! - **A run's folder** is `<runs>/<id>/`, outside plotkeeper's data folder, which a run may not read. It holds what
//!   plotkeeper and the launcher keep (`run.json`, `lock`, `launch.json`, `harness.json`, `status.json`, the harness's
//!   output) and `work/`, the working folder, the only place the agent writes. [`Runner::new_folder`] makes both.
//! - **The lifecycle.** A run starts through the launcher (`plotkeeper-run`, [`launch`]) in its own process group. The
//!   launcher holds an exclusive lock on the folder's `lock` for as long as it lives and writes `status.json` whole when the
//!   child exits. A run is alive while that lock is held: a free lock with no status is a dead run. So a run outlives
//!   plotkeeper, and [`Runner::pick_up`] finds it again at the next start.
//! - **The limits.** One run at a time per project, or one batch of runs that hold the project's slot together
//!   ([`Runner::submit_batch`]), the others queued in the order they were asked for; a time limit the launcher keeps; a
//!   third of the cores for builds; and a failure on the login or a rate limit pauses every queue until
//!   [`Runner::resume`], except for a First map batch with a pass from Explain my map or Retry.

use crate::records::Notice;
use crate::run_cost::{self, Figure, PlanKind};
use crate::run_fingerprint::RunFingerprint;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
#[cfg(unix)]
use std::{sync::atomic::AtomicBool, time::SystemTime};
use studio_understanding::{Cleared, FailureKind, Removed, add_up, login_or_quota, millis};
use studio_workbench::run::RunError;

/// What [`Runner::cancel`] says of an id no run has.
const NO_SUCH_RUN: &str = "no such run";
const RUN: &str = "run.json";
const LOCK: &str = "lock";
const LAUNCH: &str = "launch.json";
#[cfg(unix)]
const HARNESS: &str = "harness.json";
const STATUS: &str = "status.json";
const RECORDED: &str = "recorded";
const WORK: &str = "work";
const STDOUT: &str = "stdout";
const STDERR: &str = "stderr";
const SETUP_LOG: &str = "setup.log";
const PAUSED: &str = "paused.json";
/// How long a Stop waits for a launcher to end its child before it kills the launcher outright.
const STOP_GRACE: Duration = Duration::from_secs(5);
/// The record of every run, one line each, in the data folder.
const RECORDS: &str = "background-runs.jsonl";

/// What a run is for, which decides its tools and its time limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// Writes a test that backs a law, in a clone of the project.
    BackLaw,
    /// Builds a small simulator page from the project's code, with no shell.
    MicroWorld,
    /// Checks a PR's changed map text against the PR's code, reading only (`map_review.rs`).
    MapReview,
    /// Writes or reviews a part group's text for a repository's first map, reading only and answering in its result.
    FirstMap,
    /// Drafts laws for parts and links of an accepted map.
    LawDraft,
}

/// Selected at the CLI's default effort in docs/studio/research/law-draft.md.
pub const LAW_DRAFT_MODEL: &str = "claude-opus-5-5";

impl Kind {
    pub(crate) fn default_model(self) -> Option<&'static str> {
        (self == Kind::LawDraft).then_some(LAW_DRAFT_MODEL)
    }

    /// The tools the agent has, and no other.
    pub fn tools(self) -> &'static [&'static str] {
        match self {
            Kind::BackLaw => &["Bash", "Read", "Edit", "Write", "Glob", "Grep"],
            Kind::MicroWorld => &["Read", "Edit", "Write", "Glob", "Grep"],
            Kind::MapReview | Kind::FirstMap | Kind::LawDraft => &["Read", "Glob", "Grep"],
        }
    }

    /// Whether the project's `setup` runs before the agent. Never for a map text review: its folder holds a PR's head, whose
    /// code a setup such as `npm ci` would run outside the sandbox, and with no shell it needs none. First map and Law draft also only read.
    fn takes_setup(self) -> bool {
        !matches!(self, Kind::MapReview | Kind::FirstMap | Kind::LawDraft)
    }

    /// Whether the agent has a shell, and so needs the project's checks to allow in it.
    fn shell(self) -> bool {
        self.tools().contains(&"Bash")
    }

    /// Whether the agent has only file tools, which Claude Code's path checks contain, and so needs no OS sandbox: none
    /// of [`UNCONTAINED`] (#1287, "Containment model").
    fn file_tool(self) -> bool {
        !self.tools().iter().any(|tool| UNCONTAINED.contains(tool))
    }
}

/// The tools only an OS sandbox contains: the shells, Monitor, which runs commands, and the network. Claude Code's docs
/// name Bash, PowerShell and Monitor as its shell tools.
const UNCONTAINED: [&str; 5] = ["Bash", "PowerShell", "Monitor", "WebFetch", "WebSearch"];

/// How long a run may take before the launcher stops it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub timeout: Duration,
}

impl Limits {
    /// Back a law gets 30 minutes. Each other kind gets 10.
    pub fn of(kind: Kind) -> Limits {
        let minutes = match kind {
            Kind::BackLaw => 30,
            Kind::MicroWorld | Kind::MapReview | Kind::FirstMap | Kind::LawDraft => 10,
        };
        Limits {
            timeout: Duration::from_secs(minutes * 60),
        }
    }
}

/// Beside work/, never supplied by the repository. Empty records fallback, absent means no group.
pub(crate) const GROUP_FACTS: &str = "group-facts.txt";

/// `prompt` as a [`Request`] takes it, or the words of the secret check that failed on it.
pub(crate) fn cleared(prompt: &str) -> Result<Cleared, String> {
    Cleared::check(prompt).map_err(|e| e.to_string())
}

/// A run to start. `folder` is the working folder [`Runner::new_folder`] gave, filled by the caller (a clone, or left
/// empty for the agent's output). `prompt` holds only text plotkeeper wrote or Daniel confirmed, never an issue's, a PR's
/// or a comment's, and passed the secret check; it is also what the fallback copies, so it stands alone.
pub struct Request {
    pub kind: Kind,
    pub project: String,
    pub folder: PathBuf,
    pub prompt: Cleared,
    pub limits: Limits,
    /// An optional model for this run. The global setting takes precedence.
    pub model: Option<String>,
    /// Parts counted by a law draft or the first runs of a First map draft or Update map press.
    pub units: Option<u32>,
    /// Whether Update map submitted this run.
    pub update: bool,
    /// The key of the view that keeps the run's answer (a Map draft's id, a review's PR and head, a law's id, a micro-world's
    /// key and commit), kept on the run's record so the view finds the run's cost once the run is dismissed.
    pub subject: Option<String>,
}

/// The command the launcher starts for a run, with what it adds to and takes from plotkeeper's own environment.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HarnessCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub env_remove: Vec<String>,
    /// A command the launcher runs first, which must exit 0: whether the sandbox can start. When it fails, the run fails
    /// with [`SANDBOX_DOWN`] and the harness never starts. Empty: no check.
    #[serde(default)]
    pub check: Vec<String>,
    /// A folder the launcher makes before the harness, new and private (`0700`), and removes when the harness exits: the
    /// run's own temp folder.
    #[serde(default)]
    pub private_tmp: Option<PathBuf>,
}

/// What a run that found no working sandbox ends with.
pub const SANDBOX_DOWN: &str = "The sandbox could not start";

/// Whether Seatbelt can apply a profile here: it cannot inside another sandbox, such as a plotkeeper started from a
/// sandboxed shell. Claude Code keeps such a run going with every command refused and exits 0 (sandbox gate, #395). The
/// profile must deny something: inside another sandbox, an `(allow default)` profile still applies, and only one that
/// restricts fails, as Claude Code's does.
pub const SANDBOX_CHECK: [&str; 4] = [
    "/usr/bin/sandbox-exec",
    "-p",
    "(version 1)(allow default)(deny network-outbound)",
    "/usr/bin/true",
];

/// Whether Claude Code's Linux sandbox can start here for a run of `kind` (#704): bubblewrap and socat on `PATH`, where
/// Claude Code looks them up, and bubblewrap starting a sandbox in the shape Claude Code's sandbox runtime gives it, with
/// its own network namespace and a fresh `/proc`. A missing tool gets plotkeeper's message naming what to install; a
/// container or kernel that refuses gets bubblewrap's own words ("No permissions to create new namespace", "Can't mount
/// proc"). Without the check, Claude Code runs commands unsandboxed when either tool is missing. The shape and the texts
/// were measured in Docker (#704).
///
/// For a kind with a shell ([`Kind::file_tool`] false), the sandbox also makes the nested user, mount and PID namespaces
/// that Claude Code's `apply-seccomp` makes before every shell command: Ubuntu 26.04's AppArmor profile for bubblewrap
/// (`unpriv_bwrap`) lets bubblewrap start and refuses that step, so every command would fail (#1329). As Claude Code's
/// runtime does, a root caller keeps `CAP_SETFCAP`, without which a namespace that maps uid 0 cannot be made. A file-tool
/// kind runs no command, so `apply-seccomp` never runs for it, and its containment is Claude Code's permission layer
/// (#1287, "Containment model"): it keeps the plain start.
pub fn bwrap_check(kind: Kind) -> Vec<String> {
    let (unshare, inner) = if kind.file_tool() {
        ("", "true")
    } else {
        (
            "command -v unshare >/dev/null 2>&1 || { echo 'unshare is not installed: install util-linux' >&2; exit 1; }
caps=; [ \"$(id -u)\" = 0 ] && caps='--cap-add CAP_SETFCAP'
",
            "'unshare -r -m -p -f true 2>/dev/null || { echo \
\"bubblewrap starts, but a user namespace inside it is refused, and the Claude Code sandbox makes one for every \
command (Ubuntu 26.04 refuses it with the AppArmor profile unpriv_bwrap)\" >&2; exit 1; }'",
        )
    };
    // With `caps` unset, `$caps` expands to no word at all.
    let script = format!(
        "command -v bwrap >/dev/null 2>&1 || {{ echo 'bubblewrap (bwrap) is not installed: install bubblewrap' >&2; exit 1; }}
command -v socat >/dev/null 2>&1 || {{ echo 'socat is not installed: install socat' >&2; exit 1; }}
{unshare}exec bwrap --new-session --die-with-parent --unshare-net --ro-bind / / --dev /dev --unshare-pid --unshare-user \
--cap-drop ALL $caps --proc /proc -- /bin/sh -c {inner}"
    );
    vec!["/bin/sh".into(), "-c".into(), script]
}

/// The line every background run refuses with on native Windows (#936, "Refusals").
pub const RUNS_NEED_A_SANDBOX: &str = "Background runs need Claude Code's OS sandbox, which native Windows does not have. Inside WSL2 they can run as on Linux.";

/// Back a law's refusal on native Windows: its agent has a shell, which only the OS sandbox contains (#1297).
pub const BACK_A_LAW_NEEDS_A_SANDBOX: &str = "Back a law needs Claude Code's OS sandbox, which native Windows doesn't have yet. Run plotkeeper inside WSL2 to use it.";

/// The sandbox check of this platform: Seatbelt's on macOS, bubblewrap's on Linux, none on Windows, which has no OS
/// sandbox: there only a file-tool kind runs ([`Config::file_tool_runs`]), and a shell kind's command fails closed.
fn sandbox_check(kind: Kind) -> Vec<String> {
    #[cfg(target_os = "macos")]
    let check = SANDBOX_CHECK.map(String::from).into();
    #[cfg(target_os = "linux")]
    let check = bwrap_check(kind);
    #[cfg(windows)]
    let check = Vec::new();
    let _ = kind; // read on Linux only
    check
}

/// What Claude Code and Seatbelt print when the sandbox fails after the start: a run that shows one failed, whatever its
/// exit. Whole phrases, so a result that only names the setting does not match.
const SANDBOX_FAILURES: [&str; 2] = [
    "sandbox_apply: Operation not permitted",
    "Sandbox is required but",
];

/// What a harness builds its command from.
pub struct Plan<'a> {
    pub kind: Kind,
    pub project: &'a str,
    /// The working folder: the agent's current folder, and the only place it writes.
    pub folder: &'a Path,
    pub prompt: &'a str,
    /// The model selected for the command, or the harness's default when absent.
    pub model: Option<&'a str>,
    /// The project's `checks`, as `settings.json` holds them now.
    pub checks: &'a [String],
    /// plotkeeper's data folder, which a run may not read.
    pub data: &'a Path,
    /// The project's checkouts, which a run with a shell may not read either.
    pub checkouts: &'a [PathBuf],
}

/// The agent program a run starts: the runner's one seam. It only builds the command; the launcher runs it.
pub trait Harness: Send + Sync {
    /// The command for `plan`, or why there is none, such as a program that is not installed.
    fn command(&self, plan: &Plan) -> Result<HarnessCommand, String>;

    /// Whether its program is installed, so what starts by itself starts nothing that must fail.
    fn found(&self) -> bool {
        true
    }

    /// Whether a run of `kind` on `command` may start, and what it warns of while it runs anyway: refused on a version the
    /// sandbox gate failed, warned on one it has not passed on (`gate_versions.rs`).
    fn gate(&self, _kind: Kind, _command: &HarnessCommand) -> Result<Option<String>, String> {
        Ok(None)
    }
}

/// Claude Code, headless: `claude -p`, found as the login shell's `command -v` finds it.
pub struct Claude;

impl Harness for Claude {
    fn command(&self, plan: &Plan) -> Result<HarnessCommand, String> {
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
        let program = studio_understanding::find(shell.as_ref(), "claude")
            .ok_or("`claude` was not found, so the run cannot start")?;
        Ok(claude_command(&program, plan))
    }

    fn found(&self) -> bool {
        crate::map_scan::claude_found()
    }

    fn gate(&self, kind: Kind, command: &HarnessCommand) -> Result<Option<String>, String> {
        crate::gate_versions::check(&command.program, kind.shell())
    }
}

/// The `sandbox` block a run's `--settings` carries, as spec #378 gives it and the sandbox gate (#395) settled: Claude
/// Code's OS sandbox on and required, no way out of it, and no reading of plotkeeper's data folder (`data`, which holds
/// its token) or of a credential path ([`CREDENTIAL_PATHS`]). `autoAllowBashIfSandboxed` must stay `false`: with `true`,
/// commands outside the allow list ran. `allowLocalBinding` lets a project's tests serve on loopback, which plotkeeper's
/// own need; it also lets a run's tools reach any server on the Mac's loopback, a limit v1 accepts.
///
/// `denyWrite` names Claude Code's shared temp folder, [`shared_tmp`]: the tools' `TMPDIR` is the run's own folder
/// ([`private_tmp`]), but should Claude Code fall back to the shared one, their writes there are refused (#773).
///
/// On Linux the block also denies the whole home folder, and reads back from under it only the run's `folder` and
/// [`HOME_READ_BACK`] (#1312). There bubblewrap hides a denied file under a bind that another process's rename over the
/// path uncovers, such as Claude Code saving `~/.claude.json`, while a denied folder is a tmpfs that a rename inside it
/// leaves in place (#1306). The deny list's own entries stay, for macOS and for a path read back.
///
/// The project's `checkouts` are denied too: a run with a shell works in its clone, which lacks what was left out of it. Where
/// one of them holds `folder`, as a project in the home folder does, the same paths are read back as on Linux.
pub fn sandbox_settings(data: &Path, folder: &Path, checkouts: &[PathBuf]) -> serde_json::Value {
    let mut deny = vec![data.to_string_lossy().into_owned()];
    deny.extend(CREDENTIAL_PATHS.map(|path| format!("~/{path}")));
    let mut block = serde_json::json!({
        "enabled": true,
        "failIfUnavailable": true,
        "allowUnsandboxedCommands": false,
        "autoAllowBashIfSandboxed": false,
        "network": { "allowLocalBinding": true },
        "filesystem": {
            "denyRead": deny,
            "denyWrite": shared_tmp(),
        },
    });
    if cfg!(target_os = "linux") {
        // No home known: `/` denies every folder, so the run fails rather than reads the credentials.
        let home = std::env::home_dir().unwrap_or_else(|| "/".into());
        let filesystem = &mut block["filesystem"];
        if let Some(deny) = filesystem["denyRead"].as_array_mut() {
            deny.insert(1, home.to_string_lossy().into());
        }
    }
    let filesystem = &mut block["filesystem"];
    if let Some(deny) = filesystem["denyRead"].as_array_mut() {
        deny.extend(checkouts.iter().map(|each| each.to_string_lossy().into()));
    }
    if reads_back(folder, checkouts) {
        let mut back = vec![folder.to_string_lossy().into_owned()];
        back.extend(HOME_READ_BACK.map(|path| format!("~/{path}")));
        filesystem["allowRead"] = back.into();
    }
    block
}

/// The paths of the home folder that hold a login or a key, which neither a run nor a proof may read: first Claude Code's,
/// last Codex's and Antigravity's (#1780). One that is not there changes nothing.
pub const CREDENTIAL_PATHS: [&str; 12] = [
    ".claude",
    ".claude.json",
    ".ssh",
    ".aws",
    ".config/gh",
    ".npmrc",
    ".netrc",
    ".cargo/credentials.toml",
    ".gnupg",
    ".kube",
    ".codex",
    ".gemini",
];

/// Whether a sandbox that denies `checkouts` denies a folder above `folder` as well, and so must read `folder` back: on Linux
/// always, as it denies the home folder.
pub(crate) fn reads_back(folder: &Path, checkouts: &[PathBuf]) -> bool {
    cfg!(target_os = "linux") || checkouts.iter().any(|each| folder.starts_with(each))
}

/// What a check reads from the home folder on Linux, where the sandbox denies the rest of it (#1312): the toolchains
/// (rustup, cargo's binaries and caches, npm's cache, nvm, `~/.local/bin`) and git's own config. None of them holds a
/// credential the deny list names: cargo's `credentials.toml` and `config.toml` sit in `~/.cargo` itself, `.npmrc` in
/// the home folder. A folder, not a file, wherever one will do: a file read back is again a bind a rename uncovers,
/// though there it only uncovers the empty home beneath.
pub const HOME_READ_BACK: [&str; 9] = [
    ".rustup",
    ".cargo/bin",
    ".cargo/registry",
    ".cargo/git",
    ".npm",
    ".nvm",
    ".local/bin",
    ".gitconfig",
    ".config/git",
];

/// Claude Code's per-user temp folder, `/tmp/claude-<uid>`, which every session shares and keeps its scratchpad in, and
/// on macOS its `/private/tmp` form too, the path `/tmp` leads to. No run and no proof may write there.
#[cfg(unix)]
pub fn shared_tmp() -> Vec<PathBuf> {
    // SAFETY: getuid has no preconditions and cannot fail.
    let name = format!("claude-{}", unsafe { libc::getuid() });
    let mut shared = vec![Path::new("/tmp").join(&name)];
    if cfg!(target_os = "macos") {
        shared.push(Path::new("/private/tmp").join(&name));
    }
    shared
}

/// None on Windows: Claude Code has no sandbox there, and no run starts (#936).
#[cfg(windows)]
pub fn shared_tmp() -> Vec<PathBuf> {
    Vec::new()
}

/// The git commands a run's shell may use: reading, and staging inside its own clone. Never a commit, a push or `gh`.
const GIT: [&str; 4] = ["git status", "git diff", "git log", "git add"];

/// The folder inside a micro-world's working folder that the agent writes its page into, and the only place it may write: the
/// rest of the working folder is the project's files at the commit the page is built at, to read (#399).
pub const MICRO_WORLD_OUT: &str = ".micro-world";

/// What `--allowedTools` lists for a run: edits inside its working `folder` (a micro-world's only inside
/// [`MICRO_WORLD_OUT`] there, and none for a map text review or a first map, which only read), and for a kind with a
/// shell the read-only git commands and one entry per command of the project's `checks`, each bare and with arguments. An
/// entry of `checks` that has `git` or `gh` as any of its words is left out, so no list ever allows a push. This list is
/// not a security boundary: an allowed check runs code the agent wrote. The OS sandbox and trusted input are.
pub fn allowed_tools(kind: Kind, folder: &Path, checks: &[String]) -> Vec<String> {
    // The rule's own form for an absolute path: `//` and the path.
    let writes = match kind {
        Kind::MapReview | Kind::FirstMap | Kind::LawDraft => return Vec::new(),
        Kind::MicroWorld => folder.join(MICRO_WORLD_OUT),
        Kind::BackLaw => folder.to_path_buf(),
    };
    let mut allowed = vec![format!("Edit(/{}/**)", rule_path(&writes))];
    if kind.shell() {
        let checks = checks.iter().map(|check| check.trim()).filter(|check| {
            !check.is_empty()
                && !check
                    .split_whitespace()
                    .any(|word| word == "git" || word == "gh")
        });
        for command in GIT.into_iter().chain(checks) {
            allowed.push(format!("Bash({command})"));
            allowed.push(format!("Bash({command} *)"));
        }
    }
    allowed
}

/// `path` as a permission rule sees it. On Windows Claude Code matches paths in POSIX form, `C:\Users\a` as
/// `/c/Users/a` (its permissions docs, "On Windows, paths are normalized to POSIX form").
fn rule_path(path: &Path) -> String {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let mut rule = String::new();
        for part in path.components() {
            match part {
                Component::Prefix(prefix) => match prefix.kind() {
                    Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
                        rule.push('/');
                        rule.push(char::from(drive.to_ascii_lowercase()));
                    }
                    // A run's folder is under the home folder, on a drive. A share's rule matches nothing, so its
                    // edits are refused.
                    _ => rule.push_str(&prefix.as_os_str().to_string_lossy().replace('\\', "/")),
                },
                Component::RootDir => {}
                part => {
                    rule.push('/');
                    rule.push_str(&part.as_os_str().to_string_lossy());
                }
            }
        }
        rule
    }
    #[cfg(not(windows))]
    path.display().to_string()
}

/// How many cores a run's builds and tests get: a third, so a run leaves room for the sessions.
pub(crate) fn cores() -> usize {
    (thread::available_parallelism().map_or(1, std::num::NonZero::get) / 3).max(1)
}

/// The `claude` command for `plan`, built and never run here: no user settings, hooks, plugins, skills or MCP servers
/// (`--restricted --safe-mode --strict-mcp-config`), nothing asked and nothing allowed that the list does not name
/// (`dontAsk`), the kind's tools, the user's hooks off, the sandbox block, and the prompt as its last argument since
/// standard input is closed. Native Windows has no OS sandbox: a file-tool kind ([`Kind::file_tool`]) leaves the block
/// out, since Claude Code refuses to start with `failIfUnavailable` there, and a shell kind keeps it, so its run fails
/// closed.
/// It runs on the CLI's own login, as the writer does: the API key variables are removed, and `PLOTKEEPER_INTERNAL=1`
/// keeps the hook from recording it. The launcher first checks that the sandbox can start ([`SANDBOX_CHECK`] on macOS,
/// [`bwrap_check`] on Linux, none on Windows), and gives the run a private temp folder, [`private_tmp`], as
/// `CLAUDE_CODE_TMPDIR`: without it, the sandbox lets the tools write into `/tmp/claude-<uid>`, where every session keeps
/// its scratchpad.
pub fn claude_command(program: &Path, plan: &Plan) -> HarnessCommand {
    let mut args: Vec<String> = [
        "--restricted",
        "--safe-mode",
        "--strict-mcp-config",
        "--permission-mode",
        "dontAsk",
        "--permission-prompts",
        "none",
    ]
    .map(String::from)
    .into();
    if let Some(model) = plan.model {
        args.extend(["--model".into(), model.into()]);
    }
    args.extend(["--tools".into(), plan.kind.tools().join(",")]);
    // `--allowedTools` takes several values, so an option must follow it. An empty list is no flag at all.
    let allowed = allowed_tools(plan.kind, plan.folder, plan.checks);
    if !allowed.is_empty() {
        args.push("--allowedTools".into());
        args.extend(allowed);
    }
    let mut settings = serde_json::json!({ "disableAllHooks": true });
    if !(cfg!(windows) && plan.kind.file_tool()) {
        settings["sandbox"] = sandbox_settings(plan.data, plan.folder, plan.checkouts);
    }
    args.extend(["--settings".into(), settings.to_string()]);
    args.extend(["--output-format".into(), "json".into()]);
    // Only plotkeeper writes beside work/. Nothing in the repository can supply this option.
    let facts = plan
        .folder
        .parent()
        .map(|dir| dir.join(GROUP_FACTS))
        .filter(|file| {
            matches!(plan.kind, Kind::FirstMap | Kind::LawDraft)
                && file.metadata().is_ok_and(|m| m.len() > 0)
        });
    if let Some(file) = &facts {
        args.extend([
            "--append-system-prompt-file".into(),
            file.to_string_lossy().into_owned(),
            "--exclude-dynamic-system-prompt-sections".into(),
        ]);
    }
    // NUL bytes, which no argument can hold, are dropped.
    args.extend(["-p".into(), plan.prompt.replace('\0', "")]);
    let tmp = private_tmp(plan.folder);
    let mut env = BTreeMap::from([
        ("PLOTKEEPER_INTERNAL".to_string(), "1".to_string()),
        (
            "CLAUDE_CODE_TMPDIR".to_string(),
            tmp.to_string_lossy().into_owned(),
        ),
    ]);
    // Not Back a law's: its clone has its own `.git`, found first, and the project's checks it runs may use bare repositories.
    if plan.kind != Kind::BackLaw {
        env.extend(crate::run_copy::GIT_ENV.map(|(name, value)| (name.into(), value.into())));
    }
    if facts.is_some() {
        // Keep Claude Code's built-in paragraph before the facts stable across processes (#1243).
        env.insert(
            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC".into(),
            "1".into(),
        );
    }
    // Cheaper to write than the default 1-hour cache, but it lapses when two requests are over 5 minutes apart: these kinds
    // only read and their recorded runs end sooner than that (#1197).
    if matches!(plan.kind, Kind::MapReview | Kind::FirstMap | Kind::LawDraft) {
        env.insert("FORCE_PROMPT_CACHING_5M".into(), "1".into());
    }
    HarnessCommand {
        program: program.into(),
        args,
        env,
        env_remove: [
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "CLAUDE_CODE_PLUGIN_DIRS",
        ]
        .map(String::from)
        .into(),
        check: sandbox_check(plan.kind),
        private_tmp: Some(tmp),
    }
}

/// The run's own temp folder, `/tmp/pk-<16 hex>` named from its working `folder` (on Windows `%TEMP%\pk-<16 hex>`).
/// Claude Code gives the sandboxed tools `<CLAUDE_CODE_TMPDIR>/claude-<uid>` as their `TMPDIR` only while that path is at
/// most 44 bytes, and otherwise falls back to the shared `/tmp/claude-<uid>` (2.1.325; research
/// `sandbox-loopback-preflight-temp.md`), so the name is of fixed length, 42 bytes with the longest uid, and long enough
/// (64 bits) that two runs never share it.
pub fn private_tmp(folder: &Path) -> PathBuf {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    folder.hash(&mut hasher);
    let name = format!("pk-{:016x}", hasher.finish());
    if cfg!(windows) {
        std::env::temp_dir().join(name)
    } else {
        Path::new("/tmp").join(name)
    }
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum End {
    /// It exited 0 and no tool call was denied.
    Done,
    /// It exited 0, and tool calls were denied on the way: never a clean success.
    Denied,
    Failed,
    /// The launcher stopped it at its time limit.
    TimedOut,
    /// Its process went away with no final status.
    Died,
    /// The project's `setup` command failed, so the agent never started.
    SetupFailed,
    /// The harness is not logged in. Pauses the queues.
    NotLoggedIn,
    /// The harness hit a quota or a rate limit. Pauses the queues.
    RateLimited,
    /// Cancel stopped it, or dropped it before it started. Only ever told to the modules that listen ([`Runner::on_end`]):
    /// a cancelled run is removed, so no outcome or record holds it.
    #[serde(skip)]
    Cancelled,
}

impl End {
    /// The pause this end puts on every queue; none for an end that pauses nothing.
    fn pause(self) -> Option<Pause> {
        match self {
            End::NotLoggedIn => Some(Pause::NotLoggedIn),
            End::RateLimited => Some(Pause::RateLimited),
            _ => None,
        }
    }
}

/// Why every queue waits until Daniel resumes them, as `paused.json` keeps it across a start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Pause {
    NotLoggedIn,
    RateLimited,
    /// A reason another build wrote: still a pause.
    #[serde(other)]
    Other,
}

impl Pause {
    /// The words of the one indicator.
    fn line(self) -> &'static str {
        match self {
            Pause::NotLoggedIn => {
                "Claude is not logged in: run `claude` in a terminal and log in with /login"
            }
            Pause::RateLimited => "Claude hit its usage or rate limit",
            Pause::Other => "A run failed on the login or a limit",
        }
    }
}

/// What a run gave back.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub end: End,
    /// The agent's last words, or what a failure printed.
    pub result: String,
    /// The tool calls it was denied, as `Tool: what it asked for`.
    pub denials: Vec<String>,
    /// In US dollars, as the harness reports it.
    pub cost: Option<f64>,
    /// The model that cost the most in the result's `modelUsage`; none when it gave none.
    pub model: Option<String>,
    /// The harness's exit code; none when it was stopped, died or never started.
    pub exit: Option<i32>,
}

impl Outcome {
    /// An end with no harness result behind it: `result` says why.
    fn bare(end: End, result: String) -> Outcome {
        Outcome {
            end,
            result,
            denials: Vec::new(),
            cost: None,
            model: None,
            exit: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    Queued,
    Running,
    Ended,
}

/// A run as the map shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunView {
    pub id: String,
    pub kind: Kind,
    pub state: RunState,
    /// Queued behind the login or limit pause, as opposed to waiting for the project slot.
    pub held: bool,
    /// When it was asked for, started or ended, by its state; Unix milliseconds.
    pub at: u64,
    /// How an ended run ended, and one line on it.
    pub outcome: Option<End>,
    pub line: Option<String>,
    /// What the run warns of in every state, such as a Claude Code the sandbox gate has not passed on (`gate_versions.rs`).
    pub warning: Option<String>,
    pub denials: Vec<String>,
    /// The fallback: the run's prompt, for Daniel to paste into his own agent, on every end but a clean one.
    pub prompt: Option<String>,
    /// What the secret check took out of its prompt and its files.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<Removed>,
    /// An ended run's recorded cost in the plan's unit (`run_cost.rs`); none while it runs, and when it reported none.
    pub cost: Option<Figure>,
}

/// A project's runs, in the order they were asked for, and the one line that says why every queue is paused.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Runs {
    pub paused: Option<String>,
    /// Resume covers every project.
    pub queued: usize,
    pub runs: Vec<RunView>,
    /// What every run of the last 7 days cost, all projects, dismissed runs included; none when that is nothing.
    pub total: Option<Figure>,
}

/// Why a run did not start, and the prompt to copy instead.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Refusal {
    pub line: String,
    pub prompt: String,
}

/// One line of the record of runs, `background-runs.jsonl`. `units`, `model` and `subject` are from #1060: a line from before
/// has none, and a field a run has none of is left out.
#[derive(Debug, Serialize, Deserialize)]
struct Line {
    /// Unix seconds.
    at: u64,
    id: String,
    kind: Kind,
    project: String,
    /// How the run ended, or `cancelled`.
    outcome: serde_json::Value,
    #[serde(default)]
    denials: Vec<String>,
    #[serde(default)]
    cost: Option<f64>,
    #[serde(default)]
    duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    update: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fallback: Option<bool>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    fingerprint: Option<RunFingerprint>,
}

fn recorded_runs(data: &Path) -> Vec<Line> {
    fs::read_to_string(data.join(RECORDS))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Older review files didn't keep their heads in review order. The run's subject
/// identifies the head, even after the PR was rebased or its commits were pruned. `reviewed` says whether a head has a
/// verdict: a run that failed gave none.
pub(crate) fn last_reviewed_head(
    data: &Path,
    project: &str,
    pr: u64,
    reviewed: impl Fn(&str) -> bool,
) -> Option<String> {
    let prefix = format!("{pr}@");
    recorded_runs(data)
        .into_iter()
        .rev()
        .filter(|line| line.kind == Kind::MapReview && line.project == project)
        .filter_map(|line| Some(line.subject?.strip_prefix(&prefix)?.to_string()))
        .find(|head| reviewed(head))
}

/// The record of runs and the plan, read once ([`Runner::costs`]), for the cost figures the views carry (spec #1056): an
/// estimate before a run, what a view's runs cost, and the 7-day total.
pub struct Costs {
    lines: Vec<Line>,
    pub(crate) plan: PlanKind,
    /// `backgroundRuns.model`; none: the harness's own default.
    model: Option<String>,
    now_ms: u64,
}

pub(crate) struct FirstMapHistory {
    records: Vec<run_cost::Record>,
    /// The median pace of the last five Ready builds: a build's wall time over its parts plus 2.5, since its start counts
    /// as 2.5 parts. A reader adds the 2.5 to its own parts too (`buildRange` in `ui/map-model.ts`).
    pub ms_per_part: Option<u64>,
    plan: PlanKind,
    model: Option<String>,
}

impl FirstMapHistory {
    /// What a First map build or Retry of `parts` parts is estimated to cost; `reviewer` when only its reviewer runs again.
    pub(crate) fn estimate(&self, parts: u32, reviewer: bool) -> Figure {
        run_cost::retry(
            &self.records,
            parts,
            reviewer,
            self.plan,
            self.model.as_deref(),
        )
        .into()
    }
}

impl Costs {
    fn records(&self) -> Vec<run_cost::Record> {
        let record = |line: &Line| run_cost::Record {
            kind: line.kind,
            units: line.units,
            update: line.update,
            fallback: line.fallback,
            subject: line.subject.clone(),
            cost: line.cost,
            at_ms: line.at.saturating_mul(1000),
            model: line.model.clone(),
        };
        self.lines.iter().map(record).collect()
    }

    /// Use the same Ready builds for the scan, countdown and Retry: finished builds
    /// with no cancelled run and no failed writer. Wall time spans the batch because
    /// writers run in parallel.
    pub(crate) fn first_map(&self, unfinished: impl Fn(&str, &str) -> bool) -> FirstMapHistory {
        #[derive(Default)]
        struct Build {
            start: Option<u64>,
            end: u64,
            parts: u64,
            cancelled: bool,
            failed: bool,
        }
        let mut builds = BTreeMap::new();
        for line in &self.lines {
            let Some(id) = line.subject.as_deref() else {
                continue;
            };
            if line.kind != Kind::FirstMap || line.update {
                continue;
            }
            let build: &mut Build = builds.entry((line.project.as_str(), id)).or_default();
            let end = line.at.saturating_mul(1000);
            let start = end.saturating_sub(line.duration_ms);
            build.start = Some(build.start.map_or(start, |old| old.min(start)));
            build.end = build.end.max(end);
            build.cancelled |= line.outcome == "cancelled";
            if let Some(parts) = line.units {
                build.parts += u64::from(parts);
                // The log has no group ids, so a retry looks like another group's
                // reviewer: a build whose writer failed is left out, even if retried.
                build.failed |= !matches!(line.outcome.as_str(), Some("done" | "denied"));
            }
        }
        builds.retain(|&(project, id), b| {
            !b.cancelled && b.parts > 0 && !b.failed && !unfinished(project, id)
        });
        let mut records = self.records();
        for (line, record) in self.lines.iter().zip(&mut records) {
            if line.kind == Kind::FirstMap && !line.update {
                // Keep the model for default-model inference even for excluded runs.
                record.subject = line
                    .subject
                    .as_deref()
                    .filter(|id| builds.contains_key(&(line.project.as_str(), *id)))
                    .map(|id| format!("{}\0{id}", line.project));
            }
        }
        let mut latest: Vec<_> = builds.into_values().collect();
        latest.sort_unstable_by_key(|b| std::cmp::Reverse(b.end));
        let mut times: Vec<_> = latest
            .into_iter()
            .filter_map(|b| {
                let elapsed = b.end - b.start?;
                // Both doubled, to keep the 2.5 whole.
                (elapsed > 0).then_some(elapsed.saturating_mul(2).div_ceil(2 * b.parts + 5))
            })
            .take(5)
            .collect();
        times.sort_unstable();
        let ms_per_part = (!times.is_empty())
            .then(|| u64::midpoint(times[times.len() / 2], times[(times.len() - 1) / 2]));
        FirstMapHistory {
            records,
            ms_per_part,
            plan: self.plan,
            model: self.model.clone(),
        }
    }

    /// What `units` of `kind` are estimated to cost: parts for First map and Law draft, runs for other kinds.
    pub fn estimate(&self, kind: Kind, units: u32) -> Figure {
        run_cost::estimate(
            &self.records(),
            kind,
            units,
            self.plan,
            self.model.as_deref(),
        )
        .into()
    }

    /// What Update map is estimated to cost for `parts` parts, from its own recorded presses; none when there is none. `reviewer`
    /// when only a writer group's reviewer runs again.
    pub fn update_estimate(&self, parts: u32, reviewer: bool) -> Option<Figure> {
        run_cost::update_estimate(
            &self.records(),
            parts,
            reviewer,
            self.plan,
            self.model.as_deref(),
        )
        .map(Figure::from)
    }

    /// `cost` in the plan's unit; none when it is none.
    pub fn actual(&self, cost: Option<f64>) -> Option<Figure> {
        run_cost::actual(self.plan, cost).map(Figure::from)
    }

    /// What `project`'s runs of `kind` for `subject` cost together, dismissed or not; none when none recorded a cost.
    pub fn spent(&self, kind: Kind, project: &str, subject: &str) -> Option<Figure> {
        let costs = self
            .lines
            .iter()
            .filter(|line| line.kind == kind && line.project == project)
            .filter(|line| line.subject.as_deref() == Some(subject))
            .filter_map(|line| line.cost);
        self.actual(costs.reduce(|a, b| a + b))
    }

    pub(crate) fn recorded(&self, id: &str) -> bool {
        self.lines.iter().any(|line| line.id == id)
    }

    /// What run `id` cost, by its record; none when it recorded none.
    pub fn of_run(&self, id: &str) -> Option<Figure> {
        self.actual(self.lines.iter().find(|line| line.id == id)?.cost)
    }

    /// What every run of the last 7 days cost, all projects, dismissed runs included; none when that is nothing.
    pub fn total(&self) -> Option<Figure> {
        run_cost::total(&self.records(), self.now_ms, self.plan).map(Figure::from)
    }
}

/// Where the runner keeps its things and what it starts.
pub struct Config {
    /// plotkeeper's data folder: a run may not read it, and the record of runs is kept in it.
    pub data: PathBuf,
    /// The runs folder, outside the data folder.
    pub runs: PathBuf,
    /// `settings.json`, read anew for each run.
    pub settings: PathBuf,
    /// The launcher's executable, `plotkeeper-run`.
    pub launcher: PathBuf,
    /// Whether this machine supports Claude Code's OS sandbox for background runs: every kind runs.
    pub runs_supported: bool,
    /// The gate's switch (#1287, ticket 7a): without the OS sandbox, the file-tool kinds ([`Kind::file_tool`]) run
    /// anyway. Off for users until the gate's Windows probes pass.
    pub file_tool_runs: bool,
    pub harness: Arc<dyn Harness>,
}

impl Config {
    /// The runner of the plotkeeper whose event log is `log`: the data folder is the log's, the launcher sits beside this
    /// executable, and the harness is Claude Code.
    pub fn beside(log: &Path) -> Config {
        let data = log.parent().unwrap_or(Path::new("")).to_path_buf();
        let exe = std::env::current_exe().and_then(|exe| exe.canonicalize());
        let beside = exe.ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
        Config {
            runs: std::env::home_dir().map_or_else(
                || data.join("../plotkeeper-runs"),
                |h| studio_hook::runs_dir(&h),
            ),
            settings: data.join("settings.json"),
            launcher: beside
                .unwrap_or_default()
                .join(format!("plotkeeper-run{}", std::env::consts::EXE_SUFFIX)),
            runs_supported: cfg!(any(target_os = "macos", target_os = "linux")),
            // Native Windows has no OS sandbox, so only the file-tool kinds run there (#1297).
            file_tool_runs: cfg!(windows),
            harness: Arc::new(Claude),
            data,
        }
    }
}

/// A run as its folder's `run.json` keeps it: what plotkeeper needs to list it after a restart, and what the launcher
/// needs to run it. A reader ignores a field it does not know.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stored {
    id: String,
    kind: Kind,
    project: String,
    /// The working folder.
    folder: PathBuf,
    prompt: String,
    /// Whether the prompt and the folder were made through the secret check; false for a run from before it.
    #[serde(default)]
    checked: bool,
    /// What the check took out of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    removed: Vec<Removed>,
    created_ms: u64,
    timeout_secs: u64,
    /// The project's `setup` command, which the launcher runs in the working folder before the harness.
    #[serde(default)]
    setup: Option<String>,
    command: HarnessCommand,
    /// The batch the run is part of, named by its first run's id ([`Runner::submit_batch`]); none for a run on its own.
    #[serde(default)]
    batch: Option<String>,
    /// What the run warns of, read when it was submitted ([`Harness::warning`]); a run from before #774 has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    warning: Option<String>,
    /// The request's units and subject, for its record; a run from before #1060 has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    update: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    subject: Option<String>,
}

/// Why a run queued by a build from before the secret check is dropped at a start.
const ASKED_BEFORE_UPDATE: &str = "Not started: asked for before the update. Press again.";

impl Stored {
    /// Why this queued run, read back at a start, may not start: its folder and prompt did not pass the check, or its prompt,
    /// plain text again once stored, does not pass it now.
    fn unchecked(&self) -> Option<String> {
        match Cleared::check(&self.prompt) {
            Ok(prompt) if self.checked && prompt.removed().is_empty() => None,
            Err(failed) if self.checked => Some(failed.to_string()),
            _ => Some(ASKED_BEFORE_UPDATE.into()),
        }
    }

    fn needs_fingerprint(&self) -> bool {
        matches!(self.kind, Kind::FirstMap | Kind::LawDraft) && !self.update
    }
}

/// What the launcher reads of `run.json`: only what it runs, so a run of a kind this build does not know still keeps its
/// limit and writes its status.
#[derive(Debug, Deserialize)]
struct Launched {
    folder: PathBuf,
    timeout_secs: u64,
    #[serde(default)]
    setup: Option<String>,
    command: HarnessCommand,
}

/// Who runs a started run: the launcher's process id and when that process started, which together name one process even
/// once the id is reused. `pid` is none between the moment a start is written down and the moment the launcher runs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Launch {
    #[serde(default)]
    pid: Option<u32>,
    #[serde(default)]
    start: Option<String>,
    #[serde(default)]
    at_ms: u64,
}

/// The harness's process group, written down by the launcher as soon as the harness starts: its leader's id, which is the
/// group's id, and when that leader started, as [`started`] reads it. It names the group to kill when the launcher
/// dies before it can.
#[cfg(unix)]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Group {
    pid: u32,
    #[serde(default)]
    start: Option<String>,
}

/// The launcher's last word on a run, written whole.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Status {
    /// The harness's exit code.
    #[serde(default)]
    exit: Option<i32>,
    #[serde(default)]
    timed_out: bool,
    /// The setup command's exit code, when it failed.
    #[serde(default)]
    setup_exit: Option<i32>,
    /// Why the harness never started.
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    started_ms: u64,
    #[serde(default)]
    ended_ms: u64,
}

fn read_json<T: serde::de::DeserializeOwned>(file: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// Writes `value` as `file` whole, by the workbench's atomic write.
fn write_json(file: &Path, value: &impl Serialize) -> io::Result<()> {
    studio_workbench::write_atomic(file, &serde_json::to_vec(value)?)
}

/// Whether nobody holds the lock of the run in `dir`: its launcher is gone, or never started.
fn lock_free(dir: &Path) -> bool {
    take_free(dir).is_some()
}

/// The lock of the run in `dir` when nobody holds it, held until it is dropped (none when the folder has no lock); `None`
/// while a launcher holds it.
fn take_free(dir: &Path) -> Option<Option<File>> {
    let Ok(lock) = File::open(dir.join(LOCK)) else {
        return Some(None);
    };
    match lock.try_lock() {
        Err(TryLockError::WouldBlock) => None,
        _ => Some(Some(lock)),
    }
}

/// Whether the lock of the run in `dir` is free within `grace`.
fn free_within(dir: &Path, grace: Duration) -> bool {
    let end = Instant::now() + grace;
    loop {
        if lock_free(dir) {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Waits until the lock of the run in `dir` is free.
fn wait_free(dir: &Path) {
    if let Ok(lock) = File::open(dir.join(LOCK)) {
        while lock
            .lock()
            .is_err_and(|e| e.kind() == io::ErrorKind::Interrupted)
        {}
    }
}

/// Asks the launcher `pid`, which the run's lock and its start time just named, to end: a `SIGTERM` to the process group
/// it leads, on which it kills its child's group, which is not its own, and ends.
#[cfg(unix)]
fn ask_to_stop(pid: u32) -> io::Result<()> {
    let group = i32::try_from(pid).map_err(io::Error::other)?;
    // SAFETY: signals to the process group the launcher leads, which the lock and the start time just named.
    match unsafe { libc::killpg(group, libc::SIGTERM) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Asks the launcher `pid`, which the run's lock and its start time just named, to end, by its [`stop_event`]: it then
/// kills its child's Job Object, waits for it to empty, writes its status and ends.
#[cfg(windows)]
fn ask_to_stop(pid: u32) -> io::Result<()> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    let name = stop_event(pid);
    // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the call; a non-null handle is the caller's to own.
    let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
    if event.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the handle came from the successful call above and has no other owner.
    let event = unsafe { OwnedHandle::from_raw_handle(event) };
    // SAFETY: the handle is open, with the access `SetEvent` needs.
    match unsafe { SetEvent(event.as_raw_handle()) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// Kills the launcher `pid` that did not end within the grace, with its group, and waits for its lock; a launcher killed
/// so never killed its harness's group, which goes too.
#[cfg(unix)]
fn force_stop(pid: u32, dir: &Path) {
    if let Ok(group) = i32::try_from(pid) {
        // SAFETY: as in [`ask_to_stop`]; the lock still held says the launcher is there to be signalled again.
        unsafe { libc::killpg(group, libc::SIGKILL) };
    }
    wait_free(dir);
    kill_harness(dir);
}

/// Kills the launcher `pid` that did not end within the grace, and waits for its lock: Windows then kills its harness's
/// Job Object, which dies with it.
#[cfg(windows)]
fn force_stop(pid: u32, dir: &Path) {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    // SAFETY: the call takes plain values and gives the caller ownership of a non-null handle.
    let process = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
    if !process.is_null() {
        // SAFETY: the handle came from the successful open above and has no other owner.
        let process = unsafe { OwnedHandle::from_raw_handle(process) };
        // SAFETY: the handle is open with terminate access; the lock still held says it is the launcher.
        unsafe { TerminateProcess(process.as_raw_handle(), 1) };
    }
    wait_free(dir);
}

/// Starts the launcher out of plotkeeper's console and its Job Object where that allows it, so it outlives plotkeeper, and
/// waits until it holds the run's lock or has exited. Windows lets a lock go when the process that took it closes its
/// handle, so plotkeeper cannot hand one over as Unix does: the launcher takes its own ([`hold_lock`]).
#[cfg(windows)]
fn spawn_detached(launcher: &mut Command, dir: &Path) -> io::Result<Child> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::{
        Foundation::ERROR_ACCESS_DENIED,
        System::Threading::{
            CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW,
        },
    };
    // A console of its own with no window, so closing plotkeeper's console or its Ctrl+C does not reach it.
    let detached = CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW;
    let mut child = match launcher
        .creation_flags(detached | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
    {
        // plotkeeper runs in a Job Object that allows no breakaway: the launcher stays in it.
        Err(e) if e.raw_os_error() == i32::try_from(ERROR_ACCESS_DENIED).ok() => {
            launcher.creation_flags(detached).spawn()?
        }
        started => started?,
    };
    let end = Instant::now() + Duration::from_secs(30);
    while lock_free(dir) && child.try_wait()?.is_none() {
        if Instant::now() >= end {
            child.kill().ok();
            child.wait().ok();
            return Err(io::Error::other("it never took the run's lock"));
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(child)
}

/// When process `pid` started, to the second, in the words `ps -o lstart=` has for it, which the `launch.json` of an earlier
/// build's run holds; none when there is no such process, or it is another user's. Read with no program run: Codex's sandbox
/// refuses `ps` (#1458).
#[cfg(target_os = "macos")]
fn process_start(pid: u32) -> Option<String> {
    let at = libc::time_t::try_from(bsd_info(pid)?.pbi_start_tvsec).ok()?;
    // SAFETY: an all-zero `tm` is a valid value of it: integers and a null zone name.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both point to values that outlive the call.
    if unsafe { libc::localtime_r(&raw const at, &raw mut tm) }.is_null() {
        return None;
    }
    let name =
        |names: &'static str, at: libc::c_int| names.split(' ').nth(usize::try_from(at).ok()?);
    Some(format!(
        "{} {} {:>2} {:02}:{:02}:{:02} {}",
        name("Sun Mon Tue Wed Thu Fri Sat", tm.tm_wday)?,
        name("Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec", tm.tm_mon)?,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
        tm.tm_year + 1900
    ))
}

/// When process `pid` started, as `ps` prints it, to the second; none when there is no such process.
#[cfg(all(unix, not(target_os = "macos")))]
fn process_start(pid: u32) -> Option<String> {
    let out = Command::new("ps")
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    let start = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !start.is_empty()).then_some(start)
}

/// When process `pid` started, in 100 ns ticks since 1601 as `GetProcessTimes` gives it; none when there is no such process
/// or it has exited.
#[cfg(windows)]
fn process_start(pid: u32) -> Option<String> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::{FILETIME, WAIT_OBJECT_0},
        System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            WaitForSingleObject,
        },
    };
    // SAFETY: the call takes plain values and gives the caller ownership of a non-null handle.
    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return None;
    }
    // SAFETY: this handle came from the successful open above and has no other owner.
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    // SAFETY: the handle stays open and has SYNCHRONIZE access. An exited process is signalled.
    if unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) } == WAIT_OBJECT_0 {
        return None;
    }
    let [mut start, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the handle has query access and each output points to a separate FILETIME.
    let read = unsafe {
        GetProcessTimes(
            handle.as_raw_handle(),
            &mut start,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    (read != 0).then(|| {
        (u64::from(start.dwHighDateTime) << 32 | u64::from(start.dwLowDateTime)).to_string()
    })
}

/// When process `pid` started, read in this process with no program run, so the launcher writes its harness down at
/// once ([`Group`]): seconds and microseconds on macOS, clock ticks since boot on Linux. None when there is no such
/// process.
#[cfg(target_os = "macos")]
fn started(pid: u32) -> Option<String> {
    let info = bsd_info(pid)?;
    Some(format!(
        "{}.{:06}",
        info.pbi_start_tvsec, info.pbi_start_tvusec
    ))
}

/// What macOS tells of process `pid`; none when there is no such process, or it is another user's.
#[cfg(target_os = "macos")]
fn bsd_info(pid: u32) -> Option<libc::proc_bsdinfo> {
    let pid = libc::c_int::try_from(pid).ok()?;
    let size = libc::c_int::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: an all-zero `proc_bsdinfo` is a valid value of it: plain integers and byte arrays.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    // SAFETY: `info` is a `proc_bsdinfo` of `size` bytes that `proc_pidinfo` writes into and that outlives the call.
    let read =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    (read == size).then_some(info)
}

#[cfg(target_os = "linux")]
fn started(pid: u32) -> Option<String> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name, in parentheses, may hold spaces and parentheses: the fields are read after its last `)`. The start time is
    // field 22, the 20th after the name.
    let fields = stat.rsplit_once(')')?.1;
    fields.split_whitespace().nth(19).map(str::to_string)
}

// The launcher. On Unix it signals process groups; on Windows its harness runs in a Job Object that dies with it (#1293).

/// The launcher, `plotkeeper-run <run's folder>`: runs the project's setup command, then the harness, in the working
/// folder, with standard input closed and the output kept in the run's folder, and writes `status.json` when the harness
/// exits or the time limit passes. On Unix plotkeeper starts it in a process group of its own with the run's lock as its
/// standard input, already held; the launcher gives that to no child, so the lock is free exactly when the launcher is
/// gone. Its last act is to kill that group, itself included, so nothing a run started outlives it: not at the limit, and
/// not a stray child of a run that finished. On Windows a lock is the process's that took it, so the launcher takes it
/// itself (`hold_lock`), and its harness's Job Object is emptied before the status is written and killed by Windows if
/// the launcher dies first.
pub fn launch(dir: &Path) -> Result<(), String> {
    listen_for_stop();
    #[cfg(windows)]
    let _lock = hold_lock(dir)?;
    let stored: Launched = read_json(&dir.join(RUN)).ok_or("the folder holds no run")?;
    let started_ms = millis();
    let deadline = Instant::now() + Duration::from_secs(stored.timeout_secs);
    let tmp = stored.command.private_tmp.as_deref();
    // Only a folder this launcher made is removed: never one that was there before, which fails the run.
    let mut made = None;
    let status = match run_check(&stored, deadline)
        .and_then(|()| run_setup(dir, &stored, deadline))
        .and_then(|()| make_private(tmp).map(|()| made = tmp))
        .and_then(|()| run_harness(dir, &stored, deadline))
    {
        Ok(exit) => Status {
            exit,
            ..Status::default()
        },
        Err(status) => status,
    };
    if let Some(tmp) = made {
        // Best effort: a file already gone is fine.
        fs::remove_dir_all(tmp).ok();
    }
    let status = Status {
        started_ms,
        ended_ms: millis(),
        ..status
    };
    let written = write_json(&dir.join(STATUS), &status);
    // The status is written, or cannot be: either way the group goes now, this launcher with it.
    #[cfg(unix)]
    kill_own_group();
    written.map_err(|e| format!("write the status: {e}"))
}

/// Takes the run's lock for this launcher's life, waiting out a moment's hold by plotkeeper's own look at it. A run
/// already recorded, found dead in the moment before this launcher took its lock, is not run.
#[cfg(windows)]
fn hold_lock(dir: &Path) -> Result<File, String> {
    let lock = OpenOptions::new()
        .write(true)
        .open(dir.join(LOCK))
        .map_err(|e| format!("the run's lock: {e}"))?;
    lock.lock().map_err(|e| format!("the run's lock: {e}"))?;
    if dir.join(RECORDED).exists() {
        return Err("the run was recorded as dead before its launcher took its lock".into());
    }
    Ok(lock)
}

fn output(dir: &Path, name: &str) -> Result<File, Status> {
    File::create(dir.join(name)).map_err(|e| Status {
        error: Some(format!("{name}: {e}")),
        ..Status::default()
    })
}

/// Runs `command` until `deadline`, through the one process runner, telling `spawned` its process id once it starts: its
/// exit code, none when a signal ended it. The run's time limit passing, or a Stop ([`stopped`]), ends it as timed out,
/// with nothing it started left running.
fn run_step(
    command: &mut Command,
    deadline: Instant,
    spawned: &dyn Fn(u32),
) -> Result<Option<i32>, RunOutcome> {
    let left = deadline.saturating_duration_since(Instant::now());
    match studio_workbench::run::run_logged_telling(command, left, &stopped, spawned) {
        Ok(status) => Ok(status.code()),
        Err(RunError::TimedOut(_)) => Err(RunOutcome::TimedOut),
        Err(RunError::Start(e)) => Err(RunOutcome::NotStarted(e.to_string())),
        // A logged run gives any exit as its status.
        Err(error @ RunError::Failed(_)) => Err(RunOutcome::NotStarted(error.to_string())),
    }
}

/// Why [`run_step`] gave no exit code.
enum RunOutcome {
    TimedOut,
    NotStarted(String),
}

fn timed_out() -> Status {
    Status {
        timed_out: true,
        ..Status::default()
    }
}

/// Runs the command's sandbox check within the run's time limit: a failure is [`SANDBOX_DOWN`], with what the check
/// printed, or its exit code when it printed nothing.
fn run_check(stored: &Launched, deadline: Instant) -> Result<(), Status> {
    let Some((program, args)) = stored.command.check.split_first() else {
        return Ok(());
    };
    let down = |why: String| Status {
        error: Some(format!("{SANDBOX_DOWN}: {why}")),
        ..Status::default()
    };
    let mut check = Command::new(program);
    check.args(args);
    let left = deadline.saturating_duration_since(Instant::now());
    let output = match studio_workbench::run::run_until_unless(&mut check, None, left, &stopped) {
        Ok(_) => return Ok(()),
        Err(RunError::TimedOut(_)) => return Err(timed_out()),
        Err(RunError::Start(e)) => return Err(down(e.to_string())),
        Err(RunError::Failed(output)) => output,
    };
    Err(down(match String::from_utf8_lossy(&output.stderr).trim() {
        "" => output
            .status
            .code()
            .map_or("the check was stopped by a signal".into(), |code| {
                format!("the check exited {code}")
            }),
        said => said.to_string(),
    }))
}

/// Makes the run's private temp folder, which must be new: a folder already there is never shared with a run. On Windows
/// it sits in the user's own temp folder and takes its access from there.
fn make_private(tmp: Option<&Path>) -> Result<(), Status> {
    let Some(tmp) = tmp else {
        return Ok(());
    };
    #[cfg(unix)]
    let created = {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(tmp)
    };
    #[cfg(windows)]
    let created = fs::create_dir(tmp);
    created.map_err(|e| Status {
        error: Some(format!("the run's temp folder {}: {e}", tmp.display())),
        ..Status::default()
    })
}

/// Runs the project's setup command, outside any sandbox and with the network, before the agent starts: by `/bin/sh` on
/// Unix, and by `cmd.exe` on Windows. The project's `.npmrc` files, which the run's copy lacks, are there while it runs and
/// only then ([`crate::run_copy::place_npmrc`]).
fn run_setup(dir: &Path, stored: &Launched, deadline: Instant) -> Result<(), Status> {
    let Some(setup) = &stored.setup else {
        return Ok(());
    };
    let log = output(dir, SETUP_LOG)?;
    #[cfg(unix)]
    let mut command = Command::new("/bin/sh");
    #[cfg(unix)]
    command.args(["-c", setup]);
    #[cfg(windows)]
    let mut command = setup_shell(setup);
    command
        .current_dir(&stored.folder)
        .envs(&stored.command.env)
        .stderr(log.try_clone().map_err(|e| Status {
            error: Some(e.to_string()),
            ..Status::default()
        })?)
        .stdout(log);
    let failed = |setup_exit| Status {
        setup_exit: Some(setup_exit),
        ..Status::default()
    };
    let never_started = |why| Status {
        error: Some(why),
        ..Status::default()
    };
    let placed = crate::run_copy::place_npmrc(dir, &stored.folder).map_err(never_started)?;
    let ran = run_step(&mut command, deadline, &|_| {});
    // Whatever the setup did, and all it started is gone by now.
    let removed = crate::run_copy::remove_npmrc(&stored.folder, &placed);
    match ran {
        Ok(Some(0)) => removed.map_err(never_started),
        Ok(code) => Err(failed(code.unwrap_or(-1))),
        Err(RunOutcome::TimedOut) => Err(timed_out()),
        Err(RunOutcome::NotStarted(_)) => Err(failed(-1)),
    }
}

/// `cmd.exe /d /s /c "<setup>"`, by the path Windows names in `ComSpec`: the setup line reaches `cmd` as it was written.
#[cfg(windows)]
fn setup_shell(setup: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new(std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into()));
    command.raw_arg(format!("/d /s /c \"{setup}\""));
    command
}

/// Runs the harness; its exit code, none when a signal ended it.
fn run_harness(dir: &Path, stored: &Launched, deadline: Instant) -> Result<Option<i32>, Status> {
    let command = &stored.command;
    let mut harness = Command::new(&command.program);
    harness
        .args(&command.args)
        .current_dir(&stored.folder)
        .envs(&command.env)
        .stdout(output(dir, STDOUT)?)
        .stderr(output(dir, STDERR)?);
    for name in &command.env_remove {
        harness.env_remove(name);
    }
    // Written at once, so a launcher killed from here on leaves the group to kill ([`kill_harness`]): one small write and
    // never synced, as a process group does not outlive the machine's restart. A write that fails, or is cut short and so
    // does not read, leaves a run handled as one whose launcher died before the write. Windows needs none: the harness's
    // Job Object dies with the launcher.
    #[cfg(windows)]
    let spawned = |_| {};
    #[cfg(unix)]
    let spawned = |pid| {
        let group = Group {
            pid,
            start: started(pid),
        };
        if let Ok(record) = serde_json::to_vec(&group) {
            fs::write(dir.join(HARNESS), record).ok();
        }
    };
    run_step(&mut harness, deadline, &spawned).map_err(|outcome| match outcome {
        RunOutcome::TimedOut => timed_out(),
        RunOutcome::NotStarted(e) => Status {
            error: Some(format!(
                "`{}` did not start: {e}",
                command.program.display()
            )),
            ..Status::default()
        },
    })
}

/// Set once plotkeeper's Stop has asked this launcher to end ([`Runner::stop`]).
#[cfg(unix)]
static STOP: AtomicBool = AtomicBool::new(false);

/// Whether a Stop has asked this launcher to end. Its child runs in a process group of its own, which a kill of the
/// launcher's group would miss, so the runner kills that group when this turns true.
#[cfg(unix)]
fn stopped() -> bool {
    STOP.load(Ordering::Relaxed)
}

#[cfg(unix)]
extern "C" fn on_stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

/// Has a `SIGTERM`, the Stop's ask, set [`STOP`] rather than end the launcher at once.
#[cfg(unix)]
fn listen_for_stop() {
    // SAFETY: `action` is a zeroed `sigaction` that outlives the call; the handler only stores to an atomic, which is
    // safe in a signal handler.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = on_stop as *const () as libc::sighandler_t;
        action.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut action.sa_mask);
        libc::sigaction(libc::SIGTERM, &action, std::ptr::null_mut());
    }
}

/// The name of the event a Stop sets to ask the launcher with process id `pid` to end: Windows has no `SIGTERM`.
#[cfg(windows)]
fn stop_event(pid: u32) -> Vec<u16> {
    format!("Local\\plotkeeper-run-stop-{pid}")
        .encode_utf16()
        .chain([0])
        .collect()
}

/// The event this launcher's Stop sets ([`stop_event`]); none when it could not be made, and then a Stop kills the launcher.
#[cfg(windows)]
static STOP: std::sync::OnceLock<std::os::windows::io::OwnedHandle> = std::sync::OnceLock::new();

/// Makes this launcher's [`stop_event`], unset, before it takes the run's lock: a Stop asks only a launcher that holds it.
#[cfg(windows)]
fn listen_for_stop() {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::CreateEventW;
    let name = stop_event(std::process::id());
    // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the call; a non-null handle is the caller's to own.
    let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()) };
    if !event.is_null() {
        // SAFETY: the handle came from the successful call above and has no other owner.
        STOP.set(unsafe { OwnedHandle::from_raw_handle(event) })
            .ok();
    }
}

/// Whether a Stop has set this launcher's event: the runner then kills its child's Job Object and empties it.
#[cfg(windows)]
fn stopped() -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{Foundation::WAIT_OBJECT_0, System::Threading::WaitForSingleObject};
    STOP.get().is_some_and(|event| {
        // SAFETY: the event's handle is open for the launcher's life.
        unsafe { WaitForSingleObject(event.as_raw_handle(), 0) == WAIT_OBJECT_0 }
    })
}

/// Kills the launcher's process group, itself included, when it leads one; a launcher started by hand inside another
/// group kills nothing.
#[cfg(unix)]
fn kill_own_group() {
    // SAFETY: plain system calls on this process's own ids; the signal goes only to the group this process leads.
    unsafe {
        if libc::getpgrp() == libc::getpid() {
            libc::killpg(libc::getpgrp(), libc::SIGKILL);
        }
    }
}

/// Kills the harness's process group that the launcher in `dir` wrote down, for a launcher that died, or was killed, before
/// it could. While the group's leader lives, only when it has the start time written down, so a reused id is never
/// signalled; once the leader is gone, the group is signalled anyway: a group's id is not reused while any member of it
/// lives, and an empty group answers `ESRCH`. That holds within one boot only, so a record written before the machine's
/// boot, whose id may name another group now, kills nothing; nor is plotkeeper's own group ever signalled. A run with no
/// record, from a build before it or a launcher that died between the harness's start and the write, kills nothing.
#[cfg(unix)]
fn kill_harness(dir: &Path) {
    let file = dir.join(HARNESS);
    let Some(group) = read_json::<Group>(&file) else {
        return;
    };
    // The record's write, the harness's start, against the boot: Linux's start time counts from the boot it was read in,
    // so it cannot tell one boot from another, and the file's time can.
    let written = fs::metadata(&file).and_then(|meta| meta.modified()).ok();
    if let (Some(written), Some(boot)) = (written, booted())
        && written < boot
    {
        return;
    }
    let ours = match started(group.pid) {
        Some(now) => group.start.as_ref() == Some(&now),
        None => true,
    };
    // SAFETY: a plain system call on this process's own ids.
    let own = unsafe { libc::getpgrp() };
    // Never 0 or 1, which would name this process's own group or every process.
    if let (true, Ok(id @ 2..)) = (ours, libc::pid_t::try_from(group.pid))
        && id != own
    {
        // SAFETY: `killpg` takes plain integers; the group is the harness's, checked above.
        unsafe { libc::killpg(id, libc::SIGKILL) };
    }
}

/// On Windows the harness's Job Object dies with its launcher, so no harness is left to kill.
#[cfg(windows)]
fn kill_harness(_dir: &Path) {}

/// When the machine booted, from `kern.boottime`; none when it does not read.
#[cfg(target_os = "macos")]
fn booted() -> Option<SystemTime> {
    let mut boot = libc::timeval {
        tv_sec: 0,
        tv_usec: 0,
    };
    let mut size = std::mem::size_of::<libc::timeval>();
    let mut name = [libc::CTL_KERN, libc::KERN_BOOTTIME];
    // SAFETY: `name` names `kern.boottime`, a `timeval`, which `sysctl` writes into `boot`, `size` bytes that outlive the call.
    let read = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            2,
            (&raw mut boot).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    let secs = u64::try_from(boot.tv_sec).ok()?;
    (read == 0 && secs > 0).then(|| SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
}

/// When the machine booted, from `/proc/stat`'s `btime`; none when it does not read.
#[cfg(target_os = "linux")]
fn booted() -> Option<SystemTime> {
    let stat = fs::read_to_string("/proc/stat").ok()?;
    let secs = stat.lines().find_map(|line| line.strip_prefix("btime "))?;
    let secs: u64 = secs.trim().parse().ok()?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
}

// Reading a run's end.

/// The last `lines` lines of `text`.
fn tail(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.trim().lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// What the harness printed.
struct Printed {
    result: String,
    /// It says the run is an error, by `is_error` or by a `subtype` that names one, such as `error_max_turns`.
    is_error: bool,
    cost: Option<f64>,
    model: Option<String>,
    denials: Vec<String>,
}

/// What the harness printed, read as Claude Code's `--output-format json` result: its `result`, whether it says it is an
/// error, its cost and the tool calls it was denied. Output that is no such JSON is the result as it is.
fn read_result(stdout: &str) -> Printed {
    let parsed = serde_json::from_str::<serde_json::Value>(stdout.trim()).ok();
    // With `--verbose` the output is every message, the result last.
    let result = parsed.and_then(|value| match value {
        serde_json::Value::Array(messages) => messages.into_iter().rfind(|m| m["type"] == "result"),
        value => value.is_object().then_some(value),
    });
    let Some(result) = result else {
        return Printed {
            result: stdout.trim().to_string(),
            is_error: false,
            cost: None,
            model: None,
            denials: Vec::new(),
        };
    };
    let denials = result["permission_denials"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|denial| {
            let input = &denial["tool_input"];
            let asked = ["command", "file_path", "path", "pattern"]
                .iter()
                .find_map(|key| input[key].as_str());
            let asked = asked.map_or_else(|| input.to_string(), str::to_string);
            format!(
                "{}: {asked}",
                denial["tool_name"].as_str().unwrap_or("A tool")
            )
        });
    let subtype = result["subtype"].as_str().unwrap_or_default();
    // The model that cost the most, the first named when none says its cost.
    let mut models: Vec<(&String, f64)> = result["modelUsage"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(model, usage)| (model, usage["costUSD"].as_f64().unwrap_or(0.0)))
        .collect();
    models.sort_by(|a, b| b.1.total_cmp(&a.1));
    Printed {
        result: result["result"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_string(),
        is_error: result["is_error"].as_bool().unwrap_or(false) || subtype.starts_with("error"),
        cost: result["total_cost_usd"].as_f64(),
        model: models.first().map(|(model, _)| (*model).clone()),
        denials: denials.collect(),
    }
}

/// The outcome of the ended run in `dir`, from the launcher's status and the harness's output.
fn read_outcome(dir: &Path) -> (Outcome, Option<Status>) {
    let text = |name: &str| {
        String::from_utf8_lossy(&fs::read(dir.join(name)).unwrap_or_default()).into_owned()
    };
    let bare = Outcome::bare;
    let Some(status) = read_json::<Status>(&dir.join(STATUS)) else {
        return (bare(End::Died, String::new()), None);
    };
    let outcome = if status.timed_out {
        bare(End::TimedOut, String::new())
    } else if status.setup_exit.is_some() {
        bare(End::SetupFailed, tail(&text(SETUP_LOG), 20))
    } else if let Some(error) = &status.error {
        bare(End::Failed, error.clone())
    } else {
        let Printed {
            result,
            is_error,
            cost,
            model,
            denials,
        } = read_result(&text(STDOUT));
        let errors = text(STDERR);
        let sandbox_failed = [&result, &errors]
            .iter()
            .any(|said| SANDBOX_FAILURES.iter().any(|word| said.contains(word)));
        let end = if sandbox_failed {
            End::Failed
        } else if status.exit != Some(0) || is_error {
            // Only a failure's words are read for a login or a limit: a good result may talk about either.
            match login_or_quota(&format!("{result}\n{errors}")) {
                Some(FailureKind::NotLoggedIn) => End::NotLoggedIn,
                Some(FailureKind::Quota) => End::RateLimited,
                _ => End::Failed,
            }
        } else if denials.is_empty() {
            End::Done
        } else {
            End::Denied
        };
        let result = if result.is_empty() {
            tail(&errors, 20)
        } else {
            result
        };
        Outcome {
            end,
            result: if sandbox_failed {
                format!("{SANDBOX_DOWN}\n{result}")
            } else {
                result
            },
            denials,
            cost,
            model,
            exit: status.exit,
        }
    };
    (outcome, Some(status))
}

/// The one line the map shows for an ended run.
fn line(stored: &Stored, outcome: &Outcome) -> String {
    let first = outcome
        .result
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default();
    let why: String = first.trim().chars().take(200).collect();
    let with = |lead: &str| match why.as_str() {
        "" => lead.to_string(),
        why => format!("{lead}: {why}"),
    };
    match outcome.end {
        End::Done => "Finished".into(),
        End::Denied => match outcome.denials.len() {
            1 => "Finished, but 1 tool call was denied".into(),
            n => format!("Finished, but {n} tool calls were denied"),
        },
        End::Failed => with("Failed"),
        End::TimedOut => format!(
            "Stopped at its limit of {} minutes",
            stored.timeout_secs.div_ceil(60)
        ),
        End::Died => "Its process went away before it finished".into(),
        End::SetupFailed => with("The project's setup command failed"),
        End::NotLoggedIn => Pause::NotLoggedIn.line().into(),
        End::RateLimited => Pause::RateLimited.line().into(),
        End::Cancelled => "Cancelled".into(),
    }
}

// The runner.

enum Phase {
    Queued,
    /// Its launcher was started at `since_ms`.
    Running {
        since_ms: u64,
    },
    Ended {
        outcome: Outcome,
        at_ms: u64,
    },
}

struct Run {
    stored: Stored,
    phase: Phase,
    // Cancel owns the end while it reads the transcript without the state lock.
    cancelling: bool,
}

impl Run {
    fn held_by_pause(&self, paused: Option<Pause>, passes: &BTreeMap<String, Vec<String>>) -> bool {
        paused.is_some()
            && matches!(self.phase, Phase::Queued)
            && !self
                .stored
                .batch
                .as_ref()
                .is_some_and(|batch| passes.contains_key(batch))
    }

    fn queued(stored: Stored) -> Self {
        Self {
            stored,
            phase: Phase::Queued,
            cancelling: false,
        }
    }
}

#[derive(Default)]
struct State {
    /// Every known run, in the order they were asked for.
    runs: Vec<Run>,
    /// Why the queues are paused, until Daniel resumes them.
    paused: Option<Pause>,
    /// Each First map batch allowed through a pause, with the runs already going at its latest press.
    /// Take that snapshot under the queue lock, so start order never depends on the wall clock.
    passes: BTreeMap<String, Vec<String>>,
    /// The queued runs the start dropped, by id, each with why.
    not_started: BTreeMap<String, String>,
    /// The ended runs whose folder a module is still reading, by id, with how many holds each has ([`Runner::hold`]).
    held: BTreeMap<String, usize>,
    /// The batches whose run's end is being told, by project and batch, once per end: each holds its project's slot as a
    /// running run does, so a run the module joins then (a First map reviewer) starts before a request queued behind.
    telling: Vec<(String, String)>,
}

/// A module's hold on an ended run's folder: Dismiss is refused until it is dropped.
pub struct Hold {
    runner: Weak<Runner>,
    id: String,
}

impl Drop for Hold {
    fn drop(&mut self) {
        if let Some(runner) = self.runner.upgrade() {
            let mut state = runner.state();
            if let Some(count) = state.held.get_mut(&self.id) {
                *count -= 1;
                if *count == 0 {
                    state.held.remove(&self.id);
                }
            }
        }
    }
}

/// A run that ended, as told to the module that asked for it ([`Runner::on_end`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Ended {
    pub id: String,
    pub kind: Kind,
    pub project: String,
    /// Its working folder, which stays until the run is dismissed or plotkeeper starts again.
    pub folder: PathBuf,
    pub end: End,
    /// What it cost, in API price, as its result said: carried here, since a module told before another may dismiss the run.
    pub cost: Option<f64>,
}

type EndTold = Arc<dyn Fn(Ended) + Send + Sync>;

/// A queued run whose turn has come, as [`Runner::on_turn`] asks about it.
#[derive(Debug, Clone, Copy)]
pub struct Turn<'a> {
    pub id: &'a str,
    pub kind: Kind,
    pub project: &'a str,
    /// What the run is about ([`Request::subject`]).
    pub subject: Option<&'a str>,
}

type TurnAsked = Box<dyn Fn(Turn) -> bool + Send + Sync>;

/// The background runs of every project: their queue, their processes and their outcomes.
pub struct Runner {
    config: Config,
    state: Mutex<State>,
    changed: Notice,
    /// What is told when a run is queued while none was queued or running ([`Runner::on_busy`]).
    went_busy: Notice,
    /// What is told of a run's end, one per module that listens ([`Runner::on_end`]).
    ended: Mutex<Vec<EndTold>>,
    /// What says whether a queued run still starts when its turn comes ([`Runner::on_turn`]).
    turn: std::sync::OnceLock<TurnAsked>,
    /// For the threads that wait on a run's end: a runner that is gone is told nothing.
    me: Weak<Runner>,
    ids: AtomicU64,
}

impl Runner {
    /// A runner that knows no run yet; [`Runner::pick_up`] reads the runs folder.
    pub fn new(config: Config) -> Arc<Runner> {
        Arc::new_cyclic(|me| Runner {
            config,
            state: Mutex::default(),
            changed: Notice::default(),
            went_busy: Notice::default(),
            ended: Mutex::default(),
            turn: std::sync::OnceLock::new(),
            me: me.clone(),
            ids: AtomicU64::new(0),
        })
    }

    /// Refuses with the platform's reason when this machine cannot start a run of `kind`.
    pub(crate) fn require_sandbox(&self, kind: Kind) -> Result<(), &'static str> {
        (self.config.runs_supported || (self.config.file_tool_runs && kind.file_tool()))
            .then_some(())
            .ok_or(match kind {
                Kind::BackLaw => BACK_A_LAW_NEEDS_A_SANDBOX,
                _ => RUNS_NEED_A_SANDBOX,
            })
    }

    /// Whether the program that runs them is installed (`Harness::found`).
    pub(crate) fn harness_found(&self) -> bool {
        self.config.harness.found()
    }

    /// Sets what is told the project whose runs changed; the first call wins.
    pub fn on_change(&self, changed: impl Fn(&str) + Send + Sync + 'static) {
        self.changed.set(changed);
    }

    /// Sets what is told, with the run's project, when a run is queued while no run was queued or running; the first call
    /// wins. Told with the runner's lock let go, on the submitting thread: plan detection's "before" reading (`plan.rs`).
    pub fn on_busy(&self, busy: impl Fn(&str) + Send + Sync + 'static) {
        self.went_busy.set(busy);
    }

    /// Sets what says, when a queued run's turn comes, whether it still starts; the first call wins. One it refuses is dropped as
    /// Cancel drops a queued run, and the next in the queue has its turn. Asked with the runner's lock held, so it calls nothing of
    /// the runner.
    pub fn on_turn(&self, starts: impl Fn(Turn) -> bool + Send + Sync + 'static) {
        // Set once; a later set keeps the first value.
        self.turn.set(Box::new(starts)).ok();
    }

    /// Whether any run is queued or running.
    pub fn busy(&self) -> bool {
        Self::any_unended(&self.state())
    }

    fn any_unended(state: &State) -> bool {
        state
            .runs
            .iter()
            .any(|run| matches!(run.phase, Phase::Queued | Phase::Running { .. }))
    }

    /// Adds what is told when a run ends, once for each run: as it ends on its own or [`Runner::pick_up`] finds it ended, when
    /// its launcher cannot start, and when Cancel stops it or drops it before it starts ([`End::Cancelled`]); never for the
    /// dismissal of a run that already ended. Each module that listens adds its own, before `pick_up`, and each is told every
    /// end, in the order they were added; a listener that panics is logged, and the others are still told. A run that cannot
    /// start or is cancelled is told on a thread of its own, so a module that holds its own lock across a submission or a
    /// Cancel is never called back on that thread. While the end of a batch's run is told, the batch keeps its project's slot,
    /// so a run joined to it then ([`Runner::join`]) starts at once, ahead of a request queued behind the batch.
    pub fn on_end(&self, ended: impl Fn(Ended) + Send + Sync + 'static) {
        self.ended
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Arc::new(ended));
    }

    fn tell(&self, project: &str) {
        self.changed.tell(project);
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn dir(&self, id: &str) -> PathBuf {
        self.config.runs.join(id)
    }

    /// Makes the folder of a new run and gives its working folder, empty, for the caller to fill and name in its
    /// [`Request`]. A folder never submitted is removed at the next start.
    pub fn new_folder(&self) -> Result<PathBuf, String> {
        // Whether any kind runs: `prepare` refuses the kind that does not, and removes the folder.
        if !(self.config.runs_supported || self.config.file_tool_runs) {
            return Err(RUNS_NEED_A_SANDBOX.into());
        }
        fs::create_dir_all(&self.config.runs).map_err(|e| e.to_string())?;
        loop {
            let n = self.ids.fetch_add(1, Ordering::Relaxed);
            let dir =
                self.config
                    .runs
                    .join(format!("{:x}-{:x}-{n:x}", millis(), std::process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => {
                    let work = dir.join(WORK);
                    return fs::create_dir(&work)
                        .map(|()| work)
                        .map_err(|e| e.to_string());
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    /// Queues `request` and starts it when its project has no run or batch going: the run's id. Reads `settings.json` now, so a
    /// saved change counts from the next run, and asks the harness what the run warns of ([`Harness::warning`]: for
    /// `claude`, a `claude --version` of up to 10 s), before it takes the runner's lock. A run that cannot start is refused with the prompt to copy instead, and its
    /// folder is removed: a harness other than `claude`, a kind with a shell in a project with no `checks`, or a harness
    /// that builds no command.
    pub fn submit(&self, request: Request) -> Result<String, Refusal> {
        let stored = self.prepare(&request, None)?;
        Ok(self.queue(vec![stored], false).remove(0))
    }

    /// Queues `requests` as one batch, which holds its project's slot together: its runs start together, each with its own
    /// folder, limit and status, and the slot frees when the last of them ends. The ids of its runs, in order; the first
    /// names the batch, for [`Runner::join`] and [`Runner::cancel_batch`]. One request refused refuses the whole batch, as
    /// [`Runner::submit`] refuses a run, and removes every new folder of it.
    pub fn submit_batch(&self, requests: Vec<Request>) -> Result<Vec<String>, Refusal> {
        let batch = requests
            .first()
            .and_then(|first| self.run_dir_of(&first.folder))
            .and_then(|dir| {
                dir.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            });
        let mut prepared = Vec::new();
        for (at, request) in requests.iter().enumerate() {
            match self.prepare(request, batch.clone()) {
                Ok(stored) => prepared.push(stored),
                Err(refusal) => {
                    let others = requests.iter().enumerate().filter(|(each, _)| *each != at);
                    for (_, other) in others {
                        // The new runs' own folders, and the ones already prepared here: never a submitted run's.
                        let new = self.run_dir_of(&other.folder).filter(|dir| {
                            !dir.join(RUN).exists()
                                || prepared.iter().any(|stored| other.folder == stored.folder)
                        });
                        if let Some(dir) = new {
                            // Best effort: a file already gone is fine.
                            fs::remove_dir_all(dir).ok();
                        }
                    }
                    return Err(refusal);
                }
            }
        }
        let build = prepared
            .first()
            .is_some_and(|run| run.kind == Kind::FirstMap && !run.update);
        Ok(self.queue(prepared, build))
    }

    /// Queues `request` in `batch`: while a run of that batch is running it starts at once, as a reviewer or a retry of a
    /// batch does; otherwise it waits its turn, and starts with the batch's other queued runs. Refused as
    /// [`Runner::submit`] refuses.
    pub fn join(&self, batch: &str, request: Request) -> Result<String, Refusal> {
        let stored = self.prepare(&request, Some(batch.to_string()))?;
        Ok(self.queue(vec![stored], false).remove(0))
    }

    /// A press of Retry lets this First map batch through the pause again, including its queued siblings.
    pub(crate) fn retry_build(&self, batch: &str, request: Request) -> Result<String, Refusal> {
        let stored = self.prepare(&request, Some(batch.to_string()))?;
        Ok(self.queue(vec![stored], true).remove(0))
    }

    /// Queues the prepared runs and starts what may start: their ids.
    fn queue(&self, runs: Vec<Stored>, pressed: bool) -> Vec<String> {
        let ids: Vec<String> = runs.iter().map(|stored| stored.id.clone()).collect();
        let mut projects: Vec<String> = runs.iter().map(|stored| stored.project.clone()).collect();
        projects.dedup();
        let mut state = self.state();
        let was_idle = !Self::any_unended(&state);
        if pressed && let Some(batch) = runs.first().and_then(|run| run.batch.clone()) {
            let older = state
                .runs
                .iter()
                .filter(|run| matches!(run.phase, Phase::Running { .. }))
                .map(|run| run.stored.id.clone())
                .collect();
            state.passes.insert(batch, older);
        }
        state.runs.extend(runs.into_iter().map(Run::queued));
        self.advance(&mut state);
        // All open queues show the same count on Resume.
        let told = state.paused.map(|_| Self::projects(&state));
        drop(state);
        if let (true, Some(project)) = (was_idle, projects.first()) {
            self.went_busy.tell(project);
        }
        told.unwrap_or(projects)
            .iter()
            .for_each(|project| self.tell(project));
        ids
    }

    /// Checks `request` and saves it as a run of `batch` in its folder, or refuses it and removes that folder.
    fn prepare(&self, request: &Request, batch: Option<String>) -> Result<Stored, Refusal> {
        // The folder of the new run; none for a folder that is no run's, or that a run was already submitted with.
        let new = self
            .run_dir_of(&request.folder)
            .filter(|dir| !dir.join(RUN).exists());
        let refuse = |line: String| {
            // Only a new run's own folder is ever removed: never a submitted run's, never a folder outside the runs folder.
            if let Some(dir) = &new {
                // Best effort: a file already gone is fine.
                fs::remove_dir_all(dir).ok();
            }
            Refusal {
                line,
                prompt: request.prompt.text().to_owned(),
            }
        };
        if let Err(line) = self.require_sandbox(request.kind) {
            return Err(refuse(line.into()));
        }
        let Some(dir) = &new else {
            return Err(refuse("the working folder is not a new run's".into()));
        };
        let id = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let text = fs::read_to_string(&self.config.settings).unwrap_or_default();
        let settings = crate::settings::run_settings_in(&text, &request.project);
        if crate::settings::run_provider(&settings.harness).is_none() {
            let harness = settings.harness;
            return Err(refuse(format!(
                "backgroundRuns.harness is `{harness}`: only `claude` runs"
            )));
        }
        if request.kind.shell() && settings.checks.is_empty() {
            return Err(refuse("Set this project's checks".into()));
        }
        let checkouts = if request.kind.shell() {
            crate::switchboard::project_folders(Path::new(&request.project)).map_err(refuse)?
        } else {
            Vec::new()
        };
        let plan = Plan {
            kind: request.kind,
            project: &request.project,
            folder: &request.folder,
            prompt: request.prompt.text(),
            model: settings
                .model
                .as_deref()
                .or(request.model.as_deref())
                .or_else(|| request.kind.default_model()),
            checks: &settings.checks,
            data: &self.config.data,
            checkouts: &checkouts,
        };
        let mut command = self.config.harness.command(&plan).map_err(refuse)?;
        let warning = self
            .config
            .harness
            .gate(request.kind, &command)
            .map_err(refuse)?;
        let cores = cores().to_string();
        for name in ["CARGO_BUILD_JOBS", "NEXTEST_TEST_THREADS"] {
            command.env.insert(name.into(), cores.clone());
        }
        let mut removed = request.prompt.removed().to_vec();
        add_up(&mut removed, &crate::run_copy::removed_in(dir));
        if !removed.is_empty() {
            let kinds: Vec<String> = (removed.iter())
                .map(|each| format!("{} {}", each.count, each.kind))
                .collect();
            log::info!(
                "background run {id}: secrets removed before sending: {}",
                kinds.join(", ")
            );
        }
        let stored = Stored {
            id: id.clone(),
            kind: request.kind,
            project: request.project.clone(),
            folder: request.folder.clone(),
            prompt: request.prompt.text().to_owned(),
            checked: true,
            removed,
            created_ms: millis(),
            timeout_secs: request.limits.timeout.as_secs().max(1),
            setup: settings.setup.filter(|_| request.kind.takes_setup()),
            command,
            batch,
            warning,
            units: request.units,
            update: request.update,
            subject: request.subject.clone(),
        };
        write_json(&dir.join(RUN), &stored)
            .map_err(|e| refuse(format!("the run could not be saved: {e}")))?;
        Ok(stored)
    }

    /// The folder of the run whose working folder is `folder`: `<runs>/<id>` for `<runs>/<id>/work`, and no other path.
    fn run_dir_of(&self, folder: &Path) -> Option<PathBuf> {
        let dir = folder.parent()?;
        // A plain name under the runs folder: never `..`, whose parent would read as the runs folder too.
        dir.file_name()?;
        (folder.file_name()? == WORK && dir.parent()? == self.config.runs)
            .then(|| dir.to_path_buf())
    }

    /// Starts the first eligible queued run of each free project (only batches with a pass while paused), and with it every
    /// other queued run of its batch. A project is busy while any of its runs is running, wherever that run sits in the
    /// order, or while the end of a batch's run is told; while that run is a batch's, a queued run of the same batch joins
    /// it and starts. A run [`Runner::on_turn`] refuses is dropped in its turn.
    fn advance(&self, state: &mut State) {
        // Keep the pass through end listeners: they may join a reviewer after dismissing its writer.
        state.passes.retain(|batch, _| {
            state.telling.iter().any(|(_, id)| id == batch)
                || state.runs.iter().any(|run| {
                    run.stored.batch.as_ref() == Some(batch)
                        && !matches!(run.phase, Phase::Ended { .. })
                })
        });
        // Each project that is busy, with the batch that holds it: none for a run on its own.
        let running = state
            .runs
            .iter()
            .filter(|run| matches!(run.phase, Phase::Running { .. }));
        let mut busy: Vec<(String, Option<String>)> = running
            .map(|run| (run.stored.project.clone(), run.stored.batch.clone()))
            .collect();
        let telling = state.telling.iter().cloned();
        busy.extend(telling.map(|(project, batch)| (project, Some(batch))));
        let mut unstarted = Vec::new();
        let mut dropped = Vec::new();
        for run in &mut state.runs {
            let stored = &run.stored;
            if run.held_by_pause(state.paused, &state.passes) {
                continue;
            }
            let free = !busy.iter().any(|(project, _)| *project == stored.project);
            let joins = stored.batch.is_some()
                && busy.contains(&(stored.project.clone(), stored.batch.clone()));
            if !matches!(run.phase, Phase::Queued) || !(free || joins) {
                continue;
            }
            let turn = Turn {
                id: &stored.id,
                kind: stored.kind,
                project: &stored.project,
                subject: stored.subject.as_deref(),
            };
            if self.turn.get().is_some_and(|starts| !starts(turn)) {
                dropped.push(stored.id.clone());
                continue;
            }
            run.phase = self.start(&run.stored);
            // A run that could not start ended at once, and the next in its queue has its turn.
            match &run.phase {
                Phase::Running { .. } => {
                    busy.push((stored.project.clone(), stored.batch.clone()));
                }
                Phase::Ended { outcome, .. } => {
                    unstarted.push(Self::ended_of(run, outcome.end));
                }
                Phase::Queued => {}
            }
        }
        for ended in unstarted {
            let mark = Self::telling(state, &ended.id);
            self.tell_soon(ended, mark);
        }
        for id in dropped {
            self.drop_queued(state, &id);
        }
    }

    /// Drops the queued run `id`, which never started, and tells its end and its project on a thread of its own.
    fn drop_queued(&self, state: &mut State, id: &str) {
        let Some(at) = state.runs.iter().position(|run| run.stored.id == id) else {
            return;
        };
        let run = state.runs.remove(at);
        self.record(&run.stored, "cancelled".into(), None, 0, None);
        if let Err(e) = fs::remove_dir_all(self.dir(id)) {
            log::warn!("background run {id}: its folder was not removed: {e}");
        }
        let (me, ended) = (self.me.clone(), Self::ended_of(&run, End::Cancelled));
        thread::spawn(move || {
            if let Some(runner) = me.upgrade() {
                let project = ended.project.clone();
                runner.tell_ends(vec![ended], None);
                runner.tell(&project);
            }
        });
    }

    /// Starts the launcher of `stored`, in a process group of its own, holding the run's lock from before it runs: on Unix
    /// the lock is taken here and handed over as the launcher's standard input, and on Windows (`spawn_detached`) the
    /// start waits until the launcher has taken it, so to this plotkeeper there is no moment a started run looks dead.
    fn start(&self, stored: &Stored) -> Phase {
        let dir = self.dir(&stored.id);
        let since_ms = millis();
        let spawn = || -> io::Result<Child> {
            // Written first: a start that got no further is then found as a dead run, never as a queued one.
            write_json(
                &dir.join(LAUNCH),
                &Launch {
                    at_ms: since_ms,
                    ..Launch::default()
                },
            )?;
            let lock = OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(dir.join(LOCK))?;
            lock.try_lock().map_err(|e| match e {
                TryLockError::WouldBlock => io::Error::other("the run's lock is held"),
                TryLockError::Error(e) => e,
            })?;
            let mut launcher = Command::new(&self.config.launcher);
            launcher
                .arg(&dir)
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(unix)]
            {
                std::os::unix::process::CommandExt::process_group(&mut launcher, 0);
                launcher.stdin(lock).spawn()
            }
            #[cfg(windows)]
            {
                // Taken only to refuse a run whose lock is held: the launcher takes it for itself.
                drop(lock);
                spawn_detached(launcher.stdin(Stdio::null()), &dir)
            }
        };
        let started = self
            .require_sandbox(stored.kind)
            .map_err(str::to_owned)
            .and_then(|()| {
                spawn().map_err(|e| {
                    let launcher = self.config.launcher.display();
                    format!("the launcher `{launcher}` did not start: {e}")
                })
            });
        match started {
            Ok(child) => {
                let pid = child.id();
                let who = Launch {
                    pid: Some(pid),
                    start: process_start(pid),
                    at_ms: since_ms,
                };
                if let Err(e) = write_json(&dir.join(LAUNCH), &who) {
                    log::warn!(
                        "background run {}: its process was not written down: {e}",
                        stored.id
                    );
                }
                self.watch(stored, Some(child));
                Phase::Running { since_ms }
            }
            Err(line) => {
                let outcome = Outcome::bare(End::Failed, line);
                self.record(
                    stored,
                    serde_json::json!(outcome.end),
                    Some(&outcome),
                    0,
                    None,
                );
                if let Err(e) = fs::write(dir.join(RECORDED), "") {
                    log::warn!(
                        "run {}: its `recorded` mark was not written: {e}",
                        stored.id
                    );
                }
                Phase::Ended {
                    outcome,
                    at_ms: millis(),
                }
            }
        }
    }

    /// Waits for run `id`'s end on a thread of its own, by waiting for its lock, and then reads how it ended. `child` is the
    /// launcher when this plotkeeper started it, to reap.
    fn watch(&self, stored: &Stored, child: Option<Child>) {
        let id = stored.id.clone();
        let needs_fingerprint = stored.needs_fingerprint();
        let (dir, me) = (self.dir(&id), self.me.clone());
        thread::spawn(move || {
            wait_free(&dir);
            if let Some(mut child) = child {
                // Only reaps the child; its exit status is not used.
                child.wait().ok();
            }
            if let Some(runner) = me.upgrade() {
                let fingerprint = needs_fingerprint.then(|| Self::fingerprint(&dir));
                runner.ended(&id, fingerprint);
            }
        });
    }

    /// Run `id`'s launcher is gone: its outcome is read and recorded, a login or limit failure pauses the queues, and the
    /// next run of its project starts.
    fn ended(&self, id: &str, fingerprint: Option<RunFingerprint>) {
        // Cancel may have taken over or removed the run during the transcript read.
        let mut state = self.state();
        let Some(run) = state.runs.iter_mut().find(|run| run.stored.id == id) else {
            return;
        };
        if run.cancelling || !matches!(run.phase, Phase::Running { .. }) {
            return;
        }
        let project = run.stored.project.clone();
        let end = self.finish(run, fingerprint);
        let ended = Self::ended_of(run, end);
        let telling = Self::telling(&mut state, &ended.id);
        self.pause_after(&mut state, id, end);
        self.advance(&mut state);
        // A pause holds every project's queue, so each project with runs draws again.
        let told = Self::told(&state, &project);
        drop(state);
        self.tell_ends(vec![ended], telling);
        told.iter().for_each(|project| self.tell(project));
    }

    /// Marks the batch of ended run `id`, if it has one, as having its end told, which holds its project's slot: the mark,
    /// for [`Runner::tell_ends`] to take off.
    fn telling(state: &mut State, id: &str) -> Option<(String, String)> {
        let run = state.runs.iter().find(|run| run.stored.id == id)?;
        let mark = (run.stored.project.clone(), run.stored.batch.clone()?);
        state.telling.push(mark.clone());
        Some(mark)
    }

    /// What is told of `run`'s end `end`, with the cost its outcome holds; none for a run stopped before it ended.
    fn ended_of(run: &Run, end: End) -> Ended {
        let stored = &run.stored;
        Ended {
            id: stored.id.clone(),
            kind: stored.kind,
            project: stored.project.clone(),
            folder: stored.folder.clone(),
            end,
            cost: match &run.phase {
                Phase::Ended { outcome, .. } => outcome.cost,
                Phase::Queued | Phase::Running { .. } => None,
            },
        }
    }

    /// Tells every listener each of `ends`, with the runner's lock let go, then takes off the marks `telling` of their
    /// batches, so a batch with no run left frees its project's slot, and starts what may start.
    fn tell_ends(&self, ends: Vec<Ended>, telling: impl IntoIterator<Item = (String, String)>) {
        let listeners = self
            .ended
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        for ended in ends {
            for tell in &listeners {
                let told = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    tell(ended.clone());
                }));
                if told.is_err() {
                    log::error!(
                        "background run {}: a module told of its end panicked",
                        ended.id
                    );
                }
            }
        }
        let mut state = self.state();
        let mut freed = Vec::new();
        for mark in telling {
            if let Some(at) = state.telling.iter().position(|each| *each == mark) {
                freed.push(state.telling.remove(at).0);
            }
        }
        if freed.is_empty() {
            return;
        }
        self.advance(&mut state);
        drop(state);
        freed.dedup();
        freed.iter().for_each(|project| self.tell(project));
    }

    /// Tells `ended` ([`Runner::tell_ends`]) on a thread of its own, then takes off `mark`: for an end seen on a thread that may
    /// hold a module's own lock, a submission's or a Cancel's.
    fn tell_soon(&self, ended: Ended, mark: Option<(String, String)>) {
        let me = self.me.clone();
        thread::spawn(move || {
            if let Some(runner) = me.upgrade() {
                runner.tell_ends(vec![ended], mark);
            }
        });
    }

    /// The projects that have a run, each once.
    fn projects(state: &State) -> Vec<String> {
        let mut projects: Vec<String> = state
            .runs
            .iter()
            .map(|run| run.stored.project.clone())
            .collect();
        projects.sort();
        projects.dedup();
        projects
    }

    /// Reads the ended `run`'s outcome from its folder, records it and marks the run ended.
    fn finish(&self, run: &mut Run, fingerprint: Option<RunFingerprint>) -> End {
        let dir = self.dir(&run.stored.id);
        let (outcome, status) = read_outcome(&dir);
        // A launcher that ended with a status removed its own temp folder, if it made one. One that died wrote none, so
        // the folder is removed here, best effort, as Cancel removes it. A folder that was there before is never removed.
        let died = status.is_none();
        // Nor did one that died kill its harness's group: that goes first, before the folder the harness writes in.
        if died {
            kill_harness(&dir);
        }
        // Removed before the run is recorded: a crash in between leaves the run unrecorded, so the next start records it
        // and the folder is already gone.
        if let (true, Some(tmp)) = (died, &run.stored.command.private_tmp) {
            fs::remove_dir_all(tmp).ok();
        }
        let launched = read_json::<Launch>(&dir.join(LAUNCH)).map_or(0, |launch| launch.at_ms);
        let (from, to) = status.map_or((launched, millis()), |s| (s.started_ms, s.ended_ms));
        let duration = to.saturating_sub(from);
        self.record(
            &run.stored,
            serde_json::json!(outcome.end),
            Some(&outcome),
            duration,
            fingerprint,
        );
        if let Err(e) = fs::write(dir.join(RECORDED), "") {
            log::warn!(
                "run {}: its `recorded` mark was not written: {e}",
                run.stored.id
            );
        }
        let end = outcome.end;
        run.phase = Phase::Ended { outcome, at_ms: to };
        end
    }

    /// Reads the CLI's projects directory and transcript. Never hold the queue lock here.
    fn fingerprint(dir: &Path) -> RunFingerprint {
        let result = read_json(&dir.join(STDOUT)).unwrap_or_default();
        let tokens = fs::metadata(dir.join(GROUP_FACTS))
            .ok()
            .map(|m| m.len())
            .filter(|&n| n > 0)
            .map(|n| (433 * n).div_ceil(1000));
        let cli = std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|home| home.join(".claude")));
        match cli {
            Some(cli) => crate::run_fingerprint::from_cli_projects(&result, &cli, tokens),
            None => crate::run_fingerprint::parse(&result, None, tokens),
        }
    }

    /// Appends one line to the record of runs: kind, project, outcome, denials, cost, duration, and the units, model and
    /// subject a run has. `outcome` is how the run ended, or `cancelled`; `of` is what an ended run gave back.
    fn record(
        &self,
        stored: &Stored,
        outcome: serde_json::Value,
        of: Option<&Outcome>,
        duration_ms: u64,
        fingerprint: Option<RunFingerprint>,
    ) {
        let dir = self.dir(&stored.id);
        let size = fs::metadata(dir.join(GROUP_FACTS)).ok().map(|m| m.len());
        // A draft that never launched has no result or transcript.
        let fingerprint = stored
            .needs_fingerprint()
            .then(|| fingerprint.unwrap_or_default());
        let line = serde_json::to_string(&Line {
            fingerprint,
            fallback: size.map(|n| n == 0),
            at: millis() / 1000,
            id: stored.id.clone(),
            kind: stored.kind,
            project: stored.project.clone(),
            outcome,
            denials: of.map_or_else(Vec::new, |of| of.denials.clone()),
            cost: of.and_then(|of| of.cost),
            duration_ms,
            units: stored.units,
            update: stored.update,
            model: of.and_then(|of| of.model.clone()),
            subject: stored.subject.clone(),
        })
        .unwrap_or_default();
        let appended = fs::create_dir_all(&self.config.data).and_then(|()| {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.config.data.join(RECORDS))?;
            file.write_all(format!("{line}\n").as_bytes())
        });
        if let Err(e) = appended {
            log::error!(target: crate::SAVE_TARGET, "save the record of background run {}: {e}", stored.id);
        }
    }

    fn pause_after(&self, state: &mut State, id: &str, end: End) {
        let Some(why) = end.pause() else { return };
        state
            .passes
            .retain(|_, older| older.iter().any(|run| run == id));
        self.pause(state, Some(why));
    }

    /// Pauses the queues for `why`, or resumes them with none, and keeps that for the next start.
    fn pause(&self, state: &mut State, why: Option<Pause>) {
        state.paused = why;
        let file = self.config.runs.join(PAUSED);
        let saved = match why {
            Some(why) => write_json(&file, &serde_json::json!({ "end": why })),
            None => fs::remove_file(&file).or_else(|e| match e.kind() {
                io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            }),
        };
        if let Err(e) = saved {
            log::warn!("background runs: the pause was not saved: {e}");
        }
    }

    /// Daniel resumed the queues after a login or limit failure.
    pub fn resume(&self) {
        let mut state = self.state();
        state.passes.clear();
        self.pause(&mut state, None);
        self.advance(&mut state);
        let projects = Self::projects(&state);
        drop(state);
        projects.iter().for_each(|project| self.tell(project));
    }

    /// Holds run `id`'s folder for a module that reads what the run made, such as a proof or a host check: Dismiss is
    /// refused while the hold lasts. None when the run is gone, its folder with it.
    pub fn hold(&self, id: &str) -> Option<Hold> {
        let mut state = self.state();
        if !state
            .runs
            .iter()
            .any(|run| run.stored.id == id && !run.cancelling)
        {
            return None;
        }
        *state.held.entry(id.to_string()).or_default() += 1;
        drop(state);
        Some(Hold {
            runner: self.me.clone(),
            id: id.to_string(),
        })
    }

    /// Cancel: a queued run is dropped, a running one is stopped ([`Runner::stop`]), and either way the run's folder is
    /// removed and the next run of its project starts. An ended run is only removed, and so is a run that ended on its own
    /// at that moment, which is recorded as it ended. A running run is killed only when its lock is held and the process
    /// its folder names still has the start time written down, so a process id that was reused is never signalled;
    /// otherwise nothing is stopped or removed. A run a module holds ([`Runner::hold`]) is refused. A run stopped or dropped
    /// here is told to the modules that listen as [`End::Cancelled`], one that ended at that moment as it ended.
    pub fn cancel(&self, id: &str) -> Result<(), String> {
        let mut state = self.state();
        let position = |state: &State| {
            state
                .runs
                .iter()
                .position(|run| run.stored.id == id)
                .ok_or(NO_SUCH_RUN)
        };
        let mut at = position(&state)?;
        if state.held.contains_key(id) {
            return Err(
                "plotkeeper is still checking what this run made: dismiss it once that is done"
                    .into(),
            );
        }
        let dir = self.dir(id);
        // How the run ended, to tell: cancelled, or as it ended on its own at this moment; none for an ended run, told already.
        let mut end = match state.runs[at].phase {
            Phase::Ended { .. } => None,
            Phase::Queued | Phase::Running { .. } => Some(End::Cancelled),
        };
        let mut fingerprint = None;
        let mut finished = false;
        if matches!(state.runs[at].phase, Phase::Running { .. }) {
            if state.runs[at].cancelling {
                return Err(NO_SUCH_RUN.into());
            }
            finished = !Self::stop(&dir)?;
            if state.runs[at].stored.needs_fingerprint() {
                state.runs[at].cancelling = true;
                drop(state);
                fingerprint = Some(Self::fingerprint(&dir));
                state = self.state();
                at = position(&state)?;
            }
        }
        if finished {
            // It ended on its own: a login or limit failure still pauses.
            let ended = self.finish(&mut state.runs[at], fingerprint.take());
            end = Some(ended);
            self.pause_after(&mut state, id, ended);
        }
        let run = state.runs.remove(at);
        if !matches!(run.phase, Phase::Ended { .. }) {
            let since = match run.phase {
                Phase::Running { since_ms } => millis().saturating_sub(since_ms),
                _ => 0,
            };
            self.record(&run.stored, "cancelled".into(), None, since, fingerprint);
        }
        // A launcher killed here never removed its temp folder. Its name is the run's own, so no other run holds it.
        if matches!(run.phase, Phase::Running { .. })
            && let Some(tmp) = &run.stored.command.private_tmp
        {
            // Best effort: a file already gone is fine.
            fs::remove_dir_all(tmp).ok();
        }
        if let Err(e) = fs::remove_dir_all(&dir) {
            log::warn!("background run {id}: its folder was not removed: {e}");
        }
        self.advance(&mut state);
        let told = Self::told(&state, &run.stored.project);
        drop(state);
        if let Some(end) = end {
            self.tell_soon(Self::ended_of(&run, end), None);
        }
        told.iter().for_each(|project| self.tell(project));
        Ok(())
    }

    /// Discard of a batch: every run of it is cancelled ([`Runner::cancel`]), the queued ones first, so none of them starts
    /// while the running ones are stopped; once the last is gone its project's slot is free. Every run is tried, and the
    /// first refusal is told. A run dismissed after the listing is already gone, which counts as cancelled.
    pub fn cancel_batch(&self, batch: &str) -> Result<(), String> {
        self.cancel_runs(self.batch_runs(batch))
    }

    /// The ids of the batch's runs, the queued ones first. Apart from [`Runner::cancel_runs`] so a test can dismiss a run
    /// between the two, as a run that ends on its own does.
    pub fn batch_runs(&self, batch: &str) -> Vec<String> {
        let state = self.state();
        let mut runs: Vec<(bool, String)> = state
            .runs
            .iter()
            .filter(|run| run.stored.batch.as_deref() == Some(batch))
            .map(|run| (!matches!(run.phase, Phase::Queued), run.stored.id.clone()))
            .collect();
        drop(state);
        // `false` sorts first: the queued runs.
        runs.sort_by_key(|(started, _)| *started);
        runs.into_iter().map(|(_, id)| id).collect()
    }

    /// Cancels each run listed by [`Runner::batch_runs`]; the first refusal other than a run already gone is told.
    pub fn cancel_runs(&self, ids: Vec<String>) -> Result<(), String> {
        let mut refused = None;
        for id in ids {
            if let Err(e) = self.cancel(&id)
                && e != NO_SUCH_RUN
            {
                refused.get_or_insert(e);
            }
        }
        refused.map_or(Ok(()), Err)
    }

    /// Stops the running run in `dir`: asks its launcher to end ([`ask_to_stop`]), which ends what the run started, and
    /// past [`STOP_GRACE`] kills it outright ([`force_stop`]); then waits until its lock is free: true when
    /// it was killed here, false when its launcher had already gone, or was going at this very moment, so there was
    /// nothing to stop. Refuses, with the lock still held, when the process the folder names is not the one that was
    /// started.
    fn stop(dir: &Path) -> Result<bool, String> {
        if lock_free(dir) {
            return Ok(false);
        }
        let not_ours =
            "the run's process is not the one plotkeeper started, so nothing was stopped";
        let launch: Launch = read_json(&dir.join(LAUNCH)).unwrap_or_default();
        let Some((pid, start)) = launch.pid.zip(launch.start) else {
            return Err(not_ours.into());
        };
        let refused = match process_start(pid) {
            Some(now) if now == start => match ask_to_stop(pid) {
                Ok(()) => {
                    if !free_within(dir, STOP_GRACE) {
                        force_stop(pid, dir);
                    }
                    return Ok(true);
                }
                Err(why) => format!("the run's processes could not be stopped: {why}"),
            },
            // Another process has the id: never signalled.
            Some(_) => return Err(not_ours.into()),
            None => not_ours.to_string(),
        };
        // A launcher that is exiting answers to neither the start time's look nor the ask, and frees its lock a moment later.
        if free_within(dir, Duration::from_secs(1)) {
            return Ok(false);
        }
        Err(refused)
    }

    /// The projects to tell of a change in `project`: itself, and every project with runs while paused (the count may
    /// have changed). `project` is always told, also once its last run is gone.
    fn told(state: &State, project: &str) -> Vec<String> {
        let mut told = match state.paused {
            Some(_) => Self::projects(state),
            None => Vec::new(),
        };
        if !told.iter().any(|each| each == project) {
            told.push(project.to_string());
        }
        told
    }

    /// Picks the runs back up at a start, from the runs folder: a queued run waits its turn again, a run whose lock is
    /// held is still running and is waited for, and a run whose lock is free ended meanwhile: with no status it died. An
    /// ended run not yet recorded is recorded and listed; one already recorded is an orphan, and its folder is removed,
    /// as is a folder that holds no run. A queued run made before the secret check is dropped, told as cancelled while its
    /// folder is still there ([`Runner::not_started`]).
    pub fn pick_up(&self) {
        let mut state = self.state();
        // The file is the pause: one whose reason does not read still pauses.
        state.paused = fs::read(self.config.runs.join(PAUSED)).ok().map(|text| {
            let paused = serde_json::from_slice::<serde_json::Value>(&text).unwrap_or_default();
            serde_json::from_value(paused["end"].clone()).unwrap_or(Pause::Other)
        });
        let folders = fs::read_dir(&self.config.runs)
            .into_iter()
            .flatten()
            .flatten();
        let mut runs = Vec::new();
        let mut paused = None;
        let mut ended = Vec::new();
        let mut dropped = Vec::new();
        for dir in folders
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
        {
            let stored =
                read_json::<Stored>(&dir.join(RUN)).filter(|stored| self.dir(&stored.id) == dir);
            let orphan = dir.join(RECORDED).exists();
            let Some(stored) = stored.filter(|_| !orphan) else {
                // A folder this build cannot read is removed only once nothing runs in it: a newer build's run goes on.
                if lock_free(&dir) {
                    // Best effort: a file already gone is fine.
                    fs::remove_dir_all(&dir).ok();
                } else {
                    log::warn!(
                        "background runs: {} holds a running run this build cannot read",
                        dir.display()
                    );
                }
                continue;
            };
            let mut run = Run::queued(stored);
            if let Some(launch) = read_json::<Launch>(&dir.join(LAUNCH)) {
                // Held until the dead run is recorded: a Windows launcher that had not yet taken it then finds the run
                // recorded and runs nothing (`hold_lock`).
                if let Some(_held) = take_free(&dir) {
                    let fingerprint = if run.stored.needs_fingerprint() {
                        drop(state);
                        let fingerprint = Self::fingerprint(&dir);
                        state = self.state();
                        Some(fingerprint)
                    } else {
                        None
                    };
                    let end = self.finish(&mut run, fingerprint);
                    ended.push(Self::ended_of(&run, end));
                    paused = end.pause().or(paused);
                } else {
                    run.phase = Phase::Running {
                        since_ms: launch.at_ms,
                    };
                }
            } else if let Some(why) = run.stored.unchecked() {
                self.record(&run.stored, "cancelled".into(), None, 0, None);
                state.not_started.insert(run.stored.id.clone(), why);
                ended.push(Self::ended_of(&run, End::Cancelled));
                dropped.push(dir);
                continue;
            }
            runs.push(run);
        }
        runs.sort_by(|a, b| {
            (a.stored.created_ms, &a.stored.id).cmp(&(b.stored.created_ms, &b.stored.id))
        });
        // Begin watching only once the recovered runs are visible to a watcher.
        state.runs = runs;
        for run in &state.runs {
            if matches!(run.phase, Phase::Running { .. }) {
                self.watch(&run.stored, None);
            }
        }
        if paused.is_some() {
            self.pause(&mut state, paused);
        }
        let telling: Vec<(String, String)> = ended
            .iter()
            .filter_map(|ended| Self::telling(&mut state, &ended.id))
            .collect();
        self.advance(&mut state);
        drop(state);
        self.tell_ends(ended, telling);
        for dir in dropped {
            if let Err(e) = fs::remove_dir_all(&dir) {
                log::warn!("background runs: {} was not removed: {e}", dir.display());
            }
        }
    }

    /// `project`'s runs as the map shows them, and the pause line.
    pub fn runs(&self, project: &str) -> Runs {
        self.runs_with(project, &self.costs())
    }

    /// [`Runner::runs`], with their cost figures from `costs`, read once for a whole view ([`Runner::costs`]).
    pub fn runs_with(&self, project: &str, costs: &Costs) -> Runs {
        let state = self.state();
        let runs = state
            .runs
            .iter()
            .filter(|run| run.stored.project == project)
            .map(|run| {
                let stored = &run.stored;
                let held = run.held_by_pause(state.paused, &state.passes);
                let (state, at, outcome) = match &run.phase {
                    Phase::Queued => (RunState::Queued, stored.created_ms, None),
                    Phase::Running { since_ms } => (RunState::Running, *since_ms, None),
                    Phase::Ended { outcome, at_ms } => (RunState::Ended, *at_ms, Some(outcome)),
                };
                RunView {
                    id: stored.id.clone(),
                    kind: stored.kind,
                    held,
                    state,
                    at,
                    outcome: outcome.map(|outcome| outcome.end),
                    line: outcome.map(|outcome| line(stored, outcome)),
                    warning: stored.warning.clone(),
                    denials: outcome
                        .map(|outcome| outcome.denials.clone())
                        .unwrap_or_default(),
                    prompt: outcome
                        .filter(|outcome| outcome.end != End::Done)
                        .map(|_| stored.prompt.clone()),
                    removed: stored.removed.clone(),
                    cost: outcome.and_then(|outcome| costs.actual(outcome.cost)),
                }
            });
        Runs {
            queued: state
                .runs
                .iter()
                .filter(|run| matches!(run.phase, Phase::Queued))
                .count(),
            paused: state.paused.map(|why| why.line().to_string()),
            runs: runs.collect(),
            total: costs.total(),
        }
    }

    /// Brief records live in each project's store, separate from background runs.
    pub(crate) fn past_story_estimate(
        &self,
        choice: &crate::settings::BriefChoice,
    ) -> (Option<Figure>, Option<u64>) {
        let text = fs::read_to_string(&self.config.settings).unwrap_or_default();
        let plan = crate::settings::plan_in(&text).kind;
        let records = studio_understanding::pr_brief::BriefStore::project_records(
            &self.config.data.join("pr-briefs-by-project"),
        );
        if choice.writer != Some(studio_understanding::WriterKind::Claude) {
            return (None, run_cost::past_story_ms(&records, &choice.model));
        }
        let (estimate, ms) = run_cost::past_story(&records, plan, &choice.model);
        (Some(estimate.into()), ms)
    }

    /// The record of runs and the plan `settings.json` names, read now, for the views' cost figures.
    pub fn costs(&self) -> Costs {
        let text = fs::read_to_string(&self.config.settings).unwrap_or_default();
        Costs {
            // A line this build cannot read, such as a kind it does not know, is left out.
            lines: recorded_runs(&self.config.data),
            plan: crate::settings::plan_in(&text).kind,
            // `backgroundRuns.model` is global: the project only picks `checks` and `setup`.
            model: crate::settings::run_settings_in(&text, "").model,
            now_ms: millis(),
        }
    }

    /// Reconciles a stored fill at startup. A known queued or running run will still tell its end.
    pub(crate) fn saved_end(&self, id: &str) -> Result<Option<Ended>, String> {
        let state = self.state();
        let run = state
            .runs
            .iter()
            .find(|r| r.stored.id == id)
            .ok_or("Its run was lost when plotkeeper stopped")?;
        let ended = match &run.phase {
            Phase::Ended { outcome, .. } => Some(Self::ended_of(run, outcome.end)),
            _ => None,
        };
        drop(state);
        Ok(ended)
    }

    /// Why the last start dropped run `id` from the queue; none for any other run.
    pub fn not_started(&self, id: &str) -> Option<String> {
        self.state().not_started.get(id).cloned()
    }

    /// What ended run `id` gave back; none while it is queued or running, and once it is removed.
    pub fn outcome(&self, id: &str) -> Option<Outcome> {
        let state = self.state();
        let run = state.runs.iter().find(|run| run.stored.id == id)?;
        let outcome = match &run.phase {
            Phase::Ended { outcome, .. } => Some(outcome.clone()),
            _ => None,
        };
        drop(state);
        outcome
    }
}
