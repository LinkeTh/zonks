//! Class definitions in Mermaid's stylesheet: the diagram databases'
//! `getClasses()` and `createCssStyles`' `cssImportantStyles` rules, the
//! values as written. Bounded: declarations with unsupported syntax,
//! properties or values are left out with a warning instead of guessing how
//! the browser would parse them, as Mermaid 13 drops them.

/// One `DiagramStyleClassDef`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ClassDef {
    pub(crate) id: String,
    pub(crate) styles: Vec<String>,
    pub(crate) text_styles: Vec<String>,
    /// The database split the styles at every comma (treemap diagrams), also
    /// inside a value: a declaration whose parentheses the
    /// split broke is dropped with a warning ([`drop_split_values`])
    /// instead of failing the render. State, class and block diagrams join
    /// the pieces first ([`join_valid_style`]), so only a declaration left
    /// open reaches this.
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
#[cfg(test)]
pub(crate) fn class_rules(classes: &[ClassDef]) -> Result<Vec<(String, String)>, String> {
    let mut rules = vec![];
    for class in class_declarations(classes)? {
        if !class.shapes.is_empty() {
            let shapes = block(&class.shapes);
            for element in ["> *", "span"] {
                rules.push((format!(".{} {element}", class.id), shapes.clone()));
            }
        }
        if !class.texts.is_empty() {
            rules.push((format!(".{} tspan", class.id), block(&class.texts)));
        }
    }
    Ok(rules)
}

/// A class definition's declarations as [`class_rules`] writes them:
/// `shapes` for its elements' children (`.class > *`, `.class span`),
/// `texts` for its label text (`.class tspan`), each `(property, value,
/// important)`.
pub(crate) struct ClassDeclarations {
    pub(crate) id: String,
    pub(crate) shapes: Vec<(String, String, bool)>,
    pub(crate) texts: Vec<(String, String, bool)>,
}

/// Fails on a class name a rule cannot select as written.
pub(crate) fn check_names(classes: &[ClassDef]) -> Result<(), String> {
    match classes.iter().find(|c| !is_plain_ident(&c.id)) {
        Some(class) => Err(format!("unsupported class name {:?}", class.id)),
        None => Ok(()),
    }
}

/// The declarations of [`class_rules`] by class, for the families whose
/// painters write a class's paint themselves.
pub(crate) fn class_declarations(classes: &[ClassDef]) -> Result<Vec<ClassDeclarations>, String> {
    check_names(classes)?;
    let mut out = vec![];
    for class in classes {
        // A declaration a split at commas broke is one the browser drops;
        // its rule stays.
        let split = |styles: &[String]| {
            if class.comma_split {
                drop_split_values(styles).0
            } else {
                styles.to_vec()
            }
        };
        let shapes = if class.styles.is_empty() {
            vec![]
        } else {
            checked_block(&split(&class.styles)).0
        };
        // A text style's `fill` is its class's `color` (the databases turn
        // `fill` into `bgFill` first). Our tspans stand for Mermaid's HTML
        // label spans, where the browser drops `color:none`.
        let text = |styles: &[String]| -> Vec<String> {
            styles
                .iter()
                .map(|s| s.replacen("color", "fill", 1))
                .filter(|s| !matches!(declarations(s).0.as_slice(), [(p, v, _)] if p == "fill" && v.eq_ignore_ascii_case("none")))
                .collect()
        };
        let texts = checked_block(&text(&split(&class.text_styles))).0;
        out.push(ClassDeclarations {
            id: class.id.clone(),
            shapes,
            texts,
        });
    }
    Ok(out)
}

/// Mermaid 13's `joinStyle` (D706): the comma pieces of one `style` or
/// `classDef` statement joined back where the split cut a value. A piece
/// without `:` joins the one before it, with `, `, when that one has a
/// parenthesis still open (`rgb(255`, `200`, `200)`) or is a `font-family`
/// list; a piece with `:` always starts a declaration. Give it one
/// statement's pieces.
pub(crate) fn join_style<S: AsRef<str>>(pieces: impl IntoIterator<Item = S>) -> Vec<String> {
    fn open_paren(s: &str) -> bool {
        let mut depth = 0u32;
        for c in s.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        depth > 0
    }
    fn font_family(s: &str) -> bool {
        s.trim_start()
            .split_once(':')
            .is_some_and(|(p, _)| p.trim_end().eq_ignore_ascii_case("font-family"))
    }
    let mut out: Vec<String> = vec![];
    for piece in pieces {
        let piece = piece.as_ref();
        if let Some(prev) = out.last_mut()
            && !piece.contains(':')
            && !piece.trim().is_empty()
            && (open_paren(prev) || font_family(prev))
        {
            *prev = format!("{}, {}", prev.trim_end(), piece.trim());
        } else {
            out.push(piece.to_owned());
        }
    }
    out
}

