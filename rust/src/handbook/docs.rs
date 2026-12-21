//! `sceno docs [TOPIC] [--json]`: every topic renders from the same handbook
//! data. JSON field order, sorted map keys and HTML escaping match the Go CLI.
use super::data::{
    ErrorCode, Goals, Handbook, IconEntry, Props, VisualRule, handbook, sorted_icons, sorted_shapes,
};
use serde::Serialize;
use std::{collections::BTreeMap, fmt::Write};

/// Topics in display order.
pub const TOPICS: &[&str] = &[
    "guide",
    "architecture",
    "spec",
    "goals",
    "practices",
    "visual",
    "stack",
    "validation",
    "shapes",
    "icons",
    "errors",
];

pub fn run(args: &[String], version: &str) -> Result<String, String> {
    let (mut json, mut topic) = (false, "");
    for arg in args {
        let Some(flag) = arg.strip_prefix('-') else {
            if topic.is_empty() {
                topic = arg;
            }
            continue;
        };
        // Accept the legacy single-dash `-json` and `--json=BOOL` as well as `--json`.
        let flag = flag.strip_prefix('-').unwrap_or(flag);
        json = match flag.split_once('=') {
            None if flag == "json" => true,
            Some(("json", value)) => crate::parse_bool(value)
                .ok_or_else(|| format!("invalid boolean value for {arg}"))?,
            _ => return Err(format!("unknown option {arg} for docs")),
        };
    }
    render(topic, json, version)
}

/// Renders one topic. An empty topic lists the topics.
pub fn render(topic: &str, json: bool, version: &str) -> Result<String, String> {
    let h = handbook();
    let doc = Docs { h, version };
    if topic.is_empty() {
        return Ok(if json {
            doc.catalog_json()
        } else {
            doc.usage()
        });
    }
    let out = match (topic.trim().to_lowercase().as_str(), json) {
        ("guide", true) => doc.guide_json(),
        ("guide", false) => doc.guide_markdown(),
        ("architecture", true) => doc.architecture_json(),
        ("architecture", false) => doc.architecture_markdown(),
        ("spec", true) => doc.spec_json(),
        ("spec", false) => doc.spec_markdown(),
        ("goals", true) => doc.goals_json(),
        ("goals", false) => doc.goals_markdown(),
        ("practices", true) => doc.practices_json(),
        ("practices", false) => doc.practices_markdown(),
        ("visual", true) => doc.visual_json(),
        ("visual", false) => doc.visual_markdown(),
        ("stack", true) => doc.stack_json(),
        ("stack", false) => doc.stack_markdown(),
        ("validation", true) => doc.validation_json(),
        ("validation", false) => doc.validation_markdown(),
        ("shapes", true) => doc.shapes_json(),
        ("shapes", false) => doc.shapes_human(),
        ("icons", true) => doc.icons_json(),
        ("icons", false) => doc.icons_human(),
        ("errors", true) => doc.errors_json(),
        ("errors", false) => doc.errors_markdown(),
        _ => {
            return Err(format!(
                "unknown docs topic {} — run sceno docs for topics",
                go_quote(topic)
            ));
        }
    };
    Ok(out)
}

/// Pretty JSON as Go's `json.Encoder` with two-space indent writes it:
/// `<`, `>`, `&`, U+2028 and U+2029 are escaped, and a newline ends it.
/// Those characters can only occur inside JSON strings, so a textual
/// replacement is exact.
pub fn go_json<T: Serialize + ?Sized>(value: &T) -> String {
    let raw = serde_json::to_string_pretty(value).expect("serializable docs");
    let mut out = String::with_capacity(raw.len() + 1);
    for c in raw.chars() {
        match c {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c => out.push(c),
        }
    }
    out.push('\n');
    out
}

/// Go `%q` for the plain strings users pass as topics.
fn go_quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
}

struct Docs<'a> {
    h: &'a Handbook,
    version: &'a str,
}

#[derive(Serialize)]
struct Versioned<'a, T: Serialize> {
    tool: &'static str,
    version: &'a str,
    #[serde(flatten)]
    body: T,
}

#[derive(Serialize)]
struct IconOut<'a> {
    #[serde(flatten)]
    entry: &'a IconEntry,
    default_icon_pos: &'a str,
}

