//! `diagrams/requirement/styles.js`.
use super::palette::{is_color_theme, palette, safe_look};
use super::{Options, Res, Sheet};
use crate::theme::vars::key as K;
use crate::theme::vars::{nullish, or, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    colors(s, o)?;
    let neo = o.config.get("look").and_then(|l| l.as_str()) == Some("neo");
    let line = if neo { o.text(K::STROKE_WIDTH) } else { "1px".into() };
    let text = to_string(&or(o.get(K::NODE_TEXT_COLOR), o.get(K::TEXT_COLOR)));
    let label_bkg = label_bkg(o);
    s.template(
        r#"
marker{fill:${relationColor};stroke:${relationColor};}
marker.cross{stroke:${lineColor};}
svg{font-family:${fontFamily};font-size:${fontSize};}
.reqBox{fill:${requirementBackground};fill-opacity:1.0;stroke:${requirementBorderColor};stroke-width:${requirementBorderSize};}
.reqTitle,.reqLabel{fill:${requirementTextColor};}
.reqLabelBox{fill:${relationLabelBackground};fill-opacity:1.0;}
.req-title-line{stroke:${requirementBorderColor};stroke-width:${requirementBorderSize};}
.relationshipLine{stroke:${relationColor};stroke-width:${line};}
.relationshipLabel{fill:${relationLabelColor};}
.edgeLabel{background-color:${edgeLabelBackground};}
.edgeLabel .label rect{fill:${edgeLabelBackground};}
.edgeLabel .label text{fill:${relationLabelColor};}
.divider{stroke:${nodeBorder};stroke-width:1;}
.label{font-family:${fontFamily};color:${text};}
.label text,span{fill:${text};color:${text};}
.labelBkg{background-color:${labelBkg};}
"#,
        o,
        &[("line", &line), ("text", &text), ("labelBkg", &label_bkg)],
    )
}

/// The `.labelBkg` background.
pub(super) fn label_bkg(o: &Options) -> String {
    to_string(&nullish(
        o.config.pointer("/themeVariables/requirementEdgeLabelBackground").cloned(),
        o.get(K::EDGE_LABEL_BACKGROUND),
    ))
}

/// `genColor()`: a border (and fill) per palette slot.
fn colors(s: &mut Sheet, o: &Options) -> Res<()> {
    let theme = o.config.get("theme").cloned();
    let variables = o.config.get("themeVariables");
    let border = variables.and_then(|v| v.get("borderColorArray")).cloned();
    if !is_color_theme(&theme, &border) {
        return Ok(());
    }
    let look = safe_look(&o.config.get("look").cloned());
    let fills = palette(&variables.and_then(|v| v.get("bkgColorArray")).cloned())?;
    for (i, color) in palette(&border)?.unwrap_or_default().iter().enumerate() {
        let fill = fills.as_ref().map_or(String::new(), |f| format!("fill:{};", f[i % f.len()]));
        let slot = format!(r#"[data-look="{look}"][data-color-id="color-{i}"].node"#);
        s.rule(&format!("{slot} path"), &format!("stroke:{color};{fill}"))?;
        s.rule(&format!("{slot}  rect"), &format!("stroke:{color};{fill}"))?;
    }
    Ok(())
}
