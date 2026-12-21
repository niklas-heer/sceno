use super::*;
use std::path::{Path, PathBuf};

fn wrap(body: &str) -> String {
    format!("diagram title=\"T\" {{\n{body}\n}}\n")
}

fn ok(src: &str) -> Vec<Diagram> {
    match parse(src) {
        Ok(d) => d,
        Err(issues) => panic!("source:\n{src}\nunexpected issues: {issues:#?}"),
    }
}

fn err(src: &str) -> Vec<Issue> {
    match parse(src) {
        Ok(d) => panic!("source:\n{src}\nunexpectedly parsed: {d:#?}"),
        Err(issues) => issues,
    }
}

fn assert_error(src: &str, want: &str) -> Issue {
    let issues = err(src);
    issues
        .iter()
        .find(|i| i.message.contains(want))
        .cloned()
        .unwrap_or_else(|| panic!("source:\n{src}\nwant {want:?}, got {issues:#?}"))
}

fn corpus_files() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    let mut dirs = vec![
        root.join("examples"),
        root.join("rust/handbook/templates"),
        root.join("rust/examples"),
        root.join("website/scenes"),
    ];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("corpus directory") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "kdl") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

#[test]
fn whole_corpus_parses() {
    let files = corpus_files();
    assert!(files.len() >= 29, "corpus: {files:?}");
    for file in files {
        let source = std::fs::read_to_string(&file).expect("read corpus file");
        let diagrams =
            parse(&source).unwrap_or_else(|issues| panic!("{}: {issues:#?}", file.display()));
        assert!(!diagrams.is_empty(), "{}", file.display());
        for d in &diagrams {
            assert!(matches!(d.theme.as_str(), "light" | "dark"));
            assert!(matches!(d.aspect.as_str(), "" | "16x9" | "4x3"));
            assert!(matches!(d.layout.as_str(), "auto" | "hybrid" | "free"));
            assert!(d.gap > 0.0 && d.padding > 0.0);
            for n in &d.nodes {
                assert!(is_known_kind(&n.kind) && normalize_kind(&n.kind) == n.kind);
                assert!(n.line > 0 && n.column >= 0 && n.row >= 0);
                assert_eq!(
                    source.lines().nth(n.line - 1).map(|l| l.contains(&n.id)),
                    Some(true)
                );
            }
            for e in &d.edges {
                assert!(e.line > 0);
            }
        }
    }
}

#[test]
fn callout_aliases_keep_their_default_accents() {
    let diagrams = ok(include_str!("../../tests/fixtures/info-shapes.kdl"));
    let nodes = &diagrams[0].nodes;
    assert_eq!(nodes.len(), 3);
    for (node, (id, accent)) in
        nodes
            .iter()
            .zip([("info", "#3b82f6"), ("warn", "#f59e0b"), ("tip", "#10b981")])
    {
        assert_eq!(node.id, id);
        assert_eq!(node.kind, "infobox");
        assert_eq!(node.props["accent"], accent);
    }
}

#[test]
fn slides_become_diagrams_with_shared_settings() {
    let src = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/slides-dark.kdl"),
    )
    .unwrap();
    let diagrams = ok(&src);
    assert_eq!(diagrams.len(), 2);
    let [trigger, code] = &diagrams[..] else {
        unreachable!()
    };
    assert_eq!(trigger.title, "Trigger");
    assert_eq!(code.title, "Example code");
    for d in &diagrams {
        assert_eq!((d.theme.as_str(), d.aspect.as_str()), ("dark", "16x9"));
        assert_eq!((d.gap, d.padding), (32.0, 24.0));
        assert_eq!(d.props["style"], "polished");
    }
    assert_eq!(trigger.nodes.len(), 2);
    assert_eq!(trigger.nodes[0].line, 5);
    assert_eq!((trigger.nodes[1].column, trigger.nodes[1].row), (1, 1));
    assert_eq!(trigger.edges[0].line, 7);
    let pulumi = &code.nodes[0];
    assert_eq!(pulumi.kind, "code");
    assert_eq!(pulumi.props["lang"], "go");
    assert!(pulumi.props["source"].starts_with("package main\n\nimport \"github.com"));
    let tip = &code.nodes[1];
    assert_eq!(tip.kind, "infobox");
    assert_eq!(tip.subtitle, "Validated before apply");
    assert_eq!(tip.props["accent"], "#a78bfa");
    assert_eq!(tip.props["w"], "240");
}

