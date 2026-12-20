//! Normalizes CSS Color 4 values that usvg 0.45 cannot read.
//!
//! The parser accepts `rgb()`/`hsl()` in space-separated form with a `/ alpha`,
//! hue units such as `turn`, `rad` and `grad`, and `rebeccapurple`. usvg's
//! color parser predates those forms and paints such values black. Before a
//! native export, every functional color and `rebeccapurple` in a color
//! presentation attribute becomes `#rrggbb` or `#rrggbbaa`, which usvg reads
//! with alpha intact. Only those attribute values change: text, other
//! attributes and the document's bytes elsewhere stay as they were.

use std::borrow::Cow;

use resvg::usvg::roxmltree;

/// SVG presentation attributes whose value is a `<color>` (or paint).
const COLOR_ATTRIBUTES: &[&str] = &[
    "fill",
    "stroke",
    "stop-color",
    "flood-color",
    "lighting-color",
    "color",
];

/// Returns `svg` with unsupported color syntax in color attributes rewritten
/// to hex. A document roxmltree cannot parse is returned unchanged so usvg
/// reports the error itself.
pub(super) fn normalize(svg: &str) -> Cow<'_, str> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let Ok(doc) = roxmltree::Document::parse_with_options(svg, options) else {
        return Cow::Borrowed(svg);
    };
    let mut edits = Vec::new();
    for node in doc.descendants().filter(|n| n.is_element()) {
        for attr in node.attributes() {
            if attr.namespace().is_some() || !COLOR_ATTRIBUTES.contains(&attr.name()) {
                continue;
            }
            let range = attr.range_value();
            // Skip values written with entities; the raw bytes then differ from
            // the decoded value and a byte-range edit would be wrong.
            if svg.get(range.clone()) != Some(attr.value()) {
                continue;
            }
            if let Some(hex) = css_color(attr.value()).map(to_hex) {
                edits.push((range, hex));
            }
        }
    }
    if edits.is_empty() {
        return Cow::Borrowed(svg);
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = String::with_capacity(svg.len());
    let mut at = 0;
    for (range, hex) in edits {
        out.push_str(&svg[at..range.start]);
        out.push_str(&hex);
        at = range.end;
    }
    out.push_str(&svg[at..]);
    Cow::Owned(out)
}

