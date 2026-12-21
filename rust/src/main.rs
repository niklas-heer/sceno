mod handbook;
mod output;
mod preview;
mod publication;
mod reports;
use publication::{fonts, html, standalone};
use sceno_rs::engine::{RenderStyle, Report, evaluate_for_render};
use serde_json::json;
use std::{
    env, fs,
    io::{self, Read, Write},
    process::ExitCode,
};

const HELP: &str = "Sceno · diagrams and slides from KDL
  sceno init [-o diagram.kdl] [--template NAME] [--list] [--force] [--json]
  sceno preview FILE [--port N] [--no-open]
  sceno validate -i FILE [--style STYLE] [--json] [-fix=false]
  sceno advise -i FILE [--style STYLE] [--json] [--no-fix] [--ai [--ai-cmd CMD]]
  sceno describe -i FILE [--style STYLE] [--json] [--no-fix]
  sceno render -i FILE -o BASE [-format svg,png,pdf,html,slides,walkthrough | --all]
               [--style polished|illustrated|sketch] [--slide N] [--no-fix] [--json-errors]
  sceno expand -i COMPONENT.mr --data INPUT [--raw]
  sceno docs [TOPIC] [--json]
  sceno version [--json]

Use -i - for standard input. Recognized output extensions select the format.
Other names default to PNG. Use --compact for the Studio JSON report.
Use sceno --engine go COMMAND to run the optional sceno-go reference on PATH.";

fn version() -> &'static str {
    include_str!("../VERSION").trim()
}

#[derive(Default)]
struct Options {
    input: String,
    output: String,
    data: String,
    formats: Vec<String>,
    slide: Option<usize>,
    json: bool,
    compact: bool,
    json_errors: bool,
    no_fix: bool,
    style: Option<RenderStyle>,
    ai: bool,
    ai_cmd: Option<String>,
    /// `expand`: print the generated KDL even when it does not validate.
    raw: bool,
}

/// Formats that `--all` and `-format all` select.
const FORMATS: [&str; 5] = ["svg", "png", "pdf", "html", "slides"];
/// Opt-in formats that only an explicit `-format` list or the output name selects.
const OPT_IN: [&str; 1] = ["walkthrough"];

fn known(format: &str) -> bool {
    FORMATS.contains(&format) || OPT_IN.contains(&format)
}

fn suffix(format: &str) -> &'static str {
    match format {
        "slides" => ".slides.html",
        "walkthrough" => ".walkthrough.html",
        "png" => ".png",
        "pdf" => ".pdf",
        "html" => ".html",
        "svg" => ".svg",
        _ => unreachable!("validated format"),
    }
}

fn output_format(path: &str) -> Option<&'static str> {
    let lower = path.to_ascii_lowercase();
    // Compound suffixes first, so `.slides.html` is not read as `.html`.
    OPT_IN
        .into_iter()
        .chain(FORMATS.into_iter().rev())
        .find(|f| lower.ends_with(suffix(f)))
}

// Go's flag package (v0.5.x) accepted one or two dashes for every flag and
// `=value` on booleans, so keep those spellings working.
fn parse_bool(v: &str) -> Option<bool> {
    match v {
        "1" | "t" | "T" | "true" | "TRUE" | "True" => Some(true),
        "0" | "f" | "F" | "false" | "FALSE" | "False" => Some(false),
        _ => None,
    }
}

fn flag_bool(inline: Option<String>, flag: &str) -> Result<bool, String> {
    let Some(value) = inline else { return Ok(true) };
    parse_bool(&value).ok_or_else(|| format!("invalid boolean value {value:?} for -{flag}"))
}

fn is_help(arg: &str) -> bool {
    matches!(arg, "-h" | "--h" | "-help" | "--help")
}

