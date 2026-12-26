//! The check every text passes before it is sent: each secret with a fixed format is replaced, and a check that cannot
//! finish gives nothing to send.
use crate::turn_trees::NOT_KEPT;
use regex::bytes::Regex;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::ops::Range;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{LazyLock, Mutex, Once, PoisonError};
use studio_hook::secrets::{Secret, secret_named};

const GONE: &str = "[secret removed]";

/// Where a key or token may begin: a word boundary, or after a `\n`-like escape of a JSON string.
macro_rules! token {
    ($pattern:literal) => {
        concat!(r"(?-u)(?:\b|\\[bfnrt])(", $pattern, ")")
    };
}

/// Each kind by the words the page shows, with a pattern whose first group is the secret. A text that two patterns
/// match counts as the earlier one. A private key's group is only its first lines: `spans` takes the rest.
const KINDS: [(&str, &str); 11] = [
    (
        "private key",
        // The key starts on the BEGIN line or later, behind line ends, diff marks and an encrypted key's headers.
        // One that the text cuts short counts too.
        concat!(
            r"(?-u)(-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----",
            r"(?:(?:\s|\\[nrt]|[+-])+(?:(?:Proc-Type|DEK-Info): [0-9A-Za-z,-]+(?:\s|\\[nrt]|[+-])+)*[A-Za-z0-9+/=]{40}",
            r"|[ \t]*(?:\r?\n|(?:\\r)?\\n)(?:\s|\\[nrt]|[+-])*[A-Za-z0-9+/=]*\z))",
        ),
    ),
    ("AWS key ID", token!(r"(?:AKIA|ASIA)[A-Z0-9]{16}\b")),
    (
        "GitHub token",
        token!(r"(?:gh[pousr]_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{60,})"),
    ),
    ("Anthropic key", token!(r"sk-ant-[A-Za-z0-9_-]{24,}")),
    (
        "OpenAI key",
        token!(r"sk-(?:proj-|svcacct-)?[A-Za-z0-9_-]{32,}"),
    ),
    ("Google key", token!(r"AIza[A-Za-z0-9_-]{35}")),
    ("Slack token", token!(r"xox[abprs]-[A-Za-z0-9-]{20,}")),
    ("Stripe key", token!(r"[rs]k_live_[A-Za-z0-9]{20,}")),
    ("npm token", token!(r"npm_[A-Za-z0-9]{36}\b")),
    (
        "JSON web token",
        token!(r"eyJ[A-Za-z0-9_-]{15,}\.eyJ[A-Za-z0-9_-]{15,}\.[A-Za-z0-9_-]{20,}"),
    ),
    (
        "URL password",
        concat!(
            r"(?-u)(?:\b|\\[bfnrt])[a-z][a-z0-9+]{2,}://",
            r#"[^\s:/@"'<>{}$]{1,40}:([^\s:/@"'<>{}$*]{8,})@[\w.-]+"#,
        ),
    ),
];

static PATTERNS: LazyLock<Result<Vec<Regex>, regex::Error>> =
    LazyLock::new(|| KINDS.iter().map(|(_, rx)| Regex::new(rx)).collect());

/// A text that passed the check. Only [`Cleared::check`] makes one, so what takes this type cannot be given a text
/// that skipped it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cleared {
    text: String,
    removed: Vec<Removed>,
}

/// How many secrets of one kind a text lost.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Removed {
    pub kind: String,
    pub count: usize,
}

/// The check could not finish, so nothing is sent. It holds nothing of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckFailed;

impl std::fmt::Display for CheckFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Not sent: the secret check failed")
    }
}

impl std::error::Error for CheckFailed {}

