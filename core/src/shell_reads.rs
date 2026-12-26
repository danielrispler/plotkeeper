//! Which file a shell command reads (spec #1556, "What the server says"), by the names of the programs that print one.
//! Codex has no other way to read; the rule is the same for every agent.
//!
//! It guesses from the command's text, with no look at the disk: what it cannot tell, such as a variable or a glob, names
//! no file.

use crate::checks::{Joiner, Nesting, Raw, Word, command_at, split, without_redirections};
use crate::paths;

/// The last file `inside` the checkout that `command`, run in folder `cwd`, reads: one named to `cat`, `head`, `tail`,
/// `nl`, `less`, `bat`, `sed -n` or `Get-Content` in a statement that writes no file, and not one of `not_found`, which the
/// command said were not there. Of a command that `failed`, only a read that surely ran counts ([`surely_ran`]). `None`
/// when it reads none.
pub(crate) fn last_read(
    command: &str,
    cwd: &str,
    not_found: &[String],
    failed: bool,
    inside: impl Fn(&str) -> bool,
) -> Option<String> {
    if cwd.is_empty() {
        return None;
    }
    let windows_line = paths::drive(cwd);
    // The folder each open subshell runs in, under its depth: `None` after a `cd` to one the text does not tell.
    let mut folders = vec![(0, Some(cwd.to_owned()))];
    let mut last = None;
    let statements = split(command);
    let sure = surely_ran(&statements);
    for (raw, sure) in statements.into_iter().zip(sure) {
        let Nesting { depth, least } = raw.nesting;
        while folders.pop_if(|f| f.0 > least).is_some() {}
        let folder = folders.last().and_then(|f| f.1.as_deref());
        let writes = raw.words.iter().any(|w| writes(w, windows_line));
        let words = without_redirections(raw.words);
        let mut words = words[command_at(&words)..]
            .iter()
            .map(|w| literal(w, windows_line));
        let Some(program) = words.next().flatten() else {
            continue;
        };
        if program == "cd" {
            let target = words.find(|w| !w.as_deref().is_some_and(|w| w.starts_with('-')));
            let target = target
                .flatten()
                .and_then(|to| resolve(folder, &to, windows_line));
            folders.pop_if(|f| f.0 == depth);
            folders.push((depth, target));
            continue;
        }
        if writes || failed && !sure {
            continue;
        }
        let named = files(&program, words).into_iter().flatten();
        let read = named
            .filter(|name| !name.is_empty() && !not_found.contains(name))
            .filter_map(|name| resolve(folder, &name, windows_line))
            .rfind(|path| inside(path));
        last = read.or(last);
    }
    last
}

/// For each of `statements`, whether it ran, and did not fail, as far as a command that failed can tell: it hangs on no
/// other statement, in parentheses or after `&&` or `||`; none before it may have ended the command or skipped it; and one
/// after it, outside its own pipe, is there to have failed.
fn surely_ran(statements: &[Raw]) -> Vec<bool> {
    const MAY_SKIP: [&str; 9] = [
        "set", "exit", "exec", "if", "for", "while", "until", "case", "{",
    ];
    // The group whose statements hang on one before them, and whether the rest of the command may not have run.
    let (mut hangs, mut skipped) = (None, false);
    let own_pipe = |at: usize| {
        let after = statements[at + 1..].iter();
        after.take_while(|s| s.before == Some(Joiner::Pipe)).count()
    };
    (statements.iter().enumerate())
        .map(|(at, statement)| {
            if matches!(statement.before, Some(Joiner::And | Joiner::Or)) {
                hangs = Some(statement.group);
            }
            skipped |= (statement.words.first()).is_some_and(|w| MAY_SKIP.contains(&&*w.text));
            !skipped
                && hangs != Some(statement.group)
                && statement.nesting.depth == 0
                && at + 1 + own_pipe(at) < statements.len()
        })
        .collect()
}

/// The files `program` prints, of its arguments `args`; `None` for one the text does not tell.
fn files(program: &str, args: impl Iterator<Item = Option<String>>) -> Vec<Option<String>> {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let name = name.to_ascii_lowercase();
    // Its one-letter flags that take a value, which may be the next word.
    let valued = match name.strip_suffix(".exe").unwrap_or(&name) {
        "cat" => "",
        "head" | "tail" => "cn",
        "nl" => "bdfhilnsvw",
        "less" => "bhjkoPptTxyz",
        "bat" => "lrHm",
        "sed" => "ef",
        "get-content" => return vec![content_path(args)],
        _ => return Vec::new(),
    };
    let (flags, mut files) = operands(args, valued);
    if valued == "ef" {
        // Without `-n` it is an edit's dry run at most, and with `-i` it writes the file.
        if !flags.contains('n') || flags.contains('i') {
            return Vec::new();
        }
        // The first word is the script, unless a flag gave it.
        if !flags.contains(['e', 'f']) && !files.is_empty() {
            files.remove(0);
        }
    }
    files
}