fn options(
    command: &str,
    mut args: impl Iterator<Item = String>,
) -> Result<Option<Options>, String> {
    let mut opt = Options::default();
    let (mut format, mut all) = (None::<String>, false);
    while let Some(flag) = args.next() {
        // Like v0.5.x, the first positional argument or `--` ends the options.
        if flag == "--" || flag == "-" || !flag.starts_with('-') {
            if flag != "--" || args.next().is_some() {
                eprintln!("sceno: ignoring arguments after options");
            }
            break;
        }
        if is_help(&flag) {
            return Ok(None);
        }
        let (key, mut inline) = flag
            .split_once('=')
            .map_or((flag.as_str(), None), |(k, v)| (k, Some(v.to_owned())));
        let key = key.strip_prefix("--").unwrap_or(&key[1..]);
        if command == "version" && key != "json" {
            return Err(format!("unknown option {flag} for {command}"));
        }
        let mut value = || {
            if let Some(v) = inline.take() {
                return Ok(v);
            }
            args.next()
                .ok_or_else(|| format!("missing value for {flag}"))
        };
        match key {
            "style" if command != "expand" => {
                let style = value()?;
                opt.style = Some(match style.as_str() {
                    "polished" => RenderStyle::Polished,
                    "sketch" => RenderStyle::Sketch,
                    "illustrated" => RenderStyle::Illustrated,
                    s => {
                        return Err(format!(
                            "unknown style {s}, choose polished, illustrated or sketch"
                        ));
                    }
                });
            }
            "fix" if command == "validate" => opt.no_fix = !flag_bool(inline, key)?,
            "no-fix" if command != "expand" => opt.no_fix = flag_bool(inline, key)?,
            "json-errors" if command == "render" => opt.json_errors = flag_bool(inline, key)?,
            "compact" if matches!(command, "validate" | "describe" | "advise") => {
                opt.compact = flag_bool(inline, key)?
            }
            "ai" if command == "advise" => opt.ai = flag_bool(inline, key)?,
            "ai-cmd" if command == "advise" => opt.ai_cmd = Some(value()?),
            "i" | "input" => opt.input = value()?,
            "json" if !matches!(command, "render" | "expand") => opt.json = flag_bool(inline, key)?,
            "data" if command == "expand" => opt.data = value()?,
            "raw" if command == "expand" => opt.raw = flag_bool(inline, key)?,
            "o" | "output" if command == "render" => opt.output = value()?,
            // The last -format wins, as in v0.5.x.
            "format" | "f" if command == "render" => format = Some(value()?),
            "all" if command == "render" => all = flag_bool(inline, key)?,
            "slide" if command == "render" => {
                opt.slide = Some(value()?.parse().map_err(|_| "expected a slide number")?)
            }
            _ => return Err(format!("unknown option {flag} for {command}")),
        }
    }
    if command == "version" {
        return Ok(Some(opt));
    }
    let format = format.unwrap_or_default().trim().to_ascii_lowercase();
    if all || format == "all" {
        opt.formats = FORMATS.map(String::from).into();
    } else if !format.is_empty() {
        for f in format.split(',').map(str::trim) {
            let f = if f == "slide" { "slides" } else { f };
            if f == "all" {
                return Err("-format all cannot be combined with other formats; use --all".into());
            }
            if !known(f) {
                return Err(format!(
                    "unknown format {f:?} (allowed: {}, {}, all)",
                    FORMATS.join(", "),
                    OPT_IN.join(", ")
                ));
            }
            if !opt.formats.iter().any(|x| x == f) {
                opt.formats.push(f.into());
            }
        }
    }
    if opt.ai && opt.compact {
        return Err("--ai needs the full report".into());
    }
    if opt.output.is_empty()
        && opt.formats.len() == FORMATS.len()
        && opt.formats.iter().all(|f| FORMATS.contains(&f.as_str()))
    {
        opt.output = "sceno".into()
    }
    if opt.input.is_empty() {
        return Err("specify -i FILE".into());
    }
    if command == "render" && opt.output.is_empty() {
        return Err("specify -o BASE".into());
    }
    if opt.formats.is_empty() {
        opt.formats
            .push(output_format(&opt.output).unwrap_or("png").into());
    }
    Ok(Some(opt))
}

fn read(file: &str) -> Result<String, String> {
    let reader: Box<dyn Read> = if file == "-" {
        Box::new(io::stdin().lock())
    } else {
        Box::new(fs::File::open(file).map_err(|e| format!("{file}: {e}"))?)
    };
    let mut text = Vec::new();
    reader
        .take(sceno_rs::parser::MAX_SOURCE_BYTES as u64 + 1)
        .read_to_end(&mut text)
        .map_err(|e| format!("{file}: {e}"))?;
    if text.len() > sceno_rs::parser::MAX_SOURCE_BYTES {
        return Err(format!("{file}: source exceeds 2 MiB limit"));
    }
    String::from_utf8(text).map_err(|_| format!("{file}: source must be UTF-8"))
}

