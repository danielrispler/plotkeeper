//! Daniel deletes an ended session for good (spec #1521, #1540), over data folders made for the test: no file names it after, what
//! other sessions have stays, whatever stops the deletion the next start finishes it, and only new activity brings its id back.
//! The git refs of its turns go too (#1541), in repositories made for the test.

mod data_folder;
mod isolated_home;
use data_folder::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Arc, atomic::Ordering},
    time::{Duration, UNIX_EPOCH},
};
use studio_test_support::git;
use studio_understanding::{CardStore, Risk, RiskLevel, RiskNotes, SESSION_STORES};

/// The session that is deleted, the id a `/clear` gave it, and its subagent.
const GONE: &str = "5b1e0c7a-2d94-4f63-a8e1-9c3f6d20b417";
const GONE_2: &str = "9a7d3e21-0c4b-4e8f-b6a2-71d5c0e9f384";
const WORKER: &str = "a551b0c4d2e6f8a19";
const IDS: [&str; 3] = [GONE, GONE_2, WORKER];
/// Another one, with a subagent.
const KEPT: &str = "c3f0a8d2-6e17-4b59-9d4c-2a8e5f1b7c06";
const HELPER: &str = "a77e19f3b5c2d4e60";

/// The saved states an earlier start set aside: two whole ones of older formats, and one cut short.
const ASIDE_16: &str = "studio-state.format-16.1000.json";
const ASIDE_19: &str = "studio-state.format-19.2000.json";
const ASIDE_BROKEN: &str = "studio-state.format-18.3000.json";
/// A store that a start could not parse and set aside.
const UNREADABLE: &str = "briefs.unreadable-4000.json";

fn names_it(text: &[u8]) -> bool {
    let text = String::from_utf8_lossy(text);
    IDS.iter().any(|id| text.contains(id))
}

/// A turn that starts the subagent `worker`, with no trees unless `trees`, so that no git ref is left of it.
fn turn_with(id: &str, worker: &str, prompt: &str, at: u64, trees: bool) -> Vec<Value> {
    let mut lines = turn(id, prompt, at);
    let agent = json!({ "agent_id": worker, "agent_type": "Explore", "prompt_id": prompt });
    lines.insert(5, line(id, "SubagentStop", at + 9_300, agent.clone()));
    lines.insert(5, line(id, "SubagentStart", at + 9_200, agent));
    if !trees {
        without_trees(&mut lines);
    }
    lines
}

/// Leaves out what names a worktree: the turn's trees and its calls.
fn without_trees(lines: &mut Vec<Value>) {
    lines.retain(|line| line.get("tool_name").is_none());
    for line in lines {
        let fields = line.as_object_mut().unwrap();
        fields.remove("studio_turn_start");
        fields.remove("studio_turn_end");
    }
}

/// `GONE` with a turn, a `/clear` and a turn of its second id, and `KEPT` with one turn; both end on the first day.
fn write_both(folder: &Folder, trees: bool) {
    folder.write(&turn_with(GONE, WORKER, "p1", MIDNIGHT, trees));
    let mut second = ended(GONE_2, "p2", MIDNIGHT + 2 * HOUR);
    if !trees {
        without_trees(&mut second);
    }
    folder.write(&[
        line(
            GONE,
            "SessionEnd",
            MIDNIGHT + HOUR,
            json!({ "reason": "clear" }),
        ),
        line(
            GONE_2,
            "SessionStart",
            MIDNIGHT + HOUR + 1,
            json!({ "source": "clear" }),
        ),
    ]);
    folder.write(&second);
    folder.write(&turn_with(KEPT, HELPER, "k1", MIDNIGHT + 4 * HOUR, false));
    folder.write(&[end(KEPT, MIDNIGHT + 5 * HOUR)]);
}

/// Fills every store in the data folder for session `id` and its subagent `agent`, through the calls that fill them as plotkeeper
/// runs. Only `retests.json`, which no build writes now, is added to here.
fn fill_stores(folder: &Folder, id: &str, agent: &str) {
    let retests = folder.path("retests.json");
    let mut all: Vec<Value> = std::fs::read(&retests)
        .map(|text| serde_json::from_slice(&text).unwrap())
        .unwrap_or_default();
    let turn = format!("{id}@1000");
    all.push(json!({ "id": format!("retest {turn}"), "of": turn, "session_id": id, "added_at": 9_000, "quiz": null, "taps": [] }));
    std::fs::write(&retests, serde_json::to_string(&all).unwrap()).unwrap();

    let mut cards = CardStore::open_beside(&folder.log()).unwrap();
    for (owner, cite) in [(id, turn.clone()), (agent, format!("{agent}@900"))] {
        cards.set_goal(owner, "Old goal.".into(), 1).unwrap();
        let design = serde_json::from_value(json!([{ "text": "Old.", "cite": cite }])).unwrap();
        cards.set_design(owner, design, 1).unwrap();
    }
    cards.add_agent_summary(agent, "It looked.").unwrap();
    cards.promoted(agent).unwrap();
    let decision = json!([{ "call": format!("toolu_{id}"), "agent": agent, "tool": "Bash", "input": { "command": "git push" },
        "answer": "allow", "at": 1_000, "source": "card" }]);
    let decisions: Vec<_> = serde_json::from_value(decision).unwrap();
    cards.keep_decisions(id, &decisions).unwrap();
    let request = studio_core::SummaryRequest {
        session_id: id.into(),
        id: turn.clone(),
        ..Default::default()
    };
    let summary = serde_json::from_value(json!({ "summary": "Done." })).unwrap();
    cards
        .add_summary_at(request, summary, Vec::new(), 1_000)
        .unwrap();
    cards.put_round(round(id, &turn)).unwrap();
    let part = json!({ "part": "core", "line": "Keeps the line.", "turn": 0 });
    cards
        .put_part_lines(id, &[serde_json::from_value(part).unwrap()])
        .unwrap();
    let note = json!({ "id": format!("{turn}#1"), "session": id, "turn": turn, "at": 1_000, "tag": "agent",
        "text": "Ruled out X: slow.", "quote": "slow", "source": "agent", "parts": ["core"] });
    let note = serde_json::from_value(note).unwrap();
    cards
        .update_ruled_out(id, "/w/app", |entry| entry.notes.push(note))
        .unwrap();
    let ask = studio_understanding::RiskRequest {
        session: id.into(),
        command: "git push".into(),
        cwd: "/w/app".into(),
    };
    let risk = Risk {
        level: RiskLevel::Medium,
        line: "Pushes.".into(),
    };
    let mut notes = RiskNotes::open_beside(&folder.log()).unwrap();
    notes.keep(&ask, Ok(risk), 1_000).unwrap();
}

fn round(id: &str, turn: &str) -> studio_understanding::Round {
    let round = json!({ "session_id": id, "turn": turn, "status": "closed", "added_at": 1_000 });
    serde_json::from_value(round).unwrap()
}

