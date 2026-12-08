//! `diagrams/treeView/styles.ts`.
use super::{Options, Res, Sheet, field, merged};
use serde_json::json;

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let options = merged(
        o,
        json!({
            "labelFontSize": "16px",
            "labelColor": "black",
            "lineColor": "black",
            "iconColor": "#546e7a",
            "descriptionColor": "#6a9955",
            "highlightBg": "rgba(255, 193, 7, 0.15)",
            "highlightStroke": "#ffc107",
        }),
        "treeView",
    );
    // The size the renderer measures with (an invalid one is 16px).
    let size = crate::diagrams::px_size_css(options.get("labelFontSize"), 16.0);
    s.template_with(
        r#"
.treeView-node-label{font-size:${labelFontSize};fill:${labelColor};white-space:pre;}
.treeView-node-dir{font-weight:bold;}
.treeView-node-line{stroke:${lineColor};}
.treeView-node-icon{color:${iconColor};}
.treeView-node-description{font-size:${labelFontSize};fill:${descriptionColor};font-style:italic;white-space:pre;}
.treeView-highlight-bg{fill:${highlightBg};stroke:${highlightStroke};stroke-width:1;}
"#,
        &|name| if name == "labelFontSize" { size.clone() } else { field(&options, name) },
    )
}
