//! `diagrams/er/styles.ts`.
use super::{Options, Res, Sheet};
use crate::theme::stylesheet::families::{er_label, er_label_bkg as label_bkg, er_slots as slots, fade};
use crate::theme::vars::key as K;
use crate::theme::vars::{Key, nullish, or, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    colors(s, o)?;
    let er_label = er_label(o);
    let label_bkg = label_bkg(o)?;
    let faded = fade(&o.text(K::TERTIARY_COLOR), 0.5)?;
    let line = o.text(K::STROKE_WIDTH);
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
[data-look].labelBkg{background-color:${faded};}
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

/// `genColor(options)`: an entity's border (and fill) per palette slot.
fn colors(s: &mut Sheet, o: &Options) -> Res<()> {
    for (i, (color, fill)) in slots(o)?.iter().enumerate() {
        let fill = fill.as_ref().map_or(String::new(), |f| format!("fill:{f};"));
        let slot = format!(r#"[data-look][data-color-id="color-{i}"].node"#);
        s.rule(&format!("{slot} path"), &format!("stroke:{color};{fill}"))?;
        s.rule(&format!("{slot} rect"), &format!("stroke:{color};{fill}"))?;
    }
    Ok(())
}
