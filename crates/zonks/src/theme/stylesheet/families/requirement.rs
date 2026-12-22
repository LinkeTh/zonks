//! `diagrams/requirement/styles.js`.
use super::palette::{is_color_theme, palette};
use super::{Options, Res};
use crate::theme::vars::key as K;
use crate::theme::vars::{nullish, to_string};

/// The `.labelBkg` background.
pub(in crate::theme::stylesheet) fn label_bkg(o: &Options) -> String {
    to_string(&nullish(
        o.config.pointer("/themeVariables/requirementEdgeLabelBackground").cloned(),
        o.get(K::EDGE_LABEL_BACKGROUND),
    ))
}

/// `genColor()`'s slots: each slot's border and fill (`None`: no fills);
/// none without a colour theme.
pub(in crate::theme::stylesheet) fn slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    let theme = o.config.get("theme").cloned();
    let variables = o.config.get("themeVariables");
    let border = variables.and_then(|v| v.get("borderColorArray")).cloned();
    if !is_color_theme(&theme, &border) {
        return Ok(vec![]);
    }
    let fills = palette(&variables.and_then(|v| v.get("bkgColorArray")).cloned())?;
    Ok(palette(&border)?
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, color)| (color, fills.as_ref().map(|f| f[i % f.len()].clone())))
        .collect())
}