/// Writes `text` to the file `name`, whose folder is made.
fn put(folder: &Folder, name: &str, text: impl AsRef<[u8]>) {
    let path = folder.path(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// [`put`], last written at `at`.
fn put_at(folder: &Folder, name: &str, text: &str, at: u64) {
    put(folder, name, text);
    let file = std::fs::File::options().write(true).open(folder.path(name));
    let time = UNIX_EPOCH + Duration::from_millis(at);
    file.unwrap().set_modified(time).unwrap();
}

/// Fills all that a running plotkeeper, its hook and its earlier builds keep beside the stores, for both sessions.
fn fill_the_rest(folder: &Folder) {
    let state = std::fs::read_to_string(folder.path("studio-state.json")).unwrap();
    let (header, body) = state.split_once('\n').unwrap();
    assert!(header.starts_with("studio-state "));
    put(folder, ASIDE_16, format!("studio-state 16\n{body}"));
    put(folder, ASIDE_19, format!("studio-state 19\n{body}"));
    put(folder, ASIDE_BROKEN, &state[..state.len() - 9]);
    put(folder, UNREADABLE, format!("{{\"{GONE}\":{{"));
    for name in ["cards-v1.json", "cards-v2.json"] {
        let card = json!([{ "request": { "session_id": GONE, "id": format!("{GONE}@1000"), "base": { "files": [] } },
            "card": { "explanation": "Old." }, "taps": [] }]);
        put(folder, name, card.to_string());
    }
    // A line that a crash cut short, the last one. No start tidies the offers.
    let cut = format!("{{\"session\":\"{GONE}\",\"tu");
    let offer = |id: &str| json!({ "at": 1_000, "session": id, "id": "1", "kind": "quiz", "outcome": "taken" });
    put(
        folder,
        "offers.jsonl",
        format!("{}\n{}\n{cut}", offer(KEPT), offer(GONE)),
    );
    let kept_files = |id: &str| json!({ "session_id": id, "turn": 0, "at": 1_000, "trees": {}, "files": { "files": [], "merged": 0 } });
    let lines = format!("{}\n{}\n{cut}", kept_files(GONE), kept_files(KEPT));
    put(folder, "turn-files.jsonl", lines);
    let watched = json!({ "session_id": GONE, "pid": 1, "heartbeat_ms": 1_000 });
    put(folder, "watching.json", watched.to_string());
    put(folder, "roots.json", r#"{"/w/app":"/w/app"}"#);
    for id in [GONE, GONE_2, KEPT] {
        let said = json!({ "session_id": id }).to_string();
        put(folder, &format!("usage/{id}.json"), &said);
        put(folder, &format!("turns/{id}.json"), &said);
        put(folder, &format!("turns/{id}.lock"), "");
        for kept in ["asks", "blocked", "passes"] {
            put(folder, &format!("{kept}/{id}/n1.json"), &said);
        }
        put(folder, &format!(".tmp{}", &id[..6]), &said);
        put(folder, &format!("sessions/.tmp{}", &id[..6]), &said);
    }
    // As a crash leaves what was to be `retests.json` and `agent-summaries.json`.
    for id in [GONE, KEPT] {
        let retests = json!([{ "of": format!("{id}@1000") }]).to_string();
        put(folder, &format!(".tmp-of-{id}"), &retests);
    }
    for agent in [WORKER, HELPER] {
        let summaries = json!({ agent: "It looked." }).to_string();
        put(folder, &format!(".tmp{agent}"), &summaries);
    }
}

/// How the session that is deleted is kept.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kept {
    InMemory,
    Stored,
    Hidden,
}

/// A folder where every place holds both sessions, and a plotkeeper that runs on it.
fn filled(kept: Kept, trees: bool) -> (Folder, Running) {
    let folder = Folder::new();
    write_both(&folder, trees);
    if kept == Kept::Hidden {
        folder.write(&[hide(GONE, MIDNIGHT + 6 * HOUR)]);
    }
    let mut now = MIDNIGHT + DAY;
    drop(folder.start(now));
    fill_stores(&folder, GONE, WORKER);
    fill_stores(&folder, KEPT, HELPER);
    if kept == Kept::Stored {
        now = MIDNIGHT + 12 * DAY;
        let stored = folder.start(now);
        assert_eq!(folder.stored(), [GONE, KEPT]);
        wait_for("the index", || folder.path("sessions/index.jsonl").exists());
        drop(stored);
        // The state of before the move, as an earlier start set it aside.
        let sessions = [GONE, KEPT].map(|id| format!("\"{id}\":{{\"started_at\":1}}"));
        let state = format!(
            "studio-state 19\n{{\"sessions\":{{{}}}}}",
            sessions.join(",")
        );
        let current = std::fs::read(folder.path("studio-state.json")).unwrap();
        put(&folder, "studio-state.json", state);
        fill_the_rest(&folder);
        put(&folder, "studio-state.json", current);
    } else {
        fill_the_rest(&folder);
    }
    let running = folder.start(now);
    // The start tidied it, and watches nothing.
    put(
        &folder,
        "watching.json",
        json!({ "session_id": GONE, "pid": 1, "heartbeat_ms": 1_000 }).to_string(),
    );
    (folder, running)
}

/// What a file must hold once the session is gone: `before` without what is of it, entry by entry. An entry is of a session by its
/// key or by the field that says its session.
fn pruned(name: &str, before: &[u8]) -> Vec<u8> {
    let of_it = |value: &Value| value.as_str().is_some_and(|text| names_it(text.as_bytes()));
    fn prune(value: &mut Value, of_it: &dyn Fn(&Value) -> bool) {
        let goes = |value: &Value| {
            let session = ["/session", "/session_id", "/request/session_id"];
            of_it(value)
                || session
                    .into_iter()
                    .filter_map(|at| value.pointer(at))
                    .any(of_it)
        };
        match value {
            Value::Object(fields) => {
                fields.retain(|key, value| !names_it(key.as_bytes()) && !goes(value));
                fields.values_mut().for_each(|value| prune(value, of_it));
            }
            Value::Array(items) => {
                items.retain(|item| !goes(item));
                items.iter_mut().for_each(|item| prune(item, of_it));
            }
            _ => {}
        }
    }
    let text = std::str::from_utf8(before).unwrap();
    if name.ends_with(".jsonl") {
        let lines = text
            .split_inclusive('\n')
            .filter(|line| !names_it(line.as_bytes()));
        return lines.collect::<String>().into_bytes();
    }
    let (header, body) = text.split_once('\n').unwrap_or(("", text));
    let mut body: Value = serde_json::from_str(body).unwrap_or_else(|e| panic!("{name}: {e}"));
    prune(&mut body, &of_it);
    format!("{header}\n{body}").into_bytes()
}

/// `text` with its JSON written as `pruned` writes it.
fn rewritten(name: &str, text: &[u8]) -> Vec<u8> {
    if name.ends_with(".jsonl") {
        return text.to_vec();
    }
    let text = std::str::from_utf8(text).unwrap();
    let (header, body) = text.split_once('\n').unwrap_or(("", text));
    let body: Value = serde_json::from_str(body).unwrap_or_else(|e| panic!("{name}: {e}"));
    format!("{header}\n{body}").into_bytes()
}

fn by_name(folder: &Folder) -> BTreeMap<String, Vec<u8>> {
    let files = files_of(folder).into_iter();
    files
        .map(|(path, bytes)| (path.to_str().unwrap().replace('\\', "/"), bytes))
        .collect()
}

/// The files that name the deleted session, but for the log's and the ones that keep it: retired cards, what can't be read, and the
/// lock of its turn's record, which is empty and goes with the hook's prune.
fn naming(folder: &Folder) -> Vec<String> {
    let stays = ["cards-v1.json", "cards-v2.json", ASIDE_BROKEN, UNREADABLE];
    let files = by_name(folder).into_iter();
    files
        .filter(|(name, text)| {
            let names = names_it(name.as_bytes()) || names_it(text);
            let lock = name.starts_with("turns/") && name.ends_with(".lock");
            names && !lock && !name.starts_with("events/") && !stays.contains(&name.as_str())
        })
        .map(|(name, _)| name)
        .collect()
}

/// The sessions the page can see, in the list, in History and in the Hidden view.
fn seen(running: &Running) -> BTreeSet<String> {
    let mut seen: BTreeSet<String> = running.in_memory().into_iter().collect();
    seen.extend(running.rows("ended", ""));
    seen.extend(running.rows("hidden", ""));
    seen
}

fn erase(running: &Running, id: &str) -> Result<Value, String> {
    running.call("erase_session", json!({ "id": id }))
}

fn unfinished(running: &Running) -> Vec<Value> {
    let list = running.call("unfinished_deletions", json!({})).unwrap();
    list.as_array().unwrap().clone()
}

/// Wherever the session is, by whichever of its ids it is asked for, and hidden or not: after its deletion no file of the data
/// folder names it but those that say so, and all else is as it was. It sees the files that `filled` fills alone: a file that a later
/// change adds is found by `every_file_that_plotkeeper_writes_is_erased_or_named_here_with_why_not`.
#[test]
fn a_deleted_session_is_in_no_file_and_the_others_are_as_they_were() {
    for (kept, id) in [
        (Kept::InMemory, GONE),
        (Kept::InMemory, GONE_2),
        (Kept::Stored, GONE),
        (Kept::Stored, GONE_2),
        (Kept::Hidden, GONE),
    ] {
        let (folder, running) = filled(kept, false);
        let before = by_name(&folder);
        for name in SESSION_STORES.iter().chain(&FILLED) {
            // A stored session is not in the state, nor one in memory in the index.
            let stored = kept == Kept::Stored;
            let there = match *name {
                "studio-state.json" => !stored,
                "sessions/index.jsonl" => stored,
                _ => true,
            };
            let named = before.get(*name).is_some_and(|text| names_it(text));
            assert_eq!(named, there, "{kept:?}: {name} is filled");
        }
        let facts = running.call("erase_facts", json!({ "id": id })).unwrap();
        let unreadable = json!([UNREADABLE, ASIDE_BROKEN]);
        assert_eq!(
            facts,
            json!({ "retired_cards": true, "unreadable": unreadable })
        );

        erase(&running, id).unwrap();

        assert_eq!(naming(&folder), Vec::<String>::new(), "{kept:?}");
        assert_eq!(unfinished(&running), Vec::<Value>::new());
        assert_eq!(seen(&running), [KEPT.to_owned()].into(), "{kept:?}");
        let after = by_name(&folder);
        for (name, bytes) in &before {
            let its_own = names_it(name.as_bytes()) && !name.ends_with(".lock")
                || name.contains(".tmp") && names_it(bytes)
                || name == "watching.json";
            if its_own {
                assert!(!after.contains_key(name), "{kept:?}: {name}");
            } else if name.starts_with("events/") {
                assert!(after[name].starts_with(bytes), "{kept:?}: {name}");
            } else if !names_it(bytes) || !naming_of(name) {
                assert!(after[name] == *bytes, "{kept:?}: {name}");
            } else {
                let (left, expected) = (rewritten(name, &after[name]), pruned(name, bytes));
                let text = |bytes| String::from_utf8(bytes).unwrap();
                assert_eq!(text(left), text(expected), "{kept:?}: {name}");
            }
        }
        // The saved states lost no other byte: what stays is in them as it was.
        for name in ["studio-state.json", ASIDE_16, ASIDE_19] {
            let start = format!("\"{KEPT}\":");
            let text =
                |files: &BTreeMap<String, Vec<u8>>| String::from_utf8(files[name].clone()).unwrap();
            let (was, is) = (text(&before), text(&after));
            assert_eq!(was.lines().next(), is.lines().next(), "{name}");
            if let Some(at) = was.find(&start) {
                let end = was[at..].find("}}").unwrap() + at;
                assert!(is.contains(&was[at..end]), "{kept:?}: {name}");
            }
        }
    }
}

/// The files beside the stores and the session's own that `filled` puts the session in, for its deletion to take out again.
const FILLED: [&str; 7] = [
    "studio-state.json",
    ASIDE_16,
    "sessions/index.jsonl",
    "turn-files.jsonl",
    "offers.jsonl",
    "watching.json",
    "usage/5b1e0c7a-2d94-4f63-a8e1-9c3f6d20b417.json",
];

/// The files that a deletion erases, by their names in the code, each with a file of `filled` that is one. A name that begins with a
/// placeholder or is an ending says nothing alone, so here and below it stands whole behind the source file that has it.
const ERASED: [&str; 12] = [
    "studio-state.json",
    "studio-state.format-{format}.{ms}.json",
    // `sessions/`.
    "server/src/session_files.rs .session",
    "index.jsonl",
    "turn-files.jsonl",
    "offers.jsonl",
    "watching.json",
    // `turns/` and `asks/<id>/`.
    "hook/src/erase.rs {session}.json",
    "hook/src/lib.rs {session}.json",
    "hook/src/answer.rs {nonce}.json",
    "hook/src/answer.rs {nonce}.answer.json",
    "server/src/erase.rs usage/{id}.json",
];

/// The files of the data folder that a deletion leaves, with why.
const KEPT_FILES: [(&str, &[&str]); 8] = [
    (
        "retired cards, which stay and are said to",
        &["cards.json", "cards-v1.json", "cards-v2.json"],
    ),
    (
        "the event log, whose days are pruned",
        &[
            "events.jsonl",
            "events-archive.jsonl",
            "hook/src/lib.rs .jsonl",
            "hook/src/lib.rs .migrated.jsonl",
            "legacy.jsonl",
        ],
    ),
    (
        "the names of the events the hook dropped, with no session",
        &["drops.txt"],
    ),
    (
        "folders of repositories, with no session",
        &["projects.json", "roots.json", "saved-diffs.json"],
    ),
    (
        "settings, and what the plan, the installed hooks and the running plotkeeper are",
        &[
            "keymap.json",
            "plan-limits.json",
            "plotkeeper.running.json",
            "settings.json",
            "state.json",
            "writer-gate.json",
        ],
    ),
    (
        "of a project, a pull request or a law, never of a session",
        &[
            "backup.json",
            "ci-last.json",
            "edits.json",
            "map-state.json",
            "part-births.json",
            "pending.json",
            "personal.json",
            "ratify-changes.json",
            "ratify.json",
            "scan.json",
            "server/src/back_a_law.rs {id}.json",
            "server/src/back_a_law.rs {}.json",
            "server/src/map_draft.rs .backup.json",
            "server/src/map_draft.rs .edits.json",
            "server/src/map_draft.rs .json",
            "server/src/map_draft.rs .pending.json",
            "server/src/map_draft.rs .scan.json",
            "server/src/map_draft.rs {}.json",
            "server/src/map_draft.rs {}.pending.json",
            "server/src/map_draft.rs {}.update.json",
            "server/src/map_review.rs {pr}.json",
            "server/src/records.rs {name}.json",
            "set-aside.json",
            "shown.json",
        ],
    ),
    (
        "background runs, which are of no session of Daniel's",
        &["background-runs.jsonl", "paused.json"],
    ),
    (
        "days and counts of what the page was used for",
        &["stop-rules.jsonl"],
    ),
];

/// Not in the data folder: files of the user's repositories, of the agents and of a background run's folder, names
/// that say a file holds a secret, and parts of names.
const ELSEWHERE: [&str; 41] = [
    "agent-{agent}.jsonl",
    "agents-map.copy.json",
    "agents-map.json",
    "back-a-law.json",
    "claude-code.json",
    "codex-hooks.json",
    "credentials.json",
    "credentials.txt",
    "cursor-hooks.json",
    "group-facts.txt",
    "harness.json",
    "hooks.json",
    "launch.json",
    "marketplace.json",
    "npm-shrinkwrap.json",
    "package-lock.json",
    "package.json",
    "packages.lock.json",
    "plugin.json",
    "qwen-extension.json",
    "removed.json",
    "run.json",
    "secret.json",
    "secret.txt",
    "secrets.json",
    "secrets.txt",
    "server/src/answer.rs .answer.json",
    "server/src/answer.rs .json",
    "server/src/asks.rs .answer.json",
    "server/src/back_a_law.rs .claude.json",
    "server/src/erase.rs .json",
    "server/src/run_fingerprint.rs {session}.jsonl",
    "server/src/runner.rs ~/.claude.json",
    "service-account*.json",
    "service_account*.json",
    "source.json",
    "srt.json",
    "status.json",
    "system-map.json",
    "transcript_full.jsonl",
    "tsconfig.json",
];

/// Every JSON, text or session file that the code of these crates names is one a deletion erases, in `ERASED`, or is here with why it
/// isn't. A new one fails this until it is in one of the lists: one that holds a session's id or text belongs in `erase_data`, in
/// `filled` and in `ERASED`. The card stores' crate has the same test (`understanding/tests/store.rs`).
///
/// What it can't see: a file with another ending, as `.log`, or with none; a name that isn't one string in the code; and a new file
/// that has the plain name of a listed one in another folder, or whose placeholder is one its source file uses already.
#[test]
fn every_file_that_plotkeeper_writes_is_erased_or_named_here_with_why_not() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let crates = ["core", "hook", "server", "workbench"];
    let mut folders: Vec<_> = crates.map(|c| root.join(c).join("src")).into();
    let mut named = BTreeSet::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if path.is_dir() {
                // A crate's tests in its own folder.
                if name != "tests" {
                    folders.push(path);
                }
                continue;
            }
            if name == "tests.rs" || !name.ends_with(".rs") {
                continue;
            }
            let code = std::fs::read_to_string(&path).unwrap().replace('\r', "");
            let code = code.split("\n#[cfg(test)]\nmod ").next().unwrap();
            let code = code.lines().filter(|l| !l.trim_start().starts_with("//"));
            let code = code.collect::<Vec<_>>().join("\n");
            let files = code.split('"').filter(|text| {
                let ends = [".json", ".jsonl", ".txt", ".session"];
                ends.iter().any(|end| text.ends_with(end)) && !text.contains(char::is_whitespace)
            });
            let source = path.strip_prefix(&root).unwrap().to_str().unwrap();
            let source = source.replace('\\', "/");
            named.extend(files.map(|file| {
                let name = file.rsplit('/').next().unwrap();
                if name.starts_with(['{', '.']) {
                    format!("{source} {file}")
                } else {
                    name.to_owned()
                }
            }));
        }
    }
    let kept = KEPT_FILES.iter().flat_map(|(_, files)| *files);
    let known: BTreeSet<String> = (ERASED.iter().chain(kept).chain(&ELSEWHERE))
        .map(|name| (*name).to_owned())
        .collect();
    let new: Vec<_> = named.difference(&known).collect();
    let gone: Vec<_> = known.difference(&named).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "new: {new:?}, gone: {gone:?}"
    );
}

