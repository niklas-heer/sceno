//! HTML pages around exported diagrams: deck titles, deck control variables and
//! sketch page colors.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn render(name: &str, kdl: &str, args: &[&str]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("page-theme-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in.kdl");
    fs::write(&input, kdl).unwrap();
    let out = dir.join("out");
    let output = Command::new(env!("CARGO_BIN_EXE_sceno"))
        .args(["render", "-i", input.to_str().unwrap(), "-o"])
        .arg(&out)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    dir
}

fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap()
}

/// The `:root{...}` block the deck page declares.
fn root_vars(html: &str) -> &str {
    let start = html.find(":root{").expect("deck declares :root variables");
    let end = start + html[start..].find('}').unwrap();
    &html[start..=end]
}

const DECK: &str = "diagram title=\"Platform <Tour> & more\" {\nslide \"First slide\" {\nshape a \"A\"\n}\nslide \"Second\" {\nshape b \"B\"\n}\n}";

#[test]
fn multi_slide_decks_are_named_after_the_diagram() {
    let dir = render("deck-title", DECK, &["-format", "slides"]);
    let html = read(&dir, "out.slides.html");
    assert!(
        html.contains("<title>Platform &lt;Tour&gt; &amp; more</title>"),
        "{}",
        &html[..html.find("</title>").unwrap() + 8]
    );
    assert!(!html.contains("<title>First slide</title>"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unnamed_decks_keep_the_first_slide_title_and_standalone_html_is_unchanged() {
    let unnamed = DECK.replace(" title=\"Platform <Tour> & more\"", "");
    let dir = render("unnamed", &unnamed, &["-format", "slides"]);
    assert!(read(&dir, "out.slides.html").contains("<title>First slide</title>"));
    fs::remove_dir_all(dir).unwrap();

    let dir = render("standalone", DECK, &["-format", "html", "--slide", "2"]);
    assert!(read(&dir, "out.html").contains("<title>Second</title>"));
    fs::remove_dir_all(dir).unwrap();

    let single = "diagram title=\"Solo\" {\nshape a \"A\"\n}";
    let dir = render("single", single, &["-format", "html,slides"]);
    assert!(read(&dir, "out.html").contains("<title>Solo</title>"));
    assert!(read(&dir, "out.slides.html").contains("<title>Solo</title>"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn deck_pages_expose_resolved_control_variables() {
    let dir = render("light-vars", DECK, &["-format", "slides"]);
    let vars = read(&dir, "out.slides.html");
    assert_eq!(
        root_vars(&vars),
        ":root{--background:#fafafa;--foreground:#09090b;--card:#ffffff;--border:#e4e4e7;--muted:#f4f4f5;--accent:#7c3aed}"
    );
    fs::remove_dir_all(dir).unwrap();

    // Aliases resolve in source order; the parser rejects invalid colors.
    let themed = DECK.replace(
        "title=",
        "theme=dark var.text=\"#eeeeee\" fg=\"#dddddd\" var.card=\"#111111\" muted=\"rgb(1,2,3)\" accent=\"#ff00ff\" bg=transparent title=",
    );
    let dir = render("dark-vars", &themed, &["-format", "slides"]);
    let html = read(&dir, "out.slides.html");
    assert_eq!(
        root_vars(&html),
        ":root{--background:transparent;--foreground:#dddddd;--card:#111111;--border:#3f3f46;--muted:rgb(1,2,3);--accent:#ff00ff}"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sketch_pages_follow_the_sketch_canvas() {
    let light = "diagram title=\"S\" {\nshape a \"A\"\n}";
    let dir = render(
        "sketch-light",
        light,
        &["-format", "html", "--style=sketch"],
    );
    assert!(read(&dir, "out.html").contains("body{background:#ffffff;color:#1e1e1e}"));
    fs::remove_dir_all(dir).unwrap();

    let dark = "diagram title=\"S\" theme=dark {\nshape a \"A\"\n}";
    let dir = render(
        "sketch-dark",
        dark,
        &["-format", "html,slides", "--style=sketch"],
    );
    let html = read(&dir, "out.html");
    assert!(
        html.contains("body{background:#09090b;color:#e9ecef}"),
        "{html:.400}"
    );
    assert!(!html.contains("fill=\"#ffffff\""));
    let deck = read(&dir, "out.slides.html");
    assert!(
        root_vars(&deck)
            .starts_with(":root{--background:#09090b;--foreground:#e9ecef;--card:#18181b")
    );
    fs::remove_dir_all(dir).unwrap();

    let clear = "diagram title=\"S\" background=transparent {\nshape a \"A\"\n}";
    let dir = render(
        "sketch-clear",
        clear,
        &["-format", "html,svg", "--style=sketch"],
    );
    assert!(read(&dir, "out.html").contains("body{background:transparent;color:#1e1e1e}"));
    let svg = read(&dir, "out.svg");
    assert!(!svg.contains("fill=\"#ffffff\""), "{svg:.300}");
    fs::remove_dir_all(dir).unwrap();
}
