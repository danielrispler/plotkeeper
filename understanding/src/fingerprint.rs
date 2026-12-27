//! The worktree fingerprint (danielrispler/Falinks#328, module 5; danielrispler/Falinks#369, decision 10): `HEAD`, and the files `git status
//! --porcelain` lists in a worktree, with a hash of their content (danielrispler/plotkeeper#1525). The worktree changed when a file listed
//! before or now, or one a commit since changed, has other content, or now exists or is gone.
//! Ignored files are never listed, and a commit alone leaves every file's content as it was. A file
//! that is gone and an empty one count as the same. Only the agent's own commits count; a pull, a
//! rebase, a checkout, a reset or a merge moves the base instead (danielrispler/Falinks#434, decisions 12 to 14). Files
//! the operating system writes, such as `.DS_Store`, are never listed (danielrispler/Falinks#568).

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::{self, File, Metadata},
    hash::{DefaultHasher, Hasher},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::Duration,
};
use studio_core::{Base, Change, Fingerprint, Purpose, paths};

/// A worktree's `HEAD`, and the files `git status` listed, by path from the worktree's root, with
/// the hash of their content.
#[derive(Clone)]
struct Record {
    head: Option<String>,
    files: BTreeMap<String, u64>,
    /// The length in bytes of `HEAD`'s reflog, so the next change reads only the moves since.
    log: u64,
}

/// What stays the same while a file is not written: its size, modification time, change time (both in nanoseconds since
/// 1970) and inode.
type Stamp = (u64, i128, i128, u64);

/// A file's hash, and its stamp when a later look may reuse the hash while the stamp is the same.
type Hashed = (Option<Stamp>, u64);

/// How old a file's times must be when it is hashed for the hash to be reused: a file system may keep times as coarse
/// as 2 seconds, so a younger file could be written again with the same ones.
const MARGIN: Duration = Duration::from_secs(2);

/// The hashes of the files each worktree's last look listed, by the worktree's root, for every session's next look.
static HASHES: Mutex<BTreeMap<PathBuf, BTreeMap<String, Hashed>>> = Mutex::new(BTreeMap::new());

#[cfg(unix)]
fn stamp(meta: &Metadata) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt;
    let nanos = |secs: i64, nanos: i64| i128::from(secs) * 1_000_000_000 + i128::from(nanos);
    Some((
        meta.len(),
        nanos(meta.mtime(), meta.mtime_nsec()),
        nanos(meta.ctime(), meta.ctime_nsec()),
        meta.ino(),
    ))
}

/// Windows: every file is hashed at each look, since stable Rust has no change time there (rust-lang/rust#121478), and
/// an edit can keep the size and the modification time.
#[cfg(windows)]
fn stamp(_: &Metadata) -> Option<Stamp> {
    None
}

/// The hash of the file at `path`: `kept`'s when its stamp is still the file's, else of the content read now.
fn hash_file(path: &Path, kept: Option<Hashed>, margin: Duration) -> Hashed {
    // A folder, such as a nested repository's, has no content of its own.
    match fs::metadata(path) {
        Ok(meta) if meta.is_file() => hash_stamped(path, stamp(&meta), kept, margin),
        _ => (None, no_content()),
    }
}

/// [`hash_file`] of a file whose stamp is `stamp`.
fn hash_stamped(
    path: &Path,
    stamp: Option<Stamp>,
    kept: Option<Hashed>,
    margin: Duration,
) -> Hashed {
    if let Some(kept) = kept.filter(|(was, _)| was.is_some() && *was == stamp) {
        return kept;
    }
    // The clock is read before the file, so a write during the read is later than it.
    let margin = i128::try_from(margin.as_millis()).unwrap_or(i128::MAX);
    let quiet = (i128::from(studio_workbench::clock::now_ms()) - margin) * 1_000_000;
    let stamp = stamp.filter(|(_, modified, changed, _)| *modified.max(changed) < quiet);
    // Only the length it had when it was opened, so a look at a file still being written ends. What is written after that
    // changes the stamp, and with none (Windows) the next look hashes the file again anyway.
    let hashed = File::open(path).and_then(|file| {
        let len = file.metadata()?.len();
        hash(file, len)
    });
    match hashed {
        Ok(hash) => (stamp, hash),
        Err(_) => (None, no_content()),
    }
}