#[test]
fn multi_slide_decks_default_to_16x9_and_inherit_titles() {
    let d = ok(
        "diagram title=\"Deck\" {\nslide \"A\" {\nshape a \"A\"\n}\nslide {\nshape b \"B\"\n}\n}",
    );
    assert_eq!(d.len(), 2);
    assert_eq!(d[0].aspect, "16x9");
    assert_eq!(d[1].title, "Slide");
    let single = ok("diagram {\nslide \"Only\" {\nshape a \"A\"\n}\n}");
    assert_eq!(single[0].aspect, "");
    assert_eq!(single[0].theme, "light");
}

#[test]
fn author_props_are_kept_and_aliases_canonicalized() {
    let d = ok(&wrap(
        "shape database db \"DB\" at=2,3 iconPos=middle icon=database overlap=allow fontSize=\"16\"\n\
         shape tip t \"Tip\" rightOf=db\n\
         shape box solo \"Solo\" row=4\n\
         code snippet \"line1\\nline2\"\n\
         edge db -> t \"reads\" fromSide=right dashed=\"true\" color=red",
    ));
    let [db, tip, solo, snippet] = &d[0].nodes[..] else {
        panic!("{:#?}", d[0].nodes)
    };
    assert_eq!(db.kind, "cylinder");
    assert_eq!((db.column, db.row), (2, 3));
    assert_eq!(db.props["at"], "2,3");
    assert_eq!(db.props["iconPos"], "center");
    assert_eq!(db.props["overlap"], "allow");
    assert_eq!(db.props["allowOverlap"], "true");
    assert_eq!(db.props["fontSize"], "16");
    assert_eq!(db.props["stroke"], "#e2e8f0");
    assert_eq!(tip.kind, "infobox");
    assert_eq!(tip.props["rightOf"], "db");
    assert_eq!(tip.props["accent"], "#10b981");
    assert_eq!(tip.props["fontSize"], "14");
    assert_eq!((tip.column, tip.row), (0, 0));
    assert_eq!((solo.column, solo.row), (0, 4));
    assert_eq!(snippet.kind, "code");
    assert_eq!(snippet.props["source"], "line1\nline2");
    let edge = &d[0].edges[0];
    assert_eq!((edge.from.as_str(), edge.to.as_str()), ("db", "t"));
    assert_eq!(edge.label, "reads");
    assert_eq!(edge.props["fromSide"], "right");
    assert_eq!(edge.props["dashed"], "true");
    assert_eq!(edge.props["color"], "red");
    assert_eq!(edge.line, 6);
}

#[test]
fn diagram_props_and_theme_variables() {
    let d = ok(
        "diagram theme=Dark bg=\"#000\" fg=white var.grid=\"#111\" slide=4x3 layout=hybrid {\n  shape a \"A\" x=1 y=2\n}",
    );
    let d = &d[0];
    assert_eq!(d.theme, "dark");
    assert_eq!(d.aspect, "4x3");
    assert_eq!(d.layout, "hybrid");
    assert_eq!(d.props["bg"], "#000");
    assert_eq!(d.props["var.background"], "#000");
    assert_eq!(d.props["var.foreground"], "white");
    assert_eq!(d.props["var.grid"], "#111");
    let t = ok("diagram background=transparent {\nshape a \"A\"\n}");
    assert_eq!(t[0].props["transparent"], "true");
    assert!(!t[0].props.contains_key("var.background"));
}

#[test]
fn lenient_value_forms_stay_valid() {
    for src in [
        "shape box a \"A\" at=0,0\nshape box b \"B\" at=1,0\nedge a -> b",
        "diagram title=\"T\"\n{\n  shape box a \"A\" at=0,0\n}\n",
        "diagram gap=\"32\" {\n  shape box a \"A\" at=2 w=\"120\" layer=1.0 overlap=allow\n  shape box b \"B\" at=0,1\n  edge a -> b dashed=\"true\" fromSide=auto\n}",
        "diagram {\n  theme dark\n  gap 40\n  padding 24\n  layout auto\n  shape box a \"A\" icon=api iconPos=middle\n}",
        "shape box a \"A\" // trailing comment with \"quotes\"\nshape b \"http://x//y\"",
    ] {
        ok(src);
    }
    let d =
        ok("diagram gap=\"32\" {\n  shape box a \"A\" at=2 w=\"120\" layer=1.0 overlap=allow\n}");
    assert_eq!(d[0].gap, 32.0);
    assert_eq!((d[0].nodes[0].column, d[0].nodes[0].row), (1, 0));
    let d = ok("diagram {\n  theme dark\n  gap 40\n  padding 24\n  shape a \"A\"\n}");
    assert_eq!(
        (d[0].theme.as_str(), d[0].gap, d[0].padding),
        ("dark", 40.0, 24.0)
    );
    let fragment = ok("shape a \"A\"\nshape b \"B\"\nedge a -> b");
    assert_eq!((fragment[0].gap, fragment[0].padding), (28.0, 20.0));
    assert_eq!(fragment[0].layout, "auto");
}

