//! Small, self-contained prints in a 96-unit square. No image files, URL
//! references or shared IDs: a slide can be copied into any document.
use super::icons;

pub(super) fn group(icon: &str, x: f64, y: f64, size: f64) -> String {
    let art = match icon {
        "cloud" => CLOUD.to_owned(),
        "database" | "storage" => DATABASE.to_owned(),
        "server" => format!(r#"<g transform="translate(0 26)">{SERVER}</g>{SERVER}"#),
        "box" => PARCEL.to_owned(),
        "queue" | "layers" => QUEUE.to_owned(),
        "mail" => MAIL.to_owned(),
        "api" | "terminal" | "code" => {
            format!("{WINDOW}{}", if icon == "terminal" { PROMPT } else { CODE })
        }
        "cpu" => CPU.to_owned(),
        "globe" => GLOBE.to_owned(),
        "lock" => LOCK.to_owned(),
        "shield" => SHIELD.to_owned(),
        "folder" => FOLDER.to_owned(),
        "user" => USER.to_owned(),
        _ => format!(
            r#"{TILE}<g stroke="none">{}</g>"#,
            icons::group(icon, 26., 23., 44., "#101932")
        ),
    };
    format!(
        r##"<g transform="translate({x:.2},{y:.2}) scale({:.6})" fill="none" stroke="#101932" stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round">{art}</g>"##,
        size / 96.
    )
}

const SERVER: &str = r##"
<path fill="#101932" d="M12 43v6l38 17 34-16v-6Z"/>
<path fill="#174aff" d="M6 27v18l44 19 40-19V27Z"/>
<path fill="#1036be" d="M50 46v18l40-19V27Z"/>
<path fill="#578aff" d="M6 27 46 8l44 19-40 19Z"/>
<path stroke="#bcdcff" stroke-width="1.2" d="m11 27 39 17 34-16"/>
<path stroke="#142975" stroke-dasharray="0.5 3" stroke-width="1.2" d="m39 16 32 14m-36-12 32 14m-36-12 32 14m-36-12 32 14m-36-12 32 14"/>
<path stroke-width="3" d="m32 44 12 5m-12 0 12 5"/>
<path stroke="#fff9de" stroke-dasharray=".1 5" stroke-width="3" d="m12 38 14 6"/>
<path stroke="#769cff" d="M82 36v8m-4-6v8m-4-6v8m-4-6v8"/>
"##;

const CLOUD: &str = r##"
<path stroke="#a3b8f5" stroke-width="1.3" stroke-dasharray=".1 3" d="m24 78 28 13 33-16m-55 2 22 10 34-15"/>
<path fill="#174aff" d="M4 63v6l42 19 46-21v-6Z"/>
<path fill="#5c8cff" d="m4 63 45-21 43 19-46 21Z"/>
<path d="M46 82v6"/>
<path fill="#90b5ff" d="M28 73 16 67C1 60 11 33 26 33 29 13 48 4 58 11l9 5-7 32Z"/>
<path d="M22 69C11 63 18 39 32 36 34 21 47 10 56 12" stroke="#244de3" stroke-dasharray=".2 3"/>
<path fill="#fff9e6" d="M35 73C13 82 18 38 38 38 43 11 72 8 72 33 90 26 91 48 79 54Z"/>
<path d="M36 69 75 52m-30 9 32-14m-18 4 20-9" stroke="#d7a455" stroke-dasharray=".1 3" stroke-width="1.3"/>
<path stroke="#4978ff" stroke-width="1.4" d="M10 19h8m-4-4v8m65-7h6m-3-3v6"/>
"##;

const DATABASE: &str = r##"
<path fill="#101932" d="M19 23h58v51H19Z"/>
<path fill="#ffce12" d="M16 58v15a32 14 0 0 0 64 0V58a32 14 0 0 1-64 0Z"/>
<path fill="#ffce12" d="M16 39v15a32 14 0 0 0 64 0V39a32 14 0 0 1-64 0Z"/>
<path fill="#ffce12" d="M16 22v13a32 14 0 0 0 64 0V22Z"/>
<ellipse cx="48" cy="22" rx="32" ry="14" fill="#fff3ae"/>
<path stroke="#fff8d5" stroke-width="3" d="M25 35v6m0 12v6m0 13v6"/>
<path stroke="#995016" stroke-width="1.3" stroke-dasharray=".2 2.8" d="M55 40q14-1 22-9m-22 12q14-1 22-9M55 57q14-1 22-9m-22 12q14-1 22-9M55 76q14-1 22-9m-22 12q14-1 22-9"/>
<path stroke="#e8aa26" stroke-width="1.4" stroke-dasharray=".2 3" d="M35 31q22-10 34-15M42 32l30-13M50 32l23-10"/>
"##;

const PARCEL: &str = r##"
<path fill="#ffc908" d="M9 29v39l39 20 39-20V29Z"/>
<path fill="#ffad00" d="M48 49v39l39-20V29Z"/>
<path fill="#ffdf46" d="M9 29 48 9l39 20-39 20Z"/>
<path fill="#101932" d="M23 36 62 16l10 5-39 20v13l-5-6-5 1Z"/>
<path stroke="#fff2b0" stroke-width="1.3" d="M29 38 67 19"/>
<path fill="#fff9df" d="M56 59 78 48v15L56 74Z"/>
<path d="M60 62l13-7m-13 12 8-4"/>
<path stroke="#a16005" stroke-dasharray=".15 3" d="m13 58 30 15m-30-11 30 15m-30-11 30 15"/>
"##;

const QUEUE: &str = r##"
<path fill="#101932" d="M7 64v5l41 20 41-20v-5Z"/>
<path fill="#285eff" d="M7 64 48 44l41 20-41 20Z"/>
<path fill="#101932" d="M7 46v5l41 20 41-20v-5Z"/>
<path fill="#ffce12" d="M7 46 48 26l41 20-41 20Z"/>
<path fill="#143ec2" d="M7 28v6l41 20 41-20v-6Z"/>
<path fill="#fff9e6" d="M7 28 48 8l41 20-41 20Z"/>
<path stroke="#174aff" stroke-width="3.5" d="m34 22 27 13m-33-10 20 10"/>
<path d="m45 17 9 4m5 3 10 5"/>
"##;

const MAIL: &str = r##"
<path fill="#174aff" d="M6 32 48 7l42 25v40L49 89 6 72Z"/>
<path fill="#ffcd12" d="M18 45V16h60v38L49 68Z"/>
<path d="M28 26h40M28 33h28M28 40h16"/>
<path fill="#9abfff" d="M6 32 48 59 90 32v40H6Z"/>
<path fill="#fff8e4" d="M6 72 42 46q6-4 12 0l36 26Z"/>
<path stroke="#92afff" stroke-dasharray=".2 3" d="M20 68h56m-51-4h46"/>
<circle cx="48" cy="51" r="8" fill="#ff6628"/>
"##;

const WINDOW: &str = r##"
<path fill="#123cc2" d="M6 19 15 13h68l7 6v53l-9 7H12l-6-6Z"/>
<rect x="6" y="19" width="76" height="60" rx="5" fill="#fff9e6"/>
<path fill="#3869ff" d="M6 34V24q0-5 5-5h66q5 0 5 5v10Z"/>
<path stroke="#fff9e6" stroke-dasharray=".1 6" stroke-width="3.5" d="M13 27h14"/>
<path stroke-width="2.4" d="M62 27h12"/>
"##;
const CODE: &str = r##"
<path stroke-width="3.8" d="m30 47-11 9 11 9m26-18 11 9-11 9"/>
<path stroke="#174aff" stroke-width="4" d="M48 43 38 69"/>
"##;
const PROMPT: &str = r##"<path stroke-width="4" d="m23 47 12 10-12 9m21 0h17"/>"##;
const CPU: &str = r##"
<path stroke="#8da7d7" stroke-width="4.5" d="M28 10v76m13-76v76m14-76v76m13-76v76M10 28h76M10 41h76M10 55h76M10 68h76"/>
<rect x="17" y="17" width="62" height="62" rx="7" fill="#1634a3"/>
<rect x="17" y="14" width="60" height="60" rx="7" fill="#487cff"/>
<rect x="28" y="25" width="38" height="38" rx="4" fill="#ffda28"/>
<path stroke-width="2.5" d="M35 32h23m-23 6h12"/>
<circle cx="57" cy="54" r="3" fill="#fff9e6"/>
"##;

const TILE: &str = r##"
<rect x="12" y="13" width="72" height="72" rx="18" fill="#174aff"/>
<rect x="12" y="9" width="72" height="70" rx="18" fill="#ffdc46"/>
<rect x="18" y="15" width="60" height="58" rx="14" fill="#fff9e6"/>
"##;

const GLOBE: &str = r##"
<path d="M53 72v10m-9-9v9" stroke-width="4" stroke="#869ec7"/>
<ellipse cx="48" cy="83" rx="22" ry="5" fill="#ffdb30"/>
<path stroke="#ffb904" stroke-width="5" d="M70 10a39 39 0 0 1-44 64"/>
<circle cx="48" cy="42" r="32" fill="#3c70ff"/>
<g transform="rotate(25 48 42)" stroke="#fff9df" stroke-width="1.6">
<ellipse cx="48" cy="42" rx="15" ry="31"/>
<path d="M17 42h62M48 11v62M22 25q26 8 52 0M22 59q26-8 52 0"/>
</g>
<circle cx="30" cy="28" r="6" fill="#ffcc0e"/>
<circle cx="66" cy="53" r="5" fill="#ff6c30"/>
"##;
const LOCK: &str = r##"
<path d="M26 45V31a22 22 0 0 1 44 0v15H59V31a11 11 0 0 0-22 0v14Z" fill="#9ebdff"/>
<path stroke="#fff9e6" stroke-width="3" d="M30 33q0-18 17-20"/>
<rect x="17" y="37" width="65" height="46" rx="8" fill="#174aff"/>
<rect x="13" y="41" width="64" height="46" rx="8" fill="#ffce12"/>
<path fill="#101932" d="M42 66a7 7 0 1 1 6 0l2 9H40Z"/>
<path stroke="#9e570e" stroke-dasharray=".1 3" d="M57 81h14m-11-4h11m-7-4h7"/>
"##;
const SHIELD: &str = r##"
<path fill="#174aff" d="M49 7 84 20v22q0 26-35 47Q11 68 11 41V20Z"/>
<path fill="#ffdb34" d="M45 8 78 21v20q0 26-33 46Q11 67 11 41V21Z"/>
<path fill="#fff9e6" d="M45 17 70 27v14q0 19-25 36Q19 60 19 41V27Z"/>
<path stroke="#174aff" stroke-width="6" d="m31 44 10 10 18-21"/>
"##;
const FOLDER: &str = r##"
<path fill="#edaa00" d="M8 21q0-5 5-5h22l9 9h32q5 0 5 5v48H8Z"/>
<path fill="#fff9e6" d="M16 21 68 9l12 51-52 12Z"/>
<path d="m25 27 36-8m-34 15 22-5"/>
<path fill="#4679ff" d="M15 32h66v40H15Z"/>
<path fill="#ffdb34" d="m8 78 10-34q1-4 5-4h64q4 0 3 4L80 78Z"/>
<path d="M24 50h20m-22 6h13" stroke-width="2.6"/>
<path d="M50 72h24m-16-4h17m-11-4h12" stroke="#96612d" stroke-dasharray=".1 3"/>
"##;
const USER: &str = r##"
<ellipse cx="48" cy="71" rx="36" ry="16" fill="#103cc6"/>
<path fill="#447aff" d="M12 69q0-25 36-25t36 25q-36 24-72 0Z"/>
<path stroke="#a3c6ff" stroke-width="2.3" d="M19 64q2-9 12-11"/>
<circle cx="48" cy="29" r="21" fill="#ffcc16"/>
<path d="M33 24q3-9 13-10" stroke="#fff4b4" stroke-width="4"/>
<path d="m49 45 14-14m-7 12 7-7" stroke-dasharray=".2 3" stroke="#a15f00"/>
"##;

#[cfg(test)]
mod tests {
    use crate::{engine::evaluate, layout, parser::ICON_NAMES, render::svg};

    #[test]
    fn catalog_fits_in_both_themes_and_exports_as_vectors() {
        for theme in ["light", "dark"] {
            let mut source = format!("diagram style=illustrated theme={theme} {{\n");
            for (i, icon) in ICON_NAMES.iter().enumerate() {
                source.push_str(&format!(
                    "shape box n{i} \"{icon}\" icon={icon} at={},{}\n",
                    i % 6,
                    i / 6
                ));
            }
            source.push('}');
            let report = evaluate(&source);
            assert!(report.ok, "{:?}", report.errors);
            let d = &report.slides[0];
            for n in &d.nodes {
                assert_eq!(layout::text_overflow(n), (0., 0.), "{}", n.label);
                assert_eq!(layout::content_layout(n).icon_size, 88.);
            }
            let image = svg(d);
            assert_eq!(image.matches("scale(0.916667)").count(), ICON_NAMES.len());
            assert!(!image.contains("<image"));
            #[cfg(feature = "export")]
            {
                let png = crate::export::png(&image, 0.25).unwrap();
                assert!(png.starts_with(b"\x89PNG"));
                let pdf = crate::export::pdf(&[image]).unwrap();
                assert!(pdf.starts_with(b"%PDF"));
            }
        }
    }

    #[test]
    fn explicit_placement_and_other_shapes_keep_small_icons() {
        let r = evaluate(
            r#"diagram style=illustrated theme=dark gap=44 {
            shape actor a "Customer" icon=user
            shape box b "Store" icon=cloud iconPos=top-left rightOf=a
            shape cylinder c "Records" icon=database rightOf=b
            shape note d "Call first" below=a
        }"#,
        );
        assert!(r.ok, "{:?}", r.errors);
        let d = &r.slides[0];
        assert_eq!(d.gap, 44.);
        assert_eq!(layout::content_layout(&d.nodes[0]).icon_size, 88.);
        assert_eq!(layout::content_layout(&d.nodes[1]).icon_size, 20.);
        assert_eq!(layout::content_layout(&d.nodes[2]).icon_size, 20.);
        let image = svg(d);
        let note = image
            .split("data-node=\"d\"")
            .nth(1)
            .unwrap()
            .split("</g>")
            .next()
            .unwrap();
        assert!(note.contains("fill=\"#000000\""));
    }
    #[test]
    fn illustrated_deck_uses_one_scale_and_preserves_opaque_glyphs() {
        let r = evaluate(
            r#"diagram style=illustrated theme=" dark " {
          slide "One" {
            shape box a "Docker" icon=docker
          }
          slide "More" {
            shape box a "Docker" icon=docker
            shape box b "K8s" icon=k8s below=a
            shape box c "API" icon=api below=b
          }
        }"#,
        );
        assert!(r.ok, "{:?}", r.errors);
        let scale = r.slides[0].deck_scale.unwrap();
        assert!(scale > 0. && scale < 2.);
        assert_eq!(r.slides[1].deck_scale, Some(scale));
        for d in &r.slides {
            assert_eq!(d.nodes[0].props["stroke"], "#455981");
            assert!(svg(d).contains(r#"<g stroke="none"><g transform="#));
        }
    }

    #[test]
    fn illustrated_wide_cards_and_unboxed_actors_keep_legible_labels() {
        let r = evaluate(
            r##"diagram style=illustrated {
            shape actor a "User" fill="#111111"
            shape box b "This label is about 710px wide so it easily fits inside an 800px wide card with 45px margin each side" icon=server w=800 h=160 rightOf=a
        }"##,
        );
        assert!(r.ok, "{:?}", r.errors);
        let d = &r.slides[0];
        let cl = layout::content_layout(&d.nodes[1]);
        assert_eq!(cl.font_size, 16.);
        assert_eq!(cl.writable_w, 786.5);
        let drawing = svg(d);
        let label = drawing
            .split(">User</text>")
            .next()
            .unwrap()
            .rsplit("<text ")
            .next()
            .unwrap();
        assert!(label.contains("fill=\"#101932\""));
    }
}
