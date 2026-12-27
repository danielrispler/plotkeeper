//! Run cost's engine (spec #1056, ticket #1059): the unit conversion, the estimate from records and the 7-day total, as
//! tables over the module's public functions. Whether the factors are right is the trial's to say, not a test's.

use studio_server::run_cost::{
    PlanKind, Record, actual, convert, estimate, retry, total, update_estimate,
};
use studio_server::runner::Kind;

const SONNET: Option<&str> = Some("claude-sonnet-5-5");

const DAY: u64 = 86_400_000;

fn rec(kind: Kind, units: Option<u32>, cost: Option<f64>, at_ms: u64) -> Record {
    Record {
        kind,
        units,
        update: false,
        fallback: None,
        subject: None,
        cost,
        at_ms,
        model: SONNET.map(str::to_string),
    }
}

/// One First map draft, `subject`, as its runs record it: each first writer group with its parts and a cost, then the runs
/// that carry no parts (its reviewers, redrafts, retries and zone run) with theirs.
fn draft(subject: &str, at: u64, writers: &[(u32, f64)], others: &[f64]) -> Vec<Record> {
    let line = |units, cost| Record {
        subject: Some(subject.to_string()),
        ..rec(Kind::FirstMap, units, Some(cost), at)
    };
    let writers = writers.iter().map(|&(units, cost)| line(Some(units), cost));
    writers
        .chain(others.iter().map(|&cost| line(None, cost)))
        .collect()
}

/// Three drafts at $0.10, $0.14 and $0.12 a part, whole: a: 10 parts, $1.00 (two writers, two reviewers, a redraft and its
/// reviewer); b: 10 parts, $1.40 (two writers, two reviewers, the zone run); c: 20 parts, $2.40 (two writers, two reviewers,
/// a retried writer). Their writers alone cost $0.04, $0.06 and $0.05 a part.
fn three_drafts() -> Vec<Record> {
    [
        draft("a", 1, &[(5, 0.20), (5, 0.20)], &[0.25, 0.25, 0.05, 0.05]),
        draft("b", 2, &[(5, 0.30), (5, 0.30)], &[0.30, 0.30, 0.20]),
        draft("c", 3, &[(10, 0.50), (10, 0.50)], &[0.50, 0.50, 0.40]),
    ]
    .concat()
}

/// `records` as runs Update map submitted.
fn updates(records: Vec<Record>) -> Vec<Record> {
    let records = records.into_iter();
    records.map(|r| Record { update: true, ..r }).collect()
}

#[test]
fn dollars_become_the_plans_unit() {
    // (plan, dollars, text). Max: $0.41 per 5-hour percent, $2.9 per weekly percent. Pro: a fifth of Max's dollars per
    // percent. Ultra: no 5-hour window, a weekly percent of twice Max's dollars.
    let rows = [
        (
            PlanKind::Max,
            0.41,
            "about 1% of the 5-hour window, under 1% of the week",
        ),
        (
            PlanKind::Max,
            4.10,
            "about 10% of the 5-hour window, about 1% of the week",
        ),
        (
            PlanKind::Pro,
            0.41,
            "about 5% of the 5-hour window, under 1% of the week",
        ),
        (
            PlanKind::Pro,
            0.82,
            "about 10% of the 5-hour window, about 1% of the week",
        ),
        (PlanKind::Ultra, 5.80, "about 1% of the week"),
        (PlanKind::Ultra, 0.41, "under 1% of the week"),
        (PlanKind::Api, 0.41, "$0.41"),
        (PlanKind::Unknown, 0.41, "$0.41 API price"),
    ];
    for (plan, dollars, text) in rows {
        assert_eq!(convert(plan, dollars).text(), text, "{plan:?} {dollars}");
    }
    assert_eq!(actual(PlanKind::Api, Some(1.234)).unwrap().text(), "$1.23");
    assert_eq!(actual(PlanKind::Max, None), None);
}

