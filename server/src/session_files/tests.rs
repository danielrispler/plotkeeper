use super::*;
use serde_json::{Value, json};

/// A stored session is called what the page calls it: `ui/tests/naming.test.mjs` tests `sessionName` with the same cases.
#[test]
fn a_session_is_named_as_the_page_names_it() {
    let table: Value =
        serde_json::from_str(include_str!("../../../ui/tests/session-names.json")).unwrap();
    let cases = table["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    for case in cases {
        let field = |name: &str| case["session"].get(name).unwrap_or(&table["base"][name]);
        let turns = field("turns").as_array().unwrap();
        let start =
            json!({ "session_id": "a", "hook_event_name": "SessionStart", "cwd": "/w/app" });
        let prompt = json!({ "session_id": "a", "hook_event_name": "UserPromptSubmit", "cwd": "/w/app", "prompt": "Go" });
        let stop = json!({ "session_id": "a", "hook_event_name": "Stop", "cwd": "/w/app" });
        let lines = std::iter::once(&start).chain(turns.iter().flat_map(|_| [&prompt, &stop]));
        let studio = Studio::replayed(lines.map(Value::to_string));
        let mut session = studio.session("a").unwrap().clone();
        assert_eq!(session.turns.len(), turns.len());
        for (turn, given) in session.turns.iter_mut().zip(turns) {
            turn.prompt = given["prompt"].as_str().unwrap().into();
            turn.wake_up = given["wake_up"].as_bool().unwrap();
        }
        session.name = field("name").as_str().map(str::to_owned);
        session.prompt_name = field("prompt_name").as_str().map(str::to_owned);
        session.identity = serde_json::from_value(field("identity").clone()).unwrap();
        session.folder_name = field("folder_name").as_str().unwrap().into();
        assert_eq!(shown_name(&session), case["name"], "{}", case["case"]);
    }
}

/// A session's own file is what its id names, also when the file of the session it went on from has the id as an alias: that
/// one was damaged when the next line came (`SessionFiles::takes`). The folder lists its files in any order. A session in memory
/// alone goes before an alias too.
#[test]
fn an_id_names_its_own_file_before_one_that_has_it_as_an_alias() {
    let row = |ids: &[&str]| {
        let mut summary = Summary::unread(ids[0].into(), 1);
        summary.ids = ids.iter().map(ToString::to_string).collect();
        Row {
            stamp: None,
            summary,
        }
    };
    let files: [&[&str]; 2] = [&["a", "b", "c"], &["b"]];
    for order in [[0, 1], [1, 0]] {
        let folder = tempfile::tempdir().unwrap();
        let mut known = SessionFiles::open(folder.path().into());
        for file in order {
            known.know(row(files[file]), FileState::Unchecked);
        }
        let named = ["a", "b", "c"].map(|id| known.find(id).unwrap().id());
        assert_eq!(named, ["a", "b", "a"], "{order:?}");

        // By the sessions in memory: which each id names, and the ids that are `a`'s alone, which are what it comes back with.
        let start = |id: &str, source: &str| json!({ "session_id": id, "hook_event_name": "SessionStart", "cwd": "/w/app", "source": source });
        let clear = json!({ "session_id": "a", "hook_event_name": "SessionEnd", "cwd": "/w/app", "reason": "clear" });
        let went_on = vec![start("a", "startup"), clear, start("d", "clear")];
        for (memory, named, alone) in [
            (vec![], ["a", "b", "a"], &["a", "c"][..]),
            (vec![start("c", "startup")], ["a", "b", "c"], &["a"]),
            (went_on, ["a", "b", "a"], &["a", "d", "c"]),
        ] {
            let core = Studio::replayed(memory.iter().map(Value::to_string));
            let names = ["a", "b", "c"].map(|id| known.named(&core, id).unwrap());
            assert_eq!(names, named, "{memory:?}");
            assert_eq!(known.ids_alone(&core, "a"), alone, "{memory:?}");
            assert_eq!(known.ids_alone(&core, "b"), ["b"], "{memory:?}");
        }
        assert_eq!(known.named(&Studio::default(), "d"), None);
    }
}
