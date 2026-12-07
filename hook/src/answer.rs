//! The answer hook (danielrispler/Falinks#461, decision 16): a synchronous hook on `PermissionRequest` that lets Daniel
//! answer from the plotkeeper card while Claude Code's own dialog stays open, so the first answer, page or terminal,
//! decides (#892). It leaves a request in `asks/<session>/<nonce>.json`, one per call, and waits for
//! `asks/<session>/<nonce>.answer.json` echoing the nonce. It returns no decision, so the terminal decides, when the
//! answer names none, its own ask file is removed (the server does that once the terminal answered), the
//! wait's condition goes, or its deadline passes.
//!
//! - A plan (`ExitPlanMode`) or a question (`AskUserQuestion`) waits in the background: while the server whose pid
//!   `plotkeeper.running.json` names lives, whether or not the page shows its session, for up to 29 min 50 s, just
//!   under the entry's 1800 s timeout. When it gives up (its deadline, the server gone) it appends a `StudioWaitEnded`
//!   line, so the page can say it timed out.
//! - Any other tool's permission waits only while the studio watches the asking session, for up to 120 s (D5).
//!
//! Files, all in the studio's data directory, written whole (temp file plus rename) with mode 0600 on Unix or the inherited profile ACL on Windows:
//! - `plotkeeper.running.json`, by the server while it runs: `{"port", "token", "version", "pid"}`.
//! - `watching.json`, by the studio's read loop every 200 ms while its window shows life:
//!   `{"session_id", "pid", "heartbeat_ms"}`.
//! - `asks/<session>/<nonce>.json`, by the hook: `{"nonce", "hook_event_name", "tool_name", "tool_input", "agent_id",
//!   "asked_ms"}`. A `PermissionRequest` names no call id, so the studio matches an ask to its call by tool, input and
//!   agent.
//! - `asks/<session>/<nonce>.answer.json`, by the studio: for a question `{"nonce", "answers"}`, each answer a
//!   label or, for a multi-select, a list of labels; for a permission (danielrispler/Falinks#478)
//!   `{"nonce", "decision"}`, `allow` or `deny`; for a plan (#892) `{"nonce", "decision": "allow", "mode"}`, `auto` or
//!   `review`, or `{"nonce", "decision": "deny", "message"}`. With none of these, the terminal decides.
//!
//! A card answer that decides the call is also appended to the event log as a `StudioAnswer` line
//! (`answered_line`), so the core and the decision history see it.
//!
//! Trust boundary: a process that could write the answer file could approve a call, so the hook takes
//! only a regular file that echoes this request's nonce. On Unix it must belong to the user and grant
//! no group or other access. On Windows it must belong to the token user or BUILTIN\Administrators
//! and have no reparse point.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

/// A heartbeat older than this counts as nobody watching (decision 22).
pub const STALE_MS: u64 = 5_000;
/// A permission with no answer by then is the terminal's (decision 22).
pub const TIMEOUT_MS: u64 = 120_000;
/// A plan or a question with no answer by then is the terminal's: just under the entry's `timeout` of 1800 s (#892).
pub const BACKGROUND_TIMEOUT_MS: u64 = 1_790_000;

/// What a call asks Daniel: a question, a plan to approve, or a permission for any other tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Question,
    Plan,
    Permission,
}

impl Kind {
    /// The kind of a call to `tool`.
    pub fn of(tool: &str) -> Self {
        match tool {
            "AskUserQuestion" => Self::Question,
            "ExitPlanMode" => Self::Plan,
            _ => Self::Permission,
        }
    }
}

/// Daniel's verdict on a plan or a permission from its card (danielrispler/Falinks#478), `allow` or `deny` in JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Allow,
    Deny,
}

/// How a plan approved on the card goes on (#892), `auto` or `review` in JSON: the core's `PlanMode`, which the hook,
/// reading no log, does not link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanMode {
    Auto,
    Review,
}

pub fn watching_file(data: &Path) -> PathBuf {
    data.join("watching.json")
}

