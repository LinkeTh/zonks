//! zonks' own marker drawings per family, as the `insertMarkers` fragments
//! [`super::markers::marker_assets`] fills (`MERMAID_NATIVE_ID`,
//! `MERMAID_THEME_<name>`). Ids, classes and each marker's attachment
//! (`refX`/`refY`, `markerWidth`/`markerHeight`, `viewBox`, `markerUnits`)
//! follow Mermaid's markers, so stylesheets and the layout's envelopes
//! (`layout/markers.rs`) apply unchanged; the shapes are drawn here. The
//! families whose Mermaid markers sit in `<defs>` keep that wrapper: the
//! state stylesheet colours the barb through `defs [id$="-barbEnd"]`.

/// The point markers of family `$t`: a swept arrowhead (its back notched
/// toward the tip), and the neo look's larger `-margin` variants.
macro_rules! point_markers {
    ($t:literal) => {
        concat!(
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-pointEnd" class="marker "#,
            $t,
            r#"" viewBox="0 0 10 10" refX="5" refY="5" markerUnits="userSpaceOnUse" markerWidth="8" markerHeight="8" orient="auto">"#,
            r#"<path d="M 0 0.5 L 10 5 L 0 9.5 L 2.5 5 z" class="arrowMarkerPath" style="stroke-width: 1; stroke-dasharray: 1, 0;"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-pointStart" class="marker "#,
            $t,
            r#"" viewBox="0 0 10 10" refX="4.5" refY="5" markerUnits="userSpaceOnUse" markerWidth="8" markerHeight="8" orient="auto">"#,
            r#"<path d="M 10 0.5 L 0 5 L 10 9.5 L 7.5 5 z" class="arrowMarkerPath" style="stroke-width: 1; stroke-dasharray: 1, 0;"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-pointEnd-margin" class="marker "#,
            $t,
            r#"" viewBox="0 0 11.5 14" refX="11.5" refY="7" markerUnits="userSpaceOnUse" markerWidth="10.5" markerHeight="14" orient="auto">"#,
            r#"<path d="M 0 0.5 L 11.5 7 L 0 13.5 L 3 7 z" class="arrowMarkerPath" style="stroke-width: 0; stroke-dasharray: 1, 0;"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-pointStart-margin" class="marker "#,
            $t,
            r#"" viewBox="0 0 11.5 14" refX="1" refY="7" markerUnits="userSpaceOnUse" markerWidth="11.5" markerHeight="14" orient="auto">"#,
            r#"<polygon points="11.5,0.5 0,7 11.5,13.5 8.5,7" class="arrowMarkerPath" style="stroke-width: 0; stroke-dasharray: 1, 0;"></polygon></marker>"#,
        )
    };
}

