//! A real Claude Code session, recorded end to end (spec #936, "Testing Decisions", "End to end"): the Windows job's guard
//! against a hook that silently stops running.
//!
//! It runs when `PLOTKEEPER_E2E_CLAUDE` is set, which the Windows job does after installing Claude Code's native
//! build, and then fails if `claude` (`claude.exe` on Windows) is not on the PATH. Without the variable it passes at
//! once, so macOS and Linux skip it.
//!
//! The model is a stand-in Anthropic Messages API served from this test (a process started in another CI step is gone
//! by the next one). `plotkeeper install --yes` runs in a scratch home, so Claude Code's own `claude plugin
//! marketplace add` and `claude plugin install` wire the hooks, offline: the marketplace is a local folder. Then
//! `claude -p` runs in a scratch repository with `ANTHROPIC_BASE_URL` at the stand-in and `--allowedTools Write`; the
//! stand-in asks for one `Write` of a file there, then ends the turn.
//!
//! `claude -p` also gets two hooks of the test's own through `--settings`: a synchronous `sleep 3` on `Stop` and a
//! `sleep 1` on `SessionEnd`. The hooks install wires are asynchronous, and `claude -p` exits without waiting for one it
//! has just started, so the last events' `plotkeeper-hook` would be cut off before it writes; a synchronous hook that
//! sleeps holds the session open until they have.
//! `docs/studio/plugin.md` ("What the Claude Code plugin does") states this headless limit for real runs (#1128).

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use studio_core::paths;
use studio_server::{App, Follower, Sink};
use studio_test_support::repo_in;
use studio_understanding::{CardStore, Effects, FakeWriter, RiskNotes};

mod isolated_home;

const VARIABLE: &str = "PLOTKEEPER_E2E_CLAUDE";
const FILE: &str = "hello.txt";

/// The first file of `name` (`claude`, or `claude.exe` on Windows) in a folder of `PATH`.
fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

fn sse(events: &[(&str, serde_json::Value)]) -> String {
    events
        .iter()
        .map(|(name, data)| format!("event: {name}\ndata: {data}\n\n"))
        .collect()
}

/// The stand-in's answer to `/v1/messages`: one `Write` of `file` while the conversation holds no tool result, then a
/// short text that ends the turn.
fn reply(request: &str, file: &str) -> String {
    let start = serde_json::json!({ "type": "message_start", "message": { "id": "msg_e2e", "type": "message",
        "role": "assistant", "model": "e2e", "content": [], "stop_reason": null,
        "usage": { "input_tokens": 1, "output_tokens": 0 } } });
    let stop = serde_json::json!({ "type": "message_stop" });
    if request.contains("\"tool_result\"") || !request.contains("\"Write\"") {
        return sse(&[
            ("message_start", start),
            (
                "content_block_start",
                serde_json::json!({ "type": "content_block_start", "index": 0,
                "content_block": { "type": "text", "text": "" } }),
            ),
            (
                "content_block_delta",
                serde_json::json!({ "type": "content_block_delta", "index": 0,
                "delta": { "type": "text_delta", "text": "done" } }),
            ),
            (
                "content_block_stop",
                serde_json::json!({ "type": "content_block_stop", "index": 0 }),
            ),
            (
                "message_delta",
                serde_json::json!({ "type": "message_delta",
                "delta": { "stop_reason": "end_turn", "stop_sequence": null }, "usage": { "output_tokens": 1 } }),
            ),
            ("message_stop", stop),
        ]);
    }
    // A model takes seconds to answer: the asynchronous `UserPromptSubmit` hook records the turn's start tree in that
    // time, before the file exists. An instant answer would let the write come first.
    thread::sleep(Duration::from_secs(3));
    let input = serde_json::json!({ "file_path": file, "content": "hello\n" }).to_string();
    sse(&[
        ("message_start", start),
        (
            "content_block_start",
            serde_json::json!({ "type": "content_block_start", "index": 0,
            "content_block": { "type": "tool_use", "id": "toolu_e2e", "name": "Write", "input": {} } }),
        ),
        (
            "content_block_delta",
            serde_json::json!({ "type": "content_block_delta", "index": 0,
            "delta": { "type": "input_json_delta", "partial_json": input } }),
        ),
        (
            "content_block_stop",
            serde_json::json!({ "type": "content_block_stop", "index": 0 }),
        ),
        (
            "message_delta",
            serde_json::json!({ "type": "message_delta",
            "delta": { "stop_reason": "tool_use", "stop_sequence": null }, "usage": { "output_tokens": 1 } }),
        ),
        ("message_stop", stop),
    ])
}

