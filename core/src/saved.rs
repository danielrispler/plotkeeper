//! The state a replay made, saved so that a launch replays only the log's tail
//! (danielrispler/plotkeeper#134). The saved state is all of `Studio`'s, fields the pane's JSON
//! leaves out included: those fields say `skip_serializing_if = "saved::unsaved"`, which skips them
//! except while `Studio::save` runs. A trimmed field, a turn's checks, is in the pane's JSON too, but
//! not whole: its `serialize_with` asks `saved::unsaved`, and writes it whole only while `Studio::save` runs. Trimming a
//! field that was already saved leaves the saved state as it was, so `FORMAT` stays. The shell's own fields (its root
//! lookup, its clock, its settings) are not saved.

use crate::{Position, Studio};
use std::{cell::Cell, collections::BTreeMap, fmt};

/// The saved state's format. Bump it when a saved field changes meaning, the replay makes a saved
/// field differently (11: a pasted prompt's turn line, #824; 12: `ended_stale`, #854; 13: planning,
/// the command's issue and Herdr's tags out of a turn's line, spec #967; 14: a round's block, #974; 15: positions in day
/// files, spec #1072; 16: paths read in one form, #947; 17: Codex permissions matched by command, #1430;
/// 18: what each block waits on, #1434; 19: Codex's question, #1435), or a field the pane's JSON
/// leaves out is added, so an older file is not read as the new shape and the first launch replays
/// the whole log: a field the old file lacks makes it unreadable anyway, unless it has a default. #1601 left it at
/// 19: a full replay would renumber the turns of old Codex sessions, which the kept turn files name by index. #1670 did too,
/// so a Codex or agy command saved before it as succeeded stays so, a failed one included. #1786 did too, so an agy worker
/// saved before it as a session of its own stays one. #1785 did too, so a Codex subagent's calls saved before it stay its
/// session's. A bump adds a
/// frozen sample and the reader of a session of the format before (`understanding/tests/fixtures/stored/README.md`, #1522).
const FORMAT: u32 = 19;

thread_local! {
    static SAVING: Cell<bool> = const { Cell::new(false) };
}

/// Whether a field the pane's JSON leaves out is left out now: all the time, but while `Studio::save`
/// runs.
pub(crate) fn unsaved<T>(_: &T) -> bool {
    !SAVING.get()
}

/// `value` as JSON, with the fields the pane's JSON leaves out: for what is read back, never for the page.
pub fn whole_json(value: &impl serde::Serialize) -> Vec<u8> {
    SAVING.set(true);
    let json = serde_json::to_vec(value);
    SAVING.set(false);
    json.expect("the studio's state is JSON")
}

impl Studio {
    /// The state as it is, to give `resume` at the next launch: the replay's result, so call it
    /// after the replay and before anything live moves it.
    pub fn save(&self) -> Vec<u8> {
        let mut saved = format!("studio-state {FORMAT}\n").into_bytes();
        saved.extend(whole_json(self));
        saved
    }

    /// Takes the state `save` made, for a launch about to replay the event log, whose day file of each name is
    /// `file_len` bytes long, `None` when there is none: returns the position the replay goes on from. Saved state of
    /// another format, one that does not read, or one whose day file is gone or shorter than its position, is ignored,
    /// and `None` says the replay reads the whole log. Call it on a new studio, before any replay; the shell's root
    /// lookup and its setting stay.
    pub fn resume(
        &mut self,
        saved: &[u8],
        file_len: impl Fn(&str) -> Option<u64>,
    ) -> Option<Position> {
        let at = saved.iter().position(|b| *b == b'\n')?;
        if saved[..at] != *format!("studio-state {FORMAT}").as_bytes() {
            return None;
        }
        let fits = |end: &Position| {
            !end.file.is_empty() && file_len(&end.file).is_some_and(|len| end.offset <= len)
        };
        match serde_json::from_slice::<Studio>(&saved[at + 1..]) {
            Ok(mut state) if fits(&state.log_end) => {
                state.roots = std::mem::take(&mut self.roots);
                state.summaries_on_open = self.summaries_on_open;
                state.check_lists = std::mem::take(&mut self.check_lists);
                state.codex_sessions = self.codex_sessions.take();
                state.erased = std::mem::take(&mut self.erased);
                // A session saved before its project folder (spec #659) belongs to its saved folder's project.
                for session in state.sessions.values_mut() {
                    if session.project.is_empty() {
                        session.project = crate::session::project_of(&session.cwd).into();
                    }
                }
                // A build from before #1786 drops the root that a worker's conversation names, and keeps the rest.
                for (id, row) in &state.rows {
                    if (state.sessions.get(row)).is_some_and(|s| s.subagent(id).is_some())
                        && let Some(conversation) = state.agy.conversations.get_mut(id)
                    {
                        conversation.root.get_or_insert_with(|| row.clone());
                    }
                }
                *self = state;
                Some(self.log_end.clone())
            }
            _ => None,
        }
    }
}

/// Everything the replay made, so that a test compares a restored studio with a replayed one field by
/// field. A new field of `Studio` has to be named here, or this does not compile.
impl fmt::Debug for Studio {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Studio {
            agy,
            sessions,
            selected,
            viewed,
            held,
            now: _,
            roots: _,
            check_lists: _,
            log_end,
            durations,
            rows,
            summaries_on_open: _,
            tasks,
            released: _,
            slot: _,
            codex_sessions: _,
            stored_work: _,
            erased: _,
        } = self;
        f.debug_struct("Studio")
            .field("agy", &serde_json::to_value(agy).ok())
            .field("sessions", &sessions.iter().collect::<BTreeMap<_, _>>())
            .field("selected", selected)
            .field("viewed", viewed)
            .field("held", held)
            .field("log_end", log_end)
            .field("durations", &durations.sorted())
            .field("rows", &rows.iter().collect::<BTreeMap<_, _>>())
            .field("tasks", &tasks.iter().collect::<BTreeMap<_, _>>())
            .finish()
    }
}
