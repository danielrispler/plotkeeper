//! What the hook keeps of a session deleted for good (#1540): its records go, and what a resume of it wrote since stays.

use crate::common::scratch;
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    time::{Duration, UNIX_EPOCH},
};
use studio_hook::erase_session;

/// When the session was deleted.
const AT: u64 = 1_796_169_600_000;

/// Writes `name` in `data`, last written at `at`.
fn put(data: &Path, name: &str, at: u64) {
    let file = data.join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, name).unwrap();
    let file = fs::File::options().write(true).open(&file).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_millis(at))
        .unwrap();
}

/// Every file and empty folder under `folder`, by its path in it.
fn all(folder: &Path) -> Vec<String> {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(within) = folders.pop() {
        let entries: Vec<_> = fs::read_dir(&within).unwrap().map(Result::unwrap).collect();
        if entries.is_empty() {
            found.insert(within, ());
            continue;
        }
        for entry in entries {
            if entry.path().is_dir() {
                folders.push(entry.path());
            } else {
                found.insert(entry.path(), ());
            }
        }
    }
    let name = |path: &Path| {
        path.strip_prefix(folder)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/")
    };
    found.keys().map(|path| name(path)).collect()
}

#[test]
fn a_deleted_sessions_records_go_and_those_since_and_of_others_stay() {
    let data = &scratch("erase");
    let records = |id: &str| {
        [
            format!("asks/{id}/n1.answer.json"),
            format!("asks/{id}/n1.json"),
            format!("blocked/{id}/n2.json"),
            format!("passes/{id}/n3.json"),
            // A hook killed as it wrote the record.
            format!("turns/.{id}.json.77.tmp"),
            format!("turns/{id}.json"),
            format!("turns/{id}.lock"),
        ]
    };
    let old = |id: &str| records(id).iter().for_each(|name| put(data, name, AT));
    old("gone");
    old("other");
    // A hook of a resume can wait on the lock, so the prune takes that (`remove_record`).
    let mut others: Vec<String> = records("other").into();
    others.push("turns/gone.lock".into());
    others.sort();

    erase_session(data, "gone", AT).unwrap();
    assert_eq!(all(data), others);
    // Again, with nothing of it left, and for an id that is a path.
    erase_session(data, "gone", AT).unwrap();
    erase_session(&data.join("asks"), "../turns", AT).unwrap();
    assert_eq!(all(data), others);

    // Resumed since: an ask and a turn's record of after the deletion, beside what the deletion had not reached.
    old("gone");
    let since = ["asks/gone/n4.json", "turns/gone.json"];
    since.iter().for_each(|name| put(data, name, AT + 1));
    erase_session(data, "gone", AT).unwrap();
    let mut left = all(data);
    left.retain(|name| !others.contains(name));
    assert_eq!(left, ["asks/gone/n4.json", "turns/gone.json"]);
}

/// A hook that holds the record's lock is waited for, so it can't put its record back after.
#[test]
fn a_deletion_waits_for_the_hook_that_writes_the_record() {
    let data = &scratch("erase-lock");
    let (record, lock) = (data.join("turns/s.json"), data.join("turns/s.lock"));
    put(data, "turns/s.json", AT);
    let held = fs::File::create(&lock).unwrap();
    held.lock().unwrap();
    std::thread::scope(|scope| {
        let erased = scope.spawn(move || erase_session(data, "s", AT));
        std::thread::sleep(Duration::from_millis(100));
        assert!(record.exists(), "the hook holds its lock");
        put(data, "turns/s.json", AT);
        drop(held);
        erased.join().unwrap().unwrap();
    });
    assert_eq!(all(data), ["turns/s.lock"]);
}
