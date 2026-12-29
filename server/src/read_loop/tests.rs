use super::*;
use serde_json::json;

/// What Codex's session file told while the log took no line is written at the next check, each line once.
#[test]
fn a_line_of_a_session_file_that_the_log_did_not_take_is_written_once_it_does() {
    crate::isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    let (log, sessions) = (dir.path().join("events"), dir.path().join("sessions"));
    std::fs::create_dir(&log).unwrap();
    std::fs::create_dir(&sessions).unwrap();
    let rollout = sessions.join("rollout-made-up.jsonl");
    let ends = |turn: &str| {
        let payload =
            json!({ "type": "task_complete", "turn_id": turn, "error": { "message": "refused" } });
        let line = json!({ "timestamp": "2100-01-01T00:00:01.000Z", "type": "event_msg", "payload": payload });
        let mut file = (std::fs::OpenOptions::new().create(true).append(true))
            .open(&rollout)
            .unwrap();
        std::io::Write::write_all(&mut file, format!("{line}\n").as_bytes()).unwrap();
    };
    let prompt = |turn: &str| {
        json!({ "session_id": "thr", "studio_agent": "codex", "hook_event_name": "UserPromptSubmit", "prompt": "go",
            "turn_id": turn, "cwd": "/nowhere", "transcript_path": rollout, "studio_received_ms": 4_102_444_800_000_u64 })
    };
    append_to(&log, &[prompt("t-1"), prompt("t-2")]).unwrap();
    // The turns that the log's lines say a session file ended.
    let logged = || -> Vec<String> {
        let files = studio_hook::day_files(&log).unwrap().into_iter();
        let text: String = (files.map(|file| std::fs::read_to_string(file).unwrap())).collect();
        let lines = text.lines().map(|l| serde_json::from_str(l).unwrap());
        let ended = lines.filter(|l: &serde_json::Value| l["hook_event_name"] == "StudioTurnEnded");
        ended
            .map(|l| l["prompt_id"].as_str().unwrap().to_owned())
            .collect()
    };

    let cards = studio_understanding::CardStore::open_beside(&log).unwrap();
    let notes = studio_understanding::RiskNotes::open_beside(&log).unwrap();
    let app = App::open_with(
        &log,
        Arc::new(cards.into()),
        Arc::new(notes.into()),
        Arc::new(studio_understanding::FakeWriter),
        Arc::new(crate::ServerEffects::default()),
    );
    let app = Arc::new(app.unwrap());
    app.core().set_codex_sessions(sessions.clone());
    let mut follower = Follower::start(&app, &log);
    follower.pass();
    // A folder in its place: the log's lock can't be opened, so no line is written.
    let lock = dir.path().join("events.lock");
    std::fs::remove_file(&lock).unwrap();
    std::fs::create_dir(&lock).unwrap();
    ends("t-1");
    follower.pass();
    assert_eq!(logged(), [""; 0], "the log takes nothing");

    std::fs::remove_dir(&lock).unwrap();
    follower.pass();
    assert_eq!(logged(), [""; 0], "it waits for the next check");
    // The time of that check, about 30 seconds on.
    follower.checked = None;
    follower.pass();
    assert_eq!(logged(), ["t-1"], "a check writes it");
    ends("t-2");
    for _ in 0..2 {
        follower.checked = None;
        follower.pass();
    }
    assert_eq!(logged(), ["t-1", "t-2"], "none is written again");
    let session = app.core().session("thr").unwrap().clone();
    let errors: Vec<_> = session.turns.iter().map(|t| t.error.as_deref()).collect();
    assert_eq!(errors, [Some("refused"); 2]);
}
