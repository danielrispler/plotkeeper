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

/// Each kind by the words the page shows. A text that two kinds fit counts as the earlier one.
const KINDS: [&str; 11] = [
    PRIVATE_KEY,
    "AWS key ID",
    "GitHub token",
    "Anthropic key",
    "OpenAI key",
    "Google key",
    "Slack token",
    "Stripe key",
    "npm token",
    JSON_WEB_TOKEN,
    URL_PASSWORD,
];
const PRIVATE_KEY: &str = "private key";
const JSON_WEB_TOKEN: &str = "JSON web token";
const URL_PASSWORD: &str = "URL password";

/// How many characters follow a token's start.
#[derive(Clone, Copy)]
enum Length {
    /// So many, whatever follows.
    First(usize),
    /// So many, and then no letter or digit but those of a token that follows with nothing between.
    Exactly(usize),
    /// [`Length::Exactly`], and no small letter among them.
    Capitals(usize),
    /// So many or more, all of which go.
    AtLeast(usize),
}

/// The tokens that start with letters of their own: their kind, those letters, and how many characters follow, letters and
/// digits or one of the marks.
const TOKENS: [(&str, &str, Length, &str); 19] = [
    ("AWS key ID", "AKIA", Length::Capitals(16), ""),
    ("AWS key ID", "ASIA", Length::Capitals(16), ""),
    ("GitHub token", "ghp_", Length::AtLeast(36), "._-"),
    ("GitHub token", "gho_", Length::AtLeast(36), "._-"),
    ("GitHub token", "ghu_", Length::AtLeast(36), "._-"),
    ("GitHub token", "ghs_", Length::AtLeast(36), "._-"),
    ("GitHub token", "ghr_", Length::AtLeast(36), "._-"),
    ("GitHub token", "github_pat_", Length::AtLeast(60), "_"),
    ("Anthropic key", "sk-ant-", Length::AtLeast(24), "_-"),
    ("OpenAI key", "sk-", Length::AtLeast(32), "_-"),
    ("Google key", "AIza", Length::First(35), "_-"),
    ("Slack token", "xoxa-", Length::AtLeast(20), "-"),
    ("Slack token", "xoxb-", Length::AtLeast(20), "-"),
    ("Slack token", "xoxp-", Length::AtLeast(20), "-"),
    ("Slack token", "xoxr-", Length::AtLeast(20), "-"),
    ("Slack token", "xoxs-", Length::AtLeast(20), "-"),
    ("Stripe key", "rk_live_", Length::AtLeast(20), ""),
    ("Stripe key", "sk_live_", Length::AtLeast(20), ""),
    ("npm token", "npm_", Length::Exactly(36), ""),
];

/// What the check looks for with a pattern.
struct Patterns {
    /// A private key's first lines; its last one is `key_end`.
    key: Regex,
    key_end: Regex,
    /// The letters any of `TOKENS` or a JSON web token starts with.
    starts: Regex,
    /// A URL with a password, its first group, up to the `@`.
    url: Regex,
}

