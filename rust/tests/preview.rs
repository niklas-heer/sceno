//! `sceno preview` HTTP contract, mirroring Go `internal/preview/server_test.go`.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};

const STARTER: &str = "diagram title=\"Preview\" {\n  shape box api \"API\" icon=api\n  shape cylinder db \"Database\" rightOf=api icon=database\n  edge api -> db\n}\n";
const COLLISION: &str = "diagram layout=free gap=20 {\n shape box a \"A\" x=0 y=150 w=100 h=80\n shape box b \"B\" x=60 y=150 w=100 h=80\n}\n";

struct Preview {
    child: Child,
    port: u16,
    token: String,
    path: PathBuf,
    dir: PathBuf,
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| {
            panic!("{e}: {}", String::from_utf8_lossy(&self.body));
        })
    }
    fn header(&self, name: &str) -> &str {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map_or("", |(_, v)| v.as_str())
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Preview {
    fn start(name: &str, source: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sceno-preview-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("diagram.kdl");
        fs::write(&path, source).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_sceno"))
            .args(["preview", path.to_str().unwrap(), "--no-open"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let url = lines
            .find_map(|l| l.ok().filter(|l| l.starts_with("http://")))
            .expect("preview URL");
        let rest = url.strip_prefix("http://127.0.0.1:").unwrap();
        let (port, token) = rest.split_once("/?token=").unwrap();
        Preview {
            child,
            port: port.parse().unwrap(),
            token: token.to_owned(),
            path,
            dir,
        }
    }

    fn raw(&self, method: &str, target: &str, extra: &[(&str, &str)], body: &str) -> Reply {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let mut head = format!("{method} {target} HTTP/1.1\r\nConnection: close\r\n");
        if !extra.iter().any(|(k, _)| *k == "Host") {
            head.push_str(&format!("Host: 127.0.0.1:{}\r\n", self.port));
        }
        for (k, v) in extra {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
        stream.write_all(head.as_bytes()).unwrap();
        let mut data = Vec::new();
        stream.read_to_end(&mut data).unwrap();
        let split = data.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&data[..split]).into_owned();
        let mut body = data[split + 4..].to_vec();
        let mut lines = head.lines();
        let status = lines
            .next()
            .unwrap()
            .split(' ')
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let headers: Vec<(String, String)> = lines
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
            .collect();
        if headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("Transfer-Encoding") && v == "chunked")
        {
            body = dechunk(&body);
        }
        Reply {
            status,
            headers,
            body,
        }
    }

    fn call(&self, method: &str, target: &str, body: Option<Value>) -> Reply {
        let token = self.token.clone();
        let body = body.map_or(String::new(), |b| b.to_string());
        self.raw(method, target, &[("X-Sceno-Token", &token)], &body)
    }

    fn state(&self) -> Value {
        let reply = self.call("GET", "/api/state", None);
        assert_eq!(reply.status, 200, "{}", reply.text());
        reply.json()
    }
}

fn dechunk(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let line = data.windows(2).position(|w| w == b"\r\n").unwrap();
        let size = usize::from_str_radix(
            String::from_utf8_lossy(&data[..line])
                .split(';')
                .next()
                .unwrap()
                .trim(),
            16,
        )
        .unwrap();
        data = &data[line + 2..];
        if size == 0 {
            return out;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
}

fn post(p: &Preview, path: &str, body: Value) -> Value {
    let reply = p.call("POST", path, Some(body));
    assert_eq!(reply.status, 200, "{path}: {}", reply.text());
    reply.json()
}

#[test]
fn edit_undo_conflict_and_invalid_source() {
    let p = Preview::start("edit", STARTER);
    let before = p.state();
    assert_eq!(before["valid"], true);
    assert_eq!(before["render_ready"], true);
    assert_eq!(before["slides"].as_array().unwrap().len(), 1);
    assert!(
        before["slides"][0]["svg"]
            .as_str()
            .unwrap()
            .starts_with("<svg")
    );
    let rev = before["revision"].as_str().unwrap();

    let changed = post(
        &p,
        "/api/source",
        json!({"revision": rev, "source": "diagram { broken"}),
    );
    assert_eq!(changed["valid"], false);
    assert_eq!(changed["render_ready"], false);
    assert_eq!(changed["undo_available"], true);
    for slide in changed["slides"].as_array().unwrap() {
        assert_eq!(slide["svg"], "");
    }
    assert_eq!(p.call("GET", "/api/export?format=svg", None).status, 409);

    let restored = post(&p, "/api/undo", json!({"revision": changed["revision"]}));
    assert_eq!(restored["source"], STARTER);
    assert_eq!(restored["undo_available"], false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&p.path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640, "file mode changed");
    }

    let external = format!("{STARTER}\n// External editor\n");
    fs::write(&p.path, &external).unwrap();
    let stale = p.call(
        "POST",
        "/api/source",
        Some(json!({"revision": rev, "source": STARTER})),
    );
    assert_eq!(stale.status, 409, "{}", stale.text());
    assert_eq!(fs::read_to_string(&p.path).unwrap(), external);
    let unknown = p.call("POST", "/api/undo", Some(json!({"revision": rev, "x": 1})));
    assert_eq!(unknown.status, 400);
    assert_eq!(unknown.json()["error"], "invalid_request");
    let leftovers = fs::read_dir(&p.dir)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".sceno-preview-")
        })
        .count();
    assert_eq!(leftovers, 0, "temporary files remain");
}