/// The stand-in on a free port of 127.0.0.1: its address, and the lines of the requests it has seen.
fn stand_in(file: &str) -> (String, Arc<Mutex<Vec<String>>>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let address = format!("http://{}", server.server_addr().to_ip().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (log, file) = (seen.clone(), file.to_owned());
    thread::spawn(move || {
        for mut request in server.incoming_requests() {
            let mut body = String::new();
            std::io::Read::read_to_string(request.as_reader(), &mut body).ok();
            let url = request.url().to_owned();
            // The tail of a request holds the tool result, which says why a write failed.
            let tail: String = body
                .chars()
                .rev()
                .take(500)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            log.lock()
                .unwrap()
                .push(format!("{} {url} ...{tail}", request.method()));
            let response = if url.starts_with("/v1/messages/count_tokens") {
                tiny_http::Response::from_string(r#"{"input_tokens":1}"#).with_header(
                    "Content-Type: application/json"
                        .parse::<tiny_http::Header>()
                        .unwrap(),
                )
            } else if url.starts_with("/v1/messages") {
                tiny_http::Response::from_string(reply(&body, &file)).with_header(
                    "Content-Type: text/event-stream"
                        .parse::<tiny_http::Header>()
                        .unwrap(),
                )
            } else {
                tiny_http::Response::from_string("").with_status_code(404)
            };
            request.respond(response).ok();
        }
    });
    (address, seen)
}

struct NoEffects;

impl Effects for NoEffects {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}
}

struct NoSink;

impl Sink for NoSink {
    fn emit(&self, _: &str, _: serde_json::Value) {}
    fn focused(&self) -> bool {
        false
    }
    fn replayed(&self) {}
}

