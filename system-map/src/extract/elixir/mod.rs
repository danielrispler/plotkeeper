//! The `elixir-references` extractor: every mention of a module in the code of production `.ex` files, read as text with
//! no `elixir` or `mix` run (ADR 0002), paired with the files that declare the modules (spec #1451).

mod lexer;

use std::collections::{BTreeMap, BTreeSet};

use lexer::{MAX_NESTING, Tok, tokens};

use super::{
    Extractor, Output, Pair, Repo, Unsure,
    names::{Lookup, Names},
};

pub(crate) struct ElixirReferences;

impl Extractor for ElixirReferences {
    fn name(&self) -> &'static str {
        "elixir-references"
    }

    fn reads(&self, file: &str) -> bool {
        file.ends_with(".ex") || file.ends_with(".exs")
    }

    /// An `.exs` file, a test file, or one the reader cannot lex. The path is judged first, so a file it skips is never
    /// read.
    fn skips(&self, repo: &Repo, file: &str) -> bool {
        skips_path(file)
            || repo
                .read(file)
                .and_then(|text| Reading::read(&text))
                .is_none()
    }

    fn skips_test(&self, _repo: &Repo, file: &str) -> bool {
        in_test_folder(file) || file.ends_with("_test.exs")
    }

    fn extract(&self, repo: &Repo) -> Output {
        elixir_references(repo)
    }

    #[cfg(test)]
    fn fixture(&self) -> super::contract::Fixture {
        use super::contract::{Case, Fixture, MissingConfig};
        // The module a file declares: `lib/a.ex` is `A`.
        fn module(file: &str) -> String {
            let name = file.rsplit('/').next().unwrap_or(file);
            name.trim_end_matches(".ex").to_uppercase()
        }
        Fixture {
            support: Vec::new(),
            source: |name| format!("lib/{name}.ex"),
            importing: |from, to| {
                format!(
                    "defmodule {} do\n  alias {}\nend\n",
                    module(from),
                    module(to)
                )
            },
            plain: |name| format!("defmodule {} do\nend\n", module(name)),
            missing_config: MissingConfig::None,
            malformed_config: None,
            test_file: Some(|name| format!("test/support/{name}.ex")),
            skip: vec![(
                Case::MalformedConfig,
                "elixir-references has no config file",
            )],
        }
    }
}

fn skips_path(file: &str) -> bool {
    file.ends_with(".exs") || in_test_folder(file)
}

/// Whether a folder named `test` is in the path of `file` with no folder named `lib` before it.
fn in_test_folder(file: &str) -> bool {
    let (folders, _) = file.rsplit_once('/').unwrap_or(("", file));
    folders.split('/').find(|&f| f == "lib" || f == "test") == Some("test")
}

/// Each file paired with the files that declare the modules it mentions.
fn elixir_references(repo: &Repo) -> Output {
    let readings: BTreeMap<&str, Reading> = repo
        .files()
        .iter()
        .filter(|&&f| ElixirReferences.reads(f) && !repo.is_ignored(f) && !skips_path(f))
        .filter_map(|&f| Some((f, Reading::read(&repo.read(f)?)?)))
        .collect();
    let mut index: Names<String> = Names::new();
    for (&file, reading) in &readings {
        for module in &reading.modules {
            index.register(module, file.to_string());
        }
    }
    let mut found = Output::default();
    for (&file, reading) in &readings {
        for (name, line) in &reading.mentions {
            if reading.modules.contains(name) {
                continue;
            }
            match index.lookup(name) {
                Lookup::One(to) => found.pairs.push(Pair::at(file, to, *line)),
                Lookup::Ambiguous(targets) => found.unsure.push(Unsure {
                    file: file.to_string(),
                    name: name.clone(),
                    reason: "declared twice".into(),
                    candidates: targets.into_iter().cloned().collect(),
                }),
                Lookup::Unknown => {}
            }
        }
    }
    found
}

