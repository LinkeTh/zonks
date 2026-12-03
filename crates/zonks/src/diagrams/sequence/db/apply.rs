//! `apply(param)`: the grammar's statements, and `parseBoxData`.
use super::{LineType, Message, MessageText, Res, SequenceDb};
use crate::diagrams::sequence::parser;
use crate::diagrams::sequence::statement::{ActorTextKind, BoxData, Draw, Statement};
use crate::parse::js_space;
use crate::text::sanitize::sanitize_text;

impl SequenceDb {
    /// `parseBoxData(str)`: the leading color (when `CSS.supports` it) and
    /// the title.
    pub(in crate::diagrams::sequence) fn parse_box_data(&self, text: &str) -> Res<BoxData> {
        let groups = box_groups(text);
        let mut color = match groups {
            Some((c, _)) if !c.is_empty() => c.trim_matches(js_space).to_owned(),
            _ => "transparent".to_owned(),
        };
        let mut title = match groups {
            Some((_, t)) if !t.is_empty() => Some(t.trim_matches(js_space).to_owned()),
            _ => None,
        };
        if !css_supports_color(&color)? {
            color = "transparent".into();
            title = Some(text.trim_matches(js_space).to_owned());
        }
        let (cleaned, wrap) = match &title {
            Some(t) => {
                let (c, w) = parser::extract_wrap(t);
                (Some(c), w)
            }
            None => (None, None),
        };
        let text = match cleaned.filter(|c| !c.is_empty()) {
            Some(c) => Some(sanitize_text(&c, &self.config)?),
            None => None,
        };
        Ok(BoxData { text, color, wrap })
    }

    /// `apply(param)` for the statements in source order.
    pub(in crate::diagrams::sequence) fn apply(&mut self, statements: Vec<Statement>) -> Res<()> {
        for statement in statements {
            self.apply_one(statement)?;
        }
        Ok(())
    }

    fn apply_one(&mut self, statement: Statement) -> Res<()> {
        match statement {
            Statement::SequenceIndex { start, step, visible } => {
                self.messages.push(Message {
                    id: self.messages.len().to_string(),
                    from: None,
                    to: None,
                    message: MessageText::Autonumber { start, step, visible },
                    wrap: false,
                    kind: LineType::Autonumber,
                    activate: false,
                    central_connection: 0,
                    placement: None,
                });
            }
            Statement::AddParticipant(p) => {
                self.add_actor(&p.actor, &p.actor, p.description.as_ref(), p.draw.map(Draw::as_str), p.config.as_deref())?;
            }
            Statement::CreateParticipant(p) => {
                let a = &p.actor;
                if self.actor(a).is_some() {
                    return Err("It is not possible to have actors with the same id, even if one is destroyed before the next is created. Use 'AS' aliases to simulate the behavior".into());
                }
                self.last_created = Some(a.clone());
                self.add_actor(a, a, p.description.as_ref(), p.draw.map(Draw::as_str), p.config.as_deref())?;
                let n = self.messages.len();
                set_entry(&mut self.created_actors, a, n);
            }
            Statement::DestroyParticipant(a) => {
                let n = self.messages.len();
                set_entry(&mut self.destroyed_actors, &a, n);
                self.last_destroyed = Some(a);
            }
            Statement::ActorSignal { line, actor } => {
                self.add_signal(Some(actor), None, None, line, false, 0)?;
            }
            Statement::AddNote { actors, placement, text } => self.add_note(&actors, placement, &text)?,
            Statement::ActorText { kind, actor, text } => match kind {
                ActorTextKind::Links => self.merge_json(&actor, &text.text, true)?,
                ActorTextKind::Link => self.add_a_link(&actor, &text.text)?,
                ActorTextKind::Properties => self.merge_json(&actor, &text.text, false)?,
                ActorTextKind::Details => {
                    return Err("sequence details statements (read from the host document) are not implemented".into());
                }
            },
            Statement::AddMessage {
                from,
                to,
                line,
                msg,
                activate,
                central,
            } => {
                let (from, to) = (Some(from), Some(to));
                if self.last_created.is_some() {
                    if to != self.last_created {
                        // `lastCreated.name` of the actor key string.
                        return Err("The created participant undefined does not have an associated creating message after its declaration. Please check the sequence diagram.".into());
                    }
                    self.last_created = None;
                } else if self.last_destroyed.is_some() {
                    if to != self.last_destroyed && from != self.last_destroyed {
                        return Err("The destroyed participant undefined does not have an associated destroying message after its declaration. Please check the sequence diagram.".into());
                    }
                    self.last_destroyed = None;
                }
                let central = central.map_or(0, |c| c as i64);
                self.add_signal(from, to, Some(&msg), line, activate, central)?;
            }
            Statement::BoxStart(data) => self.add_box(&data),
            Statement::BoxEnd => self.current_box = None,
            Statement::BlockStart { line, text } => {
                self.add_signal(None, None, Some(&text), line, false, 0)?;
            }
            Statement::BlockEnd { line } => {
                self.add_signal(None, None, None, line, false, 0)?;
            }
        }
        Ok(())
    }
}

