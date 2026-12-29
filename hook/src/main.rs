//! The hook plugin's command (danielrispler/Falinks#328, module 1): appends the hook payload on stdin as one line to the
//! event log, with the agent its hook entry names (`--agent claude`, #355) and the time it received
//! the event.
//! At a turn's start and end it also records the git tree of each worktree the turn touched (danielrispler/Falinks#486).
//! It does nothing else. It prints nothing on stdout and always exits 0, so it never blocks the agent.

use serde_json::{Map, Value};
use std::{
    env,
    error::Error,
    fs,
    io::Read,
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use studio_hook::{agent_pid, command_line, inspect};

/// How long the trees of a Cline, Codex, Copilot, Cursor or Qwen Code line may take, how long its append may wait for the
/// log's lock, and how long the hook waits, once the line is logged, for trees it gave up to stop
/// their `git`. Their hook entries give the hook 5 seconds, Codex's `Interrupt` and `SessionEnd` 3
/// (plugin-codex/hooks.json, plugin-cursor/hooks.json), and one `git` call may take 20: the three
/// add up to 2.4 seconds, so past the budget the line is logged without its trees rather than killed
/// with them.
// shortcut: the budget counts from the thread's start, its wait for the turn record's lock included,
// so a second hook of one session that overlaps the first (Codex runs them async) can run out
// waiting; a `Stop` given up so leaves its end trees to the next prompt (`Turn::take`), which then
// also see the edits made between the turns.
const TREES_BUDGET: Duration = Duration::from_millis(1200);
const TIMED_PATIENCE: Duration = Duration::from_secs(1);
const STOP_BUDGET: Duration = Duration::from_millis(200);

fn main() {
    if env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check")) {
        return;
    }
    if let Err(e) = append() {
        eprintln!("plotkeeper-hook: {e}");
    }
}

