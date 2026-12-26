// Seam 4 (danielrispler/Falinks#461): the answer hook's contract. The binary gets a hook payload on stdin, a scratch `HOME`
// in which the test plays the studio (its running file, its watching file and its answer files), and is checked on
// stdout, the asks it leaves and the event log.
use crate::common::{feed, scratch as scratch_home};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use studio_hook::answer;

const SESSION: &str = "s-1";

/// How long a hook waits for an answer in a test that answers it. Long, so a test that has the hook
/// return "at once" can tell that from waiting out the timeout however slowly a loaded machine
/// starts a process: it checks the hook came back in under `PROMPTLY`, half of it.
const WAIT_MS: u64 = 60_000;
const PROMPTLY: Duration = Duration::from_millis(WAIT_MS / 2);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn scratch(name: &str) -> PathBuf {
    scratch_home(&format!("answer-{name}"))
}

fn data(home: &Path) -> PathBuf {
    studio_hook::event_log(home).parent().unwrap().to_owned()
}

/// The studio watches `session`: its pid and a heartbeat `age_ms` old. An age of 0 is a heartbeat
/// that stays fresh for the whole test, however slowly a loaded machine runs it: a test can take
/// longer than the staleness limit, and it is not testing that limit.
fn watch(home: &Path, session: &str, pid: u32, age_ms: u64) {
    let heartbeat = if age_ms == 0 {
        now_ms() + 600_000
    } else {
        now_ms() - age_ms
    };
    let watching = json!({ "session_id": session, "pid": pid, "heartbeat_ms": heartbeat });
    answer::write_private(&answer::watching_file(&data(home)), &watching).unwrap();
}

/// plotkeeper's server runs as `pid`: its running file names it, as the server publishes it (#892).
fn serve(home: &Path, pid: u32) {
    let running = json!({ "port": 47911, "token": "t", "version": "0", "pid": pid });
    answer::write_private(&answer::running_file(&data(home)), &running).unwrap();
}

/// A pid no process has any more.
fn dead_pid() -> u32 {
    let dir = scratch("dead-pid");
    let program = studio_test_support::fake(&dir, "done", &Default::default());
    let gone = Command::new(program).spawn().unwrap();
    let dead = gone.id();
    gone.wait_with_output().unwrap();
    fs::remove_dir_all(dir).ok();
    dead
}

/// A question at its permission request, which names no call id (#892).
fn asked() -> Value {
    json!({
        "session_id": SESSION,
        "hook_event_name": "PermissionRequest",
        "tool_name": "AskUserQuestion",
        "tool_input": { "questions": [
            { "question": "Which framework?", "header": "Framework", "multiSelect": false,
              "options": [{ "label": "React", "description": "Component library" }, { "label": "Vue" }] },
            { "question": "Which checks?", "header": "Checks", "multiSelect": true,
              "options": [{ "label": "Lint" }, { "label": "Tests" }, { "label": "Docs" }] }
        ] }
    })
}

/// A plan at its permission request, with the `planFilePath` Claude Code 2.1.326 adds there.
fn planned() -> Value {
    json!({
        "session_id": SESSION,
        "hook_event_name": "PermissionRequest",
        "tool_name": "ExitPlanMode",
        "tool_input": { "plan": "## Refactor auth\n1. Extract the token check", "planFilePath": "/tmp/plans/auth.md" }
    })
}

/// A permission request: it names no call id.
fn permission() -> Value {
    json!({
        "session_id": SESSION,
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": { "command": "rm -rf node_modules", "description": "Remove node_modules" },
        "permission_suggestions": []
    })
}