#[test]
fn repeated_properties_resolve_in_source_order() {
    let d = ok(
        "diagram {\n  shape box a \"A\" layer=3 at=0,1 row=2\n  shape box c \"C\" kind=cylinder shape=cloud at=2,0\n}",
    );
    assert_eq!((d[0].nodes[0].column, d[0].nodes[0].row), (0, 2));
    assert_eq!(d[0].nodes[1].kind, "cloud");
}

#[test]
fn malformed_source_is_reported() {
    let cases = [
        ("layuot=free", "unknown diagram property \"layuot\""),
        (
            "shape box a \"A\" stoke=red",
            "unknown shape property \"stoke\"",
        ),
        (
            "edge a -> b lable=\"Data\"",
            "unknown edge property \"lable\"",
        ),
        ("transparent=maybe", "transparent must be true or false"),
        (
            "shape box a \"A\" at=1.5,0",
            "at must be LAYER,ROW with integers",
        ),
        ("shape box a \"A\" at=one,two", "at must be LAYER,ROW"),
        ("shape box a \"A\" at=1,2,3", "at must be LAYER,ROW"),
        (
            "shape box a \"A\" layer=1.7",
            "layer must be an integer from 0 through 10000",
        ),
        ("shape box a \"A\" row=top", "row must be an integer"),
        (
            "shape note a \"A\" x=abc y=10",
            "x must be a number, got \"abc\"",
        ),
        ("shape box a \"A\" at=0,0 w=wide", "w must be a number"),
        (
            "shape box a \"A\" at=0,0 fontSize=true",
            "fontSize must be a number, got true",
        ),
        (
            "shape box a \"A\" at=0,0 dx=1e400",
            "dx must be a finite number",
        ),
        ("gap=wide", "gap must be a number"),
        ("padding=1e400", "padding must be a finite number"),
        (
            "shape blob b \"B\" at=0,0",
            "unknown shape kind \"blob\" before id \"b\"",
        ),
        (
            "shape box a \"A\" \"second\" at=0,0",
            "unexpected string \"second\"",
        ),
        (
            "shape box a \"A\" at=0,0 icon=api iconPos=middle-ish",
            "iconPos must be one of top-left",
        ),
        (
            "shape box a \"A\" at=0,0 overlap=sometimes",
            "overlap must be allow, true, or false",
        ),
        (
            "shape box a \"A\" at=0,0\nshape box b \"B\" at=1,0\nshape box c \"C\" at=2,0\nedge a -> b -> c",
            "unexpected \"c\"; write one edge statement per connection",
        ),
        (
            "shape box a \"A\"\nshape box b \"B\"\nedge a -> b \"x\" \"y\"",
            "unexpected second label",
        ),
        (
            "shape box a \"A\"\nshape box b \"B\"\nedge a -> b dashed=maybe",
            "dashed must be true or false",
        ),
        (
            "shape box a \"A\"\nshape box b \"B\"\nedge a -> b fromSide=up",
            "fromSide \"up\" is not a side",
        ),
        (
            "shape box a \"A\" at=0,0\nshpe box b \"B\" at=1,0",
            "unknown statement \"shpe\"",
        ),
        (
            "shape box a \"A\" at=0,0\n\"orphan\"",
            "unexpected string \"orphan\" at start of statement",
        ),
        (
            "shape lane l \"L\" at=0,0 {\nshape box a \"A\" parent=l\n}",
            "unsupported block",
        ),
        ("style=fancy\nshape box a \"A\"", "unknown style \"fancy\""),
        (
            "slide=21x9\nshape box a \"A\"",
            "unknown slide aspect \"21x9\"",
        ),
        (
            "theme=purple\nshape box a \"A\"",
            "unknown theme \"purple\"",
        ),
        ("layout=grid\nshape box a \"A\"", "unknown layout \"grid\""),
        ("shape a \"bad \\q escape\"", "invalid escape \\q"),
        ("shape a \"unterminated", "unterminated quoted string"),
        (
            "shape box a \"A\" fill=\"red;stroke:blue\"",
            "invalid color \"red;stroke:blue\" for fill on shape \"a\"",
        ),
        (
            "bg=\"url(#x)\"\nshape a \"A\"",
            "invalid color \"url(#x)\" for theme property \"background\"",
        ),
        (
            "shape a \"A\"\nshape b \"B\"\nedge a -> b color=nope",
            "invalid color \"nope\" for color on edge",
        ),
        (
            "shape a \"A\" icon=rocket",
            "unknown icon \"rocket\" on node \"a\"",
        ),
        (
            "shape a \"A\" kind=blob",
            "unknown shape \"blob\" on node \"a\"",
        ),
        ("shape a \"A\"\nshape a \"B\"", "duplicate node id \"a\""),
        ("shape a \"A\" x=5", "node \"a\" must set x and y together"),
        (
            "code c lang=go",
            "code block \"c\" needs source= or multiline body",
        ),
        (
            "shape lane l \"L\" parent=l",
            "node \"l\" cannot be its own parent",
        ),
        (
            "shape a \"A\" parent=nowhere",
            "node \"a\" parent \"nowhere\" not found",
        ),
        (
            "shape b \"B\"\nshape a \"A\" parent=b",
            "parent \"b\" is not a lane, frame, or container",
        ),
        (
            "shape a \"A\"\nedge a -> ghost",
            "edge references unknown node \"ghost\"",
        ),
        ("edge a -> b", "edge references unknown node \"a\""),
        ("title \"Nothing\"", "diagram has no shapes"),
        (
            "shape a \"A\" x=1e7 y=0",
            "node \"a\" x must be a finite number",
        ),
        (
            "shape a \"A\" at=10001,0",
            "grid coordinates must be between 0 and 10000",
        ),
        ("gap", "gap needs a value, e.g. gap 32"),
        ("slide \"S\"", "slide needs its block on the same line"),
        ("edge a", "edge needs from and to"),
        ("shape \"Label\"", "shape missing id"),
        ("shape 5 \"Five\"", "shape: unexpected number 5"),
        ("diagram \"T\"", "diagram: unexpected string \"T\""),
    ];
    for (body, want) in cases {
        let issue = assert_error(&wrap(body), want);
        assert!(!issue.fix.is_empty(), "{want}: missing fix");
        assert!(!issue.warning);
    }
}

