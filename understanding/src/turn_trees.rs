//! The git calls on a turn's trees (danielrispler/plotkeeper#111): the hook records a tree of each
//! worktree a turn touches, at its start and end, and these read them.
//!
//! - `numstat`: the line counts of the files that differ between two trees. A rename is one row; a
//!   binary file has no counts, nor has one whose contents are not kept (`changed_files`).
//! - `hunk`: one file's diff between two trees, which file rows, cards and the diff pane reuse.
//! - `anchor_turn`: a ref under `refs/plotkeeper/turns/` on each tree of an ended turn. The hook's trees
//!   are loose, unreferenced objects, which `git gc` prunes after two weeks (at once with
//!   `--prune=now`); a ref keeps the tree and every blob it holds, so a turn's hunks stay readable.
//! - `TurnRefs`: deletes the refs of a session deleted for good, each only while it is that session's (#1541).

use crate::fingerprint::{GIT_LIMIT, git, is_own, names, reflog};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::{Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::Duration,
};
use studio_core::{
    Facts, Numstat, RootDiff, Session, Studio, TurnDiff, TurnFiles, TurnFilesSnapshot,
    compute_turn_files,
};
use studio_hook::secrets::{STAND_IN, Secret, secret_named};
use studio_workbench::run::{self, RunError, run_until};

/// The refs' namespace.
const REFS: &str = "refs/plotkeeper/turns";

/// The most files one worktree's diff of a turn may hold; a diff of more is skipped, so a leftover
/// build directory cannot cost minutes of rename detection or fill the session list.
pub const MAX_TURN_FILES: usize = 2_000;

/// The files that differ between trees `start` and `end` of the worktree at `root`, with their
/// line counts; `None` when `git` fails, such as for a tree that was pruned.
pub fn numstat(root: &Path, start: &str, end: &str) -> Option<Vec<Numstat>> {
    let read = |renames: &str| {
        let args = [
            "diff",
            "--numstat",
            "-z",
            renames,
            "--no-ext-diff",
            start,
            end,
        ];
        Some(parse_numstat(&String::from_utf8(git(root, &args)?).ok()?))
    };
    let kept = changed_files(root, start, end)?;
    let not_kept = |path: &str| kept.get(path) == Some(&false);
    // A rename that either side's contents are not kept of is two rows, each with counts of its own if it has any.
    let (split, mut files): (Vec<_>, Vec<_>) = read("-M")?.into_iter().partition(|file| {
        (file.from.as_deref()).is_some_and(|from| not_kept(from) || not_kept(&file.path))
    });
    if !split.is_empty() {
        let halves: HashSet<_> = (split.into_iter())
            .flat_map(|file| file.from.into_iter().chain([file.path]))
            .collect();
        files.extend((read("--no-renames")?.into_iter()).filter(|f| halves.contains(&f.path)));
    }
    for file in &mut files {
        if not_kept(&file.path) {
            (file.added, file.removed, file.not_kept) = (None, None, true);
        }
    }
    Some(files)
}

/// A file that differs between two trees, as `git diff --raw` gives it.
struct Row<'a> {
    path: &'a str,
    status: &'a str,
    /// The objects of its two sides, all zeros for none.
    older: &'a str,
    newer: &'a str,
    secret: bool,
}

