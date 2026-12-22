//! Journey's paint, written by the painter (Mermaid 13's SVG): each rule of
//! v12's `diagrams/user-journey/styles.js` (and the shared icon rules) as
//! the paint of the element kind it styled, from the theme values it filled
//! in ([`Theme`]).
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::Paint;
use serde_json::Value;

/// The theme values journey's stylesheet filled in, read once per render
/// by measurement and painting.
pub(super) struct Theme {
    /// `themeVariables.fontFamily` and `fontSize`, the page font measurement
    /// reads.
    pub(super) family: String,
    pub(super) size: Option<f64>,
    /// `themeVariables.textColor` (an inline legend's formulas and icons
    /// take it).
    pub(super) text_color: Option<String>,
    label: Paint,
    label_text: Paint,
    legend: Paint,
    line: Paint,
    mouth: Paint,
    face: Paint,
    types: Vec<Paint>,
    icon: Paint,
}

impl Theme {
    /// The values of the configuration's theme variables.
    pub(super) fn new(cfg: &Value) -> anyhow::Result<Self> {
        let vars = &cfg["themeVariables"];
        let nested_svg = crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?;
        let var = |key: &str| crate::config::js::string_opt(vars.get(key));
        let face = match vars.get("faceColor") {
            Some(v) if crate::config::js::truthy(v) => var("faceColor"),
            _ => "#FFF8DC".to_owned(),
        };
        Ok(Self {
            family: vars["fontFamily"].as_str().unwrap_or_default().to_owned(),
            size: vars["fontSize"].as_str().and_then(|s| s.strip_suffix("px")).and_then(|s| s.parse().ok()),
            text_color: vars["textColor"].as_str().map(str::to_owned),
            // `.label{font-family:${fontFamily};color:${textColor};}`, then
            // `.label{color:${textColor};}`.
            label: Paint::theme(&[("font-family", &var("fontFamily")), ("color", &var("textColor"))])
                .over(&Paint::theme(&[("color", &var("textColor"))])),
            // `.label text{fill:#333;}`
            label_text: Paint::theme(&[("fill", "#333")]),
            // `.legend{fill:${textColor};font-family:${fontFamily};}`
            legend: Paint::theme(&[("fill", &var("textColor")), ("font-family", &var("fontFamily"))]),
            // `line{stroke:${textColor};}`
            line: Paint::theme(&[("stroke", &var("textColor"))]),
            // `.mouth{stroke:#666;}`, which beats `line{…}`.
            mouth: Paint::theme(&[("stroke", "#666")]),
            // `.face{fill:${face};stroke:#999;}`
            face: Paint::theme(&[("fill", &face), ("stroke", "#999")]),
            // `.task-type-N,.section-type-N{fill:${fillTypeN};}`, N from 0 to 7.
            types: (0..8).map(|n| Paint::theme(&[("fill", &var(&format!("fillType{n}")))])).collect(),
            // `svg{font-family:${fontFamily};font-size:${fontSize};}` and
            // `getIconStyles()`'s
            // `.label-icon{display:inline-block;height:1em;overflow:visible;vertical-align:-0.125em;}`.
            icon: nested_svg.over(&Paint::theme(&[
                ("display", "inline-block"),
                ("height", "1em"),
                ("overflow", "visible"),
                ("vertical-align", "-0.125em"),
            ])),
        })
    }

    /// An actor's legend text (`text.legend`, or an inline label's group).
    pub(super) fn legend(&self) -> &Paint {
        &self.legend
    }

    /// A `<line>` of a class other than `mouth`: the task lines and the axis.
    pub(super) fn line(&self) -> &Paint {
        &self.line
    }

    /// A face's mouth (`path.mouth`, `line.mouth`).
    pub(super) fn mouth(&self) -> &Paint {
        &self.mouth
    }

    /// A face (`circle.face`).
    pub(super) fn face(&self) -> &Paint {
        &self.face
    }

    /// What `.task-type-N`/`.section-type-N` paints (types past 7 have no rule).
    pub(super) fn of_type(&self, n: usize) -> Option<&Paint> {
        self.types.get(n)
    }

    /// The paint the rules give an element of a label drawn by
    /// `output::svg_text` (under its inline styles): `.label` on an element
    /// of that class, `.label text` on a text inside one, `.legend` on the
    /// legend's group, and the nested icon `<svg>`'s rules.
    pub(super) fn label_rules(&self, dom: &Dom, node: NodeId) -> Option<Paint> {
        let class = |n: NodeId, c: &str| dom.get_attr(n, "class").is_some_and(|v| v.split_ascii_whitespace().any(|x| x == c));
        let mut paint: Option<Paint> = None;
        let mut add = |p: &Paint| paint = Some(paint.take().unwrap_or_default().over(p));
        match dom.tag(node) {
            Some("svg") => add(&self.icon),
            Some("text") => {
                let mut up = dom.parent(node);
                while let Some(n) = up {
                    if class(n, "label") {
                        add(&self.label_text);
                        break;
                    }
                    up = dom.parent(n);
                }
            }
            _ => {}
        }
        if class(node, "legend") {
            add(&self.legend);
        }
        if class(node, "label") {
            add(&self.label);
        }
        paint
    }
}