/// The point, circle and cross markers of family `$t`. The circle sits
/// against the end it marks (a 4.5 radius); the cross is an upright X,
/// narrower along the edge than across it.
macro_rules! shared_markers {
    ($t:literal) => {
        concat!(
            point_markers!($t),
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-circleEnd" class="marker "#,
            $t,
            r#"" viewBox="0 0 10 10" refX="11" refY="5" markerUnits="userSpaceOnUse" markerWidth="11" markerHeight="11" orient="auto">"#,
            r#"<circle cx="5.5" cy="5" r="4.5" class="arrowMarkerPath" style="stroke-width: 1; stroke-dasharray: 1, 0;"></circle></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-circleStart" class="marker "#,
            $t,
            r#"" viewBox="0 0 10 10" refX="-1" refY="5" markerUnits="userSpaceOnUse" markerWidth="11" markerHeight="11" orient="auto">"#,
            r#"<circle cx="4.5" cy="5" r="4.5" class="arrowMarkerPath" style="stroke-width: 1; stroke-dasharray: 1, 0;"></circle></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-circleEnd-margin" class="marker "#,
            $t,
            r#"" viewBox="0 0 10 10" refY="5" refX="12.25" markerUnits="userSpaceOnUse" markerWidth="14" markerHeight="14" orient="auto">"#,
            r#"<circle cx="5.5" cy="5" r="4.5" class="arrowMarkerPath" style="stroke-width: 0; stroke-dasharray: 1, 0;"></circle></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-circleStart-margin" class="marker "#,
            $t,
            r#"" viewBox="0 0 10 10" refX="-2" refY="5" markerUnits="userSpaceOnUse" markerWidth="14" markerHeight="14" orient="auto">"#,
            r#"<circle cx="4.5" cy="5" r="4.5" class="arrowMarkerPath" style="stroke-width: 0; stroke-dasharray: 1, 0;"></circle></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-crossEnd" class="marker cross "#,
            $t,
            r#"" viewBox="0 0 11 11" refX="12" refY="5.2" markerUnits="userSpaceOnUse" markerWidth="11" markerHeight="11" orient="auto">"#,
            r#"<path d="M 2,1 L 9,10 M 9,1 L 2,10" class="arrowMarkerPath" style="stroke-width: 2; stroke-dasharray: 1, 0;"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-crossStart" class="marker cross "#,
            $t,
            r#"" viewBox="0 0 11 11" refX="-1" refY="5.2" markerUnits="userSpaceOnUse" markerWidth="11" markerHeight="11" orient="auto">"#,
            r#"<path d="M 2,1 L 9,10 M 9,1 L 2,10" class="arrowMarkerPath" style="stroke-width: 2; stroke-dasharray: 1, 0;"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-crossEnd-margin" class="marker cross "#,
            $t,
            r#"" viewBox="0 0 15 15" refX="17.7" refY="7.5" markerUnits="userSpaceOnUse" markerWidth="12" markerHeight="12" orient="auto">"#,
            r#"<path d="M 2.5,1.5 L 12.5,13.5 M 2.5,13.5 L 12.5,1.5" class="arrowMarkerPath" style="stroke-width: 2.5;"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-crossStart-margin" class="marker cross "#,
            $t,
            r#"" viewBox="0 0 15 15" refX="-3.5" refY="7.5" markerUnits="userSpaceOnUse" markerWidth="12" markerHeight="12" orient="auto">"#,
            r#"<path d="M 2.5,1.5 L 12.5,13.5 M 2.5,13.5 L 12.5,1.5" class="arrowMarkerPath" style="stroke-width: 2.5; stroke-dasharray: 1, 0;"></path></marker>"#,
        )
    };
}

/// Flowcharts and swimlanes (the painter renames `flowchart-v2` for the latter).
pub(crate) static FLOWCHART: &str = shared_markers!("flowchart-v2");

/// Mindmaps: the point markers only.
pub(crate) static MINDMAP: &str = point_markers!("mindmap");

/// Block diagrams.
pub(crate) static BLOCK: &str = shared_markers!("block");

/// Agentflow: the shared markers and the hierarchy arrow, two open
/// chevrons whose front tip meets the end.
pub(crate) static AGENTFLOW: &str = concat!(
    shared_markers!("agentflow"),
    r#"<marker id="MERMAID_NATIVE_ID_agentflow-hierarchyEnd" class="marker hierarchy agentflow" viewBox="0 0 12 10" refX="10" refY="5" markerUnits="userSpaceOnUse" markerWidth="12" markerHeight="10" orient="auto">"#,
    r#"<path d="M 1 1 L 6 5 L 1 9 M 5 1 L 10 5 L 5 9" class="arrowMarkerPath" style="stroke-width: 1; stroke-dasharray: 1, 0; fill: none;"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_agentflow-hierarchyStart" class="marker hierarchy agentflow" viewBox="0 0 12 10" refX="2" refY="5" markerUnits="userSpaceOnUse" markerWidth="12" markerHeight="10" orient="auto">"#,
    r#"<path d="M 11 1 L 6 5 L 11 9 M 7 1 L 2 5 L 7 9" class="arrowMarkerPath" style="stroke-width: 1; stroke-dasharray: 1, 0; fill: none;"></path></marker>"#,
);

