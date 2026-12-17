use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use studio_server::hook_check;
use studio_test_support::fake::{Behaviour, calls, fake};

// Include directories as well as their files so an empty events folder would count as a write.
fn contents(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut tree = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let bytes = if path.is_dir() {
            tree.extend(contents(&path));
            Vec::new()
        } else {
            fs::read(&path).unwrap()
        };
        tree.insert(path, bytes);
    }
    tree
}

/// Time enough for a fake to start and answer on a slow runner, where a start can take over the real limit's second.
const AMPLE: Duration = Duration::from_secs(30);

#[test]
fn checks_both_copies_without_changing_the_data_folder() {
    let data = tempfile::tempdir().unwrap();
    let bin = data.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let hook = fake(&bin, "plotkeeper-hook", &Behaviour::default());
    let answer = fake(&bin, "plotkeeper-answer", &Behaviour::default());
    let before = contents(data.path());
    // Install says every result; a start says nothing of a copy that starts.
    for (started_too, said) in [
        (
            true,
            format!(
                "plotkeeper: {} started\nplotkeeper: {} started\n",
                hook.display(),
                answer.display()
            ),
        ),
        (false, String::new()),
    ] {
        let mut out = Vec::new();
        assert_eq!(
            hook_check::check_within(AMPLE, &bin, true, started_too, &mut out),
            None
        );
        assert_eq!(String::from_utf8(out).unwrap(), said);
        assert_eq!(contents(data.path()), before);
    }
}

#[test]
fn reports_each_result_and_only_runs_the_check_on_windows() {
    let hanging = Behaviour {
        wait: AMPLE,
        ..Behaviour::default()
    };
    let short = Duration::from_secs(3);
    for (windows, limit, behaviour, expected) in [
        (false, AMPLE, Behaviour::default(), ""),
        (
            true,
            AMPLE,
            Behaviour {
                code: 7,
                ..Behaviour::default()
            },
            "exited",
        ),
        (true, short, hanging, "did not answer within 3 seconds"),
    ] {
        let bin = tempfile::tempdir().unwrap();
        let behaviour = Behaviour {
            record: true,
            ..behaviour
        };
        let paths =
            ["plotkeeper-hook", "plotkeeper-answer"].map(|n| fake(bin.path(), n, &behaviour));
        let mut out = Vec::new();
        let began = Instant::now();
        assert_eq!(
            hook_check::check_within(limit, bin.path(), windows, false, &mut out),
            None
        );
        let text = String::from_utf8(out).unwrap();
        for path in paths {
            let calls = calls(&path);
            if windows {
                // A copy stopped at its limit may not have started far enough to record its call.
                if limit == AMPLE {
                    assert_eq!(calls.len(), 1);
                    assert_eq!(calls[0].args, ["--check"]);
                    assert!(calls[0].stdin.is_empty());
                }
                assert!(
                    text.contains(&format!("{} {expected}", path.display())),
                    "{text}"
                );
            } else {
                assert!(
                    calls.is_empty() && text.is_empty(),
                    "the non-Windows start ran the check"
                );
            }
        }
        assert!(
            began.elapsed() < limit * 2,
            "the copies had separate, successive deadlines"
        );
    }
}

#[test]
fn a_refusal_names_the_copy_and_os_error_in_the_terminal_and_on_the_page() {
    let bin = tempfile::tempdir().unwrap();
    fake(bin.path(), "plotkeeper-hook", &Behaviour::default());
    let answer = bin.path().join(studio_hook::HOOK_BINARIES[1]);
    let assert_refusal = |error| {
        let mut out = Vec::new();
        let blocked = hook_check::check(bin.path(), true, false, &mut out);
        let expected = format!(
            "Windows could not start {}: {}",
            answer.display(),
            std::io::Error::from_raw_os_error(error)
        );
        assert_eq!(blocked.as_deref(), Some(expected.as_str()));
        assert!(String::from_utf8(out).unwrap().contains(&expected));
    };
    assert_refusal(2);
    #[cfg(windows)]
    {
        fs::write(&answer, b"not a program").unwrap();
        // ERROR_EXE_MACHINE_TYPE_MISMATCH, as the x64 and arm64 runners answered for a text file.
        assert_refusal(216);
    }
}
