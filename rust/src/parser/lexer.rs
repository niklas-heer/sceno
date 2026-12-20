//! Line tokenizer for the sceno KDL dialect. Mirrors `internal/spec/kdl.go`:
//! one physical line holds one or more statements, strings use JSON-like
//! escapes, and `key=value` pairs become property tokens.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Word,
    Str,
    Num,
    Bool,
    Prop,
    Arrow,
}

/// One token. `text` is the decoded string, the literal source of a number or
/// word, or `true`/`false` for booleans. Properties carry their value kind in
/// `vkind`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Tok {
    pub kind: Kind,
    pub text: String,
    pub num: f64,
    pub flag: bool,
    pub key: String,
    pub vkind: Kind,
}

impl Tok {
    fn new(kind: Kind, text: String) -> Self {
        Tok {
            kind,
            text,
            num: 0.0,
            flag: false,
            key: String::new(),
            vkind: kind,
        }
    }

    pub fn is_word(&self, word: &str) -> bool {
        self.kind == Kind::Word && self.text == word
    }

    /// Renders a token for diagnostics like Go's `tokText`.
    pub fn describe(&self) -> String {
        let kind = if self.kind == Kind::Prop {
            if self.key.is_empty() {
                return "property".to_string();
            }
            self.vkind
        } else {
            self.kind
        };
        match kind {
            Kind::Str => format!("string {}", quote(&self.text)),
            Kind::Num => format!("number {}", self.text),
            Kind::Bool => self.flag.to_string(),
            Kind::Arrow => "\"->\"".to_string(),
            _ => quote(&self.text),
        }
    }
}

/// Quotes a value for messages, escaping like Go's `%q` for common cases.
pub(super) fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Removes a `//` comment that starts outside a quoted string. Escaped quotes
/// do not end a string, so URLs and code in values keep their slashes.
pub(super) fn strip_comment(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    let mut quoted = false;
    let mut i = 0;
    while i < bytes.len() {
        if quoted && bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            quoted = !quoted;
        } else if !quoted && bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            return &raw[..i];
        }
        i += 1;
    }
    raw
}

