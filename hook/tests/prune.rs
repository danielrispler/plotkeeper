// The event log's growth (danielrispler/plotkeeper#132, spec #1072): the hook leaves out what no reader
// takes, each line goes into its UTC day's file, and a prune deletes the days more than 30 days old. And
// the log's lock (#805): appends and a prune against a held `events.lock`, and the law's scan that every
// writer of the log goes through the hook crate's log code.
use crate::common::{feed, hold, hook, logged, scratch as scratch_home};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    thread,
    time::Duration,
};
use studio_hook::prune;

const DAY: u64 = 24 * 60 * 60 * 1000;
const NOW: u64 = 100 * DAY;

fn scratch(name: &str) -> PathBuf {
    let home = scratch_home(&format!("prune-{name}"));
    fs::create_dir_all(studio_hook::event_log(&home).parent().unwrap()).unwrap();
    home
}

fn lines(path: &Path) -> Vec<Value> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// The live day file the real clock picks today in the log `log`, made with its folder.
fn today(log: &Path) -> PathBuf {
    fs::create_dir_all(log).unwrap();
    let day = studio_workbench::clock::utc_date(studio_workbench::clock::now_ms());
    log.join(format!("{day}.jsonl"))
}

fn write(path: &Path, events: &[Value]) {
    let text: String = events.iter().map(|e| format!("{e}\n")).collect();
    fs::write(path, text).unwrap();
}

fn at(session: &str, ms: u64) -> Value {
    json!({ "session_id": session, "hook_event_name": "PostToolUse", "studio_received_ms": ms })
}

fn edit() -> Value {
    json!({
        "session_id": "s-1",
        "hook_event_name": "PostToolUse",
        "cwd": "/",
        "tool_name": "Edit",
        "tool_response": {
            "filePath": "/w/a.rs",
            "originalFile": "the whole file\n",
            "structuredPatch": [{ "oldStart": 1, "lines": ["-a", "+b"] }],
        },
    })
}

fn read() -> Value {
    json!({
        "session_id": "s-1",
        "hook_event_name": "PostToolUse",
        "cwd": "/",
        "tool_name": "Read",
        "tool_response": { "type": "text", "file": { "filePath": "/w/a.rs", "content": "a\n", "numLines": 1 } },
    })
}

/// A Bash result for the hook, with `response` as its `tool_response`.
fn bash(response: Value) -> Value {
    json!({
        "session_id": "s-1",
        "hook_event_name": "PostToolUse",
        "cwd": "/",
        "tool_name": "Bash",
        "tool_response": response,
    })
}

fn numbered(from: usize, to: usize) -> String {
    (from..=to).map(|n| format!("line {n}\n")).collect()
}

#[test]
fn the_hook_leaves_out_what_no_reader_takes_and_cuts_a_commands_output() {
    let home = scratch("hook");
    let image = json!({
        "session_id": "s-1",
        "hook_event_name": "PostToolUse",
        "cwd": "/",
        "tool_name": "Read",
        "tool_response": { "type": "image", "file": {
            "filePath": "/w/shot.png", "base64": "iVBORw0KGgo", "type": "image/png",
            "originalSize": 1234, "dimensions": { "originalWidth": 10, "originalHeight": 20 } } },
    });
    let long_line = "x".repeat(600_000);
    let euros = "\u{20ac}".repeat(30_000);
    let events = [
        edit(),
        read(),
        image,
        bash(json!({ "stdout": numbered(1, 3000), "stderr": numbered(1, 3000) })),
        bash(json!({ "stdout": long_line, "stderr": "" })),
        bash(json!({ "stdout": euros, "stderr": "" })),
        bash(json!({ "stdout": "ok\nall passed", "stderr": "warn", "bashEditDiff": "-a\n+b" })),
    ];
    for event in events {
        let mut cmd = hook(&home);
        cmd.stdout(Stdio::null());
        assert!(feed(cmd, &event).wait().unwrap().success());
    }

    let logged = logged(&studio_hook::event_log(&home));

    let edit = &logged[0]["tool_response"];
    assert_eq!(edit.get("originalFile"), None);
    assert_eq!(edit["structuredPatch"][0]["lines"], json!(["-a", "+b"]));
    assert_eq!(edit["filePath"], "/w/a.rs");
    let file = &logged[1]["tool_response"]["file"];
    assert_eq!(file.get("content"), None);
    assert_eq!(file["filePath"], "/w/a.rs");
    assert_eq!(file["numLines"], 1);
    let image = &logged[2]["tool_response"]["file"];
    assert_eq!(image.get("base64"), None);
    assert_eq!(image["filePath"], "/w/shot.png");
    assert_eq!(image["type"], "image/png");
    assert_eq!(image["originalSize"], 1234);
    assert_eq!(image["dimensions"]["originalWidth"], 10);
    let many = &logged[3]["tool_response"];
    assert_eq!(many["stdout"], numbered(2961, 3000));
    assert_eq!(many["stderr"], numbered(2961, 3000));
    let single = logged[4]["tool_response"]["stdout"].as_str().unwrap();
    assert_eq!(single.len(), 64 * 1024);
    assert!(single.bytes().all(|b| b == b'x'));
    let multibyte = logged[5]["tool_response"]["stdout"].as_str().unwrap();
    assert_eq!(multibyte.len(), 65_535);
    assert!(multibyte.chars().all(|c| c == '\u{20ac}'));
    let short = &logged[6]["tool_response"];
    assert_eq!(short["stdout"], "ok\nall passed");
    assert_eq!(short["stderr"], "warn");
    assert_eq!(short.get("bashEditDiff"), None);
}