/// The files that differ between trees `start` and `end`, no two paired as a rename, each with whether its contents are
/// kept. Those of a secret-named file are not. Nor are those of a file that may hold the same text under another name: a
/// deleted one where a secret-named one came or changed, a new one where one went, and one whose newer side has the size of
/// a secret-named file's older text, or its older side that of a newer one, whichever line ends either has. Older versions
/// recorded the text of such files, so this goes by the names and not only by the stand-ins.
/// A limit: a file moved over or away and then edited in the same turn has another size, so its lines can show.
fn changed_files(root: &Path, start: &str, end: &str) -> Option<HashMap<String, bool>> {
    let args = [
        "diff",
        "--raw",
        "--no-abbrev",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        start,
        end,
    ];
    let out = String::from_utf8(git(root, &args)?).ok()?;
    let mut fields = out.split('\0').filter(|f| !f.is_empty());
    let mut rows = Vec::new();
    // `:mode mode id id status NUL path NUL`
    while let (Some(change), Some(path)) = (fields.next(), fields.next()) {
        let [_, _, older, newer, status] = change.split(' ').collect::<Vec<_>>()[..] else {
            return None;
        };
        rows.push(Row {
            path,
            status,
            older,
            newer,
            secret: secret_named(path).is_some(),
        });
    }
    let ids = |secret: bool| {
        let rows = rows.iter().filter(move |row| row.secret == secret);
        rows.flat_map(|row| [row.older, row.newer])
    };
    // Of each file with a secret name, one that turns out to be none included.
    let named = texts(root, ids(true))?;
    let may_show: Vec<(&str, &str)> = (rows.iter())
        .filter(|row| secret_named(row.path) == Some(Secret::UntilCommitted) && row.status != "A")
        .filter(|row| !named.get(row.newer).is_some_and(|text| text.stands_in))
        .map(|row| (row.path, row.older))
        .collect();
    let shows = committed(root, &may_show);
    for row in &mut rows {
        row.secret &= !shows.contains(row.path);
    }
    let came = rows.iter().any(|row| row.secret && row.status != "D");
    let went = rows.iter().any(|row| row.secret && row.status == "D");
    let secret_sizes = |side: for<'r> fn(&Row<'r>) -> &'r str| -> HashSet<u64> {
        let sides = rows.iter().filter(|row| row.secret).map(side);
        let sizes = sides.filter_map(|id| Some(named.get(id)?.size));
        sizes.filter(|size| *size > 0).collect()
    };
    let older_texts = secret_sizes(|row| row.older);
    let newer_texts = secret_sizes(|row| row.newer);
    let ordinary = || rows.iter().filter(|row| !row.secret);
    let sizes = if older_texts.is_empty() && newer_texts.is_empty() {
        HashMap::new()
    } else {
        sizes(root, ordinary().flat_map(|row| [row.older, row.newer]))?
    };
    // A text of `size` bytes has at most that many line ends, each a byte longer or shorter on the other side.
    let near = |id: &&str, secret: &HashSet<u64>| {
        let size = sizes.get(*id).copied().unwrap_or_default();
        let mut others = secret.iter().filter(|other| **other != size);
        size > 0 && others.any(|other| *other <= 2 * size && size <= 2 * other)
    };
    let near = ordinary().flat_map(|row| {
        let newer = Some(row.newer).filter(|id| near(id, &older_texts));
        let older = Some(row.older).filter(|id| near(id, &newer_texts));
        newer.into_iter().chain(older)
    });
    let read = texts(root, near)?;
    let as_long = |id: &str, secret: &HashSet<u64>| {
        let written = read.get(id).map_or([0; 2], |text| text.other_sizes);
        let size = sizes.get(id).copied().unwrap_or_default();
        written
            .iter()
            .chain([&size])
            .any(|size| secret.contains(size))
    };
    let kept = rows.iter().map(|row| {
        let moved = came && row.status == "D"
            || went && row.status == "A"
            || as_long(row.newer, &older_texts)
            || as_long(row.older, &newer_texts);
        (row.path.to_owned(), !row.secret && !moved)
    });
    Some(kept.collect())
}

/// `ids`, a line each, as `git cat-file` reads them, with no line for a side that has no object.
fn listed<'a>(ids: impl Iterator<Item = &'a str>) -> String {
    ids.filter(|id| id.bytes().any(|b| b != b'0'))
        .fold(String::new(), |ids, id| ids + id + "\n")
}

/// The size of each object in `ids`; a missing one has none.
fn sizes<'a>(root: &Path, ids: impl Iterator<Item = &'a str>) -> Option<HashMap<String, u64>> {
    let ids = listed(ids);
    if ids.is_empty() {
        return Some(HashMap::new());
    }
    let mut command = run::git(root);
    command.args(["cat-file", "--batch-check"]);
    let out = run::run_until_with_input(&mut command, ids.as_bytes(), GIT_LIMIT).ok()?;
    let out = String::from_utf8(out.stdout).ok()?;
    // `id type size`; a missing object's line ends in no size.
    let size = |line: &str| {
        let (id, rest) = line.split_once(' ')?;
        Some((id.to_owned(), rest.rsplit(' ').next()?.parse().ok()?))
    };
    Some(out.lines().filter_map(size).collect())
}

/// What is read of a blob's text.
struct Text {
    /// Its size, or the size of the text it stands for.
    size: u64,
    stands_in: bool,
    /// Its size with each line end as LF, and as CRLF: `core.autocrlf` and `.gitattributes` have Git store other line ends
    /// than the file has.
    other_sizes: [u64; 2],
}

/// The text of each blob in `ids`; a missing one has none.
fn texts<'a>(root: &Path, ids: impl Iterator<Item = &'a str>) -> Option<HashMap<String, Text>> {
    let mut texts = HashMap::new();
    let ids = listed(ids);
    if ids.is_empty() {
        return Some(texts);
    }
    let mut command = run::git(root);
    command.args(["cat-file", "--batch"]);
    let out = run::run_until_with_input(&mut command, ids.as_bytes(), GIT_LIMIT).ok()?;
    let mut rest = &out.stdout[..];
    // `id type size`, the text and a line break; a missing object's line ends in no size.
    while let Some(end) = rest.iter().position(|b| *b == b'\n') {
        let header = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 1..];
        let mut fields = header.split(' ');
        let (id, size) = (fields.next()?, fields.nth(1).and_then(|s| s.parse().ok()));
        let Some(size) = size else { continue };
        let text = rest.get(..usize::try_from(size).ok()?)?;
        rest = rest.get(text.len() + 1..)?;
        let lines = text.iter().filter(|b| **b == b'\n').count() as u64;
        let returns = text.windows(2).filter(|pair| pair == b"\r\n").count() as u64;
        let text = Text {
            size: stood_for(text).unwrap_or(size),
            stands_in: text.starts_with(STAND_IN.as_bytes()),
            other_sizes: [size - returns, size - returns + lines],
        };
        texts.insert(id.to_owned(), text);
    }
    Some(texts)
}

