//! The values of Mermaid's diagram stylesheet (`createUserStyles`): what the
//! shared rules of `styles.ts` and each diagram family's rules (its
//! `getStyles`) fill in from the theme variables, checked and minified as
//! the stylesheet wrote them, for the painters that write them as
//! attributes; and what the graph families' rules name ([`Mentions`]). The
//! rules as text are a test reference (`reference`).
pub(crate) mod families;
pub(crate) use families::{clean_and_merge, default_theme_under_config, field};
mod mentions;
#[cfg(test)]
mod reference;
mod sheet;
mod user;

pub(crate) use mentions::Mentions;
#[cfg(test)]
pub(crate) use reference::create_user_styles;

use super::vars::{Key, Res, V, key as K, nullish, to_string, truthy};
use serde_json::{Map, Value};
pub(crate) use sheet::Sheet;

/// The options a render's stylesheet reads (`createUserStyles`'),
/// for the painters that write the paint themselves: the configuration's
/// theme variables, `theme`, `look`, the SVG selector of `render_id`, and
/// whether `graph_type` draws the theme shadow as its filter.
pub(crate) fn options<'a>(config: &'a Value, graph_type: &str, render_id: &str) -> Options<'a> {
    Options {
        variables: match config.get("themeVariables") {
            Some(Value::Object(map)) => Some(map),
            _ => None,
        },
        theme: config.get("theme").cloned(),
        look: config.get("look").cloned(),
        svg_id: Some(Value::String(format!("#{render_id}"))),
        native: THEME_SHADOW_FAMILIES.contains(&graph_type),
        config,
    }
}

/// The flowchart palette slots (`genColor`): each slot's border and, when
/// the theme fills lanes, its fill; none without a colour theme or
/// container colours.
pub(crate) fn flowchart_slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    families::flowchart_slots(o)
}

/// A palette slot's border and fill (`None`: no fill).
pub(crate) type SlotPaint = (String, Option<String>);

/// Agentflow's palette slots (`genColor`): per node kind and per container
/// slot number.
pub(crate) fn agentflow_slots(o: &Options) -> Res<families::AgentflowSlots> {
    families::agentflow_slots(o)
}

/// The class palette slots (`genColor`): each slot's border and fill.
pub(crate) fn class_slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    families::class_slots(o)
}

/// The ER palette slots (`genColor`).
pub(crate) fn er_slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    families::er_slots(o)
}

/// ER's `.labelBkg` background and edge label colour override
/// (`erEdgeLabelBackground` under the colour themes).
pub(crate) fn er_labels(o: &Options) -> Res<(String, Option<String>)> {
    Ok((families::er_label_bkg(o)?, families::er_label(o)))
}

/// The requirement palette slots (`genColor`).
pub(crate) fn requirement_slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    families::requirement_slots(o)
}

/// Requirement's `.labelBkg` background.
pub(crate) fn requirement_label_bkg(o: &Options) -> String {
    families::requirement_label_bkg(o)
}

/// The use case palette slots (`genColor`), and whether elements and
/// actors rotate through them.
pub(crate) fn usecase_slots(o: &Options) -> Res<(Vec<SlotPaint>, bool)> {
    families::usecase_slots(o)
}

/// The block palette slots (`genColor`): each slot's border and fill.
pub(crate) fn block_slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    families::block_slots(o)
}

/// The state palette slots (`genColor`): each slot's border and title tint.
pub(crate) fn state_slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    families::state_slots(o)
}

/// `fade(color, opacity)`: the colour's channels at `opacity`.
pub(crate) fn fade(color: &str, opacity: f64) -> Res<String> {
    families::fade(color, opacity)
}

/// The options a styles function receives: the theme variables with the
/// configuration's `theme` and `look`, and the SVG selector (`svgId`). The
/// variables are read in place from the configuration's `themeVariables`.
pub(crate) struct Options<'a> {
    variables: Option<&'a Map<String, Value>>,
    /// `theme`, `look` and `svgId`, which replace the variables of those
    /// names.
    theme: V,
    look: V,
    svg_id: V,
    /// Our SVG of a family that defines `{id}-theme-shadow`: the theme's
    /// drop shadow becomes that filter (see [`drop_shadow`]).
    native: bool,
    /// The render configuration (`getConfig()`).
    pub(crate) config: &'a Value,
}