/// Whether `name` loses the session: not a retired file, nor one that can't be read.
fn naming_of(name: &str) -> bool {
    !["cards-v1.json", "cards-v2.json", ASIDE_BROKEN, UNREADABLE].contains(&name)
}

/// A session deleted for good stays away through a restart, a read of the whole log and an index made anew.
// @law: a-permanently-deleted-session-comes-back-only-with-new-activity
#[test]
fn a_deleted_session_comes_back_only_with_new_activity() {
    let (state, index) = ("studio-state.json", "sessions/index.jsonl");
    for (kept, lost) in [
        (Kept::InMemory, vec![]),
        (Kept::InMemory, vec![state]),
        (Kept::Stored, vec![index]),
        (Kept::Stored, vec![state, index]),
        (Kept::Hidden, vec![state]),
    ] {
        let at = format!("{kept:?}, without {lost:?}");
        let (folder, running) = filled(kept, false);
        erase(&running, GONE).unwrap();
        drop(running);
        for now in [MIDNIGHT + 13 * DAY, MIDNIGHT + 14 * DAY] {
            for name in &lost {
                std::fs::remove_file(folder.path(name)).ok();
            }
            let running = folder.start(now);
            assert_eq!(seen(&running), [KEPT.to_owned()].into(), "{at}");
            assert_eq!(naming(&folder), Vec::<String>::new(), "{at}");
        }

        // Its agent resumes it.
        folder.write(&turn(GONE, "again", MIDNIGHT + 15 * DAY));
        let mut running = folder.start(MIDNIGHT + 15 * DAY);
        assert_eq!(running.turns(GONE), ["again"], "{at}");
        running.pass_at(MIDNIGHT + 15 * DAY + HOUR);
        drop(running);
        std::fs::remove_file(folder.path("studio-state.json")).unwrap();
        let running = folder.start(MIDNIGHT + 16 * DAY);
        assert_eq!(running.turns(GONE), ["again"], "{at}: from the log");
    }
}

/// The page is told that the session it shows is no more, which closes its panel, and that the list has no row of it.
#[test]
fn the_page_is_told_that_the_open_session_is_gone() {
    for kept in [Kept::InMemory, Kept::Stored, Kept::Hidden] {
        let (_folder, mut running) = filled(kept, false);
        let now = MIDNIGHT + 12 * DAY + HOUR;
        running.call("select", json!({ "id": GONE })).unwrap();
        running.pass_at(now);
        let sent = Arc::new(Sent::default());
        running.app.events.set(sent.clone());
        // What the page is told last of `name`.
        let told = |name: &str| {
            let sent = sent.0.lock().unwrap().clone();
            let last = sent.into_iter().rfind(|(n, _)| n == name);
            last.map(|(_, payload)| payload)
        };
        assert_eq!(
            running.call("selected", json!({})).unwrap()["session"]["id"],
            GONE,
            "{kept:?}"
        );

        erase(&running, GONE).unwrap();
        running.pass_at(now);

        let selected = told("selected").expect("the page is told");
        assert_eq!(selected, running.call("selected", json!({})).unwrap());
        assert!(!names_it(selected.to_string().as_bytes()), "{selected}");
        assert!(selected["session"].is_null(), "{kept:?}: {selected}");
        let listed = told("sessions");
        assert_eq!(listed.is_some(), kept == Kept::InMemory, "{kept:?}");
        assert!(!listed.is_some_and(|l| names_it(l.to_string().as_bytes())));
    }
}

/// The session is deleted while a change of day moves it and others to their files and the index is written, or while a start makes
/// a missing index anew: whichever comes first, it is gone.
#[test]
fn a_session_deleted_while_sessions_move_to_files_is_gone() {
    let waits = [0, 1, 3, 6, 10, 15];
    let rows = waits.map(|wait| (wait, false)).into_iter();
    for (wait, no_index) in rows.chain(waits.map(|wait| (wait, true))) {
        let at = format!("after {wait} ms, no index: {no_index}");
        let (folder, mut running) = filled(Kept::InMemory, false);
        for n in 0..15 {
            folder.write(&ended(&format!("other-{n}"), "p", MIDNIGHT + 6 * HOUR));
        }
        let indexed = |sessions: usize| {
            wait_for("the index", || {
                std::fs::read_to_string(folder.path("sessions/index.jsonl"))
                    .is_ok_and(|index| index.lines().count() == sessions)
            });
        };
        running.pass_at(MIDNIGHT + DAY);
        running.written();
        if no_index {
            running.pass_at(MIDNIGHT + 12 * DAY);
            // Written on a thread of its own.
            indexed(17);
            drop(running);
            std::fs::remove_file(folder.path("sessions/index.jsonl")).unwrap();
            running = folder.start(MIDNIGHT + 12 * DAY);
        }
        let app = running.app.clone();
        std::thread::scope(|threads| {
            threads.spawn(move || {
                std::thread::sleep(Duration::from_millis(wait));
                studio_server::erase_session(&app, GONE).unwrap();
            });
            running.pass_at(MIDNIGHT + 12 * DAY);
        });
        assert_eq!(folder.stored().len(), 16, "{at}: all but the one deleted");
        indexed(16);
        assert_eq!(naming(&folder), Vec::<String>::new(), "{at}");
        assert_eq!(seen(&running).len(), 16, "{at}");
    }
}

/// The file in `deleting/`, by its path in the folder.
fn deleting(files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let names = files.keys().filter(|name| name.starts_with("deleting/"));
    names.cloned().collect()
}

/// The deletion's file `bytes` as it was at `step`, of a session with no git ref.
fn at_step(bytes: &[u8], step: &str) -> Vec<u8> {
    let end = bytes.iter().position(|b| *b == b'\n').unwrap();
    let mut said: Value = serde_json::from_slice(&bytes[..end]).unwrap();
    said["step"] = step.into();
    said["repos"] = json!([]);
    [said.to_string().as_bytes(), &bytes[end..]].concat()
}

/// A folder as a plotkeeper left it that stopped once its deletion came to `step`.
fn stopped_at(step: &str, kept: Kept) -> Folder {
    let (folder, running) = filled(kept, true);
    let mut files = by_name(&folder);
    erase(&running, GONE).unwrap();
    drop(running);
    let after = by_name(&folder);
    let deleting = deleting(&after);
    let [file] = &deleting[..] else {
        panic!("one deletion, which waits for its git refs: {deleting:?}");
    };
    let done = |name: &str| match step {
        "moved" => false,
        "logged" => name.starts_with("events/"),
        "stores" => name.starts_with("events/") || SESSION_STORES.contains(&name),
        "files" => !name.starts_with("studio-state.") && !name.contains(".tmp"),
        _ => panic!("{step}"),
    };
    files.retain(|name, _| !done(name));
    files.insert(file.clone(), at_step(&after[file], step));
    for (name, bytes) in after {
        if done(&name) && name != *file {
            files.insert(name, bytes);
        }
    }
    let stopped = Folder::new();
    for (name, bytes) in files {
        put(&stopped, &name, bytes);
    }
    stopped
}

/// plotkeeper stops after a step of a deletion and starts 40 days later: the start finishes it. It takes a saved state that still has
/// the session, which stays away all the same.
#[test]
fn a_start_forty_days_after_a_stop_finishes_the_deletion() {
    for kept in [Kept::InMemory, Kept::Stored] {
        for step in ["moved", "logged", "stores", "files"] {
            let at = format!("{kept:?}, stopped at {step}");
            let folder = stopped_at(step, kept);
            assert_ne!(naming(&folder), Vec::<String>::new(), "{at}");

            let running = folder.start(MIDNIGHT + 52 * DAY);

            assert_eq!(seen(&running), [KEPT.to_owned()].into(), "{at}");
            wait_until_done(&running);
            assert_eq!(naming(&folder), Vec::<String>::new(), "{at}");
            assert_eq!(seen(&running), [KEPT.to_owned()].into(), "{at}");
            let events = by_name(&folder).into_iter();
            let mut events = events.filter(|(name, _)| name.starts_with("events/"));
            let said = |text: &[u8]| String::from_utf8_lossy(text).contains("StudioErase");
            assert!(events.any(|(_, text)| said(&text)), "{at}: the log says it");
        }
    }
}

/// The agent resumes the session between the stop and the next start: that start has the new turn alone, and what is new of it in
/// the hook's records, the kept turn files and the stores stays.
#[test]
fn a_session_resumed_before_its_deletion_was_finished_keeps_what_is_new() {
    let back = MIDNIGHT + 13 * DAY;
    for kept in [Kept::InMemory, Kept::Stored] {
        for step in ["moved", "logged", "stores", "files"] {
            let at = format!("{kept:?}, stopped at {step}");
            let folder = stopped_at(step, kept);
            folder.write(&turn(GONE, "again", back));
            let records = [format!("turns/{GONE}.json"), format!("usage/{GONE}.json")];
            for record in &records {
                put_at(&folder, record, "new", back);
            }
            // The line cut short before it is ended by a start's tidying.
            let new = json!({ "session_id": GONE, "turn": 7, "at": back, "trees": {}, "files": { "files": [], "merged": 0 } });
            folder.append("turn-files.jsonl", &format!("\n{new}\n"));
            let new_lines_are_read = ["stores", "files"].contains(&step);
            if new_lines_are_read {
                // New lines are read from this step on.
                let mut cards = CardStore::open_beside(&folder.log()).unwrap();
                cards.put_round(round(GONE, "new@1")).unwrap();
            }

            let running = folder.start(back + HOUR);

            assert_eq!(running.turns(GONE), ["again"], "{at}");
            wait_until_done(&running);
            let cards = running.app.cards();
            let rounds: Vec<_> = cards.rounds(GONE).iter().map(|r| r.turn.clone()).collect();
            let expected: &[&str] = if new_lines_are_read { &["new@1"] } else { &[] };
            assert_eq!(rounds, expected, "{at}");
            assert!(!cards.ruled_out().contains_key(GONE), "{at}");
            let goal = cards.brief(GONE).and_then(|brief| brief.goal.clone());
            assert_ne!(goal.as_deref(), Some("Old goal."), "{at}");
            drop(cards);
            let files = by_name(&folder);
            for record in &records {
                assert_eq!(files[record], b"new", "{at}: {record}");
            }
            let text = |name: &str| String::from_utf8_lossy(&files[name]).into_owned();
            let lines = text("turn-files.jsonl");
            let of_it: Vec<&str> = lines.lines().filter(|l| l.contains(GONE)).collect();
            assert_eq!(of_it, [new.to_string()], "{at}");
            assert!(!text("offers.jsonl").contains(GONE), "{at}");
            assert!(!text("studio-state.json").contains(GONE_2), "{at}");
        }
    }
}

