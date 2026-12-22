//! `diagrams/class/styles.js`.
use super::{ICON_STYLES, Options, Res, Sheet};
use crate::theme::stylesheet::families::class_slots as slots;
use crate::theme::vars::key as K;
use crate::theme::vars::{or, to_string};

/// Mermaid's rules, with one of zonks' (jdi #469): `.noteLabel text` gives a
/// note's text the note text colour. Mermaid's HTML note label (a `span`)
/// takes it from `.noteLabel .nodeLabel`, but zonks draws HTML labels as SVG
/// `<text>`, where `.label text` (the class text colour) would win over the
/// text's `currentColor`; Mermaid's own SVG labels (`htmlLabels: false`) have
/// the class text colour there too, unreadable on a dark theme's light note.
pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    colors(s, o)?;
    let group_text = to_string(&or(o.get(K::NODE_BORDER), o.get(K::CLASS_TEXT)));
    s.template(
        r#"
g.classGroup text{fill:${groupText};stroke:none;font-family:${fontFamily};font-size:10px;}
g.classGroup text .title{font-weight:bolder;}
.cluster-label text{fill:${titleColor};}
.cluster-label span{color:${titleColor};}
.cluster-label span p{background-color:transparent;}
.cluster rect{fill:${clusterBkg};stroke:${clusterBorder};stroke-width:1px;}
.cluster text{fill:${titleColor};}
.cluster span{color:${titleColor};}
.nodeLabel,.edgeLabel{color:${classText};}
.noteLabel .nodeLabel,.noteLabel .edgeLabel{color:${noteTextColor};}
.edgeLabel .label rect{fill:${mainBkg};}
.label text{fill:${classText};}
.noteLabel text{fill:${noteTextColor};}
.labelBkg{background:${mainBkg};}
.edgeLabel .label span{background:${mainBkg};}
.classTitle{font-weight:bolder;}
.node rect,.node circle,.node ellipse,.node polygon,.node path{fill:${mainBkg};stroke:${nodeBorder};stroke-width:${strokeWidth};}
.divider{stroke:${nodeBorder};stroke-width:1;}
g.clickable{cursor:pointer;}
g.classGroup rect{fill:${mainBkg};stroke:${nodeBorder};}
g.classGroup line{stroke:${nodeBorder};stroke-width:1;}
.classLabel .box{stroke:none;stroke-width:0;fill:${mainBkg};opacity:0.5;}
.classLabel .label{fill:${nodeBorder};font-size:10px;}
.relation{stroke:${lineColor};stroke-width:${strokeWidth};fill:none;}
.dashed-line{stroke-dasharray:3;}
.dotted-line{stroke-dasharray:1 2;}
[id$="-compositionStart"],.composition{fill:${lineColor}!important;stroke:${lineColor}!important;stroke-width:1;}
[id$="-compositionEnd"],.composition{fill:${lineColor}!important;stroke:${lineColor}!important;stroke-width:1;}
[id$="-dependencyStart"],.dependency{fill:${lineColor}!important;stroke:${lineColor}!important;stroke-width:1;}
[id$="-dependencyEnd"],.dependency{fill:${lineColor}!important;stroke:${lineColor}!important;stroke-width:1;}
[id$="-extensionStart"],.extension{fill:transparent!important;stroke:${lineColor}!important;stroke-width:1;}
[id$="-extensionEnd"],.extension{fill:transparent!important;stroke:${lineColor}!important;stroke-width:1;}
[id$="-aggregationStart"],.aggregation{fill:transparent!important;stroke:${lineColor}!important;stroke-width:1;}
[id$="-aggregationEnd"],.aggregation{fill:transparent!important;stroke:${lineColor}!important;stroke-width:1;}
[id$="-lollipopStart"],.lollipop{fill:${mainBkg}!important;stroke:${lineColor}!important;stroke-width:1;}
[id$="-lollipopEnd"],.lollipop{fill:${mainBkg}!important;stroke:${lineColor}!important;stroke-width:1;}
.edgeTerminals{font-size:11px;line-height:initial;}
.classTitleText{text-anchor:middle;font-size:18px;fill:${textColor};}
.edgeLabel[data-look]{background-color:${edgeLabelBackground};text-align:center;}
.edgeLabel[data-look] p{background-color:${edgeLabelBackground};}
.edgeLabel[data-look] rect{opacity:0.5;background-color:${edgeLabelBackground};fill:${edgeLabelBackground};}
"#,
        o,
        &[("groupText", &group_text)],
    )?;
    s.template(ICON_STYLES, o, &[])
}

/// `genColor(options)`: a class box's outline and divider (and fill) per
/// palette slot.
fn colors(s: &mut Sheet, o: &Options) -> Res<()> {
    for (i, (color, fill)) in slots(o)?.iter().enumerate() {
        let fill = fill.as_ref().map_or(String::new(), |f| format!("fill:{f};"));
        let slot = format!(r#"[data-look][data-color-id="color-{i}"].node"#);
        s.rule(&format!("{slot} .outer-path path"), &format!("stroke:{color};{fill}"))?;
        s.rule(&format!("{slot} .divider path"), &format!("stroke:{color};"))?;
    }
    Ok(())
}