#[allow(
    clippy::too_many_lines,
    clippy::type_complexity,
    reason = "one table with a row for each rule of the estimate"
)]
#[test]
fn the_estimate_comes_from_recent_records_or_the_trials_figures() {
    let many = |kind, units, costs: &[f64]| -> Vec<Record> {
        costs
            .iter()
            .enumerate()
            .map(|(i, c)| rec(kind, units, Some(*c), i as u64 + 1))
            .collect()
    };
    // 30 map reviews: the 10 oldest are far off, enough to move the quartiles, and fall outside the last 20.
    let mut thirty = many(Kind::MapReview, None, &[100.0; 10]);
    thirty.extend(
        many(Kind::MapReview, None, &[0.5; 20])
            .into_iter()
            .map(|mut r| {
                r.at_ms += 10;
                r
            }),
    );
    let drafts = three_drafts();
    let mut mixed = many(Kind::MapReview, None, &[0.2, 0.4, 0.6, 0.8]);
    mixed.push(rec(Kind::MapReview, None, None, 9)); // no cost: not a record of the kind's cost
    mixed.extend(many(Kind::BackLaw, None, &[50.0, 50.0, 50.0])); // another kind

    // (name, records, kind, units, plan, text)
    let rows: Vec<(&str, Vec<Record>, Kind, u32, PlanKind, &str)> = vec![
        (
            "first map: extremes of the per-part costs, times the parts",
            [
                draft("a", 1, &[(10, 0.25)], &[]),
                draft("b", 2, &[(10, 0.42)], &[]),
                draft("c", 3, &[(10, 0.43)], &[]),
                draft("d", 4, &[(10, 0.43)], &[]),
                draft("e", 5, &[(10, 0.59)], &[]),
            ]
            .concat(),
            Kind::FirstMap,
            20,
            PlanKind::Api,
            "$0.50–$1.18",
        ),
        (
            "first map's part is of a whole draft: every run of it over its writers' parts",
            drafts.clone(),
            Kind::FirstMap,
            10,
            PlanKind::Api,
            "$1.00–$1.40",
        ),
        (
            "first map leaves Update map's presses out, parts recorded or not",
            [
                drafts.clone(),
                updates(draft("u", 9, &[(1, 90.0)], &[90.0])),
            ]
            .concat(),
            Kind::FirstMap,
            10,
            PlanKind::Api,
            "$1.00–$1.40",
        ),
        (
            "two drafts are too few, however many runs they had",
            drafts[..drafts.len() - 5].to_vec(),
            Kind::FirstMap,
            10,
            PlanKind::Api,
            "$0.34–$0.51",
        ),
        (
            "first map lines without units fall back to the trial",
            many(Kind::FirstMap, None, &[0.5; 6]),
            Kind::FirstMap,
            10,
            PlanKind::Api,
            "$0.34–$0.51",
        ),
        (
            "other kinds are per run, quartiles of the costs",
            mixed,
            Kind::MapReview,
            1,
            PlanKind::Api,
            "$0.25–$0.75",
        ),
        (
            "only the last 20 records count",
            thirty,
            Kind::MapReview,
            1,
            PlanKind::Api,
            "$0.50",
        ),
        (
            "map review with no records: the trial",
            vec![],
            Kind::MapReview,
            1,
            PlanKind::Api,
            "$0.35–$0.82",
        ),
        (
            "two back-law records are too few",
            many(Kind::BackLaw, None, &[9.0, 9.0]),
            Kind::BackLaw,
            1,
            PlanKind::Api,
            "$0.32–$0.39",
        ),
        (
            "micro-world with no records: the trial, times the runs, an unknown plan",
            vec![],
            Kind::MicroWorld,
            2,
            PlanKind::Unknown,
            "$0.64–$0.78 API price",
        ),
        (
            "Max has both windows",
            vec![],
            Kind::BackLaw,
            10,
            PlanKind::Max,
            "about 8–10% of the 5-hour window, about 1% of the week",
        ),
        (
            "Pro: a low weekly share reads as up to",
            vec![],
            Kind::MapReview,
            1,
            PlanKind::Pro,
            "about 4–10% of the 5-hour window, up to about 1% of the week",
        ),
        (
            "Ultra has no 5-hour share",
            vec![],
            Kind::BackLaw,
            100,
            PlanKind::Ultra,
            "about 6–7% of the week",
        ),
        (
            "a share under 1%",
            many(Kind::MapReview, None, &[0.001; 3]),
            Kind::MapReview,
            1,
            PlanKind::Max,
            "under 1% of the 5-hour window, under 1% of the week",
        ),
    ];
    for (name, records, kind, units, plan, text) in rows {
        assert_eq!(
            estimate(&records, kind, units, plan, SONNET).text(),
            text,
            "{name}"
        );
    }
}

/// `records` as runs of `model` (none: a line from before #1060, which names none).
fn on(model: Option<&str>, records: Vec<Record>) -> Vec<Record> {
    let model = model.map(str::to_string);
    records
        .into_iter()
        .map(|r| Record {
            model: model.clone(),
            ..r
        })
        .collect()
}

