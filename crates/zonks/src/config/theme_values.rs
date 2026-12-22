//! The style values a user sets (`themeVariables`, `fontFamily` and the
//! colours, fonts and sizes of the diagram sections), checked once where a
//! configuration layer enters, so every diagram family draws the same: a
//! value that could not stand in a style declaration, and a switch or a
//! layout size that is none ([`layout_kind`]), is dropped with a
//! warning and the layer below, the theme or the default applies, as
//! Mermaid 13 does (`THEME_VARIABLE_DROPPED`); a theme value's `!important`
//! is read off it and kept beside it.
use crate::theme::stylesheet::{split_important, usable_value};
use serde_json::{Map, Value, json};

/// The resolved configuration's key that lists the top-level theme
/// variables written `!important`. No layer can set it ([`mark_important`]).
const IMPORTANT: &str = "__importantThemeVariables";

/// Drops from `layer` the settings a style is made of that no style
/// declaration can hold (braces, escapes, comments, unbalanced brackets or
/// quotes, several declarations, references outside the document:
/// [`usable_value`]) or that are not what their name says ([`Kind`]: a
/// colour, a size, a font family). These are the theme variables (every one)
/// and, at the top level and in the diagram sections, the settings
/// [`section_kind`] names. What is kept loses a closing `;`. Each dropped
/// setting is described in `dropped`.
///
/// A size beyond the magnitude bound is kept, so that
/// [`super::setting_magnitude_error`] refuses it.
pub(crate) fn drop_unusable(layer: &mut Value, dropped: &mut Vec<String>) {
    let Value::Object(layer) = layer else { return };
    check_members(layer, "", Place::Section, dropped);
    if let Some(Value::Object(variables)) = layer.get_mut("themeVariables") {
        check_members(variables, "themeVariables.", Place::Theme, dropped);
        // A count, not a style value: read (and bounded) as a number.
        if let Some(limit) = variables.get_mut("THEME_COLOR_LIMIT") {
            *limit = count(limit);
        }
        // Mermaid 13 reads a bare number as pixels; so do all families then.
        if let Some(size) = variables.get_mut("fontSize") {
            *size = pixels(size);
        }
    }
}

/// A font size as the families read it: the pixels with `px` (`18`, `"18"`
/// and `"18 px"` are `"18px"`), and its `!important`. The value is a
/// [`Kind::Pixels`].
fn pixels(size: &Value) -> Value {
    let text = match size {
        Value::Number(n) => n.to_string(),
        Value::String(text) if !text.is_empty() => text.clone(),
        _ => return size.clone(),
    };
    let (value, important) = split_important(&text);
    let number = value.strip_suffix("px").unwrap_or(&value).trim_end();
    Value::String(format!("{number}px{}", if important { " !important" } else { "" }))
}

/// A number setting without the closing `;` and the `!important` a style
/// value may have.
pub(super) fn count(value: &Value) -> Value {
    match value.as_str().map(|text| split_important(usable_value(text).unwrap_or(text)).0) {
        Some(plain) => Value::String(plain.into_owned()),
        None => value.clone(),
    }
}

/// What a style setting holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// A CSS `font-family` list.
    Family,
    /// A CSS colour, `none`, a `var()` or a reference inside the document.
    Colour,
    /// Colours: a list, a text with commas, or an object by name.
    Colours,
    /// `sankey.linkColor`: a colour or the end of the link that gives it.
    LinkColour,
    /// A size: a number with or without a unit.
    Size,
    /// The theme's `fontSize`, in pixels: the families measure with it.
    Pixels,
    /// A CSS `font-weight`.
    Weight,
    /// Where a sequence diagram's text stands.
    Align,
    /// A CSS `filter` (`dropShadow`).
    Filter,
    /// `true` or `false`.
    Switch,
    /// A layout length: a number of 0 or more. Text that is no number is left
    /// to its reader ([`super::number_or`]).
    Length,
    /// A [`Kind::Length`] above 0.
    Extent,
    /// A group of theme variables ([`THEME_GROUPS`]).
    Group,
    /// Any other style value.
    Style,
}

