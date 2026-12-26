//! Seam 1 (spec #1521, "Resuming"; ticket #1537): no transcript line from before plotkeeper knew a session is read, so a
//! session deleted for good that its agent resumes shows only what is new. Hook events through the core, with made-up
//! transcripts.

use crate::common;
use serde_json::{Value, json};
use std::{fs, path::Path};
use studio_core::{LogEntry, StoredSession, Studio, whole_json};

const SESSION: &str = "d23fd00a-1d33-40da-b819-95f36f65948a";
const AGENT: &str = "a7e2c4f6b8d0a1c3e";
const DAY: &str = "2026-11-04.jsonl";
/// 2026-11-04T09:00:00Z; every other time is so many milliseconds after it, under an hour.
const T: u64 = 1_793_782_800_000;
/// When the hook received the session's first event, and its first prompt.
const FIRST: u64 = 600_000;
const PROMPT: u64 = 630_000;

/// `ms` after `T`, as Claude Code writes a line's time.
fn iso(ms: u64) -> String {
    let (minute, second, milli) = (ms / 60_000, ms / 1000 % 60, ms % 1000);
    format!("2026-11-04T09:{minute:02}:{second:02}.{milli:03}Z")
}

fn hook(transcript: &Path, name: &str, ms: u64, extra: Value) -> String {
    let mut event = common::base(SESSION, name, "/w/app", T + ms);
    event["transcript_path"] = json!(transcript);
    common::with(event, extra)
}

/// A transcript line of `kind` with `content`, written at `ms`; with no time when `None`.
fn line(kind: &str, ms: Option<u64>, content: Value) -> Value {
    let mut line =
        json!({"type": kind, "isSidechain": false, "message": {"role": kind, "content": content}});
    if let Some(ms) = ms {
        line["timestamp"] = json!(iso(ms));
    }
    line
}
fn said(ms: u64, text: &str) -> Value {
    line("user", Some(ms), json!(text))
}
fn wrote(ms: Option<u64>, text: &str) -> Value {
    line("assistant", ms, json!([{"type": "text", "text": text}]))
}
/// A subagent's hand-back of `report`, a meta line.
fn handback(ms: u64, report: &str) -> Value {
    let mut line = said(
        ms,
        &format!("<agent-message from=\"a1\">\n{report}\n</agent-message>"),
    );
    line["isMeta"] = json!(true);
    line
}
fn queued(ms: u64) -> Value {
    json!({"type": "queue-operation", "timestamp": iso(ms), "sessionId": SESSION})
}

fn write(path: &Path, lines: &[Value]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    fs::write(path, text).unwrap();
}

/// The session's transcript, in the order of the file: what was copied or left from before, then the new turn, with
/// older lines landed out of order among it.
fn transcript() -> Vec<Value> {
    vec![
        queued(FIRST),
        said(100_000, "An old prompt."),
        wrote(Some(101_000), "An old reply."),
        said(PROMPT - 20, "A new prompt."),
        wrote(Some(PROMPT + 1_000), "A new reply."),
        // A slow hook: written shortly before plotkeeper's first event of the session.
        wrote(Some(FIRST - 1_500), "Just before the first event."),
        // After the first event and before the first prompt, as a copy given a new time would be.
        wrote(Some(FIRST + 10_000), "Before the first prompt."),
        wrote(Some(102_000), "An old reply, landed late."),
        handback(103_000, "An old report."),
        wrote(None, "A reply with no time."),
        handback(PROMPT + 2_000, "A new report."),
        wrote(Some(FIRST - 5_000), "Well before the first event."),
    ]
}

fn subagent_lines() -> Vec<Value> {
    let lines = [
        said(100_000, "An old task."),
        said(PROMPT + 1_000, "A new task."),
        wrote(Some(101_000), "Old work, landed late."),
        wrote(None, "Work with no time."),
        wrote(Some(PROMPT + 2_000), "New work."),
    ];
    let of_agent = |mut line: Value| {
        line["agentId"] = json!(AGENT);
        line["isSidechain"] = json!(true);
        line
    };
    lines.into_iter().map(of_agent).collect()
}

fn follow(studio: &mut Studio) -> Vec<String> {
    studio.follow_transcripts(|why| panic!("{why}"));
    studio
        .session(SESSION)
        .unwrap()
        .transcript
        .responses
        .clone()
}

fn entries(studio: &Studio) -> Option<Vec<LogEntry>> {
    studio
        .subagent_log(SESSION, AGENT, 0)
        .map(|log| log.entries)
}

/// A restart: the state saved after the first events, taken by a new core, which never reads those events again, as when
/// their days are pruned.
fn restarted(studio: &Studio) -> Studio {
    let mut next = Studio::default();
    next.resume(&studio.save(), |_| Some(u64::MAX))
        .expect("the state is taken");
    next
}

