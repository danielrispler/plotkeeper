//! Plan detection (spec danielrispler/plotkeeper#1056, "The plan"; ticket #1061): which plan run cost's figures are turned
//! into, written to `settings.json` as `plan` with `confirmed: false` and never over a confirmed plan.
//!
//! - **Readings.** The status line's numbers (`statusline.rs`) when it saved a 5-hour window in the last minute, which costs
//!   nothing; else `claude -p /usage`, which spends no tokens and gives its figures only as `stream-json` with `--verbose`
//!   (`docs/studio/research/run-cost.md`). The status line is read only for a 5-hour window: Claude Code sends `rate_limits`
//!   only after a session's first answer and drops a window once it resets, so a missing one proves nothing. An "after"
//!   reading is always `/usage`'s: the status line saves only when a session answers, so its numbers then may be the very
//!   ones the "before" read, from before the runs.
//! - **When.** Only alongside the background runs: a "before" reading when a run is queued while none was queued or running,
//!   and an "after" one when the last of the runs since ends, at most one such pair at a time and one every 10 minutes; and on
//!   Detect again. Never on a timer and never on page open, so opening the page spends nothing (`docs/studio/settings.md`).
//!   Nothing is read while the plan is confirmed or already detected.
//! - **What.** An API key and Ultra are settled by one reading. Pro or Max is guessed from the first three pairs: the runs'
//!   API price over the points the 5-hour window moved, against the trial's factor ([`guess`]). The samples live in memory,
//!   so a restart starts them over.

use crate::{
    run_cost::{FACTORS, PRO_RATIO, PlanKind},
    runner::Runner,
    settings::{Plan, detected_plan_in, plan_in, read_plan},
};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, Weak},
    thread,
    time::{Duration, Instant},
};

/// How long a `/usage` read may take; the trial's took 3–4 s.
const USAGE_LIMIT: Duration = Duration::from_secs(30);
/// A status line saved within this long is read instead of `/usage`.
const FRESH: Duration = Duration::from_secs(60);
/// The pairs Pro or Max is guessed from.
const PAIRS: usize = 3;

/// What a `/usage` reading says of the plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Usage {
    /// An API key: no plan limits.
    Api,
    /// Weekly limits with no 5-hour window.
    Ultra,
    /// Pro or Max, with how much of the 5-hour window is used, in percent.
    Subscriber { five_hour: f64 },
    /// Nothing to go on.
    Unknown,
}

/// What `claude -p /usage --output-format stream-json --verbose` printed, read (`docs/studio/research/run-cost.md`, "The
/// `usage_report` shape"). The `init` line's `apiKeySource` other than `"none"`, or a report with no `rate_limits`, is an API
/// key; a `session` row is Pro or Max; weekly rows with no `session` row are Ultra. A `null` report, as when the login's token
/// lacks the `user:profile` scope, or output that is not the stream, is nothing to go on.
pub fn read_usage(stream: &str) -> Usage {
    let lines: Vec<serde_json::Value> = stream
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let key_source = lines.iter().find_map(|line| line["apiKeySource"].as_str());
    if key_source.is_some_and(|source| source != "none") {
        return Usage::Api;
    }
    let Some(report) = lines
        .iter()
        .find_map(|line| line.get("usage_report").filter(|r| r.is_object()))
    else {
        return Usage::Unknown;
    };
    let Some(limits) = report.get("rate_limits").filter(|l| l.is_object()) else {
        return Usage::Api;
    };
    let rows = limits["limits"].as_array().map_or(&[][..], Vec::as_slice);
    let session = rows.iter().find(|row| row["kind"] == "session");
    if let Some(session) = session {
        return session["percent"]
            .as_f64()
            .map_or(Usage::Unknown, |five_hour| Usage::Subscriber { five_hour });
    }
    if rows.iter().any(|row| row["group"] == "weekly") {
        return Usage::Ultra;
    }
    Usage::Unknown
}

