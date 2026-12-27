// Studio records trees from several threads at once (the follow loop, the file and ask commands,
// the card jobs): each call needs a scratch index of its own.
use std::{
    fs,
    path::{Path, PathBuf},
    thread,
};
use studio_hook::{record_tree, record_tree_within};
use studio_test_support::{Behaviour, fake::fake_writing, git};

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn concurrent_recordings_of_one_worktree_all_give_its_tree() {
    let dir = std::env::temp_dir().join(format!("studio-record-tree-{}", std::process::id()));
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&dir).ok();
    fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    for i in 0..300 {
        fs::write(dir.join(format!("f{i}.txt")), format!("file {i}\n")).unwrap();
    }
    let trees: Vec<_> = (0..8)
        .map(|_| {
            let dir = dir.clone();
            thread::spawn(move || (0..4).map(|_| record_tree(&dir)).collect::<Vec<_>>())
        })
        .collect::<Vec<_>>()
        .into_iter()
        .flat_map(|t| t.join().unwrap())
        .collect();
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&dir).ok();
    let first = trees[0].clone().expect("a tree");
    assert!(
        trees.iter().all(|t| t.as_ref() == Some(&first)),
        "{trees:?}"
    );
}

/// A fresh repository in the temp dir, named for `name`.
fn repo(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("studio-record-tree-{name}-{}", std::process::id()));
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&dir).ok();
    fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    dir
}

/// The paths in `tree` of the repository `dir`.
fn paths(dir: &Path, tree: &str) -> Vec<String> {
    git(dir, &["ls-tree", "-r", "--name-only", tree])
        .lines()
        .map(Into::into)
        .collect()
}

// #141: a parallel run's worker target dirs sit at the main checkout's root, and the hook hashed
// them at every turn.
#[test]
fn a_workers_target_dir_is_never_in_a_tree() {
    let dir = repo("target");
    fs::write(dir.join(".gitignore"), include_str!("../../.gitignore")).unwrap();
    fs::write(dir.join("kept.txt"), "kept\n").unwrap();
    fs::create_dir_all(dir.join("target-123/debug")).unwrap();
    fs::write(dir.join("target-123/debug/studio"), "built\n").unwrap();

    let (_, tree) = record_tree(&dir).expect("a tree");

    let paths = paths(&dir, &tree);
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&dir).ok();
    assert!(paths.contains(&"kept.txt".to_owned()), "{paths:?}");
    assert!(paths.iter().all(|p| !p.starts_with("target-")), "{paths:?}");
}

#[test]
fn a_tree_with_more_untracked_files_than_its_cap_is_not_recorded() {
    let dir = repo("files");
    for i in 0..20 {
        fs::write(dir.join(format!("f{i}.txt")), format!("file {i}\n")).unwrap();
    }

    let capped = record_tree_within(&dir, 10, u64::MAX);
    let within = record_tree_within(&dir, 20, u64::MAX);

    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&dir).ok();
    assert_eq!(capped, None);
    assert!(within.is_some());
}

#[test]
fn a_tree_with_more_untracked_bytes_than_its_cap_is_not_recorded() {
    let dir = repo("bytes");
    fs::write(dir.join("big.bin"), vec![b'x'; 4096]).unwrap();

    let capped = record_tree_within(&dir, usize::MAX, 4095);
    let within = record_tree_within(&dir, usize::MAX, 4096);

    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&dir).ok();
    assert_eq!(capped, None);
    assert!(within.is_some());
}

