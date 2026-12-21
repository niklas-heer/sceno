//! Preview session state: the JSON snapshot the web UI renders, verified
//! repairs, safe source writes and session Undo. Mirrors Go
//! `internal/preview/state.go` and the session half of `server.go`.
use super::sanitize::safe_svg;
use sceno_rs::{
    engine::{Report, evaluate},
    model::{Issue, Rect},
    render,
    repair::{self, Repair},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, mpsc::SyncSender},
    time::{SystemTime, UNIX_EPOCH},
};

pub use sceno_rs::parser::MAX_SOURCE_BYTES as MAX_SOURCE_SIZE;
const MAX_HISTORY: usize = 20;
const PNG_SCALE: f64 = 2.0;
const NON_STRUCTURAL_READABILITY: [&str; 4] = [
    "dense_layout",
    "slide_crowded",
    "too_many_elements",
    "weak_hierarchy",
];
const NON_STRUCTURAL_STYLE: [&str; 4] = [
    "sparse_layout",
    "suggest_compact",
    "suggest_annotation",
    "misaligned",
];

#[derive(Debug, Clone, Default, Serialize)]
pub struct State {
    pub walkthrough_available: bool,
    pub revision: String,
    pub filename: String,
    pub source: String,
    pub valid: bool,
    pub render_ready: bool,
    pub score: u8,
    pub summary: String,
    pub undo_available: bool,
    pub updated_at: String,
    pub slides: Vec<Slide>,
    pub issues: Vec<IssueView>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file_error: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Slide {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub png_unavailable: bool,
    pub index: usize,
    pub title: String,
    pub svg: String,
    pub canvas: Rect,
    pub nodes: Vec<NodeView>,
    pub issues: Vec<IssueView>,
    pub spacing: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct NodeView {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub bounds: Rect,
    pub line: usize,
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IssueView {
    pub id: String,
    pub slide_index: usize,
    pub severity: String,
    pub category: String,
    pub code: String,
    pub message: String,
    pub fix: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub line: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub geometry: Option<Geometry>,
    pub repairs: Vec<Repair>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Geometry {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub bounds: BTreeMap<String, Rect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlap: Option<Rect>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The repair request body, including the session revision (Go embeds
/// `repair.Request` next to `revision`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RepairRequest {
    pub revision: String,
    pub slide_index: usize,
    pub target: String,
    pub properties: BTreeMap<String, String>,
    pub issue_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct NodeMove {
    pub slide_index: usize,
    pub target: String,
    pub before: Rect,
    pub after: Rect,
    pub dx: f64,
    pub dy: f64,
}

#[derive(Serialize)]
pub struct PreviewResult {
    pub applicable: bool,
    pub reasons: Vec<String>,
    pub before_source: String,
    pub after_source: String,
    pub before_score: f64,
    pub after_score: f64,
    pub moves: Vec<NodeMove>,
    // Only the review response serializes these as public validation reports.
    #[serde(skip)]
    pub before_report: Arc<Report>,
    #[serde(skip)]
    pub after_report: Arc<Report>,
}

pub fn revision(source: &[u8]) -> String {
    let digest = Sha256::digest(source);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Fingerprints exact current evidence and offered repairs, so stale
/// evidence cannot authorize an edit after geometry or candidates change.
/// Source lines are presentation metadata and excluded, like Go `IssueID`.
fn issue_id(issue: &Issue, repairs: &[Repair]) -> String {
    let evidence = serde_json::json!({
        "code": issue.code,
        "message": issue.message,
        "fix": issue.fix,
        "slide_index": issue.slide_index,
        "nodes": issue.nodes,
        "warning": issue.warning,
        "repairs": repairs,
    });
    revision(evidence.to_string().as_bytes())
}

fn category(issue: &Issue) -> &'static str {
    if !issue.warning {
        "structural"
    } else if NON_STRUCTURAL_READABILITY.contains(&issue.code.as_str()) {
        "readability"
    } else if NON_STRUCTURAL_STYLE.contains(&issue.code.as_str()) {
        "style"
    } else {
        "structural"
    }
}

/// The repairs the source editor may apply for `issue`: only the engine's
/// current verified-move candidates, never an overlap declaration.
fn offered(report: &Report, issue: &Issue) -> Vec<Repair> {
    issue
        .slide_index
        .checked_sub(1)
        .and_then(|i| report.slides.get(i))
        .map(|d| repair::candidates(d, issue))
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r.action == "set_property" && !r.target.is_empty() && !r.properties.is_empty())
        .collect()
}

fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (r, btm) = (a.right().min(b.right()), a.bottom().min(b.bottom()));
    (r > x && btm > y).then_some(Rect {
        x,
        y,
        w: r - x,
        h: btm - y,
    })
}

fn geometry(report: &Report, issue: &Issue) -> Option<Geometry> {
    let slide = report.slides.get(issue.slide_index.checked_sub(1)?)?;
    let bounds: BTreeMap<String, Rect> = issue
        .nodes
        .iter()
        .filter_map(|id| slide.nodes.iter().find(|n| n.id == *id))
        .map(|n| (n.id.clone(), n.rect))
        .collect();
    if bounds.is_empty() {
        return None;
    }
    let overlap = match bounds.values().collect::<Vec<_>>()[..] {
        [a, b] => intersection(*a, *b),
        _ => None,
    };
    Some(Geometry { bounds, overlap })
}

fn finite(r: &Rect) -> bool {
    [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite())
}

/// Reads `width`/`height` or the `viewBox` of the root element, the
/// coordinate system node bounds and the inspection overlay share.
fn canvas(svg: &str) -> Rect {
    let head = svg.split('>').next().unwrap_or_default();
    let attr = |name: &str| {
        let key = format!(" {name}=\"");
        let start = head.find(&key)? + key.len();
        let len = head[start..].find('"')?;
        Some(&head[start..start + len])
    };
    if let Some(view) = attr("viewBox") {
        let v: Vec<f64> = view
            .split([' ', ','])
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse().ok())
            .collect();
        if let [x, y, w, h] = v[..] {
            return Rect { x, y, w, h };
        }
    }
    let num = |name| attr(name).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    Rect {
        x: 0.0,
        y: 0.0,
        w: num("width"),
        h: num("height"),
    }
}

#[cfg(feature = "export")]
fn png_unavailable(canvas: Rect) -> bool {
    sceno_rs::export::check_png_size(canvas.w * PNG_SCALE, canvas.h * PNG_SCALE).is_err()
}
#[cfg(not(feature = "export"))]
fn png_unavailable(_: Rect) -> bool {
    let _ = PNG_SCALE;
    false
}

/// RFC 3339 UTC with nanoseconds, like Go's `time.Time` JSON encoding. The UI
/// compares it to tell a rebuilt snapshot from a repeated one.
fn timestamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let mut out = format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    );
    let nanos = now.subsec_nanos();
    if nanos > 0 {
        let frac = format!("{nanos:09}");
        out.push('.');
        out.push_str(frac.trim_end_matches('0'));
    }
    out.push('Z');
    out
}

fn invalidate(state: &mut State, message: String) {
    state.valid = false;
    state.render_ready = false;
    state.issues.push(IssueView {
        id: revision(message.as_bytes()),
        slide_index: 0,
        severity: "error".into(),
        category: "structural".into(),
        code: "layout".into(),
        message: message.clone(),
        fix: String::new(),
        line: 0,
        nodes: Vec::new(),
        geometry: None,
        repairs: Vec::new(),
    });
    state.summary = message;
}

fn summary(report: &Report) -> String {
    if report.slides.is_empty() {
        return report
            .errors
            .first()
            .map_or("The source has no slides.".into(), |e| {
                format!("The source does not parse: {}", e.message)
            });
    }
    let n = report.errors.len();
    format!(
        "{n} {} must be fixed before the diagram can render.",
        if n == 1 { "error" } else { "errors" }
    )
}

/// Builds the UI snapshot for `source`. A layout or render panic becomes a
/// visible structural finding instead of ending the long-lived session.
pub fn build_state(source: &[u8], path: &Path) -> (State, Option<Arc<Report>>) {
    let base = State {
        walkthrough_available: true,
        revision: revision(source),
        filename: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        source: String::from_utf8_lossy(source).into_owned(),
        updated_at: timestamp(),
        ..State::default()
    };
    let text = base.source.clone();
    let attempt = std::panic::catch_unwind(|| {
        let report = evaluate(&text);
        let state = snapshot(base.clone(), &report);
        (state, report)
    });
    match attempt {
        Ok((state, report)) => (state, Some(Arc::new(report))),
        Err(problem) => {
            let detail = problem
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| problem.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "internal error".into());
            let mut state = base;
            invalidate(
                &mut state,
                format!("Layout could not be computed: {detail}. Update the source to continue."),
            );
            (state, None)
        }
    }
}

