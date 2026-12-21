//! `sceno preview`: a local, authenticated edit and inspection session.
//!
//! Serves the Go preview web UI (`internal/preview/web`) unchanged and
//! implements its HTTP contract: `/api/state`, `/api/events` (server-sent
//! events), `/api/source`, `/api/repair/preview`, `/api/repair/apply`,
//! `/api/undo` and `/api/export`. The server listens on 127.0.0.1 only,
//! accepts loopback `Host` names only, requires the session token on every
//! API call and rejects cross-origin writes.
mod sanitize;
mod state;

use state::{MAX_SOURCE_SIZE, Proposal, RepairRequest, Session, State, preview_repair};
use std::{
    io::{Cursor, Read, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tiny_http::{Header, Method, Request, Response, StatusCode};

const USAGE: &str = "Usage: sceno preview FILE [--port N] [--no-open]
  -i FILE      input .kdl file (or pass its path as a positional argument)
  --port N     local server port (0 chooses an available port)
  --no-open    print the preview URL without opening a browser";
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; img-src 'self' data: blob:; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'";
const WATCH_INTERVAL: Duration = Duration::from_millis(400);
const KEEPALIVE: Duration = Duration::from_secs(20);

const INDEX_HTML: &str = include_str!("../../internal/preview/web/index.html");
const APP_CSS: &str = include_str!("../../internal/preview/web/app.css");
const APP_JS: &str = include_str!("../../internal/preview/web/app.js");
const STATE_JS: &str = include_str!("../../internal/preview/web/state.js");

#[derive(Debug, PartialEq)]
struct Args {
    input: String,
    port: u16,
    open: bool,
}

/// Parses `sceno preview` arguments (everything after the command name).
/// Accepts Go flag spellings: `-port`/`--port`, `=value` forms, booleans
/// such as `--no-open=false`, a positional path and `--`. Returns `None`
/// after printing help.
fn parse_args(args: &[String]) -> Result<Option<Args>, String> {
    let mut input: Option<String> = None;
    let mut port = 0u16;
    let mut open = true;
    let mut positional = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        i += 1;
        if arg == "--" {
            positional.extend(args[i..].iter().cloned());
            break;
        }
        if !arg.starts_with('-') || arg == "-" {
            positional.push(arg.clone());
            continue;
        }
        let flag = arg.strip_prefix("--").unwrap_or(&arg[1..]);
        let (name, inline) = match flag.split_once('=') {
            Some((n, v)) => (n, Some(v.to_owned())),
            None => (flag, None),
        };
        let mut value = || -> Result<String, String> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            let v = args
                .get(i)
                .cloned()
                .ok_or_else(|| format!("preview: flag needs an argument: -{name}\n{USAGE}"))?;
            i += 1;
            Ok(v)
        };
        match name {
            "h" | "help" => {
                println!("{USAGE}");
                return Ok(None);
            }
            "i" => input = Some(value()?),
            "port" => {
                let raw = value()?;
                let n: i64 = raw.parse().map_err(|_| {
                    format!("preview: invalid value {raw:?} for flag -port: parse error")
                })?;
                port = u16::try_from(n)
                    .map_err(|_| "preview: port must be between 0 and 65535".to_owned())?;
            }
            "no-open" => {
                open = !match inline.as_deref() {
                    None => true,
                    Some(v) => crate::parse_bool(v).ok_or_else(|| {
                        format!("preview: invalid boolean value {v:?} for -no-open")
                    })?,
                }
            }
            _ => {
                return Err(format!(
                    "preview: flag provided but not defined: {arg}\n{USAGE}"
                ));
            }
        }
    }
    if positional.len() > 1 || (positional.len() == 1 && input.is_some()) {
        return Err("preview: specify one input file, using -i or a positional path".into());
    }
    let input = positional.pop().or(input).unwrap_or_default();
    if input.trim().is_empty() {
        return Err("preview: input .kdl file required; use sceno preview diagram.kdl".into());
    }
    Ok(Some(Args { input, port, open }))
}