/// The size of the text that `text` stands for, when it is a stand-in.
fn stood_for(text: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(text).ok()?;
    let rest = text.strip_prefix(STAND_IN)?.strip_prefix("\nsize ")?;
    rest.lines().next()?.parse().ok()
}

/// How many paths one `git` is asked about, so that its command line fits every platform.
const PATHS: usize = 50;

/// The paths among `files`, each with an object, whose object is a version of that file that `HEAD` or another commit of a
/// branch or a tag has.
fn committed<'a>(root: &Path, files: &[(&'a str, &str)]) -> HashSet<&'a str> {
    let mut found: HashSet<&str> = HashSet::new();
    for files in files.chunks(PATHS) {
        let paths = files.iter().map(|(path, _)| *path);
        let head = ["--literal-pathspecs", "ls-tree", "-z", "HEAD", "--"];
        let args: Vec<&str> = head.into_iter().chain(paths).collect();
        let out = git(root, &args).unwrap_or_default();
        let out = String::from_utf8_lossy(&out);
        // `mode type id TAB path NUL`
        let entries = out.split('\0').filter_map(|entry| entry.split_once('\t'));
        let now: HashSet<_> = (entries)
            .filter_map(|(entry, path)| Some((path, entry.rsplit(' ').next()?)))
            .collect();
        let (known, rest): (Vec<_>, Vec<_>) = files.iter().partition(|file| now.contains(*file));
        found.extend(known.into_iter().map(|(path, _)| path));
        if rest.is_empty() {
            continue;
        }
        let finds = rest.iter().map(|(_, id)| format!("--find-object={id}"));
        let finds: Vec<String> = finds.collect();
        let log = [
            "--literal-pathspecs",
            "log",
            "--root",
            "--format=",
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "-z",
            "--branches",
            "--tags",
            "--remotes",
        ];
        let args: Vec<&str> = (log.into_iter())
            .chain(finds.iter().map(String::as_str))
            .chain(["HEAD", "--"])
            .chain(rest.iter().map(|(path, _)| *path))
            .collect();
        let out = git(root, &args).unwrap_or_default();
        let out = String::from_utf8_lossy(&out);
        let mut fields = out.split('\0').filter(|f| !f.is_empty());
        while let (Some(change), Some(path)) = (fields.next(), fields.next()) {
            let ids: Vec<_> = change.split(' ').skip(2).take(2).collect();
            let file = rest.iter().find(|(asked, _)| *asked == path);
            found.extend(
                file.filter(|(_, id)| ids.contains(id))
                    .map(|(path, _)| *path),
            );
        }
    }
    found
}

/// How a hunk starts that says a file's contents are not kept, before its path. No `git diff` starts so.
pub(crate) const NOT_KEPT: &str = "Contents not kept: ";

/// How many files differ between trees `start` and `end`, counted with no rename detection, which
/// is what costs on a large diff; `None` when `git` fails.
fn changed(root: &Path, start: &str, end: &str) -> Option<usize> {
    let args = [
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        start,
        end,
    ];
    Some(git(root, &args)?.iter().filter(|b| **b == 0).count())
}

/// Parses `--numstat -z`: `added TAB removed TAB path NUL`, and for a rename an empty path, then
/// the old path and the new one, each ending in NUL.
pub fn parse_numstat(out: &str) -> Vec<Numstat> {
    let mut fields = out.split('\0').filter(|f| !f.is_empty());
    let mut files = Vec::new();
    while let Some(record) = fields.next() {
        let mut parts = record.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (added, removed) = (added.parse().ok(), removed.parse().ok());
        let (path, from) = match path {
            "" => match (fields.next(), fields.next()) {
                (Some(from), Some(to)) => (to.to_owned(), Some(from.to_owned())),
                _ => continue,
            },
            path => (path.to_owned(), None),
        };
        files.push(Numstat {
            path,
            from,
            added,
            removed,
            not_kept: false,
        });
    }
    files
}

/// `path`'s diff between trees `start` and `end`, as `git diff` shows it, with no other file's; `from` is a renamed
/// file's old path. `None` when `git` fails; empty when the file is the same in both. One line for a file whose contents are
/// not kept.
pub fn hunk(root: &Path, start: &str, end: &str, path: &str, from: Option<&str>) -> Option<String> {
    hunk_of(
        root,
        (start, end),
        path,
        from,
        &changed_files(root, start, end)?,
    )
}