impl Options<'_> {
    /// The variable, borrowed and without its `!important` ([`Self::get`]).
    fn lookup(&self, key: &Key) -> Option<&Value> {
        match key.as_str() {
            "theme" => self.theme.as_ref(),
            "look" => self.look.as_ref(),
            "svgId" => self.svg_id.as_ref(),
            name => self.variables.and_then(|map| map.get(name)),
        }
    }
    /// The variable, `!important` if the user wrote it so
    /// ([`crate::config::theme_values`]).
    pub(crate) fn get(&self, key: Key) -> V {
        let value = self.lookup(&key).cloned();
        match value {
            Some(Value::String(text))
                if !matches!(key.as_str(), "theme" | "look" | "svgId") && crate::config::theme_values::is_important(self.config, key.as_str()) =>
            {
                Some(Value::String(format!("{text} !important")))
            }
            value => value,
        }
    }
    /// The variable as a template literal interpolates it.
    pub(crate) fn text(&self, key: Key) -> String {
        to_string(&self.get(key))
    }
    pub(crate) fn truthy(&self, key: Key) -> bool {
        truthy(&self.get(key))
    }
}

impl<'a> Options<'a> {
    /// The options `createUserStyles` gives a family's styles for the SVG
    /// with the element id `render_id`, for a family whose painters write
    /// the theme's values as attributes (no stylesheet).
    pub(crate) fn of(config: &'a Value, render_id: &str) -> Self {
        Self {
            variables: match config.get("themeVariables") {
                Some(Value::Object(map)) => Some(map),
                _ => None,
            },
            theme: config.get("theme").cloned(),
            look: config.get("look").cloned(),
            svg_id: Some(Value::String(format!("#{render_id}"))),
            native: false,
            config,
        }
    }

    /// The variable as a stylesheet template fills it into a declaration
    /// ([`filled`]).
    pub(crate) fn value(&self, key: Key) -> Res<String> {
        filled(&self.text(key))
    }
}

/// The values the shared rules of `styles.ts` fill in (before and after
/// a family's own), checked as the stylesheet checked them, for a family
/// whose painters write them.
#[derive(Debug)]
pub(crate) struct Shared {
    /// `svg{font-family:${fontFamily};font-size:${fontSize}}` for a nested
    /// `<svg>` ([`nested_svg_paint`]).
    pub(crate) svg: crate::output::paint::Paint,
}

impl Shared {
    /// The shared values of `o`; fails where the stylesheet failed.
    pub(crate) fn of(o: &Options) -> Res<Self> {
        let stroke = to_string(&nullish(o.get(K::STROKE_WIDTH), Some(1.into())));
        filled(&stroke)?;
        for key in [K::ERROR_BKG_COLOR, K::ERROR_TEXT_COLOR, K::NODE_BORDER] {
            o.value(key)?;
        }
        drop_shadow(o, &o.text(K::SVG_ID)).and_then(|s| filled(&s))?;
        o.value(K::TEXT_COLOR)?;
        let look = crate::looks::of(o.config);
        if !look.css.is_empty() {
            Sheet::new("#x").template(look.css, o, &[])?;
        }
        Ok(Self {
            svg: nested_svg_paint(o.config)?,
        })
    }
}

/// [`filled`], trimmed; `None` when the rule drops the declaration (an
/// empty value).
pub(crate) fn declared(value: &str) -> Res<Option<String>> {
    let value = filled(value)?;
    let value = value.trim();
    Ok((!value.is_empty()).then(|| value.to_owned()))
}

/// A value filled into a rule's declaration before `suffix` (a unit,
/// `${name}px`) as the stylesheet wrote it: checked, minified; an error
/// where the stylesheet failed. [`filled`] for a value that ends the
/// declaration.
pub(crate) fn filled_before(value: &str, suffix: &str) -> Res<String> {
    let value = sheet::check_substitution(value, false, suffix.is_empty())?;
    let declaration = sheet::minify(&format!("p:{value}{suffix}"));
    Ok(declaration.strip_prefix("p:").unwrap_or(&declaration).trim().to_owned())
}

/// `styles.ts`'s rule `svg{font-family:${fontFamily};font-size:${fontSize};}`,
/// which reaches a nested `<svg>` (a label icon), as a paint.
pub(crate) fn nested_svg_paint(config: &Value) -> Res<crate::output::paint::Paint> {
    let [family, size, _] = root_declarations(config)?;
    Ok(crate::output::paint::Paint::checked(&[family, size]))
}

/// A value as a template fills it into a declaration it ends
/// (`prop:${name};`): checked ([`sheet::check_substitution`]) and minified,
/// as the stylesheet wrote it. Families whose painters write the paint
/// (Mermaid 13) put it in an attribute.
pub(crate) fn filled(value: &str) -> Res<String> {
    Ok(sheet::minify(sheet::check_substitution(value, false, true)?))
}

/// A theme value as a user may write it: one a template can fill into a
/// declaration it ends ([`filled`]), without a closing `;`.
pub(crate) fn usable_value(value: &str) -> Res<&str> {
    sheet::check_substitution(value, false, true)
}

