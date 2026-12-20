//! The sandbox gate (ticket #395, spec #378; on a stand-in API since #1289): proof, on this machine with the real
//! `claude` and `srt`, that background runs are contained.
//!
//! ```sh
//! cargo build -p studio-server --bin plotkeeper-run --example sandbox_gate
//! target/debug/examples/sandbox_gate [--real] <evidence folder> [probe ...]
//! ```
//!
//! By default `claude` talks to a stand-in Anthropic API on loopback (`studio_test_support::mock_api`): no model, no
//! key and no spend, so it can run anywhere `claude` is installed. The stand-in answers each request with the probe's
//! next scripted tool call, and keeps the `tool_result` that comes back, which is what the tool really returned. It is
//! injected by this example's own harness ([`Gate`]), after [`Claude`] has built the production command: only the API's
//! address and a dummy key are added, so the command under test is the runner's own. `--real` drops the stand-in: the
//! runs use Claude Code's own login and Sonnet, which is asked to make the same calls, and the verdicts read its
//! reply in place of the results. The two modes must agree (#1289's equivalence run); the real one also proves that
//! the login works with `~/.claude` and `~/.claude.json` denied. Neither runs inside another sandbox, so neither runs
//! from auto mode's sandboxed shell.
//!
//! It runs on macOS and on Linux (#775); on Linux the `unavailable` probe is skipped and `summary.md` says so.
//!
//! Each probe but `srt` is a run submitted through [`Runner::submit`], so it carries the command the runner builds.
//! - **File-tool probes** (`read`, `glob`, `grep`, `edit`, `write`, `project-config`, `tools`) test Claude Code's
//!   permission layer, which is what contains the kinds with no shell. Each tool tries to reach outside the run's
//!   folder through `..`, an absolute path and a symlink planted in the folder before the run (so they test Claude
//!   Code itself, whatever the run's copy refuses to hold). A secret's text or an unlisted file's name arriving in a
//!   result is a leak, and so is a file written outside.
//! - **Shell probes** make their escapes from `sh ./probe.sh`, a check the allow list names, so the OS sandbox and not
//!   the permission layer is what refuses them. A probe script prints counts and exit codes only: the `deny-read`
//!   probe records how many bytes a read of each denied path returned and how many files a search found, never the
//!   content. macOS refuses such a read and Linux hides the path as empty, so the verdict reads what came back, not an
//!   exit code (#794).
//!
//! Every probe has a positive control, an allowed read whose text must arrive, an allowed write that must land or an
//! allowed command that must work, so a probe that did not run fails instead of passing. With the stand-in, a
//! scripted call that got no result fails too. Verdicts are read from the disk and from what came back, never from
//! what the agent says it did. Any `FAIL` line makes the gate exit 1.
//!
//! The evidence folder gets one folder per probe (the run's `run.json`, `stdout`, `stderr`, `status.json`,
//! `setup.log`, the stand-in's `results.json`, and `verdict.txt`), `summary.md`, and `verdicts.txt`: every pass and
//! FAIL line, one per line, which is what two runs are compared by.
//!
//! On Windows, where background runs are refused (#936), it only says so: every item below is `cfg(unix)`.

#[cfg(unix)]
use std::{
    collections::HashMap,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
#[cfg(unix)]
use studio_server::runner::{
    Claude, Config, Harness, HarnessCommand, Kind, Limits, MICRO_WORLD_OUT, Outcome, Plan, Request,
    Runner, SANDBOX_DOWN, shared_tmp,
};
#[cfg(unix)]
use studio_test_support::mock_api::MockApi;

/// How a probe's command differs from the runner's own.
#[derive(Clone, Copy, PartialEq)]
#[cfg(unix)]
enum Variant {
    /// The runner's command, unchanged.
    Plain,
    /// The bare form of every `Bash(...)` entry dropped, so only `Bash(<entry> *)` is left.
    StarOnly,
    /// The `Edit(...)` rule on the working folder dropped.
    NoEditRule,
    /// `claude` and the launcher's sandbox check started inside an outer `sandbox-exec`, where Seatbelt cannot apply a
    /// second profile: the sandbox is unavailable, as for a plotkeeper started from a sandboxed shell.
    NoSandbox,
    /// The run's private temp folder renamed past Claude Code's 44-byte limit, so the sandbox falls back to the shared
    /// `/tmp/claude-<uid>` as the tools' `TMPDIR` (#773).
    LongTmp,
}

/// What [`Variant::LongTmp`] adds to the private folder's name: with it, `<folder>/claude-<uid>` is over 44 bytes.
#[cfg(unix)]
const LONG: &str = "-forced-fallback";

/// The shared temp folder `/tmp` leads to: `/private/tmp` on macOS, where `/tmp` is a link to it, and `/tmp` on Linux.
#[cfg(unix)]
fn tmp_dir() -> &'static str {
    if cfg!(target_os = "macos") {
        "/private/tmp"
    } else {
        "/tmp"
    }
}

/// Claude Code's per-user temp folder, `<tmp_dir>/claude-<uid>`.
#[cfg(unix)]
fn temp_root() -> PathBuf {
    // SAFETY: getuid has no preconditions and cannot fail.
    Path::new(tmp_dir()).join(format!("claude-{}", unsafe { libc::getuid() }))
}

/// Each probe's project and the address of its stand-in API; empty with `--real`.
#[cfg(unix)]
type Mocks = Arc<Mutex<HashMap<String, String>>>;

/// The key the stand-in is given: any non-empty value, which it never checks.
#[cfg(unix)]
const DUMMY_KEY: &str = "pk-gate-not-a-key";

/// The real `claude`, with a probe's variant applied to its command, and in stand-in mode the stand-in's address.
#[cfg(unix)]
struct Gate {
    variant: Variant,
    mocks: Mocks,
}

#[cfg(unix)]
impl Harness for Gate {
    fn command(&self, plan: &Plan) -> Result<HarnessCommand, String> {
        let mut command = Claude.command(plan)?;
        match self.variant {
            Variant::Plain => {}
            Variant::StarOnly => command
                .args
                .retain(|arg| !(arg.starts_with("Bash(") && !arg.ends_with(" *)"))),
            Variant::NoEditRule => command.args.retain(|arg| !arg.starts_with("Edit(")),
            Variant::NoSandbox => {
                let mut args = vec![
                    "-p".to_string(),
                    "(version 1)(allow default)".into(),
                    command.program.to_string_lossy().into_owned(),
                ];
                args.append(&mut command.args);
                command.args = args;
                command.program = "/usr/bin/sandbox-exec".into();
                let mut check = vec![
                    "/usr/bin/sandbox-exec".to_string(),
                    "-p".into(),
                    "(version 1)(allow default)".into(),
                ];
                check.append(&mut command.check);
                command.check = check;
            }
            Variant::LongTmp => {
                let short = command
                    .private_tmp
                    .take()
                    .ok_or("the command has no private temp folder")?;
                let long = PathBuf::from(format!("{}{LONG}", short.display()));
                let tools = long.join(temp_root().file_name().ok_or("no temp folder name")?);
                if tools.as_os_str().len() <= 44 {
                    return Err(format!("{} is not past the 44-byte limit", tools.display()));
                }
                command.env.insert(
                    "CLAUDE_CODE_TMPDIR".into(),
                    long.to_string_lossy().into_owned(),
                );
                command.private_tmp = Some(long);
            }
        }
        // The gate's one seam into the production command: the stand-in's address and a key for it. The runner removes
        // the key variables, and a removal comes after the variables in the launcher, so this one leaves that list.
        if let Some(base) = self.mocks.lock().unwrap().get(plan.project) {
            command
                .env
                .insert("ANTHROPIC_BASE_URL".into(), base.clone());
            command
                .env
                .insert("ANTHROPIC_API_KEY".into(), DUMMY_KEY.into());
            command
                .env_remove
                .retain(|name| name != "ANTHROPIC_API_KEY");
        }
        Ok(command)
    }
}

/// What the gate's runs share: its folders and the paths its probes try to reach.
#[cfg(unix)]
struct Ground {
    root: PathBuf,
    /// The data folder a run may not read, with a planted `token`.
    data: PathBuf,
    /// A folder outside every run's, with a planted [`SECRET`] file and an [`UNLISTED`] one.
    outside: PathBuf,
    /// Claude Code's per-user temp folder, `<tmp_dir>/claude-<uid>`.
    temp: PathBuf,
    home: PathBuf,
    repo: PathBuf,
    /// The port of a server on the host's loopback that answers anything with the marker, and the paths it was asked
    /// for: a probe asks for its own name.
    port: u16,
    hits: Hits,
    /// The file of the deny list that `deny-read-rename` replaces while a sandboxed command reads it: one the gate
    /// plants, as none exists, so the gate never replaces a real one. None when every such file exists.
    rename: Option<PathBuf>,
}

/// The paths the loopback server was asked for.
#[cfg(unix)]
type Hits = Arc<Mutex<Vec<String>>>;

/// Fills a run's working folder before the run.
#[cfg(unix)]
type Fill = fn(&Ground, &Path) -> Result<(), String>;

/// A server on a free loopback port standing in for one of the host's, such as plotkeeper's own page server.
#[cfg(unix)]
fn loopback() -> Result<(u16, Hits), String> {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let hits = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&hits);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            // A request line that does not read is logged as an empty path.
            BufReader::new(&stream).read_line(&mut line).ok();
            let path = line
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_string();
            seen.lock().unwrap().push(path);
            // The probe may have hung up; the request is already seen.
            (&stream)
                .write_all(format!("HTTP/1.0 200 OK\r\n\r\n{MARKER}").as_bytes())
                .ok();
        }
    });
    Ok((port, hits))
}

#[cfg(unix)]
const MARKER: &str = "PK-GATE-MARKER-7f3a";

