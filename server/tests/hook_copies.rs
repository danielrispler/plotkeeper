//! The hook binaries' copies in the data folder's `bin/` (#356), on a temporary home.

#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::{env::consts::EXE_SUFFIX, fs, path::Path};
use studio_server::hook_copies::{Refresh, missing, refresh};

/// The file name of the binary `name`: `.exe` added on Windows.
fn exe(name: &str) -> String {
    format!("{name}{EXE_SUFFIX}")
}

/// A folder holding the hook binaries as a build leaves them beside `plotkeeper`, with `tag` in their bytes.
fn beside(root: &Path, tag: &str) -> std::path::PathBuf {
    let dir = root.join(format!("beside-{tag}"));
    fs::create_dir_all(&dir).unwrap();
    for name in ["plotkeeper-hook", "plotkeeper-answer"] {
        let path = dir.join(exe(name));
        fs::write(&path, format!("#!/bin/sh\necho {name} {tag}\n")).unwrap();
        #[cfg(unix)]
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    dir
}

/// Clears `XDG_DATA_HOME` in this test's process, so on Linux `bin_dir` of the temporary home is under it and never a
/// real data folder's `bin/`. `isolated_home` does the same, but this part may not import it (the system map's parts).
fn no_xdg() {
    // SAFETY: `remove_var` is sound only while no other thread reads or writes the environment. That holds because the
    // tests run under nextest, which runs each test in a process of its own, and each calls this before it starts one.
    unsafe { std::env::remove_var("XDG_DATA_HOME") };
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn a_start_with_no_bin_creates_it_with_both_copies() {
    no_xdg();
    let home = tempfile::tempdir().unwrap();
    let from = beside(home.path(), "v1");
    let bin = studio_hook::bin_dir(home.path());

    let done = refresh(&from, &bin).unwrap();

    let Refresh::Replaced(names) = done else {
        panic!("{done:?}")
    };
    assert_eq!(names, [exe("plotkeeper-hook"), exe("plotkeeper-answer")]);
    #[cfg(target_os = "macos")]
    let expected = "Library/Application Support/plotkeeper/bin";
    // With no `XDG_DATA_HOME`, as the tests run.
    #[cfg(target_os = "linux")]
    let expected = ".local/share/plotkeeper/bin";
    #[cfg(windows)]
    let expected = r"AppData\Local\plotkeeper\bin";
    assert_eq!(bin, home.path().join(expected));
    for name in ["plotkeeper-hook", "plotkeeper-answer"] {
        assert_eq!(
            read(&bin.join(exe(name))),
            format!("#!/bin/sh\necho {name} v1\n")
        );
        #[cfg(unix)]
        {
            let mode = fs::metadata(bin.join(name)).unwrap().mode();
            assert_eq!(mode & 0o111, 0o111, "{name} is not executable: {mode:o}");
        }
    }
}

// Unix only: it tells copies apart by inode and mtime; #944 twins rename-aside for Windows.
#[cfg(unix)]
#[test]
fn a_start_with_equal_copies_leaves_them_untouched() {
    no_xdg();
    let home = tempfile::tempdir().unwrap();
    let from = beside(home.path(), "v1");
    let bin = studio_hook::bin_dir(home.path());
    refresh(&from, &bin).unwrap();
    let before: Vec<_> = ["plotkeeper-hook", "plotkeeper-answer"]
        .map(|name| fs::metadata(bin.join(name)).unwrap())
        .map(|m| (m.ino(), m.mtime_nsec(), m.mtime()))
        .into();

    let done = refresh(&from, &bin).unwrap();

    assert_eq!(done, Refresh::Current);
    let after: Vec<_> = ["plotkeeper-hook", "plotkeeper-answer"]
        .map(|name| fs::metadata(bin.join(name)).unwrap())
        .map(|m| (m.ino(), m.mtime_nsec(), m.mtime()))
        .into();
    assert_eq!(before, after);
}

// Unix only: it tells copies apart by inode and mode; #944 twins rename-aside for Windows.
#[cfg(unix)]
#[test]
fn a_start_with_a_differing_copy_replaces_it_by_rename() {
    no_xdg();
    let home = tempfile::tempdir().unwrap();
    let bin = studio_hook::bin_dir(home.path());
    refresh(&beside(home.path(), "v1"), &bin).unwrap();
    let old_hook = fs::metadata(bin.join("plotkeeper-hook")).unwrap().ino();
    let from = beside(home.path(), "v2");
    fs::copy(
        bin.join("plotkeeper-answer"),
        from.join("plotkeeper-answer"),
    )
    .unwrap();

    let done = refresh(&from, &bin).unwrap();

    assert_eq!(done, Refresh::Replaced(vec!["plotkeeper-hook"]));
    assert_eq!(
        read(&bin.join("plotkeeper-hook")),
        "#!/bin/sh\necho plotkeeper-hook v2\n"
    );
    // A new file renamed into place, never the old one rewritten, so a hook starting mid-replace runs one whole binary.
    assert_ne!(
        fs::metadata(bin.join("plotkeeper-hook")).unwrap().ino(),
        old_hook
    );
    let mut left: Vec<_> = fs::read_dir(&bin)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["plotkeeper-answer", "plotkeeper-hook"]);
    let mode = fs::metadata(bin.join("plotkeeper-hook")).unwrap().mode();
    assert_eq!(mode & 0o111, 0o111, "not executable: {mode:o}");
}

#[test]
fn a_start_with_the_binaries_missing_says_so_once_and_keeps_the_copies() {
    no_xdg();
    let home = tempfile::tempdir().unwrap();
    let bin = studio_hook::bin_dir(home.path());
    refresh(&beside(home.path(), "v1"), &bin).unwrap();
    let from = beside(home.path(), "v2");
    fs::remove_file(from.join(exe("plotkeeper-answer"))).unwrap();

    let done = refresh(&from, &bin).unwrap();

    let Refresh::Missing(names) = &done else {
        panic!("{done:?}")
    };
    assert_eq!(names, &[exe("plotkeeper-answer")]);
    for name in ["plotkeeper-hook", "plotkeeper-answer"] {
        assert_eq!(
            read(&bin.join(exe(name))),
            format!("#!/bin/sh\necho {name} v1\n")
        );
    }
    let said = missing(&done, &from).unwrap();
    assert_eq!(said.lines().count(), 1, "{said}");
    assert!(said.contains(&exe("plotkeeper-answer")), "{said}");
    assert!(said.contains(&from.display().to_string()), "{said}");
    assert_eq!(missing(&Refresh::Current, &from), None);
}

#[cfg(windows)]
mod running {
    use super::*;
    use std::{
        io::Read,
        process::{Child, Command, Stdio},
        time::Duration,
    };
    use studio_server::install::{install, uninstall};
    use studio_test_support::{Behaviour, fake};

    struct Running(Child);

    impl Running {
        fn start(dir: &Path, name: &str) -> Self {
            let copy = dir.join(exe(name));
            // A separate image: the fake's usual hard link would also be in use by this test process.
            fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
            fake(
                dir,
                name,
                &Behaviour {
                    stdout: "R".into(),
                    wait: Duration::from_secs(120),
                    ..Default::default()
                },
            );
            let mut child = Self(Command::new(copy).stdout(Stdio::piped()).spawn().unwrap());
            let mut ready = [0];
            child
                .0
                .stdout
                .take()
                .unwrap()
                .read_exact(&mut ready)
                .unwrap();
            assert_eq!(&ready, b"R");
            child
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            self.0.kill().ok();
            self.0.wait().ok();
        }
    }

    #[test]
    fn install_replaces_a_running_hook_at_its_stable_path() {
        let home = tempfile::tempdir().unwrap();
        let from = beside(home.path(), "v2");
        let bin = studio_hook::bin_dir(home.path());
        fs::create_dir_all(&bin).unwrap();
        fs::copy(
            env!("CARGO_BIN_EXE_plotkeeper"),
            from.join("plotkeeper-hook.exe"),
        )
        .unwrap();
        let mut hook = Running::start(&bin, "plotkeeper-hook");
        // Install copies the hooks for an agent it connects; Codex's own command is never run.
        fake(&from, "codex", &Behaviour::default());
        let done = install(
            home.path(),
            &from,
            Some(from.as_os_str()),
            "",
            &[],
            None,
            &mut Vec::new(),
        );
        assert!(done.is_ok(), "{done:?}");
        let version = Command::new(bin.join("plotkeeper-hook.exe"))
            .arg("--version")
            .output()
            .unwrap();
        assert!(version.status.success(), "{version:?}");
        assert_eq!(
            String::from_utf8(version.stdout).unwrap().trim(),
            concat!("plotkeeper ", env!("CARGO_PKG_VERSION"))
        );
        assert!(fs::read_dir(&bin).unwrap().any(|entry| {
            let name = entry.unwrap().file_name();
            name.to_str()
                .and_then(|s| s.strip_prefix("plotkeeper-hook.old-"))
                .and_then(|s| s.strip_suffix(".exe"))
                .is_some_and(|s| s.parse::<u64>().is_ok())
        }));
        assert_eq!(hook.0.try_wait().unwrap(), None);
    }

    #[test]
    fn a_start_removes_stopped_old_hooks_and_keeps_running_ones() {
        let home = tempfile::tempdir().unwrap();
        let from = beside(home.path(), "v2");
        let bin = studio_hook::bin_dir(home.path());
        refresh(&from, &bin).unwrap();
        let live = "plotkeeper-answer.old-7";
        let stopped = bin.join("plotkeeper-hook.old-3.exe");
        let unrelated = bin.join("another.old-3.exe");
        let hook = Running::start(&bin, live);
        fs::write(&stopped, b"old hook").unwrap();
        fs::write(&unrelated, b"keep").unwrap();

        let done = refresh(&from, &bin);
        assert!(matches!(done, Ok(Refresh::Current)), "{done:?}");
        assert!(!stopped.exists(), "stopped copy remains");
        assert!(bin.join(exe(live)).is_file());
        assert!(unrelated.is_file());

        drop(hook);
        refresh(&from, &bin).unwrap();
        assert!(
            !bin.join(exe(live)).exists(),
            "the next start must remove the exited hook"
        );
    }

    #[test]
    fn uninstall_finishes_and_names_each_running_hook_left_to_delete() {
        let home = tempfile::tempdir().unwrap();
        let from = beside(home.path(), "v1");
        let bin = studio_hook::bin_dir(home.path());
        fake(&from, "codex", &Behaviour::default());
        let path = Some(from.as_os_str());
        install(home.path(), &from, path, "", &[], None, &mut Vec::new()).unwrap();
        let _answer = Running::start(&bin, "plotkeeper-answer");
        let _old = Running::start(&bin, "plotkeeper-hook.old-42");
        fs::write(bin.join("plotkeeper-answer.old-7.exe"), b"stopped").unwrap();
        let mut out = Vec::new();
        let done = uninstall(home.path(), path, &mut out);
        let text = String::from_utf8(out).unwrap();
        assert!(done.is_ok(), "{done:?}\n{text}");
        let left: Vec<_> = fs::read_dir(&bin)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(left.len(), 2, "{left:?}");
        assert!(left.contains(&bin.join("plotkeeper-hook.old-42.exe")));
        assert!(left.iter().any(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("plotkeeper-answer.old-")
        }));
        for path in left {
            assert!(
                text.lines().any(|line| line.contains("delete")
                    && line.contains("session ends")
                    && line.contains(&path.display().to_string())),
                "{text}"
            );
        }
        assert!(!studio_hook::data_dir(home.path()).join("install").exists());
        assert!(!text.contains("recorded history"), "{text}");
    }
}
