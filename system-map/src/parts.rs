//! Version 2 of a part (spec #473): a short `purpose` and the named things it `holds`, their caps, the conversion of a
//! version 1 map and the one text that prompts give a part.

use std::collections::HashSet;
use std::fmt::Write as _;

use serde::Deserialize;
use serde_json::Value;

use crate::{MAP_FILE, Map, PartFiles, pattern::Pattern};

/// One named thing a part holds: a sentence on it and, optionally, its key files in the parts' pattern syntax.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Held {
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) paths: Option<Vec<String>>,
}

/// The fields of a held item, for `parse_lenient` to tell the unknown ones.
pub(crate) const HELD_FIELDS: &[&str] = &["name", "text", "paths"];

/// A named group of parts (spec #834): it owns no files; each part of it names it by its `zone`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Zone {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) caption: String,
    pub(crate) purpose: String,
}

/// The fields of a zone, for `parse_lenient` to tell the unknown ones.
pub(crate) const ZONE_FIELDS: &[&str] = &["id", "name", "caption", "purpose"];

/// The most characters a purpose holds: one or two sentences.
pub const PURPOSE_CAP: usize = 240;
/// The most characters a held item's text holds: one sentence.
const TEXT_CAP: usize = 140;
/// The most items a part holds.
const ITEMS_CAP: usize = 8;

/// `convert`'s answer read as JSON, for a reader that wants the map's value rather than its text.
pub fn convert_value(text: &str) -> Result<Value, String> {
    Ok(upgrade(text)?.0)
}

/// A version 1 map's text as version 2: each part's `description` becomes its `purpose`, untruncated (a part with no
/// `description` keeps the `purpose` it has), and its `holds` is empty when it has none. A map of any other version comes back as it was. Fails only when the text is not JSON.
pub fn convert(text: &str) -> Result<String, String> {
    let (map, was_1) = upgrade(text)?;
    Ok(if was_1 {
        map.to_string()
    } else {
        text.to_string()
    })
}

/// The map in `text` read as version 2, and whether it was version 1.
fn upgrade(text: &str) -> Result<(Value, bool), String> {
    let mut map: Value = serde_json::from_str(text)
        .map_err(|error| format!("{MAP_FILE}: is not valid JSON: {error}"))?;
    if map["version"] != 1 {
        return Ok((map, false));
    }
    map["version"] = 2.into();
    if let Some(parts) = map.get_mut("parts").and_then(Value::as_array_mut) {
        for part in parts.iter_mut().filter_map(Value::as_object_mut) {
            match part.remove("description") {
                Some(description) => {
                    part.insert("purpose".into(), description);
                }
                None => {
                    part.entry("purpose").or_insert_with(|| "".into());
                }
            }
            part.entry("holds").or_insert_with(|| Value::Array(vec![]));
        }
    }
    Ok((map, true))
}

