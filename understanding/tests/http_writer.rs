//! The contract's HTTP path against a local fake HTTP server (spec #320, "API-key writers"): the request's shape and schema,
//! a reply read into the contract, and each error status read as its failure kind. No model runs and no key is real.

use serde_json::{Value, json};
use std::{thread, time::Duration};
use studio_understanding::{
    FailureKind, WriterError, WriterKind, WriterReply, WriterRequest, http_writer,
};

const KEY: &str = "sk-ant-planted-0000";

/// `request` cleared, then sent.
fn complete(
    kind: WriterKind,
    base: &str,
    key: Option<&str>,
    request: &WriterRequest,
) -> Result<WriterReply, WriterError> {
    http_writer::complete(kind, base, key, &request.clear().unwrap())
}

/// What the fake server saw of the one request it answered.
struct Seen {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Value,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        let found = self
            .headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name));
        found.map(|(_, v)| v.as_str())
    }
}

/// A server on a free local port that answers one request with `status` and `body`, after `delay`; its base URL and
/// what it saw.
fn fake(status: u16, body: &str, delay: Duration) -> (String, thread::JoinHandle<Seen>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.server_addr().to_ip().unwrap());
    let body = body.to_string();
    let seen = thread::spawn(move || {
        let mut request = server.recv().unwrap();
        let mut text = String::new();
        request.as_reader().read_to_string(&mut text).unwrap();
        let seen = Seen {
            method: request.method().to_string(),
            url: request.url().to_string(),
            headers: (request.headers().iter())
                .map(|h| (h.field.to_string(), h.value.to_string()))
                .collect(),
            body: serde_json::from_str(&text).unwrap_or(Value::Null),
        };
        thread::sleep(delay);
        // The client may have hung up; there is no one left to answer.
        request
            .respond(tiny_http::Response::from_string(body).with_status_code(status))
            .ok();
        seen
    });
    (base, seen)
}

fn request(schema: Option<Value>) -> WriterRequest {
    WriterRequest {
        system: Some("You write summaries.".into()),
        user: "The turn.".into(),
        schema,
        model: Some("claude-sonnet-5-5".into()),
        effort: Some("low".into()),
        timeout: Duration::from_secs(10),
        ..WriterRequest::default()
    }
}

fn message(text: &str) -> String {
    json!({
        "type": "message", "role": "assistant", "model": "claude-sonnet-5-5", "stop_reason": "end_turn",
        "content": [{ "type": "text", "text": text }],
        "usage": { "input_tokens": 12, "output_tokens": 3 }
    })
    .to_string()
}

