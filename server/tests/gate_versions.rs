//! The marked Claude Code versions (`server/src/gate_versions.rs`, #1291).

use studio_server::gate_versions::{SHIPPED, installed, verdict};
use studio_test_support::{Behaviour, fake};

const MARKS: &str = r##"[
  { "version": "2.1.300", "mark": "passed", "os": "macos", "evidence": "#1" },
  { "version": "2.1.352", "mark": "passed", "os": "macos", "evidence": "#2" },
  { "version": "2.1.360", "mark": "failed", "contract": "shell", "os": "macos", "evidence": "#3" },
  { "version": "2.1.361", "mark": "failed", "contract": "file-tool", "os": "macos", "evidence": "#4" },
  { "version": "2.1.362", "mark": "failed", "contract": "file-tool", "os": "linux", "evidence": "#5" },
  { "version": "2.1.363", "mark": "failed", "contract": "shell", "os": "all", "evidence": "#6" }
]"##;

#[test]
fn a_failed_version_refuses_the_kinds_its_contract_covers_on_its_os() {
    let failed = |v: &str| {
        format!("Claude Code {v} failed plotkeeper's safety check; update or downgrade Claude Code")
    };
    let warned =
        |on: &str| format!("The sandbox gate has not run on {on} (last passed on 2.1.352).");
    let runs = |warning: Option<String>| Ok::<_, String>(warning);
    // (case, version, os, the kind has a shell, the verdict)
    let rows = [
        ("passed", Some("2.1.352"), "macos", true, runs(None)),
        ("an older pass", Some("2.1.300"), "macos", true, runs(None)),
        (
            "unknown",
            Some("2.1.399"),
            "macos",
            true,
            runs(Some(warned("Claude Code 2.1.399"))),
        ),
        (
            "unread",
            None,
            "macos",
            false,
            runs(Some(warned("an unknown version of Claude Code"))),
        ),
        (
            "failed shell, shell kind",
            Some("2.1.360"),
            "macos",
            true,
            Err(failed("2.1.360")),
        ),
        (
            "failed shell, file-tool kind",
            Some("2.1.360"),
            "macos",
            false,
            runs(Some(warned("Claude Code 2.1.360"))),
        ),
        (
            "failed file-tool, shell kind",
            Some("2.1.361"),
            "macos",
            true,
            Err(failed("2.1.361")),
        ),
        (
            "failed file-tool, file-tool kind",
            Some("2.1.361"),
            "macos",
            false,
            Err(failed("2.1.361")),
        ),
        (
            "failed on another OS",
            Some("2.1.362"),
            "macos",
            true,
            runs(Some(warned("Claude Code 2.1.362"))),
        ),
        (
            "failed on this OS",
            Some("2.1.362"),
            "linux",
            false,
            Err(failed("2.1.362")),
        ),
        (
            "failed on all",
            Some("2.1.363"),
            "windows",
            true,
            Err(failed("2.1.363")),
        ),
        // No pass on this OS: the warning names none.
        (
            "passed on another OS",
            Some("2.1.352"),
            "linux",
            true,
            runs(Some(
                "The sandbox gate has not run on Claude Code 2.1.352.".into(),
            )),
        ),
        (
            "failed on all, file-tool kind",
            Some("2.1.363"),
            "linux",
            false,
            runs(Some(
                "The sandbox gate has not run on Claude Code 2.1.363.".into(),
            )),
        ),
    ];
    for (case, version, os, shell, expected) in rows {
        assert_eq!(verdict(MARKS, version, os, shell), expected, "{case}");
    }
}

#[test]
fn marks_that_do_not_read_refuse_every_run() {
    let rows = [
        ("not json", "["),
        (
            "unknown os",
            r##"[{ "version": "1.0", "mark": "passed", "os": "beos", "evidence": "#1" }]"##,
        ),
        (
            "failed with no contract",
            r##"[{ "version": "1.0", "mark": "failed", "os": "all", "evidence": "#1" }]"##,
        ),
        (
            "passed with a contract",
            r##"[{ "version": "1.0", "mark": "passed", "contract": "shell", "os": "all", "evidence": "#1" }]"##,
        ),
        (
            "unknown field",
            r##"[{ "version": "1.0", "mark": "passed", "os": "all", "evidence": "#1", "note": "" }]"##,
        ),
    ];
    for (case, text) in rows {
        let refused = verdict(text, Some("1.0"), "macos", false).unwrap_err();
        assert!(
            refused.starts_with("plotkeeper's list of checked Claude Code versions does not read"),
            "{case}: {refused}"
        );
    }
}

#[test]
fn the_shipped_marks_read_and_pass_2_1_352_on_macos() {
    assert_eq!(verdict(SHIPPED, Some("2.1.352"), "macos", true), Ok(None));
}

#[test]
fn the_installed_version_is_read_from_claude_version() {
    let dir = tempfile::tempdir().unwrap();
    let says = |stdout: &str, code| Behaviour {
        stdout: stdout.into(),
        code,
        ..Behaviour::default()
    };
    // (case, what the fake prints and its exit; none: no such program, the version read)
    let rows = [
        (
            "other",
            Some(says("2.1.399 (Claude Code)\n", 0)),
            Some("2.1.399"),
        ),
        ("fails", Some(says("2.1.399 (Claude Code)\n", 1)), None),
        ("garbled", Some(says("usage: claude\n", 0)), None),
        ("missing", None, None),
    ];
    for (case, behaviour, version) in rows {
        let program = match &behaviour {
            Some(behaviour) => fake(dir.path(), case, behaviour),
            None => dir.path().join(case),
        };
        assert_eq!(installed(&program).as_deref(), version, "{case}");
    }
}
