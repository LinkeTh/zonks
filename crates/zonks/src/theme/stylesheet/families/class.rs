//! `diagrams/class/styles.js`.
use super::palette::{color_slot_count, is_color_theme, palette};
use super::{Options, Res};
use crate::theme::vars::key as K;

/// `genColor(options)`'s slots: each slot's border and fill (`None`: no
/// fills); none without a colour theme.
pub(in crate::theme::stylesheet) fn slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    if !is_color_theme(&o.get(K::THEME), &border) {
        return Ok(vec![]);
    }
    let borders = palette(&border)?.unwrap_or_default();
    let fills = palette(&o.get(K::BKG_COLOR_ARRAY))?;
    Ok((0..color_slot_count(&o.get(K::THEME_COLOR_LIMIT), &border))
        .map(|i| (borders[i % borders.len()].clone(), fills.as_ref().map(|f| f[i % f.len()].clone())))
        .collect())
}