/// Each kind of call the hook answers, with an answer from the card that decides it.
fn kinds() -> [(&'static str, Value, Value); 3] {
    [
        (
            "a question",
            asked(),
            json!({ "answers": { "Which framework?": "Vue" } }),
        ),
        (
            "a plan",
            planned(),
            json!({ "decision": "allow", "mode": "auto" }),
        ),
        ("a permission", permission(), json!({ "decision": "allow" })),
    ]
}

/// What the hook prints once the card answers `payload` with `answer`, its nonce added.
fn answered(name: &str, payload: &Value, answer: Value) -> String {
    let home = scratch(name);
    watch(&home, SESSION, std::process::id(), 0);
    serve(&home, std::process::id());
    let since = Instant::now();
    let child = start(&home, WAIT_MS, payload);
    let mut answer = answer;
    answer["nonce"] = request(&home)["nonce"].clone();
    reply(&home, answer);
    let out = finish(child, since).0;
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
    out
}

fn decided(name: &str, payload: &Value, answer: Value) -> Value {
    serde_json::from_str(&answered(name, payload, answer)).unwrap()
}

fn start(home: &Path, timeout_ms: u64, payload: &Value) -> Child {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_plotkeeper-answer"));
    cmd.env("HOME", home)
        .env("USERPROFILE", home)
        .env_remove("XDG_DATA_HOME")
        .env("PLOTKEEPER_ANSWER_TIMEOUT_MS", timeout_ms.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    feed(cmd, payload)
}

/// What the hook printed, and how long it took from `since`. What it said on stderr is passed on to the test's.
fn finish(child: Child, since: Instant) -> (String, Duration) {
    let out = child.wait_with_output().unwrap();
    eprint!("{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success());
    (String::from_utf8(out.stdout).unwrap(), since.elapsed())
}

/// The session's asks on disk now, oldest first: every `<nonce>.json` in its folder, none of the answers or temp files.
fn asks(home: &Path) -> Vec<Value> {
    let Ok(entries) = fs::read_dir(answer::asks_dir(&data(home), SESSION)) else {
        return Vec::new();
    };
    let mut asks: Vec<Value> = entries
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_string_lossy();
            name.ends_with(".json") && !name.ends_with(".answer.json") && !name.starts_with('.')
        })
        .filter_map(|path| {
            let text = fs::read_to_string(&path).ok()?;
            // Unix only: Windows uses ACLs for private files.
            #[cfg(unix)]
            assert_eq!(
                std::os::unix::fs::PermissionsExt::mode(
                    &fs::metadata(&path).unwrap().permissions()
                ) & 0o777,
                0o600
            );
            serde_json::from_str(&text).ok()
        })
        .collect();
    asks.sort_by_key(|ask| ask["asked_ms"].as_u64());
    asks
}

/// The session's first `n` requests the hook leaves for the studio, once they appear.
fn requests(home: &Path, n: usize) -> Vec<Value> {
    let until = Instant::now() + PROMPTLY;
    while Instant::now() < until {
        let asks = asks(home);
        if asks.len() >= n {
            return asks;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("no {n} requests appeared");
}

/// The request the hook leaves for the studio, once it appears.
fn request(home: &Path) -> Value {
    requests(home, 1).remove(0)
}

/// The studio's answer, to the request whose nonce it echoes.
fn reply(home: &Path, answer: Value) {
    let nonce = answer["nonce"].as_str().unwrap();
    answer::write_private(&answer::answer_file(&data(home), SESSION, nonce), &answer).unwrap();
}

/// The event log's lines.
fn logged(home: &Path) -> Vec<Value> {
    let text = crate::common::logged_text(&studio_hook::event_log(home));
    text.lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn an_answer_allows_the_call_with_the_questions_and_each_chosen_label() {
    let home = scratch("answer");
    serve(&home, std::process::id());
    let since = Instant::now();
    let child = start(&home, WAIT_MS, &asked());
    let ask = request(&home);
    assert_eq!(ask["tool_input"], asked()["tool_input"]);
    let answers = json!({ "Which framework?": "React", "Which checks?": ["Lint", "Tests"] });
    reply(&home, json!({ "nonce": ask["nonce"], "answers": answers }));
    let (out, _) = finish(child, since);
    let out: Value = serde_json::from_str(&out).unwrap();
    let mut input = asked()["tool_input"].clone();
    input["answers"] = json!({ "Which framework?": "React", "Which checks?": "Lint, Tests" });
    assert_eq!(
        out,
        json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest",
            "decision": { "behavior": "allow", "updatedInput": input } } })
    );
    // The request is gone once answered.
    assert_eq!(asks(&home), Vec::<Value>::new());
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}

/// What happens while a plan waits, in `a_plan_at_its_permission_request_waits_in_the_background`.
enum Then {
    /// Nothing: the hook is expected not to wait at all.
    Nothing,
    /// The card answers it.
    Answer(Value),
    /// A question in the same session asks and is answered in the terminal; then the card allows the plan.
    SecondAsk,
    /// Its own ask file is removed, as the server does once the terminal answered.
    AskRemoved,
    /// Nothing until its deadline, with another call's ask beside it.
    Deadline,
    /// The server stops: its running file names a dead pid.
    ServerGone,
}

/// One case of `a_plan_at_its_permission_request_waits_in_the_background`: its name, the server's pid in its running
/// file, if any, what happens, the hook's output and the reason of the `StudioWaitEnded` line it appends, if any.
type PlanCase = (&'static str, Option<u32>, Then, Value, Option<&'static str>);

/// The cases of `a_plan_at_its_permission_request_waits_in_the_background`.
fn plan_cases() -> [PlanCase; 9] {
    let me = std::process::id();
    let input = planned()["tool_input"].clone();
    // Approved, it sets the session's mode, explicitly even for "review edits" (#892, critic #11).
    let approved = |mode: &str| {
        json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest",
            "decision": { "behavior": "allow", "updatedInput": input,
                "updatedPermissions": [{ "type": "setMode", "mode": mode, "destination": "session" }] } } })
    };
    let changed = json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest",
        "decision": { "behavior": "deny", "message": "Split the token check into its own step." } } });
    [
        ("no running file", None, Then::Nothing, Value::Null, None),
        (
            "a dead server pid",
            Some(dead_pid()),
            Then::Nothing,
            Value::Null,
            None,
        ),
        (
            "approved in auto mode with no page watching",
            Some(me),
            Then::Answer(json!({ "decision": "allow", "mode": "auto" })),
            approved("auto"),
            None,
        ),
        (
            "approved, reviewing edits",
            Some(me),
            Then::Answer(json!({ "decision": "allow", "mode": "review" })),
            approved("default"),
            None,
        ),
        (
            "sent back with a change",
            Some(me),
            Then::Answer(
                json!({ "decision": "deny", "message": "Split the token check into its own step." }),
            ),
            changed,
            None,
        ),
        (
            "a second ask meanwhile",
            Some(me),
            Then::SecondAsk,
            approved("auto"),
            None,
        ),
        (
            "its ask removed",
            Some(me),
            Then::AskRemoved,
            Value::Null,
            None,
        ),
        (
            "its deadline",
            Some(me),
            Then::Deadline,
            Value::Null,
            Some("deadline"),
        ),
        (
            "the server gone",
            Some(me),
            Then::ServerGone,
            Value::Null,
            Some("server_gone"),
        ),
    ]
}