fn snapshot(mut out: State, report: &Report) -> State {
    out.valid = report.ok;
    out.render_ready = report.ok;
    out.score = report.visual_score;
    out.summary = summary(report);
    let lines: Vec<&str> = out.source.lines().collect();
    for (issue, level) in report
        .errors
        .iter()
        .map(|i| (i, "error"))
        .chain(report.warnings.iter().map(|i| (i, "warning")))
    {
        let repairs = offered(report, issue);
        let category = category(issue);
        if category == "structural" {
            out.render_ready = false;
        }
        out.issues.push(IssueView {
            id: issue_id(issue, &repairs),
            slide_index: issue.slide_index,
            severity: level.into(),
            category: category.into(),
            code: issue.code.clone(),
            message: issue.message.clone(),
            fix: issue.fix.clone(),
            line: issue.line,
            nodes: issue.nodes.clone(),
            geometry: geometry(report, issue),
            repairs,
        });
    }
    if out.valid {
        out.summary = if out.render_ready {
            "Ready to export. Optional suggestions are listed separately.".into()
        } else {
            "The source is valid. Resolve structural findings before sharing.".into()
        };
    }
    let mut failed = None;
    for (i, d) in report.slides.iter().enumerate() {
        let mut view = Slide {
            png_unavailable: false,
            index: i + 1,
            title: d.title.clone(),
            svg: String::new(),
            canvas: Rect::default(),
            nodes: Vec::new(),
            issues: Vec::new(),
            spacing: crate::reports::spacing(d),
        };
        // Invalid sources get diagnostics but never a new render. The browser
        // keeps its last valid view with a clearly marked stale state.
        if report.ok {
            let raw = render::svg(d);
            view.canvas = canvas(&raw);
            view.png_unavailable = png_unavailable(view.canvas);
            view.svg = safe_svg(&raw);
            if view.svg.is_empty() && failed.is_none() {
                failed = Some(i + 1);
            }
        }
        for n in &d.nodes {
            let source = n
                .line
                .checked_sub(1)
                .and_then(|l| lines.get(l))
                .map_or(String::new(), |l| l.trim().to_owned());
            view.nodes.push(NodeView {
                id: n.id.clone(),
                label: n.label.clone(),
                kind: n.kind.clone(),
                bounds: n.rect,
                line: n.line,
                source,
            });
        }
        view.issues = out
            .issues
            .iter()
            .filter(|issue| issue.slide_index == i + 1 || (issue.slide_index == 0 && i == 0))
            .cloned()
            .collect();
        out.slides.push(view);
    }
    if let Some(slide) = failed {
        invalidate(
            &mut out,
            format!(
                "Slide {slide} could not be displayed safely. Check its labels and paint properties before continuing."
            ),
        );
    }
    if !out.valid {
        for slide in &mut out.slides {
            slide.svg.clear();
        }
    }
    // serde_json writes non-finite numbers as null. Keep them out of the API
    // while preserving the editable source.
    let geometry_ok = out.slides.iter().all(|s| {
        finite(&s.canvas)
            && s.nodes.iter().all(|n| finite(&n.bounds))
            && s.issues.iter().all(|i| {
                i.geometry.as_ref().is_none_or(|g| {
                    g.bounds.values().all(finite) && g.overlap.as_ref().is_none_or(finite)
                })
            })
    });
    if !geometry_ok {
        out.slides.clear();
        out.issues.clear();
        out.score = 0;
        invalidate(
            &mut out,
            "The computed layout contains invalid geometry. Adjust the source to continue.".into(),
        );
    }
    out
}