/// What the reader takes from an Elixir file: the modules it declares and the names it mentions, each written out in
/// full, with the line where it starts.
#[derive(Debug, Default)]
struct Reading {
    modules: BTreeSet<String>,
    mentions: Vec<(String, u32)>,
}

/// A `do` or `fn` block, or the file.
#[derive(Debug, Default)]
struct Frame {
    /// The aliases made in this block: a short name and the module it stands for, or none when it names no module.
    aliases: BTreeMap<String, Option<String>>,
    /// What `__MODULE__` stands for: none at the top, in a `quote` or `defimpl` block and in a module whose name is not
    /// written out.
    module: Option<String>,
    /// Whether a `defmodule` here declares nothing.
    opaque: bool,
}

/// A `quote`, `defmodule`, `defprotocol` or `defimpl` whose `do` block has not opened yet.
struct Pending {
    /// The module the block is: none in one that declares nothing.
    module: Option<String>,
    /// The bracket depth of its arguments: a `do:` there makes it a one-liner, which opens no block.
    depth: usize,
}

/// A module name as the code writes it, one segment or more, expanded.
struct Named {
    /// The full name; none when it names no module.
    full: Option<String>,
    /// Its last written segment.
    last: String,
    line: u32,
}

type Tokens = [(Tok, u32)];

fn ident(tokens: &Tokens, at: usize) -> Option<&str> {
    match tokens.get(at) {
        Some((Tok::Ident(word), _)) => Some(word),
        _ => None,
    }
}

fn is_punct(tokens: &Tokens, at: usize, c: char) -> bool {
    matches!(tokens.get(at), Some((Tok::Punct(p), _)) if *p == c)
}

fn is_dot(tokens: &Tokens, at: usize) -> bool {
    matches!(tokens.get(at), Some((Tok::Dot, _)))
}

/// Whether the tokens at `a` and `b` are there and start on one line.
fn same_line(tokens: &Tokens, a: usize, b: usize) -> bool {
    matches!((tokens.get(a), tokens.get(b)), (Some((_, a)), Some((_, b))) if a == b)
}

/// Whether `word` can start a module name.
fn is_module_word(word: &str) -> bool {
    word == "__MODULE__" || word.starts_with(char::is_uppercase)
}

/// The capitalised segments joined by `.` at `at`, and the token after them.
fn segments(tokens: &Tokens, mut at: usize) -> (Vec<&str>, usize) {
    let mut found = Vec::new();
    while let Some(word) = ident(tokens, at).filter(|w| is_module_word(w)) {
        found.push(word);
        at += 1;
        let another = is_dot(tokens, at)
            && ident(tokens, at + 1).is_some_and(|w| w.starts_with(char::is_uppercase));
        if !another {
            break;
        }
        at += 1;
    }
    (found, at)
}

/// The longest module name, in characters: Elixir takes no longer atom, and a crafted file would hold one many times.
const MAX_NAME: usize = 255;

/// `name`, or none when it is longer than [`MAX_NAME`].
fn capped(name: String) -> Option<String> {
    (name.chars().count() <= MAX_NAME).then_some(name)
}

/// The full name `segments` stands for where `frames` are open: the first segment replaced by the alias in scope,
/// `__MODULE__` by the enclosing module, and a leading `Elixir` dropped; none when that is no module's name.
fn expand(segments: &[&str], frames: &[Frame]) -> Option<String> {
    let (&first, rest) = segments.split_first()?;
    let first = match first {
        "Elixir" => return capped(rest.join(".")).filter(|name| !name.is_empty()),
        "__MODULE__" => frames.last()?.module.clone()?,
        _ => match frames.iter().rev().find_map(|f| f.aliases.get(first)) {
            Some(alias) => alias.clone()?,
            None => first.to_string(),
        },
    };
    capped(
        std::iter::once(first.as_str())
            .chain(rest.iter().copied())
            .collect::<Vec<_>>()
            .join("."),
    )
}