/// The one-letter flags among `args`, and the words that are neither a flag nor the value of one: of `valued`, or a long
/// one that a file may come before.
fn operands(
    mut args: impl Iterator<Item = Option<String>>,
    valued: &str,
) -> (String, Vec<Option<String>>) {
    const LONG: [&str; 5] = ["lines", "bytes", "line-range", "language", "style"];
    let (mut flags, mut operands) = (String::new(), Vec::new());
    while let Some(arg) = args.next() {
        let text = arg.as_deref().unwrap_or_default();
        if text == "--" {
            operands.extend(args);
            break;
        }
        if let Some(long) = text.strip_prefix("--") {
            if long.starts_with("in-place") {
                flags.push('i');
            }
            if LONG.contains(&long) {
                args.next();
            }
        } else if let Some(short) = text.strip_prefix('-') {
            let value = short.find(|c| valued.contains(c)).map(|at| at + 1);
            flags.push_str(&short[..value.unwrap_or(short.len())]);
            if value == Some(short.len()) {
                args.next();
            }
        } else if !text.starts_with('+') {
            operands.push(arg);
        }
    }
    (flags, operands)
}

/// The file PowerShell's `Get-Content` reads: its `-Path` or `-LiteralPath`, or else its first word that is no flag's
/// value.
fn content_path(mut args: impl Iterator<Item = Option<String>>) -> Option<String> {
    while let Some(arg) = args.next() {
        let text = arg.as_deref().unwrap_or_default().to_ascii_lowercase();
        match text.as_str() {
            "-path" | "-literalpath" => return args.next().flatten(),
            "-raw" | "-wait" | "-force" => {}
            _ if text.starts_with('-') => drop(args.next()),
            _ => return arg,
        }
    }
    None
}

/// `name` from `folder`, absolute, with its `.` and `..` followed; `None` for one longer than any system's paths, so that
/// a long command cannot build one up.
fn resolve(folder: Option<&str>, name: &str, windows_line: bool) -> Option<String> {
    let joined = if paths::absolute(name) {
        name.to_owned()
    } else {
        format!("{}/{name}", folder?)
    };
    if joined.len() > 4096 {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    let path = paths::read(&joined, windows_line);
    for part in path.split('/') {
        match part {
            "." => {}
            ".." => parts.truncate(parts.len().saturating_sub(1).max(1)),
            "" if parts.len() > 1 => {}
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// Each character of `word` without its quotes and escapes, and what it stood in: `'` or `"`, `\` for an escaped one, or
/// nothing. On Windows a `\` is a folder's end, but for one before a space (Git Bash).
fn unquoted(word: &Word, windows_line: bool) -> Vec<(char, Option<char>)> {
    let mut read = Vec::new();
    let mut quote = None;
    let mut chars = word.text.chars().peekable();
    while let Some(c) = chars.next() {
        let escapes = c == '\\'
            && chars.peek().is_some_and(|&next| match quote {
                None => !windows_line || next == ' ',
                Some('"') => !windows_line && "$`\"\\".contains(next),
                Some(_) => false,
            });
        match quote {
            _ if escapes => read.extend(chars.next().map(|next| (next, Some('\\')))),
            Some(open) if open == c => quote = None,
            None if matches!(c, '\'' | '"') => quote = Some(c),
            _ => read.push((c, quote)),
        }
    }
    read
}

/// The text `word` stands for; `None` when the shell makes it from something else: a variable, a command, a glob or the
/// home folder.
fn literal(word: &Word, windows_line: bool) -> Option<String> {
    let read = unquoted(word, windows_line);
    let expands = |&(c, quote): &(char, Option<char>)| match quote {
        None => "$`*?{".contains(c),
        Some(quote) => quote == '"' && "$`".contains(c),
    };
    if read.first() == Some(&('~', None)) || read.iter().any(expands) {
        return None;
    }
    Some(read.into_iter().map(|(c, _)| c).collect())
}

/// Whether `word` holds a `>` that sends output to a file: not one of errors (`2>`), nor one to another output (`>&2`).
fn writes(word: &Word, windows_line: bool) -> bool {
    let read = unquoted(word, windows_line);
    let Some(at) = read.iter().position(|&c| c == ('>', None)) else {
        return false;
    };
    let errors = matches!(read[..at], [('2', None)]);
    !errors && read.get(at + 1) != Some(&('&', None))
}
