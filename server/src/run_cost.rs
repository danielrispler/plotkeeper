//! Run cost's engine (spec danielrispler/plotkeeper#1056, ticket #1059): what a background run costs, in the plan's unit.
//! A pure module with no I/O. The estimate comes from recorded costs (the last 20 of a kind, their quartiles), or from the
//! calibration trial's figures when fewer than 3 are recorded; an actual figure and the 7-day total are recorded costs
//! turned into the plan's share of its windows with the trial's factor. The page only formats what this returns.

use crate::runner::Kind;
use serde::{Deserialize, Serialize};

/// The calibration trial's factors (`docs/studio/research/run-cost.md`), in API-price dollars per percent of a window.
pub struct Factors {
    /// The day the trial ran.
    pub date: &'static str,
    /// The plan it measured on.
    pub plan: PlanKind,
    /// The model every run used.
    pub model: &'static str,
    /// The 19 runs' session ids (their first 8 characters).
    pub run_ids: &'static [&'static str],
    /// Dollars per percent of the 5-hour window, on Max.
    pub five_hour_per_percent: f64,
    /// Dollars per percent of the week, on Max (derived, not measured: the trial gave a lower bound of $2.5).
    pub weekly_per_percent: f64,
}

pub const FACTORS: Factors = Factors {
    date: "2026-12-02",
    plan: PlanKind::Max,
    model: "claude-sonnet-5-5",
    run_ids: &[
        "ee8d24c1", "12ca069c", "c1c969ed", "45b29a8a", "58a2852b", "3e8d403b", "1132a07b",
        "43bdce90", "03b20141", "d48c2ba0", "e812caac", "2c0f3eae", "0b8f5c3c", "bd18ebce",
        "8cffa07d", "cc489dbe", "c506da08", "ff26cc77", "44f8f3b0",
    ],
    five_hour_per_percent: 0.41,
    weekly_per_percent: 2.9,
};

/// Pro's percent is this fraction of Max's dollars.
pub const PRO_RATIO: f64 = 0.2;
/// Ultra's weekly percent is this many times Max's dollars.
const ULTRA_WEEKLY_RATIO: f64 = 2.0;
/// Records an estimate needs before it stops using the trial's figures.
const MIN_RECORDS: usize = 3;
/// Records an estimate reads, the newest.
const LAST_RECORDS: usize = 20;
const WEEK_MS: u64 = 7 * 86_400_000;

/// The plan the figures are turned into, as `settings.json`'s `plan.kind` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanKind {
    Pro,
    Max,
    Ultra,
    /// An API key: dollars.
    Api,
    /// Not known: dollars, labelled as API price.
    #[default]
    Unknown,
}

/// What a run record gives the engine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Record {
    pub kind: Kind,
    /// The parts a First map run covered; a First map record without it gives no per-part figure.
    pub units: Option<u32>,
    /// In dollars; none when the run reported no cost.
    pub cost: Option<f64>,
    /// When the run ended, in epoch milliseconds.
    pub at_ms: u64,
}

/// A figure in the plan's unit, in percent or dollars.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shown {
    /// A subscriber's shares; Ultra has no 5-hour window.
    Share {
        five_hour: Option<f64>,
        weekly: f64,
    },
    Dollars(f64),
    ApiPrice(f64),
}

/// The 25th to the 75th percentile of a run's cost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub low: Shown,
    pub high: Shown,
}

/// A figure as the page shows it (`Figure` in `ui/types.ts`): its words, and for a share the day the trial measured the factor it
/// rests on, for the hover to say.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Figure {
    pub text: String,
    pub measured: Option<String>,
}

impl From<Shown> for Figure {
    fn from(shown: Shown) -> Figure {
        Figure {
            text: shown.text(),
            measured: matches!(shown, Shown::Share { .. }).then(|| FACTORS.date.to_string()),
        }
    }
}

impl From<Estimate> for Figure {
    fn from(estimate: Estimate) -> Figure {
        Figure {
            text: estimate.text(),
            measured: matches!(estimate.low, Shown::Share { .. }).then(|| FACTORS.date.to_string()),
        }
    }
}

/// Turns API-price dollars into the plan's unit.
pub fn convert(plan: PlanKind, dollars: f64) -> Shown {
    let max = (FACTORS.five_hour_per_percent, FACTORS.weekly_per_percent);
    match plan {
        PlanKind::Max => Shown::Share {
            five_hour: Some(dollars / max.0),
            weekly: dollars / max.1,
        },
        PlanKind::Pro => Shown::Share {
            five_hour: Some(dollars / (max.0 * PRO_RATIO)),
            weekly: dollars / (max.1 * PRO_RATIO),
        },
        PlanKind::Ultra => Shown::Share {
            five_hour: None,
            weekly: dollars / (max.1 * ULTRA_WEEKLY_RATIO),
        },
        PlanKind::Api => Shown::Dollars(dollars),
        PlanKind::Unknown => Shown::ApiPrice(dollars),
    }
}

