use base64::{Engine, engine::general_purpose::STANDARD};
use sceno_rs::engine::{Report, evaluate};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

const HELP: &str = "sceno-rs · experimental Rust engine
  validate | advise | describe -i FILE [--json]
  render -i FILE -o BASE [-format svg,png,pdf,html,slides | --all] [--slide N]
  expand -i COMPONENT.mr --data INPUT
Use - for standard input. The default format is SVG. Use sceno for
sketch rendering, live preview and the full Go diagnostic schema.";

#[derive(Default)]
struct Options {
    input: String,
    output: String,
    data: String,
    formats: Vec<String>,
    slide: Option<usize>,
    json: bool,
}

const FORMATS: [&str; 5] = ["svg", "png", "pdf", "html", "slides"];

fn suffix(format: &str) -> &'static str {
    match format {
        "slides" => ".slides.html",
        "png" => ".png",
        "pdf" => ".pdf",
        "html" => ".html",
        "svg" => ".svg",
        _ => unreachable!("validated format"),
    }
}

fn output_format(path: &str) -> Option<&'static str> {
    let lower = path.to_ascii_lowercase();
    FORMATS
        .into_iter()
        .rev()
        .find(|f| lower.ends_with(suffix(f)))
}

fn options(command: &str, mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut opt = Options::default();
    while let Some(flag) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("missing value for {flag}"))
        };
        match flag.as_str() {
            "-i" | "--input" => opt.input = value()?,
            "--json" if !matches!(command, "render" | "expand") => opt.json = true,
            "--data" if command == "expand" => opt.data = value()?,
            "-o" | "--output" if command == "render" => opt.output = value()?,
            "-format" | "--format" | "-f" if command == "render" => {
                let formats = value()?.trim().to_ascii_lowercase();
                if formats == "all" {
                    opt.formats = FORMATS.map(String::from).into();
                    continue;
                }
                for format in formats.split(',').map(str::trim) {
                    let f = if format == "slide" { "slides" } else { format }.to_owned();
                    if !opt.formats.contains(&f) {
                        opt.formats.push(f);
                    }
                }
            }
            "--all" if command == "render" => opt.formats = FORMATS.map(String::from).into(),
            "--slide" if command == "render" => {
                opt.slide = Some(value()?.parse().map_err(|_| "expected a slide number")?)
            }
            _ => return Err(format!("unknown option {flag} for {command}")),
        }
    }
    if opt.input.is_empty() {
        return Err("specify -i FILE".into());
    }
    if command == "render" && opt.output.is_empty() {
        return Err("specify -o BASE".into());
    }
    if opt.formats.is_empty() {
        opt.formats
            .push(output_format(&opt.output).unwrap_or("svg").into());
    }
    Ok(opt)
}

fn read(file: &str) -> Result<String, String> {
    let reader: Box<dyn Read> = if file == "-" {
        Box::new(io::stdin().lock())
    } else {
        Box::new(fs::File::open(file).map_err(|e| format!("{file}: {e}"))?)
    };
    let mut text = String::new();
    reader
        .take(sceno_rs::parser::MAX_SOURCE_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("{file}: {e}"))?;
    Ok(text)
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

fn fonts() -> String {
    let mut css = format!(
        "/*{}*/",
        include_str!("../../internal/fonts/data/LICENSE.txt")
    );
    for (weight, bytes) in [
        (
            400,
            include_bytes!("../../website/public/fonts/Inter-Regular.woff2").as_slice(),
        ),
        (
            500,
            include_bytes!("../../website/public/fonts/Inter-Medium.woff2").as_slice(),
        ),
        (
            600,
            include_bytes!("../web/Inter-SemiBold.woff2").as_slice(),
        ),
        (
            700,
            include_bytes!("../../website/public/fonts/Inter-Bold.woff2").as_slice(),
        ),
    ] {
        css.push_str(&format!("@font-face{{font-family:Inter;font-weight:{weight};src:url(data:font/woff2;base64,{})}}",STANDARD.encode(bytes)));
    }
    css
}

// Isolating each slide as an image keeps SVG fragment identifiers local.
fn standalone(svg: &str, css: &str) -> String {
    svg.replacen('>', &format!("><style>{css}</style>"), 1)
}
fn html(slides: &[String], css: &str) -> String {
    let mut page = String::from(include_str!("../web/deck.html"));
    for (i, s) in slides.iter().enumerate() {
        page.push_str(&format!(
            "<section><img alt=\"Slide {}\" src=\"data:image/svg+xml;base64,{}\"></section>",
            i + 1,
            STANDARD.encode(standalone(s, css))
        ));
    }
    page
}

fn protected(path: &Path, source: &str) -> bool {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("kdl"))
        || path.is_symlink()
    {
        return true;
    }
    let Ok(meta) = path.metadata() else {
        return false;
    };
    if !meta.is_file() || meta.permissions().readonly() {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() > 1 {
            return true;
        }
    }
    source != "-" && path.canonicalize().ok() == Path::new(source).canonicalize().ok()
}