/// #892: a plan waits at its permission request whenever plotkeeper's server runs, whether or not the page shows its
/// session, until the card answers it, its ask goes, its deadline passes or the server stops.
#[test]
fn a_plan_at_its_permission_request_waits_in_the_background() {
    let input = planned()["tool_input"].clone();
    for (case, server, then, out, ended) in plan_cases() {
        let home = scratch(&format!("plan-{}", case.replace(' ', "-")));
        if let Some(pid) = server {
            serve(&home, pid);
        }
        // Another call's ask, which the deadline leaves in place.
        let other = matches!(then, Then::Deadline).then(|| json!({ "nonce": "0123" }));
        if let Some(other) = &other {
            let path = answer::ask_file(&data(&home), SESSION, "0123");
            answer::write_private(&path, other).unwrap();
        }
        let (printed, took) = plan_waits(&home, case, then);
        assert_eq!(printed, out, "{case}");
        assert!(took < PROMPTLY, "{case}: took {took:?}");
        // It leaves no ask of its own, and only its own goes.
        assert_eq!(asks(&home), Vec::from_iter(other), "{case}");
        let lines = logged(&home);
        let waits: Vec<&Value> = (lines.iter())
            .filter(|l| l["hook_event_name"] == "StudioWaitEnded")
            .collect();
        let reasons: Vec<&str> = (waits.iter())
            .map(|l| l["studio_wait_ended"].as_str().unwrap())
            .collect();
        assert_eq!(reasons, Vec::from_iter(ended), "{case}");
        for line in waits {
            assert_eq!(line["session_id"], SESSION, "{case}");
            assert_eq!(line["tool_name"], "ExitPlanMode", "{case}");
            assert_eq!(line["tool_input"], input, "{case}");
            assert_eq!(line["studio_asked_by"], "PermissionRequest", "{case}");
            assert!(line["studio_received_ms"].as_u64().unwrap() > 0, "{case}");
        }
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&home).ok();
    }
}

