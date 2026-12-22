//! The railroad paint (`diagrams/railroad/styles.ts`), written by the
//! painters as attributes (Mermaid 13's structure): the style options
//! (`buildRailroadStyleOptions`, the `railroad` configuration over
//! theme-derived defaults, each value sanitized) as a typed record, and one
//! paint per element kind, each porting the v12 rule it names.
use super::sanitize::{font_family as family, number, theme_font_size};
use crate::output::paint::Paint;
use crate::theme::stylesheet::filled;
use crate::theme::vars::{V, nullish};
use anyhow::Result;
use serde_json::{Map, Value};

/// The style options' values as the v12 stylesheet template filled them.
pub(super) struct Theme {
    font_family: String,
    /// `${fontSize}px`.
    font_size: String,
    /// `${strokeWidth}px`.
    stroke_width: String,
    terminal_fill: String,
    terminal_stroke: String,
    terminal_text: String,
    non_terminal_fill: String,
    non_terminal_stroke: String,
    non_terminal_text: String,
    line: String,
    marker_fill: String,
    special_fill: String,
    special_stroke: String,
    rule_name: String,
}

impl Theme {
    /// `styles.ts`'s options for the configuration: the default theme's
    /// variables under the configuration's (`{...getThemeVariables(),
    /// ...config.themeVariables}`), and `config.railroad` under the
    /// `railroad` theme variable's overrides. The comment options
    /// (`commentFill`, …) style no element zonks draws, and
    /// `.railroad-diagram{font-family:${fontFamily};font-size:${fontSize}px;}`
    /// reached none: the root is the rules' scope (`#id .railroad-diagram`),
    /// not inside it.
    pub(super) fn of(config: &Value) -> Result<Self> {
        let user = config.get("themeVariables").and_then(Value::as_object);
        let default = crate::config::default_value("themeVariables").and_then(Value::as_object);
        // A variable the configuration sets (also to `null`) wins.
        let tv = |key: &str| -> V { user.and_then(|m| m.get(key)).or_else(|| default.and_then(|m| m.get(key))).cloned() };
        let either = |a: &str, b: &str| nullish(tv(a), tv(b));
        let mut railroad = match config.get("railroad") {
            Some(Value::Object(map)) => map.clone(),
            _ => Map::new(),
        };
        if let Some(Value::Object(overrides)) = user.and_then(|m| m.get("railroad")) {
            railroad.extend(overrides.clone());
        }
        let font_family = family(railroad.get("fontFamily"), &family(tv("fontFamily").as_ref(), "monospace"));
        let font_size = number(railroad.get("fontSize"), theme_font_size(tv("fontSize").as_ref()).unwrap_or(14.0));
        let stroke_width = number(railroad.get("strokeWidth"), 2.0);
        let paint = |key: &str, theme_value: V, fallback: &str| -> Result<String> {
            css(&color(&railroad.get(key).cloned(), &color(&theme_value, fallback)))
        };
        Ok(Self {
            font_family: css(&font_family)?,
            font_size: css(&format!("{}px", zonks_num::number::to_string(font_size)))?,
            stroke_width: css(&format!("{}px", zonks_num::number::to_string(stroke_width)))?,
            terminal_fill: paint("terminalFill", either("secondBkg", "secondaryColor"), "#FFFFC0")?,
            terminal_stroke: paint("terminalStroke", either("secondaryBorderColor", "lineColor"), "#000000")?,
            terminal_text: paint("terminalTextColor", either("secondaryTextColor", "textColor"), "#000000")?,
            non_terminal_fill: paint("nonTerminalFill", either("mainBkg", "background"), "#FFFFFF")?,
            non_terminal_stroke: paint("nonTerminalStroke", either("primaryBorderColor", "lineColor"), "#000000")?,
            non_terminal_text: paint("nonTerminalTextColor", either("primaryTextColor", "textColor"), "#000000")?,
            line: paint("lineColor", tv("lineColor"), "#000000")?,
            marker_fill: paint("markerFill", tv("lineColor"), "#000000")?,
            special_fill: paint("specialFill", either("tertiaryColor", "secondaryColor"), "#F0E0FF")?,
            special_stroke: paint("specialStroke", either("tertiaryBorderColor", "secondaryBorderColor"), "#8800CC")?,
            rule_name: paint("ruleNameColor", either("titleColor", "textColor"), "#000066")?,
        })
    }

    /// A box's `rect`: `.railroad-terminal rect{fill:${terminalFill};stroke:${terminalStroke};stroke-width:${strokeWidth}px;}`,
    /// `.railroad-nonterminal rect{…nonTerminal…}` and
    /// `.railroad-special rect{fill:${specialFill};stroke:${specialStroke};stroke-width:${strokeWidth}px;stroke-dasharray:5,3;}`.
    fn rect(&self, kind: BoxKind) -> Paint {
        let (fill, stroke) = match kind {
            BoxKind::Terminal => (&self.terminal_fill, &self.terminal_stroke),
            BoxKind::NonTerminal => (&self.non_terminal_fill, &self.non_terminal_stroke),
            BoxKind::Special => (&self.special_fill, &self.special_stroke),
        };
        let mut declarations = vec![("fill", fill.as_str()), ("stroke", stroke), ("stroke-width", &self.stroke_width)];
        if kind == BoxKind::Special {
            declarations.push(("stroke-dasharray", "5,3"));
        }
        Paint::checked(&declarations)
    }

