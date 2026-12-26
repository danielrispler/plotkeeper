//! The copy of a project a background run works in, written by plotkeeper itself (#1290). It holds no outward link: a
//! symlink, an absolute path or a `..` component is refused before anything is written, so no tool of the run can reach
//! outside the copy through it, whatever Claude Code's own path checks do. Nor does it hold a secret-named file, and each
//! text in it has passed the secret check. An entry left out is named in the run's [`COPY_LOG`]. While the project's setup runs,
//! before the agent starts, the project's `.npmrc` files are in it ([`place_npmrc`]). Back a law's clone is a real
//! repository, not this copy; it checks links out as plain files (`core.symlinks=false`) and leaves the secret-named files out
//! of its checkout (`back_a_law.rs`).

use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fmt::Write as _,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
    thread,
};
use studio_hook::secrets::secret_named;
use studio_understanding::{CheckFailed, Cleared, Removed, add_up};
use studio_workbench::run::{self, run_until, run_until_with_input};

/// The environment of every run whose folder is this copy (not Back a law's clone, whose own `.git` git finds first), and of the
/// git plotkeeper runs in such a folder: a copy shaped like a bare repository (a top-level `HEAD`, `config`, `objects/` and `refs/`)
/// is never read as one, so a command its `config` names, such as `core.fsmonitor`, never runs outside the sandbox (#1290).
pub(crate) const GIT_ENV: [(&str, &str); 3] = [
    ("GIT_CONFIG_COUNT", "1"),
    ("GIT_CONFIG_KEY_0", "safe.bareRepository"),
    ("GIT_CONFIG_VALUE_0", "explicit"),
];

/// The run directory's list of the entries left out of its copy, one per line; written only when one was.
pub(crate) const COPY_LOG: &str = "copy.log";

/// Beside the copy: what the secret check took out of the files plotkeeper wrote for the run, a JSON list of [`Removed`].
const REMOVED: &str = "removed.json";

pub(crate) const SECRET_NAMED: &str = "a secret-named file";