/// Runs `sceno preview` until the process is interrupted. `args` excludes
/// the command name.
pub fn run(args: Vec<String>) -> Result<(), String> {
    let Some(args) = parse_args(&args)? else {
        return Ok(());
    };
    serve(&args)
}

/// Random base32 text from the operating system's generator.
pub(crate) fn random_text(len: usize) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut bytes = vec![0u8; len];
    let os = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes));
    if os.is_err() {
        // RandomState keys come from the OS generator on every platform.
        use std::hash::{BuildHasher, Hasher};
        for chunk in bytes.chunks_mut(8) {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(chunk.as_ptr() as u64);
            chunk.copy_from_slice(&h.finish().to_le_bytes()[..chunk.len()]);
        }
    }
    bytes
        .iter()
        .map(|b| ALPHABET[usize::from(b % 32)] as char)
        .collect()
}

struct App {
    token: String,
    session: Mutex<Session>,
    next_subscriber: AtomicU64,
}

impl App {
    fn lock(&self) -> MutexGuard<'_, Session> {
        // A panic while holding the lock must not end the session: every
        // mutation rebuilds the state as a whole.
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn serve(args: &Args) -> Result<(), String> {
    let session = Session::open(&PathBuf::from(&args.input))?;
    let path = session.path.clone();
    let app = Arc::new(App {
        token: random_text(26),
        session: Mutex::new(session),
        next_subscriber: AtomicU64::new(1),
    });
    let listener = TcpListener::bind(("127.0.0.1", args.port)).map_err(|e| e.to_string())?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    let server = tiny_http::Server::from_listener(listener, None).map_err(|e| e.to_string())?;
    let url = format!("http://{address}/?token={}", app.token);
    {
        let mut out = std::io::stdout().lock();
        // One write keeps the banner in one pipe chunk for scripts that
        // read the URL from the first output they see.
        let banner = format!(
            "Sceno preview · {}\n{url}\nPress Ctrl-C to stop.\n",
            path.display()
        );
        let _ = out.write_all(banner.as_bytes());
        let _ = out.flush();
    }
    let watcher = app.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(WATCH_INTERVAL);
            let _ = watcher.lock().refresh();
        }
    });
    if args.open
        && let Err(e) = open_url(&url)
    {
        eprintln!("Could not open browser: {e}. Open the URL above.");
    }
    for request in server.incoming_requests() {
        let app = app.clone();
        thread::spawn(move || handle(&app, request));
    }
    Ok(())
}

/// Starts the platform browser launcher without waiting for it. Some
/// launchers stay in the foreground while the browser runs; a separate
/// process group keeps terminal signals away from it.
fn open_url(url: &str) -> std::io::Result<()> {
    use std::process::{Command, Stdio};
    let mut command = if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn()?;
    thread::spawn(move || match child.wait() {
        Ok(status) if !status.success() => {
            eprintln!("Could not open browser: {status}. Open the URL above.")
        }
        Err(e) => eprintln!("Could not open browser: {e}. Open the URL above."),
        _ => {}
    });
    Ok(())
}

type Reply = Response<Cursor<Vec<u8>>>;

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header")
}

fn with_security(mut response: Reply, api: bool) -> Reply {
    response.add_header(header("Content-Security-Policy", CSP));
    response.add_header(header("Referrer-Policy", "no-referrer"));
    response.add_header(header("X-Content-Type-Options", "nosniff"));
    if api {
        response.add_header(header("Cache-Control", "no-store"));
    }
    response
}

fn bytes(status: u16, content_type: &str, body: Vec<u8>) -> Reply {
    Response::from_data(body)
        .with_status_code(StatusCode(status))
        .with_header(header("Content-Type", content_type))
}

fn text(status: u16, message: &str) -> Reply {
    bytes(
        status,
        "text/plain; charset=utf-8",
        format!("{message}\n").into_bytes(),
    )
}

