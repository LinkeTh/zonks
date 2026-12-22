//! Mermaid 12's stylesheet of a graph family (`createUserStyles`) as text:
//! the shared rules of `styles.ts`, the family's `getStyles` as templates
//! over the theme variables, the look's and the user's. The painters write
//! this paint as attributes and nothing renders the text; tests check them,
//! and what [`super::Mentions`] says the rules name, against it.
use super::{Options, Sheet, THEME_SHADOW_FAMILIES, drop_shadow, families, user};
use crate::theme::vars::{Res, key as K, nullish, to_string};
use serde_json::Value;

mod agentflow;
mod block;
mod class;
mod er;
mod flowchart;
mod kanban;
mod mindmap;
mod requirement;
mod state;
mod usecase;

/// `globalStyles.ts` `getIconStyles()`: Font Awesome icons in labels.
const ICON_STYLES: &str = r#"
.label-icon{display:inline-block;height:1em;overflow:visible;vertical-align:-0.125em;}
.node .label-icon path{fill:currentColor;stroke:revert;stroke-width:revert;}
"#;

/// The rules of our SVG for what Mermaid draws in HTML, after the family's
/// own: HTML-layout edge labels draw Mermaid's `div.labelBkg` and the `<p>`
/// over it as `rect.labelBkg`/`rect.labelP`, filled as the family's
/// `.labelBkg` and `.edgeLabel p` rules fill the HTML boxes (`none`: no
/// rule). The SVG labels' half-transparent `.edgeLabel rect` rules (lower
/// specificity) do not reach them, as they do not reach HTML. Icon and
/// image shapes' node labels draw the same boxes, filled as `.labelBkg` and
/// `.icon-shape p, .image-shape p` fill them (not by the half-transparent
/// `.icon-shape .label rect`).
fn native(graph_type: &str, s: &mut Sheet, o: &Options) -> Res<()> {
    let edge_label = || o.text(K::EDGE_LABEL_BACKGROUND);
    let half = || families::fade(&edge_label(), 0.5);
    if matches!(graph_type, "flowchart-v2" | "flowchart-elk" | "swimlane" | "agentflow") {
        s.template(
            r#"
.icon-shape .label rect.labelBkg,.image-shape .label rect.labelBkg{opacity:1;fill:${div};}
.icon-shape .label rect.labelP,.image-shape .label rect.labelP{opacity:1;fill:${p};}
"#,
            o,
            &[("div", &half()?), ("p", &edge_label())],
        )?;
    }
    let (div, p) = match graph_type {
        "flowchart-v2" | "flowchart-elk" | "swimlane" | "agentflow" => (half()?, edge_label()),
        // No `.labelBkg` rule.
        "stateDiagram" => ("none".into(), edge_label()),
        // `.labelBkg{background:mainBkg}`; the `.edgeLabel .label span` rule
        // paints only the inline box around the block `p`.
        "classDiagram" => (o.text(K::MAIN_BKG), "none".into()),
        "er" => (families::er_label_bkg(o)?, "none".into()),
        "requirement" => (families::requirement_label_bkg(o), "none".into()),
        "usecase" => (edge_label(), edge_label()),
        // The `p` is inline, without a background.
        "block" => (edge_label(), "none".into()),
        _ => return Ok(()),
    };
    s.template(
        r#"
.edgeLabel .label rect.labelBkg{opacity:1;fill:${div};}
.edgeLabel .label rect.labelP{opacity:1;fill:${p};}
"#,
        o,
        &[("div", &div), ("p", &p)],
    )
}

/// The rules of `graph_type`; none for a type without styles (`info`,
/// `xychart`, `eventmodeling`, `quadrantChart`), one whose painters write
/// the rules' paint (their `paint` modules: cynefin, ishikawa, pie,
/// packet, journey, gantt, eventmodeling's rule for the native themes,
/// radar, sankey, wardley, venn, treemap, railroad, timeline, gitGraph,
/// architecture, c4, sequence and zenuml, treeView) or an unknown one.
fn styles(graph_type: &str, s: &mut Sheet, o: &Options) -> Res<()> {
    match graph_type {
        "requirement" => requirement::styles(s, o),
        "classDiagram" => class::styles(s, o),
        "stateDiagram" => state::styles(s, o),
        "usecase" => usecase::styles(s, o),
        "flowchart-v2" | "flowchart-elk" => flowchart::styles(s, o),
        "swimlane" => flowchart::swimlane(s, o),
        "er" => er::styles(s, o),
        "block" => block::styles(s, o),
        "mindmap" => mindmap::styles(s, o),
        "kanban" => kanban::styles(s, o),
        "agentflow" => agentflow::styles(s, o),
        _ => Ok(()),
    }
}

/// `createUserStyles(config, graphType, classDefs, svgId)`: the `<style>`
/// text for the SVG with the element id `render_id` (checked here, so every
/// entry point checks it). Rules are scoped by its ID selector, the
/// identifier escaped; `svgId` (fragment URLs) keeps it as written.
pub(crate) fn create_user_styles(
    config: &Value,
    graph_type: &str,
    classes: &[crate::theme::classes::ClassDef],
    render_id: &str,
) -> Result<String, String> {
    user_styles(config, graph_type, classes, render_id, true)
}

/// `create_user_styles` with (`native`) or without our SVG's rules for
/// what Mermaid draws in HTML (`families::native`); without them the text
/// is Mermaid's.
pub(super) fn user_styles(
    config: &Value,
    graph_type: &str,
    classes: &[crate::theme::classes::ClassDef],
    render_id: &str,
    native: bool,
) -> Result<String, String> {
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
    styles(graph_type, &mut sheet, &o)?;
    shared_tail(&mut sheet, &o, svg_id)?;
    // The selected look's rules refine the shared ones.
    let look = crate::looks::of(config);
    if !look.css.is_empty() {
        sheet.template(look.css, &o, &[])?;
    }
    if native {
        self::native(graph_type, &mut sheet, &o)?;
    }
    for (selectors, body) in user {
        sheet.rule(&selectors, &body)?;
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
pub(super) fn reshaped_tags(css: &str) -> String {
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
pub(super) fn reshaped_selector(selector: &str) -> Option<String> {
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
