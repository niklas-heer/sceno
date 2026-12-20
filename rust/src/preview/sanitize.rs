//! Rebuilds renderer SVG as inert markup before it enters the preview DOM.
//!
//! Mirrors Go `internal/preview/sanitize.go`: only passive SVG geometry is
//! kept. Animation, HTML integration points, resource images, links, styles
//! and executable elements are removed with their whole subtree. Malformed
//! XML fails closed and returns an empty string. Unlike Go, `color` is kept
//! (paint-checked) because Rust icons paint with `currentColor`.

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
const MAX_DEPTH: usize = 256;

const ELEMENTS: &str = "svg g defs symbol use path rect circle ellipse line polyline polygon text tspan textPath title desc marker filter feDropShadow feGaussianBlur feOffset feBlend feColorMatrix feComposite feFlood feMerge feMergeNode linearGradient radialGradient stop clipPath mask pattern";
const ATTRIBUTES: &str = "id class color viewBox preserveAspectRatio x y x1 y1 x2 y2 cx cy r rx ry width height d points transform opacity fill fill-opacity fill-rule stroke stroke-width stroke-opacity stroke-dasharray stroke-dashoffset stroke-linecap stroke-linejoin stroke-miterlimit clip-rule font-family font-size font-weight font-style text-anchor dominant-baseline alignment-baseline baseline-shift dx dy rotate textLength lengthAdjust startOffset method spacing markerWidth markerHeight markerUnits refX refY orient filter filterUnits primitiveUnits stdDeviation result in in2 mode operator k1 k2 k3 k4 type values flood-color flood-opacity color-interpolation-filters gradientUnits gradientTransform spreadMethod offset stop-color stop-opacity fx fy fr clip-path clipPathUnits mask maskUnits maskContentUnits patternUnits patternContentUnits patternTransform marker-start marker-mid marker-end vector-effect role aria-label aria-hidden";
const PAINT: &str = "fill stroke color flood-color stop-color";
const REFERENCES: &str = "filter clip-path mask marker-start marker-mid marker-end";

fn listed(list: &str, name: &str) -> bool {
    list.split(' ').any(|w| w == name)
}

/// Returns an inert copy of `source`, or an empty string when the markup is
/// malformed or its root is not an SVG element.
pub fn safe_svg(source: &str) -> String {
    let mut p = Parser {
        s: source.as_bytes(),
        src: source,
        i: 0,
        out: String::with_capacity(source.len()),
    };
    match p.document() {
        Some(()) => p.out,
        None => String::new(),
    }
}

struct Parser<'a> {
    s: &'a [u8],
    src: &'a str,
    i: usize,
    out: String,
}

