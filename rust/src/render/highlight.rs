//! Minimal syntax highlighter for code blocks (go, json, yaml, bash, kdl).
//! Ported from Go `internal/highlight`, scanning characters instead of bytes
//! so multi-byte text never splits.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Keyword,
    Str,
    Comment,
    Number,
}

pub type Span = (String, Kind);

/// Splits one code line into colored spans.
pub fn tokenize(lang: &str, code: &str) -> Vec<Span> {
    match lang.trim().to_ascii_lowercase().as_str() {
        "go" | "golang" => scan(
            code,
            &[
                "package",
                "import",
                "func",
                "return",
                "if",
                "else",
                "for",
                "range",
                "switch",
                "case",
                "default",
                "type",
                "struct",
                "interface",
                "map",
                "chan",
                "go",
                "defer",
                "var",
                "const",
                "nil",
                "true",
                "false",
            ],
            "//",
            Some(("/*", "*/")),
        ),
        "json" => scan(code, &["true", "false", "null"], "", None),
        "yaml" | "yml" => yaml(code),
        "bash" | "sh" | "shell" | "zsh" => scan(
            code,
            &[
                "if", "then", "else", "fi", "for", "do", "done", "echo", "export", "cd", "exit",
            ],
            "#",
            None,
        ),
        "kdl" => scan(
            code,
            &["diagram", "slide", "shape", "edge", "layout", "theme"],
            "//",
            None,
        ),
        _ => vec![(code.to_string(), Kind::Plain)],
    }
}

fn yaml(code: &str) -> Vec<Span> {
    let mut out = Vec::new();
    for (i, line) in code.split('\n').enumerate() {
        if i > 0 {
            out.push(("\n".to_string(), Kind::Plain));
        }
        if line.trim().starts_with('#') {
            out.push((line.to_string(), Kind::Comment));
        } else if let Some(idx) = line.find(':').filter(|&i| i > 0) {
            out.push((line[..idx].to_string(), Kind::Keyword));
            out.push((line[idx..].to_string(), Kind::Plain));
        } else {
            out.push((line.to_string(), Kind::Plain));
        }
    }
    merge(out)
}

fn scan(
    code: &str,
    keywords: &[&str],
    line_comment: &str,
    block: Option<(&str, &str)>,
) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut i = 0;
    while i < code.len() {
        let rest = &code[i..];
        if !line_comment.is_empty() && rest.starts_with(line_comment) {
            let end = rest.find('\n').unwrap_or(rest.len());
            out.push((rest[..end].to_string(), Kind::Comment));
            i += end;
            continue;
        }
        if let Some((start, end)) = block
            && let Some(body) = rest.strip_prefix(start)
        {
            let len = body
                .find(end)
                .map(|j| start.len() + j + end.len())
                .unwrap_or(rest.len());
            out.push((rest[..len].to_string(), Kind::Comment));
            i += len;
            continue;
        }
        let ch = rest.chars().next().unwrap_or(' ');
        if matches!(ch, '"' | '\'' | '`') {
            let len = string_len(rest, ch);
            out.push((rest[..len].to_string(), Kind::Str));
            i += len;
            continue;
        }
        if ch.is_ascii_digit() {
            let len = rest
                .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == 'x'))
                .unwrap_or(rest.len());
            out.push((rest[..len].to_string(), Kind::Number));
            i += len;
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let len = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let word = &rest[..len];
            let kind = if keywords.contains(&word) {
                Kind::Keyword
            } else {
                Kind::Plain
            };
            out.push((word.to_string(), kind));
            i += len;
            continue;
        }
        out.push((ch.to_string(), Kind::Plain));
        i += ch.len_utf8();
    }
    merge(out)
}

fn string_len(rest: &str, quote: char) -> usize {
    let mut chars = rest.char_indices().skip(1);
    while let Some((idx, c)) = chars.next() {
        if c == '\\' {
            chars.next();
            continue;
        }
        if c == quote {
            return idx + c.len_utf8();
        }
    }
    rest.len()
}

fn merge(spans: Vec<Span>) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::with_capacity(spans.len());
    for (text, kind) in spans {
        match out.last_mut() {
            Some((last, k)) if *k == kind => last.push_str(&text),
            _ => out.push((text, kind)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn go_line_highlights_keywords_strings_and_comments() {
        let spans = tokenize("go", r#"func main() { x := "hi" // note"#);
        assert_eq!(spans[0], ("func".to_string(), Kind::Keyword));
        assert!(spans.contains(&("\"hi\"".to_string(), Kind::Str)));
        assert_eq!(
            spans.last().unwrap(),
            &("// note".to_string(), Kind::Comment)
        );
        let joined: String = spans.iter().map(|s| s.0.as_str()).collect();
        assert_eq!(joined, r#"func main() { x := "hi" // note"#);
    }

    #[test]
    fn unicode_and_unterminated_input_round_trip() {
        for code in ["naïve = \"ü", "/* open", "日本 42.5x"] {
            let joined: String = tokenize("go", code).into_iter().map(|s| s.0).collect();
            assert_eq!(joined, code);
        }
    }

    #[test]
    fn unknown_language_is_plain() {
        assert_eq!(
            tokenize("cobol", "MOVE"),
            vec![("MOVE".to_string(), Kind::Plain)]
        );
    }
}