impl Kind {
    /// Whether `text`, a value a declaration can hold, is of this kind.
    fn reads(self, text: &str) -> bool {
        let colour = |text: &str| crate::output::paint::readable("fill", text);
        let positive = |n: f64| n > 0.0;
        // The magnitude bound refuses such a number, whatever reads it.
        let refused = || super::string_number(text).is_some_and(super::refusable);
        match self {
            Kind::Family => crate::text::fonts::parse_family_list(text).is_ok(),
            Kind::Colour => colour(text),
            Kind::Colours => text.split(',').all(colour) || colour(text),
            Kind::LinkColour => matches!(text, "gradient" | "source" | "target") || colour(text),
            Kind::Size => refused() || size(text).is_some_and(|(n, _)| n >= 0.0) || FONT_SIZES.contains(&text),
            Kind::Pixels => refused() || size(text).is_some_and(|(n, unit)| positive(n) && matches!(unit, "" | "px")),
            Kind::Weight => crate::text::fonts::css_font_weight(text, 400).is_some(),
            Kind::Align => matches!(text, "left" | "start" | "middle" | "center" | "right" | "end"),
            Kind::Length => refused() || super::string_number(text).is_none_or(|n| n >= 0.0),
            Kind::Extent => refused() || super::string_number(text).is_none_or(positive),
            Kind::Switch | Kind::Group => false,
            Kind::Filter | Kind::Style => true,
        }
    }

    /// Whether `value`, which is no text, list or object, is of this kind.
    fn takes(self, value: &Value) -> bool {
        match (self, value) {
            (_, Value::Null) | (Kind::Style, _) => true,
            (Kind::Switch, Value::Bool(_)) => true,
            (Kind::Size | Kind::Pixels | Kind::Weight | Kind::Length | Kind::Extent, Value::Number(n)) => self.reads(&n.to_string()),
            // Its reader warns.
            (Kind::Length | Kind::Extent, _) => true,
            _ => false,
        }
    }

    /// What a dropped value of this kind is not.
    fn noun(self) -> &'static str {
        match self {
            Kind::Family => "font family",
            Kind::Colour | Kind::LinkColour => "colour",
            Kind::Colours => "list of colours",
            Kind::Size => "size",
            Kind::Pixels => "font size in pixels",
            Kind::Weight => "font weight",
            Kind::Align => "text alignment",
            Kind::Switch => "boolean",
            Kind::Length => "number of 0 or more",
            Kind::Extent => "number above 0",
            Kind::Group => "group of theme variables",
            Kind::Filter | Kind::Style => UNUSABLE,
        }
    }
}

/// What a value is not that no declaration can hold.
const UNUSABLE: &str = "usable style value";

/// CSS's names for font sizes, which `journey.titleFontSize` may have.
const FONT_SIZES: [&str; 9] = [
    "xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "smaller", "larger",
];

/// The number and the unit of a size (`1.5em`); `None` for other text.
fn size(text: &str) -> Option<(f64, &str)> {
    let number = crate::parse::parse_float(text)?;
    let unit = text.trim_start_matches(|c: char| !c.is_ascii_alphabetic() && c != '%');
    // An exponent's `e` is no unit.
    let unit = match unit.strip_prefix(['e', 'E']) {
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') => {
            rest.trim_start_matches(|c: char| !c.is_ascii_alphabetic() && c != '%')
        }
        _ => unit,
    };
    let head = text[..text.len() - unit.len()].trim();
    let plain = |t: &str| t.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+' | b'e' | b'E'));
    (plain(head) && unit.bytes().all(|b| b.is_ascii_alphabetic() || b == b'%')).then_some((number, unit))
}

/// Whether Mermaid's names for its colours have the form of `key`
/// (`every_built_in_theme_value_is_of_its_kind` compares them with every
/// built-in theme).
fn names_a_colour(key: &str) -> bool {
    const ENDS: [&str; 14] = [
        "Color",
        "_color",
        "Bkg",
        "Bg",
        "Background",
        "BackgroundOdd",
        "ColorEven",
        "ColorOdd",
        "Fill",
        "_fill",
        "Stroke",
        "Border",
        "ExtendLine",
        "IncludeLine",
    ];
    const NAMES: [&str; 14] = [
        "background",
        "contrast",
        "critical",
        "done",
        "note",
        "text",
        "classText",
        "emArrowhead",
        "gradientStart",
        "gradientStop",
        "rowEven",
        "rowOdd",
        "fill",
        "stroke",
    ];
    // Numbered colours: `cScale0`, `sectionBkgColor2`.
    const NUMBERED: [&str; 15] = [
        "border",
        "cScale",
        "cScaleInv",
        "cScaleLabel",
        "cScalePeer",
        "fillType",
        "git",
        "gitBranchLabel",
        "gitInv",
        "lineColor",
        "pie",
        "sectionBkgColor",
        "surface",
        "surfacePeer",
        "venn",
    ];
    let stem = key.trim_end_matches(|c: char| c.is_ascii_digit());
    if stem.len() < key.len() {
        return NUMBERED.contains(&stem);
    }
    ENDS.iter().any(|end| key.ends_with(end)) || NAMES.contains(&key)
}

