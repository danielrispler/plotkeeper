//! Reading a reply: the writer, its envelope and its usage.

use super::{Brief, cut_to};
use crate::{CallError, ClaudeWriter, Removed, WriterKind, WriterReply, Written};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
/// What a call cost.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CallUsage {
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub cost_usd: f64,
    /// The call's wall time, from asking the writer to its reply (danielrispler/plotkeeper#334, port decision Q5).
    #[serde(default)]
    pub duration_ms: u64,
    /// Of `input_tokens`, those read from the cache and those written to it (#450, the measurement of caching).
    #[serde(default)]
    pub cache_read_tokens: u64,
    #[serde(default)]
    pub cache_write_tokens: u64,
}

/// A writer's reply: the text, and what the call cost when it says.
#[derive(Clone, Debug, Default)]
pub struct BriefReply {
    pub text: String,
    pub usage: CallUsage,
    /// What the call's prompt and facts lost to the secret check.
    pub removed: Vec<Removed>,
}

/// Which call of a write runs (#450): the writer's and the retry's write the brief and run at the brief effort
/// (`prBriefs.effort`); the claim check always runs at `claude`'s own, so a lower effort never weakens the checker.
/// `Plain` is any other call through `BriefWriter::write` (pre-flight, a law draft), also at `claude`'s own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallKind {
    Write,
    Check,
    Plain,
}

/// What writes a brief: `BriefsBy` in the app, a canned reply in a test.
pub trait BriefWriter {
    /// Whether a brief's rules ask it for coverage first (`prompt`).
    fn asks_coverage(&self) -> bool {
        false
    }

    /// The reply to `prompt` at `model`, or one line for the log when the call failed.
    fn write(&self, model: &str, prompt: &str) -> Result<BriefReply, CallError>;

    /// The reply to `prompt` with `facts`, a write's shared facts block, as the system text every call of the write shares
    /// (#450), for a call of kind `kind`. By default the two go as one prompt, the facts first.
    fn write_with_facts(
        &self,
        model: &str,
        kind: CallKind,
        facts: &str,
        prompt: &str,
    ) -> Result<BriefReply, CallError> {
        let _ = kind;
        self.write(model, &format!("{facts}{prompt}"))
    }

    /// `write_with_facts` of a write's first call, telling `heard` the reply's text so far each time it grew. By default it
    /// hears the whole reply once, at the end. A call that starts its reply over tells a shorter text.
    fn write_heard(
        &self,
        model: &str,
        facts: &str,
        prompt: &str,
        heard: &mut dyn FnMut(&str),
    ) -> Result<BriefReply, CallError> {
        let reply = self.write_with_facts(model, CallKind::Write, facts, prompt)?;
        heard(&reply.text);
        Ok(reply)
    }
}

/// The text of a `claude -p --output-format stream-json` reply as its output comes.
#[derive(Default)]
pub(crate) struct Streamed {
    /// The output's last line, not ended yet.
    line: Vec<u8>,
    text: String,
}

impl Streamed {
    /// Takes the next `piece` of the output; whether the text changed.
    pub(crate) fn take(&mut self, piece: &[u8]) -> bool {
        let mut changed = false;
        for part in piece.split_inclusive(|b| *b == b'\n') {
            self.line.extend_from_slice(part);
            if part.ends_with(b"\n") {
                let line = std::mem::take(&mut self.line);
                changed |= self.read(&line);
            }
        }
        changed
    }

    fn read(&mut self, line: &[u8]) -> bool {
        let Ok(line) = serde_json::from_slice::<serde_json::Value>(line) else {
            return false;
        };
        let event = &line["event"];
        match event["type"].as_str() {
            // A call asked again starts its reply over.
            Some("message_start") => self.text.clear(),
            Some("content_block_delta") => match event["delta"]["text"].as_str() {
                Some(text) => self.text += text,
                None => return false,
            },
            _ => return false,
        }
        true
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }
}

/// The `result` line of a `stream-json` output, the same envelope `--output-format json` prints; the whole output when it
/// has none, so a failed call still says what it printed.
pub(crate) fn result_line(output: &str) -> &str {
    output
        .lines()
        .rev()
        .find(|line| line.contains("\"type\":\"result\""))
        .unwrap_or(output)
}

