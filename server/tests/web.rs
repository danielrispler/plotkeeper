//! The page's transport (danielrispler/plotkeeper#325, spec #319 "Security and lifecycle"): the token and its cookie, the Host
//! check, a command's answer against the function behind it, an event reaching a subscriber, and one plotkeeper per data folder.

mod isolated_home;
use std::fmt::Write as _;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
use studio_server::web::new_token;
use studio_server::{
    App, Follower,
    lock::{Instance, acquire},
    web::Web,
};
use studio_test_support::{git, repo_in};
use studio_understanding::{
    CallError, CardStore, CardWriter, Effects, FakeWriter, MapParts, Pick, RiskNotes, Round,
    RoundOption, RoundQuestion, RoundStatus, RuledOutNote, RuledOutRequest, SummarySetup, Tag,
    Written,
};

const LOG: &str = include_str!("../../core/tests/fixtures/two-sessions.jsonl");
/// A day after the fixture's last line, the prune's clock: by the real one, the fixture's sessions
/// left the log on 2026-11-28, 30 days after it.
const NOW: u64 = 1_793_261_013_520 + 24 * 60 * 60 * 1000;
const FIRST: &str = "c41d8e27-6a3f-4b90-8e15-2f7a9b0c3d64";
const TOKEN: &str = "t0k3n";
static ASSETS: &[(&str, &[u8])] = &[
    ("index.html", b"<html>page</html>"),
    ("app.js", b"page();"),
    ("manifest.webmanifest", b"{}"),
    ("icons/icon-192.png", b"png"),
];

struct NoEffects;
impl Effects for NoEffects {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}
}

struct Fixture {
    app: Arc<App>,
    web: Web,
    follower: Follower,
    _dir: tempfile::TempDir,
}

fn fixture() -> Fixture {
    fixture_of(|_| LOG.into())
}

/// A fixture over the event log `events` writes, given the fixture's folder.
fn fixture_of(events: impl FnOnce(&std::path::Path) -> String) -> Fixture {
    fixture_with(events, Arc::new(FakeWriter), Arc::new(NoEffects))
}

/// [`fixture_of`] with turn writing's `writer` and `effects`.
fn fixture_with(
    events: impl FnOnce(&std::path::Path) -> String,
    writer: Arc<dyn CardWriter + Send + Sync>,
    effects: Arc<dyn Effects>,
) -> Fixture {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("events");
    std::fs::create_dir_all(&log).unwrap();
    let day = studio_workbench::clock::utc_date(NOW);
    std::fs::write(log.join(format!("{day}.jsonl")), events(dir.path())).unwrap();
    let cards = Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap()));
    let app = App::open_with(&log, cards, notes, writer, effects).unwrap();
    let app = Arc::new(app);
    let mut follower = Follower::start_at(&app, &log, NOW);
    follower.pass();
    let web = Web::start(app.clone(), ASSETS, TOKEN.into(), 47900).unwrap();
    app.events.set(web.sink());
    Fixture {
        app,
        web,
        follower,
        _dir: dir,
    }
}

struct Reply {
    status: u16,
    head: String,
    body: String,
}

/// One request, read to the end of the connection. `host` is the Host header, `extra` more header lines.
fn request(port: u16, method: &str, path: &str, host: &str, extra: &[&str], body: &str) -> Reply {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut text = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
    for line in extra {
        // Writing to a `String` cannot fail.
        write!(text, "{line}\r\n").ok();
    }
    write!(text, "Content-Length: {}\r\n\r\n{body}", body.len()).ok();
    stream.write_all(text.as_bytes()).unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    Reply {
        status,
        head: head.into(),
        body: body.into(),
    }
}

/// The page's cookie for the server on `port`: it is named by port, so another plotkeeper on another port can't overwrite it.
fn cookie(port: u16) -> String {
    format!("Cookie: plotkeeper-{port}={TOKEN}")
}

fn get(f: &Fixture, path: &str, extra: &[&str]) -> Reply {
    let port = f.web.port();
    request(port, "GET", path, &format!("127.0.0.1:{port}"), extra, "")
}

fn post(f: &Fixture, command: &str, body: &str) -> Reply {
    let port = f.web.port();
    let cookie = cookie(port);
    request(
        port,
        "POST",
        &format!("/api/{command}"),
        &format!("127.0.0.1:{port}"),
        &[&cookie],
        body,
    )
}

#[test]
fn a_burst_of_page_requests_finishes_while_the_connections_stay_open() {
    let f = fixture();
    let port = f.web.port();
    let request = format!(
        "GET /app.js HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{}\r\n\r\n",
        cookie(port)
    );
    // Open the connections together, as Chrome does when loading the page's modules.
    // Closing even one early can free a worker and hide a stranded request.
    const CLIENTS: usize = 12;
    let start = std::sync::Barrier::new(CLIENTS);
    let mut streams = std::thread::scope(|scope| {
        let clients: Vec<_> = (0..CLIENTS)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                    stream.write_all(request.as_bytes()).unwrap();
                    BufReader::new(stream)
                })
            })
            .collect();
        clients
            .into_iter()
            .map(|client| client.join().unwrap())
            .collect::<Vec<_>>()
    });
    for stream in &mut streams {
        stream
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut status = String::new();
        let result = stream.read_line(&mut status);
        assert!(
            status.starts_with("HTTP/1.1 200 "),
            "module response: {status:?} ({result:?})"
        );
    }
}

/// Every path needs the cookie but the web app manifest and its icons, which Chrome fetches without credentials.
#[test]
fn a_request_without_the_cookie_is_refused() {
    let f = fixture();
    let port = f.web.port();
    for (path, status, kind) in [
        ("/", 403, None),
        ("/index.html", 403, None),
        ("/app.js", 403, None),
        ("/events", 403, None),
        ("/icons", 403, None),
        (
            "/manifest.webmanifest",
            200,
            Some("application/manifest+json"),
        ),
        ("/icons/icon-192.png", 200, Some("image/png")),
        ("/icons/missing.png", 404, None),
        ("/icons/../index.html", 404, None),
    ] {
        let reply = get(&f, path, &[]);
        assert_eq!(reply.status, status, "{path}");
        if let Some(kind) = kind {
            assert!(
                reply.head.contains(&format!("Content-Type: {kind}")),
                "{path}: {}",
                reply.head
            );
        }
    }
    assert_eq!(post_without_cookie(&f).status, 403);
    for cookie in [
        format!("Cookie: plotkeeper-{port}=wrong"),
        // A cookie for another port's plotkeeper, and the name from before the cookie was named by port.
        format!("Cookie: plotkeeper-{}={TOKEN}", port + 1),
        format!("Cookie: plotkeeper={TOKEN}"),
    ] {
        assert_eq!(get(&f, "/", &[&cookie]).status, 403, "{cookie}");
    }
}

fn post_without_cookie(f: &Fixture) -> Reply {
    let port = f.web.port();
    request(
        port,
        "POST",
        "/api/sessions",
        &format!("127.0.0.1:{port}"),
        &[],
        "{}",
    )
}