/// `/^((?:rgba?|hsla?)\s*\(.*\)|\w*)(.*)$/.exec(text)`: the colour and the
/// rest (`.` stops at line terminators, so the rest must have none).
fn box_groups(text: &str) -> Option<(&str, &str)> {
    let terminator = |s: &str| s.contains(['\n', '\r', '\u{2028}', '\u{2029}']);
    for prefix in ["rgba", "rgb", "hsla", "hsl"] {
        let Some(after) = text.strip_prefix(prefix) else {
            continue;
        };
        let after = after.trim_start_matches(js_space);
        let Some(inner) = after.strip_prefix('(') else {
            continue;
        };
        // `.*\)`: the last `)` before a line terminator; the rest after it
        // must then reach the end.
        if !terminator(inner)
            && let Some(close) = inner.rfind(')')
        {
            let end = text.len() - inner.len() + close + 1;
            return Some(text.split_at(end));
        }
    }
    let word = text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(text.len());
    let (color, rest) = text.split_at(word);
    (!terminator(rest)).then_some((color, rest))
}

/// `map.set(key, value)` on an insertion-ordered map.
fn set_entry(map: &mut Vec<(String, usize)>, key: &str, value: usize) {
    match map.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = value,
        None => map.push((key.to_owned(), value)),
    }
}

/// `CSS.supports('color', value)` for `parseBoxData`'s candidates (a word
/// or an `rgb()`/`hsl()` function); values whose answer depends on the
/// browser's colour vocabulary beyond the named colours fail explicitly.
fn css_supports_color(value: &str) -> Res<bool> {
    let lower = value.to_ascii_lowercase();
    if lower.starts_with("rgb") || lower.starts_with("hsl") {
        // Legacy comma syntax: `rgb[a](n, n, n[, a])`, `hsl[a](h, s%, l%[, a])`.
        static FUNCTIONS: std::sync::LazyLock<[regex::Regex; 2]> = std::sync::LazyLock::new(|| {
            let n = r"[+-]?(?:\d+\.?\d*|\.\d+)";
            let alpha = format!(r"(?:\s*,\s*{n}%?)?");
            let rgb = format!(r"^rgba?\(\s*{n}\s*,\s*{n}\s*,\s*{n}{alpha}\s*\)$");
            let hsl = format!(r"^hsla?\(\s*{n}\s*,\s*{n}%\s*,\s*{n}%{alpha}\s*\)$");
            [rgb, hsl].map(|pattern| regex::Regex::new(&pattern).expect("colour function regex"))
        });
        if FUNCTIONS.iter().any(|re| re.is_match(&lower)) {
            return Ok(true);
        }
        return Err(format!("box colour {value} is not implemented"));
    }
    if lower.is_empty() {
        return Ok(false);
    }
    if zonks_html::style_attribute::is_named_colour(&lower) || matches!(lower.as_str(), "transparent" | "currentcolor") {
        return Ok(true);
    }
    const BROWSER_DEPENDENT: &[&str] = &[
        "inherit",
        "initial",
        "unset",
        "revert",
        "accentcolor",
        "accentcolortext",
        "activetext",
        "buttonborder",
        "buttonface",
        "buttontext",
        "canvas",
        "canvastext",
        "field",
        "fieldtext",
        "graytext",
        "highlight",
        "highlighttext",
        "linktext",
        "mark",
        "marktext",
        "selecteditem",
        "selecteditemtext",
        "visitedtext",
        "activeborder",
        "activecaption",
        "appworkspace",
        "background",
        "buttonhighlight",
        "buttonshadow",
        "captiontext",
        "inactiveborder",
        "inactivecaption",
        "inactivecaptiontext",
        "infobackground",
        "infotext",
        "menu",
        "menutext",
        "scrollbar",
        "threeddarkshadow",
        "threedface",
        "threedhighlight",
        "threedlightshadow",
        "threedshadow",
        "window",
        "windowframe",
        "windowtext",
    ];
    if BROWSER_DEPENDENT.contains(&lower.as_str()) {
        return Err(format!("box colour keyword {value} is not implemented"));
    }
    Ok(false)
}