/// `path` without the `\\?\` prefix a canonical path has on Windows, as the model names it to Claude Code's `Write`.
fn without_verbatim_prefix(path: &Path) -> String {
    path.display()
        .to_string()
        .trim_start_matches(r"\\?\")
        .to_owned()
}

fn lines(log: &Path) -> Vec<serde_json::Value> {
    studio_hook::day_lines(log)
        .unwrap_or_default()
        .iter()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

const EVENTS: [&str; 4] = ["SessionStart", "UserPromptSubmit", "Stop", "SessionEnd"];

/// `claude -p` in `repo` against the stand-in at `base`, with `home` as its home: its process id, and what it said, with
/// the stand-in's requests, for a failure message. Fails when it does not end well within two minutes.
fn run_claude(
    claude: &Path,
    home: &Path,
    repo: &Path,
    base: &str,
    settings: &Path,
) -> (u32, String) {
    let mut child = Command::new(claude)
        .args([
            "-p",
            "write the file",
            "--allowedTools",
            "Write",
            "--settings",
        ])
        .arg(settings)
        .current_dir(repo)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ANTHROPIC_API_KEY", "e2e-not-a-key")
        .env("ANTHROPIC_BASE_URL", base)
        .env("DISABLE_AUTOUPDATER", "1")
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let until = Instant::now() + Duration::from_secs(120);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > until {
            child.kill().ok();
        }
        thread::sleep(Duration::from_millis(100));
    };
    let output = child.wait_with_output().unwrap();
    let said = format!(
        "claude {status}: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(status.success(), "{said}");
    (pid, said)
}

/// The core's reading of `log`, once the shell has diffed the turn's trees: its sessions.
fn read_core(log: &Path) -> Arc<App> {
    let cards = Arc::new(Mutex::new(CardStore::open_beside(log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(log).unwrap()));
    let app = App::open_with(log, cards, notes, Arc::new(FakeWriter), Arc::new(NoEffects)).unwrap();
    app.events.set(Arc::new(NoSink));
    let app = Arc::new(app);
    let mut follower = Follower::start_at(&app, log, studio_workbench::clock::now_ms());
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        follower.pass();
        let diffed = app
            .core()
            .sessions()
            .first()
            .is_some_and(|s| s.turns.first().is_some_and(|t| t.files.is_some()));
        if diffed || Instant::now() > until {
            return app;
        }
        thread::sleep(Duration::from_millis(250));
    }
}

#[test]
fn a_real_claude_code_session_is_recorded_with_its_file_and_project() {
    if std::env::var_os(VARIABLE).is_none() {
        eprintln!("skipped: {VARIABLE} is not set");
        return;
    }
    isolated_home::set();
    let claude_name = format!("claude{}", std::env::consts::EXE_SUFFIX);
    let claude = on_path(&claude_name)
        .unwrap_or_else(|| panic!("{VARIABLE} is set but {claude_name} is not on the PATH"));

    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().join("home");
    fs::create_dir(&home).unwrap();
    let repo = repo_in(scratch.path(), "repo");
    let file = repo.join(FILE);
    let (base, seen) = stand_in(&without_verbatim_prefix(&file));

    let install = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .args(["install", "--yes"])
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&install.stdout);
    assert!(
        install.status.success() && said.contains("claude plugin install"),
        "install: {said}{}",
        String::from_utf8_lossy(&install.stderr)
    );

    // The installed hooks are asynchronous, and `claude -p` exits without waiting for one it has just started, so a
    // `Stop` or `SessionEnd` hook would be cut off. A synchronous hook that sleeps holds the session open for it.
    let settings = scratch.path().join("hold.json");
    let hold = serde_json::json!([{ "hooks": [{ "type": "command", "command": "sleep 3" }] }]);
    // `SessionEnd` hooks are cut off after a second and a half.
    let end = serde_json::json!([{ "hooks": [{ "type": "command", "command": "sleep 1" }] }]);
    let hooks = serde_json::json!({ "hooks": { "Stop": hold, "SessionEnd": end } });
    fs::write(&settings, hooks.to_string()).unwrap();

    let (claude_pid, said) = run_claude(&claude, &home, &repo, &base, &settings);
    let out = format!("{said}\nrequests: {:?}", seen.lock().unwrap());
    assert_eq!(
        fs::read_to_string(&file).unwrap_or_default(),
        "hello\n",
        "{out}"
    );

    // The hooks are asynchronous: wait for the four events.
    let log = studio_hook::event_log(&home);
    let until = Instant::now() + Duration::from_secs(30);
    let recorded = loop {
        let recorded = lines(&log);
        let named = |name: &str| recorded.iter().any(|l| l["hook_event_name"] == name);
        if EVENTS.iter().all(|name| named(name)) || Instant::now() > until {
            break recorded;
        }
        thread::sleep(Duration::from_millis(200));
    };
    let drops = fs::read_to_string(studio_hook::drops_file(&log)).unwrap_or_default();
    for name in EVENTS {
        let line = recorded.iter().find(|l| l["hook_event_name"] == name);
        let line = line
            .unwrap_or_else(|| panic!("no {name} in the log: {recorded:?}\ndrops: {drops}\n{out}"));
        assert_eq!(line["studio_agent"], "claude", "{name}");
        assert_eq!(
            line["studio_pid"], claude_pid,
            "{name}: claude's own process\n{out}"
        );
    }

    let app = read_core(&log);
    let sessions: Vec<_> = app.core().sessions().into_iter().cloned().collect();
    assert_eq!(sessions.len(), 1, "{sessions:?}");
    let session = &sessions[0];
    let repo = paths::read(&repo.display().to_string(), false).into_owned();
    assert!(paths::same(&session.project, &repo), "{session:?}");
    assert_eq!(session.turns.len(), 1, "{session:?}");
    let files = session.turns[0].files.as_ref();
    let files = files.unwrap_or_else(|| panic!("no files: {session:?}\n{recorded:?}"));
    let changed: Vec<_> = files
        .files
        .iter()
        .map(|f| (paths::same(&f.root, &repo), f.path.as_str()))
        .collect();
    assert_eq!(changed, [(true, FILE)], "{repo}: {recorded:?}");
}