/// The session comes back, ends and is deleted again while the first deletion waits: each has its own file, and the first one's
/// is as it was.
#[test]
fn a_second_deletion_leaves_the_first_ones_file_alone() {
    let (folder, mut running) = filled(Kept::InMemory, true);
    erase(&running, GONE).unwrap();
    let first = by_name(&folder);
    let [file] = &deleting(&first)[..] else {
        panic!("one file");
    };
    let mut again = ended(GONE, "again", MIDNIGHT + 2 * DAY);
    folder.write(&again);
    running.pass_at(MIDNIGHT + 2 * DAY + 2 * HOUR);
    assert_eq!(running.turns(GONE), ["again"]);

    erase(&running, GONE).unwrap();

    let second = by_name(&folder);
    assert_eq!(deleting(&second).len(), 2);
    assert!(second[file] == first[file]);
    let list = unfinished(&running);
    assert_eq!(list.len(), 2);
    for deletion in &list {
        assert_eq!(deletion["id"], GONE);
        assert_eq!(
            deletion["left"],
            json!(["the git refs of its turns in /w/app"])
        );
    }
    assert!(list[0]["at"].as_u64() < list[1]["at"].as_u64());
    drop(running);
    let running = folder.start(MIDNIGHT + 3 * DAY);
    assert_eq!(unfinished(&running), list, "after a restart");
    // In the moment of an earlier one's file too.
    let taken = MIDNIGHT + 4 * DAY + HOUR;
    put(&folder, &format!("deleting/{GONE}.{taken}"), "not one");
    again = ended(GONE, "third", MIDNIGHT + 4 * DAY);
    without_trees(&mut again);
    folder.write(&again);
    let mut running = running;
    running.pass_at(MIDNIGHT + 4 * DAY + 2 * HOUR);
    erase(&running, GONE).unwrap();
    assert_eq!(
        std::fs::read(folder.path(&format!("deleting/{GONE}.{taken}"))).unwrap(),
        b"not one"
    );
    assert_eq!(seen(&running), [KEPT.to_owned()].into());
}

/// Puts a folder in the place of the file `name`, so that it can be neither read nor replaced; `mend` undoes it. A saved state is
/// one only as a file, so nobody may read it instead.
fn block(folder: &Folder, name: &str) {
    // Unix only: Windows has no mode that keeps its owner from reading a file.
    #[cfg(unix)]
    if name.starts_with("studio-state.") {
        return mode(folder, name, 0o000);
    }
    let path = folder.path(name);
    std::fs::rename(&path, folder.path("aside")).unwrap();
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("in the way"), "").unwrap();
}

#[cfg(unix)]
fn mode(folder: &Folder, name: &str, mode: u32) {
    let mode = std::os::unix::fs::PermissionsExt::from_mode(mode);
    std::fs::set_permissions(folder.path(name), mode).unwrap();
}

fn mend(folder: &Folder, name: &str) {
    #[cfg(unix)]
    if name.starts_with("studio-state.") {
        return mode(folder, name, 0o600);
    }
    std::fs::remove_dir_all(folder.path(name)).unwrap();
    std::fs::rename(folder.path("aside"), folder.path(name)).unwrap();
}

/// A write that fails is the call's error, and the page can list what is left. The next change of day finishes it, and so does the
/// next start.
#[test]
fn what_could_not_be_erased_is_said_and_finished_later() {
    let mut rows = vec!["offers.jsonl", "summaries.json", "watching.json"];
    if cfg!(unix) {
        rows.push(ASIDE_16);
    }
    for name in rows {
        for restarts in [false, true] {
            let at = format!("{name}, a restart: {restarts}");
            let (folder, mut running) = filled(Kept::Stored, false);
            block(&folder, name);

            let failed = erase(&running, GONE).unwrap_err();

            assert!(
                failed.starts_with("The session is deleted, but "),
                "{at}: {failed}"
            );
            let list = unfinished(&running);
            assert_eq!(list.len(), 1, "{at}");
            assert_eq!(list[0]["id"], GONE, "{at}");
            let left = list[0]["left"].as_array().unwrap();
            assert!(
                !left.is_empty() && failed.contains(left[0].as_str().unwrap()),
                "{at}"
            );
            assert_eq!(list[0]["can_forget"], false, "{at}");
            assert_eq!(seen(&running), [KEPT.to_owned()].into(), "{at}");

            mend(&folder, name);
            if restarts {
                drop(running);
                running = folder.start(MIDNIGHT + 13 * DAY);
            } else {
                running.pass_at(MIDNIGHT + 13 * DAY);
            }
            wait_until_done(&running);
            assert_eq!(naming(&folder), Vec::<String>::new(), "{at}");
        }
    }
}

/// With no file in `deleting/`, nothing is deleted.
#[test]
fn a_session_that_can_not_be_moved_is_not_deleted() {
    let (folder, running) = filled(Kept::InMemory, false);
    put(&folder, "deleting", "in the way");
    let before = by_name(&folder);

    let failed = erase(&running, GONE).unwrap_err();

    assert!(
        failed.starts_with("The session was not deleted: "),
        "{failed}"
    );
    assert!(by_name(&folder) == before);
    assert_eq!(seen(&running), [GONE.to_owned(), KEPT.to_owned()].into());
    assert_eq!(unfinished(&running), Vec::<Value>::new());
}

/// The file in `deleting/` can't be made to last: it goes again, or a later start would finish what the page was told did not happen.
// Unix only: the mode keeps the folder from being opened, as a sync does, and Windows syncs none.
#[cfg(unix)]
#[test]
fn a_deletion_that_failed_to_begin_is_not_finished_later() {
    let (folder, running) = filled(Kept::InMemory, false);
    std::fs::create_dir(folder.path("deleting")).unwrap();
    mode(&folder, "deleting", 0o300);

    let failed = erase(&running, GONE).unwrap_err();

    mode(&folder, "deleting", 0o700);
    assert!(
        failed.starts_with("The session was not deleted: "),
        "{failed}"
    );
    assert_eq!(deleting(&by_name(&folder)), Vec::<String>::new());
    drop(running);
    let running = folder.start(MIDNIGHT + DAY + HOUR);
    assert_eq!(seen(&running), [GONE.to_owned(), KEPT.to_owned()].into());
}

/// A start that can't list `sessions/` doesn't know what is there, so it deletes nothing there and leaves the index. The next one
/// finishes the deletion.
// Unix only: the mode keeps the folder from being listed.
#[cfg(unix)]
#[test]
fn a_folder_of_session_files_that_can_not_be_listed_is_left_to_a_later_start() {
    let (folder, running) = filled(Kept::Stored, false);
    drop(running);
    folder.write(&ended(GONE, "again", MIDNIGHT + 13 * DAY));
    drop(folder.start(MIDNIGHT + 13 * DAY + 2 * HOUR));
    let sessions = |files: BTreeMap<String, Vec<u8>>| {
        let files = files.into_iter();
        let files = files.filter(|(name, _)| name.starts_with("sessions/"));
        files.collect::<BTreeMap<_, _>>()
    };
    let before = sessions(by_name(&folder));
    mode(&folder, "sessions", 0o300);
    let running = folder.start(MIDNIGHT + 13 * DAY + 3 * HOUR);
    assert_eq!(running.in_memory(), [GONE]);

    let failed = erase(&running, GONE).unwrap_err();

    mode(&folder, "sessions", 0o700);
    assert!(failed.contains("can't be listed"), "{failed}");
    assert!(sessions(by_name(&folder)) == before);
    drop(running);
    let running = folder.start(MIDNIGHT + 13 * DAY + 4 * HOUR);
    // Its folder, `/w/app`, is no repository here.
    wait_for("nothing but its git refs is left", || {
        unfinished(&running)[0]["can_forget"] == true
    });
    let left = naming(&folder).into_iter();
    let left: Vec<_> = left.filter(|name| !name.starts_with("deleting/")).collect();
    assert_eq!(left, Vec::<String>::new());
    assert_eq!(seen(&running), [KEPT.to_owned()].into());
}

/// The session came back before its deletion was finished, and the page watches it: it stays watched.
#[test]
fn a_resumed_session_stays_watched() {
    for watched in ["by the page", "in the file"] {
        let (folder, mut running) = filled(Kept::InMemory, false);
        block(&folder, "offers.jsonl");
        erase(&running, GONE).unwrap_err();
        let at = unfinished(&running)[0]["at"].as_u64().unwrap();
        folder.write(&turn(GONE, "again", at + 1));
        running.pass_at(at + 20_000);
        assert_eq!(running.turns(GONE), ["again"]);
        if watched == "by the page" {
            let data = folder.0.path();
            let mut watching = running.app.watching();
            watching.watch(data, Some(GONE.into()));
        }
        // As a start's own watching begins with none.
        let heartbeat = at + 1;
        let said = json!({ "session_id": GONE, "pid": 1, "heartbeat_ms": heartbeat }).to_string();
        put(&folder, "watching.json", &said);

        assert_eq!(
            unfinished(&running).len(),
            1,
            "{watched}: not tried again yet"
        );
        mend(&folder, "offers.jsonl");
        let args = json!({ "id": GONE, "at": at });
        running.call("retry_deletion", args).unwrap();

        assert_eq!(unfinished(&running), Vec::<Value>::new(), "{watched}");
        let left = std::fs::read_to_string(folder.path("watching.json"));
        assert_eq!(left.ok(), Some(said), "{watched}");
    }
}

/// While a store still has the deleted session's entries, no later try could tell them from new ones, so a resume is not read
/// yet. Once the store forgot them it is, whole at the next start.
#[test]
fn a_resume_waits_until_the_stores_forgot_the_session() {
    let (folder, mut running) = filled(Kept::InMemory, false);
    block(&folder, "rounds.json");
    erase(&running, GONE).unwrap_err();
    let back = MIDNIGHT + DAY + HOUR;
    folder.write(&turn(GONE, "again", back));
    running.pass_at(back + HOUR);
    assert_eq!(seen(&running), [KEPT.to_owned()].into(), "it waits");

    mend(&folder, "rounds.json");
    folder.write(&[end(GONE, back + 2 * HOUR)]);
    running.pass_at(back + 2 * HOUR);
    wait_until_done(&running);
    assert!(running.app.cards().rounds(GONE).is_empty());
    drop(running);

    let running = folder.start(back + 3 * HOUR);
    assert_eq!(running.turns(GONE), ["again"]);
}