static PATTERNS: LazyLock<Result<Patterns, regex::Error>> = LazyLock::new(|| {
    // What stands between two lines of a key: line ends and their escapes, diff and comment marks, the quotes and signs of
    // strings put together, line numbers.
    let between = r"(?:[^A-Za-z0-9]|\\[nrt]|[0-9]{1,6}[^A-Za-z0-9+/=])";
    // The key starts on the BEGIN line or later, behind an encrypted key's headers. One that the text cuts short counts too.
    let key = format!(
        r"(?-u)-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----(?:{between}+(?:(?:Proc-Type|DEK-Info): [0-9A-Za-z,-]+{between}+)*[A-Za-z0-9](?:(?:\\*[A-Za-z0-9+/=]){{39}}|[A-Za-z0-9+/=]{{15,}}[^A-Za-z0-9]*\z)|[ \t]*(?:\r?\n|(?:\\r)?\\n)(?:\s|\\[nrt]|[+-])*[A-Za-z0-9+/=]*\z)"
    );
    let starts = TOKENS.map(|(_, start, ..)| start).join("|") + "|" + WEB_TOKEN;
    Ok(Patterns {
        key: Regex::new(&key)?,
        key_end: Regex::new(r"(?-u)-----END (?:[A-Z]+ )?PRIVATE KEY-----")?,
        starts: Regex::new(&starts)?,
        url: Regex::new(
            r#"(?-u)[A-Za-z][A-Za-z0-9+]{2,}://[^\s:/@"'<>{}$]{0,100}:([^\s:@"'<>{}]{8,})@"#,
        )?,
    })
});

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
    /// short takes nothing of the next, and one line for a file that is secret-named, by its old name too. A diff with text
    /// that belongs to no file it can tell fails the check, as that text may be a secret-named file's.
    pub fn diff(&mut self, diff: &str) -> Result<String, CheckFailed> {
        let mut cleared = String::with_capacity(diff.len());
        for file in pieces(diff, "\ndiff --git ") {
            let not_kept = file.starts_with(NOT_KEPT) && file.lines().count() == 1;
            if !(file.is_empty() || not_kept || file.starts_with("diff --git ")) {
                return Err(CheckFailed);
            }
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

/// What each of a JSON web token's first two parts starts with: `{"`, encoded.
const WEB_TOKEN: &str = "eyJ";

/// Whether a key or token may start at `at`: not inside a word. The letters of an escape before it are none of its word: a
/// `\n` or a `\u003d` in a string, a `%3D` in a URL, a terminal's colour.
fn starts_at(bytes: &[u8], at: usize) -> bool {
    let before = &bytes[..at];
    let Some((last, rest)) = before.split_last() else {
        return true;
    };
    let hex = |mark: &str, digits: usize| {
        let at = before.len().saturating_sub(digits);
        before[..at].ends_with(mark.as_bytes()) && before[at..].iter().all(u8::is_ascii_hexdigit)
    };
    let colour = || {
        let codes = (rest.iter().rev().take(20)).take_while(|b| b.is_ascii_digit() || **b == b';');
        let opened = rest[..rest.len() - codes.count()].strip_suffix(b"[");
        // The escape character, or what stands for it in a string.
        let escapes = [
            "\u{1b}", "^[", "\\x1b", "\\u001b", "\\u{1b}", "\\033", "\\e",
        ];
        opened.is_some_and(|before| {
            let ends = |e: &&str| before.len().checked_sub(e.len()).map(|at| &before[at..]);
            (escapes.iter()).any(|e| ends(e).is_some_and(|b| b.eq_ignore_ascii_case(e.as_bytes())))
        })
    };
    !last.is_ascii_alphanumeric()
        || rest.ends_with(b"\\") && b"bfnrt".contains(last)
        || hex("%", 2)
        || hex("%25", 2)
        || hex("\\x", 2)
        || hex("\\u", 4)
        || b"mK".contains(last) && colour()
}

/// Reads how far the characters of a token go. Starts that share one run read it once, so that no text takes longer than its
/// length asks for.
struct Runs<'a> {
    bytes: &'a [u8],
    /// The last run read, by who asked.
    known: [Range<usize>; TOKENS.len() + 3],
}

impl Runs<'_> {
    /// The end of the run from `from` of letters, digits and `marks`, which `who` always gives alike.
    fn end(&mut self, who: usize, from: usize, marks: &str) -> usize {
        let known = &mut self.known[who];
        if !(known.start..=known.end).contains(&from) {
            let held = |b: &&u8| b.is_ascii_alphanumeric() || marks.as_bytes().contains(b);
            *known = from..from + self.bytes[from..].iter().take_while(held).count();
        }
        known.end
    }

    /// The end and the kind of the token at `at`, if there is one.
    fn token(&mut self, at: usize) -> Option<(usize, &'static str)> {
        let bytes = self.bytes;
        let here = |from: usize, start: &str| bytes[from..].starts_with(start.as_bytes());
        for (who, (kind, start, length, marks)) in TOKENS.into_iter().enumerate() {
            if !here(at, start) {
                continue;
            }
            let from = at + start.len();
            let run = self.end(who, from, marks);
            let end = match length {
                Length::First(count) | Length::Exactly(count) | Length::Capitals(count) => {
                    from + count
                }
                // A full stop after a token ends the sentence.
                Length::AtLeast(count) => {
                    let stops = (bytes[from..run].iter().rev().take(3)).take_while(|b| **b == b'.');
                    (run - stops.count()).max(from + count)
                }
            };
            let next = || {
                let mut starts = TOKENS.iter().map(|(_, start, ..)| *start);
                here(end, WEB_TOKEN) || starts.any(|start| here(end, start))
            };
            let fits = end <= run
                && match length {
                    Length::First(_) | Length::AtLeast(_) => true,
                    Length::Exactly(_) => end == run || next(),
                    Length::Capitals(_) => {
                        let small = bytes[from..end].iter().any(u8::is_ascii_lowercase);
                        !small && (end == run || next())
                    }
                };
            if fits {
                return Some((end, kind));
            }
        }
        let mut from = at;
        for (part, least) in [15, 15, 20].into_iter().enumerate() {
            let last = part == 2;
            if !last {
                if !here(from, WEB_TOKEN) {
                    return None;
                }
                from += WEB_TOKEN.len();
            }
            let end = self.end(TOKENS.len() + part, from, "_-");
            if end < from + least || !last && !here(end, ".") {
                return None;
            }
            from = if last { end } else { end + 1 };
        }
        Some((from, JSON_WEB_TOKEN))
    }
}