/// [`hunk`] of a file among `kept`, the changed files between the trees `start` and `end`, which a turn's hunks share.
fn hunk_of(
    root: &Path,
    (start, end): (&str, &str),
    path: &str,
    from: Option<&str>,
    kept: &HashMap<String, bool>,
) -> Option<String> {
    let asked: Vec<&str> = from.into_iter().chain([path]).collect();
    if asked.iter().any(|path| kept.get(*path) == Some(&false)) {
        // One line whatever the path, as the check passes no other.
        let path = path.replace('\n', "\\n");
        return Some(format!("{NOT_KEPT}{path}\n"));
    }
    if !kept.contains_key(path) {
        return Some(String::new());
    }
    let mut args = vec![
        "diff",
        "-M",
        "--no-ext-diff",
        "--no-color",
        start,
        end,
        "--",
    ];
    // `git` takes a path for a folder's files too, and a file may have been one, or be one now.
    let within = |file: &str| {
        let mut asked = asked.iter().filter_map(|path| file.strip_prefix(path));
        asked.any(|rest| rest.starts_with('/'))
    };
    let named = asked.iter().map(|path| format!(":(literal){path}"));
    let others = kept.keys().filter(|file| within(file));
    let specs: Vec<String> = named
        .chain(others.map(|file| format!(":(exclude,literal){file}")))
        .collect();
    args.extend(specs.iter().map(String::as_str));
    String::from_utf8(git(root, &args)?).ok()
}

/// How many lines of a hunk the rail shows.
const SHOWN: usize = 40;

/// A file's hunk as the rail shows it: the first `SHOWN` lines of `git diff`, how many it left out, and where the
/// first change is in the file's new text.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Hunk {
    pub text: String,
    pub left_out: usize,
    /// A binary file has a line saying so and no lines to show.
    pub binary: bool,
    /// Its contents are not kept: it is secret-named, or its text may come from such a file.
    pub not_kept: bool,
    /// The line of the first changed line in the new file; 1 when there is none.
    pub first_line: u32,
}

/// Shapes a file's `git diff` for the rail; `all` (the diff pane) keeps every line.
pub fn hunk_view(diff: &str, all: bool) -> Hunk {
    let shown = if all { usize::MAX } else { SHOWN };
    let lines: Vec<&str> = diff.lines().collect();
    let binary = lines.iter().any(|l| l.starts_with("Binary files "));
    let not_kept = diff.starts_with(NOT_KEPT);
    if binary || not_kept {
        return Hunk {
            text: String::new(),
            left_out: 0,
            binary,
            not_kept,
            first_line: 1,
        };
    }
    Hunk {
        text: lines
            .iter()
            .take(shown)
            .fold(String::new(), |t, l| t + l + "\n"),
        left_out: lines.len().saturating_sub(shown),
        binary,
        not_kept,
        first_line: first_changed(&lines),
    }
}

/// The new file's line of the first `+` or `-` line after the first `@@ -a,b +c,d @@`.
fn first_changed(lines: &[&str]) -> u32 {
    let Some(at) = lines.iter().position(|l| l.starts_with("@@")) else {
        return 1;
    };
    let start = lines[at]
        .split_whitespace()
        .find_map(|f| f.strip_prefix('+'))
        .and_then(|f| f.split(',').next())
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(1);
    let context = lines[at + 1..]
        .iter()
        .take_while(|l| !l.starts_with(['+', '-']))
        .count();
    start.max(1) + context as u32
}

/// The hunk of `path` between a turn's trees, whole when `all`: `end` is `None` while the turn runs, then the worktree's tree now.
pub fn turn_hunk(
    root: &Path,
    start: &str,
    end: Option<&str>,
    path: &str,
    from: Option<&str>,
    all: bool,
) -> Option<Hunk> {
    let now;
    let end = match end {
        Some(end) => end,
        None => {
            now = studio_hook::record_tree(root)?.1;
            &now
        }
    };
    hunk(root, start, end, path, from).map(|diff| hunk_view(&diff, all))
}

/// Keeps `tree` of the worktree at `root` from `git gc`, under `session`'s turn `turn`; `side` is
/// `start` or `end`.
pub fn anchor(root: &Path, session: &str, turn: usize, side: &str, tree: &str) -> Option<()> {
    git(
        root,
        &["update-ref", &ref_name(root, session, turn, side), tree],
    )
    .map(drop)
}

fn ref_name(root: &Path, session: &str, turn: usize, side: &str) -> String {
    format!("{REFS}/{session}/{turn}/{:08x}-{side}", hash(root))
}

/// A ref `anchor` makes: its name, and the tree it keeps.
pub type TurnRef = (String, String);

/// The refs that `anchor` makes for the turns of `session`, each with the worktree root its tree is of. They follow from the
/// trees the session recorded, so one may not have been made yet, or was made with a tree that a later line replaced.
pub fn turn_refs(session: &Session) -> impl Iterator<Item = (&str, TurnRef)> {
    let id = &session.agent.id;
    let safe = studio_hook::answer::is_file_safe(id);
    let turns = session.turns.iter().enumerate().filter(move |_| safe);
    turns.flat_map(move |(turn, recorded)| {
        recorded.trees.iter().flat_map(move |(root, (start, end))| {
            let sides = [("start", Some(start)), ("end", end.as_ref())];
            sides.into_iter().filter_map(move |(side, tree)| {
                let name = ref_name(Path::new(root), id, turn, side);
                Some((root.as_str(), (name, tree?.clone())))
            })
        })
    })
}