/// The file of `a` lists `a-2`, the id a `/clear` gave it, and `a-2` is a session of its own (#1726). Once that one is deleted, its
/// id names no other session: resumed, it is a new one, and `a` is as it was.
#[test]
fn a_deleted_sessions_id_does_not_go_to_the_session_that_has_it_as_an_alias() {
    let (index, state) = ("sessions/index.jsonl", "studio-state.json");
    // Resumed while plotkeeper runs, or before its next start, which has lost these.
    for (kept, lost) in [
        (Kept::InMemory, None),
        (Kept::Stored, None),
        (Kept::Stored, Some(&[][..])),
        (Kept::Stored, Some(&[index])),
        (Kept::Stored, Some(&[state])),
    ] {
        let at = format!("{kept:?}, without {lost:?}");
        let (folder, day) = match kept {
            Kept::InMemory => (one_id_met_again(false), 14),
            _ => (two_with_one_id(false), 23),
        };
        let mut running = folder.start(MIDNIGHT + day * DAY);
        let aliases = || {
            let file = std::fs::read(folder.path("sessions/a.session")).unwrap();
            let line = file.split(|b| *b == b'\n').next().unwrap();
            serde_json::from_slice::<Value>(line).unwrap()["ids"].clone()
        };
        assert_eq!(aliases(), json!(["a", "a-2", "a-3"]));

        erase(&running, "a-2").unwrap();

        assert!(!folder.stored().contains(&"a-2".into()), "{at}");
        assert_eq!(aliases(), json!(["a", "a-3"]));
        let back = MIDNIGHT + 24 * DAY;
        if let Some(lost) = lost {
            drop(running);
            // As once its git refs are gone: nothing says any more that the id was deleted, but the log.
            std::fs::remove_dir_all(folder.path("deleting")).unwrap();
            for name in lost {
                std::fs::remove_file(folder.path(name)).unwrap();
            }
            folder.write(&turn("a-2", "again", back));
            running = folder.start(back);
        } else {
            folder.write(&turn("a-2", "again", back));
            running.pass_at(back);
        }

        assert_eq!(running.in_memory(), ["a-2"], "{at}");
        assert_eq!(running.turns("a-2"), ["again"], "{at}");
        running.call("select", json!({ "id": "a" })).unwrap();
        assert_eq!(running.turns("a"), ["p1"], "{at}");
        // Its other alias still names it.
        folder.write(&[line(
            "a-3",
            "StudioRename",
            back + 1,
            json!({ "studio_name": "Back" }),
        )]);
        running.pass_at(back + 1);
        assert_eq!(running.in_memory(), ["a", "a-2"], "{at}");
    }
}

/// A case of `what_was_written_of_a_subagent_stays_for_the_session_that_has_it_too`.
struct Shared {
    case: &'static str,
    /// The sessions beside `GONE` and `KEPT`.
    others: fn() -> Vec<Value>,
    deleted: &'static str,
    /// Whether `briefs.json` keeps the subagent's too.
    brief: bool,
}

/// `lines` with no trees, in the folder `cwd`.
fn in_folder(cwd: &str, mut lines: Vec<Value>) -> Vec<Value> {
    without_trees(&mut lines);
    for line in &mut lines {
        line["cwd"] = cwd.into();
    }
    lines
}

/// A fork goes on with the subagents of the session it copies, in any project, and a subagent can be a session of its own, as agy's
/// are. What is kept under such an id stays for the session that is not deleted: of a deleted one that is another's subagent, the
/// summary that the other one shows. So it does when a later start finishes the deletion.
#[test]
fn what_was_written_of_a_subagent_stays_for_the_session_that_has_it_too() {
    fn fork() -> Vec<Value> {
        let mut lines = turn_with("fork", WORKER, "f1", MIDNIGHT + 7 * HOUR, false);
        lines.push(end("fork", MIDNIGHT + 8 * HOUR));
        lines
    }
    let its_own = || in_folder("/w/app", ended(WORKER, "c1", MIDNIGHT + 7 * HOUR));
    let rows = [
        Shared {
            case: "a fork",
            others: fork,
            deleted: GONE,
            brief: true,
        },
        Shared {
            case: "a fork in another project",
            others: || in_folder("/w/other", fork()),
            deleted: GONE,
            brief: true,
        },
        Shared {
            case: "a session of its own",
            others: its_own,
            deleted: GONE,
            brief: true,
        },
        Shared {
            case: "the deleted one is a subagent",
            others: its_own,
            deleted: WORKER,
            brief: false,
        },
    ];
    for row in rows {
        for (stored, stopped) in [(false, false), (true, false), (true, true)] {
            let at = format!("{}, stored: {stored}, stopped: {stopped}", row.case);
            let folder = Folder::new();
            write_both(&folder, false);
            folder.write(&(row.others)());
            fill_stores(&folder, row.deleted, WORKER);
            let now = MIDNIGHT + if stored { 12 * DAY } else { DAY };
            let mut running = folder.start(now);
            assert_eq!(folder.stored().len(), if stored { 3 } else { 0 }, "{at}");

            if stopped {
                block(&folder, "decisions.json");
                erase(&running, row.deleted).unwrap_err();
                drop(running);
                mend(&folder, "decisions.json");
                running = folder.start(now + HOUR);
                wait_until_done(&running);
            } else {
                erase(&running, row.deleted).unwrap();
            }

            let files = by_name(&folder);
            let holds = |name: &str, id: &str| {
                let key = format!("\"{id}\":");
                String::from_utf8_lossy(&files[name]).contains(&key)
            };
            assert!(holds("agent-summaries.json", WORKER), "{at}");
            assert_eq!(holds("briefs.json", WORKER), row.brief, "{at}");
            assert!(!holds("briefs.json", GONE), "{at}");
            assert!(!holds("rounds.json", row.deleted), "{at}");
        }
    }
}

/// Only an ended session that plotkeeper has and can read is deleted, and only once the log is read to its end.
#[test]
fn a_deletion_is_refused_and_changes_nothing() {
    type Make = fn(&Folder);
    let rows: [(&str, Make, &str); 4] = [
        ("unknown", |_| {}, "plotkeeper has no such session"),
        (
            "running",
            |folder| folder.write(&turn(GONE, "p1", MIDNIGHT)),
            "Only an ended session can be deleted for good",
        ),
        (
            "running and hidden",
            |folder| {
                folder.write(&turn(GONE, "p1", MIDNIGHT));
                folder.write(&[hide(GONE, MIDNIGHT + HOUR)]);
            },
            "Only an ended session can be deleted for good",
        ),
        (
            "in a file that can't be read",
            |folder| {
                folder.write(&ended(GONE, "p1", MIDNIGHT));
                folder.start(MIDNIGHT + 12 * DAY);
                let file = folder.path(&format!("sessions/{GONE}.session"));
                let bytes = std::fs::read(&file).unwrap();
                std::fs::write(&file, &bytes[..bytes.len() - 20]).unwrap();
            },
            "This session can't be read from its file",
        ),
    ];
    for (case, make, why) in rows {
        let folder = Folder::new();
        folder.write(&ended(KEPT, "k1", MIDNIGHT + 12 * DAY));
        make(&folder);
        let running = folder.start(MIDNIGHT + 12 * DAY + 2 * HOUR);
        let (files, sessions) = (session_bytes(&folder), seen(&running));
        let refused = erase(&running, GONE).unwrap_err();
        assert!(refused.starts_with(why), "{case}: {refused}");
        assert!(session_bytes(&folder) == files, "{case}");
        assert!(!folder.path("deleting").exists(), "{case}");
        assert_eq!(seen(&running).len(), sessions.len(), "{case}");
    }

    let folder = Folder::new();
    folder.write(&ended(GONE, "p1", MIDNIGHT));
    let app = folder.open();
    let refused = studio_server::erase_session(&app, GONE).unwrap_err();
    assert!(
        refused.starts_with("plotkeeper is still reading"),
        "{refused}"
    );
}

/// The sessions' files and the log.
fn session_bytes(folder: &Folder) -> BTreeMap<String, Vec<u8>> {
    let mut files = by_name(folder);
    files.retain(|name, _| {
        name.ends_with(".session") || name.starts_with("events/") || name == "studio-state.json"
    });
    files
}

/// A summary that waits for Daniel to open its turn waits no more once the session is deleted.
#[test]
fn a_deleted_session_has_nothing_to_come_from_the_writer() {
    let folder = Folder::new();
    folder.write(&ended(KEPT, "k1", MIDNIGHT));
    let mut running = folder.start(MIDNIGHT);
    running.app.core().set_summaries_on_open(true);
    let mut lines = ended(GONE, "p1", MIDNIGHT);
    let stop = lines.iter_mut().find(|l| l["hook_event_name"] == "Stop");
    stop.unwrap()["last_assistant_message"] = "A long reply to sum up. ".repeat(60).into();
    folder.write(&lines);
    running.pass_at(MIDNIGHT + 2 * HOUR);
    let began = std::time::Instant::now();
    while !running.app.writing.busy(GONE) {
        assert!(began.elapsed() < Duration::from_secs(10), "it waits");
        std::thread::sleep(Duration::from_millis(10));
        running.follower.pass();
    }
    running.written();
    assert!(running.app.writing.busy(GONE), "its summary still waits");

    erase(&running, GONE).unwrap();

    assert!(!running.app.writing.busy(GONE));
}

/// The frozen file of a deletion at version 1, which stopped after its line was logged: a start reads it, erases what is left of the
/// session and keeps it for its git refs. One that waits for those alone stays as it is, as its repository is away. One of a newer plotkeeper, or one that can't be read, stays as it is and is listed, and
/// its session stays away.
// @law: old-stored-files-load
#[test]
fn the_frozen_deletion_of_version_1_loads() {
    let frozen = |folder: &str| {
        let stored =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../understanding/tests/fixtures/stored");
        std::fs::read(stored.join(folder).join("sample.1796180400000")).unwrap()
    };
    let sample = frozen("deletion-v1");
    let newer = String::from_utf8_lossy(&sample[..13])
        .replace(":1", ":2")
        .into_bytes();
    let newer = [&newer, &sample[13..]].concat();
    let rows: [(&str, Vec<u8>, &str); 4] = [
        (
            "version 1",
            sample.clone(),
            "the git refs of its turns in /w/app",
        ),
        (
            "only refs left",
            frozen("deletion-v1-2"),
            "the git refs of its turns in /w/app",
        ),
        ("newer", newer, "can't be read: a newer plotkeeper wrote it"),
        ("cut short", sample[..60].to_vec(), "can't be read"),
    ];
    for (case, bytes, left) in rows {
        let folder = Folder::new();
        put(&folder, "deleting/sample.1796180400000", &bytes);
        folder.write(&ended("sample", "p1", 1_796_169_600_000));
        fill_stores(&folder, "sample", "worker-1");
        let running = folder.start(1_796_180_400_000 + DAY);

        assert_eq!(seen(&running), BTreeSet::new(), "{case}");
        let list = unfinished(&running);
        assert_eq!(
            (list[0]["id"].as_str(), list[0]["at"].as_u64()),
            (Some("sample"), Some(1_796_180_400_000))
        );
        wait_for(left, || {
            let list = unfinished(&running);
            list[0]["left"][0].as_str().unwrap().contains(left)
        });
        let is = std::fs::read(folder.path("deleting/sample.1796180400000")).unwrap();
        assert_eq!(
            is == bytes,
            case != "version 1",
            "{case}: what is left of it alone stays"
        );
        let forgot = running.app.cards().rounds("sample").is_empty();
        assert_eq!(forgot, case == "version 1", "{case}");
    }
}

/// A cache that does not parse opens empty and stays, so the page names it before the deletion.
#[test]
fn a_store_that_does_not_parse_is_named_before_the_deletion() {
    let folder = Folder::new();
    folder.write(&ended(GONE, "p1", MIDNIGHT));
    put(&folder, "risk-notes.json", format!("{{\"{GONE}\":{{"));
    let running = folder.start(MIDNIGHT + 2 * HOUR);
    let facts = running.call("erase_facts", json!({ "id": GONE })).unwrap();
    assert_eq!(
        facts,
        json!({ "retired_cards": false, "unreadable": ["risk-notes.json"] })
    );
}