#[test]
fn issues_carry_lines_codes_and_nodes() {
    let i = assert_error(&wrap("shape a \"A\"\nshape b \"B\" stoke=red"), "stoke");
    assert_eq!((i.code.as_str(), i.line), ("parse_error", 3));
    assert!(i.message.starts_with("shape \"b\": "));
    assert!(i.fix.starts_with("Fix KDL syntax"));

    let i = assert_error(&wrap("shape a \"A\"\nedge a -> ghost"), "ghost");
    assert_eq!((i.code.as_str(), i.line), ("missing_node", 3));
    assert_eq!(i.nodes, ["a", "ghost"]);

    let i = assert_error(&wrap("shape a \"A\" icon=nope"), "icon");
    assert_eq!(i.code, "unknown_icon");

    let i = assert_error(&wrap("shape a \"A\" fill=nope"), "invalid color");
    assert!(i.fix.starts_with("Replace the value with a color literal"));
    assert_eq!(i.nodes, ["a"]);
}

#[test]
fn unbalanced_braces_are_reported() {
    for (src, want) in [
        (
            "diagram title=\"T\" {\n  shape box a \"A\"\n",
            "unclosed block",
        ),
        (
            "diagram title=\"T\" {\n  shape box a \"A\"\n}\n}\n",
            "unmatched",
        ),
        ("shape box a \"A\"\n}\n", "unmatched"),
        (
            "diagram {\nslide \"A\" {\nslide \"B\" {\n}\n}\n}",
            "cannot be nested",
        ),
        ("diagram {\ndiagram {\n}\n}", "cannot be nested"),
    ] {
        assert_error(src, want);
    }
    let deep = "{\n".repeat(MAX_BLOCK_DEPTH + 1);
    assert_error(&deep, "nest deeper");
}

#[test]
fn slide_errors_carry_slide_index() {
    let i = assert_error(
        "diagram {\nslide \"A\" {\nshape a \"A\"\n}\nslide \"B\" {\nshape b \"B\" bogus=1\n}\n}",
        "slide 2: shape \"b\": unknown shape property \"bogus\"",
    );
    assert_eq!((i.slide_index, i.line), (2, 6));

    let i = assert_error(
        "diagram {\nslide \"A\" {\nshape a \"A\"\n}\nslide \"B\" {\nshape b \"B\" rightOf=a\n}\n}",
        "does not exist on this slide",
    );
    assert_eq!((i.code.as_str(), i.slide_index), ("missing_node", 2));

    let i = assert_error(
        "diagram {\nslide \"\" {\nshape a \"A\"\n}\n}",
        "slide missing title",
    );
    assert_eq!(i.slide_index, 1);

    assert_error(
        "diagram {\nshape stray \"S\"\nslide \"A\" {\nshape a \"A\"\n}\n}",
        "outside every slide block",
    );
}

