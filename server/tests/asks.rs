//! The asks pass (#892): it removes an ask once the core saw its call's block open and then close, so the answer hook
//! ends a wait the terminal answered, and keeps every other ask. And Ask's `[why?]` on a part (#1025): the shell resolves the part to
//! its files with the map's placement, which core has none of.

use serde_json::{Value, json};
use studio_core::Studio;
use studio_hook::answer;

const SESSION: &str = "s1";

/// A hook line of `SESSION`, `name` at `at`, with `extra`'s fields.
fn line(name: &str, at: u64, extra: Value) -> String {
    let mut line = json!({ "session_id": SESSION, "hook_event_name": name, "cwd": "/",
        "studio_received_ms": at });
    let fields = extra.as_object().unwrap().clone();
    line.as_object_mut().unwrap().extend(fields);
    line.to_string()
}

fn plan() -> (&'static str, Value) {
    ("ExitPlanMode", json!({ "plan": "# Plan\n\nDo it." }))
}

fn question() -> (&'static str, Value) {
    let questions = json!([{ "question": "Which base?", "options": [] }]);
    ("AskUserQuestion", json!({ "questions": questions }))
}

fn bash() -> (&'static str, Value) {
    ("Bash", json!({ "command": "npm run check" }))
}

/// An edit of a secret-named file that puts `text` in it, with the input the log and the ask keep.
fn secret_edit(text: &str) -> (&'static str, Value) {
    let mut call = json!({ "tool_name": "Edit", "tool_input": {
        "file_path": "/w/.env.local", "old_string": "KEY=", "new_string": text } });
    assert!(studio_hook::secrets::leave_out_contents(&mut call));
    ("Edit", call["tool_input"].take())
}

/// The call `id` to `call`'s tool starts at `at`: its `PreToolUse`, which opens a plan's or a question's block.
fn starts(call: (&str, Value), id: &str, at: u64) -> String {
    let (tool, input) = call;
    let fields = json!({ "tool_name": tool, "tool_use_id": id, "tool_input": input });
    line("PreToolUse", at, fields)
}

/// Claude Code asks for `call`'s permission at `at`, which opens any other tool's block.
fn asks_permission(call: (&str, Value), at: u64) -> String {
    let (tool, input) = call;
    line(
        "PermissionRequest",
        at,
        json!({ "tool_name": tool, "tool_input": input }),
    )
}

/// The call `id` to `call`'s tool ends at `at`: its `PostToolUse`.
fn ends(call: (&str, Value), id: &str, at: u64) -> String {
    let (tool, input) = call;
    let fields = json!({ "tool_name": tool, "tool_use_id": id, "tool_input": input,
        "tool_response": {} });
    line("PostToolUse", at, fields)
}

/// The answer hook's ask `nonce` on `call`, written at `at`.
fn ask(nonce: &'static str, call: (&str, Value), at: u64) -> (&'static str, Value) {
    let (tool, input) = call;
    let ask = json!({ "nonce": nonce, "hook_event_name": "PermissionRequest", "tool_name": tool,
        "tool_input": input, "agent_id": null, "asked_ms": at });
    (nonce, ask)
}