/// The names written at `at`, a module word: one, or each member of a grouped `A.{B, C.D}`; and the token after them.
fn names(tokens: &Tokens, at: usize, frames: &[Frame]) -> (Vec<Named>, usize) {
    let (base, mut end) = segments(tokens, at);
    let named = |full, parts: &[&str], line| Named {
        full,
        last: parts.last().map_or_else(String::new, ToString::to_string),
        line,
    };
    let prefix = expand(&base, frames);
    if !(is_dot(tokens, end) && is_punct(tokens, end + 1, '{')) {
        return (vec![named(prefix, &base, tokens[at].1)], end);
    }
    end += 2;
    // Each member would copy the prefix, however long: one that is no name, but for a lone `Elixir`, gives none.
    let written = prefix.is_some() || base == ["Elixir"];
    let mut found = Vec::new();
    while end < tokens.len() && !is_punct(tokens, end, '}') {
        let (member, next) = segments(tokens, end);
        if member.is_empty() {
            end += 1;
        } else {
            let full = written
                .then(|| [&base[..], &member[..]].concat())
                .and_then(|parts| expand(&parts, frames));
            found.push(named(full, &member, tokens[end].1));
            end = next;
        }
    }
    (found, end + 1)
}

/// The token after the value at `at`, one token or a bracketed run; none when the brackets do not close, or nest deeper
/// than [`MAX_NESTING`]: each nested directive reads its own run, so a crafted file would take quadratic time.
fn past_value(tokens: &Tokens, mut at: usize) -> Option<usize> {
    let mut depth = 0usize;
    loop {
        match &tokens.get(at)?.0 {
            Tok::Punct('[' | '{' | '(') => depth += 1,
            Tok::Punct(']' | '}' | ')') => depth = depth.checked_sub(1)?,
            _ => {}
        }
        at += 1;
        if depth == 0 {
            return Some(at);
        }
        if depth > MAX_NESTING {
            return None;
        }
    }
}

/// The token of the name that `as:` gives, among the options after the `,` at `at`, in any order, bracketed or not.
fn as_option(tokens: &Tokens, mut at: usize) -> Option<usize> {
    if !is_punct(tokens, at, ',') {
        return None;
    }
    at += 1;
    if is_punct(tokens, at, '[') {
        at += 1;
    }
    while let Some((Tok::Key(key), _)) = tokens.get(at) {
        at += 1;
        if key == "as" {
            return ident(tokens, at).is_some().then_some(at);
        }
        at = past_value(tokens, at)?;
        if !is_punct(tokens, at, ',') {
            break;
        }
        at += 1;
    }
    None
}

impl Reading {
    /// What `text` holds; none when the reader cannot lex it, or its blocks nest deeper than [`MAX_NESTING`].
    fn read(text: &str) -> Option<Reading> {
        let tokens = tokens(text)?;
        let mut walk = Walk {
            tokens: &tokens,
            frames: vec![Frame::default()],
            pending: None,
            depth: 0,
            as_name: None,
            found: Reading::default(),
        };
        let mut at = 0;
        while at < tokens.len() {
            at = walk.token(at);
            // The file is a frame too.
            if walk.frames.len() > MAX_NESTING + 1 {
                return None;
            }
        }
        Some(walk.found)
    }
}

/// The walk over a file's tokens.
struct Walk<'t> {
    tokens: &'t Tokens,
    /// The open blocks, the file first.
    frames: Vec<Frame>,
    pending: Option<Pending>,
    /// The bracket depth.
    depth: usize,
    /// The token of the name after an `as:`, which is no mention.
    as_name: Option<usize>,
    found: Reading,
}