/// What the secret check took out of the files plotkeeper wrote for the run in `dir`.
pub(crate) fn removed_in(dir: &Path) -> Vec<Removed> {
    (fs::read(dir.join(REMOVED)).ok())
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

fn save_removed(dir: &Path, more: &[Removed]) -> Result<(), String> {
    if more.is_empty() {
        return Ok(());
    }
    let mut all = removed_in(dir);
    add_up(&mut all, more);
    let text = serde_json::to_vec(&all).map_err(|e| e.to_string())?;
    fs::write(dir.join(REMOVED), text).map_err(|e| format!("{REMOVED}: {e}"))
}

/// Writes `text` as `to`, a file of the run in `dir`, as the secret check gives it.
pub(crate) fn write_checked(dir: &Path, to: &Path, text: &str) -> Result<(), String> {
    let cleared = Cleared::check(text).map_err(|e| e.to_string())?;
    fs::write(to, cleared.text()).map_err(|e| format!("{}: {e}", to.display()))?;
    save_removed(dir, cleared.removed())
}

/// Names in the run's [`COPY_LOG`] what its copy left out, with why.
pub(crate) fn log_left_out(dir: &Path, out: &[(String, &str)]) -> Result<(), String> {
    if out.is_empty() {
        return Ok(());
    }
    let mut log = String::from("Left out of the run's copy:\n");
    for (path, why) in out {
        writeln!(log, "{path}: {why}").ok();
    }
    fs::write(dir.join(COPY_LOG), log).map_err(|e| format!("{COPY_LOG}: {e}"))
}

/// How far into a file Git looks for the NUL byte that makes it binary.
const BINARY_WITHIN: u64 = 8000;

/// What a copy left out, with why, and what the check took out of the files it holds.
#[derive(Default)]
struct Copied {
    out: Vec<(String, &'static str)>,
    removed: Vec<Removed>,
}

impl Copied {
    /// The next `size` bytes of `from`, the file at `path`, as the copy holds them; none when the check failed on it, which
    /// leaves the file out. A binary file is not checked: `Err` holds its first bytes, the rest still to read.
    fn text(
        &mut self,
        path: &str,
        from: &mut impl Read,
        size: u64,
    ) -> io::Result<Result<Option<Vec<u8>>, Vec<u8>>> {
        let mut bytes = Vec::new();
        from.take(size.min(BINARY_WITHIN)).read_to_end(&mut bytes)?;
        if bytes.contains(&0) {
            return Ok(Err(bytes));
        }
        from.take(size.saturating_sub(BINARY_WITHIN))
            .read_to_end(&mut bytes)?;
        Ok(Ok(match cleared(bytes) {
            Ok((bytes, removed)) => {
                add_up(&mut self.removed, &removed);
                Some(bytes)
            }
            Err(CheckFailed) => {
                self.out.push((path.to_owned(), "the secret check failed"));
                None
            }
        }))
    }
}

/// A text file's `bytes` as the secret check gives them. Text in another encoding than UTF-8 is read a byte a character, so
/// that all but the secret comes back as it was.
fn cleared(bytes: Vec<u8>) -> Result<(Vec<u8>, Vec<Removed>), CheckFailed> {
    match String::from_utf8(bytes) {
        Ok(text) => {
            let cleared = Cleared::check(&text)?;
            Ok((cleared.text().into(), cleared.removed().to_vec()))
        }
        Err(other) => {
            let text: String = other.as_bytes().iter().map(|&b| char::from(b)).collect();
            let cleared = Cleared::check(&text)?;
            let bytes = (cleared.text().chars())
                .map(|c| u8::try_from(c).map_err(|_wide| CheckFailed))
                .collect::<Result<_, _>>()?;
            Ok((bytes, cleared.removed().to_vec()))
        }
    }
}

/// The files a run reads.
#[derive(Clone, Copy)]
pub(crate) enum Files<'a> {
    /// The repository's files at a commit, with no git data and nothing untracked: Micro-world's, Map text review's,
    /// First map's, and Update map's still-true check at the default branch's.
    At(&'a str),
    /// The checkout's files as the free check lists them (`map::checkout_files`), the untracked ones git does not ignore included:
    /// Update map's writers and their reviewers, so a part placed over a folder not yet committed has its files.
    Checkout,
}

/// Fills a run's working `folder` with `repo`'s `files`, left out every link, every path that leaves `folder` and every
/// secret-named file, and each text as the secret check gives it.
pub(crate) fn fill(repo: &Path, files: Files<'_>, folder: &Path) -> Result<(), String> {
    let copied = match files {
        Files::At(commit) => from_commit(repo, commit, folder)?,
        Files::Checkout => from_checkout(repo, folder)?,
    };
    let dir = folder.parent().ok_or("Missing run directory")?;
    if let Files::At(commit) = files {
        note_source(dir, repo, commit)?;
    }
    log_left_out(dir, &copied.out)?;
    save_removed(dir, &copied.removed)
}

/// Beside the copy: which commit of which repository it is of, a [`Source`].
const SOURCE: &str = "source.json";

#[derive(Serialize, Deserialize)]
struct Source {
    repo: PathBuf,
    commit: String,
}

/// Notes in the run directory `dir` that its copy is of `repo`'s `commit`, for [`place_npmrc`].
pub(crate) fn note_source(dir: &Path, repo: &Path, commit: &str) -> Result<(), String> {
    let (repo, commit) = (repo.to_path_buf(), commit.to_owned());
    let text = serde_json::to_vec(&Source { repo, commit }).map_err(|e| e.to_string())?;
    fs::write(dir.join(SOURCE), text).map_err(|e| format!("{SOURCE}: {e}"))
}

/// An `.npmrc` that is in the run's folder while the project's setup runs.
pub(crate) struct Npmrc {
    path: String,
    /// Its text's object, when the clone's git data must not have it: the clone lacks it now.
    lacked: Option<String>,
}

/// The `.npmrc` files in a run's folder while its setup runs.
pub(crate) struct Placed {
    /// The run's folder as it was before the setup, every link followed.
    root: PathBuf,
    /// Whether the folder had git data of its own then: Back a law's clone.
    clone: bool,
    files: Vec<Npmrc>,
}

/// Puts each `.npmrc` that the copy in `dir` left out into the run's `folder`, as committed, for the project's setup. That runs
/// outside the sandbox, so an installer must see what the project tells it: `ignore-scripts=true`, or which registry a scope is
/// from. An error, with none left in the folder, when one can't be: a setup never runs with weaker settings than the project's.
/// The agent starts only after [`remove_npmrc`].
pub(crate) fn place_npmrc(dir: &Path, folder: &Path) -> Result<Placed, String> {
    let root = folder
        .canonicalize()
        .map_err(|e| format!("the run's folder: {e}"))?;
    let mut placed = Placed {
        clone: folder.join(".git").exists(),
        root,
        files: Vec::new(),
    };
    let did_not_run = |why: String| format!("The project's setup did not run: {why}");
    let source = match fs::read(dir.join(SOURCE)) {
        Ok(source) => source,
        // Not a copy of a commit, so nothing was left out of one.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(placed),
        Err(e) => return Err(did_not_run(format!("{SOURCE}: {e}"))),
    };
    let source: Source = serde_json::from_slice(&source)
        .map_err(|e| did_not_run(format!("{SOURCE} does not read: {e}")))?;
    match place_each(&source, folder, &mut placed) {
        Ok(()) => Ok(placed),
        Err(why) => {
            remove_npmrc(folder, &placed)?;
            Err(did_not_run(why))
        }
    }
}

fn place_each(source: &Source, folder: &Path, placed: &mut Placed) -> Result<(), String> {
    let git = |args: &[&str]| {
        run_until(
            run::git(&source.repo).args(args),
            crate::map::GIT_READ_LIMIT,
        )
        .map(|out| out.stdout)
        .map_err(|e| e.to_string())
    };
    let listing = git(&["ls-tree", "-r", "-z", "--full-tree", &source.commit])
        .map_err(|e| format!("the project's files could not be listed: {e}"))?;
    let mut seen = HashSet::new();
    for entry in String::from_utf8_lossy(&listing).split_terminator('\0') {
        // `<mode> <type> <object>\t<path>`.
        let Some((about, path)) = entry.split_once('\t') else {
            continue;
        };
        let name = path.rsplit('/').next().unwrap_or(path);
        if !name.eq_ignore_ascii_case(".npmrc") {
            continue;
        }
        let failed = |why: String| format!("the project's {path} {why}");
        if about.starts_with("120000") {
            return Err(failed("is a link".into()));
        }
        let object = about.rsplit(' ').next().unwrap_or_default();
        if let Some(why) = refusal(path, HOST, &mut seen) {
            return Err(failed(format!("is {why}")));
        }
        let text = git(&["cat-file", "blob", object])
            .map_err(|e| failed(format!("could not be read: {e}")))?;
        let to = folder.join(path);
        let lacked = placed.clone && !has_object(folder, object);
        let mut open = File::options();
        let mut file = (to.parent().map_or(Ok(()), fs::create_dir_all))
            .and_then(|()| open.write(true).create_new(true).open(&to))
            .map_err(|e| failed(format!("could not be put in the run's folder: {e}")))?;
        // Named before it is written, so a half written one is removed too.
        placed.files.push(Npmrc {
            path: path.to_owned(),
            lacked: lacked.then(|| object.to_owned()),
        });
        file.write_all(&text)
            .map_err(|e| failed(format!("could not be put in the run's folder: {e}")))?;
    }
    Ok(())
}

fn has_object(folder: &Path, object: &str) -> bool {
    crate::map::git(folder, &["cat-file", "-e", object]).is_ok()
}

/// Takes what [`place_npmrc`] put into the run's `folder` out again, whatever the setup did. An error when that can't be told
/// for sure, and then the agent must not start.
pub(crate) fn remove_npmrc(folder: &Path, placed: &Placed) -> Result<(), String> {
    let Placed { root, clone, files } = placed;
    if files.is_empty() {
        return Ok(());
    }
    // Nothing is deleted in a folder that the setup put in this one's place.
    if folder.canonicalize().ok().as_ref() != Some(root) {
        return Err("The agent did not start: the run's folder is another one now".into());
    }
    let mut wrong = None;
    for Npmrc { path, lacked } in files {
        let file = folder.join(path);
        // A setup may have put a link to another folder, such as the project's own, in place of this one: nothing is deleted there.
        let inside = (file.parent())
            .and_then(|parent| parent.canonicalize().ok())
            .is_some_and(|parent| parent.starts_with(root));
        let gone = if inside {
            match fs::remove_file(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => {
                    Err(format!("{path} could not be removed after its setup: {e}"))
                }
                _ => Ok(()),
            }
        } else {
            Err(format!("{path} is no more in the run's folder"))
        };
        let staged = (lacked.as_ref()).is_some_and(|object| has_object(folder, object));
        let gone = gone.and_then(|()| {
            if staged {
                Err(format!("its setup put {path} in the clone's git data"))
            } else {
                Ok(())
            }
        });
        wrong = wrong.or(gone.err());
    }
    if let Some(why) = wrong {
        return Err(format!("The agent did not start: {why}"));
    }
    if !clone {
        return Ok(());
    }
    // A git command of the setup that saw the file took it for one to track again.
    let paths: String = files.iter().map(|one| format!("{}\0", one.path)).collect();
    let mut git = run::git(folder);
    git.args(["update-index", "-z", "--skip-worktree", "--stdin"]);
    run_until_with_input(&mut git, paths.as_bytes(), crate::map::GIT_READ_LIMIT)
        .map(drop)
        .map_err(|e| format!("The agent did not start: the clone's index: {e}"))
}

/// Whether `path`, `/`-separated as git gives it, stays inside the copy: relative, plain names only, and no `.git`, which git
/// itself never writes. Read the same on every OS; Windows' own separator and drive letters are refused as names ([`refusal`]).
fn inside(path: &str) -> bool {
    path.split('/')
        .all(|name| !matches!(name, "" | "." | "..") && !name.eq_ignore_ascii_case(".git"))
}

/// The file system a copy is written on, for what [`refusal`] also checks.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Host {
    /// NTFS: Windows' file names, and case-insensitive.
    Windows,
    /// APFS: case- and normalization-insensitive.
    Mac,
    /// Linux and the rest: any name but `/` and NUL, and every byte counts.
    Other,
}

const HOST: Host = if cfg!(windows) {
    Host::Windows
} else if cfg!(target_os = "macos") {
    Host::Mac
} else {
    Host::Other
};

/// Why the copy refuses `path`, if it does: [`inside`]; on Windows a name Windows reads as something else; and on Windows and
/// macOS the same path as an earlier one but for case or Unicode form, which the file system would merge into one file. `seen`
/// holds the paths taken so far, folded.
fn refusal(path: &str, host: Host, seen: &mut HashSet<String>) -> Option<&'static str> {
    if !inside(path) {
        return Some("a path outside the copy");
    }
    if host == Host::Windows && path.split('/').any(not_a_windows_name) {
        return Some("a name Windows does not allow");
    }
    let folded = || {
        icu_normalizer::ComposingNormalizerBorrowed::new_nfc()
            .normalize(&path.to_lowercase())
            .into_owned()
    };
    if host != Host::Other && !seen.insert(folded()) {
        return Some("a path that differs from an earlier one only in case or Unicode form");
    }
    None
}

