use super::{human, json, num, q, quote_path};
use sceno_rs::engine::evaluate;
use serde_json::Value;

const VALID: &str = r#"diagram title="Flow" subtitle="left to right" {
  shape box api "API" icon=api at=0,0
  shape cylinder db "Database" at=1,0
  edge api -> db label="reads" fromSide=right toSide=left
}"#;

const COLLISION: &str = r#"diagram title="Overlap" layout=hybrid {
  shape box a "Alpha" x=100 y=100
  shape box b "Beta" x=140 y=110
}"#;

const DECK: &str = r#"diagram title="Deck" {
  slide "One" layout=hybrid {
    shape box a "Alpha" x=100 y=100
    shape box b "Beta" x=130 y=110
  }
  slide "Two" {
    shape box a "Alpha" at=0,0
    shape box b "Beta" at=1,0
    edge a -> b
  }
}"#;

fn report(command: &str, source: &str) -> Value {
    json(command, "in.kdl", "9.9.9", &evaluate(source))
}

fn text(command: &str, source: &str) -> String {
    human(command, "in.kdl", "9.9.9", &evaluate(source))
}

#[test]
fn validate_ok_lists_agent_steps_and_render_ready() {
    let v = report("validate", VALID);
    assert_eq!(v["ok"], true);
    assert_eq!(v["input"], "in.kdl");
    assert!(v["errors"].is_null(), "Go prints nil slices as null");
    assert!(v["warnings"].is_null());
    assert_eq!(v["stats"]["nodes"], 2);
    assert_eq!(v["stats"]["edges"], 1);
    assert_eq!(v["stats"]["slides"], 1);
    assert_eq!(v["agent"]["tool"], "sceno");
    assert_eq!(v["agent"]["version"], "9.9.9");
    assert_eq!(v["agent"]["render_ready"], true);
    assert_eq!(v["agent"]["next_steps"][0], "sceno advise -i in.kdl --json");
    assert_eq!(v["recommendations"][0]["code"], "render_ready");
    let out = text("validate", VALID);
    assert!(out.starts_with("ok — ready to render\n  nodes: 2  edges: 1  slides: 1\n"));
    assert!(out.ends_with("  next: sceno advise -i in.kdl --json\n"));
}

