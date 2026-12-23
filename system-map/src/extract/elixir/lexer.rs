//! The Elixir lexer: identifiers, punctuation and literals with their lines (spec #1451, "The lexer"). Comments, the
//! text of strings, heredocs and sigils, and character literals hold no code; the code a `#{…}` nests is read.

/// A token of Elixir code.
#[derive(Debug, PartialEq)]
pub(super) enum Tok {
    /// A name or keyword, its `?` or `!` included.
    Ident(String),
    /// A keyword key, `name:`, without its `:`.
    Key(String),
    /// A `.` that is no part of `..` or `...`.
    Dot,
    /// One character of punctuation. The code a `#{…}` nests sits between `(` and `)`, so it does not run on.
    Punct(char),
    /// An atom, `:name` or `:"…"`.
    Atom,
    /// Anything else: a string, sigil, number, character literal or longer operator.
    Other,
}

/// The deepest nesting of interpolated code, and of blocks, the reader takes: a file nested deeper is one it cannot lex,
/// so a crafted file cannot exhaust the stack, the time or the memory.
pub(super) const MAX_NESTING: usize = 256;

/// The tokens of `text`, each with the line it starts on; none when the reader cannot lex it: a string, heredoc, sigil
/// or interpolation that is never closed, or interpolation nested deeper than [`MAX_NESTING`].
pub(super) fn tokens(text: &str) -> Option<Vec<(Tok, u32)>> {
    let mut lexer = Lexer {
        text,
        at: 0,
        newlines: text.match_indices('\n').map(|(at, _)| at).collect(),
        nesting: 0,
        out: Vec::new(),
    };
    lexer.code(false)?;
    Some(lexer.out)
}

struct Lexer<'t> {
    text: &'t str,
    at: usize,
    /// The offsets of the newlines, to turn an offset into a line.
    newlines: Vec<usize>,
    /// How many interpolations the lexer is inside.
    nesting: usize,
    out: Vec<(Tok, u32)>,
}