fn json<T: serde::Serialize>(status: u16, value: &T) -> Reply {
    let mut body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    body.push(b'\n');
    bytes(status, "application/json", body)
}

fn error(status: u16, code: &str, message: &str) -> Reply {
    json(
        status,
        &serde_json::json!({"error": code, "message": message}),
    )
}

fn header_value<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

/// The host part of a `Host` header, like Go's `net.SplitHostPort` with a
/// fallback to the whole value.
fn host_name(host: &str) -> &str {
    if let Some(rest) = host.strip_prefix('[')
        && let Some((inner, port)) = rest.split_once(']')
        && (port.is_empty() || port.starts_with(':'))
    {
        return inner;
    }
    match host.split_once(':') {
        Some((name, port)) if !port.contains(':') => name,
        _ => host,
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = |c: u8| (c as char).to_digit(16);
                match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    (Some(h), Some(l)) => {
                        out.push((h * 16 + l) as u8);
                        i += 2;
                    }
                    _ => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query(url: &str, key: &str) -> Option<String> {
    let (_, q) = url.split_once('?')?;
    q.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (percent_decode(k) == key).then(|| percent_decode(v))
    })
}

/// Go's `http.CrossOriginProtection`: unsafe methods must come from the same
/// origin, judged by `Sec-Fetch-Site` or else by `Origin` against `Host`.
fn cross_origin(request: &Request) -> bool {
    if matches!(
        request.method(),
        Method::Get | Method::Head | Method::Options
    ) {
        return false;
    }
    if let Some(site) = header_value(request, "Sec-Fetch-Site") {
        return !matches!(site, "same-origin" | "none");
    }
    let Some(origin) = header_value(request, "Origin") else {
        return false;
    };
    let host = header_value(request, "Host").unwrap_or_default();
    origin
        .split_once("://")
        .is_none_or(|(_, authority)| authority != host)
}

fn handle(app: &App, mut request: Request) {
    let url = request.url().to_owned();
    let path = url.split(['?', '#']).next().unwrap_or("/").to_owned();
    let host = header_value(&request, "Host").unwrap_or_default();
    if !matches!(host_name(host), "127.0.0.1" | "localhost" | "::1") {
        let _ = request.respond(text(403, "loopback host required"));
        return;
    }
    let api = path.starts_with("/api/");
    if api {
        let token = if path == "/api/events" {
            query(&url, "token").unwrap_or_default()
        } else {
            header_value(&request, "X-Sceno-Token")
                .unwrap_or_default()
                .to_owned()
        };
        if !constant_time_eq(token.as_bytes(), app.token.as_bytes()) {
            let reply = error(
                401,
                "unauthorized",
                "Open the preview URL printed in your terminal.",
            );
            let _ = request.respond(with_security(reply, false));
            return;
        }
    }
    if cross_origin(&request) {
        let reply = text(403, "cross-origin request detected");
        let _ = request.respond(with_security(reply, api));
        return;
    }
    let method = request.method().clone();
    let get = matches!(method, Method::Get | Method::Head);
    let post = method == Method::Post;
    let reply = match path.as_str() {
        "/api/events" if get => return events(app, request),
        "/api/state" if get => {
            let mut session = app.lock();
            let _ = session.refresh();
            json(200, &session.state)
        }
        "/api/export" if get => export(app, &url),
        "/api/source" if post => source(app, &mut request),
        "/api/repair/preview" if post => repair_preview(app, &mut request),
        "/api/repair/apply" if post => repair_apply(app, &mut request),
        "/api/undo" if post => undo(app, &mut request),
        "/api/events" | "/api/state" | "/api/export" => {
            text(405, "Method Not Allowed").with_header(header("Allow", "GET, HEAD"))
        }
        "/api/source" | "/api/repair/preview" | "/api/repair/apply" | "/api/undo" => {
            text(405, "Method Not Allowed").with_header(header("Allow", "POST"))
        }
        _ => asset(&path, get),
    };
    let _ = request.respond(with_security(reply, api));
}

