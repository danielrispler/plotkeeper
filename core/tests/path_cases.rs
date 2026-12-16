//! The core and the hook run the same recorded-path examples.

pub(crate) const READ: &[(&str, bool, &str)] = &[
    (r"C:\Users\Daniel", false, "C:/Users/Daniel"),
    ("c:/Users/Daniel", false, "C:/Users/Daniel"),
    (r"\\?\c:\Users\Daniel", false, "C:/Users/Daniel"),
    ("/c/Users/Daniel", true, "C:/Users/Daniel"),
    ("/c/Users/Daniel", false, "/c/Users/Daniel"),
    ("/c", true, "C:/"),
    // Cursor's desktop app.
    ("/C:/Users/Daniel", true, "C:/Users/Daniel"),
    ("/c:/Users/Daniel", true, "C:/Users/Daniel"),
    ("/C:/Users/Daniel", false, "/C:/Users/Daniel"),
    ("/c", false, "/c"),
    (r"\\server\share", false, "//server/share"),
    (r"\\?\UNC\server\share\Repo", false, "//server/share/Repo"),
    (r"/tmp/a\b//c", true, r"/tmp/a\b//c"),
    ("relative/file", false, "relative/file"),
];

pub(crate) type Comparison = (&'static str, &'static str, Option<&'static str>, bool);
pub(crate) const COMPARE: &[Comparison] = &[
    ("C:/Repo", "c:/repo", Some(""), true),
    ("C:/Repo", "c:/repo/", Some(""), false),
    ("C:/Repo/Src", "c:/repo", Some("Src"), false),
    ("C:/Repo", "c:/", Some("Repo"), false),
    ("C:/Repos", "c:/repo", None, false),
    ("C:/Ä", "C:/ä", None, false),
    ("/repo/src", "/Repo", None, false),
    ("//HOST/share", "//host/share", None, false),
];
