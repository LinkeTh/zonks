//! `diagrams/wardley/styles.ts`: the theme's `wardley` block under the
//! diagram's `wardley` options.
use super::{Options, Res, Sheet, field};
use crate::theme::vars::key as K;

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let theme = super::default_theme_under(o)?;
    let w = super::clean_and_merge(theme.get("wardley"), o.get(K::WARDLEY).as_ref());
    s.template_with(
        r#"
.wardley-background{fill:${backgroundColor};}
.wardley-axes line,.wardley-axes path{stroke:${axisColor};}
.wardley-axis-label{fill:${axisTextColor};}
.wardley-stage-label{fill:${axisTextColor};}
.wardley-grid line{stroke:${gridColor};}
.wardley-node circle{fill:${componentFill};stroke:${componentStroke};}
.wardley-node-label{fill:${componentLabelColor};}
.wardley-link{stroke:${linkStroke};}
.wardley-link--dashed{stroke-dasharray:4 4;}
.wardley-link-label{fill:${axisTextColor};}
.wardley-trend line{stroke:${evolutionStroke};}
.wardley-annotation-line{stroke:${annotationStroke};}
.wardley-annotation circle{fill:${annotationFill};stroke:${annotationStroke};}
.wardley-annotation text{fill:${annotationTextColor};}
.wardley-annotations-box rect{fill:${annotationFill};stroke:${annotationStroke};}
.wardley-annotations-box text{fill:${annotationTextColor};}
.wardley-pipeline-box{stroke:${componentStroke};}
.wardley-notes text{fill:${axisTextColor};}
"#,
        &|name| field(&w, name),
    )
}