#[test]
fn no_line_from_before_plotkeeper_knew_the_session_is_read_also_after_a_restart() {
    let before_the_prompt = ["Just before the first event.", "Before the first prompt."];
    // How the first event started the session, `None` for one already running when plotkeeper was installed, and whether
    // its lines are read from that event or from its first prompt.
    for (source, from_first_event) in [
        (Some("startup"), true),
        (None, true),
        (Some("resume"), false),
        (Some("fork"), false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("{SESSION}.jsonl"));
        write(&path, &transcript());
        let step =
            json!({"tool_name": "Bash", "tool_use_id": "t1", "tool_input": {"command": "ls"}});
        let first = match source {
            Some(source) => hook(&path, "SessionStart", FIRST, json!({"source": source})),
            None => hook(&path, "PreToolUse", FIRST, step.clone()),
        };
        let mut studio = Studio::default();
        studio.next_file(DAY);
        studio.apply(&first);
        studio.apply(&hook(&path, "PreToolUse", FIRST + 1_000, step.clone()));

        let mut studio = restarted(&studio);
        // Before any prompt, a resume or a fork shows nothing.
        assert_eq!(
            follow(&mut studio).is_empty(),
            !from_first_event,
            "{source:?}"
        );

        studio.apply(&hook(
            &path,
            "UserPromptSubmit",
            PROMPT,
            json!({"prompt": "A new prompt."}),
        ));
        let mut task = step.clone();
        task["agent_id"] = json!(AGENT);
        studio.apply(&hook(&path, "PreToolUse", PROMPT + 3_000, task));
        let logs = path.with_extension("").join("subagents");
        write(
            &logs.join(format!("agent-{AGENT}.jsonl")),
            &subagent_lines(),
        );

        let mut expected = vec!["A new reply."];
        if from_first_event {
            expected.extend(before_the_prompt);
        }
        assert_eq!(follow(&mut studio), expected, "{source:?}");
        let session = studio.session(SESSION).unwrap();
        assert_eq!(
            session.transcript.handback.as_deref(),
            Some("A new report."),
            "{source:?}"
        );
        let new = vec![
            LogEntry::Prompt {
                text: "A new task.".into(),
            },
            LogEntry::Reply {
                text: "New work.".into(),
            },
        ];
        assert_eq!(entries(&studio), Some(new.clone()), "{source:?}");

        // Through its own file, as a week later: it is read by the same times.
        let stored = whole_json(&studio.stored(SESSION).unwrap());
        let stored: StoredSession = serde_json::from_slice(&stored).unwrap();
        let mut later = Studio::default();
        later.view_stored(stored);
        assert_eq!(entries(&later), Some(new), "{source:?}");
    }
}

#[test]
fn an_agy_session_reads_no_record_from_before_its_first_event() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("transcript_full.jsonl");
    // agy writes a record's time in whole seconds.
    let record = |step: u64, ms: Option<u64>, content: &str| {
        let mut record = json!({"type": "PLANNER_RESPONSE", "source": "MODEL", "step_index": step, "content": content});
        if let Some(ms) = ms {
            record["created_at"] = json!(iso(ms).replace(".000Z", "Z"));
        }
        record
    };
    write(
        &path,
        &[
            record(1, Some(100_000), "An old reply."),
            record(5, Some(FIRST + 2_000), "A new reply."),
            record(2, Some(101_000), "An old reply, landed late."),
            record(3, None, "A reply with no time."),
        ],
    );
    let hook = |name: &str, ms: u64, extra: Value| {
        let event = json!({
            "conversationId": SESSION, "hookEventName": name, "cwd": "/w/app", "transcriptPath": path,
            "studio_received_ms": T + ms,
        });
        common::with(event, extra)
    };
    let call = json!({"toolCall": {"args": {"CommandLine": "ls"}, "id": "c1", "name": "run_command"}, "stepIdx": 4});
    let mut studio = Studio::replayed([
        hook(
            "PreInvocation",
            FIRST,
            json!({"invocationNum": 0, "initialNumSteps": 4, "lastUserInput": "Go on."}),
        ),
        hook("PreToolUse", FIRST + 1_000, call),
    ]);

    assert_eq!(follow(&mut studio), ["A new reply."]);
}

/// `fixtures/transcripts/fork.jsonl` has the shape of one real fork (Claude Code 2.1.358,
/// `docs/studio/research/agent-trials.md`): the two turns it copied keep their first times, after two `queue-operation` lines
/// at the fork's own. The fork is a session plotkeeper first meets there, so it shows the third turn alone.
#[test]
fn a_forked_sessions_copied_lines_never_show() {
    const FORK: &str = include_str!("fixtures/transcripts/fork.jsonl");
    // The fork started 40 s after the first turn, and its prompt's hook came 30 ms after the prompt's line.
    let (started, prompted) = (46_470, 46_513);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("{SESSION}.jsonl"));
    let step = json!({"tool_name": "Bash", "tool_use_id": "t1", "tool_input": {"command": "ls"}});
    let mut studio = Studio::replayed([
        hook(&path, "SessionStart", started, json!({"source": "fork"})),
        hook(
            &path,
            "UserPromptSubmit",
            prompted,
            json!({"prompt": "A third prompt."}),
        ),
        hook(&path, "PreToolUse", prompted + 1_000, step),
    ]);
    // Read line by line as it grows, no copied reply shows at any point.
    let lines: Vec<&str> = FORK.lines().collect();
    for written in 1..=lines.len() {
        fs::write(&path, lines[..written].join("\n") + "\n").unwrap();
        let shown = follow(&mut studio);
        assert!(
            shown.iter().all(|r| r == "A third reply."),
            "{written}: {shown:?}"
        );
    }
    assert_eq!(follow(&mut studio), ["A third reply."]);
}
