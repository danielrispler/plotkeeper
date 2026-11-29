//! Answering from the card (danielrispler/Falinks#461, decision 16): the shell's side of the answer hook's files
//! (`studio_hook::answer`). The window calls `watch` when the session whose view shows changes; each
//! pass of the read loop then keeps the watching file's heartbeat fresh and sends that session's open
//! requests, every one of them, oldest first (#892), as an `ask` event when they change, in the same pass as the
//! session list (danielrispler/Falinks#569). The window calls `alive` every second, and the heartbeat stops once it
//! has been silent for `STALE_MS`, so a frozen window hands a permission to the terminal; a plan or a question waits
//! on while the server runs. `answer` writes the reply that echoes the request's nonce.

use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use studio_hook::answer;

pub fn data() -> Result<PathBuf, String> {
    Ok(studio_hook::data_dir(
        &std::env::home_dir().ok_or("no home directory")?,
    ))
}

/// The session whose view the window shows, and its open requests as last sent.
#[derive(Default)]
pub struct Watching {
    session: Option<String>,
    asks: Value,
    /// When the window last showed life, by `watch` or `alive`.
    alive_ms: u64,
}

impl Watching {
    /// Watches `session`, or none, and returns its open requests.
    pub fn watch(&mut self, data: &Path, session: Option<String>) -> Value {
        self.session = session.filter(|s| answer::is_file_safe(s));
        self.asks = Value::Null;
        let now = answer::now_ms();
        self.alive(now);
        self.pass(data, now).unwrap_or_default()
    }

    /// The window showed life at `now`.
    pub fn alive(&mut self, now: u64) {
        self.alive_ms = now;
    }

    /// One pass of the read loop at `now`: refreshes the heartbeat, or removes the watching file when
    /// the window has been silent for `STALE_MS`, and returns the open requests, a list, when they changed.
    pub fn pass(&mut self, data: &Path, now: u64) -> Option<Value> {
        let watching = answer::watching_file(data);
        let silent = now.saturating_sub(self.alive_ms) > answer::STALE_MS;
        if silent {
            // Best effort: a file already gone is fine.
            fs::remove_file(&watching).ok();
        } else {
            let heartbeat = json!({ "session_id": self.session, "pid": std::process::id(), "heartbeat_ms": now });
            if let Err(e) = answer::write_private(&watching, &heartbeat) {
                log::warn!("keep watching: {e}");
            }
        }
        let asks = match &self.session {
            None => Vec::new(),
            Some(session) => asks(data, session),
        };
        let asks = Value::from(asks);
        (asks != self.asks).then(|| {
            self.asks = asks.clone();
            asks
        })
    }
}

/// Every open request of `session`, oldest first: each `<nonce>.json` in its folder, leaving out the answers and the
/// hook's temp files.
pub(crate) fn asks(data: &Path, session: &str) -> Vec<Value> {
    let Ok(entries) = fs::read_dir(answer::asks_dir(data, session)) else {
        return Vec::new();
    };
    let mut asks: Vec<Value> = entries
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let name = path.file_name()?.to_str()?;
            let ask = name.ends_with(".json")
                && !name.ends_with(".answer.json")
                && !name.starts_with('.');
            ask.then(|| serde_json::from_str(&fs::read_to_string(&path).ok()?).ok())?
        })
        .collect();
    asks.sort_by_key(|ask: &Value| (ask["asked_ms"].as_u64(), ask["nonce"].to_string()));
    asks
}

/// The window shows `session`'s view, or none (`None`, also while the window is hidden). Returns the
/// session's open requests.
pub fn watch(session: Option<String>, watching: &Mutex<Watching>) -> Result<Value, String> {
    Ok(watching.lock().unwrap().watch(&data()?, session))
}

/// The window is alive: it calls this every second while it is visible.
pub fn alive(watching: &Mutex<Watching>) {
    watching.lock().unwrap().alive(answer::now_ms());
}