fn read_quoted(chars: &[char], start: usize) -> Result<(String, usize), String> {
    let mut out = String::new();
    let mut i = start + 1;
    while i < chars.len() {
        match chars[i] {
            '"' => return Ok((out, i + 1)),
            '\\' => {
                i += 1;
                let Some(&escaped) = chars.get(i) else {
                    return Err("unterminated escape in quoted string".to_string());
                };
                match escaped {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    '"' | '\\' | '/' => out.push(escaped),
                    other => return Err(format!("invalid escape \\{other} in quoted string")),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    Err("unterminated quoted string".to_string())
}

/// Parses a float like Go's `strconv.ParseFloat`: decimal and hexadecimal
/// (`0x1p4`) literals, `_` digit separators where Go syntax allows them
/// (`1_000`), and `inf`/`infinity`/`nan`. Out-of-range literals become
/// infinities so validation can reject them instead of defaulting to zero.
pub(super) fn parse_number(text: &str) -> Option<f64> {
    if let Some(value) = special_float(text) {
        return Some(value);
    }
    let (negative, body) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if body.contains('_') && !underscore_ok(text) {
        return None;
    }
    let digits: String = body.chars().filter(|c| *c != '_').collect();
    let b = digits.as_bytes();
    let value = if b.len() > 2 && b[0] == b'0' && b[1].eq_ignore_ascii_case(&b'x') {
        parse_hex_float(&digits[2..])?
    } else {
        // Rust accepts only digits, one dot and an exponent here, matching Go,
        // once signs and special words are handled above.
        if !digits
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-'))
            || !digits.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        {
            return None;
        }
        digits.parse::<f64>().ok()?
    };
    Some(if negative { -value } else { value })
}

/// Go `special`: `[+-]inf`, `[+-]infinity` and unsigned `nan`, any case.
fn special_float(text: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    match lower.as_str() {
        "nan" => Some(f64::NAN),
        "inf" | "+inf" | "infinity" | "+infinity" => Some(f64::INFINITY),
        "-inf" | "-infinity" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}

/// Go `underscoreOK`: `_` only between digits or after a base prefix.
fn underscore_ok(text: &str) -> bool {
    let s = text.strip_prefix(['+', '-']).unwrap_or(text).as_bytes();
    let mut saw = b'^';
    let mut i = 0;
    let mut hex = false;
    if s.len() >= 2 && s[0] == b'0' && matches!(s[1].to_ascii_lowercase(), b'b' | b'o' | b'x') {
        i = 2;
        saw = b'0';
        hex = s[1].eq_ignore_ascii_case(&b'x');
    }
    while i < s.len() {
        let c = s[i];
        i += 1;
        if c.is_ascii_digit() || (hex && c.is_ascii_hexdigit()) {
            saw = b'0';
            continue;
        }
        if c == b'_' {
            if saw != b'0' {
                return false;
            }
            saw = b'_';
            continue;
        }
        if saw == b'_' {
            return false;
        }
        saw = b'!';
    }
    saw != b'_'
}

/// Hexadecimal mantissa with a mandatory binary exponent: `1.8p1` (after `0x`).
fn parse_hex_float(s: &str) -> Option<f64> {
    let (mantissa, exponent) = s.split_once(['p', 'P'])?;
    let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if int.is_empty() && frac.is_empty() {
        return None;
    }
    let mut value = 0.0f64;
    for c in int.chars().chain(frac.chars()) {
        value = value * 16.0 + f64::from(c.to_digit(16)?);
    }
    let exp_digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
    if exp_digits.is_empty() || !exp_digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let exp: i32 = exponent.parse().unwrap_or(if exponent.starts_with('-') {
        i32::MIN / 2
    } else {
        i32::MAX / 2
    });
    let shift = i64::from(exp) - 4 * frac.len() as i64;
    Some(value * 2f64.powi(shift.clamp(-2000, 2000) as i32))
}

fn parse_value(s: &str) -> Tok {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        return Tok::new(Kind::Str, s.trim_matches('"').to_string());
    }
    if s == "true" || s == "false" {
        let mut tok = Tok::new(Kind::Bool, s.to_string());
        tok.flag = s == "true";
        return tok;
    }
    if let Some(n) = parse_number(s) {
        let mut tok = Tok::new(Kind::Num, s.to_string());
        tok.num = n;
        return tok;
    }
    Tok::new(Kind::Word, s.to_string())
}

/// Tokenizes one comment-free line.
pub(super) fn tokenize(line: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = line.chars().collect();
    let is_arrow = |i: usize| i + 1 < chars.len() && chars[i] == '-' && chars[i + 1] == '>';
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        if is_arrow(i) {
            out.push(Tok::new(Kind::Arrow, "->".to_string()));
            i += 2;
            continue;
        }
        if chars[i] == '"' {
            let (value, next) = read_quoted(&chars, i)?;
            out.push(Tok::new(Kind::Str, value));
            i = next;
            continue;
        }
        let start = i;
        while i < chars.len()
            && !chars[i].is_whitespace()
            && chars[i] != '='
            && chars[i] != '"'
            && !is_arrow(i)
        {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        if i < chars.len() && chars[i] == '=' {
            i += 1;
            let mut tok = if i < chars.len() && chars[i] == '"' {
                let (value, next) = read_quoted(&chars, i)?;
                i = next;
                Tok::new(Kind::Str, value)
            } else {
                let start = i;
                while i < chars.len() && !chars[i].is_whitespace() && !is_arrow(i) {
                    i += 1;
                }
                let value: String = chars[start..i].iter().collect();
                parse_value(&value)
            };
            tok.key = word;
            tok.vkind = tok.kind;
            tok.kind = Kind::Prop;
            out.push(tok);
            continue;
        }
        out.push(parse_value(&word));
    }
    Ok(out)
}
