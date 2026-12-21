use super::*;
use crate::engine::evaluate;
use crate::model::{Edge, Node};

const HOW_IT_WORKS: &str = include_str!("../../../../examples/how-it-works.kdl");
const SHAPES_DEMO: &str = include_str!("../../../../examples/shapes-demo.kdl");
const SELF_SERVICE: &str = include_str!("../../../../examples/self-service.kdl");
const SLIDES_DEMO: &str = include_str!("../../../../examples/slides-demo.kdl");

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

fn node(id: &str, kind: &str, label: &str, r: Rect) -> Node {
    Node {
        id: id.into(),
        kind: kind.into(),
        label: label.into(),
        rect: r,
        ..Node::default()
    }
}

fn edge(from: &str, to: &str, pts: &[(f64, f64)]) -> Edge {
    Edge {
        from: from.into(),
        to: to.into(),
        points: pts.iter().map(|&(x, y)| Point { x, y }).collect(),
        ..Edge::default()
    }
}

fn slide(source: &str, index: usize) -> Diagram {
    let report = evaluate(source);
    assert!(report.ok, "example must validate: {:?}", report.errors);
    report.slides[index].clone()
}

fn sample() -> Diagram {
    let lane = node("lane", "lane", "Backend", rect(-20.0, -30.0, 460.0, 130.0));
    let api = node("api", "box", "API", rect(0.0, 0.0, 160.0, 64.0));
    let users = node("users", "users", "Users", rect(260.0, 0.0, 160.0, 80.0));
    let note = node("n", "note", "Remember", rect(0.0, 120.0, 140.0, 60.0));
    let mut e = edge("api", "users", &[(160.0, 32.0), (260.0, 32.0)]);
    e.label = "calls".into();
    e.label_rect = Some(rect(190.0, 24.0, 40.0, 16.0));
    Diagram {
        title: "Orders".into(),
        subtitle: "Write path".into(),
        nodes: vec![lane, api, users, note],
        edges: vec![e],
        ..Diagram::default()
    }
}

/// Minimal well-formedness check: balanced tags and quoted attributes.
fn assert_well_formed(svg: &str) {
    let mut stack: Vec<&str> = Vec::new();
    let mut rest = svg;
    while let Some(start) = rest.find('<') {
        let end = rest[start..].find('>').expect("unterminated tag") + start;
        let tag = &rest[start + 1..end];
        assert!(!tag.contains('<'), "nested '<' in tag: {tag}");
        assert_eq!(tag.matches('"').count() % 2, 0, "unbalanced quotes: {tag}");
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(stack.pop(), Some(name), "mismatched close");
        } else if !tag.ends_with('/') {
            stack.push(tag.split_whitespace().next().unwrap());
        }
        rest = &rest[end + 1..];
    }
    assert!(stack.is_empty(), "unclosed: {stack:?}");
}

fn assert_standalone(svg: &str) {
    assert_well_formed(svg);
    let body = svg.replacen("http://www.w3.org/2000/svg", "", 1);
    for forbidden in [
        "<script",
        "href",
        "@font-face",
        "<style",
        "<image",
        "<foreignObject",
        "http://",
        "https://",
        "NaN",
        "inf",
        r#"fill="""#,
        r#"stroke="""#,
    ] {
        assert!(!body.contains(forbidden), "{forbidden} in sketch SVG");
    }
}

