//! #701: with `SHELL` unset, programs are found through `/bin/sh`, not `/bin/zsh`, which a Linux machine may lack.

use std::os::unix::fs::PermissionsExt;
use studio_workbench::gh_path;

#[test]
fn with_shell_unset_gh_is_found_through_bin_sh() {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let gh = bin.join("gh");
    std::fs::write(&gh, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Only a login `sh` reads `~/.profile`; a login zsh reads `~/.zprofile` and never sees this folder.
    std::fs::write(
        home.path().join(".profile"),
        format!("PATH=\"{}:$PATH\"\n", bin.display()),
    )
    .unwrap();
    // SAFETY: nextest runs each test in its own process, so no other thread reads the environment.
    unsafe {
        std::env::remove_var("SHELL");
        std::env::set_var("HOME", home.path());
        std::env::set_var("USERPROFILE", home.path());
    }
    assert_eq!(gh_path(), gh.to_str().unwrap());
}

/// #915: a login shell that never answers gives bare `gh` within the deadline, as when no `gh` is found.
#[test]
fn a_shell_that_does_not_answer_gives_bare_gh_within_the_deadline() {
    use std::time::{Duration, Instant};
    use studio_test_support::fake::{Behaviour, fake};
    let dir = tempfile::tempdir().unwrap();
    // It prints a `gh` path, then hangs: a shell cut off at its deadline has said nothing to use.
    let shell = fake(
        dir.path(),
        "sh",
        &Behaviour {
            stdout: "/somewhere/gh\n".into(),
            wait: Duration::from_secs(5),
            ..Behaviour::default()
        },
    );
    let started = Instant::now();
    let found = studio_workbench::gh_found_by(shell.as_os_str(), Duration::from_millis(300));
    assert_eq!(found, "gh");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
}