/// Saves the trees of the ended turn `ask` from `git gc`, in each of its worktrees `saves` says yes to.
/// Only the read loop's pass over an ended turn calls it, so nothing that reads a turn brings back a deleted ref. A turn of a
/// session that was deleted for good since saves none; one that began after the deletion, of the session resumed, does.
pub fn anchor_turn(state: &Mutex<Studio>, ask: &TurnDiff, saves: impl Fn(&Path) -> bool) {
    if !ask.ended || !studio_hook::answer::is_file_safe(&ask.session_id) {
        return;
    }
    let (began, _) = ask.window;
    let stays = || {
        let core = state.lock().unwrap();
        (core.erased().get(&ask.session_id)).is_none_or(|at| began > *at)
    };
    for trees in &ask.trees {
        let root = Path::new(&trees.root);
        let Some(end) = trees.end.as_ref().filter(|_| saves(root)) else {
            continue;
        };
        // Said before it looks, so a deletion either waits for these refs or is seen here (`anchors_made`).
        let _making = Anchoring::of(&ask.session_id);
        if !stays() {
            return;
        }
        for (side, tree) in [("start", &trees.start), ("end", end)] {
            anchor(root, &ask.session_id, ask.turn, side, tree);
        }
    }
}

/// The Git folder that the checkout at `root` shares with every other worktree of its repository, or `None` when `root`
/// is no checkout. It is read from the files, so the read loop can ask without starting `git`.
pub fn shared_git_folder(root: &Path) -> Option<PathBuf> {
    // A relative one would be looked up from the program's own folder.
    if !root.is_absolute() {
        return None;
    }
    let mut git = root.join(".git");
    if !git.is_dir() {
        // A linked worktree's, or a submodule's: a file that names its Git folder.
        let text = fs::read_to_string(&git).ok()?;
        git = root.join(
            text.strip_prefix("gitdir: ")?
                .trim_end_matches(['\r', '\n']),
        );
    }
    match fs::read_to_string(git.join("commondir")) {
        Ok(shared) => git.push(shared.trim_end_matches(['\r', '\n'])),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    git.join("HEAD").symlink_metadata().ok()?;
    git.canonicalize().ok()
}

/// The shared Git directory of a checkout with saved turn diffs. Linked worktrees share one set of refs.
#[derive(PartialEq)]
pub struct SavedDiffs {
    common: PathBuf,
    deletes: Vec<u8>,
}

fn refs_command(dir: &Path) -> Command {
    let mut command = run::git(dir);
    command
        .env_remove("GIT_DIR")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_NAMESPACE")
        .args(["-c", "core.hooksPath=/dev/null"]);
    command
}

const REFS_LIMIT: Duration = Duration::from_secs(30);

/// Whether `path` is there, asked for at most [`REFS_LIMIT`]: on a mount whose server is gone the system may never answer.
pub fn is_there(path: PathBuf) -> Result<bool, String> {
    let (send, said) = mpsc::channel();
    thread::spawn(move || send.send(path.try_exists()).ok());
    let Ok(there) = said.recv_timeout(REFS_LIMIT) else {
        return Err(format!("no answer within {} s", REFS_LIMIT.as_secs()));
    };
    there.map_err(|e| e.to_string())
}

/// The Git directory that the checkout at `root` shares with its repository's other worktrees; `None` when `root` is no checkout.
fn common_dir(root: &Path) -> Result<Option<PathBuf>, String> {
    if !is_there(root.join(".git"))? {
        return Ok(None);
    }
    let dir = run_until(
        refs_command(root).args([
            "--git-dir=.git",
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
        ]),
        REFS_LIMIT,
    )
    .map_err(|e| e.to_string())?;
    let dir = String::from_utf8(dir.stdout).map_err(|e| e.to_string())?;
    Ok(Some(PathBuf::from(dir.trim_end_matches(['\r', '\n']))))
}

/// The refs that `patterns` name in the Git directory `common`, a line of `format` each.
fn refs_listed(common: &Path, format: &str, patterns: &[&str]) -> Result<Output, String> {
    let format = format!("--format={format}");
    let mut command = refs_command(common);
    command
        .args(["--git-dir=.", "for-each-ref", &format])
        .args(patterns);
    run_until(&mut command, REFS_LIMIT).map_err(|e| e.to_string())
}

/// Runs the `git update-ref` commands `input` in the Git directory `common`, all of them or none. It never follows a symbolic ref.
fn update(common: &Path, input: &[u8]) -> Result<(), RunError> {
    run::run_until_with_input(
        refs_command(common).args(["--git-dir=.", "update-ref", "--no-deref", "-z", "--stdin"]),
        input,
        REFS_LIMIT,
    )
    .map(drop)
}

impl SavedDiffs {
    /// Look only in this checkout. A plain project folder may have no Git repository.
    pub fn find(root: &Path) -> Result<Option<Self>, String> {
        let Some(common) = common_dir(root)? else {
            return Ok(None);
        };
        let refs = refs_listed(&common, "%(refname) %(objectname)", &[&format!("{REFS}/")])?;
        // Git can exit successfully while warning that it skipped a broken ref.
        if !refs.stderr.is_empty() {
            return Err(String::from_utf8_lossy(&refs.stderr).trim().to_owned());
        }
        let mut deletes = Vec::new();
        for line in refs.stdout.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            let space = line
                .iter()
                .position(|b| *b == b' ')
                .ok_or("invalid Git ref")?;
            let name = &line[..space];
            if name.starts_with(REFS.as_bytes()) && name.get(REFS.len()) == Some(&b'/') {
                deletes.extend_from_slice(b"delete ");
                deletes.extend_from_slice(name);
                deletes.push(0);
                deletes.extend_from_slice(&line[space + 1..]);
                deletes.push(0);
            }
        }
        Ok((!deletes.is_empty()).then_some(Self { common, deletes }))
    }

    /// Delete just the refs found before consent, in one transaction. Never follow a symbolic
    /// ref to a branch, and refuse the transaction if a tree has since changed.
    pub fn delete(&self) -> Result<(), RunError> {
        update(&self.common, &self.deletes)
    }

    /// The repository identity across worktrees.
    pub fn repository(&self) -> &Path {
        &self.common
    }
}

