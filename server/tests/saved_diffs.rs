//! The clean-up of the saved diffs, through the page's commands and the read loop: what a deletion takes and leaves, which
//! turns save none after it, and when the page asks. Every repository is a temporary one of its own.

mod isolated_home;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use studio_server::{App, Follower, Sink, api};
use studio_test_support::{Behaviour, fake::fake_by_args, git, repo_in};
use studio_understanding::{CardStore, Effects, FakeWriter, RiskNotes, millis};

const TURNS: &str = "refs/plotkeeper/turns";

#[derive(Default)]
struct FakeSink(Mutex<Vec<(String, Value)>>);

impl Sink for FakeSink {
    fn emit(&self, name: &str, payload: Value) {
        self.0.lock().unwrap().push((name.into(), payload));
    }
    fn focused(&self) -> bool {
        false
    }
    fn replayed(&self) {}
}

struct NoEffects;

impl Effects for NoEffects {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}
}

struct NoPage;

impl api::Page for NoPage {
    fn focus(&self, _: bool) {}
}

/// A file, with its added and removed lines.
type Counted = (String, Option<u64>, Option<u64>);

/// A plotkeeper started on the event log `log`, with its read loop, which a test moves pass by pass.
struct Running {
    app: Arc<App>,
    sink: Arc<FakeSink>,
    follower: Follower,
}

impl Running {
    fn start(log: &Path) -> Self {
        let cards = Arc::new(Mutex::new(CardStore::open_beside(log).unwrap()));
        let notes = Arc::new(Mutex::new(RiskNotes::open_beside(log).unwrap()));
        let writer = Arc::new(FakeWriter);
        let app = App::open_with(log, cards, notes, writer, Arc::new(NoEffects)).unwrap();
        let sink = Arc::new(FakeSink::default());
        app.events.set(sink.clone());
        let app = Arc::new(app);
        let follower = Follower::start(&app, log);
        Running {
            app,
            sink,
            follower,
        }
    }

    fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        api::call(&self.app, &NoPage, name, args).map_err(|e| match e {
            api::Failure::Failed(why) => why,
            other => panic!("{name}: {other:?}"),
        })
    }

    /// `ask` and `found`, as the page reads them for `project`.
    fn asks(&self, project: &Path) -> (bool, bool) {
        let state = self.call("saved_diffs", json!({ "project": project }));
        let state = state.unwrap();
        (
            state["ask"].as_bool().unwrap(),
            state["found"].as_bool().unwrap(),
        )
    }

    /// The projects of the `saved-diffs` events sent since the last look.
    fn told(&self) -> Vec<Value> {
        let events = std::mem::take(&mut *self.sink.0.lock().unwrap());
        let told = events.into_iter().filter(|(name, _)| name == "saved-diffs");
        told.map(|(_, project)| project).collect()
    }

    /// Each file of `session`'s one turn, with its added and removed lines.
    fn files(&self, session: &str) -> Option<Vec<Counted>> {
        let session = self.app.core().session(session)?.clone();
        let files = session.turns[0].files.clone()?.files.into_iter();
        Some(files.map(|f| (f.path, f.added, f.removed)).collect())
    }
}

/// An event log in a data folder of an earlier version, which this one started on, and a folder for repositories.
fn machine() -> (tempfile::TempDir, PathBuf) {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("data/events");
    fs::create_dir_all(&log).unwrap();
    fs::write(studio_hook::state_file(&log), "").unwrap();
    studio_server::saved_diffs::CleanUp::beside(&log)
        .mark()
        .unwrap();
    (dir, log)
}

/// A new repository `name` under `base`, spelled as `git` spells it on every platform.
fn repository(base: &Path, name: &str) -> PathBuf {
    repo_in(base, name);
    git(&base.join(name), &["rev-parse", "--show-toplevel"]).into()
}

/// A linked worktree of `repo` under `base`, spelled as `git` spells it.
fn worktree(base: &Path, repo: &Path) -> PathBuf {
    let linked = base.join("linked");
    git(repo, &["worktree", "add", "-q", linked.to_str().unwrap()]);
    git(&linked, &["rev-parse", "--show-toplevel"]).into()
}

/// The start of `session`'s one turn at `at`, with `repo`'s tree as the hook records it.
fn prompt(log: &Path, session: &str, repo: &Path, at: u64) {
    say(
        log,
        session,
        repo,
        at,
        "UserPromptSubmit",
        "studio_turn_start",
    );
}