fn asset(path: &str, get: bool) -> Reply {
    use sceno_rs::layout::{Weight, font_bytes};
    let font = |w| (font_bytes(w).to_vec(), "font/ttf");
    let (body, kind) = match path {
        "/" => (INDEX_HTML.as_bytes().to_vec(), "text/html; charset=utf-8"),
        "/index.html" => {
            return text(301, "Moved Permanently").with_header(header("Location", "./"));
        }
        "/app.css" => (APP_CSS.as_bytes().to_vec(), "text/css; charset=utf-8"),
        "/app.js" => (APP_JS.as_bytes().to_vec(), "text/javascript; charset=utf-8"),
        "/state.js" => (
            STATE_JS.as_bytes().to_vec(),
            "text/javascript; charset=utf-8",
        ),
        "/fonts/Inter-Regular.ttf" => font(Weight::Regular),
        "/fonts/Inter-Medium.ttf" => font(Weight::Medium),
        "/fonts/Inter-SemiBold.ttf" => font(Weight::SemiBold),
        "/fonts/Inter-Bold.ttf" => font(Weight::Bold),
        _ => return text(404, "404 page not found"),
    };
    if !get {
        return text(405, "Method Not Allowed").with_header(header("Allow", "GET, HEAD"));
    }
    let reply = bytes(200, kind, body);
    if path.starts_with("/fonts/") {
        reply.with_header(header("Cache-Control", "private, max-age=3600"))
    } else {
        reply
    }
}

/// Streams `change` events with the current revision. Each subscriber holds
/// one pending notification; later ones coalesce like the Go server.
fn events(app: &App, request: Request) {
    let (tx, rx) = mpsc::sync_channel::<String>(1);
    let id = app.next_subscriber.fetch_add(1, Ordering::Relaxed);
    let revision = {
        let mut session = app.lock();
        session.subscribers.push((id, tx));
        session.state.revision.clone()
    };
    let mut writer = request.into_writer();
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Accel-Buffering: no\r\nContent-Security-Policy: {CSP}\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\nevent: change\ndata: {revision}\n\n"
    );
    let mut ok = writer
        .write_all(head.as_bytes())
        .and_then(|()| writer.flush())
        .is_ok();
    while ok {
        let chunk = match rx.recv_timeout(KEEPALIVE) {
            Ok(revision) => format!("event: change\ndata: {revision}\n\n"),
            Err(mpsc::RecvTimeoutError::Timeout) => ": keepalive\n\n".into(),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        ok = writer
            .write_all(chunk.as_bytes())
            .and_then(|()| writer.flush())
            .is_ok();
    }
    app.lock().subscribers.retain(|(sid, _)| *sid != id);
}

/// Decodes exactly one JSON object with no unknown fields, within the
/// source limit plus room for the envelope.
fn decode<T: serde::de::DeserializeOwned>(request: &mut Request) -> Result<T, Reply> {
    let limit = MAX_SOURCE_SIZE + 65_536;
    let mut body = Vec::new();
    if let Err(e) = request
        .as_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut body)
    {
        return Err(error(400, "invalid_request", &e.to_string()));
    }
    if body.len() > limit {
        return Err(error(
            400,
            "invalid_request",
            "http: request body too large",
        ));
    }
    let mut stream = serde_json::Deserializer::from_slice(&body).into_iter::<T>();
    let value = match stream.next() {
        Some(Ok(value)) => value,
        Some(Err(e)) => return Err(error(400, "invalid_request", &e.to_string())),
        None => return Err(error(400, "invalid_request", "EOF")),
    };
    if body[stream.byte_offset()..]
        .iter()
        .any(|b| !b.is_ascii_whitespace())
    {
        return Err(error(400, "invalid_request", "Expected one JSON object."));
    }
    Ok(value)
}

/// Refreshes from disk and requires the client's revision to be current.
fn current(session: &mut Session, expected: &str) -> Result<(), Reply> {
    if let Err(e) = session.refresh() {
        return Err(error(409, "file_unavailable", &e));
    }
    if expected.is_empty() || expected != session.state.revision {
        return Err(error(
            409,
            "stale_revision",
            "The file changed. Reload the current source before applying this edit.",
        ));
    }
    Ok(())
}