/// Where detection reads and writes, and what it runs.
pub struct Config {
    /// `settings.json`, which holds `plan`.
    pub settings: PathBuf,
    /// The data folder, where the status line saves its numbers.
    pub data: PathBuf,
    /// The `claude` to send `/usage` to; none: the login shell's, found at each read.
    pub claude: Option<PathBuf>,
    /// The least time between two pairs' starts: 10 minutes in plotkeeper.
    pub between_pairs: Duration,
}

/// What Detect again found (`Detected` in `ui/types.ts`): the plan `settings.json` names after it, a line saying what was
/// found, and the file's new text when the plan changed.
#[derive(Debug, Serialize)]
pub struct Detected {
    pub plan: Plan,
    pub line: String,
    pub settings: Option<String>,
}

/// The before/after readings around the runs since the runner was last idle.
struct Pair {
    id: u64,
    /// The 5-hour window's percent before; none until the reading answers.
    before: Option<f64>,
    /// The API price of the runs that ended since.
    cost: f64,
}

#[derive(Default)]
struct State {
    pair: Option<Pair>,
    /// When the last pair started.
    started: Option<Instant>,
    pairs: u64,
    samples: Vec<Sample>,
}

/// A closed pair: how far the 5-hour window moved, and the runs' API price.
struct Sample {
    points: f64,
    cost: f64,
}

/// Detects the plan alongside the background runs ([`Detector::watch`]) and on Detect again.
pub struct Detector {
    config: Config,
    state: Mutex<State>,
}

