//! `diagrams/pie/pieStyles.ts`.
use super::{Options, Res, Sheet};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    s.template(
        r#"
.pieCircle{stroke:${pieStrokeColor};stroke-width:${pieStrokeWidth};opacity:${pieOpacity};}
.pieCircle.highlighted{scale:1.05;opacity:1;}
.pieCircle.highlightedOnHover:hover{transition-duration:250ms;scale:1.05;opacity:1;}
.pieOuterCircle{stroke:${pieOuterStrokeColor};stroke-width:${pieOuterStrokeWidth};fill:none;}
.pieTitleText{text-anchor:middle;font-size:${pieTitleTextSize};fill:${pieTitleTextColor};font-family:${fontFamily};}
.slice{font-family:${fontFamily};fill:${pieSectionTextColor};font-size:${pieSectionTextSize};}
.legend text{fill:${pieLegendTextColor};font-family:${fontFamily};font-size:${pieLegendTextSize};}
"#,
        o,
        &[],
    )
}
