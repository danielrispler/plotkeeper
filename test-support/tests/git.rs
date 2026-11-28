//! The tests' `git`: what it starts besides the command it was given.

use std::fs;
use studio_test_support::{git, origin, repo};

/// A commit through the tests' `git` (#823), and a push into `origin()`'s bare repo, whose receive-pack never sees the
/// pusher's `-c` flags (#831).
#[test]
fn the_tests_git_starts_no_auto_maintenance() {
    let commit = || {
        let (dir, _) = repo();
        git(
            dir.path(),
            &["commit", "-q", "--allow-empty", "-m", "Second"],
        );
    };
    let push = || {
        let origin = origin();
        git(
            &origin.main,
            &["commit", "-q", "--allow-empty", "-m", "Second"],
        );
        git(&origin.main, &["push", "-q", "origin", "trunk"]);
    };
    let cases: [(&str, &str, &dyn Fn()); 2] = [
        ("a commit", "commit", &commit),
        ("a push into origin", "receive-pack", &push),
    ];
    let traces = tempfile::tempdir().unwrap();
    for (case, started, run) in cases {
        let trace = traces.path().join(started);
        // SAFETY: nextest runs each test in a process of its own, and no thread has started yet; this file's binary
        // holds this one test, so under `cargo test` no other test thread reads the environment either.
        unsafe { std::env::set_var("GIT_TRACE", &trace) };

        run();

        let trace = fs::read_to_string(&trace).unwrap();
        assert!(
            trace.contains(started),
            "{case}: the trace caught {started}:\n{trace}"
        );
        // `maintenance run`, not `maintenance`: `origin()` sets `maintenance.auto` with a traced `git config`.
        assert!(
            !trace.contains("maintenance run"),
            "{case} started auto maintenance:\n{trace}"
        );
    }
}
