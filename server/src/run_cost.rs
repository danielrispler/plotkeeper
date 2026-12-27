//! Run cost's engine (spec danielrispler/plotkeeper#1056, ticket #1059): what a background run costs, in the plan's unit.
//! A pure module with no I/O. The estimate comes from recorded costs (the last 20 of a kind, their extremes for First map and quartiles otherwise), or from the
//! calibration trial's figures when fewer than 3 are recorded; Update map's comes from its own presses alone, the first one on
//! (#1195); an actual figure and the 7-day total are recorded costs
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
/// The share of a First map draft's cost its reviewers take: 44–57% of each of the trial's five drafts
/// (`docs/studio/research/run-cost.md`, "The runs").
const REVIEWER_SHARE: f64 = 0.5;
/// First map's dollars a part on Sonnet 5.5 (`docs/studio/research/run-cost.md`, "The runs").
const SONNET_FIRST_MAP: (f64, f64) = (0.034, 0.051);
/// First map's dollars a part on Opus 5.5 (`docs/studio/research/run-cost.md`, "The scan builds").
const OPUS_FIRST_MAP: (f64, f64) = (0.04, 0.25);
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
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub kind: Kind,
    /// Parts covered by this law draft, or counted for a First map draft or Update map press.
    pub units: Option<u32>,
    /// Whether Update map submitted the run (a First map kind's).
    pub update: bool,
    /// False for group facts, true for reading fallback, absent on older or ungrouped runs.
    pub fallback: Option<bool>,
    /// The key of the view that keeps the run's answer: for First map, the draft's id, which every run of the draft keeps.
    pub subject: Option<String>,
    /// In dollars; none when the run reported no cost.
    pub cost: Option<f64>,
    /// When the run ended, in epoch milliseconds.
    pub at_ms: u64,
    /// The model that cost the most in the run; none on a line from before #1060.
    pub model: Option<String>,
}

/// A model family the estimate has figures for (#1111): a run's model, or `backgroundRuns.model`, read by its name, so an
/// alias such as `opus` and a full id such as `claude-opus-5-5` are one family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Sonnet,
    Opus,
}

impl Family {
    /// The family `model` names; none for a model with no figures of its own, such as Haiku or Fable.
    fn of(model: &str) -> Option<Family> {
        let model = model.to_ascii_lowercase();
        if model.contains("opus") {
            Some(Family::Opus)
        } else if model.contains("sonnet") {
            Some(Family::Sonnet)
        } else {
            None
        }
    }

    /// The family an estimate assumes: `setting`'s (`backgroundRuns.model`, or the kind's own model) when set, else that of the
    /// newest recorded run that names a model and is of a kind with none of its own, which ran on the CLI's default, else Opus.
    /// A model with no figures of its own gets Opus's, the dearest measured, so the estimate errs high.
    fn assumed(records: &[Record], setting: Option<&str>) -> Family {
        let newest = || {
            records
                .iter()
                .filter(|r| r.kind.default_model().is_none() && r.model.is_some())
                .max_by_key(|r| r.at_ms)
                .and_then(|r| r.model.as_deref())
        };
        setting
            .or_else(newest)
            .and_then(Family::of)
            .unwrap_or(Family::Opus)
    }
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

/// First map’s extremes, or the middle half for other kinds.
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
    /// Distinguish an API key from an unknown plan without parsing the display text.
    pub api: bool,
}

impl From<Shown> for Figure {
    fn from(shown: Shown) -> Figure {
        Figure {
            text: shown.text(),
            api: matches!(shown, Shown::Dollars(_)),
            measured: matches!(shown, Shown::Share { .. }).then(|| FACTORS.date.to_string()),
        }
    }
}

