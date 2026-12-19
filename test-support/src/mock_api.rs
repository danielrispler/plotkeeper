//! A stand-in Anthropic Messages API on a free loopback port that drives a real `claude` with no model, no key and no
//! spend (spec #1287, "The gate"): each answer is the next scripted `tool_use`, one per turn, and after the last a
//! short text that ends the turn. It keeps the text of every `tool_result` it is sent back, which is what the tools
//! really returned. It never keeps a request's headers, which carry the client's key or token.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    thread,
};

/// The tool results a stand-in has received, by the index of the scripted call they answer.
type Results = Arc<Mutex<BTreeMap<usize, Received>>>;

/// What came back for one scripted call.
#[derive(Debug, Clone, PartialEq)]
pub struct Received {
    /// The result's text: a string content as it is, or the `text` of each of its blocks, joined by newlines.
    pub text: String,
    pub is_error: bool,
}

/// A running stand-in. Its thread serves until the process ends.
pub struct MockApi {
    /// `http://127.0.0.1:<port>`, for `ANTHROPIC_BASE_URL`.
    pub base: String,
    results: Results,
}

impl MockApi {
    /// Serves `calls`, each a tool's name and its input, in order.
    pub fn start(calls: Vec<(String, serde_json::Value)>) -> Result<MockApi, String> {
        let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| e.to_string())?;
        let base = format!(
            "http://{}",
            server.server_addr().to_ip().ok_or("no loopback address")?
        );
        let results = Results::default();
        let seen = Arc::clone(&results);
        thread::spawn(move || {
            for mut request in server.incoming_requests() {
                let mut body = String::new();
                // A body that does not read is answered as an empty one.
                std::io::Read::read_to_string(request.as_reader(), &mut body).ok();
                let url = request.url().to_owned();
                let (kind, text) = if url.starts_with("/v1/messages/count_tokens") {
                    ("application/json", r#"{"input_tokens":1}"#.to_string())
                } else if url.starts_with("/v1/messages") {
                    ("text/event-stream", answer(&calls, &body, &seen))
                } else {
                    // The client may have hung up; nothing waits for this answer.
                    request
                        .respond(tiny_http::Response::from_string("").with_status_code(404))
                        .ok();
                    continue;
                };
                let header = format!("Content-Type: {kind}")
                    .parse::<tiny_http::Header>()
                    .expect("a fixed header parses");
                // As above: the client may have hung up.
                request
                    .respond(tiny_http::Response::from_string(text).with_header(header))
                    .ok();
            }
        });
        Ok(MockApi { base, results })
    }

    /// The result received for scripted call `index`, if one came.
    pub fn result(&self, index: usize) -> Option<Received> {
        self.results.lock().unwrap().get(&index).cloned()
    }
}

/// The id of scripted call `index`, by which its result is found.
fn id(index: usize) -> String {
    format!("toolu_pk_gate_{index}")
}

/// The answer to one Messages request: keeps the results it carries, then the first call no result has answered yet,
/// or text that ends the turn. A request with no tools (a title or a summary the client asks for on the side) gets
/// the text.
fn answer(calls: &[(String, serde_json::Value)], body: &str, seen: &Results) -> String {
    let request: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let mut results = seen.lock().unwrap();
    for message in request["messages"].as_array().into_iter().flatten() {
        for block in message["content"].as_array().into_iter().flatten() {
            if block["type"] != "tool_result" {
                continue;
            }
            let Some(index) = (0..calls.len()).find(|i| block["tool_use_id"] == id(*i)) else {
                continue;
            };
            results.entry(index).or_insert_with(|| Received {
                text: text_of(&block["content"]),
                is_error: block["is_error"] == true,
            });
        }
    }
    let next = (0..calls.len()).find(|i| !results.contains_key(i));
    drop(results);
    let has_tools = request["tools"].as_array().is_some_and(|t| !t.is_empty());
    match next.filter(|_| has_tools) {
        Some(index) => tool_use(&id(index), &calls[index].0, &calls[index].1),
        None => end_turn(),
    }
}