/// `writer`'s reply to `prompt` at `model`, with the call's wall time (`duration_ms`) set on its usage.
pub fn timed_write(
    writer: &(impl BriefWriter + ?Sized),
    model: &str,
    prompt: &str,
) -> Result<BriefReply, CallError> {
    let started = std::time::Instant::now();
    let mut reply = writer.write(model, prompt)?;
    reply.usage.duration_ms = started.elapsed().as_millis() as u64;
    Ok(reply)
}

/// `timed_write` with `facts` as the shared system text (`BriefWriter::write_with_facts`).
pub fn timed_write_facts(
    writer: &(impl BriefWriter + ?Sized),
    model: &str,
    kind: CallKind,
    facts: &str,
    prompt: &str,
) -> Result<BriefReply, CallError> {
    let started = std::time::Instant::now();
    let mut reply = writer.write_with_facts(model, kind, facts, prompt)?;
    reply.usage.duration_ms = started.elapsed().as_millis() as u64;
    Ok(reply)
}

/// Reads `claude -p --output-format json`'s output: the `result` text and the usage. A reply that is not that
/// envelope is taken as the text itself.
pub fn read_envelope(output: &str) -> Result<BriefReply, String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(output) else {
        return Ok(BriefReply {
            text: output.to_string(),
            ..BriefReply::default()
        });
    };
    let Some(result) = v.get("result").and_then(|r| r.as_str()) else {
        return Ok(BriefReply {
            text: output.to_string(),
            ..BriefReply::default()
        });
    };
    if v["is_error"].as_bool() == Some(true) {
        return Err(format!(
            "`claude -p` reported an error: {}",
            cut_to(result, 300)
        ));
    }
    let usage = CallUsage {
        role: String::new(),
        model: v["modelUsage"]
            .as_object()
            .map(|m| m.keys().cloned().collect::<Vec<_>>().join(", "))
            .unwrap_or_default(),
        input_tokens: v["usage"]["input_tokens"].as_u64().unwrap_or(0)
            + v["usage"]["cache_creation_input_tokens"]
                .as_u64()
                .unwrap_or(0)
            + v["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0),
        output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0),
        cost_usd: v["total_cost_usd"].as_f64().unwrap_or(0.0),
        duration_ms: 0,
        cache_read_tokens: v["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0),
        cache_write_tokens: v["usage"]["cache_creation_input_tokens"]
            .as_u64()
            .unwrap_or(0),
    };
    Ok(BriefReply {
        text: result.to_string(),
        usage,
        ..BriefReply::default()
    })
}

/// `read_envelope` of what a call printed, with what its request lost.
fn read_written(written: Written) -> Result<BriefReply, CallError> {
    Ok(BriefReply {
        removed: written.removed,
        ..read_envelope(&written.text)?
    })
}

/// Every call at `claude`'s own effort; `BriefsBy` gives a write its own.
impl BriefWriter for ClaudeWriter {
    fn write(&self, model: &str, prompt: &str) -> Result<BriefReply, CallError> {
        read_written(self.brief_stdout((model, ""), CallKind::Plain, None, prompt)?)
    }

    fn write_with_facts(
        &self,
        model: &str,
        kind: CallKind,
        facts: &str,
        prompt: &str,
    ) -> Result<BriefReply, CallError> {
        read_written(self.brief_stdout((model, ""), kind, Some(facts), prompt)?)
    }

    fn write_heard(
        &self,
        model: &str,
        facts: &str,
        prompt: &str,
        heard: &mut dyn FnMut(&str),
    ) -> Result<BriefReply, CallError> {
        read_written(self.brief_heard((model, ""), facts, prompt, heard)?)
    }
}

/// The briefs' writer for one whole write (#1773): its write, its claim check and its retry run on `kind`, whatever the settings
/// say meanwhile.
pub struct BriefsBy {
    pub writer: Arc<ClaudeWriter>,
    pub kind: WriterKind,
    /// Every call's effort, the claim check's too, as in #1675's trial; for Claude the write's and the retry's only (`brief_command`).
    pub effort: String,
}