fn ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl<'t> Lexer<'t> {
    fn rest(&self) -> &'t str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, word: &str) -> bool {
        let found = self.rest().starts_with(word);
        if found {
            self.at += word.len();
        }
        found
    }

    fn eat_while(&mut self, of: impl Fn(char) -> bool) {
        while self.peek().is_some_and(&of) {
            self.bump();
        }
    }

    fn push(&mut self, tok: Tok, at: usize) {
        let line = 1 + self.newlines.partition_point(|&n| n < at) as u32;
        self.out.push((tok, line));
    }

    /// Reads code to the end of the text, or, when `nested` (the code of a `#{`), to its closing `}`.
    fn code(&mut self, nested: bool) -> Option<()> {
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            let at = self.at;
            if c.is_whitespace() || c == '\u{feff}' {
                self.bump();
            } else if c == '#' {
                self.eat_while(|c| c != '\n');
            } else if c == '?' {
                // `?x` and `?\x`: an identifier takes its own `?`, so this one starts a character literal.
                self.bump();
                self.eat("\\");
                self.bump();
                self.push(Tok::Other, at);
            } else if c == '"' || c == '\'' {
                self.push(Tok::Other, at);
                self.quoted(true)?;
            } else if self.eat("~~~") || self.eat("<~") {
                self.push(Tok::Other, at);
            } else if c == '~' {
                self.tilde()?;
            } else if self.eat("::") {
                self.push(Tok::Other, at);
            } else if c == ':' {
                self.colon()?;
            } else if ident_start(c) {
                self.ident();
            } else if c.is_numeric() {
                self.eat_while(ident_char);
                self.push(Tok::Other, at);
            } else if self.eat("...") || self.eat("..") {
                self.push(Tok::Other, at);
            } else if c == '.' {
                self.bump();
                self.push(Tok::Dot, at);
            } else {
                self.bump();
                if c == '{' {
                    depth += 1;
                } else if c == '}' {
                    if nested && depth == 0 {
                        return Some(());
                    }
                    depth = depth.saturating_sub(1);
                }
                self.push(Tok::Punct(c), at);
            }
        }
        // A `#{` never closed leaves its string unclosed too, which fails there.
        Some(())
    }

    /// An identifier, or with a `:` right after it a keyword key.
    fn ident(&mut self) {
        let at = self.at;
        self.eat_while(ident_char);
        if !self.rest().starts_with("!=") && !self.eat("?") {
            self.eat("!");
        }
        let word = self.text[at..self.at].to_string();
        let key = !self.rest().starts_with("::") && self.eat(":");
        self.push(
            if key {
                Tok::Key(word)
            } else {
                Tok::Ident(word)
            },
            at,
        );
    }

    /// At a `:` that is no `::`: an atom, or the punctuation.
    fn colon(&mut self) -> Option<()> {
        let at = self.at;
        self.bump();
        match self.peek() {
            Some('"' | '\'') => {
                self.push(Tok::Atom, at);
                self.quoted(true)?;
            }
            Some(c) if ident_start(c) => {
                self.eat_while(|c| ident_char(c) || c == '@');
                if !self.eat("?") {
                    self.eat("!");
                }
                self.push(Tok::Atom, at);
            }
            _ => self.push(Tok::Punct(':'), at),
        }
        Some(())
    }

    /// At a `~`: a sigil, one lower-case letter or an upper-case letter and upper-case letters and digits, then a
    /// delimiter; else the punctuation.
    fn tilde(&mut self) -> Option<()> {
        let at = self.at;
        self.bump();
        let after = self.at;
        let letter = self.peek().filter(char::is_ascii_alphabetic);
        if let Some(letter) = letter {
            self.bump();
            if letter.is_ascii_uppercase() {
                self.eat_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
            }
        }
        let interpolates = letter.is_some_and(|c| c.is_ascii_lowercase());
        let close = match self.peek() {
            Some('(') => Some(")"),
            Some('[') => Some("]"),
            Some('{') => Some("}"),
            Some('<') => Some(">"),
            Some('/') => Some("/"),
            Some('|') => Some("|"),
            Some('"' | '\'') => None,
            _ => {
                self.at = after;
                self.push(Tok::Punct('~'), at);
                return Some(());
            }
        };
        if letter.is_none() {
            self.at = after;
            self.push(Tok::Punct('~'), at);
            return Some(());
        }
        self.push(Tok::Other, at);
        match close {
            Some(close) => {
                self.bump();
                self.string(close, false, interpolates)?;
            }
            None => self.quoted(interpolates)?,
        }
        // Its modifiers.
        self.eat_while(ident_char);
        Some(())
    }

    /// Reads the string or heredoc whose opening quote is here.
    fn quoted(&mut self, interpolates: bool) -> Option<()> {
        for close in ["\"\"\"", "'''"] {
            if self.eat(close) {
                return self.string(close, true, interpolates);
            }
        }
        let close = if self.bump()? == '"' { "\"" } else { "'" };
        self.string(close, false, interpolates)
    }

    /// Reads to `close`, which closes a heredoc only at the start of a line, after blanks. A backslash escapes the next
    /// character.
    fn string(&mut self, close: &str, heredoc: bool, interpolates: bool) -> Option<()> {
        loop {
            if self.rest().starts_with(close) {
                let before = self.text[..self.at].trim_end_matches([' ', '\t']);
                if !heredoc || before.ends_with('\n') {
                    self.at += close.len();
                    return Some(());
                }
            }
            if interpolates && self.rest().starts_with("#{") {
                if self.nesting == MAX_NESTING {
                    return None;
                }
                self.push(Tok::Punct('('), self.at);
                self.at += 2;
                self.nesting += 1;
                self.code(true)?;
                self.nesting -= 1;
                self.push(Tok::Punct(')'), self.at - 1);
            } else if self.bump()? == '\\' {
                self.bump();
            }
        }
    }
}

/// The lexer's text cases, asked of the reader directly: each would otherwise build a repository and run the check.
#[cfg(test)]
mod tests {
    use crate::extract::elixir::Reading;

