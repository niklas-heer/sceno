//! Closed color grammar shared with `internal/theme`. Colors are copied into
//! SVG attributes and CSS, so anything else is rejected at parse time.

pub(super) const COLOR_SYNTAX: &str = "#rgb, #rrggbb (optionally with alpha), rgb(), rgba(), hsl(), hsla(), a CSS color name, none, or transparent";

/// CSS named colors accepted by the Go engine, sorted for binary search.
const NAMED: &[&str] = &[
    "aliceblue",
    "antiquewhite",
    "aqua",
    "aquamarine",
    "azure",
    "beige",
    "bisque",
    "black",
    "blanchedalmond",
    "blue",
    "blueviolet",
    "brown",
    "burlywood",
    "cadetblue",
    "chartreuse",
    "chocolate",
    "coral",
    "cornflowerblue",
    "cornsilk",
    "crimson",
    "cyan",
    "darkblue",
    "darkcyan",
    "darkgoldenrod",
    "darkgray",
    "darkgreen",
    "darkgrey",
    "darkkhaki",
    "darkmagenta",
    "darkolivegreen",
    "darkorange",
    "darkorchid",
    "darkred",
    "darksalmon",
    "darkseagreen",
    "darkslateblue",
    "darkslategray",
    "darkslategrey",
    "darkturquoise",
    "darkviolet",
    "deeppink",
    "deepskyblue",
    "dimgray",
    "dimgrey",
    "dodgerblue",
    "firebrick",
    "floralwhite",
    "forestgreen",
    "fuchsia",
    "gainsboro",
    "ghostwhite",
    "gold",
    "goldenrod",
    "gray",
    "green",
    "greenyellow",
    "grey",
    "honeydew",
    "hotpink",
    "indianred",
    "indigo",
    "ivory",
    "khaki",
    "lavender",
    "lavenderblush",
    "lawngreen",
    "lemonchiffon",
    "lightblue",
    "lightcoral",
    "lightcyan",
    "lightgoldenrodyellow",
    "lightgray",
    "lightgreen",
    "lightgrey",
    "lightpink",
    "lightsalmon",
    "lightseagreen",
    "lightskyblue",
    "lightslategray",
    "lightslategrey",
    "lightsteelblue",
    "lightyellow",
    "lime",
    "limegreen",
    "linen",
    "magenta",
    "maroon",
    "mediumaquamarine",
    "mediumblue",
    "mediumorchid",
    "mediumpurple",
    "mediumseagreen",
    "mediumslateblue",
    "mediumspringgreen",
    "mediumturquoise",
    "mediumvioletred",
    "midnightblue",
    "mintcream",
    "mistyrose",
    "moccasin",
    "navajowhite",
    "navy",
    "oldlace",
    "olive",
    "olivedrab",
    "orange",
    "orangered",
    "orchid",
    "palegoldenrod",
    "palegreen",
    "paleturquoise",
    "palevioletred",
    "papayawhip",
    "peachpuff",
    "peru",
    "pink",
    "plum",
    "powderblue",
    "purple",
    "rebeccapurple",
    "red",
    "rosybrown",
    "royalblue",
    "saddlebrown",
    "salmon",
    "sandybrown",
    "seagreen",
    "seashell",
    "sienna",
    "silver",
    "skyblue",
    "slateblue",
    "slategray",
    "slategrey",
    "snow",
    "springgreen",
    "steelblue",
    "tan",
    "teal",
    "thistle",
    "tomato",
    "turquoise",
    "violet",
    "wheat",
    "white",
    "whitesmoke",
    "yellow",
    "yellowgreen",
];

/// Reports whether `value` is a plain color literal (Go `theme.ValidColor`).
pub(crate) fn valid_color(value: &str) -> bool {
    if value.trim_matches(' ').eq_ignore_ascii_case("currentcolor") {
        return true;
    }
    if value.contains(['\r', '\n', '\t', '\u{c}', '\u{8}', '\0']) {
        return false;
    }
    let v = value.trim().to_lowercase();
    match v.as_str() {
        "none" | "transparent" => return true,
        "currentcolor" => return false,
        _ => {}
    }
    if let Some(hex) = v.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    if NAMED.binary_search(&v.as_str()).is_ok() {
        return true;
    }
    function_color(&v)
}