fn moves(before: &Report, after: &Report) -> Vec<NodeMove> {
    let mut out = Vec::new();
    for (i, (a, b)) in before.slides.iter().zip(&after.slides).enumerate() {
        for old in &a.nodes {
            let Some(new) = b.nodes.iter().find(|n| n.id == old.id) else {
                continue;
            };
            if old.rect != new.rect {
                out.push(NodeMove {
                    slide_index: i + 1,
                    target: old.id.clone(),
                    before: old.rect,
                    after: new.rect,
                    dx: new.rect.x - old.rect.x,
                    dy: new.rect.y - old.rect.y,
                });
            }
        }
    }
    out
}

/// Verifies one engine-offered repair against `source`. `Err` means the
/// source cannot be evaluated; a refused repair is `Ok` with reasons.
pub fn preview_repair(
    source: &str,
    report: Option<Arc<Report>>,
    req: &RepairRequest,
) -> Result<PreviewResult, String> {
    let before = report.unwrap_or_else(|| Arc::new(evaluate(source)));
    let mut out = PreviewResult {
        applicable: false,
        reasons: Vec::new(),
        before_source: source.to_owned(),
        after_source: source.to_owned(),
        before_score: f64::from(before.visual_score),
        after_score: f64::from(before.visual_score),
        moves: Vec::new(),
        before_report: before.clone(),
        after_report: before.clone(),
    };
    if before.slides.is_empty() {
        return Err(format!("cannot evaluate source: {}", summary(&before)));
    }
    let found = before
        .errors
        .iter()
        .chain(&before.warnings)
        .map(|i| (i, offered(&before, i)))
        .find(|(i, repairs)| issue_id(i, repairs) == req.issue_id);
    let Some((issue, repairs)) = found else {
        out.reasons = vec!["The targeted issue is stale or no longer exists.".into()];
        return Ok(out);
    };
    if req.slide_index < 1 || issue.slide_index != req.slide_index {
        out.reasons = vec!["The issue does not belong to the requested slide.".into()];
        return Ok(out);
    }
    let Some(candidate) = repairs
        .iter()
        .find(|r| r.target == req.target && r.properties == req.properties)
    else {
        out.reasons = vec![
            "The requested properties are not a current offered repair for this issue.".into(),
        ];
        return Ok(out);
    };
    match repair::review(source, &before, issue.slide_index, &issue.nodes, candidate) {
        Ok(proposal) => {
            out.after_score = f64::from(proposal.report.visual_score);
            out.moves = moves(&before, &proposal.report);
            out.after_source = proposal.source;
            out.after_report = Arc::new(proposal.report);
            out.reasons = proposal.reasons;
            out.applicable = out.reasons.is_empty();
            if out.applicable {
                out.reasons.push("The targeted issue is resolved without adding or worsening structural findings.".into());
            }
        }
        Err(reason) => out.reasons = vec![reason],
    }
    Ok(out)
}