#[test]
fn the_token_in_the_url_gives_the_cookie_and_leaves_the_url() {
    let f = fixture();
    assert_eq!(get(&f, "/?token=wrong", &[]).status, 403);
    let reply = get(&f, &format!("/?token={TOKEN}"), &[]);
    assert_eq!(reply.status, 302);
    // It outlives the browser's session for 400 days, Chrome's cap, so an installed window opens after a restart.
    let port = f.web.port();
    let set = reply
        .head
        .lines()
        .find_map(|l| l.strip_prefix("Set-Cookie: "))
        .unwrap_or_else(|| panic!("no cookie: {}", reply.head));
    assert_eq!(
        set,
        format!("plotkeeper-{port}={TOKEN}; HttpOnly; SameSite=Strict; Path=/; Max-Age=34560000")
    );
    let location = reply
        .head
        .lines()
        .find(|l| l.to_lowercase().starts_with("location:"))
        .unwrap();
    assert!(!location.contains("token"), "{location}");
    let page = get(&f, "/", &[&cookie(f.web.port())]);
    assert_eq!(page.status, 200);
    assert_eq!(page.body, "<html>page</html>");
}

#[test]
fn invalid_request_heads_are_refused_before_routing() {
    let f = fixture();
    let port = f.web.port();
    let host = format!("127.0.0.1:{port}");
    let cookie = cookie(port);
    let auth = &[cookie.as_str()][..];
    let link = format!("http://{host}/?token={TOKEN}");
    let same_host = format!("Host: {host}");
    for (method, target, headers, expected) in [
        ("GET", "http://evil.example/app.js", auth, 400),
        ("GET", "http://evil.example/events", auth, 400),
        ("GET", link.as_str(), &[], 400),
        ("POST", "http://evil.example/api/sessions", auth, 400),
        ("GET", "/", &[&cookie, "hOsT: evil.example"], 400),
        ("GET", "/", &[&cookie, &same_host], 400),
        ("POST", "/api/sessions", &[&cookie, "Expect: other"], 417),
        (
            "GET",
            "/",
            &[&cookie, "Expect: 100-continue", "Expect: other"],
            417,
        ),
        ("GET", "/", &[&cookie, "Expect: 100-CoNtInUe"], 200),
    ] {
        let reply = request(port, method, target, &host, headers, "");
        assert_eq!(reply.status, expected, "{method} {target} {headers:?}");
    }
}

#[test]
fn a_host_other_than_the_servers_own_is_refused() {
    let f = fixture();
    let port = f.web.port();
    let cookie = cookie(port);
    for host in [
        "evil.test",
        "127.0.0.1:1",
        "localhost",
        &format!("evil.test:{port}"),
    ] {
        assert_eq!(
            request(port, "GET", "/", host, &[&cookie], "").status,
            403,
            "{host}"
        );
    }
    assert_eq!(
        request(
            port,
            "GET",
            "/",
            &format!("localhost:{port}"),
            &[&cookie],
            ""
        )
        .status,
        200
    );
}

#[test]
fn a_post_from_another_origin_is_refused() {
    let f = fixture();
    let port = f.web.port();
    let cookie = cookie(port);
    let reply = request(
        port,
        "POST",
        "/api/sessions",
        &format!("127.0.0.1:{port}"),
        &[&cookie, "Origin: http://evil.test"],
        "{}",
    );
    assert_eq!(reply.status, 403);
}

#[test]
fn a_command_answers_as_the_function_behind_it_does() {
    let f = fixture();
    let sessions = post(&f, "sessions", "{}");
    assert_eq!(sessions.status, 200);
    let expected = studio_server::sessions(&f.app);
    assert!(!expected.as_array().unwrap().is_empty());
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&sessions.body).unwrap(),
        expected
    );

    // Arguments arrive as the page names them, in camel case.
    let selected = post(&f, "select", &format!(r#"{{"id":"{FIRST}"}}"#));
    assert_eq!(selected.status, 200);
    let expected = studio_server::selected(&f.app);
    assert_eq!(expected["session"]["id"], FIRST);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&selected.body).unwrap(),
        expected
    );
    let summary = post(&f, "agent_summary", r#"{"agentId":"nobody"}"#);
    assert_eq!((summary.status, summary.body.trim()), (200, "null"));

    assert_eq!(post(&f, "no_such_command", "{}").status, 404);
    assert_eq!(post(&f, "terminal_send", "{}").status, 404);
}

#[test]
fn no_workbench_command_is_served() {
    let f = fixture();
    // The terminals, the project registry and the settings page left the page (#326): each answers as an unknown command. The
    // saved project list's `projects` (#381) is another command, which reads the list and adds nothing.
    for command in [
        "select_terminal",
        "closed",
        "split_shown",
        "sounds",
        "clearing",
        "write_setting",
        "terminal_send",
        "branches",
        "skills",
        "usage",
    ] {
        assert_eq!(post(&f, command, "{}").status, 404, "{command}");
    }
}

#[test]
fn a_failed_command_answers_500_with_its_reason() {
    let f = fixture();
    // A folder that is no repository: the command fails reading it and writes nothing, in the real home or elsewhere.
    let project = f._dir.path().join("none");
    let body = serde_json::json!({"project": project, "commit": "abc"}).to_string();
    let reply = post(&f, "map_at", &body);
    assert_eq!(reply.status, 500);
    assert!(
        serde_json::from_str::<String>(&reply.body).is_ok(),
        "{}",
        reply.body
    );
}