/// The running server's file, `plotkeeper.running.json`, which names its `pid` (#892).
pub fn running_file(data: &Path) -> PathBuf {
    data.join(RUNNING_FILE)
}

/// The running file's name in the data folder; the server writes it (`lock::Held::publish`).
pub const RUNNING_FILE: &str = "plotkeeper.running.json";

/// The folder of every session's folder of asks (#892).
pub fn asks_root(data: &Path) -> PathBuf {
    data.join("asks")
}

/// The folder of `session`'s asks, one per call (#892).
pub fn asks_dir(data: &Path, session: &str) -> PathBuf {
    asks_root(data).join(session)
}

pub fn ask_file(data: &Path, session: &str, nonce: &str) -> PathBuf {
    asks_dir(data, session).join(format!("{nonce}.json"))
}

pub fn answer_file(data: &Path, session: &str, nonce: &str) -> PathBuf {
    asks_dir(data, session).join(format!("{nonce}.answer.json"))
}

/// Whether a session id may name a file: letters, digits, `-` and `_` only.
pub fn is_file_safe(session: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !session.is_empty() && session.chars().all(plain)
}

pub use studio_workbench::clock::now_ms;

/// Writes `value` to `path` whole, readable by its user only, so a reader never sees half a file.
pub fn write_private(path: &Path, value: &Value) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut folders = fs::DirBuilder::new();
    folders.recursive(true);
    // On Windows the folder and the file inherit the profile's ACL, which grants only SYSTEM, Administrators and the
    // user (#936, "Private files").
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folders, 0o700);
    folders.create(folder)?;
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let temp = folder.join(format!(".{}.{}.tmp", name.display(), std::process::id()));
    // A new file, so the mode holds even if a crashed writer left its temp file.
    fs::remove_file(&temp).ok();
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&temp)?;
    file.write_all(value.to_string().as_bytes())?;
    fs::rename(&temp, path)
}

/// Whether the studio watches `session`: the watching file names it, its pid lives and its heartbeat
/// is fresh.
pub fn watched(data: &Path, session: &str) -> bool {
    let Ok(text) = fs::read_to_string(watching_file(data)) else {
        return false;
    };
    let watching: Value = serde_json::from_str(&text).unwrap_or_default();
    let heartbeat = watching["heartbeat_ms"].as_u64().unwrap_or(0);
    watching["session_id"] == session
        && now_ms().saturating_sub(heartbeat) <= STALE_MS
        && file_pid_lives(&watching)
}

/// Whether the process a file's `pid` names exists.
pub fn file_pid_lives(file: &Value) -> bool {
    file["pid"].as_i64().is_some_and(crate::sys::pid_alive)
}

/// The kind of `payload`'s call.
fn kind(payload: &Value) -> Kind {
    Kind::of(payload["tool_name"].as_str().unwrap_or_default())
}

/// How the hook waits for the card on a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// A plan or a question: while plotkeeper's server runs (#892).
    Background,
    /// Any other tool's permission: while the page shows its session (D5).
    Watched,
}

impl Wait {
    /// How the hook waits on `payload`'s call, `None` when it does not: only a permission request waits, which
    /// leaves Claude Code's dialog open meanwhile (F6).
    pub fn of(payload: &Value) -> Option<Self> {
        if payload["hook_event_name"] != "PermissionRequest" {
            return None;
        }
        Some(match kind(payload) {
            Kind::Permission => Self::Watched,
            Kind::Question | Kind::Plan => Self::Background,
        })
    }

    /// How long it waits at most.
    pub fn timeout(self) -> Duration {
        Duration::from_millis(match self {
            Self::Background => BACKGROUND_TIMEOUT_MS,
            Self::Watched => TIMEOUT_MS,
        })
    }

    /// Whether its condition holds for `session` now.
    fn holds(self, data: &Path, session: &str) -> bool {
        match self {
            Self::Background => server_runs(data),
            Self::Watched => watched(data, session),
        }
    }
}

/// Whether plotkeeper's server runs: its running file names a pid that lives. A file a killed server left behind
/// names a dead pid (#892, Q9).
pub fn server_runs(data: &Path) -> bool {
    let Ok(text) = fs::read_to_string(running_file(data)) else {
        return false;
    };
    file_pid_lives(&serde_json::from_str(&text).unwrap_or_default())
}

