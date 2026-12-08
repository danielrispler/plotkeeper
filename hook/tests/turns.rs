// The hook binary with a scratch `HOME`: what it keeps of each session's turn in `turns/` does not
// outlive the session.
use crate::common::{feed, hook as hook_command, scratch};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

fn hook(home: &Path, event: serde_json::Value) {
    assert!(feed(hook_command(home), &event).wait().unwrap().success());
}

fn turns(home: &Path) -> PathBuf {
    studio_hook::event_log(home).with_file_name("turns")
}

fn age(path: &Path) {
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(8 * 24 * 3600))
        .unwrap();
}

/// A session's record goes at its end and its lock stays, since a hook waiting for that lock would otherwise hold a deleted
/// file while a later hook locks a new one (#913); a record older than 7 days goes with its lock at a start, and a lock with
/// no record, never written, by its own mtime. The end takes the record's lock first, so a hook that holds it while it puts
/// its record in place finishes before the record goes.
#[test]
fn a_sessions_turn_record_goes_at_its_end_and_any_older_than_7_days_at_a_start() {
    use std::io::BufRead;
    let home = scratch("hook-turns");
    let event = |name: &str, session: &str| serde_json::json!({ "session_id": session, "hook_event_name": name, "cwd": "/", "prompt_id": "p-1" });

    hook(&home, event("UserPromptSubmit", "s-1"));
    assert!(turns(&home).join("s-1.json").exists());
    assert!(turns(&home).join("s-1.lock").exists());
    hook(&home, event("SessionEnd", "s-1"));
    assert!(!turns(&home).join("s-1.json").exists());
    assert!(
        turns(&home).join("s-1.lock").exists(),
        "the end removed the lock"
    );

    // Another hook of the session holds the lock while its end comes: the end says it waits, then removes the record
    // once the other hook lets go.
    hook(&home, event("UserPromptSubmit", "s-held"));
    let (record, lock) = (
        turns(&home).join("s-held.json"),
        turns(&home).join("s-held.lock"),
    );
    let held = fs::File::options().write(true).open(&lock).unwrap();
    held.lock().unwrap();
    let mut command = hook_command(&home);
    command.stderr(std::process::Stdio::piped());
    let mut end = feed(command, &event("SessionEnd", "s-held"));
    // The end's line comes only once it found the lock held and is about to wait for it; an end that never waits
    // closes its stderr with no line.
    let mut said = String::new();
    std::io::BufReader::new(end.stderr.take().unwrap())
        .read_line(&mut said)
        .unwrap();
    assert!(
        said.contains("waits for"),
        "the end did not wait for the lock: {said:?}"
    );
    assert!(
        record.exists(),
        "the end removed the record while another hook held its lock"
    );
    // The other hook puts its record in place, as a write does, and lets go.
    fs::write(&record, fs::read(&record).unwrap()).unwrap();
    held.unlock().unwrap();
    assert!(end.wait().unwrap().success());
    assert!(!record.exists(), "the record came back after the end");
    // The file the other hook waited on is still the session's lock: while it holds it again, a later hook's is taken.
    held.lock().unwrap();
    let later = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock)
        .unwrap();
    assert!(
        later.try_lock().is_err(),
        "a later hook took a lock another hook holds"
    );
    drop((held, later));

    // A session whose end never came: its files are pruned a week later, unless a hook of it holds its lock then.
    hook(&home, event("UserPromptSubmit", "s-old"));
    hook(&home, event("UserPromptSubmit", "s-new"));
    hook(&home, event("UserPromptSubmit", "s-busy"));
    // An ended session's lock, with no record, goes a week later.
    age(&turns(&home).join("s-1.lock"));
    age(&turns(&home).join("s-old.json"));
    age(&turns(&home).join("s-busy.json"));
    // A running session's lock is as old as the session; its record was written now.
    age(&turns(&home).join("s-new.lock"));
    let busy = fs::File::options()
        .write(true)
        .open(turns(&home).join("s-busy.lock"))
        .unwrap();
    busy.lock().unwrap();
    hook(&home, event("SessionStart", "s-2"));
    drop(busy);
    let mut left: Vec<String> = fs::read_dir(turns(&home))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
    assert_eq!(
        left,
        [
            "s-busy.json",
            "s-busy.lock",
            "s-held.lock",
            "s-new.json",
            "s-new.lock"
        ]
    );
}

/// A hook puts a whole new record in the old one's place and never rewrites the old one, so a hook killed
/// mid-write leaves the old record or the new one on disk, never an empty or half one. Here a handle opened on the
/// old record still reads it whole after the next hook's write.
#[test]
fn a_turn_record_is_replaced_whole_never_rewritten_in_place() {
    use std::io::Read;
    let home = scratch("hook-turns-whole");
    let event = |prompt: &str| serde_json::json!({ "session_id": "s-1", "hook_event_name": "UserPromptSubmit", "cwd": "/", "prompt_id": prompt });
    let record = turns(&home).join("s-1.json");

    hook(&home, event("p-1"));
    let mut old = fs::File::open(&record).unwrap();
    let before = fs::read_to_string(&record).unwrap();
    hook(&home, event("p-2"));
    let mut held = String::new();
    old.read_to_string(&mut held).unwrap();
    let after = fs::read_to_string(&record).unwrap();
    let left: Vec<String> = fs::read_dir(turns(&home))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "s-1.json" && name != "s-1.lock")
        .collect();
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
    assert!(
        before.contains("p-1") && after.contains("p-2"),
        "{before} {after}"
    );
    assert_eq!(held, before);
    assert_eq!(left, Vec::<String>::new(), "no temporary file is left");
}

/// Keep a handle across a real prune, as a hook that opened the lock just before taking it can.
/// Each following hook adds a distinct worker to the same session record.
#[cfg(windows)]
#[test]
fn hooks_racing_a_prune_each_write_their_worker_to_the_turn_record() {
    use std::io::{BufRead, BufReader};

    let home = scratch("hook-turns-prune-race");
    let record = turns(&home).join("s-race.json");
    hook(
        &home,
        serde_json::json!({"hook_event_name": "UserPromptSubmit", "session_id": "s-race", "prompt_id": "old"}),
    );
    age(&record);
    let held = fs::File::open(record.with_extension("lock")).unwrap();
    hook(
        &home,
        serde_json::json!({"hook_event_name": "SessionStart", "session_id": "pruner"}),
    );
    assert!(!record.exists(), "the stale record should have been pruned");

    let workers = ["reader", "writer", "reviewer"];
    let writer = |worker: &str| {
        let mut cmd = hook_command(&home);
        cmd.stderr(std::process::Stdio::piped());
        feed(
            cmd,
            &serde_json::json!({"hook_event_name": "PreToolUse", "session_id": "s-race", "agent_id": worker}),
        )
    };
    let mut first = writer(workers[0]);
    // The hook reports its first denied open. A hook that gives up also reports the error and exits.
    let mut line = String::new();
    BufReader::new(first.stderr.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    drop(held);
    for mut child in [first, writer(workers[1]), writer(workers[2])] {
        assert!(child.wait().unwrap().success());
    }
    let saved = fs::read_to_string(record)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    for worker in workers {
        assert!(
            saved
                .as_ref()
                .is_some_and(|r| r["workers"][worker].is_object()),
            "missing {worker}: {saved:?}; first hook: {line}"
        );
    }
}
