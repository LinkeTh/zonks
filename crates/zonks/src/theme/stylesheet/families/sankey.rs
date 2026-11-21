//! `diagrams/sankey/styles.js`.
use super::{Options, Res, Sheet};
use crate::theme::vars::key as K;
use crate::theme::vars::{or, s as text, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let halo = to_string(&or(or(o.get(K::MAIN_BKG), o.get(K::BACKGROUND)), text("#fff")));
    s.template(
        r#"
.label{font-family:${fontFamily};}
.node-labels{font-family:${fontFamily};}
.sankey-label-bg{stroke:${halo};stroke-width:4px;stroke-linejoin:round;paint-order:stroke;}
.sankey-label-fg{fill:${textColor};}
.node rect{shape-rendering:crispEdges;}
.link{fill:none;stroke-opacity:0.5;mix-blend-mode:multiply;}
"#,
        o,
        &[("halo", &halo)],
    )
}