// A same-size edit within the stat cache's timestamp of the last `add` must reach the tree, as git's
// racy-clean check gives the real index: the scratch copy keeps the index's mtime (the failing
// `harness_trees` case on Linux CI, PR #926). macOS's `fs::copy` keeps it anyway, so this fails
// without the fix only on Linux.
#[test]
fn a_same_size_edit_with_the_indexed_mtime_is_in_the_tree() {
    let dir = repo("racy");
    // The rewrite changes the file's ctime; Linux CI's git compares it only to the second, which
    // ignoring it here stands for.
    git(&dir, &["config", "core.trustctime", "false"]);
    let file = dir.join("calc.py");
    fs::write(&file, "return a - b\n").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-qm", "init"]);
    let indexed = fs::metadata(&file).unwrap().modified().unwrap();
    fs::write(&file, "return a + b\n").unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(indexed)
        .unwrap();
    // The index is no older than the entry, as when the edit lands in the second of the commit.
    let index = fs::File::options()
        .write(true)
        .open(dir.join(".git/index"))
        .unwrap();
    index.set_modified(indexed).unwrap();

    let (_, tree) = record_tree(&dir).expect("a tree");

    let committed = git(&dir, &["rev-parse", "HEAD^{tree}"]);
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&dir).ok();
    assert_ne!(tree, committed);
}

/// Whether `text` is an object of the repository `dir`.
fn is_object(dir: &Path, text: &str) -> bool {
    let probe = dir.join(".git/probe");
    fs::write(&probe, text).unwrap();
    let id = git(
        dir,
        &["hash-object", "--no-filters", probe.to_str().unwrap()],
    );
    let found = std::process::Command::new("git")
        .args(["cat-file", "-e", &id])
        .current_dir(dir)
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    found.success()
}

// `git` reads the files after the hook listed the secret-named ones, so one made in between must stay out by its name.
#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_secret_named_file_made_after_the_listing_leaves_no_object() {
    let dir = repo("late");
    fs::write(dir.join(".env.example"), "K=\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "base"]);
    // Comparing the changed example runs this filter, which makes the file: past the listing, before `add`.
    let programs = repo("late-programs");
    let shown = Behaviour {
        stdout: "K=now\n".into(),
        ..Behaviour::default()
    };
    let filter = fake_writing(&programs, "filter", &shown, ".env.late", "K=late\n");
    git(
        &dir,
        &["config", "filter.late.clean", filter.to_str().unwrap()],
    );
    fs::write(
        dir.join(".git/info/attributes"),
        ".env.example filter=late\n",
    )
    .unwrap();
    fs::write(dir.join(".env.example"), "K=now\n").unwrap();

    let (_, tree) = record_tree(&dir).expect("a tree");

    assert!(dir.join(".env.late").exists());
    assert!(!is_object(&dir, "K=late\n"));
    let example = git(&dir, &["cat-file", "-p", &format!("{tree}:.env.example")]);
    assert_eq!(example.trim_end(), "K=now");
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&programs).ok();
    fs::remove_dir_all(&dir).ok();
}

/// What a row of the table below does with its file, in this order.
#[derive(Clone, Copy, Default)]
struct Steps {
    committed: Option<&'static str>,
    staged: Option<&'static str>,
    now: Option<&'static str>,
    /// Whether `git add -N` then names it in the index, with no text.
    intended: bool,
}

const UNTRACKED: Steps = Steps {
    committed: None,
    staged: None,
    now: Some("K=now\n"),
    intended: false,
};
const STAGED: Steps = Steps {
    staged: Some("K=staged\n"),
    ..UNTRACKED
};
const CHANGED: Steps = Steps {
    committed: Some("K=committed\n"),
    ..UNTRACKED
};