#[test]
fn the_request_is_a_messages_call_with_the_key_the_model_the_effort_and_the_schema() {
    let schema = json!({ "type": "object", "properties": { "summary": { "type": "string" } },
        "required": ["summary"], "additionalProperties": false });
    let (base, seen) = fake(200, &message(r#"{"summary":"ok"}"#), Duration::ZERO);
    let reply = complete(
        WriterKind::Anthropic,
        &base,
        Some(KEY),
        &request(Some(schema.clone())),
    );
    let seen = seen.join().unwrap();
    assert_eq!(
        (seen.method.as_str(), seen.url.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(seen.header("x-api-key"), Some(KEY));
    assert!(seen.header("anthropic-version").is_some());
    assert_eq!(seen.body["model"], "claude-sonnet-5-5");
    assert_eq!(seen.body["system"], "You write summaries.");
    assert_eq!(
        seen.body["messages"],
        json!([{ "role": "user", "content": "The turn." }])
    );
    assert!(seen.body["max_tokens"].as_u64().is_some_and(|n| n > 0));
    assert_eq!(seen.body["output_config"]["effort"], "low");
    assert_eq!(
        seen.body["output_config"]["format"],
        json!({ "type": "json_schema", "schema": schema })
    );

    // The reply, read into the contract as the process path reads its own.
    let reply = reply.unwrap();
    assert_eq!(reply.text, r#"{"summary":"ok"}"#);
    assert_eq!(reply.json, Some(json!({ "summary": "ok" })));
    assert_eq!(
        reply.usage.map(|u| (u.input_tokens, u.output_tokens)),
        Some((12, 3))
    );
}

#[test]
fn without_a_schema_or_an_effort_the_request_leaves_them_out_and_an_alias_is_the_first_model() {
    let (base, seen) = fake(200, &message("ok"), Duration::ZERO);
    let asked = WriterRequest {
        model: Some("haiku".into()),
        effort: Some(String::new()),
        ..request(None)
    };
    let reply = complete(WriterKind::Anthropic, &base, Some(KEY), &asked).unwrap();
    let seen = seen.join().unwrap();
    assert_eq!(seen.body["model"], WriterKind::Anthropic.models()[0]);
    assert_eq!(seen.body.get("output_config"), None, "{}", seen.body);
    assert_eq!((reply.text.as_str(), reply.json), ("ok", None));
}

#[test]
fn each_error_status_is_read_as_its_failure_kind_and_no_body_reaches_the_error() {
    // The error bodies quote the key, as a body might: none of it may reach the error, which goes to the log.
    let body =
        json!({ "type": "error", "error": { "type": "x", "message": format!("bad key {KEY}") } })
            .to_string();
    for (status, kind) in [
        (401, FailureKind::NotLoggedIn),
        (403, FailureKind::NotLoggedIn),
        (429, FailureKind::Quota),
        (500, FailureKind::Other),
        (529, FailureKind::Other),
    ] {
        let (base, seen) = fake(status, &body, Duration::ZERO);
        let error = complete(WriterKind::Anthropic, &base, Some(KEY), &request(None)).unwrap_err();
        seen.join().unwrap();
        assert_eq!(error.kind, kind, "{status}");
        for line in [
            error.to_string(),
            error.reason(),
            error.notice(),
            format!("{error:?}"),
        ] {
            assert!(
                !line.contains(KEY) && !line.contains("bad key"),
                "{status}: {line}"
            );
        }
    }
}

#[test]
fn a_call_past_the_timeout_is_a_timeout() {
    let (late, _seen) = fake(200, &message("late"), Duration::from_secs(3));
    // Takes the connection and never answers, so an `https` call hangs in the TLS handshake.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let hung = format!("https://{}", silent.local_addr().unwrap());
    let quick = WriterRequest {
        timeout: Duration::from_millis(300),
        ..request(None)
    };
    for base in [late, hung] {
        let error = complete(WriterKind::Anthropic, &base, Some(KEY), &quick).unwrap_err();
        assert_eq!(error.kind, FailureKind::Timeout, "{base}: {error}");
    }
}

#[test]
fn no_key_set_is_not_logged_in_and_sends_nothing() {
    let error = complete(
        WriterKind::Anthropic,
        "http://127.0.0.1:9",
        None,
        &request(None),
    )
    .unwrap_err();
    assert_eq!(error.kind, FailureKind::NotLoggedIn);
    assert!(error.reason().contains("API key"), "{}", error.reason());
}

#[test]
fn an_empty_reply_is_empty_and_a_refusal_fails() {
    let (base, seen) = fake(200, &message(""), Duration::ZERO);
    let error = complete(WriterKind::Anthropic, &base, Some(KEY), &request(None)).unwrap_err();
    seen.join().unwrap();
    assert_eq!(error.kind, FailureKind::Empty);
    let refused = json!({ "type": "message", "stop_reason": "refusal", "content": [] }).to_string();
    let (base, seen) = fake(200, &refused, Duration::ZERO);
    let error = complete(WriterKind::Anthropic, &base, Some(KEY), &request(None)).unwrap_err();
    seen.join().unwrap();
    assert_eq!(error.kind, FailureKind::Other);
}

// The OpenAI-compatible writer (#367): one chat-completions call to any endpoint that speaks it (OpenAI, OpenRouter, Groq,
// a local Ollama), at a base URL of the user's, with a key or, for an endpoint that needs none, without one.

const OPENAI_KEY: &str = "sk-proj-planted-0000";

/// A server on a free local port that answers each request with the next of `answers`; its base URL, with the `/v1`
/// an OpenAI-compatible base carries, and what it saw. It stops waiting after 5 seconds with no request.
fn fake_all(answers: Vec<(u16, String)>) -> (String, thread::JoinHandle<Vec<Seen>>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}/v1", server.server_addr().to_ip().unwrap());
    let seen = thread::spawn(move || {
        let mut seen = Vec::new();
        for (status, body) in answers {
            // A request that never comes ends the wait, so a test that sends none fails rather than hangs.
            let Ok(Some(mut request)) = server.recv_timeout(Duration::from_secs(5)) else {
                break;
            };
            let mut text = String::new();
            request.as_reader().read_to_string(&mut text).unwrap();
            seen.push(Seen {
                method: request.method().to_string(),
                url: request.url().to_string(),
                headers: (request.headers().iter())
                    .map(|h| (h.field.to_string(), h.value.to_string()))
                    .collect(),
                body: serde_json::from_str(&text).unwrap_or(Value::Null),
            });
            // The client may have hung up; there is no one left to answer.
            request
                .respond(tiny_http::Response::from_string(body).with_status_code(status))
                .ok();
        }
        seen
    });
    (base, seen)
}

fn chat(content: &str) -> String {
    json!({
        "id": "chatcmpl-1", "object": "chat.completion", "model": "gpt-6-luna",
        "choices": [{ "index": 0, "finish_reason": "stop",
            "message": { "role": "assistant", "content": content, "refusal": null } }],
        "usage": { "prompt_tokens": 20, "completion_tokens": 4, "total_tokens": 24 }
    })
    .to_string()
}

fn openai_request(schema: Option<Value>) -> WriterRequest {
    WriterRequest {
        model: Some("llama3.2".into()),
        effort: Some(String::new()),
        ..request(schema)
    }
}

fn summary_schema() -> Value {
    json!({ "type": "object", "properties": { "summary": { "type": "string" } },
        "required": ["summary"], "additionalProperties": false })
}

#[test]
fn the_openai_request_is_a_chat_completion_at_the_base_url_with_a_bearer_key_and_the_schema() {
    let (base, seen) = fake_all(vec![(200, chat(r#"{"summary":"ok"}"#))]);
    let asked = WriterRequest {
        effort: Some("low".into()),
        ..openai_request(Some(summary_schema()))
    };
    let reply = complete(WriterKind::OpenAI, &base, Some(OPENAI_KEY), &asked);
    let seen = seen.join().unwrap();
    let seen = &seen[0];
    assert_eq!(
        (seen.method.as_str(), seen.url.as_str()),
        ("POST", "/v1/chat/completions")
    );
    assert_eq!(
        seen.header("authorization"),
        Some(format!("Bearer {OPENAI_KEY}").as_str())
    );
    assert_eq!(seen.header("x-api-key"), None);
    // Any model id the endpoint knows is sent as asked: a local Ollama's, an OpenRouter `vendor/model`.
    assert_eq!(seen.body["model"], "llama3.2");
    assert_eq!(
        seen.body["messages"],
        json!([
            { "role": "system", "content": "You write summaries." },
            { "role": "user", "content": "The turn." }
        ])
    );
    assert_eq!(seen.body["reasoning_effort"], "low");
    assert_eq!(seen.body["response_format"]["type"], "json_schema");
    assert_eq!(
        seen.body["response_format"]["json_schema"]["schema"],
        summary_schema()
    );
    assert_eq!(seen.body["response_format"]["json_schema"]["strict"], true);

    let reply = reply.unwrap();
    assert_eq!(reply.json, Some(json!({ "summary": "ok" })));
    assert_eq!(
        reply.usage.map(|u| (u.input_tokens, u.output_tokens)),
        Some((20, 4))
    );
}

#[test]
fn without_a_key_no_auth_header_is_sent_and_without_a_schema_or_effort_they_are_left_out() {
    let (base, seen) = fake_all(vec![(200, chat("plain words"))]);
    let reply = complete(WriterKind::OpenAI, &base, None, &openai_request(None)).unwrap();
    let seen = seen.join().unwrap();
    assert_eq!(seen[0].header("authorization"), None);
    assert_eq!(
        seen[0].body.get("response_format"),
        None,
        "{}",
        seen[0].body
    );
    assert_eq!(
        seen[0].body.get("reasoning_effort"),
        None,
        "{}",
        seen[0].body
    );
    assert_eq!((reply.text.as_str(), reply.json), ("plain words", None));
}

#[test]
fn an_endpoint_that_refuses_the_schema_is_asked_again_without_it_and_the_reply_is_extracted_and_checked()
 {
    let (base, seen) = fake_all(vec![
        (
            400,
            json!({ "error": { "message": "response_format json_schema is not supported" } })
                .to_string(),
        ),
        (200, chat("Here it is: {\"summary\":\"ok\"} and no more.")),
    ]);
    let reply = complete(
        WriterKind::OpenAI,
        &base,
        Some(OPENAI_KEY),
        &openai_request(Some(summary_schema())),
    )
    .unwrap();
    let seen = seen.join().unwrap();
    assert!(seen[0].body.get("response_format").is_some());
    assert_eq!(
        seen[1].body.get("response_format"),
        None,
        "{}",
        seen[1].body
    );
    assert_eq!(reply.json, Some(json!({ "summary": "ok" })));
}

#[test]
fn a_model_named_by_another_writers_alias_is_the_first_listed() {
    let (base, seen) = fake_all(vec![(200, chat("ok"))]);
    let asked = WriterRequest {
        model: Some("haiku".into()),
        ..openai_request(None)
    };
    complete(WriterKind::OpenAI, &base, None, &asked).unwrap();
    assert_eq!(
        seen.join().unwrap()[0].body["model"],
        WriterKind::OpenAI.models()[0]
    );
}

#[test]
fn each_openai_error_status_is_read_as_its_failure_kind_and_no_body_reaches_the_error() {
    let body =
        json!({ "error": { "message": format!("Incorrect API key provided: {OPENAI_KEY}") } })
            .to_string();
    for (status, kind) in [
        (401, FailureKind::NotLoggedIn),
        (403, FailureKind::NotLoggedIn),
        (402, FailureKind::Quota),
        (429, FailureKind::Quota),
        (404, FailureKind::Other),
        (500, FailureKind::Other),
        (504, FailureKind::Timeout),
    ] {
        let (base, seen) = fake_all(vec![(status, body.clone())]);
        let error = complete(
            WriterKind::OpenAI,
            &base,
            Some(OPENAI_KEY),
            &openai_request(None),
        )
        .unwrap_err();
        seen.join().unwrap();
        assert_eq!(error.kind, kind, "{status}");
        for line in [
            error.to_string(),
            error.reason(),
            error.notice(),
            format!("{error:?}"),
        ] {
            assert!(
                !line.contains(OPENAI_KEY) && !line.contains("Incorrect"),
                "{status}: {line}"
            );
        }
    }
    // A refused key says to replace it.
    let (base, seen) = fake_all(vec![(401, body)]);
    let refused = complete(
        WriterKind::OpenAI,
        &base,
        Some(OPENAI_KEY),
        &openai_request(None),
    )
    .unwrap_err();
    seen.join().unwrap();
    assert!(refused.reason().contains("API key"), "{}", refused.reason());
}

#[test]
fn an_api_that_is_not_there_is_said_to_be_unreached_with_what_to_check() {
    for (kind, said) in [
        (WriterKind::OpenAI, "Check the base URL"),
        (WriterKind::Anthropic, "The API could not be reached"),
    ] {
        let away = complete(kind, "http://127.0.0.1:9", Some(KEY), &request(None)).unwrap_err();
        assert_eq!(away.kind, FailureKind::Other, "{kind:?}");
        assert!(away.reason().contains(said), "{kind:?}: {}", away.reason());
    }
}

/// A redirect is never followed (#1232): a followed one took Anthropic's `x-api-key` to whatever host it named.
#[test]
fn a_redirect_is_a_failure_with_its_status_and_its_address_gets_no_connection_and_no_key() {
    use std::{io::Read, net::TcpListener};
    let mut wrong = Vec::new();
    for (kind, asked) in [
        (WriterKind::Anthropic, request(None)),
        (WriterKind::OpenAI, openai_request(None)),
    ] {
        for status in [301, 302, 303, 307, 308] {
            let target = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = target.local_addr().unwrap().to_string();
            let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
            let base = format!("http://{}", server.server_addr().to_ip().unwrap());
            let location = format!("Location: http://{address}/moved").parse::<tiny_http::Header>();
            let answered = thread::spawn(move || {
                let response = tiny_http::Response::from_string("moved")
                    .with_status_code(status)
                    .with_header(location.unwrap());
                server.recv().unwrap().respond(response).unwrap();
            });
            // A followed redirect is never answered, so it ends at the timeout.
            let asked = WriterRequest {
                timeout: Duration::from_secs(3),
                ..asked.clone()
            };
            let error = complete(kind, &base, Some(KEY), &asked).unwrap_err();
            answered.join().unwrap();

            // A connection made during the call waits in the listener's queue, with what it sent.
            target.set_nonblocking(true).unwrap();
            match target.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    let mut sent = Vec::new();
                    stream.read_to_end(&mut sent).ok();
                    let key = String::from_utf8_lossy(&sent).contains(KEY);
                    wrong.push(format!("{kind:?} {status}: connected, key sent: {key}"));
                }
                Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock),
            }
            if error.kind != FailureKind::Other
                || !error.to_string().contains(&format!("(HTTP {status})"))
            {
                wrong.push(format!("{kind:?} {status}: {error}"));
            }
            for line in [
                error.to_string(),
                error.reason(),
                error.notice(),
                format!("{error:?}"),
            ] {
                if line.contains(KEY) || line.contains(&address) {
                    wrong.push(format!("{kind:?} {status}: quoted in {line}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// On Windows an `https` call takes Windows' own TLS and trusted certificates (#1210): a server whose certificate nobody
/// trusts is sent no request and no key. The certificate (`fixtures/tls`, a throwaway, for `localhost` until 2126) is good
/// in every other way, as a client told to trust it shows.
// Windows only: macOS and Linux have `ureq`'s own TLS, and the server here is Windows' too.
#[cfg(windows)]
#[test]
fn a_server_whose_certificate_nobody_trusts_gets_no_request_and_no_key() {
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        sync::mpsc,
    };
    let identity =
        native_tls::Identity::from_pkcs12(include_bytes!("fixtures/tls/untrusted.p12"), "test")
            .unwrap();
    let acceptor = native_tls::TlsAcceptor::new(identity).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    // What each connection sent inside TLS: nothing when the client ended it at the handshake.
    let (sent, received) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut text = Vec::new();
            if let Ok(mut tls) = acceptor.accept(stream) {
                // A client that hangs up, or waits for a reply, ends the read with an error; what came before it is kept.
                tls.read_to_end(&mut text).ok();
            }
            if sent
                .send(String::from_utf8_lossy(&text).into_owned())
                .is_err()
            {
                break;
            }
        }
    });
    let received = || received.recv_timeout(Duration::from_secs(10));

    for (kind, base) in [
        (WriterKind::Anthropic, format!("https://localhost:{port}")),
        (WriterKind::OpenAI, format!("https://localhost:{port}/v1")),
    ] {
        let error = complete(kind, &base, Some(KEY), &request(None)).unwrap_err();
        assert_eq!(received().as_deref(), Ok(""), "{kind:?}: {error}");
        assert_eq!(error.kind, FailureKind::Other, "{kind:?}");
        assert!(
            error.to_string().contains("the API could not be reached"),
            "{kind:?}: {error}"
        );
    }

    let root =
        native_tls::Certificate::from_pem(include_bytes!("fixtures/tls/untrusted.pem")).unwrap();
    let trusting = native_tls::TlsConnector::builder()
        .add_root_certificate(root)
        .build()
        .unwrap();
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut tls = trusting.connect("localhost", stream).unwrap();
    tls.write_all(b"trusted").unwrap();
    tls.shutdown().unwrap();
    assert_eq!(received().as_deref(), Ok("trusted"));
}

#[test]
fn an_empty_openai_reply_is_empty_and_a_refusal_fails() {
    let (base, seen) = fake_all(vec![(200, chat(""))]);
    let error = complete(WriterKind::OpenAI, &base, None, &openai_request(None)).unwrap_err();
    seen.join().unwrap();
    assert_eq!(error.kind, FailureKind::Empty);
    let refused = json!({ "choices": [{ "finish_reason": "stop",
        "message": { "role": "assistant", "content": null, "refusal": "I can't help with that." } }] })
    .to_string();
    let (base, seen) = fake_all(vec![(200, refused)]);
    let error = complete(WriterKind::OpenAI, &base, None, &openai_request(None)).unwrap_err();
    seen.join().unwrap();
    assert_eq!(error.kind, FailureKind::Other);
}

/// Each quoted key, `"key":`, of `text` in order of its first appearance, kept when `keep` holds.
fn keys_in_order(text: &str, keep: impl Fn(&str) -> bool) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (at, _) in text.match_indices("\":") {
        let key = text[..at].rsplit('"').next().unwrap_or_default();
        if keep(key) && !found.iter().any(|k| k == key) {
            found.push(key.to_owned());
        }
    }
    found
}

/// Structured outputs writes an object's properties in the schema's order (#973): a round's schema reaches the API with
/// them in the order its prompt asks for, or Haiku, held to another, closes a question early and writes the rest of the
/// round inside its recommendation's string.
#[test]
fn a_rounds_schema_reaches_the_api_with_its_properties_in_the_order_its_prompt_asks_for() {
    let writer = studio_understanding::ClaudeWriter::new("/claude".into(), "/f".into());
    let round = studio_core::RoundRequest {
        session_id: "s".into(),
        id: "s@1".into(),
        reply: "Q6 - Which?".into(),
    };
    let request = writer
        .round_request(&studio_understanding::SummarySetup::default(), &round)
        .unwrap();
    let system = request.system.clone().unwrap();
    let shape = &system[system.rfind("{\"questions\"").expect("the reply's shape")..];
    let asked = keys_in_order(shape, |_| true);

    let body =
        http_writer::request_body(WriterKind::Anthropic, &request.clear().unwrap()).to_string();
    let schema = &body[body.find("\"schema\"").unwrap()..];
    let sent = keys_in_order(schema, |key| asked.iter().any(|k| k == key));

    assert_eq!(sent, asked);
}
