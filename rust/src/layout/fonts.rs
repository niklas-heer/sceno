//! Embedded Inter metrics. Widths match the Go engine: unhinted glyph
//! advances at 72 DPI in 26.6 fixed point, summed per line and rounded up
//! once. The bundled Inter files have no legacy `kern` table, so the Go
//! engine applies no kerning either.
use std::sync::OnceLock;
use ttf_parser::{Face, GlyphId};

/// An embedded Inter face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    SemiBold,
    Bold,
}

static REGULAR: &[u8] = include_bytes!("../../../internal/fonts/data/Inter-Regular.ttf");
static MEDIUM: &[u8] = include_bytes!("../../../internal/fonts/data/Inter-Medium.ttf");
static SEMIBOLD: &[u8] = include_bytes!("../../../internal/fonts/data/Inter-SemiBold.ttf");
static BOLD: &[u8] = include_bytes!("../../../internal/fonts/data/Inter-Bold.ttf");

/// Raw font bytes, for renderers that embed `@font-face` rules.
pub fn font_bytes(weight: Weight) -> &'static [u8] {
    match weight {
        Weight::Regular => REGULAR,
        Weight::Medium => MEDIUM,
        Weight::SemiBold => SEMIBOLD,
        Weight::Bold => BOLD,
    }
}

fn faces() -> &'static [Option<Face<'static>>; 4] {
    static FACES: OnceLock<[Option<Face<'static>>; 4]> = OnceLock::new();
    FACES.get_or_init(|| [REGULAR, MEDIUM, SEMIBOLD, BOLD].map(|bytes| Face::parse(bytes, 0).ok()))
}

fn face(weight: Weight) -> Option<&'static Face<'static>> {
    let index = match weight {
        Weight::Regular => 0,
        Weight::Medium => 1,
        Weight::SemiBold => 2,
        Weight::Bold => 3,
    };
    faces()[index].as_ref()
}

// golang/freetype Font.scale: divide by units-per-em, rounding half away from zero.
fn scale_funits(x: i64, upem: i64) -> i64 {
    if x >= 0 {
        (x + upem / 2) / upem
    } else {
        (x - upem / 2) / upem
    }
}

/// Fractional advance in pixels (no rounding of the line total).
pub fn text_advance(text: &str, size: f64, weight: Weight) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let Some(face) = face(weight) else {
        return text.len() as f64 * size * 0.55;
    };
    let size = if size > 0.0 { size } else { 12.0 };
    // Go: fixed.Int26_6(0.5 + size*72*64/72), a truncating conversion.
    let scale = (0.5 + size * 72.0 * 64.0 / 72.0) as i64;
    let upem = i64::from(face.units_per_em());
    let mut width: i64 = 0;
    for ch in text.chars() {
        let glyph = face.glyph_index(ch).unwrap_or(GlyphId(0));
        let advance = i64::from(face.glyph_hor_advance(glyph).unwrap_or(0));
        // Phantom points: x_min - lsb and x_min - lsb + advance, scaled separately.
        let origin = match face.glyph_bounding_box(glyph) {
            Some(bbox) => {
                i64::from(bbox.x_min) - i64::from(face.glyph_hor_side_bearing(glyph).unwrap_or(0))
            }
            None => 0,
        };
        width +=
            scale_funits(scale * (origin + advance), upem) - scale_funits(scale * origin, upem);
    }
    width as f64 / 64.0
}

/// Line width rounded up to a whole pixel, as used for layout bounds.
pub fn text_width_weight(text: &str, size: f64, weight: Weight) -> f64 {
    text_advance(text, size, weight).ceil()
}
