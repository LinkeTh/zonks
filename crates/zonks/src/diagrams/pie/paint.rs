//! Pie's paint, written by the painter (Mermaid 13's SVG): each rule of
//! v12's `pieStyles.ts` as the paint of the element kind it styled, from
//! the theme values it filled in ([`Theme`]).
use crate::output::paint::Paint;
use serde_json::Value;

/// The theme values pie's stylesheet filled in, read once per render by
/// measurement and painting.
pub(super) struct Theme {
    /// `themeVariables.fontFamily`, as measurement reads it.
    pub(super) family: String,
    /// The title's and the legend's font sizes in pixels (an unreadable
    /// size is the default, with a warning).
    pub(super) title_size: f64,
    pub(super) legend_size: f64,
    /// `pieTitleTextColor` and `pieLegendTextColor`, which an inline
    /// label's formulas and icons take.
    pub(super) title_color: Option<String>,
    pub(super) legend_color: Option<String>,
    slice: Paint,
    highlighted: Paint,
    outer: Paint,
    title: Paint,
    section: Paint,
    legend_text: Paint,
    nested_svg: Paint,
}

impl Theme {
    /// The values of the configuration's theme variables.
    pub(super) fn new(cfg: &Value) -> anyhow::Result<Self> {
        let vars = &cfg["themeVariables"];
        let nested_svg = crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?;
        let var = |key: &str| crate::config::js::string_opt(vars.get(key));
        let title_size = super::font_size(vars, "pieTitleTextSize", 25.0);
        let legend_size = super::font_size(vars, "pieLegendTextSize", 17.0);
        let px = |size: f64| format!("{}px", crate::svg::common::number(size));
        Ok(Self {
            family: vars["fontFamily"].as_str().unwrap_or_default().to_owned(),
            title_size,
            legend_size,
            title_color: vars["pieTitleTextColor"].as_str().map(str::to_owned),
            legend_color: vars["pieLegendTextColor"].as_str().map(str::to_owned),
            // `.pieCircle{stroke:${pieStrokeColor};stroke-width:${pieStrokeWidth};opacity:${pieOpacity};}`
            slice: Paint::theme(&[
                ("stroke", &var("pieStrokeColor")),
                ("stroke-width", &var("pieStrokeWidth")),
                ("opacity", &var("pieOpacity")),
            ]),
            // `.pieCircle.highlighted{scale:1.05;opacity:1;}`
            highlighted: Paint::theme(&[("scale", "1.05"), ("opacity", "1")]),
            // `.pieOuterCircle{stroke:${pieOuterStrokeColor};stroke-width:${pieOuterStrokeWidth};fill:none;}`
            outer: Paint::theme(&[
                ("stroke", &var("pieOuterStrokeColor")),
                ("stroke-width", &var("pieOuterStrokeWidth")),
                ("fill", "none"),
            ]),
            // `.pieTitleText{text-anchor:middle;font-size:${pieTitleTextSize};fill:${pieTitleTextColor};font-family:${fontFamily};}`
            // (the size as measured).
            title: Paint::theme(&[
                ("text-anchor", "middle"),
                ("font-size", &px(title_size)),
                ("fill", &var("pieTitleTextColor")),
                ("font-family", &var("fontFamily")),
            ]),
            // `.slice{font-family:${fontFamily};fill:${pieSectionTextColor};font-size:${pieSectionTextSize};}`
            section: Paint::theme(&[
                ("font-family", &var("fontFamily")),
                ("fill", &var("pieSectionTextColor")),
                ("font-size", &var("pieSectionTextSize")),
            ]),
            // `.legend text{fill:${pieLegendTextColor};font-family:${fontFamily};font-size:${pieLegendTextSize};}`
            // (the size as measured).
            legend_text: Paint::theme(&[
                ("fill", &var("pieLegendTextColor")),
                ("font-family", &var("fontFamily")),
                ("font-size", &px(legend_size)),
            ]),
            nested_svg,
        })
    }

    /// A slice's path (`path.pieCircle`); `highlighted`: the slice
    /// `pie.highlightSlice` names.
    pub(super) fn slice(&self, highlighted: bool) -> Paint {
        if highlighted {
            self.slice.clone().over(&self.highlighted)
        } else {
            self.slice.clone()
        }
    }

    /// The circle around the pie (`circle.pieOuterCircle`).
    pub(super) fn outer(&self) -> &Paint {
        &self.outer
    }

    /// The title (`text.pieTitleText`, or an inline label's group).
    pub(super) fn title(&self) -> &Paint {
        &self.title
    }

    /// A slice's percentage (`text.slice`), centred by its inline
    /// `text-anchor: middle`.
    pub(super) fn section(&self) -> Paint {
        self.section.clone().over(&Paint::of(&[("text-anchor", "middle")]))
    }

    /// A legend entry's text (`.legend text`, also the texts inside an
    /// inline label).
    pub(super) fn legend_text(&self) -> &Paint {
        &self.legend_text
    }

    /// The paint the rules give an element of an inline label (drawn by
    /// `output::svg_text`), under its inline styles: `legend` says whether
    /// the label is a legend entry's.
    pub(super) fn label_rules(&self, dom: &crate::output::dom::Dom, node: crate::output::dom::NodeId, legend: bool) -> Option<Paint> {
        match dom.tag(node) {
            Some("text") if legend => Some(self.legend_text.clone()),
            // `svg{font-family:${fontFamily};font-size:${fontSize};}`
            Some("svg") => Some(self.nested_svg.clone()),
            _ => None,
        }
    }
}
