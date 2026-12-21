//! Closed color grammar for values copied into SVG attributes. Mirrors Go
//! `theme.ValidColor`: hex, rgb()/rgba()/hsl()/hsla(), CSS names, none,
//! transparent and currentColor. Anything else falls back to the theme.

/// Returns the trimmed color when it is a plain color literal.
pub fn valid_color(value: &str) -> Option<&str> {
    crate::parser::colors::valid_color(value).then(|| value.trim())
}

/// Relative luminance where black and white text have equal contrast.
pub(super) const CONTRAST_PIVOT: f64 = 0.179;

/// WCAG relative luminance of an opaque `#rgb`, `#rrggbb`, `rgb()` or a few
/// common names. Anything else, including translucent colors, is `None`.
pub(super) fn luminance(color: &str) -> Option<f64> {
    let c = color.trim().to_ascii_lowercase();
    let rgb: [f64; 3] = if let Some(hex) = c.strip_prefix('#') {
        let digit = |i: usize, w: usize| {
            u8::from_str_radix(hex.get(i..i + w)?, 16)
                .ok()
                .map(|v| if w == 1 { v * 17 } else { v } as f64)
        };
        match hex.len() {
            3 => [digit(0, 1)?, digit(1, 1)?, digit(2, 1)?],
            6 => [digit(0, 2)?, digit(2, 2)?, digit(4, 2)?],
            _ => return None,
        }
    } else if let Some(args) = c.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<f64> = args
            .split(|ch: char| ch == ',' || ch.is_whitespace())
            .filter(|p| !p.is_empty())
            .map(|p| p.parse::<f64>().ok().filter(|v| (0.0..=255.0).contains(v)))
            .collect::<Option<_>>()?;
        <[f64; 3]>::try_from(parts).ok()?
    } else {
        match c.as_str() {
            "black" => [0.0; 3],
            "white" => [255.0; 3],
            _ => return None,
        }
    };
    let lin = |v: f64| {
        let v = v / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    Some(0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2]))
}

/// Choose black or white only when the theme ink is hard to read.
pub(super) fn readable(bg: Option<f64>, ink: &str) -> &str {
    if let Some(bg) = bg
        && let Some(fg) = luminance(ink)
        && (bg.max(fg) + 0.05) / (bg.min(fg) + 0.05) < 4.5
    {
        return if bg > CONTRAST_PIVOT {
            "#000000"
        } else {
            "#ffffff"
        };
    }
    ink
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_plain_colors() {
        for c in [
            "#fff",
            "#A1B2C3",
            "#11223344",
            "rebeccapurple",
            " none ",
            "rgb(1, 2, 3)",
            "rgba(1 2 3 / 50%)",
            "hsl(120deg 50% 40%)",
            "currentColor",
        ] {
            assert!(valid_color(c).is_some(), "{c}");
        }
        assert_eq!(valid_color(" #fff "), Some("#fff"));
    }

    #[test]
    fn rejects_injection_and_junk() {
        for c in [
            "red\" onload=\"x",
            "url(#x)",
            "#ggg",
            "rgb(1,2)",
            "expression(alert(1))",
            "bluish",
            "rgb(1,2,3);x",
            "#fff\n",
            "rgb(1..2,3,4)",
        ] {
            assert!(valid_color(c).is_none(), "{c}");
        }
    }
}
