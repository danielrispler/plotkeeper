//! The notices the shell shows, combined into one notification per burst.

use std::time::Duration;

/// 3 seconds, a starting guess for "a few seconds" (danielrispler/Falinks#369, decision 22 and Further Notes).
const COMBINE: Duration = Duration::from_secs(3);

/// A notice not shown yet: its title and body, the session it is about, and that session again for "needs you" or
/// "your turn". A `quiet` needs-you plays no sound: a round's, after its turn's your-turn sounded (spec #967, Q39).
struct Pending {
    title: String,
    body: String,
    session: String,
    needs_you: Option<String>,
    your_turn: Option<String>,
    quiet: bool,
}

impl Pending {
    /// The session it sounds needs you for.
    fn sounds_needs_you(&self) -> Option<&String> {
        self.needs_you.as_ref().filter(|_| !self.quiet)
    }
}

/// The notices the shell has not shown yet. Those that come within `COMBINE` of the first show as
/// one notification, so a burst never floods Daniel and no notice waits longer than that. Times are
/// on a monotonic clock, time since the app started, so a clock change never holds them back
/// (danielrispler/Falinks#434, decision 28).
pub struct Notifications {
    pending: Vec<Pending>,
    first_at: Duration,
    /// The pending needs-you already sounded, with its toast, before `COMBINE` passed.
    sounded: bool,
    /// The `sounds` setting, on by default (danielrispler/Falinks#556).
    pub sounds: bool,
}

impl Default for Notifications {
    fn default() -> Self {
        Notifications {
            pending: Vec::new(),
            first_at: Duration::ZERO,
            sounded: false,
            sounds: true,
        }
    }
}

/// A sound the shell plays (danielrispler/Falinks#556).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    NeedsYou,
    YourTurn,
}

/// What `Notifications::due` gives the shell: a notification, a sound, and the sessions whose turn ended off screen in a
/// focused window, for the window's toast.
#[derive(Debug, Default, PartialEq)]
pub struct Due {
    pub notification: Option<Notification>,
    pub sound: Option<Sound>,
    pub finished: Vec<String>,
}

/// A notification: its title and body, and the session it is about when it is one notice, so that pressing it selects
/// that session (spec #873); `None` for notices combined into one.
#[derive(Debug, PartialEq)]
pub struct Notification {
    pub title: String,
    pub body: String,
    pub session: Option<String>,
}

impl Notifications {
    /// A notice titled `title` on session `session_id`.
    pub fn push(&mut self, title: &str, session_id: &str, body: String, now: Duration) {
        self.queue(title, session_id, body, None, None, now);
    }

    /// A "needs you" notice on session `session_id`, which shows only if the session still needs
    /// Daniel when it is due (danielrispler/Falinks#434, decision 27).
    pub fn push_needs_you(&mut self, session_id: &str, body: String, now: Duration) {
        self.queue(
            "Needs you",
            session_id,
            body,
            Some(session_id.into()),
            None,
            now,
        );
    }

    /// A "your turn" notice on session `session_id` (danielrispler/Falinks#517, decision 6).
    pub fn push_your_turn(&mut self, session_id: &str, body: String, now: Duration) {
        self.queue(
            "Your turn",
            session_id,
            body,
            None,
            Some(session_id.into()),
            now,
        );
    }

    /// Session `session_id`'s reply asks Daniel questions plotkeeper extracted (spec #967, Q39): its turn's pending
    /// "your turn" reads "Needs you" and sounds as it did; once that showed, a quiet "Needs you" follows. Either shows
    /// only if the session still needs Daniel when it is due.
    pub fn push_round(&mut self, session_id: &str, body: String, now: Duration) {
        let turn = (self.pending.iter_mut()).find(|p| p.your_turn.as_deref() == Some(session_id));
        match turn {
            Some(pending) => {
                pending.title = "Needs you".into();
                pending.needs_you = Some(session_id.into());
                // It sounds as the your-turn it was, never as a needs-you.
                pending.quiet = true;
            }
            None => {
                self.queue(
                    "Needs you",
                    session_id,
                    body,
                    Some(session_id.into()),
                    None,
                    now,
                );
                if let Some(pending) = self.pending.last_mut() {
                    pending.quiet = true;
                }
            }
        }
    }