#[allow(
    clippy::too_many_lines,
    clippy::type_complexity,
    reason = "one table with a row for each rule of the assumed model"
)]
#[test]
fn the_estimate_assumes_the_model_the_runs_will_use() {
    let opus = Some("claude-opus-5-5");
    // First map figures retain the plan metadata on the wire.
    for (plan, share, api) in [
        (PlanKind::Max, true, false),
        (PlanKind::Pro, true, false),
        (PlanKind::Ultra, true, false),
        (PlanKind::Api, false, true),
        (PlanKind::Unknown, false, false),
    ] {
        let figure =
            studio_server::run_cost::Figure::from(estimate(&[], Kind::FirstMap, 10, plan, opus));
        let wire = serde_json::to_value(figure).unwrap();
        assert_eq!(wire["api"], api);
        assert_eq!(wire["measured"].is_string(), share);
        if api {
            assert_eq!(wire["text"], "$0.40–$2.50");
        }
    }
    let reviews = |model, costs: &[f64], from: u64| -> Vec<Record> {
        let records = costs.iter().enumerate();
        on(
            model,
            records
                .map(|(i, c)| rec(Kind::MapReview, None, Some(*c), from + i as u64))
                .collect(),
        )
    };
    let mut opus_newest = reviews(SONNET, &[0.1], 1);
    opus_newest.extend(reviews(opus, &[0.1], 2));
    let mut sonnet_newest = reviews(opus, &[0.1], 1);
    sonnet_newest.extend(reviews(SONNET, &[0.1], 2));
    let mut both = reviews(opus, &[0.2, 0.4, 0.6, 0.8], 1);
    both.extend(reviews(SONNET, &[50.0, 50.0, 50.0], 10));
    both.extend(reviews(None, &[90.0, 90.0, 90.0], 20));

    let law = |parts, cost, at| Record {
        subject: Some(format!("fill-{at}")),
        ..rec(Kind::LawDraft, parts, Some(cost), at)
    };
    let mut laws = on(opus, vec![law(Some(2), 0.20, 1), law(Some(4), 0.80, 2)]);
    laws.extend(on(opus, vec![law(None, 9.0, 3), law(Some(0), 9.0, 4)]));
    let few_laws = laws.clone();
    let mut pinned_newest = reviews(SONNET, &[0.10], 0);
    pinned_newest.extend(laws.clone());
    laws.extend(on(opus, vec![law(Some(1), 0.30, 5)]));
    laws.extend([
        law(Some(2), 1.0, 6),
        law(Some(1), 0.5, 7),
        law(Some(4), 2.0, 8),
    ]);

    // (name, records, backgroundRuns.model, kind, units, text), on an API key. First map's starting figure a part:
    // Sonnet $0.034–0.051, Opus $0.04–0.25.
    let rows: Vec<(&str, Vec<Record>, Option<&str>, Kind, u32, &str)> = vec![
        (
            "a pinned law draft does not change First map's assumed model",
            pinned_newest,
            None,
            Kind::FirstMap,
            4,
            "$0.14–$0.20",
        ),
        (
            "a law fill includes the reviewer that carries its subject",
            three_drafts()
                .into_iter()
                .map(|r| Record {
                    kind: Kind::LawDraft,
                    ..r
                })
                .collect(),
            SONNET,
            Kind::LawDraft,
            1,
            "$0.10–$0.14",
        ),
        (
            "two law drafts with part counts use the Opus trial",
            few_laws,
            None,
            Kind::LawDraft,
            2,
            "$0.10–$0.92",
        ),
        (
            "law drafts use Opus despite the newer Sonnet run",
            laws.clone(),
            None,
            Kind::LawDraft,
            2,
            "$0.20–$0.60",
        ),
        (
            "law drafts use the configured family's records",
            laws,
            SONNET,
            Kind::LawDraft,
            2,
            "$1.00",
        ),
        (
            "law drafts on Sonnet start at its measured per-part cost",
            vec![],
            SONNET,
            Kind::LawDraft,
            10,
            "$0.17–$0.68",
        ),
        (
            "no setting, no records: Opus, the dearest measured",
            vec![],
            None,
            Kind::FirstMap,
            4,
            "$0.16–$1.00",
        ),
        (
            "the setting's full id",
            vec![],
            SONNET,
            Kind::FirstMap,
            4,
            "$0.14–$0.20",
        ),
        (
            "the setting's alias",
            vec![],
            Some("sonnet"),
            Kind::FirstMap,
            4,
            "$0.14–$0.20",
        ),
        (
            "an Opus alias",
            vec![],
            Some("opus"),
            Kind::FirstMap,
            4,
            "$0.16–$1.00",
        ),
        (
            "a model with no figures of its own: Opus's",
            vec![],
            Some("haiku"),
            Kind::FirstMap,
            4,
            "$0.16–$1.00",
        ),
        (
            "no setting: the newest run's model, Sonnet",
            sonnet_newest,
            None,
            Kind::FirstMap,
            4,
            "$0.14–$0.20",
        ),
        (
            "no setting: the newest run's model, Opus",
            opus_newest,
            None,
            Kind::FirstMap,
            4,
            "$0.16–$1.00",
        ),
        (
            "Sonnet drafts do not count for an Opus estimate: its starting figure",
            three_drafts(),
            Some("opus"),
            Kind::FirstMap,
            4,
            "$0.16–$1.00",
        ),
        (
            "Opus drafts count for an Opus estimate",
            on(opus, three_drafts()),
            Some("opus"),
            Kind::FirstMap,
            10,
            "$1.00–$1.40",
        ),
        (
            "drafts that name no model count for none",
            on(None, three_drafts()),
            SONNET,
            Kind::FirstMap,
            10,
            "$0.34–$0.51",
        ),
        (
            "other kinds: only the assumed model's runs",
            both,
            Some("opus"),
            Kind::MapReview,
            1,
            "$0.25–$0.75",
        ),
    ];
    for (name, records, model, kind, units, text) in rows {
        let shown = estimate(&records, kind, units, PlanKind::Api, model).text();
        assert_eq!(shown, text, "{name}");
    }
}

