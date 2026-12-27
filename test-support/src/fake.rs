//! A fake program for tests: the running test binary, hard-linked (or copied, where a link
//! cannot be made) under another name, with a behaviour file beside it. Started under that
//! name, the binary finds the behaviour file before the test harness's `main`, acts it out and
//! exits. It needs no shell, Python or Node, so it runs the same on every platform.

use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

/// What a fake does when it is called.
#[derive(Clone, Debug, Default)]
pub struct Behaviour {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
    /// How long it waits, after printing, before it exits.
    pub wait: Duration,
    /// A file it then waits on, until the file is gone or a minute has passed: a test holds it running for as long as it needs.
    pub hold_while: Option<PathBuf>,
    /// Whether it appends the call to its record, read back with [`calls`].
    pub record: bool,
    /// A program it starts before printing and leaves running, with no input: a credential helper or a daemon that
    /// outlives the command. Its id is read back with [`helper_pid`].
    pub helper: Option<Helper>,
    /// A file it writes before printing, a path relative to the folder it runs in, and its text.
    pub write: Option<(String, String)>,
    /// A program it hands the call to, with its arguments, input and output, and exits as, so that `fake_by_args` can
    /// change what a real program does with some arguments.
    pub real: Option<PathBuf>,
}

/// A fake's [`Behaviour::helper`].
#[derive(Clone, Debug)]
pub struct Helper {
    pub program: PathBuf,
    /// Whether it gets the fake's own stdout and stderr, and so holds them open while it runs.
    pub holds_output: bool,
}

/// One recorded call of a fake.
#[derive(Debug, PartialEq)]
pub struct Call {
    pub args: Vec<String>,
    pub cwd: String,
    pub stdin: String,
    pub env: BTreeMap<String, String>,
}

fn beside(fake: &Path, suffix: &str) -> PathBuf {
    let mut name = fake.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn behaviour_file(fake: &Path) -> PathBuf {
    beside(fake, ".fake.json")
}

fn record_file(fake: &Path) -> PathBuf {
    beside(fake, ".record.json")
}

fn helper_pid_file(fake: &Path) -> PathBuf {
    beside(fake, ".helper.pid")
}

/// A name for a temporary file beside `file`, unique to this process, thread and call.
fn temp_beside(file: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    beside(file, &format!(".tmp{}-{n}", std::process::id()))
}

/// Writes `text` to `file` so a reader sees all of it or the file as it was.
pub fn write_whole(file: &Path, text: &str) {
    let temp = temp_beside(file);
    fs::write(&temp, text).unwrap();
    fs::rename(&temp, file).unwrap();
}

/// Puts the running fake-capable binary at `file`: a hard link, or a copy where a link cannot cross
/// filesystems. Never a symbolic link: on Linux the process's own path would read as the test
/// binary's.
pub fn place(file: &Path) {
    place_with(file, |exe, file| fs::hard_link(exe, file));
}

/// [`place`] with `link` as the way to link: any error of it but "already there" falls back to a copy, since a
/// hard link fails in more ways than crossing devices (the runners' `D:` drive on Windows is ReFS).
fn place_with(file: &Path, link: impl Fn(&Path, &Path) -> std::io::Result<()>) {
    let exe = std::env::current_exe().unwrap();
    match link(&exe, file) {
        Ok(()) => {}
        // Another call made it first. Copying onto it would write onto the test binary itself.
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
        Err(_) => {
            // Copy under a temporary name, close it, and rename it into place: a file still open
            // for writing makes starting it fail with "Text file busy" on Linux.
            let temp = temp_beside(file);
            fs::copy(&exe, &temp).unwrap();
            if let Err(e) = fs::rename(&temp, file) {
                // Another call placed it first, and it may be running: Windows renames over no running `.exe`.
                fs::remove_file(&temp).ok();
                assert!(file.is_file(), "place {}: {e}", file.display());
            }
        }
    }
}

/// Makes the fake `name` in `dir` behave as `behaviour` and returns its path (`name.exe` on
/// Windows). Calling it again for the same name rewrites the behaviour and keeps the record.
pub fn fake(dir: &Path, name: &str, behaviour: &Behaviour) -> PathBuf {
    place_fake(dir, name, spec(behaviour))
}

/// A fake with a response for each argument suffix. The first match wins; otherwise it uses
/// `default`. Call recording is controlled by `default` for every response.
pub fn fake_by_args(
    dir: &Path,
    name: &str,
    default: &Behaviour,
    responses: &[(&[&str], Behaviour)],
) -> PathBuf {
    let mut default_spec = spec(default);
    default_spec["responses"] = Value::Array(
        responses
            .iter()
            .map(|(suffix, response)| json!({ "suffix": suffix, "response": spec(response) }))
            .collect(),
    );
    place_fake(dir, name, default_spec)
}

/// What a fake Codex answers when it is asked whether its tools are off: the end of the call's arguments, and the answer.
pub type CodexAnswers = Vec<(&'static [&'static str], Behaviour)>;

