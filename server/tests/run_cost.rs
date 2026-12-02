//! Run cost's engine (spec #1056, ticket #1059): the unit conversion, the estimate from records and the 7-day total, as
//! tables over the module's public functions. Whether the factors are right is the trial's to say, not a test's.

use studio_server::run_cost::{PlanKind, Record, actual, convert, estimate, total};
use studio_server::runner::Kind;

const DAY: u64 = 86_400_000;

fn rec(kind: Kind, units: Option<u32>, cost: Option<f64>, at_ms: u64) -> Record {
    Record {
        kind,
        units,
        cost,
        at_ms,
    }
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
    // 22 map reviews: the two oldest are far off and fall outside the last 20.
    let mut twenty_two = many(Kind::MapReview, None, &[100.0, 100.0]);
    twenty_two.extend(
        many(Kind::MapReview, None, &[0.5; 20])
            .into_iter()
            .map(|mut r| {
                r.at_ms += 10;
                r
            }),
    );
    let mut mixed = many(Kind::MapReview, None, &[0.2, 0.4, 0.6, 0.8]);
    mixed.push(rec(Kind::MapReview, None, None, 9)); // no cost: not a record of the kind's cost
    mixed.extend(many(Kind::BackLaw, None, &[50.0, 50.0, 50.0])); // another kind

    // (name, records, kind, units, plan, text)
    let rows: Vec<(&str, Vec<Record>, Kind, u32, PlanKind, &str)> = vec![
        (
            "first map: quartiles of the per-part costs, times the parts",
            many(Kind::FirstMap, Some(10), &[0.25, 0.42, 0.43, 0.43, 0.59]),
            Kind::FirstMap,
            20,
            PlanKind::Api,
            "$0.67–$1.02",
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
            twenty_two,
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
        assert_eq!(estimate(&records, kind, units, plan).text(), text, "{name}");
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
    let week = [rec(Kind::MapReview, None, Some(5.8), now)];
    assert_eq!(
        total(&week, now, PlanKind::Ultra).unwrap().text(),
        "about 1% of the week"
    );
}
