//! `diagrams/railroad/styles.ts`: the railroad style options (`railroad`
//! configuration over theme-derived defaults), each value sanitized: colours
//! and font families outside a small grammar, and invalid numbers, fall back
//! to the default.
use super::{Options, Res, Sheet};
use crate::theme::vars::{V, nullish};
use serde_json::{Map, Value};

/// `RAILROAD_STYLE_OPTION_KEYS`.
const OPTION_KEYS: [&str; 24] = [
    "compactMode",
    "padding",
    "verticalSeparation",
    "horizontalSeparation",
    "arcRadius",
    "fontSize",
    "fontFamily",
    "terminalFill",
    "terminalStroke",
    "terminalTextColor",
    "nonTerminalFill",
    "nonTerminalStroke",
    "nonTerminalTextColor",
    "lineColor",
    "strokeWidth",
    "markerFill",
    "commentFill",
    "commentStroke",
    "commentTextColor",
    "specialFill",
    "specialStroke",
    "ruleNameColor",
    "showMarkers",
    "markerRadius",
];

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let options = &o.json();
    // `isRailroadStyleOptions(options)`.
    let railroad_only = options.keys().all(|k| k == "railroad" || OPTION_KEYS.contains(&k.as_str()));
    // `{...getThemeVariables(), ...config.themeVariables, ...themeOverrides}`.
    let mut theme = match crate::theme::variables("default", None).ok_or("default theme missing")?? {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    if let Some(Value::Object(user)) = o.config.get("themeVariables") {
        theme.extend(user.clone());
    }
    if !railroad_only {
        theme.extend(
            options
                .iter()
                .filter(|(k, _)| !["railroad", "svgId", "theme", "look"].contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone())),
        );
    }
    // `{...config.railroad, ...extractRailroadOverrides(options)}`.
    let mut railroad = match o.config.get("railroad") {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    };
    match options.get("railroad") {
        Some(Value::Object(overrides)) => railroad.extend(overrides.clone()),
        Some(value) if crate::theme::vars::truthy(&Some(value.clone())) => {}
        _ if railroad_only => railroad.extend(options.clone()),
        _ => {}
    }
    let get = |map: &Map<String, Value>, key: &str| map.get(key).cloned();
    let tv = |key: &str| get(&theme, key);
    let either = |a: &str, b: &str| nullish(tv(a), tv(b));
    use crate::diagrams::railroad::sanitize::{font_family as family, number, theme_font_size};
    let font_family = family(railroad.get("fontFamily"), &family(theme.get("fontFamily"), "monospace"));
    let font_size = number(railroad.get("fontSize"), theme_font_size(theme.get("fontSize")).unwrap_or(14.0));
    let stroke_width = number(railroad.get("strokeWidth"), 2.0);
    let paint = |key: &str, theme_value: V, fallback: &str| color(&get(&railroad, key), &color(&theme_value, fallback));
    let locals: Vec<(&str, String)> = vec![
        ("fontFamily", font_family),
        ("fontSize", zonks_num::number::to_string(font_size)),
        ("strokeWidth", zonks_num::number::to_string(stroke_width)),
        ("terminalFill", paint("terminalFill", either("secondBkg", "secondaryColor"), "#FFFFC0")),
        (
            "terminalStroke",
            paint("terminalStroke", either("secondaryBorderColor", "lineColor"), "#000000"),
        ),
        (
            "terminalTextColor",
            paint("terminalTextColor", either("secondaryTextColor", "textColor"), "#000000"),
        ),
        ("nonTerminalFill", paint("nonTerminalFill", either("mainBkg", "background"), "#FFFFFF")),
        (
            "nonTerminalStroke",
            paint("nonTerminalStroke", either("primaryBorderColor", "lineColor"), "#000000"),
        ),
        (
            "nonTerminalTextColor",
            paint("nonTerminalTextColor", either("primaryTextColor", "textColor"), "#000000"),
        ),
        ("lineColor", paint("lineColor", tv("lineColor"), "#000000")),
        ("markerFill", paint("markerFill", tv("lineColor"), "#000000")),
        ("commentFill", paint("commentFill", either("labelBackground", "tertiaryColor"), "#E8E8E8")),
        (
            "commentStroke",
            paint("commentStroke", either("tertiaryBorderColor", "lineColor"), "#888888"),
        ),
        (
            "commentTextColor",
            paint("commentTextColor", either("tertiaryTextColor", "textColor"), "#666666"),
        ),
        ("specialFill", paint("specialFill", either("tertiaryColor", "secondaryColor"), "#F0E0FF")),
        (
            "specialStroke",
            paint("specialStroke", either("tertiaryBorderColor", "secondaryBorderColor"), "#8800CC"),
        ),
        ("ruleNameColor", paint("ruleNameColor", either("titleColor", "textColor"), "#000066")),
    ];
    let locals: Vec<(&str, &str)> = locals.iter().map(|(k, v)| (*k, v.as_str())).collect();
    s.template(
        r#"
.railroad-diagram{font-family:${fontFamily};font-size:${fontSize}px;}
.railroad-terminal rect{fill:${terminalFill};stroke:${terminalStroke};stroke-width:${strokeWidth}px;}
.railroad-terminal text{fill:${terminalTextColor};font-family:${fontFamily};font-size:${fontSize}px;text-anchor:middle;dominant-baseline:middle;}
.railroad-nonterminal rect{fill:${nonTerminalFill};stroke:${nonTerminalStroke};stroke-width:${strokeWidth}px;}
.railroad-nonterminal text{fill:${nonTerminalTextColor};font-family:${fontFamily};font-size:${fontSize}px;text-anchor:middle;dominant-baseline:middle;}
.railroad-line{stroke:${lineColor};stroke-width:${strokeWidth}px;fill:none;}
.railroad-start circle,.railroad-end circle{fill:${markerFill};}
.railroad-comment ellipse{fill:${commentFill};stroke:${commentStroke};stroke-width:${strokeWidth}px;}
.railroad-comment text{fill:${commentTextColor};font-style:italic;font-family:${fontFamily};font-size:${fontSize}px;text-anchor:middle;dominant-baseline:middle;}
.railroad-special rect{fill:${specialFill};stroke:${specialStroke};stroke-width:${strokeWidth}px;stroke-dasharray:5,3;}
.railroad-special text{fill:${nonTerminalTextColor};font-family:${fontFamily};font-size:${fontSize}px;text-anchor:middle;dominant-baseline:middle;}
.railroad-rule-name{font-weight:bold;fill:${ruleNameColor};font-family:${fontFamily};font-size:${fontSize}px;}
"#,
        o,
        &locals,
    )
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
