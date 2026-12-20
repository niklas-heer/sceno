//! PNG and PDF export of canonical Sceno SVG.
//!
//! Both formats parse the SVG with usvg against a private font database that
//! holds only the bundled Inter faces. Parsing never reads system fonts, files
//! or the network: `<image>` references other than `data:` URLs resolve to
//! nothing. PDF output keeps shapes, strokes and text as vectors, with text
//! embedded as subsetted Inter glyphs.
//!
//! Before parsing, CSS Color 4 values that usvg cannot read are rewritten to
//! hex in color attributes (see [`colors`]), so PNG and PDF match the SVG.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref};
use resvg::tiny_skia;
use resvg::usvg::{self, fontdb};

mod colors;

/// Scale used when the caller passes zero or a negative value, as in Go.
pub const DEFAULT_PNG_SCALE: f64 = 2.0;
/// Largest PNG width or height in pixels, as in Go `CheckPNGSize`.
pub const MAX_PNG_DIMENSION: f64 = 32768.0;
/// Largest PNG pixel count, as in Go `CheckPNGSize`.
pub const MAX_PNG_PIXELS: f64 = 32_000_000.0;

const FONT_FAMILY: &str = "Inter";
static INTER_REGULAR: &[u8] = include_bytes!("../../internal/fonts/data/Inter-Regular.ttf");
static INTER_MEDIUM: &[u8] = include_bytes!("../../internal/fonts/data/Inter-Medium.ttf");
static INTER_SEMIBOLD: &[u8] = include_bytes!("../../internal/fonts/data/Inter-SemiBold.ttf");
static INTER_BOLD: &[u8] = include_bytes!("../../internal/fonts/data/Inter-Bold.ttf");

/// Rasterizes one SVG to PNG bytes. `scale` multiplies the SVG's size in
/// user units; zero or negative values use [`DEFAULT_PNG_SCALE`].
pub fn png(svg: &str, scale: f64) -> Result<Vec<u8>, String> {
    if !scale.is_finite() {
        return Err("PNG scale must be finite".to_owned());
    }
    let scale = if scale <= 0.0 {
        DEFAULT_PNG_SCALE
    } else {
        scale
    };
    let tree = parse(svg)?;
    let size = tree.size();
    let (width, height) = (
        f64::from(size.width()) * scale,
        f64::from(size.height()) * scale,
    );
    check_png_size(width, height)?;
    // Truncate like Go's int() conversion; both sides are at least 1 here.
    let (w, h) = (width as u32, height as u32);
    let mut pixmap =
        tiny_skia::Pixmap::new(w, h).ok_or_else(|| format!("cannot allocate a {w}×{h} PNG"))?;
    let transform =
        tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap
        .encode_png()
        .map_err(|err| format!("encode PNG: {err}"))
}

/// Bounds memory before converting pixel dimensions to integers or
/// allocating a raster. Mirrors Go `export.CheckPNGSize`.
pub fn check_png_size(width: f64, height: f64) -> Result<(), String> {
    if !(width >= 1.0 && height >= 1.0) {
        return Err(format!("invalid PNG dimensions {width}×{height}"));
    }
    if width > MAX_PNG_DIMENSION || height > MAX_PNG_DIMENSION || width * height > MAX_PNG_PIXELS {
        return Err(format!(
            "PNG dimensions exceed the limit of {} px per side or {} pixels; reduce the export scale or use SVG/PDF",
            MAX_PNG_DIMENSION as u32, MAX_PNG_PIXELS as u32
        ));
    }
    Ok(())
}

