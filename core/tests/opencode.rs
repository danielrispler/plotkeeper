//! The OpenCode adapter (#370; spec #320, Harnesses): the lines plotkeeper's OpenCode plugin
//! (`plugin-opencode/plotkeeper.js`) appends, replayed into sessions, turns and tools.
//!
//! `fixtures/opencode/run.jsonl` is a real run, recorded on 2026-11-27 with OpenCode 2.4.1 and its
//! free `opencode/big-pickle` model: the plugin, rendered into two projects' `.opencode/plugins/`,
//! ran this checkout's `plotkeeper-hook` with a scratch home. Two sessions ran at once in two
//! folders. In `hello`, a first turn read, wrote and ran two commands, one failing; a second turn,
//! by `opencode run -s`, started a background subagent that read a file, whose result woke the
//! session for a turn of its own. In `other`, a rule asked before any
//! shell command (`--auto` approved it). The scratch folders' path is replaced by `/Users/me/work`.
//! It was recorded before #718, so its spawn's end names no child.

use crate::common;
use serde_json::{Value, json};
use studio_core::{OPENCODE_CAPABILITIES, Outcome, Parent, State, Status, Studio};

const RUN: &str = include_str!("fixtures/opencode/run.jsonl");
const HELLO: &str = "ses_de5fa80f2ffeXThZwnlgn61UPk";
const OTHER: &str = "ses_de5fa80f3ffekjMj5xJv5CPObP";

fn fixture() -> Vec<&'static str> {
    RUN.lines().collect()
}