/// The answers of a Codex that has a switch for every lock, and says that each tool is off: 0.180.0's, cut short.
pub fn codex_answers() -> CodexAnswers {
    let says = |stdout: &str| Behaviour {
        stdout: stdout.into(),
        ..Behaviour::default()
    };
    vec![
        (&["--version"], says("codex-cli 0.180.0\n")),
        (
            &["exec", "--help"],
            says(
                "Run Codex non-interactively\n\nOptions:\n  -c, --config <key=value>\n          Override a key.\n\n      \
                 --web-search <MODE>\n          Select the web search mode\n\n          [possible values: disabled, cached, live]\n\n      \
                 --disable <FEATURE>\n          Disable a feature\n\n      --no-subagents\n          Disable subagent tools\n\n      \
                 --effort <LEVEL>\n          Reasoning effort\n",
            ),
        ),
        (
            &["features", "list"],
            says(
                "apps              stable             false\ncode_mode_host    stable             false\n\
                 goals             stable             false\nhooks             stable             false\n\
                 image_generation  stable             false\nmulti_agent       deprecated         true\n\
                 multi_agent_v2    under development  false\nshell_tool        stable             false\n\
                 sleep_tool        stable             false\nview_image        stable             false\n",
            ),
        ),
    ]
}

/// The fake `name` as a Codex that confirms its locks, and behaves as `behaviour` for every other call.
pub fn fake_codex(dir: &Path, name: &str, behaviour: &Behaviour) -> PathBuf {
    fake_by_args(dir, name, behaviour, &codex_answers())
}

/// The recorded calls of a fake Codex that were given a prompt, on standard input: not those that asked for its locks.
pub fn codex_calls(fake: &Path) -> Vec<Call> {
    let mut calls = calls(fake);
    calls.retain(|call| call.args.last().is_some_and(|arg| arg == "-"));
    calls
}

/// [`fake`], which also writes `text` to `file`, a path relative to the folder it runs in, before printing: a harness that
/// writes what a run would, with no shell.
pub fn fake_writing(
    dir: &Path,
    name: &str,
    behaviour: &Behaviour,
    file: &str,
    text: &str,
) -> PathBuf {
    let write = Some((file.to_owned(), text.to_owned()));
    let behaviour = Behaviour {
        write,
        ..behaviour.clone()
    };
    fake(dir, name, &behaviour)
}

fn place_fake(dir: &Path, name: &str, spec: Value) -> PathBuf {
    let file = dir.join(if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    });
    if !file.exists() {
        place(&file);
    }
    write_whole(&behaviour_file(&file), &spec.to_string());
    file
}