#[test]
fn verified_repair_apply_undo() {
    let p = Preview::start("repair", COLLISION);
    let state = p.state();
    assert_eq!(state["render_ready"], false);
    let issue = state["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["code"] == "collision" && !i["repairs"].as_array().unwrap().is_empty())
        .expect("collision repair");
    assert!(issue["geometry"]["overlap"]["w"].as_f64().unwrap() > 0.0);
    let option = &issue["repairs"][0];
    let request = json!({
        "revision": state["revision"], "slide_index": issue["slide_index"],
        "issue_id": issue["id"], "target": option["target"], "properties": option["properties"],
    });
    let proposed = post(&p, "/api/repair/preview", request);
    assert_eq!(proposed["applicable"], true, "{proposed}");
    assert_eq!(proposed["before_report"]["ok"], false);
    assert_eq!(proposed["before_report"]["errors"][0]["code"], "collision");
    assert_eq!(proposed["after_report"]["ok"], true);
    assert!(!proposed["moves"].as_array().unwrap().is_empty());
    assert_eq!(
        fs::read_to_string(&p.path).unwrap(),
        COLLISION,
        "preview wrote file"
    );

    let applied = post(
        &p,
        "/api/repair/apply",
        json!({"revision": state["revision"], "proposal_id": proposed["id"]}),
    );
    assert_eq!(applied["valid"], true);
    assert_eq!(applied["source"], proposed["after_source"]);
    assert_eq!(applied["undo_available"], true);
    let reused = p.call(
        "POST",
        "/api/repair/apply",
        Some(json!({"revision": applied["revision"], "proposal_id": proposed["id"]})),
    );
    assert_eq!(reused.status, 409, "proposal reused");
    let undone = post(&p, "/api/undo", json!({"revision": applied["revision"]}));
    assert_eq!(undone["source"], COLLISION);

    let stale = post(
        &p,
        "/api/repair/preview",
        json!({"revision": undone["revision"], "slide_index": 1, "issue_id": "nope",
               "target": "b", "properties": {"dx": "1"}}),
    );
    assert_eq!(stale["applicable"], false);
}

#[test]
fn loopback_authentication_and_origin() {
    let p = Preview::start("auth", STARTER);
    let token = p.token.clone();
    for (host, token, origin, want) in [
        ("127.0.0.1", "", "", 401),
        ("evil.example", token.as_str(), "", 403),
        ("127.0.0.1", token.as_str(), "https://evil.example", 403),
    ] {
        let mut headers = vec![("Host", host), ("X-Sceno-Token", token)];
        if !origin.is_empty() {
            headers.push(("Origin", origin));
        }
        let reply = p.raw("POST", "/api/source", &headers, "{}");
        assert_eq!(reply.status, want, "host {host} origin {origin}");
    }
    let page = p.raw("GET", "/", &[], "");
    assert_eq!(page.status, 200);
    assert!(
        page.header("Content-Security-Policy")
            .contains("frame-ancestors 'none'")
    );
    assert!(page.text().contains("app.js"));
    assert_eq!(
        p.call("GET", "/api/state", None).header("Cache-Control"),
        "no-store"
    );
    assert_eq!(p.raw("GET", "/missing", &[], "").status, 404);
}

#[test]
fn export_and_source_locations() {
    let p = Preview::start("export", STARTER);
    let state = p.state();
    assert!(state["slides"][0]["nodes"][0]["line"].as_u64().unwrap() > 0);
    assert!(
        state["slides"][0]["nodes"][0]["source"]
            .as_str()
            .unwrap()
            .starts_with("shape box api")
    );
    let svg = p.call("GET", "/api/export?format=svg", None);
    assert_eq!(svg.status, 200);
    assert!(svg.text().contains("<svg") && svg.text().contains("data:font/ttf;base64,"));
    assert_eq!(
        svg.header("Content-Disposition"),
        "attachment; filename=diagram.svg"
    );
    assert_eq!(
        p.call("GET", "/api/export?format=svg&slide=999", None)
            .status,
        400
    );
    assert_eq!(p.call("GET", "/api/export?format=gif", None).status, 400);
    let stale = p.call("GET", "/api/export?format=svg&revision=old", None);
    assert_eq!(stale.status, 409);
    for face in ["Regular", "Medium", "SemiBold", "Bold"] {
        let font = p.raw("GET", &format!("/fonts/Inter-{face}.ttf"), &[], "");
        assert_eq!(font.status, 200);
        assert_eq!(font.header("Content-Type"), "font/ttf");
        assert!(!font.body.is_empty());
    }
}

#[cfg(feature = "export")]
#[test]
fn oversized_preview_keeps_vector_export() {
    let p = Preview::start(
        "oversized",
        "diagram layout=free {\n shape box a \"A\" x=0 y=0 w=18000 h=80\n}\n",
    );
    let state = p.state();
    assert_eq!(state["render_ready"], true, "{state}");
    assert_eq!(state["slides"][0]["png_unavailable"], true);
    assert_eq!(p.call("GET", "/api/export?format=svg", None).status, 200);
    let png = p.call("GET", "/api/export?format=png", None);
    assert_eq!(png.status, 422);
    assert!(png.text().contains("png_too_large"));
}

#[cfg(unix)]
#[test]
fn missing_file_and_symlink_replacement() {
    let p = Preview::start("missing", STARTER);
    let rev = p.state()["revision"].clone();
    fs::remove_file(&p.path).unwrap();
    let state = p.state();
    assert_ne!(state["file_error"].as_str().unwrap_or_default(), "");
    assert_eq!(state["render_ready"], false);
    let other = p.dir.join("other.kdl");
    fs::write(&other, STARTER).unwrap();
    std::os::unix::fs::symlink(&other, &p.path).unwrap();
    let reply = p.call(
        "POST",
        "/api/source",
        Some(json!({"revision": rev, "source": "oops"})),
    );
    assert_eq!(reply.status, 409, "symlink replacement accepted");
    assert_eq!(fs::read_to_string(&other).unwrap(), STARTER);
}

#[test]
fn events_stream() {
    let p = Preview::start("events", STARTER);
    let mut stream = TcpStream::connect(("127.0.0.1", p.port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "GET /api/events?token={} HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
        p.token, p.port
    )
    .unwrap();
    let mut reader = BufReader::new(stream);
    let mut seen = String::new();
    let mut line = String::new();
    while !seen.contains("event: change\n") {
        line.clear();
        assert!(reader.read_line(&mut line).unwrap() > 0, "stream closed");
        seen.push_str(&line.replace("\r\n", "\n"));
    }
    assert!(seen.contains("text/event-stream"));
    // An external edit reaches subscribers through the file watcher.
    fs::write(&p.path, format!("{STARTER}// edit\n")).unwrap();
    let mut events = 0;
    while events < 1 {
        line.clear();
        assert!(reader.read_line(&mut line).unwrap() > 0, "stream closed");
        if line.starts_with("event: change") {
            events += 1;
        }
    }
}

#[test]
fn walkthrough_download_contains_every_step_and_embeds_subset_fonts() {
    let p = Preview::start("walkthrough", include_str!("../examples/worker-outage.kdl"));
    assert_eq!(p.state()["walkthrough_available"], true);
    let response = p.call("GET", "/api/export?format=walkthrough&slide=3", None);
    assert_eq!(response.status, 200);
    assert!(
        response
            .header("Content-Disposition")
            .contains("diagram.walkthrough.html")
    );
    assert_eq!(response.text().matches("<template data-title=").count(), 4);
    assert_eq!(
        response.text().matches("data:font/woff2;base64,").count(),
        4
    );
    assert!(response.text().contains("data-meter=\"Queued jobs\""));
}

#[test]
fn preview_keeps_illustrated_vectors() {
    let p = Preview::start("illustrated", include_str!("../examples/illustrated.kdl"));
    let state = p.state();
    assert_eq!(state["render_ready"], true);
    let svg = state["slides"][0]["svg"].as_str().unwrap();
    assert_eq!(svg.matches("scale(0.916667)").count(), 6);
    assert!(svg.contains("#174aff"));
    assert!(svg.contains("stroke-dasharray"));
}