    /// Drops the "your turn" notices still held on sessions that `goes_on` says are not at your turn after all: their agent
    /// waits for its usage limit to reset, which its transcript says just after the turn's end (#1672).
    pub fn drop_your_turn(&mut self, goes_on: impl Fn(&str) -> bool) {
        (self.pending).retain(|p| !p.your_turn.as_deref().is_some_and(&goes_on));
    }

    fn queue(
        &mut self,
        title: &str,
        session: &str,
        body: String,
        needs_you: Option<String>,
        your_turn: Option<String>,
        now: Duration,
    ) {
        if self.pending.is_empty() {
            self.first_at = now;
        }
        let title = title.into();
        self.pending.push(Pending {
            title,
            body,
            session: session.into(),
            needs_you,
            your_turn,
            quiet: false,
        });
    }

    /// The notification due at `now`: the pending notices, once `COMBINE`
    /// has passed since the first, less the "needs you" ones whose session `needs_you` says no
    /// longer needs Daniel. A focused window drops them, since Daniel sees the list; a "your turn"
    /// on a session `on_screen` does not name goes to the window's toast instead, as `finished`.
    /// The sound (danielrispler/Falinks#556), with `sounds` on: focused, for needs you on a session
    /// off screen, at once, with the toast that shows it (danielrispler/Falinks#565, decision 3), so
    /// a block that clears quickly sounds as it toasts, else for your turn off screen; unfocused,
    /// only with a notification of needs you or your turn.
    pub fn due(
        &mut self,
        now: Duration,
        focused: impl FnOnce() -> bool,
        needs_you: impl Fn(&str) -> bool,
        on_screen: impl FnOnce() -> Vec<String>,
    ) -> Due {
        let blocked = |p: &Pending| p.sounds_needs_you().is_some_and(|id| needs_you(id));
        let combined = now >= self.first_at + COMBINE;
        if self.pending.is_empty()
            || !combined && (self.sounded || !self.pending.iter().any(blocked))
        {
            return Due::default();
        }
        let focused = focused();
        let on_screen = if focused { on_screen() } else { Vec::new() };
        let off_screen =
            |id: &Option<String>| id.as_ref().is_some_and(|id| !on_screen.contains(id));
        if !combined {
            let sound = focused
                && (self.pending.iter())
                    .any(|p| blocked(p) && off_screen(&p.sounds_needs_you().cloned()));
            self.sounded = sound;
            let sound = sound.then_some(Sound::NeedsYou);
            return Due {
                sound: sound.filter(|_| self.sounds),
                ..Due::default()
            };
        }
        let sounded = std::mem::take(&mut self.sounded);
        let mut pending = std::mem::take(&mut self.pending);
        pending.retain(|p| p.needs_you.as_deref().is_none_or(&needs_you));
        let mut sound = None;
        let mut finished: Vec<String> = Vec::new();
        if focused {
            let ended = pending.iter().filter(|p| off_screen(&p.your_turn));
            for id in ended.filter_map(|p| p.your_turn.clone()) {
                if !finished.contains(&id) {
                    finished.push(id);
                }
            }
            if pending
                .iter()
                .any(|p| off_screen(&p.sounds_needs_you().cloned()))
            {
                sound = Some(Sound::NeedsYou);
            } else if !finished.is_empty() {
                sound = Some(Sound::YourTurn);
            }
            pending.clear();
        } else if pending.iter().any(|p| p.sounds_needs_you().is_some()) {
            sound = Some(Sound::NeedsYou);
        } else if pending.iter().any(|p| p.your_turn.is_some()) {
            sound = Some(Sound::YourTurn);
        }
        // A needs-you that sounded with its toast does not sound again with the notification.
        let sound = sound.filter(|s| !(sounded && *s == Sound::NeedsYou));
        let sound = sound.filter(|_| self.sounds);
        if pending.is_empty() {
            return Due {
                notification: None,
                sound,
                finished,
            };
        }
        let notification = Some(match &pending[..] {
            [one] => Notification {
                title: one.title.clone(),
                body: one.body.clone(),
                session: Some(one.session.clone()),
            },
            many => {
                let lines: Vec<String> = (many.iter())
                    .map(|p| format!("{}: {}", p.title, p.body))
                    .collect();
                Notification {
                    title: format!("{} notices", many.len()),
                    body: lines.join("\n"),
                    session: None,
                }
            }
        });
        Due {
            notification,
            sound,
            finished,
        }
    }
}
