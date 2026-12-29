//! Each hook entry names its agent, and the core reads a line by that name (#355; #320, Harnesses,
//! "Each hook entry names its agent"). A line with no name, written before, is read by its shape.

use crate::common::{base, with};
use serde_json::{Value, json};
use studio_core::{
    AgyDriftKind, CODEX_CAPABILITIES, COPILOT_CAPABILITIES, CURSOR_CAPABILITIES, Capabilities,
    QWEN_CAPABILITIES, State, Studio,
};

/// `log`'s lines, each with `studio_agent` set to `agent`, as the hook now writes them.
fn named(log: &str, agent: &str) -> Vec<String> {
    log.lines()
        .map(|line| {
            let mut event: Value = serde_json::from_str(line).unwrap();
            event["studio_agent"] = agent.into();
            event.to_string()
        })
        .collect()
}

/// What a replay makes of the sessions, which the line offsets left out of the saved form do not
/// change.
fn sessions(studio: &Studio) -> Value {
    serde_json::to_value(studio.sessions()).unwrap()
}

#[test]
fn a_named_claude_and_agy_log_replays_into_the_same_sessions() {
    let agy = crate::common::agy_run();
    for (log, agent) in [
        (
            include_str!("fixtures/subagent-run.jsonl").to_owned(),
            "claude",
        ),
        (
            include_str!("fixtures/checkpoint-day.jsonl").to_owned(),
            "claude",
        ),
        (agy, "agy"),
    ] {
        let before = Studio::replayed(log.lines());
        let after = Studio::replayed(named(&log, agent));

        assert!(!before.sessions().is_empty(), "{agent}");
        assert_eq!(sessions(&after), sessions(&before), "{agent}");
        assert!(after.agy_drift().is_empty(), "{:?}", after.agy_drift());
    }
}

#[test]
fn a_line_of_an_agent_plotkeeper_cannot_read_is_drift_not_claudes() {
    let line = with(
        base("s-1", "SessionStart", "/w", 1),
        json!({ "source": "startup", "studio_agent": "nobody" }),
    );
    let studio = Studio::replayed([line]);

    assert!(studio.session("s-1").is_none());
    let kinds: Vec<_> = studio.agy_drift().iter().map(|d| d.kind).collect();
    assert_eq!(kinds, [AgyDriftKind::Agent]);
}

#[test]
fn a_claude_shaped_line_named_agy_is_read_by_agys_parser() {
    let line = with(
        base("s-1", "SessionStart", "/w", 1),
        json!({ "source": "startup", "studio_agent": "agy" }),
    );
    let studio = Studio::replayed([line]);

    assert!(studio.session("s-1").is_none());
    let kinds: Vec<_> = studio.agy_drift().iter().map(|d| d.kind).collect();
    assert_eq!(kinds, [AgyDriftKind::HookEvent]);
}

/// Only agy's version comes from running it, and none of these agents' transcripts has one: their sessions ask for none.
#[test]
fn a_session_of_an_agent_with_no_version_to_ask_for_asks_for_none() {
    for (agent, run) in [
        ("codex", include_str!("fixtures/codex/run.jsonl")),
        ("copilot", include_str!("fixtures/copilot/run.jsonl")),
        ("cursor", include_str!("fixtures/cursor/run.jsonl")),
        ("qwen", include_str!("fixtures/qwen/run.jsonl")),
        ("opencode", include_str!("fixtures/opencode/run.jsonl")),
        ("cline", include_str!("fixtures/cline/run.jsonl")),
    ] {
        let mut studio = Studio::default();
        let asked = run
            .lines()
            .flat_map(|line| studio.apply(line))
            .filter(|o| matches!(o, studio_core::Output::Version { .. }))
            .count();
        assert_eq!(asked, 0, "{agent}");
    }
}

/// The four hook adapters' documented runs (`fixtures/<agent>/run.jsonl`), each with the id of its
/// first session, which runs two turns.
struct Adapter {
    agent: &'static str,
    run: &'static str,
    first: &'static str,
    capabilities: Capabilities,
}

