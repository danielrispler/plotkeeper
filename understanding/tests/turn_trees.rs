//! Seam 2 (danielrispler/plotkeeper#102, Testing Decisions) for a turn's files
//! (danielrispler/plotkeeper#111): real temporary git repositories, with the hook's own trees.

use serde_json::json;
use std::{collections::BTreeSet, fs, path::Path, process::Command, sync::Mutex};
use studio_core::{Numstat, Planning, RootDiff, Studio, compute_turn_files, paths};
use studio_test_support::git;
use studio_understanding::{
    MAX_TURN_FILES, TurnRef, TurnRefs, add_hunks, anchor_turn, diff_turn, found_files, hunk,
    numstat, turn_diffs, turn_facts, turn_hunk, turn_refs,
};

const SESSION: &str = "5b1c7e30-9d2a-4f8b-8c63-1e0a7d4b9f52";
const AT: u64 = 1_800_000_000_000;

/// A repository with `a.rs`, `b.rs` and `old.rs` committed; its root and the tree of its files now.
fn repo() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    for (name, text) in [
        ("a.rs", "fn a() {}\n"),
        ("b.rs", "fn b() {}\n"),
        ("old.rs", "fn old() {\n    1\n}\n"),
    ] {
        fs::write(dir.path().join(name), text).unwrap();
    }
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "base"]);
    let root = fs::canonicalize(dir.path()).unwrap().display().to_string();
    (dir, root)
}

/// Hook trees are written through a scratch index named by the process, which the tests share.
static HOOK: Mutex<()> = Mutex::new(());

/// The tree of `root`'s files as the hook records it.
fn tree(root: &str) -> String {
    let _one = HOOK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    studio_hook::record_tree(Path::new(root)).unwrap().1
}

