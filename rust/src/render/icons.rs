//! Icon catalog (24x24 stroke icons) as inline SVG fragments. Ported from Go
//! `internal/icons`. Fragments are fixed literals: user input only selects one.

const VIEW: f64 = 24.0;

/// Returns the icon as a transformed `<g>` or an empty string when unknown.
/// `color` must already be a validated, escaped color.
pub fn group(name: &str, x: f64, y: f64, size: f64, color: &str) -> String {
    let Some(fragment) = path(name) else {
        return String::new();
    };
    format!(
        r#"<g transform="translate({},{}) scale({})" fill="none" color="{color}">{}</g>"#,
        trim(x),
        trim(y),
        trim(size / VIEW),
        fragment.replace("currentColor", color)
    )
}

/// Formats like Go `fmtFloat`: one decimal, trailing zeros trimmed.
fn trim(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let s = format!("{v:.1}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

fn path(name: &str) -> Option<&'static str> {
    ICONS.iter().find(|(id, _)| *id == name).map(|(_, p)| *p)
}

const ICONS: &[(&str, &str)] = &[
    (
        "cloud",
        r#"<path d="M17.5 19H9a7 7 0 1 1-.5-14 9 9 0 0 1 9 9 2.5 2.5 0 0 1 0 5Z" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "database",
        r#"<ellipse cx="12" cy="5.5" rx="7" ry="3" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M5 5.5v13c0 1.66 3.13 3 7 3s7-1.34 7-3v-13" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M5 12c0 1.66 3.13 3 7 3s7-1.34 7-3" fill="none" stroke="currentColor" stroke-width="1.75"/>"#,
    ),
    (
        "server",
        r#"<rect x="4" y="4" width="16" height="6" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.75"/><rect x="4" y="14" width="16" height="6" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.75"/><circle cx="8" cy="7" r=".75" fill="currentColor"/><circle cx="8" cy="17" r=".75" fill="currentColor"/>"#,
    ),
    (
        "user",
        r#"<circle cx="12" cy="8" r="3.5" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M5 20c0-3.87 3.13-7 7-7s7 3.13 7 7" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>"#,
    ),
    (
        "users",
        r#"<path d="M9 12a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7Z" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M16 13a3 3 0 1 0 0-6" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M3 20c0-2.76 2.69-5 6-5M13 20c0-2.2 2.24-4 5-4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>"#,
    ),
    (
        "lock",
        r#"<rect x="6" y="11" width="12" height="9" rx="2" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M8 11V8a4 4 0 0 1 8 0v3" fill="none" stroke="currentColor" stroke-width="1.75"/>"#,
    ),
    (
        "shield",
        r#"<path d="M12 3 5 6v6c0 4.42 3 7.56 7 8 4-0.44 7-3.58 7-8V6l-7-3Z" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/>"#,
    ),
    (
        "workflow",
        r#"<circle cx="6" cy="12" r="2.5" fill="none" stroke="currentColor" stroke-width="1.75"/><circle cx="18" cy="6" r="2.5" fill="none" stroke="currentColor" stroke-width="1.75"/><circle cx="18" cy="18" r="2.5" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M8.5 11 15 7M8.5 13 15 17" fill="none" stroke="currentColor" stroke-width="1.75"/>"#,
    ),
    (
        "queue",
        r#"<path d="M5 7h14M5 12h14M5 17h10" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>"#,
    ),
    (
        "api",
        r#"<path d="M8 8 4 12l4 4M16 8l4 4-4 4M14 5l-4 14" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "storage",
        r#"<path d="M4 7V5a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v2M4 7v10a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M10 11h4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>"#,
    ),
    (
        "k8s",
        r#"<path d="M12 3 4 7v10l8 4 8-4V7l-8-4Z" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/><circle cx="12" cy="12" r="2" fill="currentColor"/>"#,
    ),
    (
        "policy",
        r#"<path d="M12 3 5 6v5c0 3.5 3 6 7 7 4-1 7-3.5 7-7V6l-7-3Z" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M9 12l2 2 4-4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "info",
        r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M12 11v5M12 8h.01" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>"#,
    ),
    (
        "globe",
        r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" fill="none" stroke="currentColor" stroke-width="1.75"/>"#,
    ),
    (
        "git",
        r#"<circle cx="6" cy="6" r="2" fill="none" stroke="currentColor" stroke-width="1.75"/><circle cx="6" cy="18" r="2" fill="none" stroke="currentColor" stroke-width="1.75"/><circle cx="18" cy="12" r="2" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M6 8v8M8 18h8" fill="none" stroke="currentColor" stroke-width="1.75"/>"#,
    ),
    (
        "docker",
        r#"<path d="M4 14h2v2H4zM7 14h2v2H7zM10 14h2v2h-2zM7 11h2v2H7zM10 11h2v2h-2zM13 11h2v2h-2zM10 8h2v2h-2zM13 8h2v2h-2zM16 8h2v2h-2z" fill="currentColor"/><path d="M2 15h15a4 4 0 0 1 4 4v1H6a4 4 0 0 1-4-4v-1z" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/>"#,
    ),
    (
        "settings",
        r#"<circle cx="12" cy="12" r="3" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>"#,
    ),
    (
        "chart",
        r#"<path d="M4 19V5M4 19h16M8 17V9M12 17V7M16 17v-4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "terminal",
        r#"<path d="M4 6h16v12H4z" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M7 10l3 2-3 2M11 14h5" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "code",
        r#"<path d="M9 8 5 12l4 4M15 8l4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "folder",
        r#"<path d="M4 8h5l2 2h9v8H4z" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/>"#,
    ),
    (
        "network",
        r#"<rect x="3" y="3" width="7" height="7" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.75"/><rect x="14" y="3" width="7" height="7" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.75"/><rect x="8.5" y="14" width="7" height="7" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M10 6.5h4M6.5 10v7M17.5 10v4M12 14h3.5" fill="none" stroke="currentColor" stroke-width="1.75"/>"#,
    ),
    (
        "mail",
        r#"<rect x="4" y="6" width="16" height="12" rx="2" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="m4 8 8 6 8-6" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/>"#,
    ),
    (
        "key",
        r#"<circle cx="8" cy="15" r="4" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M12 15h8M16 15v3M20 15v2" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>"#,
    ),
    (
        "bell",
        r#"<path d="M12 3a5 5 0 0 1 5 5v3l2 3H5l2-3V8a5 5 0 0 1 5-5Z" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/><path d="M10 20a2 2 0 0 0 4 0" fill="none" stroke="currentColor" stroke-width="1.75"/>"#,
    ),
    (
        "check",
        r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M8 12l2.5 2.5L16 9" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "zap",
        r#"<path d="M13 2 5 14h6l-1 8 8-12h-6l1-8Z" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/>"#,
    ),
    (
        "link",
        r#"<path d="M10 14a4 4 0 0 1 0-6l2-2a4 4 0 1 1 6 6l-1 1M14 10a4 4 0 0 1 0 6l-2 2a4 4 0 1 1-6-6l1-1" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>"#,
    ),
    (
        "cpu",
        r#"<rect x="5" y="5" width="14" height="14" rx="2" fill="none" stroke="currentColor" stroke-width="1.75"/><rect x="9" y="9" width="6" height="6" fill="none" stroke="currentColor" stroke-width="1.75"/><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>"#,
    ),
    (
        "layers",
        r#"<path d="M12 3 3 8l9 5 9-5-9-5Z" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/><path d="M3 12l9 5 9-5M3 16l9 5 9-5" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/>"#,
    ),
    (
        "box",
        r#"<path d="M12 3 4 7v10l8 4 8-4V7l-8-4Z" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/><path d="M12 12 20 7M12 12v9M12 12 4 7" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/>"#,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_icon_renders_with_color() {
        let g = group("database", 10.0, 20.0, 20.0, "#123456");
        assert!(g.starts_with(r#"<g transform="translate(10,20) scale(0.8)""#));
        assert!(g.contains("#123456") && !g.contains("currentColor"));
    }

    #[test]
    fn unknown_icon_is_empty() {
        assert!(group("<script>", 0.0, 0.0, 20.0, "#000").is_empty());
        assert!(path("nope").is_none());
        assert_eq!(ICONS.len(), 32);
    }
}