/// The hollow generalization triangle of family `$t` (UML extension):
/// its tip toward the node, its base across the line's end.
macro_rules! extension_markers {
    ($t:literal) => {
        concat!(
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-extensionStart" class="marker extension "#,
            $t,
            r#"" refX="18" refY="7" markerWidth="20" markerHeight="28" orient="auto" markerUnits="userSpaceOnUse">"#,
            r#"<path d="M 1,7 L 18,12.5 L 18,1.5 Z"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-extensionEnd" class="marker extension "#,
            $t,
            r#"" refX="1" refY="7" markerWidth="20" markerHeight="28" orient="auto" markerUnits="userSpaceOnUse">"#,
            r#"<path d="M 1,1.5 L 1,12.5 L 18,7 Z"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-extensionStart-margin" class="marker extension "#,
            $t,
            r#"" refX="18" refY="7" markerWidth="20" markerHeight="28" orient="auto" markerUnits="userSpaceOnUse" viewBox="0 0 20 14">"#,
            r#"<polygon points="10,7 18,12.5 18,1.5" style="stroke-width: 2; stroke-dasharray: 0;"></polygon></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_"#,
            $t,
            r#"-extensionEnd-margin" class="marker extension "#,
            $t,
            r#"" refX="9" refY="7" markerWidth="20" markerHeight="28" orient="auto" markerUnits="userSpaceOnUse" viewBox="0 0 20 14">"#,
            r#"<polygon points="10,1.5 10,12.5 18,7" style="stroke-width: 2; stroke-dasharray: 0;"></polygon></marker>"#,
        )
    };
}

/// Use cases: the shared markers and the generalization triangle.
pub(crate) static USECASE: &str = concat!(shared_markers!("usecase"), "<defs>", extension_markers!("usecase"), "</defs>");

/// Class diagrams: a slim diamond (aggregation hollow, composition filled
/// by the stylesheet), the generalization triangle, a swept dependency
/// arrowhead and the lollipop ring touching the line's end.
pub(crate) static CLASS: &str = concat!(
    "<defs>",
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-aggregationStart" class="marker aggregation classDiagram" refX="18" refY="7" markerWidth="190" markerHeight="240" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 1,7 L 9.5,2 L 18,7 L 9.5,12 Z"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-aggregationEnd" class="marker aggregation classDiagram" refX="1" refY="7" markerWidth="20" markerHeight="28" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 1,7 L 9.5,2 L 18,7 L 9.5,12 Z"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-aggregationStart-margin" class="marker aggregation classDiagram" refX="15" refY="7" markerWidth="190" markerHeight="240" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 1,7 L 9.5,2 L 18,7 L 9.5,12 Z" style="stroke-width: 2;"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-aggregationEnd-margin" class="marker aggregation classDiagram" refX="1" refY="7" markerWidth="20" markerHeight="28" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 1,7 L 9.5,2 L 18,7 L 9.5,12 Z" style="stroke-width: 2;"></path></marker>"#,
    extension_markers!("classDiagram"),
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-compositionStart" class="marker composition classDiagram" refX="18" refY="7" markerWidth="190" markerHeight="240" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 1,7 L 9.5,2 L 18,7 L 9.5,12 Z"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-compositionEnd" class="marker composition classDiagram" refX="1" refY="7" markerWidth="20" markerHeight="28" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 1,7 L 9.5,2 L 18,7 L 9.5,12 Z"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-compositionStart-margin" class="marker composition classDiagram" refX="15" refY="7" markerWidth="190" markerHeight="240" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 1,7 L 9.5,2 L 18,7 L 9.5,12 Z" style="stroke-width: 0;"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-compositionEnd-margin" class="marker composition classDiagram" refX="3.5" refY="7" markerWidth="20" markerHeight="28" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 1,7 L 9.5,2 L 18,7 L 9.5,12 Z" style="stroke-width: 0;"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-dependencyStart" class="marker dependency classDiagram" refX="6" refY="7" markerWidth="190" markerHeight="240" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 5.5,7 L 10,12.5 L 1,7 L 10,1.5 Z"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-dependencyEnd" class="marker dependency classDiagram" refX="13" refY="7" markerWidth="20" markerHeight="28" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 18,7 L 8,12.5 L 12.5,7 L 8,1.5 Z"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-dependencyStart-margin" class="marker dependency classDiagram" refX="4" refY="7" markerWidth="190" markerHeight="240" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 5.5,7 L 10,12.5 L 1,7 L 10,1.5 Z" style="stroke-width: 0;"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-dependencyEnd-margin" class="marker dependency classDiagram" refX="16" refY="7" markerWidth="20" markerHeight="28" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<path d="M 18,7 L 8,12.5 L 12.5,7 L 8,1.5 Z" style="stroke-width: 0;"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-lollipopStart" class="marker lollipop classDiagram" refX="13" refY="7" markerWidth="190" markerHeight="240" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<circle fill="transparent" cx="7.5" cy="7" r="5.5"></circle></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-lollipopEnd" class="marker lollipop classDiagram" refX="1" refY="7" markerWidth="190" markerHeight="240" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<circle fill="transparent" cx="6.5" cy="7" r="5.5"></circle></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-lollipopStart-margin" class="marker lollipop classDiagram" refX="13" refY="7" markerWidth="190" markerHeight="240" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<circle fill="transparent" cx="7.5" cy="7" r="5.5" stroke-width="2"></circle></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_classDiagram-lollipopEnd-margin" class="marker lollipop classDiagram" refX="1" refY="7" markerWidth="190" markerHeight="240" orient="auto" markerUnits="userSpaceOnUse">"#,
    r#"<circle fill="transparent" cx="6.5" cy="7" r="5.5" stroke-width="2"></circle></marker>"#,
    "</defs>",
);

