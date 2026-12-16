//! The hook's copy of the core's path rule, checked against it with the core's table.
use std::borrow::Cow;

/// Whether the original or read spelling is an absolute drive-letter path.
pub(super) fn drive(path: &str) -> bool {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    matches!(path.as_bytes(), [letter, b':', b'/' | b'\\', ..] if letter.is_ascii_alphabetic())
}

pub(super) fn absolute(path: &str) -> bool {
    path.starts_with('/') || path.starts_with(r"\\") || drive(path)
}

/// Read Git Bash's `/c/…` and Cursor's `/C:/…` as drives only on a line from Windows: its own cwd is a drive path, or the
/// hook marked it (`studio_windows`).
pub(super) fn read(path: &str, windows_line: bool) -> Cow<'_, str> {
    if drive(path) {
        let path = path.strip_prefix(r"\\?\").unwrap_or(path);
        if path.as_bytes()[0].is_ascii_uppercase() && !path.contains('\\') {
            return Cow::Borrowed(path);
        }
        let mut result = path.replace('\\', "/");
        result[..1].make_ascii_uppercase();
        return result.into();
    }
    // Cursor's desktop app writes `/C:/…`.
    if windows_line
        && let Some(path) = path.strip_prefix('/')
        && drive(path)
    {
        return read(path, true);
    }
    if windows_line
        && let [b'/', letter, rest @ ..] = path.as_bytes()
        && letter.is_ascii_alphabetic()
        && matches!(rest, [] | [b'/', ..])
    {
        // Git Bash's bare `/c` is the drive's root.
        let rest = if rest.is_empty() { "/" } else { &path[2..] };
        return format!("{}:{rest}", char::from(letter.to_ascii_uppercase())).into();
    }
    if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        return format!("//{}", share.replace('\\', "/")).into();
    }
    if path.starts_with(r"\\") {
        return path.replace('\\', "/").into();
    }
    path.into()
}

/// Compare two read paths. Only drive-letter paths fold ASCII case.
pub(super) fn same(a: &str, b: &str) -> bool {
    a == b || drive(a) && a.eq_ignore_ascii_case(b)
}

/// The path relative to its root, including the empty string for the root itself.
pub(super) fn inside<'a>(path: &'a str, root: &str) -> Option<&'a str> {
    let base = root.trim_end_matches('/');
    let (prefix, rest) = path.split_at_checked(base.len())?;
    if prefix != base && !(drive(root) && prefix.eq_ignore_ascii_case(base)) {
        return None;
    }
    if rest.is_empty() {
        Some(rest)
    } else {
        rest.strip_prefix('/')
    }
}

#[cfg(test)]
#[path = "../../core/tests/path_cases.rs"]
mod path_cases;

#[cfg(test)]
#[test]
fn hook_paths_agree_with_the_core() {
    use studio_core::paths as core;
    for &(path, windows_line, _) in path_cases::READ {
        assert_eq!(
            read(path, windows_line),
            core::read(path, windows_line),
            "{path}"
        );
    }
    for &(path, root, _, _) in path_cases::COMPARE {
        assert_eq!(
            inside(path, root),
            core::inside(path, root),
            "{path} in {root}"
        );
        assert_eq!(
            same(path, root),
            core::same(path, root),
            "{path} and {root}"
        );
    }
}
