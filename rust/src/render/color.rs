//! Closed color grammar for values copied into SVG attributes. Mirrors Go
//! `theme.ValidColor`: hex, rgb()/rgba()/hsl()/hsla(), CSS names, none,
//! transparent and currentColor. Anything else falls back to the theme.

/// Returns the trimmed color when it is a plain color literal.
pub fn valid_color(value: &str) -> Option<&str> {
    crate::parser::colors::valid_color(value).then(|| value.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_plain_colors() {
        for c in [
            "#fff",
            "#A1B2C3",
            "#11223344",
            "rebeccapurple",
            " none ",
            "rgb(1, 2, 3)",
            "rgba(1 2 3 / 50%)",
            "hsl(120deg 50% 40%)",
            "currentColor",
        ] {
            assert!(valid_color(c).is_some(), "{c}");
        }
        assert_eq!(valid_color(" #fff "), Some("#fff"));
    }

    #[test]
    fn rejects_injection_and_junk() {
        for c in [
            "red\" onload=\"x",
            "url(#x)",
            "#ggg",
            "rgb(1,2)",
            "expression(alert(1))",
            "bluish",
            "rgb(1,2,3);x",
            "#fff\n",
            "rgb(1..2,3,4)",
        ] {
            assert!(valid_color(c).is_none(), "{c}");
        }
    }
}