/// Converts one or more SVG slides to a vector PDF with one page per slide.
/// Each page is the SVG's size, with one SVG user unit per PDF point.
pub fn pdf(slides: &[String]) -> Result<Vec<u8>, String> {
    if slides.is_empty() {
        return Err("empty deck".to_owned());
    }
    let mut alloc = Ref::new(1);
    let catalog_id = alloc.bump();
    let page_tree_id = alloc.bump();
    let mut pdf = Pdf::new();
    let mut page_ids = Vec::with_capacity(slides.len());
    let svg_name = Name(b"S1");

    for (index, svg) in slides.iter().enumerate() {
        let tree = parse(svg).map_err(|err| format!("slide {}: {err}", index + 1))?;
        let options = svg2pdf::ConversionOptions::default();
        let (chunk, svg_id) = svg2pdf::to_chunk(&tree, options)
            .map_err(|err| format!("slide {}: convert SVG to PDF: {err}", index + 1))?;
        let mut map = HashMap::new();
        let chunk = chunk.renumber(|old| *map.entry(old).or_insert_with(|| alloc.bump()));
        let svg_id = *map
            .get(&svg_id)
            .ok_or_else(|| format!("slide {}: SVG object missing from PDF chunk", index + 1))?;

        let page_id = alloc.bump();
        let content_id = alloc.bump();
        let (w, h) = (tree.size().width(), tree.size().height());
        let mut page = pdf.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, w, h));
        page.parent(page_tree_id);
        page.contents(content_id);
        page.resources().x_objects().pair(svg_name, svg_id);
        page.finish();

        // The form XObject spans the unit square; stretch it to the page.
        let mut content = Content::new();
        content.save_state();
        content.transform([w, 0.0, 0.0, h, 0.0, 0.0]);
        content.x_object(svg_name);
        content.restore_state();
        pdf.stream(content_id, &content.finish());
        pdf.extend(&chunk);
        page_ids.push(page_id);
    }

    pdf.catalog(catalog_id).pages(page_tree_id);
    let count = page_ids.len() as i32;
    pdf.pages(page_tree_id).kids(page_ids).count(count);
    Ok(pdf.finish())
}

fn parse(svg: &str) -> Result<usvg::Tree, String> {
    let mut options = usvg::Options {
        font_family: FONT_FAMILY.to_owned(),
        fontdb: fonts(),
        ..usvg::Options::default()
    };
    // Keep data: URLs, which decode in memory. Refuse every other reference so
    // parsing never touches the filesystem or the network.
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    usvg::Tree::from_str(&colors::normalize(svg), &options)
        .map_err(|err| format!("parse SVG: {err}"))
}

