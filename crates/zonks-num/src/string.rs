//! String helpers: ECMAScript white space (`\s`, `trim`; the white space
//! Mermaid's syntax trims).

/// JavaScript's `\s`.
pub fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// JavaScript `String.prototype.trim`.
pub fn trim(s: &str) -> &str {
    // Visible ASCII characters at both ends: nothing to trim.
    let visible = |b: Option<&u8>| b.is_some_and(|&b| b > b' ' && b.is_ascii());
    if visible(s.as_bytes().first()) && visible(s.as_bytes().last()) {
        return s;
    }
    s.trim_matches(is_whitespace)
}

#[cfg(test)]
mod tests {
    #[test]
    fn trim_is_trimming_javascript_white_space() {
        let chars = [
            'a', '~', '!', ' ', '\t', '\n', '\u{b}', '\u{7f}', '\u{a0}', 'é', '\u{2000}', '\u{feff}', '\u{3000}',
        ];
        for &a in &chars {
            for &b in &chars {
                for &c in &chars {
                    for s in [format!("{a}"), format!("{a}{b}"), format!("{a}{b}{c}"), format!("{a}x{c}")] {
                        assert_eq!(super::trim(&s), s.trim_matches(super::is_whitespace), "{s:?}");
                    }
                }
            }
        }
        assert_eq!(super::trim(""), "");
    }
}
