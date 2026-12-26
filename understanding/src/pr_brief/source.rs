//! The source: what git and gh give, as plain data.

use super::{Decision, LinkEvidence, Loosening, MapCounts, test_name};
use crate::outgoing::Clearing;
use crate::{CheckFailed, Removed};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
/// A spec or ticket the PR closes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub number: u64,
    pub title: String,
    pub created_at: String,
    /// The issue's whole body; the facts keep the sections the writer needs.
    pub body: String,
}

/// What `gh` says of a PR.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PrMeta {
    pub number: u64,
    pub title: String,
    pub body: String,
    /// The head commit's id.
    pub head: String,
    /// When it merged, empty while open.
    pub merged_at: String,
    /// When it was created (ISO 8601), empty when unknown.
    #[serde(default)]
    pub created_at: String,
    /// One "name conclusion" line per check.
    pub checks: Vec<String>,
    pub spec: Option<Spec>,
    /// Every issue the PR closes, lowest first; `spec` is the lowest of them (ticket #394).
    #[serde(default)]
    pub closing: Vec<u64>,
    /// One of the issues it closes is labelled `bug` (#401: Guard with a law).
    #[serde(default)]
    pub bug: bool,
}

/// A test that carries a `@law:` tag.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TaggedTest {
    pub law: String,
    pub path: String,
    /// Its name. As gathered, the whole line that names it, which `PrSource::cleared` cuts to the name once checked, or the line
    /// that says the file's contents are not kept.
    pub test: String,
    /// Whether this PR's diff touches it; set by `build_facts`.
    #[serde(default)]
    pub changed: bool,
}

/// Which comparison and store this story belongs to.
#[derive(Clone, Debug, Default)]
pub enum Story {
    #[default]
    Full,
    Since(String),
    Past(Option<super::CommitOnly>),
}

/// Everything the facts builder reads, gathered.
#[derive(Clone, Debug, Default)]
pub struct PrSource {
    pub meta: PrMeta,
    /// `system-map.json` for placement. A past story uses today's map.
    pub map_text: String,
    /// The map's diff in this PR, empty when it did not change.
    pub map_diff: String,
    /// Which map places this PR when it is not the one at its head.
    pub map_note: Option<String>,
    /// `git diff -M base head`.
    pub diff: String,
    /// Every `@law:` tag at the head with its test, `changed` not yet set.
    pub tagged: Vec<TaggedTest>,
    /// Daniel's tier per part where it differs from the map's (`fog.rs`'s effective tiers).
    pub tier_overrides: BTreeMap<String, String>,
    /// The decisions of an earlier brief of this PR, which a rewrite keeps the ids of.
    pub earlier_decisions: Vec<Decision>,
    pub story: Story,
    /// The import sites behind each link the PR adds (#499), read from its head by the server; stored on the brief as they are.
    pub link_evidence: Vec<LinkEvidence>,
    /// The map check's problems at its head (#641), read by the server; stored on the brief as they are.
    pub map_problems: Vec<String>,
    /// Problems the PR's map change clears and the Ratify items responsible.
    pub loosenings: Vec<Loosening>,
    /// The PR's base map, when needed to locate removed owners or the parts they lit.
    pub loosening_base_map: Option<serde_json::Value>,
    /// What its Map diff marks (#644), counted by the server; none when the map did not change, or only its layout. A PR that fogs
    /// nothing gets a short brief from it (`short_brief`).
    pub map_counts: Option<MapCounts>,
}

/// The parts and actors a marked item of `kind` and `id` sits on in `map`: a part or actor itself, a zone's parts, a link's ends, a
/// law's part, or its link's ends.
pub fn map_item_lights(map: &serde_json::Value, kind: &str, id: &str) -> Vec<String> {
    let items = |key: &str| map[key].as_array().into_iter().flatten();
    let link_ends = |id: &str| -> Vec<String> {
        let Some(link) = items("links").find(|link| link["id"] == id) else {
            return vec![];
        };
        let (Some(from), Some(to)) = (link["from"].as_str(), link["to"].as_str()) else {
            return vec![];
        };
        let mut ends = vec![from.to_string(), to.to_string()];
        ends.sort();
        ends
    };
    match kind {
        "part" | "actor" => vec![id.to_string()],
        "zone" => items("parts")
            .filter(|part| part["zone"] == id)
            .filter_map(|part| part["id"].as_str().map(String::from))
            .collect(),
        "link" => link_ends(id),
        "law" => items("laws")
            .find(|law| law["id"] == id)
            .and_then(|law| law["on"].as_str())
            .map(|on| {
                let ends = link_ends(on);
                if ends.is_empty() {
                    vec![on.to_string()]
                } else {
                    ends
                }
            })
            .unwrap_or_default(),
        _ => vec![],
    }
}

impl PrSource {
    /// The source with each text checked whole, before the facts cut any of them, and what the texts lost.
    pub(crate) fn cleared(&self) -> Result<(PrSource, Vec<Removed>), CheckFailed> {
        let mut clearing = Clearing::default();
        let mut source = self.clone();
        let meta = &mut source.meta;
        for text in [&mut meta.title, &mut meta.body, &mut source.map_text] {
            *text = clearing.text(text)?;
        }
        meta.checks = clearing.texts(&meta.checks)?;
        if let Some(spec) = &mut meta.spec {
            spec.title = clearing.text(&spec.title)?;
            spec.body = clearing.text(&spec.body)?;
        }
        source.map_diff = clearing.diff(&source.map_diff)?;
        source.diff = clearing.diff(&source.diff)?;
        for tagged in &mut source.tagged {
            tagged.test = test_name(&clearing.text(&tagged.test)?);
        }
        for decision in &mut source.earlier_decisions {
            decision.text = clearing.text(&decision.text)?;
        }
        for loosening in &mut source.loosenings {
            loosening.problem = clearing.text(&loosening.problem)?;
        }
        source.map_problems = clearing.texts(&source.map_problems)?;
        Ok((source, clearing.removed()))
    }

    pub(super) fn loosened_parts(
        &self,
        head: &serde_json::Value,
    ) -> std::collections::BTreeSet<String> {
        let owners: Vec<_> = self.loosenings.iter().flat_map(|l| &l.owners).collect();
        if owners.is_empty() {
            return Default::default();
        }
        [Some(head), self.loosening_base_map.as_ref()]
            .into_iter()
            .flatten()
            .flat_map(|map| {
                let parts = super::ids(map, "parts");
                owners
                    .iter()
                    .flat_map(|owner| map_item_lights(map, &owner.kind, &owner.id))
                    .filter(move |id| parts.contains(id))
            })
            .collect()
    }
}
