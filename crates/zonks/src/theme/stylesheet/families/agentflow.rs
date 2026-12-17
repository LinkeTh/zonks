//! `diagrams/agentflow/styles.ts`: the flowchart-like rules and, under the
//! colour themes, a palette slot per node kind and per container
//! (`colorSlots.ts`).
use super::flowchart::fade;
use super::palette::{color_slot_count, container_palette, is_color_theme, palette};
use super::{ICON_STYLES, Options, Res, Sheet};
use crate::theme::vars::key as K;
use crate::theme::vars::{nullish, or, to_string};

/// `KIND_SLOT`: each node kind's palette slot, in order.
const KINDS: [&str; 7] = ["tool", "task", "decision", "input", "refdoc", "connector", "action"];

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    colors(s, o)?;
    let text = to_string(&or(o.get(K::NODE_TEXT_COLOR), o.get(K::TEXT_COLOR)));
    let stroke = |default: i64| to_string(&nullish(o.get(K::STROKE_WIDTH), Some(default.into())));
    s.template(
        r#"
.label{font-family:${fontFamily};color:${text};}
.cluster-label text{fill:${titleColor};}
.cluster-label span{color:${titleColor};}
.cluster-label span p{background-color:transparent;}
.label text,span{fill:${text};color:${text};}
.node rect,.node circle,.node ellipse,.node polygon,.node path{fill:${mainBkg};stroke:${nodeBorder};stroke-width:${nodeStroke}px;}
.node .label text,.image-shape .label,.icon-shape .label{text-anchor:middle;}
.node .katex path{fill:${text};stroke:${text};stroke-width:1px;}
.node .label,.image-shape .label,.icon-shape .label{text-align:center;}
.node.clickable{cursor:pointer;}
.root .anchor path{fill:${lineColor}!important;stroke-width:0;stroke:${lineColor};}
.arrowheadPath{fill:${arrowheadColor};}
.edgePaths .path{stroke:${lineColor};stroke-width:${edgeStroke}px;}
.flowchart-link{stroke:${lineColor};fill:none;}
.edgeLabel{background-color:${edgeLabelBackground};text-align:center;}
.edgeLabel p{background-color:${edgeLabelBackground};}
.edgeLabel rect{opacity:0.5;background-color:${edgeLabelBackground};fill:${edgeLabelBackground};}
.labelBkg{background-color:${labelBkg};}
.cluster rect{fill:${clusterBkg};stroke:${clusterBorder};stroke-width:1px;}
.flow-cluster rect{fill:none;stroke:${clusterBorder};stroke-width:0.75px;}
.node .collapsed-indicator{fill:${nodeBorder};stroke:none;stroke-width:0;opacity:0.5;}
.node .collapsed-separator{stroke-width:0.75px;}
.cluster text{fill:${titleColor};}
.cluster span{color:${titleColor};}
div.mermaidTooltip{position:absolute;text-align:center;max-width:200px;padding:2px;font-family:${fontFamily};font-size:12px;background:${tertiaryColor};border:1px solid ${border2};border-radius:2px;pointer-events:none;z-index:100;}
.agentflowTitleText{text-anchor:middle;font-size:18px;fill:${textColor};}
rect.text{fill:none;stroke-width:0;}
.icon-shape,.image-shape{background-color:${edgeLabelBackground};text-align:center;}
.icon-shape p,.image-shape p{background-color:${edgeLabelBackground};padding:2px;}
.icon-shape .label rect,.image-shape .label rect{opacity:0.5;background-color:${edgeLabelBackground};fill:${edgeLabelBackground};}
"#,
        o,
        &[
            ("text", &text),
            ("nodeStroke", &stroke(1)),
            ("edgeStroke", &stroke(2)),
            ("labelBkg", &fade(&o.text(K::EDGE_LABEL_BACKGROUND), 0.5)?),
        ],
    )?;
    s.template(ICON_STYLES, o, &[])
}

/// `genColor(options)`.
fn colors(s: &mut Sheet, o: &Options) -> Res<()> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    if !is_color_theme(&o.get(K::THEME), &border) {
        // `containerColors`: the groups only, one rule per container colour.
        if let Some((borders, fills)) = container_palette(o)? {
            for (slot, color) in borders.iter().enumerate() {
                let fill = fills.as_ref().map_or(String::new(), |f| format!("fill:{};", f[slot % f.len()]));
                let expanded = format!(r#"[data-look][data-color-id="color-{slot}"].cluster"#);
                let collapsed = format!(r#"[data-look][data-color-id="color-{slot}"].node"#);
                s.rule(
                    &format!("{expanded} rect,{collapsed} rect,{expanded} path,{collapsed} path"),
                    &format!("stroke:{color};{fill}"),
                )?;
            }
        }
        return Ok(());
    }
    let borders = palette(&border)?.unwrap_or_default();
    let fills = palette(&o.get(K::BKG_COLOR_ARRAY))?;
    let length = color_slot_count(&o.get(K::THEME_COLOR_LIMIT), &border);
    let paint = |slot: usize| {
        let fill = fills.as_ref().map_or(String::new(), |f| format!("fill:{};", f[slot % f.len()]));
        format!("stroke:{};{fill}", borders[slot % borders.len()])
    };
    for (slot, kind) in KINDS.iter().enumerate() {
        let sel = format!(r#"[data-look].node.af-kind-{kind}"#);
        s.rule(&format!("{sel} rect,{sel} path,{sel} polygon"), &paint(slot))?;
    }
    // `containerSlotCount` / `containerSlot`: the slots above the kinds'.
    let containers = length.saturating_sub(KINDS.len()).max(1);
    for i in 0..containers {
        let slot = KINDS.len() + i % containers;
        let slot = if length > 0 { slot % length } else { slot };
        let expanded = format!(r#"[data-look][data-color-id="color-{slot}"].cluster"#);
        let collapsed = format!(r#"[data-look][data-color-id="color-{slot}"].node"#);
        s.rule(
            &format!("{expanded} rect,{collapsed} rect,{expanded} path,{collapsed} path"),
            &paint(slot),
        )?;
    }
    Ok(())
}