/// The hash of the first `len` bytes `content` reads, 64 KiB at a time.
fn hash(content: impl Read, len: u64) -> io::Result<u64> {
    let mut content = content.take(len);
    let mut hasher = DefaultHasher::new();
    let mut piece = vec![0; 64 << 10];
    loop {
        match content.read(&mut piece) {
            Ok(0) => return Ok(hasher.finish()),
            Ok(n) => hasher.write(&piece[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// The hash of an empty file, and of one that is gone.
fn no_content() -> u64 {
    DefaultHasher::new().finish()
}

/// Takes the fingerprints `looks` asks for, each in its key's own `Fingerprints` in `prints`, and
/// returns the changes they found by key, as `Studio::apply_with_changes` takes them. A key's
/// changes in several worktrees join into one, with the first one's base (danielrispler/Falinks#434, decision 10); a
/// base's change is no one's, so it is left out.
pub fn fingerprint_changes(
    looks: Vec<Fingerprint>,
    prints: &mut HashMap<String, Fingerprints>,
) -> BTreeMap<String, Change> {
    let mut changes = BTreeMap::<String, Change>::new();
    for look in looks {
        let print = prints.entry(look.key.clone()).or_default();
        let found = print.look_since(Path::new(&look.folder), look.purpose, look.began);
        let Some(found) = found.filter(|_| look.purpose != Purpose::Base) else {
            continue;
        };
        changes.entry(look.key).or_insert(found);
    }
    changes
}

/// The root of the git worktree that holds `folder`, spelled as `git` spells it (symlinks resolved, as
/// the hook's roots are), or `None` when it is in none. A folder that does not exist yet, such as a new file's, is looked up from its nearest
/// existing parent, unless that parent is a `worktrees` folder, where the folder of a removed
/// worktree was: only a listed worktree is a root (danielrispler/plotkeeper#205), as the hook's
/// rule has it.
pub fn worktree_root(folder: &str) -> Option<String> {
    let existing = Path::new(folder).ancestors().find(|p| p.is_dir())?;
    if existing != Path::new(folder) && existing.file_name().is_some_and(|n| n == "worktrees") {
        return None;
    }
    let root = git(existing, &["rev-parse", "--show-toplevel"])?;
    let root = String::from_utf8(root).ok()?;
    Some(root.trim_end().trim_end_matches('/').to_owned()).filter(|root| !root.is_empty())
}

/// `roots` without the entries that map a folder to another root than the one now holding it: a
/// folder in a removed worktree that names a listed root, or one a listed worktree has taken. An
/// entry that names a removed worktree as its own root stays (danielrispler/plotkeeper#205). `git`
/// lists each repository's worktrees once.
pub fn live_roots(roots: HashMap<String, String>) -> HashMap<String, String> {
    let mut lists: HashMap<String, Vec<String>> = HashMap::new();
    let mut roots = roots;
    roots.retain(|folder, root| {
        if !Path::new(root).join(".git").exists() {
            return true;
        }
        if !lists.contains_key(root) {
            let list = listed(Path::new(root));
            // Each worktree of the repository shares the one listing.
            let owners = list.iter().chain([&*root]);
            let owners: Vec<String> = owners.cloned().collect();
            lists.extend(owners.into_iter().map(|r| (r, list.clone())));
        }
        let list = &lists[root.as_str()];
        resolved(folder, list).as_ref() == Some(root)
    });
    roots
}

/// The roots `git worktree list` gives for the repository of the worktree at `root`.
fn listed(root: &Path) -> Vec<String> {
    let Some(out) = git(root, &["worktree", "list", "--porcelain"]) else {
        return Vec::new();
    };
    let text = String::from_utf8(out).unwrap_or_default();
    let roots = text.lines().filter_map(|l| l.strip_prefix("worktree "));
    roots.map(|r| r.trim_end_matches('/').to_owned()).collect()
}

/// The deepest of the listed `roots` that holds `folder`, looked up from its nearest existing
/// parent unless that parent is a `worktrees` folder, where the folder of a removed worktree was.
fn resolved(folder: &str, roots: &[String]) -> Option<String> {
    let existing = Path::new(folder).ancestors().find(|p| p.is_dir())?;
    if existing != Path::new(folder) && existing.file_name().is_some_and(|n| n == "worktrees") {
        return None;
    }
    let real = existing.canonicalize().ok()?;
    listed_root(real.to_str()?, roots).cloned()
}

fn listed_root<'a>(at: &str, roots: &'a [String]) -> Option<&'a String> {
    let at = paths::read(at, false);
    let holds = |r: &&String| paths::inside(&at, r).is_some();
    roots.iter().filter(holds).max_by_key(|r| r.len())
}

/// Each worktree's latest record, by the worktree's root.
pub struct Fingerprints {
    records: HashMap<PathBuf, Record>,
    /// Each folder's worktree root, once a lookup found one; a folder with none is asked again.
    roots: HashMap<PathBuf, PathBuf>,
    /// The Unix second of the first look, which a worktree made later counts from its creation
    /// (danielrispler/plotkeeper#204).
    began: Option<u64>,
    /// How old a file must be when it is hashed for its hash to be reused.
    margin: Duration,
}

impl Default for Fingerprints {
    fn default() -> Self {
        Self::with_margin(MARGIN)
    }
}

impl Fingerprints {
    /// Fingerprints that reuse a hash of a file that was `margin` old when hashed, for a test that cannot wait 2 seconds.
    pub fn with_margin(margin: Duration) -> Self {
        Self {
            records: HashMap::new(),
            roots: HashMap::new(),
            began: None,
            margin,
        }
    }

    /// Records the worktree that holds `folder` and returns its change since its previous record,
    /// which is the change's base. `None` when nothing changed, when this is the worktree's first
    /// record, or when `folder` is in no git worktree.
    pub fn take(&mut self, folder: &Path) -> Option<Change> {
        self.look(folder, Purpose::Base)
    }

    /// Like `take`, for a look with `purpose`: the record becomes the next change's base unless
    /// it is a commit check and `HEAD` stayed.
    pub fn look(&mut self, folder: &Path, purpose: Purpose) -> Option<Change> {
        self.look_since(folder, purpose, None)
    }

    /// Like `look`, for the turn or worker that began at `began` (Unix milliseconds): a worktree made
    /// before then is no one's creation to count from. Without it, the first look's time is taken.
    pub fn look_since(
        &mut self,
        folder: &Path,
        purpose: Purpose,
        since: Option<u64>,
    ) -> Option<Change> {
        let root = match self.roots.get(folder) {
            Some(root) => root.clone(),
            None => {
                let root = git(folder, &["rev-parse", "--show-toplevel"])?;
                let root = PathBuf::from(String::from_utf8(root).ok()?.trim_end());
                self.roots.insert(folder.to_owned(), root.clone());
                root
            }
        };
        let head = git(&root, &["rev-parse", "HEAD"]);
        let head = head.and_then(|sha| Some(String::from_utf8(sha).ok()?.trim_end().to_owned()));
        // Untracked files one by one rather than their folders; a rename as a deletion and an addition.
        let status = [
            "status",
            "--porcelain",
            "-z",
            "--untracked-files=all",
            "--no-renames",
        ];
        // Each entry is `XY path`, with the path from the root.
        let listed = git(&root, &status)?;
        let hashes = || HASHES.lock().unwrap_or_else(PoisonError::into_inner);
        let mut kept = hashes().remove(&root).unwrap_or_default();
        let hashed: BTreeMap<String, Hashed> = split_paths(&listed, 3)
            .map(|path| {
                let hashed = hash_file(&root.join(&path), kept.remove(&path), self.margin);
                (path, hashed)
            })
            .collect();
        let files = hashed.iter().map(|(path, (_, hash))| (path.clone(), *hash));
        let files = files.collect();
        hashes().insert(root.clone(), hashed);
        let log = reflog(&root).and_then(|log| fs::metadata(log).ok());
        let log = log.map_or(0, |meta| meta.len());
        let record = Record { head, files, log };
        let first = *self.began.get_or_insert_with(now);
        let began = since.map_or(first, |ms| ms / 1000);
        // A worktree made since the first look has no record: its base is the commit it was created at.
        let made = (!self.records.contains_key(&root))
            .then(|| created(&root).filter(|made| made.at > began))
            .flatten();
        let made = made.map(|made| Record {
            head: Some(made.commit),
            files: BTreeMap::new(),
            log: made.log,
        });
        let previous = self.records.get(&root).or(made.as_ref());
        let found = previous.and_then(|previous| change(&root, previous, &record));
        // A commit check keeps its record only when the agent committed since its base, or when
        // `HEAD` moved and nothing is left to show, so a step that only edits does not eat its card.
        let keep = purpose != Purpose::Commit
            || found.as_ref().map_or_else(
                || previous.is_none_or(|p| p.head != record.head),
                |c| c.head != c.base.head,
            );
        // A base that finds a worktree's edit since its creation keeps the creation's record, so the
        // card at the turn's or worker's end still sees the edit (danielrispler/plotkeeper#204).
        let record = match (purpose, &made, &found) {
            (Purpose::Base, Some(made), Some(_)) => made.clone(),
            _ => record,
        };
        if keep {
            self.records.insert(root, record);
        }
        found
    }
}

/// The Unix second now.
fn now() -> u64 {
    studio_workbench::clock::now_ms() / 1000
}

/// The first line of a worktree's reflog: the commit it was created at, when, and how many bytes
/// the line takes.
struct Created {
    commit: String,
    at: u64,
    log: u64,
}

/// The first line of the reflog of `HEAD` in the worktree at `root`; `None` when it has none.
fn created(root: &Path) -> Option<Created> {
    let log = fs::read_to_string(reflog(root)?).ok()?;
    let line = log.split_inclusive('\n').next()?;
    // `<sha> <sha> <name> <<email>> <seconds> <zone>`, then a tab and the subject, when it has one.
    let who = line.split('\t').next()?.trim_end();
    let commit = who.split(' ').nth(1)?.into();
    let at = who.rsplit(' ').nth(1)?.parse().ok()?;
    Some(Created {
        commit,
        at,
        log: line.len() as u64,
    })
}

/// What the `.git` of a worktree is: a main checkout's folder, or a file and its content, which names the
/// worktree's git folder.
#[derive(PartialEq)]
enum DotGit {
    Folder,
    File(Vec<u8>),
}

/// The `.git` of the worktree at `root`, or `None` when it cannot be read.
fn dot_git(root: &Path) -> Option<DotGit> {
    let path = root.join(".git");
    if path.is_dir() {
        return Some(DotGit::Folder);
    }
    fs::read(path).ok().map(DotGit::File)
}

/// Each worktree's reflog path, by its root, with the `.git` it was asked for.
static REFLOGS: Mutex<BTreeMap<PathBuf, (DotGit, PathBuf)>> = Mutex::new(BTreeMap::new());

/// The path of the reflog of `HEAD` in the worktree at `root`. `git` is asked once for as long as the worktree's
/// `.git` stays the same (danielrispler/plotkeeper#1438).
pub(crate) fn reflog(root: &Path) -> Option<PathBuf> {
    // Read before `git` runs, so a worktree replaced in between differs at the next lookup.
    let dot_git = dot_git(root);
    let reflogs = || REFLOGS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((kept, log)) = reflogs().get(root)
        && Some(kept) == dot_git.as_ref()
    {
        return Some(log.clone());
    }
    let path = git(root, &["rev-parse", "--git-path", "logs/HEAD"])?;
    let log = root.join(String::from_utf8(path).ok()?.trim_end());
    if let Some(dot_git) = dot_git {
        reflogs().insert(root.to_owned(), (dot_git, log.clone()));
    }
    Some(log)
}

/// The moves of `HEAD` in the worktree at `root` since its reflog was `from` bytes long, oldest
/// first: each one's sha before, sha after, and subject. Empty when the reflog was cut since.
fn moves(root: &Path, from: u64) -> Vec<(String, String, String)> {
    let log = reflog(root).and_then(|log| fs::read(log).ok());
    let new = log
        .as_deref()
        .and_then(|log| log.get(usize::try_from(from).ok()?..));
    let new = String::from_utf8_lossy(new.unwrap_or_default());
    let moves = new.lines().filter_map(|line| {
        let (who, subject) = line.split_once('\t')?;
        let mut shas = who.split(' ');
        let (old, new) = (shas.next()?.into(), shas.next()?.into());
        Some((old, new, subject.into()))
    });
    moves.collect()
}

/// Whether a reflog `subject` is the agent's own commit, not a move of `HEAD` that brings in other work.
pub(crate) fn is_own(subject: &str) -> bool {
    let own = ["commit:", "commit (amend):", "commit (initial):"];
    own.iter().any(|own| subject.starts_with(own))
}

/// The change in the worktree at `root` from record `previous`, its base, to `record`. Only the
/// agent's own commits count (danielrispler/Falinks#434, decisions 12 to 14): any other move of `HEAD` since the base
/// moves the base to where it left `HEAD`, keeping the change of the agent's commits before it, and
/// a conflicted merge adds its resolution.
fn change(root: &Path, previous: &Record, record: &Record) -> Option<Change> {
    let mut start = previous.head.clone();
    let mut changed = false;
    // The files the agent's commits before a move may have changed, each as the commits before and after it have it.
    let mut own: Vec<String> = Vec::new();
    let mut moved = false;
    if previous.head != record.head {
        for (old, new, subject) in moves(root, previous.log) {
            if is_own(&subject) {
                continue;
            }
            let unborn = old.bytes().all(|byte| byte == b'0');
            if !unborn && start.as_deref() != Some(&old) {
                for path in names(root, start.as_deref(), &old) {
                    own.extend([object(start.as_deref(), &path), object(Some(&old), &path)]);
                }
            }
            if subject.starts_with("commit (merge):") {
                let resolution = ["show", "--remerge-diff", "--format=", &new];
                changed |= git(root, &resolution).is_some_and(|diff| !diff.is_empty());
            }
            start = Some(new);
            moved = true;
        }
    }
    // The files whose content in `previous` is no base: those a move changed, and on an unborn base,
    // every committed file, so the first commit is all of its files.
    let touched: BTreeSet<String> = match (&start, &record.head) {
        (Some(start), _) if moved => names(root, previous.head.as_deref(), start),
        (None, Some(now)) => names(root, None, now),
        _ => Vec::new(),
    }
    .into_iter()
    .collect();
    // A file edited and committed since lists in neither record.
    let committed = match &record.head {
        Some(now) if start.as_ref() != Some(now) => names(root, start.as_deref(), now),
        _ => Vec::new(),
    };
    let listed = previous.files.keys().chain(record.files.keys());
    let paths: BTreeSet<&String> = listed.chain(&committed).collect();
    // The files with no kept hash, each as `start` has it, with its hash now.
    let mut asked: Vec<(String, u64)> = Vec::new();
    for path in paths {
        if changed {
            break;
        }
        let now = record.files.get(path).copied();
        let now = now.unwrap_or_else(|| hash_file(&root.join(path), None, MARGIN).1);
        match previous.files.get(path).filter(|_| !touched.contains(path)) {
            Some(before) => changed = *before != now,
            // A file the previous record does not list was clean then: as its `HEAD` had it.
            None => asked.push((object(start.as_deref(), path), now)),
        }
    }
    if !changed {
        let objects = own.iter().chain(asked.iter().map(|(object, _)| object));
        let hashes = hash_objects(root, &objects.map(String::as_str).collect::<Vec<_>>());
        let (own, before) = hashes.split_at(own.len());
        changed = own.chunks(2).any(|pair| pair[0] != pair[1])
            || before.iter().zip(&asked).any(|(was, (_, now))| was != now);
    }
    let base = Base {
        head: start,
        files: previous.files.keys().cloned().collect(),
    };
    let head = record.head.clone();
    changed.then_some(Change { base, head })
}

/// The paths that differ between commits, or trees, `from` and `to`; every path of `to` when `from` is `None`.
pub(crate) fn names(root: &Path, from: Option<&str>, to: &str) -> Vec<String> {
    let out = match from {
        Some(from) => git(
            root,
            &["diff", "--name-only", "-z", "--no-renames", from, to],
        ),
        None => git(root, &["ls-tree", "-r", "--name-only", "-z", to]),
    };
    out.map_or_else(Vec::new, |out| split_paths(&out, 0).collect())
}

/// How `git cat-file` is asked for the file at `path` in commit `sha`: with no commit, by an empty name, which names
/// nothing.
fn object(sha: Option<&str>, path: &str) -> String {
    sha.map_or_default(|sha| format!("{sha}:{path}"))
}

/// The hash of each of `objects`, in order. One `git` does not have, or did not give, hashes as a file that is gone.
fn hash_objects(root: &Path, objects: &[&str]) -> Vec<u64> {
    // shortcut: a path with a line break needs `-Z`, which git has from 2.42 on; before it such a file counts as gone in
    // every commit. Ask for those by blob id when someone meets it.
    let breaks = |object: &&str| object.contains(['\n', '\r']);
    let (broken, plain): (Vec<&str>, Vec<&str>) = objects.iter().partition(|object| breaks(object));
    let mut broken = hash_batch(root, &broken, true).into_iter();
    let mut plain = hash_batch(root, &plain, false).into_iter();
    let hashes = objects.iter().map(|object| {
        let of = if breaks(object) {
            &mut broken
        } else {
            &mut plain
        };
        of.next().expect("a hash for each object")
    });
    hashes.collect()
}

/// [`hash_objects`] by one `git cat-file --batch`, with `-Z` when `zero`: names that end in a zero byte, not a line break.
fn hash_batch(root: &Path, objects: &[&str], zero: bool) -> Vec<u64> {
    use studio_workbench::run::{git, run_until_streamed};
    if objects.is_empty() {
        return Vec::new();
    }
    let (format, end) = if zero {
        ("-Z", "\0")
    } else {
        ("--buffer", "\n")
    };
    let input: String = objects.iter().flat_map(|object| [object, end]).collect();
    let mut batch = Batch {
        end: end.as_bytes()[0],
        header: Vec::new(),
        object: None,
        hashes: Vec::new(),
    };
    let mut heard = |piece: &[u8]| batch.take(piece);
    let mut command = git(root);
    command.args(["cat-file", "--batch", format]);
    // A failure leaves the objects it did not give as gone.
    run_until_streamed(&mut command, input.as_bytes(), GIT_LIMIT, &mut heard).ok();
    batch.hashes.resize(objects.len(), no_content());
    batch.hashes
}

/// Reads the output of `git cat-file --batch` as it comes: for each object `<id> <type> <size>`, `end`, its content and
/// `end`, or a line that ends in no size for one that is missing.
struct Batch {
    end: u8,
    header: Vec<u8>,
    /// The object being read: how many bytes of it are left, and the hash of those before.
    object: Option<(usize, DefaultHasher)>,
    hashes: Vec<u64>,
}

impl Batch {
    fn take(&mut self, mut piece: &[u8]) {
        while !piece.is_empty() {
            if let Some((left, hasher)) = &mut self.object {
                let (content, rest) = piece.split_at(piece.len().min(*left));
                hasher.write(content);
                *left -= content.len();
                piece = rest;
                // The byte after the content is `end`.
                if !piece.is_empty() {
                    piece = &piece[1..];
                    self.hashes.push(hasher.finish());
                    self.object = None;
                }
                continue;
            }
            let at = piece.iter().position(|byte| *byte == self.end);
            self.header.extend(&piece[..at.unwrap_or(piece.len())]);
            let Some(at) = at else { return };
            piece = &piece[at + 1..];
            let header = String::from_utf8_lossy(&self.header);
            match header.rsplit(' ').next().and_then(|size| size.parse().ok()) {
                Some(size) => self.object = Some((size, DefaultHasher::new())),
                None => self.hashes.push(no_content()),
            }
            self.header.clear();
        }
    }
}

/// The paths in `git`'s `-z` output, each after `skip` bytes, without the operating system's own
/// files, which are not the agent's work (danielrispler/Falinks#568).
fn split_paths(out: &[u8], skip: usize) -> impl Iterator<Item = String> {
    let entries = out.split(|&byte| byte == 0);
    let entries = entries.filter_map(move |entry| entry.get(skip..).filter(|p| !p.is_empty()));
    let paths = entries.map(|path| String::from_utf8_lossy(path).into_owned());
    paths.filter(|path| !os_file(path))
}

/// Whether `path` is a file the operating system writes: `.DS_Store`, `._*`, `Thumbs.db`, or one
/// in `.Spotlight-V100` or `.Trashes`.
fn os_file(path: &str) -> bool {
    path.split('/').any(|part| {
        matches!(
            part,
            ".DS_Store" | "Thumbs.db" | ".Spotlight-V100" | ".Trashes"
        ) || part.starts_with("._")
    })
}

/// `git`'s output in `folder`, or `None` when it fails. It takes no optional locks, so it never
/// holds up the agent's own `git` commands in the same worktree.
pub(crate) fn git(folder: &Path, args: &[&str]) -> Option<Vec<u8>> {
    use studio_workbench::run::{git_args, run_until};
    let output = run_until(&mut git_args(folder, args), GIT_LIMIT).ok()?;
    Some(output.stdout)
}

/// The longest a read of a worktree may take.
pub(crate) const GIT_LIMIT: Duration = Duration::from_secs(30);

#[cfg(test)]
mod tests {
    use super::{Duration, MARGIN, fs, hash, hash_stamped, listed_root};

    /// A clock that ticks once a second, as an older file system's does, gives both writes the same stamp.
    #[test]
    fn a_file_written_again_in_the_tick_it_was_hashed_in_is_hashed_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        let now = i128::from(studio_workbench::clock::now_ms()) * 1_000_000;
        let tick = now - now % 1_000_000_000;
        // How long before the tick the file was last written, and whether its hash is reused.
        for (age, reused) in [(Duration::ZERO, false), (MARGIN * 2, true)] {
            let written = tick - i128::try_from(age.as_nanos()).unwrap();
            // The stamp of both writes, by a modification time put back to long ago.
            let stamp = Some((4, 0, written, 1));
            fs::write(&path, "one\n").unwrap();
            let first = hash_stamped(&path, stamp, None, MARGIN);
            fs::write(&path, "two\n").unwrap();
            let second = hash_stamped(&path, stamp, Some(first), MARGIN);
            assert_eq!(first.1 == second.1, reused, "written {age:?} before");
        }
    }

    /// A file still being written gives a read more than it held when it was opened.
    #[test]
    fn a_file_that_grows_while_it_is_hashed_is_hashed_at_the_length_it_had() {
        let grown = vec![b'a'; 200_000];
        for len in [0, 3, 100_000, 200_000] {
            let had = &grown[..len];
            assert_eq!(
                hash(&grown[..], len as u64).unwrap(),
                hash(had, u64::MAX).unwrap(),
                "{len}"
            );
        }
    }

    #[test]
    fn a_canonical_folder_belongs_to_its_deepest_listed_worktree() {
        for (folder, roots, expected) in [
            (
                "/work/repo/tree/src",
                ["/work/repo", "/work/repo/tree", "/work/repo/trees"],
                "/work/repo/tree",
            ),
            (
                r"\\?\C:\Work\Repo\Tree\src",
                ["C:/work/repo", "C:/work/repo/tree", "C:/work/repo/trees"],
                "C:/work/repo/tree",
            ),
        ] {
            let roots = roots.map(String::from);
            assert_eq!(
                listed_root(folder, &roots).map(String::as_str),
                Some(expected),
                "{folder}"
            );
        }
    }
}