/// What a setting named `key` holds by the forms the theme variables and
/// the section settings share.
fn named_kind(key: &str) -> Option<Kind> {
    let ends = |ends: &[&str]| ends.iter().any(|end| key.ends_with(end));
    Some(match key {
        "fontFamily" => Kind::Family,
        "fontWeight" => Kind::Weight,
        "strokeWidth" => Kind::Size,
        _ if ends(&["FontFamily"]) => Kind::Family,
        _ if ends(&["FontWeight"]) => Kind::Weight,
        _ if ends(&["FontSize", "TextSize", "StrokeWidth", "BorderSize", "_border_size"]) => Kind::Size,
        _ if ends(&["Colors", "Colours", "Fills", "ColorArray", "ColorPalette"]) => Kind::Colours,
        _ if names_a_colour(key) => Kind::Colour,
        _ => return None,
    })
}

/// Where an object of settings stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// `themeVariables` and the objects in it.
    Theme,
    /// The configuration itself, a diagram's section and the objects in it.
    Section,
    /// An object of colours by a name the user chose (`sankey.nodeColors`).
    ColoursByName,
}

impl Place {
    /// What the setting `key` holds here; `None` for one that no style is
    /// made of.
    fn kind(self, key: &str) -> Option<Kind> {
        match self {
            Place::Theme if key == "fontSize" => Some(Kind::Pixels),
            Place::Theme if key == "dropShadow" => Some(Kind::Filter),
            Place::Theme if ["archEdgeWidth", "archGroupBorderWidth", "pieOpacity"].contains(&key) => Some(Kind::Size),
            Place::Theme => Some(named_kind(key).unwrap_or(Kind::Style)),
            Place::ColoursByName => Some(Kind::Colour),
            Place::Section => section_kind(key),
        }
    }
}

/// The theme variables that are groups of others.
const THEME_GROUPS: [&str; 4] = ["cynefin", "radar", "wardley", "xyChart"];

/// The settings that are no style values but that a diagram cannot be laid out
/// with when they are not what they should be: `key` in the object at `path`
/// (`sankey.`). Mermaid 13 ignores the same ones (`XYCHART_CONFIG_INVALID`,
/// `SANKEY_CONFIG_INVALID`, `KANBAN_CONFIG_IGNORED`, `ARCHITECTURE_CONFIG_IGNORED`;
/// it draws an `iconSize` of 0).
fn layout_kind(path: &str, key: &str) -> Option<Kind> {
    Some(match (path, key) {
        ("themeVariables.", key) if THEME_GROUPS.contains(&key) => Kind::Group,
        ("xyChart.", "showDataLabel" | "showDataLabelOutsideBar" | "showTitle" | "showLegend")
        | ("xyChart.xAxis." | "xyChart.yAxis.", "showLabel" | "showTitle" | "showTick" | "showAxisLine") => Kind::Switch,
        ("sankey.", "width" | "height" | "nodeWidth" | "nodePadding") | ("kanban.", "sectionWidth") | ("architecture.", "padding") => Kind::Length,
        ("architecture.", "iconSize") => Kind::Extent,
        _ => return None,
    })
}

/// The section objects whose keys are names the user chose.
const KEYED_BY_NAME: [&str; 3] = ["placements", "filenameIcons", "extensionIcons"];

/// What the setting `key` of a diagram section (or of the configuration
/// itself) holds if a renderer writes it into a style or measures with it,
/// by the names Mermaid gives such settings. A new style setting with
/// another kind of name belongs here:
/// `no_setting_puts_a_reference_outside_the_document_into_the_svg` fails
/// without it.
fn section_kind(key: &str) -> Option<Kind> {
    match key {
        // A switch and a limit.
        "containerColors" | "maxTextSize" => None,
        "linkColor" => Some(Kind::LinkColour),
        "messageAlign" | "noteAlign" => Some(Kind::Align),
        "fontSize" => Some(Kind::Size),
        _ => named_kind(key),
    }
}