#[test]
fn relative_placement_checks() {
    assert_error(
        &wrap("shape a \"A\" rightOf=\"\""),
        "rightOf needs a shape ID",
    );
    assert_error(
        &wrap("shape a \"A\"\nshape b \"B\" rightOf=a below=a"),
        "choose one placement direction, got rightOf and below",
    );
    let i = assert_error(
        &wrap("shape a \"A\"\nshape b \"B\" rightOf=a at=1,0"),
        "choose either rightOf=a or coordinates (at)",
    );
    assert_eq!(i.nodes, ["b"]);
    assert!(i.fix.starts_with("Remove the coordinate properties (at)"));
    assert_error(
        "diagram layout=free {\nshape a \"A\" x=0 y=0\nshape b \"B\" rightOf=a\n}",
        "uses rightOf in free layout",
    );
    assert_error(
        "diagram layout=hybrid {\nshape a \"A\" x=0 y=0\nshape b \"B\" rightOf=a\n}",
        "both shapes need grid positions",
    );
    assert_error(
        &wrap("shape lane l \"L\"\nshape a \"A\" parent=l\nshape b \"B\" rightOf=l"),
        "both shapes need grid positions",
    );
    let i = assert_error(
        &wrap(
            "shape a \"A\" rightOf=c\nshape b \"B\" rightOf=a\nshape c \"C\" rightOf=b\nshape d \"D\" below=a",
        ),
        "relative placement cycle: a -> c -> b -> a",
    );
    assert_eq!(i.code, "layout_error");
    assert_eq!(
        err(&wrap(
            "shape a \"A\" rightOf=b\nshape b \"B\" rightOf=a\nshape x \"X\" near=a"
        ))
        .len(),
        1
    );
    ok(&wrap(
        "shape a \"A\"\nshape b \"B\" rightOf=a\nshape c \"C\" below=b",
    ));
}

#[test]
fn parent_cycles_and_free_layout_positions() {
    let issues = err(&wrap(
        "shape lane a \"A\" parent=b\nshape lane b \"B\" parent=a\nshape box c \"C\" parent=a",
    ));
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.message.starts_with("parent cycle"))
            .count(),
        1
    );
    let i = assert_error(
        "diagram layout=free {\nshape a \"A\"\n}",
        "missing x/y (layout: free)",
    );
    assert_eq!(i.code, "missing_position");
    ok("diagram layout=free {\nshape a \"A\" x=10 y=20\n}");
}

#[test]
fn untrusted_input_is_bounded() {
    let huge = "a".repeat(MAX_SOURCE_BYTES + 1);
    assert_error(&huge, "the limit is");
    let many = "shape a \"A\" shape b \"B\"\n".repeat(MAX_STATEMENTS / 2 + 1);
    assert_error(&many, "too many shapes and edges");
    // A long acyclic parent chain stays linear and valid.
    let mut chain = String::from("shape lane n0 \"N\"\n");
    for i in 1..2000 {
        chain.push_str(&format!("shape lane n{i} \"N\" parent=n{}\n", i - 1));
    }
    ok(&chain);
    // Arbitrary bytes never panic.
    for src in [
        "\u{0}\u{1}\"\\",
        "shape \u{feff} \"é\" at=-0,9e999",
        "edge -> -> ->",
        "shape a \"A\" at=,",
        "=",
        "x=",
        "\"",
        "{ }",
        "}{",
        "shape a \"A\" at=nan",
        "shape a \"A\" at=inf,0",
        "diagram { slide \"x\" {} }",
    ] {
        let _ = parse(src);
    }
}

#[test]
fn infinite_grid_values_clamp_into_validation() {
    assert_error(
        &wrap("shape a \"A\" at=inf,0"),
        "grid coordinates must be between",
    );
    assert_error(
        &wrap("shape a \"A\" row=-1"),
        "grid coordinates must be between",
    );
    assert_error(&wrap("shape a \"A\" at=nan"), "at must be LAYER,ROW");
}

