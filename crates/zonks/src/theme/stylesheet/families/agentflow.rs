//! `diagrams/agentflow/styles.ts`: the flowchart-like rules and, under the
//! colour themes, a palette slot per node kind and per container
//! (`colorSlots.ts`).
use super::palette::{color_slot_count, container_palette, is_color_theme, palette};
use super::{Options, Res};
use crate::theme::vars::key as K;

/// `KIND_SLOT`: each node kind's palette slot, in order.
const KINDS: [&str; 7] = ["tool", "task", "decision", "input", "refdoc", "connector", "action"];

/// A slot's border and fill (`None`: no fill).
pub(in crate::theme::stylesheet) type SlotPaint = (String, Option<String>);

/// The node kinds' slots and the container slots (by slot number).
pub(in crate::theme::stylesheet) type Slots = (Vec<(&'static str, SlotPaint)>, Vec<(usize, SlotPaint)>);

/// `genColor(options)`'s slots: each node kind's (`[data-look].node.af-kind-<kind>`)
/// and each container slot's (`[data-look][data-color-id="color-N"]`).
pub(in crate::theme::stylesheet) fn slots(o: &Options) -> Res<Slots> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    if !is_color_theme(&o.get(K::THEME), &border) {
        // `containerColors`: the groups only, one rule per container colour.
        let Some((borders, fills)) = container_palette(o)? else {
            return Ok((vec![], vec![]));
        };
        let containers = borders
            .iter()
            .enumerate()
            .map(|(slot, color)| (slot, (color.clone(), fills.as_ref().map(|f| f[slot % f.len()].clone()))))
            .collect();
        return Ok((vec![], containers));
    }
    let borders = palette(&border)?.unwrap_or_default();
    let fills = palette(&o.get(K::BKG_COLOR_ARRAY))?;
    let length = color_slot_count(&o.get(K::THEME_COLOR_LIMIT), &border);
    let paint = |slot: usize| (borders[slot % borders.len()].clone(), fills.as_ref().map(|f| f[slot % f.len()].clone()));
    let kinds = KINDS.iter().enumerate().map(|(slot, kind)| (*kind, paint(slot))).collect();
    // `containerSlotCount` / `containerSlot`: the slots above the kinds'.
    let count = length.saturating_sub(KINDS.len()).max(1);
    let containers = (0..count)
        .map(|i| {
            let slot = KINDS.len() + i % count;
            let slot = if length > 0 { slot % length } else { slot };
            (slot, paint(slot))
        })
        .collect();
    Ok((kinds, containers))
}