    /// A box's `text`: `.railroad-terminal text{fill:${terminalTextColor};font-family:${fontFamily};font-size:${fontSize}px;text-anchor:middle;dominant-baseline:middle;}`,
    /// and the same for `.railroad-nonterminal text` and `.railroad-special
    /// text` with `${nonTerminalTextColor}`.
    fn text(&self, kind: BoxKind) -> Paint {
        let fill = match kind {
            BoxKind::Terminal => &self.terminal_text,
            BoxKind::NonTerminal | BoxKind::Special => &self.non_terminal_text,
        };
        Paint::checked(&[
            ("fill", fill.as_str()),
            ("font-family", &self.font_family),
            ("font-size", &self.font_size),
            ("text-anchor", "middle"),
            ("dominant-baseline", "middle"),
        ])
    }

    /// `.railroad-line{stroke:${lineColor};stroke-width:${strokeWidth}px;fill:none;}`
    fn line(&self) -> Paint {
        Paint::checked(&[("stroke", self.line.as_str()), ("stroke-width", &self.stroke_width), ("fill", "none")])
    }

    /// `.railroad-start circle,.railroad-end circle{fill:${markerFill};}`
    fn marker(&self) -> Paint {
        Paint::checked(&[("fill", &self.marker_fill)])
    }

    /// `.railroad-rule-name{font-weight:bold;fill:${ruleNameColor};font-family:${fontFamily};font-size:${fontSize}px;}`
    fn rule_name(&self) -> Paint {
        Paint::checked(&[
            ("font-weight", "bold"),
            ("fill", &self.rule_name),
            ("font-family", &self.font_family),
            ("font-size", &self.font_size),
        ])
    }

    /// Every element kind's paint, once per render.
    pub(super) fn paints(&self) -> Paints {
        Paints {
            special_text: self.non_terminal_text.clone(),
            parts: [
                self.rect(BoxKind::Terminal),
                self.text(BoxKind::Terminal),
                self.rect(BoxKind::NonTerminal),
                self.text(BoxKind::NonTerminal),
                self.rect(BoxKind::Special),
                self.text(BoxKind::Special),
                self.line(),
                self.marker(),
                self.rule_name(),
            ],
        }
    }
}

/// The boxes the diagram draws.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum BoxKind {
    Terminal,
    NonTerminal,
    Special,
}

/// The element kinds a rule paints.
#[derive(Clone, Copy)]
pub(super) enum Part {
    Rect(BoxKind),
    Text(BoxKind),
    Line,
    Marker,
    RuleName,
}

/// The paint of each [`Part`].
pub(super) struct Paints {
    parts: [Paint; 9],
    /// The colour of a special's text.
    pub(super) special_text: String,
}

impl Paints {
    pub(super) fn of(&self, part: Part) -> &Paint {
        let box_index = |b: BoxKind| match b {
            BoxKind::Terminal => 0,
            BoxKind::NonTerminal => 2,
            BoxKind::Special => 4,
        };
        &self.parts[match part {
            Part::Rect(b) => box_index(b),
            Part::Text(b) => box_index(b) + 1,
            Part::Line => 6,
            Part::Marker => 7,
            Part::RuleName => 8,
        }]
    }
}

/// A value as the template filled it ([`filled`]).
fn css(value: &str) -> Result<String> {
    filled(value).map_err(anyhow::Error::msg)
}

/// `sanitizeColorValue`: a hex colour, a colour function of numbers, or a
/// colour keyword; else `fallback`.
fn color(value: &V, fallback: &str) -> String {
    let Some(Value::String(text)) = value else {
        return fallback.into();
    };
    let text = zonks_num::string::trim(text);
    let hex = text
        .strip_prefix('#')
        .is_some_and(|h| [3, 4, 6, 8].contains(&h.len()) && h.bytes().all(|b| b.is_ascii_hexdigit()));
    let function = text.split_once('(').is_some_and(|(name, rest)| {
        let names = ["rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch"];
        names.contains(&name.to_ascii_lowercase().as_str())
            && rest.strip_suffix(')').is_some_and(|args| {
                !args.is_empty()
                    && args
                        .chars()
                        .all(|c| c.is_ascii_digit() || c.is_whitespace() || c == '\u{feff}' || "%+,./-".contains(c))
            })
    });
    let keyword = !text.is_empty() && text.chars().all(|c| c.is_ascii_alphabetic());
    if hex || function || keyword { text.into() } else { fallback.into() }
}

#[cfg(test)]
mod tests;