impl From<Estimate> for Figure {
    fn from(estimate: Estimate) -> Figure {
        Figure {
            text: estimate.text(),
            ..estimate.high.into()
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

/// The recorded costs of the last 7 days, all kinds and projects, dismissed runs included; none when they sum to nothing. A
/// subscriber's is the week's share alone: a week's spend says nothing of a 5-hour window.
pub fn total(records: &[Record], now_ms: u64, plan: PlanKind) -> Option<Shown> {
    let sum: f64 = records
        .iter()
        .filter(|r| r.at_ms >= now_ms.saturating_sub(WEEK_MS))
        .filter_map(|r| r.cost)
        .sum();
    (sum > 0.0).then(|| match convert(plan, sum) {
        Shown::Share { weekly, .. } => Shown::Share {
            five_hour: None,
            weekly,
        },
        other => other,
    })
}

/// What `units` of a kind cost: First map and Law draft count parts. Other kinds count runs. `model` is `backgroundRuns.model`, which
/// picks the model whose records and figures the estimate uses ([`Family::assumed`]).
pub fn estimate(
    records: &[Record],
    kind: Kind,
    units: u32,
    plan: PlanKind,
    model: Option<&str>,
) -> Estimate {
    let model = model.or_else(|| kind.default_model());
    let range = per_unit(records, kind, Family::assumed(records, model));
    times(range, f64::from(units), plan)
}

/// `low` to `high` dollars a unit, for `units` of them, in the plan's unit.
fn times((low, high): (f64, f64), units: f64, plan: PlanKind) -> Estimate {
    Estimate {
        low: convert(plan, low * units),
        high: convert(plan, high * units),
    }
}

/// The units `parts` parts of a Map draft count as: all of them, or [`REVIEWER_SHARE`] when a `reviewer` alone runs again.
fn share(parts: u32, reviewer: bool) -> f64 {
    f64::from(parts) * if reviewer { REVIEWER_SHARE } else { 1.0 }
}

/// What Retry of a failed Map draft group of `parts` parts costs, from the same per-part figure as Draft the map's, recorded or
/// the trial's. A writer's Retry sets the group going again, writer, reviewer and any redraft: the group's parts of a whole
/// draft. A `reviewer`'s Retry runs the reviewer alone: [`REVIEWER_SHARE`] of that. `model` as for [`estimate`].
pub fn retry(
    records: &[Record],
    parts: u32,
    reviewer: bool,
    plan: PlanKind,
    model: Option<&str>,
) -> Estimate {
    let range = per_unit(records, Kind::FirstMap, Family::assumed(records, model));
    times(range, share(parts, reviewer), plan)
}

/// One past story, including its claim check and retry. Fall back to full briefs
/// of the same family, then to the five Opus stories of the #1416 trial.
pub fn past_story(
    records: &[studio_understanding::pr_brief::BriefRecord],
    plan: PlanKind,
    model: &str,
) -> (Estimate, Option<u64>) {
    let family = Family::assumed(&[], Some(model));
    let sample = recent_stories(records, |writer, cost| {
        Family::of(writer) == Some(family) && cost > 0.0
    });
    let Some(sample) = sample else {
        return (times((0.19, 0.34), 1., plan), None);
    };
    let mut costs: Vec<_> = sample.iter().map(|r| r.0).collect();
    costs.sort_by(f64::total_cmp);
    (
        times((quantile(&costs, 1), quantile(&costs, 3)), 1., plan),
        median_ms(&sample),
    )
}

/// How long a story takes with `model`, one whose writer tells no cost: it has no other figure.
pub fn past_story_ms(
    records: &[studio_understanding::pr_brief::BriefRecord],
    model: &str,
) -> Option<u64> {
    median_ms(&recent_stories(records, |writer, _| writer == model)?)
}

/// The cost and the time of the newest past stories, else full briefs, that `counts`, asked with the writer's model and the cost.
fn recent_stories(
    records: &[studio_understanding::pr_brief::BriefRecord],
    counts: impl Fn(&str, f64) -> bool,
) -> Option<Vec<(f64, u64)>> {
    use studio_understanding::pr_brief::BriefKind;
    [BriefKind::Past, BriefKind::Full]
        .into_iter()
        .find_map(|kind| {
            let mut sample: Vec<_> = (records.iter().filter(|r| r.kind() == kind))
                .filter_map(|r| {
                    let cost = r.calls.iter().map(|c| c.cost_usd).sum::<f64>();
                    let ms = r.calls.iter().map(|c| c.duration_ms).sum::<u64>();
                    counts(&r.calls.first()?.model, cost).then_some((r.at, cost, ms))
                })
                .collect();
            sample.sort_by_key(|r| std::cmp::Reverse(r.0));
            sample.truncate(LAST_RECORDS);
            (sample.len() >= MIN_RECORDS)
                .then(|| sample.into_iter().map(|(_, cost, ms)| (cost, ms)).collect())
        })
}

fn median_ms(sample: &[(f64, u64)]) -> Option<u64> {
    let mut ms: Vec<_> = sample.iter().map(|r| r.1).collect();
    ms.sort_unstable();
    let n = ms.len();
    Some(u64::midpoint(ms[n / 2], ms[(n - 1) / 2])).filter(|ms| *ms > 0)
}

/// What Update map costs for `parts` parts (#1195), from its own earlier presses alone, the first one on; none with no press of
/// the model that recorded both its parts and a cost. `reviewer`: a writer group's reviewer alone runs again, [`REVIEWER_SHARE`]
/// of that. `model` as for [`estimate`].
pub fn update_estimate(
    records: &[Record],
    parts: u32,
    reviewer: bool,
    plan: PlanKind,
    model: Option<&str>,
) -> Option<Estimate> {
    let records = of_family(records, Family::assumed(records, model));
    let per_part = recent(drafts(&records, Kind::FirstMap, true));
    if per_part.is_empty() {
        return None;
    }
    let range = (quantile(&per_part, 1), quantile(&per_part, 3));
    Some(times(range, share(parts, reviewer), plan))
}

/// Range of the newest 20 costs for this family, or the trial range with fewer than three.
/// First map and Law draft count whole drafts per part, and other kinds count runs. Only runs of `family` count: a run that names
/// no model counts for none.
fn per_unit(records: &[Record], kind: Kind, family: Family) -> (f64, f64) {
    measured(&of_family(records, family), kind).unwrap_or_else(|| trial_range(kind, family))
}

fn measured(records: &[&Record], kind: Kind) -> Option<(f64, f64)> {
    // (when, dollars per unit) of each run, or for First map of each draft.
    let per_unit = recent(if matches!(kind, Kind::FirstMap | Kind::LawDraft) {
        drafts(records, kind, false)
    } else {
        records
            .iter()
            .filter(|r| r.kind == kind)
            .filter_map(|r| Some((r.at_ms, r.cost?)))
            .collect()
    });
    if kind == Kind::FirstMap && per_unit.len() >= MIN_RECORDS {
        return Some((per_unit[0], per_unit[per_unit.len() - 1]));
    }
    (per_unit.len() >= MIN_RECORDS).then(|| (quantile(&per_unit, 1), quantile(&per_unit, 3)))
}

/// The records of `family`'s runs.
fn of_family(records: &[Record], family: Family) -> Vec<&Record> {
    records
        .iter()
        .filter(|r| r.model.as_deref().and_then(Family::of) == Some(family))
        .collect()
}

/// The newest [`LAST_RECORDS`] of `costs`, each (when, dollars per unit), as sorted dollars.
fn recent(mut costs: Vec<(u64, f64)>) -> Vec<f64> {
    costs.sort_by_key(|(at, _)| *at);
    let start = costs.len().saturating_sub(LAST_RECORDS);
    let mut dollars: Vec<f64> = costs[start..].iter().map(|(_, cost)| *cost).collect();
    dollars.sort_by(f64::total_cmp);
    dollars
}

/// Each First map draft's, or with `update` each Update map press's, (last run's time, dollars per part): every run's cost that
/// keeps the draft's id, writers, reviewers, redrafts, retries and the zone run, over the parts its first runs recorded, which are
/// each of the draft's parts once. A run with no draft id, a draft with no parts recorded or no cost, gives none.
fn drafts(records: &[&Record], kind: Kind, update: bool) -> Vec<(u64, f64)> {
    let mut drafts: std::collections::BTreeMap<&str, (u64, u32, f64)> = Default::default();
    for record in records
        .iter()
        .filter(|r| r.kind == kind && r.update == update)
    {
        let Some(subject) = record.subject.as_deref() else {
            continue;
        };
        let (at, parts, cost) = drafts.entry(subject).or_default();
        *at = (*at).max(record.at_ms);
        *parts += record.units.unwrap_or(0);
        *cost += record.cost.unwrap_or(0.0);
    }
    drafts
        .into_values()
        .filter(|(_, parts, cost)| *parts > 0 && *cost > 0.0)
        .map(|(at, parts, cost)| (at, cost / f64::from(parts)))
        .collect()
}

/// The trials' per-unit dollars (`docs/studio/research/run-cost.md`, "The trial's figures for the cost estimate"). First map and
/// Law draft have separate figures for each measured family.
fn trial_range(kind: Kind, family: Family) -> (f64, f64) {
    match kind {
        Kind::FirstMap => match family {
            Family::Sonnet => SONNET_FIRST_MAP,
            Family::Opus => OPUS_FIRST_MAP,
        },
        // Default-effort writer groups across both repositories (docs/studio/research/law-draft.md).
        Kind::LawDraft => match family {
            Family::Opus => (0.05, 0.46),
            Family::Sonnet => (0.087 / 5.0, 0.136 / 2.0),
        },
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