impl Cleared {
    /// The text with each secret replaced by `[secret removed]`.
    ///
    /// # Errors
    ///
    /// [`CheckFailed`] on an error or a panic inside. The panic's message is not printed.
    pub fn check(text: &str) -> Result<Self, CheckFailed> {
        quietly(|| {
            planted_fault(text)?;
            replace(text)
        })
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// What was replaced, one entry per kind found.
    #[must_use]
    pub fn removed(&self) -> &[Removed] {
        &self.removed
    }
}

/// Checks the texts of one request before they are cut to size, and adds up what they lost. A secret cut in half has no
/// format left to find, so a builder clears a text first and cuts what is left.
#[derive(Debug, Default)]
pub struct Clearing {
    removed: Vec<Removed>,
}

impl Clearing {
    pub fn text(&mut self, text: &str) -> Result<String, CheckFailed> {
        let Cleared { text, removed } = Cleared::check(text)?;
        add_up(&mut self.removed, &removed);
        Ok(text)
    }

    /// `diff`, a `git diff` of any number of files, with each hunk checked by itself, so a private key that one hunk cuts
    /// short takes nothing of the next, and one line for a file that is secret-named, by its old name too.
    pub fn diff(&mut self, diff: &str) -> Result<String, CheckFailed> {
        let mut cleared = String::with_capacity(diff.len());
        for file in pieces(diff, "\ndiff --git ") {
            if let Some(path) = secret_file(file) {
                // Its first line stays, as the readers of a diff find its files by it.
                let first = file.lines().next().unwrap_or_default();
                cleared.extend([first, "\n", NOT_KEPT, path, "\n"]);
                continue;
            }
            for hunk in pieces(file, "\n@@") {
                cleared.push_str(&self.text(hunk)?);
                if hunk.ends_with('\n') && !cleared.ends_with('\n') {
                    cleared.push('\n');
                }
            }
        }
        Ok(cleared)
    }

    /// Each of `texts`, checked by itself.
    pub(crate) fn texts(&mut self, texts: &[String]) -> Result<Vec<String>, CheckFailed> {
        texts.iter().map(|text| self.text(text)).collect()
    }

    /// What the texts lost, kind by kind.
    pub fn removed(self) -> Vec<Removed> {
        self.removed
    }
}

/// Adds `more` to `total`, kind by kind.
pub fn add_up(total: &mut Vec<Removed>, more: &[Removed]) {
    for one in more {
        match total.iter_mut().find(|sum| sum.kind == one.kind) {
            Some(sum) => sum.count += one.count,
            None => total.push(one.clone()),
        }
    }
}

/// What was removed, for the log: "1 GitHub token, 2 AWS key ID".
pub(crate) fn counted(removed: &[Removed]) -> String {
    let kinds: Vec<String> = (removed.iter())
        .map(|one| format!("{} {}", one.count, one.kind))
        .collect();
    kinds.join(", ")
}

/// `text` as a model was sent it, which a quote in its reply is compared with. Of a text the check fails on nothing was sent.
pub(crate) fn as_sent(text: &str) -> String {
    Cleared::check(text).map_or_else(|_failed| text.to_owned(), |cleared| cleared.text)
}

/// `text` cut before each `mark`, which starts with a line end that stays with the piece before it.
pub(crate) fn pieces<'a>(text: &'a str, mark: &str) -> Vec<&'a str> {
    let mut pieces = Vec::new();
    let mut from = 0;
    for (at, _) in text.match_indices(mark) {
        pieces.push(&text[from..=at]);
        from = at + 1;
    }
    pieces.push(&text[from..]);
    pieces
}

/// The path of the one file `diff` is of, when its new or its old name is one whose contents are never sent.
fn secret_file(diff: &str) -> Option<&str> {
    let header = diff.split("\n@@").next().unwrap_or(diff);
    let mut lines = header.lines();
    let path = lines.next()?.strip_prefix("diff --git ")?;
    let path = path.split(" b/").last()?.trim_end_matches('"');
    let names = [
        "--- ",
        "+++ ",
        "rename from ",
        "rename to ",
        "copy from ",
        "copy to ",
    ];
    lines
        .filter_map(|line| names.iter().find_map(|name| line.strip_prefix(name)))
        // Git ends a name that holds a space with a tab, and quotes one that holds a character it escapes.
        .map(|name| name.trim_end().trim_matches('"'))
        .chain([path])
        .any(|name| secret_named(name) == Some(Secret::Always))
        .then_some(path)
}