/// The repository of a session deleted for good (#1541), whose refs under `REFS` go one by one, each by the tree it was made with.
pub struct TurnRefs {
    common: PathBuf,
}

/// How often a transaction that a ref changed under is tried with what is left.
const TRIES: usize = 3;

impl TurnRefs {
    /// The repository of the checkout at `root`; `None` when there is none, or no absolute path, which would be another folder's.
    pub fn at(root: &Path) -> Result<Option<Self>, String> {
        if !root.is_absolute() {
            return Ok(None);
        }
        Ok(common_dir(root)?.map(|common| TurnRefs { common }))
    }

    /// Its identity across worktrees.
    pub fn repository(&self) -> &Path {
        &self.common
    }

    /// Whether it has a ref with the name of one of `refs`, whatever its tree.
    pub fn has_any(&self, refs: &BTreeSet<TurnRef>) -> Result<bool, String> {
        let (here, _) = self.read(refs)?;
        Ok(refs.iter().any(|(name, _)| here.contains_key(name)))
    }

    /// Deletes each of `refs` that points to its tree, in one transaction, but those that `recorded` holds: the session's agent
    /// resumed it, and a new turn has the same ref. One that points elsewhere or is a symbolic ref is not the deleted session's:
    /// it stays, and is no error. An error says why some may be left.
    ///
    /// No lock keeps a new turn from recording one of them between the first `recorded` and the delete, so it is asked again
    /// after it, and what it holds then is made again. A turn is recorded before its refs are made, so one that is not in that
    /// second answer makes its refs after the delete.
    pub fn delete(
        &self,
        refs: &BTreeSet<TurnRef>,
        mut recorded: impl FnMut() -> Result<BTreeSet<TurnRef>, String>,
    ) -> Result<(), String> {
        let kept = recorded()?;
        // A damaged file could name any ref.
        let ours = |name: &str| name.strip_prefix(REFS).is_some_and(|n| n.starts_with('/'));
        let old: BTreeSet<TurnRef> = (refs.difference(&kept))
            .filter(|(name, _)| ours(name))
            .cloned()
            .collect();
        let mut tries = 0;
        let (deleted, unread) = loop {
            let (here, unread) = self.read(&old)?;
            let points = |(name, tree): &&TurnRef| here.get(name) == Some(tree);
            let there: Vec<&TurnRef> = old.iter().filter(points).collect();
            if there.is_empty() {
                break (there, unread);
            }
            let deletes: String = (there.iter())
                .map(|(name, tree)| format!("delete {name}\0{tree}\0"))
                .collect();
            tries += 1;
            match update(&self.common, deletes.as_bytes()) {
                Ok(()) => break (there, unread),
                Err(why) if tries == TRIES => return Err(why.to_string()),
                Err(_) => {}
            }
        };
        if !deleted.is_empty() {
            let again = recorded();
            // What nobody can tell is put back.
            let back = |of: &&&TurnRef| again.as_ref().map_or(true, |again| again.contains(**of));
            for (name, tree) in deleted.iter().filter(back) {
                let made = update(&self.common, format!("create {name}\0{tree}\0").as_bytes());
                // Its turn may have made it by now.
                if made.is_err() && !self.read(&old)?.0.contains_key(name) {
                    made.map_err(|e| e.to_string())?;
                }
            }
            again?;
        }
        unread.map_or(Ok(()), Err)
    }

