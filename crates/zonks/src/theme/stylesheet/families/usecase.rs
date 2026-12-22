//! `diagrams/usecase/styles.ts`: role colours (`usecase*` variables over the
//! generic ones) and, under the colour themes, the palette per boundary (and
//! per element with `usecase.colorScheme: rotate`).
use super::palette::{container_palette, is_color_theme, palette};
use super::{Options, Res};
use crate::theme::vars::key as K;

/// `genColor(options)`'s slots: each slot's border and fill (`None`: no
/// fills), and whether elements and actors rotate through them too.
#[expect(clippy::type_complexity, reason = "slots and a flag, read where they are made")]
pub(in crate::theme::stylesheet) fn slots(o: &Options) -> Res<(Vec<(String, Option<String>)>, bool)> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    let rotate = o.config.pointer("/usecase/colorScheme").and_then(|v| v.as_str()) == Some("rotate");
    // `containerColors` colours the boundaries only.
    let (borders, fills, rotate) = if is_color_theme(&o.get(K::THEME), &border) {
        (palette(&border)?.unwrap_or_default(), palette(&o.get(K::BKG_COLOR_ARRAY))?, rotate)
    } else if let Some((borders, fills)) = container_palette(o)? {
        (borders, fills, false)
    } else {
        return Ok((vec![], false));
    };
    let slots = borders
        .into_iter()
        .enumerate()
        .map(|(i, color)| (color, fills.as_ref().map(|f| f[i % f.len()].clone())))
        .collect();
    Ok((slots, rotate))
}
