//! `diagrams/block/styles.ts`.
use super::{ICON_STYLES, Options, Res, Sheet};
use crate::theme::stylesheet::families::{block_slots as slots, fade};
use crate::theme::vars::key as K;
use crate::theme::vars::{nullish, or, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    colors(s, o)?;
    s.template(
        r#"
.label{font-family:${fontFamily};color:${text};}
.cluster-label text{fill:${titleColor};}
.cluster-label span{color:${titleColor};}
.label text,span{fill:${text};color:${text};}
.node rect,.node circle,.node ellipse,.node polygon,.node path{fill:${mainBkg};stroke:${nodeBorder};stroke-width:${stroke}px;}
.flowchart-label text{text-anchor:middle;}
.node .label{text-align:center;}
.node.clickable{cursor:pointer;}
.arrowheadPath{fill:${arrowheadColor};}
.edgePaths .path{stroke:${lineColor};stroke-width:2.0px;}
.flowchart-link{stroke:${lineColor};fill:none;}
.edgeLabel{background-color:${edgeLabelBackground};text-align:center;}
.edgeLabel p{margin:0;padding:0;display:inline;}
.edgeLabel rect{opacity:0.5;background-color:${edgeLabelBackground};fill:${edgeLabelBackground};}
.labelBkg{background-color:${edgeLabelBackground};}
.node .cluster{fill:${clusterFill};stroke:${clusterStroke};box-shadow:rgba(50, 50, 93, 0.25) 0px 13px 27px -5px,rgba(0, 0, 0, 0.3) 0px 8px 16px -8px;stroke-width:1px;}
.cluster text{fill:${titleColor};}
.cluster span{color:${titleColor};}
div.mermaidTooltip{position:absolute;text-align:center;max-width:200px;padding:2px;font-family:${fontFamily};font-size:12px;background:${tertiaryColor};border:1px solid ${border2};border-radius:2px;pointer-events:none;z-index:100;}
.flowchartTitleText{text-anchor:middle;font-size:18px;fill:${textColor};}
"#,
        o,
        &[
            ("text", &to_string(&or(o.get(K::NODE_TEXT_COLOR), o.get(K::TEXT_COLOR)))),
            ("stroke", &to_string(&nullish(o.get(K::STROKE_WIDTH), Some(1.into())))),
            ("clusterFill", &fade(&o.text(K::CLUSTER_BKG), 0.5)?),
            ("clusterStroke", &fade(&o.text(K::CLUSTER_BORDER), 0.2)?),
        ],
    )?;
    s.template(ICON_STYLES, o, &[])
}

/// `genColor(options)`: a composite block's border (and fill) per palette slot.
fn colors(s: &mut Sheet, o: &Options) -> Res<()> {
    for (i, (color, fill)) in slots(o)?.iter().enumerate() {
        let fill = fill.as_ref().map_or(String::new(), |f| format!("fill:{f};"));
        s.rule(
            &format!(r#"[data-look][data-color-id="color-{i}"].node rect.composite"#),
            &format!("stroke:{color};{fill}"),
        )?;
    }
    Ok(())
}
