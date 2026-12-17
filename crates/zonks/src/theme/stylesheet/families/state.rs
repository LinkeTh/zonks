//! `diagrams/state/styles.js`.
use super::palette::{container_palette, is_color_theme, palette};
use super::{Options, Res, Sheet};
use crate::theme::stylesheet::drop_shadow;
use crate::theme::vars::key as K;
use crate::theme::vars::{Key, nullish, or, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    colors(s, o)?;
    let either = |a: &str, b: &str| to_string(&or(o.get(Key::name(a)), o.get(Key::name(b))));
    let stroke = to_string(&or(o.get(K::STROKE_WIDTH), Some(1.into())));
    let border = either("stateBorder", "nodeBorder");
    let alt = if o.truthy(K::ALT_BACKGROUND) {
        o.text(K::ALT_BACKGROUND)
    } else {
        "#efefef".into()
    };
    let border_paint = if o.truthy(K::USE_GRADIENT) {
        format!("url({}-gradient)", o.text(K::SVG_ID))
    } else {
        border.clone()
    };
    s.template(
        r#"
defs [id$="-barbEnd"]{fill:${transitionColor};stroke:${transitionColor};}
g.stateGroup text{fill:${nodeBorder};stroke:none;font-size:10px;}
g.stateGroup text{fill:${textColor};stroke:none;font-size:10px;}
g.stateGroup .state-title{font-weight:bolder;fill:${stateLabelColor};}
g.stateGroup rect{fill:${mainBkg};stroke:${nodeBorder};}
g.stateGroup line{stroke:${lineColor};stroke-width:${stroke};}
.transition{stroke:${transitionColor};stroke-width:${stroke};fill:none;}
.stateGroup .composit{fill:${background};border-bottom:1px;}
.stateGroup .alt-composit{fill:#e0e0e0;border-bottom:1px;}
.state-note{stroke:${noteBorderColor};fill:${noteBkgColor};}
.state-note text{fill:${noteTextColor};stroke:none;font-size:10px;}
.stateLabel .box{stroke:none;stroke-width:0;fill:${mainBkg};opacity:0.5;}
.edgeLabel .label rect{fill:${labelBackgroundColor};opacity:0.5;}
.edgeLabel{background-color:${edgeLabelBackground};text-align:center;}
.edgeLabel p{background-color:${edgeLabelBackground};}
.edgeLabel rect{opacity:0.5;background-color:${edgeLabelBackground};fill:${edgeLabelBackground};}
.edgeLabel .label text{fill:${transitionLabel};}
.label div .edgeLabel{color:${transitionLabel};}
.stateLabel text{fill:${stateLabelColor};font-size:10px;font-weight:bold;}
.node circle.state-start{fill:${specialStateColor};stroke:${specialStateColor};}
.node .fork-join{fill:${specialStateColor};stroke:${specialStateColor};}
.node circle.state-end{fill:${innerEndBackground};stroke:${background};stroke-width:1.5;}
.end-state-inner{fill:${composite};stroke-width:1.5;}
.node rect{fill:${stateBkg};stroke:${border};stroke-width:${stroke}px;}
.node polygon{fill:${mainBkg};stroke:${border};stroke-width:${stroke}px;}
[id$="-barbEnd"]{fill:${lineColor};}
.statediagram-cluster rect{fill:${compositeTitleBackground};stroke:${border};stroke-width:${stroke}px;}
.cluster-label,.nodeLabel{color:${stateLabelColor};}
.statediagram-cluster rect.outer{rx:5px;ry:5px;}
.statediagram-state .divider{stroke:${border};}
.statediagram-state .title-state{rx:5px;ry:5px;}
.statediagram-cluster.statediagram-cluster .inner{fill:${composite};}
.statediagram-cluster.statediagram-cluster-alt .inner{fill:${alt};}
.statediagram-cluster .inner{rx:0;ry:0;}
.statediagram-state rect.basic{rx:5px;ry:5px;}
.statediagram-state rect.divider{stroke-dasharray:10,10;fill:${alt};}
.note-edge{stroke-dasharray:5;}
.statediagram-note rect{fill:${noteBkgColor};stroke:${noteBorderColor};stroke-width:1px;rx:0;ry:0;}
.statediagram-note rect{fill:${noteBkgColor};stroke:${noteBorderColor};stroke-width:1px;rx:0;ry:0;}
.statediagram-note text{fill:${noteTextColor};}
.statediagram-note .nodeLabel{color:${noteTextColor};}
.statediagram .edgeLabel{color:red;}
[id$="-dependencyStart"],[id$="-dependencyEnd"]{fill:${lineColor};stroke:${lineColor};stroke-width:${stroke};}
.statediagramTitleText{text-anchor:middle;font-size:18px;fill:${textColor};}
[data-look].statediagram-cluster rect{fill:${mainBkg};stroke:${borderPaint};stroke-width:${borderWidth};}
[data-look].statediagram-cluster rect.outer{rx:${radius}px;ry:${radius}px;filter:${shadow};}
"#,
        o,
        &[
            ("stroke", &stroke),
            ("border", &border),
            ("alt", &alt),
            ("transitionLabel", &either("transitionLabelColor", "tertiaryTextColor")),
            ("composite", &either("compositeBackground", "background")),
            ("stateBkg", &either("stateBkg", "mainBkg")),
            ("borderPaint", &border_paint),
            ("borderWidth", &to_string(&nullish(o.get(K::STROKE_WIDTH), Some(1.into())))),
            ("shadow", &drop_shadow(o, &o.text(K::SVG_ID))?),
        ],
    )
}

/// `genColor(options)`: composite states' and regions' borders (and title
/// tint) per palette slot.
fn colors(s: &mut Sheet, o: &Options) -> Res<()> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    let (borders, fills) = if is_color_theme(&o.get(K::THEME), &border) {
        (palette(&border)?.unwrap_or_default(), palette(&o.get(K::BKG_COLOR_ARRAY))?)
    } else if let Some(container) = container_palette(o)? {
        container
    } else {
        return Ok(());
    };
    for (i, color) in borders.iter().enumerate() {
        let tint = fills.as_ref().map_or(String::new(), |f| format!("fill:{};", f[i % f.len()]));
        let slot = format!(r#"[data-look][data-color-id="color-{i}"].statediagram-cluster"#);
        let stroke = format!("stroke:{color};");
        for (selector, body) in [
            ("rect.outer", format!("{stroke}{tint}")),
            ("rect.inner", stroke.clone()),
            ("rect.divider", format!("{stroke}{tint}")),
            (".outer path[stroke='none']", tint.clone()),
            (".outer path[fill='none']", stroke.clone()),
            (".divider path[stroke='none']", tint.clone()),
            (".divider path[fill='none']", stroke.clone()),
        ] {
            s.rule(&format!("{slot} {selector}"), &body)?;
        }
    }
    Ok(())
}
