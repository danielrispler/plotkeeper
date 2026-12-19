//! Prompts and validation for drafted map laws.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A writer's proposed law and the files that support it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct DraftLaw {
    pub target: String,
    pub sentence: String,
    pub files: Vec<String>,
}

pub(crate) const EXCEPTIONS: &str = "
For law items:
- A law whose only exception is on a failure or race path is right as written.
- A law with an exception in normal use must name it.
- A law with any exception touching security, data loss or consistency must name it, however rare.
";

/// The reading fallback for groups that exceed the facts budget.
pub(crate) fn reading_prompt(map: &Value, parts: &[String]) -> String {
    brief(map, parts, false)
}

/// The writer prompt for these parts and the import links that start at them.
pub fn writer_prompt(map: &Value, parts: &[String]) -> String {
    let accepted: std::collections::BTreeMap<_, _> = entries(map, "parts")
        .filter_map(|p| {
            let id = p["id"].as_str()?;
            parts
                .iter()
                .any(|part| part == id)
                .then_some((id, [&p["name"], &p["purpose"]]))
        })
        .collect();
    format!(
        "{}\nIn `files`, give each file as `path:start-end`, the lines that hold the rule. Leave out `files_opened`.\n{}\nYour parts' names and purposes, as accepted (data): {}\n",
        brief(map, parts, true),
        crate::map_draft::FACTS_WRITER,
        serde_json::json!(accepted)
    )
}

fn brief(map: &Value, parts: &[String], facts: bool) -> String {
    let (citation, opened) = if facts {
        ("path/to/file:1-10", "")
    } else {
        ("path/to/file", ",\n  \"files_opened\": 0")
    };
    let named = |id: &str| format!("`{id}`");
    let links = entries(map, "links")
        .filter(|link| {
            link["kind"] == "import" && parts.iter().any(|part| link["from"] == part.as_str())
        })
        .filter_map(|link| link["id"].as_str())
        .map(named)
        .collect::<Vec<_>>()
        .join(", ");
    let ignored = entries(map, "ignored")
        .filter_map(Value::as_str)
        .map(named)
        .collect::<Vec<_>>()
        .join(", ");
    let ignored = if ignored.is_empty() {
        String::new()
    } else {
        format!(", and don't read {ignored} (reference copies, ignored)")
    };
    let existing = if let [part] = parts {
        let laws: Vec<_> = entries(map, "laws")
            .filter(|law| law["on"] == part.as_str())
            .filter_map(|law| law["text"].as_str())
            .collect();
        if laws.is_empty() {
            String::new()
        } else {
            format!(
                "\nExisting laws for this part to skip: {}",
                serde_json::json!(laws)
            )
        }
    } else {
        String::new()
    };
    let parts = parts
        .iter()
        .map(|part| named(part))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        r#"You write the laws of a repository's system map for a few of its parts and import links. A law is a rule the code keeps true, such as a guard, a lock, one entry point, or types that two parts share. A separate reviewer later checks every law you write against the files it cites.

Your current folder is the repository. Its accepted map is `system-map.json`: each part's `id`, `name`, `purpose` and `paths` (what it owns), and its `links` (`from`, `to`, `kind`). The map is settled; don't change it. Existing laws (`laws`) are listed there; don't repeat one.

Your parts: {parts}
Your import links (ids): {links}{existing}

## Rules

- **Read only.** You can only read. Open no `.env` file{ignored}.
- **Caps.** At most 3 laws for each of your parts, at most 1 for each of your import links. Zero is a good answer: a part or link with no law you can show gets none. Don't fill the cap.
- **Evidence in code.** A law needs code that holds it: a guard, a lock, one entry point, shared types, a check that fails. Cite the files you opened that show it. Docs, READMEs, `CLAUDE.md`, ADRs and code comments are not proof. A law about a link rests on files of either end.
- **True, and not filler.** Say something a reader could break by a change: not what a part is for, not a list of what it contains, not how its files are named.
- **Where it rests.** Each cited file is a tracked path that your target part owns (for a link, that either end owns), as the map's `paths` say.
- **One sentence.** A law is one sentence of at most 140 characters, in plain words.

For every link in your list, write a law about what the importing part relies on in the other, or give a one-line reason in `skipped_links` keyed by link id why the code gives none. A sentence that only says one part imports, calls or depends on another is not a law.
{EXCEPTIONS}
## Answer

Reply with this JSON only, nothing before or after it:

```json
{{
  "laws": [
    {{ "target": "part:<id>", "sentence": "...", "files": ["{citation}"] }},
    {{ "target": "link:<id>", "sentence": "...", "files": ["{citation}"] }}
  ],
  "skipped_links": {{}}{opened}
}}
```
"#
    )
}

