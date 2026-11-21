//! `ClassMember.parseMember` and the generic type syntax (`~T~`).
use super::{Res, trim, undefined_read};
use crate::diagrams::graph::data::ClassMember;
use std::sync::OnceLock;

/// JavaScript's `.` (any character but line terminators).
const DOT: &str = r"[^\n\r\u{2028}\u{2029}]";
/// JavaScript's `\s`.
const SPACE: &str = crate::parse::JS_SPACE_CLASS;

/// `ClassMember.parseMember` (after the constructor's `sanitizeText`).
pub(super) fn parse_member(input: &str, member_type: &'static str) -> Res<ClassMember> {
    let mut m = ClassMember {
        member_type,
        ..ClassMember::default()
    };
    let mut classifier = String::new();
    let id: String;
    if member_type == "method" {
        static METHOD: OnceLock<regex::Regex> = OnceLock::new();
        let re =
            METHOD.get_or_init(|| regex::Regex::new(&format!(r"([#+~-])?({DOT}+)\(({DOT}*)\)([$*]|{SPACE})?({DOT}*)([$*])?")).expect("method regex"));
        let Some(c) = re.captures(input) else {
            return Err(undefined_read("startsWith"));
        };
        m.visibility = c.get(1).map_or("", |v| trim(v.as_str())).to_owned();
        id = c[2].to_owned();
        m.parameters = Some(c.get(3).map_or("", |v| trim(v.as_str())).to_owned());
        classifier = c.get(4).map_or("", |v| trim(v.as_str())).to_owned();
        let mut return_type = c.get(5).map_or("", |v| trim(v.as_str())).to_owned();
        if classifier.is_empty()
            && let Some(last) = return_type.chars().last()
            && matches!(last, '$' | '*')
        {
            classifier = last.to_string();
            return_type.pop();
        }
        m.return_type = Some(return_type);
    } else {
        let first = input.chars().next();
        let last = input.chars().last();
        if let Some(c @ ('#' | '+' | '~' | '-')) = first {
            m.visibility = c.to_string();
        }
        if let Some(c @ ('$' | '*')) = last {
            classifier = c.to_string();
        }
        let start = if m.visibility.is_empty() { 0 } else { 1 };
        let end = input.len() - if classifier.is_empty() { 0 } else { 1 };
        // `substring` swaps reversed bounds.
        let (a, b) = if start <= end { (start, end) } else { (end, start) };
        id = input[a..b].to_owned();
    }
    m.classifier = classifier;
    m.id = if id.starts_with(' ') {
        format!(" {}", trim(&id))
    } else {
        trim(&id).to_owned()
    };
    let mut combined = String::new();
    if !m.visibility.is_empty() {
        combined.push('\\');
        combined.push_str(&m.visibility);
    }
    combined.push_str(&parse_generic_types(&m.id));
    if member_type == "method" {
        combined.push('(');
        combined.push_str(&parse_generic_types(m.parameters.as_deref().unwrap_or("")));
        combined.push(')');
        let rt = m.return_type.as_deref().unwrap_or("");
        if !rt.is_empty() {
            combined.push_str(" : ");
            combined.push_str(&parse_generic_types(rt));
        }
    }
    let mut text = combined.replace('<', "&lt;").replace('>', "&gt;");
    if let Some(rest) = text.strip_prefix("\\&lt;") {
        text = format!("~{rest}");
    }
    m.text = text;
    Ok(m)
}

/// `parseGenericTypes(input)` (`common.ts`): `~T~` pairs to `<T>`.
pub(crate) fn parse_generic_types(input: &str) -> String {
    // `input.split(/(,)/)`.
    let mut sets: Vec<String> = vec![];
    for (i, part) in input.split(',').enumerate() {
        if i > 0 {
            sets.push(",".into());
        }
        sets.push(part.to_owned());
    }
    let tildes = |s: &str| s.matches('~').count();
    let mut output: Vec<String> = vec![];
    let mut i = 0;
    while i < sets.len() {
        let mut this = sets[i].clone();
        if this == "," && i > 0 && i + 1 < sets.len() {
            let (prev, next) = (&sets[i - 1], &sets[i + 1]);
            if tildes(prev) == 1 && tildes(next) == 1 {
                this = format!("{prev},{next}");
                i += 1;
                output.pop();
            }
        }
        output.push(process_set(&this));
        i += 1;
    }
    output.concat()
}

fn process_set(input: &str) -> String {
    let count = input.matches('~').count();
    if count <= 1 {
        return input.to_owned();
    }
    let mut input = input;
    let mut starting = false;
    if !count.is_multiple_of(2) && input.starts_with('~') {
        input = &input[1..];
        starting = true;
    }
    let mut chars: Vec<char> = input.chars().collect();
    loop {
        let first = chars.iter().position(|&c| c == '~');
        let last = chars.iter().rposition(|&c| c == '~');
        match (first, last) {
            (Some(f), Some(l)) if f != l => {
                chars[f] = '<';
                chars[l] = '>';
            }
            _ => break,
        }
    }
    if starting {
        chars.insert(0, '~');
    }
    chars.into_iter().collect()
}