/// Checks the settings of one object: a text, a list (dropped whole for one
/// unusable entry) or an object of settings.
fn check_members(members: &mut Map<String, Value>, path: &str, place: Place, dropped: &mut Vec<String>) {
    members.retain(|key, value| {
        let kind = layout_kind(path, key).or_else(|| place.kind(key));
        if let Value::Object(inner) = value
            && matches!(kind, None | Some(Kind::Style | Kind::Colours | Kind::Group))
        {
            let below = match place {
                // The theme variables have their own check.
                Place::Section if KEYED_BY_NAME.contains(&key.as_str()) || (path.is_empty() && key == "themeVariables") => return true,
                Place::Section if kind == Some(Kind::Colours) => Place::ColoursByName,
                place => place,
            };
            check_members(inner, &format!("{path}{key}."), below, dropped);
            return true;
        }
        let Some(kind) = kind else { return true };
        // Only the painters' theme rules read an `!important`
        // ([`mark_important`]); a section's values are attributes.
        let flag = place == Place::Theme || (path.is_empty() && key == "fontFamily");
        let checked = match value {
            Value::Array(items) if matches!(kind, Kind::Colours | Kind::Style) => {
                let item_kind = if kind == Kind::Colours { Kind::Colour } else { kind };
                let read = items.iter_mut().try_for_each(|item| match item {
                    Value::String(text) => clean(text, item_kind, flag),
                    _ if item_kind.takes(item) => Ok(()),
                    _ => Err(item_kind.noun()),
                });
                // What the list is not, unless no declaration can hold an entry.
                read.map_err(|noun| if noun == UNUSABLE { noun } else { kind.noun() })
            }
            Value::String(text) => clean(text, kind, flag),
            _ if kind.takes(value) => Ok(()),
            _ => Err(kind.noun()),
        };
        if let Err(noun) = checked {
            dropped.push(description(&format!("{path}{key}"), place, value, noun));
        }
        checked.is_ok()
    });
}

/// Whether `text` is a usable value of its `kind`, or what it is not; its
/// closing `;` is removed, and its `!important` where no rule reads a
/// `flag`.
fn clean(text: &mut String, kind: Kind, flag: bool) -> Result<(), &'static str> {
    if text.is_empty() {
        return Ok(());
    }
    let kept = usable_value(text).map_err(|_| UNUSABLE)?;
    let (value, important) = split_important(kept);
    if important && value.is_empty() {
        return Err(UNUSABLE);
    }
    if !kind.reads(&value) {
        return Err(kind.noun());
    }
    if important && !flag {
        *text = value.into_owned();
    } else if kept.len() != text.len() {
        *text = kept.to_owned();
    }
    Ok(())
}

/// The warning for the dropped setting `path`, whose value is no `noun`.
fn description(path: &str, place: Place, value: &Value, noun: &str) -> String {
    const SHOWN: usize = 60;
    let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    let shown: String = text.chars().take(SHOWN).collect();
    let more = if shown.len() < text.len() { "…" } else { "" };
    let instead = match place {
        Place::Theme => "the theme's own value is used",
        Place::Section | Place::ColoursByName => "the setting below it or the default is used",
    };
    format!("{path} `{shown}{more}` is not a {noun}; it is ignored and {instead}")
}

/// Theme variables of diagram text, prepared for Mermaid's directive
/// sanitizer (`sanitize_directive`), which blanks a value with other
/// characters than `[\d "#%(),.;A-Za-z]`. Such a value is dropped like the
/// other unusable ones, where a blank would paint black; an `!important`
/// alone is no reason to, so it is held back here and restored after.
pub(super) struct Held {
    /// The variables whose `!important` the sanitizer must not see.
    important: Vec<String>,
}

impl Held {
    pub(super) fn take(layer: &mut Value, dropped: &mut Vec<String>) -> Self {
        let mut important = vec![];
        if let Some(Value::Object(variables)) = layer.get_mut("themeVariables") {
            variables.retain(|key, value| {
                let Value::String(text) = value else { return true };
                let (kept, flagged) = split_important(text);
                if text.is_empty() || (!kept.is_empty() && kept.chars().all(super::sanitize::theme_variable_char)) {
                    if flagged {
                        *value = Value::String(kept.into_owned());
                        important.push(key.clone());
                    }
                    return true;
                }
                dropped.push(description(&format!("themeVariables.{key}"), Place::Theme, value, UNUSABLE));
                false
            });
        }
        Self { important }
    }