/// Whether `password` is one, in a URL that goes on with `rest`, and not a name that stands for it. A password that holds a
/// `/` is one only when a plain host follows, as a path can hold an `@` too, with a version or a digest after it.
fn is_password(password: &[u8], rest: &[u8]) -> bool {
    let word = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_';
    let variable = |name: &[u8]| name.iter().all(word) || name.starts_with(b"(");
    let stands_for_one = password.strip_prefix(b"$").is_some_and(variable);
    let host = rest.iter().take_while(|b| word(b) || b".-".contains(b));
    let (host, after) = rest.split_at(host.count());
    if host.is_empty() {
        return false;
    }
    // A full stop after a host ends the sentence. A host of nothing else stands for one.
    let host = &host[..host.len() - host.iter().rev().take_while(|b| **b == b'.').count()];
    if stands_for_one || password.iter().all(|b| *b == b'*') {
        return false;
    }
    let Some(slash) = password.iter().position(|b| *b == b'/') else {
        return true;
    };
    let port = slash > 0 && password[..slash].iter().all(u8::is_ascii_digit);
    let dot = host.iter().rposition(|b| *b == b'.');
    let top = dot.map_or(&b""[..], |dot| &host[dot + 1..]);
    let named = host == b"localhost" || top.len() > 1 && top.iter().all(u8::is_ascii_alphabetic);
    let numbered = after.first() == Some(&b':') && after.get(1).is_some_and(u8::is_ascii_digit);
    let number = |part: &[u8]| part.iter().all(u8::is_ascii_digit);
    let mut parts = host.split(|b| *b == b'.');
    let address = parts.clone().count() == 4 && parts.clone().all(number);
    let version = parts.next().is_some_and(number) && !address;
    let digest = [&b"sha256"[..], b"sha512"].contains(&host);
    let ends = numbered || after.first() == Some(&b'/');
    !port && (named || ends && !version && !digest)
}

/// Where the secrets are, in order, none overlapping another, each with its place in `KINDS`.
fn spans(text: &str) -> Result<Vec<(Range<usize>, usize)>, CheckFailed> {
    let patterns = PATTERNS.as_ref().map_err(|_error| CheckFailed)?;
    let bytes = text.as_bytes();
    let mut found: Vec<(Range<usize>, &str)> = Vec::new();
    let mut from = 0;
    while let Some(key) = patterns.key.find_at(bytes, from) {
        // A commit's hash, which a comment under code that names the first line can start with, is no key's body.
        let hash = key.as_bytes().last_chunk::<40>();
        if hash.is_some_and(|hash| hash.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))) {
            from = key.end();
            continue;
        }
        // A block the text cuts short has no end: all that follows is the key.
        let end = patterns.key_end.find_at(bytes, key.start());
        from = end.map_or(bytes.len(), |end| end.end());
        found.push((key.start()..from, PRIVATE_KEY));
    }
    let mut runs = Runs {
        bytes,
        known: Default::default(),
    };
    let mut last_end = None;
    for start in patterns.starts.find_iter(bytes).map(|start| start.start()) {
        // In or right after a token, another needs nothing between.
        if !(last_end.is_some_and(|end| start <= end) || starts_at(bytes, start)) {
            continue;
        }
        if let Some((end, kind)) = runs.token(start) {
            last_end = last_end.max(Some(end));
            found.push((start..end, kind));
        }
    }
    for url in patterns.url.captures_iter(bytes) {
        let (whole, password) = (url.get(0), url.get(1));
        let (whole, password) = whole.zip(password).ok_or(CheckFailed)?;
        if is_password(password.as_bytes(), &bytes[whole.end()..]) {
            found.push((password.range(), URL_PASSWORD));
        }
    }
    let place = |kind| KINDS.iter().position(|known| *known == kind);
    let mut found = (found.into_iter())
        .map(|(span, kind)| Some((span, place(kind)?)))
        .collect::<Option<Vec<_>>>()
        .ok_or(CheckFailed)?;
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
        .map(|(kind, count)| Removed {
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