/// The hook's output for the studio's `answer` to `payload`, or `None` for no decision: a question
/// takes `answers`, a permission a `decision` of `allow` or `deny`, and a plan `allow` with its `mode` or `deny` with
/// its `message` (#892).
pub fn reply(payload: &Value, answer: &Value) -> Option<Value> {
    let kind = kind(payload);
    if kind == Kind::Plan {
        return plan_decision(payload, answer).map(permission_decision);
    }
    if kind == Kind::Permission {
        let verdict = Verdict::deserialize(answer.get("decision")?).ok()?;
        return Some(permission_decision(match verdict {
            Verdict::Allow => json!({ "behavior": "allow" }),
            Verdict::Deny => json!({ "behavior": "deny",
                "message": "Daniel denied this from the plotkeeper card." }),
        }));
    }
    let answers = answer.get("answers")?.as_object()?;
    let mut joined = Map::new();
    for (question, chosen) in answers {
        let label = match chosen {
            Value::String(label) => label.clone(),
            // A multi-select's labels, joined with commas as Claude Code does.
            Value::Array(labels) => {
                let labels: Option<Vec<&str>> = labels.iter().map(Value::as_str).collect();
                labels?.join(", ")
            }
            _ => return None,
        };
        joined.insert(question.clone(), label.into());
    }
    if joined.is_empty() {
        return None;
    }
    // `updatedInput` replaces the whole input, so it keeps the original questions.
    let mut input = payload["tool_input"].as_object()?.clone();
    input.insert("answers".into(), joined.into());
    Some(permission_decision(
        json!({ "behavior": "allow", "updatedInput": input }),
    ))
}

/// A `PermissionRequest` hook's output for `decision`.
fn permission_decision(decision: Value) -> Value {
    json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } })
}

/// A plan's decision for the card's `answer`, the terminal's three answers (#892), or `None` when it names none of
/// them:
/// - approved in auto mode (`mode: auto`) or reviewing each edit (`mode: review`): `allow` with the plan's input, which
///   Claude Code needs back (F6), and the session's mode set, `default` sent explicitly so the session asks for each
///   edit whatever mode plan mode was entered from (critic #11);
/// - sent back (`deny` with a `message`): Daniel's text, which Claude receives and plans again on (F9).
fn plan_decision(payload: &Value, answer: &Value) -> Option<Value> {
    match Verdict::deserialize(answer.get("decision")?).ok()? {
        Verdict::Allow => {
            let mode = match PlanMode::deserialize(answer.get("mode")?).ok()? {
                PlanMode::Auto => "auto",
                PlanMode::Review => "default",
            };
            Some(
                json!({ "behavior": "allow", "updatedInput": payload["tool_input"],
                "updatedPermissions": [{ "type": "setMode", "mode": mode, "destination": "session" }] }),
            )
        }
        Verdict::Deny => {
            let message = answer.get("message")?.as_str()?;
            (!message.trim().is_empty()).then(|| json!({ "behavior": "deny", "message": message }))
        }
    }
}

/// The event log line that records Daniel's card answer to `payload` (danielrispler/Falinks#461, decision 17): the
/// payload as `StudioAnswer`, with the event that asked, the answer without its nonce, the terminal
/// and the time, as the logging hook adds them. An answer in the terminal leaves no such line.
pub fn answered_line(payload: &Value, answer: &Value) -> Value {
    let mut line = payload.clone();
    let mut answer = answer.clone();
    if let Some(answer) = answer.as_object_mut() {
        answer.remove("nonce");
    }
    line["studio_asked_by"] = payload["hook_event_name"].clone();
    line["hook_event_name"] = "StudioAnswer".into();
    line["studio_answer"] = answer;
    line["studio_received_ms"] = now_ms().into();
    line
}

