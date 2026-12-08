//! Mermaid's diagram stylesheet (`createUserStyles`): the shared rules of
//! `styles.ts`, each diagram family's rules (its `getStyles`), then the user's
//! `themeCSS`, font properties and class definitions, every rule confined to
//! the SVG. The family rules are templates over the theme variables
//! (`${name}`), with Rust for the computed parts.
mod families;
mod sheet;
mod user;

use super::vars::{Key, Res, ThemeVars, V, key as K, nullish, to_string, truthy};
use serde_json::{Map, Value};
pub(crate) use sheet::Sheet;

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
    /// The variable, borrowed.
    fn lookup(&self, key: &Key) -> Option<&Value> {
        match key.as_str() {
            "theme" => self.theme.as_ref(),
            "look" => self.look.as_ref(),
            "svgId" => self.svg_id.as_ref(),
            name => self.variables.and_then(|map| map.get(name)),
        }
    }
    pub(crate) fn get(&self, key: Key) -> V {
        self.lookup(&key).cloned()
    }
    /// The variable as a template literal interpolates it.
    pub(crate) fn text(&self, key: Key) -> String {
        crate::config::js::string_opt(self.lookup(&key))
    }
    pub(crate) fn truthy(&self, key: Key) -> bool {
        truthy(&self.get(key))
    }
    /// The variables as a JSON object (railroad spreads them).
    pub(crate) fn json(&self) -> Map<String, Value> {
        let mut vars = self.variables.map(ThemeVars::from_json).unwrap_or_default();
        vars.set(Key::name("theme"), self.theme.clone());
        vars.set(Key::name("look"), self.look.clone());
        vars.set(Key::name("svgId"), self.svg_id.clone());
        match vars.into_json() {
            Value::Object(map) => map,
            _ => Map::new(),
        }
    }
}

/// `createUserStyles(config, graphType, classDefs, svgId)`: the `<style>`
/// text for the SVG with the element id `render_id` (checked here, so every
/// entry point checks it). Rules are scoped by its ID selector, the
/// identifier escaped; `svgId` (fragment URLs) keeps it as written.
pub(crate) fn create_user_styles(config: &Value, graph_type: &str, classes: &[super::classes::ClassDef], render_id: &str) -> Result<String, String> {
    user_styles(config, graph_type, classes, render_id, true)
}

/// `create_user_styles` with (`native`) or without our SVG's rules for
/// what Mermaid draws in HTML (`families::native`); without them the text
/// is Mermaid's.
fn user_styles(config: &Value, graph_type: &str, classes: &[super::classes::ClassDef], render_id: &str, native: bool) -> Result<String, String> {
    crate::svg::common::check_render_id(render_id).map_err(|e| e.to_string())?;
    let svg_id = &format!("#{render_id}");
    let o = Options {
        variables: match config.get("themeVariables") {
            Some(Value::Object(map)) => Some(map),
            _ => None,
        },
        theme: config.get("theme").cloned(),
        look: config.get("look").cloned(),
        svg_id: Some(Value::String(svg_id.into())),
        native: native && THEME_SHADOW_FAMILIES.contains(&graph_type),
        config,
    };
    let mut sheet = Sheet::new(&format!("#{}", crate::svg::common::css_identifier(render_id)));
    let user = user::rules(config, classes)?;
    shared_head(&mut sheet, &o)?;
    families::styles(graph_type, &mut sheet, &o)?;
    shared_tail(&mut sheet, &o, svg_id)?;
    // The selected look's rules refine the shared ones.
    let look = crate::looks::of(config);
    if !look.css.is_empty() {
        sheet.template(look.css, &o, &[])?;
    }
    if native {
        families::native(graph_type, &mut sheet, &o)?;
    }
    let symbols = !look.symbols.is_empty();
    for (selectors, body) in user {
        sheet.rule(&selectors, &body)?;
        // Authored rectangle paint reaches a look's rectangle symbols (polygons).
        if native && symbols && selectors == ".node rect" {
            sheet.rule(".node .symbol-rect", &body)?;
        }
    }
    let css = sheet.finish();
    // A look that redraws shapes as paths keeps their tag's paint.
    Ok(if look.reshapes() { reshaped_tags(&css) } else { css })
}

/// The shape tags a look's rules redraw as `<path data-shape="tag">`.
const RESHAPED_TAGS: [&str; 6] = ["rect", "polygon", "polyline", "circle", "ellipse", "line"];

