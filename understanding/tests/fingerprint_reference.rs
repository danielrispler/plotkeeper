//! Seam 2 again (danielrispler/plotkeeper#1521, Testing Decisions): the fingerprint, which compares hashes and reuses
//! them, against a plain reference that keeps and compares whole contents, over random histories of real repositories.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant, SystemTime},
};
use studio_core::{Base, Change, Purpose};
use studio_understanding::Fingerprints;

/// The rule before the hashes, with no size limit: what it kept of a worktree, each listed file's whole content by its
/// path. A file that is gone is an empty one.
struct Kept {
    head: Option<String>,
    files: BTreeMap<String, Vec<u8>>,
    /// The lines of `HEAD`'s reflog.
    moves: usize,
}

#[derive(Default)]
struct Reference(Option<Kept>);

impl Reference {
    fn look(&mut self, root: &Path, purpose: Purpose) -> Option<Change> {
        let head = text(root, &["rev-parse", "-q", "--verify", "HEAD"]);
        let list = [
            "status",
            "--porcelain",
            "-z",
            "--untracked-files=all",
            "--no-renames",
        ];
        let status = text(root, &list).unwrap_or_default();
        let listed = status.split('\0').filter_map(|entry| entry.get(3..));
        let files = listed.map(|path| {
            (
                path.to_owned(),
                fs::read(root.join(path)).unwrap_or_default(),
            )
        });
        let now = Kept {
            head,
            files: files.collect(),
            moves: reflog(root).len(),
        };
        let found = self.0.as_ref().and_then(|was| compare(root, was, &now));
        let head_moved = match &found {
            Some(change) => change.head != change.base.head,
            None => self.0.as_ref().is_none_or(|was| was.head != now.head),
        };
        if purpose != Purpose::Commit || head_moved {
            self.0 = Some(now);
        }
        found
    }
}

fn reflog(root: &Path) -> Vec<String> {
    let log = fs::read_to_string(root.join(".git/logs/HEAD")).unwrap_or_default();
    log.lines().map(str::to_owned).collect()
}

/// The change from `was` to `now`: of the agent's own commits, of a conflicted merge's resolution, and of the files.
fn compare(root: &Path, was: &Kept, now: &Kept) -> Option<Change> {
    let mut start = was.head.as_deref();
    let mut changed = false;
    let mut moved = BTreeSet::new();
    let log = reflog(root);
    // A `HEAD` that is back where it was moved no base.
    let since = if was.head == now.head {
        log.len()
    } else {
        was.moves
    };
    for line in &log[since..] {
        let (who, subject) = line.split_once('\t').unwrap_or((line, ""));
        let shas: Vec<&str> = who.split(' ').take(2).collect();
        let own = ["commit:", "commit (amend):", "commit (initial):"];
        if own.iter().any(|own| subject.starts_with(own)) {
            continue;
        }
        let before = Some(shas[0]);
        changed |= paths(root, start, before)
            .iter()
            .any(|path| blob(root, start, path) != blob(root, before, path));
        if subject.starts_with("commit (merge):") {
            let resolution = ["show", "--remerge-diff", "--format=", shas[1]];
            changed |= text(root, &resolution).is_some();
        }
        start = Some(shas[1]);
        moved = paths(root, was.head.as_deref(), start);
    }
    let committed = paths(root, start, now.head.as_deref());
    let listed = was.files.keys().chain(now.files.keys()).cloned();
    for path in listed.chain(committed) {
        let kept = was.files.get(&path).filter(|_| !moved.contains(&path));
        let before = kept.cloned().unwrap_or_else(|| blob(root, start, &path));
        changed |= before != fs::read(root.join(&path)).unwrap_or_default();
    }
    let files = was.files.keys().cloned().collect();
    let base = Base {
        head: start.map(str::to_owned),
        files,
    };
    let head = now.head.clone();
    changed.then_some(Change { base, head })
}

/// The files that differ between two commits.
fn paths(root: &Path, from: Option<&str>, to: Option<&str>) -> BTreeSet<String> {
    let (Some(from), Some(to)) = (from, to) else {
        return BTreeSet::new();
    };
    let names = ["diff", "--name-only", "-z", "--no-renames", from, to];
    let names = text(root, &names).unwrap_or_default();
    let names = names.split('\0').filter(|path| !path.is_empty());
    names.map(str::to_owned).collect()
}