#[test]
fn an_event_reaches_a_subscriber_and_the_page_reports_its_focus() {
    let f = fixture();
    let port = f.web.port();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "GET /events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{}\r\n\r\n",
        cookie(port)
    )
    .unwrap();
    let mut lines = BufReader::new(stream).lines();
    let status = lines.next().unwrap().unwrap();
    assert!(status.contains("200"), "{status}");
    // The headers end at the blank line; the stream is open once the first comment arrives.
    loop {
        if lines.next().unwrap().unwrap().starts_with(':') {
            break;
        }
    }
    assert!(!f.app.events.focused());
    assert_eq!(post(&f, "page_focus", r#"{"focused":true}"#).status, 200);
    assert!(f.app.events.focused());
    f.app.events.emit("ping", serde_json::json!({"n": 1}));
    let mut seen = vec![];
    for line in lines.by_ref().take(6) {
        let line = line.unwrap();
        seen.push(line.clone());
        if line.starts_with("data:") {
            break;
        }
    }
    assert!(seen.contains(&"event: ping".to_string()), "{seen:?}");
    assert!(seen.contains(&r#"data: {"n":1}"#.to_string()), "{seen:?}");
}

#[test]
fn a_taken_port_gives_the_next_free_one() {
    let f = fixture();
    let second = Web::start(f.app.clone(), ASSETS, new_token(), f.web.port()).unwrap();
    assert!(second.port() > f.web.port());
    assert_eq!(new_token().len(), 64);
    assert_ne!(new_token(), new_token());
}

#[test]
fn a_second_plotkeeper_for_the_same_folder_finds_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let Instance::First(held) = acquire(dir.path()).unwrap() else {
        panic!("the first is first")
    };
    held.publish(47911, "abc").unwrap();
    let Instance::Second(running) = acquire(dir.path()).unwrap() else {
        panic!("the second is second")
    };
    assert_eq!((running.port, running.token.as_str()), (47911, "abc"));
    drop(held);
    assert!(
        matches!(acquire(dir.path()).unwrap(), Instance::First(_)),
        "a stopped one frees the folder"
    );
}

#[test]
fn another_command_answers_while_a_subagents_log_is_read() {
    // A session with a subagent, whose log is beside the session's transcript in the fixture's folder.
    let (session, agent) = ("s1", "a7e2c4f6b8d0a1c3e");
    let f = fixture_of(|dir| {
        let transcript = dir.join("s1.jsonl");
        let logs = dir.join(session).join("subagents");
        std::fs::create_dir_all(&logs).unwrap();
        let line = serde_json::json!({
            "type": "user", "agentId": agent, "sessionId": session, "isSidechain": true, "timestamp": iso(0),
            "message": {"role": "user", "content": "Find the probe."},
        });
        std::fs::write(
            logs.join(format!("agent-{agent}.jsonl")),
            format!("{line}\n"),
        )
        .unwrap();
        let own = serde_json::json!({
            "session_id": session, "hook_event_name": "UserPromptSubmit", "cwd": "/w", "prompt": "Go.",
            "transcript_path": transcript, "studio_received_ms": 1793261000100u64,
        });
        let step = serde_json::json!({
            "session_id": session, "hook_event_name": "PreToolUse", "cwd": "/w", "agent_id": agent,
            "tool_name": "Bash", "tool_use_id": "t0", "tool_input": {"command": "ls"},
            "transcript_path": transcript, "studio_received_ms": 1793261000200u64,
        });
        format!("{own}\n{step}\n")
    });

    // The read waits, timing-free, until the other command has answered: were the studio's lock held over the read,
    // that command would never answer.
    let (reading, started) = mpsc::channel();
    let (answered, released) = mpsc::channel::<()>();
    let app = f.app.clone();
    let reader = std::thread::spawn(move || {
        studio_server::subagent_log_through(&app, session.into(), agent.into(), 0, |file| {
            reading.send(()).unwrap();
            // A closed channel or a timeout both mean carry on.
            released.recv().ok();
            file.read()
        })
    });
    started.recv().unwrap();
    let sessions = post(&f, "sessions", "{}");
    assert_eq!(sessions.status, 200);
    assert!(sessions.body.contains(session), "{}", sessions.body);
    answered.send(()).unwrap();

    let log = reader.join().unwrap().expect("a log");
    assert_eq!(
        log.entries,
        [studio_core::LogEntry::Prompt {
            text: "Find the probe.".into()
        }]
    );
}

/// Opens the event stream and reads up to its first comment.
fn open_stream(port: u16) -> TcpStream {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "GET /events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{}\r\n\r\n",
        cookie(port)
    )
    .unwrap();
    let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
    while !lines.next().unwrap().unwrap().starts_with(':') {}
    stream
}

#[test]
fn the_header_timeout_closes_an_unfinished_request_but_keeps_the_event_stream_open() {
    let f = fixture();
    let port = f.web.port();
    let events = open_stream(port);
    let start = std::time::Instant::now();
    let mut partial = TcpStream::connect(("127.0.0.1", port)).unwrap();
    partial
        .set_read_timeout(Some(Duration::from_secs(35)))
        .unwrap();
    write!(partial, "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n").unwrap();
    let read = partial.read(&mut [0]);
    assert!(
        matches!(read, Ok(0))
            || matches!(&read, Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset),
        "expected the server to close the unfinished request, got {read:?}"
    );
    assert!(
        start.elapsed() >= Duration::from_secs(30),
        "closed too early"
    );

    // A fresh event proves that the stream still works after the header deadline.
    f.app.events.emit("after-timeout", serde_json::Value::Null);
    assert!(
        BufReader::new(events)
            .lines()
            .any(|line| line.unwrap() == "event: after-timeout")
    );
}

#[test]
fn stop_closes_the_page_and_stream_and_frees_the_port_while_a_command_waits() {
    struct SlowWriter {
        started: mpsc::Sender<()>,
        release: Mutex<mpsc::Receiver<()>>,
    }
    impl CardWriter for SlowWriter {
        fn ask(&self, _: &str, _: &[String], _: &str) -> Result<Written, CallError> {
            self.started.send(()).unwrap();
            self.release.lock().unwrap().recv().ok();
            Ok(r#"{"answer":"done"}"#.into())
        }
    }
    let (started, waiting) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let writer = SlowWriter {
        started,
        release: Mutex::new(resume),
    };
    let f = fixture_with(|_| LOG.into(), Arc::new(writer), Arc::new(NoEffects));
    // Outside the other fixtures' port range, so they cannot take the port between stop and start.
    f.web.stop();
    let web = Web::start(f.app.clone(), ASSETS, TOKEN.into(), 48200).unwrap();
    let port = web.port();
    let sink = web.sink();
    let mut connections = vec![open_stream(port)];
    for _ in 0..2 {
        let mut idle = TcpStream::connect(("127.0.0.1", port)).unwrap();
        idle.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(
            idle,
            "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{}\r\n\r\n",
            cookie(port)
        )
        .unwrap();
        let mut status = String::new();
        BufReader::new(&idle).read_line(&mut status).unwrap();
        assert!(status.starts_with("HTTP/1.1 200 "));
        connections.push(idle);
    }
    let call = |name: &str, args| {
        studio_server::web::call_with(port, TOKEN, name, &args, Some(Duration::from_secs(5)))
    };
    call("page_focus", serde_json::json!({"focused":true})).unwrap();
    assert!(sink.focused());
    std::thread::scope(|scope| {
        let command = scope.spawn(|| {
            call(
                "ask",
                serde_json::json!({"session":FIRST,"item":"a","question":"why?"}),
            )
        });
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        let (done, stopped) = mpsc::channel();
        scope.spawn(move || {
            web.stop();
            done.send(()).ok();
        });
        let result = stopped.recv_timeout(Duration::from_secs(2));
        drop(release);
        assert!(result.is_ok(), "stop waited for the writer");
        let next = Web::start(f.app.clone(), ASSETS, TOKEN.into(), port).unwrap();
        assert_eq!(next.port(), port);
        next.stop();
        assert!(!sink.focused(), "stop did not clear page focus");
        assert!(command.join().unwrap().is_err(), "command still served");
        for mut stream in connections {
            stream
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            match stream.read_to_end(&mut Vec::new()) {
                Ok(_) => {}
                Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::ConnectionReset),
            }
        }
    });
}

#[test]
fn the_focus_a_closed_tab_reported_is_not_kept_while_another_tab_listens() {
    let f = fixture();
    let port = f.web.port();
    let (closing, _other) = (open_stream(port), open_stream(port));
    assert_eq!(post(&f, "page_focus", r#"{"focused":true}"#).status, 200);
    assert!(f.app.events.focused());

    drop(closing);
    // The server finds the closed tab when it writes to it.
    let mut waited = 0;
    while f.app.events.focused() && waited < 100 {
        f.app.events.emit("ping", serde_json::json!({}));
        std::thread::sleep(Duration::from_millis(50));
        waited += 1;
    }

    assert!(!f.app.events.focused());
}

#[test]
fn the_token_in_the_url_leaves_it_even_when_the_cookie_is_already_set() {
    let f = fixture();
    let reply = get(&f, &format!("/?token={TOKEN}"), &[&cookie(f.web.port())]);
    assert_eq!(reply.status, 302);
    let location = reply
        .head
        .lines()
        .find(|l| l.to_lowercase().starts_with("location:"))
        .unwrap();
    assert!(!location.contains("token"), "{location}");
}

#[test]
fn the_tests_run_in_an_empty_home_not_daniels() {
    let _f = fixture();
    let home = std::env::home_dir().unwrap();
    assert!(
        std::fs::read_dir(&home).unwrap().next().is_none(),
        "{home:?}"
    );
    assert!(!studio_hook::data_dir(&home).exists(), "{home:?}");
}

#[test]
fn the_page_is_served_with_a_policy_that_lets_no_frame_load_a_url() {
    // A micro-world's frame is a `srcdoc` page, which the policy allows; a frame that navigates itself to a network URL,
    // carrying what it read in the address, is refused (checked by hand in headless Chrome, 2026-11-24).
    let f = fixture();
    let cookie = cookie(f.web.port());
    let page = get(&f, "/", &[&cookie]);
    assert_eq!(page.status, 200);
    let policy = page
        .head
        .lines()
        .find_map(|line| line.strip_prefix("Content-Security-Policy: "))
        .unwrap_or_else(|| panic!("no policy: {}", page.head));
    assert_eq!(policy, "frame-src 'none'");
}

/// The events the stream carries up to a `ping` the test sends after what it checks, as `(name, data)`.
fn events_to_ping(f: &Fixture, stream: TcpStream) -> Vec<(String, serde_json::Value)> {
    f.app.events.emit("ping", serde_json::json!(null));
    // The body's chunks joined, as a browser does: an event can be in several, each after a line with its length in hex.
    let mut stream = BufReader::new(stream);
    let mut body = String::new();
    while !body.ends_with("event: ping\ndata: null\n\n") {
        let mut length = String::new();
        assert_ne!(
            stream.read_line(&mut length).unwrap(),
            0,
            "the stream closed"
        );
        if !length.trim().is_empty() {
            let length = usize::from_str_radix(length.trim(), 16).unwrap();
            let mut chunk = vec![0; length];
            stream.read_exact(&mut chunk).unwrap();
            body += std::str::from_utf8(&chunk).unwrap();
        }
    }
    let mut events = vec![];
    let mut name = String::new();
    for line in body.lines() {
        if let Some(event) = line.strip_prefix("event: ") {
            name = event.to_string();
        } else if let Some(data) = line.strip_prefix("data: ") {
            if name == "ping" {
                break;
            }
            events.push((name.clone(), serde_json::from_str(data).unwrap()));
        }
    }
    events
}

/// A page slower than the updates (#1718): every list is still sent, whole and in order, the last as a page that opens reads it.
#[test]
fn a_page_that_reads_late_gets_every_change_to_the_list_in_order() {
    let mut f = fixture();
    let stream = open_stream(f.web.port());
    // More than the connection holds, so the lists wait in the server until this page reads.
    f.app.events.emit("fill", "x".repeat(16_000_000).into());
    // Today's file, as a hook writes: the loop goes on to it once a session of the fixture's ends.
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let day = format!("events/{}.jsonl", studio_workbench::clock::utc_date(now));
    let mut file = (std::fs::OpenOptions::new().create(true).append(true))
        .open(f._dir.path().join(day))
        .unwrap();
    let added = ["n1", "n2", "n3"];
    for id in added {
        // A line break and a comma in a row stay inside its text.
        let line = serde_json::json!({
            "session_id": id, "cwd": "/nowhere", "hook_event_name": "UserPromptSubmit", "prompt_id": "p",
            "prompt": "One,\ntwo], [three", "studio_received_ms": now,
        });
        writeln!(file, "{line}").unwrap();
        f.follower.pass();
    }

    let read: serde_json::Value = serde_json::from_str(&post(&f, "sessions", "{}").body).unwrap();
    let lists: Vec<_> = (events_to_ping(&f, stream).into_iter())
        .filter(|(name, _)| name == "sessions")
        .map(|(_, list)| list)
        .collect();
    let has_added = |list: &serde_json::Value| -> Vec<bool> {
        let rows = list.as_array().unwrap();
        (added
            .iter()
            .map(|id| rows.iter().any(|row| row["id"] == *id)))
        .collect()
    };
    let mut seen: Vec<_> = lists.iter().map(has_added).collect();
    seen.dedup();
    assert_eq!(
        seen,
        [
            [true, false, false],
            [true, true, false],
            [true, true, true]
        ]
    );
    assert_eq!(lists.last(), Some(&read));
}

#[test]
fn a_hand_edit_of_settings_json_reaches_the_page_and_its_next_save_succeeds() {
    let mut f = fixture();
    let stream = open_stream(f.web.port());
    let [settings, _] = studio_server::settings::paths().unwrap();
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let by_hand = "{\n  // mine\n  \"explanations\": false\n}\n";
    std::fs::write(&settings, by_hand).unwrap();

    f.follower.pass();

    let sent: Vec<_> = events_to_ping(&f, stream)
        .into_iter()
        .filter(|(name, _)| name == "settings-files")
        .map(|(_, data)| data)
        .collect();
    assert_eq!(
        sent,
        [serde_json::json!({ "settings": by_hand, "keymap": null })]
    );
    // The page saves with the text the event gave it.
    let body = serde_json::json!({ "expected": sent[0]["settings"], "on": true }).to_string();
    let saved = post(&f, "set_explanations", &body);
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(
        std::fs::read_to_string(&settings).unwrap(),
        "{\n  // mine\n  \"explanations\": true\n}\n"
    );
}

#[test]
fn only_an_error_of_the_servers_own_reaches_the_page_as_server_error() {
    /// plotkeeper's logger, keeping what it writes to stderr.
    struct Kept(Mutex<Vec<String>>);
    impl log::Log for Kept {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            studio_server::LOGGER.enabled(metadata)
        }
        fn log(&self, record: &log::Record) {
            if self.enabled(record.metadata()) {
                let line = format!("[{}] {}", record.level(), record.args());
                self.0.lock().unwrap().push(line);
            }
            studio_server::LOGGER.log(record);
        }
        fn flush(&self) {}
    }
    static KEPT: Kept = Kept(Mutex::new(Vec::new()));
    struct LimitedWriter;
    impl CardWriter for LimitedWriter {
        fn ask(&self, _: &str, _: &[String], _: &str) -> Result<Written, CallError> {
            Err("usage limit reached".into())
        }
    }
    let f = fixture_with(|_| LOG.into(), Arc::new(LimitedWriter), Arc::new(NoEffects));
    log::set_logger(&KEPT).unwrap();
    log::set_max_level(log::LevelFilter::Trace);
    studio_server::LOGGER.send_errors_to(f.web.sink());
    let stream = open_stream(f.web.port());

    studio_server::unsaved(Err(std::io::Error::other("disk full")));
    // A file in place of the data folder forces both writes to fail on every OS.
    let file = tempfile::NamedTempFile::new().unwrap();
    let log = file.path().join("events");
    studio_server::save_state(&log, b"state");
    studio_server::save_roots(&log, &Default::default());
    log::error!("background run r1: a module told of its end panicked");
    log::warn!("prune the event log: busy");
    log::error!(target: "ureq::unit", "x-api-key: secret");
    // The page shows its own errors itself, so they are not sent back to it.
    let own = r#"{"level":"error","line":"delete_session: gone"}"#;
    assert_eq!(post(&f, "log", own).status, 200);
    // A failed question's reason is its own box's to show, so it is only a warning on stderr.
    let anchor = serde_json::json!({ "kind": "headline", "turn": 0 });
    for (command, about) in [
        ("ask", serde_json::json!({ "item": "a" })),
        (
            "ask_anchor",
            serde_json::json!({ "anchor": anchor, "what": "this turn" }),
        ),
    ] {
        let mut body = about;
        body["session"] = FIRST.into();
        body["question"] = "why?".into();
        let reply = post(&f, command, &body.to_string());
        assert_eq!(
            (reply.status, reply.body.as_str()),
            (500, r#""usage limit reached""#),
            "{command}"
        );
    }
    let mut kept = KEPT.0.lock().unwrap().clone();
    kept.retain(|line| line.contains("no answer"));
    let warned = format!("[WARN] no answer on {FIRST}: usage limit reached");
    assert_eq!(kept, [warned.clone(), warned]);

    let sent: Vec<_> = events_to_ping(&f, stream)
        .into_iter()
        .filter(|(name, _)| name == "server-error")
        .map(|(_, data)| data)
        .collect();
    let expected = [
        ("save the card store: disk full", true),
        ("keep the replayed state: ", true),
        ("keep the worktree roots: ", true),
        (
            "background run r1: a module told of its end panicked",
            false,
        ),
    ];
    assert_eq!(sent.len(), expected.len(), "{sent:?}");
    for (event, (prefix, save)) in sent.iter().zip(expected) {
        assert_eq!(event["save"], save, "{event}");
        assert!(
            event["message"].as_str().unwrap().starts_with(prefix),
            "{event}"
        );
    }
}

/// Start-up registration (spec #753, "Projects"): the folder plotkeeper starts in adds its git root's project, in process for a first
/// start and through the API for a second. The folders are under `/var/tmp`: the system's temporary folders are never saved, and a
/// folder under the build's own (`CARGO_TARGET_TMPDIR`) is, in a task's worktree, that worktree's main checkout's.
#[cfg_attr(
    windows,
    ignore = "its folders are under `/var/tmp`, which Windows lacks"
)]
#[test]
fn a_start_folder_adds_its_repositorys_project() {
    let base = tempfile::tempdir_in("/var/tmp").unwrap();
    let base_path = base.path().canonicalize().unwrap();
    let main = repo_in(&base_path, "main").display().to_string();
    git(
        std::path::Path::new(&main),
        &[
            "worktree",
            "add",
            "-q",
            ".claude/worktrees/task",
            "-b",
            "task",
        ],
    );
    git(
        std::path::Path::new(&main),
        &["worktree", "add", "-q", "../elsewhere", "-b", "elsewhere"],
    );
    std::fs::create_dir_all(format!("{main}/src/deep")).unwrap();
    let elsewhere = format!("{}/elsewhere", base_path.display());
    let not_git = base_path.join("plain");
    std::fs::create_dir(&not_git).unwrap();
    let rows: [(&str, String, Option<&str>); 5] = [
        ("a git root", main.clone(), Some(&main)),
        (
            "a folder inside it",
            format!("{main}/src/deep"),
            Some(&main),
        ),
        (
            "a task's worktree is its main checkout's",
            format!("{main}/.claude/worktrees/task"),
            Some(&main),
        ),
        (
            "any other worktree is its own",
            elsewhere.clone(),
            Some(&elsewhere),
        ),
        (
            "a folder with no git root adds nothing",
            not_git.display().to_string(),
            None,
        ),
    ];
    let f = fixture();
    let saved = |f: &Fixture| -> Vec<String> {
        let reply = post(f, "projects", "{}");
        let list: Vec<serde_json::Value> = serde_json::from_str(&reply.body).unwrap();
        list.iter()
            .map(|p| p["path"].as_str().unwrap().to_string())
            .collect()
    };
    for (case, folder, expected) in rows {
        let added = Vec::from_iter(expected.map(String::from));
        // In process, as a first start does.
        let data = tempfile::tempdir().unwrap();
        let projects = studio_server::projects::Projects::at(data.path().join("projects.json"));
        assert_eq!(
            projects.register(&folder).unwrap().as_deref(),
            expected,
            "{case}"
        );
        let listed: Vec<String> = projects.list().into_iter().map(|p| p.path).collect();
        assert_eq!(listed, added, "{case}");

        // Through the API, as a second start sends its folder to the running server.
        let body = serde_json::json!({ "folder": folder }).to_string();
        let before = saved(&f);
        let reply = post(&f, "register_folder", &body);
        assert_eq!(reply.status, 200, "{case}: {}", reply.body);
        let reply: Option<String> = serde_json::from_str(&reply.body).unwrap();
        assert_eq!(reply.as_deref(), expected, "{case}");
        let now = saved(&f);
        match expected {
            Some(project) => assert!(now.iter().any(|p| p == project), "{case}: {now:?}"),
            None => assert_eq!(now, before, "{case}"),
        }
    }

    // A removed project comes back when plotkeeper starts in it again.
    let data = tempfile::tempdir().unwrap();
    let projects = studio_server::projects::Projects::at(data.path().join("projects.json"));
    projects.register(&main).unwrap();
    assert_eq!(projects.remove(&main, 1).unwrap(), []);
    assert_eq!(
        projects.register(&main).unwrap().as_deref(),
        Some(main.as_str())
    );
    assert_eq!(projects.list().len(), 1);

    // Only a caller holding the server's token adds a folder.
    let other = repo_in(&base_path, "other").display().to_string();
    let body = serde_json::json!({ "folder": other }).to_string();
    let port = f.web.port();
    let refused = request(
        port,
        "POST",
        "/api/register_folder",
        &format!("127.0.0.1:{port}"),
        &[&format!("Cookie: plotkeeper-{port}=wrong")],
        &body,
    );
    assert_eq!(refused.status, 403);
    assert!(!saved(&f).contains(&other));
    assert_eq!(post(&f, "register_folder", &body).status, 200);
    assert!(saved(&f).contains(&other));
}

/// Rounds (spec #967, "Rounds and replies"; ticket #976): `rounds` lists a session's, `round_reply` gives the reply the
/// form's answers make, `round_copied` keeps it as the one the page copied, for an open round only, and `round_follow_up`
/// gives the prompt that asks for a recommendation (#1054).
#[test]
fn the_round_commands_list_a_sessions_rounds_and_make_and_keep_the_forms_reply() {
    let f = fixture();
    let question = |label: Option<&str>, options: &[&str]| RoundQuestion {
        label: label.map(Into::into),
        question: "Now or later?".into(),
        recommendation: Some("Later, with a reopen condition.".into()),
        recommended: None,
        options: (options.iter())
            .map(|name| RoundOption {
                name: (*name).into(),
                hint: String::new(),
                quote: String::new(),
                ..RoundOption::default()
            })
            .collect(),
        terminal: false,
        dropped: 0,
        ..RoundQuestion::default()
    };
    let round = |turn: &str, status| Round {
        session_id: FIRST.into(),
        turn: turn.into(),
        status,
        questions: vec![
            question(Some("Q10"), &["Now", "Later"]),
            question(None, &[]),
        ],
        accept_all: true,
        answer: None,
        copied: None,
        copied_form: None,
        added_at: 1,
        joined: false,
    };
    let (open, closed) = (format!("{FIRST}@2"), format!("{FIRST}@1"));
    let mut cards = f.app.cards();
    cards
        .put_round(round(&closed, RoundStatus::Closed))
        .unwrap();
    cards.put_round(round(&open, RoundStatus::Open)).unwrap();
    drop(cards);
    let body = |turn: &str| {
        serde_json::json!({"session": FIRST, "turn": turn, "note": "Go.",
            "picks": [{"kind": "option", "option": 0}, {"kind": "recommended"}]})
        .to_string()
    };
    let reply = "\"Q10: Now\\n2. Later, with a reopen condition.\\nNotes: Go.\"";

    let listed = post(&f, "rounds", &format!(r#"{{"session":"{FIRST}"}}"#));
    assert_eq!(listed.status, 200);
    let expected = serde_json::to_value(studio_server::rounds(&f.app, FIRST)).unwrap();
    assert_eq!(expected.as_array().map(Vec::len), Some(2));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&listed.body).unwrap(),
        expected
    );

    let made = post(&f, "round_reply", &body(&open));
    assert_eq!((made.status, made.body.trim()), (200, reply));
    assert_eq!(f.app.cards().rounds(FIRST)[1].copied, None);

    let copied = post(&f, "round_copied", &body(&open));
    assert_eq!((copied.status, copied.body.trim()), (200, reply));
    let kept = f.app.cards().rounds(FIRST)[1].clone();
    assert_eq!(
        kept.copied.as_deref(),
        Some(&serde_json::from_str::<String>(reply).unwrap()[..])
    );
    let picks = kept.copied_form.clone().unwrap().picks;
    assert_eq!(picks, [Pick::Option { option: 0 }, Pick::Recommended]);

    // Ticket #1054: the prompt that asks for a recommendation names its question, and changes nothing the round keeps.
    let ask = |turn: &str, question: usize| {
        let body = serde_json::json!({"session": FIRST, "turn": turn, "question": question});
        let asked = post(&f, "round_follow_up", &body.to_string());
        (asked.status, asked.body.trim().to_owned())
    };
    assert_eq!(
        ask(&open, 0),
        (200, "\"What do you recommend for Q10?\"".into())
    );
    assert_eq!(
        ask(&open, 1),
        (200, "\"What do you recommend for question 2?\"".into())
    );
    assert_eq!(ask(&open, 2), (500, "\"No such question\"".into()));
    assert_eq!(ask("none", 0), (500, "\"No such round\"".into()));
    assert_eq!(f.app.cards().rounds(FIRST)[1], kept);

    let refused = post(&f, "round_copied", &body(&closed));
    assert_eq!(
        (refused.status, refused.body.trim()),
        (500, "\"This round is no longer open\"")
    );
    let unknown = post(&f, "round_reply", &body(&format!("{FIRST}@3")));
    assert_eq!(
        (unknown.status, unknown.body.trim()),
        (500, "\"No such round\"")
    );
}

/// Spec #1134, "API": a part's ruled-out notes are its project's only, newest first, live and dismissed; one Dismiss hides a note on
/// every part it is on, Restore brings it back, and both are kept in `ruled-out.json` across a restart.
#[test]
fn a_parts_ruled_out_notes_are_read_dismissed_and_restored() {
    let f = fixture();
    let note = |id: &str, at: u64, parts: &[&str]| RuledOutNote {
        id: id.into(),
        session: FIRST.into(),
        turn: "t".into(),
        at,
        tag: Tag::Agent,
        text: format!("Ruled out {id}: no."),
        quote: format!("not {id}"),
        source: "agent".into(),
        you: None,
        agent_quote: Some(format!("not {id}")),
        parts: parts.iter().map(|p| (*p).into()).collect(),
        was: None,
        dismissed_at: None,
    };
    let mut cards = f.app.cards();
    cards
        .update_ruled_out(FIRST, "/repo/a", |e| {
            e.notes = vec![
                note("old", 1, &["core"]),
                note("both", 3, &["core", "server"]),
                note("elsewhere", 2, &["server"]),
            ];
        })
        .unwrap();
    // Another project's session with a part of the same id.
    cards
        .update_ruled_out("other", "/repo/b", |e| {
            e.notes = vec![note("other", 4, &["core"])];
        })
        .unwrap();
    drop(cards);
    let read = |part: &str| {
        let body = serde_json::json!({"project": "/repo/a", "part": part}).to_string();
        let reply = post(&f, "ruled_out", &body);
        assert_eq!(reply.status, 200, "{}", reply.body);
        let notes: Vec<RuledOutNote> = serde_json::from_str(&reply.body).unwrap();
        (notes.into_iter())
            .map(|n| (n.id, n.dismissed_at.is_some()))
            .collect::<Vec<_>>()
    };
    let id = |id: &str| serde_json::json!({ "id": id }).to_string();
    assert_eq!(
        read("core"),
        [("both".into(), false), ("old".into(), false)]
    );

    assert_eq!(post(&f, "ruled_out_dismiss", &id("both")).status, 200);
    assert_eq!(read("core"), [("both".into(), true), ("old".into(), false)]);
    assert_eq!(
        read("server"),
        [("both".into(), true), ("elsewhere".into(), false)]
    );
    let stored = |id: &str| {
        let log = f._dir.path().join("events");
        let reopened = CardStore::open_beside(&log).unwrap();
        (reopened.ruled_out().values())
            .flat_map(|s| &s.notes)
            .find(|n| n.id == id)
            .unwrap()
            .dismissed_at
    };
    assert!(stored("both").is_some());

    assert_eq!(post(&f, "ruled_out_restore", &id("both")).status, 200);
    assert_eq!(read("server")[0], ("both".into(), false));
    assert_eq!(stored("both"), None);

    let unknown = post(&f, "ruled_out_dismiss", &id("none"));
    assert_eq!(
        (unknown.status, unknown.body.trim()),
        (500, "\"No such note\"")
    );
}

/// The start of the ruled-out runs' sessions, an hour before `NOW`: 2026-10-30T07:00:00Z.
const RUN_T: u64 = 1_793_343_600_000;

/// `RUN_T` plus `ms`, under an hour, as a transcript line writes its time.
fn iso(ms: u64) -> String {
    format!(
        "2026-10-30T07:{:02}:{:02}.{:03}Z",
        ms / 60_000,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// A Claude Code hook event of session `session` in `cwd`, its transcript at `transcript`, received at `RUN_T + ms`, with `fields`.
fn hook(
    session: &str,
    cwd: &std::path::Path,
    transcript: &std::path::Path,
    ms: u64,
    fields: serde_json::Value,
) -> String {
    let mut event = serde_json::json!({
        "session_id": session, "cwd": cwd, "transcript_path": transcript, "studio_received_ms": RUN_T + ms,
    });
    (event.as_object_mut().unwrap()).extend(fields.as_object().unwrap().clone());
    event.to_string() + "\n"
}

/// A main-agent transcript line of `kind`, `user` or `assistant`, saying `text`, written at `RUN_T + ms`.
fn said(kind: &str, text: &str, ms: u64) -> (u64, String) {
    let content = if kind == "user" {
        serde_json::json!(text)
    } else {
        serde_json::json!([{ "type": "text", "text": text }])
    };
    let line = serde_json::json!({
        "type": kind, "isSidechain": false, "timestamp": iso(ms), "message": { "role": kind, "content": content },
    });
    (ms, line.to_string() + "\n")
}

/// A recorded Claude Code session `session` in `cwd` of `turns`, each its prompt, its reply and its start and end in ms after
/// `RUN_T`: the hooks' events, returned, and its transcript, written to `transcript` with `more` lines, each prompt's line 12 ms
/// before its hook, as Claude Code writes it. A prompt that is a subagent's `<agent-message>` is a hand-back, a meta line.
fn recorded(
    session: &str,
    cwd: &std::path::Path,
    transcript: &std::path::Path,
    turns: &[(&str, &str, u64, u64)],
    more: Vec<(u64, String)>,
) -> String {
    let mut events = hook(
        session,
        cwd,
        transcript,
        0,
        serde_json::json!({"hook_event_name": "SessionStart", "source": "startup"}),
    );
    let mut lines = more;
    for (i, (prompt, reply, start, end)) in turns.iter().enumerate() {
        let id = format!("p{i}");
        // The subagent a hand-back names started before it, so the hand-back wakes the session.
        if let Some(agent) = prompt.strip_prefix("<agent-message from=\"") {
            let agent = agent.split('"').next().unwrap();
            events += &hook(
                session,
                cwd,
                transcript,
                start - 100,
                serde_json::json!({"hook_event_name": "SubagentStart", "agent_id": agent, "agent_type": "general-purpose"}),
            );
        }
        events += &hook(
            session,
            cwd,
            transcript,
            *start,
            serde_json::json!({"hook_event_name": "UserPromptSubmit", "prompt_id": id, "prompt": prompt}),
        );
        events += &hook(
            session,
            cwd,
            transcript,
            *end,
            serde_json::json!({
                "hook_event_name": "Stop", "prompt_id": id, "last_assistant_message": reply, "stop_hook_active": false,
            }),
        );
        let (ms, mut line) = said("user", prompt, start - 12);
        if prompt.starts_with("<agent-message") {
            let mut meta: serde_json::Value = serde_json::from_str(&line).unwrap();
            meta["isMeta"] = true.into();
            line = meta.to_string() + "\n";
        }
        lines.push((ms, line));
        lines.push(said("assistant", reply, start + 1000));
    }
    lines.sort_by_key(|(ms, _)| *ms);
    let text: String = lines.into_iter().map(|(_, line)| line).collect();
    std::fs::write(transcript, text).unwrap();
    events
}

/// Lands a reply from before plotkeeper knew the session (#1537) after the first prompt's line, so in that turn's cut.
fn old_reply_in_the_first_turn(transcript: &std::path::Path) {
    let (_, old) = said("assistant", "Ruled out long ago; shall I go on?", 0);
    let old = old.replace(&iso(0), "2026-10-30T06:00:00.000Z");
    let text = std::fs::read_to_string(transcript).unwrap();
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    let prompt = lines
        .iter()
        .position(|l| l.contains("Plan the hook."))
        .unwrap();
    lines.insert(prompt + 1, &old);
    std::fs::write(transcript, lines.concat()).unwrap();
}

/// A project with a map of one part, `alpha`, in a new folder `name` under `base`.
fn mapped(base: &std::path::Path, name: &str) -> std::path::PathBuf {
    let repo = repo_in(base, name);
    let map = r#"{"version": 2, "parts": [{"id": "alpha", "name": "Alpha", "caption": "First", "purpose": "The first part.", "holds": [], "tier": "core", "paths": ["alpha/"]}], "actors": [], "links": [], "ignored": ["system-map.json"], "laws": []}"#;
    std::fs::write(repo.join("system-map.json"), map).unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "Map"]);
    repo
}

/// A writer whose ruled-out reply is one Agent said item on part `alpha` quoting the turn's first response; it keeps each call's
/// request.
#[derive(Default)]
struct Distiller(Mutex<Vec<RuledOutRequest>>);

impl CardWriter for Distiller {
    fn ruled_out(&self, _: &SummarySetup, request: &RuledOutRequest) -> Result<Written, CallError> {
        self.0.lock().unwrap().push(request.clone());
        let quote = &request.responses[0];
        let item = serde_json::json!({
            "text": format!("Ruled out: {quote}"), "tag": "agent", "quote": quote, "source": "agent", "parts": ["alpha"],
        });
        Ok(serde_json::json!({ "items": [item] }).to_string().into())
    }
}

/// The server's effects that turn writing needs here: a session's project and its map's parts.
struct MapEffects;

impl Effects for MapEffects {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}
    fn map_parts(&self, cwd: &str) -> Option<MapParts> {
        studio_server::part_lines::map_parts(cwd)
    }
}

