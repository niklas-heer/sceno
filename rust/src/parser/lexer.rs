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

/// Parses a float like Go's `strconv.ParseFloat`: out-of-range literals become
/// infinities so validation can reject them instead of defaulting to zero.
pub(super) fn parse_number(text: &str) -> Option<f64> {
    let (negative, body) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if body.is_empty() || body.starts_with(['+', '-']) {
        return None;
    }
    let value: f64 = body.parse().ok()?;
    Some(if negative { -value } else { value })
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
