//! `diagrams/er/styles.ts`.
use super::flowchart::fade;
use super::palette::{is_color_theme, palette};
use super::{Options, Res};
use crate::theme::vars::key as K;
use crate::theme::vars::to_string;

/// `erEdgeLabelBackground` under the colour themes when set.
pub(in crate::theme::stylesheet) fn er_label(o: &Options) -> Option<String> {
    let color_theme = matches!(o.get(K::THEME), Some(serde_json::Value::String(t)) if t == "redux-color" || t == "redux-dark-color");
    let er_label = o.get(K::ER_EDGE_LABEL_BACKGROUND);
    (color_theme && crate::theme::vars::truthy(&er_label)).then(|| to_string(&er_label))
}

/// The `.labelBkg` background.
pub(in crate::theme::stylesheet) fn label_bkg(o: &Options) -> Res<String> {
    match er_label(o) {
        Some(label) => Ok(label),
        None => fade(&o.text(K::TERTIARY_COLOR), 0.5),
    }
}

/// `genColor(options)`'s slots: each slot's border and fill (`None`: no
/// fills); none without a colour theme.
pub(in crate::theme::stylesheet) fn slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    if !is_color_theme(&o.get(K::THEME), &border) {
        return Ok(vec![]);
    }
    let fills = palette(&o.get(K::BKG_COLOR_ARRAY))?;
    Ok(palette(&border)?
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, color)| (color, fills.as_ref().map(|f| f[i % f.len()].clone())))
        .collect())
}