/// The run commands' reply to session `session`: the status and body.
fn run_command(f: &Fixture, command: &str, session: &str, redo: bool) -> (u16, String) {
    let body = serde_json::json!({ "session": session, "redo": redo }).to_string();
    let reply = post(f, command, &body);
    (reply.status, reply.body.trim().to_string())
}

/// Spec #1134, "The CLI": a run over a recorded session distils its ended turns that pass the gate, oldest first, each read from
/// the transcript's cut written in it, though a prompt's line is written a few ms before its hook; a cut in no turn is read by no
/// call, and a second run makes none; a plan only counts. A subagent's hand-back starts a cut, which the turn it woke reads as its hand-back. `redo` runs the session again from scratch, and a dismissed note stays dismissed and is not
/// stored again.
#[test]
fn a_run_distils_a_sessions_ended_turns_once_each_paired_by_time() {
    const SESSION: &str = "5e55a1a0-0000-4000-8000-000000000001";
    let first = "Ruled out a hook sequence number, as processes share no counter; shall I go on?";
    let third = "Ruled out a second state machine for agy; shall I add the tests too?";
    let report = "Ruled out a shared helper: the two callers differ.";
    let woken = "Read the report.";
    let fourth = "Ruled out a lock file for the store; shall I wire it?";
    let fifth = "Ruled out a second page for the notes; shall I style it?";
    let writer = Arc::new(Distiller::default());
    let f = fixture_with(
        |dir| {
            let repo = mapped(dir, "project");
            let orphan = vec![
                said("user", "Are you there?", 7_000),
                said("assistant", "An orphan reply in no turn.", 7_500),
            ];
            let turns = [
                ("Plan the hook.", first, 1_000, 5_000),
                // A short reply that asks nothing gets no summary, so no call.
                ("Rename it.", "Done.", 10_000, 12_000),
                ("Now the server.", third, 20_000, 25_000),
                // A short reply, in a turn a hand-back woke.
                (
                    &*format!("<agent-message from=\"a1\">\n{report}\n</agent-message>"),
                    woken,
                    30_000,
                    32_000,
                ),
                // Back to back: the next prompt's line is within 2 s of this turn's, yet each cut is its own turn's.
                ("Plan the store.", fourth, 41_000, 42_200),
                ("Now the page.", fifth, 42_900, 46_000),
            ];
            let transcript = dir.join(format!("{SESSION}.jsonl"));
            let events = recorded(SESSION, &repo, &transcript, &turns, orphan);
            old_reply_in_the_first_turn(&transcript);
            events
        },
        writer.clone(),
        Arc::new(MapEffects),
    );
    let calls = || writer.0.lock().unwrap().len();
    let quotes = |notes: &str| {
        let notes: Vec<RuledOutNote> = serde_json::from_str(notes).unwrap();
        notes.into_iter().map(|n| n.quote).collect::<Vec<_>>()
    };

    // By a prefix of its id.
    assert_eq!(
        run_command(&f, "ruled_out_plan", "5e55a1a0", false),
        (200, "5".into())
    );
    let (status, notes) = run_command(&f, "ruled_out_run", "5e55a1a0", false);
    assert_eq!(status, 200, "{notes}");
    assert_eq!(quotes(&notes), [first, third, woken, fourth, fifth]);
    let read: Vec<(Vec<String>, Option<String>)> = (writer.0.lock().unwrap().iter())
        .map(|r| (r.responses.clone(), r.handback.clone()))
        .collect();
    let read_by_each = [
        (vec![first.into()], None),
        (vec![third.into()], None),
        (vec![woken.into()], Some(report.into())),
        (vec![fourth.into()], None),
        (vec![fifth.into()], None),
    ];
    assert_eq!(read, read_by_each, "the cut in no turn is read by no call");

    assert_eq!(
        run_command(&f, "ruled_out_plan", SESSION, false),
        (200, "0".into())
    );
    assert_eq!(
        run_command(&f, "ruled_out_run", SESSION, false),
        (200, "[]".into())
    );
    assert_eq!(calls(), 5, "a second run makes no call");

    let notes: Vec<RuledOutNote> = serde_json::from_str(&notes).unwrap();
    let id = serde_json::json!({ "id": notes[0].id }).to_string();
    assert_eq!(post(&f, "ruled_out_dismiss", &id).status, 200);
    assert_eq!(
        run_command(&f, "ruled_out_plan", SESSION, true),
        (200, "5".into())
    );
    let entry = f.app.cards().ruled_out()[SESSION].clone();
    assert_eq!(
        (entry.notes.len(), entry.distilled.len()),
        (5, 5),
        "the plan clears nothing"
    );
    let (status, again) = run_command(&f, "ruled_out_run", SESSION, true);
    assert_eq!(status, 200, "{again}");
    assert_eq!(calls(), 10);
    let not_again = "the dismissed note's quote is not stored again";
    assert_eq!(quotes(&again), [third, woken, fourth, fifth], "{not_again}");
    let stored: Vec<(String, bool)> = (f.app.cards().ruled_out()[SESSION].notes.iter())
        .map(|n| (n.quote.clone(), n.dismissed_at.is_some()))
        .collect();
    let kept = [
        (first.into(), true),
        (third.into(), false),
        (woken.into(), false),
        (fourth.into(), false),
        (fifth.into(), false),
    ];
    assert_eq!(stored, kept);
}