    /// The modules of `Lib` that `text` mentions; none when it cannot be lexed.
    fn lib(text: &str) -> Option<Vec<String>> {
        let reading = Reading::read(text)?;
        Some(
            reading
                .mentions
                .into_iter()
                .map(|(name, _)| name)
                .filter(|name| name.starts_with("Lib."))
                .collect(),
        )
    }

    #[test]
    fn alias_like_text_in_a_comment_or_a_literal_names_nothing() {
        let mut texts: Vec<String> = [
            "# alias Lib.X",
            "x = \"alias Lib.X\"",
            "x = 'alias Lib.X'",
            "x = \"\"\"\nalias Lib.X\n\"\"\"",
            "x = '''\nalias Lib.X\n'''",
            "x = '''\nit's alias Lib.X\n'''",
            // A heredoc closes only at the start of a line.
            "x = \"\"\"\na \"\"\" alias Lib.X\n\"\"\"",
            // An escaped quote closes nothing, and an escaped `#{` opens nothing.
            "x = \"\\\" alias Lib.X\"",
            "x = \"\\#{Lib.X}\"",
            "x = \"\"\"\n\\\"\"\"\n\\#{Lib.X}\n\"\"\"",
            "x = :\"alias Lib.X\"",
            "x = [\"Lib.X\": 1]",
            // Character literals open no string and no comment, so the string after each is still a string.
            "x = [?\", \"alias Lib.X\"]",
            "x = [?#, \"alias Lib.X\"]",
            "x = [?\\\", \"alias Lib.X\"]",
            // Modifiers are no name, and `~~~` is an operator.
            "x = ~r/a/Lib.X",
            // A sigil ends at its first closing delimiter, with no nesting.
            "x = ~w(alias Lib.X ( \\) )",
        ]
        .map(String::from)
        .to_vec();
        for name in ["r", "w", "s", "H", "D", "R", "AB1"] {
            for (open, close) in [
                ("/", "/"),
                ("|", "|"),
                ("\"", "\""),
                ("'", "'"),
                ("(", ")"),
                ("[", "]"),
                ("{", "}"),
                ("<", ">"),
                ("\"\"\"\n", "\n\"\"\""),
                ("'''\n", "\n'''"),
            ] {
                texts.push(format!("x = ~{name}{open}alias Lib.X{close}"));
            }
        }
        // An upper-case sigil does not interpolate.
        texts.push("x = ~S(#{Lib.X})".into());
        texts.push("x = ~H\"\"\"\n#{Lib.X}\n\"\"\"".into());
        for text in texts {
            assert_eq!(lib(&text), Some(Vec::new()), "{text:?}");
            // What follows the literal is code again.
            let after = format!("{text}\nLib.After\n");
            assert_eq!(lib(&after), Some(vec!["Lib.After".into()]), "{after:?}");
        }
    }

    #[test]
    fn code_inside_an_interpolation_is_read_and_operators_hide_no_name() {
        for text in [
            "\"a #{Lib.X} b\"",
            "'a #{Lib.X} b'",
            "\"\"\"\n#{Lib.X}\n\"\"\"",
            "'''\n#{Lib.X}\n'''",
            ":\"a_#{Lib.X}\"",
            "~s(#{Lib.X})",
            "~r/#{Lib.X}/i",
            "~w\"\"\"\n#{Lib.X}\n\"\"\"",
            // Strings and braces inside an interpolation.
            "\"#{ %{a: \"}\"} |> Lib.X.f() }\"",
            "\"#{\"#{Lib.X}\"}\"",
            // `~~~` and `<~` are operators, so what follows opens no sigil.
            "a ~~~s(Lib.X)",
            "a <~s(Lib.X)",
            "x::Lib.X",
            "Lib.X!=y",
            "1..Lib.X.max()",
            "a...Lib.X",
            "x :: Lib.X",
            "[a: Lib.X]",
            "x != Lib.X",
            "f(??, Lib.X)",
            "[:?, Lib.X]",
        ] {
            assert_eq!(lib(text), Some(vec!["Lib.X".into()]), "{text:?}");
        }
    }
}
