use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

fn invoke(args: &[&str], input: &str, code: i32) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_sceno-rs"))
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
        let r = invoke(&[command, "--json"], path, code);
        let report: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
        assert_eq!(report["ok"], false);
        assert_eq!(report["errors"][0]["code"], "collision");
    }
    let text = String::from_utf8(invoke(&["describe"], path, 0).stdout).unwrap();
    assert!(text.contains("box b \"B\" at (20, 20)"), "{text}");
    fs::write(&file, "bogus").unwrap();
    invoke(&["describe", "--json"], path, 2);
    invoke(&["advise", "--json"], path, 0);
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
    assert!(String::from_utf8_lossy(&output.stderr).contains("style=sketch"));
    let svg = fs::read_to_string(&file).unwrap();
    assert!(svg.contains("The Inter Project Authors"));
    for weight in [400, 500, 600, 700] {
        assert!(svg.contains(&format!("font-weight:{weight};src:url(data:font/woff2")));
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
