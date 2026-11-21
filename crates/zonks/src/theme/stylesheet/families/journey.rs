//! `diagrams/user-journey/styles.js`.
use super::{ICON_STYLES, Options, Res, Sheet};
use crate::theme::vars::key as K;

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let face = if o.truthy(K::FACE_COLOR) {
        o.text(K::FACE_COLOR)
    } else {
        "#FFF8DC".into()
    };
    s.template(
        r#"
.label{font-family:${fontFamily};color:${textColor};}
.mouth{stroke:#666;}
line{stroke:${textColor};}
.legend{fill:${textColor};font-family:${fontFamily};}
.label text{fill:#333;}
.label{color:${textColor};}
.face{fill:${face};stroke:#999;}
.node rect,.node circle,.node ellipse,.node polygon,.node path{fill:${mainBkg};stroke:${nodeBorder};stroke-width:1px;}
.node .label{text-align:center;}
.node.clickable{cursor:pointer;}
.arrowheadPath{fill:${arrowheadColor};}
.edgePaths .path{stroke:${lineColor};stroke-width:1.5px;}
.flowchart-link{stroke:${lineColor};fill:none;}
.edgeLabel{background-color:${edgeLabelBackground};text-align:center;}
.edgeLabel rect{opacity:0.5;}
.cluster text{fill:${titleColor};}
div.mermaidTooltip{position:absolute;text-align:center;max-width:200px;padding:2px;font-family:${fontFamily};font-size:12px;background:${tertiaryColor};border:1px solid ${border2};border-radius:2px;pointer-events:none;z-index:100;}
.task-type-0,.section-type-0{fill:${fillType0};}
.task-type-1,.section-type-1{fill:${fillType1};}
.task-type-2,.section-type-2{fill:${fillType2};}
.task-type-3,.section-type-3{fill:${fillType3};}
.task-type-4,.section-type-4{fill:${fillType4};}
.task-type-5,.section-type-5{fill:${fillType5};}
.task-type-6,.section-type-6{fill:${fillType6};}
.task-type-7,.section-type-7{fill:${fillType7};}
"#,
        o,
        &[("face", &face)],
    )?;
    s.template(ICON_STYLES, o, &[])
}