#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct SourceRequest {
    revision: String,
    source: String,
}

#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct ApplyRequest {
    revision: String,
    proposal_id: String,
}

#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct UndoRequest {
    revision: String,
}

fn source(app: &App, request: &mut Request) -> Reply {
    let req: SourceRequest = match decode(request) {
        Ok(req) => req,
        Err(reply) => return reply,
    };
    if req.source.len() > MAX_SOURCE_SIZE {
        return error(400, "source_too_large", "Source exceeds 2 MiB limit.");
    }
    let mut session = app.lock();
    if let Err(reply) = current(&mut session, &req.revision) {
        return reply;
    }
    if req.source != session.state.source
        && let Err(e) = session.write(&req.source, true)
    {
        return error(409, "write_failed", &e);
    }
    json(200, &session.state)
}

fn repair_preview(app: &App, request: &mut Request) -> Reply {
    let req: RepairRequest = match decode(request) {
        Ok(req) => req,
        Err(reply) => return reply,
    };
    let mut session = app.lock();
    if let Err(reply) = current(&mut session, &req.revision) {
        return reply;
    }
    let result = match preview_repair(&session.state.source, session.report.clone(), &req) {
        Ok(result) => result,
        Err(e) => return error(400, "repair_failed", &e),
    };
    let id = random_text(26);
    session.proposal = Some(Proposal {
        id: id.clone(),
        revision: req.revision.clone(),
        after_source: result.after_source.clone(),
        request: req,
    });
    let mut body = serde_json::to_value(&result).unwrap_or_default();
    body["id"] = id.into();
    for (key, report) in [
        ("before_report", &result.before_report),
        ("after_report", &result.after_report),
    ] {
        body[key] = crate::reports::json("validate", "preview.kdl", crate::version(), report);
    }
    json(200, &body)
}

fn repair_apply(app: &App, request: &mut Request) -> Reply {
    let req: ApplyRequest = match decode(request) {
        Ok(req) => req,
        Err(reply) => return reply,
    };
    let mut session = app.lock();
    if let Err(reply) = current(&mut session, &req.revision) {
        return reply;
    }
    let Some(proposal) = session.proposal.take_if(|p| {
        !req.proposal_id.is_empty() && p.id == req.proposal_id && p.revision == req.revision
    }) else {
        return error(
            409,
            "stale_proposal",
            "Preview the repair again against the current file.",
        );
    };
    let verified = preview_repair(
        &session.state.source,
        session.report.clone(),
        &proposal.request,
    );
    let after = match verified {
        Ok(v) if v.applicable && v.after_source == proposal.after_source => v.after_source,
        _ => {
            session.proposal = Some(proposal);
            return error(
                409,
                "repair_rejected",
                "This repair did not pass verification. No file was changed.",
            );
        }
    };
    if let Err(e) = session.write(&after, true) {
        session.proposal = Some(proposal);
        return error(409, "write_failed", &e);
    }
    json(200, &session.state)
}

fn undo(app: &App, request: &mut Request) -> Reply {
    let req: UndoRequest = match decode(request) {
        Ok(req) => req,
        Err(reply) => return reply,
    };
    let mut session = app.lock();
    if let Err(reply) = current(&mut session, &req.revision) {
        return reply;
    }
    let Some(last) = session.history.last() else {
        return error(
            409,
            "no_undo",
            "There is no change to undo in this session.",
        );
    };
    if session.state.source != last.after {
        return error(409, "stale_undo", "The source changed after the last edit.");
    }
    let before = last.before.clone();
    if let Err(e) = session.write(&before, false) {
        return error(409, "write_failed", &e);
    }
    session.history.pop();
    session.state.undo_available = !session.history.is_empty();
    json(200, &session.state)
}

