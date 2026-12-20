//! Native Zonks themes. Shared roles are resolved before Mermaid base derives
//! each diagram family's variables, so user overrides feed its calculations.
use super::base;
use crate::theme::vars::{Key, Res, ThemeVars, b, key as K, s};
use serde_json::{Value, json};

const INK: &str = "#101c25";
const CREAM: &str = "#f6efdd";
const JADE: &str = "#a7d1aa";
const GREEN: &str = "#295847";
const GOLD: &str = "#edc685";

pub(super) struct Palette {
    canvas: &'static str,
    panel: &'static str,
    text: &'static str,
    node: &'static str,
    line: &'static str,
    note: &'static str,
    note_text: &'static str,
    note_border: &'static str,
    critical: &'static str,
    series: [&'static str; 12],
}

pub(super) const ZONKS: Palette = Palette {
    canvas: "#f5f0e5",
    panel: "#e8ebdd",
    text: INK,
    node: JADE,
    line: GREEN,
    note: GOLD,
    note_text: INK,
    note_border: "#805827",
    critical: "#e7b6a3",
    series: [
        GREEN, "#805827", "#475e72", "#874b3c", "#58653b", "#67566d", "#286665", "#705640", "#395c83", "#765048", "#4b654f", "#595b76",
    ],
};
pub(super) const ZONKS_DARK: Palette = Palette {
    canvas: INK,
    panel: "#152630",
    text: CREAM,
    node: GREEN,
    line: JADE,
    note: GOLD,
    note_text: INK,
    note_border: "#805827",
    critical: "#773f32",
    series: [
        JADE, GOLD, "#a4bfd1", "#dfac94", "#cbd29a", "#c9afc8", "#91cbcb", "#d0b69d", "#a8bedf", "#daa8a2", "#bbceaf", "#b9b8d9",
    ],
};

pub(super) const YETI: Palette = Palette {
    canvas: "#ffffff",
    panel: "#f2f2f2",
    text: "#000000",
    node: "#d6e4f3",
    line: "#0059b3",
    note: "#f4e5bd",
    note_text: "#000000",
    note_border: "#bb8e11",
    critical: "#f4dbdb",
    series: [
        "#0059b3", "#b35900", "#94700d", "#278458", "#83549b", "#a62f4b", "#147f88", "#77532d", "#536db0", "#aa4e30", "#547b3e", "#795c77",
    ],
};

pub(super) const YETI_DARK: Palette = Palette {
    canvas: "#282828",
    panel: "#333333",
    text: "#ffffff",
    node: "#49341e",
    line: "#bd6f21",
    note: "#f5c127",
    note_text: "#282828",
    note_border: "#f5c127",
    critical: "#603838",
    series: [
        "#c47f3b", "#5993ce", "#f5c127", "#68bd8a", "#bc8bd0", "#ff869b", "#6cc1ca", "#dcaa76", "#98aeef", "#f89470", "#98bc72", "#c997b8",
    ],
};

pub(super) const NORD: Palette = Palette {
    canvas: "#eceff4",
    panel: "#e2e6eb",
    text: "#2e3440",
    node: "#d5dde8",
    line: "#5c7ea9",
    note: "#e4d2cf",
    note_text: "#2e3440",
    note_border: "#b97864",
    critical: "#e4ced2",
    series: [
        "#506e92", "#7e6379", "#946050", "#607053", "#a6545c", "#567170", "#7a6a48", "#596f85", "#50717b", "#4c566a", "#846659", "#5e725e",
    ],
};

pub(super) const NORD_DARK: Palette = Palette {
    canvas: "#2e3440",
    panel: "#363c48",
    text: "#d8dee9",
    node: "#445663",
    line: "#88c0d0",
    note: "#ebcb8b",
    note_text: "#2e3440",
    note_border: "#ebcb8b",
    critical: "#64414a",
    series: [
        "#88c0d0", "#b690af", "#ebcb8b", "#a3be8c", "#cf888f", "#81a1c1", "#d18b74", "#8fbcbb", "#839ebf", "#d8dee9", "#c7a6bc", "#b3c4ab",
    ],
};

pub(super) const DRACULA: Palette = Palette {
    canvas: "#f8f8f2",
    panel: "#eeeee9",
    text: "#282a36",
    node: "#ead4dd",
    line: "#9f1670",
    note: "#fae6cc",
    note_text: "#282a36",
    note_border: "#b8844e",
    critical: "#eed5d0",
    series: [
        "#9f1670", "#005d6f", "#976225", "#7047a6", "#348051", "#bf4545", "#706b24", "#4966a4", "#8c4d6c", "#4c7579", "#93604a", "#646a82",
    ],
};

pub(super) const DRACULA_DARK: Palette = Palette {
    canvas: "#282a36",
    panel: "#32343f",
    text: "#f8f8f2",
    node: "#5c3d59",
    line: "#ff79c6",
    note: "#f1fa8c",
    note_text: "#282a36",
    note_border: "#f1fa8c",
    critical: "#603a42",
    series: [
        "#ff79c6", "#8be9fd", "#f1fa8c", "#bd93f9", "#50fa7b", "#ff5555", "#ffb86c", "#8aa4ff", "#ffa9d6", "#85cdba", "#e29a82", "#a4a6c6",
    ],
};

pub(super) const TOKYO_NIGHT: Palette = Palette {
    canvas: "#e1e2e7",
    panel: "#dee2e9",
    text: "#3760bf",
    node: "#dae3f0",
    line: "#2e7de9",
    note: "#e5e1dd",
    note_text: "#3760bf",
    note_border: "#8c6c3e",
    critical: "#f6dfe9",
    series: [
        "#2463b8", "#7e46c8", "#7d6037", "#526d35", "#bf214f", "#006c91", "#9c5100", "#7847bd", "#0e715e", "#475b92", "#aa4154", "#596274",
    ],
};

pub(super) const TOKYO_NIGHT_DARK: Palette = Palette {
    canvas: "#1a1b26",
    panel: "#222430",
    text: "#c0caf5",
    node: "#313b58",
    line: "#7aa2f7",
    note: "#e0af68",
    note_text: "#1a1b26",
    note_border: "#e0af68",
    critical: "#533341",
    series: [
        "#7aa2f7", "#bb9af7", "#e0af68", "#9ece6a", "#f7768e", "#7dcfff", "#ff9e64", "#9d7cd8", "#73daca", "#89b4db", "#db91b8", "#a9b1d6",
    ],
};

pub(super) const CATPPUCCIN: Palette = Palette {
    canvas: "#eff1f5",
    panel: "#e7e9ee",
    text: "#4c4f69",
    node: "#dfd4f4",
    line: "#8839ef",
    note: "#ebd5b9",
    note_text: "#4c4f69",
    note_border: "#c07a19",
    critical: "#ebd1db",
    series: [
        "#8839ef", "#1d63ee", "#986114", "#327d22", "#d20f39", "#13797f", "#bc4a08", "#a1518c", "#187788", "#5767c0", "#c63b47", "#985f53",
    ],
};

pub(super) const CATPPUCCIN_DARK: Palette = Palette {
    canvas: "#1e1e2e",
    panel: "#272738",
    text: "#cdd6f4",
    node: "#483f5e",
    line: "#cba6f7",
    note: "#f9e2af",
    note_text: "#1e1e2e",
    note_border: "#f9e2af",
    critical: "#553a4e",
    series: [
        "#cba6f7", "#89b4fa", "#f9e2af", "#a6e3a1", "#f38ba8", "#94e2d5", "#fab387", "#f5c2e7", "#74c7ec", "#b4befe", "#eba0ac", "#f5e0dc",
    ],
};

pub(super) const HORNET: Palette = Palette {
    canvas: "#ffffff",
    panel: "#efefef",
    text: "#000000",
    node: "#fce383",
    line: "#8a6c00",
    note: "#fff3bf",
    note_text: "#000000",
    note_border: "#b38d00",
    critical: "#f5d3d5",
    series: [
        "#8a6c00", "#0969da", "#1a7f37", "#cf222e", "#8250df", "#1b7c83", "#bc4c00", "#bf3989", "#57606a", "#3a5f9e", "#7d4e24", "#5f6a1a",
    ],
};

pub(super) const HORNET_DARK: Palette = Palette {
    canvas: "#161a20",
    panel: "#1c2128",
    text: "#e6e9ef",
    node: "#4e4518",
    line: "#f8c500",
    note: "#fce383",
    note_text: "#161a20",
    note_border: "#fce383",
    critical: "#5a2a2c",
    series: [
        "#f8c500", "#58a6ff", "#3fb950", "#f85149", "#bc8cff", "#39c5cf", "#db6d28", "#db61a2", "#8b94a3", "#a8b9f0", "#d6a77a", "#c6c76a",
    ],
};

/// Terminal style on paper: deep green ink, light green nodes, the series a
/// darker ANSI-like set.
pub(super) const PHOSPHOR: Palette = Palette {
    canvas: "#f4f8f0",
    panel: "#e7efe1",
    text: "#0a3317",
    node: "#c4ebc6",
    line: "#13702c",
    note: "#f6e7b4",
    note_text: "#0a3317",
    note_border: "#946300",
    critical: "#f4d2cd",
    series: [
        "#13702c", "#00687f", "#8a5800", "#a3279a", "#2b54c4", "#b3261e", "#666600", "#4f5b53", "#b04a00", "#6943b8", "#00766a", "#ad2d66",
    ],
};

/// Terminal style: phosphor green on a near-black screen, the series
/// ANSI-like hues as bright as the green.
pub(super) const PHOSPHOR_DARK: Palette = Palette {
    canvas: "#0b100c",
    panel: "#121a14",
    text: "#7dffa0",
    node: "#123d20",
    line: "#33ff66",
    note: "#33270a",
    note_text: "#ffc94d",
    note_border: "#ffb000",
    critical: "#4d1c1c",
    series: [
        "#33ff66", "#33ddff", "#ffb000", "#ff5cf0", "#6b95ff", "#ff5c5c", "#f0f060", "#c8d0c8", "#ff8c42", "#b096ff", "#7affd8", "#ff8fb8",
    ],
};

pub(super) fn initialize(t: &mut ThemeVars, p: &Palette, dark: bool) -> Res<()> {
    base::constructor(t)?;
    t.set(K::DARK_MODE, b(dark));
    t.set(K::USE_GRADIENT, b(false));
    t.set(K::DROP_SHADOW, s("none"));
    for (key, color) in [
        (K::BACKGROUND, p.canvas),
        (K::PRIMARY_COLOR, p.node),
        (K::SECONDARY_COLOR, p.panel),
        (K::TERTIARY_COLOR, p.panel),
        (K::PRIMARY_TEXT_COLOR, p.text),
        (K::SECONDARY_TEXT_COLOR, p.text),
        (K::TERTIARY_TEXT_COLOR, p.text),
        (K::PRIMARY_BORDER_COLOR, p.line),
        (K::SECONDARY_BORDER_COLOR, p.line),
        (K::TERTIARY_BORDER_COLOR, p.line),
        (K::LINE_COLOR, p.line),
        (K::EDGE_LABEL_BACKGROUND, p.panel),
        (K::NOTE_BKG_COLOR, p.note),
        (K::NOTE_TEXT_COLOR, p.note_text),
        (K::NOTE_BORDER_COLOR, p.note_border),
        (K::GRID_COLOR, p.line),
        (K::ALT_SECTION_BKG_COLOR, p.panel),
        (K::EXCLUDE_BKG_COLOR, p.panel),
        (K::DONE_TASK_BKG_COLOR, p.panel),
        (K::ACTIVE_TASK_BKG_COLOR, p.node),
        (K::CRIT_BKG_COLOR, p.critical),
        (K::TODAY_LINE_COLOR, p.series[3]),
        (K::ARCH_EDGE_COLOR, p.line),
        (K::ARCH_EDGE_ARROW_COLOR, p.line),
        (K::ARCH_GROUP_BORDER_COLOR, p.line),
        (K::PIE_STROKE_COLOR, p.canvas),
        (K::PIE_OUTER_STROKE_COLOR, p.line),
        (K::PIE_SECTION_TEXT_COLOR, p.canvas),
        (K::PIE_OPACITY, "1"),
        (K::BRANCH_LABEL_COLOR, p.canvas),
        (K::ROW_ODD, p.node),
        (K::ROW_EVEN, p.panel),
        (K::ATTRIBUTE_BACKGROUND_COLOR_ODD, p.node),
        (K::ATTRIBUTE_BACKGROUND_COLOR_EVEN, p.panel),
        (K::EM_UI_FILL, p.panel),
        (K::EM_COMMAND_FILL, p.node),
        (K::EM_READ_MODEL_FILL, p.node),
        (K::EM_PROCESSOR_FILL, p.panel),
        (K::EM_EVENT_FILL, p.node),
        (K::EM_SWIMLANE_BACKGROUND_ODD, p.panel),
        (K::EM_SWIMLANE_BACKGROUND_STROKE, p.line),
    ] {
        t.set(key, s(color));
    }
    for (i, color) in p.series.iter().enumerate() {
        t.set(Key::name(&format!("cScale{i}")), s(color));
        t.set(Key::name(&format!("cScaleLabel{i}")), s(p.canvas));
        t.set(Key::name(&format!("pie{}", i + 1)), s(color));
        if i < 8 {
            t.set(Key::name(&format!("git{i}")), s(color));
            t.set(Key::name(&format!("venn{}", i + 1)), s(color));
        }
    }
    Ok(())
}

/// The container colours `containerColors` paints with: borders are the
/// palette's series (`cScale0`–`cScale11`), fills each border mixed into the
/// canvas (12 % in light themes, 22 % in dark ones). Overrides win, and
/// fills follow overridden borders. A colour that does not parse leaves the
/// fills out: the render's own checks name the variable.
fn container_colors(t: &mut ThemeVars) {
    let borders = match t.get(K::CONTAINER_BORDER_COLORS) {
        Some(Value::Array(colors)) => colors,
        _ => (0..12).filter_map(|i| t.get(Key::name(&format!("cScale{i}")))).collect(),
    };
    if !matches!(t.get(K::CONTAINER_FILL_COLORS), Some(Value::Array(_))) {
        let canvas = t.get(K::BACKGROUND);
        let weight = if t.get(K::DARK_MODE) == b(true) { 0.22 } else { 0.12 };
        let fills = borders
            .iter()
            .map(|border| crate::theme::vars::mix(&canvas, &Some(border.clone()), weight).map(Option::unwrap_or_default))
            .collect::<Res<Vec<_>>>();
        if let Ok(fills) = fills {
            t.set(K::CONTAINER_FILL_COLORS, Some(Value::Array(fills)));
        }
    }
    t.set(K::CONTAINER_BORDER_COLORS, Some(Value::Array(borders)));
}

/// Insert nested defaults after overrides have been applied, so setting a
/// single member never discards its siblings.
fn defaults(t: &mut ThemeVars, key: &str, mut defaults: Value) {
    let key = Key::name(key);
    if let Some(Value::Object(user)) = t.get(key.clone()) {
        defaults.as_object_mut().expect("object defaults").extend(user);
    }
    t.set(key, Some(defaults));
}

pub(super) fn update_colors(t: &mut ThemeVars) -> Res<()> {
    let text = t.get(K::PRIMARY_TEXT_COLOR);
    let line = t.get(K::LINE_COLOR);
    let node = t.get(K::PRIMARY_COLOR);
    let panel = t.get(K::TERTIARY_COLOR);
    let plot: Vec<_> = (0..12)
        .map(|i| crate::theme::vars::to_string(&t.get(Key::name(&format!("cScale{i}")))))
        .collect();
    container_colors(t);
    t.or(K::SECOND_BKG, panel.clone());
    t.or(K::LABEL_BACKGROUND, panel.clone());
    t.or(K::ARROWHEAD_COLOR, line.clone());
    t.or(K::SIGNAL_COLOR, line.clone());
    defaults(t, "xyChart", json!({"plotColorPalette":plot.join(","),"backgroundColor":"transparent"}));
    defaults(t, "wardley", json!({"backgroundColor":"transparent","componentFill":node}));
    defaults(t, "radar", json!({"graticuleColor":line}));
    defaults(
        t,
        "treeView",
        json!({"labelColor":text,"descriptionColor":text,"lineColor":line,
        "iconColor":line,"highlightBg":node,"highlightStroke":line}),
    );
    defaults(
        t,
        "packet",
        json!({"startByteColor":text,"endByteColor":text,"labelColor":text,
        "titleColor":text,"blockStrokeColor":line,"blockFillColor":node}),
    );
    defaults(
        t,
        "treemap",
        json!({"sectionFillColor":panel,"sectionStrokeColor":line,"leafFillColor":node,"leafStrokeColor":line}),
    );
    defaults(
        t,
        "cynefin",
        json!({"complicatedBg":panel,"complexBg":node,"clearBg":node,
        "confusionBg":panel,"chaoticBg":panel,"cliffColor":line}),
    );
    base::derive(t, false)
}
