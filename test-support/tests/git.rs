//! The tests' `git`: what it starts besides the command it was given.

use std::fs;
use studio_test_support::{git, repo};

#[test]
fn a_commit_through_the_tests_git_starts_no_auto_maintenance() {
    let (dir, _) = repo();
    let trace = dir.path().join("trace");
    // SAFETY: nextest runs each test in a process of its own, and no thread has started yet; this file's binary
    // holds this one test, so under `cargo test` no other test thread reads the environment either.
    unsafe { std::env::set_var("GIT_TRACE", &trace) };

    git(
        dir.path(),
        &["commit", "-q", "--allow-empty", "-m", "Second"],
    );

    let trace = fs::read_to_string(&trace).unwrap();
    assert!(
        trace.contains("commit"),
        "the trace caught the commit:\n{trace}"
    );
    assert!(
        !trace.contains("maintenance"),
        "the commit started auto maintenance:\n{trace}"
    );
}