/// The event log line that records that the hook stopped waiting for the card on `payload`'s call (#892): the payload
/// as `StudioWaitEnded`, with the event that asked, `reason` (`deadline` or `server_gone`) and the time. The core
/// marks the call's block "stopped waiting", so the page can say it timed out.
pub fn wait_ended_line(payload: &Value, reason: &str) -> Value {
    let mut line = payload.clone();
    line["studio_asked_by"] = payload["hook_event_name"].clone();
    line["hook_event_name"] = "StudioWaitEnded".into();
    line["studio_wait_ended"] = reason.into();
    line["studio_received_ms"] = now_ms().into();
    line
}

/// Appends `line`, the hook's `what` line, to the event log under its lock and says whether it got there; the
/// decision stands even if it cannot be logged.
pub fn log_line(data: &Path, line: &Value, what: &str) -> bool {
    match crate::append(&crate::event_log_in(data), line, crate::PATIENCE) {
        Ok(true) => true,
        Ok(false) => {
            eprintln!("plotkeeper-answer: log the {what}: the log stayed locked");
            false
        }
        Err(e) => {
            eprintln!("plotkeeper-answer: log the {what}: {e}");
            false
        }
    }
}

/// Runs the hook for `payload` with the studio's data directory `data`: the output to print, if any. `timeout`
/// replaces the wait's own (`Wait::timeout`), as tests do.
pub fn run(payload: &Value, data: &Path, timeout: Option<Duration>) -> io::Result<Option<Value>> {
    let session = payload["session_id"].as_str().unwrap_or_default();
    let Some(how) = Wait::of(payload) else {
        return Ok(None);
    };
    if !is_file_safe(session) || !how.holds(data, session) {
        return Ok(None);
    }
    let nonce = nonce()?;
    let (ask, answer_path) = (
        ask_file(data, session, &nonce),
        answer_file(data, session, &nonce),
    );
    // `agent_id` (absent for the session's own agent) tells the studio whose card shows it.
    let request = json!({
        "nonce": nonce,
        "hook_event_name": payload["hook_event_name"],
        "tool_name": payload["tool_name"],
        "tool_input": payload["tool_input"],
        "agent_id": payload["agent_id"],
        "asked_ms": now_ms(),
    });
    write_private(&ask, &request)?;
    let ended = wait(data, session, &nonce, how, timeout.unwrap_or(how.timeout()));
    // Only its own files: another call's ask waits on (critic #2). Best effort: a file already gone is fine.
    fs::remove_file(&ask).ok();
    // Best effort: a file already gone is fine.
    fs::remove_file(&answer_path).ok();
    let answer = match ended {
        Ended::Answered(answer) => answer,
        Ended::Removed => return Ok(None),
        Ended::GaveUp(reason) => {
            if how == Wait::Background {
                log_line(data, &wait_ended_line(payload, reason), "end of the wait");
            }
            return Ok(None);
        }
    };
    let out = reply(payload, &answer);
    if out.is_some() {
        // The decision stands even if its line cannot be logged.
        log_line(data, &answered_line(payload, &answer), "answer");
    }
    Ok(out)
}

