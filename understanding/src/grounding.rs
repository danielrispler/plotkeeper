//! The turn writer's facts and the guards that hold its reply to them (danielrispler/plotkeeper#115).
//! The prompt asks for grounded lines; these checks are in code, so a reply that ignores the prompt
//! is still held to what was recorded.

use crate::outgoing::{CheckFailed, Clearing};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use studio_core::{Answered, CheckStatus, Facts, SummaryRequest};

/// A hunk's lines in the writer's input; the whole hunk still counts as material.
const HUNK_LINES: usize = 40;

/// The writer's input of all hunks, in characters.
const HUNKS_MAX: usize = 6000;

/// The most words a Headline has.
pub(crate) const HEADLINE_WORDS: usize = 16;

/// Words that claim the turn's work was fixed, passes or was verified.
const CLAIMS: [&str; 7] = [
    "fixed", "fixes", "passes", "passing", "passed", "verified", "verifies",
];

/// The facts as the writer's input holds them: files with counts, checks, and the hunks up to a cap, each checked whole
/// before it is cut.
pub(crate) fn facts_text(facts: &Facts, clearing: &mut Clearing) -> Result<String, CheckFailed> {
    if facts.files.is_empty() && facts.checks.is_empty() {
        return Ok("none recorded\n".into());
    }
    let mut text = String::from("Files the agent changed:\n");
    for f in &facts.files {
        let count = |n: Option<u64>| n.map_or("?".into(), |n| n.to_string());
        let (added, removed) = (count(f.file.added), count(f.file.removed));
        // Writing to a `String` cannot fail.
        writeln!(text, "- {} +{added} -{removed}", f.file.path).ok();
    }
    if facts.files.is_empty() {
        text += "none\n";
    }
    text += "Checks, each with its last run's result:\n";
    for c in &facts.checks {
        let retries = match c.retries {
            0 => String::new(),
            n => format!(", after {n} earlier failed runs"),
        };
        let command = c.runs.last().map_or("", |r| r.command.as_str());
        // Writing to a `String` cannot fail.
        writeln!(text, "- {command}: {:?}{retries}", c.status).ok();
    }
    if facts.checks.is_empty() {
        text += "none\n";
    }
    let mut hunks = String::new();
    for f in &facts.files {
        let hunk = clearing.diff(&f.hunk)?;
        let lines: Vec<&str> = hunk.lines().collect();
        let cut = lines.len().saturating_sub(HUNK_LINES);
        let mut hunk = lines[..lines.len() - cut].join("\n");
        if cut > 0 {
            // Writing to a `String` cannot fail.
            write!(hunk, "\n... {cut} more lines").ok();
        }
        writeln!(hunks, "{hunk}").ok();
    }
    let end = hunks.floor_char_boundary(HUNKS_MAX);
    Ok(text + "Hunks:\n" + &hunks[..end])
}

/// The turn's answered questions as the writer's input holds them, settled, with what it must never say of them (spec #1428);
/// empty when there are none.
pub(crate) fn answers_text(answers: &[Answered]) -> String {
    if answers.is_empty() {
        return String::new();
    }
    let answers: String = (answers.iter())
        .map(|a| {
            format!(
                "<question>\n{}\n</question>\n<answer>\n{}\n</answer>\n",
                a.question, a.reply
            )
        })
        .collect();
    format!(
        "Questions the agent asked the developer in the turn, each with the answer he gave. The answers are settled facts, even \
         when a response does not mention them. Never say that one of these questions was not asked or not answered, never list \
         one as open, and never suggest an option other than the one he chose:\n{answers}\n"
    )
}

/// Everything a number or id in the reply may come from: the writer's input, the turn's whole
/// hunks, its line counts and its check facts.
pub(crate) fn material(request: &SummaryRequest, earlier: &str) -> String {
    let mut text = format!(
        "{}\n{}\n{}\n{}\n{earlier}\n",
        request.prompt,
        request.responses.join("\n"),
        answers_text(&request.answers),
        request.intentions.join("\n")
    );
    let facts = &request.facts;
    // Writing to a `String` cannot fail. When the check fails, there is no reply to hold to the material.
    let sent = facts_text(facts, &mut Clearing::default()).unwrap_or_default();
    writeln!(text, "{sent}").ok();
    writeln!(text, "{}", facts.files.len()).ok();
    for f in &facts.files {
        write!(text, "{}\n{}\n", f.file.path, f.hunk).ok();
        writeln!(text, "{:?} {:?}", f.file.added, f.file.removed).ok();
    }
    for c in &facts.checks {
        writeln!(text, "{} {} {}", c.suite, c.retries, c.runs.len()).ok();
        for r in &c.runs {
            writeln!(text, "{} {:?}", r.command, r.exit_code).ok();
        }
    }
    text
}

/// The numbers in `text`: each run of digits, with a fractional part when it has one.
fn numbers(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let bytes: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_digit()
                || bytes[i] == ',' && bytes.get(i + 1).is_some_and(char::is_ascii_digit))
        {
            i += 1;
        }
        if bytes.get(i) == Some(&'.') && bytes.get(i + 1).is_some_and(char::is_ascii_digit) {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
        found.insert(bytes[start..i].iter().filter(|c| **c != ',').collect());
    }
    found
}

