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
        config,
    };
    let mut sheet = Sheet::new(&format!("#{}", crate::svg::common::css_identifier(render_id)));
    let user = user::rules(config, classes)?;
    shared_head(&mut sheet, &o)?;
    families::styles(graph_type, &mut sheet, &o)?;
    shared_tail(&mut sheet, &o, svg_id)?;
    if native {
        families::native(graph_type, &mut sheet, &o)?;
    }
    for (selectors, body) in user {
        sheet.rule(&selectors, &body)?;
    }
    Ok(sheet.finish())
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

/// `styles.ts` after the diagram's rules: the neo look's node strokes and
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
.node .neo-node{stroke:${nodeBorder};}
[data-look="neo"].node rect,[data-look="neo"].cluster rect,[data-look="neo"].node polygon{stroke:${paint};filter:${shadow};}
[data-look="neo"].swimlane.cluster rect{filter:none;}
[data-look="neo"].node path{stroke:${paint};stroke-width:${stroke}px;}
[data-look="neo"].node .outer-path{filter:${shadow};}
[data-look="neo"].node .neo-line path{stroke:${nodeBorder};filter:none;}
[data-look="neo"].node circle{stroke:${paint};filter:${shadow};}
[data-look="neo"].node circle .state-start{fill:#000000;}
[data-look="neo"].icon-shape .icon{fill:${paint};filter:${shadow};}
[data-look="neo"].icon-shape .icon-neo path{stroke:${paint};filter:${shadow};}
"#,
        o,
        &[("paint", &paint), ("shadow", &shadow), ("stroke", &stroke)],
    )
}

/// `options.dropShadow` with its `url(#drop-shadow)` filter pointed at this
/// SVG's, or `none`.
pub(crate) fn drop_shadow(o: &Options, svg_id: &str) -> Res<String> {
    match o.get(K::DROP_SHADOW) {
        Some(Value::String(shadow)) if !shadow.is_empty() => Ok(shadow.replacen("url(#drop-shadow)", &format!("url({svg_id}-drop-shadow)"), 1)),
        value if truthy(&value) => Err("TypeError: options.dropShadow.replace is not a function".into()),
        _ => Ok("none".into()),
    }
}

#[cfg(test)]
mod tests;