    pub(super) fn restore(self, layer: &mut Value) {
        for key in self.important {
            if let Some(Value::String(text)) = layer.pointer_mut("/themeVariables").and_then(|v| v.get_mut(&key)) {
                text.push_str(" !important");
            }
        }
    }
}

/// Whether a native theme's `background` can be the canvas: a colour of its
/// own, not `none`, `var()` or `currentColor`.
pub(super) fn check_canvas(background: &Value) -> Result<(), String> {
    let colour = background.as_str().unwrap_or_default();
    crate::output::check_background(&split_important(colour).0).map_err(|e| format!("{e:#}"))
}

/// After a theme's derivation failed with `error` on its overrides, drops
/// the colours it could not read (`oklch()`, `none`: a colour, but not one
/// Mermaid's colour functions compute on) from the first of `layers`, the
/// closest first, that sets one, and describes them in `dropped`. `false`
/// when no layer sets one: the error stands.
pub(super) fn drop_underivable(layers: &mut [Option<&mut Value>], error: &str, dropped: &mut Vec<String>) -> bool {
    for layer in layers {
        let Some(Value::Object(variables)) = layer else { continue };
        let before = variables.len();
        variables.retain(|key, value| {
            let Value::String(text) = &*value else { return true };
            // The colour functions name the text they cannot read.
            let unread = crate::theme::khroma::is_dark(&split_important(text).0).is_err_and(|e| error.ends_with(&e))
                || (key == "background" && check_canvas(value).is_err_and(|e| error == e));
            if unread {
                dropped.push(description(
                    &format!("themeVariables.{key}"),
                    Place::Theme,
                    value,
                    "colour the theme can derive others from",
                ));
            }
            !unread
        });
        if variables.len() < before {
            return true;
        }
    }
    false
}

/// `compute` with the overrides' `!important`s taken off, and put back on
/// the variables they were written on: the colours a theme derives from
/// one are plain.
pub(super) fn derived(overrides: Option<&Value>, compute: impl FnOnce(Option<&Value>) -> Result<Value, String>) -> Result<Value, String> {
    let flagged: Vec<(&String, String)> = overrides
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(key, value)| match split_important(value.as_str()?) {
            (value, true) => Some((key, value.into_owned())),
            _ => None,
        })
        .collect();
    if flagged.is_empty() {
        return compute(overrides);
    }
    let mut plain = overrides.cloned().unwrap_or_default();
    for (key, value) in &flagged {
        plain[key.as_str()] = json!(value);
    }
    let mut variables = compute(Some(&plain))?;
    for (key, value) in flagged {
        variables[key.as_str()] = json!(format!("{value} !important"));
    }
    Ok(variables)
}

/// Takes every `!important` off the resolved `config`'s theme values, so
/// that attributes, fonts and colours are read from plain ones, and lists
/// the top-level variables that had one for [`is_important`].
pub(super) fn mark_important(config: &mut Value) {
    let Value::Object(config) = config else { return };
    config.remove(IMPORTANT);
    if let Some(family) = config.get_mut("fontFamily") {
        unmark(family);
    }
    let Some(Value::Object(variables)) = config.get_mut("themeVariables") else {
        return;
    };
    let important: Vec<Value> = variables
        .iter_mut()
        .filter_map(|(key, value)| unmark(value).then(|| key.as_str().into()))
        .collect();
    if !important.is_empty() {
        config.insert(IMPORTANT.to_owned(), Value::Array(important));
    }
}

/// Takes the `!important`s off `value`; whether it was a text that had one.
fn unmark(value: &mut Value) -> bool {
    match value {
        Value::String(text) if text.contains('!') => {
            let (plain, important) = split_important(text);
            if important {
                *text = plain.into_owned();
            }
            important
        }
        Value::Array(items) => {
            for item in items {
                unmark(item);
            }
            false
        }
        Value::Object(members) => {
            for member in members.values_mut() {
                unmark(member);
            }
            false
        }
        _ => false,
    }
}

/// Whether the user wrote the theme variable `name` `!important`: the
/// painters' rules put it over the theme's other rules. A diagram's own
/// `style` and `classDef` are `!important` themselves and stay above it.
pub(crate) fn is_important(config: &Value, name: &str) -> bool {
    config
        .get(IMPORTANT)
        .and_then(Value::as_array)
        .is_some_and(|names| names.iter().any(|n| n == name))
}

#[cfg(test)]
mod tests;
