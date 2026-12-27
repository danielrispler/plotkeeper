//! Kotlin's tokens, as far as the reader needs them (#1410, "Reader"): keywords, names, punctuation and string literals
//! with their lines. Comments, the text of strings and character literals hold no code; the code a string template nests
//! is read.

/// A token of Kotlin code.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Tok<'t> {
    /// A hard keyword, which is no name unless it stands in backticks.
    Keyword(&'t str),
    /// A name, a soft keyword such as `private` or `import` among them; one in backticks is held without them.
    Name(&'t str),
    /// A string, with its raw text.
    Literal(&'t str),
    /// One character of punctuation. The code of a string template sits between `(` and `)`.
    Punct(char),
    /// A number or a character literal.
    Other,
}

/// The words that are never a name without backticks.
const HARD_KEYWORDS: &[&str] = &[
    "as",
    "break",
    "class",
    "continue",
    "do",
    "else",
    "false",
    "for",
    "fun",
    "if",
    "in",
    "interface",
    "is",
    "null",
    "object",
    "package",
    "return",
    "super",
    "this",
    "throw",
    "true",
    "try",
    "typealias",
    "typeof",
    "val",
    "var",
    "when",
    "while",
];

/// The deepest nesting of string templates the reader takes: a file nested deeper is one it cannot lex, so a crafted
/// file cannot exhaust the stack.
const MAX_NESTING: usize = 256;

/// The tokens of `text`, each with the line it starts on; none when the reader cannot lex it: a comment, string,
/// character literal, backtick name or template that is never closed, or templates nested deeper than [`MAX_NESTING`].
pub(super) fn tokens(text: &str) -> Option<Vec<(Tok<'_>, u32)>> {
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
    /// How many `${…}` templates the lexer is inside.
    nesting: usize,
    out: Vec<(Tok<'t>, u32)>,
}

fn name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn name_char(c: char) -> bool {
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

    /// Passes over the characters `of` takes, and gives them.
    fn eat_while(&mut self, of: impl Fn(char) -> bool) -> &'t str {
        let rest = self.rest();
        let run = &rest[..rest.find(|c| !of(c)).unwrap_or(rest.len())];
        self.at += run.len();
        run
    }

    fn push(&mut self, tok: Tok<'t>, at: usize) {
        let line = 1 + self.newlines.partition_point(|&n| n < at) as u32;
        self.out.push((tok, line));
    }

    /// Reads code to the end of the text, or, when `nested` (the code of a `${`), to its closing `}`.
    fn code(&mut self, nested: bool) -> Option<()> {
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            let at = self.at;
            if c.is_whitespace() || c == '\u{feff}' {
                self.bump();
            } else if self.eat("//") {
                self.eat_while(|c| c != '\n');
            } else if self.eat("/*") {
                self.comment()?;
            } else if name_start(c) || c == '`' {
                self.name()?;
            } else if c == '"' {
                self.string(1)?;
            } else if c == '$' {
                let dollars = self.eat_while(|c| c == '$').len();
                if self.peek() == Some('"') {
                    self.string(dollars)?;
                } else {
                    self.push(Tok::Other, at);
                }
            } else if c == '\'' {
                self.character()?;
            } else if c.is_numeric() {
                self.eat_while(name_char);
                self.push(Tok::Other, at);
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
        // A `${` never closed leaves its string unclosed too, which fails there.
        Some(())
    }

    /// Past the `/*` of a comment: to the `*/` that closes it, since comments nest.
    fn comment(&mut self) -> Option<()> {
        let mut depth = 1usize;
        while depth > 0 {
            if self.eat("/*") {
                depth += 1;
            } else if self.eat("*/") {
                depth -= 1;
            } else {
                self.bump()?;
            }
        }
        Some(())
    }

    /// At a name, a keyword or a backtick.
    fn name(&mut self) -> Option<()> {
        let at = self.at;
        let tok = if self.eat("`") {
            let name = self.eat_while(|c| c != '`' && c != '\n');
            if !self.eat("`") {
                return None;
            }
            Tok::Name(name)
        } else {
            let word = self.eat_while(name_char);
            if HARD_KEYWORDS.contains(&word) {
                Tok::Keyword(word)
            } else {
                Tok::Name(word)
            }
        };
        self.push(tok, at);
        Some(())
    }

    /// At the `'` of a character literal, which ends on its line.
    fn character(&mut self) -> Option<()> {
        self.push(Tok::Other, self.at);
        self.bump();
        loop {
            match self.bump()? {
                '\'' => return Some(()),
                '\n' => return None,
                '\\' => {
                    self.bump();
                }
                _ => {}
            }
        }
    }

    /// At the opening quote of a string whose templates start with `dollars` dollar signs. A plain string ends on its
    /// line, its templates apart, and a backslash escapes the next character. A raw string has no escapes and ends at
    /// the last three of a run of quotes.
    fn string(&mut self, dollars: usize) -> Option<()> {
        let slot = self.out.len();
        self.push(Tok::Literal(""), self.at);
        let raw = self.eat("\"\"\"");
        if !raw {
            self.bump();
        }
        let start = self.at;
        loop {
            let at = self.at;
            let c = self.peek()?;
            if raw && self.rest().starts_with("\"\"\"") {
                self.eat_while(|c| c == '"');
                self.out[slot].0 = Tok::Literal(&self.text[start..self.at - 3]);
                return Some(());
            } else if !raw && c == '"' {
                self.bump();
                self.out[slot].0 = Tok::Literal(&self.text[start..at]);
                return Some(());
            } else if !raw && c == '\n' {
                return None;
            } else if c == '$' {
                if self.eat_while(|c| c == '$').len() >= dollars {
                    self.template()?;
                }
            } else {
                self.bump();
                if !raw && c == '\\' && self.peek() != Some('\n') {
                    self.bump();
                }
            }
        }
    }

    /// Whether a backtick name that closes on its line starts here: in a string, any other backtick is text.
    fn at_closed_backticks(&self) -> bool {
        self.rest().strip_prefix('`').is_some_and(|name| {
            name.find(['`', '\n'])
                .is_some_and(|end| end > 0 && name[end..].starts_with('`'))
        })
    }

    /// Past the dollar signs of a string: a template, `{…}` or a name, or plain text.
    fn template(&mut self) -> Option<()> {
        let at = self.at;
        let c = self.peek()?;
        if c == '{' {
            if self.nesting == MAX_NESTING {
                return None;
            }
            self.push(Tok::Punct('('), at);
            self.bump();
            self.nesting += 1;
            self.code(true)?;
            self.nesting -= 1;
            self.push(Tok::Punct(')'), self.at - 1);
        } else if name_start(c) || self.at_closed_backticks() {
            self.push(Tok::Punct('('), at);
            self.name()?;
            self.push(Tok::Punct(')'), at);
        }
        Some(())
    }
}

/// The lexer's text cases, asked of the reader directly: each would otherwise build a repository and run the check.
#[cfg(test)]
mod tests {
    use crate::extract::kotlin::Unit;

    /// The top-level names `text` declares, a file of package `p`; none when it cannot be lexed.
    fn declared(text: &str) -> Option<Vec<String>> {
        let text = format!("package p\n{text}\nclass After\n");
        let unit = Unit::read(&text)?;
        Some(unit.declarations.iter().map(|d| d.name.into()).collect())
    }

    /// The names of `X`, `Y` and `Z` that `text` mentions.
    fn mentioned(text: &str) -> Vec<String> {
        let text = format!("package p\n{text}\n");
        let unit = Unit::read(&text).unwrap_or_else(|| panic!("cannot lex {text:?}"));
        let names = unit.mentions.iter().filter(|m| "XYZ".contains(**m));
        names.map(ToString::to_string).collect()
    }

    #[test]
    fn text_in_a_comment_or_a_literal_declares_nothing_and_the_code_after_it_is_read() {
        for text in [
            "// class X",
            "/* class X */",
            "/** class X */",
            "/**/",
            // Comments nest, and a string in one opens nothing.
            "/* a /* b */ class X */",
            "/* a /* b /* c */ */ class X */",
            "/* \" */",
            // A line comment inside a comment ends nothing, and a comment's opening in a line comment opens nothing.
            "/* // */",
            "// /*",
            "val s = \"class X\"",
            "val s = \"\\\" class X\"",
            "val s = \"\\\\\"",
            "val s = \"/*\"",
            "val s = \"\"",
            "val s = \"\"\"\nclass X\n\"\"\"",
            // A raw string has no escapes, holds quotes, and may end in quotes of its own.
            "val s = \"\"\"\\\"\"\"",
            "val s = \"\"\"a \"\" class X\"\"\"",
            "val s = \"\"\"class X\"\"\"\"",
            "val s = \"\"\"class X\"\"\"\"\"",
            "val s = \"\"\"\"\"\"",
            "val s = \"\"\"\"class X\"\"\"",
            // A character literal opens no string and no bracket.
            "val s = '\"'",
            "val s = '\\''",
            "val s = '{'",
            "val s = '\\u007b'",
            // A template holds strings and braces of its own, and declares nothing at the top level.
            "val s = \"${ if (a) \"}\" else { \"{\" } }\"",
            "val s = \"${ \"${ \"class X\" }\" }\"",
            "val s = \"${ object { class X } }\"",
            "val s = \"${ class X }\"",
            "val s = \"\"\"${ \"\"\"}\"\"\" }\"\"\"",
            "val s = \"${ /* } */ '}' }\"",
            "val s = \"${\n1\n}\"",
            "val s = \"\\${\"",
            "val s = \"$\"",
            "val s = \"$ {\"",
            "val s = \"$`a b`\"",
            // A dollar sign before a backtick that closes no name on its line is text.
            "val s = \"`$`\"",
            "val s = \"$`a\"",
            "val s = \"$``\"",
            "val s = \"\"\"[$`]\n`\"\"\"",
            // Only as many dollars as the string's prefix start a template.
            "val s = $$\"\"\"${ class X\"\"\"",
            "val s = $$\"${ class X\"",
            "val s = $$\"$${ \"}\" }\"",
            "val s = $$$\"$${ class X\"",
        ] {
            let mut want = vec!["After"];
            if text.starts_with("val") {
                want.insert(0, "s");
            }
            let want: Vec<String> = want.into_iter().map(String::from).collect();
            assert_eq!(declared(text), Some(want), "{text:?}");
        }
    }

    #[test]
    fn a_backtick_name_is_a_name_without_its_backticks_and_never_a_keyword() {
        for (text, want) in [
            ("class `a b`", vec!["a b", "After"]),
            ("fun `class X`() = 1", vec!["class X", "After"]),
            ("val `val` = 1", vec!["val", "After"]),
            ("val x = `class`\n", vec!["x", "After"]),
        ] {
            let want: Vec<String> = want.into_iter().map(String::from).collect();
            assert_eq!(declared(text), Some(want), "{text:?}");
        }
    }

    #[test]
    fn code_inside_a_template_is_read_and_other_text_of_a_string_is_not() {
        for (text, want) in [
            ("val s = \"$X\"", vec!["X"]),
            ("val s = \"a$X.Y\"", vec!["X"]),
            ("val s = \"$`X` Y\"", vec!["X"]),
            ("val s = \"${X.f(\"Y $Z\")} Y\"", vec!["X", "Z"]),
            ("val s = \"\"\"Y ${X} Y\"\"\"", vec!["X"]),
            ("val s = $$\"$X ${Y} $$Z\"", vec!["Z"]),
            ("val s = $$\"$$${X}\"", vec!["X"]),
            ("val s = \"$$X\"", vec!["X"]),
        ] {
            assert_eq!(mentioned(text), want, "{text:?}");
        }
    }

    #[test]
    fn a_file_with_an_unclosed_form_cannot_be_lexed() {
        for text in [
            "/*",
            "/* /* */",
            "val s = \"a",
            "val s = \"a\\",
            "val s = \"\"\"a\"\"",
            "val s = 'a",
            "val s = '\\'",
            "val `a = 1",
            "val s = \"${a",
            "val s = \"${a\"",
            "val s = \"\"\"${ { } \"\"\"",
        ] {
            assert_eq!(declared(text), None, "{text:?}");
        }
    }

    #[test]
    fn templates_nest_256_deep_and_no_deeper() {
        let deep = |n: usize| format!("val s = {}1{}", "\"${".repeat(n), "}\"".repeat(n));
        assert_eq!(declared(&deep(256)), Some(vec!["s".into(), "After".into()]));
        assert_eq!(declared(&deep(257)), None);
        assert_eq!(declared(&deep(100_000)), None);
    }
}