/// Of the session files that can't be read, the page names another session's before the deletion, and not the session's own, an earlier
/// part of what memory has: that one goes with it.
#[test]
fn only_another_sessions_damaged_file_is_named_before_the_deletion() {
    let folder = Folder::new();
    folder.write(&ended(GONE, "p1", MIDNIGHT));
    drop(folder.start(MIDNIGHT + 12 * DAY));
    assert_eq!(folder.stored(), [GONE]);
    folder.write(&ended(GONE, "p2", MIDNIGHT + 13 * DAY));
    drop(folder.start(MIDNIGHT + 13 * DAY + 2 * HOUR));
    let damaged = format!("{{\"version\":1,\"ids\":[\"{GONE}\"],");
    let (own, other) = (format!("sessions/{GONE}.session"), "sessions/x.session");
    put(&folder, &own, &damaged);
    put(&folder, other, &damaged);
    let running = folder.start(MIDNIGHT + 13 * DAY + 3 * HOUR);
    assert_eq!(running.in_memory(), [GONE]);

    let facts = running.call("erase_facts", json!({ "id": GONE })).unwrap();

    // As this system writes a path.
    let named = Path::new("sessions").join("x.session");
    assert_eq!(facts["unreadable"], json!([named]));
    erase(&running, GONE).unwrap();
    assert!(!folder.path(&own).exists());
    assert_eq!(
        std::fs::read_to_string(folder.path(other)).unwrap(),
        damaged
    );
}

/// A folder that can't be synced may lose a rename or a removal in a power cut, so its step is not said to be done, and the next try
/// does it again.
// Unix only: the mode keeps the folder from being opened, as a sync does, and Windows syncs none.
#[cfg(unix)]
#[test]
fn a_step_is_done_only_once_its_folders_are_synced() {
    for (blocked, done) in [
        (".", "logged"),
        ("sessions", "stores"),
        ("usage", "stores"),
        ("asks", "stores"),
        ("turns", "stores"),
    ] {
        let (folder, running) = filled(Kept::Stored, false);
        std::fs::create_dir(folder.path("deleting")).unwrap();
        mode(&folder, blocked, 0o300);

        let failed = erase(&running, GONE).unwrap_err();

        mode(&folder, blocked, 0o700);
        assert!(failed.contains("Permission denied"), "{blocked}: {failed}");
        // The sync's own words: in `turns` the look for what a killed hook left fails too.
        let synced = done != "stores" || failed.contains("the data folder: Permission denied");
        assert!(synced, "{blocked}: {failed}");
        assert_eq!(deletion_in(&folder).0["step"], done, "{blocked}");
        let args = json!({ "id": GONE, "at": unfinished(&running)[0]["at"] });
        running.call("retry_deletion", args).unwrap();
        assert_eq!(naming(&folder), Vec::<String>::new(), "{blocked}");
    }
}

/// A repository in a folder of the test's own, with refs that are of no session and one under the deleted session's name that no
/// turn of it explains.
struct Repository {
    base: tempfile::TempDir,
    /// Its checkout, as git spells it.
    root: String,
}

/// The trees the sessions' turns recorded, each of another text of `a.rs`.
const TEXTS: [&str; 5] = ["zero", "one", "two", "three", "four"];

/// A ref under the deleted session's name that no turn of its explains.
const ODD: &str = "refs/plotkeeper/turns/5b1e0c7a-2d94-4f63-a8e1-9c3f6d20b417/99/deadbeef-start";

impl Repository {
    fn new() -> Self {
        let base = tempfile::tempdir().unwrap();
        let root = studio_test_support::repo_in(base.path(), "app");
        std::fs::write(root.join("a.rs"), "base").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "base"]);
        for name in ["refs/plotkeeper/turns-other/x", "refs/other/keep", ODD] {
            git(&root, &["update-ref", name, "HEAD^{tree}"]);
        }
        git(&root, &["branch", "keep"]);
        git(&root, &["tag", "v1"]);
        let root = git(&root, &["rev-parse", "--show-toplevel"]);
        Repository { base, root }
    }

    fn path(&self) -> &Path {
        Path::new(&self.root)
    }

    /// The tree of `a.rs` with the text `TEXTS[n]`.
    fn tree(&self, n: usize) -> String {
        std::fs::write(self.path().join("a.rs"), TEXTS[n]).unwrap();
        git(self.path(), &["add", "a.rs"]);
        let tree = git(self.path(), &["write-tree"]);
        git(self.path(), &["checkout", "-q", "HEAD", "--", "a.rs"]);
        tree
    }

    /// A linked worktree at `path`, and its root as git spells it.
    fn worktree(&self, path: &str) -> String {
        let at = self.path().join(path);
        git(
            self.path(),
            &["worktree", "add", "-q", "--detach", at.to_str().unwrap()],
        );
        git(&at, &["rev-parse", "--show-toplevel"])
    }

    /// Each ref, with what it points to.
    fn refs(&self) -> Vec<String> {
        let format = "--format=%(refname) [%(symref)] %(objectname)";
        let refs = git(self.path(), &["for-each-ref", format]);
        refs.lines().map(str::to_owned).collect()
    }

    /// Where `HEAD` is, and what is changed in the checkout.
    fn work(&self) -> [String; 3] {
        [
            &["symbolic-ref", "HEAD"][..],
            &["rev-parse", "HEAD"],
            &["status", "--porcelain"],
        ]
        .map(|args| git(self.path(), args))
    }

    fn away(&self) -> std::path::PathBuf {
        self.base.path().join("app-moved")
    }

    fn move_away(&self) {
        std::fs::rename(self.path(), self.away()).unwrap();
    }

    fn move_back(&self) {
        std::fs::rename(self.away(), self.path()).unwrap();
    }
}

/// `turn` in the worktree `root`, with the trees it recorded.
fn turn_in(id: &str, prompt: &str, at: u64, root: &str, trees: [&str; 2]) -> Vec<Value> {
    let mut lines = turn(id, prompt, at);
    for line in &mut lines {
        line["cwd"] = root.into();
        if line["tool_input"].get("file_path").is_some() {
            line["tool_input"]["file_path"] = format!("{root}/a.rs").into();
        }
        for (field, tree) in [
            ("studio_turn_start", trees[0]),
            ("studio_turn_end", trees[1]),
        ] {
            if line.get(field).is_some() {
                line[field] = json!({ root: tree });
            }
        }
    }
    lines
}

fn end_in(id: &str, at: u64, root: &str) -> Value {
    let mut end = end(id, at);
    end["cwd"] = root.into();
    end
}

/// `GONE` with a turn in each of `roots`, and `KEPT` with one in the checkout that has a tree of the first. Both ended, and a
/// start has made their refs.
fn with_refs(repository: &Repository, roots: [&str; 2]) -> (Folder, Running) {
    let folder = Folder::new();
    let trees: Vec<String> = (0..3).map(|n| repository.tree(n)).collect();
    let trees: Vec<&str> = trees.iter().map(String::as_str).collect();
    for (n, root) in roots.into_iter().enumerate() {
        let at = MIDNIGHT + n as u64 * HOUR;
        let prompt = format!("A secret prompt {n}");
        folder.write(&turn_in(GONE, &prompt, at, root, [trees[n], trees[n + 1]]));
    }
    folder.write(&[end_in(GONE, MIDNIGHT + 2 * HOUR, roots[1])]);
    folder.write(&turn_in(
        KEPT,
        "k1",
        MIDNIGHT + 3 * HOUR,
        &repository.root,
        [trees[0], trees[2]],
    ));
    folder.write(&[end_in(KEPT, MIDNIGHT + 4 * HOUR, &repository.root)]);
    let running = folder.start(MIDNIGHT + DAY);
    assert_eq!(
        of(GONE, &repository.refs()).len(),
        5,
        "two a turn, and the odd one"
    );
    assert_eq!(of(KEPT, &repository.refs()).len(), 2);
    (folder, running)
}

/// Those of `refs` under session `id`'s name.
fn of(id: &str, refs: &[String]) -> Vec<String> {
    let start = format!("refs/plotkeeper/turns/{id}/");
    refs.iter()
        .filter(|r| r.starts_with(&start))
        .cloned()
        .collect()
}

/// `refs` once the turns of `GONE` lost theirs.
fn without_its_own(refs: &[String]) -> Vec<String> {
    let its_own = |r: &&String| {
        r.starts_with(&format!("refs/plotkeeper/turns/{GONE}/")) && !r.starts_with(ODD)
    };
    refs.iter().filter(|r| !its_own(r)).cloned().collect()
}

fn wait_until_done(running: &Running) {
    wait_for("the deletion is done", || unfinished(running).is_empty());
}

/// Wherever its turns ran, and whether that worktree is still there: the session's refs go, and every other ref, `HEAD` and the
/// checkout stay as they were.
#[test]
fn a_deleted_session_leaves_no_ref_and_every_other_one_stays() {
    type Change = fn(&Repository, &str);
    let nothing: Change = |_, _| {};
    let remove: Change =
        |r, worktree| drop(git(r.path(), &["worktree", "remove", "--force", worktree]));
    let task = Some(".claude/worktrees/task");
    let rows: [(&str, Option<&str>, Change); 7] = [
        ("in the checkout", None, nothing),
        ("in two worktrees", task, nothing),
        ("in a worktree that was removed", task, remove),
        (
            "in a worktree whose folder was deleted",
            task,
            |_, worktree| {
                std::fs::remove_dir_all(worktree).unwrap();
            },
        ),
        (
            "in a worktree whose folder is a plain one now",
            task,
            |r, worktree| {
                git(r.path(), &["worktree", "remove", "--force", worktree]);
                std::fs::create_dir(worktree).unwrap();
            },
        ),
        (
            "in a worktree elsewhere that was removed",
            Some("../beside"),
            remove,
        ),
        (
            "one was moved to another tree, one is a symbolic ref",
            None,
            |r, _| {
                let its_own = of(GONE, &r.refs());
                let name = |n: usize| its_own[n].split(' ').next().unwrap();
                git(r.path(), &["update-ref", name(0), "HEAD^{tree}"]);
                git(r.path(), &["symbolic-ref", name(3), "refs/heads/keep"]);
            },
        ),
    ];
    for (case, worktree, change) in rows {
        for stored in [false, true] {
            let at = format!("{case}, stored: {stored}");
            let repository = Repository::new();
            let worktree = worktree.map_or(repository.root.clone(), |w| repository.worktree(w));
            let (folder, mut running) = with_refs(&repository, [&repository.root, &worktree]);
            if stored {
                drop(running);
                running = folder.start(MIDNIGHT + 12 * DAY);
                assert_eq!(folder.stored(), [GONE, KEPT], "{at}");
            }
            let made = repository.refs();
            change(&repository, &worktree);
            let (before, work) = (repository.refs(), repository.work());
            let changed = |r: &&String| !made.contains(r);
            let mut expected = without_its_own(&before);
            expected.extend(before.iter().filter(changed).cloned());
            expected.sort();

            erase(&running, GONE).unwrap();

            let mut after = repository.refs();
            after.sort();
            assert_eq!(after, expected, "{at}");
            assert_eq!(repository.work(), work, "{at}");
            assert_eq!(unfinished(&running), Vec::<Value>::new(), "{at}");
            assert_eq!(deleting(&by_name(&folder)), Vec::<String>::new(), "{at}");
        }
    }
}