/// Reads a writer's laws in answer order, returning the kept laws and the number dropped.
pub fn check_answer(
    map: &Value,
    tracked: &[String],
    answer: &str,
) -> Option<(Vec<DraftLaw>, usize)> {
    let json = answer.get(answer.find('{')?..=answer.rfind('}')?)?;
    let answer: Value = serde_json::from_str(json).ok()?;
    let entries = answer["laws"].as_array()?;
    let owned = owned_files(map, tracked)?;
    let mut kept = Vec::new();
    for entry in entries {
        let Ok(mut law) = DraftLaw::deserialize(entry) else {
            continue;
        };
        for file in &mut law.files {
            // Old reading answers give bare paths. Preserve even a tracked path ending in a range.
            if !tracked.contains(file)
                && let Some((path, range)) = file.rsplit_once(':')
                && let Some((start, end)) = range.split_once('-')
                && let (Ok(start), Ok(end)) = (start.parse::<u32>(), end.parse::<u32>())
                && start > 0
                && start <= end
            {
                file.truncate(path.len());
            }
        }
        if valid_law(map, &owned, &kept, &law)
            && kept
                .iter()
                .filter(|other| other.target == law.target)
                .count()
                < if law.target.starts_with("part:") {
                    3
                } else {
                    1
                }
        {
            kept.push(law);
        }
    }
    let dropped = entries.len() - kept.len();
    Some((kept, dropped))
}

/// Checks a replacement sentence against the map and the other pending laws.
pub fn check_edit(
    map: &Value,
    tracked: &[String],
    others: &[DraftLaw],
    law: &DraftLaw,
    sentence: &str,
) -> Option<DraftLaw> {
    let edited = DraftLaw {
        sentence: sentence.to_owned(),
        ..law.clone()
    };
    valid_law(map, &owned_files(map, tracked)?, others, &edited).then_some(edited)
}

fn owned_files(map: &Value, tracked: &[String]) -> Option<Vec<system_map::PartFiles>> {
    let parsed = system_map::parse_lenient(&map.to_string()).ok()?;
    Some(system_map::touched_for_map(&parsed, tracked).parts)
}

fn entries<'a>(map: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    map[key].as_array().into_iter().flatten()
}

fn valid_law(
    map: &Value,
    owned: &[system_map::PartFiles],
    others: &[DraftLaw],
    law: &DraftLaw,
) -> bool {
    let Some((kind, id)) = law.target.split_once(':') else {
        return false;
    };
    let owners = match kind {
        "part" if entries(map, "parts").any(|part| part["id"] == id) => [Some(id), None],
        "link" => {
            let Some(link) = entries(map, "links").find(|link| link["id"] == id) else {
                return false;
            };
            [link["from"].as_str(), link["to"].as_str()]
        }
        _ => return false,
    };
    // A sentence is one line: a PR's body and the map show it as one.
    let breaks = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    if law.sentence.trim().is_empty()
        || law.sentence.contains(breaks)
        || law.sentence.chars().count() > 140
        || law.files.is_empty()
    {
        return false;
    }
    if !law.files.iter().all(|file| {
        owned.iter().any(|part| {
            owners.contains(&Some(part.id.as_str())) && part.files.binary_search(file).is_ok()
        })
    }) {
        return false;
    }

    let sentence = normalized_sentence(&law.sentence);
    !others
        .iter()
        .any(|other| other.target == law.target && normalized_sentence(&other.sentence) == sentence)
        && !entries(map, "laws").any(|existing| {
            existing["on"] == id
                && existing["text"]
                    .as_str()
                    .is_some_and(|text| normalized_sentence(text) == sentence)
        })
}