fn append() -> Result<(), Box<dyn Error>> {
    let received_ms = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
    let mut payload = Vec::new();
    std::io::stdin().read_to_end(&mut payload)?;
    let payload = payload
        .strip_prefix(&[0xef, 0xbb, 0xbf])
        .unwrap_or(&payload);
    let mut event: Map<String, Value> = serde_json::from_slice(payload)?;
    // Plotkeeper's own model runs (the outside review, the card writer) are never recorded (#323).
    if env::var_os("PLOTKEEPER_INTERNAL").is_some_and(|v| v == "1") {
        return Ok(());
    }
    // The agent the hook entry names, so the line is read by its agent's parser, not its shape (#355).
    // The event it names, for a payload that names none (Copilot's camelCase ones, #361).
    let (mut agent, mut named) = (None, None);
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--agent" => agent = args.next(),
            "--event" => named = args.next(),
            _ => {}
        }
    }
    // Another harness's event, which its own entry records, is dropped here (#362).
    if let Some(harness) = studio_hook::foreign(agent.as_deref(), &event) {
        let name = event.get("hook_event_name").and_then(Value::as_str);
        eprintln!(
            "plotkeeper-hook: dropped {harness}'s {} event on the {} entry; {harness}'s own entry records it",
            name.unwrap_or("-"),
            agent.as_deref().unwrap_or("-"),
        );
        return Ok(());
    }
    // The agent's process, so the studio ends a session whose agent is gone (#330). OpenCode's
    // plugin runs in its shared background service, which outlives its sessions (#370).
    let wrapper = env::var("PLOTKEEPER_AGENT_PID").ok();
    let pid = agent_pid(wrapper.as_deref(), parent_pid(), inspect, command_line)
        .filter(|_| agent.as_deref() != Some("opencode"));
    // agy waits for its hooks, and its Windows entry has no wrapper to background this one (#1253): a copy takes over.
    #[cfg(windows)]
    // [DEBUG-oc7e] the experiment: OpenCode's hook too, when the loop asks for it.
    let experiment = agent.as_deref() == Some("opencode") && env::var_os("PLOTKEEPER_DEBUG_DETACH").is_some();
    if (agent.as_deref() == Some("agy") || experiment) && wrapper.is_none() {
        return detach(payload, pid);
    }
    if let Some(pid) = pid {
        event.insert("studio_pid".into(), pid.into());
    }
    // The terminal the session runs in, only where its pid is recorded; a payload's own never stands for it.
    event.remove("studio_terminal");
    if let Some(terminal) = studio_hook::terminal(pid, |name| env::var(name).ok()) {
        event.insert("studio_terminal".into(), terminal);
    }
    // Cursor's desktop app writes a Windows folder as `/C:/…`, which is a path of its own elsewhere (#1155).
    event.remove("studio_windows");
    if cfg!(windows) && agent.as_deref() == Some("cursor") {
        event.insert("studio_windows".into(), true.into());
    }
    if let Some(agent) = agent {
        event.insert("studio_agent".into(), agent.into());
    }
    if let Some(named) = named {
        event.insert("studio_event".into(), named.into());
    }
    event.insert("studio_received_ms".into(), received_ms.into());
    let home = env::home_dir().ok_or("no home directory")?;
    let path = studio_hook::event_log_in(&studio_hook::hook_data_dir(&home));
    let data = path.parent().ok_or("no data directory")?;
    fs::create_dir_all(data)?;
    // The line goes in the log even when the trees cannot be recorded.
    let timed = matches!(
        event.get("studio_agent").and_then(Value::as_str),
        Some("cline" | "codex" | "copilot" | "cursor" | "qwen")
    );
    // Tests that check what the trees hold, not their budget, set a longer one.
    let budget = env::var("PLOTKEEPER_HOOK_TREES_BUDGET_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map_or(TREES_BUDGET, Duration::from_millis);
    // What a Codex line lacks and its rollout has, read beside the trees and inside the same budget (#856, #1670).
    let started = Instant::now();
    let rollout = rollout_reader(&event);
    let (mut given_up, mut held) = (None, None);
    let who = |k: &str| event.get(k).map(ToString::to_string).unwrap_or_default();
    let parent = parent_pid();
    studio_workbench::debug_trace(&format!("hook start {} session={} parent={parent}", who("hook_event_name"), who("session_id")));
    let had = trees(&mut event, data, timed.then_some(budget), &mut given_up);
    studio_workbench::debug_trace(&format!("hook trees err={:?} parent_alive={} end={:?} start={:?}", had.as_ref().err(), studio_hook::sys::pid_alive(parent), event.get("studio_turn_end"), event.get("studio_turn_start")));
    match had {
        Ok(lock) => held = lock,
        Err(e) => eprintln!("plotkeeper-hook: record the trees: {e}"),
    }
    if let Some((key, read)) = rollout {
        // A rollout that cannot be read in time adds nothing.
        let left = budget.saturating_sub(started.elapsed());
        if let Ok(Some(value)) = read.recv_timeout(left) {
            event.insert(key.into(), value);
        }
    }
    // A lock that never comes must not hold the agent: the event is dropped, with a trace (#43,
    // decision 11).
    let text = |key: &str| event.get(key)?.as_str().map(str::to_owned);
    let name = (text("hook_event_name").or_else(|| text("hookEventName")))
        .or_else(|| text("studio_event"));
    // Tests set their own.
    let patience = env::var("PLOTKEEPER_HOOK_PATIENCE_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map(Duration::from_millis);
    let patience = patience.unwrap_or(if timed {
        TIMED_PATIENCE
    } else {
        studio_hook::PATIENCE
    });
    let mut event = event.into();
    studio_hook::lighten(&mut event);
    if !studio_hook::append(&path, &event, patience)? {
        studio_hook::drop_event(&path, received_ms, name.as_deref().unwrap_or("-"))?;
    }
    studio_workbench::debug_trace("hook line appended");
    // An OpenCode or agy line's session record lock stays held until the line is in the log, so the log
    // holds a session's lines in the order the hook took them (#744, #861). OpenCode's plugin never
    // waits for its hooks and agy's run in the background (its wrapper's, or on Windows the hook's own
    // copy), so the wait for the log's lock holds no agent, only the session's next hooks.
    drop(held);
    // Trees given up stop their `git` and remove its scratch index in a moment.
    if let Some(stopped) = given_up {
        // A closed channel or a timeout both mean carry on.
        stopped.recv_timeout(STOP_BUDGET).ok();
    }
    Ok(())
}

/// The thread reading the rollout of a Codex `Stop` for its context size, or of a command's end for its exit code
/// (`studio_hook::rollout`), with the key its answer is logged under, when `event` is one that names a rollout; a thread,
/// since a file that never opens (a pipe) must not hold the line.
fn rollout_reader(
    event: &Map<String, Value>,
) -> Option<(&'static str, mpsc::Receiver<Option<Value>>)> {
    use studio_hook::rollout::{context_tokens, exit_code};
    let text = |key: &str| event.get(key)?.as_str();
    if text("studio_agent") != Some("codex") {
        return None;
    }
    let path = text("transcript_path")?.to_owned();
    let (done, read) = mpsc::channel();
    match text("hook_event_name")? {
        "Stop" => {
            thread::spawn(move || done.send(context_tokens(&path).map(Value::from)).ok());
            Some(("context_tokens", read))
        }
        "PostToolUse" if text("tool_name") == Some("Bash") => {
            let id = text("tool_use_id")?.to_owned();
            thread::spawn(move || done.send(exit_code(&path, &id).map(Value::from)).ok());
            Some(("exit_code", read))
        }
        _ => None,
    }
}

/// What the thread recording the trees sends back: the event with its trees, and how `studio_hook::trees` ended.
type Recorded = (Map<String, Value>, Result<(), String>);

/// `studio_hook::trees` on `event`, given `budget` when there is one; past it the line keeps none
/// of the trees, which are given up (`studio_hook::abandon_trees`), and `given_up` gets what says
/// their work has stopped. Without a budget it returns the session record's lock `studio_hook::trees`
/// still holds.
fn trees(
    event: &mut Map<String, Value>,
    data: &Path,
    budget: Option<Duration>,
    given_up: &mut Option<mpsc::Receiver<Recorded>>,
) -> Result<Option<fs::File>, String> {
    let Some(budget) = budget else {
        return studio_hook::trees(event, data).map_err(|e| e.to_string());
    };
    let (mut copy, data) = (event.clone(), data.to_owned());
    let (done, recorded) = mpsc::channel();
    thread::spawn(move || {
        // Codex's and Cursor's lines hold no lock past their trees.
        let result = studio_hook::trees(&mut copy, &data).map(drop);
        let result = result.map_err(|e| e.to_string());
        // The receiver may have gone, and then no one waits for this.
        done.send((copy, result)).ok();
    });
    let (copy, result) = match recorded.recv_timeout(budget) {
        Ok(recorded) => recorded,
        Err(_) if studio_hook::abandon_trees() => {
            *given_up = Some(recorded);
            return Err(format!("they took over {budget:?}"));
        }
        // They were kept as the budget ran out: only their record's write is left.
        Err(_) => recorded.recv().map_err(|e| e.to_string())?,
    };
    *event = copy;
    result.map(|()| None)
}

/// Starts this hook again on `payload`, as agy's Unix wrapper does: with no window, holding none of agy's pipes, and
/// with agy's pid in `PLOTKEEPER_AGENT_PID` (`0` when none was found), since its own parent is this hook, gone by then.
#[cfg(windows)]
fn detach(payload: &[u8], pid: Option<u32>) -> Result<(), Box<dyn Error>> {
    use std::io::Write;
    use std::os::windows::{io::AsRawHandle, process::CommandExt};
    use std::process::{Command, Stdio};
    use windows_sys::Win32::{
        Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation},
        System::Threading::CREATE_NO_WINDOW,
    };
    // std starts a child with every inheritable handle, and agy waits until its pipes close.
    for handle in [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ] {
        // SAFETY: `handle` is this process's own standard handle, open for its lifetime; only its inherit flag
        // changes. A stream with no handle fails here, and then has nothing to hold.
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
    }
    let mut copy = Command::new(env::current_exe()?)
        .args(env::args_os().skip(1))
        .env("PLOTKEEPER_AGENT_PID", pid.unwrap_or(0).to_string())
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    copy.stdin.take().ok_or("no stdin")?.write_all(payload)?;
    Ok(())
}

/// The pid of the process that started the hook.
#[cfg(unix)]
fn parent_pid() -> u32 {
    std::os::unix::process::parent_id()
}

/// The pid of the process that started the hook, or zero if the snapshot has no entry for us.
#[cfg(windows)]
fn parent_pid() -> u32 {
    studio_hook::windows_parent_pid(std::process::id()).unwrap_or(0)
}