/// The end of that turn at `at`, in which it wrote `<session>.txt`, two lines.
fn stop(log: &Path, session: &str, repo: &Path, at: u64) {
    fs::write(repo.join(format!("{session}.txt")), "one\ntwo\n").unwrap();
    say(log, session, repo, at, "Stop", "studio_turn_end");
}

fn say(log: &Path, session: &str, repo: &Path, at: u64, name: &str, side: &str) {
    let (root, tree) = studio_hook::record_tree(repo).unwrap();
    let mut line = json!({
        "session_id": session, "cwd": root, "hook_event_name": name, "prompt": "Go.",
        "prompt_id": format!("{session}-turn"), "studio_received_ms": at,
    });
    line[side] = json!({ root: tree });
    studio_server::append_to(log, &[line]).unwrap();
}

/// The sessions with a saved diff in `repo`.
fn saved(repo: &Path) -> BTreeSet<String> {
    let refs = git(repo, &["for-each-ref", "--format=%(refname)", TURNS]);
    let session = |name: &str| {
        name[TURNS.len() + 1..]
            .split('/')
            .next()
            .unwrap()
            .to_owned()
    };
    refs.lines().map(session).collect()
}

/// Everything of `repo` a deletion must leave: its status and its other refs, then its index and its files.
fn rest(repo: &Path) -> (Vec<String>, Vec<(PathBuf, Vec<u8>)>) {
    let status = git(repo, &["status", "--porcelain=v2", "--branch"]);
    let refs = git(repo, &["show-ref", "--head"]);
    let others = refs.lines().filter(|r| !r.contains(&format!(" {TURNS}/")));
    let lines = status.lines().chain(others).map(str::to_owned).collect();
    let files = fs::read_dir(repo)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    let files = files.chain([repo.join(".git/index"), repo.join(".git/HEAD")]);
    let mut files: Vec<_> = (files.filter(|path| path.is_file()))
        .map(|path| (path.clone(), fs::read(&path).unwrap()))
        .collect();
    files.sort();
    (lines, files)
}

#[test]
fn a_yes_deletes_every_saved_diff_and_touches_nothing_else() {
    let (dir, log) = machine();
    let repo = repository(dir.path(), "repo");
    for name in ["kept.txt", "staged.txt", "changed.txt"] {
        fs::write(repo.join(name), "one\n").unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "Files"]);
    fs::write(repo.join("staged.txt"), "two\n").unwrap();
    git(&repo, &["add", "."]);
    fs::write(repo.join("changed.txt"), "two\n").unwrap();
    git(&repo, &["tag", "v1"]);
    git(&repo, &["branch", "other"]);
    for name in ["refs/plotkeeper/other", "refs/plotkeeper/turns-other/x"] {
        git(&repo, &["update-ref", name, "HEAD"]);
    }
    let now = millis();
    prompt(&log, "s1", &repo, now - 9_000);
    stop(&log, "s1", &repo, now - 8_000);
    let mut running = Running::start(&log);
    running.follower.pass();
    // One of a session this plotkeeper never read.
    git(
        &repo,
        &["update-ref", &format!("{TURNS}/s0/0/x-end"), "HEAD^{tree}"],
    );
    git(&repo, &["pack-refs", "--all"]);
    git(
        &repo,
        &["update-ref", &format!("{TURNS}/s0/1/x-end"), "HEAD^{tree}"],
    );
    assert_eq!(saved(&repo), ["s0", "s1"].map(String::from).into());
    assert_eq!(running.asks(&repo), (true, true));
    let before = rest(&repo);
    let files = running.files("s1");
    assert_eq!(files, Some(vec![("s1.txt".into(), Some(2), Some(0))]));
    running.told();

    let args = json!({ "project": repo });
    assert_eq!(running.call("delete_saved_diffs", args), Ok(Value::Null));

    assert_eq!(saved(&repo), BTreeSet::new());
    assert!(rest(&repo) == before, "{before:?}");
    assert_eq!(running.told(), [json!(repo)]);
    assert_eq!(running.asks(&repo), (false, false));
    assert_eq!(running.files("s1"), files);
    let mut again = Running::start(&log);
    again.follower.pass();
    assert_eq!(again.files("s1"), files, "after a restart");
    assert_eq!(saved(&repo), BTreeSet::new());
}