/// Runs the hook on `planned()` in `home` while `then` happens: what it printed (`null` for nothing) and how long it
/// took.
fn plan_waits(home: &Path, case: &str, then: Then) -> (Value, Duration) {
    let timeout = if matches!(then, Then::Deadline) {
        300
    } else {
        WAIT_MS
    };
    let since = Instant::now();
    let child = start(home, timeout, &planned());
    let nonce = match then {
        Then::Nothing => Value::Null,
        _ => request(home)["nonce"].clone(),
    };
    let answer = |mut answer: Value| {
        answer["nonce"] = nonce.clone();
        reply(home, answer);
    };
    match then {
        Then::Nothing | Then::Deadline => {}
        Then::Answer(decision) => answer(decision),
        Then::SecondAsk => {
            let second = start(home, WAIT_MS, &asked());
            let both = requests(home, 2);
            let question = both.iter().find(|a| a["tool_name"] == "AskUserQuestion");
            reply(home, json!({ "nonce": question.unwrap()["nonce"] }));
            assert_eq!(finish(second, since).0, "", "{case}");
            // The plan still waits, its ask in place.
            let left: Vec<Value> = asks(home).iter().map(|a| a["nonce"].clone()).collect();
            assert_eq!(left, std::slice::from_ref(&nonce), "{case}");
            answer(json!({ "decision": "allow", "mode": "auto" }));
        }
        Then::AskRemoved => {
            let path = answer::ask_file(&data(home), SESSION, nonce.as_str().unwrap());
            fs::remove_file(path).unwrap();
        }
        Then::ServerGone => serve(home, dead_pid()),
    }
    let (printed, took) = finish(child, since);
    let printed = match printed.as_str() {
        "" => Value::Null,
        text => serde_json::from_str(text).unwrap(),
    };
    (printed, took)
}

#[test]
fn an_allowed_and_a_denied_permission_each_give_their_decision() {
    let allowed = decided("perm-allow", &permission(), json!({ "decision": "allow" }));
    assert_eq!(
        allowed,
        json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest",
            "decision": { "behavior": "allow" } } })
    );
    let denied = decided("perm-deny", &permission(), json!({ "decision": "deny" }));
    let decision = &denied["hookSpecificOutput"]["decision"];
    assert_eq!(
        denied["hookSpecificOutput"]["hookEventName"],
        "PermissionRequest"
    );
    assert_eq!(decision["behavior"], "deny");
    let message = decision["message"].as_str().unwrap();
    assert!(message.contains("plotkeeper card"), "{message}");
}

/// An edit of a secret-named file, at event `name`, which puts `text` in it.
fn secret_edit(name: &str, id: &str, text: &str) -> Value {
    let mut line = json!({ "session_id": SESSION, "prompt_id": "p-1", "cwd": "/w/app", "hook_event_name": name,
        "tool_name": "Edit",
        "tool_input": { "file_path": "/w/app/.env.local", "old_string": "KEY=", "new_string": text } });
    if name == "PermissionRequest" {
        line["permission_suggestions"] =
            json!([{ "type": "addRules", "rules": [{ "ruleContent": text }] }]);
    } else {
        line["tool_use_id"] = id.into();
    }
    line
}

