//! `sceno init`: write a validated starter template. Flags follow Go's
//! `flag` package so existing scripts keep working: `-name` or `--name`,
//! `-name=value`, parsing stops at the first argument that is not a flag.
use super::data::{Template, handbook};
use super::docs::go_json;
use serde::Serialize;
use std::{fs, io, path::Path};

const DEFAULT_TEMPLATE: &str = "service-architecture";

/// Template sources, compiled into the binary. Metadata lives in the handbook.
const SOURCES: &[(&str, &str)] = &[
    (
        "service-architecture",
        include_str!("../../../internal/starter/templates/service-architecture.kdl"),
    ),
    (
        "deployment-pipeline",
        include_str!("../../../internal/starter/templates/deployment-pipeline.kdl"),
    ),
    (
        "request-flow",
        include_str!("../../../internal/starter/templates/request-flow.kdl"),
    ),
    (
        "presentation",
        include_str!("../../../internal/starter/templates/presentation.kdl"),
    ),
];

const USAGE: &str = "Usage of init:
  -force
    \toverwrite an existing output file
  -json
    \tJSON template metadata or creation result
  -list
    \tlist available starter templates
  -o string
    \toutput spec path (default \"sceno.kdl\")
  -template string
    \tstarter template name (use --list to browse) (default \"service-architecture\")
";

struct Options {
    path: String,
    template: String,
    list: bool,
    json: bool,
    force: bool,
}

/// Parses flags. `Ok(None)` means help was requested.
fn parse(args: &[String]) -> Result<Option<Options>, String> {
    let mut opt = Options {
        path: "sceno.kdl".into(),
        template: DEFAULT_TEMPLATE.into(),
        list: false,
        json: false,
        force: false,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            i += 1;
            break;
        }
        let Some(flag) = arg.strip_prefix("--").or_else(|| arg.strip_prefix('-')) else {
            break;
        };
        if flag.is_empty() || flag.starts_with('-') || flag.starts_with('=') {
            if arg == "-" {
                break;
            }
            return Err(flag_error(format!("bad flag syntax: {arg}")));
        }
        i += 1;
        let (name, inline) = match flag.split_once('=') {
            Some((n, v)) => (n, Some(v)),
            None => (flag, None),
        };
        let boolean = |slot: &mut bool| -> Result<(), String> {
            *slot = match inline {
                None => true,
                Some(v) => parse_bool(v).ok_or_else(|| {
                    flag_error(format!(
                        "invalid boolean value {v:?} for -{name}: parse error"
                    ))
                })?,
            };
            Ok(())
        };
        match name {
            "h" | "help" => return Ok(None),
            "list" => boolean(&mut opt.list)?,
            "json" => boolean(&mut opt.json)?,
            "force" => boolean(&mut opt.force)?,
            "o" | "template" => {
                let value = match inline {
                    Some(v) => v.to_string(),
                    None => {
                        let Some(v) = args.get(i) else {
                            return Err(flag_error(format!("flag needs an argument: -{name}")));
                        };
                        i += 1;
                        v.clone()
                    }
                };
                if name == "o" {
                    opt.path = value;
                } else {
                    opt.template = value;
                }
            }
            _ => {
                return Err(flag_error(format!(
                    "flag provided but not defined: -{name}"
                )));
            }
        }
    }
    if let Some(extra) = args.get(i) {
        return Err(format!(
            "init: unexpected argument {}; use -o for the output path",
            serde_json::to_string(extra).unwrap_or_default()
        ));
    }
    Ok(Some(opt))
}

/// Go's `flag` package reports the problem, prints usage, and the command
/// then reports the problem again.
fn flag_error(message: String) -> String {
    format!("{message}\n{USAGE}{message}")
}

/// Go `strconv.ParseBool`.
fn parse_bool(v: &str) -> Option<bool> {
    match v {
        "1" | "t" | "T" | "true" | "TRUE" | "True" => Some(true),
        "0" | "f" | "F" | "false" | "FALSE" | "False" => Some(false),
        _ => None,
    }
}

fn canonical(name: &str) -> &str {
    match name.trim() {
        "" | "default" => DEFAULT_TEMPLATE,
        other => other,
    }
}

/// Returns a template's KDL source. Empty and `default` select the default.
pub fn source(name: &str) -> Result<&'static str, String> {
    let name = canonical(name);
    let known = handbook().templates.iter().any(|t| t.name == name);
    match SOURCES.iter().find(|(n, _)| *n == name) {
        Some((_, src)) if known => Ok(src),
        _ => Err(format!(
            "unknown template {}; choose {}",
            serde_json::to_string(name).unwrap_or_default(),
            choices()
        )),
    }
}

/// `a, b, c, or d`, in catalog order.
fn choices() -> String {
    let names: Vec<&str> = handbook()
        .templates
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{}, or {last}", rest.join(", ")),
        Some((last, _)) => last.to_string(),
        None => String::new(),
    }
}

/// POSIX single quotes, as Go `init` prints next steps.
fn shell_quote(path: &str) -> String {
    format!("'{}'", path.replace('\'', "'\"'\"'"))
}

pub fn run(args: &[String]) -> Result<String, String> {
    let Some(mut opt) = parse(args)? else {
        return Ok(USAGE.to_string());
    };
    let templates = &handbook().templates;
    if opt.list {
        if opt.json {
            return Ok(go_json(templates));
        }
        let mut out = String::new();
        for t in templates {
            out.push_str(&format!("{} — {}\n  {}\n", t.name, t.title, t.description));
        }
        return Ok(out);
    }
    let src = source(&opt.template)?;
    if opt.path.trim().is_empty() {
        return Err("init: output path must not be empty".into());
    }
    if !opt.path.to_lowercase().ends_with(".kdl") {
        opt.path.push_str(".kdl");
    }
    let path = Path::new(&opt.path);
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    }
    if opt.force {
        crate::output::replace_source(&opt.path, src.as_bytes())?;
    } else {
        let write = fs::File::create_new(path)
            .and_then(|mut f| io::Write::write_all(&mut f, src.as_bytes()));
        if let Err(e) = write {
            return Err(if e.kind() == io::ErrorKind::AlreadyExists {
                format!(
                    "init: {} already exists; use --force to overwrite it",
                    opt.path
                )
            } else {
                format!("open {}: {e}", opt.path)
            });
        }
    }
    let quoted = shell_quote(&opt.path);
    let next = [
        format!("sceno preview {quoted}"),
        format!("sceno validate -i {quoted} --json"),
    ];
    if opt.json {
        #[derive(Serialize)]
        struct Created<'a> {
            path: &'a str,
            template: Template,
            next_steps: &'a [String],
        }
        let name = canonical(&opt.template);
        let template = templates
            .iter()
            .find(|t| t.name == name)
            .cloned()
            .expect("source() accepted a catalog template");
        return Ok(go_json(&Created {
            path: &opt.path,
            template,
            next_steps: &next,
        }));
    }
    Ok(format!(
        "wrote {}\nnext: {}\nthen: {}\n",
        opt.path, next[0], next[1]
    ))
}