/// Whether Windows reads `name` as other than a plain file name: a device (`CON`, `COM1`, with or without an extension), a
/// stream (`:`), a character it forbids, or a name it trims (a trailing dot or space).
fn not_a_windows_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ');
    let device = ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|d| stem.eq_ignore_ascii_case(d))
        || ["COM", "LPT"].iter().any(|d| {
            stem.get(..3)
                .is_some_and(|head| head.eq_ignore_ascii_case(d))
                && matches!(
                    &stem[3..],
                    "0" | "1"
                        | "2"
                        | "3"
                        | "4"
                        | "5"
                        | "6"
                        | "7"
                        | "8"
                        | "9"
                        | "\u{b9}"
                        | "\u{b2}"
                        | "\u{b3}"
                )
        });
    device
        || name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*' | '\\'))
}

/// Writes `commit`'s files from `repo`'s objects into `folder`. Submodules are passed over, as `git archive` does.
fn from_commit(repo: &Path, commit: &str, folder: &Path) -> Result<Copied, String> {
    let failed = || format!("the project's files at {commit} could not be copied for the run");
    let listing = run_until(
        run::git(repo).args(["ls-tree", "-r", "-z", "--full-tree", commit]),
        crate::map::GIT_READ_LIMIT,
    )
    .map_err(|e| format!("{}: {e}", failed()))?
    .stdout;
    let (mut copied, mut seen) = (Copied::default(), HashSet::new());
    let mut blobs = Vec::new();
    for entry in listing.split(|&b| b == 0).filter(|e| !e.is_empty()) {
        // `<mode> <type> <oid>\t<path>`, the path raw with `-z`.
        let tab = entry.iter().position(|&b| b == b'\t').ok_or_else(failed)?;
        let path = String::from_utf8_lossy(&entry[tab + 1..]).into_owned();
        let meta = String::from_utf8_lossy(&entry[..tab]);
        let mut meta = meta.split(' ');
        let (Some(mode), Some(kind), Some(oid)) = (meta.next(), meta.next(), meta.next()) else {
            return Err(failed());
        };
        if kind == "commit" {
            continue;
        }
        if mode == "120000" {
            copied.out.push((path, "a link"));
        } else if std::str::from_utf8(&entry[tab + 1..]).is_err() {
            copied.out.push((path, "a path outside the copy"));
        } else if let Some(why) = refusal(&path, HOST, &mut seen) {
            copied.out.push((path, why));
        } else if secret_named(&path).is_some() {
            copied.out.push((path, SECRET_NAMED));
        } else {
            blobs.push((oid.to_owned(), path, mode == "100755"));
        }
    }
    write_blobs(repo, &blobs, folder, &mut copied).map_err(|e| format!("{}: {e}", failed()))?;
    Ok(copied)
}

