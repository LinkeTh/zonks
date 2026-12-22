//! `diagrams/kanban/styles.ts`: one colour section per scale colour.
use super::{ICON_STYLES, Options, Res, Sheet};
use crate::theme::stylesheet::families::scale_sections as limit;
use crate::theme::vars::Key;
use crate::theme::vars::key as K;
use crate::theme::vars::{darken, lighten, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    s.template(".edge{stroke-width:3;}", o, &[])?;
    let dark = o.truthy(K::DARK_MODE);
    for i in limit(o) {
        let at = |name: &str| o.get(Key::name(&format!("{name}{i}")));
        let scale = at("cScale");
        let adjusted = to_string(&if crate::theme::native_variables(o.config).is_some() {
            scale.clone()
        } else if dark {
            darken(&scale, 10.0).unwrap_or_else(|_| scale.clone())
        } else {
            lighten(&scale, 10.0).unwrap_or_else(|_| scale.clone())
        });
        s.template(
            r#"
.section-${n} rect,.section-${n} path,.section-${n} circle,.section-${n} polygon,.section-${n} path{fill:${adjusted};stroke:${adjusted};}
.section-${n} text{fill:${label};}
.node-icon-${n}{font-size:40px;color:${label};}
.section-edge-${n}{stroke:${scale};}
.edge-depth-${n}{stroke-width:${width};}
.section-${n} line{stroke:${inv};stroke-width:3;}
.disabled,.disabled circle,.disabled text{fill:lightgray;}
.disabled text{fill:#efefef;}
.node rect,.node circle,.node ellipse,.node polygon,.node path{fill:${background};stroke:${nodeBorder};stroke-width:1px;}
.kanban-ticket-link{fill:${background};stroke:${nodeBorder};text-decoration:underline;}
"#,
            o,
            &[
                ("n", &(i as i64 - 1).to_string()),
                ("adjusted", &adjusted),
                ("label", &to_string(&at("cScaleLabel"))),
                ("scale", &to_string(&scale)),
                ("inv", &to_string(&at("cScaleInv"))),
                ("width", &(17 - 3 * i as i64).to_string()),
            ],
        )?;
    }
    s.template(
        r#"
.section-root rect,.section-root path,.section-root circle,.section-root polygon{fill:${git0};}
.section-root text{fill:${gitBranchLabel0};}
.icon-container{height:100%;display:flex;justify-content:center;align-items:center;}
.edge{fill:none;}
.cluster-label,.label{color:${textColor};fill:${textColor};}
.kanban-label{dy:1em;alignment-baseline:middle;text-anchor:middle;dominant-baseline:middle;text-align:center;}
"#,
        o,
        &[],
    )?;
    s.template(ICON_STYLES, o, &[])
}