#[test]
fn a_map_draft_retry_costs_its_groups_share_of_a_draft() {
    // (the records, backgroundRuns.model, the group's parts, whether only its reviewer runs again, the text). A writer's Retry
    // sets the group going again, writer, reviewer and redrafts: its parts of a whole draft. A reviewer's runs the reviewer
    // alone: half that. The model is picked as for the estimate.
    let rows = [
        (vec![], SONNET, 2, false, "$0.07–$0.10"),
        (vec![], SONNET, 2, true, "$0.03–$0.05"),
        (three_drafts(), SONNET, 10, false, "$1.00–$1.40"),
        (three_drafts(), SONNET, 10, true, "$0.50–$0.70"),
        (vec![], None, 4, false, "$0.16–$1.00"),
        (three_drafts(), Some("opus"), 4, false, "$0.16–$1.00"),
    ];
    for (records, model, parts, reviewer, text) in rows {
        let shown = retry(&records, parts, reviewer, PlanKind::Api, model).text();
        assert_eq!(shown, text, "{model:?}, {parts} parts, reviewer {reviewer}");
    }
}

#[allow(
    clippy::type_complexity,
    reason = "one table with a row for each rule of Update map's estimate"
)]
#[test]
fn update_maps_estimate_comes_from_its_own_presses_from_the_first_one_on() {
    let check_only = || updates(draft("u", 1, &[(3, 1.80)], &[]));
    let whole = || updates(draft("v", 2, &[(2, 0.50), (3, 0.50)], &[0.70, 0.30]));
    let old_lines = || updates(draft("w", 3, &[], &[1.82]));
    // Twenty presses at $0.50 a part after ten far off, enough to move the quartiles.
    let mut thirty = vec![];
    for at in 1..31 {
        let cost = if at <= 10 { 200.0 } else { 1.0 };
        thirty.extend(updates(draft(&at.to_string(), at, &[(2, cost)], &[])));
    }
    // (name, records, backgroundRuns.model, parts, whether only a writer group's reviewer runs again, the text).
    let rows: Vec<(&str, Vec<Record>, Option<&str>, u32, bool, Option<&str>)> = vec![
        ("no records: no figure", vec![], SONNET, 3, false, None),
        (
            "First map drafts are no history",
            three_drafts(),
            SONNET,
            3,
            false,
            None,
        ),
        (
            "one check-only press",
            check_only(),
            SONNET,
            2,
            false,
            Some("$1.20"),
        ),
        (
            "every run of a press over its parts",
            whole(),
            SONNET,
            10,
            false,
            Some("$4.00"),
        ),
        (
            "two presses make a range",
            [check_only(), whole()].concat(),
            SONNET,
            10,
            false,
            Some("$4.00–$6.00"),
        ),
        (
            "a press with no parts recorded",
            old_lines(),
            SONNET,
            3,
            false,
            None,
        ),
        (
            "such a press beside a usable one",
            [check_only(), old_lines()].concat(),
            SONNET,
            2,
            false,
            Some("$1.20"),
        ),
        (
            "another model's press",
            check_only(),
            Some("opus"),
            3,
            false,
            None,
        ),
        (
            "only the last 20 presses",
            thirty,
            SONNET,
            2,
            false,
            Some("$1.00"),
        ),
        (
            "a reviewer alone: half",
            check_only(),
            SONNET,
            2,
            true,
            Some("$0.60"),
        ),
    ];
    for (name, records, model, parts, reviewer, text) in rows {
        let shown = update_estimate(&records, parts, reviewer, PlanKind::Api, model);
        assert_eq!(shown.map(|s| s.text()).as_deref(), text, "{name}");
    }
}

