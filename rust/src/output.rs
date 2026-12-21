//! Prepare every requested export before replacing any existing files.
use super::publication::{deck, walkthrough};
use super::{Options, Report, fonts, html, output, output_format, standalone, suffix};
use sceno_rs::render::{sketch_svg, svg};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

fn protected(path: &Path, export_source: Option<&str>) -> bool {
    if export_source.is_some()
        && path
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
    export_source.is_some_and(|source| {
        source != "-" && path.canonicalize().ok() == Path::new(source).canonicalize().ok()
    })
}

struct Staged {
    temp: PathBuf,
    destination: String,
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.temp);
    }
}

fn stage(
    path: String,
    export_source: Option<&str>,
    index: usize,
    bytes: &[u8],
) -> Result<Staged, String> {
    let dest = Path::new(&path);
    if protected(dest, export_source) {
        return Err(format!("refusing to overwrite {path}"));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{path}: {e}"))?;
    }
    let temp = dest.with_file_name(format!(".sceno-{}-{index}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&temp).map_err(|e| format!("{path}: {e}"))?;
    let staged = Staged {
        temp,
        destination: path,
    };
    let result = (|| -> io::Result<()> {
        if let Ok(meta) = fs::metadata(&staged.destination) {
            file.set_permissions(meta.permissions())?
        }
        file.write_all(bytes)?;
        file.sync_all()
    })();
    result.map_err(|e| format!("{}: {e}", staged.destination))?;
    Ok(staged)
}

/// Only init --force may replace KDL. Keep the same link checks and
/// stage the complete starter before replacing the previous source.
pub(super) fn replace_source(path: &str, data: &[u8]) -> Result<(), String> {
    let file = stage(path.to_owned(), None, 0, data)?;
    fs::rename(&file.temp, path).map_err(|e| format!("{path}: {e}"))
}

fn filename(opt: &Options, format: &str, number: Option<usize>) -> String {
    let path = &opt.output;
    let inferred = match output_format(path) {
        // Explicit traditional exports preserve the pre-walkthrough dotted base.
        Some("walkthrough") if !opt.formats.iter().any(|f| f == "walkthrough") => Some("html"),
        other => other,
    };
    let ext = Path::new(path).extension().and_then(|s| s.to_str());
    if opt.formats.len() == 1 && number.is_none() && ext.is_some() {
        return path.clone();
    }
    let base = match inferred {
        Some(f) => &path[..path.len() - suffix(f).len()],
        None => path.as_str(),
    };
    let suffix = if inferred == Some(format) {
        &path[base.len()..]
    } else {
        suffix(format)
    };
    match number {
        Some(n) => format!("{base}-{n}{suffix}"),
        None => format!("{base}{suffix}"),
    }
}

pub(super) fn render(report: &Report, opt: &Options) -> Result<(), String> {
    let output_path = Path::new(&opt.output);
    if opt.output.ends_with(std::path::is_separator)
        || output_path.file_name().is_none()
        || output_format(&opt.output).is_some_and(|f| {
            output_path
                .file_name()
                .unwrap()
                .eq_ignore_ascii_case(suffix(f))
        })
    {
        return Err("specify an output filename or base name".into());
    }
    if output_path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("kdl"))
    {
        return Err(format!("refusing to overwrite {}", opt.output));
    }
    let slides = match opt.slide {
        Some(n) if (1..=report.slides.len()).contains(&n) => &report.slides[n - 1..n],
        Some(_) => return Err(format!("choose a slide from 1 to {}", report.slides.len())),
        None => &report.slides[..],
    };
    let sketch = opt.style == Some(super::RenderStyle::Sketch);
    if !sketch
        && slides
            .iter()
            .any(|d| d.props.get("style").is_some_and(|s| s == "sketch"))
    {
        eprintln!(
            "KDL style=sketch sets connector routing. Use --style sketch for hand-drawn shapes."
        );
    }
    let paint = if sketch { sketch_svg } else { svg };
    let svgs: Vec<_> = slides.iter().map(paint).collect();
    let css = std::sync::LazyLock::new(fonts);
    let mut files = Vec::new();
    for format in &opt.formats {
        let format = format.as_str();
        let numbered = svgs.len() > 1 && matches!(format, "svg" | "png");
        let count = if numbered { svgs.len() } else { 1 };
        for (i, svg) in svgs.iter().take(count).enumerate() {
            let path = filename(opt, format, numbered.then_some(i + 1));
            let bytes = match format {
                "slides" if slides.len() == 1 && slides[0].aspect.is_empty() => {
                    let mut slide = slides[0].clone();
                    slide.aspect = "16x9".into();
                    deck(&[paint(&slide)], &css, &slide).into_bytes()
                }
                "slides" => deck(&svgs, &css, &slides[0]).into_bytes(),
                "html" => html(&svgs[0], &css, &slides[0]).into_bytes(),
                "walkthrough" => walkthrough(&svgs, slides)?.into_bytes(),
                "svg" => standalone(svg, &css).into_bytes(),
                #[cfg(feature = "export")]
                "pdf" => sceno_rs::export::pdf(&svgs)?,
                #[cfg(feature = "export")]
                "png" => sceno_rs::export::png(svg, 2.)?,
                #[cfg(not(feature = "export"))]
                "pdf" | "png" => return Err("rebuild with --features export".into()),
                _ => return Err(format!("unknown format {format}")),
            };
            files.push(stage(path, Some(&opt.input), files.len(), &bytes)?);
        }
    }
    let mut message = String::new();
    for file in files {
        let path = &file.destination;
        fs::rename(&file.temp, path).map_err(|e| format!("{path}: {e}"))?;
        message.push_str(&format!("wrote {path}\n"));
    }
    output(&message)
}