/// Two edits of one secret-named file wait at once: each request on disk and each line in the log says which file and how
/// much is left out, never the text; the page's answer to one gives the decision any permission gets and leaves the
/// other waiting, and the session stops waiting with the second.
#[test]
fn two_waiting_edits_of_a_secret_named_file_are_answered_one_at_a_time() {
    let home = scratch("secret-edits");
    watch(&home, SESSION, std::process::id(), 0);
    let record = |line: &Value| {
        let mut cmd = crate::common::untimed(crate::common::hook(&home));
        cmd.args(["--agent", "claude"]);
        assert!(feed(cmd, line).wait().unwrap().success());
    };
    let session = || {
        let text = crate::common::logged_text(&studio_hook::event_log(&home));
        assert!(!text.contains("planted"), "{text}");
        studio_core::Studio::replayed(text.lines())
    };
    record(
        &json!({ "session_id": SESSION, "prompt_id": "p-1", "cwd": "/w/app",
        "hook_event_name": "UserPromptSubmit", "prompt": "go" }),
    );
    let edits = [
        ("e-1", "KEY=planted", "allow"),
        ("e-2", "KEY=planted-longer", "deny"),
    ];
    for (id, text, _) in edits {
        record(&secret_edit("PreToolUse", id, text));
    }
    let since = Instant::now();
    let mut waiting = Vec::new();
    for (n, (id, text, decision)) in edits.into_iter().enumerate() {
        let payload = secret_edit("PermissionRequest", id, text);
        record(&payload);
        let child = start(&home, WAIT_MS, &payload);
        let ask = requests(&home, n + 1).remove(n);
        assert!(!ask.to_string().contains("planted"), "{ask}");
        assert_eq!(ask["tool_input"]["file_path"], "/w/app/.env.local");
        waiting.push((id, text, decision, ask, child));
    }
    assert_ne!(waiting[0].3["tool_input"], waiting[1].3["tool_input"]);

    let state = |studio: &studio_core::Studio, ask: &Value| {
        let call = studio_core::AskedCallRef {
            tool: "Edit",
            input: &ask["tool_input"],
            agent: None,
        };
        let session = studio.session(SESSION).unwrap();
        session.ask_state(call, ask["asked_ms"].as_u64().unwrap())
    };
    let asks: Vec<Value> = waiting.iter().map(|w| w.3.clone()).collect();
    for (n, (id, text, decision, ask, child)) in waiting.into_iter().enumerate() {
        let studio = session();
        assert_eq!(
            studio.session(SESSION).unwrap().state,
            studio_core::State::NeedsYou
        );
        assert_eq!(state(&studio, &ask), studio_core::AskState::Open);
        let answer = json!({ "decision": decision });
        let plain = answered("secret-plain", &permission(), answer.clone());
        reply(
            &home,
            json!({ "nonce": ask["nonce"], "decision": decision }),
        );
        assert_eq!(finish(child, since).0, plain, "{id}");
        record(&secret_edit("PostToolUse", id, text));
        let studio = session();
        let closed = studio_core::AskState::Closed(studio_core::Source::Card);
        assert_eq!(state(&studio, &asks[n]), closed, "{id}");
        if let Some(other) = asks.get(n + 1) {
            assert_eq!(state(&studio, other), studio_core::AskState::Open);
        }
    }
    let studio = session();
    assert_eq!(
        studio.session(SESSION).unwrap().state,
        studio_core::State::Running
    );
    let saved = String::from_utf8(studio.save()).unwrap();
    assert!(!saved.contains("planted"), "{saved}");
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}

#[test]
fn an_answer_that_does_not_fit_its_call_gives_no_decision() {
    let cases = [
        (
            "plan answers",
            planned(),
            json!({ "answers": { "Which framework?": "Vue" } }),
        ),
        ("question decision", asked(), json!({ "decision": "allow" })),
        // A plan's approval names its mode, and sending it back its message (#892).
        (
            "plan approval with no mode",
            planned(),
            json!({ "decision": "allow" }),
        ),
        (
            "plan approval with another mode",
            planned(),
            json!({ "decision": "allow", "mode": "bypassPermissions" }),
        ),
        (
            "plan sent back with no message",
            planned(),
            json!({ "decision": "deny" }),
        ),
        (
            "plan sent back with an empty message",
            planned(),
            json!({ "decision": "deny", "message": " " }),
        ),
        ("odd decision", permission(), json!({ "decision": "yes" })),
    ];
    for (case, payload, answer) in cases {
        assert_eq!(answered("mismatch", &payload, answer), "", "{case}");
    }
}

