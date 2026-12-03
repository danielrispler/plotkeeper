//! The terminal a session runs in (spec #873, "Recording the terminal"): the hook's `studio_terminal` on a line becomes
//! `Session.terminal`, with `app`, the name the page shows, from the core's one table.

use crate::common;
use serde_json::{Value, json};
use studio_core::Studio;

/// `lines`, each carrying `terminal` as its `studio_terminal`, as the hook writes it.
fn with_terminal<'a>(lines: impl IntoIterator<Item = &'a str>, terminal: &Value) -> Vec<String> {
    let lines = lines.into_iter().map(|line| {
        let mut line: Value = serde_json::from_str(line).unwrap();
        line["studio_terminal"] = terminal.clone();
        line.to_string()
    });
    lines.collect()
}

/// Session `id`'s terminal, as the pane's JSON sends it.
fn terminal(studio: &Studio, id: &str) -> Value {
    serde_json::to_value(studio.session(id).expect(id)).unwrap()["terminal"].clone()
}

/// Every agent whose hook runs in the agent's own process carries the line's terminal onto its session.
#[test]
fn each_agents_line_gives_its_session_the_terminal() {
    let agy = include_str!("fixtures/agy/run.jsonl");
    let rows = [
        ("claude", common::TWO, common::FIRST),
        (
            "codex",
            include_str!("fixtures/codex/run.jsonl"),
            "thr_7f3c2a",
        ),
        (
            "cursor",
            include_str!("fixtures/cursor/run.jsonl"),
            "c7a1e2f0-3b4d-4c5e-9f60-1a2b3c4d5e6f",
        ),
        (
            "copilot",
            include_str!("fixtures/copilot/run.jsonl"),
            "cs-7a1f",
        ),
        (
            "qwen",
            include_str!("fixtures/qwen/run.jsonl"),
            "5c0e1f7a-2b3d-4e8f-9a10-b2c3d4e5f601",
        ),
        (
            "cline",
            include_str!("fixtures/cline/run.jsonl"),
            "1795785548678_7h0oj",
        ),
        ("agy", agy, "145c3c4a-3fac-4c6c-8ffc-b1bd95c0f78a"),
    ];
    let recorded = json!({ "bundle": "dev.herdr.app", "program": "ghostty", "herdr": "t10y" });
    let expected = json!({
        "bundle": "dev.herdr.app", "program": "ghostty", "herdr": "t10y", "app": "Herdr",
    });
    for (agent, run, id) in rows {
        let studio = Studio::replayed(with_terminal(run.lines(), &recorded));
        assert_eq!(terminal(&studio, id), expected, "{agent}");
        // A line with none gives none.
        assert_eq!(
            terminal(&Studio::replayed(run.lines()), id),
            Value::Null,
            "{agent}"
        );
    }
}

/// `app` names the host app by its bundle id, else, with no bundle, by `TERM_PROGRAM`; anything else names none, so the
/// page offers no jump to it.
#[test]
fn the_app_comes_from_the_bundle_else_the_program() {
    let rows = [
        (
            json!({ "bundle": "dev.herdr.app", "program": "ghostty" }),
            Some("Herdr"),
        ),
        (
            json!({ "bundle": "com.mitchellh.ghostty" }),
            Some("Ghostty"),
        ),
        (json!({ "bundle": "com.googlecode.iterm2" }), Some("iTerm")),
        (json!({ "bundle": "com.apple.Terminal" }), Some("Terminal")),
        (
            json!({ "bundle": "com.microsoft.VSCode", "program": "vscode" }),
            Some("VS Code"),
        ),
        (
            json!({ "bundle": "com.todesktop.230313mzl4w4u92", "program": "vscode" }),
            Some("Cursor"),
        ),
        (json!({ "bundle": "dev.zed.Zed" }), Some("Zed")),
        (json!({ "bundle": "com.jetbrains.goland" }), Some("GoLand")),
        (
            json!({ "bundle": "com.jetbrains.intellij" }),
            Some("IntelliJ IDEA"),
        ),
        (json!({ "program": "ghostty" }), Some("Ghostty")),
        (json!({ "program": "iTerm.app" }), Some("iTerm")),
        (json!({ "program": "Apple_Terminal" }), Some("Terminal")),
        // VS Code and Cursor both say `vscode`.
        (json!({ "program": "vscode" }), None),
        // A bundle it does not know names none, whatever the program says.
        (
            json!({ "bundle": "com.example.Term", "program": "ghostty" }),
            None,
        ),
        (json!({ "herdr": "t10y" }), None),
    ];
    for (recorded, app) in rows {
        let line = common::event(
            "s-1",
            "SessionStart",
            "/w",
            1,
            json!({ "studio_terminal": recorded }),
        );
        let studio = Studio::replayed([line]);
        let mut expected = recorded.clone();
        expected["app"] = app.into();
        for key in ["bundle", "program", "herdr"] {
            expected[key] = recorded.get(key).cloned().unwrap_or_default();
        }
        assert_eq!(terminal(&studio, "s-1"), expected, "{recorded}");
    }
}

/// A resumed session in another terminal moves with it: the latest line's terminal wins, and a line without one, such
/// as the studio's own, keeps it.
#[test]
fn a_later_lines_terminal_replaces_it_and_a_line_without_keeps_it() {
    let at = |ms: u64, extra: Value| common::event("s-1", "UserPromptSubmit", "/w", ms, extra);
    let lines = [
        at(
            1,
            json!({ "prompt": "Go.", "studio_terminal": { "program": "ghostty" } }),
        ),
        at(
            2,
            json!({ "prompt": "On.", "studio_terminal": { "program": "iTerm.app" } }),
        ),
        at(3, json!({ "prompt": "More." })),
    ];
    let studio = Studio::replayed(&lines);
    assert_eq!(
        terminal(&studio, "s-1"),
        json!({ "bundle": null, "program": "iTerm.app", "herdr": null, "app": "iTerm" })
    );
}

/// The terminal is saved with the session, and a saved state from before it reads with none, at the same format.
#[test]
fn a_saved_state_keeps_the_terminal_and_one_from_before_reads_with_none() {
    let log = with_terminal(
        common::TWO.lines(),
        &json!({ "bundle": "com.mitchellh.ghostty" }),
    );
    let file: String = log.iter().map(|l| format!("{l}\n")).collect();
    let mut replayed = Studio::default();
    replayed.next_file("2026-12-02.jsonl");
    file.split_inclusive('\n').for_each(|l| replayed.replay(l));
    let saved = replayed.save();
    let resumed = |saved: &[u8]| {
        let mut studio = Studio::default();
        let len = |_: &str| Some(file.len() as u64);
        assert_eq!(
            studio.resume(saved, len).map(|at| at.offset),
            Some(file.len() as u64),
            "it reads"
        );
        terminal(&studio, common::FIRST)
    };
    assert_eq!(resumed(&saved)["app"], "Ghostty");

    let at = saved.iter().position(|b| *b == b'\n').unwrap() + 1;
    let mut state: Value = serde_json::from_slice(&saved[at..]).unwrap();
    for session in state["sessions"].as_object_mut().unwrap().values_mut() {
        session.as_object_mut().unwrap().remove("terminal").unwrap();
    }
    let mut before = saved[..at].to_vec();
    before.extend(serde_json::to_vec(&state).unwrap());
    assert_eq!(resumed(&before), Value::Null);
}