/// Spec #1134, "The CLI": each reason a run cannot start is its own message.
#[test]
fn a_run_says_why_it_cannot_start() {
    let f = fixture_with(
        |dir| {
            let repo = mapped(dir, "project");
            let turn = [("Plan it.", "Planned; go on?", 1_000, 2_000)];
            let mut events = String::new();
            for session in ["abc11111", "abc22222"] {
                let transcript = dir.join(format!("{session}.jsonl"));
                events += &recorded(session, &repo, &transcript, &turn, Vec::new());
            }
            let gone = dir.join("dead0000.jsonl");
            events += &recorded("dead0000", &repo, &gone, &turn, Vec::new());
            std::fs::remove_file(&gone).unwrap();
            events += &hook(
                "c0de0000",
                &repo,
                &dir.join("rollout.jsonl"),
                1_000,
                serde_json::json!({"hook_event_name": "UserPromptSubmit", "prompt": "Plan it.", "studio_agent": "codex"}),
            );
            events
        },
        Arc::new(FakeWriter),
        Arc::new(MapEffects),
    );
    // A session the card store remembers, whose events were pruned.
    (f.app.cards())
        .update_ruled_out("01d00000", "/repo", |_| {})
        .unwrap();
    for (session, says) in [
        ("zzz", "no session's id starts with zzz"),
        ("abc", "abc starts the ids of 2 sessions"),
        ("01d", "past the 30-day prune"),
        ("c0de", "whose transcript plotkeeper does not read"),
        ("dead", "transcript file is missing"),
    ] {
        let (status, why) = run_command(&f, "ruled_out_plan", session, false);
        assert_eq!(status, 500, "{session}: {why}");
        assert!(why.contains(says), "{session}: {why}");
        assert_eq!(
            run_command(&f, "ruled_out_run", session, false),
            (status, why)
        );
    }
    studio_server::set_summaries_on(&f.app, false);
    let (status, why) = run_command(&f, "ruled_out_plan", "abc11111", false);
    assert_eq!(status, 500);
    assert!(why.contains("summaries are off"), "{why}");
}