#[test]
fn a_card_answer_goes_in_the_event_log_and_a_terminal_one_does_not() {
    let home = scratch("logged");
    watch(&home, SESSION, std::process::id(), 0);
    serve(&home, std::process::id());
    let log = studio_hook::event_log(&home);
    for payload in [permission(), planned(), asked()] {
        let since = Instant::now();
        let child = start(&home, WAIT_MS, &payload);
        reply(&home, json!({ "nonce": request(&home)["nonce"] }));
        finish(child, since);
    }
    assert!(!log.exists(), "a terminal answer was logged");

    let since = Instant::now();
    let child = start(&home, WAIT_MS, &permission());
    let nonce = request(&home)["nonce"].clone();
    reply(&home, json!({ "nonce": nonce, "decision": "deny" }));
    finish(child, since);
    let lines = logged(&home);
    assert_eq!(lines.len(), 1);
    let line = &lines[0];
    assert_eq!(line["hook_event_name"], "StudioAnswer");
    assert_eq!(line["studio_asked_by"], "PermissionRequest");
    assert_eq!(line["session_id"], SESSION);
    assert_eq!(line["tool_name"], "Bash");
    assert_eq!(line["tool_input"], permission()["tool_input"]);
    assert_eq!(line["studio_answer"], json!({ "decision": "deny" }));
    assert!(line["studio_received_ms"].as_u64().unwrap() > 0);
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}

/// Other tools keep today's rule (#892, D5): a permission waits only while the page shows its session, even while the
/// server runs.
#[test]
fn a_permission_with_nobody_watching_or_a_stale_watching_file_returns_at_once() {
    let home = scratch("stale");
    let dead = dead_pid();
    let me = std::process::id();
    serve(&home, me);
    // Each case's watching file: the session watched, the pid and the heartbeat's age.
    type Watching<'a> = Option<(&'a str, u32, u64)>;
    let cases: [(&str, Watching); 4] = [
        ("no watching file, the server running", None),
        ("another session watched", Some(("s-2", me, 0))),
        ("a dead pid", Some((SESSION, dead, 0))),
        ("an old heartbeat", Some((SESSION, me, 6_000))),
    ];
    for (case, watching) in cases {
        // Cleanup: a leftover temp file fails no test.
        fs::remove_file(answer::watching_file(&data(&home))).ok();
        if let Some((session, pid, age)) = watching {
            watch(&home, session, pid, age);
        }
        let since = Instant::now();
        let (out, took) = finish(start(&home, WAIT_MS, &permission()), since);
        assert_eq!(out, "", "{case}");
        assert!(took < PROMPTLY, "{case}: took {took:?}");
        assert_eq!(asks(&home), Vec::<Value>::new(), "{case}");
    }
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}

#[test]
fn a_timeout_or_answer_in_the_terminal_returns_no_decision() {
    let home = scratch("terminal");
    serve(&home, std::process::id());
    for (kind, payload, _) in kinds() {
        watch(&home, SESSION, std::process::id(), 0);
        let since = Instant::now();
        let (out, took) = finish(start(&home, 150, &payload), since);
        assert_eq!(out, "", "{kind}");
        assert!(
            took >= Duration::from_millis(150),
            "{kind}: returned before its timeout: {took:?}"
        );

        let since = Instant::now();
        let child = start(&home, WAIT_MS, &payload);
        let ask = request(&home);
        assert_eq!(ask["hook_event_name"], payload["hook_event_name"], "{kind}");
        assert_eq!(ask["tool_input"], payload["tool_input"], "{kind}");
        reply(&home, json!({ "nonce": ask["nonce"] }));
        let (out, took) = finish(child, since);
        assert_eq!(out, "", "{kind}");
        assert!(took < PROMPTLY, "{kind}");
    }
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}

