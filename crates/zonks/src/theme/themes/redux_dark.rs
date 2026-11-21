//! The `redux-dark` theme (Mermaid's `theme-redux-dark.js`).
use crate::theme::vars::key as K;
use crate::theme::vars::*;

pub(super) fn constructor(t: &mut ThemeVars) -> Res<()> {
    // # Base variables
    // - Background - used to know what the background color is of the diagram. This is used for
    //   deducing colors for instance line color. Default value is #f4f4f4.
    t.set(K::BACKGROUND, s("#333"));
    t.set(K::PRIMARY_COLOR, s("#1f2020"));
    t.set(K::SECONDARY_COLOR, lighten(&t.get(K::PRIMARY_COLOR), 16.0)?);
    t.set(K::TERTIARY_COLOR, adjust(&t.get(K::PRIMARY_COLOR), &[('h', -160.0)])?);
    t.set(K::PRIMARY_BORDER_COLOR, invert(&t.get(K::BACKGROUND), 100.0)?);
    t.set(K::SECONDARY_BORDER_COLOR, mk_border(&t.get(K::SECONDARY_COLOR), t.truthy(K::DARK_MODE))?);
    t.set(K::TERTIARY_BORDER_COLOR, mk_border(&t.get(K::TERTIARY_COLOR), t.truthy(K::DARK_MODE))?);
    t.set(K::PRIMARY_TEXT_COLOR, invert(&t.get(K::PRIMARY_COLOR), 100.0)?);
    t.set(K::SECONDARY_TEXT_COLOR, invert(&t.get(K::SECONDARY_COLOR), 100.0)?);
    t.set(K::TERTIARY_TEXT_COLOR, invert(&t.get(K::TERTIARY_COLOR), 100.0)?);
    t.set(K::MAIN_BKG, s("#111113"));
    t.set(K::SECOND_BKG, s("calculated"));
    // resolved in updateColors()
    t.set(K::MAIN_CONTRAST_COLOR, s("lightgrey"));
    t.set(K::DARK_TEXT_COLOR, lighten(&invert(&s("#323D47"), 100.0)?, 10.0)?);
    t.set(K::BORDER1, s("#ccc"));
    t.set(K::BORDER2, rgba_numbers(255.0, 255.0, 255.0, 0.25));
    t.set(K::ARROWHEAD_COLOR, invert(&t.get(K::BACKGROUND), 100.0)?);
    t.set(K::FONT_FAMILY, s("\"Recursive Variable\", arial, sans-serif"));
    t.set(K::FONT_SIZE, s("14px"));
    t.set(K::LABEL_BACKGROUND, s("#111113"));
    t.set(K::TEXT_COLOR, s("#ccc"));
    t.set(K::THEME_COLOR_LIMIT, n(12.0));
    t.set(K::RADIUS, n(12.0));
    t.set(K::STROKE_WIDTH, n(2.0));
    t.nullish(K::NOTE_BKG_COLOR, s("#FEF9C3"));
    t.nullish(K::NOTE_TEXT_COLOR, s("#28253D"));
    t.set(K::THEME_COLOR_LIMIT, n(12.0));
    // dark
    t.set(K::FONT_FAMILY, s("\"Recursive Variable\", arial, sans-serif"));
    t.set(K::FONT_SIZE, s("14px"));
    // Neo-specific
    t.set(K::NODE_BORDER, s("#FFFFFF"));
    t.set(K::STATE_BORDER, s("#FFFFFF"));
    t.set(K::USE_GRADIENT, b(false));
    t.set(K::GRADIENT_START, s("#0042eb"));
    t.set(K::GRADIENT_STOP, s("#eb0042"));
    t.set(K::DROP_SHADOW, s("url(#drop-shadow)"));
    t.set(K::NODE_SHADOW, b(true));
    // Architecture Diagram variables
    t.set(K::ARCH_EDGE_COLOR, s("calculated"));
    t.set(K::ARCH_EDGE_ARROW_COLOR, s("calculated"));
    t.set(K::ARCH_EDGE_WIDTH, s("3"));
    t.set(K::ARCH_GROUP_BORDER_COLOR, t.get(K::PRIMARY_BORDER_COLOR));
    t.set(K::ARCH_GROUP_BORDER_WIDTH, s("2px"));
    // Class Diagram variables
    t.set(K::CLUSTER_BKG, s("#1E1A2E"));
    t.set(K::CLUSTER_BORDER, s("#BDBCCC"));
    t.set(K::NOTE_BORDER_COLOR, s("#FACC15"));
    // Sequence Diagram variables
    t.set(K::NOTE_FONT_WEIGHT, n(600.0));
    t.set(K::FILTER_COLOR, s("#FFFFFF"));
    Ok(())
}

pub(super) fn update_colors(t: &mut ThemeVars) -> Res<()> {
    super::neo_dark::colors(t, true)
}
