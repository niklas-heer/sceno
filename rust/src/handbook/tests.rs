use super::data::{handbook, sorted_icons};
use super::docs::{TOPICS, go_json, render};
use super::init::source;
use sceno_rs::parser::{ALL_SHAPES, ICON_NAMES, is_known_kind, normalize_kind};
use serde_json::Value;
use std::collections::BTreeSet;

#[test]
fn data_file_parses_and_lists_every_topic() {
    let h = handbook();
    let described: BTreeSet<&str> = h.catalog.topics.keys().map(String::as_str).collect();
    let listed: BTreeSet<&str> = TOPICS.iter().copied().collect();
    assert_eq!(described, listed);
}

#[test]
fn every_topic_renders_markdown_and_json() {
    for topic in TOPICS {
        let text = render(topic, false, "9.9.9").unwrap();
        assert!(text.ends_with('\n'), "{topic} text ends with a newline");
        let json = render(topic, true, "9.9.9").unwrap();
        let value: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["tool"], "sceno", "{topic}");
        assert_eq!(value["version"], "9.9.9", "{topic}");
        assert!(!json.contains('<') && !json.contains('>') && !json.contains('&'));
    }
}

#[test]
fn topics_are_case_insensitive_and_unknown_topics_fail() {
    assert_eq!(
        render(" GUIDE ", true, "1").unwrap(),
        render("guide", true, "1").unwrap()
    );
    let err = render("bogus", false, "1").unwrap_err();
    assert_eq!(
        err,
        "unknown docs topic \"bogus\" — run sceno docs for topics"
    );
}

#[test]
fn json_escapes_html_like_go() {
    assert_eq!(go_json("a<b>&c"), "\"a\\u003cb\\u003e\\u0026c\"\n");
}

#[test]
fn icon_catalog_matches_parser_icons() {
    let catalog: BTreeSet<&str> = handbook()
        .icons
        .catalog
        .iter()
        .map(|e| e.id.as_str())
        .collect();
    let parser: BTreeSet<&str> = ICON_NAMES.iter().copied().collect();
    assert_eq!(catalog, parser);
    assert_eq!(sorted_icons().len(), ICON_NAMES.len());
}

#[test]
fn shape_catalog_names_parser_shapes() {
    let h = handbook();
    let mut documented = BTreeSet::new();
    for e in &h.shapes.catalog {
        for name in std::iter::once(&e.kind).chain(&e.aliases) {
            assert!(is_known_kind(name), "{name} is a parser shape");
            documented.insert(normalize_kind(name));
        }
    }
    for shape in ALL_SHAPES {
        assert!(
            documented.contains(&normalize_kind(shape)),
            "{shape} is documented"
        );
    }
    for e in &h.icons.catalog {
        for shape in &e.suggested_shapes {
            assert!(is_known_kind(shape), "{} suggests {shape}", e.id);
        }
    }
}

#[test]
fn every_error_code_has_a_severity() {
    for (code, doc) in &handbook().error_codes {
        assert!(
            matches!(
                doc.severity.as_str(),
                "error" | "warning" | "hint" | "error or warning"
            ),
            "{code}"
        );
        assert!(!doc.meaning.is_empty() && !doc.fix.is_empty(), "{code}");
    }
}

#[test]
fn templates_and_examples_are_valid_diagrams() {
    let h = handbook();
    assert_eq!(h.templates[0].name, "service-architecture");
    for t in &h.templates {
        let src = source(&t.name).unwrap();
        let report = sceno_rs::engine::evaluate(src);
        assert!(report.ok, "{}: {:?}", t.name, report.errors);
        assert!(
            report.visual_score >= 80,
            "{} scores {}",
            t.name,
            report.visual_score
        );
    }
    let examples = [
        h.guide.spec_minimal.as_str(),
        h.guide.spec_slides.as_str(),
        h.spec.example.as_str(),
    ];
    for example in examples {
        let report = sceno_rs::engine::evaluate(example);
        assert!(report.ok, "{example}: {:?}", report.errors);
    }
    assert_eq!(source("").unwrap(), source("default").unwrap());
    assert_eq!(
        source(" request-flow ").unwrap(),
        source("request-flow").unwrap()
    );
    assert_eq!(
        source("nope").unwrap_err(),
        "unknown template \"nope\"; choose service-architecture, deployment-pipeline, request-flow, or presentation"
    );
}

#[test]
fn derived_stack_model_matches_plane_catalog() {
    let h = handbook();
    assert_eq!(
        h.stack_model(),
        "Diagrams are validated as stacked 2D planes: background → lanes → structure → edges → annotations → nodes → labels → chrome. Collision and routing checks project onto reduced planes."
    );
}
