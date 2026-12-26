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