/// `css` with every rule that selects a shape tag followed by its twin for
/// that shape redrawn as a path (`path[data-shape="rect"]`), so it keeps
/// the paint (and the cascade order) of its tag.
fn reshaped_tags(css: &str) -> String {
    let mut out = String::with_capacity(css.len() * 2);
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let selectors = &rest[..open];
        // The block's end, nested blocks (`@media`, `@keyframes`) included.
        let mut depth = 0;
        let mut close = open;
        for (i, c) in rest[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        close = open + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        let block = &rest[..=close];
        out.push_str(block);
        if !selectors.trim_start().starts_with('@') {
            let twins: Vec<String> = selectors.split(',').filter_map(reshaped_selector).collect();
            if !twins.is_empty() {
                out.push_str(&twins.join(","));
                out.push_str(&rest[open..=close]);
            }
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// The selector with its shape tags as reshaped paths (`None`: it names none).
fn reshaped_selector(selector: &str) -> Option<String> {
    let mut out = String::new();
    let mut found = false;
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String, found: &mut bool, before: Option<char>| {
        // A type selector stands at the start of a compound selector.
        let starts = matches!(before, None | Some(' ' | '>' | '+' | '~' | '(' | ','));
        if starts && RESHAPED_TAGS.contains(&word.as_str()) {
            out.push_str(&format!("path[data-shape=\"{word}\"]"));
            *found = true;
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    let mut before = None;
    let mut word_before = None;
    for c in selector.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            if word.is_empty() {
                word_before = before;
            }
            word.push(c);
        } else {
            flush(&mut word, &mut out, &mut found, word_before);
            out.push(c);
        }
        before = Some(c);
    }
    flush(&mut word, &mut out, &mut found, word_before);
    found.then_some(out)
}

/// `styles.ts` before the diagram's rules.
fn shared_head(s: &mut Sheet, o: &Options) -> Res<()> {
    let stroke = to_string(&nullish(o.get(K::STROKE_WIDTH), Some(1.into())));
    s.template(
        r#"
&{font-family:${fontFamily};font-size:${fontSize};fill:${textColor};}
@keyframes edge-animation-frame{from{stroke-dashoffset:0;}}
@keyframes dash{to{stroke-dashoffset:0;}}
.edge-animation-slow{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 50s linear infinite;stroke-linecap:round;}
.edge-animation-fast{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 20s linear infinite;stroke-linecap:round;}
.error-icon{fill:${errorBkgColor};}
.error-text{fill:${errorTextColor};stroke:${errorTextColor};}
.edge-thickness-normal{stroke-width:${stroke}px;}
.edge-thickness-thick{stroke-width:3.5px;}
.edge-pattern-solid{stroke-dasharray:0;}
.edge-thickness-invisible{stroke-width:0;fill:none;}
.edge-pattern-dashed{stroke-dasharray:3;}
.edge-pattern-dotted{stroke-dasharray:2;}
.marker{fill:${lineColor};stroke:${lineColor};}
.marker.cross{stroke:${lineColor};}
svg{font-family:${fontFamily};font-size:${fontSize};}
p{margin:0;}
"#,
        o,
        &[("stroke", &stroke)],
    )
}

/// `styles.ts` after the diagram's rules: the default look's node strokes and
/// shadows.
fn shared_tail(s: &mut Sheet, o: &Options, svg_id: &str) -> Res<()> {
    let stroke = to_string(&nullish(o.get(K::STROKE_WIDTH), Some(1.into())));
    let paint = if o.truthy(K::USE_GRADIENT) {
        format!("url({svg_id}-gradient)")
    } else {
        o.text(K::NODE_BORDER)
    };
    let shadow = drop_shadow(o, svg_id)?;
    s.template(
        r#"
[data-look].node rect,[data-look].cluster rect,[data-look].node polygon{stroke:${paint};filter:${shadow};}
[data-look].swimlane.cluster rect{filter:none;}
[data-look].node path{stroke:${paint};stroke-width:${stroke}px;}
[data-look].node .outer-path{filter:${shadow};}
[data-look].node .solid-line path{stroke:${nodeBorder};filter:none;}
[data-look].node circle{stroke:${paint};filter:${shadow};}
[data-look].node circle .state-start{fill:#000000;}
[data-look].icon-shape .icon{fill:${paint};filter:${shadow};}
"#,
        o,
        &[("paint", &paint), ("shadow", &shadow), ("stroke", &stroke)],
    )
}

/// `options.dropShadow` with its `url(#drop-shadow)` filter pointed at this
/// SVG's, or `none`. In our SVG a CSS `drop-shadow()` is the filter
/// `{svgId}-theme-shadow` the graph painter defines ([`theme_shadow`]):
/// WebKitGTK drops CSS filter functions on SVG shapes in a transformed page.
pub(crate) fn drop_shadow(o: &Options, svg_id: &str) -> Res<String> {
    if o.native && o.get(K::DROP_SHADOW).as_ref().and_then(Value::as_str).and_then(parse_shadow).is_some() {
        return Ok(format!("url({svg_id}-theme-shadow)"));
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
    o.get(K::DROP_SHADOW).as_ref().and_then(Value::as_str).and_then(parse_shadow)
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
