//! Helpers the test modules share. A module keeps its own wrapper where its events differ in more
//! than a session, a folder and a time.

use serde_json::{Value, json};
use studio_core::{Change, Fingerprint, State, Studio};

/// agy's recorded run (`fixtures/agy/run.jsonl`) with `@BRAIN@` read as `brain`, its transcripts' folder, in forward
/// slashes: a Windows path's backslashes would be escapes in the JSON.
pub(crate) fn agy_run_in(brain: &str) -> String {
    include_str!("fixtures/agy/run.jsonl").replace("@BRAIN@", &brain.replace('\\', "/"))
}

/// [`agy_run_in`] the brain fixtures' own folder.
pub(crate) fn agy_run() -> String {
    let brain = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/agy/brain");
    agy_run_in(&brain.display().to_string())
}

/// `two-sessions.jsonl`'s sessions, both in a turn at its end: the first in `Falinks`, the second in
/// the `issue-322-terminals` worktree.
pub(crate) const TWO: &str = include_str!("fixtures/two-sessions.jsonl");
pub(crate) const FIRST: &str = "c41d8e27-6a3f-4b90-8e15-2f7a9b0c3d64";
pub(crate) const SECOND: &str = "9e0b5f13-d72a-4c6e-b8f4-61a3c2d9e807";

/// Session `id` of `TWO`: its `Stop`, under the prompt id its turn runs under.
pub(crate) fn stop(id: &str) -> String {
    let prompt_id = match id {
        FIRST => "e2a7c9d1-3f5b-4a8e-9c6d-0b1a2f3e4d5c",
        _ => "71c3e5a9-b2d4-4f6e-8a0c-1e3d5f7a9b2c",
    };
    format!(
        r#"{{"session_id":"{id}","prompt_id":"{prompt_id}","hook_event_name":"Stop","stop_hook_active":false,"studio_received_ms":1793261020000}}"#
    )
}

/// The fields every hook event line carries.
pub(crate) fn base(session: &str, name: &str, cwd: &str, at: u64) -> Value {
    json!({
        "session_id": session,
        "hook_event_name": name,
        "cwd": cwd,
        "studio_received_ms": at,
    })
}

/// The line of `base` with the fields of `extra`, an object, added over it.
pub(crate) fn with(mut base: Value, extra: Value) -> String {
    let fields = base.as_object_mut().unwrap();
    fields.extend(extra.as_object().unwrap().clone());
    base.to_string()
}

/// A hook event line: `base`'s fields and those of `extra`.
pub(crate) fn event(session: &str, name: &str, cwd: &str, at: u64, extra: Value) -> String {
    with(base(session, name, cwd, at), extra)
}

/// A core that replayed the lines of `log`.
pub(crate) fn replay(log: &str) -> Studio {
    Studio::replayed(log.lines())
}

/// The session's state after each line of `log`, replayed: `None` before its first line.
pub(crate) fn states(log: &str, session: &str) -> Vec<Option<State>> {
    let mut studio = Studio::default();
    log.lines()
        .map(|line| {
            studio.replay(line);
            studio.session(session).map(|s| s.state)
        })
        .collect()
}

/// The `<task-notification>` that wakes a session when background task `task` ends as `status`.
pub(crate) fn task_notification(task: &str, status: &str) -> String {
    format!(
        "<task-notification><task-id>{task}</task-id><status>{status}</status></task-notification>"
    )
}

/// Takes `line` live, as the shell does: each fingerprint the core asks for is passed to `find`,
/// and the change it returns, if any, is handed back to the core with the line.
pub(crate) fn apply_looking(
    studio: &mut Studio,
    line: &str,
    mut find: impl FnMut(&Fingerprint) -> Option<Change>,
) -> Vec<studio_core::Output> {
    let looks = studio.fingerprint_folders(line);
    let changes = looks
        .iter()
        .filter_map(|look| Some((look.key.clone(), find(look)?)));
    studio.apply_with_changes(line, changes.collect())
}

/// An event log folder of the day files `files`, each a name and its lines, and a core that read them in order as the
/// read loop does.
pub(crate) fn day_files(files: &[(&str, &[String])]) -> (tempfile::TempDir, Studio) {
    let dir = tempfile::tempdir().unwrap();
    let mut studio = Studio::default();
    for (name, lines) in files {
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(dir.path().join(name), text).unwrap();
        studio.next_file(name);
        lines.iter().for_each(|l| studio.replay(l));
    }
    (dir, studio)
}

/// A `.jsonl` file holding `contents`, deleted when the guard is dropped: keep it for as long as the test
/// reads it.
pub(crate) fn temp_file(contents: &str) -> tempfile::NamedTempFile {
    let mut file = tempfile::Builder::new()
        .suffix(".jsonl")
        .tempfile()
        .expect("make a temp file");
    std::io::Write::write_all(&mut file, contents.as_bytes()).expect("write the temp file");
    file
}

/// What a recorded turn that changed `files` in worktree `root` shows, taken live with the trees the
/// hook records for it (#426): wave 1's trial fixed `calc.py` in `/w/trial` (#369;
/// `fixtures/{codex,cursor}/trial.jsonl`). `start` names the line its start tree lands on, `stop` the
/// one its end tree does. Returns the path of each file the page lists for the turn, and of each file
/// its summary's facts carry, when it asked for a summary.
pub(crate) fn trial_files(
    recorded: &str,
    (start, stop): (&str, &str),
    (root, files): (&str, &[&str]),
) -> (Vec<String>, Option<Vec<String>>) {
    use studio_core::{Numstat, Output, RootDiff, compute_turn_files};
    let mut studio = Studio::default();
    let (mut requests, mut now) = (Vec::new(), 0);
    for line in recorded.lines() {
        let mut line: Value = serde_json::from_str(line).unwrap();
        now = now.max(line["studio_received_ms"].as_u64().unwrap_or_default());
        // Copilot's camelCase lines name their event in `studio_event` alone.
        let name = line.get("hook_event_name").or(line.get("studio_event"));
        let name = name.cloned().unwrap_or_default();
        if name == start {
            line["studio_turn_start"] = json!({ root: "start-tree" });
        }
        if name == stop {
            line["studio_turn_end"] = json!({ root: "end-tree" });
        }
        for output in studio.apply(&line.to_string()) {
            if let Output::Summary(request) = output {
                requests.push(request);
            }
        }
    }
    // What `git diff --numstat start-tree end-tree` gives for the change.
    let diffs = || {
        vec![RootDiff {
            root: root.into(),
            moved: vec![],
            files: (files.iter())
                .map(|file| Numstat {
                    path: (*file).into(),
                    from: None,
                    added: Some(1),
                    removed: Some(1),
                    not_kept: false,
                })
                .collect(),
        }]
    };
    let asks = studio.turn_diffs(now + 20_000, 10);
    for ask in &asks {
        studio.set_turn_files(ask, Some(diffs()));
    }
    let session = studio.sessions()[0];
    let listed = (session.turns.iter())
        .flat_map(|t| t.files.iter().flat_map(|f| f.files.iter()))
        .map(|f| f.path.clone())
        .collect();
    // A short reply asks no summary.
    let carried = requests
        .last()
        .map(|request| match studio.summary_ask(&request.id) {
            Some(ask) => {
                let found =
                    compute_turn_files(&studio.turn_files_snapshot(&ask, &diffs()), diffs());
                let facts = studio.facts_of(&ask, Some(found));
                facts.files.into_iter().map(|f| f.file.path).collect()
            }
            None => Vec::new(),
        });
    (listed, carried)
}
