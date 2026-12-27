//! The `plotkeeper` binary as Daniel runs it (danielrispler/plotkeeper#325): it serves on a free port, a second start for the
//! same data folder finds the first and exits, and Ctrl+C stops the first cleanly. The browser stays closed.

// Unix only: Ctrl+C is sent with `kill -INT`, which also stops every start a test leaves running (`Stopped`).
#![cfg(unix)]

mod isolated_home;

use studio_test_support::{git, repo_in};

use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// A start with no harness on the PATH and no terminal, so it neither asks nor wires (#434) and its first line is the
/// address. It starts in the home folder, which is in no git repository, so it adds no project.
fn plotkeeper(home: &std::path::Path) -> Child {
    plotkeeper_in(home, home)
}

/// [`plotkeeper`] started in `folder`.
fn plotkeeper_in(home: &std::path::Path, folder: &std::path::Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .current_dir(folder)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .env("PLOTKEEPER_NO_BROWSER", "1")
        .env("PLOTKEEPER_CARD_WRITER", "fake")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

/// The address the process printed.
fn address(child: &mut Child) -> String {
    let mut line = String::new();
    BufReader::new(child.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    line.trim()
        .strip_prefix("plotkeeper: ")
        .unwrap_or_else(|| panic!("no address in {line:?}"))
        .to_string()
}

fn wait(child: &mut Child) -> std::process::ExitStatus {
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        assert!(Instant::now() < until, "the process did not exit");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_second_start_opens_the_first_and_ctrl_c_stops_it() {
    isolated_home::set();
    let home = tempfile::tempdir().unwrap();
    let mut first = plotkeeper(home.path());
    let url = address(&mut first);
    assert!(
        url.starts_with("http://127.0.0.1:") && url.contains("/?token="),
        "{url}"
    );

    // The running file says the version, for a second start of another version (#439).
    let data = studio_hook::data_dir(home.path());
    let running: serde_json::Value =
        serde_json::from_slice(&std::fs::read(data.join("plotkeeper.running.json")).unwrap())
            .unwrap();
    assert_eq!(running["version"], env!("CARGO_PKG_VERSION"));
    // And its pid, which the answer hook waits on (#892).
    assert_eq!(running["pid"], first.id());
    assert!(studio_hook::answer::server_runs(&data));

    let mut second = plotkeeper(home.path());
    assert_eq!(address(&mut second), url);
    assert!(wait(&mut second).success());

    let kill = Command::new("kill")
        .args(["-INT", &first.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    assert!(wait(&mut first).success(), "Ctrl+C is a clean stop");
    assert!(!data.join("plotkeeper.running.json").exists());
    assert!(!studio_hook::answer::server_runs(&data));
}

/// `plotkeeper --version` says the npm package's version (#368), the one `npm i -g plotkeeper` installed, and touches
/// nothing in the home folder.
#[test]
fn version_is_the_npm_packages() {
    isolated_home::set();
    let home = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .arg("--version")
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let package: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../npm/package.json"))
            .unwrap(),
    )
    .unwrap();
    let expected = format!("plotkeeper {}\n", package["version"].as_str().unwrap());
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
}

/// `plotkeeper --help` and `-h` print the usage and exit 0; an unknown command still fails.
#[test]
fn help_prints_the_usage_and_an_unknown_command_fails() {
    isolated_home::set();
    let home = tempfile::tempdir().unwrap();
    // (arguments, succeeds, the output that must hold what)
    for (args, ok, stream, says) in [
        (vec!["--help"], true, "stdout", "usage: plotkeeper"),
        (vec!["-h"], true, "stdout", "usage: plotkeeper"),
        (
            vec!["--help"],
            true,
            "stdout",
            "plotkeeper ruled-out <session> [--redo]",
        ),
        (
            vec!["--help"],
            true,
            "stdout",
            "plotkeeper install [--yes] [agents]",
        ),
        (vec!["--help"], true, "stdout", "except one you said no to"),
        (
            vec!["--help"],
            true,
            "stdout",
            "plotkeeper uninstall [agents]",
        ),
        (
            vec!["--help"],
            true,
            "stdout",
            "claude, agy, codex, cursor, copilot, qwen, opencode, cline",
        ),
        (
            vec!["ruled-out"],
            false,
            "stderr",
            "plotkeeper ruled-out <session> [--redo]",
        ),
        (vec!["nonsense"], false, "stderr", "unknown command"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
            .args(&args)
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .output()
            .unwrap();
        assert_eq!(out.status.success(), ok, "{args:?}: {out:?}");
        let said = if stream == "stdout" {
            &out.stdout
        } else {
            &out.stderr
        };
        assert!(
            String::from_utf8_lossy(said).contains(says),
            "{args:?}: {out:?}"
        );
    }
}

/// A start in a folder under a temporary root says why it can't be a project, one terminal line; a start in a normal
/// folder says nothing of the kind.
#[test]
fn a_start_in_a_temporary_folder_says_why_and_a_normal_one_does_not() {
    isolated_home::set();
    // A folder under the repository, off every temporary root, for the normal start.
    let normal = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let temporary = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    for (folder, says) in [(temporary.path(), true), (normal.path(), false)] {
        let home = tempfile::tempdir().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
            .current_dir(folder)
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("PATH", "/usr/bin:/bin")
            .env("PLOTKEEPER_NO_BROWSER", "1")
            .env("PLOTKEEPER_CARD_WRITER", "fake")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        address(&mut child);
        Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(err.contains("temporary folder"), says, "{folder:?}: {err}");
    }
}

/// Holds the data folder's lock as a running plotkeeper would, with `running` as its running file, and starts a second
/// plotkeeper against it.
fn second_start_against(running: serde_json::Value) -> std::process::Output {
    isolated_home::set();
    let home = tempfile::tempdir().unwrap();
    let data = studio_hook::data_dir(home.path());
    std::fs::create_dir_all(&data).unwrap();
    let lock = std::fs::File::create(data.join("plotkeeper.lock")).unwrap();
    lock.try_lock().unwrap();
    std::fs::write(data.join("plotkeeper.running.json"), running.to_string()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .current_dir(home.path())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("PLOTKEEPER_NO_BROWSER", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "plotkeeper: http://127.0.0.1:4321/?token=abc\n",
        "the page is opened"
    );
    out
}

/// A second start against an older server says so and still opens its page (#439); it never stops it.
#[test]
fn a_second_start_against_another_version_says_so() {
    let out = second_start_against(serde_json::json!({
        "port": 4321, "token": "abc", "version": "0.0.1"
    }));
    let expected = format!(
        "plotkeeper 0.0.1 is still running; stop it (Ctrl+C) and run again to use {}\n",
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(String::from_utf8_lossy(&out.stderr), expected);
}

#[test]
fn a_second_start_against_the_same_version_says_nothing() {
    let out = second_start_against(serde_json::json!({
        "port": 4321, "token": "abc", "version": env!("CARGO_PKG_VERSION")
    }));
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
}

/// A running file from before #439 has no version: the page opens as before, with no notice.
#[test]
fn a_second_start_against_a_running_file_without_a_version_opens_the_page() {
    let out = second_start_against(serde_json::json!({ "port": 4321, "token": "abc" }));
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
}

/// A first start waiting on its question holds the lock but has no address yet (#434): a second start says the first
/// may be waiting for an answer in its terminal.
#[test]
fn a_second_start_while_the_first_has_no_address_says_it_may_be_waiting_for_an_answer() {
    isolated_home::set();
    let home = tempfile::tempdir().unwrap();
    let data = studio_hook::data_dir(home.path());
    std::fs::create_dir_all(&data).unwrap();
    let lock = std::fs::File::create(data.join("plotkeeper.lock")).unwrap();
    lock.try_lock().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .current_dir(home.path())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("PLOTKEEPER_NO_BROWSER", "1")
        .output()
        .unwrap();
    assert!(!out.status.success(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("waiting for an answer in its terminal"),
        "{text}"
    );
}

/// What command `command` of the plotkeeper serving `url` answers, through its API with the token the address carries.
fn ask(url: &str, command: &str) -> serde_json::Value {
    let rest = url.strip_prefix("http://127.0.0.1:").unwrap();
    let (port, rest) = rest.split_once('/').unwrap();
    let token = rest.strip_prefix("?token=").unwrap();
    let token = token.split('#').next().unwrap();
    let mut stream = std::net::TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
    let request = format!(
        "POST /api/{command} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: plotkeeper-{port}={token}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    let body = raw.split_once("\r\n\r\n").unwrap().1;
    serde_json::from_str(body).unwrap_or_else(|e| panic!("{command}: {e}: {raw}"))
}

/// The saved projects of the plotkeeper serving `url`.
fn saved_projects(url: &str) -> Vec<String> {
    let list = ask(url, "projects");
    list.as_array()
        .unwrap()
        .iter()
        .map(|p| p["path"].as_str().unwrap().to_string())
        .collect()
}

/// A store file cut short (#908, "Corrupt store"): the start moves it aside and serves, and a page opened afterwards asks for the
/// notice naming where it is kept.
#[test]
fn a_start_with_a_store_file_that_does_not_parse_serves_and_a_page_asks_for_its_notice() {
    isolated_home::set();
    let home = tempfile::tempdir().unwrap();
    let data = studio_hook::data_dir(home.path());
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("summaries.json"), "[{\"request\": ").unwrap();

    let mut running = Stopped(plotkeeper(home.path()));
    let url = address(&mut running.0);

    let notice = ask(&url, "store_notice");
    let notice = notice
        .as_str()
        .unwrap_or_else(|| panic!("no notice: {notice}"));
    let moved: Vec<_> = std::fs::read_dir(&data)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().contains(".unreadable-"))
        .collect();
    let [aside] = &moved[..] else {
        panic!("one file moved aside in {}", data.display());
    };
    assert!(notice.contains(&aside.display().to_string()), "{notice}");
    assert_eq!(std::fs::read(aside).unwrap(), b"[{\"request\": ");
}

/// The question about the saved diffs an earlier version left: only a data folder that held a saved state before the first
/// start asks it, also at the next start, when the first one has saved a state of its own.
#[test]
fn only_a_data_folder_of_an_earlier_version_asks_about_saved_diffs() {
    isolated_home::set();
    for (before, asks) in [
        (None, false),
        (Some("studio-state.json"), true),
        // One an earlier start could not take, and set aside.
        (Some("studio-state.format-3.1764424800000.json"), true),
    ] {
        let home = tempfile::tempdir().unwrap();
        let repo = repo_in(home.path(), "repo");
        let saved = "refs/plotkeeper/turns/s/0/x-start";
        git(&repo, &["update-ref", saved, "HEAD^{tree}"]);
        let log = studio_hook::event_log(home.path());
        std::fs::create_dir_all(&log).unwrap();
        let line = serde_json::json!({
            "session_id": "s", "cwd": "/nowhere", "hook_event_name": "SessionStart",
            "studio_received_ms": studio_understanding::millis(),
        });
        studio_server::append_to(&log, &[line]).unwrap();
        if let Some(name) = before {
            std::fs::write(log.with_file_name(name), "studio-state 3\n{}").unwrap();
        }
        for start in ["the first start", "the next one"] {
            let mut running = Stopped(plotkeeper(home.path()));
            let url = address(&mut running.0);
            let (port, token) = url
                .strip_prefix("http://127.0.0.1:")
                .and_then(|rest| rest.split_once("/?token="))
                .unwrap();
            let args = serde_json::json!({ "project": repo });
            let wait = Some(Duration::from_secs(10));
            let port = port.parse().unwrap();
            let state =
                studio_server::web::call_with(port, token, "saved_diffs", &args, wait).unwrap();
            let expected = serde_json::json!({ "ask": asks, "found": true });
            assert_eq!(state, expected, "{before:?}, {start}");
            // This version's own state, which the next start finds.
            let own = || {
                let state = std::fs::read_to_string(studio_hook::state_file(&log));
                state.is_ok_and(|state| state.len() > 100)
            };
            let until = Instant::now() + Duration::from_secs(10);
            while !own() {
                assert!(Instant::now() < until, "no state saved");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

/// Start-up registration (spec #753, "Projects"): a start in a repository adds it and opens the page on its map; a second start,
/// in a task's worktree of another, adds that one's main checkout through the running server and opens the page on it, not on the
/// one shown last. The repositories are under `/var/tmp`, as the system's temporary folders are never saved.
#[test]
fn a_start_in_a_repository_adds_it_and_opens_the_page_on_its_map() {
    isolated_home::set();
    let home = tempfile::tempdir().unwrap();
    let base = tempfile::tempdir_in("/var/tmp").unwrap();
    let first_repo = repo_in(base.path(), "first");
    let second_repo = repo_in(base.path(), "second");
    git(
        &second_repo,
        &[
            "worktree",
            "add",
            "-q",
            ".claude/worktrees/task",
            "-b",
            "task",
        ],
    );
    let opens_on = |url: &str, repo: &std::path::Path| {
        let (_, project) = url
            .split_once("#project=")
            .unwrap_or_else(|| panic!("{url}"));
        assert_eq!(project, repo.display().to_string(), "{url}");
    };

    let mut first = Stopped(plotkeeper_in(home.path(), &first_repo));
    let url = address(&mut first.0);
    opens_on(&url, &first_repo);
    assert_eq!(saved_projects(&url), [first_repo.display().to_string()]);

    let mut second = plotkeeper_in(home.path(), &second_repo.join(".claude/worktrees/task"));
    let second_url = address(&mut second);
    assert!(wait(&mut second).success());
    assert!(
        second_url.starts_with(url.split('#').next().unwrap()),
        "{second_url}"
    );
    opens_on(&second_url, &second_repo);
    assert_eq!(
        saved_projects(&url),
        [
            first_repo.display().to_string(),
            second_repo.display().to_string()
        ]
    );
}

/// The token is kept in the data folder's `token` file across starts (spec #873), so an installed window's cookie still opens
/// the page after a restart; the file is for its owner only, and deleting it gives a new token at the next start.
#[test]
fn the_token_is_kept_across_starts_until_its_file_is_deleted() {
    use std::os::unix::fs::PermissionsExt;
    isolated_home::set();
    let home = tempfile::tempdir().unwrap();
    let token_of_a_start = || {
        let mut running = Stopped(plotkeeper(home.path()));
        let url = address(&mut running.0);
        let (_, token) = url
            .split_once("/?token=")
            .unwrap_or_else(|| panic!("{url}"));
        token.to_string()
    };
    let file = studio_hook::data_dir(home.path()).join("token");

    let first = token_of_a_start();
    assert_eq!(token_of_a_start(), first, "a restart keeps the token");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), first);
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "{mode:o}");

    std::fs::remove_file(&file).unwrap();
    let renewed = token_of_a_start();
    assert_ne!(renewed, first, "a deleted file gives a new token");
    assert_eq!(renewed.len(), 64, "{renewed}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), renewed);

    // An empty file is no token, which an empty cookie would match.
    std::fs::write(&file, "").unwrap();
    let after_empty = token_of_a_start();
    assert_eq!(after_empty.len(), 64, "{after_empty}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), after_empty);
}

/// `plotkeeper ruled-out` (spec #1134, "The CLI") asks the running plotkeeper: with none it says so; with one it prints the calls it
/// will make, then the notes stored and their count, and a session the server cannot run is its reason. Each failure exits non-zero.
#[test]
fn ruled_out_runs_a_session_through_the_running_plotkeeper() {
    isolated_home::set();
    let home = tempfile::tempdir().unwrap();
    let ruled_out = |session: &str| {
        Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
            .args(["ruled-out", session])
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .output()
            .unwrap()
    };
    let out = ruled_out("5e55a1a0");
    assert!(!out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("plotkeeper is not running"), "{said}");

    // A session of one turn, two minutes ago, in a project with a map, with summaries on.
    let data = studio_hook::data_dir(home.path());
    std::fs::create_dir_all(data.join("events")).unwrap();
    std::fs::write(
        data.join("settings.json"),
        r#"{"summaries": {"writer": "claude"}}"#,
    )
    .unwrap();
    let repo = repo_in(home.path(), "project");
    let map = r#"{"version": 2, "parts": [{"id": "alpha", "name": "Alpha", "caption": "First", "purpose": "The first part.", "holds": [], "tier": "core", "paths": ["alpha/"]}], "actors": [], "links": [], "ignored": ["system-map.json"], "laws": []}"#;
    std::fs::write(repo.join("system-map.json"), map).unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "Map"]);
    let now = studio_workbench::clock::now_ms();
    let start = now - 120_000;
    let iso = |ms: u64| {
        let date = studio_workbench::clock::utc_date(ms);
        let (h, m, s) = (ms / 3_600_000 % 24, ms / 60_000 % 60, ms / 1000 % 60);
        format!("{date}T{h:02}:{m:02}:{s:02}.{:03}Z", ms % 1000)
    };
    let transcript = home.path().join("5e55a1a0.jsonl");
    let reply = "Planned it; shall I go on?";
    let lines = [
        serde_json::json!({"type": "user", "timestamp": iso(start - 12), "message": {"role": "user", "content": "Plan it."}}),
        serde_json::json!({"type": "assistant", "timestamp": iso(start + 1000), "message": {"role": "assistant", "content": [{"type": "text", "text": reply}]}}),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&transcript, text).unwrap();
    let event = |at: u64, fields: serde_json::Value| {
        let mut event = serde_json::json!({
            "session_id": "5e55a1a0", "cwd": repo, "transcript_path": transcript, "prompt_id": "p1", "studio_received_ms": at,
        });
        (event.as_object_mut().unwrap()).extend(fields.as_object().unwrap().clone());
        format!("{event}\n")
    };
    let events = event(
        start,
        serde_json::json!({"hook_event_name": "UserPromptSubmit", "prompt": "Plan it."}),
    ) + &event(
        start + 4000,
        serde_json::json!({"hook_event_name": "Stop", "last_assistant_message": reply, "stop_hook_active": false}),
    );
    let day = studio_workbench::clock::utc_date(now);
    std::fs::write(data.join("events").join(format!("{day}.jsonl")), events).unwrap();

    let mut running = Stopped(plotkeeper(home.path()));
    let url = address(&mut running.0);
    let until = Instant::now() + Duration::from_secs(15);
    while ask(&url, "sessions").as_array().is_none_or(Vec::is_empty) {
        assert!(Instant::now() < until, "the session was not read");
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = ruled_out("5e55");
    assert!(out.status.success(), "{out:?}");
    // The fake writer finds nothing to rule out.
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "1 call to the summaries writer\n0 notes stored\n"
    );
    let out = ruled_out("nope");
    assert!(!out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("no session's id starts with nope"), "{said}");
}

/// A running plotkeeper, stopped by Ctrl+C when the test ends, passed or failed.
struct Stopped(Child);

impl Drop for Stopped {
    fn drop(&mut self) {
        Command::new("kill")
            .args(["-INT", &self.0.id().to_string()])
            .status()
            .ok();
        wait(&mut self.0);
    }
}