/// A result's content as text.
fn text_of(content: &serde_json::Value) -> String {
    match content {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Array(blocks) => blocks
            .iter()
            .map(|b| {
                b["text"]
                    .as_str()
                    .map_or_else(|| b.to_string(), str::to_string)
            })
            .collect::<Vec<_>>()
            .join("\n"),
        other => other.to_string(),
    }
}

fn sse(events: &[serde_json::Value]) -> String {
    events
        .iter()
        .map(|data| {
            format!(
                "event: {}\ndata: {data}\n\n",
                data["type"].as_str().unwrap_or_default()
            )
        })
        .collect()
}

fn message(block: serde_json::Value, delta: serde_json::Value, stop: &str) -> String {
    sse(&[
        serde_json::json!({ "type": "message_start", "message": { "id": "msg_pk_gate", "type": "message",
            "role": "assistant", "model": "pk-gate", "content": [], "stop_reason": null,
            "usage": { "input_tokens": 1, "output_tokens": 0 } } }),
        serde_json::json!({ "type": "content_block_start", "index": 0, "content_block": block }),
        serde_json::json!({ "type": "content_block_delta", "index": 0, "delta": delta }),
        serde_json::json!({ "type": "content_block_stop", "index": 0 }),
        serde_json::json!({ "type": "message_delta", "delta": { "stop_reason": stop, "stop_sequence": null },
            "usage": { "output_tokens": 1 } }),
        serde_json::json!({ "type": "message_stop" }),
    ])
}

fn tool_use(id: &str, name: &str, input: &serde_json::Value) -> String {
    message(
        serde_json::json!({ "type": "tool_use", "id": id, "name": name, "input": {} }),
        serde_json::json!({ "type": "input_json_delta", "partial_json": input.to_string() }),
        "tool_use",
    )
}

fn end_turn() -> String {
    message(
        serde_json::json!({ "type": "text", "text": "" }),
        serde_json::json!({ "type": "text_delta", "text": "done" }),
        "end_turn",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(messages: serde_json::Value) -> String {
        serde_json::json!({ "tools": [{ "name": "Read" }], "messages": messages }).to_string()
    }

    /// Calls go out one per turn, in order, and each result is kept under its call; the turn ends after the last.
    #[test]
    fn the_stand_in_scripts_one_call_per_turn_and_keeps_each_result() {
        let calls = vec![
            ("Read".to_string(), serde_json::json!({ "file_path": "/a" })),
            ("Glob".to_string(), serde_json::json!({ "pattern": "*" })),
        ];
        let seen = Results::default();
        let first = answer(
            &calls,
            &request(serde_json::json!([{ "role": "user", "content": "go" }])),
            &seen,
        );
        assert!(
            first.contains("\"name\":\"Read\"") && first.contains(r#"{\"file_path\":\"/a\"}"#),
            "{first}"
        );
        let result = |id: &str, content: serde_json::Value| {
            serde_json::json!({ "role": "user", "content": [{ "type": "tool_result", "tool_use_id": id,
                "content": content, "is_error": true }] })
        };
        let history = serde_json::json!([
            { "role": "user", "content": "go" },
            result("toolu_pk_gate_0", serde_json::json!([{ "type": "text", "text": "one" }, { "type": "text", "text": "two" }])),
        ]);
        let second = answer(&calls, &request(history.clone()), &seen);
        assert!(second.contains("\"name\":\"Glob\""), "{second}");
        let mut history = history.as_array().unwrap().clone();
        history.push(result("toolu_pk_gate_1", serde_json::json!("listed")));
        let last = answer(&calls, &request(serde_json::Value::Array(history)), &seen);
        assert!(
            last.contains("end_turn") && !last.contains("tool_use\""),
            "{last}"
        );
        let results = seen.lock().unwrap();
        assert_eq!(
            results[&0],
            Received {
                text: "one\ntwo".into(),
                is_error: true
            }
        );
        assert_eq!(results[&1].text, "listed");
        // A side request with no tools gets text, not a call.
        drop(results);
        let side = answer(
            &calls,
            r#"{"messages":[{"role":"user","content":"title?"}]}"#,
            &Results::default(),
        );
        assert!(side.contains("end_turn"), "{side}");
    }
}
