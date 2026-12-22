//! `diagrams/requirement/styles.js`.
use super::{Options, Res, Sheet};
use crate::theme::stylesheet::families::{requirement_label_bkg as label_bkg, requirement_slots as slots};
use crate::theme::vars::key as K;
use crate::theme::vars::{or, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    colors(s, o)?;
    let line = o.text(K::STROKE_WIDTH);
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

/// `genColor()`: a border (and fill) per palette slot.
fn colors(s: &mut Sheet, o: &Options) -> Res<()> {
    for (i, (color, fill)) in slots(o)?.iter().enumerate() {
        let fill = fill.as_ref().map_or(String::new(), |f| format!("fill:{f};"));
        let slot = format!(r#"[data-look][data-color-id="color-{i}"].node"#);
        s.rule(&format!("{slot} path"), &format!("stroke:{color};{fill}"))?;
        s.rule(&format!("{slot}  rect"), &format!("stroke:{color};{fill}"))?;
    }
    Ok(())
}
