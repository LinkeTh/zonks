//! Mermaid's XY chart (`xychart`, `xychart-beta`): its grammar (`parser.rs`),
//! `xychartDb.ts`, the `chartBuilder` (orchestrator, title, legend, axes,
//! plots) on d3's band and linear scales, and `xychartRenderer.ts`.
mod axis;
mod builder;
mod config;
pub(crate) mod db;
mod draw;
mod parser;

use crate::output::dom::{Dom, num};
use crate::text::fonts::FontBook;
use anyhow::{Context, Result, ensure};
use axis::Axis;
pub(crate) use axis::tick_spec;
use config::{ChartConfig, Theme, string};
use db::XyDb;
use serde_json::Value;
use zonks_num::math::max as js_max;

/// `TextDimensionCalculatorWithFont.getMaxDimension(texts, fontSize)`:
/// each text a `<tspan>` in a hidden group at `fontSize`, its
/// `getBoundingClientRect()`, unscaled.
struct Measure<'a> {
    book: &'a FontBook<'a>,
    family: String,
}

#[derive(Clone, Copy, Default)]
struct Dimension {
    width: f64,
    height: f64,
}

impl Measure<'_> {
    fn max_dimension(&self, texts: &[String], size: f64) -> Result<Dimension> {
        let font = self.book.font_or_standard(&self.family, 400, false, size)?;
        let mut d = Dimension::default();
        for t in texts {
            // `updateTextContentAndStyles`: `decodeHTMLEntities` (`&amp;`,
            // `&lt;`, `&gt;`), then the placeholders decoded as shown.
            let t = &crate::text::sanitize::text_value(&crate::diagrams::graph::measure::decode_html_entities(t));
            // An empty tspan has an empty box.
            if t.chars().all(crate::parse::js_space) {
                continue;
            }
            // The tspan's baseline: `y="0.9em"` plus `dy="1em"`.
            let baseline = 1.9 * size;
            let b = crate::text::measure::svg_text_box_at(self.book, &[(font, t.clone())], baseline)?;
            // `getBoundingClientRect()`: the box's extent.
            d.width = js_max(d.width, b.width);
            d.height = js_max(d.height, b.height);
        }
        Ok(d)
    }
}

#[derive(Clone, Copy, Default, Debug)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Position {
    Left,
    Bottom,
    Top,
}

/// A drawable text (`TextElem`).
struct TextElem {
    text: String,
    x: f64,
    y: f64,
    fill: String,
    font_size: f64,
    rotation: f64,
    /// `verticalPos`: `top` or `middle`.
    top: bool,
    /// `horizontalPos`: `left`, `center` or `right`.
    anchor: &'static str,
}

struct PathElem {
    path: String,
    stroke_fill: String,
    stroke_width: f64,
}

#[derive(Clone)]
struct RectElem {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    fill: String,
    stroke_fill: String,
    stroke_width: f64,
}

enum Shapes {
    Text(Vec<TextElem>),
    Path(Vec<PathElem>),
    Rect(Vec<RectElem>),
}

/// `DrawableElem`.
struct Drawable {
    groups: Vec<String>,
    shapes: Shapes,
}

impl Drawable {
    fn new(groups: &[&str], shapes: Shapes) -> Self {
        Self {
            groups: groups.iter().map(|g| (*g).to_owned()).collect(),
            shapes,
        }
    }
}