    /// The refs of the sessions that `refs` are of, by name, each with the object it points to, empty for a symbolic ref; and what
    /// git said of those it could not read.
    fn read(
        &self,
        refs: &BTreeSet<TurnRef>,
    ) -> Result<(BTreeMap<String, String>, Option<String>), String> {
        // `<REFS>/<session>/`, so that no command line grows with the turns.
        let session = |name: &str| {
            let end = name.get(REFS.len() + 1..)?.find('/')?;
            Some(name[..REFS.len() + 1 + end + 1].to_owned())
        };
        let sessions: BTreeSet<String> =
            refs.iter().filter_map(|(name, _)| session(name)).collect();
        if sessions.is_empty() {
            return Ok((BTreeMap::new(), None));
        }
        let sessions: Vec<&str> = sessions.iter().map(String::as_str).collect();
        let out = refs_listed(
            &self.common,
            "%(refname) %(objectname) %(symref)",
            &sessions,
        )?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut here = BTreeMap::new();
        for line in text.lines() {
            let mut fields = line.splitn(3, ' ');
            if let (Some(name), Some(object)) = (fields.next(), fields.next()) {
                let symbolic = fields.next().is_some_and(|to| !to.is_empty());
                let object = if symbolic { "" } else { object };
                here.insert(name.to_owned(), object.to_owned());
            }
        }
        let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        Ok((here, Some(said).filter(|said| !said.is_empty())))
    }
}

/// The sessions whose turns' refs are being made now, one entry a thread that makes some.
static ANCHORING: (Mutex<Vec<String>>, Condvar) = (Mutex::new(Vec::new()), Condvar::new());

fn anchoring() -> MutexGuard<'static, Vec<String>> {
    (ANCHORING.0.lock()).unwrap_or_else(PoisonError::into_inner)
}

/// That a thread makes refs of a session, until it is dropped.
struct Anchoring<'a>(&'a str);

impl<'a> Anchoring<'a> {
    fn of(session: &'a str) -> Self {
        anchoring().push(session.to_owned());
        Anchoring(session)
    }
}

impl Drop for Anchoring<'_> {
    fn drop(&mut self) {
        let mut sessions = anchoring();
        if let Some(at) = sessions.iter().position(|id| id == self.0) {
            sessions.swap_remove(at);
        }
        drop(sessions);
        ANCHORING.1.notify_all();
    }
}

/// Waits until no ref of `session` is being made. Called with the core unlocked once it has erased the session
/// (`Studio::erase`): from then on no turn of before the deletion makes one, as each looks there first.
pub fn anchors_made(session: &str) {
    let busy = |sessions: &mut Vec<String>| sessions.iter().any(|id| id == session);
    let done = (ANCHORING.1).wait_while(anchoring(), busy);
    drop(done.unwrap_or_else(PoisonError::into_inner));
}

/// FNV-1a of a worktree's root, so that worktrees of one repository, which share its refs, each
/// get their own.
fn hash(root: &Path) -> u32 {
    let bytes = root.as_os_str().as_encoded_bytes();
    bytes.iter().fold(0x811c_9dc5, |h, b| {
        (h ^ u32::from(*b)).wrapping_mul(0x0100_0193)
    })
}

/// The numstat of each worktree `ask` names, for the core's `set_turn_files`: `None` when none
/// could be diffed, or every one held more than `MAX_TURN_FILES` files, which `warn` hears of (with
/// no file's path). A running turn's end is the worktree's tree now. It only reads: `anchor_turn` saves an ended turn's trees.
pub fn turn_diffs(ask: &TurnDiff, warn: &mut dyn FnMut(String)) -> Option<Vec<RootDiff>> {
    let diffs: Vec<RootDiff> = ask
        .trees
        .iter()
        .filter_map(|trees| {
            let root = Path::new(&trees.root);
            let end = match &trees.end {
                Some(end) => end.clone(),
                None => studio_hook::record_tree(root)?.1,
            };
            let count = changed(root, &trees.start, &end)?;
            if count > MAX_TURN_FILES {
                warn(format!(
                    "turn {} of session {}: {count} changed files, over the cap of {MAX_TURN_FILES}; its files are skipped",
                    ask.turn, ask.session_id
                ));
                return None;
            }
            let files = numstat(root, &trees.start, &end)?;
            let moved = moved(root, ask.window);
            Some(RootDiff {
                root: trees.root.clone(),
                files,
                moved,
            })
        })
        .collect();
    (!diffs.is_empty()).then_some(diffs)
}