/// The tool and turn of each call of session `id`, in order.
fn calls(studio: &Studio, id: &str) -> Vec<(String, String, Option<usize>)> {
    let session = studio.session(id).unwrap();
    let rows = session.ledger.rows().iter();
    rows.map(|r| (r.call.clone(), r.tool.clone(), r.turn))
        .collect()
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn the_recorded_run_replays_into_its_sessions_turns_and_tools() {
    let studio = Studio::replayed(fixture());

    let hello = studio.session(HELLO).expect("the hello session");
    assert_eq!(hello.capabilities, OPENCODE_CAPABILITIES);
    assert_eq!(hello.capabilities.agent, "opencode");
    assert_eq!(hello.model.as_deref(), Some("big-pickle"));
    assert_eq!(hello.pid, None);
    let prompts: Vec<_> = hello.turns.iter().map(|t| t.prompt.as_str()).collect();
    assert_eq!(prompts.len(), 3);
    assert!(prompts[0].starts_with("Read hello.txt"), "{prompts:?}");
    assert!(
        prompts[1].starts_with("Use the subagent tool"),
        "{prompts:?}"
    );
    // The turn the subagent's result woke. The plugin before #718 did not send the spawn's child, so
    // the child is unattached and named by its id.
    assert_eq!(prompts[2], "worker ses_d returned");
    let messages: Vec<_> = hello.turns.iter().map(|t| t.message.as_deref()).collect();
    assert_eq!(
        messages,
        [
            Some(
                "I updated hello.txt to 'hello, world', confirmed it with cat, and the ls command failed as expected."
            ),
            Some("I've launched the subagent; I'll report the first line once it finishes."),
            Some("# Other"),
        ]
    );
    assert!(hello.turns.iter().all(|t| t.ended_at.is_some()));
    assert_eq!(hello.state, State::YourTurn);
    // The plugin before #719 sent no context size.
    assert_eq!(hello.transcript.context, None);
    let id = |s: &str| format!("chatcmpl-tool-{s}");
    assert_eq!(
        calls(&studio, HELLO),
        [
            (id("bdc61c68a0b20e8d"), "read".into(), Some(0)),
            (id("91d1c5c4edfc168b"), "write".into(), Some(0)),
            (id("a44a13ff386275fd"), "shell".into(), Some(0)),
            (id("a193a0a15e56efb7"), "shell".into(), Some(0)),
            (id("a21c0e2f6994fb35"), "subagent".into(), Some(1)),
            // The subagent's call, under the session that spawned it.
            (id("bea84a086f0fa20c"), "read".into(), Some(1)),
        ]
    );
    let write = hello.ledger.row(None, &id("91d1c5c4edfc168b")).unwrap();
    assert_eq!(
        write.file.as_deref(),
        Some("/Users/me/work/hello/hello.txt")
    );
    assert_eq!(write.outcome, Some(Outcome::Succeeded));
    let cat = hello.ledger.row(None, &id("a44a13ff386275fd")).unwrap();
    assert_eq!(cat.command.as_deref(), Some("cat hello.txt"));
    assert_eq!(cat.outcome, Some(Outcome::Succeeded));
    let ls = hello.ledger.row(None, &id("a193a0a15e56efb7")).unwrap();
    assert_eq!(ls.outcome, Some(Outcome::Failed { exit_code: Some(1) }));

    let other = studio.session(OTHER).expect("the other session");
    assert_eq!(other.capabilities, OPENCODE_CAPABILITIES);
    assert_eq!(other.turns.len(), 1);
    assert_eq!(
        other.turns[0].message.as_deref(),
        Some("The command printed `hi`.")
    );
    assert_eq!(other.state, State::YourTurn);
    assert_eq!(
        calls(&studio, OTHER),
        [(id("80fcdaa1553f80f9"), "shell".into(), Some(0))]
    );
    assert!(studio.agy_drift().is_empty(), "{:?}", studio.agy_drift());
}

#[test]
fn a_permission_ask_needs_you_until_its_call_ends() {
    let lines = fixture();
    let state_after = |n: usize| {
        let studio = Studio::replayed(&lines[..n]);
        studio.session(OTHER).unwrap().state
    };
    // The `permission.asked` of `echo hi`, which came before its call's start, then its result.
    assert_eq!(state_after(5), State::NeedsYou);
    assert_eq!(state_after(6), State::NeedsYou);
    assert_eq!(state_after(7), State::Running);
}

/// `fixtures/opencode/asks.jsonl`, a second real run (2026-11-27, OpenCode 2.4.1), where rules asked
/// before every edit and shell command: OpenCode asks a `write` call's permission as action `edit`,
/// so the plugin sends the ask with its call's own tool and input, by which it is the call's.
#[test]
fn each_ask_of_a_write_or_a_command_needs_you_until_its_own_call_ends() {
    let lines: Vec<_> = include_str!("fixtures/opencode/asks.jsonl")
        .lines()
        .collect();
    let state_after = |n: usize| {
        let studio = Studio::replayed(&lines[..n]);
        let session = studio.session("ses_de5e2b218ffezl2tnMweO2Le0q").unwrap();
        session.state
    };
    let states: Vec<_> = (4..=9).map(state_after).collect();
    use State::{NeedsYou, Running};
    assert_eq!(
        states,
        [Running, NeedsYou, Running, Running, NeedsYou, Running]
    );
    assert_eq!(state_after(lines.len()), State::YourTurn);
}

#[test]
fn an_event_the_adapter_does_not_map_is_no_drift() {
    let mut lines: Vec<String> = fixture().iter().map(ToString::to_string).collect();
    lines.insert(
        2,
        json!({
            "session_id": HELLO, "cwd": "/Users/me/work/hello", "hook_event_name": "session.compacted",
            "studio_agent": "opencode", "studio_received_ms": 1_795_732_713_000u64,
        })
        .to_string(),
    );
    let studio = Studio::replayed(&lines);
    assert_eq!(studio.session(HELLO).unwrap().state, State::YourTurn);
    assert!(studio.agy_drift().is_empty(), "{:?}", studio.agy_drift());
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
fn an_opencode_session_ended_by_the_server_stays_opencode() {
    let lines: Vec<String> = fixture()[..12].iter().map(ToString::to_string).collect();
    let synthetic = [server_line(
        HELLO,
        "SessionEnd",
        1_795_732_721_000,
        json!({ "reason": "process_gone" }),
    )];
    let mut live = Studio::replayed(&lines);
    for line in &synthetic {
        live.apply(line);
    }
    let mut all = lines.clone();
    all.extend(synthetic);
    let restarted = Studio::replayed(&all);
    for studio in [&live, &restarted] {
        let session = studio.session(HELLO).unwrap();
        assert_eq!(session.state, State::Ended);
        assert_eq!(session.capabilities, OPENCODE_CAPABILITIES);
    }
}

#[test]
fn an_opencode_session_ended_stale_stays_opencode_and_its_next_prompt_revives_it() {
    let lines: Vec<String> = fixture()[..12].iter().map(ToString::to_string).collect();
    let end = server_line(
        HELLO,
        "SessionEnd",
        1_795_732_721_000 + 25 * 60 * 60 * 1000,
        json!({ "reason": "stale" }),
    );
    // OpenCode sends no `SessionStart`: its next `session.prompt` is all that revives the session.
    let prompt = server_line(
        HELLO,
        "session.prompt",
        1_795_732_721_000 + 26 * 60 * 60 * 1000,
        json!({ "cwd": "/Users/me/work/hello", "prompt": "Again.", "prompt_id": "msg_next", "studio_agent": "opencode" }),
    );
    let mut live = Studio::replayed(&lines);
    live.apply(&end);
    let mut all = lines.clone();
    all.push(end);
    let restarted = Studio::replayed(&all);
    for studio in [&live, &restarted] {
        let session = studio.session(HELLO).unwrap();
        assert_eq!(session.state, State::Ended);
        assert_eq!(session.capabilities, OPENCODE_CAPABILITIES);
    }
    live.apply(&prompt);
    all.push(prompt);
    let restarted = Studio::replayed(&all);
    for studio in [&live, &restarted] {
        let session = studio.session(HELLO).unwrap();
        assert_eq!(session.state, State::Running);
        assert_eq!(session.capabilities, OPENCODE_CAPABILITIES);
    }
}

/// `fixtures/opencode/subagent.jsonl`, a real run (2026-11-27, OpenCode 2.4.1's service) of the
/// plugin since #718: one turn started a background subagent that read a file, and its result woke
/// the session for a turn of its own.
#[test]
fn a_background_subagent_replays_as_its_sessions_subagent_with_its_calls_and_reply() {
    let lines: Vec<_> = include_str!("fixtures/opencode/subagent.jsonl")
        .lines()
        .collect();
    let studio = Studio::replayed(&lines);
    let session = studio.session("ses_de36d8bc3ffeKHlJcfIDXNryLS").unwrap();
    let child = "ses_de36d7ee3ffesJGKi1dM4DiGOK";

    let [agent] = session.agents.as_slice() else {
        panic!("one subagent: {:?}", session.agents);
    };
    assert_eq!(agent.agent.id, child);
    assert_eq!(agent.parent, Parent::Session);
    assert_eq!(agent.name, "Read README first line");
    assert_eq!(agent.agent_type.as_deref(), Some("general"));
    assert_eq!(agent.turn, Some(0));
    assert_eq!(agent.status, Status::Completed);
    assert_eq!(agent.result.as_deref(), Some("# Hello"));
    assert!(session.capabilities.replies);

    let rows: Vec<_> = (session.ledger.rows().iter())
        .map(|r| (r.tool.as_str(), r.agent.as_deref()))
        .collect();
    assert_eq!(rows, [("subagent", None), ("read", Some(child))]);

    let prompts: Vec<_> = session.turns.iter().map(|t| t.prompt.as_str()).collect();
    assert_eq!(prompts[1], "worker Read README first line returned");
    let messages: Vec<_> = session.turns.iter().map(|t| t.message.as_deref()).collect();
    assert_eq!(
        messages,
        [
            Some(
                "I've started the subagent to read `README.md`. I'll report the first line once it returns."
            ),
            Some("# Hello"),
        ]
    );
    assert_eq!(session.model.as_deref(), Some("big-pickle"));
    assert_eq!(session.state, State::YourTurn);
}

/// The first turn of `hello` in `fixtures/opencode/run.jsonl` wrote `hello.txt`, by a path relative
/// to the session's folder: taken live with the trees the hook records for it (#717), the turn lists
/// the file, as a Codex or Cursor turn does. Its reply is one short sentence, which asks no summary.
#[test]
fn an_opencode_turn_that_writes_a_file_by_a_relative_path_lists_it() {
    let mut turn = Vec::new();
    for line in RUN.lines().filter(|l| l.contains(HELLO)) {
        turn.push(line);
        if line.contains("session.execution.succeeded") {
            break;
        }
    }
    let (listed, carried) = common::trial_files(
        &turn.join("\n"),
        ("session.prompt", "session.execution.succeeded"),
        ("/Users/me/work/hello", &["hello.txt"]),
    );
    assert_eq!(listed, ["hello.txt"]);
    assert_eq!(carried, None);
}

/// The log the hook writes when a session's lines reach it out of order (#744): it appends them in
/// the order it took them, and marks late those of a turn already past. Here turn 0's call and end
/// land after turn 1's prompt, turn 1's end after the wake-up that starts turn 2, and a wake-up sent
/// before turn 2 began after them. A late end ends no turn, a late call is the previous turn's, a late
/// start starts none, and the wake-up ends turn 1 and starts its own, so each turn keeps its own start
/// and end trees.
#[test]
fn opencode_lines_the_hook_took_late_end_no_turn_and_their_calls_are_the_turn_befores() {
    let root = "/Users/me/work/hello";
    let at = std::cell::Cell::new(1_795_732_713_000u64);
    let line = |name: &str, sent: u64, fields: Value| {
        at.set(at.get() + 10);
        let mut line = json!({
            "session_id": HELLO, "cwd": root, "hook_event_name": name, "sent_ms": sent,
            "studio_agent": "opencode", "studio_received_ms": at.get(),
        });
        line.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        line.to_string()
    };
    let write = json!({ "tool_name": "write", "tool_use_id": "call_0", "tool_input": { "path": "f0.txt" } });
    let late = |mut fields: Value| {
        fields["studio_late"] = true.into();
        fields
    };
    let lines = [
        line(
            "session.prompt",
            10,
            json!({ "prompt_id": "msg_0", "studio_turn_start": { root: "t0" } }),
        ),
        line(
            "session.prompt",
            110,
            json!({ "prompt_id": "msg_1", "studio_turn_end": { root: "t1" }, "studio_turn_start": { root: "t1" } }),
        ),
        line("tool.execute.before", 20, late(write.clone())),
        line("tool.execute.after", 30, late(write)),
        line(
            "session.execution.succeeded",
            40,
            late(json!({ "last_assistant_message": "Turn 0's reply." })),
        ),
        line(
            "session.execution.started",
            210,
            json!({ "studio_turn_end": { root: "t2" }, "studio_turn_start": { root: "t2" } }),
        ),
        line("session.execution.succeeded", 140, late(json!({}))),
        line("session.execution.started", 200, late(json!({}))),
        line(
            "session.execution.succeeded",
            240,
            json!({ "studio_turn_end": { root: "t3" } }),
        ),
    ];
    let studio = Studio::replayed(&lines);

    let trees: Vec<_> = (0..3)
        .map(|turn| studio.turn_trees(HELLO, turn, root))
        .collect();
    let tree = |start: &str, end: &str| Some((start.into(), Some(end.into())));
    assert_eq!(
        trees,
        [tree("t0", "t1"), tree("t1", "t2"), tree("t2", "t3")]
    );
    assert_eq!(studio.session(HELLO).unwrap().turns.len(), 3);
    assert_eq!(
        calls(&studio, HELLO),
        [("call_0".into(), "write".into(), Some(0))]
    );
}

/// A top-level turn's end carries its latest step's input tokens (`context_tokens`, #719), which are
/// the session's context size. An end without the field (a turn that ended before any step did, or
/// the plugin before #719), a subagent's run's end and a late end leave it as it was.
#[test]
fn a_turn_ends_count_is_the_sessions_context_size_and_an_end_without_one_keeps_it() {
    let line = |name: &str, at: u64, mut fields: Value| {
        fields["cwd"] = "/Users/me/work/hello".into();
        fields["studio_agent"] = OPENCODE_CAPABILITIES.agent.into();
        server_line(HELLO, name, at, fields)
    };
    let prompt = |at: u64| {
        line(
            "session.prompt",
            at,
            json!({ "prompt_id": format!("msg_{at}") }),
        )
    };
    let end = |at: u64, fields: Value| line("session.execution.succeeded", at, fields);
    let first = [prompt(10), end(20, json!({ "context_tokens": 12_091 }))];
    let cases = [
        (
            "a later end's count",
            vec![prompt(30), end(40, json!({ "context_tokens": 13_000 }))],
            13_000,
        ),
        (
            "an end without a count",
            vec![prompt(30), end(40, json!({}))],
            12_091,
        ),
        (
            "a subagent's end",
            vec![
                prompt(30),
                end(
                    40,
                    json!({ "subagent_session_id": "ses_child", "context_tokens": 99 }),
                ),
            ],
            12_091,
        ),
        (
            "a late end",
            vec![
                prompt(30),
                end(40, json!({ "studio_late": true, "context_tokens": 99 })),
            ],
            12_091,
        ),
    ];
    for (case, then, tokens) in cases {
        let lines: Vec<_> = first.iter().cloned().chain(then).collect();
        let studio = Studio::replayed(&lines);
        let context = studio.session(HELLO).unwrap().transcript.context.clone();
        assert_eq!(context.map(|c| c.tokens), Some(tokens), "{case}");
    }
}

/// `fixtures/opencode/context.jsonl`, a real run (2026-11-28, OpenCode 2.4.2's service) of the
/// plugin since #719: a first turn read, wrote and ran a command; a second, by `opencode run -s`,
/// started a background subagent that read a file, whose result woke the session. A scratch plugin
/// beside it logged each `session.step.ended`, whose `input + cache.read + cache.write` was 11,215,
/// 11,516 and 11,689 at the session's three turn ends, and 10,180 and 10,239 at its subagent's steps.
/// The session's context size is its last top-level step's, from each turn's end; its subagent's
/// steps never set it, as its run's end carries no count.
#[test]
fn an_opencode_sessions_context_size_is_its_last_top_level_steps_input_tokens() {
    let lines: Vec<_> = include_str!("fixtures/opencode/context.jsonl")
        .lines()
        .collect();
    let id = "ses_de0180feeffehT93YWrZ2rP3WY";
    let tokens_after = |n: usize| {
        let studio = Studio::replayed(&lines[..n]);
        let session = studio.session(id).unwrap();
        session.transcript.context.as_ref().map(|c| c.tokens)
    };
    // Each turn's end, the subagent's run's end, the wake-up's start and its end.
    let tokens: Vec<_> = [7, 8, 12, 15, 16, 17].map(tokens_after).into();
    assert_eq!(
        tokens,
        [
            None,
            Some(11_215),
            Some(11_516),
            Some(11_516),
            Some(11_516),
            Some(11_689)
        ]
    );
    let studio = Studio::replayed(&lines);
    let session = studio.session(id).unwrap();
    assert!(session.capabilities.context);
    assert_eq!(session.turns.len(), 3);
    assert_eq!(session.agents.len(), 1);
    assert_eq!(session.state, State::YourTurn);
}

/// A line of `HELLO`'s, sent and received at `at`.
fn hello(name: &str, at: u64, fields: Value) -> String {
    let mut line = json!({
        "session_id": HELLO, "cwd": "/Users/me/work/hello", "hook_event_name": name, "sent_ms": at,
        "studio_agent": "opencode", "studio_received_ms": at,
    });
    line.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    line.to_string()
}

/// The `reported` of a line of the plugin since #779: each child with OpenCode's `state`.
fn reported(pairs: &[(&str, &str)]) -> Value {
    let each = pairs
        .iter()
        .map(|(child, state)| json!({ "subagent_session_id": child, "state": state }));
    json!({ "reported": Value::Array(each.collect()) })
}

/// The end of `HELLO`'s turn, or of subagent `child`'s run, at `at`.
fn run_end(at: u64, child: Option<&str>) -> String {
    let mut fields = json!({ "last_assistant_message": "Done." });
    if let Some(child) = child {
        fields["subagent_session_id"] = child.into();
    }
    hello("session.execution.succeeded", at, fields)
}

/// A turn of `HELLO`'s that spawns two background subagents, A (`ses_aaaaa`) and B (`ses_bbbbb`),
/// each of which then reads a file, A last.
fn two_children() -> Vec<String> {
    let spawn = |at: u64, call: &str, child: &str, description: &str| {
        let input = json!({ "description": description, "prompt": "Go.", "agent": "general" });
        let call = json!({ "tool_name": "subagent", "tool_use_id": call, "tool_input": input });
        let mut ended = call.clone();
        ended["status"] = "completed".into();
        ended["spawned_session_id"] = child.into();
        [
            hello("tool.execute.before", at, call),
            hello("tool.execute.after", at + 5, ended),
        ]
    };
    let read = |at: u64, child: &str| {
        let fields = json!({ "tool_name": "read", "tool_use_id": format!("read-{child}"), "tool_input": { "path": "f" }, "subagent_session_id": child });
        hello("tool.execute.before", at, fields)
    };
    let prompt = json!({ "prompt_id": "msg_0", "prompt": "Spawn two." });
    let mut lines = vec![hello("session.prompt", 100, prompt)];
    lines.extend(spawn(110, "call_a", "ses_aaaaa", "A"));
    lines.extend(spawn(130, "call_b", "ses_bbbbb", "B"));
    lines.extend([
        run_end(150, None),
        read(200, "ses_bbbbb"),
        read(300, "ses_aaaaa"),
    ]);
    lines
}

/// What a wake-up's turn took (#779): the plugin sends with a wake-up the subagent results its turn
/// took before its first step (`reported`, each child with OpenCode's `state`), and a result
/// delivered into a running turn on a line of its own (`session.inbox.delivered`). Two children,
/// A and B, run in the background; A has the latest event, and both children's end lines land
/// after the wake-up. A turn names, in delivery order, every child whose result it took, and each
/// such child ends with its result's status, whatever its status-less end says.
#[test]
fn a_wake_up_names_the_subagents_whose_results_its_turn_took_and_each_ends_with_its_status() {
    let (a, b) = ("ses_aaaaa", "ses_bbbbb");
    let wake = |pairs: Option<&[(&str, &str)]>| {
        let fields = pairs.map_or(json!({}), reported);
        hello("session.execution.started", 900, fields)
    };
    let prompt = hello(
        "session.prompt",
        900,
        json!({ "prompt_id": "msg_1", "prompt": "And now?" }),
    );
    let delivered = |pairs: &[(&str, &str)]| hello("session.inbox.delivered", 950, reported(pairs));
    let late_wake = |pairs: &[(&str, &str)]| {
        let mut fields = reported(pairs);
        fields["studio_late"] = true.into();
        hello("session.execution.started", 850, fields)
    };
    let completed = Status::Completed;
    let failed = Status::Ended("failed".into());
    let interrupted = Status::Ended("interrupted".into());
    // Each case: the lines after the two children's, its turn's label and whether it is a
    // wake-up's, and how A and B end.
    #[rustfmt::skip]
    let cases = [
        ("B's result alone names B, though A has the latest event",
            vec![wake(Some(&[(b, "completed")]))], "worker B returned", true, [completed.clone(), completed.clone()]),
        ("two results name both, each child ending with its own status",
            vec![wake(Some(&[(a, "error"), (b, "cancelled")]))], "workers A and B returned", true, [failed.clone(), interrupted.clone()]),
        ("a result that joins the running wake-up names its child after the first",
            vec![wake(Some(&[(b, "completed")])), delivered(&[(a, "error")])], "workers B and A returned", true, [failed.clone(), completed.clone()]),
        ("a wake-up whose turn took no subagent's result, as a shell job's, names none",
            vec![wake(Some(&[]))], "background job returned", true, [completed.clone(), completed.clone()]),
        ("a log from before #779 names the child with the latest event, and its children end completed",
            vec![wake(None)], "worker A returned", true, [completed.clone(), completed.clone()]),
        ("a result delivered into a turn Daniel prompted ends its child and leaves his prompt",
            vec![prompt, delivered(&[(a, "cancelled")])], "And now?", false, [interrupted.clone(), completed.clone()]),
        ("a result after its child's end, OpenCode's own order, still ends it with its status",
            vec![run_end(800, Some(b)), wake(Some(&[(b, "error")]))], "worker B returned", true, [completed.clone(), failed.clone()]),
        ("a wake-up the hook took late ends its child but leaves the running wake-up's name",
            vec![wake(Some(&[(b, "completed")])), late_wake(&[(a, "error")])], "worker B returned", true, [failed.clone(), completed.clone()]),
    ];
    for (case, after, label, wake_up, statuses) in cases {
        let mut lines = two_children();
        lines.extend(after);
        lines.extend([
            run_end(1000, Some(b)),
            run_end(1010, Some(a)),
            run_end(1100, None),
        ]);
        let studio = Studio::replayed(&lines);
        let session = studio.session(HELLO).unwrap();

        let turn = &session.turns[1];
        assert_eq!(
            (turn.prompt.as_str(), turn.wake_up),
            (label, wake_up),
            "{case}"
        );
        let status = |id: &str| {
            let agent = session.agents.iter().find(|s| s.agent.id == id).unwrap();
            agent.status.clone()
        };
        assert_eq!([status(a), status(b)], statuses, "{case}");
        assert_eq!(session.turns.len(), 2, "{case}");
        let row = wake_up.then(|| label.to_owned());
        assert_eq!(session.returned, row, "{case}: the row's name");
    }
}
