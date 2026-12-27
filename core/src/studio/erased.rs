//! A session deleted for good (spec #1521, "Permanent deletion"): its line in the event log, how it leaves the studio, and
//! how it leaves the text of a saved state. The core reads and writes no file.

use super::*;
use crate::output::ERASE;
use serde_json::value::RawValue;
use std::{borrow::Cow, collections::BTreeSet, fmt};

/// The deletion of one session. What came under one of its ids up to `at` is gone for good, and what comes later is of a
/// session that its agent resumed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Erasure {
    /// Every id that named the session: its own, those a `/clear` gave it and those of its agy subagents.
    pub ids: BTreeSet<String>,
    /// When it was deleted, in Unix milliseconds.
    pub at: u64,
}

impl Erasure {
    /// Its line in the event log. It has no `session_id`: a build from before it would make an empty session of that id.
    /// Such a build finds no session in the line and counts it as drift.
    pub fn line(&self) -> Value {
        serde_json::json!({
            "hook_event_name": ERASE,
            "studio_ids": self.ids,
            "studio_received_ms": self.at,
        })
    }

    /// The deletion that the log line `line` says, `None` for any other line.
    pub fn of_line(line: &str) -> Option<Self> {
        #[derive(Deserialize)]
        struct Line {
            hook_event_name: String,
            studio_ids: BTreeSet<String>,
            studio_received_ms: u64,
        }
        // Most lines are ruled out unread.
        if !line.contains(ERASE) {
            return None;
        }
        let line: Line = serde_json::from_str(line).ok()?;
        (line.hook_event_name == ERASE).then_some(Erasure {
            ids: line.studio_ids,
            at: line.studio_received_ms,
        })
    }
}

impl Studio {
    /// Takes the session of `erasure` out of the studio, with all it keeps of it, and passes over each line received up to
    /// the deletion from now on, as a late hook's is. A session that began after it stays: its agent resumed it.
    pub fn erase(&mut self, erasure: &Erasure) {
        let Erasure { ids, at } = erasure;
        for id in ids {
            let erased = self.erased.entry(id.clone()).or_default();
            *erased = (*erased).max(*at);
        }
        let resumed = |s: &Session| s.agent.started_at > *at;
        let gone: Vec<String> = (ids.iter())
            .filter(|id| !self.sessions.get(*id).is_some_and(resumed))
            .cloned()
            .collect();
        self.let_go(&gone);
        // An id that a `/clear` gave names no other session either, should one still list it.
        self.rows
            .retain(|alias, row| !ids.contains(alias) || ids.contains(row));
        // A worker that waits for it as its root waits for none, as in a saved state (`state_without`).
        for conversation in self.agy.conversations.values_mut() {
            conversation.root.take_if(|root| gone.contains(root));
        }
        self.slot
            .take_if(|s| gone.contains(&s.session().agent.id) && !resumed(s.session()));
        self.stored_work
            .retain(|work| !gone.contains(&work.id) || work.started_at > *at);
        let named = |id: &Option<String>| id.as_ref().is_some_and(|id| ids.contains(id));
        if named(&self.selected) && self.selected().is_none() {
            self.selected = None;
            self.viewed = None;
        }
        if named(&self.held)
            && self
                .held
                .as_ref()
                .is_some_and(|id| self.session(id).is_none())
        {
            self.held = None;
        }
    }

    /// When each session deleted for good was, by each of its ids, as `erase` was told.
    pub fn erased(&self) -> &BTreeMap<String, u64> {
        &self.erased
    }

    /// The sessions that have a subagent `id`: a fork goes on with the subagents of the session it copies.
    pub fn with_subagent<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Session> {
        self.known().filter(move |s| s.subagent(id).is_some())
    }

