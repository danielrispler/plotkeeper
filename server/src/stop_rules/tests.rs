use super::*;

fn event(day: &str, kind: Kind, project: Option<&str>) -> Event {
    Event {
        at: 1,
        day: day.into(),
        kind,
        project: project.map(String::from),
        pr: None,
        ms: None,
    }
}

fn brief(day: &str, kind: Kind, pr: u64) -> Event {
    Event {
        pr: Some(pr),
        ..event(day, kind, Some("/p"))
    }
}

#[test]
fn an_append_after_a_torn_line_starts_a_new_line() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(LOG_FILE);
    std::fs::write(&file, "{\"at\":1,\"day\":\"2026-1").unwrap();
    let next = event("2026-11-02", Kind::Know, Some("/p"));
    append(&file, &next).unwrap();
    assert_eq!(read(&file), [next]);
}

#[test]
fn events_round_trip_through_the_file_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("data").join(LOG_FILE);
    let all = [
        event("2026-11-01", Kind::Session, None),
        event("2026-11-01", Kind::MapOpen, Some("/p")),
        event("2026-11-02", Kind::Know, Some("/p")),
    ];
    for e in &all {
        append(&file, e).unwrap();
    }
    assert_eq!(read(&file), all);
}

#[test]
fn a_missing_older_or_newer_log_is_tolerated() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(LOG_FILE);
    assert!(read(&file).is_empty());
    // An event with no project, a kind and a field of a later build, a kind of an earlier one, the retired review's
    // dismissals, of one module and of a whole project, a torn line and a blank one.
    std::fs::write(
        &file,
        concat!(
            "{\"at\":1,\"day\":\"2026-11-01\",\"kind\":\"session\"}\n",
            "{\"at\":2,\"day\":\"2026-11-01\",\"kind\":\"pr-brief\",\"project\":\"/p\",\"extra\":1}\n",
            "{\"at\":3,\"day\":\"2026-11-01\",\"kind\":\"scrub\",\"project\":\"/p\",\"later\":true}\n",
            "{\"at\":4,\"day\":\"2026-11-01\",\"kind\":\"map-first-words\",\"project\":\"/p\",\"ms\":14231}\n",
            "{\"at\":5,\"day\":\"2026-11-07\",\"kind\":\"mark-seen\",\"project\":\"/p\"}\n",
            "{\"at\":6,\"day\":\"2026-11-20\",\"kind\":\"dismissed\",\"project\":\"/p\",\"module\":\"history\"}\n",
            "{\"at\":7,\"day\":\"2026-11-07\",\"kind\":\"dismissed\",\"project\":\"/q\"}\n",
            "{\"at\":8,\"day\":\"2026-1",
            "\n\n",
        ),
    )
    .unwrap();
    let events = read(&file);
    assert_eq!(events.len(), 7);
    let lines = serde_json::to_value(&events).unwrap();
    assert!(lines[0].get("ms").is_none());
    assert_eq!(lines[3]["kind"], "map-first-words");
    assert_eq!(lines[3]["ms"], 14231);
    let other = |i: usize| events[i].kind == Kind::Other;
    assert_eq!(
        [0, 1, 2, 3, 4, 5, 6].map(other),
        [false, true, false, false, true, true, true]
    );
    // A later append goes on after a torn last line without losing the lines before it.
    append(&file, &event("2026-11-02", Kind::Proof, Some("/p"))).unwrap();
    assert!(read(&file).iter().any(|e| e.kind == Kind::Proof));
}

#[test]
fn a_brief_is_offered_once_per_pr_however_often_its_row_is_seen() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(LOG_FILE);
    assert!(append_once(&file, &brief("2026-11-01", Kind::BriefOffered, 7)).unwrap());
    assert!(!append_once(&file, &brief("2026-11-02", Kind::BriefOffered, 7)).unwrap());
    assert!(append_once(&file, &brief("2026-11-02", Kind::BriefOffered, 8)).unwrap());
    assert_eq!(read(&file).len(), 2);
}

#[test]
fn offers_of_one_brief_at_the_same_moment_log_one_line() {
    for _ in 0..20 {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(LOG_FILE);
        let start = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    start.wait();
                    append_once(&file, &brief("2026-11-01", Kind::BriefOffered, 7)).unwrap();
                });
            }
        });
        assert_eq!(read(&file).len(), 1);
    }
}
