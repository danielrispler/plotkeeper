//! Daniel deletes an ended session for good (spec #1521, #1540), over data folders made for the test: no file names it after, what
//! other sessions have stays, whatever stops the deletion the next start finishes it, and only new activity brings its id back.

mod data_folder;
mod isolated_home;
use data_folder::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{Duration, UNIX_EPOCH},
};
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
    cards.add_summary_at(request, summary, 1_000).unwrap();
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
    let offer = |id: &str| json!({ "at": 1_000, "session": id, "id": "1", "kind": "quiz", "outcome": "taken" });
    put(
        folder,
        "offers.jsonl",
        format!("{}\n{}\n", offer(KEPT), offer(GONE)),
    );
    let kept_files = |id: &str| json!({ "session_id": id, "turn": 0, "at": 1_000, "trees": {}, "files": { "files": [], "merged": 0 } });
    // The last line was cut short.
    let cut = format!("{{\"session_id\":\"{GONE}\",\"tu");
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

/// The files that name the deleted session, but for the log's and the ones that keep it: retired cards, and what can't be read.
fn naming(folder: &Folder) -> Vec<String> {
    let stays = ["cards-v1.json", "cards-v2.json", ASIDE_BROKEN, UNREADABLE];
    let files = by_name(folder).into_iter();
    files
        .filter(|(name, text)| {
            let names = names_it(name.as_bytes()) || names_it(text);
            names && !name.starts_with("events/") && !stays.contains(&name.as_str())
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
/// folder names it but those that say so, and all else is as it was. Every file is listed, so one that a later change adds and
/// that names a session fails this until the deletion knows it.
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
        for name in SESSION_STORES {
            assert!(names_it(&before[name]), "{kept:?}: {name} is filled");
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
            let its_own = names_it(name.as_bytes())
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

/// The session is deleted while a change of day moves it and others to their files and the index is written: whichever comes
/// first, it is gone.
#[test]
fn a_session_deleted_while_sessions_move_to_files_is_gone() {
    for wait in [0, 1, 3, 6, 10, 15] {
        let (folder, mut running) = filled(Kept::InMemory, false);
        for n in 0..15 {
            folder.write(&ended(&format!("other-{n}"), "p", MIDNIGHT + 6 * HOUR));
        }
        running.pass_at(MIDNIGHT + DAY);
        let app = running.app.clone();
        std::thread::scope(|threads| {
            threads.spawn(move || {
                std::thread::sleep(Duration::from_millis(wait));
                studio_server::erase_session(&app, GONE).unwrap();
            });
            running.pass_at(MIDNIGHT + 12 * DAY);
        });
        assert_eq!(folder.stored().len(), 16, "all but the one deleted");
        wait_for("the index", || {
            std::fs::read_to_string(folder.path("sessions/index.jsonl"))
                .is_ok_and(|index| index.lines().count() == 16)
        });
        assert_eq!(naming(&folder), Vec::<String>::new(), "after {wait} ms");
        assert_eq!(seen(&running).len(), 16);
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
    let [file] = &deleting(&after)[..] else {
        panic!(
            "one deletion, which waits for its git refs: {:?}",
            deleting(&after)
        );
    };
    files.insert(file.clone(), at_step(&after[file], step));
    for (name, bytes) in after {
        let done = match step {
            "moved" => false,
            "logged" => name.starts_with("events/"),
            "stores" => name.starts_with("events/") || SESSION_STORES.contains(&name.as_str()),
            _ => panic!("{step}"),
        };
        if done {
            files.insert(name, bytes);
        }
    }
    let stopped = Folder::new();
    for (name, bytes) in files {
        put(&stopped, &name, bytes);
    }
    stopped
}

/// plotkeeper stops after a step of a deletion and starts 40 days later: the start finishes it.
#[test]
fn a_start_forty_days_after_a_stop_finishes_the_deletion() {
    for kept in [Kept::InMemory, Kept::Stored] {
        for step in ["moved", "logged", "stores"] {
            let at = format!("{kept:?}, stopped at {step}");
            let folder = stopped_at(step, kept);
            assert_ne!(naming(&folder), Vec::<String>::new(), "{at}");

            let running = folder.start(MIDNIGHT + 52 * DAY);

            assert_eq!(naming(&folder), Vec::<String>::new(), "{at}");
            assert_eq!(unfinished(&running), Vec::<Value>::new(), "{at}");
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
        for step in ["moved", "logged", "stores"] {
            let at = format!("{kept:?}, stopped at {step}");
            let folder = stopped_at(step, kept);
            folder.write(&turn(GONE, "again", back));
            let record = format!("turns/{GONE}.json");
            put(&folder, &record, "new");
            let file = std::fs::File::options()
                .write(true)
                .open(folder.path(&record));
            let time = UNIX_EPOCH + Duration::from_millis(back);
            file.unwrap().set_modified(time).unwrap();
            // The line cut short before it is ended by a start's tidying.
            let new = json!({ "session_id": GONE, "turn": 7, "at": back, "trees": {}, "files": { "files": [], "merged": 0 } });
            folder.append("turn-files.jsonl", &format!("\n{new}\n"));
            if step == "stores" {
                // New lines are read from this step on.
                let mut cards = CardStore::open_beside(&folder.log()).unwrap();
                cards.put_round(round(GONE, "new@1")).unwrap();
            }

            let running = folder.start(back + HOUR);

            assert_eq!(running.turns(GONE), ["again"], "{at}");
            assert_eq!(unfinished(&running), Vec::<Value>::new(), "{at}");
            let cards = running.app.cards();
            let rounds: Vec<_> = cards.rounds(GONE).iter().map(|r| r.turn.clone()).collect();
            let expected: &[&str] = if step == "stores" { &["new@1"] } else { &[] };
            assert_eq!(rounds, expected, "{at}");
            assert!(!cards.ruled_out().contains_key(GONE), "{at}");
            let goal = cards.brief(GONE).and_then(|brief| brief.goal.clone());
            assert_ne!(goal.as_deref(), Some("Old goal."), "{at}");
            drop(cards);
            let files = by_name(&folder);
            assert_eq!(files[&record], b"new", "{at}");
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

/// Puts a folder in the place of the file `name`, so that it can be neither read nor replaced; `mend` undoes it.
fn block(folder: &Folder, name: &str) {
    let path = folder.path(name);
    std::fs::rename(&path, folder.path("aside")).unwrap();
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("in the way"), "").unwrap();
}

fn mend(folder: &Folder, name: &str) {
    std::fs::remove_dir_all(folder.path(name)).unwrap();
    std::fs::rename(folder.path("aside"), folder.path(name)).unwrap();
}

/// A write that fails is the call's error, and the page can list what is left. The next change of day finishes it, and so does the
/// next start.
#[test]
fn what_could_not_be_erased_is_said_and_finished_later() {
    for name in ["offers.jsonl", "summaries.json", "watching.json"] {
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
            assert_eq!(seen(&running), [KEPT.to_owned()].into(), "{at}");

            mend(&folder, name);
            if restarts {
                drop(running);
                running = folder.start(MIDNIGHT + 13 * DAY);
            } else {
                running.pass_at(MIDNIGHT + 13 * DAY);
            }
            assert_eq!(unfinished(&running), Vec::<Value>::new(), "{at}");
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
    assert_eq!(unfinished(&running), Vec::<Value>::new());
    assert!(running.app.cards().rounds(GONE).is_empty());
    drop(running);

    let running = folder.start(back + 3 * HOUR);
    assert_eq!(running.turns(GONE), ["again"]);
}

/// The file of `a` lists `a-2`, the id a `/clear` gave it, and `a-2` is a session of its own (#1726). Once that one is deleted, its
/// id names no other session: resumed, it is a new one, and `a` is as it was.
#[test]
fn a_deleted_sessions_id_does_not_go_to_the_session_that_has_it_as_an_alias() {
    for lost in [&[][..], &["sessions/index.jsonl"], &["studio-state.json"]] {
        let folder = two_with_one_id(false);
        let running = folder.start(MIDNIGHT + 23 * DAY);
        let aliases = || {
            let file = std::fs::read(folder.path("sessions/a.session")).unwrap();
            let line = file.split(|b| *b == b'\n').next().unwrap();
            serde_json::from_slice::<Value>(line).unwrap()["ids"].clone()
        };
        assert_eq!(aliases(), json!(["a", "a-2", "a-3"]));

        erase(&running, "a-2").unwrap();

        assert_eq!(folder.stored(), ["a", "b"]);
        assert_eq!(aliases(), json!(["a", "a-3"]));
        drop(running);
        // As once its git refs are gone: nothing says any more that the id was deleted, but the log.
        std::fs::remove_dir_all(folder.path("deleting")).unwrap();
        for name in lost {
            std::fs::remove_file(folder.path(name)).unwrap();
        }
        let back = MIDNIGHT + 24 * DAY;
        folder.write(&turn("a-2", "again", back));

        let mut running = folder.start(back);

        assert_eq!(running.in_memory(), ["a-2"], "without {lost:?}");
        assert_eq!(running.turns("a-2"), ["again"], "without {lost:?}");
        running.call("select", json!({ "id": "a" })).unwrap();
        assert_eq!(running.turns("a"), ["p1"], "without {lost:?}");
        // Its other alias still names it.
        folder.write(&[line(
            "a-3",
            "StudioRename",
            back + 1,
            json!({ "studio_name": "Back" }),
        )]);
        running.pass_at(back + 1);
        assert_eq!(running.in_memory(), ["a", "a-2"], "without {lost:?}");
    }
}

/// A fork goes on with the subagents of the session it copies: what is kept under such a one's id stays for it.
#[test]
fn a_subagent_that_another_session_has_too_keeps_what_was_written_of_it() {
    for stored in [false, true] {
        let folder = Folder::new();
        write_both(&folder, false);
        folder.write(&turn_with("fork", WORKER, "f1", MIDNIGHT + 7 * HOUR, false));
        folder.write(&[end("fork", MIDNIGHT + 8 * HOUR)]);
        fill_stores(&folder, GONE, WORKER);
        let now = MIDNIGHT + if stored { 12 * DAY } else { DAY };
        let running = folder.start(now);
        assert_eq!(!folder.stored().is_empty(), stored);

        erase(&running, GONE).unwrap();

        let files = by_name(&folder);
        let holds = |name: &str, id: &str| String::from_utf8_lossy(&files[name]).contains(id);
        assert!(holds("agent-summaries.json", WORKER), "stored: {stored}");
        assert!(
            holds("briefs.json", WORKER) && !holds("briefs.json", GONE),
            "stored: {stored}"
        );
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

    erase(&running, GONE).unwrap();

    assert!(!running.app.writing.busy(GONE));
}

/// The frozen file of a deletion at version 1, which stopped after its line was logged: a start reads it, erases what is left of the
/// session and keeps it for its git refs. One of a newer plotkeeper, or one that can't be read, stays as it is and is listed, and
/// its session stays away.
// @law: old-stored-files-load
#[test]
fn the_frozen_deletion_of_version_1_loads() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../understanding/tests/fixtures/stored/deletion-v1/sample.1796180400000");
    let sample = std::fs::read(sample).unwrap();
    let newer = String::from_utf8_lossy(&sample[..13])
        .replace(":1", ":2")
        .into_bytes();
    let newer = [&newer, &sample[13..]].concat();
    let rows: [(&str, Vec<u8>, &str); 3] = [
        (
            "version 1",
            sample.clone(),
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
        assert!(
            list[0]["left"][0].as_str().unwrap().contains(left),
            "{case}: {list:?}"
        );
        let is = std::fs::read(folder.path("deleting/sample.1796180400000")).unwrap();
        assert_eq!(
            is == bytes,
            case != "version 1",
            "{case}: only its step moves on"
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
