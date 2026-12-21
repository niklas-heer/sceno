use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

fn invoke(args: &[&str], input: &str, code: i32) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_sceno"))
        .args(args)
        .args(["-i", input])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(code),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn directory(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()))
}

#[test]
fn report_commands_distinguish_invalid_input_from_failed_inspection() {
    let dir = directory("report");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("test.kdl");
    let path = file.to_str().unwrap();
    fs::write(
        &file,
        "diagram layout=free {\n shape box a \"A\" x=10 y=10\n shape box b \"B\" x=20 y=20\n}",
    )
    .unwrap();
    for (command, code) in [("validate", 1), ("describe", 0), ("advise", 0)] {
        let r = invoke(&[command, "--compact"], path, code);
        let report: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
        assert_eq!(report["ok"], false);
        assert_eq!(report["errors"][0]["code"], "collision");
    }
    let text = String::from_utf8(invoke(&["describe"], path, 0).stdout).unwrap();
    assert!(
        text.contains("overlap") && text.contains("ASCII map"),
        "{text}"
    );
    fs::write(&file, "bogus").unwrap();
    invoke(&["describe", "--json"], path, 2);
    invoke(&["advise", "--json"], path, 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_outputs_preserve_extensions_and_use_all_font_weights() {
    let dir = directory("nested");
    let file = dir.join("deeper/flow.SVG");
    let output = invoke(
        &[
            "render",
            "-o",
            file.to_str().unwrap(),
            "-format",
            "SVG, HTML",
        ],
        "../examples/fixtures/sketch-organic.kdl",
        0,
    );
    assert!(output.status.success());
    let svg = fs::read_to_string(&file).unwrap();
    assert!(svg.contains("The Inter Project Authors"));
    for weight in [400, 500, 600, 700] {
        assert!(svg.contains(&format!("font-weight:{weight};src:url(data:font/ttf")));
    }
    assert!(file.with_extension("html").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(feature = "export")]
#[test]
fn uppercase_pdf_and_format_all() {
    let dir = directory("formats");
    let file = dir.join("deck.PDF");
    let path = file.to_str().unwrap();
    invoke(&["render", "-o", path], "examples/orders.kdl", 0);
    assert!(fs::read(&file).unwrap().starts_with(b"%PDF-"));
    invoke(
        &["render", "-o", path, "-format", "all"],
        "examples/orders.kdl",
        0,
    );
    for ext in ["PDF", "svg", "png", "html", "slides.html"] {
        assert!(file.with_extension(ext).exists(), "{ext}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn validate_and_render_return_machine_readable_input_errors() {
    let dir = directory("missing");
    let path = dir.join("absent.kdl");
    let input = path.to_str().unwrap();
    let validate = invoke(&["check", "--json"], input, 1);
    let render = invoke(&["render", "-o", "absent.svg", "--json-errors"], input, 1);
    for stream in [validate.stdout, render.stderr] {
        let data: serde_json::Value = serde_json::from_slice(&stream).unwrap();
        assert_eq!(data["ok"], false);
        assert_eq!(data["errors"][0]["code"], "parse_error");
        assert!(
            data["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains(input)
        );
    }
}

#[test]
fn stages_all_requested_formats_before_replacing_previous_output() {
    let dir = directory("staged");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("flow.svg");
    fs::write(&path, "previous").unwrap();
    fs::create_dir(dir.join("flow.html")).unwrap();
    invoke(
        &["render", "-o", path.to_str().unwrap(), "--format=svg,html"],
        "examples/orders.kdl",
        2,
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "previous");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sketch_is_explicit_and_a_standalone_presentation_defaults_to_widescreen() {
    let dir = directory("styles");
    let file = dir.join("flow.svg");
    let path = file.to_str().unwrap();
    invoke(
        &["render", "-o", path, "--format=svg,slides"],
        "examples/orders.kdl",
        0,
    );
    let polished = fs::read_to_string(&file).unwrap();
    assert!(polished.contains("url(#shadow)"));
    let html = fs::read_to_string(dir.join("flow.slides.html")).unwrap();
    assert!(html.contains("viewBox=\"0 0 1920 1080\""));
    invoke(
        &["render", "-o", path, "--style=sketch"],
        "examples/orders.kdl",
        0,
    );
    let sketch = fs::read_to_string(&file).unwrap();
    assert!(!sketch.contains("url(#shadow)"));
    assert!(sketch.contains("data-node="));
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(feature = "export")]
#[test]
fn default_png_and_explicit_format_keep_user_filenames() {
    let dir = directory("default");
    let base = dir.join("name");
    invoke(
        &["render", "-o", base.to_str().unwrap()],
        "examples/orders.kdl",
        0,
    );
    assert!(
        fs::read(base.with_extension("png"))
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    let custom = base.with_extension("art");
    invoke(
        &["render", "-o", custom.to_str().unwrap(), "-format", "svg"],
        "examples/orders.kdl",
        0,
    );
    assert!(fs::read_to_string(&custom).unwrap().starts_with("<svg"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn export_preserves_dotted_names_and_checks_the_final_path() {
    let dir = directory("dotted");
    let base = dir.join("design-v1.2");
    fs::create_dir_all(&base).unwrap();
    invoke(
        &[
            "render",
            "-o",
            base.to_str().unwrap(),
            "-format",
            "html,svg",
        ],
        "examples/orders.kdl",
        0,
    );
    assert!(dir.join("design-v1.2.svg").exists());
    assert!(!dir.join("design-v1.svg").exists());
    invoke(
        &[
            "render",
            "-o",
            &format!("{}/", base.display()),
            "-format",
            "html,svg",
        ],
        "examples/orders.kdl",
        2,
    );
    invoke(
        &["render", "-o", dir.to_str().unwrap(), "-format", "html"],
        "examples/orders.kdl",
        0,
    );
    fs::remove_file(dir.with_extension("html")).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn html_keeps_the_title_and_theme_without_requiring_scripts() {
    let dir = directory("page");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("page.kdl");
    fs::write(
        &src,
        "diagram title=\"Orders & <Returns>\" background=transparent {\n shape box a \"A\"\n}",
    )
    .unwrap();
    let dest = dir.join("out.html");
    invoke(
        &[
            "render",
            "-o",
            dest.to_str().unwrap(),
            "-format",
            "html,slides",
        ],
        src.to_str().unwrap(),
        0,
    );
    for path in [&dest, &dest.with_extension("slides.html")] {
        let page = fs::read_to_string(path).unwrap();
        assert!(page.contains("<title>Orders &amp; &lt;Returns&gt;</title>"));
        assert!(page.contains("body{background:transparent;"));
        assert_eq!(page.contains("<script>"), path != &dest);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn source_limit_precedes_utf8_decoding() {
    let dir = directory("size");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("page.kdl");
    fs::write(&src, " ".repeat(sceno_rs::parser::MAX_SOURCE_BYTES) + "界").unwrap();
    let out = invoke(&["validate", "--json"], src.to_str().unwrap(), 1);
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        r["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("2 MiB")
    );
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn ai_command_preserves_quoted_arguments() {
    let out = invoke(
        &[
            "advise",
            "--json",
            "--ai",
            "--ai-cmd",
            "printf '%s' 'Keep spaces'",
        ],
        "examples/orders.kdl",
        0,
    );
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["ai_review"], "Keep spaces");
}

fn sceno(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sceno"))
        .args(args)
        .output()
        .unwrap()
}

// v0.5.x parsed flags with Go's flag package. Keep its documented spellings working.
#[test]
fn released_flag_spellings_keep_working() {
    let src = "examples/orders.kdl";
    let out = sceno(&["validate", "--i", src, "-json=false", "-fix=false"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("ok"));
    let out = sceno(&["advise", "-i", src, "-json", "-ai=false", "--no-fix=false"]);
    assert_eq!(out.status.code(), Some(0));
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(r.get("ai_review").is_none());
    let out = sceno(&["version", "-json"]);
    assert_eq!(out.status.code(), Some(0));
    let out = sceno(&["validate", "-i", src, "-json=maybe"]);
    assert_eq!(out.status.code(), Some(2));
    // Go stopped at the first positional argument and ignored the rest.
    let out = sceno(&["validate", "-i", src, "extra", "--bogus"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stderr).contains("ignoring arguments"));
}

#[test]
fn help_flag_anywhere_prints_usage_and_succeeds() {
    let dir = directory("help");
    let base = dir.join("x");
    for args in [
        &["validate", "-i", "examples/orders.kdl", "-h"][..],
        &["describe", "-help"],
        &[
            "render",
            "-i",
            "examples/orders.kdl",
            "-o",
            base.to_str().unwrap(),
            "--help",
        ],
    ] {
        let out = sceno(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("sceno render"));
    }
    assert!(!dir.exists());
}

#[test]
fn render_formats_follow_the_released_flag_rules() {
    let dir = directory("flags");
    let base = dir.join("x");
    let path = base.to_str().unwrap();
    let src = "examples/orders.kdl";
    // The last -format wins and --all=false leaves the selection alone.
    invoke(
        &[
            "render",
            "--o",
            path,
            "-format",
            "svg",
            "--format=html",
            "-all=false",
        ],
        src,
        0,
    );
    assert!(base.with_extension("html").exists());
    assert!(!base.with_extension("svg").exists());
    // Invalid selections are usage errors, not crashes, and write nothing.
    for format in ["foo", "all,svg", "svg,,html"] {
        let out = invoke(&["render", "-o", path, "-format", format], src, 2);
        assert!(String::from_utf8_lossy(&out.stderr).contains("format"));
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(feature = "export")]
#[test]
fn empty_format_uses_the_default() {
    let dir = directory("empty-format");
    let base = dir.join("x");
    invoke(
        &["render", "-o", base.to_str().unwrap(), "-format", ""],
        "examples/orders.kdl",
        0,
    );
    assert!(
        fs::read(base.with_extension("png"))
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn version_honors_the_last_json_flag_and_rejects_bad_options() {
    let out = sceno(&["version", "--json=True"]);
    assert!(out.status.success());
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["engine"], "rust");
    let out = sceno(&["version", "--json", "-json=false"]);
    assert!(out.status.success());
    assert!(out.stdout.starts_with(b"sceno "));
    for args in [
        &[][..],
        &["version", "-json=maybe"],
        &["version", "--bogus"],
    ] {
        assert_eq!(sceno(args).status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn a_filename_that_looks_like_help_is_still_a_filename() {
    let dir = directory("help-file");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("--help"), "shape box a \"A\"\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sceno"))
        .current_dir(&dir)
        .args(["validate", "-i", "--help", "--json"])
        .output()
        .unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(out.status.success());
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["ok"], true);
}

fn steps(page: &str) -> Vec<&str> {
    page.split("<template ").skip(1).collect()
}

#[test]
fn walkthrough_is_opt_in_and_names_follow_the_output_rules() {
    let dir = directory("walkthrough");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("deck.kdl");
    fs::write(
        &src,
        concat!(
            "diagram title=\"Deck\" {\n",
            "slide \"\\\"><script>alert(1)</script>\" caption=\"a & 'b' </template><!--STEPS-->/*FONTS*/\" {\nshape a \"A\"\n}\n",
            "slide \"Second\" {\nshape b \"B\"\n}\n",
            "}\n",
        ),
    )
    .unwrap();
    let input = src.to_str().unwrap();
    let base = dir.join("demo");
    let path = base.to_str().unwrap();
    let out = invoke(&["render", "-o", path, "-format", "walkthrough"], input, 0);
    let file = dir.join("demo.walkthrough.html");
    assert!(String::from_utf8_lossy(&out.stdout).contains("demo.walkthrough.html"));
    let page = fs::read_to_string(&file).unwrap();
    assert!(page.contains("@font-face{font-family:Inter;font-weight:700"));
    assert!(!page.contains("<script>alert"), "title must be escaped");
    let s = steps(&page);
    assert_eq!(s.len(), 2, "one template per slide");
    assert!(s[0].starts_with(
        "data-title=\"&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;\" data-caption=\"a &amp; &#39;b&#39; &lt;/template&gt;&lt;!--STEPS--&gt;/*FONTS*/\" data-deck=\"Deck\"><svg "
    ), "{}", &s[0][..200.min(s[0].len())]);
    assert!(s[1].starts_with("data-title=\"Second\" data-caption=\"\"><svg "));
    for step in &s {
        assert_eq!(
            step.matches("<svg ").count(),
            1,
            "exactly one slide per template"
        );
    }

    // The output name alone selects the format, and --slide gives one step.
    let named = dir.join("one.walkthrough.html");
    invoke(
        &["render", "-o", named.to_str().unwrap(), "--slide", "2"],
        input,
        0,
    );
    let one = fs::read_to_string(&named).unwrap();
    assert_eq!(steps(&one).len(), 1);
    assert!(one.contains("data-title=\"Second\""));

    // Explicit lists combine it with other formats under one base name.
    invoke(
        &["render", "-o", path, "-format", "svg,walkthrough,html"],
        input,
        0,
    );
    for name in [
        "demo-1.svg",
        "demo-2.svg",
        "demo.html",
        "demo.walkthrough.html",
    ] {
        assert!(dir.join(name).exists(), "{name}");
    }
    let named_base = dir.join("multi.walkthrough.html");
    invoke(
        &[
            "render",
            "-o",
            named_base.to_str().unwrap(),
            "-format",
            "walkthrough,html",
        ],
        input,
        0,
    );
    assert!(dir.join("multi.walkthrough.html").exists());
    assert!(dir.join("multi.html").exists());

    // --all keeps its released set and never writes a walkthrough.
    #[cfg(feature = "export")]
    {
        let all = dir.join("all");
        invoke(&["render", "-o", all.to_str().unwrap(), "--all"], input, 0);
        assert!(dir.join("all.slides.html").exists());
        assert!(!dir.join("all.walkthrough.html").exists());
    }
    assert!(
        invoke(
            &["render", "-o", path, "-format", "all,walkthrough"],
            input,
            2
        )
        .stderr
        .starts_with(b"sceno: -format all")
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_single_diagram_walkthrough_has_one_blank_caption_step() {
    let dir = directory("walkthrough-single");
    let file = dir.join("flow.walkthrough.html");
    invoke(
        &["render", "-o", file.to_str().unwrap()],
        "examples/orders.kdl",
        0,
    );
    let page = fs::read_to_string(&file).unwrap();
    let s = steps(&page);
    assert_eq!(s.len(), 1);
    assert!(s[0].contains("data-caption=\"\"><svg "));
    // Safe writes still protect sources and links.
    let link = dir.join("link.walkthrough.html");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&file, &link).unwrap();
        invoke(
            &["render", "-o", link.to_str().unwrap()],
            "examples/orders.kdl",
            2,
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), page);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn walkthrough_keeps_full_fonts_and_dark_surface_for_transparent_decks() {
    let dir = directory("unicode");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("source.kdl");
    fs::write(&src,"diagram theme=dark transparent=true {\nslide \"One\" caption=\"Übersicht\" {\nshape a \"A\"\n}\n}").unwrap();
    let dest = dir.join("out.walkthrough.html");
    invoke(
        &["render", "-o", dest.to_str().unwrap()],
        src.to_str().unwrap(),
        0,
    );
    let html = fs::read_to_string(dest).unwrap();
    assert!(html.contains("data-theme=\"dark\""));
    assert!(html.contains("data:font/ttf;base64,"));
    assert!(!html.contains("data:font/woff2;base64,"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn illustrated_style_is_measured_before_render_and_reported_at_actual_size() {
    let dir = directory("illustrated");
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("source.kdl");
    let file = input.to_str().unwrap();
    let source = include_str!("../examples/illustrated.kdl");
    let svg = dir.join("view.svg");
    let render = |args: &[&str]| {
        let mut flags = vec!["render", "-o", svg.to_str().unwrap()];
        flags.extend(args);
        invoke(&flags, file, 0);
        fs::read(&svg).unwrap()
    };
    fs::write(file, source).unwrap();
    let from_source = render(&[]);
    let classic = render(&["--style", "polished"]);
    assert_ne!(from_source, classic);
    let json: serde_json::Value =
        serde_json::from_slice(&invoke(&["describe", "--json"], file, 0).stdout).unwrap();
    let items = json["slides"][0]["engine"]["scene_stack"]["planes"]["nodes"]
        .as_array()
        .unwrap();
    let icons: Vec<_> = items
        .iter()
        .filter_map(|item| item["content"].as_array())
        .flatten()
        .filter(|item| item["kind"] == "icon")
        .collect();
    assert_eq!(icons.len(), 6);
    for icon in icons {
        assert_eq!(icon["bounds"]["w"].as_f64(), Some(88.0));
        assert_eq!(icon["bounds"]["h"].as_f64(), Some(88.0));
    }
    fs::write(file, source.replace(" style=illustrated", "")).unwrap();
    assert!(classic == render(&[]));
    assert!(from_source == render(&["--style", "illustrated"]));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn illustrated_style_errors_reproduce_with_the_suggested_command() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/worker-outage.kdl");
    invoke(&["validate"], path, 0);
    let args = ["validate", "--style", "illustrated", "--json"];
    let result = invoke(&args, path, 1);
    let data: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(data["input"], path);
    assert!(
        data["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["code"] == "collision")
    );
    assert!(
        data["agent"]["next_steps"]
            .to_string()
            .contains("--style illustrated --json")
    );
    for command in ["advise", "describe"] {
        let out = invoke(&[command, "--style", "illustrated", "--json"], path, 0);
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["input"], path);
        assert!(report.to_string().contains("edge_collision"));
    }
}

#[test]
fn legacy_engine_is_external_and_opt_in() {
    let run = |engine: &str| {
        Command::new(env!("CARGO_BIN_EXE_sceno"))
            .env("SCENO_ENGINE", "go")
            .env("PATH", directory("missing-engine"))
            .args(["--engine", engine, "version", "--json"])
            .output()
            .unwrap()
    };
    let missing = run("go");
    assert_eq!(missing.status.code(), Some(2));
    let message = String::from_utf8_lossy(&missing.stderr);
    assert!(message.contains("sceno-go from PATH"), "{message}");
    assert!(!message.contains("mask go-reference"));
    let rust = run("rust");
    assert!(rust.status.success());
    let version: serde_json::Value = serde_json::from_slice(&rust.stdout).unwrap();
    assert_eq!(version["engine"], "rust");
}