#[test]
fn numbers_follow_go_parse_float() {
    use super::lexer::parse_number;
    for (text, want) in [
        ("1_00", 100.0),
        ("-1_000.5", -1000.5),
        ("1.5_0", 1.5),
        ("1e1_0", 1e10),
        ("0x10p0", 16.0),
        ("0x1p4", 16.0),
        ("0x_1p-2", 0.25),
        ("0x1.8p1", 3.0),
        ("+2", 2.0),
        (".5", 0.5),
        ("1.", 1.0),
        ("Inf", f64::INFINITY),
        ("-infinity", f64::NEG_INFINITY),
    ] {
        assert_eq!(parse_number(text), Some(want), "{text}");
    }
    assert!(parse_number("NaN").is_some_and(f64::is_nan));
    for text in [
        "_1", "1_", "1__0", "1_.5", "1._5", "1e_1", "0x10", "0x", "0b1", "+-1", "+nan", "1_e5", "",
        "-", "1e", "1.2.3", "infinit", "0x1p",
    ] {
        assert_eq!(parse_number(text), None, "{text}");
    }
}

#[test]
fn underscore_numbers_reach_layout_props() {
    let d = ok(&wrap(
        "shape a \"A\" w=1_20 h=\"6_0\" layer=1_0 row=0_2 fontSize=1_6\nshape b \"B\" x=1_00 y=0x1p4",
    ));
    let (a, b) = (&d[0].nodes[0], &d[0].nodes[1]);
    assert_eq!((a.column, a.row), (10, 2));
    assert_eq!(a.props["w"], "120");
    assert_eq!(a.props["h"], "60");
    assert_eq!(a.props["layer"], "10");
    assert_eq!(a.props["row"], "2");
    assert_eq!(a.props["fontSize"], "16");
    assert_eq!(
        (b.props["x"].as_str(), b.props["y"].as_str()),
        ("100", "16")
    );
    // Ordinary spellings stay verbatim.
    let d = ok(&wrap("shape a \"A\" at=1,0 w=120.0 layer=1.0"));
    assert_eq!(d[0].nodes[0].props["at"], "1,0");
    assert_eq!(d[0].nodes[0].props["w"], "120.0");
    assert_eq!(d[0].nodes[0].props["layer"], "1.0");
}

#[test]
fn later_grid_keys_keep_resolved_zero_slots() {
    let d = ok(&wrap(
        "shape a \"A\" at=2,1 layer=0 row=0\nshape b \"B\" layer=2 col=0\nshape c \"C\" at=3 column=0\nshape d \"D\" row=4 at=1,0",
    ));
    let slot = |i: usize| {
        let n = &d[0].nodes[i];
        (n.column, n.row)
    };
    assert_eq!(slot(0), (0, 0));
    assert_eq!(d[0].nodes[0].props["at"], "0,0");
    assert_eq!(slot(1), (0, 0));
    assert_eq!(d[0].nodes[1].props["layer"], "0");
    assert_eq!(slot(2), (0, 0));
    assert_eq!(d[0].nodes[2].props["at"], "0");
    assert_eq!(slot(3), (1, 0));
    assert_eq!(d[0].nodes[3].props["row"], "0");
}

#[test]
fn resolved_zero_slots_survive_layout() {
    let src = wrap(
        "shape a \"A\" at=2,1 layer=0 row=0\nshape b \"B\" layer=2 col=0 row=1\nshape c \"C\" at=0,0\nedge b -> c",
    );
    let mut d = ok(&src).remove(0);
    let issues = crate::layout::place(&mut d);
    assert!(issues.is_empty(), "{issues:#?}");
    let col = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap().column;
    // All three sit in column 0: the explicit `at=0,0` beats c's edge rank 1.
    assert_eq!((col("a"), col("b"), col("c")), (0, 0, 0));
    let x = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap().rect.x;
    assert_eq!(x("a"), x("b"));
    assert_eq!(x("a"), x("c"));
}

