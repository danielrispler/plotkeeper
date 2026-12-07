use super::*;
use studio_core::{Studio, paths};

fn read_path(path: &Path) -> String {
    paths::read(&path.to_string_lossy(), false).into_owned()
}

fn line(session: &str, event: &str, cwd: &str, at: u64) -> String {
    serde_json::json!({
        "session_id": session, "hook_event_name": event, "cwd": cwd, "studio_received_ms": at,
    })
    .to_string()
}

fn see(projects: &Projects, studio: &Studio) {
    projects.see(&Seen::of(&studio.sessions())).unwrap();
}

const T: u64 = 1_793_262_000_000;

// @law: projects-leave-only-by-remove
#[test]
fn a_project_joins_on_its_first_session_stays_after_its_sessions_end_and_are_deleted_and_leaves_on_remove()
 {
    let data = tempfile::tempdir().unwrap();
    let repo = data.path().join("plotkeeper");
    std::fs::create_dir(&repo).unwrap();
    let repo = repo.display().to_string();
    let file = data.path().join(FILE);
    let projects = Projects::at(file.clone());
    assert_eq!(projects.list(), []);

    let worktree = format!("{repo}/.claude/worktrees/issue-1");
    let mut studio = Studio::replayed(&[line("s1", "SessionStart", &worktree, T)]);
    see(&projects, &studio);
    let listed = vec![Project {
        path: paths::read(&repo, false).into_owned(),
        gone: false,
        temporary: false,
    }];
    assert_eq!(projects.list(), listed);

    studio.replay(&line("s1", "SessionEnd", &worktree, T + 1));
    see(&projects, &studio);
    assert_eq!(projects.list(), listed);
    studio.replay(&line("s1", studio_core::DELETE, &worktree, T + 2));
    assert!(studio.sessions().is_empty());
    see(&projects, &studio);
    assert_eq!(projects.list(), listed);
    // It is in the data folder, so a restart reads it back.
    assert_eq!(Projects::at(file.clone()).list(), listed);

    assert_eq!(projects.remove(&listed[0].path, T + 3).unwrap(), []);
    see(&projects, &studio);
    assert_eq!(projects.list(), []);
    assert_eq!(Projects::at(file).list(), []);
}

#[test]
fn a_removed_project_comes_back_only_for_a_session_active_after_its_removal() {
    let data = tempfile::tempdir().unwrap();
    let repo = data.path().display().to_string();
    let repo = paths::read(&repo, false);
    for (log, remove) in [(repo.as_ref(), repo.as_ref()), ("C:/repo", r"c:\REPO")] {
        let store = tempfile::tempdir().unwrap();
        let projects = Projects::at(store.path().join(FILE));
        let mut studio = Studio::replayed(&[
            line("s1", "SessionStart", log, T),
            line("s1", "SessionEnd", log, T + 1),
        ]);
        see(&projects, &studio);
        assert_eq!(projects.list().len(), 1);
        assert_eq!(projects.remove(remove, T + 2).unwrap(), []);
        // The ended session is still listed in History, and older than the removal.
        see(&projects, &studio);
        assert_eq!(projects.list(), []);
        studio.replay(&line("s2", "SessionStart", log, T + 3));
        see(&projects, &studio);
        assert_eq!(projects.list().len(), 1);
    }
}

#[test]
fn a_saved_project_whose_folder_is_gone_is_listed_as_gone_and_removable() {
    let data = tempfile::tempdir().unwrap();
    let repo = data.path().join("pokedex");
    std::fs::create_dir(&repo).unwrap();
    let repo = repo.display().to_string();
    let projects = Projects::at(data.path().join(FILE));
    let studio = Studio::replayed(&[line("s1", "SessionStart", &repo, T)]);
    see(&projects, &studio);
    std::fs::remove_dir(&repo).unwrap();
    let listed = projects.list();
    assert_eq!(
        listed,
        [Project {
            path: paths::read(&repo, false).into_owned(),
            gone: true,
            temporary: false,
        }]
    );
    assert_eq!(projects.remove(&listed[0].path, T + 1).unwrap(), []);
}