/// The database of an XY chart source.
pub(crate) fn parse_db_with<'c>(code: &crate::config::Preprocessed, cfg: &'c Value) -> Result<XyDb<'c>> {
    let xc = &cfg["xyChart"];
    let tc = &cfg["themeVariables"]["xyChart"];
    let horizontal = xc.get("chartOrientation").and_then(Value::as_str) == Some("horizontal");
    let mut db = XyDb::new(cfg, horizontal, &string(tc, "plotColorPalette")?);
    // `Diagram.fromText`: the frontmatter title before parsing.
    if let Some(t) = &code.title {
        db.set_diagram_title(t).map_err(anyhow::Error::msg)?;
    }
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    db.check()?;
    let xc = &cfg["xyChart"];
    let tc = &cfg["themeVariables"]["xyChart"];
    let chart = ChartConfig::from_config(xc)?;
    // Text is measured unscaled at any chart size (there is no page whose
    // width would scale the SVG); a chart needs a positive, finite size.
    ensure!(
        chart.width.is_finite() && chart.width > 0.0 && chart.height.is_finite() && chart.height > 0.0,
        "XY charts without a positive size are not implemented"
    );
    let mut theme = Theme::from_config(tc)?;
    // Inside bars, native palettes pair their series fills with a contrasting label.
    if chart.show_data_label
        && !chart.show_data_label_outside_bar
        && config.user["themeVariables"]["xyChart"].get("dataLabelColor").is_none()
        && let Some(color) = crate::theme::native_variables(cfg).and_then(|v| v["cScaleLabel0"].as_str())
    {
        theme.data_label_color = color.to_owned();
    }
    let measure = Measure {
        book: fonts.book()?,
        family: cfg["themeVariables"]["fontFamily"]
            .as_str()
            .context("themeVariables.fontFamily")?
            .to_owned(),
    };
    let m = &measure;
    let mut x_axis = Axis::new(&db.x_axis, &chart.x_axis, theme.x_axis.clone());
    let mut y_axis = Axis::new(&db.y_axis, &chart.y_axis, theme.y_axis.clone());
    let (layout, plot) = builder::calculate_space(&db, &chart, m, &mut x_axis, &mut y_axis)?;
    let drawables = builder::drawables(&db, &chart, &theme, m, &layout, plot, &x_axis, &y_axis)?;
    // `draw`.
    let mut dom = crate::diagrams::document::svg_root(id, &config.stylesheet(id)?)?;
    let root = Dom::ROOT;
    let main = dom.append(root, "g");
    dom.attr(main, "class", "main");
    let background = dom.append(main, "rect");
    dom.attr_num(background, "width", chart.width);
    dom.attr_num(background, "height", chart.height);
    dom.attr(background, "class", "background");
    // `configureSvgSize(svg, height, width, true)`.
    dom.attr(root, "style", format!("max-width: {}px;", num(chart.width)));
    dom.attr(root, "viewBox", format!("0 0 {} {}", num(chart.width), num(chart.height)));
    dom.attr(background, "fill", theme.background_color.clone());
    let tmp = dom.append(root, "g");
    dom.attr(tmp, "class", "mermaid-tmp-group");
    let label_data: Vec<f64> = db.plots[0].data.iter().map(|d| d.1).collect();
    draw::draw_elements(&mut dom, main, &drawables, &label_data, &chart, &theme, db.horizontal)?;
    // `setA11yDiagramInfo`, `addSVGa11yTitleDescription`.
    crate::diagrams::document::a11y(&mut dom, root, id, "xychart", &db.acc_title, &db.acc_description);
    Ok(crate::diagrams::document::finish(&dom, root))
}

#[cfg(test)]
mod tests {
    #[test]
    fn measured_text_decodes_html_entities_like_update_text_content() {
        let set = crate::fonts::default();
        let book = set.book().unwrap();
        let m = super::Measure {
            book: &book,
            family: "sans-serif".into(),
        };
        let width = |t: &str| m.max_dimension(&[t.to_owned()], 16.0).unwrap().width;
        // `&amp;` measures as `&` (Mermaid draws it as written); `&nbsp;` stays text.
        assert_eq!(width("R&amp;D"), width("R&D"));
        assert!(width("&nbsp;") > width("\u{a0}"));
    }

    /// The SVG of a chart and the markup of the group with the given class (up to its closing tag).
    fn group(svg: &str, class: &str) -> String {
        let start = svg.find(&format!("class=\"{class}\"")).unwrap_or_else(|| panic!("no {class} in {svg}"));
        let end = svg[start..].find("</g>").unwrap();
        svg[start..start + end].to_owned()
    }

    #[test]
    fn plots_shorter_or_longer_than_the_categories_draw_their_given_values() {
        // `categories.map((c, i) => [c, data[i]])`: missing values are not drawn; extra values are cut off.
        let svg = crate::render("xychart\n x-axis [a, b, c]\n bar [1, 2]\n line [3]\n bar [1, 2, 3, 4]\n line [4, 5]", "x").unwrap();
        assert_eq!(group(&svg, "bar-plot-0").matches("<rect").count(), 2);
        assert_eq!(group(&svg, "bar-plot-2").matches("<rect").count(), 3);
        assert!(!svg.contains("NaN"));
        // A line of one point has no segment: `M x,y` alone.
        let one = group(&svg, "line-plot-1");
        assert!(one.contains("d=\"M") && !one.contains('L'), "{one}");
        let two = group(&svg, "line-plot-3");
        assert_eq!(two.matches('L').count(), 1, "{two}");
    }

    #[test]
    fn bars_without_a_first_plot_value_draw_without_a_data_label() {
        let src = "%%{init: {\"xyChart\": {\"showDataLabel\": true}}}%%\nxychart\n x-axis [a, b, c]\n bar [1]\n bar [2, 3, 4]";
        let svg = crate::render(src, "x").unwrap();
        // `labelData` is the first plot's values, for every bar plot.
        assert_eq!(group(&svg, "bar-plot-0").matches("<text").count(), 1);
        let second = group(&svg, "bar-plot-1");
        assert_eq!(second.matches("<rect").count(), 3);
        assert_eq!(second.matches("<text").count(), 1);
        assert!(second.contains(">1</text>"), "{second}");
    }

    #[test]
    fn numeric_x_axes_spread_any_number_of_values() {
        let svg = crate::render("xychart\n x-axis 0 --> 10\n bar [1, 2]\n bar [1, 2, 3, 4, 5]", "x").unwrap();
        assert_eq!(group(&svg, "bar-plot-0").matches("<rect").count(), 2);
        assert_eq!(group(&svg, "bar-plot-1").matches("<rect").count(), 5);
    }
}