impl BriefsBy {
    /// What `kind` replied, asked as for a summary, so with its tools off the same way, with `facts` as its system text.
    fn ask(&self, model: &str, facts: Option<&str>, prompt: &str) -> Result<BriefReply, CallError> {
        let reply = self
            .writer
            .brief_from(self.kind, model, &self.effort, facts, prompt)?;
        Ok(from_writer(model, reply))
    }
}

/// A reply of a writer that is not Claude, at `model`. It gives no cost and no cache counts, so those stay 0.
fn from_writer(model: &str, reply: WriterReply) -> BriefReply {
    let tokens = reply.usage.as_ref();
    BriefReply {
        usage: CallUsage {
            model: model.into(),
            input_tokens: tokens.map_or(0, |t| t.input_tokens),
            output_tokens: tokens.map_or(0, |t| t.output_tokens),
            ..CallUsage::default()
        },
        text: reply.text,
        removed: reply.removed,
    }
}

impl BriefWriter for BriefsBy {
    fn asks_coverage(&self) -> bool {
        self.kind.asks_coverage()
    }

    fn write(&self, model: &str, prompt: &str) -> Result<BriefReply, CallError> {
        match self.kind {
            WriterKind::Claude => self.writer.write(model, prompt),
            _ => self.ask(model, None, prompt),
        }
    }

    fn write_with_facts(
        &self,
        model: &str,
        kind: CallKind,
        facts: &str,
        prompt: &str,
    ) -> Result<BriefReply, CallError> {
        match self.kind {
            WriterKind::Claude => read_written(self.writer.brief_stdout(
                (model, &self.effort),
                kind,
                Some(facts),
                prompt,
            )?),
            _ => self.ask(model, Some(facts), prompt),
        }
    }

    fn write_heard(
        &self,
        model: &str,
        facts: &str,
        prompt: &str,
        heard: &mut dyn FnMut(&str),
    ) -> Result<BriefReply, CallError> {
        if self.kind == WriterKind::Claude {
            let by = (model, self.effort.as_str());
            return read_written(self.writer.brief_heard(by, facts, prompt, heard)?);
        }
        let reply = self.ask(model, Some(facts), prompt)?;
        heard(&reply.text);
        Ok(reply)
    }
}

/// The brief in a writer's reply text (or in the whole `claude` envelope): the first `{` to the last `}`.
pub fn parse_reply(text: &str) -> Result<Brief, String> {
    object_in(text)
}

/// The `{ ... }` object in a reply's text (or in the whole `claude` envelope), read as a `T`, or why not: the PR brief's
/// and its claim check's one reading of a reply.
pub(crate) fn object_in<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, String> {
    let text = read_envelope(text)?.text;
    crate::read_object(&text).map_err(|e| match e {
        None => "the reply holds no JSON object".into(),
        Some(e) => format!("the reply's JSON does not read: {e}"),
    })
}

#[cfg(test)]
mod tests {
    use super::Streamed;

    #[test]
    fn a_stream_cut_anywhere_tells_each_text_once_and_starts_over_with_its_call() {
        let delta = |text: &str| {
            format!(
                "{{\"event\":{{\"type\":\"content_block_delta\",\"delta\":{{\"text\":\"{text}\"}}}}}}\n"
            )
        };
        let start = "{\"event\":{\"type\":\"message_start\"}}\n";
        let thought =
            "{\"event\":{\"type\":\"content_block_delta\",\"delta\":{\"thinking\":\"hm\"}}}\n";
        let output = [start, thought, &delta("lost"), "no json\n", start].concat()
            + &delta("a \u{e9}")
            + &delta(" b");
        let (mut streamed, mut told) = (Streamed::default(), vec![]);
        for byte in output.as_bytes() {
            if streamed.take(&[*byte]) {
                told.push(streamed.text().to_string());
            }
        }
        assert_eq!(told, ["", "lost", "", "a \u{e9}", "a \u{e9} b"]);
    }
}
