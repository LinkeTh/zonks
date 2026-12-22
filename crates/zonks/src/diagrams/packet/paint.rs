//! Packet's paint, written by the painter (Mermaid 13's SVG): each rule of
//! v12's `diagrams/packet/styles.ts` as the paint of the element kind it
//! styled, from the theme values it filled in ([`Theme`]).
use crate::output::paint::Paint;
use serde_json::{Value, json};

/// The theme values packet's stylesheet filled in
/// (`cleanAndMerge(defaults, themeVariables.packet)`), read once per render
/// by measurement and painting.
pub(super) struct Theme {
    /// `themeVariables.fontFamily`.
    pub(super) family: String,
    /// The label's and the title's font sizes in pixels, as measured
    /// (`themeVariables.packet`, else 12 and 14).
    pub(super) label_size: f64,
    pub(super) title_size: f64,
    /// `labelColor` and `titleColor` (else `black`), which an inline label's
    /// formulas and icons take.
    pub(super) label_color: String,
    pub(super) title_color: String,
    /// Whether the stylesheet's rules reached the drawing
    /// ([`crate::diagrams::document::scoped_without_default_id`]): else no
    /// element takes their paint.
    pub(super) scoped: bool,
    block: Paint,
    label: Paint,
    title: Paint,
    start: Paint,
    end: Paint,
    nested_svg: Paint,
}

impl Theme {
    /// The values of the configuration's theme variables; `scoped`:
    /// whether the rules reached the drawing.
    pub(super) fn new(cfg: &Value, scoped: bool) -> anyhow::Result<Self> {
        let vars = &cfg["themeVariables"];
        let nested_svg = crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?;
        let own = &vars["packet"];
        let mut merged = json!({
            "byteFontSize": "10px",
            "startByteColor": "black",
            "endByteColor": "black",
            "labelColor": "black",
            "labelFontSize": "12px",
            "titleColor": "black",
            "titleFontSize": "14px",
            "blockStrokeColor": "black",
            "blockStrokeWidth": "1",
            "blockFillColor": "#efefef",
        });
        if !own.is_null() {
            crate::config::merge::deep_merge(&mut merged, own);
        }
        let var = |key: &str| crate::theme::vars::to_string(&merged.get(key).cloned());
        let color = |key: &str| own[key].as_str().unwrap_or("black").to_owned();
        let byte = Paint::theme(&[("font-size", &var("byteFontSize"))]);
        let theme = Self {
            family: vars["fontFamily"].as_str().unwrap_or_default().to_owned(),
            label_size: crate::config::js::parse_font_size(&own["labelFontSize"]).unwrap_or(12.0),
            title_size: crate::config::js::parse_font_size(&own["titleFontSize"]).unwrap_or(14.0),
            label_color: color("labelColor"),
            title_color: color("titleColor"),
            // `.packetBlock{stroke:${blockStrokeColor};stroke-width:${blockStrokeWidth};fill:${blockFillColor};}`
            block: Paint::theme(&[
                ("stroke", &var("blockStrokeColor")),
                ("stroke-width", &var("blockStrokeWidth")),
                ("fill", &var("blockFillColor")),
            ]),
            // `.packetLabel{fill:${labelColor};font-size:${labelFontSize};}`
            label: Paint::theme(&[("fill", &var("labelColor")), ("font-size", &var("labelFontSize"))]),
            // `.packetTitle{fill:${titleColor};font-size:${titleFontSize};}`
            title: Paint::theme(&[("fill", &var("titleColor")), ("font-size", &var("titleFontSize"))]),
            // `.packetByte{font-size:${byteFontSize};}` and
            // `.packetByte.start{fill:${startByteColor};}`
            start: byte.clone().over(&Paint::theme(&[("fill", &var("startByteColor"))])),
            // `.packetByte{font-size:${byteFontSize};}` and
            // `.packetByte.end{fill:${endByteColor};}`
            end: byte.over(&Paint::theme(&[("fill", &var("endByteColor"))])),
            nested_svg,
            scoped,
        };
        Ok(if scoped {
            theme
        } else {
            Self {
                block: Paint::default(),
                label: Paint::default(),
                title: Paint::default(),
                start: Paint::default(),
                end: Paint::default(),
                nested_svg: Paint::default(),
                ..theme
            }
        })
    }

    /// A field's box (`rect.packetBlock`).
    pub(super) fn block(&self) -> &Paint {
        &self.block
    }

    /// A field's label (`text.packetLabel`, or an inline label's group).
    pub(super) fn label(&self) -> &Paint {
        &self.label
    }

    /// The title (`text.packetTitle`, or an inline label's group).
    pub(super) fn title(&self) -> &Paint {
        &self.title
    }

    /// A field's first (`start`) or last bit number (`text.packetByte`).
    pub(super) fn byte(&self, start: bool) -> &Paint {
        if start { &self.start } else { &self.end }
    }

    /// The rules that reach an element of an inline label (drawn by
    /// `output::svg_text`): `svg{font-family:${fontFamily};font-size:${fontSize};}`
    /// on a nested icon.
    pub(super) fn label_rules(&self, dom: &crate::output::dom::Dom, node: crate::output::dom::NodeId) -> Option<Paint> {
        (dom.tag(node) == Some("svg")).then(|| self.nested_svg.clone())
    }
}
