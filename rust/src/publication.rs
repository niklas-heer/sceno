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

const WALKTHROUGH: &str = include_str!("../web/walkthrough.html");
const FONTS_MARKER: &str = "/*FONTS*/";
const STEPS_MARKER: &str = "<!--STEPS-->";

/// Escapes text for a double- or single-quoted HTML attribute.
fn attribute(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Replaces the first occurrence of each marker in `template` in one pass.
/// Inserted values are never scanned again, so a marker inside a value stays
/// literal text.
fn substitute(template: &str, values: &[(&str, &str)]) -> Result<String, String> {
    let mut found = Vec::with_capacity(values.len());
    for &(marker, value) in values {
        let at = template
            .find(marker)
            .ok_or_else(|| format!("walkthrough template lacks {marker}"))?;
        found.push((at, marker.len(), value));
    }
    found.sort_by_key(|&(at, ..)| at);
    if found.windows(2).any(|w| w[0].0 + w[0].1 > w[1].0) {
        return Err("walkthrough template markers overlap".into());
    }
    let extra: usize = values.iter().map(|(_, v)| v.len()).sum();
    let mut page = String::with_capacity(template.len() + extra);
    let mut rest = 0;
    for (at, len, value) in found {
        page.push_str(&template[rest..at]);
        page.push_str(value);
        rest = at + len;
    }
    page.push_str(&template[rest..]);
    Ok(page)
}

/// One `<template>` per slide, in order, each holding that slide's canonical SVG.
pub fn walkthrough_steps(slides: &[String], diagrams: &[sceno_rs::model::Diagram]) -> String {
    let mut steps = String::new();
    for (svg, d) in slides.iter().zip(diagrams) {
        let caption = d.props.get("caption").map_or("", String::as_str);
        let meter = match (
            d.props.get("meter"),
            d.props.get("start"),
            d.props.get("end"),
        ) {
            (Some(label), Some(start), Some(end)) => {
                let duration = d.props.get("durationMs").map_or(String::new(), |ms| {
                    format!(" data-duration-ms=\"{}\"", attribute(ms))
                });
                format!(
                    " data-meter=\"{}\" data-start=\"{}\" data-end=\"{}\"{duration}",
                    attribute(label),
                    attribute(start),
                    attribute(end)
                )
            }
            _ => String::new(),
        };
        let theme = if d.theme == "dark" {
            " data-theme=\"dark\""
        } else {
            ""
        };
        let deck = if steps.is_empty() {
            d.props.get("deckTitle").map_or(String::new(), |title| {
                format!(" data-deck=\"{}\"", attribute(title))
            })
        } else {
            String::new()
        };
        steps.push_str(&format!(
            "<template data-title=\"{}\" data-caption=\"{}\"{meter}{theme}{deck}>{svg}</template>",
            attribute(&d.title),
            attribute(caption)
        ));
    }
    steps
}

// The Studio WOFF2 faces are subsets. Preserve the full Inter coverage on
// native exports when any drawing or caption uses glyphs outside that subset.
fn player_fonts(slides: &[String], diagrams: &[sceno_rs::model::Diagram]) -> String {
    fn covered(text: &str) -> bool {
        text.chars().all(|c| {
            c.is_ascii()
                || matches!(
                    c,
                    '\u{a0}' | '·' | '–' | '‘' | '’' | '“' | '”' | '…' | '€' | '←'..='↓'
                )
        })
    }
    if !slides.iter().all(|s| covered(s))
        || diagrams.iter().any(|d| {
            ["caption", "meter", "deckTitle"]
                .iter()
                .any(|key| d.props.get(*key).is_some_and(|s| !covered(s)))
        })
    {
        return fonts();
    }
    let mut css = format!(
        "/*{}*/",
        include_str!("../../internal/fonts/data/LICENSE.txt")
    );
    let faces: [(u16, &[u8]); 4] = [
        (
            400,
            include_bytes!("../../website/public/fonts/Inter-Regular.woff2"),
        ),
        (
            500,
            include_bytes!("../../website/public/fonts/Inter-Medium.woff2"),
        ),
        (600, include_bytes!("../web/Inter-SemiBold.woff2")),
        (
            700,
            include_bytes!("../../website/public/fonts/Inter-Bold.woff2"),
        ),
    ];
    for (weight, data) in faces {
        css.push_str(&format!(
            "@font-face{{font-family:Inter;font-weight:{weight};src:url(data:font/woff2;base64,"
        ));
        STANDARD.encode_string(data, &mut css);
        css.push_str(")}");
    }
    css
}

/// A self-contained page that steps through slides one at a time.
pub fn walkthrough(
    slides: &[String],
    diagrams: &[sceno_rs::model::Diagram],
) -> Result<String, String> {
    walkthrough_from(
        WALKTHROUGH,
        slides,
        &player_fonts(slides, diagrams),
        diagrams,
    )
}

fn walkthrough_from(
    template: &str,
    slides: &[String],
    css: &str,
    diagrams: &[sceno_rs::model::Diagram],
) -> Result<String, String> {
    if slides.is_empty() || slides.len() != diagrams.len() {
        return Err("walkthrough needs one SVG per slide".into());
    }
    let steps = walkthrough_steps(slides, diagrams);
    substitute(template, &[(FONTS_MARKER, css), (STEPS_MARKER, &steps)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use sceno_rs::model::Diagram;

    fn diagram(title: &str, caption: Option<&str>) -> Diagram {
        let mut d = Diagram {
            title: title.into(),
            ..Diagram::default()
        };
        if let Some(c) = caption {
            d.props.insert("caption".into(), c.into());
        }
        d
    }

    #[test]
    fn substitution_is_single_pass_and_keeps_other_text() {
        let template = "a /*FONTS*/ b <!--STEPS--> c /*FONTS*/ <!--STEPS-->";
        let css = "x<!--STEPS-->/*FONTS*/";
        let page = walkthrough_from(
            template,
            &["<svg>/*FONTS*/</svg>".into()],
            css,
            &[diagram("T", None)],
        )
        .unwrap();
        assert_eq!(
            page,
            "a x<!--STEPS-->/*FONTS*/ b <template data-title=\"T\" data-caption=\"\"><svg>/*FONTS*/</svg></template> c /*FONTS*/ <!--STEPS-->"
        );
    }

    #[test]
    fn attributes_escape_hostile_titles_and_captions() {
        let steps = walkthrough_steps(
            &["<svg/>".into(), "<svg/>".into()],
            &[
                diagram("\"><script>alert(1)</script>", Some("a & 'b' <c>")),
                diagram("Two", None),
            ],
        );
        assert_eq!(
            steps,
            "<template data-title=\"&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;\" data-caption=\"a &amp; &#39;b&#39; &lt;c&gt;\"><svg/></template><template data-title=\"Two\" data-caption=\"\"><svg/></template>"
        );
    }

    #[test]
    fn meters_add_escaped_attributes_only_when_present() {
        let mut d = diagram("Worker offline", Some("c"));
        d.props.insert("meter".into(), "Queued \"jobs\" <&>".into());
        d.props.insert("start".into(), "0".into());
        d.props.insert("end".into(), "1200".into());
        let steps = walkthrough_steps(
            &["<svg/>".into(), "<svg/>".into()],
            &[d, diagram("Plain", None)],
        );
        assert_eq!(
            steps,
            "<template data-title=\"Worker offline\" data-caption=\"c\" data-meter=\"Queued &quot;jobs&quot; &lt;&amp;&gt;\" data-start=\"0\" data-end=\"1200\"><svg/></template><template data-title=\"Plain\" data-caption=\"\"><svg/></template>"
        );
    }

    #[test]
    fn meter_duration_follows_data_end_only_when_present() {
        let mut d = diagram("Timed", None);
        d.props.insert("meter".into(), "Jobs".into());
        d.props.insert("start".into(), "0".into());
        d.props.insert("end".into(), "1200".into());
        d.props.insert("durationMs".into(), "1500".into());
        let mut stray = diagram("No meter", None);
        stray.props.insert("durationMs".into(), "1500".into());
        let steps = walkthrough_steps(&["<svg/>".into(), "<svg/>".into()], &[d, stray]);
        assert_eq!(
            steps,
            "<template data-title=\"Timed\" data-caption=\"\" data-meter=\"Jobs\" data-start=\"0\" data-end=\"1200\" data-duration-ms=\"1500\"><svg/></template><template data-title=\"No meter\" data-caption=\"\"><svg/></template>"
        );
    }

    #[test]
    fn missing_markers_and_empty_decks_are_errors() {
        let one = ["<svg/>".to_string()];
        let d = [diagram("T", None)];
        assert!(walkthrough_from("<!--STEPS-->", &one, "", &d).is_err());
        assert!(walkthrough_from("/*FONTS*/", &one, "", &d).is_err());
        assert!(walkthrough_from("/*FONTS*/<!--STEPS-->", &[], "", &[]).is_err());
        assert!(
            walkthrough(&one, &d).is_ok(),
            "bundled template has both markers"
        );
    }
}