/// Writes each blob of `blobs` (its id, its path and whether it is executable) into `folder`, read by one `git cat-file --batch`.
fn write_blobs(
    repo: &Path,
    blobs: &[(String, String, bool)],
    folder: &Path,
    copied: &mut Copied,
) -> io::Result<()> {
    let mut cat = run::git(repo)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = cat.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let ids: String = blobs.iter().map(|(oid, _, _)| format!("{oid}\n")).collect();
    // Written beside the reading, so neither pipe fills while the other waits.
    let writer = thread::spawn(move || stdin.write_all(ids.as_bytes()));
    let mut out = BufReader::new(cat.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?);
    let written = blobs.iter().try_for_each(|(oid, path, executable)| {
        let mut header = String::new();
        out.read_line(&mut header)?;
        let size = match header.trim_end().split(' ').collect::<Vec<_>>()[..] {
            [id, "blob", size] if id == oid => size.parse::<u64>().ok(),
            _ => None,
        }
        .ok_or_else(|| io::Error::other(format!("{path}: git gave {}", header.trim_end())))?;
        let mut blob = (&mut out).take(size);
        let bytes = copied.text(path, &mut blob, size)?;
        if let Ok(None) = bytes {
            return out.read_exact(&mut [0; 1]);
        }
        let to = folder.join(path);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = File::create(&to)?;
        match bytes {
            Ok(text) => file.write_all(&text.unwrap_or_default())?,
            Err(start) => {
                file.write_all(&start)?;
                io::copy(&mut blob, &mut file)?;
            }
        }
        if blob.limit() != 0 {
            return Err(io::Error::other(format!("{path}: cut short")));
        }
        out.read_exact(&mut [0; 1])?;
        set_executable(&file, *executable)
    });
    if written.is_err() {
        cat.kill().ok();
    }
    drop(out);
    let status = cat.wait();
    let fed = writer
        .join()
        .map_err(|_panic| io::Error::other("git cat-file's input"))?;
    written?;
    fed?;
    if status?.success() {
        Ok(())
    } else {
        Err(io::Error::other("git cat-file failed"))
    }
}

