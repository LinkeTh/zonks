//! Class definitions in Mermaid's stylesheet: the diagram databases'
//! `getClasses()` and `createCssStyles`' `cssImportantStyles` rules, the
//! values as written. Bounded: unsupported syntax, properties or values fail
//! explicitly instead of guessing how the browser would parse them.

/// One `DiagramStyleClassDef`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ClassDef {
    pub(crate) id: String,
    pub(crate) styles: Vec<String>,
    pub(crate) text_styles: Vec<String>,
    /// The database split the styles at every comma (treemap, state, block
    /// and class diagrams), also inside a value: a declaration whose
    /// parentheses the split broke is dropped with a warning
    /// ([`drop_split_values`]) instead of failing the render.
    pub(crate) comma_split: bool,
}

impl ClassDef {
    /// The estimated bytes of its text (`cache`).
    pub(crate) fn bytes(&self) -> usize {
        let strings = self.styles.iter().chain(&self.text_styles);
        self.id.len() + strings.map(|s| s.len() + 24).sum::<usize>()
    }
}

/// `createCssStyles`' class rules (`.class element`, declarations), each
/// declaration `!important`. Declarations a browser would drop (unknown
/// properties, invalid values) are left out, the last of a property wins;
/// values are written as given.
pub(crate) fn class_rules(classes: &[ClassDef]) -> Result<Vec<(String, String)>, String> {
    let elements = ["> *", "span"];
    let mut rules = vec![];
    for class in classes {
        if !is_plain_ident(&class.id) {
            return Err(format!("unsupported class name {:?}", class.id));
        }
        // A declaration a split at commas broke is one the browser drops;
        // its rule stays.
        let split = |styles: &[String]| {
            if class.comma_split {
                drop_split_values(styles).0
            } else {
                styles.to_vec()
            }
        };
        if !class.styles.is_empty() {
            let block = declaration_block(&split(&class.styles))?;
            for element in elements {
                rules.push((format!(".{} {element}", class.id), block.clone()));
            }
        }
        // A text style's `fill` is its class's `color` (the databases turn
        // `fill` into `bgFill` first). Our tspans stand for Mermaid's HTML
        // label spans, where the browser drops `color:none`.
        let text = |styles: &[String]| -> Vec<String> {
            styles
                .iter()
                .map(|s| s.replacen("color", "fill", 1))
                .filter(|s| !matches!(declarations(s).as_deref(), Ok([(p, v, _)]) if p == "fill" && v.eq_ignore_ascii_case("none")))
                .collect()
        };
        let styles = text(&split(&class.text_styles));
        if !styles.is_empty() {
            rules.push((format!(".{} tspan", class.id), declaration_block(&styles)?));
        }
    }
    Ok(rules)
}

/// An `unsupported-style` warning for each declaration
/// [`drop_split_values`] drops, named as written. Apart from
/// [`class_rules`], whose stylesheet the session caches.
pub(crate) fn warn_split_values(classes: &[ClassDef]) {
    for class in classes.iter().filter(|c| c.comma_split) {
        for dropped in drop_split_values(&class.styles).1 {
            crate::engine::warn(
                crate::engine::WarningKind::UnsupportedStyle,
                format!(
                    "class {}: the declaration `{dropped}` is invalid once split at its commas (a parenthesis spans the split or stays open); dropped as in Mermaid",
                    class.id
                ),
            );
        }
    }
}

/// The styles without the declarations a split at commas broke inside
/// parentheses (`fill:rgb(11`, `222`, `33)`), and those declarations as
/// written: Mermaid joins them into `fill:rgb(11 !important; 222
/// !important; 33) !important`, one declaration up to the closing
/// parenthesis (to the end of the block when none closes it), which the
/// browser drops as invalid. A `\` in it (Mermaid's `\,` stays in these
/// families) escapes the next character.
pub(crate) fn drop_split_values(styles: &[String]) -> (Vec<String>, Vec<String>) {
    let mut kept = vec![];
    let mut dropped = vec![];
    let mut fragments = styles.iter();
    while let Some(style) = fragments.next() {
        let mut depth = paren_depth(style);
        if depth <= 0 {
            kept.push(style.clone());
            continue;
        }
        let mut declaration = vec![style.trim_ascii()];
        while depth > 0 {
            let Some(next) = fragments.next() else {
                break;
            };
            depth += paren_depth(next);
            declaration.push(next.trim_ascii());
        }
        dropped.push(declaration.join(", "));
    }
    (kept, dropped)
}