#[test]
fn the_total_sums_the_last_seven_days() {
    let now = 20 * DAY;
    // Every project and dismissed runs are in the records alike: only the cost and the time decide.
    let rows: Vec<(&str, Vec<Record>, Option<&str>)> = vec![
        ("no records", vec![], None),
        (
            "every kind inside the week adds up",
            vec![
                rec(Kind::FirstMap, Some(5), Some(0.5), now - DAY),
                rec(Kind::BackLaw, None, Some(0.25), now - 6 * DAY),
                rec(Kind::MicroWorld, None, Some(0.75), now),
            ],
            Some("$1.50"),
        ),
        (
            "a record older than 7 days is left out",
            vec![
                rec(Kind::MapReview, None, Some(0.5), now - 7 * DAY - 1),
                rec(Kind::MapReview, None, Some(0.25), now - 7 * DAY),
            ],
            Some("$0.25"),
        ),
        (
            "a missing cost adds nothing",
            vec![
                rec(Kind::MapReview, None, None, now - DAY),
                rec(Kind::MapReview, None, Some(0.5), now - DAY),
            ],
            Some("$0.50"),
        ),
        (
            "only missing costs: nothing to show",
            vec![rec(Kind::MapReview, None, None, now - DAY)],
            None,
        ),
    ];
    for (name, records, text) in rows {
        let shown = total(&records, now, PlanKind::Api);
        assert_eq!(shown.map(|s| s.text()).as_deref(), text, "{name}");
    }
    // A subscriber's total is the week's share alone: "about 4% of your week" (#1056, story 10).
    let rows = [
        (PlanKind::Ultra, 5.8, "about 1% of the week"),
        (PlanKind::Max, 15.0, "about 5% of the week"),
        (PlanKind::Pro, 0.58, "about 1% of the week"),
    ];
    for (plan, dollars, text) in rows {
        let week = [rec(Kind::MapReview, None, Some(dollars), now)];
        assert_eq!(total(&week, now, plan).unwrap().text(), text, "{plan:?}");
    }
}

#[test]
fn past_story_estimates_use_one_recent_sample_for_cost_and_time() {
    use studio_understanding::pr_brief::{
        BriefKind::{Full, Past, Since},
        BriefRecord, CallUsage,
    };
    let record = |kind, at, model: &str| BriefRecord {
        kind,
        at,
        calls: vec![
            CallUsage {
                model: model.into(),
                cost_usd: at as f64,
                duration_ms: at * 1000,
                ..Default::default()
            },
            CallUsage {
                cost_usd: 0.5,
                duration_ms: 100,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut records = vec![
        record(Some(Since), 55, "opus"),
        record(Some(Past), 99, "sonnet"),
        record(None, 7, "opus"),
        record(Some(Full), 8, "opus"),
    ];
    // Codex's, which tell no cost: never in Claude's figures.
    for i in 1..=5 {
        let mut free = record(Some(Past), 100 + i, "gpt-6.2-sol");
        free.calls.iter_mut().for_each(|call| call.cost_usd = 0.0);
        records.push(free);
    }
    for i in 1..=2 {
        records.push(record(Some(Past), i, "claude-opus-4-1"));
    }
    for (extra, low, high, time) in [
        (vec![], 0.19, 0.34, None),
        (vec![record(Some(Full), 9, "opus")], 7.5, 9.5, Some(8100)),
        (vec![record(Some(Past), 3, "opus")], 1.5, 3.5, Some(2100)),
        (
            (4..=21).map(|i| record(Some(Past), i, "opus")).collect(),
            6.75,
            17.25,
            Some(11600),
        ),
    ] {
        records.extend(extra);
        let (cost, ms) = studio_server::run_cost::past_story(&records, PlanKind::Api, "opus");
        assert_eq!(
            (cost.low, cost.high, ms),
            (
                convert(PlanKind::Api, low),
                convert(PlanKind::Api, high),
                time
            )
        );
    }
    assert_eq!(
        studio_server::run_cost::past_story_ms(&records, "gpt-6.2-sol"),
        Some(103100)
    );
    assert_eq!(
        studio_server::run_cost::past_story_ms(&records, "gpt-7"),
        None
    );
}
