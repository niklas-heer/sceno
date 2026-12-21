//! Native standalone documents carry the same four faces that layout measures.
use base64::{Engine, engine::general_purpose::STANDARD};
use sceno_rs::layout::{Weight, font_bytes};

pub fn font_parts() -> [String; 5] {
    [
        format!(
            "/*{}*/@font-face{{font-family:Inter;font-weight:400;src:url(data:font/ttf;base64,",
            include_str!("../../internal/fonts/data/LICENSE.txt")
        ),
        ")}@font-face{font-family:Inter;font-weight:500;src:url(data:font/ttf;base64,".into(),
        ")}@font-face{font-family:Inter;font-weight:600;src:url(data:font/ttf;base64,".into(),
        ")}@font-face{font-family:Inter;font-weight:700;src:url(data:font/ttf;base64,".into(),
        ")}".into(),
    ]
}

pub fn fonts() -> String {
    let parts = font_parts();
    let mut css = String::new();
    for (weight, part) in [
        Weight::Regular,
        Weight::Medium,
        Weight::SemiBold,
        Weight::Bold,
    ]
    .into_iter()
    .zip(&parts)
    {
        css.push_str(part);
        STANDARD.encode_string(font_bytes(weight), &mut css);
    }
    css.push_str(&parts[4]);
    css
}

pub fn standalone(svg: &str, css: &str) -> String {
    svg.replacen('>', &format!("><style>{css}</style>"), 1)
}

fn page_theme(d: &sceno_rs::model::Diagram, sketch: bool) -> sceno_rs::render::PageTheme {
    if sketch {
        sceno_rs::render::sketch_page_theme(d)
    } else {
        sceno_rs::render::page_theme(d)
    }
}

fn page_style(d: &sceno_rs::model::Diagram, sketch: bool) -> String {
    let t = page_theme(d, sketch);
    format!("body{{background:{};color:{}}}", t.background, t.foreground)
}

/// Deck pages also expose the resolved palette as CSS variables for page
/// controls. Values are validated color literals, so they are safe in CSS.
fn deck_style(d: &sceno_rs::model::Diagram, sketch: bool) -> String {
    let t = page_theme(d, sketch);
    format!(
        ":root{{--background:{bg};--foreground:{fg};--card:{};--border:{};--muted:{};--accent:{}}}body{{background:{bg};color:{fg}}}",
        t.card,
        t.border,
        t.muted,
        t.accent,
        bg = t.background,
        fg = t.foreground,
    )
}

fn escape_title(title: &str) -> String {
    title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn page_title(d: &sceno_rs::model::Diagram) -> String {
    if d.title.trim().is_empty() {
        return "Sceno".into();
    }
    escape_title(&d.title)
}

/// A deck page is named after the diagram, as Sceno v0.5.4 did, not after
/// its first slide.
fn deck_title(first: &sceno_rs::model::Diagram) -> String {
    match first.props.get("deckTitle") {
        Some(title) if !title.trim().is_empty() => escape_title(title),
        _ => page_title(first),
    }
}

/// Standalone diagrams need no scripts or navigation.
pub fn html(svg: &str, css: &str, d: &sceno_rs::model::Diagram) -> String {
    let title = page_title(d);
    let theme = page_style(d, svg.contains("data-style=\"sketch\""));
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{title}</title><style>{css}{theme}body{{margin:0}}section{{display:grid;place-items:center;min-height:100vh}}svg{{display:block;max-width:100%;height:auto}}</style></head><body><main><section>{svg}</section></main></body></html>"#
    )
}

pub fn deck(slides: &[String], css: &str, first: &sceno_rs::model::Diagram) -> String {
    let theme = deck_style(first, slides[0].contains("data-style=\"sketch\""));
    let mut page = include_str!("../web/deck.html")
        .replace("/*THEME*/", &theme)
        .replacen("/*FONTS*/", css, 1)
        .replacen(
            "<title>Sceno slides</title>",
            &format!("<title>{}</title>", deck_title(first)),
            1,
        );
    for (i, svg) in slides.iter().enumerate() {
        let local = svg
            .replace("id=\"shadow\"", &format!("id=\"shadow-{i}\""))
            .replace(
                "filter=\"url(#shadow)\"",
                &format!("filter=\"url(#shadow-{i})\""),
            );
        page.push_str("<section><div class=\"slide-inner\">");
        page.push_str(&local);
        page.push_str("</div></section>");
    }
    page.push_str("</main></body></html>");
    page
}
