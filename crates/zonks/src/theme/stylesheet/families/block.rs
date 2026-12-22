//! `diagrams/block/styles.ts`.
use super::palette::{color_slot_count, container_palette, is_color_theme, palette};
use super::{Options, Res};
use crate::theme::vars::key as K;

/// `genColor(options)`'s slots: each slot's border and fill (`None`: no
/// fills).
pub(in crate::theme::stylesheet) fn slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    let (borders, fills, count) = if is_color_theme(&o.get(K::THEME), &border) {
        let count = color_slot_count(&o.get(K::THEME_COLOR_LIMIT), &border);
        (palette(&border)?.unwrap_or_default(), palette(&o.get(K::BKG_COLOR_ARRAY))?, count)
    } else if let Some((borders, fills)) = container_palette(o)? {
        let count = borders.len();
        (borders, fills, count)
    } else {
        return Ok(vec![]);
    };
    Ok((0..count)
        .map(|i| (borders[i % borders.len()].clone(), fills.as_ref().map(|f| f[i % f.len()].clone())))
        .collect())
}