/// Where the secrets are, in order, none overlapping another, each with its place in `KINDS`.
fn spans(text: &str) -> Result<Vec<(Range<usize>, usize)>, CheckFailed> {
    static KEY_END: LazyLock<Result<Regex, regex::Error>> =
        LazyLock::new(|| Regex::new(r"(?-u)-----END (?:[A-Z]+ )?PRIVATE KEY-----"));
    let patterns = PATTERNS.as_ref().map_err(|_error| CheckFailed)?;
    let key_end = KEY_END.as_ref().map_err(|_error| CheckFailed)?;
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    for (kind, pattern) in patterns.iter().enumerate() {
        for captures in pattern.captures_iter(bytes) {
            let mut span = captures.get(1).ok_or(CheckFailed)?.range();
            if kind == 0 {
                // A block the text cuts short has no end: all that follows is the key.
                span.end = key_end
                    .find_at(bytes, span.start)
                    .map_or(bytes.len(), |end| end.end());
            }
            found.push((span, kind));
        }
    }
    found.sort_by_key(|(span, _)| span.start);
    let mut spans: Vec<(Range<usize>, usize)> = Vec::new();
    for (span, kind) in found {
        match spans.last_mut() {
            Some((last, first_kind)) if span.start < last.end => {
                last.end = last.end.max(span.end);
                *first_kind = (*first_kind).min(kind);
            }
            _ => spans.push((span, kind)),
        }
    }
    Ok(spans)
}

fn replace(text: &str) -> Result<Cleared, CheckFailed> {
    let mut cleared = String::with_capacity(text.len());
    let mut counts = [0; KINDS.len()];
    let mut from = 0;
    for (span, kind) in spans(text)? {
        cleared.push_str(text.get(from..span.start).ok_or(CheckFailed)?);
        cleared.push_str(GONE);
        counts[kind] += 1;
        from = span.end;
    }
    cleared.push_str(text.get(from..).ok_or(CheckFailed)?);
    let removed = KINDS
        .iter()
        .zip(counts)
        .filter(|(_, count)| *count > 0)
        .map(|((kind, _), count)| Removed {
            kind: (*kind).to_owned(),
            count,
        })
        .collect();
    Ok(Cleared {
        text: cleared,
        removed,
    })
}

thread_local! {
    static CHECKING: Cell<bool> = const { Cell::new(false) };
}

/// Runs `check`, giving [`CheckFailed`] for a panic in it. A panic's message can quote the text, so the hook that
/// prints it stays silent on this thread meanwhile. The hook is set once for the process and never put back, as
/// swapping it around each call would race with other threads.
fn quietly<T>(check: impl FnOnce() -> Result<T, CheckFailed>) -> Result<T, CheckFailed> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let print = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !CHECKING.get() {
                print(info);
            }
        }));
    });
    CHECKING.set(true);
    let result = panic::catch_unwind(AssertUnwindSafe(check));
    CHECKING.set(false);
    result.unwrap_or(Err(CheckFailed))
}

/// How [`fail_check_on`] makes the check fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Error,
    Panic,
}

static FAULTS: Mutex<Vec<(String, Fault)>> = Mutex::new(Vec::new());

/// For tests: from now on, in this process, the check of a text that holds `marker` fails. A test plants a marker of
/// its own, so tests beside it are not touched. A process a test starts takes its marker from
/// `PLOTKEEPER_FAIL_SECRET_CHECK` instead. Either can only refuse a text, never let one through.
pub fn fail_check_on(marker: &str, fault: Fault) {
    FAULTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((marker.to_owned(), fault));
}

fn planted_fault(text: &str) -> Result<(), CheckFailed> {
    if std::env::var("PLOTKEEPER_FAIL_SECRET_CHECK").is_ok_and(|marker| text.contains(&marker)) {
        return Err(CheckFailed);
    }
    let fault = FAULTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(marker, _)| text.contains(marker.as_str()))
        .map(|&(_, fault)| fault);
    match fault {
        None => Ok(()),
        Some(Fault::Error) => Err(CheckFailed),
        // The message quotes the text, as a real one could.
        Some(Fault::Panic) => panic!("the secret check stopped on {text}"),
    }
}