/// A part of a version 2 map as a prompt quotes it: its purpose, then each held item on a line of its own with its key
/// files.
pub fn part_text(part: &Value) -> String {
    let words = |item: &Value, key: &str| item[key].as_str().unwrap_or_default().to_string();
    let mut text = words(part, "purpose");
    for item in part["holds"].as_array().into_iter().flatten() {
        // Writing to a `String` cannot fail.
        write!(
            text,
            "\n  - {}: {}",
            words(item, "name"),
            words(item, "text")
        )
        .ok();
        let paths: Vec<&str> = item["paths"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if !paths.is_empty() {
            // Writing to a `String` cannot fail.
            write!(text, " (key files: {})", paths.join(", ")).ok();
        }
    }
    text
}

/// `n` with a comma between each three digits, as the cap messages print a length.
pub(crate) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The problems of each part's purpose and held items: blank texts, the caps and a name held twice.
pub(crate) fn check(map: &Map) -> Vec<String> {
    let mut problems = Vec::new();
    for part in &map.parts {
        let id = &part.id;
        let length = part.purpose.chars().count();
        if part.purpose.trim().is_empty() {
            problems.push(format!(
                "part {id:?}: purpose is empty; say the part's job in one or two sentences"
            ));
        } else if length > PURPOSE_CAP {
            problems.push(format!(
                "part {id:?}: purpose is {} characters, the cap is {PURPOSE_CAP}; keep the job here, move the detail into a held \
                 item or the area's doc under docs/studio/behaviour/, or split the part",
                grouped(length)
            ));
        }
        if part.holds.len() > ITEMS_CAP {
            problems.push(format!(
                "part {id:?}: holds {} items, the cap is {ITEMS_CAP}; merge the smaller ones into the area's doc under \
                 docs/studio/behaviour/, or split the part",
                part.holds.len()
            ));
        }
        let mut names = HashSet::new();
        for item in &part.holds {
            let name = &item.name;
            if name.trim().is_empty() {
                problems.push(format!(
                    "part {id:?}: a held item's name is empty; name the thing it holds"
                ));
            } else if !names.insert(name.as_str()) {
                problems.push(format!(
                    "part {id:?}: the held item {name:?} is named more than once; give each item its own name"
                ));
            }
            let length = item.text.chars().count();
            if item.text.trim().is_empty() {
                problems.push(format!(
                    "part {id:?}: the held item {name:?} text is empty; say what it is in one sentence"
                ));
            } else if length > TEXT_CAP {
                problems.push(format!(
                    "part {id:?}: the held item {name:?} text is {} characters, the cap is {TEXT_CAP}; keep one sentence here and \
                     move the detail into the area's doc under docs/studio/behaviour/",
                    grouped(length)
                ));
            }
        }
    }
    problems
}

/// The problems of the map's zones: a part naming a zone the map lacks, a zone of fewer than two parts, and a zone's
/// blank name, caption or purpose or a purpose over the part's cap.
pub(crate) fn check_zones(map: &Map) -> Vec<String> {
    let mut problems = Vec::new();
    let zones = map.zones.as_deref().unwrap_or_default();
    for part in &map.parts {
        if let Some(zone) = &part.zone
            && !zones.iter().any(|z| &z.id == zone)
        {
            problems.push(format!(
                "part {:?} names zone {zone:?}; add it to zones",
                part.id
            ));
        }
    }
    for zone in zones {
        let id = &zone.id;
        let held = map
            .parts
            .iter()
            .filter(|p| p.zone.as_ref() == Some(id))
            .count();
        if held < 2 {
            problems.push(format!(
                "zone {id:?} holds {held} part{}; add a part or remove the zone",
                if held == 1 { "" } else { "s" }
            ));
        }
        for (field, text) in [("name", &zone.name), ("caption", &zone.caption)] {
            if text.trim().is_empty() {
                problems.push(format!(
                    "zone {id:?}: {field} is empty; give the zone its {field}"
                ));
            }
        }
        let length = zone.purpose.chars().count();
        if zone.purpose.trim().is_empty() {
            problems.push(format!(
                "zone {id:?}: purpose is empty; say the zone's job in one or two sentences"
            ));
        } else if length > PURPOSE_CAP {
            problems.push(format!(
                "zone {id:?}: purpose is {} characters, the cap is {PURPOSE_CAP}; keep the job here, move the detail into its \
                 parts' purposes or the area's doc under docs/studio/behaviour/, or split the zone",
                grouped(length)
            ));
        }
    }
    problems
}

/// The problems of held items whose paths match no file their part owns.
pub(crate) fn check_paths(map: &Map, owned: &[PartFiles]) -> Vec<String> {
    let mut problems = Vec::new();
    for (part, files) in map.parts.iter().zip(owned) {
        for item in &part.holds {
            for path in item.paths.iter().flatten() {
                let pattern = Pattern::new(path);
                if !files.files.iter().any(|file| pattern.matches(file)) {
                    problems.push(format!(
                        "part {:?}: the held item {:?} names {path:?}, which matches no file the part owns; name a file of its own",
                        part.id, item.name
                    ));
                }
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::grouped;

    #[test]
    fn a_length_is_grouped_by_thousands() {
        assert_eq!(grouped(7), "7");
        assert_eq!(grouped(240), "240");
        assert_eq!(grouped(3986), "3,986");
        assert_eq!(grouped(1234567), "1,234,567");
    }
}