/// Each append picks its day file from its own clock once it holds the lock, so lines on either side of a UTC midnight
/// land in two files, in the order the lock gave; a clock that reads an earlier day than a file already there writes to
/// that newer file, so no line goes into a day once the next day's file exists.
#[test]
fn appends_on_either_side_of_a_utc_midnight_land_in_their_days_files_in_lock_order() {
    const MIDNIGHT: u64 = 1_796_169_600_000; // 2026-12-02T00:00:00Z
    type Files<'a> = &'a [(&'a str, &'a [&'a str])];
    let cases: [(&str, [u64; 2], Files); 3] = [
        (
            "across midnight",
            [MIDNIGHT - 1, MIDNIGHT],
            &[
                ("2026-12-01.jsonl", &["s-0"]),
                ("2026-12-02.jsonl", &["s-1"]),
            ],
        ),
        (
            "same day",
            [MIDNIGHT, MIDNIGHT + DAY - 1],
            &[("2026-12-02.jsonl", &["s-0", "s-1"])],
        ),
        (
            "a clock behind the newest file",
            [MIDNIGHT, MIDNIGHT - 1],
            &[("2026-12-02.jsonl", &["s-0", "s-1"])],
        ),
    ];
    for (name, clocks, expected) in cases {
        let home = scratch(&format!("midnight-{}", name.replace(' ', "-")));
        let log = studio_hook::event_log(&home);
        for (n, clock) in clocks.into_iter().enumerate() {
            let event = at(&format!("s-{n}"), clock);
            let appended = studio_hook::append_at(&log, &event, Duration::from_secs(1), &|| clock);
            assert!(appended.unwrap(), "{name}");
        }

        assert_eq!(day_sessions(&log), expected_files(expected), "{name}");
    }
}

/// A prune deletes a day's files, its live file and its migrated part, once the day is more than 30 days before today in
/// UTC and before the day the saved state stops in, and nothing else: not a newer day, not a file of another name in the log's folder, not the saved state beside it.
#[test]
fn a_prune_deletes_the_days_more_than_30_days_before_today_that_the_saved_state_has_read() {
    const TODAY: u64 = 1_796_169_600_000 + 12 * 60 * 60 * 1000; // 2026-12-02T12:00:00Z
    type Case<'a> = (&'a str, &'a str, &'a [&'a str], &'a [&'a str]);
    let cases: [Case; 5] = [
        (
            "old days",
            "2026-12-02.jsonl",
            &[
                "2026-10-01.migrated.jsonl",
                "2026-11-01.migrated.jsonl",
                "2026-11-01.jsonl",
                "2026-11-02.jsonl",
                "2026-12-02.jsonl",
            ],
            &["2026-11-02.jsonl", "2026-12-02.jsonl"],
        ),
        (
            "a state that stops in an old day",
            "2026-10-30.jsonl",
            &[
                "2026-10-29.jsonl",
                "2026-10-30.migrated.jsonl",
                "2026-10-30.jsonl",
                "2026-10-31.jsonl",
            ],
            &[
                "2026-10-30.migrated.jsonl",
                "2026-10-30.jsonl",
                "2026-10-31.jsonl",
            ],
        ),
        (
            "a position that names no day",
            "",
            &["2026-10-01.jsonl"],
            &["2026-10-01.jsonl"],
        ),
        (
            "no old day",
            "2026-11-02.jsonl",
            &["2026-11-02.jsonl"],
            &["2026-11-02.jsonl"],
        ),
        ("no folder", "2026-12-02.jsonl", &[], &[]),
    ];
    for (name, read_to, files, kept) in cases {
        let home = scratch(&format!("days-{}", name.replace(' ', "-")));
        let log = studio_hook::event_log(&home);
        for file in files {
            fs::create_dir_all(&log).unwrap();
            write(&log.join(file), &[at("s-0", TODAY)]);
        }
        let state = studio_hook::state_file(&log);
        fs::write(&state, "studio-state").unwrap();
        if !files.is_empty() {
            fs::write(log.join("legacy.jsonl"), "{}\n").unwrap();
        }

        prune(&log, TODAY, read_to).unwrap();

        let left: Vec<String> = studio_hook::day_files(&log)
            .unwrap()
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, kept, "{name}");
        assert!(state.exists(), "{name}: the saved state stays");
        assert_eq!(
            log.join("legacy.jsonl").exists(),
            !files.is_empty(),
            "{name}"
        );
    }
}

/// Each day file of the log `log`, in read order, by name, with the sessions of its lines.
fn day_sessions(log: &Path) -> Vec<(String, Vec<String>)> {
    let files = studio_hook::day_files(log).unwrap();
    files
        .iter()
        .map(|file| {
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            let lines = lines(file);
            let sessions = lines
                .iter()
                .map(|l| l["session_id"].as_str().unwrap().to_owned());
            (name, sessions.collect())
        })
        .collect()
}

fn expected_files(files: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    let owned = |sessions: &[&str]| sessions.iter().map(ToString::to_string).collect();
    files
        .iter()
        .map(|(file, sessions)| (file.to_string(), owned(sessions)))
        .collect()
}

/// No reader meets the log's lock: while another writer holds it, the log opens and reads whole, and an append waits for
/// it. An append whose patience outlasts the hold lands once the lock is let go; one whose patience runs out first gives
/// `false` and writes nothing.
// @law: log-writers-hold-the-log-lock
#[test]
fn an_append_against_a_held_lock_lands_once_it_is_let_go_or_writes_nothing_when_its_patience_runs_out()
 {
    for (name, patience, lands) in [
        ("longer", Duration::from_secs(5), true),
        ("shorter", Duration::from_millis(100), false),
    ] {
        let home = scratch(&format!("held-{name}"));
        let log = studio_hook::event_log(&home);
        write(&today(&log), &[at("s-0", NOW)]);
        let held = hold(&log);
        let waiting = {
            let log = log.clone();
            thread::spawn(move || studio_hook::append(&log, &at("s-1", NOW), patience))
        };
        thread::sleep(Duration::from_millis(200));

        assert_eq!(logged(&log), [at("s-0", NOW)], "{name}");
        let appended = if lands {
            assert!(!waiting.is_finished(), "{name}");
            drop(held);
            waiting.join()
        } else {
            let appended = waiting.join();
            drop(held);
            appended
        };
        assert_eq!(appended.unwrap().unwrap(), lands, "{name}");
        let expected: &[Value] = if lands {
            &[at("s-0", NOW), at("s-1", NOW)]
        } else {
            &[at("s-0", NOW)]
        };
        assert_eq!(logged(&log), expected, "{name}");
    }
}

/// A data folder from before the log had a lock file of its own gets one on the first append, and its log keeps its
/// lines.
// @law: log-writers-hold-the-log-lock
#[test]
fn a_data_folder_with_no_lock_file_gets_one_on_the_first_append_and_keeps_its_lines() {
    let home = scratch("no-lock");
    let log = studio_hook::event_log(&home);
    write(&today(&log), &[at("s-0", NOW)]);
    let lock = studio_hook::lock_file(&log);
    assert!(!lock.exists());

    assert!(studio_hook::append(&log, &at("s-1", NOW), Duration::from_secs(1)).unwrap());

    assert!(lock.is_file());
    assert_eq!(logged(&log), [at("s-0", NOW), at("s-1", NOW)]);
}

/// Many appends at once, from threads, give whole lines, none interleaved, in a log that ends with a newline.
// @law: log-writers-hold-the-log-lock
#[test]
fn appends_from_many_threads_at_once_give_whole_lines() {
    let home = scratch("threads");
    let log = studio_hook::event_log(&home);
    let line = |thread: usize, n: usize| json!({ "session_id": format!("s-{thread}-{n}"), "studio_received_ms": NOW, "pad": "x".repeat(20_000) });
    let threads: Vec<_> = (0..8)
        .map(|thread| {
            let log = log.clone();
            thread::spawn(move || {
                for n in 0..20 {
                    let event = line(thread, n);
                    assert!(studio_hook::append(&log, &event, Duration::from_secs(30)).unwrap());
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }

    let text = fs::read_to_string(today(&log)).unwrap();
    assert!(text.ends_with('\n'));
    let mut logged = logged(&log);
    logged.sort_by_key(|l| l["session_id"].as_str().unwrap().to_owned());
    let mut expected: Vec<_> = (0..8)
        .flat_map(|t| (0..20).map(move |n| line(t, n)))
        .collect();
    expected.sort_by_key(|l| l["session_id"].as_str().unwrap().to_owned());
    assert_eq!(logged, expected);
}

/// A line that waits for the lock picks its day once it holds it, by the clock then: a hook that started before
/// midnight and got the lock after it writes to the new day's file, though the line that held the lock went into the
/// day before, so the order the lock grants is the order of the files.
// @law: log-writers-hold-the-log-lock
#[test]
fn a_line_waiting_for_the_lock_picks_its_day_once_it_holds_it() {
    use std::sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    };
    const MIDNIGHT: u64 = 1_796_169_600_000; // 2026-12-02T00:00:00Z
    let home = scratch("waiting-day");
    let log = studio_hook::event_log(&home);
    fs::create_dir_all(&log).unwrap();
    let clock = Arc::new(AtomicU64::new(MIDNIGHT - 1));
    // The lock alone: `hold` would open a day file by the real clock.
    let held = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(studio_hook::lock_file(&log))
        .unwrap();
    held.lock().unwrap();
    let waiting = {
        let (log, clock) = (log.clone(), clock.clone());
        thread::spawn(move || {
            let now = || clock.load(Ordering::Acquire);
            studio_hook::append_at(&log, &at("s-1", NOW), Duration::from_secs(5), &now)
        })
    };
    thread::sleep(Duration::from_millis(200));
    clock.store(MIDNIGHT, Ordering::Release);
    // The holder's line went in before midnight, so no file of the new day is there to steer the waiter to it.
    write(&log.join("2026-12-01.jsonl"), &[at("s-0", NOW)]);
    drop(held);

    assert!(waiting.join().unwrap().unwrap());
    assert_eq!(
        day_sessions(&log),
        expected_files(&[
            ("2026-12-01.jsonl", &["s-0"]),
            ("2026-12-02.jsonl", &["s-1"])
        ])
    );
}

/// A prune deletes the old days only while it holds the lock: it waits for a writer that holds it, and the line that
/// writer appends meanwhile stays in today's file.
// @law: log-writers-hold-the-log-lock
#[test]
fn a_prune_deletes_old_days_only_while_it_holds_the_lock() {
    let home = scratch("prune-held");
    let log = studio_hook::event_log(&home);
    let now = studio_workbench::clock::now_ms();
    let old = log.join(format!(
        "{}.jsonl",
        studio_workbench::clock::utc_date(now - 40 * DAY)
    ));
    write(&today(&log), &[at("recent", now)]);
    write(&old, &[at("old", now - 40 * DAY)]);
    let mut held = hold(&log);
    let pruning = {
        let log = log.clone();
        let read_to = today(&log);
        thread::spawn(move || prune(&log, now, read_to.file_name().unwrap().to_str().unwrap()))
    };
    thread::sleep(Duration::from_millis(300));
    assert!(!pruning.is_finished(), "the prune ran without the lock");
    assert!(old.exists(), "the prune deleted a day without the lock");
    // A hook that got the lock before the prune writes its line.
    std::io::Write::write_all(&mut held, format!("{}\n", at("late", now)).as_bytes()).unwrap();
    drop(held);

    pruning.join().unwrap().unwrap();

    assert!(!old.exists());
    assert_eq!(logged(&log), [at("recent", now), at("late", now)]);
}

/// The migration sets the old log aside only while it holds the lock (spec #1072, "The migration"): it waits for a writer
/// of the old log that holds it, and the line that writer appends meanwhile moves with the old log into `legacy.jsonl`.
// @law: log-writers-hold-the-log-lock
#[test]
fn the_migration_sets_the_old_log_aside_only_while_it_holds_the_lock() {
    let home = scratch("set-aside-held");
    let log = studio_hook::event_log(&home);
    let old = studio_hook::old_log(&log);
    write(&old, &[at("before", NOW)]);
    let held = hold(&log);
    let moving = {
        let log = log.clone();
        thread::spawn(move || studio_hook::set_aside(&log))
    };
    thread::sleep(Duration::from_millis(300));
    assert!(!moving.is_finished(), "the old log moved without the lock");
    // An old hook that got the lock before the migration writes its line.
    let mut file = fs::OpenOptions::new().append(true).open(&old).unwrap();
    std::io::Write::write_all(&mut file, format!("{}\n", at("late", NOW)).as_bytes()).unwrap();
    drop((file, held));

    moving.join().unwrap().unwrap();

    assert!(!old.exists());
    assert_eq!(
        lines(&studio_hook::legacy_file(&log)),
        [at("before", NOW), at("late", NOW)]
    );
}

/// Every writer of the log goes through the hook crate's log code, which takes the lock: outside it, `archive/` and the
/// tests' own helpers, no source file names the event log, its `events/` folder or a day file, and opens a file to
/// write.
// @law: log-writers-hold-the-log-lock
#[test]
fn no_file_but_the_log_code_names_the_log_and_opens_a_file_to_write() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let listed = std::process::Command::new("git")
        .args(["ls-files", "-z", "--", "*.rs"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(listed.status.success());
    let listed = String::from_utf8(listed.stdout).unwrap();
    let ours = listed.split('\0').filter(|file| {
        let helper = file.starts_with("test-support/")
            || file.contains("/tests/")
            || file.ends_with("tests.rs");
        !file.is_empty() && !helper && !file.starts_with("archive/") && *file != "hook/src/lib.rs"
    });
    let names = [
        "events.jsonl",
        "events/",
        "EVENT_LOG",
        "event_log(",
        "event_log_in(",
        "day_files(",
    ];
    let opens = ["OpenOptions", "File::create", "fs::write"];
    let mut found = Vec::new();
    for file in ours {
        let text = fs::read_to_string(root.join(file)).unwrap();
        // Statement by statement: a path bound to a variable in one statement and opened in the next escapes.
        let writes = without_test_modules(&text).split(';').any(|statement| {
            let has = |words: &[&str]| words.iter().any(|w| statement.contains(w));
            has(&names) && has(&opens)
        });
        if writes {
            found.push(file);
        }
    }
    assert!(
        found.is_empty(),
        "names the log and opens a file to write: {found:#?}"
    );
}

/// `text` without its inline test modules, each `#[cfg(test)]` then `mod <name> {` up to its matching `}`. A file's test
/// module is a test helper, and one in a file of its own is left out by its path; a `#[cfg(test)] mod tests;`
/// declaration or a test-only item cuts nothing.
fn without_test_modules(text: &str) -> String {
    const TEST: &str = "#[cfg(test)]";
    let (mut kept, mut rest) = (String::new(), text);
    while let Some(at) = rest.find(TEST) {
        let item = rest[at + TEST.len()..].trim_start();
        let inline = item.strip_prefix("mod ").is_some_and(|module| {
            let name = module.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
            name.trim_start().starts_with('{')
        });
        let open = rest[at..].find('{').map(|i| at + i);
        let Some(open) = open.filter(|_| inline) else {
            kept.push_str(&rest[..at + TEST.len()]);
            rest = &rest[at + TEST.len()..];
            continue;
        };
        kept.push_str(&rest[..at]);
        let mut depth = 0;
        let close = rest[open..].find(|c| {
            depth += match c {
                '{' => 1,
                '}' => -1,
                _ => 0,
            };
            depth == 0
        });
        rest = close.map_or("", |i| &rest[open + i + 1..]);
    }
    kept + rest
}
