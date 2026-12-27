//! Answering from the card (danielrispler/Falinks#461, decision 16): the shell's side of the answer hook's files
//! (`studio_hook::answer`). The window calls `watch` when the session whose view shows changes; each
//! pass of the read loop then keeps the watching file's heartbeat fresh and sends that session's open
//! requests, every one of them, oldest first (#892), as an `ask` event when they change, in the same pass as the
//! session list (danielrispler/Falinks#569). The window calls `alive` every second, and the heartbeat stops once it
//! has been silent for `STALE_MS`, so a frozen window hands a permission to the terminal; a plan or a question waits
//! on while the server runs. `answer` writes the reply that echoes the request's nonce, and refuses once the core saw
//! its block close (#892).

use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use studio_core::{AskState, AskedCallRef, Session};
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

    /// Stops watching the session when it is one of `ids`, deleted for good (#1540). Returns whether it was.
    pub(crate) fn forget(&mut self, ids: &std::collections::BTreeSet<String>) -> bool {
        let forgets = self.session.as_ref().is_some_and(|id| ids.contains(id));
        if forgets {
            self.session = None;
            self.asks = Value::Null;
        }
        forgets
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

/// Daniel's answer from the card to `session`'s request `nonce`: for a question, `answers` maps each question to a
/// label, or a multi-select's to its labels; for a permission, `decision` is `allow` or `deny`
/// (danielrispler/Falinks#478); for a plan (#892), `allow` with its `mode` or `deny` with Daniel's `message`.
#[derive(Debug, serde::Deserialize)]
pub struct Reply {
    pub session: String,
    pub nonce: String,
    #[serde(default)]
    pub answers: Option<Value>,
    #[serde(default)]
    pub decision: Option<answer::Verdict>,
    #[serde(default)]
    pub mode: Option<answer::PlanMode>,
    #[serde(default)]
    pub message: Option<String>,
}

/// Writes Daniel's `reply` for the answer hook.
pub fn answer(studio: &studio_core::Studio, reply: Reply) -> Result<(), String> {
    answer_in(&data()?, studio, reply)
}

/// `answer` in the data folder `data`. It refuses once the core saw the ask's block close (#892), so a late page
/// answer neither lands nor overwrites what was chosen: "Answered in the terminal". An answer in the sub-second gap
/// before the block closes is still written, and may be recorded as the card's. It refuses too once the ask is gone,
/// its hook ended, so no answer is left with no one to take it. The hook removes its ask before it logs a card answer,
/// so a block closed on the card is never refused here: its ask is gone first.
fn answer_in(data: &Path, studio: &studio_core::Studio, reply: Reply) -> Result<(), String> {
    let Reply {
        session,
        nonce,
        answers,
        decision,
        mode,
        message,
    } = reply;
    if !answer::is_file_safe(&session) {
        return Err("not a session id".into());
    }
    // The nonce names the answer's file (#892).
    if !answer::is_file_safe(&nonce) {
        return Err("not a request's nonce".into());
    }
    let Some(ask) = read_ask(data, &session, &nonce) else {
        return Err("plotkeeper stopped waiting: answer in the terminal".into());
    };
    let state = studio.session(&session).map(|s| ask_state(s, &ask));
    if matches!(state, Some(AskState::Closed(_))) {
        return Err("Answered in the terminal".into());
    }
    let mut reply = json!({ "nonce": nonce });
    if let Some(answers) = answers {
        reply["answers"] = answers;
    }
    if let Some(decision) = decision {
        reply["decision"] = json!(decision);
    }
    if let Some(mode) = mode {
        reply["mode"] = json!(mode);
    }
    if let Some(message) = message {
        reply["message"] = message.into();
    }
    answer::write_private(&answer::answer_file(data, &session, &nonce), &reply)
        .map_err(|e| e.to_string())
}

/// `session`'s ask `nonce` as its hook wrote it, `None` once it is gone.
fn read_ask(data: &Path, session: &str, nonce: &str) -> Option<Value> {
    let text = fs::read_to_string(answer::ask_file(data, session, nonce)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Where `ask`, as its hook wrote it, stands in `session` (#892): its call by tool, input and agent, since it was
/// asked, so a block on the same call that closed before is an earlier call's (#897).
pub(crate) fn ask_state(session: &Session, ask: &Value) -> AskState {
    let call = AskedCallRef {
        tool: ask["tool_name"].as_str().unwrap_or_default(),
        input: &ask["tool_input"],
        agent: ask["agent_id"].as_str(),
    };
    session.ask_state(call, ask["asked_ms"].as_u64().unwrap_or(0))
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

    /// #892: the page's answer to a plan carries how: approved with its `mode`, or sent back with Daniel's `message`;
    /// once the plan's block closed in the terminal, a late answer is refused and writes nothing.
    #[test]
    fn an_answer_writes_a_plans_mode_or_message_and_is_refused_once_its_block_closed() {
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
        let input = json!({ "plan": "# Plan\n\n## Step\nDo it." });
        let call = json!({ "tool_name": "ExitPlanMode", "tool_use_id": "toolu_plan",
            "tool_input": input.clone(), "prompt_id": "p-1" });
        studio.apply(&line("PreToolUse", 3_000, call.clone()));
        let ask = json!({ "nonce": "n1", "tool_name": "ExitPlanMode", "tool_input": input,
            "asked_ms": 3_500 });
        answer::write_private(&answer::ask_file(data.path(), "s1", "n1"), &ask).unwrap();
        let reply = |reply: Value| -> super::Reply {
            let mut reply = reply;
            reply["session"] = "s1".into();
            reply["nonce"] = "n1".into();
            serde_json::from_value(reply).unwrap()
        };
        let written = || {
            let path = answer::answer_file(data.path(), "s1", "n1");
            let text = std::fs::read_to_string(&path).ok()?;
            std::fs::remove_file(&path).unwrap();
            serde_json::from_str::<Value>(&text).ok()
        };

        // Each answer the page sends, and the file it writes.
        let cases = [
            (
                json!({ "decision": "allow", "mode": "auto" }),
                json!({ "nonce": "n1", "decision": "allow", "mode": "auto" }),
            ),
            (
                json!({ "decision": "allow", "mode": "review" }),
                json!({ "nonce": "n1", "decision": "allow", "mode": "review" }),
            ),
            (
                json!({ "decision": "deny", "message": "Fix the tests first." }),
                json!({ "nonce": "n1", "decision": "deny", "message": "Fix the tests first." }),
            ),
        ];
        for (sent, file) in cases {
            super::answer_in(data.path(), &studio, reply(sent.clone())).unwrap();
            assert_eq!(written(), Some(file), "{sent}");
        }

        // Answered in the terminal: its result lands with no card answer.
        studio.apply(&line("PostToolUse", 4_000, call));
        let late = super::answer_in(
            data.path(),
            &studio,
            reply(json!({ "decision": "allow", "mode": "auto" })),
        );
        assert_eq!(late, Err("Answered in the terminal".into()));
        assert_eq!(written(), None);

        // The same plan asked again after that block closed, its new block not landed yet: the page's answer is written.
        let again = json!({ "nonce": "n2", "tool_name": "ExitPlanMode", "tool_input": ask["tool_input"],
            "asked_ms": 5_000 });
        answer::write_private(&answer::ask_file(data.path(), "s1", "n2"), &again).unwrap();
        let mut reply = reply(json!({ "decision": "allow", "mode": "auto" }));
        reply.nonce = "n2".into();
        assert_eq!(super::answer_in(data.path(), &studio, reply), Ok(()));
        assert!(answer::answer_file(data.path(), "s1", "n2").exists());

        // Its hook ended, so its ask is gone: refused, and no answer is left behind for no one.
        std::fs::remove_file(answer::answer_file(data.path(), "s1", "n2")).unwrap();
        std::fs::remove_file(answer::ask_file(data.path(), "s1", "n2")).unwrap();
        let reply = json!({ "session": "s1", "nonce": "n2", "decision": "allow", "mode": "auto" });
        let gone = super::answer_in(data.path(), &studio, serde_json::from_value(reply).unwrap());
        assert_eq!(
            gone,
            Err("plotkeeper stopped waiting: answer in the terminal".into())
        );
        assert!(!answer::answer_file(data.path(), "s1", "n2").exists());
    }

    /// #892: the page's mode passes through the hook's `PlanMode` into the answer file and the `StudioAnswer` line,
    /// which the core reads as its own `PlanMode`; the two name each mode alike.
    #[test]
    fn the_hooks_plan_modes_are_the_cores() {
        use studio_core::PlanMode as Core;
        let modes = [
            (answer::PlanMode::Auto, Core::Auto, "auto"),
            (answer::PlanMode::Review, Core::Review, "review"),
        ];
        for (hook, core, name) in modes {
            assert_eq!(json!(hook), json!(name), "the hook writes {name}");
            assert_eq!(
                serde_json::from_value::<Core>(json!(hook)).ok(),
                Some(core),
                "the core reads {name}"
            );
        }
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
