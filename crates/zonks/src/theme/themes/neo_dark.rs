//! The `neo-dark` theme (Mermaid's `theme-neo-dark.js`).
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
    t.set(K::MAIN_BKG, s("#2a2020"));
    t.set(K::SECOND_BKG, s("calculated"));
    // resolved in updateColors()
    t.set(K::MAIN_CONTRAST_COLOR, s("lightgrey"));
    t.set(K::DARK_TEXT_COLOR, lighten(&invert(&s("#323D47"), 100.0)?, 10.0)?);
    t.set(K::BORDER1, s("#ccc"));
    t.set(K::BORDER2, rgba_numbers(255.0, 255.0, 255.0, 0.25));
    t.set(K::ARROWHEAD_COLOR, invert(&t.get(K::BACKGROUND), 100.0)?);
    t.set(K::FONT_FAMILY, s("arial, sans-serif"));
    t.set(K::FONT_SIZE, s("14px"));
    t.set(K::LABEL_BACKGROUND, s("#181818"));
    t.set(K::TEXT_COLOR, s("#ccc"));
    t.set(K::THEME_COLOR_LIMIT, n(12.0));
    t.set(K::RADIUS, n(3.0));
    t.set(K::STROKE_WIDTH, n(1.0));
    t.set(K::NOTE_BKG_COLOR, s("#fff5ad"));
    t.set(K::NOTE_TEXT_COLOR, s("#333"));
    t.set(K::THEME_COLOR_LIMIT, n(12.0));
    // dark
    t.set(K::FONT_FAMILY, s("arial, sans-serif"));
    t.set(K::FONT_SIZE, s("14px"));
    // Neo-specific
    // this.nodeBorder = 'none';
    // this.stateBorder = 'none';
    t.set(K::USE_GRADIENT, b(true));
    t.set(K::GRADIENT_START, s("#0042eb"));
    t.set(K::GRADIENT_STOP, s("#eb0042"));
    t.set(K::DROP_SHADOW, s("drop-shadow( 1px 2px 2px rgba(185,185,185,0.2))"));
    // Architecture Diagram variables
    t.set(K::ARCH_EDGE_COLOR, s("calculated"));
    t.set(K::ARCH_EDGE_ARROW_COLOR, s("calculated"));
    t.set(K::ARCH_EDGE_WIDTH, s("3"));
    t.set(K::ARCH_GROUP_BORDER_COLOR, t.get(K::PRIMARY_BORDER_COLOR));
    t.set(K::ARCH_GROUP_BORDER_WIDTH, s("2px"));
    t.set(K::NOTE_FONT_WEIGHT, s("normal"));
    t.set(K::FONT_WEIGHT, s("normal"));
    Ok(())
}

pub(super) fn update_colors(t: &mut ThemeVars) -> Res<()> {
    colors(t, false)
}