/// The content of `path` in commit `sha`, read by a `git` of its own.
fn blob(root: &Path, sha: Option<&str>, path: &str) -> Vec<u8> {
    let Some(sha) = sha else { return Vec::new() };
    git(root, &["show", &format!("{sha}:{path}")]).unwrap_or_default()
}

/// `git`'s output, or `None` when it fails, as an operation that does not apply does.
fn git(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let mut command = Command::new("git");
    command.args(["-c", "user.name=Studio", "-c", "user.email=s@example.com"]);
    command.args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"]);
    command.args(["-c", "core.editor=true"]).args(args);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_NOSYSTEM", "1").current_dir(root);
    let output = command.output().unwrap();
    output.status.success().then_some(output.stdout)
}

/// `git`'s output as text; `None` when it fails or prints nothing.
fn text(root: &Path, args: &[&str]) -> Option<String> {
    let text = String::from_utf8(git(root, args)?).unwrap();
    Some(text.trim_end_matches('\n').to_owned()).filter(|text| !text.is_empty())
}

/// A xorshift generator, so a seed names one run.
struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % end
    }
}

/// The files the operations write; the last is over 1 MiB.
const FILES: usize = 6;

fn file(root: &Path, n: usize) -> PathBuf {
    root.join(format!("f{n}.txt"))
}

/// A content that no other call gives, of `file`'s own size so that a rewrite keeps it.
fn content(n: usize, id: usize) -> String {
    let rows = if n == FILES - 1 { 200_000 } else { 1 };
    format!("{}{id:08}\n", "a row\n".repeat(rows))
}

/// Commits every file as it is.
fn commit(root: &Path) {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "Own"]);
}

/// Merges `branch`, with `resolve` to end a conflict, and says how it went: "merge" when it made no merge commit.
fn merge(root: &Path, branch: &str, resolve: impl FnOnce()) -> &'static str {
    let before = reflog(root).len();
    if git(root, &["merge", "-q", "--no-edit", branch]).is_none() {
        resolve();
    }
    match reflog(root).get(before) {
        Some(line) if line.contains("\tcommit (merge):") => "conflicted merge",
        Some(line) if line.contains("Merge made by") => "clean merge",
        _ => "merge",
    }
}

/// Does one random operation in `root`, and says which. `id` numbers it, for its content.
fn operate(root: &Path, random: &mut Random, id: usize) -> &'static str {
    let n = random.below(FILES);
    let path = file(root, n);
    let run = |args: &[&str]| git(root, args).is_some();
    // Leaves no operation half done: a conflict is resolved and committed, or given up.
    let resolve = |random: &mut Random, name: &str| {
        if random.below(2) == 0 {
            fs::write(&path, content(n, id)).unwrap();
            run(&["add", "-A"]);
            if run(&[name, "--continue"]) {
                return;
            }
        }
        run(&[name, "--abort"]);
    };
    let branch = if random.below(2) == 0 { "main" } else { "side" };
    match random.below(20) {
        0 | 1 => {
            fs::write(&path, content(n, id)).unwrap();
            "edit"
        }
        // The size and the time it had: only its change time tells it was written.
        2..=6 => {
            let Ok(modified) = fs::metadata(&path).and_then(|meta| meta.modified()) else {
                return "edit nothing";
            };
            fs::write(&path, content(n, id)).unwrap();
            let file = fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(modified).unwrap();
            "edit with its time put back"
        }
        7 => {
            if let Ok(file) = fs::File::options().write(true).open(&path) {
                file.set_modified(SystemTime::now()).unwrap();
            }
            "touch"
        }
        8 => {
            fs::remove_file(&path).ok();
            "delete"
        }
        9 | 10 => {
            commit(root);
            "commit"
        }
        11 => {
            // An amended first commit would leave the branches unrelated, and every later merge refused.
            if run(&["rev-parse", "-q", "--verify", "HEAD~1"]) {
                run(&["commit", "-qa", "--amend", "--no-edit"]);
            }
            "amend"
        }
        12 => {
            let how = ["--hard", "--mixed", "--soft"][random.below(3)];
            run(&["reset", "-q", how, "HEAD~1"]);
            "reset"
        }
        13 | 14 => {
            run(&["checkout", "-q", branch]);
            "checkout"
        }
        15 | 16 => {
            // Else git refuses to merge over the edits, or finds the branch it is on up to date.
            commit(root);
            let on = text(root, &["symbolic-ref", "--short", "HEAD"]);
            let other = if on.as_deref() == Some("main") {
                "side"
            } else {
                "main"
            };
            merge(root, other, || resolve(random, "merge"))
        }
        17 => {
            if !run(&["rebase", "-q", branch]) {
                resolve(random, "rebase");
            }
            "rebase"
        }
        18 => {
            if !run(&["cherry-pick", branch]) {
                resolve(random, "cherry-pick");
            }
            "cherry-pick"
        }
        _ => {
            run(&["stash", "-q", "-u"]);
            if random.below(3) > 0 {
                run(&["stash", "pop", "-q"]);
            }
            "stash"
        }
    }
}

