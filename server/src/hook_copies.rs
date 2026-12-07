//! The hook binaries' copies in the data folder's `bin/` (#356, spec #320 "Hooks call binaries at a stable path").

#[cfg(windows)]
use std::path::PathBuf;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use studio_hook::HOOK_BINARIES;

/// What a start did to the copies.
#[derive(Debug, PartialEq, Eq)]
pub enum Refresh {
    /// Every copy already matched.
    Current,
    /// These copies were written.
    Replaced(Vec<&'static str>),
    /// These binaries are not beside the executable; no copy was touched.
    Missing(Vec<&'static str>),
}

/// Makes each copy in `bin` match the binary of its name in `beside`.
/// When one is missing beside the executable it touches no copy, so the hooks never run a mix of two builds.
pub fn refresh(beside: &Path, bin: &Path) -> io::Result<Refresh> {
    #[cfg(windows)]
    if bin.is_dir() {
        for entry in fs::read_dir(bin)? {
            let path = entry?.path();
            if old_copy(&path)
                && let Err(e) = fs::remove_file(&path)
                && !in_use(&path, &e)
                && e.kind() != io::ErrorKind::NotFound
            {
                return Err(e);
            }
        }
    }
    let missing: Vec<_> = HOOK_BINARIES
        .into_iter()
        .filter(|name| !beside.join(name).is_file())
        .collect();
    if !missing.is_empty() {
        return Ok(Refresh::Missing(missing));
    }
    fs::create_dir_all(bin)?;
    let mut replaced = Vec::new();
    for name in HOOK_BINARIES {
        let source = fs::read(beside.join(name))?;
        if fs::read(bin.join(name)).is_ok_and(|copy| copy == source) {
            continue;
        }
        replace(&source, &bin.join(name))?;
        replaced.push(name);
    }
    Ok(if replaced.is_empty() {
        Refresh::Current
    } else {
        Refresh::Replaced(replaced)
    })
}

/// Stage the whole binary beside its destination before publishing it at the stable path.
fn replace(bytes: &[u8], copy: &Path) -> io::Result<()> {
    let folder = copy.parent().unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    #[cfg(unix)]
    fs::set_permissions(
        file.path(),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )?;
    match file.persist(copy) {
        Ok(_) => Ok(()),
        // Windows refuses to rename over a running image, but lets its current session keep using it under a new name.
        #[cfg(windows)]
        Err(e) if in_use(copy, &e.error) => {
            let old = move_aside(copy)?;
            if let Err(e) = e.file.persist(copy) {
                if !copy.try_exists()? {
                    fs::rename(&old, copy)?;
                }
                return Err(e.error);
            }
            Ok(())
        }
        Err(e) => Err(e.error),
    }
}

#[cfg(windows)]
fn in_use(path: &Path, error: &io::Error) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};
    matches!(
        error.raw_os_error().and_then(|n| u32::try_from(n).ok()),
        Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)
    ) && path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && !m.permissions().readonly())
}

#[cfg(windows)]
fn old_copy(path: &Path) -> bool {
    let Some((stem, number)) = path
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_suffix(".exe"))
        .and_then(|s| s.rsplit_once(".retired-"))
    else {
        return false;
    };
    HOOK_BINARIES.contains(&format!("{stem}.exe").as_str())
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(windows)]
fn move_aside(copy: &Path) -> io::Result<PathBuf> {
    loop {
        let n = getrandom::u64().map_err(io::Error::other)?;
        let old = copy.with_extension(format!("old-{n}.exe"));
        if !old.try_exists()? {
            fs::copy(copy, &old)?;
            return Ok(old);
        }
    }
}

/// Remove the contents of the real bin directory for uninstall. Only locked hook images may remain.
#[cfg(windows)]
pub(crate) fn remove_for_uninstall(bin: &Path) -> io::Result<Vec<PathBuf>> {
    let mut left = Vec::new();
    // A rename during enumeration could return the same running image a second time.
    let entries = fs::read_dir(bin)?.collect::<io::Result<Vec<_>>>()?;
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            fs::remove_dir_all(&path)?;
            continue;
        }
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) if in_use(&path, &e) => {
                if old_copy(&path) {
                    left.push(path);
                } else if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| HOOK_BINARIES.contains(&name))
                {
                    left.push(move_aside(&path)?);
                } else {
                    return Err(e);
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(left)
}

/// Which binaries `done` found missing beside the executable, the folder `beside`, said in a phrase; `None` when the
/// copies match this build.
pub fn missing(done: &Refresh, beside: &Path) -> Option<String> {
    let Refresh::Missing(missing) = done else {
        return None;
    };
    Some(format!(
        "{} not found in {}",
        missing.join(" and "),
        beside.display()
    ))
}
