//! Each diagram family's rules: Mermaid's `getStyles` of that diagram
//! (`diagrams/<family>/styles.*`) as templates over the theme variables.
use super::{Options, Sheet};
use crate::theme::vars::Res;
use crate::theme::vars::key as K;
use serde_json::Value;

mod agentflow;
mod architecture;
mod block;
mod c4;
mod class;
mod cynefin;
mod er;
mod flowchart;
mod gantt;
mod git;
mod ishikawa;
mod journey;
mod kanban;
mod mindmap;
mod packet;
mod palette;
mod pie;
mod radar;
mod railroad;
mod requirement;
mod sankey;
mod sequence;
mod state;
mod timeline;
mod tree_view;
mod treemap;
mod usecase;
mod venn;
mod wardley;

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
pub(super) fn native(graph_type: &str, s: &mut Sheet, o: &Options) -> Res<()> {
    let edge_label = || o.text(K::EDGE_LABEL_BACKGROUND);
    let half = || flowchart::fade(&edge_label(), 0.5);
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
        "er" => (er::label_bkg(o)?, "none".into()),
        "requirement" => (requirement::label_bkg(o), "none".into()),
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
/// `xychart`, `eventmodeling`, `quadrantChart`) or an unknown one.
pub(super) fn styles(graph_type: &str, s: &mut Sheet, o: &Options) -> Res<()> {
    match graph_type {
        "architecture" => architecture::styles(s, o),
        "c4" => c4::styles(s, o),
        "eventmodeling" if crate::theme::native_variables(o.config).is_some() => s.template(".em-box{color:${textColor};}", o, &[]),
        "cynefin" => cynefin::styles(s, o),
        "ishikawa" => ishikawa::styles(s, o),
        "journey" => journey::styles(s, o),
        "packet" => packet::styles(s, o),
        "pie" => pie::styles(s, o),
        "radar" => radar::styles(s, o),
        "requirement" => requirement::styles(s, o),
        "sankey" => sankey::styles(s, o),
        // ZenUML diagrams are drawn as sequence diagrams.
        "sequence" | "zenuml" => sequence::styles(s, o),
        "treeView" => tree_view::styles(s, o),
        "treemap" => treemap::styles(s, o),
        "venn" => venn::styles(s, o),
        "wardley" => wardley::styles(s, o),
        "gantt" => gantt::styles(s, o),
        "classDiagram" => class::styles(s, o),
        "stateDiagram" => state::styles(s, o),
        "gitGraph" => git::styles(s, o),
        "usecase" => usecase::styles(s, o),
        "railroad" | "railroadEbnf" | "railroadAbnf" | "railroadPeg" => railroad::styles(s, o),
        "flowchart-v2" | "flowchart-elk" => flowchart::styles(s, o),
        "swimlane" => flowchart::swimlane(s, o),
        "er" => er::styles(s, o),
        "block" => block::styles(s, o),
        "mindmap" => mindmap::styles(s, o),
        "kanban" => kanban::styles(s, o),
        "timeline" => timeline::styles(s, o),
        "agentflow" => agentflow::styles(s, o),
        _ => Ok(()),
    }
}

/// `cleanAndMerge(defaults, data)`: es-toolkit's `merge({}, defaults, data)`.
pub(super) fn clean_and_merge(defaults: Option<&Value>, data: Option<&Value>) -> Value {
    let mut merged = Value::Object(serde_json::Map::new());
    crate::config::merge::deep_merge(&mut merged, defaults.unwrap_or(&Value::Null));
    if let Some(data) = data.filter(|v| !v.is_null()) {
        crate::config::merge::deep_merge(&mut merged, data);
    }
    merged
}

/// `cleanAndMerge(defaults, options[key])`: a family's style options over
/// their defaults.
pub(super) fn merged(o: &Options, defaults: Value, key: &str) -> Value {
    clean_and_merge(Some(&defaults), o.get(crate::theme::vars::Key::name(key)).as_ref())
}

/// `cleanAndMerge(getThemeVariables(), getConfig().themeVariables)`: the
/// default theme's variables under the configuration's.
pub(super) fn default_theme_under(o: &Options) -> Res<Value> {
    let default = crate::theme::variables("default", None).ok_or("default theme missing")??;
    Ok(clean_and_merge(Some(&default), o.config.get("themeVariables")))
}

/// `String(object[key])`.
pub(super) fn field(object: &Value, key: &str) -> String {
    crate::theme::vars::to_string(&object.get(key).cloned())
}
