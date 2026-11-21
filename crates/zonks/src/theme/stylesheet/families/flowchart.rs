//! `diagrams/flowchart/styles.ts` (also the `flowchart-elk` and `swimlane`
//! diagrams, `diagrams/swimlanes/styles.ts` adding the lane rules).
use super::palette::{color_slot_count, is_color_theme, palette, safe_look};
use super::{ICON_STYLES, Options, Res, Sheet};
use crate::theme::khroma;
use crate::theme::vars::key as K;
use crate::theme::vars::{nullish, or, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    colors(s, o)?;
    let text = to_string(&or(o.get(K::NODE_TEXT_COLOR), o.get(K::TEXT_COLOR)));
    let stroke = |default: i64| to_string(&nullish(o.get(K::STROKE_WIDTH), Some(default.into())));
    let label_bkg = fade(&o.text(K::EDGE_LABEL_BACKGROUND), 0.5)?;
    s.template(
        r#"
.label{font-family:${fontFamily};color:${text};}
.cluster-label text{fill:${titleColor};}
.cluster-label span{color:${titleColor};}
.cluster-label span p{background-color:transparent;}
.label text,span{fill:${text};color:${text};}
.node rect,.node circle,.node ellipse,.node polygon,.node path{fill:${mainBkg};stroke:${nodeBorder};stroke-width:${nodeStroke}px;}
.rough-node .label text,.node .label text,.image-shape .label,.icon-shape .label{text-anchor:middle;}
.node .katex path{fill:#000;stroke:#000;stroke-width:1px;}
.rough-node .label,.node .label,.image-shape .label,.icon-shape .label{text-align:center;}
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
.cluster text{fill:${titleColor};}
.cluster span{color:${titleColor};}
.node .collapsed-indicator{fill:${clusterBorder};stroke:none;opacity:0.6;}
.node .collapsed-separator{stroke:${clusterBorder};stroke-width:0.75px;}
div.mermaidTooltip{position:absolute;text-align:center;max-width:200px;padding:2px;font-family:${fontFamily};font-size:12px;background:${tertiaryColor};border:1px solid ${border2};border-radius:2px;pointer-events:none;z-index:100;}
.flowchartTitleText{text-anchor:middle;font-size:18px;fill:${textColor};}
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
            ("labelBkg", &label_bkg),
        ],
    )?;
    s.template(ICON_STYLES, o, &[])
}

/// `diagrams/swimlanes/styles.ts`: the flowchart rules, lane borders hidden.
pub(super) fn swimlane(s: &mut Sheet, o: &Options) -> Res<()> {
    styles(s, o)?;
    s.template(
        r#"
.swimlane.cluster:not([data-color-id]) rect{stroke:${clusterBorder}!important;}
[data-look="neo"].cluster rect{filter:none;}
"#,
        o,
        &[],
    )
}

/// `fade(color, opacity)`: the colour's channels at `opacity`.
pub(super) fn fade(color: &str, opacity: f64) -> Res<String> {
    let channel = |name| khroma::channel(color, name);
    Ok(khroma::rgba_numbers(channel("r")?, channel("g")?, channel("b")?, opacity))
}