struct Start {
    prefix: Option<String>,
    local: String,
    attrs: Vec<(String, String)>,
    empty: bool,
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.src[self.i..]
    }
    fn eat(&mut self, token: &str) -> bool {
        if self.rest().starts_with(token) {
            self.i += token.len();
            true
        } else {
            false
        }
    }
    fn skip_ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\t' | b'\r' | b'\n') {
            self.i += 1;
        }
    }
    fn until(&mut self, end: &str) -> Option<&str> {
        let at = self.rest().find(end)?;
        let text = &self.src[self.i..self.i + at];
        self.i += at + end.len();
        Some(text)
    }

    fn document(&mut self) -> Option<()> {
        let mut seen_root = false;
        loop {
            self.skip_ws();
            if self.i >= self.s.len() {
                break;
            }
            if self.eat("<?") {
                let body = self.until("?>")?;
                if seen_root || !(body == "xml" || body.starts_with("xml ")) {
                    return None;
                }
            } else if self.eat("<!--") {
                self.until("-->")?;
            } else if self.rest().starts_with('<') && !self.rest().starts_with("</") {
                let start = self.start_tag()?;
                if seen_root || start.prefix.is_some() || start.local != "svg" {
                    return None;
                }
                if let Some(ns) = attr(&start, "xmlns")
                    && ns != SVG_NS
                {
                    return None;
                }
                seen_root = true;
                self.element(start, true, 0, true)?;
            } else {
                return None;
            }
        }
        seen_root.then_some(())
    }

    fn name(&mut self) -> Option<String> {
        let start = self.i;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            let ok = c.is_ascii_alphanumeric() || matches!(c, b'_' | b':' | b'.' | b'-');
            if !ok {
                break;
            }
            self.i += 1;
        }
        let name = &self.src[start..self.i];
        let first = name.bytes().next()?;
        (first.is_ascii_alphabetic() || first == b'_').then(|| name.to_owned())
    }

    fn start_tag(&mut self) -> Option<Start> {
        if !self.eat("<") {
            return None;
        }
        let qualified = self.name()?;
        let (prefix, local) = split(&qualified)?;
        let mut attrs: Vec<(String, String)> = Vec::new();
        loop {
            let before = self.i;
            self.skip_ws();
            if self.eat("/>") {
                return Some(Start {
                    prefix,
                    local,
                    attrs,
                    empty: true,
                });
            }
            if self.eat(">") {
                return Some(Start {
                    prefix,
                    local,
                    attrs,
                    empty: false,
                });
            }
            if self.i == before {
                return None; // attributes must be separated by whitespace
            }
            let name = self.name()?;
            self.skip_ws();
            if !self.eat("=") {
                return None;
            }
            self.skip_ws();
            let quote = *self.s.get(self.i)?;
            if quote != b'"' && quote != b'\'' {
                return None;
            }
            self.i += 1;
            let raw = self.until(if quote == b'"' { "\"" } else { "'" })?;
            if raw.contains('<') {
                return None;
            }
            let value = unescape(raw)?;
            if attrs.iter().any(|(n, _)| *n == name) {
                return None; // duplicate XML attribute
            }
            attrs.push((name, value));
        }
    }

    /// Copies an allowed element, or parses and drops a disallowed subtree so
    /// malformed markup inside it still fails closed.
    fn element(&mut self, start: Start, root: bool, depth: usize, emit: bool) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        let declared = attr(&start, "xmlns");
        let keep = emit
            && start.prefix.is_none()
            && declared.is_none_or(|ns| ns == SVG_NS)
            && listed(ELEMENTS, &start.local);
        let mut kept = Vec::new();
        if keep {
            if root {
                kept.push(("xmlns".to_owned(), SVG_NS.to_owned()));
            }
            for (name, value) in &start.attrs {
                if let Some(clean) = safe_attribute(&start, name, value) {
                    if kept.iter().any(|(n, _)| *n == clean.0) {
                        return None; // ambiguous SVG attribute
                    }
                    kept.push(clean);
                }
            }
            self.out.push('<');
            self.out.push_str(&start.local);
            for (name, value) in &kept {
                self.out.push(' ');
                self.out.push_str(name);
                self.out.push_str("=\"");
                escape_into(&mut self.out, value, true);
                self.out.push('"');
            }
            self.out.push('>');
        }
        if !start.empty {
            self.content(&start, keep, depth)?;
        }
        if keep {
            self.out.push_str("</");
            self.out.push_str(&start.local);
            self.out.push('>');
        }
        Some(())
    }

    fn content(&mut self, start: &Start, keep: bool, depth: usize) -> Option<()> {
        let qualified = match &start.prefix {
            Some(p) => format!("{p}:{}", start.local),
            None => start.local.clone(),
        };
        loop {
            if self.i >= self.s.len() {
                return None;
            }
            if self.eat("</") {
                let name = self.name()?;
                self.skip_ws();
                if name != qualified || !self.eat(">") {
                    return None;
                }
                return Some(());
            }
            if self.eat("<!--") {
                self.until("-->")?;
            } else if self.eat("<![CDATA[") {
                let text = self.until("]]>")?.to_owned();
                if keep {
                    escape_into(&mut self.out, &text, false);
                }
            } else if self.rest().starts_with("<!") || self.rest().starts_with("<?") {
                return None; // unsupported XML directive in SVG
            } else if self.rest().starts_with('<') {
                let child = self.start_tag()?;
                self.element(child, false, depth + 1, keep)?;
            } else {
                let end = self.rest().find('<').map_or(self.s.len(), |n| self.i + n);
                let raw = &self.src[self.i..end];
                self.i = end;
                let text = unescape(raw)?;
                if keep {
                    escape_into(&mut self.out, &text, false);
                }
            }
        }
    }
}