fn normalized_sentence(sentence: &str) -> String {
    let sentence = sentence.trim();
    sentence
        .strip_suffix('.')
        .unwrap_or(sentence)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The map's lists whose entries hold an id, which share one set of ids.
pub(crate) const ID_KEYS: [&str; 6] = ["parts", "actors", "links", "laws", "flows", "zones"];

/// Makes a map-wide id for a law on an existing map id, including ids already assigned to this fill.
pub fn law_id(map: &Value, target_id: &str, sentence: &str, earlier: &BTreeSet<String>) -> String {
    let taken: BTreeSet<_> = ID_KEYS
        .into_iter()
        .flat_map(|key| entries(map, key))
        .filter_map(|item| item["id"].as_str())
        .chain(earlier.iter().map(String::as_str))
        .collect();
    let slug = system_map::id_words(&sentence.replace('/', " ")).join("-");
    let mut number = 1;
    loop {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!("-{number}")
        };
        let space = crate::map_review::MAX_ID - suffix.len();
        let target = target_id[..target_id.len().min(space - 2)].trim_end_matches('-');
        let slug = slug[..slug.len().min(space - target.len() - 1)].trim_end_matches('-');
        let id = format!("{target}-{slug}{suffix}");
        if !taken.contains(id.as_str()) {
            return id;
        }
        number += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn assigns_unique_law_ids() {
        let map = json!({
            "parts": [{"id": "reader"}, {"id": "reader-locks"}],
            "links": [{"id": "reader-locks-2"}],
            "laws": [{"id": "reader-locks-3"}],
            "actors": [{"id": "reader-locks-4"}],
            "flows": [{"id": "reader-locks-5"}],
            "zones": [{"id": "reader-locks-6"}]
        });
        let long = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 extra";
        for (case, target, sentence, earlier, expected) in [
            (
                "part collision",
                "reader",
                "Locks.",
                vec![],
                "reader-locks-7",
            ),
            (
                "earlier draft collision",
                "reader",
                "Locks.",
                vec!["reader-locks-7"],
                "reader-locks-8",
            ),
            (
                "long sentence",
                "reader",
                long,
                vec![],
                "reader-abcdefghijklmnopqrstuvwxyz0123456",
            ),
            (
                "long sentence collision",
                "reader",
                long,
                vec!["reader-abcdefghijklmnopqrstuvwxyz0123456"],
                "reader-abcdefghijklmnopqrstuvwxyz01234-2",
            ),
            (
                "id characters",
                "reader",
                "  GUARD__É / the lock#2! ",
                vec![],
                "reader-guard-the-lock-2",
            ),
        ] {
            let earlier = earlier.into_iter().map(str::to_owned).collect();
            let id = law_id(&map, target, sentence, &earlier);
            assert_eq!(id, expected, "{case}");
            assert!(system_map::is_id(&id) && id.len() <= 40, "{id}");
        }
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "one table of writer answers and citation forms"
    )]
    fn checks_writer_answers() {
        let map = json!({
            "version": 2,
            "parts": [
                {"id": "reader", "name": "Reader", "caption": "Reads", "purpose": "Reads files.",
                 "holds": [], "tier": "core", "paths": ["src/"]},
                {"id": "store", "name": "Store", "caption": "Stores", "purpose": "Stores files.",
                 "holds": [], "tier": "core", "paths": ["src/store.rs"]}
            ],
            "actors": [], "ignored": [],
            "links": [{"id": "reads-store", "from": "reader", "to": "store", "kind": "import"}],
            "laws": [{"id": "reader-locks", "on": "reader", "backing": "trust", "text": "Readers hold a lock."}]
        });
        let tracked = ["src/read.rs".into(), "src/store.rs".into()];
        let law = |target: &str, sentence: &str, files: &[&str]| DraftLaw {
            target: target.into(),
            sentence: sentence.into(),
            files: files.iter().map(|file| (*file).into()).collect(),
        };
        let part = |sentence| law("part:reader", sentence, &["src/read.rs"]);
        let link = |sentence, files: &[&str]| law("link:reads-store", sentence, files);
        let clean = part("Readers close the file.");
        let link_from = link("Readers use the shared type.", &["src/read.rs"]);
        let link_to = link("Readers use the shared type.", &["src/store.rs"]);
        let link_both = link(
            "Readers use the shared type.",
            &["src/read.rs", "src/store.rs"],
        );
        for (file, kept) in [
            ("src/read.rs:2-14", true),
            ("src/read.rs:x-10", false),
            ("src/store.rs:1-2", false),
            ("src/read.rs:3-2", false),
        ] {
            let answer = json!({"laws":[law("part:reader","Locks.", &[file])]}).to_string();
            let expected = if kept {
                (vec![part("Locks.")], 0)
            } else {
                (vec![], 1)
            };
            assert_eq!(
                check_answer(&map, &tracked, &answer),
                Some(expected),
                "{file}"
            );
        }
        let long = "é".repeat(141);
        let limit = "é".repeat(140);
        let broken = ["A\nb.", "A\u{2028}b.", "A\tb."].map(part);
        for (case, proposed, kept_count) in [
            (
                "unknown target",
                vec![law("part:absent", "Locks.", &["src/read.rs"])],
                0,
            ),
            (
                "part cap",
                vec![
                    clean.clone(),
                    part("Second."),
                    part("Third."),
                    part("Fourth."),
                ],
                3,
            ),
            (
                "link cap",
                vec![link_from.clone(), link("Also locks.", &["src/store.rs"])],
                1,
            ),
            ("blank sentence", vec![part("  ")], 0),
            (
                "long sentence",
                vec![law("part:reader", &long, &["src/read.rs"])],
                0,
            ),
            (
                "character limit",
                vec![law("part:reader", &limit, &["src/read.rs"])],
                1,
            ),
            (
                "untracked file",
                vec![law("part:reader", "Locks.", &["src/missing.rs"])],
                0,
            ),
            (
                "other owner",
                vec![law("part:reader", "Locks.", &["src/store.rs"])],
                0,
            ),
            ("no evidence", vec![law("part:reader", "Locks.", &[])], 0),
            ("link from", vec![link_from], 1),
            ("link to", vec![link_to], 1),
            ("both link ends", vec![link_both], 1),
            ("not one line", broken.to_vec(), 0),
            (
                "existing duplicate",
                vec![part("  READERS  hold  a lock . ")],
                0,
            ),
            (
                "answer duplicate",
                vec![clean.clone(), part("readers CLOSE the file")],
                1,
            ),
            (
                "same sentence, different target",
                vec![part("Shared."), link("Shared.", &["src/read.rs"])],
                2,
            ),
            ("clean", vec![clean], 1),
        ] {
            let answer = json!({"laws": proposed, "files_opened": 2}).to_string();
            let kept = proposed[..kept_count].to_vec();
            let dropped = proposed.len() - kept_count;
            let expected = Some((kept, dropped));
            assert_eq!(check_answer(&map, &tracked, &answer), expected, "{case}");
        }
    }
}
