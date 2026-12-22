//! `diagrams/flowchart/styles.ts` (also the `flowchart-elk` and `swimlane`
//! diagrams, `diagrams/swimlanes/styles.ts` adding the lane rules).
use super::palette::{color_slot_count, container_palette, is_color_theme, palette};
use super::{Options, Res};
use crate::theme::khroma;
use crate::theme::vars::key as K;

/// `fade(color, opacity)`: the colour's channels at `opacity`; a colour
/// khroma does not read (`none`, `oklch()`) as it is.
pub(in crate::theme::stylesheet) fn fade(color: &str, opacity: f64) -> Res<String> {
    let color = &*crate::theme::stylesheet::split_important(color).0;
    let channel = |name| khroma::channel(color, name);
    let (Ok(r), Ok(g), Ok(b)) = (channel("r"), channel("g"), channel("b")) else {
        return Ok(color.to_owned());
    };
    Ok(khroma::rgba_numbers(r, g, b, opacity))
}

/// `genColor(options)`'s slots: each slot's border and lane fill (`None`:
/// the theme fills no lanes).
pub(in crate::theme::stylesheet) fn slots(o: &Options) -> Res<Vec<(String, Option<String>)>> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    let (borders, fills, count) = if is_color_theme(&o.get(K::THEME), &border) {
        let count = color_slot_count(&o.get(K::THEME_COLOR_LIMIT), &border);
        (palette(&border)?.unwrap_or_default(), palette(&o.get(K::BKG_COLOR_ARRAY))?, count)
    } else if let Some((borders, fills)) = container_palette(o)? {
        // `containerColors`: the same rules, one per container colour.
        let count = borders.len();
        (borders, fills, count)
    } else {
        return Ok(vec![]);
    };
    Ok((0..count)
        .map(|i| (borders[i % borders.len()].clone(), fills.as_ref().map(|f| f[i % f.len()].clone())))
        .collect())
}