impl Detector {
    pub fn new(config: Config) -> Arc<Detector> {
        Arc::new(Detector {
            config,
            state: Mutex::default(),
        })
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Detection in plotkeeper's data folder `data`, reading alongside `runner`'s runs ([`Detector::watch`]).
    pub fn watching(data: &Path, runner: &Arc<Runner>) -> Arc<Detector> {
        let detector = Detector::new(Config {
            settings: data.join("settings.json"),
            data: data.to_path_buf(),
            claude: None,
            between_pairs: Duration::from_secs(600),
        });
        detector.watch(runner);
        detector
    }

    /// Reads alongside `runner`'s runs: told when it goes busy and of each end, after every other module, so a run another
    /// module joins on an end keeps the pair open. The cost is the one the end carries, as a module told first may have
    /// dismissed the run. Each reading runs on a thread of its own, so no run waits on it.
    pub fn watch(self: &Arc<Self>, runner: &Arc<Runner>) {
        let (me, watched): (Weak<Detector>, Weak<Runner>) =
            (Arc::downgrade(self), Arc::downgrade(runner));
        runner.on_busy(move |_| {
            if let Some(me) = me.upgrade() {
                let watched = watched.clone();
                thread::spawn(move || {
                    me.run_started(|| watched.upgrade().is_some_and(|r| r.busy()));
                });
            }
        });
        let (me, watched): (Weak<Detector>, Weak<Runner>) =
            (Arc::downgrade(self), Arc::downgrade(runner));
        runner.on_end(move |ended| {
            let (Some(me), Some(runner)) = (me.upgrade(), watched.upgrade()) else {
                return;
            };
            if let Some(pair) = me.add(ended.cost, !runner.busy()) {
                thread::spawn(move || me.close(pair));
            }
        });
    }

    /// `settings.json`'s text now; empty when it cannot be read.
    fn settings(&self) -> String {
        std::fs::read_to_string(&self.config.settings).unwrap_or_default()
    }

    /// Whether detection still reads: the plan is unset, neither confirmed, detected nor malformed.
    fn wanted(&self) -> bool {
        read_plan(&self.settings()) == Some(Plan::default())
    }

    /// A run was queued while none was queued or running: opens a pair with the "before" reading, unless the runs are no
    /// longer `busy` when it takes the lock (they ended before this thread ran, and no end would close it), one is open, one
    /// started within `between_pairs`, or detection reads no more. A reading that settles the plan, an API key or Ultra, is
    /// written whatever became of the pair meanwhile.
    pub fn run_started(&self, busy: impl Fn() -> bool) {
        if !self.wanted() {
            return;
        }
        let id = {
            let mut state = self.state();
            let recent = state
                .started
                .is_some_and(|at| at.elapsed() < self.config.between_pairs);
            if state.pair.is_some() || recent || !busy() {
                return;
            }
            state.pairs += 1;
            state.started = Some(Instant::now());
            state.pair = Some(Pair {
                id: state.pairs,
                before: None,
                cost: 0.0,
            });
            state.pairs
        };
        let usage = self.reading(true);
        let mut state = self.state();
        let pair = state.pair.as_mut().filter(|pair| pair.id == id);
        if let Ok(Usage::Subscriber { five_hour }) = usage {
            if let Some(pair) = pair {
                pair.before = Some(five_hour);
            }
            return;
        }
        // A reading that settles the plan is written even when the runs ended, and took the pair, before it answered.
        if pair.is_some() {
            state.pair = None;
        }
        drop(state);
        if let Ok(usage) = usage {
            self.decide(usage, plan_in(&self.settings()).kind).ok();
        }
    }

    /// A run that cost `cost` ended, and the runner is `idle` now: the "after" reading closes the pair.
    pub fn run_ended(&self, cost: Option<f64>, idle: bool) {
        if let Some(pair) = self.add(cost, idle) {
            self.close(pair);
        }
    }

    /// Adds `cost` to the open pair, and takes the pair when the runner is `idle`.
    fn add(&self, cost: Option<f64>, idle: bool) -> Option<Pair> {
        let mut state = self.state();
        let pair = state.pair.as_mut()?;
        pair.cost += cost.unwrap_or(0.0);
        if idle { state.pair.take() } else { None }
    }

    /// The "after" reading of `pair`, kept as a sample when the window moved forward under a cost; none for a pair whose
    /// "before" never answered or whose runs cost nothing.
    fn close(&self, pair: Pair) {
        let Some(before) = pair.before else { return };
        if pair.cost <= 0.0 || !self.wanted() {
            return;
        }
        let Ok(usage) = self.reading(false) else {
            return;
        };
        if let Usage::Subscriber { five_hour } = usage
            && five_hour >= before
        {
            self.state().samples.push(Sample {
                points: five_hour - before,
                cost: pair.cost,
            });
        }
        self.decide(usage, plan_in(&self.settings()).kind).ok();
    }

    /// Detect again: one reading, now, and what it found; nothing while the plan is confirmed or malformed.
    pub fn detect_again(&self) -> Detected {
        let text = self.settings();
        let left = |plan, line: &str| Detected {
            plan,
            line: line.into(),
            settings: None,
        };
        let Some(plan) = read_plan(&text) else {
            return left(
                Plan::default(),
                "The plan in settings.json does not read; detection leaves it.",
            );
        };
        if plan.confirmed {
            return left(plan, "Your plan is confirmed; detection leaves it.");
        }
        let (line, settings) = match self.reading(true) {
            Err(why) => (format!("/usage could not be read: {why}"), None),
            Ok(usage) => {
                let written = self.decide(usage, plan.kind);
                let kind = match &written {
                    Ok(Some(text)) => plan_in(text).kind,
                    _ => plan.kind,
                };
                let line = match (usage, kind) {
                    (Usage::Api, _) => "Found an API key.".into(),
                    (Usage::Ultra, _) => "Found Ultra: weekly limits, no 5-hour window.".into(),
                    (Usage::Subscriber { .. }, PlanKind::Pro | PlanKind::Max) => format!(
                        "Found a subscription; {} is guessed from your runs.",
                        if kind == PlanKind::Pro { "Pro" } else { "Max" }
                    ),
                    (Usage::Subscriber { .. }, _) => {
                        "Found a subscription; Pro or Max is guessed from your next background runs."
                            .into()
                    }
                    (Usage::Unknown, _) => "/usage named no plan limits.".into(),
                };
                match written {
                    Ok(written) => (line, written),
                    Err(why) => (format!("{line} The plan could not be saved: {why}"), None),
                }
            }
        };
        Detected {
            plan: settings.as_deref().map_or(plan, plan_in),
            line,
            settings,
        }
    }

    /// Writes what `usage` and the samples say, unconfirmed, over the plan of kind `now`: an API key or Ultra; for a subscriber,
    /// Pro or Max once guessed, a detected Pro or Max kept, and unknown over anything else detected. The new text when it wrote.
    fn decide(&self, usage: Usage, now: PlanKind) -> Result<Option<String>, String> {
        let kind = match usage {
            Usage::Api => PlanKind::Api,
            Usage::Ultra => PlanKind::Ultra,
            Usage::Unknown => return Ok(None),
            Usage::Subscriber { .. } if matches!(now, PlanKind::Pro | PlanKind::Max) => {
                return Ok(None);
            }
            Usage::Subscriber { .. } => guess(&self.state().samples).unwrap_or(PlanKind::Unknown),
        };
        let written = detected_plan_in(&self.config.settings, kind);
        if let Err(why) = &written {
            log::warn!("plan detection: the plan could not be saved: {why}");
        }
        written
    }

    /// One reading: the status line's, when `status_line` lets it and it saved a 5-hour window within the last minute, else
    /// `/usage`'s.
    fn reading(&self, status_line: bool) -> Result<Usage, String> {
        let fresh = crate::statusline::limits(&self.config.data)
            .filter(|(_, age)| status_line && *age < FRESH)
            .and_then(|(limits, _)| limits.five_hour);
        if let Some(window) = fresh {
            return Ok(Usage::Subscriber {
                five_hour: window.used_percentage,
            });
        }
        let read = self.usage();
        if let Err(why) = &read {
            log::warn!("plan detection: /usage could not be read: {why}");
        }
        read
    }

    /// `claude -p /usage`, as background runs run `claude`: on the login, with the API key variables removed, out of the
    /// hook's record, in an empty folder of its own.
    fn usage(&self) -> Result<Usage, String> {
        let program = match &self.config.claude {
            Some(program) => program.clone(),
            None => {
                let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
                studio_understanding::find(shell.as_ref(), "claude")
                    .ok_or("`claude` was not found")?
            }
        };
        let folder = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut command = Command::new(program);
        command
            .args([
                "-p",
                "/usage",
                "--output-format",
                "stream-json",
                "--verbose",
            ])
            .current_dir(folder.path())
            .env("PLOTKEEPER_INTERNAL", "1")
            .env_remove("ANTHROPIC_API_KEY")
            .env_remove("ANTHROPIC_AUTH_TOKEN");
        // Its exit status, never what it printed, which the log would keep.
        let output =
            studio_workbench::run::run_until(&mut command, USAGE_LIMIT).map_err(|e| match e {
                studio_workbench::run::RunError::Failed(output) => {
                    format!("`claude` exited with {}", output.status)
                }
                other => other.to_string(),
            })?;
        Ok(read_usage(&String::from_utf8_lossy(&output.stdout)))
    }
}

/// Pro or Max from the first three samples, none before: their API price over the points the 5-hour window moved, Max when
/// it is nearer Max's factor than Pro's, a fifth of it, by ratio (above their geometric mean). A window that did not move is Max.
fn guess(samples: &[Sample]) -> Option<PlanKind> {
    let first = samples.get(..PAIRS)?;
    let points: f64 = first.iter().map(|sample| sample.points).sum();
    let cost: f64 = first.iter().map(|sample| sample.cost).sum();
    let between = FACTORS.five_hour_per_percent * PRO_RATIO.sqrt();
    Some(if points <= 0.0 || cost / points >= between {
        PlanKind::Max
    } else {
        PlanKind::Pro
    })
}