// Piping a large report to a consumer that stops early is normal CLI use.
fn output(text: &str) -> Result<(), String> {
    match io::stdout().lock().write_all(text.as_bytes()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(feature = "morrow")]
fn expand(script: &str, opt: &Options) -> Result<String, String> {
    if opt.data.is_empty() || (opt.input == "-" && opt.data == "-") {
        return Err("specify --data FILE and use stdin at most once".into());
    }
    sceno_rs::components::expand(script, &read(&opt.data)?)
}
#[cfg(not(feature = "morrow"))]
fn expand(_: &str, _: &Options) -> Result<String, String> {
    Err("rebuild with --features morrow".into())
}

/// Explains invalid KDL that a component generated. The `.mr` script is not KDL, so the
/// usual "validate, then render -i FILE" advice would point at the wrong file.
fn expand_diagnostics(opt: &Options, report: &Report, kdl: &str) -> String {
    let lines: Vec<&str> = kdl.lines().collect();
    let mut w = format!(
        "{} generated invalid KDL from {} ({} error(s)).\n\n",
        opt.input,
        opt.data,
        report.errors.len()
    );
    for e in &report.errors {
        w.push_str(&format!("error: {}: {}\n", e.code, e.message));
        if let Some(text) = e.line.checked_sub(1).and_then(|i| lines.get(i)) {
            w.push_str(&format!("  generated line {}: {}\n", e.line, text.trim()));
        }
        if !e.fix.is_empty() {
            w.push_str(&format!("  fix: {}\n", e.fix));
        }
    }
    if opt.raw {
        w.push_str("\nThe generated KDL is on stdout. Correct the component or its input and expand again.\n");
    } else {
        let input = shlex::try_quote(&opt.input).expect("argv cannot contain NUL");
        let data = shlex::try_quote(&opt.data).expect("argv cannot contain NUL");
        w.push_str(&format!(
            "\nTo inspect the generated KDL, run\n  sceno expand -i {input} --data {data} --raw > generated.kdl\n  sceno validate -i generated.kdl --json\n"
        ));
    }
    w
}

fn ai_review(command: &str, report: &serde_json::Value) -> Result<String, String> {
    use std::process::{Command, Stdio};
    let mut words = shlex::split(command)
        .ok_or("unclosed quote in AI command")?
        .into_iter();
    let mut child = Command::new(words.next().ok_or("missing AI command")?)
        .args(words)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let payload = json!({
        "task":"Suggest specific KDL edits for visual quality. Identify the slide and shape for each edit.",
        "validation_ok":report["validation_ok"],"visual_score":report["visual_score"],
        "engine_findings":report["engine"]["findings"],"recommendations":report["recommendations"],
        "visual_rules":report["visual_rules"], "stack":report["stack"], "slides":report["slides"]
    });
    let mut stdin = child.stdin.take().ok_or("AI command has no input")?;
    let writer = std::thread::spawn(move || serde_json::to_writer(&mut stdin, &payload));
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let sent = writer.join().map_err(|_| "failed to send AI prompt")?;
    if !out.status.success() {
        return Err(format!(
            "{} {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    if let Err(e) = sent
        && e.io_error_kind() != Some(io::ErrorKind::BrokenPipe)
    {
        return Err(e.to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn diagnostics(command: &str, opt: &Options, report: &Report) -> Result<(), String> {
    if opt.compact {
        return output(&format!(
            "{}\n",
            serde_json::to_string(report).map_err(|e| e.to_string())?
        ));
    }
    let mut review = None;
    if opt.json || opt.ai {
        let mut data = reports::json(command, &opt.input, version(), report);
        if opt.ai {
            let cmd = opt
                .ai_cmd
                .clone()
                .or_else(|| env::var("SCENO_AI_CMD").ok())
                .unwrap_or_default();
            let text = if cmd.trim().is_empty() {
                "Set SCENO_AI_CMD or use --ai-cmd to request an external review.".to_owned()
            } else {
                ai_review(&cmd, &data).unwrap_or_else(|e| format!("ai error: {e}"))
            };
            data["ai_review"] = json!(text);
            review = Some(text);
        }
        if opt.json {
            return output(&format!("{data:#}\n"));
        }
    }
    output(&reports::human(command, &opt.input, version(), report))?;
    if let Some(text) = review {
        output(&format!("\n{text}\n"))?
    }
    Ok(())
}

fn run(mut args: Vec<String>) -> Result<bool, String> {
    if args.is_empty() {
        return Err(HELP.into());
    }
    let name = args.remove(0);
    let command = match name.as_str() {
        "check" => "validate",
        "feedback" | "inspect" => "describe",
        "suggest" => "advise",
        "guide" | "agent" | "spec" | "goals" | "shapes" | "icons" => {
            args.insert(
                0,
                if name == "agent" {
                    "guide".into()
                } else {
                    name.clone()
                },
            );
            "docs"
        }
        other => other,
    };
    if name != command {
        eprintln!("Use sceno {command} in place of the {name} alias.")
    }
    if matches!(command, "--help" | "-h" | "help")
        || (command == "docs" && args.iter().any(|flag| is_help(flag)))
    {
        output(&format!("{HELP}\n"))?;
        return Ok(true);
    }
    let command = match command {
        "-V" | "--version" => "version",
        "init" | "docs" => {
            output(&handbook::run(command, args, version())?)?;
            return Ok(true);
        }
        "preview" => {
            preview::run(args)?;
            return Ok(true);
        }
        "version" | "validate" | "describe" | "advise" | "render" | "expand" => command,
        _ => return Err(format!("unknown command {command}\n{HELP}")),
    };
    let Some(opt) = options(command, args.into_iter())? else {
        output(&format!("{HELP}\n"))?;
        return Ok(true);
    };
    if command == "version" {
        let (version, commit, date) = (
            version(),
            option_env!("SCENO_COMMIT").unwrap_or("unknown"),
            option_env!("SCENO_BUILD_DATE").unwrap_or("unknown"),
        );
        let info =
            json!({"tool":"sceno","version":version,"commit":commit,"date":date,"engine":"rust"});
        if opt.json {
            output(&format!("{info:#}\n"))?
        } else {
            output(&format!(
                "sceno {version}\ncommit: {commit}\nbuilt: {date}\nengine: rust\n"
            ))?
        }
        return Ok(true);
    }
    let source = read(&opt.input);
    let mut expanded = None;
    let report = match source {
        Ok(source) => {
            if command == "expand" {
                expanded = Some(expand(&source, &opt)?);
            }
            evaluate_for_render(
                expanded.as_deref().unwrap_or(&source),
                !opt.no_fix,
                opt.style,
            )
        }
        Err(message) if matches!(command, "validate" | "render") => Report {
            errors: vec![sceno_rs::model::Issue {
                code: "parse_error".into(),
                message,
                fix: "Check the input path and read permissions.".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        Err(message) => return Err(message),
    };
    match command {
        "advise" if report.syntax_error && !opt.compact => {
            return Err(report.errors[0].message.clone());
        }
        "describe" if report.slides.is_empty() => {
            return Err(report
                .errors
                .first()
                .map_or_else(|| "no slides".into(), |issue| issue.message.clone()));
        }
        "validate" | "describe" | "advise" => diagnostics(command, &opt, &report)?,
        "expand" => {
            let kdl = expanded.as_deref().expect("expanded component");
            if report.ok || opt.raw {
                output(kdl)?
            }
            if !report.ok {
                eprint!("{}", expand_diagnostics(&opt, &report, kdl))
            }
        }
        _ if !report.ok => {
            if opt.json_errors {
                eprintln!(
                    "{:#}",
                    reports::json("validate", &opt.input, version(), &report)
                )
            } else {
                eprintln!(
                    "{}",
                    reports::human("validate", &opt.input, version(), &report)
                )
            }
        }
        _ => output::render(&report, &opt)?,
    }
    Ok(report.ok || matches!(command, "advise" | "describe"))
}

fn main() -> ExitCode {
    let mut args = env::args().skip(1).collect::<Vec<_>>();
    let engine = match args.first().map(String::as_str) {
        Some("--engine") if args.len() > 1 => args.drain(..2).nth(1),
        Some(s) if s.starts_with("--engine=") => Some(args.remove(0)[9..].to_string()),
        _ => env::var("SCENO_ENGINE").ok(),
    };
    let result = match engine.as_deref() {
        Some("go") => {
            // The reference tool is optional. Never run a binary from the working directory implicitly.
            let mut reference = std::process::Command::new("sceno-go");
            match reference.args(args).status() {
                Ok(status) => return ExitCode::from(status.code().unwrap_or(1) as u8),
                Err(e) => Err(format!(
                    "could not run sceno-go from PATH ({e}). Install the v0.5.4 binary as sceno-go or use --engine rust."
                )),
            }
        }
        None | Some("rust") => run(args),
        Some(other) => Err(format!("unknown engine {other}, choose rust or go")),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("sceno: {e}");
            ExitCode::from(2)
        }
    }
}
