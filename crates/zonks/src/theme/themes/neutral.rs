//! The `neutral` theme (Mermaid's `theme-neutral.js`).
use crate::theme::vars::key as K;
use crate::theme::vars::*;

pub(super) fn constructor(t: &mut ThemeVars) -> Res<()> {
    t.set(K::PRIMARY_COLOR, s("#eee"));
    t.set(K::CONTRAST, s("#707070"));
    t.set(K::SECONDARY_COLOR, lighten(&t.get(K::CONTRAST), 55.0)?);
    t.set(K::BACKGROUND, s("#ffffff"));
    // this.secondaryColor = adjust(this.primaryColor, { h: 120 });
    t.set(K::TERTIARY_COLOR, adjust(&t.get(K::PRIMARY_COLOR), &[('h', -160.0)])?);
    t.set(K::PRIMARY_BORDER_COLOR, mk_border(&t.get(K::PRIMARY_COLOR), t.truthy(K::DARK_MODE))?);
    t.set(K::SECONDARY_BORDER_COLOR, mk_border(&t.get(K::SECONDARY_COLOR), t.truthy(K::DARK_MODE))?);
    t.set(K::TERTIARY_BORDER_COLOR, mk_border(&t.get(K::TERTIARY_COLOR), t.truthy(K::DARK_MODE))?);
    // this.noteBorderColor = mkBorder(this.noteBkgColor, this.darkMode);
    t.set(K::PRIMARY_TEXT_COLOR, invert(&t.get(K::PRIMARY_COLOR), 100.0)?);
    t.set(K::SECONDARY_TEXT_COLOR, invert(&t.get(K::SECONDARY_COLOR), 100.0)?);
    t.set(K::TERTIARY_TEXT_COLOR, invert(&t.get(K::TERTIARY_COLOR), 100.0)?);
    t.set(K::LINE_COLOR, invert(&t.get(K::BACKGROUND), 100.0)?);
    t.set(K::TEXT_COLOR, invert(&t.get(K::BACKGROUND), 100.0)?);
    // this.altBackground = lighten(this.contrast, 55);
    t.set(K::MAIN_BKG, s("#eee"));
    t.set(K::SECOND_BKG, s("calculated"));
    t.set(K::LINE_COLOR, s("#666"));
    t.set(K::BORDER1, s("#999"));
    t.set(K::BORDER2, s("calculated"));
    t.set(K::NOTE, s("#ffa"));
    t.set(K::TEXT, s("#333"));
    t.set(K::CRITICAL, s("#d42"));
    t.set(K::DONE, s("#bbb"));
    t.set(K::ARROWHEAD_COLOR, s("#333333"));
    t.set(K::FONT_FAMILY, s("\"trebuchet ms\", verdana, arial, sans-serif"));
    t.set(K::FONT_SIZE, s("16px"));
    t.set(K::THEME_COLOR_LIMIT, n(12.0));
    t.set(K::RADIUS, n(5.0));
    t.set(K::STROKE_WIDTH, n(1.0));
    // Flowchart variables
    t.set(K::NODE_BKG, s("calculated"));
    t.set(K::NODE_BORDER, s("calculated"));
    t.set(K::CLUSTER_BKG, s("calculated"));
    t.set(K::CLUSTER_BORDER, s("calculated"));
    t.set(K::DEFAULT_LINK_COLOR, s("calculated"));
    t.set(K::TITLE_COLOR, s("calculated"));
    t.set(K::EDGE_LABEL_BACKGROUND, s("white"));
    // Sequence Diagram variables
    t.set(K::ACTOR_BORDER, s("calculated"));
    t.set(K::ACTOR_BKG, s("calculated"));
    t.set(K::ACTOR_TEXT_COLOR, s("calculated"));
    t.set(K::ACTOR_LINE_COLOR, t.get(K::ACTOR_BORDER));
    t.set(K::SIGNAL_COLOR, s("calculated"));
    t.set(K::SIGNAL_TEXT_COLOR, s("calculated"));
    t.set(K::LABEL_BOX_BKG_COLOR, s("calculated"));
    t.set(K::LABEL_BOX_BORDER_COLOR, s("calculated"));
    t.set(K::LABEL_TEXT_COLOR, s("calculated"));
    t.set(K::LOOP_TEXT_COLOR, s("calculated"));
    t.set(K::NOTE_BORDER_COLOR, s("calculated"));
    t.set(K::NOTE_BKG_COLOR, s("calculated"));
    t.set(K::NOTE_TEXT_COLOR, s("calculated"));
    t.set(K::ACTIVATION_BORDER_COLOR, s("#666"));
    t.set(K::ACTIVATION_BKG_COLOR, s("#f4f4f4"));
    t.set(K::SEQUENCE_NUMBER_COLOR, s("white"));
    // Gantt chart variables
    t.set(K::SECTION_BKG_COLOR, s("calculated"));
    t.set(K::ALT_SECTION_BKG_COLOR, s("white"));
    t.set(K::SECTION_BKG_COLOR2, s("calculated"));
    t.set(K::EXCLUDE_BKG_COLOR, s("#eeeeee"));
    t.set(K::TASK_BORDER_COLOR, s("calculated"));
    t.set(K::TASK_BKG_COLOR, s("calculated"));
    t.set(K::TASK_TEXT_LIGHT_COLOR, s("white"));
    t.set(K::TASK_TEXT_COLOR, s("calculated"));
    t.set(K::TASK_TEXT_DARK_COLOR, s("calculated"));
    t.set(K::TASK_TEXT_OUTSIDE_COLOR, s("calculated"));
    t.set(K::TASK_TEXT_CLICKABLE_COLOR, s("#003163"));
    t.set(K::ACTIVE_TASK_BORDER_COLOR, s("calculated"));
    t.set(K::ACTIVE_TASK_BKG_COLOR, s("calculated"));
    t.set(K::GRID_COLOR, s("calculated"));
    t.set(K::DONE_TASK_BKG_COLOR, s("calculated"));
    t.set(K::DONE_TASK_BORDER_COLOR, s("calculated"));
    t.set(K::CRIT_BKG_COLOR, s("calculated"));
    t.set(K::CRIT_BORDER_COLOR, s("calculated"));
    t.set(K::TODAY_LINE_COLOR, s("calculated"));
    t.set(K::VERT_LINE_COLOR, s("calculated"));
    // C4 Context Diagram variables
    t.set(K::PERSON_BORDER, t.get(K::PRIMARY_BORDER_COLOR));
    t.set(K::PERSON_BKG, t.get(K::MAIN_BKG));
    // Architecture Diagram variables
    t.set(K::ARCH_EDGE_COLOR, s("calculated"));
    t.set(K::ARCH_EDGE_ARROW_COLOR, s("calculated"));
    t.set(K::ARCH_EDGE_WIDTH, s("3"));
    t.set(K::ARCH_GROUP_BORDER_COLOR, t.get(K::PRIMARY_BORDER_COLOR));
    t.set(K::ARCH_GROUP_BORDER_WIDTH, s("2px"));
    t.set(K::NOTE_FONT_WEIGHT, s("normal"));
    t.set(K::FONT_WEIGHT, s("normal"));
    // ER diagram
    t.set(
        K::ROW_ODD,
        or(or_with(t.get(K::ROW_ODD), || lighten(&t.get(K::MAIN_BKG), 75.0))?, s("#ffffff")),
    );
    t.or(K::ROW_EVEN, s("#f4f4f4"));
    // state colors
    t.set(K::LABEL_COLOR, s("black"));
    t.set(K::ERROR_BKG_COLOR, s("#552222"));
    t.set(K::ERROR_TEXT_COLOR, s("#552222"));
    t.set(K::USE_GRADIENT, b(true));
    t.set(K::GRADIENT_START, t.get(K::PRIMARY_BORDER_COLOR));
    t.set(K::GRADIENT_STOP, t.get(K::SECONDARY_BORDER_COLOR));
    t.set(K::DROP_SHADOW, s("drop-shadow( 1px 2px 2px rgba(185,185,185,1))"));
    Ok(())
}