/// Whether plotkeeper goes on or restarts after the press, only a turn begun after it is saved.
#[test]
fn a_deleted_diff_stays_deleted_and_a_turn_begun_after_the_press_is_saved() {
    for restarts in [false, true] {
        let (dir, log) = machine();
        let repo = repository(dir.path(), "repo");
        let linked = worktree(dir.path(), &repo);
        let now = millis();
        let mut running = Running::start(&log);
        running.follower.pass();
        prompt(&log, "running", &repo, now - 9_000);
        prompt(&log, "running-linked", &linked, now - 9_000);
        prompt(&log, "ended", &repo, now - 8_000);
        stop(&log, "ended", &repo, now - 7_000);
        running.follower.pass();
        assert_eq!(saved(&repo), ["ended".to_owned()].into());
        // Ended before the press, and read only after it.
        prompt(&log, "due", &repo, now - 6_000);
        stop(&log, "due", &repo, now - 5_000);

        let args = json!({ "project": repo });
        running.call("delete_saved_diffs", args).unwrap();

        let id = running.app.core().session("ended").unwrap().turns[0]
            .id
            .clone();
        let mut summary = studio_core::SummaryRequest {
            session_id: "ended".into(),
            id: id.unwrap(),
            ..Default::default()
        };
        running.app.writing.ruled_out_due(&mut summary, true);
        let hunk = &summary.facts.files[0].hunk;
        assert!(hunk.contains("+two"), "the later summary's facts: {hunk}");
        assert_eq!(saved(&repo), BTreeSet::new(), "a later summary");

        if restarts {
            running = Running::start(&log);
        }
        let kept = fs::read_to_string(log.with_file_name("saved-diffs.json")).unwrap();
        let kept: Value = serde_json::from_str(&kept).unwrap();
        let common = repo.join(".git").canonicalize().unwrap();
        let deleted = &kept["repositories"][common.to_str().unwrap()]["deleted_at"];
        let deleted = deleted.as_u64().unwrap();
        assert!((now..=millis()).contains(&deleted));
        stop(&log, "running", &repo, deleted + 1);
        stop(&log, "running-linked", &linked, deleted + 1);
        for (session, folder, began) in [
            ("same-ms", &repo, deleted),
            ("after", &repo, deleted + 1),
            ("after-linked", &linked, deleted + 1),
        ] {
            prompt(&log, session, folder, began);
            stop(&log, session, folder, deleted + 2);
        }
        // A turn diffed while it ran is diffed again 5 seconds later.
        let until = Instant::now() + Duration::from_secs(20);
        for session in [
            "due",
            "running",
            "running-linked",
            "same-ms",
            "after",
            "after-linked",
        ] {
            let own = (format!("{session}.txt"), Some(2), Some(0));
            while !running.files(session).is_some_and(|f| f.contains(&own)) {
                assert!(Instant::now() < until, "{session} has no files");
                running.follower.pass();
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        assert_eq!(
            saved(&repo),
            ["after", "after-linked"].map(String::from).into()
        );
        // The question was answered, and the button still finds these.
        assert_eq!(running.asks(&repo), (false, true));
    }
}

#[test]
fn a_repository_is_asked_once_from_any_of_its_worktrees() {
    let (dir, log) = machine();
    let repo = repository(dir.path(), "repo");
    let other = repository(dir.path(), "other");
    let linked = worktree(dir.path(), &repo);
    let running = Running::start(&log);
    assert_eq!(running.asks(&repo), (false, false), "none saved");
    for repo in [&repo, &other] {
        git(
            repo,
            &["update-ref", &format!("{TURNS}/s/0/x-end"), "HEAD^{tree}"],
        );
    }
    for folder in [&repo, &linked, &other] {
        assert_eq!(running.asks(folder), (true, true), "{folder:?}");
    }

    let args = json!({ "project": linked });
    assert_eq!(
        running.call("keep_saved_diffs", args.clone()),
        Ok(Value::Null)
    );

    assert_eq!(running.told(), [json!(linked)]);
    for running in [running, Running::start(&log)] {
        for folder in [&repo, &linked] {
            assert_eq!(running.asks(folder), (false, true), "{folder:?}");
        }
        assert_eq!(running.asks(&other), (true, true));
    }
    let running = Running::start(&log);
    running.call("delete_saved_diffs", args).unwrap();
    assert_eq!(saved(&repo), BTreeSet::new(), "a yes after the no");
    assert_eq!(running.asks(&repo), (false, false));
    assert_eq!(saved(&other).len(), 1);
}

#[test]
fn a_folder_that_is_no_repository_has_nothing_to_ask_or_delete() {
    let (dir, log) = machine();
    let plain = dir.path().join("plain");
    fs::create_dir(&plain).unwrap();
    let hollow = dir.path().join("hollow");
    fs::create_dir_all(hollow.join(".git")).unwrap();
    let main = repository(dir.path(), "main");
    let orphan = worktree(dir.path(), &main);
    fs::remove_dir_all(main).unwrap();
    // A folder that is not absolute would be looked up from plotkeeper's own, here a repository with a saved diff.
    let here = repository(dir.path(), "here");
    git(
        &here,
        &["update-ref", &format!("{TURNS}/s/0/x-end"), "HEAD^{tree}"],
    );
    std::env::set_current_dir(&here).unwrap();

    let running = Running::start(&log);
    let gone = dir.path().join("gone");
    for folder in [
        &gone,
        &plain,
        &hollow,
        &orphan,
        Path::new(""),
        Path::new("."),
    ] {
        assert_eq!(running.asks(folder), (false, false), "{folder:?}");
        for press in ["delete_saved_diffs", "keep_saved_diffs"] {
            let refused = running.call(press, json!({ "project": folder }));
            let why = format!("{} is not a Git repository", folder.display());
            assert_eq!(refused, Err(why), "{press}");
        }
    }
    assert_eq!(running.told(), Vec::<Value>::new());
    assert_eq!(saved(&here).len(), 1);
}

/// Puts a `git` of the test's own first on `PATH`, in `bin`, whose deletion of refs does what `deletes` makes of the real one.
fn git_that_deletes(bin: &Path, deletes: impl FnOnce(Behaviour) -> Behaviour) {
    let path = std::env::var_os("PATH").unwrap();
    let name = format!("git{}", std::env::consts::EXE_SUFFIX);
    let real = std::env::split_paths(&path).map(|folder| folder.join(&name));
    let today = Behaviour {
        real: real.into_iter().find(|git| git.is_file()),
        ..Behaviour::default()
    };
    let deletion: &[&str] = &["update-ref", "--no-deref", "-z", "--stdin"];
    let deletes = deletes(today.clone());
    fake_by_args(bin, "git", &today, &[(deletion, deletes)]);
    let folders = [bin.to_owned()].into_iter();
    let folders = folders.chain(std::env::split_paths(&path));
    // SAFETY: nextest runs each test in its own process, before any other thread starts.
    unsafe { std::env::set_var("PATH", std::env::join_paths(folders).unwrap()) };
}

/// A `git` that holds the deletion, and then leaves the refs, stands for a stop between the two.
#[test]
fn a_repository_whose_deletion_was_stopped_is_asked_again_until_it_is_answered() {
    let bin = tempfile::tempdir().unwrap();
    let (dir, log) = machine();
    let repo = repository(dir.path(), "repo");
    git(
        &repo,
        &["update-ref", &format!("{TURNS}/s/0/x-end"), "HEAD^{tree}"],
    );
    let held = dir.path().join("held");
    fs::write(&held, "").unwrap();
    let deletes = dir.path().join("deletes");
    git_that_deletes(bin.path(), |_| Behaviour {
        hold_while: Some(held.clone()),
        write: Some((deletes.display().to_string(), String::new())),
        ..Behaviour::default()
    });
    let answers = log.with_file_name("saved-diffs.json");
    let running = Running::start(&log);
    let args = json!({ "project": repo });
    let press = |during: &dyn Fn()| {
        std::thread::scope(|threads| {
            let press =
                threads.spawn(|| Running::start(&log).call("delete_saved_diffs", args.clone()));
            let until = Instant::now() + Duration::from_secs(20);
            // The file is read only once git runs: Windows refuses to replace a file that is being read, and the press would fail.
            while !deletes.exists() {
                assert!(Instant::now() < until, "git deletes nothing");
                std::thread::sleep(Duration::from_millis(20));
            }
            fs::remove_file(&deletes).unwrap();
            let stopped = fs::read_to_string(&answers).unwrap();
            assert!(stopped.contains("unfinished"), "{stopped}");
            during();
            fs::remove_file(&held).unwrap();
            (press.join().unwrap(), stopped)
        })
    };
    // A folder in the file's place, which no write replaces: the diffs are gone all the same.
    let aside = answers.with_extension("aside");
    let (pressed, _) = press(&|| {
        fs::rename(&answers, &aside).unwrap();
        fs::create_dir_all(answers.join("in the way")).unwrap();
    });
    assert_eq!(pressed, Ok(Value::Null), "the last write failed");
    fs::remove_dir_all(&answers).unwrap();
    fs::rename(&aside, &answers).unwrap();
    assert_eq!(running.asks(&repo), (true, true), "the mark stays");
    let keep = running.call("keep_saved_diffs", args.clone());
    assert_eq!(keep, Ok(Value::Null));

    fs::write(&held, "").unwrap();
    let (pressed, stopped) = press(&|| {});
    assert_eq!(pressed, Ok(Value::Null));
    assert_eq!(running.asks(&repo), (false, true), "it ended");
    let ended = fs::read_to_string(&answers).unwrap();
    for (answer, earlier_version) in [("keep_saved_diffs", true), ("delete_saved_diffs", false)] {
        let mut stopped: Value = serde_json::from_str(&stopped).unwrap();
        stopped["earlier_version"] = earlier_version.into();
        fs::write(&answers, stopped.to_string()).unwrap();
        let running = Running::start(&log);
        assert_eq!(running.asks(&repo), (true, true), "before {answer}");
        running.call(answer, args.clone()).unwrap();
        assert_eq!(running.asks(&repo), (false, true), "after {answer}");
        // The deletion's time stays, so that a turn from before it is still not saved.
        let kept = fs::read_to_string(&answers).unwrap();
        assert!(kept.contains("deleted_at"), "{kept}");
    }
    // An older version's file has no mark.
    assert!(!ended.contains("unfinished"), "{ended}");
}

#[test]
fn a_press_that_fails_deletes_and_remembers_nothing_and_the_next_one_works() {
    let bin = tempfile::tempdir().unwrap();
    let (dir, log) = machine();
    let repo = repository(dir.path(), "repo");
    let (moving, still) = (format!("{TURNS}/s/0/x-end"), format!("{TURNS}/s/0/x-start"));
    let commit = git(&repo, &["rev-parse", "HEAD"]);
    for name in [&moving, &still] {
        git(&repo, &["update-ref", name, "HEAD^{tree}"]);
    }
    // A `git` whose deletion finds that another program has just moved one of the listed refs.
    git_that_deletes(bin.path(), |today| Behaviour {
        write: Some((moving.clone(), format!("{commit}\n"))),
        ..today
    });

    let running = Running::start(&log);
    let args = json!({ "project": repo });
    let press = || running.call("delete_saved_diffs", args.clone());
    // A ref that Git itself can't lock is Git's own reason.
    let lock = repo.join(format!(".git/{still}.lock"));
    fs::write(&lock, "").unwrap();
    git(&repo, &["update-ref", &moving, &commit]);
    let refused = press().unwrap_err();
    assert!(refused.contains("cannot lock ref"), "{refused}");
    fs::remove_file(lock).unwrap();
    assert_eq!(running.asks(&repo), (true, true));
    git(&repo, &["update-ref", &moving, "HEAD^{tree}"]);

    let words = "A diff was being saved just now, so nothing was deleted. Press again.";
    assert_eq!(press(), Err(words.into()));
    assert_eq!(git(&repo, &["rev-parse", &moving]), commit);
    git(&repo, &["rev-parse", "--verify", &still]);
    assert_eq!(running.asks(&repo), (true, true));
    assert_eq!(running.told(), Vec::<Value>::new());

    assert_eq!(press(), Ok(Value::Null));
    assert_eq!(saved(&repo), BTreeSet::new());
    assert_eq!(running.told(), [json!(repo)]);
}

#[test]
fn with_answers_that_do_not_read_no_diff_is_saved_and_the_page_hears_why() {
    let (dir, log) = machine();
    let repo = repository(dir.path(), "repo");
    fs::write(log.with_file_name("saved-diffs.json"), "{ \"repos").unwrap();
    let now = millis();
    prompt(&log, "s1", &repo, now - 9_000);
    stop(&log, "s1", &repo, now - 8_000);
    let mut running = Running::start(&log);
    running.follower.pass();
    assert!(running.files("s1").is_some());
    assert_eq!(saved(&repo), BTreeSet::new());
    for name in ["saved_diffs", "delete_saved_diffs", "keep_saved_diffs"] {
        let why = running.call(name, json!({ "project": repo })).unwrap_err();
        assert!(why.contains("saved-diffs.json could not be read"), "{why}");
    }
}