/// `neo-dark`'s `updateColors`, also `redux-dark`'s (`theme-redux-dark.js` is a copy of it with
/// its own ink, git colours and the pinned values marked `redux`).
pub(super) fn colors(t: &mut ThemeVars, redux: bool) -> Res<()> {
    let ink = if redux { "#FFFFFF" } else { "#333" };
    // The || is to make sure that if the variable has been defined by a user override that value is to be used
    // Main
    t.or(K::PRIMARY_TEXT_COLOR, if t.truthy(K::DARK_MODE) { s("#eee") } else { s(ink) });
    // invert(this.primaryColor);
    t.or_with(K::SECONDARY_COLOR, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', -120.0)]))?;
    t.or_with(K::TERTIARY_COLOR, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 180.0), ('l', 5.0)]))?;
    t.or_with(K::PRIMARY_BORDER_COLOR, |t| mk_border(&t.get(K::PRIMARY_COLOR), t.truthy(K::DARK_MODE)))?;
    t.or_with(K::SECONDARY_BORDER_COLOR, |t| {
        mk_border(&t.get(K::SECONDARY_COLOR), t.truthy(K::DARK_MODE))
    })?;
    t.or_with(K::TERTIARY_BORDER_COLOR, |t| mk_border(&t.get(K::TERTIARY_COLOR), t.truthy(K::DARK_MODE)))?;
    t.or_with(K::NOTE_BORDER_COLOR, |t| mk_border(&t.get(K::NOTE_BKG_COLOR), t.truthy(K::DARK_MODE)))?;
    t.or(K::NOTE_BKG_COLOR, s("#fff5ad"));
    t.or(K::NOTE_TEXT_COLOR, s(ink));
    t.or_with(K::SECONDARY_TEXT_COLOR, |t| invert(&t.get(K::SECONDARY_COLOR), 100.0))?;
    t.or_with(K::TERTIARY_TEXT_COLOR, |t| invert(&t.get(K::TERTIARY_COLOR), 100.0))?;
    t.or_with(K::LINE_COLOR, |t| invert(&t.get(K::BACKGROUND), 100.0))?;
    t.or_with(K::ARROWHEAD_COLOR, |t| invert(&t.get(K::BACKGROUND), 100.0))?;
    t.or(K::TEXT_COLOR, t.get(K::PRIMARY_TEXT_COLOR));
    t.or(K::BORDER2, t.get(K::TERTIARY_BORDER_COLOR));
    // Flowchart variables
    t.or(K::NODE_BKG, t.get(K::PRIMARY_COLOR));
    t.or(K::MAIN_BKG, t.get(K::PRIMARY_COLOR));
    // Resolve the ctor's 'calculated' placeholder, which this theme inherits from
    // theme-dark.js without the line that computes it; unresolved, every consumer
    // (railroad's terminal fill) would emit `fill: calculated`.
    t.set(
        K::SECOND_BKG,
        if strict_eq(&t.get(K::SECOND_BKG), &s("calculated")) {
            lighten(&t.get(K::MAIN_BKG), 16.0)?
        } else {
            t.get(K::SECOND_BKG)
        },
    );
    t.or(K::NODE_BORDER, t.get(K::BORDER1));
    t.or(K::CLUSTER_BKG, t.get(K::TERTIARY_COLOR));
    t.or(K::CLUSTER_BORDER, t.get(K::TERTIARY_BORDER_COLOR));
    t.or(K::DEFAULT_LINK_COLOR, t.get(K::LINE_COLOR));
    t.or(K::TITLE_COLOR, t.get(K::TERTIARY_TEXT_COLOR));
    t.or_with(K::EDGE_LABEL_BACKGROUND, |t| {
        Ok(if t.truthy(K::DARK_MODE) {
            darken(&t.get(K::SECONDARY_COLOR), 30.0)?
        } else {
            t.get(K::SECONDARY_COLOR)
        })
    })?;
    t.or(K::NODE_TEXT_COLOR, t.get(K::PRIMARY_TEXT_COLOR));
    // Agentflow variables
    t.or(K::FLOW_CONTAINER_STROKE, t.get(K::SECONDARY_BORDER_COLOR));
    // Sequence Diagram variables
    if redux {
        t.set(K::ACTOR_BORDER, s("#FFFFFF"));
        t.set(K::SIGNAL_COLOR, s("#FFFFFF"));
        t.set(K::LABEL_BOX_BORDER_COLOR, s("#BDBCCC"));
    }
    // this.actorBorder = lighten(this.border1, 0.5);
    t.or(K::ACTOR_BORDER, t.get(K::PRIMARY_BORDER_COLOR));
    t.or(K::ACTOR_BKG, t.get(K::MAIN_BKG));
    t.or(K::ACTOR_TEXT_COLOR, t.get(K::PRIMARY_TEXT_COLOR));
    t.or(K::ACTOR_LINE_COLOR, t.get(K::ACTOR_BORDER));
    t.or(K::LABEL_BOX_BKG_COLOR, t.get(K::ACTOR_BKG));
    t.or(K::SIGNAL_COLOR, t.get(K::TEXT_COLOR));
    t.or(K::SIGNAL_TEXT_COLOR, t.get(K::TEXT_COLOR));
    t.or(K::LABEL_BOX_BORDER_COLOR, t.get(K::ACTOR_BORDER));
    t.or(K::LABEL_TEXT_COLOR, t.get(K::ACTOR_TEXT_COLOR));
    t.or(K::LOOP_TEXT_COLOR, t.get(K::ACTOR_TEXT_COLOR));
    t.or_with(K::ACTIVATION_BORDER_COLOR, |t| darken(&t.get(K::SECONDARY_COLOR), 10.0))?;
    t.or(K::ACTIVATION_BKG_COLOR, t.get(K::SECONDARY_COLOR));
    t.or_with(K::SEQUENCE_NUMBER_COLOR, |t| invert(&t.get(K::LINE_COLOR), 100.0))?;
    t.or(K::RECT_BKG_COLOR, t.get(K::TERTIARY_COLOR));
    // Gantt chart variables
    t.or(K::SECTION_BKG_COLOR, t.get(K::TERTIARY_COLOR));
    t.or(K::ALT_SECTION_BKG_COLOR, s("white"));
    t.or(K::SECTION_BKG_COLOR, t.get(K::SECONDARY_COLOR));
    t.or(K::SECTION_BKG_COLOR2, t.get(K::PRIMARY_COLOR));
    t.or(K::EXCLUDE_BKG_COLOR, s("#eeeeee"));
    t.or(K::TASK_BORDER_COLOR, t.get(K::PRIMARY_BORDER_COLOR));
    t.or(K::TASK_BKG_COLOR, t.get(K::PRIMARY_COLOR));
    t.or(K::ACTIVE_TASK_BORDER_COLOR, t.get(K::PRIMARY_COLOR));
    t.or_with(K::ACTIVE_TASK_BKG_COLOR, |t| lighten(&t.get(K::PRIMARY_COLOR), 23.0))?;
    t.or(K::GRID_COLOR, s("lightgrey"));
    // `doneTaskBkgColor` is not 'lightgrey': a light fill under this theme's light
    // `taskTextDarkColor` would give 1.07:1 on done-task labels. `theme-dark.js` gets away
    // with the same fill because it pairs it with a dark ink; here the active-task fill is
    // dark, so one ink has to serve both and the fill is what has to move.
    t.or(K::DONE_TASK_BKG_COLOR, t.get(K::SECOND_BKG));
    t.or(K::DONE_TASK_BORDER_COLOR, s("grey"));
    t.or(K::CRIT_BORDER_COLOR, s("#ff8888"));
    t.or(K::CRIT_BKG_COLOR, s("red"));
    t.or(K::TODAY_LINE_COLOR, s("red"));
    t.or(K::VERT_LINE_COLOR, t.get(K::PRIMARY_BORDER_COLOR));
    t.or(K::TASK_TEXT_COLOR, t.get(K::TEXT_COLOR));
    t.or(K::TASK_TEXT_OUTSIDE_COLOR, t.get(K::TEXT_COLOR));
    t.or(K::TASK_TEXT_LIGHT_COLOR, t.get(K::TEXT_COLOR));
    t.or(K::TASK_TEXT_COLOR, t.get(K::PRIMARY_TEXT_COLOR));
    t.or(K::TASK_TEXT_DARK_COLOR, t.get(K::TEXT_COLOR));
    t.or(K::TASK_TEXT_CLICKABLE_COLOR, s("#003163"));
    // Architecture Diagram variables
    t.set(K::ARCH_EDGE_COLOR, t.get(K::LINE_COLOR));
    t.set(K::ARCH_EDGE_ARROW_COLOR, t.get(K::LINE_COLOR));
    // Sequence Diagram variables
    t.or(K::PERSON_BORDER, t.get(K::PRIMARY_BORDER_COLOR));
    t.or(K::PERSON_BKG, t.get(K::MAIN_BKG));
    // state colors
    t.or(K::TRANSITION_COLOR, t.get(K::LINE_COLOR));
    t.or(K::TRANSITION_LABEL_COLOR, t.get(K::TEXT_COLOR));
    // The color of the text tables of the states
    t.set(
        K::STATE_LABEL_COLOR,
        or(or(t.get(K::STATE_LABEL_COLOR), t.get(K::STATE_BKG)), t.get(K::PRIMARY_TEXT_COLOR)),
    );
    if redux {
        t.set(K::COMPOSITE_BACKGROUND, s("#16141F"));
        t.set(K::ALT_BACKGROUND, s("#16141F"));
        t.set(K::COMPOSITE_TITLE_BACKGROUND, s("#16141F"));
        t.set(K::STATE_EDGE_LABEL_BACKGROUND, s("#16141F"));
        t.set(K::FONT_WEIGHT, n(600.0));
        t.set(K::REQUIREMENT_EDGE_LABEL_BACKGROUND, s("#16141F"));
        t.set(K::ER_EDGE_LABEL_BACKGROUND, s("#16141F"));
        t.nullish(K::COMMIT_LINE_COLOR, s("#BDBCCC"));
    }
    t.or(K::STATE_BKG, t.get(K::MAIN_BKG));
    t.or(K::LABEL_BACKGROUND_COLOR, t.get(K::STATE_BKG));
    t.set(
        K::COMPOSITE_BACKGROUND,
        or(or(t.get(K::COMPOSITE_BACKGROUND), t.get(K::BACKGROUND)), t.get(K::TERTIARY_COLOR)),
    );
    t.or(K::ALT_BACKGROUND, s("#f0f0f0"));
    t.or(K::COMPOSITE_TITLE_BACKGROUND, t.get(K::MAIN_BKG));
    t.or(K::COMPOSITE_BORDER, t.get(K::NODE_BORDER));
    t.set(K::INNER_END_BACKGROUND, t.get(K::NODE_BORDER));
    t.or(K::ERROR_BKG_COLOR, t.get(K::TERTIARY_COLOR));
    t.or(K::ERROR_TEXT_COLOR, t.get(K::TERTIARY_TEXT_COLOR));
    t.or(K::TRANSITION_COLOR, t.get(K::LINE_COLOR));
    t.set(K::SPECIAL_STATE_COLOR, t.get(K::LINE_COLOR));
    // Color Scale
    // Each color-set will have a background, a foreground and a border color
    t.or(K::C_SCALE0, t.get(K::PRIMARY_COLOR));
    t.or(K::C_SCALE1, t.get(K::SECONDARY_COLOR));
    t.or(K::C_SCALE2, t.get(K::TERTIARY_COLOR));
    t.or_with(K::C_SCALE3, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 30.0)]))?;
    t.or_with(K::C_SCALE4, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 60.0)]))?;
    t.or_with(K::C_SCALE5, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 90.0)]))?;
    t.or_with(K::C_SCALE6, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 120.0)]))?;
    t.or_with(K::C_SCALE7, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 150.0)]))?;
    t.or_with(K::C_SCALE8, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 210.0), ('l', 150.0)]))?;
    t.or_with(K::C_SCALE9, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 270.0)]))?;
    t.or_with(K::C_SCALE10, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 300.0)]))?;
    t.or_with(K::C_SCALE11, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 330.0)]))?;
    if t.truthy(K::DARK_MODE) {
        for i in upto(number(&t.get(K::THEME_COLOR_LIMIT))) {
            t.set(Key::name(&format!("cScale{i}")), darken(&t.get(Key::name(&format!("cScale{i}"))), 75.0)?);
        }
    } else {
        for i in upto(number(&t.get(K::THEME_COLOR_LIMIT))) {
            t.set(Key::name(&format!("cScale{i}")), darken(&t.get(Key::name(&format!("cScale{i}"))), 25.0)?);
        }
    }
    // Setup the inverted color for the set
    for i in upto(number(&t.get(K::THEME_COLOR_LIMIT))) {
        t.or_with(Key::name(&format!("cScaleInv{i}")), |t| {
            invert(&t.get(Key::name(&format!("cScale{i}"))), 100.0)
        })?;
    }
    // Setup the peer color for the set, useful for borders
    for i in upto(number(&t.get(K::THEME_COLOR_LIMIT))) {
        if t.truthy(K::DARK_MODE) {
            t.or_with(Key::name(&format!("cScalePeer{i}")), |t| {
                lighten(&t.get(Key::name(&format!("cScale{i}"))), 10.0)
            })?;
        } else {
            t.or_with(Key::name(&format!("cScalePeer{i}")), |t| {
                darken(&t.get(Key::name(&format!("cScale{i}"))), 10.0)
            })?;
        }
    }
    // Setup the label color for the set
    t.or(K::SCALE_LABEL_COLOR, t.get(K::LABEL_TEXT_COLOR));
    for i in upto(number(&t.get(K::THEME_COLOR_LIMIT))) {
        t.or(Key::name(&format!("cScaleLabel{i}")), t.get(K::SCALE_LABEL_COLOR));
    }
    let multiplier = if t.truthy(K::DARK_MODE) { -4.0 } else { -1.0 };
    for i in 0..5 {
        t.or_with(Key::name(&format!("surface{i}")), |t| {
            adjust(
                &t.get(K::MAIN_BKG),
                &[('h', 180.0), ('s', -15.0), ('l', multiplier * (5.0 + ((i as f64) * 3.0)))],
            )
        })?;
        t.or_with(Key::name(&format!("surfacePeer{i}")), |t| {
            adjust(
                &t.get(K::MAIN_BKG),
                &[('h', 180.0), ('s', -15.0), ('l', multiplier * (8.0 + ((i as f64) * 3.0)))],
            )
        })?;
    }
    // class
    t.or(K::CLASS_TEXT, t.get(K::TEXT_COLOR));
    // user-journey
    t.or(K::FILL_TYPE0, t.get(K::PRIMARY_COLOR));
    t.or(K::FILL_TYPE1, t.get(K::SECONDARY_COLOR));
    t.or_with(K::FILL_TYPE2, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 64.0)]))?;
    t.or_with(K::FILL_TYPE3, |t| adjust(&t.get(K::SECONDARY_COLOR), &[('h', 64.0)]))?;
    t.or_with(K::FILL_TYPE4, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', -64.0)]))?;
    t.or_with(K::FILL_TYPE5, |t| adjust(&t.get(K::SECONDARY_COLOR), &[('h', -64.0)]))?;
    t.or_with(K::FILL_TYPE6, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 128.0)]))?;
    t.or_with(K::FILL_TYPE7, |t| adjust(&t.get(K::SECONDARY_COLOR), &[('h', 128.0)]))?;
    // pie
    t.or(K::PIE1, t.get(K::PRIMARY_COLOR));
    t.or(K::PIE2, t.get(K::SECONDARY_COLOR));
    t.or(K::PIE3, t.get(K::TERTIARY_COLOR));
    t.or_with(K::PIE4, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('l', -10.0)]))?;
    t.or_with(K::PIE5, |t| adjust(&t.get(K::SECONDARY_COLOR), &[('l', -10.0)]))?;
    t.or_with(K::PIE6, |t| adjust(&t.get(K::TERTIARY_COLOR), &[('l', -10.0)]))?;
    t.or_with(K::PIE7, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 60.0), ('l', -10.0)]))?;
    t.or_with(K::PIE8, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', -60.0), ('l', -10.0)]))?;
    t.or_with(K::PIE9, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 120.0), ('l', 0.0)]))?;
    t.or_with(K::PIE10, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 60.0), ('l', -20.0)]))?;
    t.or_with(K::PIE11, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', -60.0), ('l', -20.0)]))?;
    t.or_with(K::PIE12, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 120.0), ('l', -10.0)]))?;
    t.or(K::PIE_TITLE_TEXT_SIZE, s("25px"));
    t.or(K::PIE_TITLE_TEXT_COLOR, t.get(K::TASK_TEXT_DARK_COLOR));
    t.or(K::PIE_SECTION_TEXT_SIZE, s("17px"));
    t.or(K::PIE_SECTION_TEXT_COLOR, t.get(K::TEXT_COLOR));
    t.or(K::PIE_LEGEND_TEXT_SIZE, s("17px"));
    t.or(K::PIE_LEGEND_TEXT_COLOR, t.get(K::TASK_TEXT_DARK_COLOR));
    t.or(K::PIE_STROKE_COLOR, s("black"));
    t.or(K::PIE_STROKE_WIDTH, s("2px"));
    t.or(K::PIE_OUTER_STROKE_WIDTH, s("2px"));
    t.or(K::PIE_OUTER_STROKE_COLOR, s("black"));
    t.or(K::PIE_OPACITY, s("0.7"));
    // venn
    t.nullish(K::VENN_TITLE_TEXT_COLOR, t.get(K::TITLE_COLOR));
    t.nullish(K::VENN_SET_TEXT_COLOR, t.get(K::TEXT_COLOR));
    // quadrant-graph
    t.or(K::QUADRANT1_FILL, t.get(K::PRIMARY_COLOR));
    t.or_with(K::QUADRANT2_FILL, |t| {
        adjust(&t.get(K::PRIMARY_COLOR), &[('r', 5.0), ('g', 5.0), ('b', 5.0)])
    })?;
    t.or_with(K::QUADRANT3_FILL, |t| {
        adjust(&t.get(K::PRIMARY_COLOR), &[('r', 10.0), ('g', 10.0), ('b', 10.0)])
    })?;
    t.or_with(K::QUADRANT4_FILL, |t| {
        adjust(&t.get(K::PRIMARY_COLOR), &[('r', 15.0), ('g', 15.0), ('b', 15.0)])
    })?;
    t.or(K::QUADRANT1_TEXT_FILL, t.get(K::PRIMARY_TEXT_COLOR));
    t.or_with(K::QUADRANT2_TEXT_FILL, |t| {
        adjust(&t.get(K::PRIMARY_TEXT_COLOR), &[('r', -5.0), ('g', -5.0), ('b', -5.0)])
    })?;
    t.or_with(K::QUADRANT3_TEXT_FILL, |t| {
        adjust(&t.get(K::PRIMARY_TEXT_COLOR), &[('r', -10.0), ('g', -10.0), ('b', -10.0)])
    })?;
    t.or_with(K::QUADRANT4_TEXT_FILL, |t| {
        adjust(&t.get(K::PRIMARY_TEXT_COLOR), &[('r', -15.0), ('g', -15.0), ('b', -15.0)])
    })?;
    // Mermaid 13 (D231): honoured, `textColor` when unset (12.4.1's rule
    // gave `hsl(…, NaN%)`).
    t.or(K::QUADRANT_POINT_FILL, t.get(K::TEXT_COLOR));
    t.or(K::QUADRANT_POINT_TEXT_FILL, t.get(K::PRIMARY_TEXT_COLOR));
    t.or(K::QUADRANT_XAXIS_TEXT_FILL, t.get(K::PRIMARY_TEXT_COLOR));
    t.or(K::QUADRANT_YAXIS_TEXT_FILL, t.get(K::PRIMARY_TEXT_COLOR));
    t.or(K::QUADRANT_INTERNAL_BORDER_STROKE_FILL, t.get(K::PRIMARY_BORDER_COLOR));
    t.or(K::QUADRANT_EXTERNAL_BORDER_STROKE_FILL, t.get(K::PRIMARY_BORDER_COLOR));
    t.or(K::QUADRANT_TITLE_FILL, t.get(K::PRIMARY_TEXT_COLOR));
    // xychart
    t.set(
        K::XY_CHART,
        object([
            (
                "backgroundColor",
                or(member(&t.get(K::XY_CHART), "backgroundColor"), t.get(K::BACKGROUND)),
            ),
            ("titleColor", or(member(&t.get(K::XY_CHART), "titleColor"), t.get(K::PRIMARY_TEXT_COLOR))),
            // Mermaid 12.4.1's theme has no such entry.
            (
                "dataLabelColor",
                or(member(&t.get(K::XY_CHART), "dataLabelColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            (
                "legendTextColor",
                or(member(&t.get(K::XY_CHART), "legendTextColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            (
                "xAxisTitleColor",
                or(member(&t.get(K::XY_CHART), "xAxisTitleColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            (
                "xAxisLabelColor",
                or(member(&t.get(K::XY_CHART), "xAxisLabelColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            (
                "xAxisTickColor",
                or(member(&t.get(K::XY_CHART), "xAxisTickColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            (
                "xAxisLineColor",
                or(member(&t.get(K::XY_CHART), "xAxisLineColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            (
                "yAxisTitleColor",
                or(member(&t.get(K::XY_CHART), "yAxisTitleColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            (
                "yAxisLabelColor",
                or(member(&t.get(K::XY_CHART), "yAxisLabelColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            (
                "yAxisTickColor",
                or(member(&t.get(K::XY_CHART), "yAxisTickColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            (
                "yAxisLineColor",
                or(member(&t.get(K::XY_CHART), "yAxisLineColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            (
                "plotColorPalette",
                or(
                    member(&t.get(K::XY_CHART), "plotColorPalette"),
                    s("#FFF4DD,#FFD8B1,#FFA07A,#ECEFF1,#D6DBDF,#C3E0A8,#FFB6A4,#FFD74D,#738FA7,#FFFFF0"),
                ),
            ),
        ]),
    );
    // requirement-diagram
    t.or(K::REQUIREMENT_BACKGROUND, t.get(K::PRIMARY_COLOR));
    t.or(K::REQUIREMENT_BORDER_COLOR, t.get(K::PRIMARY_BORDER_COLOR));
    t.or(K::REQUIREMENT_BORDER_SIZE, s("1"));
    t.or(K::REQUIREMENT_TEXT_COLOR, t.get(K::PRIMARY_TEXT_COLOR));
    t.or(K::RELATION_COLOR, t.get(K::LINE_COLOR));
    t.or_with(K::RELATION_LABEL_BACKGROUND, |t| {
        Ok(if t.truthy(K::DARK_MODE) {
            darken(&t.get(K::SECONDARY_COLOR), 30.0)?
        } else {
            t.get(K::SECONDARY_COLOR)
        })
    })?;
    t.or(K::RELATION_LABEL_COLOR, t.get(K::ACTOR_TEXT_COLOR));
    // git
    if redux {
        t.or(K::GIT0, t.get(K::PRIMARY_COLOR));
        t.or(K::GIT1, t.get(K::SECONDARY_COLOR));
        t.or(K::GIT2, t.get(K::TERTIARY_COLOR));
        t.or_with(K::GIT3, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', -30.0)]))?;
        t.or_with(K::GIT4, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', -60.0)]))?;
        t.or_with(K::GIT5, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', -90.0)]))?;
        t.or_with(K::GIT6, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 60.0)]))?;
        t.or_with(K::GIT7, |t| adjust(&t.get(K::PRIMARY_COLOR), &[('h', 120.0)]))?;
    } else {
        t.or(K::GIT0, s("#0b0000"));
        t.or(K::GIT1, s("#4d1037"));
        t.or(K::GIT2, s("#3f5258"));
        t.or(K::GIT3, s("#4f2f1b"));
        t.or(K::GIT4, s("#6e0a0a"));
        t.or(K::GIT5, s("#3b0048"));
        t.or(K::GIT6, s("#995a01"));
        t.or(K::GIT7, s("#154706"));
        t.set(K::GIT_DARK_MODE, b(true));
    }
    if t.truthy(if redux { K::DARK_MODE } else { K::GIT_DARK_MODE }) {
        t.set(K::GIT0, lighten(&t.get(K::GIT0), 25.0)?);
        t.set(K::GIT1, lighten(&t.get(K::GIT1), 25.0)?);
        t.set(K::GIT2, lighten(&t.get(K::GIT2), 25.0)?);
        t.set(K::GIT3, lighten(&t.get(K::GIT3), 25.0)?);
        t.set(K::GIT4, lighten(&t.get(K::GIT4), 25.0)?);
        t.set(K::GIT5, lighten(&t.get(K::GIT5), 25.0)?);
        t.set(K::GIT6, lighten(&t.get(K::GIT6), 25.0)?);
        t.set(K::GIT7, lighten(&t.get(K::GIT7), 25.0)?);
    } else {
        t.set(K::GIT0, darken(&t.get(K::GIT0), 25.0)?);
        t.set(K::GIT1, darken(&t.get(K::GIT1), 25.0)?);
        t.set(K::GIT2, darken(&t.get(K::GIT2), 25.0)?);
        t.set(K::GIT3, darken(&t.get(K::GIT3), 25.0)?);
        t.set(K::GIT4, darken(&t.get(K::GIT4), 25.0)?);
        t.set(K::GIT5, darken(&t.get(K::GIT5), 25.0)?);
        t.set(K::GIT6, darken(&t.get(K::GIT6), 25.0)?);
        t.set(K::GIT7, darken(&t.get(K::GIT7), 25.0)?);
    }
    t.or_with(K::GIT_INV0, |t| invert(&t.get(K::GIT0), 100.0))?;
    t.or_with(K::GIT_INV1, |t| invert(&t.get(K::GIT1), 100.0))?;
    t.or_with(K::GIT_INV2, |t| invert(&t.get(K::GIT2), 100.0))?;
    t.or_with(K::GIT_INV3, |t| invert(&t.get(K::GIT3), 100.0))?;
    t.or_with(K::GIT_INV4, |t| invert(&t.get(K::GIT4), 100.0))?;
    t.or_with(K::GIT_INV5, |t| invert(&t.get(K::GIT5), 100.0))?;
    t.or_with(K::GIT_INV6, |t| invert(&t.get(K::GIT6), 100.0))?;
    t.or_with(K::GIT_INV7, |t| invert(&t.get(K::GIT7), 100.0))?;
    t.or(
        K::BRANCH_LABEL_COLOR,
        if t.truthy(K::DARK_MODE) {
            s("black")
        } else {
            t.get(K::LABEL_TEXT_COLOR)
        },
    );
    t.or(K::GIT_BRANCH_LABEL0, t.get(K::BRANCH_LABEL_COLOR));
    t.or(K::GIT_BRANCH_LABEL1, t.get(K::BRANCH_LABEL_COLOR));
    t.or(K::GIT_BRANCH_LABEL2, t.get(K::BRANCH_LABEL_COLOR));
    t.or(K::GIT_BRANCH_LABEL3, t.get(K::BRANCH_LABEL_COLOR));
    t.or(K::GIT_BRANCH_LABEL4, t.get(K::BRANCH_LABEL_COLOR));
    t.or(K::GIT_BRANCH_LABEL5, t.get(K::BRANCH_LABEL_COLOR));
    t.or(K::GIT_BRANCH_LABEL6, t.get(K::BRANCH_LABEL_COLOR));
    t.or(K::GIT_BRANCH_LABEL7, t.get(K::BRANCH_LABEL_COLOR));
    t.or(K::TAG_LABEL_COLOR, t.get(K::PRIMARY_TEXT_COLOR));
    t.or(K::TAG_LABEL_BACKGROUND, t.get(K::PRIMARY_COLOR));
    t.set(K::TAG_LABEL_BORDER, or(t.get(K::TAG_BORDER), t.get(K::PRIMARY_BORDER_COLOR)));
    t.or(K::TAG_LABEL_FONT_SIZE, s("10px"));
    t.or(K::COMMIT_LABEL_COLOR, t.get(K::SECONDARY_TEXT_COLOR));
    t.or(K::COMMIT_LABEL_BACKGROUND, t.get(K::SECONDARY_COLOR));
    t.or(K::COMMIT_LABEL_FONT_SIZE, s("10px"));
    // --------------------------------------------------
    // EntityRelationship diagrams
    t.or(K::ATTRIBUTE_BACKGROUND_COLOR_ODD, s("#ffffff"));
    t.or(K::ATTRIBUTE_BACKGROUND_COLOR_EVEN, s("#f2f2f2"));
    // --------------------------------------------------
    Ok(())
}
