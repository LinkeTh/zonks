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
        if !class.styles.is_empty() {
            let block = declaration_block(&class.styles)?;
            for element in elements {
                rules.push((format!(".{} {element}", class.id), block.clone()));
            }
        }
        // A text style's `fill` is its class's `color` (the databases turn
        // `fill` into `bgFill` first). Our tspans stand for Mermaid's HTML
        // label spans, where the browser drops `color:none`.
        let styles: Vec<String> = class
            .text_styles
            .iter()
            .map(|s| s.replacen("color", "fill", 1))
            .filter(|s| !matches!(declarations(s).as_deref(), Ok([(p, v, _)]) if p == "fill" && v.eq_ignore_ascii_case("none")))
            .collect();
        if !styles.is_empty() {
            rules.push((format!(".{} tspan", class.id), declaration_block(&styles)?));
        }
    }
    Ok(rules)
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
    if styles.iter().any(|s| s.contains(['{', '}', '"', '\'', '/', '\\'])) {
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
    if text.contains(['{', '}', '"', '\'', '/', '\\']) {
        return Err("unsupported characters in an inline style".into());
    }
    Ok(declarations(text)?
        .iter()
        .map(|(p, v, i)| format!("{p}: {v}{};", if *i { " !important" } else { "" }))
        .collect::<Vec<_>>()
        .join(" "))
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
        "font-weight" => {
            one_of(&["normal", "bold", "bolder", "lighter"])
                || (lower.len() == 3 && lower.ends_with("00") && ('1'..='9').contains(&lower.chars().next().unwrap()))
        }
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
    let parts: Vec<&str> = value.split_ascii_whitespace().collect();
    let [width, style, paint] = parts[..] else {
        return false;
    };
    length(width, false) && ["solid", "dashed", "dotted", "double"].contains(&style.to_ascii_lowercase().as_str()) && color(paint)
}

/// A hex (3 or 6 digits) or named colour.
fn color(value: &str) -> bool {
    match value.strip_prefix('#') {
        Some(hex) => [3, 6].contains(&hex.len()) && hex.bytes().all(|c| c.is_ascii_hexdigit()),
        None => NAMED_COLORS.contains(&value.to_ascii_lowercase().as_str()),
    }
}

/// A colour for an inline style, as written: hex, a named colour,
/// `rgb()`/`rgba()` with integer channels (alpha below 1) or `hsl()`.
/// `None` for other forms.
pub(crate) fn css_color(value: &str) -> Option<String> {
    let valid = color(value) || {
        let lower = value.to_ascii_lowercase();
        let (name, rest) = lower.split_once('(')?;
        let inner = rest.strip_suffix(')')?;
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        let channel = |p: &str| p.parse::<u8>().is_ok();
        let pct = |p: &str| {
            p.strip_suffix('%')
                .and_then(|v| v.parse::<f64>().ok())
                .is_some_and(|v| (0.0..=100.0).contains(&v))
        };
        match (name.trim(), parts.as_slice()) {
            ("rgb", [r, g, b]) => channel(r) && channel(g) && channel(b),
            ("rgba", [r, g, b, a]) => channel(r) && channel(g) && channel(b) && a.parse::<f64>().is_ok_and(|v| (0.0..1.0).contains(&v)),
            ("hsl", [h, s, l]) => h.strip_suffix("deg").unwrap_or(h).parse::<f64>().is_ok_and(f64::is_finite) && pct(s) && pct(l),
            _ => false,
        }
    };
    valid.then(|| value.to_owned())
}

/// Whether `lower` (lowercase) is a CSS named colour.
pub(crate) fn is_named_color(lower: &str) -> bool {
    NAMED_COLORS.contains(&lower)
}

/// CSS Color 4 named colors.
const NAMED_COLORS: [&str; 148] = [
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

#[cfg(test)]
mod tests;
