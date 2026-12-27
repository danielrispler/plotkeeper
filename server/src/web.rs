//! The local page's transport (danielrispler/plotkeeper#325, spec #319 "Security and lifecycle"): the built page, `POST
//! /api/<command>` for the commands ([`api`](crate::api)) and `GET /events`, one server-sent event stream.
//!
//! The server listens on 127.0.0.1 only. The token is kept across starts (spec #873); the browser opens `/?token=<t>`, the
//! server answers with a 400-day cookie named by its port and sends it on to `/` without the token. Every other request needs
//! a Host of `127.0.0.1:<port>` or `localhost:<port>`, and, when it has an Origin, one of those too; every one but the web app
//! manifest's and its icons' also needs the cookie.
//!
//! A second `plotkeeper` calls the running one's `register_folder` as the page does, with the token as the cookie ([`register_with`]), and
//! `plotkeeper ruled-out` its run commands ([`call_with`]).

use crate::{
    App, Sink,
    api::{self, Failure, Page},
};
use axum::{
    body::{Body, Bytes},
    extract::{Request, State},
    handler::Handler,
    http::{Method, StatusCode as Status, header},
    response::{IntoResponse, Response},
};
use http_body_util::{BodyExt, channel::Channel};
use hyper::server::conn::http1;
use hyper_util::{rt::TokioIo, service::TowerToHyperService};
use serde_json::Value;
use std::{
    io::{self, Read, Write},
    net::TcpStream,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tokio::{
    net::TcpListener,
    runtime::Builder,
    sync::{Notify, oneshot},
    time,
};

/// The built page's files: a published path and its bytes.
pub type Assets = &'static [(&'static str, &'static [u8])];

/// The port tried first, then the ones after it.
pub const DEFAULT_PORT: u16 = 47800;
/// 400 days, Chrome's cap on a cookie's life.
const COOKIE_AGE: u32 = 34_560_000;
/// Read at most this much of a command, as with Read::take.
const BODY_LIMIT: usize = 8 << 20;
const KEEPALIVE: Duration = Duration::from_secs(15);

/// The cookie's name for the server on `port`: cookies ignore the port, so another plotkeeper on another port (a test run with
/// another data folder) would otherwise overwrite it.
fn cookie_name(port: u16) -> String {
    format!("plotkeeper-{port}")
}

/// One event as the stream sends it, in pieces: every subscriber's queue holds the same ones.
type Frame = Arc<[Bytes]>;

/// The event stream's subscribers, and what the page last said of its focus.
#[derive(Default)]
struct Bus {
    subscribers: Mutex<Vec<mpsc::Sender<Frame>>>,
    published: Notify,
    focused: AtomicBool,
}

impl Bus {
    fn publish(&self, frame: Frame) {
        let mut subscribers = self.subscribers.lock().unwrap();
        subscribers.retain(|s| s.send(frame.clone()).is_ok());
        drop(subscribers);
        self.published.notify_waiters();
    }

    fn subscribe(&self) -> mpsc::Receiver<Frame> {
        let (sender, receiver) = mpsc::channel();
        self.subscribers.lock().unwrap().push(sender);
        receiver
    }
}

impl Page for Bus {
    fn focus(&self, focused: bool) {
        self.focused.store(focused, Ordering::Release);
    }
}

/// The state's sink for the page: events go to the stream; the page is focused when it says so and a tab listens. A due
/// notice goes as a `notification` event; the title count is the page's own, and there are no sounds or badge (danielrispler/plotkeeper#331).
struct WebSink(Arc<Bus>);

impl Sink for WebSink {
    fn emit(&self, name: &str, payload: Value) {
        let frame = format!("event: {name}\ndata: {payload}\n\n");
        self.0.publish([frame.into()].into());
    }
    fn emit_rows(&self, name: &str, rows: &[Bytes]) {
        let mut frame = vec![format!("event: {name}\ndata: [").into()];
        for (at, row) in rows.iter().enumerate() {
            if at > 0 {
                frame.push(Bytes::from_static(b","));
            }
            frame.push(row.clone());
        }
        frame.push(Bytes::from_static(b"]\n\n"));
        self.0.publish(frame.into());
    }
    fn focused(&self) -> bool {
        self.0.focused.load(Ordering::Acquire) && !self.0.subscribers.lock().unwrap().is_empty()
    }
    fn replayed(&self) {}
}

/// A running server.
pub struct Web {
    stop: oneshot::Sender<()>,
    port: u16,
    bus: Arc<Bus>,
    thread: JoinHandle<()>,
}

/// 64 hex digits from the OS's random source.
pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("read the OS's random bytes");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

struct Context {
    app: Arc<App>,
    assets: Assets,
    token: String,
    port: u16,
    bus: Arc<Bus>,
}

impl Web {
    /// Serves `assets` and the commands of `app` on 127.0.0.1, at `preferred` or the next free port after it.
    pub fn start(app: Arc<App>, assets: Assets, token: String, preferred: u16) -> io::Result<Web> {
        let listener = (preferred..=preferred.saturating_add(100))
            .find_map(|port| std::net::TcpListener::bind(("127.0.0.1", port)).ok())
            .ok_or_else(|| io::Error::new(io::ErrorKind::AddrInUse, "no free port"))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let runtime = Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()?;
        let listener = {
            let _entered = runtime.enter();
            TcpListener::from_std(listener)?
        };
        let bus = Arc::new(Bus::default());
        let context = Arc::new(Context {
            app,
            assets,
            token,
            port,
            bus: bus.clone(),
        });
        let (stop, stopped) = oneshot::channel();
        let thread = thread::spawn(move || {
            runtime.spawn(serve(listener, context));
            // Dropping Web also closes the channel. Runtime shutdown drops all sockets and stream tasks.
            runtime.block_on(stopped).ok();
            // A synchronous command already in progress can finish on its own, without holding the port.
            runtime.shutdown_timeout(Duration::from_millis(100));
        });
        Ok(Web {
            stop,
            port,
            bus,
            thread,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The sink the state sends to: events to this server's stream.
    pub fn sink(&self) -> Arc<dyn Sink> {
        Arc::new(WebSink(self.bus.clone()))
    }

    /// Closes the listener and all connections and joins the web thread.
    pub fn stop(self) {
        self.stop.send(()).ok();
        // A panic in it was already reported by the panic hook.
        self.thread.join().ok();
        self.bus.subscribers.lock().unwrap().clear();
    }
}

async fn serve(listener: TcpListener, context: Arc<Context>) {
    let service = TowerToHyperService::new(handle.with_state(context));
    // Use Hyper's HTTP/1 builder to preserve the spelling of headers such as Set-Cookie.
    let mut http = http1::Builder::new();
    http.title_case_headers(true);
    http.timer(hyper_util::rt::TokioTimer::new());
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            // Back off on resource exhaustion, leaving existing connections running.
            time::sleep(Duration::from_secs(1)).await;
            continue;
        };
        let connection = http.serve_connection(TokioIo::new(stream), service.clone());
        tokio::spawn(async move {
            // A client can disconnect before reading its reply.
            connection.await.ok();
        });
    }
}

/// How long a second start waits on the running server's answer: its git lookup may take up to 30 s.
const REGISTER_WAIT: Duration = Duration::from_secs(40);

/// A second start's call (spec #753, "Projects"): sends `folder` to the `register_folder` command of the plotkeeper serving on `port`,
/// with its `token` as the page's cookie, and returns the project it added, as [`crate::register_folder`] does.
pub fn register_with(port: u16, token: &str, folder: &str) -> Result<Option<String>, String> {
    let args = serde_json::json!({ "folder": folder });
    let reply = call_with(port, token, "register_folder", &args, Some(REGISTER_WAIT))?;
    serde_json::from_value(reply).map_err(|e| e.to_string())
}

/// Command `command` of the plotkeeper serving on `port`, called with `args` and its `token` as the page's cookie, as the page calls
/// it; waits at most `wait` for the answer, or as long as it takes with `None`. Returns its reply, or why there is none: the
/// command's own reason when it refused.
pub fn call_with(
    port: u16,
    token: &str,
    command: &str,
    args: &Value,
    wait: Option<Duration>,
) -> Result<Value, String> {
    let body = args.to_string();
    let request = format!(
        "POST /api/{command} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: {}={token}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        cookie_name(port),
        body.len()
    );
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| {
        format!("nothing answers on port {port} ({e}); plotkeeper may have stopped")
    })?;
    let mut raw = String::new();
    stream
        .set_read_timeout(wait)
        .and_then(|()| stream.write_all(request.as_bytes()))
        .and_then(|()| stream.read_to_string(&mut raw))
        .map_err(|e| e.to_string())?;
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.split(' ').nth(1).unwrap_or_default();
    if status != "200" {
        // A command that refused answers its reason as a JSON string.
        let reason = serde_json::from_str::<String>(body);
        return Err(reason.unwrap_or_else(|_| format!("it answered {status}: {}", body.trim())));
    }
    serde_json::from_str(body).map_err(|e| e.to_string())
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

fn refuse(status: Status, why: &'static str) -> Response {
    let headers = [(header::CONTENT_TYPE, "text/plain; charset=UTF-8")];
    (status, headers, why).into_response()
}

fn json(status: Status, body: Value) -> Response {
    let headers = [(header::CONTENT_TYPE, "application/json")];
    (status, headers, body.to_string()).into_response()
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("webmanifest") => "application/manifest+json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

async fn handle(State(context): State<Arc<Context>>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    if parts.uri.authority().is_some() {
        return refuse(
            Status::BAD_REQUEST,
            "Request target must not include an authority",
        );
    }
    let mut supplied = parts.headers.get_all(header::HOST).iter();
    let host = supplied.next();
    if supplied.next().is_some() {
        return refuse(Status::BAD_REQUEST, "Multiple Host headers");
    }
    if parts
        .headers
        .get_all(header::EXPECT)
        .iter()
        .any(|value| !value.as_bytes().eq_ignore_ascii_case(b"100-continue"))
    {
        return refuse(Status::EXPECTATION_FAILED, "Expectation failed");
    }
    let port = context.port;
    let hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if !host.is_some_and(|host| hosts.iter().any(|h| host == h)) {
        return refuse(Status::FORBIDDEN, "Host not allowed");
    }
    if let Some(origin) = parts.headers.get(header::ORIGIN)
        && !hosts.iter().any(|h| *origin == format!("http://{h}"))
    {
        return refuse(Status::FORBIDDEN, "Origin not allowed");
    }
    let path = parts.uri.path();
    let name = format!("{}=", cookie_name(port));
    let has_cookie = parts
        .headers
        .get(header::COOKIE)
        .and_then(|h| h.to_str().ok())
        .is_some_and(|cookies| {
            cookies
                .split(';')
                .filter_map(|c| c.trim().strip_prefix(&name))
                .any(|value| same(value, &context.token))
        });
    let given = parts
        .uri
        .query()
        .unwrap_or_default()
        .split('&')
        .find_map(|pair| pair.strip_prefix("token="));
    // A valid token in the link always leaves the URL, whether or not the browser already holds the cookie.
    if parts.method == Method::GET && path == "/" && given.is_some_and(|t| same(t, &context.token))
    {
        let cookie = format!(
            "{name}{}; HttpOnly; SameSite=Strict; Path=/; Max-Age={COOKIE_AGE}",
            context.token
        );
        let headers = [(header::LOCATION, "/"), (header::SET_COOKIE, &cookie)];
        return (Status::FOUND, headers).into_response();
    }
    // The web app manifest and its icons, which Chrome fetches without credentials, are the only files served without it.
    let open = parts.method == Method::GET
        && (path == "/manifest.webmanifest" || path.starts_with("/icons/"));
    if !has_cookie && !open {
        return refuse(Status::FORBIDDEN, "Open plotkeeper from its own link");
    }
    match (parts.method, path) {
        (Method::GET, "/events") => events(context.bus.clone()),
        (Method::POST, command) if command.starts_with("/api/") => {
            let Some(bytes) = read_body(body).await else {
                return refuse(Status::BAD_REQUEST, "Unreadable body");
            };
            let name = command[5..].to_owned();
            tokio::task::spawn_blocking(move || call(&context, &name, bytes))
                .await
                .expect("command panicked")
        }
        (Method::GET, file) => {
            let file = file.trim_start_matches('/');
            let file = if file.is_empty() { "index.html" } else { file };
            if file.split('/').any(|part| part == ".." || part.is_empty()) {
                return refuse(Status::NOT_FOUND, "Not found");
            }
            match context.assets.iter().find(|(name, _)| *name == file) {
                Some((name, bytes)) => {
                    // No frame of the page loads a URL: a micro-world's srcdoc frame can still navigate itself.
                    let headers = [
                        (header::CONTENT_TYPE, content_type(name)),
                        (header::CONTENT_SECURITY_POLICY, "frame-src 'none'"),
                    ];
                    (headers, *bytes).into_response()
                }
                None => refuse(Status::NOT_FOUND, "Not found"),
            }
        }
        _ => refuse(Status::METHOD_NOT_ALLOWED, "Method not allowed"),
    }
}

async fn read_body(mut body: Body) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    while let Some(frame) = body.frame().await {
        if let Ok(data) = frame.ok()?.into_data() {
            bytes.extend_from_slice(&data[..data.len().min(BODY_LIMIT - bytes.len())]);
            if bytes.len() == BODY_LIMIT {
                break;
            }
        }
    }
    Some(bytes)
}

fn call(context: &Context, name: &str, bytes: Vec<u8>) -> Response {
    let Ok(body) = String::from_utf8(bytes) else {
        return refuse(Status::BAD_REQUEST, "Unreadable body");
    };
    let args = if body.trim().is_empty() {
        Value::Null
    } else {
        match serde_json::from_str(&body) {
            Ok(args) => args,
            Err(e) => return json(Status::BAD_REQUEST, Value::String(e.to_string())),
        }
    };
    match api::call(&context.app, &*context.bus, name, args) {
        Ok(reply) => json(Status::OK, reply),
        Err(Failure::Unknown) => json(Status::NOT_FOUND, Value::String("no such command".into())),
        Err(Failure::Bad(why)) => json(Status::BAD_REQUEST, Value::String(why)),
        Err(Failure::Failed(why)) => json(Status::INTERNAL_SERVER_ERROR, Value::String(why)),
    }
}

/// The std channel holds every frame. Notify only wakes the async task, so no thread waits on recv.
fn events(bus: Arc<Bus>) -> Response {
    let receiver = bus.subscribe();
    let (mut out, body) = Channel::<Bytes>::new(1);
    tokio::spawn(async move {
        let mut frame: Frame = [Bytes::from_static(b": open\n\n")].into();
        'open: loop {
            for piece in frame.iter() {
                if out.send_data(piece.clone()).await.is_err() {
                    break 'open;
                }
            }
            frame = loop {
                // Register before checking the queue so a publish between try_recv and await wakes us.
                let published = bus.published.notified();
                match receiver.try_recv() {
                    Ok(event) => break event,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                    Err(mpsc::TryRecvError::Empty) => {}
                }
                if time::timeout(KEEPALIVE, published).await.is_err() {
                    break [Bytes::from_static(b": keepalive\n\n")].into();
                }
            };
        }
        // The closed tab may have been the one that said it is focused.
        bus.focus(false);
    });
    let headers = [
        (header::CONTENT_TYPE, "text/event-stream"),
        (header::CACHE_CONTROL, "no-cache"),
        (header::CONNECTION, "close"),
    ];
    (headers, Body::new(body)).into_response()
}