/// The inline style `text` without the declarations Chromium drops because
/// a parenthesis left open by a comma split runs on over `;`
/// (`fill:rgb(11 !important;font-size:30px !important`: both are one
/// invalid declaration, to the closing parenthesis or the end). `text`
/// itself when nothing is dropped.
pub(crate) fn drop_open_parentheses(text: &str) -> std::borrow::Cow<'_, str> {
    let mut kept: Vec<&str> = vec![];
    let mut dropped = false;
    let (mut start, mut depth, mut spans) = (0, 0i32, false);
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '(' => depth += 1,
            // A `)` outside parentheses closes nothing.
            ')' => depth = (depth - 1).max(0),
            ';' if depth > 0 => spans = true,
            ';' => {
                if spans {
                    dropped = true;
                } else {
                    kept.push(&text[start..at]);
                }
                (start, spans) = (at + 1, false);
            }
            _ => {}
        }
    }
    if depth > 0 || spans {
        dropped = true;
    } else {
        kept.push(&text[start..]);
    }
    if dropped { kept.join(";").into() } else { text.into() }
}

/// Whether a declaration's value is cut by a comma split: a parenthesis
/// in it stays open to its end or holds a `;` (`rgb(11; 222; 33)`, or
/// `rgb(11 !important;font-weight:bold !important` from an inline style
/// that ran on). Chromium drops the declaration.
pub(crate) fn split_value(value: &str) -> bool {
    drop_open_parentheses(value).len() != value.len()
}

/// The parentheses `text` opens minus those it closes; a `\` escapes the
/// next character.
fn paren_depth(text: &str) -> i32 {
    let mut depth = 0;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
    }
    depth
}

/// A class name usable as written.
fn is_plain_ident(name: &str) -> bool {
    let mut chars = name.chars();
    let first = chars.next();
    first.is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `cssImportantStyles`' declarations (`a !important; b !important;`, after
/// `sanitizeCss`), the values as written.
fn declaration_block(styles: &[String]) -> Result<String, String> {
    // `/` is no such character: only a colour's `/ alpha` passes the value checks.
    if styles.iter().any(|s| s.contains(['{', '}', '"', '\'', '\\'])) {
        return Err("unsupported characters in class styles".into());
    }
    let block = format!("{} !important;", styles.join(" !important; "));
    Ok(declarations(&block)?
        .iter()
        .map(|(p, v, i)| format!("{p}:{v}{};", if *i { "!important" } else { "" }))
        .collect())
}

/// An inline `style` attribute as declarations (`property: value;`, the
/// values as written): the bounded declaration subset of [`declaration_block`].
pub(crate) fn serialize_inline_style(text: &str) -> Result<String, String> {
    inline_style(text, |_, v| Ok(v))
}

/// [`serialize_inline_style`] as Chromium's CSSOM re-writes an inline style
/// after `style.setProperty`: the colours of `fill`, `stroke`, `color` and
/// `background-color` serialized ([`cssom::colour`]), other values as
/// written. A colour form whose serialization is not ported (`oklch()`,
/// `lab()`, `color()`, `color-mix()`, relative colours) is kept as
/// written, with an `unsupported-style` warning.
pub(crate) fn reserialize_inline_style(text: &str) -> Result<String, String> {
    inline_style(text, |p, v| match p {
        "fill" | "stroke" if v.eq_ignore_ascii_case("none") => Ok("none".into()),
        "fill" | "stroke" | "color" | "background-color" => Ok(cssom::colour(&v).unwrap_or_else(|_| {
            crate::engine::warn(
                crate::engine::WarningKind::UnsupportedStyle,
                format!("{p}: {v} is kept as written where Chromium re-serializes the colour"),
            );
            v
        })),
        _ => Ok(v),
    })
}

/// The declarations of the inline style `text`, each value through `value`.
fn inline_style(text: &str, value: impl Fn(&str, String) -> Result<String, String>) -> Result<String, String> {
    if text.contains(['{', '}', '"', '\'', '\\']) {
        return Err("unsupported characters in an inline style".into());
    }
    let mut out = vec![];
    for (p, v, i) in declarations(text)? {
        let v = value(&p, v)?;
        out.push(format!("{p}: {v}{};", if i { " !important" } else { "" }));
    }
    Ok(out.join(" "))
}

/// The declarations of `block` a browser keeps: split at `;`, invalid ones
/// dropped, the last of duplicate properties kept (an important one over a
/// normal one). Values as written.
fn declarations(block: &str) -> Result<Vec<(String, String, bool)>, String> {
    // Printable ASCII and CSS whitespace only: other white space (U+00A0,
    // say) is no CSS separator, so a value checked by splitting at it would
    // be written as a different, invalid one.
    if let Some(c) = block.chars().find(|c| !(c.is_ascii_graphic() || c.is_ascii_whitespace())) {
        return Err(format!("unsupported character {c:?} in class styles"));
    }
    let mut declarations: Vec<(String, String, bool)> = vec![];
    for declaration in block.split(';').map(str::trim).filter(|d| !d.is_empty()) {
        let (body, important) = match declaration.strip_suffix("!important") {
            Some(body) => (body.trim_end(), true),
            None => (declaration, false),
        };
        let Some((property, value)) = body.split_once(':') else {
            // `!important` alone or a bare word: an invalid declaration.
            if body.contains(char::is_whitespace) || body.contains('!') {
                return Err(format!("unsupported class style {declaration:?}"));
            }
            continue;
        };
        let property = property.trim().to_ascii_lowercase();
        let value = value.trim();
        if value.contains('!') {
            return Err(format!("unsupported class style {declaration:?}"));
        }
        if !kept(&property, value)? {
            continue;
        }
        if declarations.iter().any(|(p, _, i)| *p == property && *i && !important) {
            continue;
        }
        declarations.retain(|(p, _, _)| *p != property);
        declarations.push((property, value.to_owned(), important));
    }
    Ok(declarations)
}

/// Properties Chromium does not know; their declarations are dropped.
const UNKNOWN_PROPERTIES: [&str; 6] = ["radius", "stroke-color", "stroke-fill", "bgfill", "shape", ""];

/// Whether a browser keeps the declaration (`false` drops it); a value
/// outside the supported subset fails.
fn kept(property: &str, value: &str) -> Result<bool, String> {
    if UNKNOWN_PROPERTIES.contains(&property) {
        return Ok(false);
    }
    let lower = value.to_ascii_lowercase();
    let one_of = |keywords: &[&str]| keywords.contains(&lower.as_str());
    let valid = match property {
        "fill" | "stroke" if lower == "none" => true,
        // Not a colour: Chromium drops the invalid declaration.
        "color" | "background-color" if lower == "none" => return Ok(false),
        "fill" | "stroke" | "color" | "background-color" | "background" => color(value),
        // SVG geometry properties accept a unitless value.
        "stroke-width" | "rx" | "ry" => length(value, true),
        "font-size" => length(value, false),
        "font-family" => crate::text::fonts::parse_family_list(value).is_ok(),
        "font-weight" => crate::text::fonts::css_font_weight(value, 400).is_some(),
        "font-style" => one_of(&["normal", "italic", "oblique"]),
        "stroke-dasharray" => dasharray(value),
        "border" => border(value),
        "text-align" => one_of(&["left", "right", "center", "justify", "start", "end"]),
        "text-anchor" => one_of(&["start", "middle", "end"]),
        "dominant-baseline" => one_of(&[
            "auto",
            "alphabetic",
            "central",
            "hanging",
            "ideographic",
            "mathematical",
            "middle",
            "text-after-edge",
            "text-before-edge",
            "text-bottom",
            "text-top",
        ]),
        "display" => one_of(&["none", "inline", "block"]),
        "white-space" => one_of(&["normal", "nowrap", "pre", "pre-wrap", "pre-line", "break-spaces"]),
        _ => return Err(format!("unsupported class style property {property:?}")),
    };
    if valid {
        Ok(true)
    } else {
        Err(format!("unsupported {property} value {value:?}"))
    }
}

/// `<number>px`, or a unitless number where SVG accepts one.
fn length(value: &str, unitless: bool) -> bool {
    let number = match value.strip_suffix("px") {
        Some(number) => number,
        None if unitless => value,
        None => return false,
    };
    !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit() || c == '.')
        && !number.starts_with('.')
        && !number.ends_with('.')
        && number.matches('.').count() <= 1
        && number.parse::<f64>().is_ok_and(f64::is_finite)
}

