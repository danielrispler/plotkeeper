//! Plan detection (spec #1056, "The plan"; ticket #1061): `/usage`'s stream read, and when detection reads and what it writes.

mod isolated_home;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use studio_server::{
    plan::{Config, Detector, Usage, read_usage},
    run_cost::PlanKind,
    runner::{self, Harness, HarnessCommand, Runner},
    settings::{Plan, plan_in},
};
use studio_test_support::fake::{self, Behaviour};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/usage");

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap()
}

#[test]
fn usage_reads_the_plan_from_the_report_and_the_key_source() {
    let init =
        |source: &str| format!(r#"{{"type":"system","subtype":"init","apiKeySource":"{source}"}}"#);
    let report = |report: &str| format!(r#"{{"type":"assistant","usage_report":{report}}}"#);
    let rows = [
        // The trial's capture, from Max: the session row's percent.
        (
            fixture("subscriber-max.jsonl"),
            Usage::Subscriber { five_hour: 30.0 },
        ),
        // Written from the documented shape: weekly rows with no session row; no `rate_limits` and a key source; a `null`
        // report, as when the login's token lacks the `user:profile` scope.
        (fixture("subscriber-ultra.jsonl"), Usage::Ultra),
        (fixture("api-key.jsonl"), Usage::Api),
        (fixture("null-report.jsonl"), Usage::Unknown),
        // Either sign of an API key is enough: no `rate_limits` on the subscription login, or a key source with limits.
        (
            format!("{}\n{}", init("none"), report(r#"{"session":{}}"#)),
            Usage::Api,
        ),
        (
            format!(
                "{}\n{}",
                init("apiKeyHelper"),
                report(
                    r#"{"rate_limits":{"limits":[{"kind":"session","group":"session","percent":3}]}}"#
                )
            ),
            Usage::Api,
        ),
        // Limits with no row to go on, no report at all, and output that is not the stream.
        (
            format!(
                "{}\n{}",
                init("none"),
                report(r#"{"rate_limits":{"limits":[]}}"#)
            ),
            Usage::Unknown,
        ),
        (init("none"), Usage::Unknown),
        ("Error: not logged in".to_string(), Usage::Unknown),
        (String::new(), Usage::Unknown),
    ];
    for (stream, want) in rows {
        assert_eq!(read_usage(&stream), want, "{stream}");
    }
}

/// A detector over a fresh data folder whose `settings.json` holds `settings`, with a fake `claude` that records its calls and
/// prints `stream`, and pairs at most once in `between_pairs`.
struct Bench {
    detector: Arc<Detector>,
    claude: PathBuf,
    dir: tempfile::TempDir,
}

fn bench(settings: &str, stream: &str, between_pairs: Duration) -> Bench {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("settings.json"), settings).unwrap();
    let claude = fake::fake(dir.path(), "claude", &said(stream));
    let detector = Detector::new(Config {
        settings: dir.path().join("settings.json"),
        data: dir.path().to_path_buf(),
        claude: Some(claude.clone()),
        between_pairs,
    });
    Bench {
        detector,
        claude,
        dir,
    }
}

fn said(stream: &str) -> Behaviour {
    Behaviour {
        stdout: stream.into(),
        record: true,
        ..Behaviour::default()
    }
}

/// `/usage` from a Max subscriber whose 5-hour window is `percent` used: the trial's capture, with its percent changed.
fn max_at(percent: u32) -> String {
    fixture("subscriber-max.jsonl").replace(r#""percent": 30"#, &format!(r#""percent": {percent}"#))
}

impl Bench {
    fn calls(&self) -> usize {
        fake::calls(&self.claude).len()
    }

    fn settings(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("settings.json")).unwrap()
    }

    fn plan(&self) -> Plan {
        plan_in(&self.settings())
    }

    /// `/usage` prints `stream` from now on.
    fn says(&self, stream: &str) {
        fake::fake(self.dir.path(), "claude", &said(stream));
    }
}

const TEN_MINUTES: Duration = Duration::from_secs(600);
const UNSET: &str = "{ // mine\n}";

#[test]
fn detection_never_writes_over_a_confirmed_or_malformed_plan_nor_reads_for_one() {
    // (`settings.json`, the plan it reads as). A malformed `plan` reads as unknown, and is Daniel's to fix: one detection could
    // not write over, and one it could.
    let rows = [
        (
            r#"{ "plan": { "kind": "max", "confirmed": true } }"#,
            Plan {
                kind: PlanKind::Max,
                confirmed: true,
            },
        ),
        (r#"{ "plan": "max" }"#, Plan::default()),
        (
            r#"{ "plan": { "kind": "gold", "confirmed": true } }"#,
            Plan::default(),
        ),
    ];
    for (settings, plan) in rows {
        for stream in [
            fixture("api-key.jsonl"),
            fixture("subscriber-ultra.jsonl"),
            max_at(10),
        ] {
            let bench = bench(settings, &stream, Duration::ZERO);
            for _ in 0..3 {
                bench.detector.run_started(|| true);
                bench.detector.run_ended(Some(0.4), true);
            }
            let detected = bench.detector.detect_again();
            assert_eq!(bench.settings(), settings);
            assert_eq!(detected.plan, plan, "{settings}");
            assert_eq!(detected.settings, None, "{settings}");
            assert_eq!(bench.calls(), 0, "{settings} needs no reading");
        }
    }
}

/// A harness that builds no command: the runner here only answers what the page reads.
struct NoHarness;

impl Harness for NoHarness {
    fn command(&self, _: &runner::Plan) -> Result<HarnessCommand, String> {
        Err("no harness".into())
    }
}

fn runner_in(dir: &Path) -> Arc<Runner> {
    Runner::new(runner_config(dir))
}

/// The runner's config in `dir`, with no launcher there.
fn runner_config(dir: &Path) -> runner::Config {
    runner::Config {
        data: dir.to_path_buf(),
        runs: dir.join("runs"),
        settings: dir.join("settings.json"),
        launcher: dir.join("no-launcher"),
        runs_supported: true,
        file_tool_runs: false,
        harness: Arc::new(NoHarness),
    }
}

/// A harness whose command is the program it names.
// Unix only: its tests are, as background runs are refused on native Windows (#936).
#[cfg(unix)]
struct Builds(PathBuf);

#[cfg(unix)]
impl Harness for Builds {
    fn command(&self, _: &runner::Plan) -> Result<HarnessCommand, String> {
        Ok(HarnessCommand {
            program: self.0.clone(),
            ..HarnessCommand::default()
        })
    }
}

/// A First map request in a new folder of `runner`'s.
#[cfg(unix)]
fn first_map(runner: &Runner) -> runner::Request {
    runner::Request {
        kind: runner::Kind::FirstMap,
        project: "/p/app".into(),
        folder: runner.new_folder().unwrap(),
        prompt: studio_understanding::Cleared::check("draft").unwrap(),
        limits: runner::Limits::of(runner::Kind::FirstMap),
        model: None,
        units: None,
        update: false,
        subject: None,
    }
}

/// Waits up to `limit` for `/usage` to have been sent `calls` times.
fn until_calls(bench: &Bench, calls: usize, limit: Duration) {
    let deadline = std::time::Instant::now() + limit;
    while bench.calls() < calls && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
}

// Unix only: background runs are refused on native Windows (#936).
#[cfg(unix)]
#[test]
fn a_run_that_ended_before_its_before_reading_opens_no_pair() {
    let bench = bench(UNSET, &max_at(24), Duration::ZERO);
    let runner = Runner::new(runner::Config {
        runs_supported: true,
        harness: Arc::new(Builds("claude".into())),
        ..runner_config(bench.dir.path())
    });
    bench.detector.watch(&runner);
    // The run is queued while none ran, so the runner tells it went busy, but it has ended by then: its launcher is missing.
    let id = runner.submit(first_map(&runner)).unwrap();
    assert_eq!(
        runner.outcome(&id).map(|o| o.end),
        Some(runner::End::Failed)
    );
    assert!(!runner.busy());
    // The "before" reading's thread finds the runner idle: it opens no pair, so none waits for an end that came already.
    until_calls(&bench, 1, Duration::from_secs(1));
    assert_eq!(bench.calls(), 0, "a pair opened with the runner idle");
}

// Unix only: background runs are refused on native Windows (#936).
#[cfg(unix)]
#[test]
fn a_pair_counts_the_cost_of_a_run_another_module_dismissed_as_it_ended() {
    let bench = bench(UNSET, &max_at(24), Duration::ZERO);
    let _guard = studio_test_support::LauncherGuard::new(bench.dir.path().join("runs"));
    // The run's harness answers with its cost.
    let harness = fake::fake(
        bench.dir.path(),
        "harness",
        &Behaviour {
            stdout: r#"{"type":"result","subtype":"success","is_error":false,"result":"Drafted.","total_cost_usd":0.4}"#.into(),
            ..Behaviour::default()
        },
    );
    let runner = Runner::new(runner::Config {
        runs_supported: true,
        harness: Arc::new(Builds(harness)),
        launcher: env!("CARGO_BIN_EXE_plotkeeper-run").into(),
        ..runner_config(bench.dir.path())
    });
    // First map and the map text review dismiss a run as they are told it ended, before detection is told.
    let dismissing = Arc::downgrade(&runner);
    runner.on_end(move |ended| {
        if let Some(runner) = dismissing.upgrade() {
            runner.cancel(&ended.id).unwrap();
        }
    });
    bench.detector.watch(&runner);
    runner.pick_up();
    // The pair is open with its "before" reading when the run is queued.
    bench.detector.run_started(|| true);
    assert_eq!(bench.calls(), 1);
    runner.submit(first_map(&runner)).unwrap();
    // The run ends, is dismissed, and its cost still counts: the pair's "after" reading is taken.
    until_calls(&bench, 2, Duration::from_secs(30));
    assert_eq!(bench.calls(), 2, "the pair counted no cost");
}

#[test]
fn usage_is_read_only_around_runs_once_a_pair_and_on_detect_again_never_on_page_open() {
    let bench = bench(UNSET, &max_at(24), TEN_MINUTES);
    // plotkeeper starts, and the page opens and reads the runs, their costs and the settings: no `claude` call.
    let runner = runner_in(bench.dir.path());
    bench.detector.watch(&runner);
    runner.runs("/p/app");
    runner.costs().total();
    bench.settings();
    assert_eq!(bench.calls(), 0);

    // A run starts while none ran: the "before" reading, sent as the trial found it gives its figures.
    bench.detector.run_started(|| true);
    assert_eq!(bench.calls(), 1);
    let call = &fake::calls(&bench.claude)[0];
    assert_eq!(
        call.args,
        [
            "-p",
            "/usage",
            "--output-format",
            "stream-json",
            "--verbose"
        ]
    );
    assert_eq!(
        call.env.get("PLOTKEEPER_INTERNAL").map(String::as_str),
        Some("1")
    );
    // More runs start and end while the pair is open; none reads.
    bench.detector.run_started(|| true);
    bench.detector.run_ended(Some(0.2), false);
    assert_eq!(bench.calls(), 1);
    // The last one ends: the "after" reading.
    bench.says(&max_at(25));
    bench.detector.run_ended(Some(0.2), true);
    assert_eq!(bench.calls(), 2);
    // A run within 10 minutes of the pair's start reads nothing.
    bench.detector.run_started(|| true);
    bench.detector.run_ended(Some(0.2), true);
    assert_eq!(bench.calls(), 2);
    // Detect again sends one.
    bench.detector.detect_again();
    assert_eq!(bench.calls(), 3);
    // A status line that saved the numbers just now is read instead of `/usage`.
    std::fs::write(
        bench.dir.path().join("plan-limits.json"),
        r#"{"five_hour":{"used_percentage":26.0,"resets_at":1738425600}}"#,
    )
    .unwrap();
    bench.detector.detect_again();
    assert_eq!(bench.calls(), 3);
    assert_eq!(
        bench.plan(),
        Plan::default(),
        "Pro or Max waits for three runs"
    );
}

#[test]
fn detection_writes_what_it_finds_unconfirmed() {
    use PlanKind::{Api, Max, Pro, Ultra, Unknown};
    // (what `/usage` says at each pair's before and after reading, with the runs' cost between; the plan written)
    // Each pair's "before" and "after" `/usage` output, and the runs' API price between.
    type Pairs = Vec<(String, String, f64)>;
    let pairs = |pairs: &[(u32, u32, f64)]| -> Pairs {
        pairs
            .iter()
            .map(|&(a, b, cost)| (max_at(a), max_at(b), cost))
            .collect()
    };
    // The same, each "before" read from a status line saved just now, in place of `/usage`.
    let status_line = |pairs: &[(u32, u32, f64)]| -> Pairs {
        pairs
            .iter()
            .map(|&(a, b, cost)| {
                let saved =
                    format!(r#"{{"five_hour":{{"used_percentage":{a},"resets_at":1738425600}}}}"#);
                (saved, max_at(b), cost)
            })
            .collect()
    };
    let api = fixture("api-key.jsonl");
    let rows: Vec<(Pairs, PlanKind)> = vec![
        // One reading settles an API key or Ultra.
        (vec![(api.clone(), api, 0.0)], Api),
        (
            vec![(fixture("subscriber-ultra.jsonl"), String::new(), 0.0)],
            Ultra,
        ),
        // Nothing to go on writes nothing.
        (
            vec![(fixture("null-report.jsonl"), String::new(), 0.0)],
            Unknown,
        ),
        // Three runs whose cost moved the 5-hour window about as much as Max's factor says ($0.41 a point): Max.
        (
            pairs(&[(24, 25, 0.45), (25, 26, 0.38), (26, 27, 0.50)]),
            Max,
        ),
        // A window that did not move at all is Max too: Pro's moves five times as far.
        (
            pairs(&[(24, 24, 0.20), (24, 24, 0.15), (24, 25, 0.30)]),
            Max,
        ),
        // About Pro's factor ($0.08 a point): Pro.
        (
            pairs(&[(10, 15, 0.40), (15, 19, 0.35), (19, 25, 0.45)]),
            Pro,
        ),
        // An "after" reading is `/usage`'s, never the status line's snapshot the "before" read, which the runs never moved.
        (
            status_line(&[(10, 15, 0.40), (15, 19, 0.35), (19, 25, 0.45)]),
            Pro,
        ),
        // Two runs are not enough, and a window that reset between, or a pair with no cost, is no sample.
        (pairs(&[(24, 25, 0.45), (25, 26, 0.38)]), Unknown),
        (
            pairs(&[(24, 25, 0.45), (25, 26, 0.38), (90, 2, 0.4), (26, 27, 0.0)]),
            Unknown,
        ),
    ];
    for (pairs, want) in rows {
        let bench = bench(UNSET, "", Duration::ZERO);
        for (before, after, cost) in &pairs {
            if before.starts_with(r#"{"five_hour""#) {
                std::fs::write(bench.dir.path().join("plan-limits.json"), before).unwrap();
            } else {
                bench.says(before);
            }
            bench.detector.run_started(|| true);
            bench.says(after);
            bench.detector.run_ended(Some(*cost), true);
        }
        assert_eq!(
            bench.plan(),
            Plan {
                kind: want,
                confirmed: false
            },
            "{want:?}"
        );
        assert!(bench.settings().contains("// mine"), "{}", bench.settings());
    }
}

#[test]
fn a_settled_reading_is_written_though_the_runs_ended_before_it_answered() {
    for (stream, want) in [
        (fixture("api-key.jsonl"), PlanKind::Api),
        (fixture("subscriber-ultra.jsonl"), PlanKind::Ultra),
    ] {
        let bench = bench(UNSET, "", Duration::ZERO);
        // `/usage` takes a while to answer, as its 3–4 s did in the trial.
        fake::fake(
            bench.dir.path(),
            "claude",
            &Behaviour {
                wait: Duration::from_millis(500),
                ..said(&stream)
            },
        );
        let detector = bench.detector.clone();
        let before = std::thread::spawn(move || detector.run_started(|| true));
        // The run ends while the "before" reading is still out, which closes the pair.
        until_calls(&bench, 1, Duration::from_secs(10));
        bench.detector.run_ended(Some(0.4), true);
        before.join().unwrap();
        assert_eq!(
            bench.plan(),
            Plan {
                kind: want,
                confirmed: false
            },
            "{want:?}"
        );
    }
}