fn fonts() -> Arc<fontdb::Database> {
    static FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut db = fontdb::Database::new();
            for data in [INTER_REGULAR, INTER_MEDIUM, INTER_SEMIBOLD, INTER_BOLD] {
                db.load_font_source(fontdb::Source::Binary(Arc::new(data)));
            }
            // Map every generic family to Inter so no lookup falls through to
            // an absent system font.
            db.set_serif_family(FONT_FAMILY);
            db.set_sans_serif_family(FONT_FAMILY);
            db.set_cursive_family(FONT_FAMILY);
            db.set_fantasy_family(FONT_FAMILY);
            db.set_monospace_family(FONT_FAMILY);
            Arc::new(db)
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10" viewBox="0 0 20 10"><rect x="0" y="0" width="10" height="10" fill="#ff0000"/><rect x="10" y="0" width="10" height="10" fill="#0000ff"/></svg>"##;

    fn text_svg(text: &str, weight: u16) -> String {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="40" viewBox="0 0 200 40"><rect x="1" y="1" width="198" height="38" fill="none" stroke="#000000" stroke-width="2"/><text x="10" y="28" font-family="Inter, sans-serif" font-size="20" font-weight="{weight}">{text}</text></svg>"##
        )
    }

    fn decode(bytes: &[u8]) -> tiny_skia::Pixmap {
        tiny_skia::Pixmap::decode_png(bytes).expect("valid PNG")
    }

    fn pixel(map: &tiny_skia::Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
        let p = map.pixel(x, y).expect("pixel in range").demultiply();
        (p.red(), p.green(), p.blue(), p.alpha())
    }

    fn page_count(bytes: &[u8]) -> usize {
        let text = String::from_utf8_lossy(bytes);
        text.matches("/Type /Page").count() - text.matches("/Type /Pages").count()
    }

    #[test]
    fn png_scales_canvas_and_keeps_geometry() {
        let map = decode(&png(SQUARE, 3.0).unwrap());
        assert_eq!((map.width(), map.height()), (60, 30));
        assert_eq!(pixel(&map, 5, 15), (255, 0, 0, 255));
        assert_eq!(pixel(&map, 55, 15), (0, 0, 255, 255));
    }

    #[test]
    fn png_non_positive_scale_uses_default() {
        for scale in [0.0, -1.0] {
            let map = decode(&png(SQUARE, scale).unwrap());
            assert_eq!((map.width(), map.height()), (40, 20));
        }
    }

    #[test]
    fn png_rejects_non_finite_scale() {
        assert!(png(SQUARE, f64::NAN).is_err());
        assert!(png(SQUARE, f64::INFINITY).is_err());
    }

    #[test]
    fn png_renders_text_with_bundled_inter() {
        let map = decode(&png(&text_svg("Hello", 700), 1.0).unwrap());
        // Some glyph pixels inside the text box must be inked.
        let inked = (12..120)
            .flat_map(|x| (10..32).map(move |y| (x, y)))
            .filter(|&(x, y)| pixel(&map, x, y).3 > 128)
            .count();
        assert!(
            inked > 50,
            "expected rendered glyphs, found {inked} inked pixels"
        );
    }

    #[test]
    fn png_limits_match_go() {
        assert!(check_png_size(32768.0, 976.0).is_ok());
        assert!(check_png_size(32769.0, 1.0).is_err());
        assert!(check_png_size(1.0, 32769.0).is_err());
        assert!(check_png_size(6000.0, 6000.0).is_err());
        assert!(check_png_size(0.5, 10.0).is_err());
        assert!(check_png_size(f64::NAN, 10.0).is_err());
    }

    #[test]
    fn png_rejects_oversized_canvas_before_allocating() {
        let wide = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20000" height="10"/>"#;
        let err = png(wide, 2.0).unwrap_err();
        assert!(err.contains("32768 px per side"), "{err}");
        let area = r#"<svg xmlns="http://www.w3.org/2000/svg" width="3000" height="3000"/>"#;
        assert!(png(area, 2.0).unwrap_err().contains("32000000 pixels"));
        assert!(png(area, 1.0).is_ok());
    }

    #[test]
    fn png_rejects_invalid_svg() {
        assert!(png("<svg", 1.0).unwrap_err().starts_with("parse SVG"));
    }

    #[test]
    fn png_ignores_external_image_references() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10"><image width="10" height="10" xlink:href="/etc/passwd"/><image width="10" height="10" href="https://example.invalid/x.png"/></svg>"#;
        let map = decode(&png(svg, 1.0).unwrap());
        assert_eq!(pixel(&map, 5, 5).3, 0);
    }

    #[test]
    fn pdf_single_slide_is_vector_with_slide_size() {
        let bytes = pdf(&[text_svg("Hello", 400)]).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        let text = String::from_utf8_lossy(&bytes);
        assert_eq!(page_count(&bytes), 1);
        assert!(text.contains("/MediaBox [0 0 200 40]"), "media box missing");
        assert!(
            text.contains("/Subtype /Form"),
            "SVG should be a vector form XObject"
        );
        assert!(
            text.contains("Inter"),
            "text should embed the bundled Inter font"
        );
        assert!(
            !text.contains("/Subtype /Image"),
            "no raster fallback expected"
        );
    }

    #[test]
    fn pdf_deck_has_one_page_per_slide_with_own_size() {
        let slides = vec![
            SQUARE.to_owned(),
            text_svg("Two", 600),
            text_svg("Three", 500),
        ];
        let bytes = pdf(&slides).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert_eq!(page_count(&bytes), 3);
        assert!(text.contains("/Count 3"));
        assert!(text.contains("/MediaBox [0 0 20 10]"));
        assert_eq!(text.matches("/MediaBox [0 0 200 40]").count(), 2);
    }

    #[test]
    fn pdf_rejects_empty_deck_and_names_bad_slide() {
        assert_eq!(pdf(&[]).unwrap_err(), "empty deck");
        let err = pdf(&[SQUARE.to_owned(), "<svg".to_owned()]).unwrap_err();
        assert!(err.starts_with("slide 2:"), "{err}");
    }

    type Rgba = (u8, u8, u8, u8);

    /// One 10×10 swatch per accepted CSS Color 4 form, over a white page.
    const MODERN_COLORS: &[(&str, Rgba)] = &[
        ("rgb(0 200 0 / 50%)", (127, 227, 127, 255)),
        ("rgba(0 200 0 / 50%)", (127, 227, 127, 255)),
        ("hsl(120deg 80% 40%)", (20, 184, 20, 255)),
        ("hsla(.33turn, 80%, 40%, .5)", (139, 219, 137, 255)),
        ("hsl(2.0944rad 80% 40%)", (20, 184, 20, 255)),
        ("hsl(133.3333grad 80% 40%)", (20, 184, 20, 255)),
        ("rebeccapurple", (102, 51, 153, 255)),
    ];

    fn modern_colors_svg() -> String {
        let width = MODERN_COLORS.len() * 10;
        let mut svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="10"><rect width="{width}" height="10" fill="#ffffff"/>"##
        );
        for (i, (color, _)) in MODERN_COLORS.iter().enumerate() {
            svg.push_str(&format!(
                r#"<rect x="{}" width="10" height="10" fill="{color}"/>"#,
                i * 10
            ));
        }
        svg.push_str("</svg>");
        svg
    }

    fn near(got: (u8, u8, u8, u8), want: (u8, u8, u8, u8)) -> bool {
        let d = |a: u8, b: u8| a.abs_diff(b) <= 2;
        d(got.0, want.0) && d(got.1, want.1) && d(got.2, want.2) && d(got.3, want.3)
    }

    #[test]
    fn png_renders_css_color_4_with_alpha() {
        let map = decode(&png(&modern_colors_svg(), 1.0).unwrap());
        for (i, (color, want)) in MODERN_COLORS.iter().enumerate() {
            let got = pixel(&map, i as u32 * 10 + 5, 5);
            assert!(near(got, *want), "{color}: got {got:?}, want {want:?}");
        }
    }

    #[test]
    fn pdf_shares_css_color_4_normalization() {
        // PDF and PNG both read slides through `parse`; check the colors and
        // opacity it hands to svg2pdf, then that the deck converts.
        let svg = modern_colors_svg();
        let tree = parse(&svg).unwrap();
        let fills: Vec<(u8, u8, u8, f32)> = tree
            .root()
            .children()
            .iter()
            .skip(1)
            .map(|node| match node {
                usvg::Node::Path(path) => {
                    let fill = path.fill().expect("swatch has a fill");
                    match fill.paint() {
                        usvg::Paint::Color(c) => (c.red, c.green, c.blue, fill.opacity().get()),
                        other => panic!("unexpected paint {other:?}"),
                    }
                }
                other => panic!("unexpected node {other:?}"),
            })
            .collect();
        assert_eq!(
            fills,
            vec![
                (0, 200, 0, 128.0 / 255.0),
                (0, 200, 0, 128.0 / 255.0),
                (20, 184, 20, 1.0),
                (24, 184, 20, 128.0 / 255.0),
                (20, 184, 20, 1.0),
                (20, 184, 20, 1.0),
                (102, 51, 153, 1.0),
            ]
        );
        let bytes = pdf(&[svg]).unwrap();
        assert_eq!(page_count(&bytes), 1);
    }

    #[test]
    fn bundled_fonts_cover_weights() {
        let db = fonts();
        let weights: Vec<u16> = db.faces().map(|face| face.weight.0).collect();
        for weight in [400, 500, 600, 700] {
            assert!(weights.contains(&weight), "missing Inter weight {weight}");
        }
        assert!(
            db.faces()
                .all(|face| face.families.iter().any(|(name, _)| name == FONT_FAMILY))
        );
    }
}
