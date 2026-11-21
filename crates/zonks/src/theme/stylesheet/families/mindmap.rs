//! `diagrams/mindmap/styles.ts`: one colour section per scale colour.
use super::{Options, Res, Sheet};
use crate::theme::stylesheet::drop_shadow;
use crate::theme::vars::Key;
use crate::theme::vars::key as K;
use crate::theme::vars::{V, darken, is_dark, lighten, nullish, number, or, to_string, upto};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let theme = o.get(Key::name("theme")).and_then(|t| t.as_str().map(str::to_owned)).unwrap_or_default();
    let redux = theme.contains("redux");
    let root_label = if redux {
        o.text(K::NODE_BORDER)
    } else {
        o.text(if theme == "neutral" { K::C_SCALE_LABEL1 } else { K::C_SCALE_LABEL0 })
    };
    s.template(".edge{stroke-width:3;}", o, &[])?;
    sections(s, o, &theme)?;
    s.template(
        r#"
.section-root rect,.section-root path,.section-root circle,.section-root polygon{fill:${git0};}
.section-root text{fill:${gitBranchLabel0};}
.section-root span{color:${rootSpan};}
.icon-container{height:100%;display:flex;justify-content:center;align-items:center;}
.edge{fill:none;}
.mindmap-node-label{dy:1em;alignment-baseline:middle;text-anchor:middle;dominant-baseline:middle;text-align:center;}
[data-look="neo"].mindmap-node{filter:${shadow};}
[data-look="neo"].mindmap-node.section-root rect,[data-look="neo"].mindmap-node.section-root path,[data-look="neo"].mindmap-node.section-root circle,[data-look="neo"].mindmap-node.section-root polygon{fill:${rootFill};}
[data-look="neo"].mindmap-node.section-root .text-inner-tspan,[data-look="neo"].mindmap-node.section-root span{fill:${rootLabel};color:${rootLabel};}
"#,
        o,
        &[
            ("rootSpan", &if redux { o.text(K::NODE_BORDER) } else { o.text(K::GIT_BRANCH_LABEL0) }),
            ("shadow", &drop_shadow(o, &o.text(K::SVG_ID))?),
            ("rootFill", &if redux { o.text(K::MAIN_BKG) } else { o.text(K::GIT0) }),
            ("rootLabel", &root_label),
        ],
    )?;
    if o.truthy(K::USE_GRADIENT) && o.truthy(K::SVG_ID) && o.truthy(K::MAIN_BKG) {
        for i in limit(o) {
            s.template(
                r#"
[data-look="neo"].mindmap-node.section-${n} rect,[data-look="neo"].mindmap-node.section-${n} path,[data-look="neo"].mindmap-node.section-${n} circle,[data-look="neo"].mindmap-node.section-${n} polygon{stroke:url(${svgId}-gradient);fill:${mainBkg};}
.section-${n} line{stroke-width:0;}
"#,
                o,
                &[("n", &(i as i64 - 1).to_string())],
            )?;
        }
    }
    Ok(())
}

/// The sections `for (let i = 0; i < options.THEME_COLOR_LIMIT; i++)` emits.
pub(super) fn limit(o: &Options) -> std::ops::Range<usize> {
    upto(number(&o.get(K::THEME_COLOR_LIMIT)))
}

/// The section line colours `genSections` derives (`lineColorN`, lightened
/// or darkened): unused by the rules, but they must be colours.
pub(super) fn check_line_colors(o: &Options) -> Res<()> {
    for i in limit(o) {
        let line: V = or(o.get(Key::name(&format!("lineColor{i}"))), o.get(Key::name(&format!("cScaleInv{i}"))));
        if is_dark(&line)? {
            lighten(&line, 20.0)?;
        } else {
            darken(&line, 20.0)?;
        }
    }
    Ok(())
}

/// `genSections(options)`.
fn sections(s: &mut Sheet, o: &Options, theme: &str) -> Res<()> {
    check_line_colors(o)?;
    let neo = o.get(Key::name("look")).and_then(|l| l.as_str().map(|l| l == "neo")).unwrap_or(false);
    let redux = theme == "redux" || theme == "redux-dark";
    for i in limit(o) {
        let at = |name: &str| o.text(Key::name(&format!("{name}{i}")));
        let width = if neo { (10 - (i as i64 - 1) * 2).max(2) } else { 17 - 3 * i as i64 };
        let neo_label = if redux {
            o.text(K::NODE_BORDER)
        } else if theme == "neutral" {
            o.text(K::C_SCALE_LABEL1)
        } else {
            at("cScaleLabel")
        };
        let neo_fill = if redux || theme == "neutral" {
            o.text(K::MAIN_BKG)
        } else {
            at("cScale")
        };
        let neo_stroke = if redux { o.text(K::NODE_BORDER) } else { at("cScale") };
        let neo_edge = if theme.contains("redux") || theme == "neo-dark" {
            o.text(K::NODE_BORDER)
        } else {
            at("cScale")
        };
        s.template(
            r#"
.section-${n} rect,.section-${n} path,.section-${n} circle,.section-${n} polygon,.section-${n} path{fill:${scale};}
.section-${n} text{fill:${label};}
.section-${n} span{color:${label};}
.node-icon-${n}{font-size:40px;color:${label};}
.section-edge-${n}{stroke:${scale};}
.edge-depth-${n}{stroke-width:${width};}
.section-${n} line{stroke:${inv};stroke-width:3;}
.disabled,.disabled circle,.disabled text{fill:lightgray;}
.disabled text{fill:#efefef;}
[data-look="neo"].mindmap-node.section-${n} rect,[data-look="neo"].mindmap-node.section-${n} path,[data-look="neo"].mindmap-node.section-${n} circle,[data-look="neo"].mindmap-node.section-${n} polygon{fill:${neoFill};stroke:${neoStroke};stroke-width:${stroke}px;}
[data-look="neo"].section-edge-${n}{stroke:${neoEdge};}
[data-look="neo"].mindmap-node.section-${n} text,[data-look="neo"].mindmap-node.section-${n} span{fill:${neoLabel};color:${neoLabel};}
"#,
            o,
            &[
                ("n", &(i as i64 - 1).to_string()),
                ("scale", &at("cScale")),
                ("label", &at("cScaleLabel")),
                ("inv", &at("cScaleInv")),
                ("width", &width.to_string()),
                ("neoFill", &neo_fill),
                ("neoStroke", &neo_stroke),
                ("neoEdge", &neo_edge),
                ("neoLabel", &neo_label),
                ("stroke", &to_string(&nullish(o.get(K::STROKE_WIDTH), Some(2.into())))),
            ],
        )?;
    }
    Ok(())
}