fn to_hex([r, g, b, a]: [u8; 4]) -> String {
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

/// Parses `rebeccapurple` or an `rgb()`, `rgba()`, `hsl()` or `hsla()` color in
/// legacy comma or modern space syntax. Other values return `None` and are
/// left to usvg.
fn css_color(value: &str) -> Option<[u8; 4]> {
    let v = value.trim().to_ascii_lowercase();
    if v == "rebeccapurple" {
        return Some([0x66, 0x33, 0x99, 255]);
    }
    let open = v.find('(')?;
    let name = v[..open].trim_end();
    let inner = v[open + 1..].strip_suffix(')')?;
    let (channels, alpha) = split_components(inner)?;
    let alpha = match alpha {
        Some(a) => unit_fraction(a)?,
        None => 1.0,
    };
    let rgb = match name {
        "rgb" | "rgba" => {
            let mut out = [0.0; 3];
            for (slot, c) in out.iter_mut().zip(&channels) {
                *slot = match c.strip_suffix('%') {
                    Some(p) => number(p)? / 100.0,
                    None => number(c)? / 255.0,
                };
            }
            out
        }
        "hsl" | "hsla" => {
            let hue = hue_degrees(channels[0])?;
            let s = percent(channels[1])?;
            let l = percent(channels[2])?;
            hsl_to_rgb(hue, s, l)
        }
        _ => return None,
    };
    let byte = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some([byte(rgb[0]), byte(rgb[1]), byte(rgb[2]), byte(alpha)])
}

/// Splits function arguments into three channels and an optional alpha.
/// Accepts `a, b, c[, d]` and `a b c[ / d]`.
fn split_components(inner: &str) -> Option<([&str; 3], Option<&str>)> {
    let (body, slash_alpha) = match inner.split_once('/') {
        Some((body, alpha)) => (body, Some(alpha.trim())),
        None => (inner, None),
    };
    let parts: Vec<&str> = if body.contains(',') {
        body.split(',').map(str::trim).collect()
    } else {
        body.split_ascii_whitespace().collect()
    };
    let (channels, alpha) = match (parts.as_slice(), slash_alpha) {
        ([a, b, c], alpha) => ([*a, *b, *c], alpha),
        ([a, b, c, d], None) if body.contains(',') => ([*a, *b, *c], Some(*d)),
        _ => return None,
    };
    if channels.iter().chain(alpha.iter()).any(|c| c.is_empty()) {
        return None;
    }
    Some((channels, alpha))
}

fn number(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

/// A number or percentage scaled to 0..=1, as used for alpha.
fn unit_fraction(text: &str) -> Option<f64> {
    match text.strip_suffix('%') {
        Some(p) => Some(number(p)? / 100.0),
        None => number(text),
    }
}

/// Saturation or lightness; CSS Color 4 allows a bare number meaning percent.
fn percent(text: &str) -> Option<f64> {
    Some(number(text.strip_suffix('%').unwrap_or(text))? / 100.0)
}

fn hue_degrees(text: &str) -> Option<f64> {
    // Check `grad` before `rad`, which it ends with.
    let (n, scale) = if let Some(n) = text.strip_suffix("deg") {
        (n, 1.0)
    } else if let Some(n) = text.strip_suffix("grad") {
        (n, 0.9)
    } else if let Some(n) = text.strip_suffix("rad") {
        (n, 180.0 / std::f64::consts::PI)
    } else if let Some(n) = text.strip_suffix("turn") {
        (n, 360.0)
    } else {
        (text, 1.0)
    };
    Some((number(n)? * scale).rem_euclid(360.0))
}

/// CSS Color 4 `hsl()` to sRGB, each channel in 0..=1.
fn hsl_to_rgb(hue: f64, s: f64, l: f64) -> [f64; 3] {
    let (s, l) = (s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
    let f = |n: f64| {
        let k = (n + hue / 30.0).rem_euclid(12.0);
        let a = s * l.min(1.0 - l);
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [f(0.0), f(8.0), f(4.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_css_color_4_forms() {
        for (input, want) in [
            ("rgb(0 200 0 / 50%)", "#00c80080"),
            ("rgba(0 200 0 / 50%)", "#00c80080"),
            ("rgb(0, 200, 0)", "#00c800"),
            ("rgba(0,200,0,.5)", "#00c80080"),
            ("rgb(100% 0% 0% / 0.25)", "#ff000040"),
            ("hsl(120deg 80% 40%)", "#14b814"),
            ("hsl(120 80% 40%)", "#14b814"),
            ("hsla(.33turn, 80%, 40%, .5)", "#18b81480"),
            ("hsl(2.0944rad 80% 40%)", "#14b814"),
            ("hsl(133.3333grad 80% 40%)", "#14b814"),
            ("hsl(-240 80% 40%)", "#14b814"),
            (" RebeccaPurple ", "#663399"),
        ] {
            assert_eq!(
                css_color(input).map(to_hex).as_deref(),
                Some(want),
                "{input}"
            );
        }
    }

    #[test]
    fn leaves_other_values_alone() {
        for input in [
            "#fff",
            "red",
            "none",
            "url(#g)",
            "currentColor",
            "rgb(1 2)",
            "rgb(1,2 3)",
        ] {
            assert_eq!(css_color(input), None, "{input}");
        }
    }

    #[test]
    fn rewrites_only_color_attribute_values() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg"><rect fill="rgb(0 200 0 / 50%)" stroke="hsl(120deg 80% 40%)" data-c="rgb(0 200 0)"/><text fill="rebeccapurple">rgb(0 200 0) rebeccapurple</text><stop stop-color='hsla(.33turn, 80%, 40%, .5)'/></svg>"##;
        assert_eq!(
            normalize(svg),
            r##"<svg xmlns="http://www.w3.org/2000/svg"><rect fill="#00c80080" stroke="#14b814" data-c="rgb(0 200 0)"/><text fill="#663399">rgb(0 200 0) rebeccapurple</text><stop stop-color='#18b81480'/></svg>"##
        );
    }

    #[test]
    fn borrows_when_nothing_changes() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg"><rect fill="#ff0000"/></svg>"##;
        assert!(matches!(normalize(svg), Cow::Borrowed(_)));
        assert!(matches!(normalize("<svg"), Cow::Borrowed(_)));
    }
}
