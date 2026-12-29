//! Drift in the agents (danielrispler/Falinks#369, decisions 7, 9 and 23): their versions, kept beside the event log, the
//! session-file lines plotkeeper does not know, and the wake-ups the studio does not recognise, as `weekly` reports them.

use serde_json::json;
use std::{fs, path::Path};
use studio_core::Studio;
use studio_understanding::{
    AGY_FIXTURE_VERSION, Versions, drift, dropped_events, transcript_version,
};

/// 2025-10-29, 13:20 UTC.
const NOW: u64 = 1_761_744_000_000;
const DAY: u64 = 86_400_000;

/// A transcript whose lines carry Claude Code's `version`, after a first line that does not.
fn transcript(folder: &Path, name: &str, version: &str) -> std::path::PathBuf {
    let path = folder.join(name);
    let lines = [
        json!({ "type": "file-history-snapshot", "messageId": "m1" }),
        json!({ "type": "user", "version": version, "sessionId": "s1" }),
        json!({ "type": "assistant", "version": version, "sessionId": "s1" }),
    ];
    let text: Vec<String> = lines.iter().map(ToString::to_string).collect();
    fs::write(&path, text.join("\n") + "\n").unwrap();
    path
}

#[test]
fn a_new_version_gives_one_notice_and_one_weekly_line_and_the_same_version_again_nothing() {
    let data = tempfile::tempdir().unwrap();
    let log = data.path().join("events.jsonl");
    let versions = Versions::beside(&log);
    let check = |versions: &Versions, version, at| versions.check("claude", version, at).unwrap();

    // The first version seen is kept, with nothing to compare it with.
    assert_eq!(check(&versions, "2.1.309", NOW - 3 * DAY), None);
    let notice = check(&versions, "2.1.310", NOW - 2 * DAY);
    assert_eq!(check(&versions, "2.1.310", NOW - DAY), None);
    // A restart reads the kept versions back. Two terminals, one on each version, are no change either.
    let reopened = Versions::beside(&log);
    for version in ["2.1.310", "2.1.309", "2.1.310"] {
        assert_eq!(check(&reopened, version, NOW), None);
    }

    assert_eq!(
        notice.as_deref(),
        Some(
            "Claude Code changed from 2.1.309 to 2.1.310: re-record the subagent fixture \
             (core/tests/record-subagent-run.sh)"
        )
    );
    assert_eq!(
        drift(&Studio::default(), &reopened, NOW).to_string(),
        "unrecognised wake-ups: 0\n\
         Claude Code changed from 2.1.309 to 2.1.310 on 2025-10-27\n"
    );
}

#[test]
fn the_version_read_touches_only_a_transcript_never_a_credential_file() {
    let data = tempfile::tempdir().unwrap();
    let read = transcript_version(&transcript(data.path(), "a.jsonl", "2.1.309"));
    assert_eq!(read.as_deref(), Some("2.1.309"));
    // A payload whose `transcript_path` names a credential file, or Claude Code's config.
    for name in [".credentials.json", ".claude.json"] {
        let path = data.path().join(name);
        let secret = json!({ "version": "9.9.9", "accessToken": "sk-ant-oat01-…" });
        fs::write(&path, secret.to_string()).unwrap();
        assert_eq!(transcript_version(&path), None);
    }
}

/// Codex's own releases give no notice, only a weekly line: what plotkeeper can't read of its session file does.
#[test]
fn unknown_session_file_lines_give_one_notice_for_each_version_also_after_a_restart() {
    let data = tempfile::tempdir().unwrap();
    let log = data.path().join("events.jsonl");
    let said = |of: &str| {
        Some(format!(
            "{of}: Codex may have changed the file's format, so plotkeeper can miss how a turn ended; a newer plotkeeper may read it"
        ))
    };
    let first =
        said("Codex 0.181.0 wrote 3 lines in its session file that plotkeeper doesn't know");
    let unnamed = said("Codex wrote 1 line in its session file that plotkeeper doesn't know");
    let next = said("Codex 0.182.0 wrote 1 line in its session file that plotkeeper doesn't know");
    for (days, version, lines, notice) in [
        (9, Some("0.180.0"), 0, None),
        (3, Some("0.181.0"), 3, first),
        (3, Some("0.181.0"), 7, None),
        // A session older than plotkeeper's first event of it names no version.
        (2, None, 0, None),
        (2, None, 1, unnamed),
        (2, None, 4, None),
        (1, Some("0.182.0"), 0, None),
        (1, Some("0.182.0"), 1, next),
        (0, Some("0.181.0"), 9, None),
    ] {
        // Each is told by a plotkeeper of its own, as after a restart.
        let versions = Versions::beside(&log);
        let at = NOW - days * DAY;
        let row = format!("{version:?}, {lines} lines");
        if let Some(version) = version {
            assert_eq!(versions.check("codex", version, at).unwrap(), None, "{row}");
        }
        let told = versions.unknown_lines("codex", version, lines, at).unwrap();
        assert_eq!(told, notice, "{row}");
    }

    let weekly = |now| drift(&Studio::default(), &Versions::beside(&log), now).to_string();
    assert_eq!(
        weekly(NOW),
        "unrecognised wake-ups: 0\n\
         Codex changed from 0.180.0 to 0.181.0 on 2025-10-26\n\
         Codex changed from 0.181.0 to 0.182.0 on 2025-10-28\n\
         unknown Codex session file lines, first seen on 2025-10-26 with 0.181.0: 3\n\
         unknown Codex session file lines, first seen on 2025-10-27 with a version not known: 1\n\
         unknown Codex session file lines, first seen on 2025-10-28 with 0.182.0: 1\n"
    );
    assert_eq!(weekly(NOW + 9 * DAY), "unrecognised wake-ups: 0\n");
}