// Unix only: Windows uses ACLs and reparse points for the file checks below.
#[cfg(unix)]
#[test]
fn an_answer_with_a_wrong_nonce_or_an_untrusted_file_is_refused() {
    let home = scratch("nonce");
    serve(&home, std::process::id());
    for (kind, payload, answer) in kinds() {
        // A fresh heartbeat, as the studio's every second.
        watch(&home, SESSION, std::process::id(), 0);
        let since = Instant::now();
        let child = start(&home, WAIT_MS, &payload);
        let ask = request(&home);
        assert_ne!(ask["nonce"], "", "{kind}");
        let path = answer::answer_file(&data(&home), SESSION, ask["nonce"].as_str().unwrap());
        let mut linked = answer;
        linked["nonce"] = ask["nonce"].clone();
        let mut wrong = linked.clone();
        wrong["nonce"] = "0123456789abcdef0123456789abcdef".into();
        answer::write_private(&path, &wrong).unwrap();
        // The hook removes each answer it reads, accepted or not, so a refused one is gone while the
        // hook still waits; a wrongly accepted one would end the wait with a decision.
        removed(&path, kind);

        // The right nonce in a file others may write is refused too.
        let temp = path.with_extension("open");
        fs::write(&temp, linked.to_string()).unwrap();
        fs::set_permissions(&temp, std::os::unix::fs::PermissionsExt::from_mode(0o644)).unwrap();
        fs::rename(&temp, &path).unwrap();
        removed(&path, kind);

        // So is a link to a private file, which could point anywhere.
        let target = path.with_extension("target");
        answer::write_private(&target, &linked).unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();
        removed(&path, kind);

        // The hook is still waiting; a nonce-only answer ends it with no decision.
        reply(&home, json!({ "nonce": ask["nonce"] }));
        assert_eq!(finish(child, since).0, "", "{kind}");
    }
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}

/// A refused file is consumed and the hook keeps waiting for the next, valid decision.
#[cfg(windows)]
#[test]
fn windows_checks_the_answer_file_before_taking_its_decision() {
    enum Candidate<'a> {
        Owner(&'a str),
        WrongNonce,
        ReparsePoint,
    }
    use Candidate::*;
    let identity = Command::new("whoami.exe")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .unwrap();
    assert!(identity.status.success());
    // The SID is the final quoted CSV field, independent of the account name's spelling.
    let identity = String::from_utf8_lossy(&identity.stdout);
    let sid = identity
        .trim()
        .rsplit(',')
        .next()
        .unwrap()
        .trim_matches('"');
    assert!(sid.starts_with("S-1-"), "{identity}");
    let user = format!("*{sid}");
    let mut cases = vec![
        ("user", Owner(&user), "allow"),
        ("wrong-nonce", WrongNonce, "deny"),
        ("reparse-point", ReparsePoint, "deny"),
    ];
    // Both hosted Windows runners are elevated. Setting a foreign owner requires that privilege.
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        cases.extend([
            ("Administrators", Owner("*S-1-5-32-544"), "allow"),
            ("LocalSystem", Owner("*S-1-5-18"), "deny"),
        ]);
    }
    let mut actual = Vec::new();
    let mut expected = Vec::new();
    for (name, candidate, decision) in cases {
        let home = scratch(&format!("windows-{name}"));
        watch(&home, SESSION, std::process::id(), 0);
        let since = Instant::now();
        let child = start(&home, WAIT_MS, &permission());
        let ask = request(&home);
        let nonce = ask["nonce"].as_str().unwrap();
        let path = answer::answer_file(&data(&home), SESSION, nonce);
        let temp = path.with_extension("pending");
        let echoed = if matches!(candidate, WrongNonce) {
            "another-request"
        } else {
            nonce
        };
        answer::write_private(&temp, &json!({ "nonce": echoed, "decision": "allow" })).unwrap();
        if let Owner(owner) = candidate {
            let set = Command::new("icacls.exe")
                .arg(&temp)
                .args(["/setowner", owner])
                .output()
                .unwrap();
            assert!(set.status.success(), "{name}: {set:?}");
        }
        if matches!(candidate, ReparsePoint) {
            std::os::windows::fs::symlink_file(&temp, &path).unwrap();
        } else {
            fs::rename(temp, &path).unwrap();
        }
        removed(&path, name);

        // Only a refused answer leaves the hook waiting to take this second decision.
        reply(&home, json!({ "nonce": nonce, "decision": "deny" }));
        let out = finish(child, since).0;
        let out: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
        actual.push((
            name,
            out["hookSpecificOutput"]["decision"]["behavior"].clone(),
        ));
        expected.push((name, json!(decision)));
        fs::remove_dir_all(home).ok();
    }
    assert_eq!(actual, expected);
}