/// How a wait ended.
enum Ended {
    /// The answer file that echoes the nonce came.
    Answered(Value),
    /// Its ask file went: the server saw the terminal answer.
    Removed,
    /// Its condition went (`server_gone`, or `unwatched` for a permission) or its deadline passed (`deadline`).
    GaveUp(&'static str),
}

/// Waits for the answer file that echoes `nonce`, looking every 100 ms.
fn wait(data: &Path, session: &str, nonce: &str, how: Wait, timeout: Duration) -> Ended {
    let until = Instant::now() + timeout;
    loop {
        // CI mutation: discard a trusted first file, and end the wait on a refused first file.
        #[cfg(windows)]
        {
            let path = answer_file(data, session, nonce);
            if path.symlink_metadata().is_ok() && fs::remove_file(data.join("946-red")).is_ok() {
                if take_private_answer(&path).is_some_and(|answer| answer["nonce"] == nonce) {
                    continue;
                }
                return Ended::Removed;
            }
        }
        if let Some(answer) = take_private_answer(&answer_file(data, session, nonce)) {
            if answer["nonce"] == nonce {
                return Ended::Answered(answer);
            }
            eprintln!("plotkeeper-answer: an answer with a wrong nonce was refused");
        }
        if !ask_file(data, session, nonce).exists() {
            return Ended::Removed;
        }
        if !how.holds(data, session) {
            return Ended::GaveUp(match how {
                Wait::Background => "server_gone",
                Wait::Watched => "unwatched",
            });
        }
        if Instant::now() >= until {
            return Ended::GaveUp("deadline");
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Removes the answer and reads it only after checking the same handle we opened without following a link.
fn take_private_answer(path: &Path) -> Option<Value> {
    use std::io::Read;

    let mut options = OpenOptions::new();
    options.read(true);
    // Unix only: O_NONBLOCK also keeps opening a FIFO from hanging the hook.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(
        &mut options,
        libc::O_NOFOLLOW | libc::O_NONBLOCK,
    );
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::custom_flags(
        &mut options,
        windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT,
    );
    let opened = options.open(path);
    if opened
        .as_ref()
        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        return None;
    }
    let trusted = opened.ok().filter(|file| {
        file.metadata()
            .is_ok_and(|meta| private_answer(file, &meta))
    });
    // Best effort: a file already gone is fine. The trusted handle shares delete access on Windows.
    fs::remove_file(path).ok();
    let Some(mut file) = trusted else {
        eprintln!("plotkeeper-answer: an answer file not private to its user was refused");
        return None;
    };
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    serde_json::from_str(&text).ok()
}

// Unix only: file owners and group/other permissions are represented by a uid and mode bits.
#[cfg(unix)]
fn private_answer(_: &fs::File, meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: getuid takes no arguments and always succeeds.
    let uid = unsafe { libc::getuid() };
    meta.is_file() && meta.uid() == uid && meta.mode() & 0o077 == 0
}

#[cfg(windows)]
fn private_answer(file: &fs::File, meta: &fs::Metadata) -> bool {
    use std::{
        os::windows::{fs::MetadataExt, io::AsRawHandle},
        ptr::null_mut,
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_SUCCESS, LocalFree},
        Security::{
            Authorization::{GetSecurityInfo, SE_FILE_OBJECT},
            IsWellKnownSid, OWNER_SECURITY_INFORMATION, WinBuiltinAdministratorsSid,
        },
        Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
    };

    if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return false;
    }
    let mut owner = null_mut();
    let mut descriptor = null_mut();
    // SAFETY: the file handle stays open. GetSecurityInfo returns the owner within the
    // allocated descriptor, which remains live until both SID comparisons are finished.
    unsafe {
        if GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let trusted = !owner.is_null()
            && (IsWellKnownSid(owner, WinBuiltinAdministratorsSid) != 0 || token_user_owns(owner));
        LocalFree(descriptor);
        trusted
    }
}

/// The owner SID from the live file security descriptor must equal the hook's process token user.
#[cfg(windows)]
unsafe fn token_user_owns(owner: windows_sys::Win32::Security::PSID) -> bool {
    use std::ptr::null_mut;
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        Security::{
            EqualSid, GetTokenInformation, SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER,
            TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    // TokenUser returns a TOKEN_USER followed by its SID, in one suitably aligned buffer.
    #[repr(C)]
    struct UserBuffer {
        user: TOKEN_USER,
        sid: [u8; SECURITY_MAX_SID_SIZE as usize],
    }
    let mut user = std::mem::MaybeUninit::<UserBuffer>::uninit();
    let mut token = null_mut();
    let mut len = 0;
    // SAFETY: only a successfully opened handle is queried and closed. A successful query
    // initializes the TOKEN_USER and its SID in user, still live when compared with owner.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let got_user = GetTokenInformation(
            token,
            TokenUser,
            user.as_mut_ptr().cast(),
            size_of::<UserBuffer>() as u32,
            &mut len,
        );
        CloseHandle(token);
        got_user != 0 && EqualSid((*user.as_ptr()).user.User.Sid, owner) != 0
    }
}

/// A one-time nonce: 16 random bytes from the OS, in hex.
fn nonce() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