fn list(b: &mut String, items: &[String]) {
    for item in items {
        let _ = writeln!(b, "- {item}");
    }
}

fn numbered(b: &mut String, items: &[String]) {
    for (i, item) in items.iter().enumerate() {
        let _ = writeln!(b, "{}. {item}", i + 1);
    }
}

impl<'a> Docs<'a> {
    fn versioned<T: Serialize>(&self, body: T) -> String {
        go_json(&Versioned {
            tool: "sceno",
            version: self.version,
            body,
        })
    }

    fn icons(&self) -> Vec<IconOut<'a>> {
        let pos = self.h.icons.default_icon_pos.as_str();
        self.h
            .icons
            .catalog
            .iter()
            .map(|entry| IconOut {
                entry,
                default_icon_pos: pos,
            })
            .collect()
    }

    fn catalog_json(&self) -> String {
        self.versioned(&self.h.catalog)
    }

    fn usage(&self) -> String {
        let mut b = String::from(
            "sceno docs — self-documentation for humans and AI agents\n\nStart here: sceno docs guide --json\n\nTopics:\n",
        );
        for t in TOPICS {
            let desc = self.h.catalog.topics.get(*t).map_or("", String::as_str);
            let _ = writeln!(b, "  {t:<14} {desc}");
        }
        b.push_str("\nUsage: sceno docs TOPIC [--json]\n       sceno docs --json          (topic catalog)\n");
        b
    }

    fn guide_json(&self) -> String {
        let h = self.h;
        let g = &h.guide;
        let mut shapes = sorted_shapes();
        shapes.push(g.code_shape.clone());
        #[derive(Serialize)]
        struct Guide<'a> {
            description: &'a str,
            workflow: &'a [String],
            iterate_loop: &'a [String],
            commands: &'a Props,
            error_codes: &'a BTreeMap<String, ErrorCode>,
            shapes: Vec<String>,
            icons: Vec<String>,
            icon_catalog: Vec<IconOut<'a>>,
            icon_categories: Vec<&'a str>,
            icon_tips: &'a [String],
            diagram_properties: &'a Props,
            shape_properties: &'a Props,
            edge_properties: &'a Props,
            spec_minimal: &'a str,
            spec_slides: &'a str,
            common_mistakes: &'a [String],
            best_practices: &'a [String],
            render_formats: &'a [String],
            goals_summary: &'a str,
            visual_rules: &'a [VisualRule],
            stack_model: String,
            describe_output: &'a Props,
            templates: &'a [super::data::Template],
            preview: &'a Props,
        }
        self.versioned(Guide {
            description: &g.description,
            workflow: &g.workflow,
            iterate_loop: &g.iterate_loop,
            commands: &g.commands,
            error_codes: &h.error_codes,
            shapes,
            icons: sorted_icons(),
            icon_catalog: self.icons(),
            icon_categories: h.icon_categories(),
            icon_tips: &h.icons.tips,
            diagram_properties: &g.diagram_properties,
            shape_properties: &g.shape_properties,
            edge_properties: &g.edge_properties,
            spec_minimal: &g.spec_minimal,
            spec_slides: &g.spec_slides,
            common_mistakes: &g.common_mistakes,
            best_practices: &g.best_practices,
            render_formats: &g.render_formats,
            goals_summary: &g.goals_summary,
            visual_rules: &h.visual_rules,
            stack_model: h.stack_model(),
            describe_output: &g.describe_output,
            templates: &h.templates,
            preview: &g.preview,
        })
    }

    fn guide_markdown(&self) -> String {
        let h = self.h;
        let g = &h.guide;
        let mut b = String::from("# Sceno — agent guide\n\n");
        let _ = write!(b, "{}\n\n## Workflow\n\n", g.description);
        for step in &g.workflow {
            let _ = writeln!(b, "1. {step}");
        }
        b.push_str("\n## Iterate until valid\n\n");
        list(&mut b, &g.iterate_loop);
        b.push_str("\n## Commands\n\n");
        for (k, v) in &g.commands {
            let _ = writeln!(b, "- `{k}` — {v}");
        }
        b.push_str("\n## Starter templates\n\nRun `sceno init --list --json` for metadata, or `sceno init --template NAME -o file.kdl` to create a file. Existing files require explicit `--force`.\n\n");
        for t in &h.templates {
            let _ = writeln!(b, "- `{}` — {}", t.name, t.description);
        }
        b.push_str("\n## Local preview\n\n");
        for (k, v) in &g.preview {
            let _ = writeln!(b, "- **{k}:** {v}");
        }
        b.push_str("\n## Describe geometry\n\n");
        for (k, v) in &g.describe_output {
            let _ = writeln!(b, "- `{k}` — {v}");
        }
        let _ = write!(
            b,
            "\n## Minimal spec\n\n```kdl\n{}\n```\n\n## Slides spec\n\n```kdl\n{}\n```\n\n## Error codes\n\n",
            g.spec_minimal, g.spec_slides
        );
        for (code, doc) in &h.error_codes {
            let _ = write!(
                b,
                "### `{code}`\n{}\n\n**Fix:** {}\n\n",
                doc.meaning, doc.fix
            );
            if !doc.example.is_empty() {
                let _ = write!(b, "```kdl\n{}\n```\n\n", doc.example);
            }
        }
        let mut shapes = sorted_shapes();
        shapes.push(g.code_shape.clone());
        let _ = write!(
            b,
            "## Shapes\n\n{}\n\n## Icons\n\nRun `sceno docs icons` for the full catalog (categories, suggested shapes, iconPos).\n\n",
            shapes.join(", ")
        );
        list(&mut b, &h.icons.tips);
        b.push('\n');
        for cat in h.icon_categories() {
            let _ = write!(b, "### {cat}\n\n");
            for e in h.icons_in(cat) {
                let _ = write!(b, "- `{}` — {}", e.id, e.use_);
                if !e.suggested_shapes.is_empty() {
                    let _ = write!(b, " (shapes: {})", e.suggested_shapes.join(", "));
                }
                b.push('\n');
            }
            b.push('\n');
        }
        let _ = write!(
            b,
            "## Stack model\n\n{}\n\n## Visual rules\n\n",
            h.stack_model()
        );
        for r in &h.visual_rules {
            let _ = writeln!(b, "- **{}** (`{}`): {}", r.name, r.id, r.description);
        }
        b.push_str("\n## Best practices\n\n");
        list(&mut b, &g.best_practices);
        b.push_str("\n## Common mistakes\n\n");
        list(&mut b, &g.common_mistakes);
        b
    }

    fn architecture_json(&self) -> String {
        let a = &self.h.architecture;
        #[derive(Serialize)]
        struct Architecture<'a> {
            summary: &'a str,
            pipeline: &'a [String],
            geometry_source_of_truth: &'a str,
            composition_source_of_truth: &'a str,
            semantics_source_of_truth: &'a str,
            entry_point: &'a str,
            consumers: &'a Props,
            paint_order: String,
            stack_model: String,
            principles: &'a [String],
            anti_patterns: &'a [String],
        }
        self.versioned(Architecture {
            summary: &a.summary,
            pipeline: &a.pipeline,
            geometry_source_of_truth: &a.geometry_source_of_truth,
            composition_source_of_truth: &a.composition_source_of_truth,
            semantics_source_of_truth: &a.semantics_source_of_truth,
            entry_point: &a.entry_point,
            consumers: &a.consumers,
            paint_order: self.h.paint_order(),
            stack_model: self.h.plane_order(),
            principles: &a.principles,
            anti_patterns: &a.anti_patterns,
        })
    }

    fn architecture_markdown(&self) -> String {
        let a = &self.h.architecture;
        let mut b = format!("# Sceno — architecture\n\n{}\n\n## Pipeline\n\n", a.summary);
        numbered(&mut b, &a.pipeline);
        let _ = write!(
            b,
            "\n## Source of truth\n\n- **Geometry:** {}\n- **Composition:** {}\n- **Semantics:** {}\n\n## Entry point\n\n`{}`\n\n## Consumers\n\n",
            a.geometry_source_of_truth,
            a.composition_source_of_truth,
            a.semantics_source_of_truth,
            a.entry_point
        );
        for (cmd, role) in &a.consumers {
            let _ = writeln!(b, "- `{cmd}` — {role}");
        }
        let _ = write!(
            b,
            "\n## Paint order (render contract)\n\n{}\n\n## Stack model\n\n{}\n\n## Principles\n\n",
            self.h.paint_order(),
            self.h.plane_order()
        );
        list(&mut b, &a.principles);
        b.push_str("\n## Anti-patterns\n\n");
        list(&mut b, &a.anti_patterns);
        b
    }

    fn spec_json(&self) -> String {
        // Go encodes a map here, so the keys are sorted.
        let mut out = BTreeMap::new();
        out.insert("format", "kdl".to_string());
        out.insert("spec", self.spec_markdown());
        out.insert("tool", "sceno".to_string());
        out.insert("version", self.version.to_string());
        go_json(&out)
    }

    fn spec_markdown(&self) -> String {
        let h = self.h;
        let g = &h.guide;
        let mut b = String::from(
            "# Sceno — KDL specification\n\nDiagram is defined in **[KDL](https://kdl.dev/)** only. Generated from code — run `sceno docs spec`.\n\n## Quick start\n\n```kdl\n",
        );
        b.push_str(&h.spec.example);
        b.push_str("\n```\n\n```bash\nsceno init -o platform.kdl\nsceno validate -i platform.kdl --json\nsceno advise -i platform.kdl --json\nsceno render -i platform.kdl -o out\n```\n\n");
        b.push_str("## Document structure\n\n| Statement | Example |\n|-----------|---------|\n");
        b.push_str("| Diagram block | `diagram title=\"...\" layout=auto { ... }` |\n");
        b.push_str("| Shape | `shape box id \"Label\" layer=1` |\n");
        b.push_str("| Edge | `edge from -> to` |\n");
        b.push_str("| Slide | `slide \"Title\" { ... }` |\n\n");
        b.push_str("## Shapes\n\nSyntax: **`shape KIND ID \"Label\" props...`** — KIND defaults to `box`.\n\n");
        b.push_str("| Kind | Aliases | Use |\n|------|---------|-----|\n");
        for e in &h.shapes.catalog {
            let aliases = if e.aliases.is_empty() {
                "—".to_string()
            } else {
                e.aliases.join(", ")
            };
            let _ = writeln!(b, "| `{}` | {aliases} | {} |", e.kind, e.use_);
        }
        b.push_str(
            "\n## Node properties\n\n| Property | Description |\n|----------|-------------|\n",
        );
        for (k, v) in &g.shape_properties {
            let _ = writeln!(b, "| `{k}` | {v} |");
        }
        b.push_str("\n### Icon placement (`iconPos`)\n\n");
        for o in &h.icons.icon_pos {
            let _ = writeln!(b, "- `{o}`");
        }
        b.push_str("\nLabels support `\\n` for line breaks in quoted strings.\n\n");
        b.push_str(
            "## Diagram properties\n\n| Property | Description |\n|----------|-------------|\n",
        );
        for (k, v) in &g.diagram_properties {
            let _ = writeln!(b, "| `{k}` | {v} |");
        }
        b.push_str("\n## Edges\n\n| Property | Values |\n|----------|--------|\n");
        for (k, v) in &g.edge_properties {
            let _ = writeln!(b, "| `{k}` | {v} |");
        }
        b.push_str("\nEdge labels render as compact pills centered on clear path segments; placement slides along the route to preserve at least 6px clearance from nodes, other labels, and container chrome.\n\n");
        let _ = write!(
            b,
            "## Layout\n\nGrid row/layer/at coordinates must be 0–{}. Geometry values must be finite and at most {} in absolute magnitude.\n\n",
            sceno_rs::parser::MAX_GRID_COORDINATE,
            sceno_rs::parser::MAX_GEOMETRY_MAGNITUDE
        );
        b.push_str("- `layout auto` — grid by `layer` / `row` / `at=col,row` (default)\n");
        b.push_str("- `layout hybrid` — auto-grid flow nodes while selected shapes use exact `x` and `y`\n");
        b.push_str("- `layout free` — every shape needs `x` and `y`\n");
        b.push_str("- `dx` / `dy` — nudge a grid or fixed shape after layout without losing its logical slot\n");
        b.push_str("- `overlap=allow` — intentional overlap; source order sets order within the fixed semantic plane\n");
        b.push_str(
            "- Single-row diagrams vertically center nodes for straight horizontal connectors\n\n",
        );
        b.push_str("### Relative placement\n\n");
        b.push_str("In auto or hybrid layout, use one of `rightOf`, `leftOf`, `above`, `below` or `near` in place of coordinates. Both shapes need grid slots on the same slide. You can refer to a later shape. Leave one shape in each chain as the starting point.\n\n");
        b.push_str("Sceno reserves numbered slots and places directional chains before choosing a free side for `near`. If a chain extends past the top or left edge, the whole grid shifts to make room. Fixed shapes and groups fitted around children have no grid slot.\n\n");
        let _ = write!(b, "## Stack validation\n\n{}\n\n", h.stack_model());
        b.push_str("```bash\nsceno advise -i file.kdl --json\nsceno describe -i file.kdl --json\nsceno validate -i file.kdl --json\n```\n\n");
        b.push_str("## Slides & theme\n\n");
        b.push_str(
            "Set `slide=16x9`, `theme=dark`, `background=transparent` on the diagram line.\n\n",
        );
        let _ = write!(
            b,
            "Color and theme values must be color literals: {}. Anything else is a parse error.\n\nCode languages: {}\n\n",
            h.spec.color_syntax,
            h.spec.code_languages.join(", ")
        );
        b.push_str("## Validation codes\n\n| Code | Severity |\n|------|----------|\n");
        for (code, doc) in &h.error_codes {
            let _ = writeln!(b, "| `{code}` | {} |", doc.severity);
        }
        b.push_str("\nSee `sceno docs errors --json` for fix and example on each code.\n");
        b
    }

    fn goals_json(&self) -> String {
        self.versioned::<&Goals>(&self.h.goals)
    }

    fn goals_markdown(&self) -> String {
        let g = &self.h.goals;
        let mut b = format!(
            "# Sceno — goals\n\n## Mission\n\n{}\n\n## Product goals\n\n",
            g.mission
        );
        numbered(&mut b, &g.product_goals);
        b.push_str("\n## Ecosystem\n\n| Tool | What we take |\n|------|-------------|\n");
        for e in &g.ecosystem {
            let _ = writeln!(b, "| **{}** | {} |", e.tool, e.takes);
        }
        b.push_str("\n### Layout & readability\n\n");
        list(&mut b, &g.layout_rules);
        b.push_str("\n### Agent workflow\n\n");
        numbered(&mut b, &g.agent_workflow);
        b.push_str("\n### Authoring conventions\n\n");
        list(&mut b, &g.conventions);
        b.push_str("\n## Non-goals (for now)\n\n");
        list(&mut b, &g.non_goals);
        b.push_str("\n## Quality bar\n\n| Area | Target |\n|------|--------|\n");
        for q in &g.quality_bar {
            let _ = writeln!(b, "| {} | {} |", q.area, q.target);
        }
        b.push_str("\n## Principles\n\n");
        for p in &g.principles {
            match p.split_once(" — ") {
                Some((head, tail)) => {
                    let _ = writeln!(b, "- **{head}** — {tail}");
                }
                None => {
                    let _ = writeln!(b, "- **{p}**");
                }
            }
        }
        b
    }

    fn practices_json(&self) -> String {
        let g = &self.h.guide;
        #[derive(Serialize)]
        struct Practices<'a> {
            workflow: &'a [String],
            iterate_loop: &'a [String],
            best_practices: &'a [String],
            common_mistakes: &'a [String],
            render_formats: &'a [String],
            stack_model: String,
            visual_rules: &'a [VisualRule],
        }
        self.versioned(Practices {
            workflow: &g.workflow,
            iterate_loop: &g.iterate_loop,
            best_practices: &g.best_practices,
            common_mistakes: &g.common_mistakes,
            render_formats: &g.render_formats,
            stack_model: self.h.stack_model(),
            visual_rules: &self.h.visual_rules,
        })
    }

    fn practices_markdown(&self) -> String {
        let g = &self.h.guide;
        let mut b = String::from("# Sceno — best practices\n\n## Workflow\n\n");
        numbered(&mut b, &g.workflow);
        b.push_str("\n## Iterate until valid\n\n");
        list(&mut b, &g.iterate_loop);
        let _ = write!(
            b,
            "\n## Stack model\n\n{}\n\n## Best practices\n\n",
            self.h.stack_model()
        );
        list(&mut b, &g.best_practices);
        b.push_str("\n## Common mistakes\n\n");
        list(&mut b, &g.common_mistakes);
        let _ = writeln!(b, "\n## Export formats\n\n{}", g.render_formats.join(", "));
        b
    }

    fn visual_json(&self) -> String {
        let v = &self.h.visual;
        #[derive(Serialize)]
        struct Visual<'a> {
            principles: &'a [String],
            metrics: &'a Props,
            rules: &'a [VisualRule],
            review_loop: &'a [String],
        }
        self.versioned(Visual {
            principles: &v.principles,
            metrics: &v.metrics,
            rules: &self.h.visual_rules,
            review_loop: &v.review_loop,
        })
    }

    fn visual_markdown(&self) -> String {
        let v = &self.h.visual;
        let mut b = String::from("# Sceno — visual quality contract\n\n## Principles\n\n");
        list(&mut b, &v.principles);
        b.push_str("\n## Metrics\n\n");
        for (k, val) in &v.metrics {
            let _ = writeln!(b, "- `{k}`: {val}");
        }
        b.push_str("\n## Review loop\n\n");
        numbered(&mut b, &v.review_loop);
        b
    }

    fn stack_json(&self) -> String {
        #[derive(Serialize)]
        struct Stack<'a> {
            stack_model: String,
            visual_rules: &'a [VisualRule],
            markdown: String,
            commands: &'a Props,
        }
        self.versioned(Stack {
            stack_model: self.h.stack_model(),
            visual_rules: &self.h.visual_rules,
            markdown: self.stack_markdown(),
            commands: &self.h.stack.commands,
        })
    }

    fn stack_markdown(&self) -> String {
        let h = self.h;
        let mut b = format!(
            "# Sceno — stack validation model\n\n{}\n\n## Plane order (back → front)\n\n| Plane | Contents | Purpose |\n|-------|----------|--------|\n",
            h.stack_model()
        );
        for p in &h.stack.planes {
            let _ = writeln!(b, "| `{}` | {} | {} |", p.name, p.contents, p.purpose);
        }
        b.push_str("\n## Visual design rules\n\n");
        for r in &h.visual_rules {
            let src = if r.source.is_empty() {
                String::new()
            } else {
                format!(" ({})", r.source)
            };
            let _ = writeln!(b, "- **{}** (`{}`){src} — {}", r.name, r.id, r.description);
        }
        b.push_str("\n## Commands\n\n```bash\nsceno advise -i file.kdl --json\nsceno describe -i file.kdl --json\nsceno validate -i file.kdl --json\nexport SCENO_AI_CMD=\"codex exec -\"\nsceno advise -i file.kdl --ai\n```\n");
        b
    }

    fn validation_json(&self) -> String {
        let v = &self.h.validation;
        #[derive(Serialize)]
        struct Validation<'a> {
            validate_command: &'a str,
            advise_command: &'a str,
            error_codes: &'a BTreeMap<String, ErrorCode>,
            visual_rules: &'a [VisualRule],
            stack_model: String,
        }
        self.versioned(Validation {
            validate_command: &v.validate_command,
            advise_command: &v.advise_command,
            error_codes: &self.h.error_codes,
            visual_rules: &self.h.visual_rules,
            stack_model: self.h.stack_model(),
        })
    }

    fn validation_markdown(&self) -> String {
        let mut b = format!(
            "# Sceno — validation & advise\n\n## Stack model\n\n{}\n\n## Commands\n\n",
            self.h.stack_model()
        );
        b.push_str(
            "- `sceno validate -i FILE --json` — blocking errors + warnings + recommendations\n",
        );
        b.push_str("- Edge render checks (same math as export): `arrow_detached`, `arrowhead_cluster`, `edge_label_chrome_overlap`, `edge_label_overlap`, `edge_label_off_axis`\n");
        b.push_str("- Icon rule (`icons`): catalog names only, label clearance, iconPos hints — `sceno docs icons --json`\n");
        b.push_str("- `sceno advise -i FILE --json` — visual score, stack planes, rule findings\n");
        b.push_str("- `sceno advise -i FILE --ai` — optional external AI CLI (`SCENO_AI_CMD`)\n\n");
        b.push_str("## Visual rules\n\n");
        for r in &self.h.visual_rules {
            let _ = writeln!(b, "- **{}** ({}): {}", r.name, r.id, r.description);
        }
        b.push_str("\nSee `sceno docs errors --json` for all error codes.\n");
        b
    }

    fn shapes_json(&self) -> String {
        #[derive(Serialize)]
        struct Shapes<'a> {
            shapes: Vec<String>,
            usage: &'a str,
            #[serde(skip_serializing_if = "BTreeMap::is_empty")]
            shape_properties: &'a Props,
            #[serde(skip_serializing_if = "<[String]>::is_empty")]
            notes: &'a [String],
        }
        self.versioned(Shapes {
            shapes: sorted_shapes(),
            usage: &self.h.shapes.usage,
            shape_properties: &self.h.guide.shape_properties,
            notes: &self.h.shapes.notes,
        })
    }

    fn shapes_human(&self) -> String {
        let mut b = String::from("Shapes (use as: shape KIND id \"Label\" ...):\n");
        for e in &self.h.shapes.catalog {
            let alias = if e.aliases.is_empty() {
                String::new()
            } else {
                format!(" ({})", e.aliases.join(", "))
            };
            let _ = writeln!(b, "  {:<14} {}{alias}", e.kind, e.use_);
        }
        b.push('\n');
        for n in &self.h.shapes.notes {
            let _ = writeln!(b, "  {n}");
        }
        b
    }

    fn icons_json(&self) -> String {
        let h = self.h;
        let categories = h.icon_categories();
        let by_category: BTreeMap<&str, Vec<IconOut>> = categories
            .iter()
            .map(|cat| {
                let pos = h.icons.default_icon_pos.as_str();
                let entries = h
                    .icons_in(cat)
                    .map(|entry| IconOut {
                        entry,
                        default_icon_pos: pos,
                    })
                    .collect();
                (*cat, entries)
            })
            .collect();
        #[derive(Serialize)]
        struct Icons<'a> {
            usage: &'a str,
            icon_pos: &'a [String],
            tips: &'a [String],
            categories: Vec<&'a str>,
            icons: Vec<IconOut<'a>>,
            by_category: BTreeMap<&'a str, Vec<IconOut<'a>>>,
            names: Vec<String>,
        }
        self.versioned(Icons {
            usage: &h.icons.usage,
            icon_pos: &h.icons.icon_pos,
            tips: &h.icons.tips,
            categories,
            icons: self.icons(),
            by_category,
            names: sorted_icons(),
        })
    }

    fn icons_human(&self) -> String {
        let h = self.h;
        let mut b = String::from(
            "Sceno icon catalog — use icon=<id> on shape lines\n\nPlacement (iconPos=):\n",
        );
        for (i, p) in h.icons.icon_pos.iter().enumerate() {
            if i == 0 {
                let _ = writeln!(b, "  {p} (default inline)");
            } else {
                let _ = writeln!(b, "  {p}");
            }
        }
        b.push_str("\nTips:\n");
        for tip in &h.icons.tips {
            let _ = writeln!(b, " - {tip}");
        }
        b.push('\n');
        for cat in h.icon_categories() {
            let _ = write!(b, "## {cat}\n\n");
            for e in h.icons_in(cat) {
                let shapes = if e.suggested_shapes.is_empty() {
                    String::new()
                } else {
                    format!(" — shapes: {}", e.suggested_shapes.join(", "))
                };
                let _ = writeln!(
                    b,
                    "  {:<12} {}{shapes} — iconPos={}",
                    e.id, e.use_, h.icons.default_icon_pos
                );
            }
            b.push('\n');
        }
        b
    }

    fn errors_json(&self) -> String {
        #[derive(Serialize)]
        struct Errors<'a> {
            error_codes: &'a BTreeMap<String, ErrorCode>,
        }
        self.versioned(Errors {
            error_codes: &self.h.error_codes,
        })
    }

    fn errors_markdown(&self) -> String {
        let mut b = String::from("# Sceno — error codes\n\n");
        for (code, doc) in &self.h.error_codes {
            let _ = write!(
                b,
                "## `{code}`\n\n{}\n\n**Fix:** {}\n\n",
                doc.meaning, doc.fix
            );
            if !doc.example.is_empty() {
                let _ = write!(b, "```kdl\n{}\n```\n\n", doc.example);
            }
        }
        b
    }
}