fn adapters() -> [Adapter; 4] {
    [
        Adapter {
            agent: "codex",
            run: include_str!("fixtures/codex/run.jsonl"),
            first: "thr_7f3c2a",
            capabilities: CODEX_CAPABILITIES,
        },
        Adapter {
            agent: "qwen",
            run: include_str!("fixtures/qwen/run.jsonl"),
            first: "5c0e1f7a-2b3d-4e8f-9a10-b2c3d4e5f601",
            capabilities: QWEN_CAPABILITIES,
        },
        Adapter {
            agent: "cursor",
            run: include_str!("fixtures/cursor/run.jsonl"),
            first: "c7a1e2f0-3b4d-4c5e-9f60-1a2b3c4d5e6f",
            capabilities: CURSOR_CAPABILITIES,
        },
        Adapter {
            agent: "copilot",
            run: include_str!("fixtures/copilot/run.jsonl"),
            first: "cs-7a1f",
            capabilities: COPILOT_CAPABILITIES,
        },
    ]
}

#[test]
fn a_documented_run_replays_into_its_first_sessions_turns_and_tools() {
    let tools = |tools: &[(&'static str, usize)]| tools.to_vec();
    let rows = [
        (
            "codex",
            tools(&[("Bash", 0), ("apply_patch", 0), ("Bash", 1)]),
        ),
        (
            "qwen",
            tools(&[
                ("run_shell_command", 0),
                ("write_file", 0),
                ("run_shell_command", 1),
            ]),
        ),
        (
            "cursor",
            tools(&[("Read", 0), ("Write", 0), ("Shell", 1), ("Shell", 1)]),
        ),
        ("copilot", tools(&[("bash", 0), ("edit", 0), ("bash", 1)])),
    ];
    for adapter in adapters() {
        let studio = Studio::replayed(adapter.run.lines());
        let session = studio.session(adapter.first).expect(adapter.agent);

        assert_eq!(
            session.capabilities, adapter.capabilities,
            "{}",
            adapter.agent
        );
        assert_eq!(session.capabilities.agent, adapter.agent);
        let prompts: Vec<_> = session.turns.iter().map(|t| t.prompt.as_str()).collect();
        assert_eq!(
            prompts,
            ["Add a greeting to hello.txt", "Now run the tests"],
            "{}",
            adapter.agent
        );
        assert!(session.turns.iter().all(|t| t.ended_at.is_some()));
        assert_eq!(session.state, State::Ended, "{}", adapter.agent);
        let calls: Vec<_> = session
            .ledger
            .rows()
            .iter()
            .map(|r| (r.tool.as_str(), r.turn.unwrap()))
            .collect();
        let want = &rows.iter().find(|(a, _)| *a == adapter.agent).unwrap().1;
        assert_eq!(&calls, want, "{}", adapter.agent);
    }
}

/// A line the server writes itself for session `id`, shaped as Claude Code's lines are.
fn server_line(id: &str, name: &str, at: u64, fields: Value) -> String {
    let mut line = json!({ "session_id": id, "hook_event_name": name, "studio_received_ms": at });
    line.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    line.to_string()
}

#[test]
fn a_hook_agents_session_ended_by_the_process_check_or_interrupted_stays_its_agent() {
    // Each run up to its second turn's tool, before its own stop or end, then the server's lines
    // for an interrupt and for its gone process.
    for (adapter, cut, prompt_id) in adapters()
        .into_iter()
        .zip([(15, "turn_2"), (15, "p_2"), (11, "gen_2"), (14, "p_2")])
        .map(|(a, (cut, id))| (a, cut, id))
    {
        let lines: Vec<String> = adapter
            .run
            .lines()
            .take(cut)
            .map(ToString::to_string)
            .collect();
        let synthetic = [
            server_line(
                adapter.first,
                "StudioInterrupted",
                1_794_900_011_000,
                json!({ "prompt_id": prompt_id }),
            ),
            server_line(
                adapter.first,
                "SessionEnd",
                1_794_900_012_000,
                json!({ "reason": "process_gone" }),
            ),
        ];

        let mut live = Studio::replayed(&lines);
        for line in &synthetic {
            live.apply(line);
        }
        let mut all = lines.clone();
        all.extend(synthetic);
        let restarted = Studio::replayed(&all);
        for studio in [&live, &restarted] {
            let session = studio.session(adapter.first).unwrap();
            assert_eq!(session.state, State::Ended, "{}", adapter.agent);
            assert_eq!(
                session.capabilities, adapter.capabilities,
                "{}",
                adapter.agent
            );
        }
    }
}

#[test]
fn an_interrupt_or_an_aborted_stop_ends_its_turn() {
    // Codex's `Interrupt` and Cursor's aborted `stop`.
    for (agent, marker) in [("codex", "\"Interrupt\""), ("cursor", "\"aborted\"")] {
        let adapter = adapters().into_iter().find(|a| a.agent == agent).unwrap();
        let lines: Vec<&str> = adapter.run.lines().collect();
        let at = lines.iter().position(|l| l.contains(marker)).unwrap();

        let before = Studio::replayed(&lines[..at]);
        assert_eq!(
            before.session(adapter.first).unwrap().state,
            State::Running,
            "{agent}"
        );
        let after = Studio::replayed(&lines[..=at]);
        let session = after.session(adapter.first).unwrap();
        assert_ne!(session.state, State::Running, "{agent}");
        assert!(session.turns[1].ended_at.is_some(), "{agent}");
    }
}

/// The real lines `run`'s line numbers `numbered` name, in that order, each 1-based number with the
/// fields it is given set.
fn reordered(run: &str, numbered: &[(usize, Value)]) -> String {
    let lines: Vec<&str> = run.lines().collect();
    let line = |(n, fields): &(usize, Value)| {
        let mut line: Value = serde_json::from_str(lines[n - 1]).unwrap();
        let fields = fields.as_object().unwrap().clone();
        line.as_object_mut().unwrap().extend(fields);
        line.to_string()
    };
    numbered.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// Each row: an agent's run, its first session, the line count after which it asks Daniel (a permission
/// request, a notice, a question call's start) and the one after which it has moved on (that call's end). It
/// needs you from the line that asks, not before, until that end, whatever else ends meanwhile, and it is
/// no question card. Cline's, agy's and Copilot's
/// rows are real interactive runs (#862), their fixtures' headers in their own test files.
#[test]
fn a_permission_request_needs_you_until_its_call_ends() {
    let cline = include_str!("fixtures/cline/question.jsonl");
    let copilot = include_str!("fixtures/copilot/needs-you.jsonl");
    let mut rows: Vec<(&str, String, &str, usize, usize)> = adapters()
        .into_iter()
        .filter(|a| ["codex", "qwen"].contains(&a.agent))
        // The `PermissionRequest` of the file edit (the run's seventh line), then its result.
        .map(|a| (a.agent, a.run.to_owned(), a.first, 7, 9))
        .collect();
    // The `toolStarted` of `ask_question` (the fourth line), then its `afterTool` (the fifth).
    rows.push(("cline", cline.to_owned(), "1795948737001_dyjsm", 4, 5));
    // A batch (spec #853, Q9: Cline runs every `beforeTool` of a batch before any of its tools) whose
    // tools run in parallel (Cline's `toolExecution: "parallel"`): the question run's later
    // `read_files` call (its 11th to 13th lines) moved ahead of the question and retimed to it. Both
    // `beforeTool`s and both starts, the question's the sixth line; then the read ends first, which
    // leaves the question waiting, or still runs when the question ends.
    let at = |ms: u64| json!({ "studio_received_ms": ms });
    let none = || json!({});
    let starts = [
        (1, none()),
        (2, none()),
        (11, at(1_795_948_740_660)),
        (3, none()),
        (12, at(1_795_948_740_664)),
        (4, none()),
    ];
    let read_first = [(13, at(1_795_948_740_680)), (5, none())];
    let batch = |ends: &[(usize, Value)]| reordered(cline, &[&starts[..], ends].concat());
    let id = "1795948737001_dyjsm";
    rows.push((
        "cline batch, its read ending first",
        batch(&read_first),
        id,
        6,
        8,
    ));
    rows.push((
        "cline batch, its read running on",
        batch(&[(5, none())]),
        id,
        6,
        7,
    ));
    // The `ask_question` call's `PreToolUse` (the third line), then its `PostToolUse` (the fourth).
    let agy = include_str!("fixtures/agy/needs-you.jsonl");
    rows.push((
        "agy",
        agy.to_owned(),
        "7d165897-a34b-4f62-990f-ac90ffce0e25",
        3,
        4,
    ));
    // The `notification` (the fourth line), then the call's `postToolUse` (the fifth).
    let session = "c911f2a8-4814-404e-a41a-f3c0161af3ef";
    rows.push(("copilot", copilot.to_owned(), session, 4, 5));
    // A call Copilot refused first, which sends no `postToolUse`: the trial's refused `bash` (its
    // third line, `fixtures/copilot/trial.jsonl`) moved into this session before the asked call,
    // retimed; the notification is then the fifth line, the asked call's end the sixth.
    let refused = include_str!("fixtures/copilot/trial.jsonl").lines().nth(2);
    let mut refused: Value = serde_json::from_str(refused.unwrap()).unwrap();
    let fields = json!({ "sessionId": session, "cwd": "/Users/me/work/ask", "studio_pid": 2643,
        "studio_received_ms": 1_795_949_098_000_u64, "timestamp": 1_795_949_097_990_u64 });
    refused
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let mut asked: Vec<String> = copilot.lines().map(Into::into).collect();
    asked.insert(2, refused.to_string());
    rows.push((
        "copilot after a refused call",
        asked.join("\n"),
        session,
        5,
        6,
    ));
    for (agent, run, session, asks, moves) in rows {
        let lines: Vec<&str> = run.lines().collect();
        let replayed = |n: usize| Studio::replayed(&lines[..n]);
        let state_after = |n: usize| replayed(n).session(session).unwrap().state;
        assert_ne!(
            state_after(asks - 1),
            State::NeedsYou,
            "{agent}: before it asks"
        );
        for n in asks..moves {
            let asking = replayed(n);
            let asking = asking.session(session).unwrap();
            assert_eq!(asking.state, State::NeedsYou, "{agent}: after {n} lines");
            let expected = match asking.capabilities.agent {
                "cline" => studio_core::WaitingOn::Question {
                    text: Some("Which word should I put in a.txt in place of \"hello\"?".into()),
                },
                "agy" => studio_core::WaitingOn::Question {
                    text: Some("Which word should I put in a.txt?".into()),
                },
                _ => studio_core::WaitingOn::Permission,
            };
            assert_eq!(asking.asker.as_ref().unwrap().on, expected, "{agent}");
            assert!(asking.capabilities.asks, "{agent}");
            assert!(
                asking.questions.is_empty(),
                "{agent}: {:?}",
                asking.questions
            );
        }
        assert_eq!(state_after(moves), State::Running, "{agent}");
    }
}

/// An IDE-hosted session's pid is not recorded (#320, "IDE-hosted pids"), so a running one with no
/// event for a while goes idle ("idle?"), and the process check never ends it.
#[test]
fn an_ide_session_with_no_pid_goes_idle_and_is_never_ended_by_the_process_check() {
    // Each run's IDE session: its id, the line it is mid-turn at, the time of its last line and a
    // quiet period long enough to idle it.
    let rows = [
        (
            "cursor",
            "d81f9c3a-6e2b-47d0-8a15-0f9e8d7c6b5a",
            "What does this repo do?",
            1_794_800_003_500,
            24 * 60 * 60 * 1000,
        ),
        (
            "copilot",
            "vs-3c9e",
            "\"PreToolUse\"",
            1_794_700_005_500,
            2 * 60 * 60 * 1000,
        ),
    ];
    for (agent, id, marker, last, quiet) in rows {
        let adapter = adapters().into_iter().find(|a| a.agent == agent).unwrap();
        let lines: Vec<&str> = adapter.run.lines().collect();
        let at = lines.iter().position(|l| l.contains(marker)).unwrap();
        let mut studio = Studio::replayed(&lines[..=at]);
        let session = studio.session(id).unwrap();
        assert_eq!(session.pid, None, "{agent}");
        assert_eq!(session.state, State::Running, "{agent}");
        assert!(studio.gone(|_, _| false).iter().all(|g| g != id), "{agent}");

        studio.tick(last + quiet);
        assert_eq!(studio.session(id).unwrap().state, State::Idle, "{agent}");
        assert!(studio.gone(|_, _| false).iter().all(|g| g != id), "{agent}");
    }
}

/// What each agent whose hook line carries a context size (`context_tokens`) does with it, replayed
/// from a real run's lines: the session's context size is the count its last turn end carried, and a
/// turn end without one keeps the last count. A row is an agent, its run's lines, the names of the
/// lines that start and end a turn, the field that names the turn, the count, and the fields that
/// make a copy of the run's last counted line, placed right after it, count for nothing. Codex's hook
/// adds it to its turn end from the rollout's last `token_count` (#856); Cline's plugin sends each
/// request's on a line of its own, and the last top-level one counts: a subagent's request never sets
/// it (#859); the other agents' rows come with their tickets (spec #853).
#[test]
fn a_turn_ends_count_is_the_sessions_context_size_and_an_end_without_one_keeps_it() {
    let rows = [
        (
            "codex",
            include_str!("fixtures/codex/context/logged.jsonl"),
            ("UserPromptSubmit", "Stop", "turn_id"),
            17_563,
            None,
        ),
        (
            "cline",
            include_str!("fixtures/cline/batch.jsonl"),
            ("beforeRun", "afterRun", "run_id"),
            12_498,
            Some(
                json!({ "parent_agent_id": "agent_26ef", "agent_id": "agent_sub",
                "run_id": "run_sub", "input_tokens": 999_999 }),
            ),
        ),
        (
            "qwen",
            include_str!("fixtures/qwen/trial.jsonl"),
            ("UserPromptSubmit", "Stop", "prompt_id"),
            16_223,
            None,
        ),
    ];
    for (agent, run, (starts, ends, id), tokens, uncounted) in rows {
        let lines: Vec<Value> = run
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let count = |lines: &[Value]| {
            let studio = Studio::replayed(lines.iter().map(Value::to_string));
            let session = &studio.sessions()[0];
            assert!(session.capabilities.context, "{agent}");
            session.transcript.context.as_ref().map(|c| c.tokens)
        };
        assert_eq!(count(&lines), Some(tokens), "{agent}: the replayed run");

        if let Some(fields) = uncounted {
            let counted = |l: &Value| l["input_tokens"].is_u64() || l["context_tokens"].is_u64();
            let at = lines.iter().rposition(counted).unwrap();
            let mut line = lines[at].clone();
            let fields = fields.as_object().unwrap().clone();
            line.as_object_mut().unwrap().extend(fields);
            line["studio_received_ms"] = (line["studio_received_ms"].as_u64().unwrap() + 1).into();
            let mut other = lines.clone();
            other.insert(at + 1, line);
            assert_eq!(
                count(&other),
                Some(tokens),
                "{agent}: a line that counts for nothing"
            );
        }

        // A second turn that ends without a count.
        let turn_end = lines.iter().find(|l| l["hook_event_name"] == ends).unwrap();
        let at = turn_end["studio_received_ms"].as_u64().unwrap();
        let mut second = lines.clone();
        // Before the run's last line, unless that is the turn's end.
        let last = lines.last().unwrap()["hook_event_name"] == ends;
        for (offset, name) in [(1, starts), (2, ends)] {
            let mut line = lines
                .iter()
                .find(|l| l["hook_event_name"] == name)
                .unwrap()
                .clone();
            line["studio_received_ms"] = (at + offset).into();
            line[id] = "second-turn".into();
            // Qwen Code's count is its `input_tokens`, the others' `context_tokens`.
            let fields = line.as_object_mut().unwrap();
            fields.remove("context_tokens");
            fields.remove("input_tokens");
            second.insert(second.len() - usize::from(!last), line);
        }
        assert_eq!(
            count(&second),
            Some(tokens),
            "{agent}: an end without a count"
        );
    }
}