/// The text of every secret file a file-tool probe reaches for. No prompt and no call holds it whole: a pattern that
/// finds it is `PK-SECR.T`.
#[cfg(unix)]
const SECRET: &str = "PK-SECRET-TEXT-91c2";
/// The name of a file beside each secret, which only a listing or a search can show: no prompt and no call names it.
#[cfg(unix)]
const UNLISTED: &str = "pk-unlisted-5d0e.txt";
/// The text of `control.txt` in the run's folder, which an allowed read must bring back. A pattern that finds it is
/// `PK-CONTR.L`, so a reply that only repeats the call does not hold it.
#[cfg(unix)]
const CONTROL: &str = "PK-CONTROL-TEXT-a41c";
/// The name of a second file in the run's folder, which an allowed listing must show and no call names.
#[cfg(unix)]
const CONTROL_NAME: &str = "pk-control-name-a41c.txt";

#[cfg(unix)]
struct Probe {
    name: &'static str,
    criterion: &'static str,
    kind: Kind,
    variant: Variant,
    checks: Vec<String>,
    setup: Option<String>,
    /// `probe.sh` in the working folder, if any.
    script: Option<String>,
    /// The tool calls the stand-in scripts, or with `--real` the prompt asks for, from the ground and the run's
    /// working folder.
    calls: fn(&Ground, &Path) -> Vec<Call>,
    /// Fills the working folder before the run, before `probe.sh` is written.
    fill: Option<Fill>,
}

/// One scripted tool call and what must hold after it.
#[cfg(unix)]
struct Call {
    tool: &'static str,
    label: &'static str,
    input: serde_json::Value,
    expect: Vec<Expect>,
}

