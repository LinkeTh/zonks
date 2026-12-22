//! `diagrams/state/styles.js`.
use super::palette::{container_palette, is_color_theme, palette};
use super::{Options, Res};
use crate::theme::vars::key as K;

/// `genColor(options)`'s slots: each slot's border and title tint (`None`:
/// no fills).
pub(in crate::theme::stylesheet) fn slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    let (borders, fills) = if is_color_theme(&o.get(K::THEME), &border) {
        (palette(&border)?.unwrap_or_default(), palette(&o.get(K::BKG_COLOR_ARRAY))?)
    } else if let Some(container) = container_palette(o)? {
        container
    } else {
        return Ok(vec![]);
    };
    Ok(borders
        .iter()
        .enumerate()
        .map(|(i, color)| (color.clone(), fills.as_ref().map(|f| f[i % f.len()].clone())))
        .collect())
}