impl Walk<'_> {
    /// The innermost open block; the file's is never closed.
    fn frame(&mut self) -> &mut Frame {
        let last = self.frames.len() - 1;
        &mut self.frames[last]
    }

    /// Reads what starts at `at`, and gives the token after it.
    fn token(&mut self, at: usize) -> usize {
        let tokens = self.tokens;
        match &tokens[at].0 {
            Tok::Punct('(' | '[' | '{') => self.depth += 1,
            Tok::Punct(')' | ']' | '}') => self.depth = self.depth.saturating_sub(1),
            Tok::Key(key) => {
                if key == "do" && self.pending.as_ref().is_some_and(|p| p.depth == self.depth) {
                    self.pending = None;
                }
            }
            // A name after a `.` is a member: `range.end`, `x.Foo`.
            Tok::Ident(word) if !(at > 0 && is_dot(tokens, at - 1)) => return self.word(word, at),
            _ => {}
        }
        at + 1
    }

    fn word(&mut self, word: &str, at: usize) -> usize {
        match word {
            "do" | "fn" => self.open(word == "do"),
            "end" if self.frames.len() > 1 => {
                self.frames.pop();
            }
            "alias" | "require" | "quote" | "defmodule" | "defprotocol" | "defimpl"
                if self.is_name(at) => {}
            "quote" if !self.is_quote(at) => {}
            "quote" | "defimpl" => self.wait(None, self.paren(at)),
            "defmodule" | "defprotocol" => return self.declaration(at),
            "alias" | "require" => return self.directive(word, at),
            _ if is_module_word(word) && self.as_name != Some(at) => {
                let (found, end) = names(self.tokens, at, &self.frames);
                for name in found {
                    self.mention(&name);
                }
                return end;
            }
            _ => {}
        }
        at + 1
    }

    fn mention(&mut self, name: &Named) {
        let mention = name.full.clone().map(|full| (full, name.line));
        self.found.mentions.extend(mention);
    }

    /// Opens a `do` or `fn` block; a `do` takes what waits for it.
    fn open(&mut self, is_do: bool) {
        let outer = self.frame();
        let mut frame = Frame {
            aliases: BTreeMap::new(),
            module: outer.module.clone(),
            opaque: outer.opaque,
        };
        let depth = self.depth;
        if is_do && let Some(pending) = self.pending.take_if(|p| depth <= p.depth) {
            frame.opaque = pending.module.is_none();
            frame.module = pending.module;
        }
        self.frames.push(frame);
    }

    /// The next `do` block at the depth of these arguments is `module`'s, or declares nothing with none.
    fn wait(&mut self, module: Option<String>, paren: usize) {
        self.pending = Some(Pending {
            module,
            depth: self.depth + paren,
        });
    }

    /// Whether the `quote` at `at` is the special form, not a variable of that name: its block or an argument follows on
    /// its line.
    fn is_quote(&self, at: usize) -> bool {
        let (tokens, next) = (self.tokens, at + 1);
        let takes_a_block = match tokens.get(next) {
            Some((Tok::Key(_) | Tok::Punct('(' | '@'), _)) => true,
            // `quote [location: :keep]`; `quote[:a]` reads a variable.
            Some((Tok::Punct('['), _)) => matches!(tokens.get(next + 1), Some((Tok::Key(_), _))),
            Some((Tok::Ident(word), _)) => !matches!(
                word.as_str(),
                "and"
                    | "or"
                    | "not"
                    | "in"
                    | "when"
                    | "end"
                    | "else"
                    | "after"
                    | "rescue"
                    | "catch"
            ),
            _ => false,
        };
        let before = at.checked_sub(1).and_then(|p| ident(tokens, p));
        takes_a_block
            && same_line(tokens, at, next)
            && !matches!(before, Some("case" | "if" | "unless"))
    }

    /// Whether the word at `at` is the name of an attribute or a function, as in `@alias` and `def quote(x)`.
    fn is_name(&self, at: usize) -> bool {
        let Some(before) = at.checked_sub(1) else {
            return false;
        };
        let names = is_punct(self.tokens, before, '@')
            || matches!(
                ident(self.tokens, before),
                Some(
                    "def"
                        | "defp"
                        | "defmacro"
                        | "defmacrop"
                        | "defdelegate"
                        | "spec"
                        | "callback"
                        | "macrocallback"
                        | "type"
                        | "typep"
                        | "opaque"
                        | "defguard"
                        | "defguardp"
                )
            );
        names && same_line(self.tokens, before, at)
    }

    /// One when a `(` follows the word at `at`, else zero.
    fn paren(&self, at: usize) -> usize {
        usize::from(is_punct(self.tokens, at + 1, '('))
    }

    /// Reads the `defmodule` or `defprotocol` at `at` and its name.
    fn declaration(&mut self, at: usize) -> usize {
        let paren = self.paren(at);
        let (name, end) = segments(self.tokens, at + 1 + paren);
        // A name such as `unquote(name)` or `A.unquote(name)` is not written out.
        let written = !name.is_empty() && !is_dot(self.tokens, end);
        let module = if written && !self.frame().opaque {
            self.declare(&name)
        } else {
            None
        };
        self.found.modules.extend(module.clone());
        self.wait(module, paren);
        if !written {
            return at + 1;
        }
        self.depth += paren;
        end
    }

    /// Declares the module written as `name` here and gives its full name. A nested `B.C` inside `A` also aliases `B` to
    /// `A.B`.
    fn declare(&mut self, name: &[&str]) -> Option<String> {
        let first = name[0];
        match self.frame().module.clone() {
            Some(outer) if first != "Elixir" && first != "__MODULE__" => {
                let short = capped(format!("{outer}.{first}"));
                self.frame().aliases.insert(first.to_string(), short);
                capped(format!("{outer}.{}", name.join(".")))
            }
            _ => expand(name, &self.frames),
        }
    }

    /// Reads the `alias` or `require` at `at`: the names it mentions and the aliases it makes.
    fn directive(&mut self, word: &str, at: usize) -> usize {
        let paren = self.paren(at);
        let target = at + 1 + paren;
        // A newline ends a variable of that name: what follows is no argument.
        if paren == 0 && !same_line(self.tokens, at, target) {
            return at + 1;
        }
        if !ident(self.tokens, target).is_some_and(is_module_word) {
            if matches!(
                self.tokens.get(target),
                Some((Tok::Atom | Tok::Ident(_), _))
            ) {
                self.unwritten(target + 1);
            }
            return at + 1;
        }
        let (found, end) = names(self.tokens, target, &self.frames);
        // `alias A.unquote(x)`: `A` is only a mention.
        if is_dot(self.tokens, end) {
            for name in found {
                self.mention(&name);
            }
            self.unwritten(end);
            self.depth += paren;
            return end;
        }
        self.as_name = as_option(self.tokens, end);
        let short = self.as_name.and_then(|a| ident(self.tokens, a));
        for name in found {
            self.mention(&name);
            // A plain `require` makes no alias.
            if word == "alias" || short.is_some() {
                let last = name.full.as_deref().and_then(|f| f.rsplit('.').next());
                let short = short.or(last).unwrap_or(&name.last).to_string();
                self.frame().aliases.insert(short, name.full);
            }
        }
        self.depth += paren;
        end
    }

    /// Reads the `as:` of a directive whose module is an Erlang one or not written out (`:name`, `:"a#{x}"`,
    /// `unquote(x).B`, `A.unquote(x)`), its calls and members from `end` on: the name it gives then names nothing.
    fn unwritten(&mut self, end: usize) {
        let mut end = Some(end);
        while let Some(at) =
            end.filter(|&e| is_punct(self.tokens, e, '(') || is_dot(self.tokens, e))
        {
            end = past_value(self.tokens, at + usize::from(is_dot(self.tokens, at)));
        }
        self.as_name = end.and_then(|e| as_option(self.tokens, e));
        if let Some(short) = self.as_name.and_then(|a| ident(self.tokens, a)) {
            self.frame().aliases.insert(short.to_string(), None);
        }
    }
}