/// The paths that moves of `HEAD` in the worktree at `root` changed within `window`, in
/// milliseconds: a merge, a pull, a rebase, a checkout or a reset brought them in, and the agent's
/// own commits did not. The reflog dates each move (danielrispler/plotkeeper#208).
pub(crate) fn moved(root: &Path, window: (u64, u64)) -> Vec<String> {
    let log = reflog(root).and_then(|log| fs::read(log).ok());
    let log = String::from_utf8_lossy(log.as_deref().unwrap_or_default()).into_owned();
    let (since, until) = (window.0 / 1000, window.1 / 1000);
    let mut paths = Vec::new();
    for line in log.lines() {
        // `old new Name <email> seconds zone TAB subject`
        let Some((who, subject)) = line.split_once('\t') else {
            continue;
        };
        let mut parts = who.rsplit(' ');
        let at = parts.nth(1).and_then(|secs| secs.parse::<u64>().ok());
        let mut shas = who.split(' ');
        let (Some(old), Some(new), Some(at)) = (shas.next(), shas.next(), at) else {
            continue;
        };
        let unborn = old.bytes().all(|byte| byte == b'0');
        if is_own(subject) || unborn || !(since..=until).contains(&at) {
            continue;
        }
        for path in names(root, Some(old), new) {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

/// Fills the hunk of each file in `facts` from the trees `ask` names, for the turn writer.
pub fn add_hunks(ask: &TurnDiff, facts: &mut Facts) {
    // The changed files of each worktree, read once: `None` when `git` fails.
    let mut changed = HashMap::new();
    for fact in &mut facts.files {
        let file = &fact.file;
        let trees = ask.trees.iter().find(|t| t.root == file.root);
        let Some((trees, end)) = trees.and_then(|t| Some((t, t.end.as_deref()?))) else {
            continue;
        };
        let root = Path::new(&file.root);
        let kept =
            (changed.entry(&trees.root)).or_insert_with(|| changed_files(root, &trees.start, end));
        let hunk = kept.as_ref().and_then(|kept| {
            let trees = (trees.start.as_str(), end);
            hunk_of(root, trees, &file.path, file.from.as_deref(), kept)
        });
        fact.hunk = hunk.unwrap_or_default();
    }
}

/// `ask`'s worktrees diffed by `git` with the core unlocked. A turn skipped for holding too many
/// files is warned of through `warn` and settled, so no pass asks for it again.
pub fn diff_turn(
    state: &Mutex<Studio>,
    ask: &TurnDiff,
    warn: &mut dyn FnMut(String),
) -> Option<Vec<RootDiff>> {
    let mut skipped = false;
    let diffs = turn_diffs(ask, &mut |warning| {
        warn(warning);
        skipped = true;
    });
    if skipped && diffs.is_none() {
        state.lock().unwrap().settle_turn_files(ask);
    }
    diffs
}

/// The files of `ask` among `diffs`, found by `compute` with the core unlocked: the core is locked
/// only to copy out what the matching reads. `None` when git could not diff the turn.
pub fn found_files(
    state: &Mutex<Studio>,
    ask: &TurnDiff,
    diffs: Option<Vec<RootDiff>>,
    compute: impl FnOnce(&TurnFilesSnapshot, Vec<RootDiff>) -> TurnFiles,
) -> Option<TurnFiles> {
    let diffs = diffs?;
    let snapshot = state.lock().unwrap().turn_files_snapshot(ask, &diffs);
    Some(compute(&snapshot, diffs))
}

/// What the hooks and git recorded of the turn named `id`, for its summary writer
/// (danielrispler/plotkeeper#115): its files with their counts and hunks, and its checks. Empty for
/// a turn with no trees. The files are the turn's own list when that is its last: found again, they would count a stored
/// session's as the turn's.
pub fn turn_facts(state: &Mutex<Studio>, id: &str, warn: &mut dyn FnMut(String)) -> Facts {
    let core = state.lock().unwrap();
    let Some(ask) = core.summary_ask(id) else {
        return Facts::default();
    };
    let known = core.final_turn_files(&ask);
    drop(core);
    let found = known.or_else(|| {
        let diffs = diff_turn(state, &ask, warn);
        found_files(state, &ask, diffs, compute_turn_files)
    });
    let mut facts = state.lock().unwrap().facts_of(&ask, found);
    add_hunks(&ask, &mut facts);
    facts
}

#[cfg(test)]
mod tests {
    use super::{hunk_view, parse_numstat};

    #[test]
    fn a_rename_is_one_row_and_a_binary_file_has_no_counts() {
        let out = "3\t1\tsrc/a.rs\0-\t-\timg.png\0\
                   0\t0\t\0old.rs\0new.rs\0";
        let files = parse_numstat(out);
        assert_eq!(files.len(), 3);
        assert_eq!((files[0].added, files[0].removed), (Some(3), Some(1)));
        assert_eq!((files[1].added, files[1].removed), (None, None));
        assert_eq!(files[2].path, "new.rs");
        assert_eq!(files[2].from.as_deref(), Some("old.rs"));
    }

    #[test]
    fn a_hunk_is_capped_and_knows_its_first_changed_line() {
        let mut diff =
            String::from("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -9,3 +9,60 @@\n ctx\n ctx\n");
        diff.push_str(&"+new\n".repeat(55));
        let h = hunk_view(&diff, false);
        assert_eq!(h.text.lines().count(), 40);
        assert_eq!(h.left_out, 61 - 40);
        assert_eq!(h.first_line, 11);
        assert!(hunk_view("Binary files a/x and b/x differ\n", false).binary);
    }
}
