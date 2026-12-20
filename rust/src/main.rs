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
                opt.formats.extend(value()?.split(',').map(String::from))
            }
            "--all" if command == "render" => {
                opt.formats = "svg,png,pdf,html,slides"
                    .split(',')
                    .map(String::from)
                    .collect()
            }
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
        let format = if opt.output.ends_with(".slides.html") {
            "slides"
        } else {
            Path::new(&opt.output)
                .extension()
                .and_then(|ext| ext.to_str())
                .filter(|ext| matches!(*ext, "png" | "pdf" | "html"))
                .unwrap_or("svg")
        };
        opt.formats.push(format.into())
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
    let mut css = String::new();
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
    let mut base = opt.output.as_str();
    for ext in [".slides.html", ".svg", ".html", ".pdf", ".png"] {
        if let Some(stem) = base.strip_suffix(ext) {
            base = stem;
            break;
        }
    }
    for f in &opt.formats {
        match f.as_str() {
            "slides" => write(
                &format!("{base}.slides.html"),
                &opt.input,
                html(&svgs, &css).as_bytes(),
            )?,
            "html" => write(
                &format!("{base}.html"),
                &opt.input,
                html(&svgs[..1], &css).as_bytes(),
            )?,
            #[cfg(feature = "export")]
            "pdf" => write(
                &format!("{base}.pdf"),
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
                    write(&format!("{base}{suffix}.{f}"), &opt.input, &bytes)?;
                }
            }
        }
    }
    Ok(())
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
    if opt.json || command == "describe" {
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
        if report.ok {
            match command.as_str() {
                "advise" => output(&format!("Visual score {}/100\n", report.visual_score))?,
                "render" => render(&report, &opt)?,
                "expand" => output(&source)?,
                _ => output(&format!(
                    "Checked {} slide(s), {} warning(s)\n",
                    report.slides.len(),
                    report.warnings.len()
                ))?,
            }
        }
    }
    Ok(report.ok)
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