/// A declaration's value without its `!important`, and whether it had one. A
/// unit a template puts after the variable (`${strokeWidth}px`) stays with
/// the value.
pub(crate) fn split_important(value: &str) -> (std::borrow::Cow<'_, str>, bool) {
    const FLAG: &str = "important";
    if let Some((head, flag)) = value.rsplit_once('!') {
        let flag = flag.trim();
        if flag.get(..FLAG.len()).is_some_and(|f| f.eq_ignore_ascii_case(FLAG)) {
            let unit = &flag[FLAG.len()..];
            if unit.is_empty() {
                return (head.trim().into(), true);
            }
            if unit.bytes().all(|b| b.is_ascii_alphabetic() || b == b'%') {
                return (format!("{}{unit}", head.trim()).into(), true);
            }
        }
    }
    (value.trim().into(), false)
}

/// The theme variable `name` of `config` as a template fills it
/// ([`filled`] of `${name}`).
pub(crate) fn variable(config: &Value, name: &str) -> Res<String> {
    filled(&crate::config::js::string_opt(config.get("themeVariables").and_then(|v| v.get(name))))
}

/// `styles.ts`'s root rule `&{font-family:${fontFamily};font-size:${fontSize};fill:${textColor};}`,
/// which Mermaid 13 writes on the root: its declarations.
pub(crate) fn root_declarations(config: &Value) -> Res<[(&'static str, String); 3]> {
    Ok([
        ("font-family", variable(config, "fontFamily")?),
        ("font-size", variable(config, "fontSize")?),
        ("fill", variable(config, "textColor")?),
    ])
}

/// `options.dropShadow` with its `url(#drop-shadow)` filter pointed at this
/// SVG's, or `none`. In our SVG a CSS `drop-shadow()` is the filter
/// `{svgId}-theme-shadow` the graph painter defines ([`theme_shadow`]):
/// WebKitGTK drops CSS filter functions on SVG shapes in a transformed page.
pub(crate) fn drop_shadow(o: &Options, svg_id: &str) -> Res<String> {
    if o.native && o.lookup(&K::DROP_SHADOW).and_then(Value::as_str).and_then(parse_shadow).is_some() {
        let shadow = format!("url({svg_id}-theme-shadow)");
        return Ok(match split_important(&o.text(K::DROP_SHADOW)).1 {
            true => format!("{shadow} !important"),
            false => shadow,
        });
    }
    match o.get(K::DROP_SHADOW) {
        Some(Value::String(shadow)) if !shadow.is_empty() => Ok(shadow.replacen("url(#drop-shadow)", &format!("url({svg_id}-drop-shadow)"), 1)),
        value if truthy(&value) => Err("TypeError: options.dropShadow.replace is not a function".into()),
        _ => Ok("none".into()),
    }
}

/// The families whose renderers define the filter `{id}-theme-shadow` (the
/// graph painter's and kanban's); the others keep the CSS text.
const THEME_SHADOW_FAMILIES: &[&str] = &[
    "agentflow",
    "block",
    "classDiagram",
    "er",
    "flowchart-elk",
    "flowchart-v2",
    "kanban",
    "mindmap",
    "requirement",
    "stateDiagram",
    "swimlane",
    "usecase",
];

/// A CSS `drop-shadow(dx dy [blur] color)` as `<feDropShadow>` takes it.
#[derive(Debug, PartialEq)]
pub(crate) struct ThemeShadow {
    pub(crate) dx: f64,
    pub(crate) dy: f64,
    pub(crate) deviation: f64,
    pub(crate) color: String,
}

/// The configuration's theme drop shadow, when it is one CSS `drop-shadow()`.
pub(crate) fn theme_shadow(config: &Value) -> Option<ThemeShadow> {
    let o = Options {
        variables: match config.get("themeVariables") {
            Some(Value::Object(map)) => Some(map),
            _ => None,
        },
        theme: config.get("theme").cloned(),
        look: config.get("look").cloned(),
        svg_id: None,
        native: true,
        config,
    };
    o.lookup(&K::DROP_SHADOW).and_then(Value::as_str).and_then(parse_shadow)
}

fn parse_shadow(css: &str) -> Option<ThemeShadow> {
    let mut rest = css
        .trim()
        .trim_end_matches(';')
        .trim()
        .strip_prefix("drop-shadow(")?
        .strip_suffix(')')?
        .trim();
    // Two or three lengths, then the colour (which may hold spaces).
    let mut lengths = vec![];
    while lengths.len() < 3 {
        let token = rest.split_whitespace().next()?;
        let Some(length) = token
            .strip_suffix("px")
            .or((token == "0").then_some(token))
            .and_then(|v| v.parse::<f64>().ok())
        else {
            break;
        };
        lengths.push(length);
        rest = rest[token.len()..].trim_start();
    }
    if lengths.len() < 2 || rest.is_empty() {
        return None;
    }
    Some(ThemeShadow {
        dx: lengths[0],
        dy: lengths[1],
        deviation: lengths.get(2).map_or(0.0, |blur| blur / 2.0),
        color: rest.to_owned(),
    })
}

#[cfg(test)]
mod tests;
