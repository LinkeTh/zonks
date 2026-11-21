//! `diagrams/treemap/styles.ts`.
use super::{Options, Res, Sheet, field, merged};
use crate::theme::vars::{nullish, to_string};
use serde_json::json;

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    if crate::theme::native_variables(o.config).is_some() {
        s.rule(
            ".treemapSection rect.treemapSection,.treemapLeafGroup rect.treemapLeaf",
            "fill-opacity:1;",
        )?;
    }
    let theme = super::default_theme_under(o)?;
    let options = merged(
        o,
        json!({
            "sectionStrokeColor": "black",
            "sectionStrokeWidth": "1",
            "sectionFillColor": "#efefef",
            "leafStrokeColor": "black",
            "leafStrokeWidth": "1",
            "leafFillColor": "#efefef",
            "labelFontSize": "12px",
            "valueFontSize": "10px",
            "titleFontSize": "14px",
        }),
        "treemap",
    );
    let pick = |key: &str, theme_key: &str| to_string(&nullish(options.get(key).cloned(), theme.get(theme_key).cloned()));
    let (title, label, value) = (
        pick("titleColor", "titleColor"),
        pick("labelColor", "textColor"),
        pick("valueColor", "textColor"),
    );
    s.template_with(
        r#"
.treemapNode.section{stroke:${sectionStrokeColor};stroke-width:${sectionStrokeWidth};fill:${sectionFillColor};}
.treemapNode.leaf{stroke:${leafStrokeColor};stroke-width:${leafStrokeWidth};fill:${leafFillColor};}
.treemapLabel{fill:${label};font-size:${labelFontSize};}
.treemapValue{fill:${value};font-size:${valueFontSize};}
.treemapTitle{fill:${title};font-size:${titleFontSize};}
"#,
        &|name| match name {
            "label" => label.clone(),
            "value" => value.clone(),
            "title" => title.clone(),
            _ => field(&options, name),
        },
    )
}