pub(super) fn update_colors(t: &mut ThemeVars) -> Res<()> {
    t.set(K::SECOND_BKG, lighten(&t.get(K::CONTRAST), 55.0)?);
    t.set(K::BORDER2, t.get(K::CONTRAST));
    // Sequence Diagram variables
    t.set(K::ACTOR_BORDER, lighten(&t.get(K::BORDER1), 23.0)?);
    t.set(K::ACTOR_BKG, t.get(K::MAIN_BKG));
    t.set(K::ACTOR_TEXT_COLOR, t.get(K::TEXT));
    t.set(K::ACTOR_LINE_COLOR, t.get(K::ACTOR_BORDER));
    t.or(K::RECT_BKG_COLOR, t.get(K::TERTIARY_COLOR));
    t.set(K::SIGNAL_COLOR, t.get(K::TEXT));
    t.set(K::SIGNAL_TEXT_COLOR, t.get(K::TEXT));
    t.set(K::LABEL_BOX_BKG_COLOR, t.get(K::ACTOR_BKG));
    t.set(K::LABEL_BOX_BORDER_COLOR, t.get(K::ACTOR_BORDER));
    t.set(K::LABEL_TEXT_COLOR, t.get(K::TEXT));
    t.set(K::LOOP_TEXT_COLOR, t.get(K::TEXT));
    t.set(K::NOTE_BORDER_COLOR, s("#999"));
    t.set(K::NOTE_BKG_COLOR, s("#666"));
    t.set(K::NOTE_TEXT_COLOR, s("#fff"));
    // Color Scale
    // Each color-set will have a background, a foreground and a border color
    t.or(K::C_SCALE0, s("#555"));
    t.or(K::C_SCALE1, s("#F4F4F4"));
    t.or(K::C_SCALE2, s("#555"));
    t.or(K::C_SCALE3, s("#BBB"));
    t.or(K::C_SCALE4, s("#777"));
    t.or(K::C_SCALE5, s("#999"));
    t.or(K::C_SCALE6, s("#DDD"));
    t.or(K::C_SCALE7, s("#FFF"));
    t.or(K::C_SCALE8, s("#DDD"));
    t.or(K::C_SCALE9, s("#BBB"));
    t.or(K::C_SCALE10, s("#999"));
    t.or(K::C_SCALE11, s("#777"));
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
    t.or(
        K::SCALE_LABEL_COLOR,
        if t.truthy(K::DARK_MODE) {
            s("black")
        } else {
            t.get(K::LABEL_TEXT_COLOR)
        },
    );
    t.or(K::C_SCALE_LABEL0, t.get(K::C_SCALE1));
    t.or(K::C_SCALE_LABEL2, t.get(K::C_SCALE1));
    for i in upto(number(&t.get(K::THEME_COLOR_LIMIT))) {
        t.or(Key::name(&format!("cScaleLabel{i}")), t.get(K::SCALE_LABEL_COLOR));
    }
    for i in 0..5 {
        t.or_with(Key::name(&format!("surface{i}")), |t| {
            adjust(&t.get(K::MAIN_BKG), &[('l', -(5.0 + ((i as f64) * 5.0)))])
        })?;
        t.or_with(Key::name(&format!("surfacePeer{i}")), |t| {
            adjust(&t.get(K::MAIN_BKG), &[('l', -(8.0 + ((i as f64) * 5.0)))])
        })?;
    }
    // Flowchart variables
    t.set(K::NODE_BKG, t.get(K::MAIN_BKG));
    t.set(K::NODE_BORDER, t.get(K::BORDER1));
    t.set(K::CLUSTER_BKG, t.get(K::SECOND_BKG));
    t.set(K::CLUSTER_BORDER, t.get(K::BORDER2));
    t.set(K::DEFAULT_LINK_COLOR, t.get(K::LINE_COLOR));
    t.set(K::TITLE_COLOR, t.get(K::TEXT));
    // Agentflow variables
    t.or(K::FLOW_CONTAINER_STROKE, t.get(K::SECONDARY_BORDER_COLOR));
    // Gantt chart variables
    t.set(K::SECTION_BKG_COLOR, lighten(&t.get(K::CONTRAST), 30.0)?);
    t.set(K::SECTION_BKG_COLOR2, lighten(&t.get(K::CONTRAST), 30.0)?);
    t.set(K::TASK_BORDER_COLOR, darken(&t.get(K::CONTRAST), 10.0)?);
    t.set(K::TASK_BKG_COLOR, t.get(K::CONTRAST));
    t.set(K::TASK_TEXT_COLOR, t.get(K::TASK_TEXT_LIGHT_COLOR));
    t.set(K::TASK_TEXT_DARK_COLOR, t.get(K::TEXT));
    t.set(K::TASK_TEXT_OUTSIDE_COLOR, t.get(K::TASK_TEXT_DARK_COLOR));
    t.set(K::ACTIVE_TASK_BORDER_COLOR, t.get(K::TASK_BORDER_COLOR));
    t.set(K::ACTIVE_TASK_BKG_COLOR, t.get(K::MAIN_BKG));
    t.set(K::GRID_COLOR, lighten(&t.get(K::BORDER1), 30.0)?);
    t.set(K::DONE_TASK_BKG_COLOR, t.get(K::DONE));
    t.set(K::DONE_TASK_BORDER_COLOR, t.get(K::LINE_COLOR));
    t.set(K::CRIT_BKG_COLOR, t.get(K::CRITICAL));
    t.set(K::CRIT_BORDER_COLOR, darken(&t.get(K::CRIT_BKG_COLOR), 10.0)?);
    t.set(K::TODAY_LINE_COLOR, t.get(K::CRIT_BKG_COLOR));
    t.set(K::VERT_LINE_COLOR, t.get(K::CRIT_BKG_COLOR));
    // Architecture Diagram variables
    t.set(K::ARCH_EDGE_COLOR, t.get(K::LINE_COLOR));
    t.set(K::ARCH_EDGE_ARROW_COLOR, t.get(K::LINE_COLOR));
    // state colors
    t.or(K::TRANSITION_COLOR, s("#000"));
    t.or(K::TRANSITION_LABEL_COLOR, t.get(K::TEXT_COLOR));
    t.set(
        K::STATE_LABEL_COLOR,
        or(or(t.get(K::STATE_LABEL_COLOR), t.get(K::STATE_BKG)), t.get(K::PRIMARY_TEXT_COLOR)),
    );
    t.or(K::STATE_BKG, t.get(K::MAIN_BKG));
    t.or(K::LABEL_BACKGROUND_COLOR, t.get(K::STATE_BKG));
    t.set(
        K::COMPOSITE_BACKGROUND,
        or(or(t.get(K::COMPOSITE_BACKGROUND), t.get(K::BACKGROUND)), t.get(K::TERTIARY_COLOR)),
    );
    t.or(K::ALT_BACKGROUND, s("#f4f4f4"));
    t.or(K::COMPOSITE_TITLE_BACKGROUND, t.get(K::MAIN_BKG));
    t.or(K::STATE_BORDER, s("#000"));
    t.set(K::INNER_END_BACKGROUND, t.get(K::PRIMARY_BORDER_COLOR));
    t.set(K::SPECIAL_STATE_COLOR, s("#222"));
    t.or(K::ERROR_BKG_COLOR, t.get(K::TERTIARY_COLOR));
    t.or(K::ERROR_TEXT_COLOR, t.get(K::TERTIARY_TEXT_COLOR));
    // class
    t.set(K::CLASS_TEXT, t.get(K::PRIMARY_TEXT_COLOR));
    // journey
    t.set(K::FILL_TYPE0, t.get(K::PRIMARY_COLOR));
    t.set(K::FILL_TYPE1, t.get(K::SECONDARY_COLOR));
    t.set(K::FILL_TYPE2, adjust(&t.get(K::PRIMARY_COLOR), &[('h', 64.0)])?);
    t.set(K::FILL_TYPE3, adjust(&t.get(K::SECONDARY_COLOR), &[('h', 64.0)])?);
    t.set(K::FILL_TYPE4, adjust(&t.get(K::PRIMARY_COLOR), &[('h', -64.0)])?);
    t.set(K::FILL_TYPE5, adjust(&t.get(K::SECONDARY_COLOR), &[('h', -64.0)])?);
    t.set(K::FILL_TYPE6, adjust(&t.get(K::PRIMARY_COLOR), &[('h', 128.0)])?);
    t.set(K::FILL_TYPE7, adjust(&t.get(K::SECONDARY_COLOR), &[('h', 128.0)])?);
    // /* pie */
    // Pie diagram
    for i in upto(number(&t.get(K::THEME_COLOR_LIMIT))) {
        t.set(Key::name(&format!("pie{i}")), t.get(Key::name(&format!("cScale{i}"))));
    }
    t.set(K::PIE12, t.get(K::PIE0));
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
    for i in 0..8 {
        t.nullish(Key::name(&format!("venn{}", i + 1)), t.get(Key::name(&format!("cScale{i}"))));
    }
    t.nullish(K::VENN_TITLE_TEXT_COLOR, t.get(K::TITLE_COLOR));
    t.nullish(K::VENN_SET_TEXT_COLOR, t.get(K::TEXT_COLOR));
    // cynefin
    t.set(
        K::CYNEFIN,
        object([
            ("domainFontSize", or(member(&t.get(K::CYNEFIN), "domainFontSize"), n(16.0))),
            ("itemFontSize", or(member(&t.get(K::CYNEFIN), "itemFontSize"), n(12.0))),
            ("boundaryColor", or(member(&t.get(K::CYNEFIN), "boundaryColor"), t.get(K::LINE_COLOR))),
            ("boundaryWidth", or(member(&t.get(K::CYNEFIN), "boundaryWidth"), n(2.0))),
            ("cliffColor", or(member(&t.get(K::CYNEFIN), "cliffColor"), s("#8B0000"))),
            ("cliffWidth", or(member(&t.get(K::CYNEFIN), "cliffWidth"), n(4.0))),
            ("arrowColor", or(member(&t.get(K::CYNEFIN), "arrowColor"), t.get(K::LINE_COLOR))),
            ("arrowWidth", or(member(&t.get(K::CYNEFIN), "arrowWidth"), n(2.0))),
            ("complexBg", or(member(&t.get(K::CYNEFIN), "complexBg"), s("#E8F5E9"))),
            ("complicatedBg", or(member(&t.get(K::CYNEFIN), "complicatedBg"), s("#E3F2FD"))),
            ("chaoticBg", or(member(&t.get(K::CYNEFIN), "chaoticBg"), s("#FBE9E7"))),
            ("clearBg", or(member(&t.get(K::CYNEFIN), "clearBg"), s("#FFF8E1"))),
            ("confusionBg", or(member(&t.get(K::CYNEFIN), "confusionBg"), s("#F3E5F5"))),
            ("textColor", or(member(&t.get(K::CYNEFIN), "textColor"), t.get(K::TEXT_COLOR))),
            ("labelColor", or(member(&t.get(K::CYNEFIN), "labelColor"), t.get(K::PRIMARY_TEXT_COLOR))),
        ]),
    );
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
    t.set(
        K::QUADRANT_POINT_FILL,
        if t.truthy(K::QUADRANT_POINT_FILL) || is_dark(&t.get(K::QUADRANT1_FILL))? {
            lighten(&t.get(K::QUADRANT1_FILL), f64::NAN)?
        } else {
            darken(&t.get(K::QUADRANT1_FILL), f64::NAN)?
        },
    );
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
                    s("#EEE,#6BB8E4,#8ACB88,#C7ACD6,#E8DCC2,#FFB2A8,#FFF380,#7E8D91,#FFD8B1,#FAF3E0"),
                ),
            ),
        ]),
    );
    // radar
    t.set(
        K::RADAR,
        object([
            ("axisColor", or(member(&t.get(K::RADAR), "axisColor"), t.get(K::LINE_COLOR))),
            ("axisStrokeWidth", or(member(&t.get(K::RADAR), "axisStrokeWidth"), n(2.0))),
            ("axisLabelFontSize", or(member(&t.get(K::RADAR), "axisLabelFontSize"), n(12.0))),
            ("curveOpacity", or(member(&t.get(K::RADAR), "curveOpacity"), n(0.5))),
            ("curveStrokeWidth", or(member(&t.get(K::RADAR), "curveStrokeWidth"), n(2.0))),
            ("graticuleColor", or(member(&t.get(K::RADAR), "graticuleColor"), s("#DEDEDE"))),
            ("graticuleStrokeWidth", or(member(&t.get(K::RADAR), "graticuleStrokeWidth"), n(1.0))),
            ("graticuleOpacity", or(member(&t.get(K::RADAR), "graticuleOpacity"), n(0.3))),
            ("legendBoxSize", or(member(&t.get(K::RADAR), "legendBoxSize"), n(12.0))),
            ("legendFontSize", or(member(&t.get(K::RADAR), "legendFontSize"), n(12.0))),
        ]),
    );
    // wardley
    t.or(K::WARDLEY_EVOLUTION_COLOR, s("#dc3545"));
    t.set(
        K::WARDLEY,
        object([
            ("backgroundColor", or(member(&t.get(K::WARDLEY), "backgroundColor"), t.get(K::BACKGROUND))),
            ("axisColor", or(member(&t.get(K::WARDLEY), "axisColor"), t.get(K::LINE_COLOR))),
            (
                "axisTextColor",
                or(member(&t.get(K::WARDLEY), "axisTextColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            ("gridColor", or(member(&t.get(K::WARDLEY), "gridColor"), t.get(K::GRID_COLOR))),
            ("componentFill", or(member(&t.get(K::WARDLEY), "componentFill"), t.get(K::BACKGROUND))),
            ("componentStroke", or(member(&t.get(K::WARDLEY), "componentStroke"), t.get(K::LINE_COLOR))),
            (
                "componentLabelColor",
                or(member(&t.get(K::WARDLEY), "componentLabelColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            ("linkStroke", or(member(&t.get(K::WARDLEY), "linkStroke"), t.get(K::LINE_COLOR))),
            (
                "evolutionStroke",
                or(member(&t.get(K::WARDLEY), "evolutionStroke"), t.get(K::WARDLEY_EVOLUTION_COLOR)),
            ),
            (
                "annotationStroke",
                or(member(&t.get(K::WARDLEY), "annotationStroke"), t.get(K::LINE_COLOR)),
            ),
            (
                "annotationTextColor",
                or(member(&t.get(K::WARDLEY), "annotationTextColor"), t.get(K::PRIMARY_TEXT_COLOR)),
            ),
            ("annotationFill", or(member(&t.get(K::WARDLEY), "annotationFill"), t.get(K::BACKGROUND))),
        ]),
    );
    // requirement-diagram
    t.or(K::REQUIREMENT_BACKGROUND, t.get(K::PRIMARY_COLOR));
    t.or(K::REQUIREMENT_BORDER_COLOR, t.get(K::PRIMARY_BORDER_COLOR));
    t.or(K::REQUIREMENT_BORDER_SIZE, s("1"));
    t.or(K::REQUIREMENT_TEXT_COLOR, t.get(K::PRIMARY_TEXT_COLOR));
    t.or(K::RELATION_COLOR, t.get(K::LINE_COLOR));
    t.or(K::RELATION_LABEL_BACKGROUND, t.get(K::EDGE_LABEL_BACKGROUND));
    t.or(K::RELATION_LABEL_COLOR, t.get(K::ACTOR_TEXT_COLOR));
    // git
    t.set(K::GIT0, or(darken(&t.get(K::PIE1), 25.0)?, t.get(K::PRIMARY_COLOR)));
    t.set(K::GIT1, or(t.get(K::PIE2), t.get(K::SECONDARY_COLOR)));
    t.set(K::GIT2, or(t.get(K::PIE3), t.get(K::TERTIARY_COLOR)));
    t.set(K::GIT3, or_with(t.get(K::PIE4), || adjust(&t.get(K::PRIMARY_COLOR), &[('h', -30.0)]))?);
    t.set(K::GIT4, or_with(t.get(K::PIE5), || adjust(&t.get(K::PRIMARY_COLOR), &[('h', -60.0)]))?);
    t.set(K::GIT5, or_with(t.get(K::PIE6), || adjust(&t.get(K::PRIMARY_COLOR), &[('h', -90.0)]))?);
    t.set(K::GIT6, or_with(t.get(K::PIE7), || adjust(&t.get(K::PRIMARY_COLOR), &[('h', 60.0)]))?);
    t.set(K::GIT7, or_with(t.get(K::PIE8), || adjust(&t.get(K::PRIMARY_COLOR), &[('h', 120.0)]))?);
    t.or_with(K::GIT_INV0, |t| invert(&t.get(K::GIT0), 100.0))?;
    t.or_with(K::GIT_INV1, |t| invert(&t.get(K::GIT1), 100.0))?;
    t.or_with(K::GIT_INV2, |t| invert(&t.get(K::GIT2), 100.0))?;
    t.or_with(K::GIT_INV3, |t| invert(&t.get(K::GIT3), 100.0))?;
    t.or_with(K::GIT_INV4, |t| invert(&t.get(K::GIT4), 100.0))?;
    t.or_with(K::GIT_INV5, |t| invert(&t.get(K::GIT5), 100.0))?;
    t.or_with(K::GIT_INV6, |t| invert(&t.get(K::GIT6), 100.0))?;
    t.or_with(K::GIT_INV7, |t| invert(&t.get(K::GIT7), 100.0))?;
    t.or(K::BRANCH_LABEL_COLOR, t.get(K::LABEL_TEXT_COLOR));
    t.set(K::GIT_BRANCH_LABEL0, t.get(K::BRANCH_LABEL_COLOR));
    t.set(K::GIT_BRANCH_LABEL1, s("white"));
    t.set(K::GIT_BRANCH_LABEL2, t.get(K::BRANCH_LABEL_COLOR));
    t.set(K::GIT_BRANCH_LABEL3, s("white"));
    t.set(K::GIT_BRANCH_LABEL4, t.get(K::BRANCH_LABEL_COLOR));
    t.set(K::GIT_BRANCH_LABEL5, t.get(K::BRANCH_LABEL_COLOR));
    t.set(K::GIT_BRANCH_LABEL6, t.get(K::BRANCH_LABEL_COLOR));
    t.set(K::GIT_BRANCH_LABEL7, t.get(K::BRANCH_LABEL_COLOR));
    t.or(K::TAG_LABEL_COLOR, t.get(K::PRIMARY_TEXT_COLOR));
    t.or(K::TAG_LABEL_BACKGROUND, t.get(K::PRIMARY_COLOR));
    t.set(K::TAG_LABEL_BORDER, or(t.get(K::TAG_BORDER), t.get(K::PRIMARY_BORDER_COLOR)));
    t.or(K::TAG_LABEL_FONT_SIZE, s("10px"));
    t.or(K::COMMIT_LABEL_COLOR, t.get(K::SECONDARY_TEXT_COLOR));
    t.or(K::COMMIT_LABEL_BACKGROUND, t.get(K::SECONDARY_COLOR));
    t.or(K::COMMIT_LABEL_FONT_SIZE, s("10px"));
    // --------------------------------------------------
    // Event Modeling diagrams
    t.or(K::EM_UI_FILL, s("white"));
    t.or(K::EM_UI_STROKE, s("#dbdada"));
    t.or(K::EM_PROCESSOR_FILL, s("#edb3f6"));
    t.or(K::EM_PROCESSOR_STROKE, s("#b88cbf"));
    t.or(K::EM_READ_MODEL_FILL, s("#d3f1a2"));
    t.or(K::EM_READ_MODEL_STROKE, s("#a3b732"));
    t.or(K::EM_COMMAND_FILL, s("#bcd6fe"));
    t.or(K::EM_COMMAND_STROKE, s("#679ac3"));
    t.or(K::EM_EVENT_FILL, s("#ffb778"));
    t.or(K::EM_EVENT_STROKE, s("#c19a0f"));
    t.or(K::EM_SWIMLANE_BACKGROUND_ODD, s("rgb(250,250,250)"));
    t.or(K::EM_SWIMLANE_BACKGROUND_STROKE, s("rgb(240,240,240)"));
    t.or(K::EM_ARROWHEAD, t.get(K::LINE_COLOR));
    t.or(K::EM_RELATION_STROKE, t.get(K::LINE_COLOR));
    // --------------------------------------------------
    // EntityRelationship diagrams
    t.or(K::ATTRIBUTE_BACKGROUND_COLOR_ODD, s("#ffffff"));
    t.or(K::ATTRIBUTE_BACKGROUND_COLOR_EVEN, s("#f2f2f2"));
    // --------------------------------------------------
    Ok(())
}