fn split(qualified: &str) -> Option<(Option<String>, String)> {
    match qualified.split_once(':') {
        Some((p, l)) if !p.is_empty() && !l.is_empty() && !l.contains(':') => {
            Some((Some(p.to_owned()), l.to_owned()))
        }
        Some(_) => None,
        None => Some((None, qualified.to_owned())),
    }
}

fn attr<'a>(start: &'a Start, name: &str) -> Option<&'a str> {
    start
        .attrs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

fn safe_attribute(start: &Start, name: &str, raw: &str) -> Option<(String, String)> {
    let value = raw.trim();
    if name == "xml:space" {
        return matches!(value, "preserve" | "default")
            .then(|| (name.to_owned(), value.to_owned()));
    }
    let (prefix, local) = split(name)?;
    if local.to_ascii_lowercase().starts_with("on") {
        return None;
    }
    if local == "href" {
        let xlink = prefix
            .as_deref()
            .is_some_and(|p| attr(start, &format!("xmlns:{p}")).is_none_or(|ns| ns == XLINK_NS));
        return ((prefix.is_none() || xlink) && fragment(value))
            .then(|| ("href".to_owned(), value.to_owned()));
    }
    if prefix.is_some() || !listed(ATTRIBUTES, &local) {
        return None;
    }
    if listed(PAINT, &local) {
        return (color(value) || reference(value)).then(|| (local, value.to_owned()));
    }
    if listed(REFERENCES, &local) {
        return (value == "none" || reference(value)).then(|| (local, value.to_owned()));
    }
    let lower = value.to_ascii_lowercase();
    if value.contains(['\\', '<', '>', '\0'])
        || lower.contains("url(")
        || lower.contains("javascript:")
        || lower.contains("data:")
        || value.contains("://")
    {
        return None;
    }
    Some((local, raw.to_owned()))
}

fn fragment(value: &str) -> bool {
    let Some(id) = value.strip_prefix('#') else {
        return false;
    };
    let mut bytes = id.bytes();
    bytes
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && bytes.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b':' | b'-'))
}

fn reference(value: &str) -> bool {
    let Some(inner) = value.strip_prefix("url(").and_then(|v| v.strip_suffix(')')) else {
        return false;
    };
    let inner = inner.trim();
    let unquoted = [('\'', '\''), ('"', '"')]
        .into_iter()
        .find_map(|(a, b)| {
            (inner.len() >= 2 && inner.starts_with(a) && inner.ends_with(b))
                .then(|| &inner[1..inner.len() - 1])
        })
        .unwrap_or(inner);
    fragment(unquoted)
}

fn color(value: &str) -> bool {
    sceno_rs::render::valid_color(value).is_some()
}

fn unescape(raw: &str) -> Option<String> {
    if !raw.contains('&') {
        return Some(raw.to_owned());
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let end = rest[at..].find(';')? + at;
        let entity = &rest[at + 1..end];
        let ch = match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code =
                    if let Some(hex) = entity.strip_prefix("#x").or(entity.strip_prefix("#X")) {
                        u32::from_str_radix(hex, 16).ok()?
                    } else {
                        entity.strip_prefix('#')?.parse().ok()?
                    };
                char::from_u32(code).filter(|c| *c != '\0')?
            }
        };
        out.push(ch);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

fn escape_into(out: &mut String, text: &str, attribute: bool) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&#34;"),
            '\'' if attribute => out.push_str("&#39;"),
            '\n' if attribute => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            '\t' if attribute => out.push_str("&#x9;"),
            _ => out.push(c),
        }
    }
}