/// A case: its lines, read before the pass, its asks and the nonces with an answer file beside them; the pass leaves the
/// asks `kept` and the answers `answers_kept`, and removes the others: an answer whose ask is gone has no hook to take it.
struct Case {
    name: &'static str,
    lines: Vec<String>,
    asks: Vec<(&'static str, Value)>,
    kept: Vec<&'static str>,
    answered: Vec<&'static str>,
    answers_kept: Vec<&'static str>,
}

/// A case with no answer files.
fn case(
    name: &'static str,
    lines: Vec<String>,
    asks: Vec<(&'static str, Value)>,
    kept: Vec<&'static str>,
) -> Case {
    Case {
        name,
        lines,
        asks,
        kept,
        answered: vec![],
        answers_kept: vec![],
    }
}

fn cases() -> Vec<Case> {
    vec![
        case(
            "a plan answered in the terminal",
            vec![starts(plan(), "p1", 2_000), ends(plan(), "p1", 5_000)],
            vec![ask("n1", plan(), 2_100)],
            vec![],
        ),
        case(
            "a plan that waits",
            vec![starts(plan(), "p1", 2_000)],
            vec![ask("n1", plan(), 2_100)],
            vec!["n1"],
        ),
        case(
            "a plan whose PreToolUse, from an async hook, has not landed",
            vec![],
            vec![ask("n1", plan(), 2_100)],
            vec!["n1"],
        ),
        case(
            "a plan whose turn ended",
            vec![starts(plan(), "p1", 2_000), line("Stop", 5_000, json!({}))],
            vec![ask("n1", plan(), 2_100)],
            vec![],
        ),
        case(
            "a permission answered in the terminal",
            vec![
                starts(bash(), "b1", 2_000),
                asks_permission(bash(), 2_050),
                ends(bash(), "b1", 5_000),
            ],
            vec![ask("n1", bash(), 2_100)],
            vec![],
        ),
        case(
            "of two asks, the one whose block closed",
            vec![
                starts(plan(), "p1", 2_000),
                starts(question(), "q1", 2_200),
                ends(question(), "q1", 5_000),
            ],
            vec![ask("n1", plan(), 2_100), ask("n2", question(), 2_300)],
            vec!["n1"],
        ),
        case(
            "a call asked again whose new block has not landed, the earlier one closed",
            vec![
                starts(bash(), "b1", 2_000),
                asks_permission(bash(), 2_050),
                ends(bash(), "b1", 5_000),
            ],
            vec![ask("n2", bash(), 6_000)],
            vec!["n2"],
        ),
        Case {
            answered: vec!["n1"],
            answers_kept: vec!["n1"],
            ..case(
                "a waiting plan's answer, not taken yet",
                vec![starts(plan(), "p1", 2_000)],
                vec![ask("n1", plan(), 2_100)],
                vec!["n1"],
            )
        },
        Case {
            answered: vec!["n1", "n2"],
            answers_kept: vec![],
            ..case(
                "answers whose hook ended: one with its ask gone, one whose block closed",
                vec![starts(plan(), "p1", 2_000), ends(plan(), "p1", 5_000)],
                vec![ask("n2", plan(), 2_100)],
                vec![],
            )
        },
    ]
}

/// Two waiting edits of one secret-named file, whose text neither the log nor the asks keep.
fn secret_cases() -> Vec<Case> {
    vec![
        case(
            "of two edits of one secret-named file, of different sizes, the one whose block closed",
            vec![
                starts(secret_edit("KEY=a"), "e1", 2_000),
                starts(secret_edit("KEY=abc"), "e2", 2_010),
                asks_permission(secret_edit("KEY=a"), 2_050),
                asks_permission(secret_edit("KEY=abc"), 2_060),
                ends(secret_edit("KEY=a"), "e1", 5_000),
            ],
            vec![
                ask("n1", secret_edit("KEY=a"), 2_100),
                ask("n2", secret_edit("KEY=abc"), 2_110),
            ],
            vec!["n2"],
        ),
        // The log keeps the same of both, so an ask of either is the other's too, and a request is the latest call's.
        case(
            "of two edits of one secret-named file, of one size, neither while one waits",
            vec![
                starts(secret_edit("KEY=a"), "e1", 2_000),
                asks_permission(secret_edit("KEY=a"), 2_010),
                starts(secret_edit("KEY=b"), "e2", 2_050),
                asks_permission(secret_edit("KEY=b"), 2_060),
                ends(secret_edit("KEY=a"), "e1", 5_000),
            ],
            vec![
                ask("n1", secret_edit("KEY=a"), 2_100),
                ask("n2", secret_edit("KEY=b"), 2_110),
            ],
            vec!["n1", "n2"],
        ),
        case(
            "of two such edits that both started before a request, both once the later one ends",
            vec![
                starts(secret_edit("KEY=a"), "e1", 2_000),
                starts(secret_edit("KEY=b"), "e2", 2_010),
                asks_permission(secret_edit("KEY=a"), 2_050),
                asks_permission(secret_edit("KEY=b"), 2_060),
                ends(secret_edit("KEY=b"), "e2", 5_000),
            ],
            vec![
                ask("n1", secret_edit("KEY=a"), 2_100),
                ask("n2", secret_edit("KEY=b"), 2_110),
            ],
            vec![],
        ),
    ]
}

#[test]
fn the_pass_removes_an_ask_only_once_its_block_opened_and_closed() {
    for case in cases().into_iter().chain(secret_cases()) {
        let data = tempfile::tempdir().unwrap();
        let mut studio = Studio::default();
        studio.apply(&line("SessionStart", 1_000, json!({ "source": "startup" })));
        let prompt = json!({ "prompt": "Plan it.", "prompt_id": "p-1" });
        studio.apply(&line("UserPromptSubmit", 1_500, prompt));
        for line in &case.lines {
            studio.apply(line);
        }
        for (nonce, ask) in &case.asks {
            answer::write_private(&answer::ask_file(data.path(), SESSION, nonce), ask).unwrap();
        }

        for nonce in &case.answered {
            let answer = json!({ "nonce": nonce, "decision": "allow", "mode": "auto" });
            answer::write_private(&answer::answer_file(data.path(), SESSION, nonce), &answer)
                .unwrap();
        }

        studio_server::asks::pass(data.path(), &studio);

        let kept: Vec<&str> = (case.asks.iter())
            .map(|(nonce, _)| *nonce)
            .filter(|nonce| answer::ask_file(data.path(), SESSION, nonce).exists())
            .collect();
        assert_eq!(kept, case.kept, "{}", case.name);
        let answers_kept: Vec<&str> = (case.answered.iter().copied())
            .filter(|nonce| answer::answer_file(data.path(), SESSION, nonce).exists())
            .collect();
        assert_eq!(answers_kept, case.answers_kept, "{}: answers", case.name);
    }
}

/// Session `SESSION`'s four turns, each with the files it changed in `/w/repo` and an `Edit` of each, as the hook and the turn's
/// trees would leave them.
fn four_turns() -> Studio {
    let turns: [&[&str]; 4] = [
        &["core/a.rs", "ui/x.ts"],
        &["ui/y.ts"],
        &["core/b.rs", "notes.md"],
        &["core/a.rs"],
    ];
    let mut studio = Studio::default();
    studio.apply(&line("SessionStart", 1_000, json!({ "source": "startup" })));
    for (turn, paths) in turns.iter().enumerate() {
        let at = 2_000 + turn as u64 * 1_000;
        let prompt =
            json!({ "prompt": format!("Turn {}", turn + 1), "prompt_id": format!("p-{turn}") });
        studio.apply(&line("UserPromptSubmit", at, prompt));
        for (n, path) in paths.iter().enumerate() {
            let input = json!({ "file_path": format!("/w/repo/{path}") });
            let id = format!("e{turn}-{n}");
            studio.apply(&starts(("Edit", input.clone()), &id, at + 10));
            studio.apply(&ends(("Edit", input), &id, at + 20));
        }
        studio.apply(&line("Stop", at + 500, json!({})));
        let ask = studio_core::TurnDiff {
            session_id: SESSION.into(),
            turn,
            ended: true,
            trees: vec![],
            window: (at, at + 500),
        };
        let files = (paths.iter())
            .map(|path| studio_core::TurnFile {
                root: "/w/repo".into(),
                path: (*path).into(),
                from: None,
                added: Some(1),
                removed: Some(0),
                not_kept: false,
                agent: None,
            })
            .collect();
        studio.store_turn_files(&ask, Some(studio_core::TurnFiles { files, merged: 0 }));
    }
    studio
}

/// Spec #1019, "`[why?]` on a part"; ticket #1025: a `Part` anchor, which comes from the page, resolves to the part's files over turns
/// `from..=to` by the map's placement, here faked by first folder, run with the studio's lock freed. What the writer reads lists those
/// files and the prompts of the turns that changed them, and nothing of the others. An anchor the studio can't hold (another part, turns
/// the wrong way round or past the session's, another session) has nothing recorded.
#[test]
fn a_part_anchor_resolves_to_the_parts_files_over_its_turns_by_the_maps_placement() {
    use std::{collections::BTreeMap, sync::Mutex};
    use studio_core::Anchor;
    let core = Mutex::new(four_turns());
    let place = |_root: &str, paths: &[String]| -> BTreeMap<String, Vec<String>> {
        assert!(core.try_lock().is_ok(), "placed with the studio locked");
        let part = |path: &str| path.split_once('/').map(|(top, _)| top.to_string());
        paths
            .iter()
            .map(|p| (p.clone(), part(p).into_iter().collect()))
            .collect()
    };
    let part = |part: &str, from: usize, to: usize| Anchor::Part {
        part: part.into(),
        from,
        to,
    };
    let log = tempfile::NamedTempFile::new().unwrap();
    type Want = Option<(&'static [&'static str], &'static [&'static str])>;
    let cases: [(&str, &str, Anchor, Want); 8] = [
        (
            "the part's files over its turns",
            SESSION,
            part("core", 0, 2),
            Some((
                &["core/a.rs (turn 1)", "core/b.rs (turn 3)"],
                &["Turn 1", "Turn 3"],
            )),
        ),
        (
            "a file changed twice, once each",
            SESSION,
            part("core", 0, 3),
            Some((
                &["core/a.rs (turns 1, 4)", "core/b.rs (turn 3)"],
                &["Turn 1", "Turn 3", "Turn 4"],
            )),
        ),
        (
            "only the turns from..=to",
            SESSION,
            part("ui", 1, 3),
            Some((&["ui/y.ts (turn 2)"], &["Turn 2"])),
        ),
        (
            "a part the turns never changed",
            SESSION,
            part("docs", 0, 3),
            None,
        ),
        (
            "turns the wrong way round",
            SESSION,
            part("core", 3, 0),
            None,
        ),
        (
            "a turn past the session's",
            SESSION,
            part("core", 0, 9),
            None,
        ),
        ("another session", "nope", part("core", 0, 3), None),
        (
            "a file no part owns is in none",
            SESSION,
            part("notes.md", 0, 3),
            None,
        ),
    ];
    for (name, session, anchor, want) in cases {
        let recorded = studio_server::learning::recorded(&core, session, &anchor, place);
        let facts = recorded.map(|r| r.read(log.path(), |_| true));
        let section = |facts: &studio_core::AskFacts, label: &str| -> Vec<String> {
            let found = facts.sections.iter().find(|s| s.label == label);
            found.map_or(vec![], |s| s.facts.iter().map(|f| f.text.clone()).collect())
        };
        let got = facts
            .as_ref()
            .map(|f| (section(f, "Files it changed"), section(f, "Daniel asked")));
        let want = want.map(|(files, asked)| {
            let strings = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
            (strings(files), strings(asked))
        });
        assert_eq!(got, want, "{name}");
    }
}
