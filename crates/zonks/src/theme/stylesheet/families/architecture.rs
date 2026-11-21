//! `diagrams/architecture/architectureStyles.ts`.
use super::{Options, Res, Sheet};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    s.template(
        r#"
.edge{stroke-width:${archEdgeWidth};stroke:${archEdgeColor};fill:none;}
.arrow{fill:${archEdgeArrowColor};}
.node-bkg{fill:none;stroke:${archGroupBorderColor};stroke-width:${archGroupBorderWidth};stroke-dasharray:8;}
.node-icon-text{display:flex;align-items:center;}
.node-icon-text>div{color:#fff;margin:1px;height:fit-content;text-align:center;overflow:hidden;display:-webkit-box;-webkit-box-orient:vertical;}
"#,
        o,
        &[],
    )
}