fn fonts_css() -> &'static str {
    static CSS: OnceLock<String> = OnceLock::new();
    CSS.get_or_init(crate::fonts)
}

/// `Content-Disposition` like Go's `mime.FormatMediaType`: a bare token, a
/// quoted string, or RFC 2231 encoding for non-ASCII names.
fn disposition(name: &str) -> String {
    let token = |c: char| c.is_ascii_graphic() && !"()<>@,;:\\\"/[]?=".contains(c);
    if !name.is_empty() && name.chars().all(token) {
        format!("attachment; filename={name}")
    } else if name.chars().all(|c| c.is_ascii() && !c.is_ascii_control()) {
        let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
        format!("attachment; filename=\"{escaped}\"")
    } else {
        let mut encoded = String::new();
        for b in name.bytes() {
            if b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b) {
                encoded.push(b as char);
            } else {
                encoded.push_str(&format!("%{b:02X}"));
            }
        }
        format!("attachment; filename*=utf-8''{encoded}")
    }
}

fn export(app: &App, url: &str) -> Reply {
    let format = query(url, "format").unwrap_or_default();
    let (extension, kind) = match format.as_str() {
        "svg" => (".svg", "image/svg+xml"),
        "png" => (".png", "image/png"),
        "pdf" => (".pdf", "application/pdf"),
        "html" => (".html", "text/html; charset=utf-8"),
        "walkthrough" => (".walkthrough.html", "text/html; charset=utf-8"),
        "slides" => (".slides.html", "text/html; charset=utf-8"),
        _ => {
            return error(
                400,
                "invalid_format",
                "Choose svg, png, pdf, html, slides, or walkthrough.",
            );
        }
    };
    // Capture one complete revision; later edits replace both, so a slow
    // download need not hold the session lock.
    let (state, report): (State, _) = {
        let mut session = app.lock();
        if let Err(e) = session.refresh() {
            return error(409, "file_unavailable", &e);
        }
        (session.state.clone(), session.report.clone())
    };
    if let Some(expected) = query(url, "revision")
        && !expected.is_empty()
        && expected != state.revision
    {
        return error(
            409,
            "stale_revision",
            "The file changed. Reload the preview before exporting.",
        );
    }
    let Some(report) = report.filter(|_| state.render_ready) else {
        return error(
            409,
            "not_ready",
            "Resolve structural findings before exporting.",
        );
    };
    let index = match query(url, "slide").filter(|s| !s.is_empty()) {
        None => 1,
        Some(raw) => match raw.parse::<i64>() {
            Ok(n) => n,
            Err(_) => return error(400, "invalid_slide", "Invalid slide number."),
        },
    };
    if index < 1 || index as usize > report.slides.len() {
        return error(400, "invalid_slide", "Slide number is out of range.");
    }
    let index = index as usize;
    if format == "png"
        && state
            .slides
            .get(index - 1)
            .is_some_and(|s| s.png_unavailable)
    {
        return error(
            422,
            "png_too_large",
            "This canvas is too large for PNG. Download SVG or PDF instead.",
        );
    }
    let selected = &report.slides[index - 1];
    let slide = || sceno_rs::render::svg(selected);
    let body: Result<Vec<u8>, String> = match format.as_str() {
        "svg" => Ok(crate::standalone(&slide(), fonts_css()).into_bytes()),
        "html" => Ok(crate::html(&slide(), fonts_css(), selected).into_bytes()),
        "walkthrough" => {
            crate::publication::walkthrough(&report.svgs(), &report.slides).map(String::into_bytes)
        }
        "slides" => {
            let svgs = if report.slides.len() == 1 && selected.aspect.is_empty() {
                let mut d = selected.clone();
                d.aspect = "16x9".into();
                vec![sceno_rs::render::svg(&d)]
            } else {
                report.svgs()
            };
            Ok(crate::publication::deck(&svgs, fonts_css(), &report.slides[0]).into_bytes())
        }
        #[cfg(feature = "export")]
        "png" => sceno_rs::export::png(&slide(), 2.0),
        // Like Go, a multi-slide PDF is the complete deck.
        #[cfg(feature = "export")]
        "pdf" => sceno_rs::export::pdf(&report.svgs()),
        _ => {
            return error(
                501,
                "export_unavailable",
                "This build cannot export PNG or PDF. Download SVG or HTML instead.",
            );
        }
    };
    match body {
        Ok(body) => {
            let stem = state
                .filename
                .rsplit_once('.')
                .map_or(state.filename.as_str(), |(stem, _)| stem);
            bytes(200, kind, body).with_header(header(
                "Content-Disposition",
                &disposition(&format!("{stem}{extension}")),
            ))
        }
        Err(e) => error(500, "export_failed", &e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<Option<Args>, String> {
        parse_args(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn preview_arguments_match_go() {
        for (list, input, port, open) in [
            (&["diagram.kdl"][..], "diagram.kdl", 0, true),
            (
                &["diagram.kdl", "--no-open", "--port", "4123"],
                "diagram.kdl",
                4123,
                false,
            ),
            (
                &["--port=8123", "-i", "my diagram.kdl", "--no-open"],
                "my diagram.kdl",
                8123,
                false,
            ),
            (
                &["--no-open=false", "--", "-diagram.kdl"],
                "-diagram.kdl",
                0,
                true,
            ),
            (
                &["--port", "0", "diagram.kdl", "--no-open"],
                "diagram.kdl",
                0,
                false,
            ),
        ] {
            let got = args(list).unwrap().unwrap();
            assert_eq!(
                got,
                Args {
                    input: input.into(),
                    port,
                    open
                },
                "{list:?}"
            );
        }
        for list in [
            &[][..],
            &["a.kdl", "b.kdl"],
            &["-i", "a.kdl", "b.kdl"],
            &["a.kdl", "--port", "-1"],
            &["a.kdl", "--port=65536"],
            &["a.kdl", "--port", "bad"],
            &["a.kdl", "--unknown"],
            &["--port"],
        ] {
            assert!(args(list).is_err(), "{list:?}");
        }
    }

    #[test]
    fn hosts_and_dispositions() {
        assert_eq!(host_name("127.0.0.1:80"), "127.0.0.1");
        assert_eq!(host_name("[::1]:80"), "::1");
        assert_eq!(host_name("::1"), "::1");
        assert_eq!(host_name("localhost"), "localhost");
        assert_eq!(host_name("evil.test:80"), "evil.test");
        assert_eq!(disposition("a.svg"), "attachment; filename=a.svg");
        assert_eq!(
            disposition("my file.svg"),
            "attachment; filename=\"my file.svg\""
        );
        assert_eq!(
            disposition("ü.svg"),
            "attachment; filename*=utf-8''%C3%BC.svg"
        );
        assert_eq!(
            query("/x?a=1&token=a%2Bb+c", "token").as_deref(),
            Some("a+b c")
        );
    }

    #[test]
    fn sanitizer_keeps_geometry_and_drops_active_content() {
        let svg = r##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" data-x="1" onload="x()"><style>*{}</style><script>alert(1)</script><g class="slide-content"><rect x="1" fill="url(#a)" stroke="red;background:url(javascript:x)"/><text>a &amp; &lt;b&gt;</text><use href="https://x/#a"/><foreignObject><div/></foreignObject></g></svg>"##;
        assert_eq!(
            sanitize::safe_svg(svg),
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><g class="slide-content"><rect x="1" fill="url(#a)"></rect><text>a &amp; &lt;b&gt;</text><use></use></g></svg>"##
        );
        for bad in [
            "<svg><g></svg>",
            "<html/>",
            "<svg/><svg/>",
            "text<svg/>",
            "<svg><!DOCTYPE x></svg>",
            "<svg a=\"1\" a=\"2\"/>",
            "<svg xmlns=\"http://www.w3.org/1999/xhtml\"/>",
        ] {
            assert_eq!(sanitize::safe_svg(bad), "", "{bad}");
        }
    }
}