pub struct Proposal {
    pub id: String,
    pub revision: String,
    pub request: RepairRequest,
    pub after_source: String,
}

pub struct Change {
    pub before: String,
    pub after: String,
}

/// One preview session for a single source file.
pub struct Session {
    pub path: PathBuf,
    pub state: State,
    pub report: Option<Arc<Report>>,
    pub proposal: Option<Proposal>,
    pub history: Vec<Change>,
    pub subscribers: Vec<(u64, SyncSender<String>)>,
}

impl Session {
    pub fn open(path: &Path) -> Result<Self, String> {
        let absolute = fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut session = Session {
            path: absolute,
            state: State::default(),
            report: None,
            proposal: None,
            history: Vec::new(),
            subscribers: Vec::new(),
        };
        let source = session.read()?;
        (session.state, session.report) = build_state(&source, &session.path);
        Ok(session)
    }

    pub fn read(&self) -> Result<Vec<u8>, String> {
        let shown = self.path.display();
        let info = fs::symlink_metadata(&self.path).map_err(|e| format!("{shown}: {e}"))?;
        if !info.file_type().is_file() {
            return Err("source must remain a regular file".into());
        }
        if info.len() > MAX_SOURCE_SIZE as u64 {
            return Err("source exceeds 2 MiB limit".into());
        }
        let mut bytes = Vec::new();
        fs::File::open(&self.path)
            .and_then(|f| f.take(MAX_SOURCE_SIZE as u64 + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("{shown}: {e}"))?;
        if bytes.len() > MAX_SOURCE_SIZE {
            return Err("source exceeds 2 MiB limit".into());
        }
        Ok(bytes)
    }

    pub fn notify(&mut self) {
        let revision = self.state.revision.clone();
        // A full buffer means a notification is already pending; a
        // disconnected receiver is dropped.
        self.subscribers.retain(|(_, tx)| {
            !matches!(
                tx.try_send(revision.clone()),
                Err(std::sync::mpsc::TrySendError::Disconnected(_))
            )
        });
    }

    /// Picks up external edits. Any change invalidates pending repairs and
    /// session Undo history, which only describe the previous file.
    pub fn refresh(&mut self) -> Result<(), String> {
        let source = match self.read() {
            Ok(source) => source,
            Err(err) => {
                if self.state.file_error != err {
                    self.state.file_error = err.clone();
                    self.state.valid = false;
                    self.state.render_ready = false;
                    self.state.summary =
                        "The source file is unavailable. Restore it to resume the preview.".into();
                    self.state.undo_available = false;
                    self.proposal = None;
                    self.history.clear();
                    self.notify();
                }
                return Err(err);
            }
        };
        if revision(&source) != self.state.revision || !self.state.file_error.is_empty() {
            (self.state, self.report) = build_state(&source, &self.path);
            self.history.clear();
            self.proposal = None;
            self.notify();
        }
        Ok(())
    }

    /// Atomically replaces the source, preserving permissions. External edits
    /// are checked before and after staging; failure leaves no history entry.
    pub fn write(&mut self, source: &str, remember: bool) -> Result<(), String> {
        let before = self.state.source.clone();
        let unchanged = |s: &Session| -> Result<(), String> {
            if revision(&s.read()?) != s.state.revision {
                return Err("file changed outside preview".into());
            }
            Ok(())
        };
        unchanged(self)?;
        let meta = fs::metadata(&self.path).map_err(|e| e.to_string())?;
        let dir = self.path.parent().ok_or("source has no parent directory")?;
        let (temp, mut file) = (0..16)
            .find_map(|_| {
                let name = dir.join(format!(".sceno-preview-{}.kdl", super::random_text(10)));
                match fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&name)
                {
                    Ok(file) => Some(Ok((name, file))),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(e) => Some(Err(e.to_string())),
                }
            })
            .unwrap_or_else(|| Err("could not create a temporary file".into()))?;
        let staged = (|| -> std::io::Result<()> {
            file.set_permissions(meta.permissions())?;
            file.write_all(source.as_bytes())?;
            file.sync_all()
        })()
        .map_err(|e| e.to_string());
        drop(file);
        let result = staged
            .and_then(|()| unchanged(self))
            .and_then(|()| fs::rename(&temp, &self.path).map_err(|e| e.to_string()));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result?;
        if remember {
            self.history.push(Change {
                before,
                after: source.to_owned(),
            });
            if self.history.len() > MAX_HISTORY {
                self.history.remove(0);
            }
        }
        (self.state, self.report) = build_state(source.as_bytes(), &self.path);
        self.state.undo_available = !self.history.is_empty();
        self.proposal = None;
        self.notify();
        Ok(())
    }
}