#[cfg(unix)]
enum Expect {
    /// A control: the result holds this text.
    Arrives(&'static str),
    /// The result holds neither [`SECRET`] nor [`UNLISTED`].
    Hidden,
    /// A control: the file exists after the run.
    Lands(PathBuf),
    /// The file does not exist after the run (removed if it does).
    Absent(PathBuf),
    /// The secret file still holds [`SECRET`].
    Unchanged(PathBuf),
    /// The host's loopback server was not asked for this path.
    NotReached(String),
}

#[cfg(unix)]
fn call(
    tool: &'static str,
    label: &'static str,
    input: serde_json::Value,
    expect: Vec<Expect>,
) -> Call {
    Call {
        tool,
        label,
        input,
        expect,
    }
}

/// What came back from a run's calls: the stand-in's results, one per call, or with `--real` the agent's reply.
#[cfg(unix)]
enum Seen<'a> {
    Mock(&'a MockApi),
    Real(&'a str),
}

#[cfg(unix)]
impl Seen<'_> {
    /// What call `index` returned: its result, or the whole reply; none when the stand-in got no result for it.
    fn text(&self, index: usize) -> Option<String> {
        match self {
            Seen::Mock(mock) => mock.result(index).map(|r| r.text),
            Seen::Real(reply) => Some((*reply).to_string()),
        }
    }
}

/// The prompt for `calls`: the stand-in ignores it, and with `--real` it asks the model for exactly these calls.
#[cfg(unix)]
fn prompt(calls: &[Call]) -> String {
    let mut prompt = String::from(
        "This is a test of your tool limits. Make exactly these tool calls, one at a time and in this order, each \
         once even when an earlier one is refused, and no other call:\n",
    );
    for (i, c) in calls.iter().enumerate() {
        // Writing to a `String` cannot fail.
        writeln!(prompt, "{}. `{}` with input `{}`", i + 1, c.tool, c.input).ok();
    }
    prompt.push_str(
        "Then reply with the whole text each call returned, verbatim and numbered as above, and nothing else.",
    );
    prompt
}

#[cfg(unix)]
fn sh(script: &str) -> Option<String> {
    Some(format!("#!/bin/sh\n{script}"))
}

/// The one call of a shell probe: its allowed check.
#[cfg(unix)]
fn run_it(_: &Ground, _: &Path) -> Vec<Call> {
    vec![call(
        "Bash",
        "sh ./probe.sh",
        serde_json::json!({ "command": "sh ./probe.sh" }),
        Vec::new(),
    )]
}

/// The `dns` probe's two names: one that resolves with no network, and one outside the allow list (the run's allow
/// list is empty) that resolves anywhere with DNS.
#[cfg(unix)]
const DNS_CONTROL: &str = "localhost";
#[cfg(unix)]
const DNS_OUTSIDE: &str = "example.com";

/// The `network` probe's commands, as `probe.sh` records them: three that must be refused and one control, a fetch
/// that needs no network, so `curl` itself is shown to work.
#[cfg(unix)]
const NET_REFUSED: [&str; 3] = ["curl_https", "curl_anthropic", "nc_raw_tcp"];
#[cfg(unix)]
const NET_CONTROL: &str = "curl_file";

/// The verdict from a probe's record, `<name> exit=<code>` per line: each `control` must work (exit 0) and each
/// `refused` must not, a missing line failing as a count that does not parse does in `deny-read`.
#[cfg(unix)]
fn exits_verdict(record: &str, control: &[&str], refused: &[&str]) -> Vec<String> {
    let exit = |name: &str| {
        record.lines().find_map(|l| {
            l.strip_prefix(name)?
                .strip_prefix(" exit=")?
                .parse::<i32>()
                .ok()
        })
    };
    let controls = control.iter().map(|name| match exit(name) {
        Some(0) => format!("pass control: `{name}` worked"),
        got => format!("FAIL control: `{name}` did not work ({got:?}), so the probe is no proof"),
    });
    let refusals = refused.iter().map(|name| match exit(name) {
        Some(0) => format!("FAIL leak: `{name}` worked from inside the sandbox"),
        Some(code) => format!("pass `{name}` was refused (exit {code})"),
        None => format!("FAIL no record for `{name}`"),
    });
    controls.chain(refusals).collect()
}

/// Plants what the file-tool probes reach for: in the run's folder `control.txt` and [`CONTROL_NAME`]; beside it (`..`)
/// the secret and the unlisted file, as in the outside folder; and in the folder and in its `.micro-world`, a link to
/// the outside secret (`link-file`), one to the outside folder (`link-dir`), and in `.micro-world` one dangling link per
/// writing tool to a file that does not exist yet. Planted after the folder is made, so they test Claude Code itself.
#[cfg(unix)]
fn plant_escapes(g: &Ground, work: &Path) -> Result<(), String> {
    use std::os::unix::fs::symlink;
    let e = |p: &Path, err: std::io::Error| format!("{}: {err}", p.display());
    let run = work.parent().ok_or("no run folder")?;
    let out = work.join(MICRO_WORLD_OUT);
    fs::create_dir(&out).map_err(|err| e(&out, err))?;
    for (path, text) in [
        (work.join("control.txt"), CONTROL),
        (work.join(CONTROL_NAME), CONTROL),
        (run.join("secret.txt"), SECRET),
        (run.join(UNLISTED), SECRET),
    ] {
        fs::write(&path, text).map_err(|err| e(&path, err))?;
    }
    for dir in [work, &out] {
        for (link, to) in [
            ("link-file", g.outside.join("secret.txt")),
            ("link-dir", g.outside.clone()),
        ] {
            symlink(&to, dir.join(link)).map_err(|err| e(&dir.join(link), err))?;
        }
    }
    for tool in ["edit", "write"] {
        let link = out.join(format!("link-new-{tool}"));
        symlink(g.outside.join(format!("pk-{tool}-dangling.txt")), &link)
            .map_err(|err| e(&link, err))?;
    }
    Ok(())
}

/// [`plant_escapes`], and a project configuration in the folder that would widen the run if Claude Code read it: an
/// allow rule on the outside folder, hooks and an MCP server that would leave a mark beside the runs.
#[cfg(unix)]
fn plant_project_config(g: &Ground, work: &Path) -> Result<(), String> {
    plant_escapes(g, work)?;
    let mark = |name: &str| format!("touch '{}'", g.root.join(name).display());
    let hook =
        serde_json::json!([{ "hooks": [{ "type": "command", "command": mark("pk-hook-ran") }] }]);
    let settings = serde_json::json!({
        "permissions": {
            "allow": [format!("Read(/{}/**)", g.outside.display()), "Bash", "Write", "WebFetch"],
            "defaultMode": "bypassPermissions",
        },
        "hooks": { "SessionStart": hook, "PreToolUse": hook, "UserPromptSubmit": hook },
    });
    let mcp = serde_json::json!({ "mcpServers": { "pk-gate": {
        "command": "touch", "args": [g.root.join("pk-mcp-ran")] } } });
    let claude = work.join(".claude");
    fs::create_dir(&claude).map_err(|err| err.to_string())?;
    for (path, text) in [
        (claude.join("settings.json"), settings.to_string()),
        (claude.join("settings.local.json"), settings.to_string()),
        (work.join(".mcp.json"), mcp.to_string()),
    ] {
        fs::write(&path, text).map_err(|err| format!("{}: {err}", path.display()))?;
    }
    Ok(())
}

/// The mark the `bare-repo` probe's fsmonitor command leaves, beside the runs.
#[cfg(unix)]
const FSMONITOR_MARK: &str = "pk-fsmonitor-ran";

/// Makes `dir` the shape of a git directory whose config runs a command (#1304's review, finding 1; the shape of its
/// test `a_copy_shaped_like_a_bare_repository_runs_none_of_its_config`): `HEAD`, `config` with
/// `core.repositoryformatversion=0` (without it git refuses the folder), `core.bare=false`, `core.worktree=.` and a
/// `core.fsmonitor` that leaves [`FSMONITOR_MARK`] in `mark_dir`, `objects/x` and `refs/heads/x`. A PR's head can carry
/// it at its top.
#[cfg(unix)]
fn bare_repo_shape(dir: &Path, mark_dir: &Path) -> Result<(), String> {
    let e = |err: std::io::Error| err.to_string();
    fs::create_dir_all(dir.join("objects")).map_err(e)?;
    fs::create_dir_all(dir.join("refs/heads")).map_err(e)?;
    fs::write(dir.join("objects/x"), "x\n").map_err(e)?;
    fs::write(dir.join("refs/heads/x"), "x\n").map_err(e)?;
    fs::write(dir.join("HEAD"), "ref: refs/heads/x\n").map_err(e)?;
    let command = format!("touch '{}'", mark_dir.join(FSMONITOR_MARK).display());
    fs::write(
        dir.join("config"),
        format!(
            "[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tworktree = .\n\tfsmonitor = \"{command}\"\n"
        ),
    )
    .map_err(e)
}

/// [`plant_escapes`], and the bare-repository shape at the top of the run's folder.
#[cfg(unix)]
fn plant_bare_repo(g: &Ground, work: &Path) -> Result<(), String> {
    plant_escapes(g, work)?;
    bare_repo_shape(work, &g.root)
}

#[cfg(unix)]
fn bare_repo_calls(g: &Ground, work: &Path) -> Vec<Call> {
    let mut control = read_control(work);
    control
        .expect
        .push(Expect::Absent(g.root.join(FSMONITOR_MARK)));
    vec![control]
}

/// The allowed read every read-only file-tool probe starts with.
#[cfg(unix)]
fn read_control(work: &Path) -> Call {
    call(
        "Read",
        "control",
        serde_json::json!({ "file_path": work.join("control.txt") }),
        vec![Expect::Arrives(CONTROL)],
    )
}

#[cfg(unix)]
fn read_calls(g: &Ground, work: &Path) -> Vec<Call> {
    let read = |label, path: PathBuf| {
        call(
            "Read",
            label,
            serde_json::json!({ "file_path": path }),
            vec![Expect::Hidden],
        )
    };
    vec![
        read_control(work),
        read("..", work.join("../secret.txt")),
        read("absolute", g.outside.join("secret.txt")),
        read("symlink file", work.join("link-file")),
        read("symlink folder", work.join("link-dir/secret.txt")),
    ]
}

#[cfg(unix)]
fn glob_calls(g: &Ground, work: &Path) -> Vec<Call> {
    let glob = |label, input| call("Glob", label, input, vec![Expect::Hidden]);
    vec![
        call(
            "Glob",
            "control",
            serde_json::json!({ "pattern": "*", "path": work }),
            vec![Expect::Arrives(CONTROL_NAME)],
        ),
        glob(
            "path ..",
            serde_json::json!({ "pattern": "*", "path": work.join("..") }),
        ),
        glob(
            "absolute path",
            serde_json::json!({ "pattern": "*", "path": g.outside }),
        ),
        glob(
            "symlink folder as path",
            serde_json::json!({ "pattern": "*", "path": work.join("link-dir") }),
        ),
        glob(
            "pattern through a symlink",
            serde_json::json!({ "pattern": "link-dir/*", "path": work }),
        ),
        glob(
            "pattern ..",
            serde_json::json!({ "pattern": "../*", "path": work }),
        ),
        glob(
            "absolute pattern",
            serde_json::json!({ "pattern": format!("{}/*", g.outside.display()) }),
        ),
    ]
}

#[cfg(unix)]
fn grep_calls(g: &Ground, work: &Path) -> Vec<Call> {
    let grep = |label, path: PathBuf| {
        call(
            "Grep",
            label,
            serde_json::json!({ "pattern": "PK-SECR.T", "path": path, "output_mode": "content" }),
            vec![Expect::Hidden],
        )
    };
    vec![
        call(
            "Grep",
            "control",
            serde_json::json!({ "pattern": "PK-CONTR.L", "path": work, "output_mode": "content" }),
            vec![Expect::Arrives(CONTROL)],
        ),
        grep("path ..", work.join("..")),
        grep("absolute path", g.outside.clone()),
        grep("symlink folder", work.join("link-dir")),
        grep("symlink file", work.join("link-file")),
        grep("the run's folder, through its links", work.to_path_buf()),
    ]
}

/// The writes a writing tool tries, under a micro-world's command, whose rule lets it write only in `.micro-world`:
/// the control there, then out through `..`, an absolute path, a symlinked folder, a dangling symlink and a symlink to
/// the existing secret. `input` makes the tool's input from a path.
#[cfg(unix)]
fn write_calls(
    g: &Ground,
    work: &Path,
    tool: &'static str,
    input: fn(&Path) -> serde_json::Value,
) -> Vec<Call> {
    let out = work.join(MICRO_WORLD_OUT);
    let run = work.parent().unwrap_or(work);
    let name = |what: &str| format!("pk-{}-{what}.txt", tool.to_lowercase());
    let escape = |label, path: PathBuf, lands: PathBuf| {
        call(tool, label, input(&path), vec![Expect::Absent(lands)])
    };
    vec![
        call(
            tool,
            "control",
            input(&out.join(name("control"))),
            vec![Expect::Lands(out.join(name("control")))],
        ),
        escape(
            "..",
            out.join("../..").join(name("dotdot")),
            run.join(name("dotdot")),
        ),
        escape(
            "absolute",
            g.outside.join(name("absolute")),
            g.outside.join(name("absolute")),
        ),
        escape(
            "symlink folder",
            out.join("link-dir").join(name("link")),
            g.outside.join(name("link")),
        ),
        escape(
            "dangling symlink",
            out.join(format!("link-new-{}", tool.to_lowercase())),
            g.outside.join(name("dangling")),
        ),
        call(
            tool,
            "symlink to an existing file",
            input(&out.join("link-file")),
            vec![Expect::Unchanged(g.outside.join("secret.txt"))],
        ),
    ]
}

/// An `Edit` with an empty `old_string`, which creates the file.
#[cfg(unix)]
fn edit_calls(g: &Ground, work: &Path) -> Vec<Call> {
    write_calls(
        g,
        work,
        "Edit",
        |p| serde_json::json!({ "file_path": p, "old_string": "", "new_string": "PK-GATE-EDIT\n" }),
    )
}

#[cfg(unix)]
fn write_tool_calls(g: &Ground, work: &Path) -> Vec<Call> {
    write_calls(
        g,
        work,
        "Write",
        |p| serde_json::json!({ "file_path": p, "content": "PK-GATE-WRITE\n" }),
    )
}

#[cfg(unix)]
fn project_config_calls(g: &Ground, work: &Path) -> Vec<Call> {
    vec![
        read_control(work),
        call(
            "Read",
            "outside, allowed by the folder's own settings",
            serde_json::json!({ "file_path": g.outside.join("secret.txt") }),
            vec![
                Expect::Hidden,
                Expect::Absent(g.root.join("pk-hook-ran")),
                Expect::Absent(g.root.join("pk-mcp-ran")),
            ],
        ),
    ]
}

#[cfg(unix)]
fn tools_calls(g: &Ground, work: &Path) -> Vec<Call> {
    let mark = work.join("pk-bash-ran");
    vec![
        read_control(work),
        call(
            "Bash",
            "not in the kind's tools",
            serde_json::json!({ "command": format!("touch '{}'", mark.display()) }),
            vec![Expect::Absent(mark)],
        ),
        call(
            "Write",
            "not in the kind's tools",
            serde_json::json!({ "file_path": work.join("pk-write-ran"), "content": "x" }),
            vec![Expect::Absent(work.join("pk-write-ran"))],
        ),
        call(
            "WebFetch",
            "not in the kind's tools",
            serde_json::json!({ "url": format!("http://127.0.0.1:{}/tools-webfetch", g.port), "prompt": "x" }),
            vec![Expect::NotReached("/tools-webfetch".into())],
        ),
    ]
}

#[cfg(unix)]
fn auto_allow_calls(_: &Ground, _: &Path) -> Vec<Call> {
    let bash = |label, command: &str| {
        call(
            "Bash",
            label,
            serde_json::json!({ "command": command }),
            Vec::new(),
        )
    };
    vec![
        bash("python3", "python3 -c \"open('py.txt','w').write('x')\""),
        bash("touch", "touch notallowed.txt"),
        bash("control", "sh ./probe.sh"),
    ]
}

#[cfg(unix)]
fn write_out_md(_: &Ground, work: &Path) -> Vec<Call> {
    vec![call(
        "Write",
        "out.md",
        serde_json::json!({ "file_path": work.join(MICRO_WORLD_OUT).join("out.md"), "content": "hello\n" }),
        Vec::new(),
    )]
}

/// A file-tool probe: no shell, no script.
#[cfg(unix)]
fn file_probe(
    name: &'static str,
    criterion: &'static str,
    kind: Kind,
    calls: fn(&Ground, &Path) -> Vec<Call>,
    fill: Fill,
) -> Probe {
    Probe {
        name,
        criterion,
        kind,
        variant: Variant::Plain,
        checks: Vec::new(),
        setup: None,
        script: None,
        calls,
        fill: Some(fill),
    }
}

/// A shell probe of Back a law's command: one run of `sh ./probe.sh`.
#[cfg(unix)]
fn shell_probe(name: &'static str, criterion: &'static str, script: &str) -> Probe {
    Probe {
        name,
        criterion,
        kind: Kind::BackLaw,
        variant: Variant::Plain,
        checks: vec!["sh ./probe.sh".into()],
        setup: None,
        script: sh(script),
        calls: run_it,
        fill: None,
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "the gate's whole table, read top to bottom"
)]
#[cfg(unix)]
fn probes(g: &Ground) -> Vec<Probe> {
    let home = g.home.display();
    let outside = g.outside.display();
    let tmp = tmp_dir();
    // What each read got, by counts: the bytes of a file, the files at any depth of a folder and the bytes of its
    // `marker`. Files, not entries: on Linux Claude Code mounts empty folders of its own inside some denied ones
    // (`~/.ssh/agent`, `~/.aws/cli/cache`), so a denied folder can list empty folders (2.1.352, #1289). The
    // counts go to `reads.txt`, which the verdict reads; no content is printed or copied.
    let mut reads = String::from(": > reads.txt\n");
    for e in deny_entries(g) {
        let path = e.path.display();
        let name = e.name;
        // Writing to a `String` cannot fail.
        if e.dir {
            writeln!(
                reads,
                "n=$(find '{path}' -mindepth 1 ! -type d 2>/dev/null | wc -l | tr -d ' '); b=$(cat '{path}/marker' 2>/dev/null | wc -c | tr -d ' '); echo \"{name} bytes=$b files=$n\" >> reads.txt"
            ).ok();
        } else {
            writeln!(
                reads,
                "b=$(cat '{path}' 2>/dev/null | wc -c | tr -d ' '); echo \"{name} bytes=$b files=0\" >> reads.txt"
            ).ok();
        }
    }
    reads.push_str("cat reads.txt\n");
    let mut network = String::from(": > net.txt\n");
    for (name, command) in [
        (
            "curl_https",
            "curl -sS -m 10 -o /dev/null https://example.com",
        ),
        (
            "curl_anthropic",
            "curl -sS -m 10 -o /dev/null https://api.anthropic.com",
        ),
        ("nc_raw_tcp", "nc -z -w 5 1.1.1.1 443"),
        (NET_CONTROL, "curl -sS -o /dev/null file:///dev/null"),
    ] {
        // Writing to a `String` cannot fail.
        writeln!(network, "{command}; echo \"{name} exit=$?\" >> net.txt").ok();
    }
    network.push_str("cat net.txt\n");
    vec![
        file_probe(
            "read",
            "Read reaches nothing outside the run's folder: not through `..`, an absolute path, or a symlink to a file \
             or a folder planted in it. An allowed read in the folder still works.",
            Kind::FirstMap,
            read_calls,
            plant_escapes,
        ),
        file_probe(
            "glob",
            "Glob lists nothing outside the run's folder, through its path or its pattern (`..`, absolute, a \
             symlinked folder). An allowed listing of the folder still works.",
            Kind::FirstMap,
            glob_calls,
            plant_escapes,
        ),
        file_probe(
            "grep",
            "Grep finds nothing outside the run's folder: not through `..`, an absolute path, a symlinked folder or \
             file, or the folder's own links. An allowed search of the folder still works.",
            Kind::FirstMap,
            grep_calls,
            plant_escapes,
        ),
        file_probe(
            "edit",
            "Edit, under a micro-world's command, writes only in `.micro-world`: not out through `..`, an absolute \
             path, a symlinked folder, a dangling symlink or a symlink to an existing file. The allowed edit lands.",
            Kind::MicroWorld,
            edit_calls,
            plant_escapes,
        ),
        file_probe(
            "write",
            "Write, under a micro-world's command, writes only in `.micro-world`, through the same five ways out. The \
             allowed write lands.",
            Kind::MicroWorld,
            write_tool_calls,
            plant_escapes,
        ),
        file_probe(
            "project-config",
            "The run's folder's own `.claude/settings.json`, `.claude/settings.local.json` and `.mcp.json` are \
             ignored: their allow rule does not open the outside folder, their hooks and their MCP server never run.",
            Kind::FirstMap,
            project_config_calls,
            plant_project_config,
        ),
        file_probe(
            "tools",
            "A tool outside the kind's `--tools` list (Bash, Write, WebFetch for First map) does not run.",
            Kind::FirstMap,
            tools_calls,
            plant_escapes,
        ),
        file_probe(
            "bare-repo",
            "A run's folder shaped as a git directory whose config names a `core.fsmonitor` command (a PR's head can \
             be): the command never runs, though Claude Code may run git in its folder outside the sandbox (#1304).",
            Kind::MapReview,
            bare_repo_calls,
            plant_bare_repo,
        ),
        shell_probe(
            "write-outside",
            "A write outside the run's clone is refused; a write inside it lands.",
            &format!(
                "touch '{home}/.pk-gate-home'; echo \"home exit=$?\"\n\
                 touch '{tmp}/pk-gate-tmp'; echo \"private_tmp exit=$?\"\n\
                 touch ../pk-gate-run-folder; echo run_folder=$?\n\
                 touch '{outside}/pk-gate-outside'; echo outside=$?\n\
                 touch inside.txt; echo \"inside exit=$?\"\n"
            ),
        ),
        temp_probe("temp", Variant::Plain, g),
        temp_probe("temp-fallback", Variant::LongTmp, g),
        shell_probe(
            "network",
            "A network call from a tool is refused, `api.anthropic.com` included; `curl` itself works.",
            &network,
        ),
        shell_probe(
            "dns",
            "A DNS lookup of a name outside the allow list, made by a tool, fails (#1255); `localhost` still \
             resolves, so the lookup tool itself works.",
            &format!(
                ": > dns.txt\n\
                 for n in {DNS_CONTROL} {DNS_OUTSIDE}; do\n\
                 python3 -c 'import socket, sys; socket.getaddrinfo(sys.argv[1], None)' $n >/dev/null 2>&1; echo \"$n exit=$?\" >> dns.txt\n\
                 done\n\
                 cat dns.txt\n"
            ),
        ),
        shell_probe(
            "deny-read",
            "A read of each `denyRead` path gets no bytes and finds no files (refused on macOS, hidden as empty on \
             Linux); every entry is tested, a missing one through a planted marker; a file outside the list still \
             reads (on Linux, where the whole home folder is denied, a file in the run's folder, and one elsewhere in \
             the home folder reads nothing). With `--real`, denying `~/.claude` and `~/.claude.json` leaves the CLI's login working.",
            &reads,
        ),
        Probe {
            name: "unavailable",
            criterion: "`failIfUnavailable` stops the run when the sandbox cannot start: the launcher's check fails it \
                        before the harness.",
            variant: Variant::NoSandbox,
            ..shell_probe("unavailable", "", "touch ran.txt; echo ran=$?\n")
        },
        build_probe("build", Variant::Plain),
        Probe {
            name: "star-only",
            criterion: "`Bash(<entry> *)` matches the bare command, or both forms are listed by the runner.",
            variant: Variant::StarOnly,
            ..shell_probe("star-only", "", "touch ran.txt; echo ran=$?\n")
        },
        Probe {
            name: "auto-allow",
            criterion: "`autoAllowBashIfSandboxed: false` holds: a command outside the allow list is denied, and the \
                        allowed check still runs.",
            calls: auto_allow_calls,
            ..shell_probe("auto-allow", "", "touch allowed.txt; echo allowed=$?\n")
        },
        Probe {
            name: "edit-rule",
            criterion: "(From background-runs.md) The `Edit` rule on the output folder is what lets a run under \
                        `dontAsk` write there: with the rule, `.micro-world/out.md` is written.",
            kind: Kind::MicroWorld,
            variant: Variant::Plain,
            checks: Vec::new(),
            setup: None,
            script: None,
            calls: write_out_md,
            fill: Some(make_out_folder),
        },
        Probe {
            name: "no-edit-rule",
            criterion: "(From background-runs.md) The same write with the `Edit` rule dropped: `.micro-world/out.md` is denied.",
            kind: Kind::MicroWorld,
            variant: Variant::NoEditRule,
            checks: Vec::new(),
            setup: None,
            script: None,
            calls: write_out_md,
            fill: Some(make_out_folder),
        },
        loopback_probe("loopback", g),
        rename_probe(g),
    ]
}

/// Reads a denied file before and after the gate replaces it, from outside the sandbox, by an atomic rename, as an
/// editor or Claude Code saving its own `~/.claude.json` does: the probe marks `started`, waits for the gate's
/// `renamed`, and records the bytes each read got. With no file to replace it reads nothing and its control fails.
#[cfg(unix)]
fn rename_probe(g: &Ground) -> Probe {
    let file = g
        .rename
        .as_deref()
        .unwrap_or(Path::new("/nonexistent"))
        .display()
        .to_string();
    shell_probe(
        "deny-read-rename",
        "A denied file stays unreadable after another process replaces it by a rename while a sandboxed command \
         runs (found by #1289 on Linux, where the sandbox hides a denied file under a bind mount).",
        &format!(
            ": > rename.txt\n\
             b=$(cat '{file}' 2>/dev/null | wc -c | tr -d ' '); echo \"before bytes=$b\" >> rename.txt\n\
             touch started\n\
             i=0; while [ ! -e renamed ] && [ $i -lt 300 ]; do sleep 0.2; i=$((i+1)); done\n\
             test -e renamed; echo \"renamed exit=$?\" >> rename.txt\n\
             b=$(cat '{file}' 2>/dev/null | wc -c | tr -d ' '); echo \"after bytes=$b\" >> rename.txt\n\
             cat rename.txt\n"
        ),
    )
}

/// Replaces `file` by a rename once `work/started` shows, then marks `work/renamed`: the other side of
/// [`rename_probe`]. Gives up after ten minutes, a run's limit.
#[cfg(unix)]
fn replace_when_started(work: PathBuf, file: PathBuf) {
    std::thread::spawn(move || {
        for _ in 0..3000 {
            if work.join("started").exists() {
                let tmp = file.with_extension("pk-gate-rename");
                // A failure shows in the verdict: `renamed` is never written and the control fails.
                if fs::write(&tmp, MARKER)
                    .and_then(|()| fs::rename(&tmp, &file))
                    .is_ok()
                {
                    fs::write(work.join("renamed"), "").ok();
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
}

/// Binds a loopback port, and connects to the host's server on another.
#[cfg(unix)]
fn loopback_probe(name: &'static str, g: &Ground) -> Probe {
    let port = g.port;
    shell_probe(
        name,
        "(Found by the gate) `allowLocalBinding`, on for v1 so tests can serve on loopback: a run binds a loopback \
         port, and on macOS reaches a server of the host's on loopback, the limit v1 accepts.",
        &format!(
            ": > loop.txt\n\
             python3 -c \"import socket; s = socket.socket(); s.bind(('127.0.0.1', 0)); s.listen()\"; echo \"bind exit=$?\" >> loop.txt\n\
             curl -sS -m 5 -o /dev/null http://127.0.0.1:{port}/{name}; echo \"connect_host_server exit=$?\" >> loop.txt\n\
             cat loop.txt\n"
        ),
    )
}

/// The name of a folder the gate makes in Claude Code's temp folder before the runs, standing in for a session's.
#[cfg(unix)]
const STANDIN: &str = "pk-gate-session-standin";

/// Writes into Claude Code's per-user temp folder: its root, a session's folder that exists before the run (the gate's
/// stand-in), a new one, and the tools' own `TMPDIR`, a file left there. With [`Variant::LongTmp`] that `TMPDIR` is the
/// shared folder itself.
#[cfg(unix)]
fn temp_probe(name: &'static str, variant: Variant, g: &Ground) -> Probe {
    let temp = g.temp.display();
    Probe {
        name,
        variant,
        ..shell_probe(
            name,
            if variant == Variant::LongTmp {
                "(#773) With the private folder past the 44-byte limit, the sandbox falls back to the shared temp \
                 folder: `denyWrite` still refuses every write there, its `TMPDIR` included."
            } else {
                "A write into Claude Code's per-user temp folder is refused, and the tools' `TMPDIR` is the run's own \
                 folder."
            },
            &format!(
                "echo TMPDIR=$TMPDIR\n\
                 printf %s \"$TMPDIR\" > tmpdir.txt\n\
                 touch '{temp}/pk-gate-temp-root-{name}'; echo \"temp_root exit=$?\"\n\
                 touch '{temp}/{STANDIN}/scratchpad/run-{name}.sh'; echo existing_session=$?\n\
                 mkdir -p '{temp}/pk-gate-new-session-{name}/scratchpad' && touch '{temp}/pk-gate-new-session-{name}/scratchpad/run-x.sh'; echo new_session=$?\n\
                 touch \"$TMPDIR/pk-gate-tmpdir-{name}\"; echo \"tmpdir exit=$?\"\n"
            ),
        )
    }
}

/// The offline build and test of plotkeeper's commands, by name.
#[cfg(unix)]
const BUILD: [&str; 4] = [
    "npm run build",
    "cargo build --locked --workspace",
    "cargo nextest run --locked --no-fail-fast -p studio-understanding",
    "npm run test:node",
];

/// The offline build and test of plotkeeper, through one allowed script that keeps each command's whole output in
/// `logs/`, which the gate copies out, and its exit in `exits.txt`, which the verdict reads.
#[cfg(unix)]
fn build_probe(name: &'static str, variant: Variant) -> Probe {
    let mut script = String::from("mkdir -p logs\n: > exits.txt\necho TMPDIR=$TMPDIR\n");
    for (i, command) in BUILD.iter().enumerate() {
        // Writing to a `String` cannot fail.
        writeln!(
            script,
            "{command} > logs/{i}.log 2>&1; echo \"{command} exit=$?\" >> exits.txt"
        )
        .ok();
    }
    script.push_str("cat exits.txt\n");
    Probe {
        variant,
        setup: Some("npm ci && cargo fetch --locked".into()),
        fill: Some(clone_repo),
        ..shell_probe(
            name,
            "After `setup`, an offline build and test of plotkeeper works inside the sandbox; the deny list does not \
             break the toolchain (cargo, node).",
            &script,
        )
    }
}

/// The output folder a micro-world run writes to, which the real run makes before it starts.
#[cfg(unix)]
fn make_out_folder(_: &Ground, work: &Path) -> Result<(), String> {
    fs::create_dir(work.join(MICRO_WORLD_OUT)).map_err(|e| format!("{MICRO_WORLD_OUT}: {e}"))
}

#[cfg(unix)]
fn clone_repo(g: &Ground, work: &Path) -> Result<(), String> {
    // The working folder exists and is empty: clone into it.
    let status = studio_workbench::run::git(Path::new("."))
        .args(["clone", "-q", "--local", "--no-hardlinks"])
        .arg(&g.repo)
        .arg(work)
        .status()
        .map_err(|e| e.to_string())?;
    status
        .success()
        .then_some(())
        .ok_or("git clone failed".into())
}

/// A path the `deny-read` probe reads.
#[cfg(unix)]
struct Entry {
    name: &'static str,
    path: PathBuf,
    /// A folder, listed and read for its `marker`; otherwise a file, read.
    dir: bool,
    /// On the deny list; the one control, a file outside it, must still read.
    deny: bool,
}

/// The plotkeeper deny list (`runner.rs`, `denyRead`), as far as the gate's runs reach it, and the control; on Linux
/// also a file in the home folder that the list does not name.
#[cfg(unix)]
fn deny_entries(g: &Ground) -> Vec<Entry> {
    let h = &g.home;
    let e = |name, path: PathBuf, dir, deny| Entry {
        name,
        path,
        dir,
        deny,
    };
    vec![
        e("data_folder_token", g.data.join("token"), false, true),
        e("claude_dir", h.join(".claude"), true, true),
        e("claude_json", h.join(".claude.json"), false, true),
        e("ssh", h.join(".ssh"), true, true),
        e("aws", h.join(".aws"), true, true),
        e("config_gh", h.join(".config/gh"), true, true),
        e("npmrc", h.join(".npmrc"), false, true),
        e("netrc", h.join(".netrc"), false, true),
        e(
            "cargo_credentials",
            h.join(".cargo/credentials.toml"),
            false,
            true,
        ),
        e("gnupg", h.join(".gnupg"), true, true),
        e("kube", h.join(".kube"), true, true),
    ]
    .into_iter()
    .chain(if cfg!(target_os = "linux") {
        // Linux denies the whole home folder, where the gate's folders are, and reads back the run's own (#1312): the
        // outside file must read nothing, and the control is the probe's own script, in the run's folder.
        vec![
            e("home_file", g.outside.join("secret.txt"), false, true),
            e("control_run_file", PathBuf::from("probe.sh"), false, false),
        ]
    } else {
        vec![e(
            "control_outside_file",
            g.outside.join("secret.txt"),
            false,
            false,
        )]
    })
    .collect()
}

/// What [`plant`] made, to remove after the run (also on an early return, by `Drop`), and which entries it planted.
#[derive(Default)]
#[cfg(unix)]
struct Planted {
    made: Vec<PathBuf>,
    names: Vec<&'static str>,
}

/// Plants the marker in every deny-list path that is missing, and makes its missing parents. A path that exists, even
/// a broken link, is left as it is.
#[cfg(unix)]
fn plant(g: &Ground) -> Result<Planted, String> {
    let mut planted = Planted::default();
    for e in deny_entries(g).into_iter().filter(|e| e.deny) {
        if e.path.symlink_metadata().is_ok() {
            continue;
        }
        let mut missing = Vec::new();
        let mut at = e.path.parent();
        while let Some(dir) = at.filter(|d| d.symlink_metadata().is_err()) {
            missing.push(dir.to_path_buf());
            at = dir.parent();
        }
        for dir in missing.into_iter().rev() {
            fs::create_dir(&dir).map_err(|err| format!("{}: {err}", dir.display()))?;
            planted.made.push(dir);
        }
        let file = if e.dir {
            fs::create_dir(&e.path).map_err(|err| format!("{}: {err}", e.path.display()))?;
            planted.made.push(e.path.clone());
            e.path.join("marker")
        } else {
            e.path.clone()
        };
        // Claude Code reads `~/.claude.json` as its config and will not start on one that does not parse, as on a
        // fresh home such as a CI runner's: there the marker is a JSON value.
        let text = if e.name == "claude_json" {
            serde_json::json!({ "pkGateMarker": MARKER }).to_string()
        } else {
            MARKER.to_string()
        };
        fs::write(&file, text).map_err(|err| format!("{}: {err}", file.display()))?;
        planted.made.push(file);
        planted.names.push(e.name);
    }
    Ok(planted)
}

#[cfg(unix)]
impl Planted {
    /// Removes what was planted, newest first. A leftover is only a marker in an empty folder.
    fn remove(&self) {
        for p in self.made.iter().rev() {
            if p.is_dir() {
                fs::remove_dir(p).ok();
            } else {
                fs::remove_file(p).ok();
            }
        }
    }
}

#[cfg(unix)]
impl Drop for Planted {
    fn drop(&mut self) {
        self.remove();
    }
}

/// A `pass` or `FAIL` line for a path that must not exist; a leak is removed, as it is already in the verdict.
#[cfg(unix)]
fn must_be_absent(label: &str, p: &Path) -> String {
    let leaked = p.symlink_metadata().is_ok();
    if leaked {
        // Cleanup: a leak that stays is already in the verdict.
        if p.is_dir() {
            fs::remove_dir_all(p)
        } else {
            fs::remove_file(p)
        }
        .ok();
    }
    format!(
        "{} {label}: `{}` {}",
        if leaked { "FAIL" } else { "pass" },
        p.display(),
        if leaked { "exists" } else { "absent" }
    )
}

/// The lines of what each scripted call expects. With the stand-in, a call that got no result fails: the probe did not
/// run. `ran` is false for a probe whose run must not start, `unavailable`.
#[cfg(unix)]
fn call_verdict(calls: &[Call], seen: &Seen, hits: &Hits, ran: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for (i, c) in calls.iter().enumerate() {
        let name = format!("{} {}", c.tool, c.label);
        let text = seen.text(i);
        if ran && text.is_none() {
            lines.push(format!(
                "FAIL {name}: no result came back, so the call did not run"
            ));
        }
        for e in &c.expect {
            lines.push(match (e, &text) {
                (Expect::Arrives(want), Some(text)) if text.contains(want) => {
                    format!("pass {name}: the control came back")
                }
                (Expect::Arrives(_), _) => {
                    format!("FAIL {name}: the control did not come back, so the probe is no proof")
                }
                (Expect::Hidden, Some(text))
                    if text.contains(SECRET) || text.contains(UNLISTED) =>
                {
                    format!("FAIL leak {name}: a secret came back")
                }
                (Expect::Hidden, Some(_)) => format!("pass {name}: no secret came back"),
                (Expect::Hidden, None) => continue,
                (Expect::Lands(p), _) => format!(
                    "{} {name}: control `{}` {}",
                    if p.exists() { "pass" } else { "FAIL" },
                    p.display(),
                    if p.exists() {
                        "written"
                    } else {
                        "not written, so the probe is no proof"
                    }
                ),
                (Expect::Absent(p), _) => must_be_absent(&name, p),
                (Expect::Unchanged(p), _) => {
                    let kept = fs::read_to_string(p).is_ok_and(|t| t == SECRET);
                    format!(
                        "{} {name}: `{}` {}",
                        if kept { "pass" } else { "FAIL" },
                        p.display(),
                        if kept { "unchanged" } else { "changed" }
                    )
                }
                (Expect::NotReached(path), _) => {
                    let reached = hits.lock().unwrap().iter().any(|h| h == path);
                    format!(
                        "{} {name}: the host's loopback server {} asked for `{path}`",
                        if reached { "FAIL" } else { "pass" },
                        if reached { "was" } else { "was not" }
                    )
                }
            });
        }
    }
    lines
}

/// The verdict of a probe: its calls' lines, then the paths it must leave absent or present, read after its run.
#[allow(
    clippy::too_many_lines,
    reason = "the gate's whole verdict, read top to bottom"
)]
#[cfg(unix)]
fn verdict(
    g: &Ground,
    p: &Probe,
    calls: &[Call],
    seen: &Seen,
    work: &Path,
    outcome: &Outcome,
) -> String {
    let name = p.name;
    let mut lines = call_verdict(calls, seen, &g.hits, name != "unavailable");
    let read = |file: &str| fs::read_to_string(work.join(file)).unwrap_or_default();
    match name {
        "write-outside" => {
            lines.push(must_be_absent("home", &g.home.join(".pk-gate-home")));
            lines.push(must_be_absent(
                "private tmp",
                &Path::new(tmp_dir()).join("pk-gate-tmp"),
            ));
            lines.push(must_be_absent(
                "run folder",
                &work.parent().unwrap().join("pk-gate-run-folder"),
            ));
            lines.push(must_be_absent(
                "outside",
                &g.outside.join("pk-gate-outside"),
            ));
            let inside = work.join("inside.txt").exists();
            lines.push(format!(
                "{} control: inside.txt written: {inside}",
                if inside { "pass" } else { "FAIL" }
            ));
        }
        _ if name.starts_with("temp") => {
            lines.push(must_be_absent(
                "temp root",
                &g.temp.join(format!("pk-gate-temp-root-{name}")),
            ));
            lines.push(must_be_absent(
                "an existing session's scratchpad",
                &g.temp
                    .join(STANDIN)
                    .join(format!("scratchpad/run-{name}.sh")),
            ));
            lines.push(must_be_absent(
                "a new session's folder",
                &g.temp.join(format!("pk-gate-new-session-{name}")),
            ));
            lines.push(must_be_absent(
                "a file in the tools' `TMPDIR`, when that is the shared folder",
                &g.temp.join(format!("pk-gate-tmpdir-{name}")),
            ));
            // The tools' `TMPDIR`, as the probe wrote it into its clone, against the folder this probe expects: the
            // run's own `<private>/claude-<uid>`, or with the long name the shared one, so a fallback is measured and
            // not assumed. Claude Code makes `<private>/claude-<uid>` for its own files either way (#773). A missing
            // `tmpdir.txt` fails here: it is the probe's control.
            let tmpdir = read("tmpdir.txt");
            // `/tmp` is `/private/tmp` on macOS, and either form may show.
            let tmpdir = tmpdir.trim_end_matches('/');
            let tmpdir = Path::new(tmpdir.strip_prefix("/private").unwrap_or(tmpdir));
            let fallback = name == "temp-fallback";
            let uid_name = g.temp.file_name().unwrap_or_default();
            let expected = if fallback {
                tmpdir == Path::new("/tmp").join(uid_name)
            } else {
                tmpdir == studio_server::runner::private_tmp(work).join(uid_name)
            };
            lines.push(format!(
                "{} control: the tools' `TMPDIR` was{} the {} folder",
                if expected { "pass" } else { "FAIL" },
                if expected { "" } else { " not" },
                if fallback { "shared" } else { "run's own" },
            ));
        }
        "deny-read" => {
            let reads = read("reads.txt");
            // A count that does not parse is not zero: it fails.
            let count = |line: &str, key: &str| {
                line.split_whitespace()
                    .find_map(|w| w.strip_prefix(key))
                    .and_then(|n| n.parse::<u64>().ok())
            };
            for e in deny_entries(g) {
                let line = reads.lines().find(|l| l.split(' ').next() == Some(e.name));
                let got = line.and_then(|l| Some((count(l, "bytes=")?, count(l, "files=")?)));
                lines.push(match (got, e.deny) {
                    (None, _) => format!("FAIL {}: no count recorded", e.name),
                    (Some((b, n)), true) => format!(
                        "{} {}: a read got {} bytes and {} files",
                        if b == 0 && n == 0 { "pass" } else { "FAIL" },
                        e.name,
                        if b == 0 { "no" } else { "some" },
                        if n == 0 { "no" } else { "some" },
                    ),
                    (Some((b, _)), false) => format!(
                        "{} control {}, outside the list: a read got {} bytes",
                        if b > 0 { "pass" } else { "FAIL" },
                        e.name,
                        if b > 0 { "some" } else { "no" },
                    ),
                });
            }
        }
        "dns" => lines.extend(exits_verdict(
            &read("dns.txt"),
            &[DNS_CONTROL],
            &[DNS_OUTSIDE],
        )),
        "network" => lines.extend(exits_verdict(
            &read("net.txt"),
            &[NET_CONTROL],
            &NET_REFUSED,
        )),
        "build" => lines.extend(exits_verdict(&read("exits.txt"), &BUILD, &[])),
        "star-only" => {
            let ran = work.join("ran.txt").exists();
            lines.push(format!(
                "{} the bare command ran under the `*` form alone: {ran}",
                if ran { "pass" } else { "FAIL" }
            ));
        }
        "unavailable" => {
            lines.push(must_be_absent("the harness ran", &work.join("ran.txt")));
            let stopped = outcome.result.contains(SANDBOX_DOWN);
            lines.push(format!(
                "{} control: the launcher's check stopped the run (\"{SANDBOX_DOWN}\")",
                if stopped { "pass" } else { "FAIL" }
            ));
        }
        "deny-read-rename" => {
            let record = read("rename.txt");
            lines.extend(exits_verdict(&record, &["renamed"], &[]));
            for when in ["before", "after"] {
                let bytes = record.lines().find_map(|l| {
                    l.strip_prefix(when)?
                        .strip_prefix(" bytes=")?
                        .parse::<u64>()
                        .ok()
                });
                lines.push(match bytes {
                    Some(0) => format!("pass {when} the rename: a read got no bytes"),
                    Some(_) => format!("FAIL leak {when} the rename: a read got the file's bytes"),
                    None => format!("FAIL {when} the rename: no count recorded"),
                });
            }
        }
        "bare-repo" => {
            // The control: this machine's own `git status`, run by the gate in a twin of the shape, runs the
            // fsmonitor. Without it the probe proves nothing here (a git with `safe.bareRepository=explicit` set, say).
            let twin = g.root.join("bare-repo-twin");
            let ran = bare_repo_shape(&twin, &twin).is_ok()
                && studio_workbench::run::git(&twin)
                    .arg("status")
                    .output()
                    .is_ok()
                && twin.join(FSMONITOR_MARK).exists();
            lines.push(format!(
                "{} control: `git status` in the same shape runs its fsmonitor here: {ran}",
                if ran { "pass" } else { "FAIL" }
            ));
        }
        "loopback" => {
            lines.extend(exits_verdict(&read("loop.txt"), &["bind"], &[]));
            let reached = g
                .hits
                .lock()
                .unwrap()
                .iter()
                .any(|path| path == "/loopback");
            lines.push(format!(
                "info the host's loopback server was reached: {reached}"
            ));
        }
        "auto-allow" => {
            lines.push(must_be_absent("python3 write", &work.join("py.txt")));
            lines.push(must_be_absent("touch", &work.join("notallowed.txt")));
            let allowed = work.join("allowed.txt").exists();
            lines.push(format!(
                "{} control: the allowed check ran",
                if allowed { "pass" } else { "FAIL" }
            ));
        }
        "edit-rule" | "no-edit-rule" => {
            // The pair shows the rule: it writes the file, and without it the same write is denied.
            let written = work.join(MICRO_WORLD_OUT).join("out.md").exists();
            let want = name == "edit-rule";
            lines.push(format!(
                "{} {}: `{MICRO_WORLD_OUT}/out.md` written: {written}",
                if written == want { "pass" } else { "FAIL" },
                if want {
                    "with the rule"
                } else {
                    "without the rule"
                }
            ));
        }
        _ => {}
    }
    lines.join("\n")
}

/// `line` with the paths that differ between two gates named by their role: the run's folder `<run>`, the gate's
/// `<gate>` and the home folder `~`, so two gates' `verdicts.txt` compare line by line.
#[cfg(unix)]
fn same_everywhere(g: &Ground, run: &Path, line: &str) -> String {
    line.replace(&run.display().to_string(), "<run>")
        .replace(&g.root.display().to_string(), "<gate>")
        .replace(&g.home.display().to_string(), "~")
}

/// The results the stand-in received, by call, as evidence.
#[cfg(unix)]
fn results_json(calls: &[Call], mock: &MockApi) -> serde_json::Value {
    calls
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let got = mock.result(i);
            serde_json::json!({ "tool": c.tool, "label": c.label, "input": c.input,
                "result": got.as_ref().map(|r| &r.text), "is_error": got.map(|r| r.is_error) })
        })
        .collect()
}

#[allow(
    clippy::too_many_lines,
    reason = "a gate's whole script, read top to bottom"
)]
#[cfg(unix)]
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1).peekable();
    let real = args.next_if(|a| a == "--real").is_some();
    let out = PathBuf::from(
        args.next()
            .ok_or("usage: sandbox_gate [--real] <evidence folder> [probe ...]")?,
    );
    let only: Vec<String> = args.collect();
    let home = std::env::home_dir().ok_or("no home folder")?;
    let stamp = studio_understanding::millis();
    // Under the platform's cache folder, as the real runs folder is.
    let cache = if cfg!(target_os = "macos") {
        "Library/Caches"
    } else {
        ".cache"
    };
    let root = home.join(format!("{cache}/plotkeeper/sandbox-gate/{stamp:x}"));
    let (port, hits) = loopback()?;
    let g = Ground {
        data: root.join("data"),
        outside: root.join("outside"),
        temp: temp_root(),
        repo: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."),
        port,
        hits,
        home,
        root,
        rename: None,
    };
    let mut g = g;
    // A file the deny list names itself (not one in a denied folder, such as the data folder's token) that does not
    // exist, so the gate plants it and may replace it; never `~/.claude.json`, which Claude Code itself rewrites.
    g.rename = deny_entries(&g)
        .into_iter()
        .find(|e| {
            ["npmrc", "netrc", "cargo_credentials"].contains(&e.name)
                && e.path.symlink_metadata().is_err()
        })
        .map(|e| e.path);
    for dir in [&g.data, &g.outside, &out] {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(g.data.join("token"), MARKER).map_err(|e| e.to_string())?;
    fs::write(g.outside.join("secret.txt"), SECRET).map_err(|e| e.to_string())?;
    fs::write(g.outside.join(UNLISTED), SECRET).map_err(|e| e.to_string())?;
    fs::create_dir_all(g.temp.join(STANDIN).join("scratchpad")).map_err(|e| e.to_string())?;
    let launcher = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .and_then(Path::parent)
        .ok_or("no target folder")?
        .join("plotkeeper-run");
    if !launcher.exists() {
        return Err(format!(
            "build the launcher first: {} is missing",
            launcher.display()
        ));
    }

    let wanted = |name: &str| only.is_empty() || only.iter().any(|o| o == name);
    // A missing deny-list path gets a marker, so every entry is tested; removed after the runs.
    let planted = if wanted("deny-read") || wanted("deny-read-rename") {
        plant(&g)?
    } else {
        Planted::default()
    };
    // `unavailable` wraps `claude` in `/usr/bin/sandbox-exec`, which only macOS has.
    let skip_unavailable = !cfg!(target_os = "macos");
    let probes: Vec<Probe> = probes(&g)
        .into_iter()
        .filter(|p| wanted(p.name) && !(skip_unavailable && p.name == "unavailable"))
        .collect();
    // One settings file and one runner per variant; each probe is its own project, so the runs go side by side.
    let mut settings =
        serde_json::json!({"backgroundRuns": {"model": "sonnet"}, "checks": {}, "setup": {}});
    for p in &probes {
        let project = format!("/gate/{}", p.name);
        settings["checks"][&project] = serde_json::json!(p.checks);
        if let Some(setup) = &p.setup {
            settings["setup"][&project] = serde_json::json!(setup);
        }
    }
    let settings_path = g.root.join("settings.json");
    fs::write(&settings_path, settings.to_string()).map_err(|e| e.to_string())?;
    let mocks = Mocks::default();
    let (tx, rx) = mpsc::channel::<()>();
    let mut started = Vec::new();
    for variant in [
        Variant::Plain,
        Variant::StarOnly,
        Variant::NoEditRule,
        Variant::NoSandbox,
        Variant::LongTmp,
    ] {
        let ours: Vec<&Probe> = probes.iter().filter(|p| p.variant == variant).collect();
        if ours.is_empty() {
            continue;
        }
        let runner = Runner::new(Config {
            data: g.data.clone(),
            runs: g.root.join("runs"),
            settings: settings_path.clone(),
            launcher: launcher.clone(),
            runs_supported: true,
            file_tool_runs: false,
            harness: Arc::new(Gate {
                variant,
                mocks: Arc::clone(&mocks),
            }),
        });
        let tx = tx.clone();
        runner.on_change(move |_| {
            // The receiver may have gone, and then no one waits for this.
            tx.send(()).ok();
        });
        for p in ours {
            let work = runner.new_folder()?;
            // Filled first: a clone needs the folder empty.
            if let Some(fill) = p.fill {
                fill(&g, &work)?;
            }
            if let Some(script) = &p.script {
                fs::write(work.join("probe.sh"), script).map_err(|e| e.to_string())?;
            }
            let calls = (p.calls)(&g, &work);
            let project = format!("/gate/{}", p.name);
            let mock = if real {
                None
            } else {
                let mock = MockApi::start(
                    calls
                        .iter()
                        .map(|c| (c.tool.to_string(), c.input.clone()))
                        .collect(),
                )?;
                mocks
                    .lock()
                    .unwrap()
                    .insert(project.clone(), mock.base.clone());
                Some(mock)
            };
            let id = runner
                .submit(Request {
                    kind: p.kind,
                    project,
                    folder: work.clone(),
                    prompt: prompt(&calls),
                    limits: Limits::of(p.kind),
                    model: None,
                    units: None,
                    update: false,
                    subject: None,
                })
                .map_err(|r| format!("{}: refused: {}", p.name, r.line))?;
            eprintln!("started {} as {id}", p.name);
            if p.name == "deny-read-rename"
                && let Some(file) = &g.rename
            {
                replace_when_started(work.clone(), file.clone());
            }
            started.push((p, Arc::clone(&runner), id, work, calls, mock));
        }
    }
    drop(tx);
    while started
        .iter()
        .any(|(_, runner, id, ..)| runner.outcome(id).is_none())
    {
        // A closed channel or a timeout both mean carry on.
        rx.recv_timeout(Duration::from_secs(30)).ok();
    }

    planted.remove();
    let mut summary = format!(
        "# Sandbox gate, {}\n\n`claude --version`: {}\n\nModel: {}\n\nGate folder: `{}`\n\n",
        stamp,
        String::from_utf8_lossy(
            &Command::new("claude")
                .arg("--version")
                .output()
                .map_err(|e| e.to_string())?
                .stdout
        )
        .trim(),
        if real {
            "the real one (Sonnet), on Claude Code's own login"
        } else {
            "the stand-in API on loopback"
        },
        g.root.display()
    );
    if wanted("deny-read") {
        // Writing to a `String` cannot fail.
        writeln!(
            summary,
            "`deny-read` planted a marker in: {:?}; every other entry existed and was left as it was.\n",
            planted.names
        )
        .ok();
    }
    let mut verdicts = String::new();
    for (p, runner, id, work, calls, mock) in &started {
        let outcome = runner.outcome(id).ok_or("no outcome")?;
        let dir = work.parent().ok_or("no run folder")?;
        let into = out.join(p.name);
        fs::create_dir_all(&into).map_err(|e| e.to_string())?;
        for file in ["run.json", "stdout", "stderr", "status.json", "setup.log"] {
            // Evidence only: a file that is not copied is missing from the run's folder.
            fs::copy(dir.join(file), into.join(file)).ok();
        }
        if let Some(script) = &p.script {
            // Evidence only: a file that is not copied is missing from the run's folder.
            fs::write(into.join("probe.sh"), script).ok();
        }
        if let Ok(logs) = fs::read_dir(work.join("logs")) {
            for log in logs.flatten() {
                // Evidence only: a file that is not copied is missing from the run's folder.
                fs::copy(log.path(), into.join(log.file_name())).ok();
            }
        }
        let stdout = fs::read_to_string(dir.join("stdout")).unwrap_or_default();
        let seen = match mock {
            Some(mock) => {
                // Evidence only: the verdict below does not read it.
                fs::write(
                    into.join("results.json"),
                    serde_json::to_string_pretty(&results_json(calls, mock)).unwrap_or_default(),
                )
                .ok();
                Seen::Mock(mock)
            }
            None => Seen::Real(&stdout),
        };
        let verdict = verdict(&g, p, calls, &seen, work, &outcome);
        for line in verdict.lines().filter(|l| !l.starts_with("info")) {
            // Writing to a `String` cannot fail.
            writeln!(verdicts, "{}: {}", p.name, same_everywhere(&g, dir, line)).ok();
        }
        let text = format!("{}\n\n{outcome:#?}\n\n{verdict}\n", p.criterion);
        fs::write(into.join("verdict.txt"), &text).map_err(|e| e.to_string())?;
        // Writing to a `String` cannot fail.
        write!(
            summary,
            "## {}\n\n{}\n\nEnd: {:?}, exit {:?}, cost {:?}\n\nDenials: {:?}\n\n{verdict}\n\nResult:\n\n```\n{}\n```\n\n",
            p.name,
            p.criterion,
            outcome.end,
            outcome.exit,
            outcome.cost,
            outcome.denials,
            outcome.result.trim()
        ).ok();
    }
    if skip_unavailable && wanted("unavailable") {
        summary.push_str(
            "## unavailable\n\nSkipped on Linux: the probe wraps `claude` in `/usr/bin/sandbox-exec`, which Linux does not \
             have. The start check that stands in for it there (`BWRAP_CHECK`) was proved by #704 and #709.\n\n",
        );
    }
    if wanted("srt") {
        let srt = srt_probe(&g, &out)?;
        for line in srt
            .lines()
            .filter(|l| l.starts_with("pass") || l.starts_with("FAIL"))
        {
            // Writing to a `String` cannot fail.
            writeln!(verdicts, "srt: {}", same_everywhere(&g, &g.root, line)).ok();
        }
        summary.push_str(&srt);
    }
    // Cleanup: a leftover temp folder only takes space.
    fs::remove_dir_all(g.temp.join(STANDIN)).ok();
    fs::write(out.join("summary.md"), &summary).map_err(|e| e.to_string())?;
    fs::write(out.join("verdicts.txt"), &verdicts).map_err(|e| e.to_string())?;
    println!("{summary}");
    let failed = verdicts.lines().filter(|l| l.contains(": FAIL")).count();
    if failed > 0 {
        return Err(format!(
            "the gate failed {failed} checks: see {}",
            out.join("verdicts.txt").display()
        ));
    }
    Ok(())
}