fn spec(behaviour: &Behaviour) -> Value {
    json!({
        "stdout": behaviour.stdout,
        "stderr": behaviour.stderr,
        "code": behaviour.code,
        "wait_ms": behaviour.wait.as_millis() as u64,
        "hold_while": behaviour.hold_while,
        "record": behaviour.record,
        "helper": behaviour.helper.as_ref().map(|h| json!({
            "program": h.program.display().to_string(),
            "holds_output": h.holds_output,
        })),
        "write": behaviour.write.as_ref().map(|(file, text)| json!({ "file": file, "text": text })),
        "real": behaviour.real,
    })
}

/// The id of the helper the fake at `fake` started last, once it has started one.
pub fn helper_pid(fake: &Path) -> Option<u32> {
    fs::read_to_string(helper_pid_file(fake)).ok()?.parse().ok()
}

/// Whether process `pid` is still running. A killed process counts as gone once it has exited, though nobody has
/// reaped it yet on Windows; on Unix only once its parent reaps it, `launchd` or `init` for an orphan, in a moment.
#[cfg(unix)]
pub fn running(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 only checks, and `kill` takes no pointers.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Whether process `pid` is still running. A killed process counts as gone once it has exited, though nobody has
/// reaped it yet on Windows; on Unix only once its parent reaps it, `launchd` or `init` for an orphan, in a moment.
#[cfg(windows)]
pub fn running(pid: u32) -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, WAIT_TIMEOUT},
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    };
    // SAFETY: `OpenProcess` takes plain values; a null handle means no such process.
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return false;
    }
    // SAFETY: `handle` was opened above with `SYNCHRONIZE`, and is closed once, here.
    unsafe {
        let still = WaitForSingleObject(handle, 0) == WAIT_TIMEOUT;
        CloseHandle(handle);
        still
    }
}

/// Starts the helper `spec` names, and writes its id beside `exe`.
#[expect(
    clippy::zombie_processes,
    reason = "the helper is left running, as a credential helper or daemon is; the fake exits without waiting on it"
)]
fn start_helper(exe: &Path, spec: &Value) {
    let holds = spec["holds_output"].as_bool() == Some(true);
    if !holds {
        keep_output_from_children();
    }
    let output = || {
        if holds {
            std::process::Stdio::inherit()
        } else {
            std::process::Stdio::null()
        }
    };
    let helper = std::process::Command::new(spec["program"].as_str().unwrap())
        .stdin(std::process::Stdio::null())
        .stdout(output())
        .stderr(output())
        .spawn()
        .unwrap();
    write_whole(&helper_pid_file(exe), &helper.id().to_string());
}

/// Unix: a child's stdout and stderr are only the ones it is given, so there is nothing to do.
#[cfg(unix)]
fn keep_output_from_children() {}

/// Windows: std starts every child with all inheritable handles (its opt-out is unstable), so a child given no output
/// would still hold the fake's own stdout and stderr open; they stop being inheritable.
#[cfg(windows)]
fn keep_output_from_children() {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    for handle in [
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ] {
        // SAFETY: `handle` is this process's own stdout or stderr, open for its lifetime; only its inherit flag changes.
        // A stream with no handle fails here, and then has nothing to hold.
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
    }
}

/// The calls a fake recorded, oldest first.
pub fn calls(fake: &Path) -> Vec<Call> {
    let Ok(text) = fs::read_to_string(record_file(fake)) else {
        return Vec::new();
    };
    let entries: Vec<Value> = serde_json::from_str(&text).unwrap();
    entries
        .iter()
        .map(|e| Call {
            args: serde_json::from_value(e["args"].clone()).unwrap(),
            cwd: e["cwd"].as_str().unwrap().into(),
            stdin: e["stdin"].as_str().unwrap().into(),
            env: serde_json::from_value(e["env"].clone()).unwrap(),
        })
        .collect()
}