/// ER cardinalities: bars for "one", a ring for "zero" and a three-toed
/// crow's foot for "many", its toes spread across the entity's border.
/// `$units` adds the neo look's `markerUnits`, `$stroke` its stroke width
/// on every shape, `$bkg` fills the ring.
macro_rules! er_markers {
    ($units:literal, $stroke:literal, $bkg:literal) => {
        concat!(
            "<defs>",
            r#"<marker id="MERMAID_NATIVE_ID_er-onlyOneStart" class="marker onlyOne er" refX="0" refY="9" markerWidth="18" markerHeight="18" orient="auto""#,
            $units,
            r#"><path d="M9,1.5 L9,16.5 M14,1.5 L14,16.5""#,
            $stroke,
            r#"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_er-onlyOneEnd" class="marker onlyOne er" refX="18" refY="9" markerWidth="18" markerHeight="18" orient="auto""#,
            $units,
            r#"><path d="M4,1.5 L4,16.5 M9,1.5 L9,16.5""#,
            $stroke,
            r#"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_er-zeroOrOneStart" class="marker zeroOrOne er" refX="0" refY="9" markerWidth="30" markerHeight="18" orient="auto""#,
            $units,
            r#"><circle fill=""#,
            $bkg,
            r#"" cx="22" cy="9" r="5.5""#,
            $stroke,
            r#"></circle><path d="M10,1.5 L10,16.5""#,
            $stroke,
            r#"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_er-zeroOrOneEnd" class="marker zeroOrOne er" refX="30" refY="9" markerWidth="30" markerHeight="18" orient="auto""#,
            $units,
            r#"><circle fill=""#,
            $bkg,
            r#"" cx="8" cy="9" r="5.5""#,
            $stroke,
            r#"></circle><path d="M20,1.5 L20,16.5""#,
            $stroke,
            r#"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_er-oneOrMoreStart" class="marker oneOrMore er" refX="18" refY="18" markerWidth="45" markerHeight="36" orient="auto""#,
            $units,
            r#"><path d="M18,9 L36,18 L18,27 M18,18 L36,18 M42,9 L42,27""#,
            $stroke,
            r#"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_er-oneOrMoreEnd" class="marker oneOrMore er" refX="27" refY="18" markerWidth="45" markerHeight="36" orient="auto""#,
            $units,
            r#"><path d="M27,9 L9,18 L27,27 M27,18 L9,18 M3,9 L3,27""#,
            $stroke,
            r#"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_er-zeroOrMoreStart" class="marker zeroOrMore er" refX="18" refY="18" markerWidth="57" markerHeight="36" orient="auto""#,
            $units,
            r#"><circle fill=""#,
            $bkg,
            r#"" cx="45" cy="18" r="5.5""#,
            $stroke,
            r#"></circle><path d="M18,9 L36,18 L18,27 M18,18 L36,18""#,
            $stroke,
            r#"></path></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_er-zeroOrMoreEnd" class="marker zeroOrMore er" refX="39" refY="18" markerWidth="57" markerHeight="36" orient="auto""#,
            $units,
            r#"><circle fill=""#,
            $bkg,
            r#"" cx="12" cy="18" r="5.5""#,
            $stroke,
            r#"></circle><path d="M39,9 L21,18 L39,27 M39,18 L21,18""#,
            $stroke,
            r#"></path></marker>"#,
            "</defs>",
        )
    };
}

