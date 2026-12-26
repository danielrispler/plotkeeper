//! Seam 2 (danielrispler/Falinks#328 and danielrispler/Falinks#461, Testing Decisions): what removing a task's worktree
//! would lose (danielrispler/Falinks#468), with real `git` in temporary repositories that have a bare `origin`.

use std::path::Path;
use studio_test_support::{git, origin, repo};
use studio_workbench::{Losses, losses};

#[cfg_attr(
    windows,
    ignore = "Windows path spellings (verbatim folders, backslash joins) until #947 reads paths in one form"
)]
#[test]
fn losses_are_empty_for_a_clean_pushed_task_and_list_new_work() {
    let repos = origin();
    let path = &repos.main.join(".claude/worktrees/shipped");
    let at = path.to_str().unwrap();
    git(&repos.main, &["worktree", "add", "-q", "-b", "shipped", at]);
    git(path, &["commit", "-q", "--allow-empty", "-m", "Work"]);
    git(path, &["push", "-q", "origin", "shipped"]);
    let nothing = Losses {
        uncommitted: vec![],
        unpushed: vec![],
    };
    assert_eq!(losses(path), Ok(nothing));

    // New work after the push shows at once: a commit, then a file.
    git(path, &["commit", "-q", "--allow-empty", "-m", "More"]);
    assert_eq!(losses(path).unwrap().unpushed.len(), 1);
    git(path, &["push", "-q", "origin", "shipped"]);
    std::fs::write(path.join("new.txt"), "x").unwrap();
    let found = losses(path).unwrap();
    assert_eq!(
        (found.uncommitted, found.unpushed),
        (vec!["?? new.txt".into()], vec![])
    );
}

/// No code path forces git (danielrispler/Falinks#461, decision 9): the studio's own sources, the workbench, the server
/// and the UI, never spell git's force option.
#[test]
fn no_code_path_passes_force() {
    let studio = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut checked = 0;
    for dir in ["workbench/src", "server/src", "server/src/bin", "ui"] {
        for entry in std::fs::read_dir(studio.join(dir)).unwrap() {
            let file = entry.unwrap().path();
            if !matches!(file.extension().and_then(|e| e.to_str()), Some("rs" | "ts")) {
                continue;
            }
            let source = std::fs::read_to_string(&file).unwrap();
            for force in ["--force", "\"-f\"", "'-f'"] {
                assert!(!source.contains(force), "{} has {force}", file.display());
            }
            checked += 1;
        }
    }
    assert!(checked > 5, "only {checked} files checked");
}

/// The main checkout is asked of git once while a folder's `.git` stands, so a folder that changed hands must not get the old answer.
#[test]
fn a_folder_that_became_another_repositorys_is_answered_anew() {
    let ((_a, first), (_b, second), home) = (repo(), repo(), tempfile::tempdir().unwrap());
    let folder = home.path().join("folder");
    let path = folder.to_str().unwrap();
    let main_of = || studio_workbench::main_checkout(&folder);
    let same = |said: Result<String, String>, main: &str| {
        let real = |path: &str| std::fs::canonicalize(path).unwrap();
        assert_eq!(real(&said.unwrap()), real(main));
    };
    assert!(main_of().is_err(), "no folder yet");
    for main in [&first, &second, &first] {
        git(
            Path::new(main),
            &["worktree", "add", "-q", "--detach", path],
        );
        same(main_of(), main);
        same(main_of(), main);
        git(Path::new(main), &["worktree", "remove", path]);
        assert!(main_of().is_err(), "the worktree went");
    }
    std::fs::create_dir(&folder).unwrap();
    git(&folder, &["init", "-q"]);
    same(main_of(), path);
    // A folder inside a checkout follows what holds it.
    let inside = folder.join("inside");
    std::fs::create_dir(&inside).unwrap();
    same(studio_workbench::main_checkout(&inside), path);
    git(&inside, &["init", "-q"]);
    same(
        studio_workbench::main_checkout(&inside),
        inside.to_str().unwrap(),
    );
}
