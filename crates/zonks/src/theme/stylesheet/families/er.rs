//! `diagrams/er/styles.ts`.
use super::flowchart::fade;
use super::palette::{is_color_theme, palette, safe_look};
use super::{Options, Res, Sheet};
use crate::theme::vars::key as K;
use crate::theme::vars::{Key, nullish, or, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    colors(s, o)?;
    let er_label = er_label(o);
    let label_bkg = label_bkg(o)?;
    let faded = fade(&o.text(K::TERTIARY_COLOR), 0.5)?;
    let neo = o.get(Key::name("look")).and_then(|l| l.as_str().map(|l| l == "neo")).unwrap_or(false);
    let line = if neo { o.text(K::STROKE_WIDTH) } else { "1px".into() };
    let either = |a: &str, b: &str| to_string(&nullish(o.get(Key::name(a)), o.get(Key::name(b))));
    s.template(
        r#"
.entityBox{fill:${mainBkg};stroke:${nodeBorder};}
.relationshipLabelBox{fill:${tertiaryColor};opacity:0.7;background-color:${tertiaryColor};}
.relationshipLabelBox rect{opacity:0.5;}
.labelBkg{background-color:${labelBkg};}
.edgeLabel{background-color:${edgeLabel};}
.edgeLabel .label rect{fill:${edgeLabel};}
.edgeLabel .label text{fill:${textColor};}
.edgeLabel .label{fill:${nodeBorder};font-size:14px;}
.label{font-family:${fontFamily};color:${text};}
.edge-pattern-dashed{stroke-dasharray:8,8;}
.node rect,.node circle,.node ellipse,.node polygon{fill:${mainBkg};stroke:${nodeBorder};stroke-width:${line};}
.relationshipLine{stroke:${lineColor};stroke-width:${line};fill:none;}
.marker{fill:none!important;stroke:${lineColor}!important;stroke-width:1;}
[data-look=neo].labelBkg{background-color:${faded};}
.cluster rect{fill:${clusterFill};stroke:${clusterStroke};stroke-width:1px;}
.cluster text{fill:${title};}
.cluster-label text{fill:${title};}
"#,
        o,
        &[
            ("labelBkg", &label_bkg),
            ("edgeLabel", &er_label.unwrap_or_else(|| o.text(K::EDGE_LABEL_BACKGROUND))),
            ("text", &to_string(&or(o.get(K::NODE_TEXT_COLOR), o.get(K::TEXT_COLOR)))),
            ("line", &line),
            ("faded", &faded),
            ("clusterFill", &either("clusterBkg", "mainBkg")),
            ("clusterStroke", &either("clusterBorder", "nodeBorder")),
            ("title", &either("titleColor", "textColor")),
        ],
    )
}

/// `erEdgeLabelBackground` under the colour themes when set.
fn er_label(o: &Options) -> Option<String> {
    let color_theme = matches!(o.get(K::THEME), Some(serde_json::Value::String(t)) if t == "redux-color" || t == "redux-dark-color");
    let er_label = o.get(K::ER_EDGE_LABEL_BACKGROUND);
    (color_theme && crate::theme::vars::truthy(&er_label)).then(|| to_string(&er_label))
}

/// The `.labelBkg` background.
pub(super) fn label_bkg(o: &Options) -> Res<String> {
    match er_label(o) {
        Some(label) => Ok(label),
        None => fade(&o.text(K::TERTIARY_COLOR), 0.5),
    }
}

/// `genColor(options)`: an entity's border (and fill) per palette slot.
fn colors(s: &mut Sheet, o: &Options) -> Res<()> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    if !is_color_theme(&o.get(K::THEME), &border) {
        return Ok(());
    }
    let look = safe_look(&o.get(K::LOOK));
    let fills = palette(&o.get(K::BKG_COLOR_ARRAY))?;
    for (i, color) in palette(&border)?.unwrap_or_default().iter().enumerate() {
        let fill = fills.as_ref().map_or(String::new(), |f| format!("fill:{};", f[i % f.len()]));
        let slot = format!(r#"[data-look="{look}"][data-color-id="color-{i}"].node"#);
        s.rule(&format!("{slot} path"), &format!("stroke:{color};{fill}"))?;
        s.rule(&format!("{slot} rect"), &format!("stroke:{color};{fill}"))?;
    }
    Ok(())
}