#[test]
fn theme_aliases_resolve_in_source_order() {
    let props = |head: &str| {
        ok(&format!("diagram {head} {{\nshape a \"A\"\n}}"))[0]
            .props
            .clone()
    };
    let p = props("var.bg=\"#111111\" background=\"#222222\"");
    assert_eq!(p["var.background"], "#222222");
    assert!(!p.contains_key("var.bg"));
    let p = props("background=\"#222222\" var.bg=\"#111111\"");
    assert_eq!(p["var.background"], "#111111");
    let p = props("var.canvas=\"#111111\" bg=\"#222222\"");
    assert_eq!(p["var.background"], "#222222");
    assert!(!p.contains_key("var.canvas"));
    let p = props("bg=\"#222222\" var.canvas=\"#111111\"");
    assert_eq!(p["var.background"], "#111111");
    let p = props("var.text=\"#111111\" foreground=\"#222222\"");
    assert_eq!(p["var.foreground"], "#222222");
    assert!(!p.contains_key("var.text"));
    let p = props("foreground=\"#222222\" var.fg=\"#111111\"");
    assert_eq!(p["var.foreground"], "#111111");
    let p = props("var.FG=\"#111111\" fg=\"#222222\" var.Edge=red");
    assert_eq!(p["var.foreground"], "#222222");
    assert_eq!(p["var.edge"], "red");
    // An empty background never clears a color.
    let p = props("var.bg=\"#111111\" bg=\"\"");
    assert_eq!(p["var.background"], "#111111");

    let p = props("bg=transparent transparent=false");
    assert_eq!(p["transparent"], "false");
    assert!(!p.contains_key("bg"));
    let p = props("transparent=false bg=transparent");
    assert_eq!(p["transparent"], "true");
    // As in Go, a later color does not turn transparency off.
    let p = props("background=transparent background=\"#ffffff\"");
    assert_eq!(p["transparent"], "true");
    assert_eq!(p["var.background"], "#ffffff");
}

#[test]
fn slide_captions_are_optional_and_decoded_by_the_lexer() {
    let d = ok(concat!(
        "diagram title=\"Deck\" {\n",
        "slide \"A \\\"one\\\" <b>\" caption=\"Line \\\"1\\\"\\n& <i>'two'</i>\" {\nshape a \"A\"\n}\n",
        "slide \"B\" {\nshape b \"B\"\n}\n",
        "slide caption=\"Untitled\" {\nshape c \"C\"\n}\n",
        "}",
    ));
    assert_eq!(d[0].title, "A \"one\" <b>");
    assert_eq!(d[0].props["caption"], "Line \"1\"\n& <i>'two'</i>");
    assert!(
        !d[1].props.contains_key("caption"),
        "omitted unless authored"
    );
    assert_eq!(
        (d[2].title.as_str(), d[2].props["caption"].as_str()),
        ("Slide", "Untitled")
    );
    let plain = ok("diagram {\nslide \"Only\" {\nshape a \"A\"\n}\n}");
    assert!(!plain[0].props.contains_key("caption"));
}

#[test]
fn slide_captions_leave_layout_and_svg_unchanged() {
    let with = ok(
        "diagram {\nslide \"S\" caption=\"Why it matters\" {\nshape a \"A\"\nshape b \"B\" rightOf=a\nedge a -> b\n}\n}",
    );
    let without =
        ok("diagram {\nslide \"S\" {\nshape a \"A\"\nshape b \"B\" rightOf=a\nedge a -> b\n}\n}");
    let mut stripped = with[0].clone();
    stripped.props.remove("caption");
    assert_eq!(stripped, without[0]);
    let svgs = |src: &str| crate::engine::evaluate(src).svgs();
    let src = "diagram {\nslide \"S\" caption=\"Why\" {\nshape a \"A\"\n}\nslide \"T\" {\nshape b \"B\"\n}\n}";
    assert_eq!(svgs(src), svgs(&src.replace(" caption=\"Why\"", "")));
}

#[test]
fn slide_meters_store_label_and_bounds_as_strings() {
    let d = ok(concat!(
        "diagram {\n",
        "slide \"Worker offline\" caption=\"c\" meter=\"Queued jobs\" start=0 end=1000000000 {\nshape a \"A\"\n}\n",
        "slide \"Plain\" {\nshape b \"B\"\n}\n",
        "}",
    ));
    assert_eq!(d[0].props["meter"], "Queued jobs");
    assert_eq!(d[0].props["start"], "0");
    assert_eq!(d[0].props["end"], "1000000000");
    assert_eq!(d[0].props["caption"], "c");
    for key in ["meter", "start", "end", "durationMs"] {
        assert!(
            !d[1].props.contains_key(key),
            "{key} omitted unless authored"
        );
    }
}

#[test]
fn slide_meter_duration_is_optional_and_bounded() {
    let d = ok(concat!(
        "diagram {\n",
        "slide \"Fast\" meter=\"Jobs\" start=0 end=1200 durationMs=100 {\nshape a \"A\"\n}\n",
        "slide \"Slow\" meter=\"Jobs\" start=0 end=1200 durationMs=6000 {\nshape b \"B\"\n}\n",
        "slide \"Default\" meter=\"Jobs\" start=0 end=1200 {\nshape c \"C\"\n}\n",
        "}",
    ));
    assert_eq!(d[0].props["durationMs"], "100");
    assert_eq!(d[1].props["durationMs"], "6000");
    assert!(!d[2].props.contains_key("durationMs"));
    assert_eq!(d[2].props["end"], "1200");
}