fn line(name: &str, ms: u64, extra: serde_json::Value) -> String {
    let mut event = json!({
        "session_id": SESSION, "hook_event_name": name, "cwd": "/", "prompt_id": "p1",
        "studio_received_ms": AT + ms,
    });
    event
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    event.to_string()
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_turns_files_equal_numstat_between_its_trees_for_what_its_agent_edited() {
    let (_dir, root) = repo();
    let start = tree(&root);
    // The agent edits a.rs and renames old.rs; Daniel edits b.rs; a binary file arrives too.
    fs::write(format!("{root}/a.rs"), "fn a() {}\nfn a2() {}\n").unwrap();
    fs::rename(format!("{root}/old.rs"), format!("{root}/new.rs")).unwrap();
    fs::write(format!("{root}/b.rs"), "fn b() {}\nfn b2() {}\n").unwrap();
    fs::write(format!("{root}/logo.png"), [0u8, 159, 146, 150, 0, 1]).unwrap();
    let end = tree(&root);

    let stats = numstat(Path::new(&root), &start, &end).unwrap();
    let find = |path: &str| stats.iter().find(|s| s.path == path).unwrap();
    assert_eq!(find("a.rs").added, Some(1));
    assert_eq!(find("new.rs").from.as_deref(), Some("old.rs"));
    assert_eq!(find("logo.png").added, None);

    let mut studio = Studio::replayed([
        line(
            "UserPromptSubmit",
            0,
            json!({ "prompt": "go", "studio_turn_start": { &root: &start } }),
        ),
        line(
            "PostToolUse",
            1_000,
            json!({
                "tool_name": "Edit", "tool_input": { "file_path": format!("{root}/a.rs") },
                "tool_use_id": "e1", "tool_response": {},
            }),
        ),
        line(
            "PostToolUse",
            2_000,
            json!({
                "tool_name": "Write", "tool_input": { "file_path": format!("{root}/new.rs") },
                "tool_use_id": "e2", "tool_response": {},
            }),
        ),
        line(
            "PostToolUse",
            3_000,
            json!({
                "tool_name": "Write", "tool_input": { "file_path": format!("{root}/logo.png") },
                "tool_use_id": "e3", "tool_response": {},
            }),
        ),
        line("Stop", 9_000, json!({ "studio_turn_end": { &root: &end } })),
    ]);
    let asks = studio.turn_diffs(AT + 20_000, 10);
    studio.set_turn_files(&asks[0], turn_diffs(&asks[0], &mut drop));
    let files = studio.session(SESSION).unwrap().turns[0]
        .files
        .clone()
        .unwrap();
    let paths: Vec<&str> = files.files.iter().map(|f| f.path.as_str()).collect();
    // b.rs is Daniel's hand edit, which counts as the turn's.
    assert_eq!(paths.len(), 4);
    assert!(paths.contains(&"a.rs") && paths.contains(&"new.rs") && paths.contains(&"logo.png"));
    let daniels = files.files.iter().find(|f| f.path == "b.rs").unwrap();
    assert_eq!(daniels.agent, None, "no call names b.rs");
    let own = files.files.iter().find(|f| f.path == "a.rs").unwrap();
    assert_eq!(own.agent.as_deref(), Some("claude"));
    let renamed = files.files.iter().find(|f| f.path == "new.rs").unwrap();
    assert_eq!(renamed.from.as_deref(), Some("old.rs"));
    let binary = files.files.iter().find(|f| f.path == "logo.png").unwrap();
    assert_eq!((binary.added, binary.removed), (None, None));
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn only_an_ended_turn_that_is_saved_keeps_its_hunks_after_git_gc() {
    // The reason for the refs: the hook's trees alone are loose objects, pruned at once.
    for (case, ends, saves, kept) in [
        ("saved", true, true, true),
        ("not to be saved", true, false, false),
        ("still running", false, true, false),
    ] {
        let (_dir, root) = repo();
        let start = tree(&root);
        fs::write(format!("{root}/a.rs"), "fn a() {}\nfn a2() {}\n").unwrap();
        let end = tree(&root);
        let mut studio = Studio::replayed([
            line(
                "UserPromptSubmit",
                0,
                json!({ "prompt": "go", "studio_turn_start": { &root: &start } }),
            ),
            line("Stop", 9_000, json!({ "studio_turn_end": { &root: &end } })),
        ]);
        let id = studio.session(SESSION).unwrap().turns[0].id.clone();
        let mut ask = studio.turn_diffs(AT + 20_000, 10).remove(0);
        ask.ended = ends;
        let refs = || git(Path::new(&root), &["for-each-ref", "refs/plotkeeper/"]);

        // Reading a turn, for its files or its summary, saves nothing.
        assert!(turn_diffs(&ask, &mut drop).is_some(), "{case}");
        let facts = turn_facts(&Mutex::new(studio), &id.unwrap(), &mut drop);
        assert!(facts.files[0].hunk.contains("+fn a2() {}"), "{case}");
        assert_eq!(refs(), "", "{case}");

        anchor_turn(&Mutex::new(Studio::default()), &ask, |at| {
            assert_eq!(at, Path::new(&root), "{case}");
            saves
        });
        assert_eq!(refs().lines().count(), if kept { 2 } else { 0 }, "{case}");
        git(Path::new(&root), &["gc", "--prune=now", "-q"]);
        let hunk = hunk(Path::new(&root), &start, &end, "a.rs", None);
        assert_eq!(hunk.is_some(), kept, "{case}");
    }
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_file_hunk_equals_git_diff_between_the_trees_and_is_capped() {
    let (_dir, root) = repo();
    let start = tree(&root);
    let long: String = (0..60).map(|i| format!("line {i}\n")).collect();
    fs::write(format!("{root}/a.rs"), format!("fn a() {{}}\n{long}")).unwrap();
    fs::write(format!("{root}/b.rs"), "fn b() {}\nfn b2() {}\n").unwrap();
    let end = tree(&root);
    let root_path = Path::new(&root);

    let small = turn_hunk(root_path, &start, Some(&end), "b.rs", None, false).unwrap();
    let diff = git(
        root_path,
        &["diff", "--no-color", &start, &end, "--", "b.rs"],
    );
    assert_eq!(small.text.trim_end(), diff);
    assert_eq!(
        (small.left_out, small.binary, small.first_line),
        (0, false, 2)
    );

    let big = turn_hunk(root_path, &start, Some(&end), "a.rs", None, false).unwrap();
    let all = git(
        root_path,
        &["diff", "--no-color", &start, &end, "--", "a.rs"],
    );
    let lines: Vec<&str> = all.lines().collect();
    assert_eq!(big.text.lines().count(), 40);
    assert_eq!(big.text.lines().collect::<Vec<_>>(), lines[..40]);
    assert_eq!(big.left_out, lines.len() - 40);
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_renamed_file_hunk_reads_through_its_old_path_and_a_binary_file_has_no_lines() {
    let (_dir, root) = repo();
    fs::write(format!("{root}/img.bin"), [0u8, 1, 2, 0]).unwrap();
    let start = tree(&root);
    git(Path::new(&root), &["mv", "old.rs", "new.rs"]);
    fs::write(format!("{root}/new.rs"), "fn old() {\n    2\n}\n").unwrap();
    fs::write(format!("{root}/img.bin"), [0u8, 9, 9, 0]).unwrap();
    let end = tree(&root);
    let root_path = Path::new(&root);

    let renamed = turn_hunk(
        root_path,
        &start,
        Some(&end),
        "new.rs",
        Some("old.rs"),
        false,
    )
    .unwrap();
    assert!(
        renamed.text.contains("rename from old.rs"),
        "{}",
        renamed.text
    );
    assert!(renamed.text.contains("+    2"));
    let binary = turn_hunk(root_path, &start, Some(&end), "img.bin", None, false).unwrap();
    assert!(binary.binary && binary.text.is_empty());
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_running_turns_hunk_ends_at_the_worktree_now() {
    let (_dir, root) = repo();
    let start = tree(&root);
    fs::write(format!("{root}/a.rs"), "fn a() {}\nfn live() {}\n").unwrap();
    let _one = HOOK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let hunk = turn_hunk(Path::new(&root), &start, None, "a.rs", None, false).unwrap();
    assert!(hunk.text.contains("+fn live() {}"));
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn the_whole_hunk_is_git_diff_between_the_trees_with_nothing_left_out() {
    let (_dir, root) = repo();
    let start = tree(&root);
    let long: String = (0..60).map(|i| format!("line {i}\n")).collect();
    fs::write(format!("{root}/a.rs"), format!("fn a() {{}}\n{long}")).unwrap();
    let end = tree(&root);
    let root_path = Path::new(&root);

    let whole = turn_hunk(root_path, &start, Some(&end), "a.rs", None, true).unwrap();
    let diff = git(
        root_path,
        &["diff", "--no-color", &start, &end, "--", "a.rs"],
    );
    assert_eq!(whole.text.trim_end(), diff);
    assert_eq!(whole.left_out, 0);
}

/// The tree of `root`'s files as versions before the stand-ins recorded it: every text in it.
fn old_tree(root: &str) -> String {
    let root = Path::new(root);
    git(root, &["add", "-A"]);
    let tree = git(root, &["write-tree"]);
    git(root, &["reset", "-q"]);
    tree
}

// A saved diff goes to the page and to the writer, so a secret-named file shows that it changed and nothing more.
#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
#[allow(clippy::too_many_lines, reason = "a table of cases, one per row")]
fn a_secret_named_file_is_a_row_with_no_counts_and_no_lines() {
    type Change = fn(&Path);
    fn save(root: &Path, path: &str, text: &str) {
        fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        fs::write(root.join(path), text).unwrap();
    }
    fn commit(root: &Path) {
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "more", "--allow-empty"]);
    }
    fn stores_lf(root: &Path) {
        git(root, &["config", "core.autocrlf", "true"]);
        git(root, &["config", "core.safecrlf", "false"]);
    }
    /// What happened, before and in the turn; each row, with whether its counts and lines show.
    type Row = (
        &'static str,
        Change,
        Change,
        &'static [(&'static str, bool)],
    );
    let rows: [Row; 27] = [
        (
            "changed",
            |r| save(r, ".env.local", "K=before\n"),
            |r| save(r, ".env.local", "K=after\n"),
            &[(".env.local", false)],
        ),
        (
            "committed",
            |r| save(r, "app/.env", "K=before\n"),
            |r| {
                save(r, "app/.env", "K=after\n");
                commit(r);
            },
            &[("app/.env", false)],
        ),
        (
            "an ordinary file renamed to a secret name",
            |r| {
                save(r, "config.txt", "K=before\nL=2\nM=3\n");
                commit(r);
            },
            |r| fs::rename(r.join("config.txt"), r.join(".env")).unwrap(),
            &[(".env", false), ("config.txt", false)],
        ),
        (
            "an ordinary file moved over a secret-named one",
            |r| {
                save(r, "config.txt", "K=hidden\nL=2\nM=3\n");
                save(r, ".env", "K=hidden too\n");
            },
            |r| fs::rename(r.join("config.txt"), r.join(".env")).unwrap(),
            &[(".env", false), ("config.txt", false)],
        ),
        (
            "a secret-named file renamed to an ordinary name",
            |r| save(r, ".env", "K=hidden\nL=2\nM=3\n"),
            |r| fs::rename(r.join(".env"), r.join("config.txt")).unwrap(),
            &[(".env", false), ("config.txt", false)],
        ),
        (
            "a committed secret-named file renamed to an ordinary name",
            |r| {
                save(r, ".env", "K=hidden\nL=2\nM=3\n");
                commit(r);
            },
            |r| fs::rename(r.join(".env"), r.join("config.txt")).unwrap(),
            &[(".env", false), ("config.txt", false)],
        ),
        (
            "a folder with a secret-named file replaced by a file",
            |r| {
                save(r, "config/.env", "K=hidden\n");
                save(r, "config/app.txt", "K=app\n");
                commit(r);
            },
            |r| {
                fs::remove_dir_all(r.join("config")).unwrap();
                save(r, "config", "K=now a file\n");
            },
            &[
                ("config", false),
                ("config/.env", false),
                ("config/app.txt", true),
            ],
        ),
        (
            "a file replaced by a folder that a secret-named file is moved into",
            |r| {
                save(r, "config", "K=a file\n");
                save(r, ".env", "K=hidden\n");
            },
            |r| {
                fs::remove_file(r.join("config")).unwrap();
                fs::create_dir(r.join("config")).unwrap();
                fs::rename(r.join(".env"), r.join("config/app.txt")).unwrap();
            },
            &[(".env", false), ("config", true), ("config/app.txt", false)],
        ),
        (
            "a secret-named file renamed to an ordinary name and written again",
            |r| save(r, ".env", "K=hidden\nL=2\nM=3\n"),
            |r| {
                fs::rename(r.join(".env"), r.join("config.txt")).unwrap();
                save(r, ".env", "K=hidden too\n");
            },
            &[(".env", false), ("config.txt", false)],
        ),
        (
            "a secret-named file moved over an ordinary one",
            |r| {
                save(r, ".env", "K=hidden\nL=2\nM=3\n");
                save(r, "config.txt", "K=app\n");
            },
            |r| fs::rename(r.join(".env"), r.join("config.txt")).unwrap(),
            &[(".env", false), ("config.txt", false)],
        ),
        (
            "an ordinary file moved over a secret-named one and written again",
            |r| {
                save(r, "config.txt", "K=hidden\nL=2\nM=3\n");
                save(r, ".env", "K=hidden too\n");
            },
            |r| {
                fs::rename(r.join("config.txt"), r.join(".env")).unwrap();
                save(r, "config.txt", "K=app\n");
            },
            &[(".env", false), ("config.txt", false)],
        ),
        (
            "a secret-named file with CRLF moved over an ordinary one, where Git stores LF",
            |r| {
                stores_lf(r);
                save(r, ".env", "K=hidden\r\nL=2\r\nM=3\r\n");
                save(r, "config.txt", "K=app\r\n");
            },
            |r| fs::rename(r.join(".env"), r.join("config.txt")).unwrap(),
            &[(".env", false), ("config.txt", false)],
        ),
        (
            "an ordinary file with CRLF moved over a secret-named one and written again, where Git stores LF",
            |r| {
                stores_lf(r);
                save(r, "config.txt", "K=hidden\r\nL=2\r\nM=3\r\n");
                save(r, ".env", "K=hidden too\r\n");
            },
            |r| {
                fs::rename(r.join("config.txt"), r.join(".env")).unwrap();
                save(r, "config.txt", "K=app\r\n");
            },
            &[(".env", false), ("config.txt", false)],
        ),
        (
            "a secret-named file committed with CRLF moved over an ordinary one, where Git now stores LF",
            |r| {
                save(r, ".env", "K=hidden\r\nL=2\r\nM=3\r\n");
                commit(r);
                stores_lf(r);
                save(r, "config.txt", "K=app\r\n");
            },
            |r| fs::rename(r.join(".env"), r.join("config.txt")).unwrap(),
            &[(".env", false), ("config.txt", false)],
        ),
        (
            "an ordinary file committed with CRLF moved over a secret-named one and written again, where Git now stores LF",
            |r| {
                save(r, "config.txt", "K=hidden\r\nL=2\r\nM=3\r\n");
                commit(r);
                stores_lf(r);
                save(r, ".env", "K=hidden too\r\n");
            },
            |r| {
                fs::rename(r.join("config.txt"), r.join(".env")).unwrap();
                save(r, "config.txt", "K=app\r\n");
            },
            &[(".env", false), ("config.txt", false)],
        ),
        (
            "an ordinary file with CRLF changed beside a secret-named one of about its size, where Git stores LF",
            |r| {
                stores_lf(r);
                save(r, ".env.local", "K=hidden\r\nL=2\r\n");
                save(r, "app.txt", "K=before\r\n");
            },
            |r| {
                save(r, ".env.local", "K=hidden\r\nL=3\r\n");
                save(r, "app.txt", "K=1\r\nL=2\r\n");
            },
            &[(".env.local", false), ("app.txt", true)],
        ),
        (
            "an ordinary file of another size changed beside a changed secret-named one",
            |r| {
                save(r, ".env.local", "K=hidden\n");
                save(r, "app.txt", "K=1\n");
            },
            |r| {
                save(r, ".env.local", "K=hidden too\n");
                save(r, "app.txt", "K=1\nL=2\n");
            },
            &[(".env.local", false), ("app.txt", true)],
        ),
        (
            "ordinary files new and renamed beside a changed secret-named one",
            |r| {
                save(r, ".env.local", "K=hidden\n");
                save(r, "old.ts", "K=1\nL=2\nM=3\n");
            },
            |r| {
                save(r, ".env.local", "K=hidden too\n");
                save(r, "src/new.ts", "K=new\n");
                fs::rename(r.join("old.ts"), r.join("renamed.ts")).unwrap();
            },
            &[
                (".env.local", false),
                ("old.ts", false),
                ("renamed.ts", true),
                ("src/new.ts", true),
            ],
        ),
        (
            "one secret-named file gone and another come",
            |r| save(r, "server.pem", "K=before\n"),
            |r| {
                fs::remove_file(r.join("server.pem")).unwrap();
                save(r, "client.pem", "K=after\n");
            },
            &[("client.pem", false), ("server.pem", false)],
        ),
        (
            "an installer's file, before Git tracks it",
            |r| save(r, ".npmrc", "K=hidden\n"),
            |r| save(r, ".npmrc", "K=hidden too\n"),
            &[(".npmrc", false)],
        ),
        (
            "an installer's file that Git tracks, with a change it never had",
            |r| {
                save(r, ".npmrc", "K=committed\n");
                commit(r);
                save(r, ".npmrc", "K=hidden\n");
            },
            |r| save(r, ".npmrc", "K=hidden too\n"),
            &[(".npmrc", false)],
        ),
        (
            "an installer's file new in the turn",
            |_| {},
            |r| save(r, ".npmrc", "K=hidden\n"),
            &[(".npmrc", false)],
        ),
        (
            "test data, before Git tracks it",
            |r| save(r, "tests/server.pem", "K=before\n"),
            |r| save(r, "tests/server.pem", "K=after\n"),
            &[("tests/server.pem", false)],
        ),
        (
            "test data that Git tracks",
            |r| {
                save(r, "tests/server.pem", "K=before\n");
                commit(r);
            },
            |r| save(r, "tests/server.pem", "K=after\n"),
            &[("tests/server.pem", true)],
        ),
        (
            "test data with a text that Git has only of the file beside it",
            |r| {
                save(r, "tests/a.pem", "K=1\n");
                save(r, "tests/b.pem", "K=1\n");
                commit(r);
                save(r, "tests/a.pem", "K=22\n");
                save(r, "tests/b.pem", "K=22\n");
                commit(r);
                save(r, "tests/a.pem", "K=1\n");
                save(r, "tests/b.pem", "K=hidden\n");
            },
            |r| {
                save(r, "tests/a.pem", "K=333\n");
                save(r, "tests/b.pem", "K=hidden too\n");
            },
            &[("tests/a.pem", true), ("tests/b.pem", false)],
        ),
        (
            "an ordinary file deleted",
            |r| {
                save(r, "config.txt", "K=before\n");
                commit(r);
            },
            |r| fs::remove_file(r.join("config.txt")).unwrap(),
            &[("config.txt", true)],
        ),
        (
            "an example",
            |r| save(r, ".env.example", "K=before\n"),
            |r| save(r, ".env.example", "K=after\n"),
            &[(".env.example", true)],
        ),
    ];
    for (name, before, turn, want) in rows {
        for (kind, record) in [
            ("a new tree", tree as fn(&str) -> String),
            ("an old tree", old_tree),
        ] {
            let (_dir, root) = repo();
            let path = Path::new(&root);
            before(path);
            let start = record(&root);
            turn(path);
            let end = record(&root);

            // What Git holds once the turn is over changes nothing.
            for later in ["", ", all of it committed after the turn"] {
                let case = format!("{name}, {kind}{later}");
                let mut files = numstat(path, &start, &end).unwrap();
                files.sort_by(|a, b| a.path.cmp(&b.path));

                let found: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
                let paths: Vec<_> = want.iter().map(|(path, _)| *path).collect();
                assert_eq!(found, paths, "{case}");
                for (file, (_, shown)) in files.iter().zip(want) {
                    let from = file.from.as_deref();
                    let hunk = turn_hunk(path, &start, Some(&end), &file.path, from, true).unwrap();
                    let said = [
                        file.added.is_some(),
                        !file.not_kept,
                        hunk.text.contains("K="),
                        !hunk.not_kept,
                    ];
                    assert_eq!(said, [*shown; 4], "{case}: {file:?} {hunk:?}");
                    assert!(!hunk.text.contains("hidden"), "{case}: {hunk:?}");
                }
                commit(path);
            }
        }
    }
}

// Unix only: Windows allows no line break in a file's name.
#[cfg(unix)]
#[test]
fn a_file_whose_name_has_a_line_break_is_one_line_that_passes_the_check() {
    let (_dir, root) = repo();
    let path = Path::new(&root);
    fs::create_dir(path.join("a\nTOKEN=b")).unwrap();
    let start = tree(&root);
    fs::write(path.join("a\nTOKEN=b/.env"), "K=hidden\n").unwrap();
    let end = tree(&root);

    let hunk = hunk(path, &start, &end, "a\nTOKEN=b/.env", None).unwrap();
    assert_eq!(hunk, "Contents not kept: a\\nTOKEN=b/.env\n");
    let checked = studio_understanding::Clearing::default().diff(&hunk);
    assert_eq!(checked, Ok(hunk));
}

/// Each file more costs one `git` more, its own diff's, whatever is asked of its name.
#[test]
fn a_turns_hunks_ask_git_once_what_its_files_are() {
    let traces = tempfile::tempdir().unwrap();
    let started = |count: usize| {
        let (_dir, root) = repo();
        let path = Path::new(&root);
        fs::create_dir_all(path.join("tests")).unwrap();
        let write = |text: &str| {
            for n in 0..count {
                fs::write(
                    path.join(format!("tests/{n}.pem")),
                    format!("K={text} {n}\n"),
                )
                .unwrap();
            }
        };
        write("first");
        git(path, &["add", "."]);
        git(path, &["commit", "-qm", "keys"]);
        // The turn starts at a version that `HEAD` no longer has.
        let start = tree(&root);
        write("second");
        git(path, &["commit", "-qam", "more keys"]);
        write("third");
        let end = tree(&root);
        let ask = ask_of(&root, &start, &end);
        let file = |n| studio_core::TurnFile {
            // As the turn spells it: on Windows not as `canonicalize` does.
            root: ask.trees[0].root.clone(),
            path: format!("tests/{n}.pem"),
            from: None,
            added: Some(1),
            removed: Some(1),
            not_kept: false,
            agent: None,
        };
        let files = (0..count).map(|n| studio_core::FactFile {
            file: file(n),
            hunk: String::new(),
        });
        let mut facts = studio_core::Facts {
            files: files.collect(),
            ..Default::default()
        };
        let folder = traces.path().join(count.to_string());
        fs::create_dir(&folder).unwrap();
        // SAFETY: nextest runs each test in its own process, and no other thread runs.
        unsafe { std::env::set_var("GIT_TRACE2_EVENT", &folder) };
        add_hunks(&ask, &mut facts);
        // SAFETY: as above.
        unsafe { std::env::remove_var("GIT_TRACE2_EVENT") };
        for (n, fact) in facts.files.iter().enumerate() {
            let hunk = &fact.hunk;
            assert!(hunk.contains(&format!("+K=third {n}")), "{hunk}");
        }
        fs::read_dir(folder).unwrap().count()
    };
    assert_eq!(started(10), started(1) + 9);
}

/// Runs hook event `event` through the hook's tree recording, with its state in `data`, and
/// returns the line it logs.
fn hooked(data: &Path, ms: u64, mut event: serde_json::Value) -> String {
    event["session_id"] = SESSION.into();
    let event = event.as_object_mut().unwrap();
    {
        let _one = HOOK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        studio_hook::trees(event, data).unwrap();
    }
    event.insert("studio_received_ms".into(), (AT + ms).into());
    serde_json::Value::from(event.clone()).to_string()
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_workers_edits_in_its_own_worktree_count_in_its_turn_even_after_the_turn_ended() {
    let (_dir, root) = repo();
    let outside = tempfile::tempdir().unwrap();
    let path = outside.path().join("w1");
    git(
        Path::new(&root),
        &["worktree", "add", "-q", "-b", "w1", path.to_str().unwrap()],
    );
    let worker = fs::canonicalize(&path).unwrap().display().to_string();
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let own = |name: &str, prompt: &str, extra: serde_json::Value| {
        let mut event = json!({ "hook_event_name": name, "cwd": &root, "prompt_id": prompt });
        event
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        event
    };
    let by_worker = |name: &str, prompt: &str, extra: serde_json::Value| {
        let mut event = json!({ "hook_event_name": name, "cwd": &worker, "prompt_id": prompt,
                                "agent_id": "agent-1" });
        event
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        event
    };
    let write = |id: &str, file: &str| {
        json!({ "tool_name": "Write", "tool_input": { "file_path": format!("{worker}/{file}") },
                "tool_use_id": id, "tool_response": {} })
    };
    let running = json!({ "background_tasks": [{ "id": "agent-1", "type": "subagent" }] });

    let mut lines = vec![
        hooked(
            data,
            0,
            own("UserPromptSubmit", "p1", json!({ "prompt": "go" })),
        ),
        hooked(data, 500, by_worker("SubagentStart", "p1", json!({}))),
    ];
    fs::write(format!("{worker}/a.rs"), "fn a() {}\nfn during() {}\n").unwrap();
    lines.push(hooked(
        data,
        1_000,
        by_worker("PostToolUse", "p1", write("w-1", "a.rs")),
    ));
    lines.push(hooked(data, 9_000, own("Stop", "p1", running)));
    // The worker runs on in the background into the next turn.
    lines.push(hooked(
        data,
        10_000,
        own("UserPromptSubmit", "p2", json!({ "prompt": "next" })),
    ));
    fs::write(format!("{worker}/late.rs"), "fn late() {}\n").unwrap();
    lines.push(hooked(
        data,
        12_000,
        by_worker("PostToolUse", "p2", write("w-2", "late.rs")),
    ));
    lines.push(hooked(
        data,
        15_000,
        by_worker("SubagentStop", "p2", json!({})),
    ));
    lines.push(hooked(
        data,
        20_000,
        own("Stop", "p2", json!({ "background_tasks": [] })),
    ));

    let mut studio = Studio::replayed(&lines);
    for ask in studio.turn_diffs(AT + 40_000, 10) {
        studio.set_turn_files(&ask, turn_diffs(&ask, &mut drop));
    }
    let turns = &studio.session(SESSION).unwrap().turns;
    let files = |turn: usize| {
        let found = turns[turn].files.clone().unwrap_or_default();
        let paths: Vec<(String, String)> = (found.files.iter())
            .map(|f| (f.root.clone(), f.path.clone()))
            .collect();
        paths
    };
    let in_worker = |path: &str| (paths::read(&worker, false).into_owned(), path.to_owned());
    assert_eq!(files(0), vec![in_worker("a.rs"), in_worker("late.rs")]);
    assert_eq!(files(1), vec![]);
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_workers_late_edit_in_the_sessions_worktree_is_its_turns_and_not_the_next() {
    let (_dir, root) = repo();
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let event = |name: &str, prompt: &str, extra: serde_json::Value| {
        let mut event = json!({ "hook_event_name": name, "cwd": &root, "prompt_id": prompt });
        event
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        event
    };
    let worker = json!({ "agent_id": "agent-1" });
    let mut lines = vec![
        hooked(
            data,
            0,
            event("UserPromptSubmit", "p1", json!({ "prompt": "go" })),
        ),
        hooked(data, 500, event("SubagentStart", "p1", worker.clone())),
        hooked(
            data,
            9_000,
            event(
                "Stop",
                "p1",
                json!({ "background_tasks": [{ "id": "agent-1" }] }),
            ),
        ),
        hooked(
            data,
            10_000,
            event("UserPromptSubmit", "p2", json!({ "prompt": "next" })),
        ),
    ];
    fs::write(format!("{root}/late.rs"), "fn late() {}\n").unwrap();
    let write = json!({ "agent_id": "agent-1", "tool_name": "Write", "tool_use_id": "w-1",
                        "tool_input": { "file_path": format!("{root}/late.rs") }, "tool_response": {} });
    lines.push(hooked(data, 12_000, event("PostToolUse", "p2", write)));
    lines.push(hooked(data, 15_000, event("SubagentStop", "p2", worker)));
    lines.push(hooked(
        data,
        20_000,
        event("Stop", "p2", json!({ "background_tasks": [] })),
    ));

    let mut studio = Studio::replayed(&lines);
    for ask in studio.turn_diffs(AT + 40_000, 10) {
        studio.set_turn_files(&ask, turn_diffs(&ask, &mut drop));
    }
    let turns = &studio.session(SESSION).unwrap().turns;
    let files = |turn: usize| {
        let found = turns[turn].files.clone().unwrap_or_default();
        let paths: Vec<String> = found.files.iter().map(|f| f.path.clone()).collect();
        paths
    };
    assert_eq!(files(0), vec!["late.rs".to_owned()]);
    assert_eq!(files(1), Vec::<String>::new());
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_turn_whose_trees_name_a_removed_worktree_has_no_diff_for_it_and_none_of_the_main_checkout() {
    let (_dir, root) = repo();
    let removed = format!("{root}/worktrees/w1");
    git(
        Path::new(&root),
        &["worktree", "add", "-q", "-b", "w1", &removed],
    );
    let start = tree(&removed);
    fs::write(format!("{removed}/a.rs"), "fn a() {}\nfn more() {}\n").unwrap();
    let end = tree(&removed);
    git(
        Path::new(&root),
        &["worktree", "remove", "--force", &removed],
    );
    fs::write(format!("{root}/a.rs"), "fn main_side() {}\n").unwrap();
    let ask = studio_core::TurnDiff {
        session_id: SESSION.into(),
        turn: 0,
        ended: true,
        trees: vec![studio_core::TurnTrees {
            root: removed,
            start,
            end: Some(end),
        }],
        window: (0, u64::MAX),
    };
    assert_eq!(turn_diffs(&ask, &mut drop), None);
}

/// `git` run at second `secs` of the epoch, which dates its reflog entries.
fn git_at(repo: &Path, secs: u64, args: &[&str]) -> String {
    let date = format!("{secs} +0000");
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Studio",
            "-c",
            "user.email=studio@example.com",
            "-c",
            "maintenance.auto=false",
            "-c",
            "gc.auto=0",
        ])
        .args(args)
        .current_dir(repo)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_COMMITTER_DATE", &date)
        .env("GIT_AUTHOR_DATE", &date)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8(output.stdout).unwrap().trim_end().into()
}

/// A second inside the turns of this file, which run from `AT` to `AT + 9_000` ms.
const INSIDE: u64 = AT / 1000 + 3;

/// A repository with branch `other`, one commit ahead with `p.rs` and `q.rs`, and `main` one commit ahead with
/// `m.rs`; the branch `main` is checked out. Its root and the name of that branch.
fn diverged() -> (tempfile::TempDir, String, String) {
    let (dir, root) = repo();
    let main = git(dir.path(), &["branch", "--show-current"]);
    git(dir.path(), &["checkout", "-qb", "other"]);
    fs::write(dir.path().join("p.rs"), "fn p() {}\n").unwrap();
    fs::write(dir.path().join("q.rs"), "fn q() {}\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "other"]);
    git(dir.path(), &["checkout", "-q", &main]);
    fs::write(dir.path().join("m.rs"), "fn m() {}\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "main"]);
    (dir, root, main)
}

/// The paths a move brought in, among a turn that ran `mv` in `root` at second `secs`.
fn moved_by(root: &str, secs: u64, mv: impl Fn(&Path, u64)) -> Vec<String> {
    let start = tree(root);
    mv(Path::new(root), secs);
    let end = tree(root);
    let ask = studio_core::TurnDiff {
        session_id: SESSION.into(),
        turn: 0,
        ended: true,
        trees: vec![studio_core::TurnTrees {
            root: root.into(),
            start,
            end: Some(end),
        }],
        window: (AT, AT + 9_000),
    };
    let mut moved = turn_diffs(&ask, &mut drop).unwrap().remove(0).moved;
    moved.sort();
    moved
}

/// A move of `HEAD` made in a worktree at a second.
type Move = dyn Fn(&Path, u64);

#[test]
fn a_merge_a_pull_a_rebase_a_checkout_and_a_reset_each_count_as_a_move() {
    let merge = |dir: &Path, at| {
        git_at(dir, at, &["merge", "-q", "--no-ff", "-m", "merge", "other"]);
    };
    let pull = |dir: &Path, at| {
        git_at(
            dir,
            at,
            &["pull", "-q", "--no-rebase", "--no-edit", ".", "other"],
        );
    };
    let rebase = |dir: &Path, at| {
        git_at(dir, at, &["rebase", "-q", "other"]);
    };
    let checkout = |dir: &Path, at| {
        git_at(dir, at, &["checkout", "-q", "other"]);
    };
    let reset = |dir: &Path, at| {
        git_at(dir, at, &["reset", "-q", "--hard", "other"]);
    };
    let moves: [(&str, &Move); 5] = [
        ("merge", &merge),
        ("pull", &pull),
        ("rebase", &rebase),
        ("checkout", &checkout),
        ("reset", &reset),
    ];
    for (name, mv) in moves {
        let (_dir, root, _) = diverged();
        let moved = moved_by(&root, INSIDE, mv);
        assert!(
            moved.iter().any(|p| p == "p.rs") && moved.iter().any(|p| p == "q.rs"),
            "{name}: {moved:?}"
        );
    }
}

#[test]
fn the_agents_own_commit_and_a_move_before_the_turn_are_no_move_of_it() {
    let (_dir, root, _) = diverged();
    let own = |dir: &Path, at| {
        fs::write(dir.join("a.rs"), "fn a() {}\nfn more() {}\n").unwrap();
        git_at(dir, at, &["commit", "-qam", "own"]);
    };
    assert_eq!(moved_by(&root, INSIDE, own), Vec::<String>::new());
    // A merge a minute before the turn began is not the turn's.
    let (_dir, root, _) = diverged();
    let before = |dir: &Path, at| {
        git_at(dir, at, &["merge", "-q", "--no-ff", "-m", "merge", "other"]);
    };
    assert_eq!(
        moved_by(&root, AT / 1000 - 60, before),
        Vec::<String>::new()
    );
}

/// `git` names a worktree after its folder, with a number when the name is taken. The folder `other/w` takes `w` for
/// the first worktree's time only, so the second one's reflog is at another path.
#[test]
fn a_worktree_made_again_at_the_same_path_is_read_from_its_new_reflog() {
    let (dir, _, _) = diverged();
    let main = dir.path();
    let namesake = main.join("other").join("w").display().to_string();
    let path = main.join("w").display().to_string();
    let merge = |dir: &Path, at| {
        git_at(dir, at, &["merge", "-q", "--no-ff", "-m", "merge", "other"]);
    };
    let reflog = || git(Path::new(&path), &["rev-parse", "--git-path", "logs/HEAD"]);

    git(main, &["worktree", "add", "-q", "-b", "taken", &namesake]);
    git(main, &["worktree", "add", "-q", "-b", "first", &path]);
    let first = reflog();
    assert_eq!(moved_by(&path, INSIDE, merge), ["p.rs", "q.rs"]);

    git(main, &["worktree", "remove", "--force", &namesake]);
    git(main, &["worktree", "remove", "--force", &path]);
    git(main, &["worktree", "add", "-q", "-b", "second", &path]);
    assert_ne!(reflog(), first, "the reflog did not move");
    assert_eq!(moved_by(&path, INSIDE, merge), ["p.rs", "q.rs"]);
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_turn_that_merges_a_branch_with_two_files_and_edits_a_third_has_one_file_and_two_merged() {
    let (_dir, root, _) = diverged();
    let start = tree(&root);
    git_at(
        Path::new(&root),
        INSIDE,
        &["merge", "-q", "--no-ff", "-m", "merge", "other"],
    );
    fs::write(format!("{root}/a.rs"), "fn a() {}\nfn a2() {}\n").unwrap();
    let end = tree(&root);
    let lines = [
        line(
            "UserPromptSubmit",
            0,
            json!({ "prompt": "go", "studio_turn_start": { &root: &start } }),
        ),
        line(
            "PostToolUse",
            1_000,
            json!({
                "tool_name": "Edit", "tool_input": { "file_path": format!("{root}/a.rs") },
                "tool_use_id": "e1", "tool_response": {},
            }),
        ),
        line("Stop", 9_000, json!({ "studio_turn_end": { &root: &end } })),
    ];
    let mut studio = Studio::replayed(lines);
    let asks = studio.turn_diffs(AT + 20_000, 10);
    studio.set_turn_files(&asks[0], turn_diffs(&asks[0], &mut drop));
    let files = studio.session(SESSION).unwrap().turns[0]
        .files
        .clone()
        .unwrap();
    let paths: Vec<&str> = files.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a.rs"]);
    assert_eq!(files.merged, 2);
}

/// A turn of `root` from tree `start` to `end`, as the core asks for it.
fn ask_of(root: &str, start: &str, end: &str) -> studio_core::TurnDiff {
    let mut studio = Studio::replayed([
        line(
            "UserPromptSubmit",
            0,
            json!({ "prompt": "go", "studio_turn_start": { root: start } }),
        ),
        line("Stop", 9_000, json!({ "studio_turn_end": { root: end } })),
    ]);
    studio.turn_diffs(AT + 20_000, 10).remove(0)
}

fn add_files(root: &str, count: usize) {
    for n in 0..count {
        fs::write(format!("{root}/gen{n}.txt"), format!("{n}\n")).unwrap();
    }
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_diff_past_the_cap_is_skipped_with_a_warning_that_names_the_count_and_no_path() {
    let (_dir, root) = repo();
    let start = tree(&root);
    add_files(&root, MAX_TURN_FILES + 1);
    let end = tree(&root);
    let ask = ask_of(&root, &start, &end);

    let mut warnings = Vec::new();
    let _one = HOOK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let diffs = turn_diffs(&ask, &mut |w| warnings.push(w));

    assert!(diffs.is_none());
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains(&(MAX_TURN_FILES + 1).to_string()),
        "{warnings:?}"
    );
    assert!(warnings[0].contains(SESSION), "{warnings:?}");
    assert!(
        !warnings[0].contains("gen0")
            && !warnings[0].contains(&root)
            && !warnings[0].contains(paths::read(&root, false).as_ref()),
        "{warnings:?}"
    );
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_diff_at_the_cap_keeps_its_numstat_and_rename_detection() {
    let (_dir, root) = repo();
    let start = tree(&root);
    // The rename is a deletion and an addition to the cheap count: 2 of the cap's files.
    fs::rename(format!("{root}/old.rs"), format!("{root}/new.rs")).unwrap();
    add_files(&root, MAX_TURN_FILES - 2);
    let end = tree(&root);
    let ask = ask_of(&root, &start, &end);

    let mut warnings = Vec::new();
    let _one = HOOK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let diffs = turn_diffs(&ask, &mut |w| warnings.push(w)).unwrap();

    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(diffs[0].files.len(), MAX_TURN_FILES - 1);
    let renamed = diffs[0].files.iter().find(|f| f.path == "new.rs").unwrap();
    assert_eq!(renamed.from.as_deref(), Some("old.rs"));
}

/// A turn of one finished edit of `src/a.rs`, asked for with the trees `s1` and `e1`.
fn ended_turn() -> Studio {
    let edit = json!({
        "tool_name": "Edit", "tool_input": { "file_path": "/w/repo/src/a.rs" },
        "tool_use_id": "e1", "tool_response": {}
    });
    let lines = [
        line(
            "UserPromptSubmit",
            0,
            json!({ "prompt": "go", "studio_turn_start": { "/w/repo": "s1" } }),
        ),
        line("PostToolUse", 1_000, edit),
        line(
            "Stop",
            9_000,
            json!({ "studio_turn_end": { "/w/repo": "e1" } }),
        ),
    ];
    // The helper's own events carry cwd "/", the turn's worktree is "/w/repo".
    Studio::replayed(lines.map(|l| l.replace("\"cwd\":\"/\"", "\"cwd\":\"/w/repo\"")))
}

#[test]
fn a_turns_files_are_matched_with_the_core_unlocked_and_stored_after() {
    let mut studio = ended_turn();
    let ask = studio.turn_diffs(AT + 20_000, 10).remove(0);
    let state = Mutex::new(studio);
    let diffs = vec![RootDiff {
        root: "/w/repo".into(),
        moved: vec![],
        files: vec![Numstat {
            path: "src/a.rs".into(),
            from: None,
            added: Some(1),
            removed: Some(0),
            not_kept: false,
        }],
    }];
    let found = found_files(&state, &ask, Some(diffs), |snapshot, diffs| {
        // Another thread takes the core while the matching runs.
        let free = std::thread::scope(|s| s.spawn(|| state.try_lock().is_ok()).join().unwrap());
        assert!(free, "the core is locked while the files are matched");
        compute_turn_files(snapshot, diffs)
    });
    let found = found.expect("files");
    assert_eq!(found.files.len(), 1);
    let before = state
        .lock()
        .unwrap()
        .session(SESSION)
        .unwrap()
        .since()
        .files;
    assert_eq!(before, 0);
    state
        .lock()
        .unwrap()
        .store_turn_files(&ask, Some(found.clone()));
    let session = state.lock().unwrap().session(SESSION).unwrap().clone();
    assert_eq!(session.turns[0].files, Some(found));
    // The final write also updates the unseen state: the turn's file now counts.
    assert!(session.unseen);
    assert_eq!(session.since().files, 1);
}

#[test]
fn a_turn_is_read_for_its_facts_without_locking_the_core_while_it_is_held() {
    let state = std::sync::Arc::new(Mutex::new(Studio::default()));
    let (done, read) = std::sync::mpsc::channel();
    let core = state.clone();
    std::thread::spawn(move || {
        turn_facts(&core, "no-such-turn", &mut drop);
        // The receiver may have gone, and then no one waits for this.
        done.send(()).ok();
    });
    // A lock taken while the thread's own earlier one is still held never returns.
    let read = read.recv_timeout(std::time::Duration::from_secs(5));
    assert!(read.is_ok(), "reading the turn locked the core twice");
}

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn an_oversized_turn_is_warned_of_and_settled_so_no_pass_asks_again() {
    let (_dir, root) = repo();
    let start = tree(&root);
    add_files(&root, MAX_TURN_FILES + 1);
    let end = tree(&root);
    let mut studio = Studio::replayed([
        line(
            "UserPromptSubmit",
            0,
            json!({ "prompt": "go", "studio_turn_start": { root.as_str(): start } }),
        ),
        line(
            "Stop",
            9_000,
            json!({ "studio_turn_end": { root.as_str(): end } }),
        ),
    ]);
    let ask = studio.turn_diffs(AT + 20_000, 10).remove(0);
    let state = Mutex::new(studio);
    let mut warnings = Vec::new();
    let diffs = {
        let _one = HOOK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        diff_turn(&state, &ask, &mut |w| warnings.push(w))
    };
    assert!(diffs.is_none());
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(state.lock().unwrap().turn_diffs(AT + 30_000, 10).is_empty());
}

/// A Bash call of the session's agent, `command`, started and done at `ms`.
fn bash(ms: u64, id: &str, command: &str) -> [String; 2] {
    let call =
        json!({ "tool_name": "Bash", "tool_input": { "command": command }, "tool_use_id": id });
    let mut done = call.clone();
    done["tool_response"] = json!({ "stdout": "", "stderr": "" });
    [
        line("PreToolUse", ms, call),
        line("PostToolUse", ms + 1, done),
    ]
}

/// A read-only call of the session's agent, `tool` on `input`, started and done at `ms`.
fn looked(ms: u64, id: &str, tool: &str, input: serde_json::Value) -> [String; 2] {
    let call = json!({ "tool_name": tool, "tool_input": input, "tool_use_id": id });
    let mut done = call.clone();
    done["tool_response"] = json!({});
    [
        line("PreToolUse", ms, call),
        line("PostToolUse", ms + 1, done),
    ]
}

/// spec #967, Q37: a turn of `/triage 935` leaves triage once its files, from the hook's own trees, hold a file
/// that is not Markdown, whichever tool changed it. A gitignored file, Markdown, a file outside the repository and
/// a turn that changes nothing leave nothing.
#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn a_turns_tracked_non_markdown_file_leaves_triage_whichever_tool_wrote_it() {
    type Act = fn(&str, &str) -> Vec<String>;
    let rows: [(&str, Act, Option<Planning>); 5] = [
        (
            "a Bash edit, with no Edit or Write call",
            |root, _| {
                fs::write(format!("{root}/a.rs"), "fn a() { 1 }\n").unwrap();
                bash(1_000, "b1", "sed -i '' 's/{}/{ 1 }/' a.rs").into()
            },
            None,
        ),
        (
            "a gitignored file",
            |root, _| {
                fs::create_dir_all(format!("{root}/local-evidence")).unwrap();
                fs::write(format!("{root}/local-evidence/run.log"), "ran\n").unwrap();
                bash(1_000, "b1", "cp run.log local-evidence/").into()
            },
            Some(Planning::Triage),
        ),
        (
            "Markdown",
            |root, _| {
                fs::write(format!("{root}/decisions.md"), "# Q1\n").unwrap();
                vec![]
            },
            Some(Planning::Triage),
        ),
        (
            "a file outside the repository",
            |_, scratch| {
                fs::write(format!("{scratch}/notes.txt"), "notes\n").unwrap();
                vec![]
            },
            Some(Planning::Triage),
        ),
        (
            "a Read, a Grep and gh's comment and close",
            |root, _| {
                let read = json!({ "file_path": format!("{root}/a.rs") });
                let mut calls: Vec<String> = looked(1_000, "r1", "Read", read).into();
                calls.extend(looked(2_000, "g1", "Grep", json!({ "pattern": "fn" })));
                calls.extend(bash(3_000, "b1", "gh issue comment 935 --body 'Later.'"));
                calls.extend(bash(4_000, "b2", "gh issue close 935"));
                calls
            },
            Some(Planning::Triage),
        ),
    ];
    for (case, act, expected) in rows {
        let (_dir, root) = repo();
        let scratch = tempfile::tempdir().unwrap();
        fs::write(format!("{root}/.gitignore"), "local-evidence/\n").unwrap();
        git(Path::new(&root), &["add", "."]);
        git(Path::new(&root), &["commit", "-qm", "ignore"]);
        let start = tree(&root);
        let calls = act(&root, &scratch.path().display().to_string());
        let end = tree(&root);
        let prompt = json!({ "prompt": "/triage 935", "studio_turn_start": { &root: &start } });
        let mut lines = vec![line("UserPromptSubmit", 0, prompt)];
        lines.extend(calls);
        lines.push(line(
            "Stop",
            9_000,
            json!({ "studio_turn_end": { &root: &end } }),
        ));
        let mut studio = Studio::replayed(lines);
        assert_eq!(
            studio.session(SESSION).unwrap().work.planning,
            Some(Planning::Triage),
            "{case}: its command enters"
        );

        for ask in studio.turn_diffs(AT + 20_000, 10) {
            studio.set_turn_files(&ask, turn_diffs(&ask, &mut drop));
        }

        assert_eq!(
            studio.session(SESSION).unwrap().work.planning,
            expected,
            "{case}"
        );
    }
}

#[test]
fn deleting_saved_diffs_touches_only_turn_refs_and_reports_unreadable_ones() {
    use studio_understanding::{SavedDiffs, anchor};

    for broken in [false, true] {
        let (dir, _) = repo();
        let root = dir.path();
        git(root, &["tag", "v1"]);
        git(root, &["branch", "keep"]);
        for name in [
            "refs/plotkeeper/turns-other/x",
            "refs/plotkeeper/other",
            "refs/other/keep",
        ] {
            git(root, &["update-ref", name, "HEAD"]);
        }
        let before = git(root, &["show-ref", "--head"]);
        for side in ["start", "end"] {
            anchor(root, SESSION, 0, side, "HEAD^{tree}").unwrap();
        }
        git(root, &["pack-refs", "--all"]);
        git(
            root,
            &[
                "symbolic-ref",
                "refs/plotkeeper/turns/link",
                "refs/heads/keep",
            ],
        );
        if broken {
            let bad = root.join(".git/refs/plotkeeper/turns/unreadable");
            fs::write(&bad, "bad ref\n").unwrap();
            assert!(
                SavedDiffs::find(root).is_err(),
                "a partial listing cannot count as a successful cleanup"
            );
            fs::remove_file(bad).unwrap();
        }
        // A ref that moves after the listing keeps them all.
        let found = SavedDiffs::find(root).unwrap().unwrap();
        assert!(SavedDiffs::find(root).unwrap().as_ref() == Some(&found));
        anchor(root, SESSION, 0, "end", "HEAD").unwrap();
        let moved = git(root, &["show-ref"]);
        assert!(found.delete().is_err());
        assert_eq!(git(root, &["show-ref"]), moved);
        let again = SavedDiffs::find(root).unwrap().unwrap();
        assert!(found != again);
        again.delete().unwrap();
        assert_eq!(git(root, &["show-ref", "--head"]), before);
        assert!(SavedDiffs::find(root).unwrap().is_none());
    }
}

/// The session of `ask_of`, deleted for good at `at`.
fn erased(at: u64) -> studio_core::Erasure {
    studio_core::Erasure {
        ids: [SESSION.to_owned()].into(),
        at,
    }
}

/// `repo`, its root as the hook records it: on Windows not the verbatim path, which takes no `/`.
fn repo_as_git_spells_it() -> (tempfile::TempDir, String) {
    let (dir, _) = repo();
    let root = git(dir.path(), &["rev-parse", "--show-toplevel"]);
    (dir, root)
}

/// A diff that began before its session was deleted for good (#1541) makes no ref after it. One of the session resumed does.
#[test]
fn a_turn_of_a_session_deleted_for_good_makes_no_ref() {
    let (_dir, root) = repo_as_git_spells_it();
    let start = tree(&root);
    fs::write(format!("{root}/a.rs"), "fn a2() {}\n").unwrap();
    let end = tree(&root);
    let ask = ask_of(&root, &start, &end);
    for (case, at, made) in [
        ("deleted since", Some(AT + 20_000), 0),
        ("resumed after it", Some(AT - 1), 2),
        ("never deleted", None, 2),
    ] {
        let mut studio = Studio::default();
        if let Some(at) = at {
            studio.erase(&erased(at));
        }
        anchor_turn(&Mutex::new(studio), &ask, |_| true);
        let refs = git(Path::new(&root), &["for-each-ref", "refs/plotkeeper"]);
        assert_eq!(refs.lines().count(), made, "{case}: {refs}");
        for name in refs.lines().filter_map(|line| line.split('\t').nth(1)) {
            git(Path::new(&root), &["update-ref", "-d", name]);
        }
    }
}

/// The deletion comes while a turn's refs are being made: once it has waited for them, no more come.
#[test]
fn a_deletion_waits_for_the_refs_that_are_being_made() {
    let (_dir, root) = repo_as_git_spells_it();
    let start = tree(&root);
    fs::write(format!("{root}/a.rs"), "fn a2() {}\n").unwrap();
    let end = tree(&root);
    let ask = ask_of(&root, &start, &end);
    let refs = || git(Path::new(&root), &["for-each-ref", "refs/plotkeeper"]);
    for wait in (0..12).chain([20, 30, 40]) {
        let state = Mutex::new(Studio::default());
        let (seen, after) = std::thread::scope(|threads| {
            let making = threads.spawn(|| anchor_turn(&state, &ask, |_| true));
            std::thread::sleep(std::time::Duration::from_millis(wait));
            state.lock().unwrap().erase(&erased(AT + 20_000));
            studio_understanding::anchors_made(SESSION);
            let seen = refs();
            making.join().unwrap();
            (seen, refs())
        });
        assert_eq!(seen, after, "after {wait} ms");
        assert!([0, 2].contains(&seen.lines().count()), "{seen}");
        for name in seen.lines().filter_map(|line| line.split('\t').nth(1)) {
            git(Path::new(&root), &["update-ref", "-d", name]);
        }
    }
}

/// Each ref of `root`, with what it points to.
fn refs_of(root: &Path) -> String {
    let format = "--format=%(refname) [%(symref)] %(objectname)";
    git(root, &["for-each-ref", format])
}

/// A repository whose files a turn of `SESSION` left alone, the one tree it recorded, and its two refs.
fn anchored() -> (tempfile::TempDir, String, BTreeSet<TurnRef>) {
    let (dir, root) = repo_as_git_spells_it();
    let start = tree(&root);
    let ask = ask_of(&root, &start, &start);
    anchor_turn(&Mutex::new(Studio::default()), &ask, |_| true);
    let made = git(dir.path(), &["for-each-ref", "refs/plotkeeper"]);
    let name = |line: &str| line.split('\t').nth(1).unwrap().to_owned();
    let refs = made.lines().map(|line| (name(line), start.clone()));
    (dir, root, refs.collect())
}

/// A repository with the two refs of a turn that changed a file, as the session says them, and another one with its first tree.
fn changed() -> (tempfile::TempDir, BTreeSet<TurnRef>) {
    let (dir, root) = repo_as_git_spells_it();
    let start = tree(&root);
    fs::write(format!("{root}/a.rs"), "fn a2() {}\n").unwrap();
    let end = tree(&root);
    let other = "refs/plotkeeper/turns-other/a/b";
    git(dir.path(), &["update-ref", other, &start]);
    let prompt = json!({ "prompt": "go", "studio_turn_start": { &root: &start } });
    let stop = json!({ "studio_turn_end": { &root: &end } });
    let studio = Studio::replayed([
        line("UserPromptSubmit", 0, prompt),
        line("Stop", 9_000, stop),
    ]);
    let refs: BTreeSet<TurnRef> = turn_refs(studio.session(SESSION).unwrap())
        .map(|(_, of)| of)
        .collect();
    assert_eq!(refs.len(), 2);
    // What the anchors make is what the session says.
    let ask = ask_of(&root, &start, &end);
    anchor_turn(&Mutex::new(Studio::default()), &ask, |_| true);
    for (name, tree) in &refs {
        assert_eq!(&git(dir.path(), &["rev-parse", name]), tree);
    }
    (dir, refs)
}

/// Only what is the deleted session's goes: a ref under its name that points to the tree it recorded.
#[test]
fn a_ref_of_a_deleted_session_goes_only_while_it_is_that_sessions() {
    type Change = fn(&Path, &str);
    let rows: [(&str, Change, &str, bool); 8] = [
        ("both are its own", |_, _| {}, "", true),
        (
            "one points to another tree",
            |root, start| {
                let end = start.replace("-start", "-end");
                git(root, &["update-ref", start, &end]);
            },
            "start",
            true,
        ),
        (
            "one is a symbolic ref to its tree",
            |root, start| {
                git(
                    root,
                    &["symbolic-ref", start, "refs/plotkeeper/turns-other/a/b"],
                );
            },
            "start",
            true,
        ),
        (
            "one is a symbolic ref to nothing",
            |root, start| drop(git(root, &["symbolic-ref", start, "refs/heads/none"])),
            "",
            true,
        ),
        (
            "one is gone",
            |root, start| drop(git(root, &["update-ref", "-d", start])),
            "",
            true,
        ),
        (
            "both are packed",
            |root, _| drop(git(root, &["pack-refs", "--all"])),
            "",
            true,
        ),
        (
            "one can't be read",
            |root, start| fs::write(root.join(".git").join(start), "bad ref\n").unwrap(),
            "",
            false,
        ),
        (
            "one is locked",
            |root, start| {
                fs::write(root.join(".git").join(format!("{start}.lock")), "").unwrap();
            },
            "start end",
            false,
        ),
    ];
    for (case, change, stays, done) in rows {
        let (dir, mut refs) = changed();
        let root = dir.path();
        let name = |side: &str| {
            let of_side = |(name, _): &&TurnRef| name.ends_with(side);
            refs.iter().find(of_side).unwrap().0.clone()
        };
        let (start_ref, end_ref) = (name("-start"), name("-end"));
        change(root, &start_ref);
        // A file that was tampered with names no other ref.
        let other = "refs/plotkeeper/turns-other/a/b";
        refs.insert((other.into(), git(root, &["rev-parse", other])));
        let before = refs_of(root);

        let here = TurnRefs::at(root).unwrap().unwrap();
        let deleted = here.delete(&refs, || Ok(BTreeSet::new()));

        assert_eq!(deleted.is_ok(), done, "{case}: {deleted:?}");
        let ours = |line: &&str| {
            line.starts_with(&start_ref) && !stays.contains("start")
                || line.starts_with(&end_ref) && !stays.contains("end")
        };
        let expected: Vec<&str> = before.lines().filter(|line| !ours(line)).collect();
        assert_eq!(
            refs_of(root).lines().collect::<Vec<_>>(),
            expected,
            "{case}"
        );
    }
}

/// The session was resumed: a ref that one of its turns records too stays, whether that turn came before the delete or while git
/// ran. When its file can't be read it may have any of them.
#[test]
fn a_ref_that_the_resumed_session_records_too_stays() {
    let rows: [(&str, [Option<bool>; 2], bool); 5] = [
        ("before the delete", [Some(true); 2], true),
        ("while git ran", [Some(false), Some(true)], true),
        ("never", [Some(false); 2], false),
        ("not known before", [None; 2], true),
        ("not known after", [Some(false), None], true),
    ];
    for (case, recorded, stays) in rows {
        let (dir, root, refs) = anchored();
        let before = refs_of(dir.path());
        let mut asked = recorded.into_iter();
        let here = TurnRefs::at(Path::new(&root)).unwrap().unwrap();

        let deleted = here.delete(&refs, || match asked.next().unwrap() {
            Some(true) => Ok(refs.clone()),
            Some(false) => Ok(BTreeSet::new()),
            None => Err("damaged".into()),
        });

        assert_eq!(deleted.is_err(), recorded.contains(&None), "{case}");
        let after = refs_of(dir.path());
        assert_eq!(after == before, stays, "{case}: {after}");
        assert_eq!(after.contains(SESSION), stays, "{case}: {after}");
    }
}

/// A path that is not absolute would be of the folder plotkeeper was started in.
#[test]
fn a_repository_is_looked_for_only_at_an_absolute_path() {
    for path in ["", "."] {
        assert!(TurnRefs::at(Path::new(path)).unwrap().is_none(), "{path:?}");
    }
}
