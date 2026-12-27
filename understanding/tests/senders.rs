//! What leaves for a model: every sender's request passes the secret check, on the program's path and on the API's, and a
//! file whose contents are not kept is in none of them.

use crate::{part_catch_up, pr_brief};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};
use studio_core::{
    AskFact, AskFacts, AskSection, Decision, FactFile, Facts, RoundRequest, Source, Studio,
    SummaryRequest, Transcript, TurnFile,
};
use studio_test_support::{Behaviour, calls, fake, git};
use studio_understanding::{
    CallError, CardStore, CardWriter, CheckFailed, ClaudeWriter, Clearing, Fault, Mark, PartGroup,
    PartLinesRequest, Removed, RuledOutRequest, SummarySetup, TurnHunk, TurnSummary, WriterKind,
    Written, ask_item, fail_check_on, hunk, part_catch_up as catch_up, pr_brief as brief,
    pr_brief_check, pre_flight, turn_facts, why_not, write_summary,
};

const GONE: &str = "[secret removed]";

/// A key of a fixed format that no one holds.
pub(crate) fn planted() -> String {
    let body: String = "a1B2c3D4e5".chars().cycle().take(36).collect();
    format!("ghp_{body}")
}

/// Whether `text` holds 12 characters of the key in a row.
pub(crate) fn holds_part(text: &str, key: &str) -> bool {
    (0..=key.len() - 12).any(|at| text.contains(&key[at..at + 12]))
}

type Send = Box<dyn Fn(&ClaudeWriter, &str)>;
type Asks = Box<dyn Fn(&ClaudeWriter)>;

fn row(name: &'static str, send: impl Fn(&ClaudeWriter, &str) + 'static) -> (&'static str, Send) {
    (name, Box::new(send))
}

fn changed(path: &str, hunk: String) -> FactFile {
    let file = TurnFile {
        root: "/repo".into(),
        path: path.into(),
        from: None,
        added: Some(1),
        removed: Some(0),
        not_kept: false,
        agent: None,
    };
    FactFile { file, hunk }
}

/// The first line of the diff of `a.rs`.
const HEADER: &str = "diff --git a/a.rs b/a.rs\n";

/// A turn whose one file has `hunk`.
fn turn(hunk: String) -> SummaryRequest {
    SummaryRequest {
        session_id: "s".into(),
        id: "s@1".into(),
        prompt: "Explain the parser".into(),
        responses: vec!["Done.".into()],
        facts: Facts {
            files: vec![changed("a.rs", format!("{HEADER}{hunk}"))],
            ..Facts::default()
        },
        ..SummaryRequest::default()
    }
}

fn round(reply: String) -> RoundRequest {
    RoundRequest {
        session_id: "s".into(),
        id: "s@1".into(),
        reply,
    }
}

fn plan(input: Value) -> Decision {
    Decision {
        call: "c1".into(),
        agent: None,
        tool: "ExitPlanMode".into(),
        input,
        answer: json!("allow"),
        at: 1,
        source: Source::Card,
        mode: None,
        message: None,
    }
}

fn one_part(hunk: String) -> PartLinesRequest {
    PartLinesRequest {
        session_id: "s".into(),
        groups: vec![PartGroup {
            part: "core".into(),
            paths: vec!["a.rs".into()],
            turns: vec![0],
        }],
        hunks: vec![TurnHunk {
            turn: 0,
            path: "a.rs".into(),
            hunk: format!("{HEADER}{hunk}"),
        }],
    }
}

fn setup() -> SummarySetup {
    SummarySetup::default()
}

/// The senders of the writer that `summaries.writer` chooses, each with a key in what it reads.
fn card_senders() -> Vec<(&'static str, Send)> {
    vec![
        row("turn summary", |w, key| {
            w.summarize(&setup(), &turn(format!("+{key}")), &[]).ok();
        }),
        row("subagent summary", |w, key| {
            w.summarize_agent(&setup(), "Review it", key).ok();
        }),
        row("goal", |w, key| {
            w.goal(&["Add a", key]).ok();
        }),
        row("design", |w, key| {
            w.design(&[("t1".into(), key.into())]).ok();
        }),
        row("name", |w, key| {
            w.name(&setup(), key, None, "/work").ok();
        }),
        row("ask", |w, key| {
            w.ask(key, &[], "why?").ok();
        }),
        row("why not", |w, key| {
            let fact = AskFact {
                at: None,
                text: format!("Bash curl -H {key}"),
            };
            let facts = AskFacts {
                sections: vec![AskSection {
                    label: "Named in a command".into(),
                    facts: vec![fact],
                }],
            };
            why_not(w, &Transcript::default(), "a.rs", facts).ok();
        }),
        row("round", |w, key| {
            w.round(&setup(), &round(format!("Q1 - Keep {key}?"))).ok();
        }),
        row("risk note", |w, key| {
            w.risk(&format!("curl -H {key}"), "/work").ok();
        }),
        row("ruled out", |w, key| {
            let request = RuledOutRequest {
                responses: vec![key.into()],
                ..RuledOutRequest::default()
            };
            w.ruled_out(&setup(), &request).ok();
        }),
        row("part lines", |w, key| {
            w.part_lines(&setup(), &one_part(format!("+{key}"))).ok();
        }),
    ]
}

