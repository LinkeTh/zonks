//! The values `diagrams/timeline/styles.js` fills into its rules: one
//! colour section per scale colour, or the redux themes' node-border
//! sections (palette colours under the colour themes). The timeline's
//! painters write them (`diagrams::timeline::paint`).
use super::palette::{color_slot_count, is_color_theme, palette};
use crate::theme::stylesheet::{Options, Shared, filled as value};
use crate::theme::vars::Key;
use crate::theme::vars::key as K;
use crate::theme::vars::{Res, nullish, s as text, to_string};

/// One colour section's values (`section-{i - 1}` for slot `i`).
#[derive(Debug)]
pub(crate) struct Section {
    /// The shapes' fill: `cScale{i}`, or the redux fill.
    pub(crate) fill: String,
    /// The redux shapes' stroke.
    pub(crate) stroke: String,
    /// The texts' fill: `cScaleLabel{i}`, or the redux `nodeBorder`.
    pub(crate) label: String,
    /// The node line's stroke: `cScaleInv{i}`.
    pub(crate) inv: String,
}

/// The timeline's theme values for one render.
#[derive(Debug)]
pub(crate) struct Theme {
    pub(crate) shared: Shared,
    /// A redux theme (`genReduxSections`).
    pub(crate) redux: bool,
    /// The colour sections, by slot.
    pub(crate) sections: Vec<Section>,
    /// The redux values: `nodeBorder`, `strokeWidth`, `fontWeight` and the
    /// drop shadow filter.
    pub(crate) node_border: String,
    pub(crate) stroke_width: String,
    pub(crate) font_weight: String,
    pub(crate) shadow: String,
    /// `mainBkg` and the gradient's `url(#…)` when the gradient rules
    /// apply.
    pub(crate) gradient: Option<(String, String)>,
}

/// The timeline's values for the options `o` (the stylesheet's checks
/// included: a value that would have broken it fails the render).
pub(crate) fn theme(o: &Options) -> Res<Theme> {
    let shared = Shared::of(o)?;
    let theme = o.config.get("theme").and_then(|t| t.as_str()).unwrap_or("");
    let svg_id = o.text(K::SVG_ID);
    let raw_id = svg_id.strip_prefix('#').unwrap_or(&svg_id).to_owned();
    let slots = color_slot_count(&o.get(K::THEME_COLOR_LIMIT), &None);
    let redux = theme.contains("redux");
    let mut t = Theme {
        shared,
        redux,
        sections: vec![],
        node_border: String::new(),
        stroke_width: String::new(),
        font_weight: String::new(),
        shadow: String::new(),
        gradient: None,
    };
    if redux {
        redux_sections(&mut t, o, theme, &raw_id, slots)?;
    } else {
        sections(&mut t, o, slots)?;
    }
    if o.truthy(K::USE_GRADIENT) && !raw_id.is_empty() && o.truthy(K::THEME_COLOR_LIMIT) && theme != "neutral" {
        t.gradient = Some((o.value(K::MAIN_BKG)?, format!("url(#{raw_id}-gradient)")));
    }
    // `.section-root …{fill:${git0}}`, `.section-root text{fill:${gitBranchLabel0}}`:
    // no element takes these classes; the values are checked as written.
    o.value(Key::name("git0"))?;
    o.value(Key::name("gitBranchLabel0"))?;
    Ok(t)
}

/// `options.tertiaryColor ?? 'lightgray'` and `options.clusterBorder ?? '#efefef'`
/// (the `.disabled` rules, which no element takes), checked.
fn check_disabled(o: &Options) -> Res<()> {
    value(&to_string(&nullish(o.get(K::TERTIARY_COLOR), text("lightgray"))))?;
    value(&to_string(&nullish(o.get(K::CLUSTER_BORDER), text("#efefef"))))?;
    Ok(())
}

/// `genReduxSections(options)`.
fn redux_sections(t: &mut Theme, o: &Options, theme: &str, raw_id: &str, slots: usize) -> Res<()> {
    let dark = theme.contains("dark");
    let border = o.get(K::BORDER_COLOR_ARRAY);
    let colors = match is_color_theme(&o.config.get("theme").cloned(), &border) {
        true => palette(&border)?,
        false => None,
    };
    t.shadow = if raw_id.is_empty() {
        value(&to_string(&nullish(o.get(K::DROP_SHADOW), text("none"))))?
    } else {
        format!("url(#{raw_id}-drop-shadow)")
    };
    t.node_border = o.value(K::NODE_BORDER)?;
    t.stroke_width = o.value(K::STROKE_WIDTH)?;
    t.font_weight = o.value(K::FONT_WEIGHT)?;
    check_disabled(o)?;
    for i in 0..slots {
        let slot = colors.as_ref().map(|c| c[i % c.len()].clone());
        let fill = match &slot {
            Some(_) if dark => o.text(K::MAIN_BKG),
            Some(color) => color.clone(),
            None => o.text(K::MAIN_BKG),
        };
        let stroke = slot.unwrap_or_else(|| o.text(K::NODE_BORDER));
        // `.node-icon-${n}{color:${label}}`, `.section-edge-${n}{stroke:${scale}}`:
        // no element takes these classes.
        o.value(Key::name(&format!("cScaleLabel{i}")))?;
        o.value(Key::name(&format!("cScale{i}")))?;
        t.sections.push(Section {
            fill: value(&fill)?,
            stroke: value(&stroke)?,
            label: t.node_border.clone(),
            inv: o.value(Key::name(&format!("cScaleInv{i}")))?,
        });
    }
    Ok(())
}

/// `genSections(options)`.
fn sections(t: &mut Theme, o: &Options, slots: usize) -> Res<()> {
    check_disabled(o)?;
    for i in 0..slots {
        t.sections.push(Section {
            fill: o.value(Key::name(&format!("cScale{i}")))?,
            stroke: String::new(),
            label: o.value(Key::name(&format!("cScaleLabel{i}")))?,
            inv: o.value(Key::name(&format!("cScaleInv{i}")))?,
        });
    }
    Ok(())
}
