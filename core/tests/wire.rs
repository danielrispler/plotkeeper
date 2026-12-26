//! The wire's agreement check (#246) for the core's types: sessions replayed from the fixtures, their checks, the
//! selection and a Claude subagent's log, written into `scripts/wire/core.ts` (`scripts/wire/samples.rs`). It sees only the
//! shapes these samples produce: an optional field no sample fills is not checked.

use crate::samples::{Sample, json, write};
use std::path::PathBuf;
use studio_core::{Anchor, AskFact, AskFacts, AskSection, CheckOutput, Studio};

/// The fixtures whose sessions are the samples: every log in `tests/fixtures/` but the two day-long ones, which would
/// make the file megabytes long.
fn logs() -> Vec<String> {
    const DAY_LONG: [&str; 2] = ["checkpoint-day.jsonl", "ordinary-tickets.jsonl"];
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut paths: Vec<PathBuf> = (std::fs::read_dir(dir).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .filter(|p| !DAY_LONG.iter().any(|day| p.ends_with(day)))
        .collect();
    paths.sort();
    let logs: Vec<String> = paths
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    assert!(logs.len() > 10, "the fixtures");
    logs
}

/// One anchor of each kind.
fn anchors() -> Vec<Anchor> {
    vec![
        Anchor::File {
            turn: 2,
            root: "/w/repo".into(),
            path: "src/new.rs".into(),
            from: Some("src/old.rs".into()),
        },
        Anchor::Check {
            agent: None,
            call: "toolu_1".into(),
        },
        Anchor::Subagent {
            agent: "a7e2c4f6".into(),
        },
        Anchor::Headline { turn: 3 },
        Anchor::Part {
            part: "core".into(),
            from: 1,
            to: 4,
        },
    ]
}

/// The recorded agy run, read from its brain folder.
fn agy() -> Studio {
    let run = crate::common::agy_run();
    Studio::replayed(run.lines())
}

/// A Claude session in `dir` with a subagent whose log, beside the session's transcript, holds a
/// prompt, a call, its result and a reply.
fn claude_subagent(dir: &std::path::Path) -> Studio {
    const AGENT: &str = "a7e2c4f6b8d0a1c3e";
    let logs = dir.join("s1/subagents");
    std::fs::create_dir_all(&logs).unwrap();
    let line = |kind: &str, content: serde_json::Value| {
        let message = serde_json::json!({ "role": kind, "content": content });
        serde_json::json!({ "type": kind, "agentId": AGENT, "sessionId": "s1", "isSidechain": true, "message": message,
            "timestamp": "2026-11-04T09:00:01.000Z" })
            .to_string()
    };
    let log = [
        line("user", serde_json::json!("Find the probe.")),
        line(
            "assistant",
            serde_json::json!([{ "type": "tool_use", "id": "c1", "name": "Read", "input": { "file_path": "/w/probe.rs" } }]),
        ),
        line(
            "user",
            serde_json::json!([{ "type": "tool_result", "tool_use_id": "c1", "content": "fn probe() {}" }]),
        ),
        line(
            "assistant",
            serde_json::json!([{ "type": "text", "text": "Found it." }]),
        ),
    ];
    std::fs::write(
        logs.join(format!("agent-{AGENT}.jsonl")),
        log.join("\n") + "\n",
    )
    .unwrap();
    let transcript = dir.join("s1.jsonl");
    let own = serde_json::json!({
        "session_id": "s1", "hook_event_name": "UserPromptSubmit", "cwd": "/w", "prompt": "Go.",
        "transcript_path": transcript, "studio_received_ms": 0,
    });
    let step = serde_json::json!({
        "session_id": "s1", "hook_event_name": "PreToolUse", "cwd": "/w", "agent_id": AGENT,
        "tool_name": "Read", "tool_use_id": "t0", "tool_input": { "file_path": "/w/probe.rs" },
        "transcript_path": transcript, "studio_received_ms": 1,
    });
    Studio::replayed([own.to_string(), step.to_string()])
}

// @law: wire-types-agree
#[test]
fn the_wire_samples_of_the_core_are_written_for_tsc() {
    let mut studios: Vec<Studio> = logs()
        .iter()
        .map(|log| Studio::replayed(log.lines()))
        .collect();
    studios.push(agy());
    // An open question fills both optional asker fields (#1434).
    studios.push(Studio::replayed(
        include_str!("fixtures/ask-then-plan.jsonl").lines().take(2),
    ));
    let dir = tempfile::tempdir().unwrap();
    studios.push(claude_subagent(dir.path()));
    // A session that knows its terminal, inside Herdr.app (spec #873).
    let terminal =
        serde_json::json!({ "bundle": "dev.herdr.app", "program": "ghostty", "herdr": "t10y" });
    let line = serde_json::json!({
        "session_id": "s2", "hook_event_name": "SessionStart", "cwd": "/w", "source": "startup",
        "studio_terminal": terminal, "studio_received_ms": 0,
    });
    studios.push(Studio::replayed([line.to_string()]));
    // A session in a triage (spec #967).
    let line = serde_json::json!({
        "session_id": "s3", "hook_event_name": "UserPromptSubmit", "cwd": "/w", "prompt": "/triage 935",
        "studio_received_ms": 0,
    });
    studios.push(Studio::replayed([line.to_string()]));
    let mut samples: Vec<Sample> = Vec::new();
    for studio in &mut studios {
        let ids: Vec<String> = studio
            .sessions()
            .iter()
            .map(|s| s.agent.id.clone())
            .collect();
        for id in &ids {
            let session = studio.session(id).unwrap();
            let sent = json(session);
            // A turn's check, with its last run's two fields, and the same check as stored facts hold it, whole (#1436).
            for turn in sent["turns"].as_array().unwrap() {
                let checks = turn["checks"].as_array().unwrap();
                samples.extend(checks.iter().map(|c| ("TurnCheck", c.clone())));
            }
            samples.push(("Session", sent));
            // Where its own agent and its subagents are (spec #1556).
            let agents = session.agents.iter().map(|a| &a.agent);
            let touches = agents
                .chain([&session.agent])
                .filter_map(|a| a.last_touch.as_ref());
            samples.extend(touches.map(|t| ("Touch", json(t))));
            for check in session.turns.iter().flat_map(|t| &t.checks) {
                samples.push(("Check", json(check)));
            }
            // The selection with no subagent opened, then with each opened in turn.
            studio.select(id);
            samples.push(("Selection", json(studio.selection())));
            let agents: Vec<String> = studio
                .session(id)
                .unwrap()
                .agents
                .iter()
                .map(|a| a.agent.id.clone())
                .collect();
            for agent in &agents {
                studio.open(agent);
                samples.push(("Selection", json(studio.selection())));
                if let Some(log) = studio.subagent_log(id, agent, 0) {
                    samples.push(("SubagentLog", json(log)));
                }
            }
        }
    }
    // A check's output and Ask's facts, as `check_output` and `ask_facts` send them.
    for exit_code in [Some(1), None] {
        let tail = "error: 1 test failed".into();
        samples.push(("CheckOutput", json(CheckOutput { exit_code, tail })));
    }
    let facts = AskFacts {
        sections: vec![AskSection {
            label: "Edits".into(),
            facts: vec![
                AskFact {
                    at: Some(1_761_743_990_000),
                    text: "Edited src/lib.rs".into(),
                },
                AskFact {
                    at: None,
                    text: "3 lines added".into(),
                },
            ],
        }],
    };
    samples.push(("Facts", json(facts)));
    // Every kind of thing Ask is opened on, as the page sends it to `ask_facts` and `ask_anchor` (#1025).
    samples.extend(anchors().into_iter().map(|a| ("Anchor", json(a))));
    let types = [
        "Session",
        "Selection",
        "Check",
        "TurnCheck",
        "Touch",
        "SubagentLog",
        "CheckOutput",
        "Facts",
        "Anchor",
    ];
    write(env!("CARGO_MANIFEST_DIR"), "core", &types, &samples);
}
