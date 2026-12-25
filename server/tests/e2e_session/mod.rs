//! What the end-to-end tests of a real agent share (`e2e_claude.rs`, `e2e_codex.rs`, `e2e_opencode.rs`,
//! `e2e_copilot.rs`): the stand-in model API served from the test, the agent's run, and the core's reading of what its
//! hooks recorded.

use std::{
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use studio_core::{Session, paths};
use studio_server::{App, Follower, Sink};
use studio_understanding::{CardStore, Effects, FakeWriter, RiskNotes};

/// The first file called `name` in a folder of `PATH`.
pub(crate) fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// `events`, each with its name, as the body of a streamed answer.
pub(crate) fn sse(events: &[(&str, serde_json::Value)]) -> String {
    events
        .iter()
        .map(|(name, data)| format!("event: {name}\ndata: {data}\n\n"))
        .collect()
}

/// Whether `url` is a chat-completions request, with or without the `/v1` an agent may add.
#[allow(dead_code, reason = "e2e_claude.rs and e2e_codex.rs speak other APIs")]
pub(crate) fn is_chat(url: &str) -> bool {
    url.starts_with("/chat/completions") || url.starts_with("/v1/chat/completions")
}

/// One answer of the model, as a whole chat-completions stream: a call of the tool `call` names, with its arguments, or
/// with no `call` a reply.
#[allow(dead_code, reason = "e2e_claude.rs and e2e_codex.rs speak other APIs")]
pub(crate) fn chat_answer(
    call: Option<(&str, serde_json::Value)>,
) -> Option<(&'static str, String)> {
    let delta = match call {
        Some((name, args)) => {
            serde_json::json!({ "role": "assistant", "tool_calls": [{ "index": 0, "id": "call_e2e",
            "type": "function", "function": { "name": name, "arguments": args.to_string() } }] })
        }
        None => serde_json::json!({ "role": "assistant", "content": "done" }),
    };
    let reason = if delta.get("tool_calls").is_some() {
        "tool_calls"
    } else {
        "stop"
    };
    let chunk = |delta: serde_json::Value, reason: Option<&str>| {
        serde_json::json!({ "id": "chatcmpl_e2e", "object": "chat.completion.chunk", "created": 0, "model": "m",
            "choices": [{ "index": 0, "delta": delta, "finish_reason": reason }],
            "usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 } })
    };
    // Chat completions send bare `data:` lines; `sse` writes an event name too, which a reader of them ignores.
    let body = sse(&[
        ("message", chunk(delta, None)),
        ("message", chunk(serde_json::json!({}), Some(reason))),
    ]) + "data: [DONE]\n\n";
    Some(("text/event-stream", body))
}

/// Runs `plotkeeper install <name>` with `home` as its home, `agent`'s folder first on the PATH and `envs` set, and checks
/// that it succeeded and printed `step`. Only `e2e_claude.rs` installs into every agent on the PATH, once for them all.
#[allow(
    dead_code,
    reason = "e2e_claude.rs and e2e_codex.rs install without the agent's folder"
)]
pub(crate) fn install(name: &str, home: &Path, agent: &Path, envs: &[(&str, &Path)], step: &str) {
    let install = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .args(["install", name])
        .env("HOME", home)
        .env("USERPROFILE", home)
        .envs(envs.iter().copied())
        .env("PATH", {
            let mut dirs = vec![agent.parent().unwrap().to_path_buf()];
            dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
            std::env::join_paths(dirs).unwrap()
        })
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&install.stdout);
    assert!(
        install.status.success() && said.contains(step),
        "install: {said}{}",
        String::from_utf8_lossy(&install.stderr)
    );
}

/// A stand-in model API on a free port of 127.0.0.1: its address, and the lines of the requests it has seen. `answer`
/// gets a request's path and body and gives the content type and body to send, or nothing for a 404.
pub(crate) fn stand_in(
    answer: impl Fn(&str, &str) -> Option<(&'static str, String)> + Send + 'static,
) -> (String, Arc<Mutex<Vec<String>>>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let address = format!("http://{}", server.server_addr().to_ip().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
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
            let response = match answer(&url, &body) {
                Some((kind, text)) => tiny_http::Response::from_string(text).with_header(
                    format!("Content-Type: {kind}")
                        .parse::<tiny_http::Header>()
                        .unwrap(),
                ),
                None => tiny_http::Response::from_string("").with_status_code(404),
            };
            request.respond(response).ok();
        }
    });
    (address, seen)
}