/// The deletion's file: its first line, and the copies after it.
fn deletion_in(folder: &Folder) -> (Value, String) {
    let files = by_name(folder);
    let [name] = &deleting(&files)[..] else {
        panic!("one file: {:?}", deleting(&files));
    };
    let bytes = &files[name];
    let end = bytes.iter().position(|b| *b == b'\n').unwrap();
    let mut copies = String::new();
    let mut gzip = flate2::read::GzDecoder::new(&bytes[end + 1..]);
    std::io::Read::read_to_string(&mut gzip, &mut copies).unwrap();
    (serde_json::from_slice(&bytes[..end]).unwrap(), copies)
}

/// The repository is moved away: what waits for it holds its path and the session's refs, and nothing else of the session. Once it
/// is back the deletion finishes, whether that is 40 days later, at a start, at a change of day or when the page asks.
#[test]
fn a_deletion_waits_for_a_repository_that_is_away() {
    for back in ["a start", "a change of day", "the page"] {
        let repository = Repository::new();
        let worktree = repository.worktree(".claude/worktrees/task");
        let (folder, mut running) = with_refs(&repository, [&repository.root, &worktree]);
        let (before, work) = (repository.refs(), repository.work());
        repository.move_away();

        erase(&running, GONE).unwrap();

        let list = unfinished(&running);
        let at = &list[0]["at"];
        let left = json!([format!("the git refs of its turns in {}", repository.root)]);
        let expected = json!({ "id": GONE, "at": at, "left": left, "can_forget": true });
        assert_eq!(list, [expected], "{back}");
        let refs: serde_json::Map<String, Value> = (of(GONE, &before).iter())
            .filter(|r| !r.starts_with(ODD))
            .map(|r| r.split_once(" [] ").unwrap())
            .map(|(name, tree)| (name.to_owned(), tree.into()))
            .collect();
        let said = json!({
            "version": 1, "ids": [GONE], "agents": [], "at": at, "step": "data", "project": "",
            "repos": [{ "repo": repository.root, "refs": refs }],
        });
        assert_eq!(deletion_in(&folder), (said, "[]".to_owned()), "{back}");
        assert_eq!(naming(&folder), deleting(&by_name(&folder)), "{back}");

        // Away at each of these too.
        let args = json!({ "id": GONE, "at": at });
        let failed = running.call("retry_deletion", args.clone()).unwrap_err();
        assert!(failed.contains(&repository.root), "{failed}");
        running.pass_at(MIDNIGHT + 40 * DAY);
        drop(running);
        running = folder.start(MIDNIGHT + 41 * DAY);
        assert_eq!(unfinished(&running), list, "{back}");

        repository.move_back();
        match back {
            "a start" => {
                drop(running);
                running = folder.start(MIDNIGHT + 42 * DAY);
            }
            "a change of day" => running.pass_at(MIDNIGHT + 42 * DAY),
            _ => {
                running.call("retry_deletion", args.clone()).unwrap();
                assert_eq!(unfinished(&running), Vec::<Value>::new(), "at once");
                // Another page's click comes after it.
                running.call("retry_deletion", args.clone()).unwrap();
            }
        }
        wait_until_done(&running);
        assert_eq!(repository.refs(), without_its_own(&before), "{back}");
        assert_eq!(repository.work(), work, "{back}");
        assert_eq!(deleting(&by_name(&folder)), Vec::<String>::new(), "{back}");
    }
}

/// The session worked in two repositories, and only the one that isn't its project's is away: the refs in the other go now, and
/// that repository is not taken for the one that is away.
#[test]
fn the_refs_of_a_repository_that_is_there_go_while_another_is_away() {
    let (project, other) = (Repository::new(), Repository::new());
    // `with_refs` counts the refs of one repository.
    let folder = Folder::new();
    let trees = [project.tree(0), other.tree(1)];
    folder.write(&turn_in(
        GONE,
        "p1",
        MIDNIGHT,
        &project.root,
        [&trees[0], &trees[0]],
    ));
    folder.write(&turn_in(
        GONE,
        "p2",
        MIDNIGHT + HOUR,
        &other.root,
        [&trees[1], &trees[1]],
    ));
    folder.write(&[end_in(GONE, MIDNIGHT + 2 * HOUR, &project.root)]);
    let running = folder.start(MIDNIGHT + DAY);
    let (here, there) = (project.refs(), other.refs());
    assert_eq!((of(GONE, &here).len(), of(GONE, &there).len()), (3, 3));
    other.move_away();

    erase(&running, GONE).unwrap();

    assert_eq!(project.refs(), without_its_own(&here));
    let left = json!([format!("the git refs of its turns in {}", other.root)]);
    assert_eq!(unfinished(&running)[0]["left"], left);
    let said = deletion_in(&folder).0.to_string();
    assert!(!said.contains(&project.root), "{said}");

    other.move_back();
    drop(running);
    let running = folder.start(MIDNIGHT + 2 * DAY);
    wait_until_done(&running);
    assert_eq!(other.refs(), without_its_own(&there));
    assert_eq!(project.refs(), without_its_own(&here));
}

/// What stands where the repository was has none of the session's refs: nothing is deleted there, and only a repository's answer
/// ends the deletion.
#[test]
fn a_folder_in_the_place_of_the_repository_loses_nothing() {
    for another in [false, true] {
        let repository = Repository::new();
        let (_folder, running) = with_refs(&repository, [&repository.root; 2]);
        let before = repository.refs();
        repository.move_away();
        std::fs::create_dir(repository.path()).unwrap();
        if another {
            git(repository.path(), &["init", "-q"]);
            git(
                repository.path(),
                &["commit", "-q", "--allow-empty", "-m", "Start"],
            );
            let name = of(GONE, &before)[0].split(' ').next().unwrap().to_owned();
            git(repository.path(), &["update-ref", &name, "HEAD^{tree}"]);
        }
        let there = another.then(|| repository.refs());

        erase(&running, GONE).unwrap();

        assert_eq!(unfinished(&running).is_empty(), another);
        assert_eq!(another.then(|| repository.refs()), there);
        std::fs::remove_dir_all(repository.path()).unwrap();
        repository.move_back();
        assert_eq!(repository.refs(), before, "where it is now nobody looks");
    }
}

/// The session was resumed before its refs could go: a ref that a new turn records too, by the same name and tree, stays, also
/// while that turn runs and once the session is in its file. The old ones go.
#[test]
fn a_resumed_session_keeps_its_new_refs() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Resumed {
        Running,
        InMemory,
        Stored,
    }
    for resumed in [Resumed::Running, Resumed::InMemory, Resumed::Stored] {
        for equal in [true, false] {
            let at = format!("{resumed:?}, an equal tree: {equal}");
            let repository = Repository::new();
            let new = [
                repository.tree(if equal { 0 } else { 3 }),
                repository.tree(4),
            ];
            let (folder, mut running) = with_refs(&repository, [&repository.root; 2]);
            let before = repository.refs();
            repository.move_away();
            erase(&running, GONE).unwrap();
            repository.move_back();
            let back = MIDNIGHT + DAY + HOUR;
            let mut lines = turn_in(GONE, "again", back, &repository.root, [&new[0], &new[1]]);
            lines.push(end_in(GONE, back + HOUR, &repository.root));
            if resumed == Resumed::Running {
                lines.truncate(1);
            }
            folder.write(&lines);
            running.pass_at(back + HOUR);
            assert_eq!(running.turns(GONE), ["again"], "{at}");
            let names = [&before, &before].map(|refs| of(GONE, refs));
            let name = |side: &str| {
                let of_side = |r: &&String| r.contains("/0/") && r.contains(side);
                names[0]
                    .iter()
                    .find(of_side)
                    .unwrap()
                    .split(' ')
                    .next()
                    .unwrap()
                    .to_owned()
            };

            if resumed == Resumed::Stored {
                drop(running);
                running = folder.start(MIDNIGHT + 12 * DAY);
                assert_eq!(folder.stored(), [GONE, KEPT], "{at}");
                wait_until_done(&running);
            } else {
                let args = json!({ "id": GONE, "at": unfinished(&running)[0]["at"] });
                running.call("retry_deletion", args).unwrap();
            }

            let mut expected = without_its_own(&before);
            // One that is not over has made no ref yet, but has the old one's when their trees are equal.
            if resumed != Resumed::Running || equal {
                expected.push(format!("{} [] {}", name("-start"), new[0]));
            }
            if resumed != Resumed::Running {
                expected.push(format!("{} [] {}", name("-end"), new[1]));
            }
            expected.sort();
            let mut after = repository.refs();
            after.sort();
            assert_eq!(after, expected, "{at}");
        }
    }
}

/// A start could not read the whole log, so a session that was resumed may record a ref that it knows nothing of: none goes, also when
/// the page asks. The next start that can read it finishes the deletion.
#[test]
fn refs_wait_for_a_start_that_reads_the_whole_log() {
    let repository = Repository::new();
    let (folder, running) = with_refs(&repository, [&repository.root; 2]);
    let before = repository.refs();
    repository.move_away();
    erase(&running, GONE).unwrap();
    repository.move_back();
    drop(running);
    // It can be opened as no file, or not be read as one.
    let day = studio_workbench::clock::utc_date(MIDNIGHT + DAY);
    let day = folder.path(&format!("events/{day}.jsonl"));
    std::fs::create_dir(&day).unwrap();

    // It saves no state, which `Folder::start` would wait for.
    let app = folder.open();
    let clock = Box::new(|| MIDNIGHT + 2 * DAY);
    let mut follower = studio_server::Follower::with_clock(&app, &folder.log(), clock);
    follower.pass();
    let [deletion] = &studio_server::unfinished_deletions(&app)[..] else {
        panic!("one deletion");
    };
    let failed = studio_server::retry_deletion(&app, GONE, deletion.at).unwrap_err();

    assert!(failed.contains(&repository.root), "{failed}");
    assert_eq!(repository.refs(), before);
    drop((app, follower));
    std::fs::remove_dir(day).unwrap();
    let running = folder.start(MIDNIGHT + 2 * DAY);
    wait_until_done(&running);
    assert_eq!(repository.refs(), without_its_own(&before));
}

/// The session ends and is deleted while the refs of its last turn are being made: the deletion waits for them, and they go.
#[test]
fn refs_that_are_being_made_go_too() {
    let repository = Repository::new();
    let trees = [repository.tree(0), repository.tree(1)];
    let folder = Folder::new();
    let mut running = folder.start(MIDNIGHT);
    let mut lines = turn_in(
        GONE,
        "p1",
        MIDNIGHT,
        &repository.root,
        [&trees[0], &trees[1]],
    );
    lines.push(end_in(GONE, MIDNIGHT + HOUR, &repository.root));
    let recorded = studio_core::Studio::replayed(lines.iter().map(Value::to_string));
    let (_, (name, _)) = studio_understanding::turn_refs(recorded.session(GONE).unwrap())
        .next()
        .unwrap();
    // Git waits for a ref's lock before it makes it.
    let config = ["config", "core.filesRefLockTimeout", "-1"];
    git(repository.path(), &config);
    let lock = repository.path().join(".git").join(format!("{name}.lock"));
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "").unwrap();
    folder.write(&lines);

    let app = running.app.clone();
    let erased = std::thread::scope(|threads| {
        threads.spawn(|| running.pass_at(MIDNIGHT + 2 * HOUR));
        wait_for("the session's end is read", || {
            let core = app.core();
            core.session(GONE)
                .is_some_and(studio_core::Session::has_ended)
        });
        // Time for git to start on the ref.
        std::thread::sleep(Duration::from_millis(500));
        let erased = threads.spawn(|| studio_server::erase_session(&app, GONE));
        std::thread::sleep(Duration::from_millis(500));
        std::fs::remove_file(&lock).unwrap();
        erased.join().unwrap()
    });

    erased.unwrap();
    assert_eq!(unfinished(&running), Vec::<Value>::new());
    let left = of(GONE, &repository.refs());
    assert!(left.iter().all(|r| r.starts_with(ODD)), "{left:?}");
}