/// A palette slot's rules (`genColor`) with a lane fill.
const SLOT_RULES_FILLED: &str = r#"
[data-look="${look}"][data-color-id="color-${i}"].cluster:not(.swimlane) rect{stroke:${color};fill:${fill};}
[data-look="${look}"][data-color-id="color-${i}"].cluster:not(.swimlane) path{stroke:${color};fill:${fill};}
[data-look="${look}"][data-color-id="color-${i}"].swimlane.cluster rect.swimlane-title,[data-look="${look}"][data-color-id="color-${i}"].swimlane.cluster rect.swimlane-body{stroke:${color};fill:${fill};}
[data-look="${look}"][data-color-id="color-${i}"].swimlane.cluster .swimlane-title path:nth-of-type(2),[data-look="${look}"][data-color-id="color-${i}"].swimlane.cluster .swimlane-body path:nth-of-type(2){stroke:${color};}
[data-look="${look}"][data-color-id="color-${i}"].swimlane.cluster .swimlane-title path:first-of-type,[data-look="${look}"][data-color-id="color-${i}"].swimlane.cluster .swimlane-body path:first-of-type{stroke:${fill};}
[data-look="${look}"][data-color-id="color-${i}"].node .collapsed-group,[data-look="${look}"][data-color-id="color-${i}"].rough-node .collapsed-group,[data-look="${look}"][data-color-id="color-${i}"].node .collapsed-group path,[data-look="${look}"][data-color-id="color-${i}"].rough-node .collapsed-group path{stroke:${color};fill:${fill};}
[data-look="${look}"][data-color-id="color-${i}"].node .collapsed-indicator,[data-look="${look}"][data-color-id="color-${i}"].rough-node .collapsed-indicator{fill:${color};}
[data-look="${look}"][data-color-id="color-${i}"].node .collapsed-separator,[data-look="${look}"][data-color-id="color-${i}"].rough-node .collapsed-separator{stroke:${color};}
"#;

/// A palette slot's rules (`genColor`) without lane fills.
const SLOT_RULES: &str = r#"
[data-look="${look}"][data-color-id="color-${i}"].cluster:not(.swimlane) rect{stroke:${color};}
[data-look="${look}"][data-color-id="color-${i}"].cluster:not(.swimlane) path{stroke:${color};}
[data-look="${look}"][data-color-id="color-${i}"].swimlane.cluster rect.swimlane-title,[data-look="${look}"][data-color-id="color-${i}"].swimlane.cluster rect.swimlane-body{stroke:${color};}
[data-look="${look}"][data-color-id="color-${i}"].swimlane.cluster .swimlane-title path:nth-of-type(2),[data-look="${look}"][data-color-id="color-${i}"].swimlane.cluster .swimlane-body path:nth-of-type(2){stroke:${color};}
[data-look="${look}"][data-color-id="color-${i}"].node .collapsed-group,[data-look="${look}"][data-color-id="color-${i}"].rough-node .collapsed-group,[data-look="${look}"][data-color-id="color-${i}"].node .collapsed-group path,[data-look="${look}"][data-color-id="color-${i}"].rough-node .collapsed-group path{stroke:${color};}
[data-look="${look}"][data-color-id="color-${i}"].node .collapsed-indicator,[data-look="${look}"][data-color-id="color-${i}"].rough-node .collapsed-indicator{fill:${color};}
[data-look="${look}"][data-color-id="color-${i}"].node .collapsed-separator,[data-look="${look}"][data-color-id="color-${i}"].rough-node .collapsed-separator{stroke:${color};}
"#;

/// `genColor(options)`: subgraph containers, lanes and collapsed subgraphs
/// per palette slot (rect and handDrawn path forms).
fn colors(s: &mut Sheet, o: &Options) -> Res<()> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    if !is_color_theme(&o.get(K::THEME), &border) {
        return Ok(());
    }
    let look = safe_look(&o.get(K::LOOK));
    let borders = palette(&border)?.unwrap_or_default();
    let fills = palette(&o.get(K::BKG_COLOR_ARRAY))?;
    for i in 0..color_slot_count(&o.get(K::THEME_COLOR_LIMIT), &border) {
        let color = &borders[i % borders.len()];
        let lane_fill = fills.as_ref().map(|f| &f[i % f.len()]);
        let i = i.to_string();
        match lane_fill {
            Some(f) => s.template(SLOT_RULES_FILLED, o, &[("look", &look), ("i", &i), ("color", color), ("fill", f)])?,
            None => s.template(SLOT_RULES, o, &[("look", &look), ("i", &i), ("color", color)])?,
        }
    }
    Ok(())
}
