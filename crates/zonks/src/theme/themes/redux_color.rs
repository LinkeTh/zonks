//! The `redux-color` theme (Mermaid's `theme-redux-color.js`).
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
    // Class Diagram variables
    t.set(K::CLUSTER_BKG, s("#F9F9FB"));
    t.set(K::CLUSTER_BORDER, s("#BDBCCC"));
    // Architecture Diagram variables
    t.set(K::ARCH_EDGE_COLOR, s("calculated"));
    t.set(K::ARCH_EDGE_ARROW_COLOR, s("calculated"));
    t.set(K::ARCH_EDGE_WIDTH, s("3"));
    t.set(K::ARCH_GROUP_BORDER_COLOR, t.get(K::PRIMARY_BORDER_COLOR));
    t.set(K::ARCH_GROUP_BORDER_WIDTH, s("2px"));
    // Sequence Diagram variables
    t.set(K::ACTOR_BORDER, s("#28253D"));
    t.set(K::NOTE_BORDER_COLOR, s("#FACC15"));
    t.set(K::NOTE_FONT_WEIGHT, n(600.0));
    t.set(
        K::BORDER_COLOR_ARRAY,
        array(vec![
            s("#E879F9"),
            s("#2DD4BF"),
            s("#FB923C"),
            s("#22D3EE"),
            s("#4ADE80"),
            s("#A78BFA"),
            s("#F87171"),
            s("#FACC15"),
            s("#818CF8"),
            s("#A3E635 "),
            s("#38BDF8"),
            s("#FB7185"),
        ]),
    );
    t.set(
        K::BKG_COLOR_ARRAY,
        array(vec![
            s("#FDF4FF"),
            s("#F0FDFA"),
            s("#FFF7ED"),
            s("#ECFEFF"),
            s("#F0FDF4"),
            s("#F5F3FF"),
            s("#FEF2F2"),
            s("#FEFCE8"),
            s("#EEF2FF"),
            s("#F7FEE7"),
            s("#F0F9FF"),
            s("#FFF1F2"),
        ]),
    );
    // Usecase Diagram variables.
    //
    // One colour per kind of element -- see `usecase.colorScheme`. Chosen from this theme's
    // own palette so the diagram stays on-brand, and kept to three well-separated hues that
    // can be checked for contrast once rather than per instance. The boundary frame is a
    // large area, so it takes the lightest treatment and leans on its border.
    t.set(K::USECASE_ACTOR_BORDER, s("#A78BFA"));
    // Violet-400
    t.set(K::USECASE_ACTOR_BKG, s("#F5F3FF"));
    // Violet-50
    t.set(K::USECASE_BORDER, s("#2DD4BF"));
    // Teal-400
    t.set(K::USECASE_BKG, s("#F0FDFA"));
    // Teal-50
    t.set(K::USECASE_BOUNDARY_BORDER, s("#BDBCCC"));
    t.set(K::USECASE_BOUNDARY_BKG, s("#FAFAFC"));
    t.set(K::USECASE_INCLUDE_LINE, s("#38BDF8"));
    // Sky-400
    t.set(K::USECASE_EXTEND_LINE, s("#FB923C"));
    // Orange-400
    t.set(K::FILTER_COLOR, s("#000000"));
    Ok(())
}

