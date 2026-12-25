//! The background runs' launcher, `plotkeeper-run`, on every platform (#1293): the harness is the Rust fake, which starts a
//! helper and waits, so a run finishes, passes its limit, is cancelled or outlives the runner that started it, and in each
//! case nothing the run started is left running (on Windows the launcher's Job Object, on Unix its process groups).

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use studio_server::runner::{
    Config, End, Harness, HarnessCommand, Kind, Limits, Plan, Request, RunState, Runner,
};
use studio_test_support::{Behaviour, Helper, fake, helper_pid, running};

const PROJECT: &str = "/p/app";
const RESULT: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":"The law is backed.","permission_denials":[]}"#;

/// The fake at `program`, whatever the plan.
struct Fake(PathBuf);

impl Harness for Fake {
    fn command(&self, _: &Plan) -> Result<HarnessCommand, String> {
        Ok(HarnessCommand {
            program: self.0.clone(),
            ..HarnessCommand::default()
        })
    }
}

/// A runner over `dir`, as a start of plotkeeper makes it: the runs there are picked up.
fn open(dir: &Path, harness: &Path) -> (Arc<Runner>, mpsc::Receiver<String>) {
    open_with(dir, harness, true, false)
}

/// [`open`] with the OS sandbox and the gate's file-tool switch as given (native Windows: none and on).
fn open_with(
    dir: &Path,
    harness: &Path,
    runs_supported: bool,
    file_tool_runs: bool,
) -> (Arc<Runner>, mpsc::Receiver<String>) {
    let runner = Runner::new(Config {
        data: dir.join("data"),
        runs: dir.join("runs"),
        settings: dir.join("data/settings.json"),
        launcher: env!("CARGO_BIN_EXE_plotkeeper-run").into(),
        runs_supported,
        file_tool_runs,
        harness: Arc::new(Fake(harness.to_path_buf())),
    });
    let (tell, changes) = mpsc::channel();
    runner.on_change(move |project| drop(tell.send(project.to_string())));
    runner.pick_up();
    (runner, changes)
}

fn state(runner: &Runner, id: &str) -> Option<RunState> {
    runner
        .runs(PROJECT)
        .runs
        .into_iter()
        .find(|run| run.id == id)
        .map(|run| run.state)
}

fn until(runner: &Runner, changes: &mpsc::Receiver<String>, what: impl Fn(&Runner) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !what(runner) {
        let left = deadline.saturating_duration_since(Instant::now());
        changes
            .recv_timeout(left)
            .expect("the runner never reached the state the test waits for");
    }
}

/// Waits for what `wait` names, for up to 30 s.
fn soon(what: &str, wait: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !wait() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn launcher(folder: &Path) -> u32 {
    let launch: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(folder.join("launch.json")).unwrap()).unwrap();
    launch["pid"].as_u64().unwrap().try_into().unwrap()
}

/// A plotkeeper data folder whose project has a check, and a fake harness in it that starts a helper, prints [`RESULT`]
/// and waits `waits` before it exits 0.
fn folder_and_harness(waits: Duration) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("data")).unwrap();
    fs::write(
        dir.path().join("data/settings.json"),
        r#"{ "checks": { "/p/app": ["cargo test"] } }"#,
    )
    .unwrap();
    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let helper = fake(
        &bin,
        "helper",
        &Behaviour {
            wait: Duration::from_secs(60),
            ..Behaviour::default()
        },
    );
    let harness = fake(
        &bin,
        "claude",
        &Behaviour {
            stdout: RESULT.into(),
            wait: waits,
            helper: Some(Helper {
                program: helper,
                holds_output: false,
            }),
            ..Behaviour::default()
        },
    );
    (dir, harness)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ending {
    Finishes,
    PastItsLimit,
    Cancelled,
    OutlivesTheRunner,
}

#[test]
fn a_launched_run_ends_with_nothing_it_started_left_running() {
    use Ending::*;
    // (how it ends, how long the harness waits after printing its result, the run's limit)
    let rows = [
        (Finishes, Duration::ZERO, Duration::from_secs(600)),
        (
            PastItsLimit,
            Duration::from_secs(60),
            Duration::from_secs(10),
        ),
        (Cancelled, Duration::from_secs(60), Duration::from_secs(600)),
        (
            OutlivesTheRunner,
            Duration::from_secs(10),
            Duration::from_secs(600),
        ),
    ];
    // At once: two of them wait ten seconds.
    std::thread::scope(|scope| {
        for (ending, waits, limit) in rows {
            scope.spawn(move || launched(ending, waits, limit));
        }
    });
}

/// One row of `a_launched_run_ends_with_nothing_it_started_left_running`.
fn launched(ending: Ending, waits: Duration, limit: Duration) {
    use Ending::*;
    let (dir, harness) = folder_and_harness(waits);
    let (mut runner, mut changes) = open(dir.path(), &harness);
    let folder = runner.new_folder().unwrap();
    let id = runner
        .submit(Request {
            kind: Kind::BackLaw,
            project: PROJECT.into(),
            folder: folder.clone(),
            prompt: "Back the law".into(),
            limits: Limits { timeout: limit },
            model: None,
            units: None,
            update: false,
            subject: None,
        })
        .unwrap();
    let run = folder.parent().unwrap().to_path_buf();
    soon(
        &format!("{ending:?}: the harness started no helper"),
        || helper_pid(&harness).is_some(),
    );
    let started = helper_pid(&harness).unwrap();
    let launched = launcher(&run);
    match ending {
        Finishes | PastItsLimit => {}
        Cancelled => {
            runner.cancel(&id).unwrap();
            assert!(!run.exists(), "Cancel left the run's folder");
        }
        OutlivesTheRunner => {
            // plotkeeper stops: its runner is gone, and the run goes on.
            drop((runner, changes));
            (runner, changes) = open(dir.path(), &harness);
            assert_eq!(state(&runner, &id), Some(RunState::Running));
        }
    }
    if ending != Cancelled {
        until(&runner, &changes, |r| {
            state(r, &id) == Some(RunState::Ended)
        });
        let outcome = runner.outcome(&id).unwrap();
        let want = match ending {
            PastItsLimit => (End::TimedOut, None),
            _ => (End::Done, Some(0)),
        };
        assert_eq!((outcome.end, outcome.exit), want, "{ending:?}: {outcome:?}");
        if want.0 == End::Done {
            assert_eq!(outcome.result, "The law is backed.");
        }
    }
    soon(&format!("{ending:?}: the helper outlived the run"), || {
        !running(started)
    });
    soon(
        &format!("{ending:?}: the launcher outlived the run"),
        || !running(launched),
    );
}

#[test]
fn a_first_map_run_ends_done_with_no_os_sandbox_and_the_file_tool_switch_on() {
    let (dir, harness) = folder_and_harness(Duration::ZERO);
    let (runner, changes) = open_with(dir.path(), &harness, false, true);
    let folder = runner.new_folder().unwrap();
    let id = runner
        .submit(Request {
            kind: Kind::FirstMap,
            project: PROJECT.into(),
            folder,
            prompt: "Draft the map".into(),
            limits: Limits::of(Kind::FirstMap),
            model: None,
            units: None,
            update: false,
            subject: None,
        })
        .unwrap();
    until(&runner, &changes, |r| {
        state(r, &id) == Some(RunState::Ended)
    });
    let outcome = runner.outcome(&id).unwrap();
    assert_eq!(
        (outcome.end, outcome.exit),
        (End::Done, Some(0)),
        "{outcome:?}"
    );
}