/// The pull request `pr_brief::source` gives, with `text` as its body.
fn pull_request(text: &str) -> brief::PrSource {
    let mut source = pr_brief::source(&["alpha/a.rs"]);
    source.meta.body = text.into();
    source
}

fn write_brief(writer: &ClaudeWriter, source: &brief::PrSource) {
    let data = tempfile::tempdir().unwrap();
    let store = brief::BriefStore::open(data.path()).unwrap();
    brief::write_pr_brief(writer, "opus", source, &store, |_| {}).ok();
}

fn write_catch_up(writer: &ClaudeWriter, source: &catch_up::CatchUpSource) {
    let data = tempfile::tempdir().unwrap();
    let store = catch_up::CatchUpStore::open(data.path()).unwrap();
    catch_up::write_part_catch_up(writer, "opus", source, &store, |_| {}, |_| {}).ok();
}

/// The claim check of a brief that holds a key, then its retry, whose reason does: `BRIEF_REPLY` answers both.
fn check_brief(writer: &ClaudeWriter, key: &str) {
    let facts = brief::build_facts(&pr_brief::source(&["alpha/a.rs"])).unwrap();
    let mut written: brief::Brief = serde_json::from_value(json!({
        "title": "A title",
        "chapters": [{ "behaviour": "story", "parts": ["alpha"], "title": "Alpha",
            "steps": [{ "k": "Now", "h": format!("It keeps {key}"), "b": "", "on": ["alpha"] }] }]
    }))
    .unwrap();
    pr_brief_check::claim_check_and_retry(
        writer,
        "opus",
        &facts,
        &facts.context,
        &mut written,
        &mut brief::BriefRecord::default(),
        &mut |_| {},
        &mut |_| {},
    )
    .ok();
}

const BRIEF_REPLY: &str =
    r#"{"items": [{"id": "step 1", "supported": false, "phrase": "It keeps", "why": "no"}]}"#;

/// The senders that always go to `claude`, each with a key in what it reads.
fn brief_senders() -> Vec<(&'static str, Send)> {
    vec![
        row("PR brief", |w, key| write_brief(w, &pull_request(key))),
        row("claim check, then its retry", check_brief),
        row("since story", |w, key| {
            let story = brief::Story::Since("abc".into());
            let source = pull_request(key);
            write_brief(w, &brief::PrSource { story, ..source });
        }),
        row("past story", |w, key| {
            let story = brief::Story::Past(None);
            let source = pull_request(key);
            write_brief(w, &brief::PrSource { story, ..source });
        }),
        row("part catch-up", |w, key| {
            let mut source = part_catch_up::source();
            source.entries[0].body = key.into();
            write_catch_up(w, &source);
        }),
        row("pre-flight", |w, key| {
            pre_flight::predict(w, "opus", pr_brief::MAP, &pre_flight::Input::Text(key)).ok();
        }),
    ]
}

/// What a fake `claude` was started with for each call `send` makes: its arguments and its standard input.
fn sent_to_claude(send: &dyn Fn(&ClaudeWriter)) -> Vec<String> {
    sent_to_claude_telling(send, &Arc::default())
}

/// The notices of a writer, in the order it told them.
type Notices = Arc<Mutex<Vec<Option<String>>>>;

/// `sent_to_claude`, with the writer's notices kept in `told`.
fn sent_to_claude_telling(send: &dyn Fn(&ClaudeWriter), told: &Notices) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let (claude, writer) = answering(dir.path(), BRIEF_REPLY);
    let sink = Arc::clone(told);
    send(&writer.on_availability(move |notice| sink.lock().unwrap().push(notice)));
    (calls(&claude).into_iter())
        .map(|call| format!("{}\n{}", call.args.join("\n"), call.stdin))
        .collect()
}