pub(super) fn update_colors(t: &mut ThemeVars) -> Res<()> {
    // The || is to make sure that if the variable has been defined by a user override that value is to be used
    // Main
    t.or(K::PRIMARY_TEXT_COLOR, if t.truthy(K::DARK_MODE) { s("#eee") } else { s("#28253D") });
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
    t.or(K::NOTE_TEXT_COLOR, s("#28253D"));
    t.or_with(K::SECONDARY_TEXT_COLOR, |t| invert(&t.get(K::SECONDARY_COLOR), 100.0))?;
    t.or_with(K::TERTIARY_TEXT_COLOR, |t| invert(&t.get(K::TERTIARY_COLOR), 100.0))?;
    t.or_with(K::LINE_COLOR, |t| invert(&t.get(K::BACKGROUND), 100.0))?;
    t.or_with(K::ARROWHEAD_COLOR, |t| invert(&t.get(K::BACKGROUND), 100.0))?;
    t.or(K::TEXT_COLOR, t.get(K::PRIMARY_TEXT_COLOR));
    t.or(K::BORDER2, t.get(K::TERTIARY_BORDER_COLOR));
    // Flowchart variables
    t.or(K::NODE_BKG, t.get(K::PRIMARY_COLOR));
    t.or(K::MAIN_BKG, t.get(K::PRIMARY_COLOR));
    t.or(K::NODE_BORDER, t.get(K::PRIMARY_BORDER_COLOR));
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
    // Not tertiaryColor here. This theme pins tertiaryColor to its background, so deriving the
    // `rect` section band from it draws white on white -- present in the DOM, invisible on screen.
    // Keying it to the background instead keeps the band a shade of whatever the background is,
    // including when the background is overridden through themeVariables. Direction-aware because
    // darken() is a no-op at pure black: an override to #000000 needs the shade to go the other
    // way or the band vanishes exactly as it did on white.
    t.or_with(K::RECT_BKG_COLOR, |t| {
        Ok(if is_dark(&t.get(K::BACKGROUND))? {
            lighten(&t.get(K::BACKGROUND), 4.0)?
        } else {
            darken(&t.get(K::BACKGROUND), 4.0)?
        })
    })?;
    // Gantt chart variables
    let primary_color = s("#ECECFE");
    let secondary_color = s("#E9E9F1");
    let tertiary_color = adjust(&primary_color, &[('h', 180.0), ('l', 5.0)])?;
    t.or(K::EXCLUDE_BKG_COLOR, s("#eeeeee"));
    t.or(K::TASK_BORDER_COLOR, t.get(K::PRIMARY_BORDER_COLOR));
    t.or(K::TASK_BKG_COLOR, primary_color.clone());
    t.or(K::ACTIVE_TASK_BORDER_COLOR, primary_color.clone());
    t.or_with(K::ACTIVE_TASK_BKG_COLOR, |_| lighten(&primary_color, 23.0))?;
    t.or(K::GRID_COLOR, s("lightgrey"));
    t.or(K::DONE_TASK_BKG_COLOR, s("lightgrey"));
    t.or(K::DONE_TASK_BORDER_COLOR, s("grey"));
    t.or(K::CRIT_BORDER_COLOR, s("#ff8888"));
    t.or(K::CRIT_BKG_COLOR, s("red"));
    t.or(K::TODAY_LINE_COLOR, s("red"));
    t.or(K::TASK_TEXT_COLOR, t.get(K::TEXT_COLOR));
    t.or(K::VERT_LINE_COLOR, t.get(K::PRIMARY_BORDER_COLOR));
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
    t.or(K::STATE_EDGE_LABEL_BACKGROUND, s("#FFFFFF"));
    t.or(K::STATE_BKG, t.get(K::MAIN_BKG));
    t.or(K::LABEL_BACKGROUND_COLOR, t.get(K::STATE_BKG));
    t.set(
        K::COMPOSITE_BACKGROUND,
        or(or(t.get(K::COMPOSITE_BACKGROUND), t.get(K::BACKGROUND)), t.get(K::TERTIARY_COLOR)),
    );
    t.or(K::ALT_BACKGROUND, s("#F9F9FB"));
    t.or(K::COMPOSITE_TITLE_BACKGROUND, s("#F9F9FB"));
    t.or(K::COMPOSITE_BORDER, t.get(K::NODE_BORDER));
    t.set(K::INNER_END_BACKGROUND, t.get(K::NODE_BORDER));
    t.or(K::ERROR_BKG_COLOR, t.get(K::TERTIARY_COLOR));
    t.or(K::ERROR_TEXT_COLOR, t.get(K::TERTIARY_TEXT_COLOR));
    t.or(K::TRANSITION_COLOR, t.get(K::LINE_COLOR));
    t.set(K::SPECIAL_STATE_COLOR, t.get(K::LINE_COLOR));
    // Color Scale
    // Each color-set will have a background, a foreground and a border color
    t.or(K::C_SCALE0, s("#f4a8ff"));
    // Fuchsia-300
    t.or(K::C_SCALE1, s("#46ecd5"));
    // Teal-300
    t.or(K::C_SCALE2, s("#ffb86a"));
    // Orange-300
    t.or(K::C_SCALE3, s("#dab2ff"));
    // Purple-300
    t.or(K::C_SCALE4, s("#7bf1a8"));
    // Green-300
    t.or(K::C_SCALE5, s("#c4b4ff"));
    // Violet-300
    t.or(K::C_SCALE6, s("#ffa2a2"));
    // Red-300
    t.or(K::C_SCALE7, s("#ffdf20"));
    // Yellow-300
    t.or(K::C_SCALE8, s("#a3b3ff"));
    // Indigo-300
    t.or(K::C_SCALE9, s("#bbf451"));
    // Lime-300
    t.or(K::C_SCALE10, s("#74d4ff"));
    // Sky-300
    t.or(K::C_SCALE11, s("#ffa1ad"));
    // Rose-300
    // if (this.darkMode) {
    // for (let i = 0; i < this.THEME_COLOR_LIMIT; i++) {
    // this['cScale' + i] = darken(this['cScale' + i], 75);
    // }
    // } else {
    // for (let i = 0; i < this.THEME_COLOR_LIMIT; i++) {
    // this['cScale' + i] = darken(this['cScale' + i], 25);
    // }
    // }
    // Gantt chart section banding.
    //
    // gantt/styles.js cycles four band classes: .section0 -> sectionBkgColor,
    // .section1 and .section3 -> altSectionBkgColor, .section2 -> sectionBkgColor2. All
    // are painted at 20% opacity, so the source colour has to be saturated to read at
    // all -- the `primaryColor` tints used before composited to nothing.
    //
    // Assigned here rather than in the gantt block above so the two visible bands come
    // off the categorical scale and follow it if the palette changes.
    //
    // altSectionBkgColor keeps the base theme's 'white' verbatim rather than being
    // restated as `this.background`. It is the same colour on this canvas, and every other
    // band reading as absent is already the correct behaviour here -- so leaving the string
    // untouched keeps this variable out of the drift net's exemption list for this pair.
    // The dark theme is where 'white' is wrong and has to change.
    t.or(K::SECTION_BKG_COLOR, t.get(K::C_SCALE0));
    t.or(K::SECTION_BKG_COLOR2, t.get(K::C_SCALE1));
    t.or(K::ALT_SECTION_BKG_COLOR, s("white"));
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
    // Journey task labels resolve to the theme's `textColor` (#28253D here), so these
    // fills have to stay light. user-journey/styles.js also carries a hardcoded
    // `.label text { fill: #333 }` rule, but it does not win in the rendered DOM. The
    // pale background array keeps the fills hue-distinct, where tints of `primaryColor`
    // would be eight shades of the same lavender.
    for i in 0..8 {
        t.or(Key::name(&format!("fillType{i}")), index(&t.get(K::BKG_COLOR_ARRAY), i as f64));
    }
    // pie
    // Slices reuse the theme's categorical scale so a pie reads like a mindmap or
    // treemap in the same theme. Tints of `primaryColor` would all be near-white (pie3
    // pure white), leaving adjacent slices indistinguishable.
    for i in upto(number(&t.get(K::THEME_COLOR_LIMIT))) {
        t.or(Key::name(&format!("pie{}", i + 1)), t.get(Key::name(&format!("cScale{i}"))));
    }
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
    // `borderColorArray` and not the lighter `cScale`: the fill is painted at 0.1
    // opacity, so the stroke and the label carry the circle.
    for i in 0..8 {
        let border = t.get(K::BORDER_COLOR_ARRAY);
        t.nullish(Key::name(&format!("venn{}", i + 1)), index(&border, i as f64 % length(&border)));
    }
    t.nullish(K::VENN_TITLE_TEXT_COLOR, t.get(K::TITLE_COLOR));
    t.nullish(K::VENN_SET_TEXT_COLOR, t.get(K::TEXT_COLOR));
    // quadrant-graph
    t.or(K::QUADRANT1_FILL, primary_color.clone());
    t.or_with(K::QUADRANT2_FILL, |_| adjust(&primary_color, &[('r', 5.0), ('g', 5.0), ('b', 5.0)]))?;
    t.or_with(K::QUADRANT3_FILL, |_| adjust(&primary_color, &[('r', 10.0), ('g', 10.0), ('b', 10.0)]))?;
    t.or_with(K::QUADRANT4_FILL, |_| adjust(&primary_color, &[('r', 15.0), ('g', 15.0), ('b', 15.0)]))?;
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
    t.or(K::REQUIREMENT_BACKGROUND, primary_color.clone());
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
    t.set(K::REQUIREMENT_EDGE_LABEL_BACKGROUND, s("#FFFFFF"));
    // git
    t.or(K::GIT0, primary_color.clone());
    t.or(K::GIT1, secondary_color);
    t.or(K::GIT2, tertiary_color);
    t.or_with(K::GIT3, |_| adjust(&primary_color, &[('h', -30.0)]))?;
    t.or_with(K::GIT4, |_| adjust(&primary_color, &[('h', -60.0)]))?;
    t.or_with(K::GIT5, |_| adjust(&primary_color, &[('h', -90.0)]))?;
    t.or_with(K::GIT6, |_| adjust(&primary_color, &[('h', 60.0)]))?;
    t.or_with(K::GIT7, |_| adjust(&primary_color, &[('h', 120.0)]))?;
    if t.truthy(K::DARK_MODE) {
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
    t.nullish(K::COMMIT_LINE_COLOR, s("#BDBCCC"));
    t.or(K::COMMIT_LABEL_FONT_SIZE, s("10px"));
    t.set(K::FONT_WEIGHT, n(600.0));
    // --------------------------------------------------
    // EntityRelationship diagrams
    t.set(K::ER_EDGE_LABEL_BACKGROUND, s("#FFFFFF"));
    t.or(K::ATTRIBUTE_BACKGROUND_COLOR_ODD, s("#ffffff"));
    t.or(K::ATTRIBUTE_BACKGROUND_COLOR_EVEN, s("#f2f2f2"));
    // --------------------------------------------------
    Ok(())
}