#[test]
fn how_it_works_matches_go_sketch_output() {
    let out = sketch_svg(&slide(HOW_IT_WORKS, 0));
    assert_standalone(&out);
    // Expected fragments are copied from `sceno-go render -style sketch`.
    for expected in [
        r#"viewBox="0.0 40.0 2520.0 308.0" width="2520" height="308""#,
        r##"<rect x="0.0" y="40.0" width="2520.0" height="308.0" fill="#ffffff"/>"##,
        r##"y="68.0" font-family="Inter,ui-sans-serif,system-ui,sans-serif" font-size="28" fill="#7048e8" font-weight="bold">How Sceno Works</text>"##,
        r##"y="98.0" font-family="Inter,ui-sans-serif,system-ui,sans-serif" font-size="16" fill="#495057">KDL → validate → advise → describe → render → export</text>"##,
        r##"d="M 196.0 184.0 L 299.0 184.0" fill="none" stroke="#1e1e1e" stroke-width="2"/>"##,
        r##"points="308.00,184.00 299.78,187.67 299.78,180.33" fill="#1e1e1e"/>"##,
        r##"<path d="M 56.5 148.4 L 193.5 146.3 L 196.1 232.1 L 58.5 233.7 L 55.2 147.5" fill="#f1f5f9" stroke="#e2e8f0" stroke-width="2" fill-opacity="1"/>"##,
        r##"<text x="112.0" y="184.0" font-family="Inter,ui-sans-serif,system-ui,sans-serif" font-size="14" fill="#1e1e1e">You or</text>"##,
        r##"<text x="112.0" y="200.0" font-family="Inter,ui-sans-serif,system-ui,sans-serif" font-size="14" fill="#1e1e1e">AI Agent</text>"##,
        r##"<path d="M 1954.5 149.7 L 2464.1 148.0 L 2461.5 290.3 L 1952.6 292.4 L 1954.3 149.6" fill="#ffedd5""##,
        r#"<rect x="232.5" y="176.5" width="39.0" height="15.0" rx="4""#,
        r#"<text x="238.5" y="187.5" "#,
    ] {
        assert!(out.contains(expected), "missing Go fragment: {expected}");
    }
    // Every icon the source names is drawn in sketch ink.
    assert_eq!(out.matches(r##"fill="none" color="#1e1e1e">"##).count(), 7);
}

#[test]
fn shapes_demo_keeps_go_node_semantics() {
    let out = sketch_svg(&slide(SHAPES_DEMO, 0));
    assert_standalone(&out);
    for expected in [
        r#"viewBox="-16.0 8.0 1308.0 512.0" width="1308" height="512""#,
        // Lanes are translucent and carry a small top-left label.
        r##"<path d="M 1066.3 90.8 L 1246.4 90.9 L 1250.1 213.5 L 1069.0 212.7 L 1065.6 90.3" fill="#e9ecef" stroke="#e2e8f0" stroke-width="2" fill-opacity="1" opacity="0.55"/>"##,
        r##"<text x="1080.0" y="102.0" font-family="Inter,ui-sans-serif,system-ui,sans-serif" font-size="13" fill="#495057">Lane</text>"##,
        // Frames are opaque with a centered label.
        r##"<text x="1136.5" y="292.0" font-family="Inter,ui-sans-serif,system-ui,sans-serif" font-size="14" fill="#1e1e1e">Frame</text>"##,
        // Notes keep the normalizer's sticky fill.
        r##"<path d="M 882.4 120.3 L 975.5 118.3 L 978.2 176.2 L 884.4 177.7 L 881.1 119.4" fill="#fef9c3""##,
        // Other kinds are wobbled outlines with the sketch fill.
        r##"<path d="M 194.4 93.7 L 352.5 92.3 L 349.5 202.3 L 192.2 204.1 L 194.4 93.7" fill="#e9ecef""##,
        r##"d="M 82.0 170.0 L 82.0 257.0" fill="none" stroke="#1e1e1e" stroke-width="2"/>"##,
    ] {
        assert!(out.contains(expected), "missing Go fragment: {expected}");
    }
    assert_eq!(out.matches("<g data-node=").count(), 16);
    assert!(
        !out.contains("<ellipse"),
        "only ellipse kinds draw ellipses"
    );
}

#[test]
fn self_service_paints_go_planes_and_labels() {
    let d = slide(SELF_SERVICE, 0);
    let out = sketch_svg(&d);
    assert_standalone(&out);
    assert!(out.contains(
        r##"d="M 212.0 478.0 L 239.0 478.0 L 239.0 378.0 L 317.0 378.0" fill="none" stroke="#1e1e1e" stroke-width="2" stroke-dasharray="8 6"/>"##
    ));
    assert!(
        out.contains(r##"stroke="#e11d48" stroke-width="2" stroke-dasharray="8 6"/>"##),
        "edge color is kept"
    );
    assert!(out.contains(r##"font-size="11" fill="#71717a" font-weight="500">submit</text>"##));
    for n in &d.nodes {
        assert!(out.contains(&format!(r#"<g data-node="{}">"#, esc(&n.id))));
    }
    for i in 0..d.edges.len() {
        assert!(out.contains(&format!(r#"data-edge="{i}""#)));
    }
}

#[test]
fn slide_aspects_use_deck_sizes() {
    let report = evaluate(SLIDES_DEMO);
    assert!(report.ok);
    assert!(report.slides.len() > 1);
    for d in &report.slides {
        let mut d = d.clone();
        if d.aspect.is_empty() {
            d.aspect = "16x9".into();
        }
        let out = sketch_svg(&d);
        assert_standalone(&out);
        assert!(out.contains(r#"viewBox="0 0 1920 1080" width="1920" height="1080""#));
        assert!(out.contains(r#"class="slide-content""#));
    }
    let mut d = sample();
    d.aspect = "4x3".into();
    let out = sketch_svg(&d);
    assert!(
        out.contains(r#"viewBox="0 0 1600 1200" width="1600" height="1200" data-aspect="4x3""#)
    );
    let vp = viewport(&d);
    let frame = slide_frame(&d, vp, 1600.0, 1200.0);
    assert!(out.contains(&format!(
        r#"translate({} {}) scale({})"#,
        f2(frame.offset_x),
        f2(frame.offset_y),
        fmt_prec(frame.scale, 4)
    )));
}

#[test]
fn connector_draws_routed_points_without_second_smoothing() {
    // Port of Go TestPathSketchDrawsSharedRouteWithoutSecondSmoothing.
    let mut e = edge(
        "refine",
        "parking",
        &[(296.0, 160.0), (223.0, 220.0), (196.0, 220.0)],
    );
    e.props.insert("dashed".into(), "true".into());
    let mut b = String::new();
    connector(&mut b, 0, &e, INK);
    assert!(!b.contains(" Q ") && !b.contains(" T ") && !b.contains(" C "));
    assert!(b.contains(r#"d="M 296.0 160.0 L 223.0 220.0 L 205.0 220.0""#));
    assert!(b.contains(r#"stroke-dasharray="8 6""#));
    assert!(
        b.contains(r#"points="196.00,220.00 "#),
        "tip on the target border"
    );
}

#[test]
fn paint_order_follows_go_planes() {
    let out = sketch_svg(&sample());
    let pos = |needle: &str| {
        out.find(needle)
            .unwrap_or_else(|| panic!("missing {needle}"))
    };
    let title = pos(">Orders<");
    let lane = pos(r#"data-node="lane""#);
    let stroke = pos(r#"<path data-edge="0""#);
    let arrow = pos(r#"data-edge-arrow="0""#);
    let note = pos(r#"data-node="n""#);
    let api = pos(r#"data-node="api""#);
    let label = pos(r#"data-edge-label="0""#);
    assert!(title < lane && lane < stroke && stroke < arrow && arrow < note);
    assert!(note < api && api < label);
}

#[test]
fn ellipses_and_defaults() {
    let out = sketch_svg(&sample());
    assert_standalone(&out);
    assert!(out.contains(
        r##"<ellipse cx="340.0" cy="40.0" rx="80.0" ry="40.0" fill="#e9ecef" stroke="#e2e8f0" stroke-width="2"/>"##
    ));
    assert!(out.contains(r##"fill="#fef9c3""##), "note fill");
    assert!(out.contains(r#"opacity="0.55""#), "lane opacity");
    assert!(
        out.contains(r##"<rect x="190.0" y="24.0" width="40.0" height="16.0" rx="4" fill="#ffffff" stroke="#e4e4e7""##),
        "edge label pill uses the light palette"
    );
}

#[test]
fn wobble_is_seeded_by_position() {
    let r = rect(10.0, 20.0, 100.0, 50.0);
    let a = wobble_rect(r);
    assert_eq!(a, wobble_rect(r), "deterministic");
    let j0 = 2.5 * 30f64.sin();
    assert_eq!(
        a[0],
        Point {
            x: 10.0 + j0,
            y: 20.0 + j0 * 0.7
        }
    );
    let j2 = 2.5 * (30.0 + 2.0 * 1.7f64).sin();
    assert_eq!(
        a[2],
        Point {
            x: 110.0 + j2,
            y: 70.0 + j2 * 0.7
        }
    );
    assert_ne!(a[0], wobble_rect(rect(11.0, 20.0, 100.0, 50.0))[0]);
    assert_eq!(sketch_svg(&sample()), sketch_svg(&sample()));
}

#[test]
fn colors_are_validated_and_text_escaped() {
    let mut d = sample();
    d.title = "<b>\"T&C\"</b>\u{1}".into();
    d.nodes[1].id = "a\"><script>".into();
    d.nodes[1].label = "x < y & 'z'".into();
    d.nodes[1]
        .props
        .insert("fill".into(), "url(https://evil)".into());
    d.nodes[1].props.insert("stroke".into(), "#123456".into());
    d.edges[0]
        .props
        .insert("color".into(), "red\"/><script>alert(1)</script>".into());
    let out = sketch_svg(&d);
    assert_standalone(&out);
    assert!(out.contains("&lt;b&gt;&#34;T&amp;C&#34;&lt;/b&gt;<"));
    assert!(out.contains(r#"data-node="a&#34;&gt;&lt;script&gt;""#));
    assert!(out.contains("x &lt; y &amp; &#39;z&#39;"));
    assert!(out.contains(r##"fill="#e9ecef" stroke="#123456""##));
    assert!(!out.contains("evil") && !out.contains("alert"));
    d.edges[0].props.insert("color".into(), "#ef4444".into());
    let out = sketch_svg(&d);
    assert!(out.contains(r##"stroke="#ef4444" stroke-width="2"/>"##));
    assert!(
        out.contains(r##"fill="#ef4444"/>"##),
        "arrowhead uses edge color"
    );
}

#[test]
fn degenerate_input_never_leaks() {
    let out = sketch_svg(&Diagram::default());
    assert!(out.contains(r#"viewBox="0.0 0.0 800.0 600.0""#));
    assert_standalone(&out);
    let mut d = sample();
    d.nodes[1].rect.x = f64::NAN;
    d.edges[0].points.push(Point {
        x: f64::INFINITY,
        y: 0.0,
    });
    d.edges.push(edge("a", "b", &[(1.0, 1.0)]));
    d.padding = f64::NAN;
    assert_standalone(&sketch_svg(&d));
}

#[cfg(feature = "export")]
#[test]
fn sketch_exports_to_png_and_pdf() {
    let single = sketch_svg(&slide(HOW_IT_WORKS, 0));
    let png = crate::export::png(&single, 1.0).expect("PNG export");
    assert_eq!(&png[1..4], b"PNG");
    // IHDR width and height follow the sketch canvas.
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 2520);
    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 308);

    let deck: Vec<String> = evaluate(SLIDES_DEMO)
        .slides
        .iter()
        .map(|d| {
            let mut d = d.clone();
            if d.aspect.is_empty() {
                d.aspect = "16x9".into();
            }
            sketch_svg(&d)
        })
        .collect();
    let png = crate::export::png(&deck[0], 1.0).expect("slide PNG export");
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 1920);
    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 1080);
    let pdf = crate::export::pdf(&deck).expect("PDF export");
    assert!(pdf.starts_with(b"%PDF-"));
    let pages = pdf.windows(10).filter(|w| w == b"/Type /Pag").count();
    assert!(pages > deck.len(), "one page per slide plus the page tree");
}

#[test]
fn sketch_keeps_subtitles_and_code_contents() {
    let source = r#"diagram {
        shape box a "Gateway" subtitle="Requests"
        code c "handler.rs" lang=rust source="fn deliver() {}" below=a
    }"#;
    let svg = sketch_svg(&slide(source, 0));
    for part in ["Requests", "handler.rs", "deliver"] {
        assert!(svg.contains(part), "missing {part}");
    }
}

#[test]
fn short_headers_stay_inside_small_canvases() {
    let d = slide(
        "diagram title=API subtitle=Checkout {\n shape box a \"A\"\n}",
        0,
    );
    let vp = viewport(&d);
    let svg = sketch_svg(&d);
    for text in svg.split("<text x=\"").skip(1).take(2) {
        let x = text.split('"').next().unwrap().parse::<f64>().unwrap();
        assert!(x > vp.x && x < vp.right(), "{x} outside {vp:?}");
    }
}

#[test]
fn dark_theme_uses_light_ink_on_dark_surfaces() {
    let light = sketch_svg(&sample());
    let mut d = sample();
    d.theme = "dark".into();
    let out = sketch_svg(&d);
    assert_standalone(&out);
    assert!(
        !out.contains(r##"fill="#ffffff""##),
        "no white canvas or pills"
    );
    assert!(out.contains(r##"fill="#09090b""##), "dark canvas");
    assert!(out.contains(r##"fill="#b197fc""##), "title");
    assert!(out.contains(r##"fill="#343a40" stroke="#868e96""##), "node");
    assert!(out.contains(r##"fill="#4d4318""##), "note");
    assert!(out.contains(r##"fill="#e9ecef""##) && !out.contains(r##"fill="#1e1e1e""##));
    assert!(
        out.contains(r##"rx="4" fill="#18181b" stroke="#3f3f46""##),
        "edge label pill uses the dark palette"
    );
    assert_ne!(light, out);
    // Each dark text color keeps at least 4.5:1 against the surfaces it sits on.
    let ratio = |a: &str, b: &str| {
        let (x, y) = (luminance(a).unwrap(), luminance(b).unwrap());
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    };
    for (fg, bg) in [
        (DARK_INK, "#09090b"),
        (DARK_INK, DARK_FILL),
        (DARK_INK, DARK_NOTE_FILL),
        (DARK_INK, DARK_TEXTBOX_FILL),
        (DARK_TITLE_COLOR, "#09090b"),
        (DARK_SUBTITLE_COLOR, DARK_FILL),
        (DARK_SUBTITLE_COLOR, "#09090b"),
    ] {
        assert!(ratio(fg, bg) >= 4.5, "{fg} on {bg}: {}", ratio(fg, bg));
    }
}

#[test]
fn transparent_and_custom_backgrounds_are_respected() {
    let mut d = sample();
    d.props.insert("transparent".into(), "true".into());
    let out = sketch_svg(&d);
    assert!(out.contains(r#"fill="none"/>"#) && !out.contains(r##"fill="#ffffff"/>"##));
    assert!(out.contains(r##"fill="#1e1e1e""##), "light ink stays");
    d.theme = "dark".into();
    let out = sketch_svg(&d);
    assert!(out.contains(r#"fill="none"/>"#) && out.contains(r##"fill="#e9ecef""##));

    let mut d = sample();
    d.aspect = "16x9".into();
    d.props.insert("var.background".into(), "#000".into());
    let out = sketch_svg(&d);
    assert!(out.contains(r##"<rect width="1920" height="1080" fill="#000"/>"##));
    assert!(
        out.contains(r##"fill="#343a40""##),
        "dark canvas switches scheme"
    );
    d.props
        .insert("var.background".into(), "rgb(250, 240, 230)".into());
    let out = sketch_svg(&d);
    assert!(
        out.contains(r##"fill="#e9ecef" stroke="#e2e8f0""##),
        "light scheme"
    );
}

#[test]
fn node_text_follows_authored_fill_contrast() {
    let api = |d: &Diagram| {
        let out = sketch_svg(d);
        let start = out.find(r#"data-node="api""#).unwrap();
        let end = out.find(r#"data-node="users""#).unwrap();
        out[start..end].to_string()
    };
    let default = api(&sample());
    assert!(default.contains(r##"fill="#1e1e1e""##), "default light ink");
    let mut d = sample();
    d.nodes[1].props.insert("fill".into(), "#111827".into());
    let dark_fill = api(&d);
    assert!(
        dark_fill.contains(r##"fill="#e9ecef""##) && !dark_fill.contains(r##"fill="#1e1e1e""##)
    );
    let mut d = sample();
    d.theme = "dark".into();
    d.nodes[1].props.insert("fill".into(), "#fde68a".into());
    let light_fill = api(&d);
    assert!(
        light_fill.contains(r##"fill="#1e1e1e""##),
        "dark ink on a light fill"
    );
}

#[test]
fn luminance_parses_opaque_colors_only() {
    assert_eq!(luminance("#fff"), Some(1.0));
    assert_eq!(luminance("black"), Some(0.0));
    assert!(luminance("#09090b").unwrap() < CONTRAST_PIVOT);
    assert!(luminance("rgb(250 240 230)").unwrap() > CONTRAST_PIVOT);
    for c in [
        "none",
        "#ffffff80",
        "rgba(0,0,0,0.5)",
        "rgb(300,0,0)",
        "#ggg",
        "red",
    ] {
        assert_eq!(luminance(c), None, "{c}");
    }
}

#[test]
fn page_theme_matches_the_sketch_scheme() {
    let t = sketch_page_theme(&sample());
    assert_eq!(
        (t.background.as_str(), t.foreground.as_str()),
        ("#ffffff", "#1e1e1e")
    );
    assert_eq!(t.accent, "#7c3aed");
    let mut d = sample();
    d.theme = "dark".into();
    d.props.insert("transparent".into(), "true".into());
    d.props.insert("var.accent".into(), "#00ff00".into());
    let t = sketch_page_theme(&d);
    assert_eq!(
        (
            t.background.as_str(),
            t.foreground.as_str(),
            t.card.as_str(),
            t.accent.as_str()
        ),
        ("transparent", "#e9ecef", "#18181b", "#00ff00")
    );
}
