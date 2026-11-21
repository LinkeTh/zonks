//! The `redux` theme (Mermaid's `theme-redux.js`).
use crate::theme::vars::key as K;
use crate::theme::vars::*;

pub(super) fn constructor(t: &mut ThemeVars) -> Res<()> {
    // # Base variables
    // - Background - used to know what the background color is of the diagram. This is used for
    //   deducing colors for instance line color. Default value is #f4f4f4.
    t.set(K::BACKGROUND, s("#ffffff"));
    t.set(K::PRIMARY_COLOR, s("#cccccc"));
    t.set(K::MAIN_BKG, s("#ffffff"));
    t.set(K::NOTE_BKG_COLOR, s("#fff5ad"));
    t.set(K::NOTE_TEXT_COLOR, s("#28253D"));
    t.set(K::THEME_COLOR_LIMIT, n(12.0));
    t.set(K::RADIUS, n(12.0));
    t.set(K::STROKE_WIDTH, n(2.0));
    t.set(K::PRIMARY_BORDER_COLOR, mk_border(&s("#28253D"), t.truthy(K::DARK_MODE))?);
    // dark
    t.set(K::FONT_FAMILY, s("\"Recursive Variable\", arial, sans-serif"));
    t.set(K::FONT_SIZE, s("14px"));
    // Neo-specific
    t.set(K::NODE_BORDER, s("#28253D"));
    t.set(K::STATE_BORDER, s("#28253D"));
    t.set(K::USE_GRADIENT, b(false));
    t.set(K::GRADIENT_START, s("#0042eb"));
    t.set(K::GRADIENT_STOP, s("#eb0042"));
    t.set(K::DROP_SHADOW, s("url(#drop-shadow)"));
    t.set(K::NODE_SHADOW, b(true));
    t.set(K::TERTIARY_COLOR, s("#ffffff"));
    t.set(K::CLUSTER_BKG, s("#F9F9FB"));
    t.set(K::CLUSTER_BORDER, s("#BDBCCC"));
    t.set(K::NOTE_BORDER_COLOR, s("#FACC15"));
    // Architecture Diagram variables
    t.set(K::ARCH_EDGE_COLOR, s("calculated"));
    t.set(K::ARCH_EDGE_ARROW_COLOR, s("calculated"));
    t.set(K::ARCH_EDGE_WIDTH, s("3"));
    t.set(K::ARCH_GROUP_BORDER_COLOR, t.get(K::PRIMARY_BORDER_COLOR));
    t.set(K::ARCH_GROUP_BORDER_WIDTH, s("2px"));
    // Sequence Diagram variables
    t.set(K::ACTOR_BORDER, s("#28253D"));
    t.set(K::FILTER_COLOR, s("#000000"));
    Ok(())
}

pub(super) fn update_colors(t: &mut ThemeVars) -> Res<()> {
    super::neo::colors(t, true)
}