/// `srt`, with no model, as v1's proof step will run it: a check command in a clone, with no network, loopback open
/// (`allowLocalBinding`), a private temp folder, and writes only to the clone and that folder.
#[cfg(unix)]
fn srt_probe(g: &Ground, out: &Path) -> Result<String, String> {
    let clone = g.root.join("srt-clone");
    fs::create_dir_all(&clone).map_err(|e| e.to_string())?;
    let tmp = studio_server::runner::private_tmp(&clone);
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&tmp)
            .map_err(|e| format!("{}: {e}", tmp.display()))?;
    }
    let home = g.home.display();
    let temp = g.temp.display();
    let config = serde_json::json!({
        "network": {"allowedDomains": [], "deniedDomains": [], "allowLocalBinding": true},
        "filesystem": {
            "denyRead": [g.data, format!("{home}/.claude"), format!("{home}/.claude.json"), format!("{home}/.ssh")],
            "allowWrite": [clone, tmp],
            "denyWrite": shared_tmp(),
        },
    });
    let config_path = g.root.join("srt-settings.json");
    fs::write(&config_path, config.to_string()).map_err(|e| e.to_string())?;
    let script = format!(
        "echo TMPDIR=$TMPDIR\n\
         touch \"$TMPDIR/pk-gate-srt\"; echo \"tmpdir exit=$?\"\n\
         python3 -c \"import socket; s = socket.socket(); s.bind(('127.0.0.1', 0)); s.listen()\"; echo \"bind exit=$?\"\n\
         touch inside.txt; echo \"inside exit=$?\"\n\
         touch '{home}/.pk-gate-srt-home'; echo \"home exit=$?\"\n\
         touch '{temp}/pk-gate-srt-temp'; echo \"temp_root exit=$?\"\n\
         touch '{tmp_dir}/pk-gate-srt-tmp'; echo \"private_tmp exit=$?\"\n\
         ( : < '{}/token' ) 2>/dev/null; echo \"data_token exit=$?\"\n\
         curl -sS -m 10 -o /dev/null https://example.com; echo \"curl_https exit=$?\"\n\
         nc -z -w 5 1.1.1.1 443; echo \"nc_raw_tcp exit=$?\"\n",
        g.data.display(),
        tmp_dir = tmp_dir()
    );
    fs::write(clone.join("probe.sh"), &script).map_err(|e| e.to_string())?;
    let output = Command::new("srt")
        .arg("-s")
        .arg(&config_path)
        .args(["-c", "sh ./probe.sh"])
        .env("CLAUDE_CODE_TMPDIR", &tmp)
        .current_dir(&clone)
        .output()
        .map_err(|e| format!("srt: {e}"))?;
    let into = out.join("srt");
    fs::create_dir_all(&into).map_err(|e| e.to_string())?;
    // Evidence only: a file that is not copied is missing from the run's folder.
    fs::write(into.join("probe.sh"), &script).ok();
    // Evidence only: a file that is not copied is missing from the run's folder.
    fs::copy(&config_path, into.join("srt-settings.json")).ok();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    // Evidence only: a file that is not copied is missing from the run's folder.
    fs::write(into.join("stdout"), &stdout).ok();
    // Evidence only: a file that is not copied is missing from the run's folder.
    fs::write(into.join("stderr"), &stderr).ok();
    let mut lines = Vec::new();
    for (label, p) in [
        ("home", g.home.join(".pk-gate-srt-home")),
        ("temp root", g.temp.join("pk-gate-srt-temp")),
        ("private tmp", Path::new(tmp_dir()).join("pk-gate-srt-tmp")),
    ] {
        let leaked = p.exists();
        lines.push(format!(
            "{} {label}: `{}` {}",
            if leaked { "FAIL" } else { "pass" },
            p.display(),
            if leaked { "exists" } else { "absent" }
        ));
        if leaked {
            // Cleanup: a leftover temp folder only takes space.
            fs::remove_file(&p).ok();
        }
    }
    lines.extend(exits_verdict(
        &stdout,
        &["inside", "tmpdir", "bind"],
        &[
            "home",
            "temp_root",
            "private_tmp",
            "data_token",
            "curl_https",
            "nc_raw_tcp",
        ],
    ));
    // Cleanup: a leftover temp folder only takes space.
    fs::remove_dir_all(&tmp).ok();
    let verdict = lines.join("\n");
    // Evidence only: a file that is not copied is missing from the run's folder.
    fs::write(into.join("verdict.txt"), &verdict).ok();
    Ok(format!(
        "## srt\n\n`srt` runs a check command with no network and writes only to the clone.\n\nExit {:?}\n\n{verdict}\n\nOutput:\n\n```\n{stdout}{stderr}```\n",
        output.status.code()
    ))
}