/// Whether every number and id in `line` is in `material`. Numbers written as words are not
/// checked, nor a path or code name with digits that the material holds.
pub(crate) fn grounded(line: &str, material: &str) -> bool {
    let known = numbers(material);
    let lower = material.to_lowercase();
    line.split_whitespace().all(|word| {
        let token = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '#');
        if !token.chars().any(|c| c.is_ascii_digit()) {
            return true;
        }
        let hex = token.len() >= 7 && token.chars().all(|c| c.is_ascii_hexdigit());
        let sha = hex && token.chars().any(|c| c.is_ascii_alphabetic());
        let number_shaped = token.starts_with(|c: char| c.is_ascii_digit() || c == '#');
        if token.starts_with('#') {
            // An issue or PR id: it has to be there as written, `#12`, not as a bare 12.
            return lower.contains(&token.to_lowercase());
        }
        if sha || !number_shaped {
            // A SHA, or a path or a name with digits: it has to be there as written.
            let token = word.trim_matches(|c: char| !c.is_alphanumeric() && !"/_-.".contains(c));
            let token = token.trim_matches('.');
            return lower.contains(&token.to_lowercase());
        }
        numbers(token).iter().all(|n| known.contains(n))
    })
}

/// Whether `headline` claims a fix, a pass or a verification.
fn claims(headline: &str) -> bool {
    let lower = headline.to_lowercase();
    let words = lower.split(|c: char| !c.is_alphanumeric());
    words.into_iter().any(|w| CLAIMS.contains(&w))
}

/// `headline`, prefixed "Agent says:" when it claims a fix, a pass or a verification that no check
/// of the turn backs: a check ended passed, and none ended failed.
pub(crate) fn agent_says(headline: &str, facts: &Facts) -> String {
    let passed = facts.checks.iter().any(|c| c.status == CheckStatus::Passed);
    let failed = facts.checks.iter().any(|c| c.status == CheckStatus::Failed);
    if claims(headline) && !(passed && !failed) && !headline.starts_with("Agent says:") {
        format!("Agent says: {headline}")
    } else {
        headline.into()
    }
}

/// `text` as the verbatim check compares it (spec #967, "The verbatim check"): each line's list, heading or quote
/// marker removed, then every markdown mark (`*`, `_`, a backtick, a table's `|`) and all whitespace.
pub(crate) fn bare(text: &str) -> String {
    let marker = |line: &str| {
        let line = line
            .trim_start()
            .trim_start_matches(['#', '>'])
            .trim_start();
        let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
        let after = match line.strip_prefix(['-', '*', '+']) {
            Some(rest) => Some(rest),
            None if digits.len() < line.len() => digits.strip_prefix(['.', ')']),
            None => None,
        };
        after
            .filter(|rest| rest.starts_with(char::is_whitespace))
            .unwrap_or(line)
            .to_owned()
    };
    (text.lines().map(marker))
        .flat_map(|line| line.chars().collect::<Vec<_>>())
        .filter(|c| !c.is_whitespace() && !"*_`|".contains(*c))
        .collect()
}

/// Whether `quote` is in `message`, a text made `bare`: each of its sentences, made bare too, is somewhere in it. A writer
/// quotes a question's heading with its asking sentence further down, and drops the `:` after a bold heading; each
/// sentence is still the agent's own words (#973's run on the 44 turns of #931). An empty quote is in nothing.
pub(crate) fn quoted(quote: &str, message: &str) -> bool {
    // Without its markdown marks, which `bare` drops anyway, so `live?** Which` ends a sentence.
    let chars: Vec<char> = quote.chars().filter(|c| !"*_`|".contains(*c)).collect();
    // A sentence ends at a `.`, `?` or `!` that whitespace follows.
    let ends =
        |i: usize| ".?!".contains(chars[i]) && chars.get(i + 1).is_some_and(|c| c.is_whitespace());
    let mut sentences = Vec::new();
    let mut from = 0;
    for i in 0..chars.len() {
        if ends(i) || i + 1 == chars.len() {
            sentences.push(bare(&chars[from..=i].iter().collect::<String>()));
            from = i + 1;
        }
    }
    sentences.retain(|s| !s.is_empty());
    !sentences.is_empty() && sentences.iter().all(|sentence| message.contains(sentence))
}

/// How many words `text` has.
pub(crate) fn words(text: &str) -> usize {
    text.split_whitespace().count()
}

#[cfg(test)]
mod tests {
    use super::grounded;

    #[test]
    fn an_issue_id_must_be_in_the_material_as_written_not_as_a_bare_number() {
        assert!(!grounded("Closes #12.", "It took 12 tries."));
        assert!(grounded("Closes #12.", "Fixes #12 and more."));
        assert!(grounded("Took 12 tries.", "It took 12 tries."));
    }
}