#[test]
fn unknown_slide_header_properties_are_rejected() {
    let issues = err("diagram {\nslide \"S\" capton=\"typo\" {\nshape a \"A\"\n}\n}");
    let message = &issues[0].message;
    assert!(
        message.contains("unknown slide property \"capton\""),
        "{issues:#?}"
    );
    for key in ["title", "caption", "meter", "start", "end", "durationMs"] {
        assert!(message.contains(key), "{key} listed: {message}");
    }
    assert_eq!(issues[0].line, 2);
    let d = ok("diagram {\nslide title=\"Named\" caption=\"c\" {\nshape a \"A\"\n}\n}");
    assert_eq!(d[0].title, "Named");
    assert_eq!(d[0].props["caption"], "c");
}

#[test]
fn invalid_slide_meters_are_syntax_errors() {
    let cases = [
        ("meter=\"\" start=0 end=1", "nonblank label"),
        ("meter=\"  \" start=0 end=1", "nonblank label"),
        ("meter=\"Jobs\" end=1", "needs start=N"),
        ("meter=\"Jobs\" start=0", "needs end=N"),
        ("meter=\"Jobs\" start=-1 end=1", "start="),
        ("meter=\"Jobs\" start=0 end=1.5", "end="),
        ("meter=\"Jobs\" start=0 end=1000000001", "end="),
        ("meter=\"Jobs\" start=\"ten\" end=1", "start="),
        ("start=0 end=1", "needs meter="),
        ("durationMs=1500", "durationMs= needs meter="),
        ("meter=\"Jobs\" start=0 end=1 durationMs=99", "durationMs="),
        (
            "meter=\"Jobs\" start=0 end=1 durationMs=6001",
            "durationMs=",
        ),
        ("meter=\"Jobs\" start=0 end=1 durationMs=1.5", "durationMs="),
        (
            "meter=\"Jobs\" start=0 end=1 durationMs=\"fast\"",
            "durationMs=",
        ),
    ];
    for (header, needle) in cases {
        let src = format!("diagram {{\nslide \"S\" {header} {{\nshape a \"A\"\n}}\n}}");
        let issues = err(&src);
        assert!(issues[0].message.contains(needle), "{header}: {issues:#?}");
        assert_eq!(issues[0].line, 2, "{header}");
    }
}

#[test]
fn diagram_level_caption_is_still_rejected() {
    let issues = err("diagram caption=\"x\" {\nshape a \"A\"\n}");
    assert!(
        issues[0].message.contains("unknown diagram property"),
        "{issues:#?}"
    );
}

#[test]
fn named_decks_keep_their_title_on_every_slide() {
    let d = ok(
        "diagram title=\"Tour\" {\nslide \"One\" {\nshape a \"A\"\n}\nslide \"Two\" {\nshape b \"B\"\n}\n}",
    );
    assert_eq!(d[0].title, "One");
    assert!(d.iter().all(|s| s.props["deckTitle"] == "Tour"));
    let unnamed = ok("diagram {\nslide \"One\" {\nshape a \"A\"\n}\n}");
    assert!(!unnamed[0].props.contains_key("deckTitle"));
    let blank = ok("diagram title=\"  \" {\nslide \"One\" {\nshape a \"A\"\n}\n}");
    assert!(!blank[0].props.contains_key("deckTitle"));
    let plain = ok("diagram title=\"Solo\" {\nshape a \"A\"\n}");
    assert!(
        !plain[0].props.contains_key("deckTitle"),
        "only decks with slides"
    );
}

#[test]
fn slide_layout_is_scoped_and_checked() {
    let source = "diagram layout=free {\nslide \"Auto\" layout=auto {\nshape a \"A\"\n}\nslide \"Free\" {\nshape b \"B\" x=10 y=10\n}\n}";
    let slides = ok(source);
    assert_eq!(slides[0].layout, "auto");
    assert_eq!(slides[1].layout, "free");
    assert_eq!(
        err(&source.replace("layout=auto", "layout=free"))[0].slide_index,
        1
    );
    let issue = &err(&source.replace("layout=auto", "layout=oops"))[0];
    assert_eq!(issue.slide_index, 1);
    assert!(issue.message.contains("unknown slide layout"));
}