#[cfg(unix)]
fn set_executable(file: &File, executable: bool) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if executable {
        file.set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Windows keeps no executable bit.
#[cfg(windows)]
fn set_executable(_: &File, _: bool) -> io::Result<()> {
    Ok(())
}

/// Copies the checkout at `repo`'s files into `folder`. A file git lists that is not in the checkout now is passed over, and so
/// is anything else not a plain file; a link, or a file under a folder that is a link, is refused.
fn from_checkout(repo: &Path, folder: &Path) -> Result<Copied, String> {
    let (mut copied, mut seen) = (Copied::default(), HashSet::new());
    for file in crate::map::checkout_files(repo)? {
        if let Some(why) = refusal(&file, HOST, &mut seen) {
            copied.out.push((file, why));
            continue;
        }
        let from = repo.join(&file);
        let Ok(found) = fs::symlink_metadata(&from) else {
            continue;
        };
        if found.is_symlink() || crate::map_setup::linked_folder(repo, &file) {
            copied.out.push((file, "a link"));
            continue;
        }
        if !found.is_file() {
            continue;
        }
        if secret_named(&file).is_some() {
            copied.out.push((file, SECRET_NAMED));
            continue;
        }
        let to = folder.join(&file);
        let written = to
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(
                |()| match copied.text(&file, &mut File::open(&from)?, u64::MAX)? {
                    Ok(None) => Ok(()),
                    Ok(Some(text)) => {
                        fs::write(&to, text)?;
                        fs::set_permissions(&to, found.permissions())
                    }
                    Err(_binary) => fs::copy(&from, &to).map(drop),
                },
            );
        written.map_err(|e| format!("{file} could not be copied for the run: {e}"))?;
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use studio_test_support::made_up_token;

    /// Runs git plumbing in `repo` with `input` on its stdin, away from the developer's config: its output, trimmed.
    fn plumb(repo: &Path, args: &[&str], input: &str) -> String {
        let mut git = Command::new("git")
            .args([
                "-c",
                "user.name=Studio",
                "-c",
                "user.email=studio@example.com",
            ])
            .args(args)
            .current_dir(repo)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        git.stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = git.wait_with_output().unwrap();
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8_lossy(&out.stdout).trim().into()
    }

    /// A commit of `repo` whose top tree is `entries`, each `(mode, type, object, name)`; git's checkout would refuse some.
    fn commit(repo: &Path, entries: &[(&str, &str, &str, &str)]) -> String {
        let top = tree(repo, entries);
        plumb(repo, &["commit-tree", &top, "-m", "Crafted"], "")
    }

    fn blob(repo: &Path, text: &str) -> String {
        plumb(repo, &["hash-object", "-w", "--stdin"], text)
    }

    fn tree(repo: &Path, entries: &[(&str, &str, &str, &str)]) -> String {
        let lines: String = entries
            .iter()
            .map(|(mode, kind, oid, name)| format!("{mode} {kind} {oid}\t{name}\n"))
            .collect();
        plumb(repo, &["mktree"], &lines)
    }

    /// Every link under `dir`, `dir` itself included.
    fn links(dir: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut todo = vec![dir.to_path_buf()];
        while let Some(path) = todo.pop() {
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.is_symlink() {
                found.push(path);
            } else if meta.is_dir() {
                todo.extend(fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
            }
        }
        found
    }

    // @law: run-copy-holds-no-outward-link
    #[test]
    fn windows_refuses_names_it_reads_as_other_than_a_file() {
        const OUT: Option<&str> = Some("a path outside the copy");
        const NAME: Option<&str> = Some("a name Windows does not allow");
        const CASE: Option<&str> =
            Some("a path that differs from an earlier one only in case or Unicode form");
        // (path, refusal on Windows, on macOS, elsewhere); one `seen` per OS, so a row sees the rows above it.
        type Why = Option<&'static str>;
        let rows: &[(&str, Why, Why, Why)] = &[
            ("src/main.rs", None, None, None),
            ("../x", OUT, OUT, OUT),
            ("CON", NAME, None, None),
            ("a/con.txt", NAME, None, None),
            ("prn", NAME, None, None),
            ("Aux.h", NAME, None, None),
            ("NUL", NAME, None, None),
            ("COM1", NAME, None, None),
            ("lpt9.log", NAME, None, None),
            ("COM0", NAME, None, None),
            ("COM\u{b9}", NAME, None, None),
            ("LPT\u{b3}.txt", NAME, None, None),
            ("NUL .txt", NAME, None, None),
            ("COM10", None, None, None),
            ("console.rs", None, None, None),
            ("file.txt:secret", NAME, None, None),
            ("C:x", NAME, None, None),
            ("a<b", NAME, None, None),
            ("a>b", NAME, None, None),
            ("a\"b", NAME, None, None),
            ("a|b", NAME, None, None),
            ("a?b", NAME, None, None),
            ("a*b", NAME, None, None),
            ("a\\..\\..\\x", NAME, None, None),
            ("tab\there", NAME, None, None),
            ("dir./x", NAME, None, None),
            ("trailing ", NAME, None, None),
            ("README.md", None, None, None),
            ("readme.MD", CASE, CASE, None),
            ("Src/Main.rs", CASE, CASE, None),
            ("caf\u{e9}.txt", None, None, None),
            ("cafe\u{301}.txt", CASE, CASE, None),
        ];
        let mut seen = [HashSet::new(), HashSet::new(), HashSet::new()];
        for (path, windows, mac, other) in rows {
            let hosts = [
                (Host::Windows, windows),
                (Host::Mac, mac),
                (Host::Other, other),
            ];
            for ((host, want), seen) in hosts.into_iter().zip(&mut seen) {
                assert_eq!(refusal(path, host, seen), *want, "{path:?} on {host:?}");
            }
        }
    }

    // @law: run-copy-holds-no-outward-link
    // Unix only: the planted `core.fsmonitor` is a POSIX shell line.
    #[cfg(unix)]
    #[test]
    fn a_copy_shaped_like_a_bare_repository_runs_none_of_its_config() {
        let (_dir, repo) = studio_test_support::repo();
        let repo = Path::new(&repo);
        let run = tempfile::tempdir().unwrap();
        let folder = run.path().join("work");
        fs::create_dir(&folder).unwrap();
        let marker = run.path().join("fsmonitor-ran");
        let config = format!(
            "[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tworktree = .\n\tfsmonitor = \"touch '{}'\"\n",
            marker.display()
        );
        let text = blob(repo, "x\n");
        let x = tree(repo, &[("100644", "blob", &text, "x")]);
        let refs = tree(repo, &[("040000", "tree", &x, "heads")]);
        let crafted = commit(
            repo,
            &[
                ("100644", "blob", &blob(repo, "ref: refs/heads/x\n"), "HEAD"),
                ("100644", "blob", &blob(repo, &config), "config"),
                ("040000", "tree", &x, "objects"),
                ("040000", "tree", &refs, "refs"),
            ],
        );
        fill(repo, Files::At(&crafted), &folder).unwrap();
        Command::new("git")
            .arg("status")
            .current_dir(&folder)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .envs(GIT_ENV)
            .output()
            .unwrap();
        assert!(!marker.exists(), "git ran the copy's core.fsmonitor");
    }

    type Copy = fn(&Path, &str, &Path) -> Result<(), String>;

    /// Each kind's copy but Back a law's, which is a clone. First map's and Law draft's get [`map_text`] after it.
    const COPIES: [(&str, Copy); 4] = [
        ("Micro-world", crate::micro_worlds::fill),
        ("Map text review", |r, c, f| fill(r, Files::At(c), f)),
        ("First map, Law draft at a commit", |r, c, f| {
            crate::map_draft::fill(r, Files::At(c), f, &map_text())
        }),
        ("Update map, Law draft on the checkout", |r, _, f| {
            crate::map_draft::fill(r, Files::Checkout, f, &map_text())
        }),
    ];

    fn map_text() -> String {
        serde_json::json!({ "note": made_up_token() }).to_string()
    }

    #[test]
    fn every_kinds_copy_holds_no_secret() {
        studio_understanding::fail_check_on(
            "run-copy-unchecked",
            studio_understanding::Fault::Error,
        );
        let (_dir, repo) = studio_test_support::repo();
        let repo = Path::new(&repo);
        let token = made_up_token();
        let line = format!("export const key = \"{token}\";\n");
        let latin = |key: &str| [b"caf\xe9 = ", key.as_bytes(), b"\n"].concat();
        let logo: &[u8] = b"\x89PNG\0\xff\xfe\r\n";
        let committed: [(&str, &[u8]); 9] = [
            (".env", line.as_bytes()),
            ("certs/Server.PEM", b"plain words\n"),
            (".env.example", b"KEY=\n"),
            (".npmrc", b"registry=https://registry.example\n"),
            ("tests/fixtures/.env", b"KEY=test\n"),
            ("src/config.ts", line.as_bytes()),
            ("latin.txt", &latin(&token)),
            ("logo.png", logo),
            ("broken.ts", b"run-copy-unchecked\n"),
        ];
        let untracked: [(&str, &[u8]); 4] = [
            (".env.local", line.as_bytes()),
            ("tests/fixtures/.env.new", b"KEY=test\n"),
            ("sub/.npmrc", b"registry=https://registry.example\n"),
            ("src/new.ts", line.as_bytes()),
        ];
        let write = |files: &[(&str, &[u8])]| {
            for (file, bytes) in files {
                let file = repo.join(file);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, bytes).unwrap();
            }
        };
        write(&committed);
        studio_test_support::git(repo, &["add", "-Af"]);
        studio_test_support::git(repo, &["commit", "-qm", "code"]);
        let head = studio_test_support::git(repo, &["rev-parse", "HEAD"]);
        write(&untracked);
        let clean = "export const key = \"[secret removed]\";\n";
        for (kind, copy) in COPIES {
            let run = tempfile::tempdir().unwrap();
            let folder = run.path().join("work");
            fs::create_dir(&folder).unwrap();
            copy(repo, &head, &folder).unwrap_or_else(|e| panic!("{kind}: {e}"));
            let read = |file: &str| fs::read(folder.join(file)).ok();
            let text = |file: &str| read(file).map(|b| String::from_utf8_lossy(&b).into_owned());
            assert_eq!(text("src/config.ts").as_deref(), Some(clean), "{kind}");
            assert_eq!(read("latin.txt"), Some(latin("[secret removed]")), "{kind}");
            assert_eq!(read("logo.png").as_deref(), Some(logo), "{kind}");
            assert!(read(".env.example").is_some(), "{kind}");
            let log = fs::read_to_string(run.path().join(COPY_LOG)).unwrap_or_default();
            let mut gone = vec![
                (".env", "a secret-named file"),
                ("certs/Server.PEM", "a secret-named file"),
                (".npmrc", "a secret-named file"),
                ("tests/fixtures/.env", "a secret-named file"),
                ("broken.ts", "the secret check failed"),
            ];
            let mut removed = 2;
            if kind.starts_with("Update map") {
                assert_eq!(text("src/new.ts").as_deref(), Some(clean), "{kind}");
                gone.extend(
                    [".env.local", "tests/fixtures/.env.new", "sub/.npmrc"]
                        .map(|file| (file, "a secret-named file")),
                );
                removed += 1;
            }
            for (file, why) in gone {
                assert_eq!(read(file), None, "{kind}: {file}");
                assert!(log.contains(&format!("\n{file}: {why}\n")), "{kind}: {log}");
            }
            if kind.contains("Law draft") {
                assert_eq!(
                    text(system_map::MAP_FILE).as_deref(),
                    Some(r#"{"note":"[secret removed]"}"#),
                    "{kind}"
                );
                removed += 1;
            }
            assert_eq!(
                removed_in(run.path()),
                [Removed {
                    kind: "GitHub token".into(),
                    count: removed
                }],
                "{kind}"
            );
            assert_eq!(
                studio_test_support::holding(run.path(), &token),
                Vec::<PathBuf>::new(),
                "{kind}"
            );
        }
    }

    /// Read as "nothing was left out", a copy's broken record would run the setup without what the project's `.npmrc` blocks.
    #[test]
    fn a_setup_gets_no_run_when_the_copys_record_does_not_read() {
        let run = tempfile::tempdir().unwrap();
        let folder = run.path().join("work");
        fs::create_dir(&folder).unwrap();
        let placed = || place_npmrc(run.path(), &folder).map(|placed| placed.files.len());
        assert_eq!(placed(), Ok(0), "no copy of a commit");
        let source = run.path().join(SOURCE);
        fs::write(&source, "{").unwrap();
        assert!(placed().unwrap_err().contains("does not read"));
        fs::remove_file(&source).unwrap();
        // A folder in its place can't be read on any OS.
        fs::create_dir(&source).unwrap();
        assert!(placed().unwrap_err().contains(SOURCE));
    }

    // @law: run-copy-holds-no-outward-link
    #[test]
    fn every_kinds_copy_holds_no_link_and_names_what_it_left_out() {
        let (_dir, repo) = studio_test_support::repo();
        let repo = Path::new(&repo);
        let outside = tempfile::tempdir().unwrap();
        let out = outside.path().canonicalize().unwrap();
        let text = blob(repo, "hi\n");
        let under = tree(repo, &[("100644", "blob", &text, "file.txt")]);
        let crafted = commit(
            repo,
            &[
                ("120000", "blob", &blob(repo, out.to_str().unwrap()), "abs"),
                // A file under a folder named as the link: written through the link, it would land outside.
                ("040000", "tree", &under, "abs"),
                ("120000", "blob", &blob(repo, "../outside"), "up"),
                ("120000", "blob", &blob(repo, "real.txt"), "inner"),
                ("100644", "blob", &text, "real.txt"),
                // Every copy holds the committed bytes, whatever the commit's attributes ask of a checkout.
                (
                    "100644",
                    "blob",
                    &blob(repo, "* text eol=crlf\n"),
                    ".gitattributes",
                ),
            ],
        );
        // The checkout as it stands, here as committed: what Update map's copy reads.
        fs::write(repo.join(".git/info/attributes"), "* -text\n").unwrap();
        studio_test_support::git(repo, &["checkout", "-q", &crafted]);
        let checked_out_links = fs::symlink_metadata(repo.join("inner"))
            .unwrap()
            .is_symlink();
        // Each kind's copy, and the links it names as left out: none for Back a law's clone, which keeps them as plain files.
        // The checkout's `abs` is the folder, as git checks the commit out.
        const AT: &[&str] = &["abs", "up", "inner"];
        let clone: Copy = |r, c, f| crate::back_a_law::clone(r, "HEAD", c, f);
        // Where git checked links out as plain files (Git for Windows without the right to make links), it holds none.
        let checkout: &[&str] = if checked_out_links {
            &["up", "inner"]
        } else {
            &[]
        };
        let refused = [AT, AT, AT, checkout, &[]];
        let kinds = COPIES.into_iter().chain([("Back a law", clone)]);
        for ((kind, copy), refused) in kinds.zip(refused) {
            let run = tempfile::tempdir().unwrap();
            let folder = run.path().join("work");
            fs::create_dir(&folder).unwrap();
            copy(repo, &crafted, &folder).unwrap_or_else(|e| panic!("{kind}: {e}"));
            assert_eq!(links(&folder), Vec::<PathBuf>::new(), "{kind}");
            assert_eq!(fs::read_dir(&out).unwrap().count(), 0, "{kind}");
            assert_eq!(
                fs::read_to_string(folder.join("real.txt")).unwrap(),
                "hi\n",
                "{kind}"
            );
            if !refused.is_empty() {
                assert!(
                    !folder.join("inner").exists() && !folder.join("up").exists(),
                    "{kind}"
                );
                let log = fs::read_to_string(run.path().join(COPY_LOG)).unwrap_or_default();
                for name in refused {
                    assert!(log.contains(&format!("\n{name}: a link")), "{kind}: {log}");
                }
            } else {
                // Back a law's clone, and a checkout without links, hold a link as a plain file holding its target.
                assert_eq!(
                    fs::read_to_string(folder.join("inner")).unwrap(),
                    "real.txt",
                    "{kind}"
                );
            }
        }
    }

    // @law: run-copy-holds-no-outward-link
    #[test]
    fn a_commits_copy_refuses_paths_that_leave_it_or_write_git_data() {
        let (_dir, repo) = studio_test_support::repo();
        let repo = Path::new(&repo);
        let text = blob(repo, "hi\n");
        let file = tree(repo, &[("100644", "blob", &text, "evil.txt")]);
        let hook = tree(repo, &[("100644", "blob", &text, "config")]);
        let crafted = commit(
            repo,
            &[
                ("040000", "tree", &file, ".."),
                ("040000", "tree", &hook, ".GIT"),
                ("100644", "blob", &text, "real.txt"),
            ],
        );
        let run = tempfile::tempdir().unwrap();
        let folder = run.path().join("work");
        fs::create_dir(&folder).unwrap();
        fill(repo, Files::At(&crafted), &folder).unwrap();
        assert!(!run.path().join("evil.txt").exists());
        assert!(!folder.join(".GIT").exists());
        assert!(folder.join("real.txt").is_file());
        let log = fs::read_to_string(run.path().join(COPY_LOG)).unwrap();
        for name in ["../evil.txt", ".GIT/config"] {
            assert!(
                log.contains(&format!("\n{name}: a path outside the copy")),
                "{log}"
            );
        }
    }

    #[test]
    fn a_runs_copy_of_the_checkout_never_follows_a_link_out_of_it() {
        let (_dir, main) = studio_test_support::repo();
        let root = Path::new(&main);
        for file in ["a/x.ts", "sub/y.ts"] {
            fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            fs::write(root.join(file), "export const x = 1;\n").unwrap();
        }
        studio_test_support::git(root, &["add", "-A"]);
        studio_test_support::git(root, &["commit", "-qm", "code"]);
        // `sub/` became a link to a folder outside the checkout that holds a `y.ts` of its own; git still lists `sub/y.ts`.
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("y.ts"), "secret\n").unwrap();
        fs::remove_dir_all(root.join("sub")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), root.join("sub")).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(outside.path(), root.join("sub")).unwrap();
        let run = tempfile::tempdir().unwrap();
        let folder = run.path().join("work");
        fs::create_dir(&folder).unwrap();
        fill(root, Files::Checkout, &folder).unwrap();
        assert!(folder.join("a/x.ts").is_file());
        assert!(!folder.join("sub/y.ts").exists());
        let log = fs::read_to_string(run.path().join(COPY_LOG)).unwrap();
        assert!(log.contains("\nsub/y.ts: a link"), "{log}");
    }
}
