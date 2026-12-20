//! Typed view of `rust/handbook/handbook.json`, the single source for every
//! `sceno docs` topic and the `sceno init` template catalog.
//!
//! Fields that the Rust engine already defines (shape kinds and icon names)
//! come from `sceno_rs::parser` instead of the data file, so the docs cannot
//! drift from what the parser accepts.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::OnceLock};

const SOURCE: &str = include_str!("../../handbook/handbook.json");

pub type Props = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handbook {
    pub catalog: Catalog,
    pub guide: Guide,
    pub shapes: Shapes,
    pub icons: Icons,
    pub stack: Stack,
    pub paint_order: Vec<String>,
    pub visual_rules: Vec<VisualRule>,
    pub error_codes: BTreeMap<String, ErrorCode>,
    pub spec: Spec,
    pub validation: Validation,
    pub goals: Goals,
    pub visual: Visual,
    pub architecture: Architecture,
    pub templates: Vec<Template>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub description: String,
    pub start_here: String,
    pub topics: Props,
    pub commands: Props,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guide {
    pub description: String,
    pub workflow: Vec<String>,
    pub iterate_loop: Vec<String>,
    pub commands: Props,
    pub diagram_properties: Props,
    pub shape_properties: Props,
    pub edge_properties: Props,
    pub spec_minimal: String,
    pub spec_slides: String,
    pub common_mistakes: Vec<String>,
    pub best_practices: Vec<String>,
    pub render_formats: Vec<String>,
    pub goals_summary: String,
    pub describe_output: Props,
    pub preview: Props,
    /// Appended to the sorted shape list in the guide.
    pub code_shape: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shapes {
    pub usage: String,
    pub notes: Vec<String>,
    pub catalog: Vec<ShapeEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeEntry {
    pub kind: String,
    pub aliases: Vec<String>,
    #[serde(rename = "use")]
    pub use_: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Icons {
    pub usage: String,
    pub icon_pos: Vec<String>,
    pub tips: Vec<String>,
    pub default_icon_pos: String,
    pub catalog: Vec<IconEntry>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IconEntry {
    pub id: String,
    pub category: String,
    pub label: String,
    #[serde(rename = "use")]
    pub use_: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggested_shapes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stack {
    pub model_suffix: String,
    pub planes: Vec<Plane>,
    pub commands: Props,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plane {
    pub name: String,
    pub contents: String,
    pub purpose: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VisualRule {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    pub description: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorCode {
    pub meaning: String,
    pub fix: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub example: String,
    /// Shown in the spec's validation table; not part of the JSON contract.
    #[serde(skip_serializing)]
    pub severity: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub example: String,
    pub color_syntax: String,
    pub code_languages: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Validation {
    pub validate_command: String,
    pub advise_command: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Goals {
    pub mission: String,
    pub product_goals: Vec<String>,
    pub ecosystem: Vec<EcosystemEntry>,
    pub layout_rules: Vec<String>,
    pub agent_workflow: Vec<String>,
    pub conventions: Vec<String>,
    pub non_goals: Vec<String>,
    pub quality_bar: Vec<QualityEntry>,
    pub principles: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "PascalCase")]
pub struct EcosystemEntry {
    pub tool: String,
    pub takes: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "PascalCase")]
pub struct QualityEntry {
    pub area: String,
    pub target: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Visual {
    pub principles: Vec<String>,
    pub metrics: Props,
    pub review_loop: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Architecture {
    pub summary: String,
    pub pipeline: Vec<String>,
    pub geometry_source_of_truth: String,
    pub composition_source_of_truth: String,
    pub semantics_source_of_truth: String,
    pub entry_point: String,
    pub consumers: Props,
    pub principles: Vec<String>,
    pub anti_patterns: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Template {
    pub name: String,
    pub title: String,
    pub description: String,
}

/// The parsed handbook. The data file is compiled in and covered by tests,
/// so a parse failure is a build defect rather than a user error.
pub fn handbook() -> &'static Handbook {
    static DATA: OnceLock<Handbook> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(SOURCE).expect("valid rust/handbook/handbook.json"))
}

impl Handbook {
    /// `background → lanes → …`, derived from the plane catalog.
    pub fn plane_order(&self) -> String {
        let names: Vec<&str> = self.stack.planes.iter().map(|p| p.name.as_str()).collect();
        names.join(" → ")
    }

    pub fn stack_model(&self) -> String {
        format!(
            "Diagrams are validated as stacked 2D planes: {}. {}",
            self.plane_order(),
            self.stack.model_suffix
        )
    }

    pub fn paint_order(&self) -> String {
        self.paint_order.join("\n")
    }

    /// Icon categories in catalog order.
    pub fn icon_categories(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for e in &self.icons.catalog {
            if !out.contains(&e.category.as_str()) {
                out.push(&e.category);
            }
        }
        out
    }

    pub fn icons_in(&self, category: &str) -> impl Iterator<Item = &IconEntry> {
        self.icons
            .catalog
            .iter()
            .filter(move |e| e.category == category)
    }
}

/// Parser shape names, sorted as in Go `sort.Strings(model.AllShapes())`.
pub fn sorted_shapes() -> Vec<String> {
    let mut out: Vec<String> = sceno_rs::parser::ALL_SHAPES
        .iter()
        .map(|s| s.to_string())
        .collect();
    out.sort();
    out
}

/// Parser icon names, sorted.
pub fn sorted_icons() -> Vec<String> {
    let mut out: Vec<String> = sceno_rs::parser::ICON_NAMES
        .iter()
        .map(|s| s.to_string())
        .collect();
    out.sort();
    out
}
