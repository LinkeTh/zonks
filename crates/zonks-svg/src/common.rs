//! Shared SVG surface attributes and number spelling.
use anyhow::{Result, ensure};
/// The shortest round-trip spelling of a finite number (`zonks_num::number`).
pub use zonks_num::number::to_string_finite as number;
/// Checks a render ID: an XML name of ASCII letters, digits, `_`, `-`, `.`
/// and `:` that starts with a letter or `_`, at most 1024 bytes. Every entry
/// point that writes the ID (element ids, fragment URLs, the stylesheet's
/// `#id` scope) checks it with this.
pub fn check_render_id(id: &str) -> Result<()> {
    ensure!(
        id.len() <= 1024
            && id.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')),
        "render ID must be an XML identifier"
    );
    Ok(())
}

/// `text` as a CSS identifier (CSSOM "serialize an identifier"), as an ID
/// selector writes it: `.` and `:` escaped, so `#a.b` cannot read as a
/// class. Fragment URLs (`url(#id)`) keep the ID as written.
pub fn css_identifier(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        let code = c as u32;
        match c {
            '\0' => out.push('\u{FFFD}'),
            '\u{1}'..='\u{1F}' | '\u{7F}' => out.push_str(&format!("\\{code:x} ")),
            '0'..='9' if i == 0 || (i == 1 && chars[0] == '-') => {
                out.push_str(&format!("\\{code:x} "));
            }
            '-' if chars.len() == 1 => out.push_str("\\-"),
            c if code >= 0x80 || c.is_ascii_alphanumeric() || c == '-' || c == '_' => out.push(c),
            c => {
                out.push('\\');
                out.push(c);
            }
        }
    }
    out
}

pub fn id_attributes(id: &str) -> Result<String> {
    check_render_id(id)?;
    Ok(if id == "id" { String::new() } else { format!(" id=\"{id}\"") })
}

#[cfg(test)]
mod tests;