    /// Whether the log line `line` is of a session deleted for good, from up to its deletion.
    pub(super) fn is_erased(&self, line: &str) -> bool {
        #[derive(Deserialize)]
        struct Received {
            #[serde(default)]
            studio_received_ms: u64,
        }
        if self.erased.is_empty() {
            return false;
        }
        let at = line_session(line).and_then(|id| self.erased.get(&id));
        at.is_some_and(|at| {
            serde_json::from_str::<Received>(line).is_ok_and(|l| l.studio_received_ms <= *at)
        })
    }
}

/// Why a saved state's text can't lose a session.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotAState;

impl From<serde_json::Error> for NotAState {
    fn from(_: serde_json::Error) -> Self {
        NotAState
    }
}

impl fmt::Display for NotAState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("it does not read as a saved state")
    }
}

/// The saved state `state`, of this format or an older one, without the session of `erasure`; `None` when it has none of it.
/// The text is cut and never written anew, so its header, its place in the log and every other session keep their bytes. It is
/// an error when a place this build doesn't know would still name the session.
pub fn state_without(state: &str, erasure: &Erasure) -> Result<Option<String>, NotAState> {
    let Erasure { ids, at } = erasure;
    let (header, body) = body(state);
    let sessions = sessions(body)?;
    let mut resumed: BTreeSet<String> = (sessions.into_iter())
        .filter(|(id, session)| ids.contains(id) && started_at(session) > *at)
        .map(|(id, _)| id)
        .collect();
    let rows = members(body)?.into_iter().find(|(key, _)| key == "rows");
    for (alias, row) in rows.map_or(Ok(Vec::new()), |(_, rows)| members(rows))? {
        if resumed.iter().any(|id| quoted(id) == row) {
            resumed.insert(alias);
        }
    }
    let gone = |id: &str| ids.contains(id) && !resumed.contains(id);
    let named = |id: &str| serde_json::from_str::<String>(id).is_ok_and(|id| gone(&id));
    let deselects = (members(body)?.iter()).any(|(key, id)| key == "selected" && named(id));
    let by_id = |id: &str, _: &str| Ok(if gone(id) { Edit::Cut } else { Edit::Keep });
    // One that stays can wait for the session as its root (#1786), and then waits for none.
    let conversation = |id: &str, conversation: &str| {
        if gone(id) {
            return Ok(Edit::Cut);
        }
        let waits = |key: &str, root: &str| {
            let cut = key == "root" && named(root);
            Ok(if cut { Edit::Cut } else { Edit::Keep })
        };
        Ok(edited(conversation, waits)?.map_or(Edit::Keep, Edit::To))
    };
    let cut = edited(body, |key, value| {
        let inner = match key {
            "sessions" => edited(value, by_id)?,
            "rows" => edited(value, |alias, row| {
                let row: String = serde_json::from_str(row)?;
                let goes = gone(&row) || gone(alias);
                Ok(if goes { Edit::Cut } else { Edit::Keep })
            })?,
            "agy" => edited(value, |key, value| {
                Ok(match key {
                    "conversations" => edited(value, conversation)?.map_or(Edit::Keep, Edit::To),
                    _ => Edit::Keep,
                })
            })?,
            "selected" | "held" => named(value).then(|| "null".into()),
            "viewed" => (deselects || named(value)).then(|| "null".into()),
            _ => None,
        };
        Ok(inner.map_or(Edit::Keep, Edit::To))
    })?;
    let without = cut.as_deref().unwrap_or(body);
    let elsewhere = members(without)?;
    let names = |text: &str| ids.iter().any(|id| gone(id) && text.contains(&quoted(id)));
    if (elsewhere.iter()).any(|(key, value)| key != "sessions" && names(value)) {
        return Err(NotAState);
    }
    Ok(cut.map(|cut| format!("{header}{cut}")))
}