#[test]
fn collision_carries_geometry_repairs_and_next_steps() {
    let v = report("validate", COLLISION);
    assert_eq!(v["ok"], false);
    assert_eq!(v["agent"]["render_ready"], false);
    let e = &v["errors"][0];
    assert_eq!(e["code"], "collision");
    assert_eq!(e["slide_index"], 1);
    assert_eq!(
        e["message"],
        "nodes \"a\" and \"b\" overlap or violate minimum clearance"
    );
    assert_eq!(e["nodes"], serde_json::json!(["a", "b"]));
    let g = &e["geometry"];
    assert_eq!(g["bounds"]["a"]["x"], 100);
    assert_eq!(g["overlap"]["x"], 140, "intersection starts at b");
    assert!(g["overlap"]["w"].as_f64().unwrap() > 0.);
    let repairs = e["repairs"].as_array().unwrap();
    assert!(repairs.len() >= 2);
    assert_eq!(repairs.last().unwrap()["properties"]["overlap"], "allow");
    assert!(
        repairs.last().unwrap()["reason"]
            .as_str()
            .unwrap()
            .starts_with("declare that this overlap is intentional")
    );
    assert!(
        e["example"]
            .as_str()
            .unwrap()
            .contains("shape box b \"b\" at=0,1")
    );
    let steps: Vec<&str> = v["agent"]["next_steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect();
    assert!(steps.contains(&"Run: sceno validate -i in.kdl --json"));
    assert!(
        steps
            .iter()
            .any(|s| s.starts_with("Fix error 1 (collision)"))
    );
    assert!(
        steps[0].contains(" — "),
        "recommendations come first: {steps:?}"
    );
    assert_eq!(v["stats"]["collisions"], 1);
    let out = text("validate", COLLISION);
    assert!(out.contains("error: collision: nodes \"a\" and \"b\""));
    assert!(out.contains("\nnext steps:\n  • "));
    assert!(out.ends_with("\nhint: sceno docs guide --json\n"));
}

#[test]
fn deck_messages_name_their_slide() {
    let v = report("validate", DECK);
    assert_eq!(v["stats"]["slides"], 2);
    let e = &v["errors"][0];
    assert_eq!(e["slide_index"], 1);
    assert!(e["message"].as_str().unwrap().starts_with("slide 1: "));
    let a = report("advise", DECK);
    assert_eq!(a["engine_slide_index"], 1);
    assert_eq!(a["slides"].as_array().unwrap().len(), 2);
    assert_eq!(a["slides"][1]["title"], "Two");
    let summary = a["engine"]["summary"].as_str().unwrap();
    assert!(
        summary.starts_with("2 slides evaluated; deck score"),
        "{summary}"
    );
    for f in a["engine"]["findings"].as_array().unwrap() {
        let slide = f["slide_index"].as_u64().unwrap();
        assert!(
            f["message"]
                .as_str()
                .unwrap()
                .starts_with(&format!("slide {slide}: "))
        );
    }
}

#[test]
fn parse_errors_keep_the_go_example() {
    let v = report("validate", "diagram {\n shape box a \"A\n");
    assert_eq!(v["ok"], false);
    let e = &v["errors"][0];
    assert_eq!(e["code"], "parse_error");
    assert!(e.get("slide_index").is_none());
    assert!(
        e["example"]
            .as_str()
            .unwrap()
            .starts_with("diagram title=\"Test\"")
    );
    assert!(v["stats"].get("slides").is_none());
    assert_eq!(
        v["recommendations"][0]["message"],
        "Fix blocking errors before render."
    );
    let out = text("validate", "diagram {\n shape box a \"A\n");
    assert!(out.starts_with("1 error(s) — fix errors before render.\n\nerror: parse_error: "));
}

#[test]
fn missing_edge_endpoint_reports_the_edge() {
    let v = report(
        "validate",
        "diagram {\n  shape box a \"A\" at=0,0\n  edge a -> zed\n}",
    );
    let e = &v["errors"][0];
    assert_eq!(e["code"], "missing_node");
    assert_eq!(e["edge"], serde_json::json!(["a", "zed"]));
    assert!(e.get("nodes").is_none());
    assert_eq!(e["example"], "shape box zed \"zed\"\nedge a -> zed");
}

#[test]
fn advise_exposes_engine_stack_spacing_and_score() {
    let v = report("advise", VALID);
    assert_eq!(v["validation_ok"], true);
    let score = v["visual_score"].as_u64().unwrap();
    assert_eq!(v["engine"]["score"].as_u64().unwrap(), score);
    assert_eq!(v["stack"]["plane_order"][0], "background");
    assert_eq!(v["stack"]["counts"]["nodes"], 2);
    let nodes = v["engine"]["scene_stack"]["planes"]["nodes"]
        .as_array()
        .unwrap();
    assert_eq!(nodes[0]["id"], "api");
    assert_eq!(nodes[0]["plane"], 5);
    assert!(nodes[0]["writable_bounds"]["w"].as_f64().unwrap() > 0.);
    assert!(nodes[0]["effective_font_size"].as_f64().unwrap() >= 10.);
    let kinds: Vec<&str> = nodes[0]["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["icon", "title"]);
    let labels = v["engine"]["scene_stack"]["planes"]["labels"]
        .as_array()
        .unwrap();
    assert_eq!(labels[0]["id"], "api-db-0:label");
    assert!(
        v["engine"]["scene_stack"]["planes"]["chrome"][0]["bounds"]["w"]
            .as_f64()
            .unwrap()
            > 0.
    );
    let spacing = &v["engine"]["spacing"];
    assert_eq!(spacing["units"], "px");
    assert_eq!(spacing["total_pairs"], 1);
    assert_eq!(spacing["pairs"][0]["meets_clearance"], true);
    assert_eq!(v["engine"]["rules_run"].as_array().unwrap().len(), 14);
    assert_eq!(v["visual_rules"].as_array().unwrap().len(), 12);
    assert!(
        v["agent"]["summary"]
            .as_str()
            .unwrap()
            .starts_with("Valid spec; visual score ")
    );
    let out = text("advise", VALID);
    assert!(out.contains(&format!("visual score: {score}/100\n")));
    assert!(out.contains("stack planes: map[background:1 chrome:1 edges:1 labels:1 nodes:2]\n"));
}

#[test]
fn describe_reports_positions_routes_and_map() {
    let v = report("describe", VALID);
    assert_eq!(v["render_ready"], true);
    assert_eq!(v["validation_ok"], true);
    assert!(
        v["agent"]["summary"]
            .as_str()
            .unwrap()
            .starts_with("1 diagram: Canvas ")
    );
    let s = &v["slides"][0];
    assert_eq!(s["index"], 1);
    assert_eq!(s["nodes"][0]["id"], "api");
    assert_eq!(s["nodes"][0]["icon"], "api");
    assert!(
        s["nodes"][0]["position"]
            .as_str()
            .unwrap()
            .starts_with("column 0 row 0; ")
    );
    let e = &s["edges"][0];
    assert_eq!(e["attachment"], "right → left");
    assert!(e["route"].as_str().unwrap().starts_with("from ("));
    assert_eq!(e["segments"], 1);
    assert!(s["visual_problems"].is_null());
    assert!(
        s["ascii_map"]
            .as_str()
            .unwrap()
            .starts_with("ASCII map (56×")
    );
    assert!(s["ascii_map"].as_str().unwrap().contains('A'));
    assert_eq!(s["scene"]["style"], "polished");
    assert_eq!(s["stats"]["columns"], 2);
    assert_eq!(
        s["relationships"][0],
        "\"api\" (API) is to the left of \"db\" (Database)"
    );
    let out = text("describe", VALID);
    assert!(out.contains("\nnodes:\n  api [box] API — column 0 row 0;"));
    assert!(out.contains("\nedges:\n  api → db: from ("));
    assert!(out.ends_with("same geometry and scene engine as validate and render.\n"));
}

#[test]
fn describe_lists_collisions_as_visual_problems() {
    let v = report("describe", COLLISION);
    let problems = v["slides"][0]["visual_problems"].as_array().unwrap();
    let p = &problems[0];
    assert_eq!(p["severity"], "error");
    assert_eq!(p["code"], "collision");
    assert_eq!(p["message"], "nodes \"a\" and \"b\" overlap on canvas");
    assert!(
        p["where"]
            .as_str()
            .unwrap()
            .contains("near overlap box center")
    );
    assert!(p["geometry"]["overlap"]["w"].as_f64().unwrap() > 0.);
    assert_eq!(v["slides"][0]["stats"]["overlaps"], 1);
    assert!(text("describe", COLLISION).contains("visual problems:\n  [error] nodes"));
}

#[test]
fn reports_without_slides_stay_well_formed() {
    let empty = evaluate("diagram {\n shape box a \"A\n");
    let d = json("describe", "x.kdl", "1", &empty);
    assert!(d["slides"].is_null());
    assert_eq!(d["agent"]["summary"], "No slides to describe.");
    let a = json("advise", "x.kdl", "1", &empty);
    assert_eq!(a["validation_ok"], false);
    assert_eq!(a["visual_score"], 0);
    assert!(a.get("engine_slide_index").is_none());
    assert!(human("advise", "x.kdl", "1", &empty).contains("stack planes: map[]"));
}

#[test]
fn helpers_match_go_formatting() {
    assert_eq!(num(56.), serde_json::json!(56));
    assert_eq!(num(39.2), serde_json::json!(39.2));
    assert_eq!(quote_path(""), "sceno.kdl");
    assert_eq!(quote_path("my file.kdl"), "\"my file.kdl\"");
    assert_eq!(q("a\"b"), "\"a\\\"b\"");
    assert_eq!(super::f0(-0.2), "0");
}

#[test]
fn label_clearance_and_overlap_are_distinct() {
    let parallel = r#"diagram title="Dup Edges" {
        shape box a "A" at=0,0
        shape box b "B" at=1,0
        edge a -> b "first"
        edge a -> b "second"
    }"#;
    let narrow = r#"diagram title="Tight Gap" layout=free {
        shape box a "A" x=0 y=100 w=100 h=44
        shape box b "B" x=130 y=100 w=100 h=44
        edge a -> b "VeryLongUnbreakableLabel"
    }"#;
    assert_eq!(report("advise", parallel)["visual_score"], 100);
    let r = report("advise", narrow);
    assert_eq!(r["visual_score"], 50);
    let findings = r["engine"]["findings"].as_array().unwrap();
    assert_eq!(
        findings
            .iter()
            .filter(|i| i["code"] == "edge_collision")
            .count(),
        3
    );
    assert_eq!(findings[0]["geometry"]["overlap"]["w"], 70.5);
}