// A saved diff outlives the file it was read from, so it never holds a secret-named file that is not committed as it is.
#[test]
#[allow(clippy::too_many_lines, reason = "a table of cases, one per row")]
fn a_tree_holds_no_text_of_a_secret_named_file_that_git_does_not_have() {
    #[derive(Debug, PartialEq)]
    enum Holds {
        Text(&'static str),
        StandIn,
        Nothing,
    }
    use Holds::{Nothing, StandIn, Text};
    let kept = Text("K=now\n");
    let rows = [
        (".env.local", UNTRACKED, StandIn),
        (".ENV", UNTRACKED, StandIn),
        ("a [b]/{c} d/.env.production", UNTRACKED, StandIn),
        ("deploy/id_ed25519", UNTRACKED, StandIn),
        ("server.pem", UNTRACKED, StandIn),
        ("credentials", UNTRACKED, StandIn),
        ("config/credentials.json", UNTRACKED, StandIn),
        ("secrets.yml", UNTRACKED, StandIn),
        ("service-account-prod.json", UNTRACKED, StandIn),
        ("prod.tfvars", UNTRACKED, StandIn),
        (".npmrc", UNTRACKED, StandIn),
        ("tests/fixtures/server.pem", UNTRACKED, StandIn),
        (".env", STAGED, StandIn),
        (".env", CHANGED, StandIn),
        (
            ".env",
            Steps {
                staged: Some("K=staged\n"),
                ..CHANGED
            },
            StandIn,
        ),
        (
            ".npmrc",
            Steps {
                intended: true,
                ..UNTRACKED
            },
            StandIn,
        ),
        // Git has it already.
        (
            ".env",
            Steps {
                now: Some("K=committed\n"),
                ..CHANGED
            },
            Text("K=committed\n"),
        ),
        (
            ".env",
            Steps {
                staged: Some("K=staged\n"),
                now: Some("K=committed\n"),
                ..CHANGED
            },
            Text("K=committed\n"),
        ),
        (
            ".env",
            Steps {
                now: None,
                ..CHANGED
            },
            Nothing,
        ),
        (
            ".env",
            Steps {
                now: None,
                ..STAGED
            },
            Nothing,
        ),
        // Installs and tests need these once Git tracks them.
        (".npmrc", CHANGED, Text("K=now\n")),
        ("tests/fixtures/server.pem", CHANGED, Text("K=now\n")),
        // Not secret-named.
        (".env.example", UNTRACKED, Text("K=now\n")),
        (".env.example", CHANGED, Text("K=now\n")),
        ("src/environment.ts", UNTRACKED, Text("K=now\n")),
        ("src/monkey.key.ts", UNTRACKED, Text("K=now\n")),
        (".env/bin/activate", UNTRACKED, kept),
    ];
    for (i, (path, steps, want)) in rows.into_iter().enumerate() {
        let dir = repo(&format!("secret-{i}"));
        fs::write(dir.join("a.txt"), "a\n").unwrap();
        let file = dir.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        if let Some(text) = steps.committed {
            fs::write(&file, text).unwrap();
        }
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-qm", "base"]);
        if let Some(text) = steps.staged {
            fs::write(&file, text).unwrap();
            git(&dir, &["add", "-A"]);
        }
        match steps.now {
            Some(text) => fs::write(&file, text).unwrap(),
            None => fs::remove_file(&file).unwrap(),
        }
        if steps.intended {
            git(&dir, &["add", "-N", path]);
        }
        let status = git(&dir, &["status", "--porcelain"]);

        let (_, tree) = record_tree(&dir).expect("a tree");

        let held = paths(&dir, &tree);
        assert!(held.contains(&"a.txt".to_owned()), "{path}: {held:?}");
        let listed = git(&dir, &["ls-tree", "-r", "-z", "--name-only", &tree]);
        let found = if listed.split('\0').any(|p| p == path) {
            let text = git(&dir, &["cat-file", "-p", &format!("{tree}:{path}")]);
            match want {
                Text(want) if text.trim_end() == want.trim_end() => Text(want),
                _ if text.starts_with(studio_hook::secrets::STAND_IN) => StandIn,
                _ => panic!("row {i}, {path}: {text:?}"),
            }
        } else {
            Nothing
        };
        assert_eq!(found, want, "row {i}, {path}");
        if want == StandIn {
            assert!(!is_object(&dir, "K=now\n"), "row {i}, {path}");
        }
        assert_eq!(
            git(&dir, &["status", "--porcelain"]),
            status,
            "row {i}, {path}"
        );
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&dir).ok();
    }
}