/// How a run went: its looks, those that found a change, and how often each operation was done.
#[derive(Default)]
struct Ran {
    looks: usize,
    changes: usize,
    operations: BTreeMap<&'static str, usize>,
}

/// A conflicted merge, then a clean one, and then random operations from `seed` for `limit`, in a repository of its own,
/// with a look by one of two sessions after every few, by the fingerprint and by the reference.
fn run(seed: u64, limit: Duration) -> Ran {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]).unwrap();
    // The fingerprint's `git` reads the machine's config, the reference's does not.
    git(root, &["config", "core.autocrlf", "false"]).unwrap();
    for n in 0..FILES {
        fs::write(file(root, n), content(n, n)).unwrap();
    }
    git(root, &["add", "-A"]).unwrap();
    git(root, &["commit", "-qm", "Start"]).unwrap();
    git(root, &["branch", "side"]).unwrap();

    // A file system's clock ticks every 10 ms or finer here, so hashes are reused after 20 ms, not the 2 seconds that
    // would leave a short run with none.
    let session = || {
        (
            Fingerprints::with_margin(Duration::from_millis(20)),
            Reference::default(),
        )
    };
    let mut sessions = [session(), session()];
    let mut random = Random(seed);
    let mut ran = Ran::default();
    let mut look = |which: usize, purpose: Purpose, done: &[&'static str]| {
        for operation in done {
            *ran.operations.entry(operation).or_default() += 1;
        }
        let (prints, reference) = &mut sessions[which];
        let found = prints.look(root, purpose);
        ran.looks += 1;
        ran.changes += usize::from(found.is_some());
        assert_eq!(
            found,
            reference.look(root, purpose),
            "seed {seed}, look {} of session {which} for {purpose:?}, after {done:?} (the fingerprint, then the reference)",
            ran.looks
        );
    };
    let mut id = FILES;
    let mut edit = |n: usize| {
        id += 1;
        fs::write(file(root, n), content(n, id)).unwrap();
    };

    // Both merges with nothing else since the look before, however few looks a slow machine leaves for the rest.
    for (theirs, ours) in [(0, 0), (1, 2)] {
        for (branch, n) in [("side", theirs), ("main", ours)] {
            git(root, &["checkout", "-q", branch]).unwrap();
            edit(n);
            commit(root);
        }
        look(0, Purpose::TurnEnd, &[]);
        let merged = merge(root, "side", || {
            edit(ours);
            git(root, &["add", "-A"]).unwrap();
            git(root, &["commit", "-q", "--no-edit"]).unwrap();
        });
        look(0, Purpose::TurnEnd, &[merged]);
    }

    let end = Instant::now() + limit;
    while Instant::now() < end {
        let mut done = Vec::new();
        for _ in 0..random.below(4) {
            id += 1;
            done.push(operate(root, &mut random, id));
        }
        let which = random.below(2);
        let purposes = [Purpose::Base, Purpose::Commit, Purpose::TurnEnd];
        look(which, purposes[random.below(3)], &done);
    }
    ran
}

#[test]
fn random_histories_give_the_answer_and_base_of_comparing_whole_contents() {
    let limit = Duration::from_secs(8);
    let runs: Vec<_> = (1..=6)
        .map(|seed| thread::spawn(move || run(seed * 7919, limit)))
        .collect();
    let mut all = Ran::default();
    for ran in runs {
        let ran = ran.join().expect("the fingerprint and the reference agree");
        all.looks += ran.looks;
        all.changes += ran.changes;
        for (operation, times) in ran.operations {
            *all.operations.entry(operation).or_default() += times;
        }
    }
    let Ran {
        looks,
        changes,
        operations,
    } = &all;
    println!("{looks} looks, {changes} with a change, after {operations:?}");
    assert!(*changes > 0 && changes < looks, "both answers came up");
    for merge in ["conflicted merge", "clean merge"] {
        assert!(operations.contains_key(merge), "no {merge} was completed");
    }
}