/// Git can't delete one of the refs: all stay, the page is told why, and the next start tries again.
#[test]
fn refs_that_git_can_not_delete_are_said_and_go_later() {
    let repository = Repository::new();
    let (folder, running) = with_refs(&repository, [&repository.root; 2]);
    let before = repository.refs();
    let name = of(GONE, &before)[0].split(' ').next().unwrap().to_owned();
    let lock = repository.path().join(".git").join(format!("{name}.lock"));
    std::fs::write(&lock, "").unwrap();

    erase(&running, GONE).unwrap();

    let left = unfinished(&running)[0]["left"].to_string();
    assert!(
        left.contains(&repository.root) && left.contains(".lock"),
        "{left}"
    );
    assert_eq!(repository.refs(), before);
    std::fs::remove_file(lock).unwrap();
    drop(running);
    let running = folder.start(MIDNIGHT + 2 * DAY);
    wait_until_done(&running);
    assert_eq!(repository.refs(), without_its_own(&before));
}

/// plotkeeper stops once git deleted the refs and before the deletion's file is gone: the next start finds none and is done. Of a
/// worktree that is gone nothing but the file can say which repository it was of, so it says so before the refs go.
#[test]
fn a_stop_after_the_refs_are_gone_is_finished_by_the_next_start() {
    for beside in [false, true] {
        let repository = Repository::new();
        let worktree = if beside {
            repository.worktree("../beside")
        } else {
            repository.root.clone()
        };
        let (folder, running) = with_refs(&repository, [&repository.root, &worktree]);
        if beside {
            git(
                repository.path(),
                &["worktree", "remove", "--force", &worktree],
            );
        }
        let before = repository.refs();
        // Git waits for this lock before it deletes a ref, so the file is as it is at that moment.
        git(
            repository.path(),
            &["config", "core.packedRefsTimeout", "-1"],
        );
        let lock = repository.path().join(".git/packed-refs.lock");
        std::fs::write(&lock, "").unwrap();
        let known = |bytes: &[u8]| {
            let line = bytes.split(|b| *b == b'\n').next().unwrap();
            let said: Value = serde_json::from_slice(line).unwrap();
            let repos = said["repos"].as_array().unwrap();
            said["step"] == "data"
                && repos
                    .iter()
                    .all(|r| r["repo"] == repository.root && r["refs"] != json!({}))
        };
        let app = running.app.clone();
        let (bytes, name) = std::thread::scope(|threads| {
            let erased = threads.spawn(move || studio_server::erase_session(&app, GONE));
            // Asked of plotkeeper: Windows refuses to replace a file that is being read, and the deletion would stop there.
            let refs = json!([format!("the git refs of its turns in {}", repository.root)]);
            wait_for("only its refs are left, at the repository", || {
                unfinished(&running)
                    .first()
                    .is_some_and(|d| d["left"] == refs)
            });
            let mut files = std::fs::read_dir(folder.path("deleting")).unwrap();
            let file = files.next().unwrap().unwrap();
            let name = format!("deleting/{}", file.file_name().to_str().unwrap());
            let bytes = std::fs::read(file.path()).unwrap();
            assert!(known(&bytes), "{}", String::from_utf8_lossy(&bytes));
            assert_eq!(repository.refs(), before);
            std::fs::remove_file(&lock).unwrap();
            erased.join().unwrap().unwrap();
            (bytes, name)
        });
        assert_eq!(repository.refs(), without_its_own(&before));
        assert_eq!(deleting(&by_name(&folder)), Vec::<String>::new());
        drop(running);
        put(&folder, &name, bytes);

        let running = folder.start(MIDNIGHT + 2 * DAY);

        wait_until_done(&running);
        assert_eq!(deleting(&by_name(&folder)), Vec::<String>::new());
        assert_eq!(repository.refs(), without_its_own(&before));
    }
}

/// Forget drops what is left when that is git refs alone, and touches no repository. While the session's data is there it would
/// come back, and of a file that can't be read nobody knows, so both stay.
#[test]
fn only_a_deletion_with_nothing_but_refs_left_can_be_forgotten() {
    let repository = Repository::new();
    let (folder, running) = with_refs(&repository, [&repository.root; 2]);
    let before = repository.refs();
    repository.move_away();
    erase(&running, GONE).unwrap();
    let args = json!({ "id": GONE, "at": unfinished(&running)[0]["at"] });
    // Another deletion's time is another deletion.
    let other = json!({ "id": GONE, "at": 1 });
    running.call("forget_deletion", other).unwrap();
    assert_eq!(unfinished(&running).len(), 1);
    let told = studio_server::history_mark(&running.app);
    running.app.list_changed.store(false, Ordering::Release);

    running.call("forget_deletion", args.clone()).unwrap();

    // An open page hears that the deletion is gone, though no row or count of History changes (#1542).
    assert!(running.app.list_changed.load(Ordering::Acquire));
    assert_ne!(studio_server::history_mark(&running.app), told);

    assert_eq!(unfinished(&running), Vec::<Value>::new());
    assert_eq!(naming(&folder), Vec::<String>::new());
    running.call("forget_deletion", args).unwrap();
    repository.move_back();
    drop(running);
    for lost in [None, Some("studio-state.json")] {
        if let Some(name) = lost {
            std::fs::remove_file(folder.path(name)).unwrap();
        }
        let running = folder.start(MIDNIGHT + 2 * DAY);
        assert_eq!(seen(&running), [KEPT.to_owned()].into(), "{lost:?}");
        assert_eq!(unfinished(&running), Vec::<Value>::new());
    }
    assert_eq!(repository.refs(), before);

    let (folder, running) = filled(Kept::InMemory, true);
    block(&folder, "offers.jsonl");
    erase(&running, GONE).unwrap_err();
    put(&folder, &format!("deleting/{KEPT}.5"), "torn");
    drop(running);
    let running = folder.start(MIDNIGHT + DAY + HOUR);
    let list = unfinished(&running);
    let ids: Vec<&str> = list.iter().map(|d| d["id"].as_str().unwrap()).collect();
    assert_eq!(ids, [KEPT, GONE]);
    let files = by_name(&folder);
    for deletion in &list {
        assert_eq!(deletion["can_forget"], false, "{deletion}");
        let args = json!({ "id": deletion["id"], "at": deletion["at"] });
        let refused = running.call("forget_deletion", args.clone()).unwrap_err();
        assert!(refused.contains("can't be forgotten"), "{refused}");
        let failed = running.call("retry_deletion", args).unwrap_err();
        assert!(
            failed.contains(deletion["left"][0].as_str().unwrap()),
            "{failed}"
        );
    }
    assert_eq!(unfinished(&running), list);
    assert!(deleting(&by_name(&folder)) == deleting(&files));
}

/// Git takes long: neither the read loop nor the page waits for it, and a deletion forgotten meanwhile is not written back.
// Unix only: a named pipe in the place of the packed refs holds git up.
#[cfg(unix)]
#[test]
fn nothing_waits_while_git_deletes_the_refs() {
    let repository = Repository::new();
    let (folder, mut running) = with_refs(&repository, [&repository.root; 2]);
    repository.move_away();
    erase(&running, GONE).unwrap();
    repository.move_back();
    let pipe = repository.path().join(".git/packed-refs");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());

    let began = std::time::Instant::now();
    running.pass_at(MIDNIGHT + 2 * DAY);
    // It opens once git reads the pipe, and holds it there.
    let open = || {
        let mut options = std::fs::File::options();
        std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NONBLOCK);
        options.write(true).open(&pipe).ok()
    };
    let held = std::cell::OnceCell::new();
    wait_for("git reads the refs", || {
        open().is_some_and(|pipe| held.set(pipe).is_ok())
    });
    running.pass_at(MIDNIGHT + 2 * DAY + HOUR);
    assert_eq!(seen(&running), [KEPT.to_owned()].into());
    let args = json!({ "id": GONE, "at": unfinished(&running)[0]["at"] });
    running.call("forget_deletion", args).unwrap();
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "git's limit is 30 s"
    );
    std::fs::remove_file(&pipe).unwrap();
    drop(held);

    // The page's next question waits for that work.
    let other = json!({ "id": GONE, "at": 1 });
    running.call("retry_deletion", other).unwrap();
    assert_eq!(unfinished(&running), Vec::<Value>::new());
    assert_eq!(deleting(&by_name(&folder)), Vec::<String>::new());
}

/// A worktree beside the checkout is gone, and its session's project, which had it, can't be asked: both are kept until it can.
#[test]
fn a_worktree_that_is_gone_is_looked_for_in_the_project_once_that_answers() {
    for away in [true, false] {
        let repository = Repository::new();
        let worktree = repository.worktree("../beside");
        let (folder, running) = with_refs(&repository, [&repository.root, &worktree]);
        git(
            repository.path(),
            &["worktree", "remove", "--force", &worktree],
        );
        let before = repository.refs();
        let packed = repository.path().join(".git/packed-refs");
        if away {
            repository.move_away();
        } else {
            std::fs::write(&packed, "not packed refs\n").unwrap();
        }

        erase(&running, GONE).unwrap();

        let left = unfinished(&running)[0]["left"].to_string();
        for path in [&repository.root, &worktree] {
            assert!(left.contains(path.as_str()), "away: {away}: {left}");
        }
        let (said, copies) = deletion_in(&folder);
        assert_eq!(said["project"], repository.root, "away: {away}");
        assert_eq!(copies, "[]");

        if away {
            repository.move_back();
        } else {
            std::fs::remove_file(packed).unwrap();
        }
        drop(running);
        let running = folder.start(MIDNIGHT + 2 * DAY);
        wait_until_done(&running);
        assert_eq!(repository.refs(), without_its_own(&before), "away: {away}");
    }
}

/// The build before #1541 left the copies in the file once all but the refs was erased, and no ref. Two copies can have turns of one
/// number with different trees: whichever the ref points to, it is the session's.
#[test]
fn a_file_of_the_build_before_that_waits_for_its_refs_is_finished() {
    for second in [false, true] {
        let repository = Repository::new();
        let (folder, running) = with_refs(&repository, [&repository.root; 2]);
        let before = repository.refs();
        put(&folder, "offers.jsonl", "");
        block(&folder, "offers.jsonl");
        erase(&running, GONE).unwrap_err();
        drop(running);
        mend(&folder, "offers.jsonl");
        assert_eq!(repository.refs(), before, "they wait for the rest");
        let (mut said, copies) = deletion_in(&folder);
        assert_eq!(
            said["repos"],
            json!([{ "repo": repository.root, "refs": {} }])
        );
        said["step"] = "data".into();
        let [start, other] = [repository.tree(0), repository.tree(4)];
        let mut copies: Vec<Value> = serde_json::from_str(&copies).unwrap();
        let earlier = copies[0].to_string().replace(&start, &other);
        copies.push(serde_json::from_str(&earlier).unwrap());
        let name = deleting(&by_name(&folder)).remove(0);
        let bytes = format!("{said}\n").into_bytes();
        let mut gzip = flate2::write::GzEncoder::new(bytes, flate2::Compression::default());
        std::io::Write::write_all(&mut gzip, json!(copies).to_string().as_bytes()).unwrap();
        put(&folder, &name, gzip.finish().unwrap());
        if second {
            let first = of(GONE, &before)
                .into_iter()
                .find(|r| r.ends_with(&start))
                .unwrap();
            git(
                repository.path(),
                &["update-ref", first.split(' ').next().unwrap(), &other],
            );
        }

        let running = folder.start(MIDNIGHT + 2 * DAY);

        wait_until_done(&running);
        assert_eq!(
            repository.refs(),
            without_its_own(&before),
            "second: {second}"
        );
        assert_eq!(deleting(&by_name(&folder)), Vec::<String>::new());
    }
}