#[test]
fn a_projects_file_from_earlier_builds_a_list_of_paths_is_read_as_the_saved_list() {
    let data = tempfile::tempdir().unwrap();
    let file = data.path().join(FILE);
    let original = serde_json::json!(["/w/falinks", "/w/Falinks", r"/w/back\slash", r"c:\Repo"]);
    std::fs::write(&file, original.to_string()).unwrap();
    let projects = Projects::at(file.clone());
    let paths = |listed: Vec<Project>| listed.into_iter().map(|p| p.path).collect::<Vec<_>>();
    let mut expected = vec!["/w/falinks", "/w/Falinks", r"/w/back\slash", "C:/Repo"];
    assert_eq!(paths(projects.list()), expected);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        original.to_string()
    );
    // A write keeps them, in the new format.
    let studio = Studio::replayed(&[line("s1", "SessionStart", "/w/pokedex", T)]);
    see(&projects, &studio);
    expected.push("/w/pokedex");
    assert_eq!(paths(Projects::at(file).list()), expected);
}

#[test]
fn a_session_s_project_is_saved_not_the_folders_it_moves_to() {
    let data = tempfile::tempdir().unwrap();
    let native = data.path().display().to_string();
    let expected = paths::read(&native, false);
    for (repo, expected) in [
        (native.as_str(), expected.as_ref()),
        (r"c:\plotkeeper-test\repo", "C:/plotkeeper-test/repo"),
    ] {
        let store = tempfile::tempdir().unwrap();
        let projects = Projects::at(store.path().join(FILE));
        let studio = Studio::replayed(&[
            line("s1", "SessionStart", repo, T),
            line("s1", "UserPromptSubmit", &format!("{repo}/ui"), T + 1),
        ]);
        see(&projects, &studio);
        let paths: Vec<String> = projects.list().into_iter().map(|p| p.path).collect();
        assert_eq!(paths, [expected]);
    }
}

#[test]
fn a_session_in_a_temporary_folder_is_not_saved() {
    let data = tempfile::tempdir().unwrap();
    let scratch = data.path().join("tmp/scratch").display().to_string();
    let repo = data.path().join("repo").display().to_string();
    for (temp, scratch, repo) in [
        (data.path().join("tmp"), scratch.as_str(), repo.as_str()),
        (
            PathBuf::from(r"c:\Temp"),
            "C:/TEMP/scratch",
            "C:/Temporary/repo",
        ),
    ] {
        let store = tempfile::tempdir().unwrap();
        let file = store.path().join(FILE);
        let projects = Projects {
            temporary: vec![read_path(&temp)],
            ..Projects::at(file.clone())
        };
        let studio = Studio::replayed(&[
            line("s1", "SessionStart", scratch, T),
            line("s2", "SessionStart", repo, T),
        ]);
        see(&projects, &studio);
        let paths: Vec<String> = Projects::at(file)
            .list()
            .into_iter()
            .map(|p| p.path)
            .collect();
        assert_eq!(paths, [paths::read(repo, false)]);
    }
}

#[cfg(windows)]
#[test]
fn registration_skips_a_git_repository_under_windows_temp() {
    let data = tempfile::tempdir().unwrap();
    git_init(data.path());
    let git_root = studio_test_support::git(data.path(), &["rev-parse", "--show-toplevel"]);
    let projects = Projects::beside(&data.path().join("events.jsonl"));
    assert_eq!(projects.register(&git_root).unwrap(), None);
    assert!(projects.list().is_empty());
    assert!(is_temporary(data.path()));
}

#[test]
fn a_saved_temporary_project_is_reported_temporary_and_stays_in_the_file() {
    let data = tempfile::tempdir().unwrap();
    let trial = data.path().join("tmp/trial");
    std::fs::create_dir_all(&trial).unwrap();
    let trial = trial.display().to_string();
    let repo = data.path().display().to_string();
    let file = data.path().join(FILE);
    let text = serde_json::json!({ "projects": [trial, repo], "removed": {} }).to_string();
    std::fs::write(&file, &text).unwrap();
    let projects = Projects {
        temporary: vec![read_path(&data.path().join("tmp"))],
        ..Projects::at(file.clone())
    };
    let listed = [
        Project {
            path: paths::read(&trial, false).into_owned(),
            gone: false,
            temporary: true,
        },
        Project {
            path: paths::read(&repo, false).into_owned(),
            gone: false,
            temporary: false,
        },
    ];
    assert_eq!(projects.list(), listed);
    // A session in it changes nothing: the file is not rewritten, so it leaves only through Remove project.
    let studio = Studio::replayed(&[line("s1", "SessionStart", &trial, T)]);
    assert!(!projects.see(&Seen::of(&studio.sessions())).unwrap());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    assert_eq!(projects.remove(&trial, T + 1).unwrap(), listed[1..]);
}