/// [`join_style`], then without the declarations that stay invalid (a
/// parenthesis left open, `fill:rgb(1, 2` from `fill:rgb(1,2,stroke:red`,
/// or a `\`, which no value takes), each dropped with an
/// `unsupported-style` warning naming `owner`, as Mermaid 13 drops them.
pub(crate) fn join_valid_style<S: AsRef<str>>(pieces: impl IntoIterator<Item = S>, owner: &str) -> Vec<String> {
    let mut joined = join_style(pieces);
    joined.retain(|d| {
        let broken = d.contains('\\') || paren_depth(d) > 0;
        if broken {
            crate::engine::warn(
                crate::engine::WarningKind::UnsupportedStyle,
                format!("{owner}: the declaration `{}` is invalid; dropped", d.trim()),
            );
        }
        !broken
    });
    joined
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

/// A kept declaration: property, value, `!important`.
type Declaration = (String, String, bool);
/// A declaration left out, as written, and why.
type Dropped = (String, String);

/// `cssImportantStyles`' declarations (`a !important; b !important;`, after
/// `sanitizeCss`), the values as written. Declarations outside the
/// supported subset are left out ([`unsupported_declarations`] names them).
#[cfg(test)]
fn declaration_block(styles: &[String]) -> String {
    block(&checked_block(styles).0)
}

/// Declarations as a rule body.
#[cfg(test)]
fn block(declarations: &[Declaration]) -> String {
    declarations
        .iter()
        .map(|(p, v, i)| format!("{p}:{v}{};", if *i { "!important" } else { "" }))
        .collect()
}

/// [`declaration_block`]'s declarations, and the ones it leaves out with
/// the reason.
fn checked_block(styles: &[String]) -> (Vec<Declaration>, Vec<Dropped>) {
    // `/` is no such character: only a colour's `/ alpha` passes the value checks.
    let (styles, mut dropped): (Vec<&String>, Vec<&String>) = styles.iter().partition(|s| !s.contains(['{', '}', '"', '\'', '\\']));
    let mut dropped: Vec<Dropped> = dropped
        .drain(..)
        .map(|s| (s.trim().to_owned(), "unsupported characters".to_owned()))
        .collect();
    if styles.is_empty() {
        return (vec![], dropped);
    }
    let block = format!(
        "{} !important;",
        styles.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" !important; ")
    );
    let (kept, more) = declarations(&block);
    dropped.extend(more);
    (kept, dropped)
}

/// The `(property, value)` declarations of `styles` (`property:value`
/// pieces, later ones winning) that a class stylesheet keeps, and those it
/// leaves out with the reason: for families that draw class styles as
/// attributes (JSON diagrams).
pub(crate) fn checked_declarations(styles: &[String]) -> (Vec<(String, String)>, Vec<Dropped>) {
    let (kept, dropped) = checked_block(styles);
    (kept.into_iter().map(|(p, v, _)| (p, v)).collect(), dropped)
}

/// The declarations of `classes`' stylesheet rules that [`class_rules`]
/// leaves out, each with an `unsupported-style` warning (Mermaid 13 drops
/// them with `STYLE_PROPERTY_DROPPED`/`STYLE_VALUE_DROPPED`). Apart from
/// [`class_rules`], whose stylesheet the session caches.
pub(crate) fn warn_unsupported_declarations(classes: &[ClassDef]) {
    // The text styles repeat the styles' `color` declarations.
    for class in classes {
        let styles = if class.comma_split {
            drop_split_values(&class.styles).0
        } else {
            class.styles.clone()
        };
        for (declaration, reason) in checked_block(&styles).1 {
            crate::engine::warn(
                crate::engine::WarningKind::UnsupportedStyle,
                format!("class {}: the declaration `{declaration}` is not drawn ({reason})", class.id),
            );
        }
    }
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
    let (kept, dropped) = declarations(text);
    if let Some((_, reason)) = dropped.into_iter().next() {
        return Err(reason);
    }
    let mut out = vec![];
    for (p, v, i) in kept {
        let v = value(&p, v)?;
        out.push(format!("{p}: {v}{};", if i { " !important" } else { "" }));
    }
    Ok(out.join(" "))
}

/// The declarations of `block` a browser keeps: split at `;`, invalid ones
/// dropped, the last of duplicate properties kept (an important one over a
/// normal one). Values as written. Also the declarations outside the
/// supported subset, left out, each with the reason.
fn declarations(block: &str) -> (Vec<Declaration>, Vec<Dropped>) {
    let mut declarations: Vec<Declaration> = vec![];
    let mut dropped: Vec<Dropped> = vec![];
    for raw in block.split(';') {
        // Trimmed of CSS white space only, which `str::trim` is not.
        let declaration = raw.trim_ascii();
        if declaration.is_empty() {
            continue;
        }
        let mut drop = |reason: String| dropped.push((declaration.trim_end_matches("!important").trim_end().to_owned(), reason));
        // Printable ASCII and CSS whitespace only: other white space (U+00A0,
        // say) is no CSS separator, so a value checked by splitting at it would
        // be written as a different, invalid one.
        if let Some(c) = declaration.chars().find(|c| !(c.is_ascii_graphic() || c.is_ascii_whitespace())) {
            drop(format!("unsupported character {c:?} in class styles"));
            continue;
        }
        let (body, important) = match declaration.strip_suffix("!important") {
            Some(body) => (body.trim_end(), true),
            None => (declaration, false),
        };
        let Some((property, value)) = body.split_once(':') else {
            // `!important` alone or a bare word: an invalid declaration.
            if body.contains(char::is_whitespace) || body.contains('!') {
                drop(format!("unsupported class style {declaration:?}"));
            }
            continue;
        };
        let property = property.trim().to_ascii_lowercase();
        let value = value.trim();
        if value.contains('!') {
            drop(format!("unsupported class style {declaration:?}"));
            continue;
        }
        match kept(&property, value) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(reason) => {
                drop(reason);
                continue;
            }
        }
        if declarations.iter().any(|(p, _, i)| *p == property && *i && !important) {
            continue;
        }
        declarations.retain(|(p, _, _)| *p != property);
        declarations.push((property, value.to_owned(), important));
    }
    (declarations, dropped)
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