/// A run's recorded cost in the plan's unit; none when it reported none.
pub fn actual(plan: PlanKind, cost: Option<f64>) -> Option<Shown> {
    cost.map(|c| convert(plan, c))
}

/// The recorded costs of the last 7 days, all kinds and projects, dismissed runs included; none when they sum to nothing.
pub fn total(records: &[Record], now_ms: u64, plan: PlanKind) -> Option<Shown> {
    let sum: f64 = records
        .iter()
        .filter(|r| r.at_ms >= now_ms.saturating_sub(WEEK_MS))
        .filter_map(|r| r.cost)
        .sum();
    (sum > 0.0).then(|| convert(plan, sum))
}

/// What `units` of a kind cost: First map's units are parts, every other kind's are runs.
pub fn estimate(records: &[Record], kind: Kind, units: u32, plan: PlanKind) -> Estimate {
    let mut of_kind: Vec<&Record> = records
        .iter()
        .filter(|r| r.kind == kind && r.cost.is_some())
        .filter(|r| kind != Kind::FirstMap || r.units.is_some_and(|u| u > 0))
        .collect();
    of_kind.sort_by_key(|r| r.at_ms);
    let start = of_kind.len().saturating_sub(LAST_RECORDS);
    let mut per_unit: Vec<f64> = of_kind[start..]
        .iter()
        .map(|r| r.cost.unwrap_or(0.0) / f64::from(r.units.unwrap_or(1).max(1)))
        .collect();
    let (low, high) = if per_unit.len() < MIN_RECORDS {
        trial_range(kind)
    } else {
        per_unit.sort_by(f64::total_cmp);
        (quantile(&per_unit, 1), quantile(&per_unit, 3))
    };
    let units = f64::from(units);
    Estimate {
        low: convert(plan, low * units),
        high: convert(plan, high * units),
    }
}

/// The trial's per-unit dollars (`docs/studio/research/run-cost.md`, "The trial's figures for the cost estimate").
fn trial_range(kind: Kind) -> (f64, f64) {
    match kind {
        Kind::FirstMap => (0.034, 0.051),
        Kind::MapReview => (0.35, 0.82),
        Kind::BackLaw | Kind::MicroWorld => (0.32, 0.39),
    }
}

/// The exclusive method (Python's `statistics.quantiles` default) over sorted values: the `quarters`/4 quantile.
fn quantile(sorted: &[f64], quarters: usize) -> f64 {
    let n = sorted.len();
    let (whole, rest) = (quarters * (n + 1) / 4, quarters * (n + 1) % 4);
    if whole < 1 {
        return sorted[0];
    }
    if whole >= n {
        return sorted[n - 1];
    }
    sorted[whole - 1] + (rest as f64 / 4.0) * (sorted[whole] - sorted[whole - 1])
}

/// A percent range: "under 1%" when it all is, "up to about N%" when only its low end is, else "about N%" or "about A–B%".
fn percents(low: f64, high: f64) -> String {
    let (a, b) = (low.round(), high.round());
    if high < 1.0 {
        "under 1%".to_string()
    } else if low < 1.0 {
        format!("up to about {b}%")
    } else if a == b {
        format!("about {a}%")
    } else {
        format!("about {a}–{b}%")
    }
}

fn dollars(low: f64, high: f64) -> String {
    let (a, b) = (format!("${low:.2}"), format!("${high:.2}"));
    if a == b { a } else { format!("{a}–{b}") }
}

fn text(low: Shown, high: Shown) -> String {
    match (low, high) {
        (
            Shown::Share {
                five_hour: fl,
                weekly: wl,
            },
            Shown::Share {
                five_hour: fh,
                weekly: wh,
            },
        ) => {
            let week = format!("{} of the week", percents(wl, wh));
            match (fl, fh) {
                (Some(l), Some(h)) => format!("{} of the 5-hour window, {week}", percents(l, h)),
                _ => week,
            }
        }
        (Shown::Dollars(l), Shown::Dollars(h)) => dollars(l, h),
        (Shown::ApiPrice(l), Shown::ApiPrice(h)) => format!("{} API price", dollars(l, h)),
        _ => String::new(),
    }
}

impl Shown {
    /// The words for the figure, such as "about 3% of the 5-hour window, under 1% of the week" or "$0.41 API price".
    pub fn text(&self) -> String {
        text(*self, *self)
    }
}

impl Estimate {
    /// The words for the range, in the same form as [`Shown::text`].
    pub fn text(&self) -> String {
        text(self.low, self.high)
    }
}