#[test]
fn the_saved_list_in_the_data_folder_marks_the_system_s_temporary_folders() {
    let data = tempfile::tempdir().unwrap();
    let log = data.path().join("events.jsonl");
    std::fs::write(
        log.with_file_name(FILE),
        r#"["/private/tmp/tmp.x1", "/tmp/trial", "/var/folders/ab/T/scratch", "/private/var/folders/ab/T/repo", "/tmpfiles", "/w/plotkeeper"]"#,
    )
    .unwrap();
    let temporary: Vec<bool> = Projects::beside(&log)
        .list()
        .into_iter()
        .map(|p| p.temporary)
        .collect();
    assert_eq!(temporary, [true, true, true, true, false, false]);
}

/// A session in a subfolder of a saved repository, and one in a removed repository, look up their folder's project on every
/// pass; one in a folder git fails on, too. Each folder's lookup runs `git` once in the server's life (#1082).
// Unix only: the fake `git` is found on a `PATH` of `:`-joined folders.
#[cfg(unix)]
#[test]
fn a_folders_project_is_looked_up_in_git_once_whatever_git_answered() {
    use studio_test_support::fake::{Behaviour, calls, fake};
    let data = tempfile::tempdir().unwrap();
    let repo = data.path().canonicalize().unwrap().join("repo");
    let sub = repo.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let (repo, sub) = (repo.display().to_string(), sub.display().to_string());
    let answered = Behaviour {
        stdout: format!("{repo}\n"),
        record: true,
        ..Behaviour::default()
    };
    let failed = Behaviour {
        code: 128,
        stderr: "fatal: not a git repository".into(),
        record: true,
        ..Behaviour::default()
    };
    // The project the first lookup saves, which Daniel then removes: a session older than the removal looks it up on every pass.
    for (row, behaviour, saved) in [("answered", answered, &repo), ("failed", failed, &sub)] {
        let bin = tempfile::tempdir().unwrap();
        let git = fake(bin.path(), "git", &behaviour);
        // SAFETY: nextest runs each test in a process of its own, and this test starts no thread.
        unsafe { std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.path().display())) };
        let projects = Projects::at(data.path().join(format!("{row}.json")));
        let seen = || {
            vec![Seen {
                project: sub.clone(),
                last_event_at: T,
            }]
        };
        assert!(
            projects.see(&seen()).unwrap(),
            "{row}: the first pass saves"
        );
        projects.remove(saved, T + 1).unwrap();
        for _ in 0..3 {
            assert!(!projects.see(&seen()).unwrap(), "{row}: stays removed");
        }
        assert_eq!(calls(&git).len(), 1, "{row}: git ran once per folder");
    }
}

fn git_init(folder: &Path) {
    std::fs::create_dir_all(folder).unwrap();
    studio_test_support::git(folder, &["init", "-q"]);
}

#[test]
fn registration_and_a_logged_session_share_one_saved_project() {
    use studio_test_support::fake::{Behaviour, fake};
    let data = tempfile::tempdir().unwrap();
    fake(
        data.path(),
        "git",
        &Behaviour {
            stdout: "c:\\Repo\n".into(),
            ..Behaviour::default()
        },
    );
    // SAFETY: nextest runs this test in its own process, and it starts no threads.
    unsafe { std::env::set_var("PATH", data.path()) };
    let file = data.path().join(FILE);
    let projects = Projects::at(file.clone());
    let folder = data.path().to_str().unwrap();
    assert_eq!(
        projects.register(folder).unwrap().as_deref(),
        Some("C:/Repo")
    );
    let projects = Projects::at(file);
    let studio = Studio::replayed(&[line("s1", "SessionStart", "C:/repo", T)]);
    assert!(!projects.see(&Seen::of(&studio.sessions())).unwrap());
    assert_eq!(projects.list().len(), 1);
    assert_eq!(projects.list()[0].path, "C:/Repo");
}