fn write(path: &str, source: &str, bytes: &[u8]) -> Result<(), String> {
    let dest = Path::new(path);
    if protected(dest, source) {
        return Err(format!("refusing to overwrite {path}"));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{path}: {e}"))?;
    }
    let tmp = dest.with_file_name(format!(".sceno-{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&tmp).map_err(|e| format!("{path}: {e}"))?;
    let result = (|| -> io::Result<()> {
        if let Ok(meta) = dest.metadata() {
            file.set_permissions(meta.permissions())?
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result.map_err(|e| format!("{path}: {e}"))
}

fn render(report: &Report, opt: &Options) -> Result<(), String> {
    if protected(Path::new(&opt.output), &opt.input) {
        return Err(format!("refusing to overwrite {}", opt.output));
    }
    let mut svgs = report.svgs();
    if let Some(n) = opt.slide {
        if !(1..=svgs.len()).contains(&n) {
            return Err(format!("choose a slide from 1 to {}", svgs.len()));
        }
        svgs = vec![svgs.remove(n - 1)];
    }
    for f in &opt.formats {
        match f.as_str() {
            "svg" | "html" | "slides" => (),
            "pdf" | "png" if cfg!(feature = "export") => (),
            "pdf" | "png" => return Err("rebuild with --features export".into()),
            _ => return Err(format!("unknown format {f}")),
        }
    }
    let css = std::sync::LazyLock::new(fonts);
    if report.slides.iter().enumerate().any(|(i, d)| {
        opt.slide.is_none_or(|n| n == i + 1) && d.props.get("style").is_some_and(|s| s == "sketch")
    }) {
        eprintln!(
            "style=sketch affects routing only. Rust paints polished shapes. Use sceno render --style sketch for sketch painting."
        );
    }
    let inferred = output_format(&opt.output);
    let base = inferred.map_or(opt.output.as_str(), |f| {
        &opt.output[..opt.output.len() - suffix(f).len()]
    });
    let filename = |format: &str, number: &str| {
        let ext = if inferred == Some(format) {
            &opt.output[base.len()..]
        } else {
            suffix(format)
        };
        format!("{base}{number}{ext}")
    };
    for f in &opt.formats {
        match f.as_str() {
            "slides" => write(
                &filename("slides", ""),
                &opt.input,
                html(&svgs, &css).as_bytes(),
            )?,
            "html" => write(
                &filename("html", ""),
                &opt.input,
                html(&svgs[..1], &css).as_bytes(),
            )?,
            #[cfg(feature = "export")]
            "pdf" => write(
                &filename("pdf", ""),
                &opt.input,
                &sceno_rs::export::pdf(&svgs)?,
            )?,
            _ => {
                for (i, svg) in svgs.iter().enumerate() {
                    let suffix = if svgs.len() > 1 {
                        format!("-{}", i + 1)
                    } else {
                        String::new()
                    };
                    let bytes = match f.as_str() {
                        "svg" => standalone(svg, &css).into_bytes(),
                        #[cfg(feature = "export")]
                        "png" => sceno_rs::export::png(svg, 2.)?,
                        _ => unreachable!(),
                    };
                    write(&filename(f, &suffix), &opt.input, &bytes)?;
                }
            }
        }
    }
    Ok(())
}

fn describe(report: &Report) -> Result<(), String> {
    use std::fmt::Write as _;
    let mut text = String::new();
    for (i, d) in report.slides.iter().enumerate() {
        writeln!(
            text,
            "Slide {} {:?} ({} shapes, {} connectors, score {}/100)",
            i + 1,
            d.title,
            d.nodes.len(),
            d.edges.len(),
            report.slide_scores[i]
        )
        .unwrap();
        for n in &d.nodes {
            let r = n.rect;
            writeln!(
                text,
                "  {} {} {:?} at ({}, {}), {} × {} px",
                n.kind, n.id, n.label, r.x, r.y, r.w, r.h
            )
            .unwrap();
        }
        for e in &d.edges {
            writeln!(text, "  {} -> {} {:?}", e.from, e.to, e.label).unwrap();
        }
    }
    output(&text)
}

fn run() -> Result<bool, String> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_default();
    match command.as_str() {
        "" | "--help" | "-h" | "help" => {
            output(&format!("{HELP}\n"))?;
            return Ok(true);
        }
        "validate" | "describe" | "advise" | "render" | "expand" => (),
        _ => return Err(format!("unknown command {command}\n{HELP}")),
    }
    let opt = options(&command, args)?;
    let mut source = read(&opt.input)?;
    if command == "expand" {
        source = expand(&source, &opt)?
    }
    let report = evaluate(&source);
    if command == "describe" && report.slides.is_empty() {
        return Err(report
            .errors
            .first()
            .map_or_else(|| "no slides".into(), |issue| issue.message.clone()));
    }
    if opt.json {
        let mut json = serde_json::to_string(&report).map_err(|e| e.to_string())?;
        json.push('\n');
        output(&json)?;
    } else {
        for issue in report.errors.iter().chain(&report.warnings) {
            let mut location = String::new();
            if issue.slide_index > 0 {
                location.push_str(&format!(" slide {}", issue.slide_index));
            }
            if issue.line > 0 {
                location.push_str(&format!(" line {}", issue.line));
            }
            eprintln!("{}{location}: {} {}", issue.code, issue.message, issue.fix);
        }
        match command.as_str() {
            "advise" => output(&format!("Visual score {}/100\n", report.visual_score))?,
            "describe" => describe(&report)?,
            _ if !report.ok => return Ok(false),
            "render" => render(&report, &opt)?,
            "expand" => output(&source)?,
            _ => output(&format!(
                "Checked {} slide(s), {} warning(s)\n",
                report.slides.len(),
                report.warnings.len()
            ))?,
        }
    }
    Ok(report.ok || matches!(command.as_str(), "advise" | "describe"))
}
fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("sceno-rs: {e}");
            ExitCode::from(2)
        }
    }
}