/// Whether `left` reads as the saved state `state` without the session of `erasure`: it has none of it, and each other
/// session byte for byte.
pub fn is_state_without(left: &str, state: &str, erasure: &Erasure) -> bool {
    let kept = |state| {
        let sessions = sessions(body(state).1)?;
        let others = sessions
            .into_iter()
            .filter(|(id, session)| !erasure.ids.contains(id) || started_at(session) > erasure.at);
        Ok::<_, NotAState>(others.collect::<Vec<_>>())
    };
    let sessions = sessions(body(left).1);
    state_without(left, erasure) == Ok(None)
        && sessions.is_ok()
        && sessions == kept(state)
        && body(left).0 == body(state).0
}

/// `id` as JSON writes it.
fn quoted(id: &str) -> String {
    Value::from(id).to_string()
}

/// The header line of the saved state `state`, its newline included, and the JSON after it.
fn body(state: &str) -> (&str, &str) {
    match state.find('\n') {
        Some(end) if !state.starts_with('{') => state.split_at(end + 1),
        _ => ("", state),
    }
}

/// The sessions in a saved state's JSON, each by its own id with its text.
fn sessions(body: &str) -> Result<Vec<(String, &str)>, NotAState> {
    let fields = members(body)?;
    let sessions = fields.iter().find(|(key, _)| key == "sessions");
    members(sessions.ok_or(NotAState)?.1)
}

/// When the session `session`, a saved state's text of it, began. One that doesn't say is from before every deletion.
fn started_at(session: &str) -> u64 {
    #[derive(Default, Deserialize)]
    struct Began {
        #[serde(default)]
        started_at: u64,
    }
    (serde_json::from_str::<Began>(session).unwrap_or_default()).started_at
}

/// The members of the JSON object `object`, in order: each key, and its value's text as it is there.
fn members(object: &str) -> Result<Vec<(String, &str)>, NotAState> {
    struct Members;
    impl<'de> serde::de::Visitor<'de> for Members {
        type Value = Vec<(String, &'de str)>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an object")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut members = Vec::new();
            while let Some((key, value)) = map.next_entry::<String, &RawValue>()? {
                members.push((key, value.get()));
            }
            Ok(members)
        }
    }
    let mut json = serde_json::Deserializer::from_str(object);
    let members = serde::Deserializer::deserialize_map(&mut json, Members)?;
    json.end()?;
    Ok(members)
}

/// What becomes of a member of a JSON object.
enum Edit {
    Keep,
    /// It goes, with its key and one comma.
    Cut,
    /// Its value becomes this text.
    To(String),
}

/// The JSON object `object` with `edit` done to each member, given its key and its value's text; `None` when it keeps them
/// all. What stays keeps its bytes, the space around it included.
fn edited(
    object: &str,
    mut edit: impl FnMut(&str, &str) -> Result<Edit, NotAState>,
) -> Result<Option<String>, NotAState> {
    let members = members(object)?;
    let mut kept: Vec<Cow<str>> = Vec::with_capacity(members.len());
    let mut changed = false;
    // After the brace that opens it, then after each member and its comma.
    let mut from = object.find('{').ok_or(NotAState)? + 1;
    let opened = from;
    let mut tail = from;
    for (key, value) in members {
        // The value's text is a part of the object's.
        let start = value.as_ptr() as usize - object.as_ptr() as usize;
        let end = start + value.len();
        // The last member has no comma, and what follows it is not its own.
        let comma = object[end..].find(',').map(|comma| end + comma);
        let next = comma.unwrap_or(end);
        let edit = edit(&key, value)?;
        changed |= !matches!(edit, Edit::Keep);
        match edit {
            Edit::Keep => kept.push(object[from..next].into()),
            Edit::Cut => {}
            Edit::To(value) => {
                kept.push(
                    [&object[from..start], &value, &object[end..next]]
                        .concat()
                        .into(),
                );
            }
        }
        tail = end;
        from = comma.map_or(end, |comma| comma + 1);
    }
    let text = || format!("{}{}{}", &object[..opened], kept.join(","), &object[tail..]);
    Ok(changed.then(text))
}