/// `stroke-dasharray`: lengths separated by commas and/or whitespace.
fn dasharray(value: &str) -> bool {
    if value.eq_ignore_ascii_case("none") {
        return true;
    }
    // Components separated by whitespace or one comma; no empty components.
    let components: Vec<&str> = value.split(',').map(str::trim_ascii).collect();
    !components.iter().any(|c| c.is_empty()) && components.iter().flat_map(|c| c.split_ascii_whitespace()).all(|p| length(p, true))
}

/// The `border` shorthand with width, style and color, in that order.
fn border(value: &str) -> bool {
    // The colour may hold spaces itself (`rgb(1 2 3)`).
    fn word(s: &str) -> Option<(&str, &str)> {
        s.trim_ascii_start().split_once(|c: char| c.is_ascii_whitespace())
    }
    let Some((width, rest)) = word(value) else {
        return false;
    };
    let Some((style, paint)) = word(rest) else {
        return false;
    };
    length(width, false) && ["solid", "dashed", "dotted", "double"].contains(&style.to_ascii_lowercase().as_str()) && color(paint)
}

/// A colour ([`zonks_html::style_attribute::is_colour`]).
pub(crate) fn color(value: &str) -> bool {
    zonks_html::style_attribute::is_colour(value)
}

/// A colour ([`zonks_html::style_attribute::is_colour`]) for an inline
/// style or a pie slice, trimmed; `None` for other values.
pub(crate) fn css_color(value: &str) -> Option<String> {
    color(value).then(|| value.trim_ascii().to_owned())
}

mod cssom;

#[cfg(test)]
mod tests;