/// Waits until the hook has removed the answer file `path`, a link included.
fn removed(path: &Path, kind: &str) {
    let until = Instant::now() + PROMPTLY;
    while !path
        .symlink_metadata()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        assert!(Instant::now() < until, "{kind}: the answer was not removed");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_request_names_the_agent_that_asks_so_the_studio_can_tell_whose_card_it_is() {
    let home = scratch("agent");
    serve(&home, std::process::id());
    let mut subagent = asked();
    subagent["agent_id"] = "a-7".into();
    for (payload, agent) in [(subagent, json!("a-7")), (asked(), Value::Null)] {
        let since = Instant::now();
        let child = start(&home, WAIT_MS, &payload);
        let ask = request(&home);
        assert_eq!(ask["agent_id"], agent);
        reply(&home, json!({ "nonce": ask["nonce"] }));
        assert_eq!(finish(child, since).0, "");
    }
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}

/// A call that is no permission request passes at once: a plan or a question waits at its permission request
/// now, so its `PreToolUse` no longer waits (#892), with the server running and the page watching.
#[test]
fn other_calls_pass_through_at_once() {
    let home = scratch("other");
    watch(&home, SESSION, std::process::id(), 0);
    serve(&home, std::process::id());
    let at_start = |mut payload: Value| {
        payload["hook_event_name"] = "PreToolUse".into();
        payload["tool_use_id"] = "toolu_2".into();
        payload
    };
    let mut bash = at_start(asked());
    bash["tool_name"] = "Bash".into();
    let mut notice = permission();
    notice["hook_event_name"] = "Notification".into();
    for payload in [bash, at_start(planned()), at_start(asked()), notice] {
        let since = Instant::now();
        let out = start(&home, WAIT_MS, &payload).wait_with_output().unwrap();
        assert!(since.elapsed() < PROMPTLY, "{payload}");
        assert!(out.status.success(), "{payload}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "", "{payload}");
        // Passed on by its rule, not by an error the hook met on the way.
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{payload}");
        assert_eq!(asks(&home), Vec::<Value>::new(), "{payload}");
    }
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}

// Blocked commands (danielrispler/plotkeeper#572): Daniel handles them in his agent, so the hook never waits on one.

#[test]
fn a_blocked_command_returns_no_decision_at_once_and_leaves_no_request() {
    let home = scratch("blocked");
    watch(&home, SESSION, std::process::id(), 0);
    let denied = json!({
        "session_id": SESSION,
        "hook_event_name": "PermissionDenied",
        "tool_name": "Bash",
        "tool_use_id": "toolu_9",
        "tool_input": { "command": "claude -p hi" },
        "cwd": "/work/repo",
        "reason": "Nested agent runs are blocked."
    });
    let since = Instant::now();
    let (out, took) = finish(start(&home, WAIT_MS, &denied), since);
    assert_eq!(out, "");
    assert!(took < PROMPTLY, "it waited {took:?}");
    assert!(!data(&home).join("blocked").exists());
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}

/// Another harness that runs Claude Code's plugin hooks can send its own payload to the Claude entry's answer hook
/// (spec #320, "One event, one record, the right agent"): one with Cursor's marker raises no card there and is let
/// through at once, so that harness asks as it does without plotkeeper.
#[test]
fn a_payload_with_another_harness_marker_raises_no_card_on_the_claude_entry() {
    let home = scratch("foreign");
    watch(&home, SESSION, std::process::id(), 0);
    let mut payload = asked();
    payload["cursor_version"] = json!("2.1.4");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_plotkeeper-answer"));
    cmd.args(["--agent", "claude"])
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env_remove("XDG_DATA_HOME")
        .env("PLOTKEEPER_ANSWER_TIMEOUT_MS", WAIT_MS.to_string())
        .stdout(Stdio::piped());
    let since = Instant::now();
    let (out, took) = finish(feed(cmd, &payload), since);
    assert_eq!(out, "");
    assert!(took < PROMPTLY, "it waited {took:?} for a card");
    assert_eq!(asks(&home), Vec::<Value>::new());
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}
