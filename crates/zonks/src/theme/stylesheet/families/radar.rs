//! `diagrams/radar/styles.ts`: the theme's `radar` block under the diagram's
//! `radar` options, one curve and legend colour per scale colour.
use super::{Options, Res, Sheet, clean_and_merge, field};
use crate::theme::vars::key as K;
use crate::theme::vars::{number, upto};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let theme = super::default_theme_under(o)?;
    let radar = clean_and_merge(theme.get("radar"), o.get(K::RADAR).as_ref());
    let lookup = |name: &str| match name.strip_prefix("theme.") {
        Some(key) => field(&theme, key),
        None => field(&radar, name),
    };
    s.template_with(
        r#"
.radarTitle{font-size:${theme.fontSize};color:${theme.titleColor};dominant-baseline:hanging;text-anchor:middle;}
.radarAxisLine{stroke:${axisColor};stroke-width:${axisStrokeWidth};}
.radarAxisLabel{font-size:${axisLabelFontSize}px;color:${axisColor};}
.radarGraticule{fill:${graticuleColor};fill-opacity:${graticuleOpacity};stroke:${graticuleColor};stroke-width:${graticuleStrokeWidth};}
.radarLegendText{text-anchor:start;font-size:${legendFontSize}px;dominant-baseline:hanging;}
"#,
        &lookup,
    )?;
    for i in upto(number(&theme.get("THEME_COLOR_LIMIT").cloned())) {
        let color = field(&theme, &format!("cScale{i}"));
        s.template_with(
            r#"
.radarCurve-${i}{color:${color};fill:${color};fill-opacity:${curveOpacity};stroke:${color};stroke-width:${curveStrokeWidth};}
.radarLegendBox-${i}{fill:${color};fill-opacity:${curveOpacity};stroke:${color};}
"#,
            &|name| match name {
                "i" => i.to_string(),
                "color" => color.clone(),
                _ => lookup(name),
            },
        )?;
    }
    Ok(())
}