// @law: projects-leave-only-by-remove
// A build before #692 saved the folder a session started in, so a subfolder of a repository was a project of its own.
#[test]
fn start_up_replaces_a_saved_folder_inside_a_repository_by_its_project() {
    let data = tempfile::tempdir().unwrap();
    let base = data.path().canonicalize().unwrap();
    let path = |p: &str| read_path(&base.join(p));
    git_init(&base.join("repo"));
    std::fs::create_dir_all(base.join("repo/ui/deep")).unwrap();
    git_init(&base.join("repo/vendor/inner"));
    git_init(&base.join("other"));
    std::fs::create_dir_all(base.join("other/sub")).unwrap();
    std::fs::create_dir_all(base.join("plain/with-repo")).unwrap();
    git_init(&base.join("plain/with-repo"));
    std::fs::create_dir_all(base.join("repo/.claude/worktrees/task")).unwrap();
    git_init(&base.join("scratch/trial"));
    std::fs::create_dir_all(base.join("scratch/trial/ui")).unwrap();

    // (case, saved, kept in order)
    let rows = [
        (
            "a subfolder goes, its repository stays where it joined",
            vec![path("repo"), path("repo/ui")],
            vec![path("repo")],
        ),
        (
            "a subfolder saved before its repository takes the repository's place",
            vec![path("repo/ui/deep"), path("other")],
            vec![path("repo"), path("other")],
        ),
        (
            "two subfolders of one repository are one project",
            vec![path("other/sub"), path("other"), path("other/sub")],
            vec![path("other")],
        ),
        (
            "a repository inside another is its own project",
            vec![path("repo"), path("repo/vendor/inner")],
            vec![path("repo"), path("repo/vendor/inner")],
        ),
        (
            "a folder in no repository stays, with the repositories under it",
            vec![path("plain"), path("plain/with-repo")],
            vec![path("plain"), path("plain/with-repo")],
        ),
        (
            "a task's worktree folder is its main checkout's",
            vec![path("repo/.claude/worktrees/task")],
            vec![path("repo")],
        ),
        (
            "a subfolder of a temporary repository stays as it was saved",
            vec![path("scratch/trial/ui")],
            vec![path("scratch/trial/ui")],
        ),
        (
            "a deleted subfolder of a repository goes too",
            vec![path("repo/deleted/x")],
            vec![path("repo")],
        ),
        (
            "a folder that is gone from a place with no repository stays",
            vec!["/w/falinks/apps/studio".to_string()],
            vec!["/w/falinks/apps/studio".to_string()],
        ),
    ];
    for (case, saved, kept) in rows {
        let file = data.path().join(FILE);
        std::fs::write(&file, serde_json::to_string(&saved).unwrap()).unwrap();
        let projects = Projects {
            temporary: vec![read_path(&base.join("scratch"))],
            ..Projects::at(file.clone())
        };
        let changed = projects.tidy().unwrap();
        let listed = |p: &Projects| p.list().into_iter().map(|p| p.path).collect::<Vec<_>>();
        assert_eq!(listed(&projects), kept, "{case}");
        assert_eq!(changed, saved != kept, "{case}");
        // The file holds the tidied list, so a restart reads it back and tidies nothing.
        let again = Projects {
            temporary: vec![read_path(&base.join("scratch"))],
            ..Projects::at(file)
        };
        assert_eq!(listed(&again), kept, "{case}");
        assert!(!again.tidy().unwrap(), "{case}");
    }
}

// @law: projects-leave-only-by-remove
#[test]
fn a_subfolder_never_brings_back_a_removed_repository_and_a_session_in_one_joins_as_the_repository()
{
    let data = tempfile::tempdir().unwrap();
    let base = data.path().canonicalize().unwrap();
    let repo = base.join("repo");
    git_init(&repo);
    std::fs::create_dir_all(repo.join("ui")).unwrap();
    let (repo, ui) = (read_path(&repo), read_path(&repo.join("ui")));
    let projects = Projects::at(base.join(FILE));
    let paths = |p: &Projects| p.list().into_iter().map(|p| p.path).collect::<Vec<_>>();

    // Daniel removed the repository; its subfolder, saved by an earlier build, goes with it.
    std::fs::write(
        base.join(FILE),
        serde_json::json!({ "projects": [ui], "removed": { repo.clone(): T } }).to_string(),
    )
    .unwrap();
    assert!(projects.tidy().unwrap());
    assert_eq!(paths(&projects), Vec::<String>::new());

    // A session whose git lookup failed has the subfolder for its project (as `Studio::replayed` has, with no lookup): it joins as
    // the repository, once a session is active after the removal.
    let studio = Studio::replayed(&[line("s1", "SessionStart", &ui, T + 1)]);
    see(&projects, &studio);
    assert_eq!(paths(&projects), std::slice::from_ref(&repo));
    // The next refresh adds nothing, and the next start tidies nothing.
    see(&projects, &studio);
    assert_eq!(paths(&projects), std::slice::from_ref(&repo));
    assert!(!projects.tidy().unwrap());
}