/// An event of session `s1`, received `days` ago.
fn event(days: u64, fields: serde_json::Value) -> String {
    let mut event = json!({
        "session_id": "5b9e3d71-0c2a-4f8e-b6d4-8a1c3e5f7092",
        "cwd": "/Users/danielrispler/work/Falinks",
        "studio_received_ms": NOW - days * DAY,
    });
    event
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    event.to_string()
}

#[test]
fn weekly_counts_the_last_7_days_unrecognised_wake_ups_and_no_other_prompt() {
    let tasks = json!([{ "id": "bx7k2", "status": "running", "type": "shell" }]);
    let prompt = |days, prompt: &str| {
        event(
            days,
            json!({ "hook_event_name": "UserPromptSubmit", "prompt": prompt }),
        )
    };
    let log = [
        event(
            9,
            json!({ "hook_event_name": "Stop", "background_tasks": tasks }),
        ),
        // Last week's.
        prompt(8, "<task-ref>bx7k2</task-ref>"),
        prompt(2, "<task-ref>bx7k2</task-ref>"),
        // A wake-up, and Daniel's prompt naming the task.
        prompt(
            1,
            "<task-notification><task-id>bx7k2</task-id></task-notification>",
        ),
        prompt(1, "what did bx7k2 print?"),
    ];
    let studio = Studio::replayed(&log);
    let data = tempfile::tempdir().unwrap();
    let versions = Versions::beside(&data.path().join("events.jsonl"));

    assert_eq!(
        drift(&studio, &versions, NOW).to_string(),
        "unrecognised wake-ups: 1\n"
    );
}

#[test]
fn weekly_counts_the_events_the_hook_dropped_in_the_last_7_days() {
    let data = tempfile::tempdir().unwrap();
    let log = data.path().join("events.jsonl");
    assert_eq!(dropped_events(&log, NOW), 0);

    let day = |days| NOW - days * DAY;
    let lines = [
        format!("{} PostToolUse t-1", day(8)),
        format!("{} Stop t-1", day(2)),
        format!("{} PreToolUse -", day(1)),
    ];
    fs::write(studio_hook::drops_file(&log), lines.join("\n") + "\n").unwrap();

    assert_eq!(dropped_events(&log, NOW), 2);
}

#[test]
fn weekly_counts_what_the_agy_adapter_did_not_recognise() {
    let at = NOW - DAY;
    let line = |event: &str| {
        json!({ "conversationId": "a1", "hookEventName": event, "studio_received_ms": at })
            .to_string()
    };
    let studio = Studio::replayed([line("Teleport"), line("Teleport")]);
    let data = tempfile::tempdir().unwrap();
    let versions = Versions::beside(&data.path().join("events.jsonl"));

    assert_eq!(
        drift(&studio, &versions, NOW).to_string(),
        "unrecognised wake-ups: 0\nunknown agy hook events: 2\n"
    );
}

#[test]
fn an_agy_version_equal_to_the_fixtures_gives_no_notice_and_a_different_one_gives_one() {
    let data = tempfile::tempdir().unwrap();
    let log = data.path().join("events.jsonl");
    let versions = Versions::beside(&log);
    let fixture = AGY_FIXTURE_VERSION.trim();

    assert_eq!(versions.check("agy", fixture, NOW - DAY).unwrap(), None);
    let notice = versions.check("agy", "99.0.0\n", NOW).unwrap();
    assert_eq!(
        notice,
        Some(format!(
            "agy is 99.0.0, the fixture was recorded with {fixture}: re-record the agy fixture"
        ))
    );
    // Seen again, also after a restart: no second notice, no second line.
    let reopened = Versions::beside(&log);
    assert_eq!(reopened.check("agy", "99.0.0", NOW).unwrap(), None);
    let kept = fs::read_to_string(data.path().join("agy-versions.txt")).unwrap();
    assert_eq!(kept, format!("{} {fixture}\n{NOW} 99.0.0\n", NOW - DAY));
}

#[test]
fn weekly_reads_a_data_folder_of_day_files_in_order_like_one_file() {
    let home = tempfile::tempdir().unwrap();
    let log = studio_hook::event_log(home.path());
    fs::create_dir_all(&log).unwrap();
    let now = studio_understanding::millis();
    let at = |days: u64| {
        let tasks = json!([
            { "id": "bx7k2", "status": "running", "type": "shell" },
            { "id": "by8m3", "status": "running", "type": "shell" },
        ]);
        let prompt = |id: &str| format!("<task-ref>{id}</task-ref>");
        let base = json!({
            "session_id": "5b9e3d71-0c2a-4f8e-b6d4-8a1c3e5f7092",
            "cwd": "/Users/danielrispler/work/Falinks",
            "studio_received_ms": now - days * DAY,
        });
        let with = |fields: serde_json::Value| {
            let mut event = base.clone();
            event
                .as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            event.to_string() + "\n"
        };
        (
            with(json!({ "hook_event_name": "Stop", "background_tasks": tasks })),
            with(json!({ "hook_event_name": "UserPromptSubmit", "prompt": prompt("bx7k2") })),
            with(json!({ "hook_event_name": "UserPromptSubmit", "prompt": prompt("by8m3") })),
        )
    };
    // The task starts in a day's migrated part, and its wake-ups come in that day's live file and the next day's.
    fs::write(log.join("2025-01-01.migrated.jsonl"), at(3).0).unwrap();
    fs::write(log.join("2025-01-01.jsonl"), at(2).1).unwrap();
    fs::write(log.join("2025-01-02.jsonl"), at(1).2).unwrap();

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_weekly"))
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env_remove("XDG_DATA_HOME")
        .output()
        .unwrap();

    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "unrecognised wake-ups: 2\ndropped events: 0\n"
    );
}