/// The body of each HTTP request `send` makes with API-key writer `kind`.
fn sent_to_api(kind: WriterKind, send: &dyn Fn(&ClaudeWriter)) -> Vec<String> {
    let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
    let base = format!("http://{}", server.server_addr().to_ip().unwrap());
    let asked = Arc::clone(&server);
    let seen = thread::spawn(move || {
        let mut bodies = Vec::new();
        for mut request in asked.incoming_requests() {
            let mut text = String::new();
            request.as_reader().read_to_string(&mut text).unwrap();
            request.respond(tiny_http::Response::empty(500)).ok();
            bodies.push(text);
        }
        bodies
    });
    let writer = ClaudeWriter::new("/none/claude".into(), "/none".into())
        .with_kind(kind)
        .with_api_url(&base);
    writer.use_base_url(Some(base));
    writer.use_key(kind, Some("planted".into()));
    send(&writer);
    server.unblock();
    seen.join().unwrap()
}

#[test]
fn every_sender_leaves_a_planted_key_out_of_its_request() {
    let key = planted();
    let mut wrong = Vec::new();
    let mut read = |name: &str, path: &str, count: usize, requests: Vec<String>| {
        if requests.len() != count {
            wrong.push(format!("{name}, {path}: {} requests", requests.len()));
        }
        for request in requests {
            if holds_part(&request, &key) || !request.contains(GONE) {
                wrong.push(format!("{name}, {path}"));
            }
        }
    };
    for (name, send) in card_senders() {
        let send = |writer: &ClaudeWriter| send(writer, &key);
        read(name, "claude", 1, sent_to_claude(&send));
        for kind in [WriterKind::Anthropic, WriterKind::OpenAI] {
            read(name, kind.name(), 1, sent_to_api(kind, &send));
        }
    }
    for (name, send) in brief_senders() {
        // A brief's own call is followed by its claim check, which sends the same facts.
        let one = ["part catch-up", "pre-flight"].contains(&name);
        let count = if one { 1 } else { 2 };
        let requests = sent_to_claude(&|writer| send(writer, &key));
        read(name, "claude", count, requests);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

const NOT_SENT: &str = "Not sent: the secret check failed";

/// A check that fails on one text sends nothing, asks nothing again, and says so where its caller looks: on the writer's
/// notice for what plotkeeper asks by itself, in the error alone for what someone pressed.
#[test]
fn a_failed_check_sends_nothing_and_is_told_where_the_sender_is_looked_for() {
    let marker = "a-text-the-check-stops-on";
    fail_check_on(marker, Fault::Error);
    let mut wrong = Vec::new();
    let told = Arc::new(Mutex::new(Vec::new()));
    let (cards, briefs) = (card_senders(), brief_senders());
    let count = cards.len();
    for (at, (name, send)) in cards.into_iter().chain(briefs).enumerate() {
        let send = |writer: &ClaudeWriter| send(writer, marker);
        let mut requests = sent_to_claude_telling(&send, &told);
        if at < count {
            for kind in [WriterKind::Anthropic, WriterKind::OpenAI] {
                requests.extend(sent_to_api(kind, &send));
            }
        }
        let notices = std::mem::take(&mut *told.lock().unwrap());
        let by_itself = at < count && !["ask", "why not"].contains(&name);
        let want = by_itself.then(|| Some(NOT_SENT.to_string()));
        if !requests.is_empty() || notices != Vec::from_iter(want) {
            wrong.push(format!("{name}: {} requests, {notices:?}", requests.len()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let asked = ClaudeWriter::new("/none/claude".into(), "/none".into());
    assert_eq!(
        asked.ask(marker, &[], "why?").unwrap_err().to_string(),
        NOT_SENT
    );
}

/// Counts the summaries it is asked for, each of which the check stops.
struct Stopped(AtomicUsize);

impl CardWriter for Stopped {
    fn summarize(
        &self,
        _: &SummarySetup,
        _: &SummaryRequest,
        _: &[TurnSummary],
    ) -> Result<Written, CallError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Err(CallError::NotSent(CheckFailed))
    }
}

#[test]
fn a_summary_the_check_stopped_is_not_asked_for_again() {
    let dir = tempfile::tempdir().unwrap();
    let store = Mutex::new(CardStore::open(dir.path().join("cards.json")).unwrap());
    let writer = Stopped(AtomicUsize::new(0));
    write_summary(
        &store,
        &writer,
        &setup(),
        turn("+a".into()),
        Mark::default(),
        |_| {},
    );
    assert_eq!(writer.0.into_inner(), 1);
}

/// A fake `claude` in `dir` that always prints `reply`, and a writer on it.
fn answering(dir: &Path, reply: &str) -> (std::path::PathBuf, ClaudeWriter) {
    let behaviour = Behaviour {
        stdout: reply.into(),
        record: true,
        ..Behaviour::default()
    };
    let claude = fake(dir, "claude", &behaviour);
    (claude.clone(), ClaudeWriter::new(claude, dir.into()))
}

#[test]
fn a_brief_whose_retry_the_check_stops_is_not_stored_and_asks_no_more() {
    let marker = "a-reason-the-check-stops-on";
    fail_check_on(marker, Fault::Panic);
    let mut reply = pr_brief::single_story();
    // The one reply is read as the brief, then as its claim check's verdict, whose reason the retry would send.
    reply["items"] = json!([{ "id": "step 1", "supported": false, "phrase": "It", "why": marker }]);
    let dir = tempfile::tempdir().unwrap();
    let (claude, writer) = answering(dir.path(), &reply.to_string());
    let store = brief::BriefStore::open(dir.path()).unwrap();
    let source = pull_request("Alpha keeps order.");
    let written = brief::write_pr_brief(&writer, "opus", &source, &store, |_| {});
    assert_eq!(written, Err(CallError::NotSent(CheckFailed)));
    assert_eq!(calls(&claude).len(), 2);
    assert_eq!(store.latest(source.meta.number), None);
}

/// Keeps what is logged, for the test that reads it.
struct Lines(Mutex<Vec<String>>);

static LINES: Lines = Lines(Mutex::new(Vec::new()));

impl log::Log for Lines {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        self.0.lock().unwrap().push(record.args().to_string());
    }
    fn flush(&self) {}
}

fn one_token() -> Vec<Removed> {
    vec![Removed {
        kind: "GitHub token".into(),
        count: 1,
    }]
}

/// Every file under `dir`, the fake writer and its record apart.
fn stored_text(dir: &Path) -> String {
    let mut text = String::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        if path.is_dir() {
            text += &stored_text(&path);
        } else if !name.to_string_lossy().starts_with("claude") {
            text += &String::from_utf8_lossy(&fs::read(path).unwrap());
        }
    }
    text
}

/// A secret counts once, though a cut text is checked before the cut and again whole in its request, and the same facts go
/// with each call of a brief.
#[test]
fn what_a_request_lost_is_stored_with_what_was_written_and_logged_without_the_value() {
    log::set_logger(&LINES).unwrap();
    log::set_max_level(log::LevelFilter::Warn);
    let key = planted();
    let stopped = "a-turn-the-check-stops-on";
    fail_check_on(stopped, Fault::Panic);
    let dir = tempfile::tempdir().unwrap();
    let mut told = Vec::new();

    let reply = json!({ "headline": "It reads the parser", "lines": [] }).to_string();
    let (claude, writer) = answering(dir.path(), &reply);
    let notices = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&notices);
    let writer = writer.on_availability(move |notice| sink.lock().unwrap().push(notice));
    let store = Mutex::new(CardStore::open(dir.path().join("cards.json")).unwrap());
    let summarize = |hunk: String, told: &mut Vec<String>| {
        write_summary(
            &store,
            &writer,
            &setup(),
            turn(hunk),
            Mark::default(),
            |line| {
                told.push(line);
            },
        )
    };
    assert_eq!(summarize(format!("+{key} {stopped}"), &mut told), None);
    assert_eq!(calls(&claude).len(), 0);
    assert_eq!(told, [format!("no summary on s@1: {NOT_SENT}")]);
    assert!(
        summarize(format!("+{key}"), &mut told).is_some(),
        "the next turn's"
    );
    assert_eq!(*notices.lock().unwrap(), [Some(NOT_SENT.to_string()), None]);
    assert_eq!(store.lock().unwrap().summaries()[0].removed, one_token());

    let mut reply = pr_brief::single_story();
    reply["items"] = json!([]);
    let (_, writer) = answering(dir.path(), &reply.to_string());
    let briefs = brief::BriefStore::open(dir.path()).unwrap();
    let source = pull_request(&key);
    let written = brief::write_pr_brief(&writer, "opus", &source, &briefs, |line| told.push(line));
    assert_eq!(written.unwrap().removed, one_token());

    let mut reply = part_catch_up::reply();
    reply["items"] = json!([]);
    let (_, writer) = answering(dir.path(), &reply.to_string());
    let catch_ups = catch_up::CatchUpStore::open(dir.path()).unwrap();
    let mut source = part_catch_up::source();
    source.entries[0].title = format!("Reads {key}");
    let written = catch_up::write_part_catch_up(
        &writer,
        "opus",
        &source,
        &catch_ups,
        |line| told.push(line),
        |_| {},
    );
    assert_eq!(written.unwrap().removed, one_token());

    let logged = LINES.0.lock().unwrap().clone();
    let line = "removed before sending to the writer: 1 GitHub token";
    assert_eq!(logged, [line; 3]);
    let kept = stored_text(dir.path()) + &told.join("\n");
    assert!(!holds_part(&kept, &key), "{kept}");
}

/// Each place where a text is cut to a limit before it is sent, with a key across the cut and `after`, a text beside it that
/// is still sent. A key cut in half has no format left to find.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one row per cut, written out in one place"
)]
fn a_key_across_a_cut_leaves_no_part_in_the_request() {
    const MOST: usize = 64 << 10;
    let key = planted();
    // The key starts 20 characters before the cut, `lead` characters after the text's start.
    let head = |cut: usize, lead: usize| format!("{} {key} more", "x".repeat(cut - lead - 21));
    let tail = |trail: usize| format!("start {key} {}", "x".repeat(MOST - trail - 21));
    let repeated = |bytes: usize| format!("{key},").repeat(bytes / (key.len() + 1));
    let body = "a1B2c3D4e5".repeat(6);
    let begin = concat!("-----BEGIN ", "PRIVATE KEY-----");
    let block = format!("+{begin}\n{}+end\n", format!("+{body}\n").repeat(40));

    let mut rows: Vec<(&str, Vec<String>, &str)> = Vec::new();
    let mut add = |name, after, send: &dyn Fn(&ClaudeWriter)| {
        rows.push((name, sent_to_claude(send), after));
    };
    let summary = |request: SummaryRequest| {
        move |w: &ClaudeWriter| {
            w.summarize(&setup(), &request, &[]).ok();
        }
    };
    add(
        "a hunk's 40 lines",
        "latest turn summaries",
        &summary(turn(format!("@@ -1 +1,41 @@\n{block}"))),
    );
    add(
        "all hunks",
        "latest turn summaries",
        &summary(turn(head(6000, HEADER.len()))),
    );
    let mut long = turn(String::new());
    long.responses = vec![tail("\n</response>\n".len())];
    add(
        "a turn's responses",
        "latest turn summaries",
        &summary(long),
    );
    add("a subagent's prompt", "Its last message", &|w| {
        w.summarize_agent(&setup(), &head(MOST, 0), "ok").ok();
    });
    add("a subagent's message", "Its last message", &|w| {
        w.summarize_agent(&setup(), "Review it", &head(MOST, 0))
            .ok();
    });
    add("a name's prompt", "final response", &|w| {
        w.name(&setup(), &head(MOST, 0), Some("ok"), "").ok();
    });
    add("a name's response", "final response", &|w| {
        w.name(&setup(), "/wayfinder", Some(&head(MOST, 0)), "")
            .ok();
    });
    add("a goal's newest prompt", "more bytes cut", &|w| {
        let wrapped = "<prompt>\n\n</prompt>\n".len();
        w.goal(&[&(head(MOST, wrapped) + &"y".repeat(MOST))]).ok();
    });
    add("an Ask's item", "why?", &|w| {
        w.ask(&head(MOST, 0), &[], "why?").ok();
    });
    add("a round's reply", "The message", &|w| {
        w.round(&setup(), &round(head(MOST, 0))).ok();
    });
    let ruled_out = |request: RuledOutRequest| {
        move |w: &ClaudeWriter| {
            w.ruled_out(&setup(), &request).ok();
        }
    };
    add(
        "a decision's input",
        "Answer:",
        &ruled_out(RuledOutRequest {
            decisions: vec![plan(json!({ "plan": head(2000, r#"{"plan":""#.len()) }))],
            ..RuledOutRequest::default()
        }),
    );
    add(
        "a ruled-out turn's responses",
        "<agent>",
        &ruled_out(RuledOutRequest {
            responses: vec![tail(0)],
            ..RuledOutRequest::default()
        }),
    );
    add(
        "a hand-back",
        "<handback>",
        &ruled_out(RuledOutRequest {
            handback: Some(tail(0)),
            ..RuledOutRequest::default()
        }),
    );
    add("a part's hunks", "</part>", &|w| {
        let lead = "--- turn 1: a.rs\n".len();
        w.part_lines(&setup(), &one_part(head(MOST, lead + HEADER.len())))
            .ok();
    });
    // Unix only: the facts are an argument, and Windows starts no program with over 32,767 characters of them.
    #[cfg(unix)]
    {
        add("a PR's body", "=== DIFF ===", &|w| {
            write_brief(w, &pull_request(&repeated(80 << 10)));
        });
        add("a PR's spec", "=== DIFF ===", &|w| {
            let mut source = pull_request("Closes #1.");
            source.meta.spec = Some(brief::Spec {
                body: format!("## What to build\n{}", repeated(80 << 10)),
                ..brief::Spec::default()
            });
            write_brief(w, &source);
        });
    }
    add("a tagged test's name", "alpha/t.rs", &|w| {
        let mut source = pull_request("Alpha.");
        source.tagged = vec![brief::TaggedTest {
            law: "alpha-keeps-order".into(),
            path: "alpha/t.rs".into(),
            test: "test('reads postgres://admin:a1B2c3D4e5a1(B2c3D4e5@db.internal')".into(),
            changed: false,
        }];
        write_brief(w, &source);
    });
    for (name, bytes) in [
        ("an entry's text", 4000),
        ("an entry's reason", 0),
        ("a map's change", 20 << 10),
    ] {
        add(name, "=== DIFF ===", &|w| {
            let mut source = part_catch_up::source();
            match name {
                "an entry's text" => source.entries[0].body = repeated(bytes),
                "an entry's reason" => source.entries[0].why = vec![head(160, 0)],
                _ => {
                    let law = repeated(bytes);
                    source.map_text =
                        (source.map_text).replace("Alpha never reorders what it was given.", &law);
                }
            }
            write_catch_up(w, &source);
        });
    }

    let wrong: Vec<String> = (rows.iter())
        .filter_map(|(name, requests, after)| {
            let sent = requests.first().map(String::as_str).unwrap_or_default();
            let holds = holds_part(sent, &key) || holds_part(sent, &body);
            let beside = sent.contains(after);
            (holds || !beside).then(|| format!("{name}: holds a part {holds}, the rest {beside}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

const TURN: &str = "5b1c7e30-9d2a-4f8b-8c63-1e0a7d4b9f52";
const AT: u64 = 1_800_000_000_000;

/// The facts of a turn that changed `a.rs` and `secret`, a file that is `committed` or never was.
fn turn_beside(secret: &str, committed: bool, old: &str, new: &str) -> (tempfile::TempDir, Facts) {
    let (dir, _) = studio_test_support::repo();
    let repo = dir.path().canonicalize().unwrap();
    let write = |file: &str, text: &str| {
        let file = repo.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    };
    write("a.rs", "fn a() {}\n");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "base"]);
    write(secret, &format!("API_TOKEN={old}\n"));
    if committed {
        git(&repo, &["add", "-f", "."]);
        git(&repo, &["commit", "-qm", "the file too"]);
    }
    let start = studio_hook::record_tree(&repo).unwrap().1;
    write("a.rs", "fn a() {}\nfn b() {}\n");
    write(secret, &format!("API_TOKEN={new}\n"));
    let end = studio_hook::record_tree(&repo).unwrap().1;
    let root = repo.display().to_string();
    let line = |name: &str, ms: u64, extra: Value| {
        let mut event = json!({
            "session_id": TURN, "hook_event_name": name, "cwd": &root, "prompt_id": "p1",
            "studio_received_ms": AT + ms,
        });
        let fields = event.as_object_mut().unwrap();
        fields.extend(extra.as_object().unwrap().clone());
        event.to_string()
    };
    let trees = |tree: &str| BTreeMap::from([(root.clone(), tree.to_string())]);
    let studio = Studio::replayed([
        line(
            "UserPromptSubmit",
            0,
            json!({ "prompt": "add b", "studio_turn_start": trees(&start) }),
        ),
        line(
            "PostToolUse",
            1000,
            json!({ "tool_name": "Edit", "tool_input": { "file_path": format!("{root}/a.rs") },
                "tool_use_id": "e1", "tool_response": {} }),
        ),
        line(
            "Stop",
            9000,
            json!({ "last_assistant_message": "done ".repeat(200), "studio_turn_end": trees(&end) }),
        ),
    ]);
    let id = format!("{TURN}@{}", AT + 9000);
    let facts = turn_facts(&Mutex::new(studio), &id, &mut |w| panic!("{w}"));
    (dir, facts)
}

#[test]
fn a_secret_named_file_that_a_turn_changed_is_in_no_request() {
    for (secret, committed) in [
        (".env.local", false),
        (".npmrc", true),
        ("app/.envrc", true),
        ("tests/fixtures/server.pem", true),
    ] {
        no_request_holds(secret, committed);
    }
}

/// Every request about a turn that changed `secret` names the file and holds none of its text.
fn no_request_holds(secret: &str, committed: bool) {
    let (old, new) = ("old-value-of-the-turn", "new-value-of-the-turn");
    let (dir, facts) = turn_beside(secret, committed, old, new);
    let paths: Vec<&str> = facts.files.iter().map(|f| f.file.path.as_str()).collect();
    assert!(paths.contains(&secret), "{paths:?}");
    let hunks: Vec<TurnHunk> = (facts.files.iter())
        .map(|f| TurnHunk {
            turn: 0,
            path: f.file.path.clone(),
            hunk: f.hunk.clone(),
        })
        .collect();
    let changed = facts.files.iter().find(|f| f.file.path == secret);
    let hunk = Clearing::default().diff(&changed.unwrap().hunk).unwrap();
    let item = ask_item(secret, &AskFacts::default(), Some(&hunk));
    let lines = PartLinesRequest {
        groups: vec![PartGroup {
            part: "core".into(),
            paths: paths.iter().map(ToString::to_string).collect(),
            turns: vec![0],
        }],
        hunks,
        ..one_part(String::new())
    };
    let summary = SummaryRequest {
        facts: facts.clone(),
        ..turn(String::new())
    };
    let senders: [(&str, Asks); 3] = [
        (
            "turn summary",
            Box::new(move |w| {
                w.summarize(&setup(), &summary, &[]).ok();
            }),
        ),
        (
            "part lines",
            Box::new(move |w| {
                w.part_lines(&setup(), &lines).ok();
            }),
        ),
        (
            "ask",
            Box::new(move |w| {
                w.ask(&item, &[], "what changed?").ok();
            }),
        ),
    ];
    for (name, send) in senders {
        let mut requests = sent_to_claude(&*send);
        for kind in [WriterKind::Anthropic, WriterKind::OpenAI] {
            requests.extend(sent_to_api(kind, &*send));
        }
        assert_eq!(requests.len(), 3, "{name}");
        for request in requests {
            assert!(
                !request.contains(old) && !request.contains(new),
                "{secret}, {name}: {request}"
            );
            assert!(
                request.contains(&format!("Contents not kept: {secret}")),
                "{secret}, {name}: {request}"
            );
        }
    }
    drop(dir);
}

/// Settings of a user that change what a plain `git diff` prints; the last opens the files a repository holds sealed.
const USERS_CONFIG: [(&str, &str); 4] = [
    ("color.ui", "always"),
    ("diff.external", r#"f() { cat "$2" "$5"; }; f"#),
    ("diff.noprefix", "true"),
    ("diff.sealed.textconv", "sed s/sealed/opened-value/"),
];

/// The commits of a repository whose second one renames `.env` to `config.txt` and changes a line of it, with a map, a
/// source file and a tagged test in a file that is secret-named.
fn renamed(root: &Path) -> (String, String) {
    let write = |path: &str, text: &str| {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    };
    let kept: String = (0..12).fold(String::new(), |all, n| {
        all + &format!("NAME_{n}=kept-value\n")
    });
    write("system-map.json", pr_brief::MAP);
    write("alpha/.env", &format!("{kept}TOKEN=old-value\n"));
    write("alpha/a.rs", "fn a() {}\n");
    write(".gitattributes", "*.locked diff=sealed\n");
    write("alpha/b.locked", "sealed 1\n");
    write("alpha/.npmrc", "token=old-value\n");
    write(
        "alpha/tests/.envrc",
        "# @law: alpha-keeps-order\ntest(\"holds tagged-value\")\n",
    );
    write(
        "alpha/secrets.toml",
        "# @law: alpha-keeps-order\ntest(\"holds tagged-value\")\n",
    );
    git(root, &["add", "-f", "."]);
    git(root, &["commit", "-qm", "base"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    git(root, &["mv", "alpha/.env", "alpha/config.txt"]);
    write("alpha/config.txt", &format!("{kept}TOKEN=new-value\n"));
    write("alpha/a.rs", "fn a() {}\nfn b() {}\n");
    write("alpha/b.locked", "sealed 2\n");
    write("alpha/.npmrc", "token=new-value\n");
    git(root, &["add", "-f", "."]);
    git(root, &["commit", "-qm", "Rename it"]);
    (base, git(root, &["rev-parse", "HEAD"]))
}

#[test]
fn a_secret_named_file_of_a_pull_request_is_one_line_in_its_brief_and_catch_up() {
    let (dir, _) = studio_test_support::repo();
    let root = dir.path();
    let (base, head) = renamed(root);
    let meta = brief::PrMeta {
        number: 9,
        head: head.clone(),
        ..brief::PrMeta::default()
    };
    for (setting, value) in [("user.name", "Plain")].into_iter().chain(USERS_CONFIG) {
        git(root, &["config", setting, value]);
        let pr = brief::gather(root, &base, &head, meta.clone(), None).unwrap();
        let fog = std::slice::from_ref(&head);
        let catch_up = catch_up::gather_catch_up(root, "alpha", fog, None).unwrap();
        git(root, &["config", "--unset", setting]);
        let requests = [
            ("brief", sent_to_claude(&|w| write_brief(w, &pr))),
            (
                "catch-up",
                sent_to_claude(&|w| write_catch_up(w, &catch_up)),
            ),
        ];
        for (name, requests) in requests {
            let name = format!("{name}, {setting}");
            let request = requests.first().expect(&name);
            for line in ["+fn b() {}", "+sealed 2"] {
                assert!(request.contains(line), "{name}: no {line} in {request}");
            }
            for line in [
                "alpha/config.txt",
                "alpha/secrets.toml",
                "alpha/.npmrc",
                "alpha/tests/.envrc",
            ] {
                let line = format!("Contents not kept: {line}");
                assert!(request.contains(&line), "{name}: no {line} in {request}");
            }
            for value in ["kept", "old", "new", "tagged", "opened"] {
                let value = format!("{value}-value");
                assert!(!request.contains(&value), "{name}: {value} in {request}");
            }
        }
    }
}

/// A turn whose trees an older version recorded with the file's text in them.
#[test]
fn a_saved_diff_of_a_secret_named_file_is_one_line_in_a_summary() {
    let (dir, _) = studio_test_support::repo();
    let root = dir.path();
    let tree = |value: &str| {
        fs::write(root.join(".env"), format!("TOKEN={value}\n")).unwrap();
        git(root, &["add", "-f", "."]);
        git(root, &["write-tree"])
    };
    fs::write(root.join(".gitattributes"), "*.locked diff=sealed\n").unwrap();
    fs::write(root.join("a.locked"), "sealed 1\n").unwrap();
    let start = tree("old-value");
    fs::write(root.join("a.locked"), "sealed 2\n").unwrap();
    let end = tree("new-value");
    let locked = hunk(root, &start, &end, "a.locked", None).unwrap();
    for (setting, value) in USERS_CONFIG {
        git(root, &["config", setting, value]);
        let hunk = hunk(root, &start, &end, "a.locked", None);
        assert_eq!(hunk.as_ref(), Some(&locked), "{setting}");
        git(root, &["config", "--unset", setting]);
    }
    let saved = hunk(root, &start, &end, ".env", None).unwrap();
    let raw = git(root, &["diff", &start, &end, "--", ".env"]);
    for (name, diff) in [("read again", saved), ("as saved", raw)] {
        let requests = sent_to_claude(&|w| {
            w.summarize(&setup(), &turn(diff.clone()), &[]).ok();
        });
        assert_eq!(requests.len(), 1, "{name}");
        assert!(requests[0].contains("Contents not kept: .env"), "{name}");
        assert!(!requests[0].contains("-value"), "{name}: {}", requests[0]);
    }
}

/// A permission request that 0.12.0 recorded with the contents of a secret-named file: the "ruled out" request names the file and
/// sends none of them. One for another file goes as it was asked.
#[test]
fn a_recorded_permission_sends_no_contents_of_a_secret_named_file() {
    const PLANTED: &str = "planted-value-with-no-known-format";
    let patch =
        format!("*** Begin Patch\n*** Update File: .env.local\n+K={PLANTED}\n*** End Patch");
    for (tool, input, named, kept) in [
        (
            "Write",
            json!({ "file_path": "/w/.env.local", "content": PLANTED }),
            ".env.local",
            false,
        ),
        (
            "Edit",
            json!({ "file_path": "/w/id_rsa", "old_string": PLANTED, "new_string": "b" }),
            "id_rsa",
            false,
        ),
        (
            "apply_patch",
            json!({ "command": patch }),
            ".env.local",
            false,
        ),
        (
            "Write",
            json!({ "file_path": "/w/notes.md", "content": PLANTED }),
            "notes.md",
            true,
        ),
    ] {
        let request = RuledOutRequest {
            decisions: vec![Decision {
                tool: tool.into(),
                ..plan(input)
            }],
            ..RuledOutRequest::default()
        };
        let sent = sent_to_claude(&|w| {
            w.ruled_out(&setup(), &request).ok();
        });
        assert_eq!(sent.len(), 1, "{tool} {named}");
        assert!(sent[0].contains(named), "{tool} {named}: {}", sent[0]);
        assert_eq!(
            sent[0].contains(PLANTED),
            kept,
            "{tool} {named}: {}",
            sent[0]
        );
    }
}