fn function_color(v: &str) -> bool {
    let Some(open) = v.find('(') else {
        return false;
    };
    let name = &v[..open];
    if !matches!(name, "rgb" | "rgba" | "hsl" | "hsla") || !v.ends_with(')') || v.len() < open + 2 {
        return false;
    }
    let inner = &v.as_bytes()[open + 1..v.len() - 1];
    let mut i = 0;
    skip_spaces(inner, &mut i);
    let mut comps = Vec::with_capacity(4);
    let Some(first) = component(inner, &mut i) else {
        return false;
    };
    comps.push(first);
    for _ in 0..2 {
        if !separator(inner, &mut i, false) {
            return false;
        }
        let Some(next) = component(inner, &mut i) else {
            return false;
        };
        comps.push(next);
    }
    let save = i;
    if separator(inner, &mut i, true) {
        match component(inner, &mut i) {
            Some(alpha) => comps.push(alpha),
            None => i = save,
        }
    }
    skip_spaces(inner, &mut i);
    if i != inner.len() {
        return false;
    }
    let unit = |c: &str| {
        c.trim_start_matches(|ch: char| ch.is_ascii_digit() || "+-.".contains(ch))
            .to_string()
    };
    if comps.len() == 4 && !matches!(unit(comps[3]).as_str(), "" | "%") {
        return false;
    }
    if name.starts_with("rgb") {
        comps[..3]
            .iter()
            .all(|c| matches!(unit(c).as_str(), "" | "%"))
    } else {
        matches!(
            unit(comps[0]).as_str(),
            "" | "deg" | "rad" | "grad" | "turn"
        ) && comps[1..3]
            .iter()
            .all(|c| matches!(unit(c).as_str(), "" | "%"))
    }
}

fn skip_spaces(b: &[u8], i: &mut usize) -> usize {
    let start = *i;
    while *i < b.len() && b[*i] == b' ' {
        *i += 1;
    }
    *i - start
}

/// ` *, *| +` (and ` *[,/] *` for the optional alpha separator).
fn separator(b: &[u8], i: &mut usize, allow_slash: bool) -> bool {
    let spaces = skip_spaces(b, i);
    if *i < b.len() && (b[*i] == b',' || (allow_slash && b[*i] == b'/')) {
        *i += 1;
        skip_spaces(b, i);
        return true;
    }
    spaces > 0
}

/// `[+-]?(?:[0-9]+(?:\.[0-9]+)?|\.[0-9]+)(?:%|deg|rad|grad|turn)?`
fn component<'a>(b: &'a [u8], i: &mut usize) -> Option<&'a str> {
    let start = *i;
    let mut j = *i;
    if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
        j += 1;
    }
    let digits = |j: &mut usize| {
        let s = *j;
        while *j < b.len() && b[*j].is_ascii_digit() {
            *j += 1;
        }
        *j - s
    };
    if digits(&mut j) > 0 {
        if j + 1 < b.len() && b[j] == b'.' && b[j + 1].is_ascii_digit() {
            j += 1;
            digits(&mut j);
        }
    } else if j + 1 < b.len() && b[j] == b'.' && b[j + 1].is_ascii_digit() {
        j += 1;
        digits(&mut j);
    } else {
        return None;
    }
    for unit in ["%", "deg", "rad", "grad", "turn"] {
        if b[j..].starts_with(unit.as_bytes()) {
            j += unit.len();
            break;
        }
    }
    *i = j;
    std::str::from_utf8(&b[start..j]).ok()
}

#[cfg(test)]
mod tests {
    use super::valid_color;

    #[test]
    fn names_are_sorted_for_binary_search() {
        assert!(super::NAMED.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(super::NAMED.len(), 148);
    }

    #[test]
    fn accepts_the_closed_grammar() {
        for ok in [
            "#fff",
            "#FFFA",
            "#27272a",
            "#7c3aed80",
            "red",
            " Blue ",
            "none",
            "transparent",
            "currentColor",
            "rgb(1, 2, 3)",
            "rgba(1 2 3 / 50%)",
            "rgb(10%,20%,30%,0.5)",
            "hsl(120deg 50% 40%)",
            "hsla(.5turn, 10%, 20%, .3)",
        ] {
            assert!(valid_color(ok), "{ok}");
        }
    }

    #[test]
    fn rejects_injection_and_malformed_values() {
        for bad in [
            "",
            "#ggg",
            "#12345",
            "url(#x)",
            "red;stroke:blue",
            "rgb(1,2)",
            "rgb(1deg,2,3)",
            "hsl(10%,2,3)",
            "rgb(1,2,3,4,5)",
            "rgb(1,2,3",
            "red\n",
            "expression(alert(1))",
        ] {
            assert!(!valid_color(bad), "{bad:?}");
        }
    }
}