/// Runs `agent` to its end: its process id, its exit and what it said, for a failure message. One that runs past two
/// minutes is killed, with what it started: on Windows npm's `codex.cmd` is a `cmd.exe` around the agent, which would
/// keep the output open.
pub(crate) fn run_agent(agent: &mut Command) -> (u32, ExitStatus, String) {
    let mut child = agent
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
            if cfg!(windows) {
                Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/T", "/F"])
                    .status()
                    .ok();
            } else {
                child.kill().ok();
            }
        }
        thread::sleep(Duration::from_millis(100));
    };
    let output = child.wait_with_output().unwrap();
    let said = format!(
        "{status}: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (pid, status, said)
}

/// `path` without the `\\?\` prefix a canonical path has on Windows, as an agent and a shell take it.
pub(crate) fn without_verbatim_prefix(path: &Path) -> PathBuf {
    path.display()
        .to_string()
        .trim_start_matches(r"\\?\")
        .into()
}

/// The lines of the event log at `log`, once it holds one of each of `events`, or after 30 seconds as it is then.
pub(crate) fn recorded(log: &Path, events: &[&str]) -> Vec<serde_json::Value> {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let lines: Vec<serde_json::Value> = studio_hook::day_lines(log)
            .unwrap_or_default()
            .iter()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect();
        // Copilot's lines name the event in `studio_event`, the other agents' in `hook_event_name`.
        let named = |name: &str| {
            lines
                .iter()
                .any(|l| l["hook_event_name"] == name || l["studio_event"] == name)
        };
        if events.iter().all(|name| named(name)) || Instant::now() > until {
            return lines;
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// Checks that one process recorded `agent`'s lines of `events` in `recorded`: its own, not this test nor, on Windows,
/// `started`, the `cmd` that runs npm's `.cmd` shim. Other events are left out: Qwen runs a synchronous `SessionEnd`
/// through a short-lived launcher on Windows, whose pid that line carries (#1261).
#[allow(
    dead_code,
    reason = "only the agents run through npm's shim with a recorded process check it"
)]
pub(crate) fn one_agent_pid(
    recorded: &[serde_json::Value],
    agent: &str,
    events: &[&str],
    started: u32,
    out: &str,
) {
    let named = |l: &serde_json::Value, name: &&str| {
        l["hook_event_name"] == *name || l["studio_event"] == *name
    };
    let pids: std::collections::BTreeSet<_> = recorded
        .iter()
        .filter(|l| l["studio_agent"] == agent && events.iter().any(|name| named(l, name)))
        .map(|l| l["studio_pid"].as_u64())
        .collect();
    let not = [Some(std::process::id()), cfg!(windows).then_some(started)];
    assert!(
        pids.len() == 1
            && pids
                .iter()
                .all(|p| p.is_some_and(|p| p > 1 && !not.contains(&u32::try_from(p).ok()))),
        "{pids:?}, not {not:?}: {out}"
    );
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

/// The one session the core reads in `log`, once it is checked to be in the project `repo` with one turn that changed
/// `file` alone.
pub(crate) fn one_turn(log: &Path, repo: &Path, file: &str) -> Session {
    let app = read_core(log);
    let sessions: Vec<_> = app.core().sessions().into_iter().cloned().collect();
    assert_eq!(sessions.len(), 1, "{sessions:?}");
    let session = sessions.into_iter().next().unwrap();
    let repo = paths::read(&repo.display().to_string(), false).into_owned();
    assert!(paths::same(&session.project, &repo), "{session:?}");
    assert_eq!(session.turns.len(), 1, "{session:?}");
    let recorded = recorded(log, &[]);
    let files = session.turns[0].files.as_ref();
    let files = files.unwrap_or_else(|| panic!("no files: {session:?}\n{recorded:?}"));
    let changed: Vec<_> = files
        .files
        .iter()
        .map(|f| (paths::same(&f.root, &repo), f.path.as_str()))
        .collect();
    assert_eq!(changed, [(true, file)], "{repo}: {recorded:?}");
    session
}