/// ER diagrams, classic look.
pub(crate) static ER: &str = er_markers!("", "", "white");

/// ER diagrams, neo look (markers in user units, themed stroke and ring).
pub(crate) static ER_NEO: &str = er_markers!(
    r#" markerUnits="userSpaceOnUse""#,
    r#" stroke-width="MERMAID_THEME_strokeWidth""#,
    "MERMAID_THEME_mainBkg"
);

/// State diagrams, classic look: a swept barb with its tip on the end.
pub(crate) static STATE: &str = concat!(
    "<defs>",
    r#"<marker id="MERMAID_NATIVE_ID_stateDiagram-barbEnd" refX="19" refY="7" markerWidth="20" markerHeight="14" markerUnits="userSpaceOnUse" orient="auto">"#,
    r#"<path d="M 19,7 L 8,12.5 L 12.5,7 L 8,1.5 Z"></path></marker>"#,
    "</defs>",
);

/// State diagrams, neo look: a narrower barb, and its `-margin` variant
/// filled with the transition colour.
pub(crate) static STATE_NEO: &str = concat!(
    "<defs>",
    r#"<marker id="MERMAID_NATIVE_ID_stateDiagram-barbEnd" refX="19" refY="7" markerWidth="20" markerHeight="14" markerUnits="strokeWidth" orient="auto">"#,
    r#"<path d="M 19,7 L 10.5,13 L 13.5,7 L 10.5,1 Z"></path></marker>"#,
    r#"<marker id="MERMAID_NATIVE_ID_stateDiagram-barbEnd-margin" refX="17" refY="7" markerWidth="20" markerHeight="14" markerUnits="userSpaceOnUse" orient="auto">"#,
    r#"<path d="M 19,7 L 10.5,13 L 13.5,7 L 10.5,1 Z" fill="MERMAID_THEME_transitionColor"></path></marker>"#,
    "</defs>",
);

/// Requirement diagrams: contains as a ring crossed by a plus, the
/// relation arrow as an open chevron (two strokes, nothing to fill).
/// `$units` adds the neo look's `markerUnits`, `$stroke` its stroke width,
/// `$arrow` the neo arrow's extra attributes, `$join` its tip's join.
macro_rules! requirement_markers {
    ($units:literal, $stroke:literal, $arrow:literal, $join:literal) => {
        concat!(
            "<defs>",
            r#"<marker id="MERMAID_NATIVE_ID_requirement-requirement_containsStart" refX="0" refY="10" markerWidth="20" markerHeight="20" orient="auto""#,
            $units,
            r#"><g><circle cx="10" cy="10" r="8.5" fill="none""#,
            $stroke,
            r#"></circle><line x1="1.5" x2="18.5" y1="10" y2="10""#,
            $stroke,
            r#"></line><line x1="10" x2="10" y1="1.5" y2="18.5""#,
            $stroke,
            r#"></line></g></marker>"#,
            r#"<marker id="MERMAID_NATIVE_ID_requirement-requirement_arrowEnd" refX="20" refY="10" markerWidth="20" markerHeight="20" orient="auto""#,
            $units,
            $arrow,
            r#"><path d="M1,1.5 L19.5,10 M19.5,10 L1,18.5""#,
            $join,
            r#"></path></marker>"#,
            "</defs>",
        )
    };
}

/// Requirement diagrams, classic look.
pub(crate) static REQUIREMENT: &str = requirement_markers!("", "", "", "");

/// Requirement diagrams, neo look (user units, themed stroke width).
pub(crate) static REQUIREMENT_NEO: &str = requirement_markers!(
    r#" markerUnits="userSpaceOnUse""#,
    r#" stroke-width="MERMAID_THEME_strokeWidth""#,
    r#" stroke-width="MERMAID_THEME_strokeWidth" viewBox="0 0 25 20""#,
    r#" stroke-linejoin="miter""#
);

#[cfg(test)]
mod tests {
    /// The state stylesheet's `defs [id$="-barbEnd"]` (transition colour)
    /// needs the barb inside `<defs>`.
    #[test]
    fn state_barbs_sit_in_defs() {
        for markers in [super::STATE, super::STATE_NEO] {
            assert!(markers.starts_with("<defs><marker") && markers.ends_with("</defs>"));
        }
    }
}