/// Runs before the test harness's `main` in every binary that links this crate, and does
/// nothing unless a behaviour file sits beside the running executable.
#[ctor::ctor(unsafe)]
fn act_as_a_fake_when_started_as_one() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Ok(text) = fs::read_to_string(behaviour_file(&exe)) else {
        return;
    };
    let spec: Value = serde_json::from_str(&text).unwrap();
    if spec["record"].as_bool() == Some(true) {
        let mut stdin = String::new();
        std::io::stdin().read_to_string(&mut stdin).ok();
        let entry = json!({
            "args": std::env::args().skip(1).collect::<Vec<_>>(),
            "cwd": std::env::current_dir().unwrap().canonicalize().unwrap().display().to_string(),
            "stdin": stdin,
            "env": std::env::vars().collect::<BTreeMap<_, _>>(),
        });
        let file = record_file(&exe);
        // One call at a time reads and rewrites the record, so no entry is lost.
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(beside(&exe, ".record.lock"))
            .unwrap();
        lock.lock().unwrap();
        let mut all: Vec<Value> = fs::read_to_string(&file)
            .ok()
            .map(|t| serde_json::from_str(&t).unwrap())
            .unwrap_or_default();
        all.push(entry);
        write_whole(&file, &serde_json::to_string(&all).unwrap());
        drop(lock);
    }
    let spec = spec["responses"]
        .as_array()
        .and_then(|responses| {
            let args: Vec<_> = std::env::args_os().skip(1).collect();
            responses.iter().find(|rule| {
                let suffix = rule["suffix"].as_array().unwrap();
                args.len() >= suffix.len()
                    && args[args.len() - suffix.len()..].iter().zip(suffix).all(
                        |(arg, expected)| expected.as_str().is_some_and(|expected| arg == expected),
                    )
            })
        })
        .map_or(&spec, |rule| &rule["response"]);
    if spec["helper"].is_object() {
        start_helper(&exe, &spec["helper"]);
    }
    if let Some(write) = spec["write"].as_object() {
        fs::write(
            write["file"].as_str().unwrap(),
            write["text"].as_str().unwrap(),
        )
        .unwrap();
    }
    if let Some(real) = spec["real"].as_str() {
        let mut real = std::process::Command::new(real);
        let status = real.args(std::env::args_os().skip(1)).status().unwrap();
        std::process::exit(status.code().unwrap_or(1));
    }
    std::io::stdout()
        .write_all(spec["stdout"].as_str().unwrap().as_bytes())
        .ok();
    std::io::stdout().flush().ok();
    std::io::stderr()
        .write_all(spec["stderr"].as_str().unwrap().as_bytes())
        .ok();
    std::thread::sleep(Duration::from_millis(spec["wait_ms"].as_u64().unwrap()));
    if let Some(hold) = spec["hold_while"].as_str() {
        let until = std::time::Instant::now() + Duration::from_secs(60);
        while Path::new(hold).exists() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    std::process::exit(spec["code"].as_i64().unwrap() as i32);
}

#[cfg(test)]
mod tests {
    use super::place_with;
    use std::io::{Error, ErrorKind};

    /// A hard link that fails for any reason but "already there" leaves a copy of the test binary; one that finds
    /// the file there leaves it alone.
    #[test]
    fn a_failed_link_falls_back_to_a_copy_unless_the_file_is_there() {
        for (kind, copied) in [
            (ErrorKind::CrossesDevices, true),
            (ErrorKind::PermissionDenied, true),
            (ErrorKind::Unsupported, true),
            (ErrorKind::Other, true),
            (ErrorKind::AlreadyExists, false),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("fake");
            place_with(&file, |_, _| Err(Error::from(kind)));
            assert_eq!(file.exists(), copied, "{kind:?}");
            if copied {
                let exe = std::env::current_exe().unwrap();
                assert_eq!(
                    std::fs::metadata(&file).unwrap().len(),
                    std::fs::metadata(exe).unwrap().len(),
                    "{kind:?}"
                );
            }
        }
    }
}