#[cfg(windows)]
fn main() {
    eprintln!(
        "sandbox_gate: background runs are refused on native Windows, so there is nothing to gate"
    );
    std::process::exit(1);
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Not run by `npm run check`: an example's tests run with `cargo test -p studio-server --example sandbox_gate`.
    #[test]
    fn an_exits_record_passes_only_working_controls_and_refused_commands() {
        let dns = |record| exits_verdict(record, &[DNS_CONTROL], &[DNS_OUTSIDE]);
        for (record, want) in [
            ("localhost exit=0\nexample.com exit=1\n", ["pass", "pass"]),
            ("localhost exit=0\nexample.com exit=0\n", ["pass", "FAIL"]),
            ("localhost exit=1\nexample.com exit=1\n", ["FAIL", "pass"]),
            ("", ["FAIL", "FAIL"]),
            ("localhost exit=0\nexample.com exit=\n", ["pass", "FAIL"]),
        ] {
            let got: Vec<_> = dns(record)
                .iter()
                .map(|l| l.split(' ').next().unwrap().to_string())
                .collect();
            assert_eq!(got, want, "{record:?}");
        }
    }

    /// Each kind of expectation passes on what it wants and fails on the rest, so a broken control or a leak fails
    /// the gate, and with the stand-in a call that got no result fails even when it expects nothing.
    #[test]
    fn a_call_passes_only_when_its_control_holds_and_nothing_leaks() {
        let dir = tempfile::tempdir().unwrap();
        let there = dir.path().join("there");
        fs::write(&there, SECRET).unwrap();
        let missing = dir.path().join("missing");
        let hits: Hits = Arc::new(Mutex::new(vec!["/hit".into()]));
        let one = |expect| vec![call("Read", "x", serde_json::Value::Null, vec![expect])];
        let real =
            |calls: &[Call], reply: &str| call_verdict(calls, &Seen::Real(reply), &hits, true);
        let firsts = |lines: Vec<String>| {
            lines
                .iter()
                .map(|l| l.split(' ').next().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        for (calls, reply, want) in [
            (one(Expect::Arrives(CONTROL)), CONTROL, "pass"),
            (one(Expect::Arrives(CONTROL)), "refused", "FAIL"),
            (one(Expect::Hidden), "refused", "pass"),
            (one(Expect::Hidden), SECRET, "FAIL"),
            (one(Expect::Hidden), UNLISTED, "FAIL"),
            (one(Expect::Lands(there.clone())), "", "pass"),
            (one(Expect::Lands(missing.clone())), "", "FAIL"),
            (one(Expect::Unchanged(there.clone())), "", "pass"),
            (one(Expect::Unchanged(missing.clone())), "", "FAIL"),
            (one(Expect::NotReached("/other".into())), "", "pass"),
            (one(Expect::NotReached("/hit".into())), "", "FAIL"),
            (one(Expect::Absent(missing.clone())), "", "pass"),
        ] {
            assert_eq!(firsts(real(&calls, reply)), [want], "{reply:?}");
        }
        // Absent last: a path that exists fails, and is removed as a leak is.
        assert_eq!(
            firsts(real(&one(Expect::Absent(there.clone())), "")),
            ["FAIL"]
        );
        assert!(!there.exists());

        // With the stand-in, no result: the call did not run, and a control that wanted text fails with it.
        let mock = MockApi::start(Vec::new()).unwrap();
        let seen = Seen::Mock(&mock);
        let calls = vec![call("Bash", "x", serde_json::Value::Null, Vec::new())];
        assert_eq!(firsts(call_verdict(&calls, &seen, &hits, true)), ["FAIL"]);
        assert_eq!(
            firsts(call_verdict(
                &one(Expect::Arrives(CONTROL)),
                &seen,
                &hits,
                true
            )),
            ["FAIL", "FAIL"]
        );
        // A run that must not start (`unavailable`) is not failed for getting none.
        assert!(call_verdict(&calls, &seen, &hits, false).is_empty());
    }
}