/// Daniel answered `session`'s request `nonce` from its card: for a question, `answers` maps each
/// question to a label, or a multi-select's to its labels; for a plan or a permission, `decision` is
/// `allow` or `deny` (danielrispler/Falinks#478). Neither answers in the terminal.
pub fn answer(
    session: String,
    nonce: String,
    answers: Option<Value>,
    decision: Option<answer::Verdict>,
) -> Result<(), String> {
    if !answer::is_file_safe(&session) {
        return Err("not a session id".into());
    }
    // The nonce names the answer's file (#892).
    if !answer::is_file_safe(&nonce) {
        return Err("not a request's nonce".into());
    }
    let mut reply = json!({ "nonce": nonce });
    if let Some(answers) = answers {
        reply["answers"] = answers;
    }
    if let Some(decision) = decision {
        reply["decision"] = json!(decision);
    }
    answer::write_private(&answer::answer_file(&data()?, &session, &nonce), &reply)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::Watching;
    use serde_json::{Value, json};
    use studio_hook::answer;

    /// danielrispler/Falinks#569: the read loop's pass that reads the requests carries them to the window, so a question
    /// docks within the loop's delay; a pass with nothing new sends nothing. Every ask of the session is sent, oldest
    /// first, so a second ask does not hide the first (#892).
    #[test]
    fn a_pass_sends_every_request_of_the_watched_session_once_it_appears() {
        let data = tempfile::tempdir().unwrap();
        let ask_in = |session: &str, nonce: &str, at: u64| {
            let ask = json!({ "nonce": nonce, "tool_name": "AskUserQuestion", "asked_ms": at });
            answer::write_private(&answer::ask_file(data.path(), session, nonce), &ask).unwrap();
            ask
        };
        let mut watching = Watching::default();
        assert_eq!(watching.watch(data.path(), Some("s1".into())), json!([]));
        assert!(answer::watched(data.path(), "s1"));
        assert_eq!(watching.pass(data.path(), answer::now_ms()), None);

        let first = ask_in("s1", "n1", 2);
        assert_eq!(
            watching.pass(data.path(), answer::now_ms()),
            Some(json!([first]))
        );
        assert_eq!(watching.pass(data.path(), answer::now_ms()), None);

        // An earlier ask, an answer file beside it and another session's ask.
        let earlier = ask_in("s1", "n0", 1);
        let answer = json!({ "nonce": "n1", "decision": "allow" });
        answer::write_private(&answer::answer_file(data.path(), "s1", "n1"), &answer).unwrap();
        ask_in("s2", "n2", 3);
        assert_eq!(
            watching.pass(data.path(), answer::now_ms()),
            Some(json!([earlier, first]))
        );
        assert_eq!(
            watching.watch(data.path(), Some("s1".into())),
            json!([earlier, first])
        );

        std::fs::remove_file(answer::ask_file(data.path(), "s1", "n0")).unwrap();
        std::fs::remove_file(answer::ask_file(data.path(), "s1", "n1")).unwrap();
        assert_eq!(
            watching.pass(data.path(), answer::now_ms()),
            Some(json!([]))
        );
    }

    /// danielrispler/Falinks#569: once the answer hook's request and the `PreToolUse` line are both there, the read loop's
    /// pass that reads the line, and sets needs you, also carries the request to the window.
    #[test]
    fn an_open_question_reaches_the_window_in_the_pass_that_sets_needs_you() {
        let data = tempfile::tempdir().unwrap();
        let mut studio = studio_core::Studio::default();
        let line = |name: &str, at: u64, extra: Value| {
            let mut line = json!({ "session_id": "s1", "hook_event_name": name, "cwd": "/",
                "studio_received_ms": at });
            line.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            line.to_string()
        };
        studio.apply(&line("SessionStart", 1_000, json!({ "source": "startup" })));
        studio.apply(&line(
            "UserPromptSubmit",
            2_000,
            json!({ "prompt": "Plan it.", "prompt_id": "p-1" }),
        ));
        let mut watching = Watching::default();
        watching.watch(data.path(), Some("s1".into()));
        let input = json!({ "questions": [{ "question": "Which base?", "options": [] }] });
        let call = json!({ "tool_name": "AskUserQuestion", "tool_use_id": "toolu_ask",
            "tool_input": input.clone(), "prompt_id": "p-1" });

        let ask = json!({ "nonce": "n1", "tool_name": "AskUserQuestion", "tool_input": input });
        answer::write_private(&answer::ask_file(data.path(), "s1", "n1"), &ask).unwrap();
        studio.apply(&line("PreToolUse", 3_000, call));
        let sent = watching.pass(data.path(), answer::now_ms());

        let state = studio.session("s1").unwrap().state;
        assert_eq!(state, studio_core::State::NeedsYou);
        assert_eq!(sent, Some(json!([ask])));
    }

    /// danielrispler/Falinks#569: the read loop keeps the heartbeat only while the window shows life, so a frozen window
    /// hands a question to the terminal after `STALE_MS`, not after the hook's whole timeout.
    #[test]
    fn a_window_that_stops_answering_stops_the_hook_waiting() {
        let data = tempfile::tempdir().unwrap();
        let mut watching = Watching::default();
        let now = answer::now_ms();
        watching.watch(data.path(), Some("s1".into()));

        watching.pass(data.path(), now + answer::STALE_MS);
        assert!(answer::watched(data.path(), "s1"));

        watching.pass(data.path(), now + answer::STALE_MS + 1_000);
        assert!(!answer::watched(data.path(), "s1"));

        watching.alive(now + answer::STALE_MS + 1_000);
        watching.pass(data.path(), now + answer::STALE_MS + 1_000);
        assert!(answer::watched(data.path(), "s1"));
    }

    #[test]
    fn watching_no_session_stops_the_hook_waiting() {
        let data = tempfile::tempdir().unwrap();
        let mut watching = Watching::default();
        watching.watch(data.path(), Some("s1".into()));

        watching.watch(data.path(), None);

        assert!(!answer::watched(data.path(), "s1"));
    }
}
