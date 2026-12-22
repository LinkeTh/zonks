//! Mermaid's XY chart (`xychart`, `xychart-beta`): its grammar (`parser.rs`),
//! `xychartDb.ts`, the `chartBuilder` (orchestrator, title, legend, axes,
//! plots) on d3's band and linear scales, and `xychartRenderer.ts`.
mod axis;
mod builder;
mod config;
pub(crate) mod db;
mod draw;
mod parser;

use crate::diagrams::label::{Reader, characters};
use crate::output::dom::{Dom, num};
use crate::svg::Bounds;
use crate::text::fonts::FontBook;
use anyhow::{Context, Result, ensure};
use axis::Axis;
pub(crate) use axis::tick_spec;
use config::{ChartConfig, Theme, palette};
use db::XyDb;
use serde_json::Value;
use zonks_num::math::max as js_max;

/// `TextDimensionCalculatorWithFont.getMaxDimension(texts, fontSize)`:
/// each text a `<tspan>` in a hidden group at `fontSize`, its
/// `getBoundingClientRect()`, unscaled.
struct Measure<'a> {
    book: &'a FontBook<'a>,
    family: String,
    icons: &'a crate::engine::IconPacks,
    /// How the labels are read.
    labels: Reader<'a>,
}

#[derive(Clone, Copy, Default)]
struct Dimension {
    width: f64,
    height: f64,
}

impl Measure<'_> {
    /// `text` laid out with its markup, formulas and icons at `size`;
    /// `None` for plain text and for numbers, which are values. Only a
    /// quoted text can hold backticks, so one in backticks is a Markdown
    /// string.
    fn boxed(&self, text: &str, size: f64) -> Result<Option<crate::output::svg_text::TextLabel>> {
        if text.parse::<f64>().is_ok() {
            return Ok(None);
        }
        let plain = characters(text);
        let mut text = self.labels.quoted(text)?;
        if text != plain.as_str() {
            text = text.laid_out();
        }
        let font = crate::text::inline::LabelFont::new(&self.family, size);
        crate::diagrams::label::label(self.book, self.icons, font, &text, Default::default())
    }

    /// The size a plain text line covers at `size` and its top relative to
    /// its `dominant-baseline`; `None` for one that draws nothing. Without
    /// the empty top of the line's box, which only accents reach: an axis
    /// label at the chart's edge passes it with nothing but that.
    fn line(&self, text: &str, size: f64, baseline: &str) -> Result<Option<((f64, f64), f64)>> {
        if !(size > 0.0 && size.is_finite()) || text.chars().all(crate::parse::js_space) {
            return Ok(None);
        }
        let font = self.book.font_or_standard(&self.family, 400, false, size)?;
        let b = crate::text::measure::svg_text_box_at(self.book, &[(font, text.to_owned())], 0.0)?;
        let shift = |baseline| crate::text::measure::dominant_baseline_shift(self.book, font, baseline);
        let empty = if text.is_ascii() { -b.y - shift("hanging")? } else { 0.0 };
        let top = match baseline {
            "text-before-edge" => 0.0,
            _ => b.y + shift(baseline)?,
        };
        Ok(Some(((b.width, b.height - empty), top + empty)))
    }

    fn max_dimension(&self, texts: &[String], size: f64) -> Result<Dimension> {
        let font = self.book.font_or_standard(&self.family, 400, false, size)?;
        let mut d = Dimension::default();
        for t in texts {
            if let Some(label) = self.boxed(t, size)? {
                d.width = js_max(d.width, label.width);
                d.height = js_max(d.height, label.height);
                continue;
            }
            let t = &characters(t);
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
    /// A bar plot's own values, its data labels (`showDataLabel`;
    /// Mermaid 13 D382, 12.4.1 labelled every bar plot and the legend
    /// markers with the first plot's values).
    labels: Option<Vec<f64>>,
}

impl Drawable {
    fn new(groups: &[&str], shapes: Shapes) -> Self {
        Self {
            groups: groups.iter().map(|g| (*g).to_owned()).collect(),
            shapes,
            labels: None,
        }
    }
}

/// The database of an XY chart source.
pub(crate) fn parse_db_with<'c>(code: &crate::config::Preprocessed, cfg: &'c Value) -> Result<XyDb<'c>> {
    let xc = &cfg["xyChart"];
    let tc = &cfg["themeVariables"]["xyChart"];
    let horizontal = xc.get("chartOrientation").and_then(Value::as_str) == Some("horizontal");
    let mut db = XyDb::new(cfg, horizontal, palette(tc)?);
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
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    db.check()?;
    let xc = &cfg["xyChart"];
    let chart = ChartConfig::from_config(xc)?;
    // Text is measured unscaled at any chart size (there is no page whose
    // width would scale the SVG); a chart needs a positive, finite size.
    ensure!(
        chart.width.is_finite() && chart.width > 0.0 && chart.height.is_finite() && chart.height > 0.0,
        "XY charts without a positive size are not implemented"
    );
    let mut theme = Theme::from_config(cfg)?;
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
        icons,
        labels: Reader::new(cfg, "xyChart"),
    };
    let m = &measure;
    let mut x_axis = Axis::new(&db.x_axis, &chart.x_axis, theme.x_axis.clone());
    let mut y_axis = Axis::new(&db.y_axis, &chart.y_axis, theme.y_axis.clone());
    let (layout, plot) = builder::calculate_space(&db, &chart, m, &mut x_axis, &mut y_axis)?;
    let drawables = builder::drawables(&db, &chart, &theme, m, &layout, plot, &x_axis, &y_axis)?;
    // `draw`.
    // Mermaid 13's structure, written here: the root's theme paint
    // (xychart has no rules of its own), no stylesheet.
    let mut dom = crate::diagrams::document::painted_root(id)?;
    let root = Dom::ROOT;
    let main = dom.append(root, "g");
    dom.attr(main, "class", "main");
    let background = dom.append(main, "rect");
    let tmp = dom.append(root, "g");
    dom.attr(tmp, "class", "mermaid-tmp-group");
    let Bounds { x, y, w, h } = draw::draw_elements(&mut dom, main, &drawables, &chart, &theme, db.horizontal, m)?;
    // The chart's size, grown to whole pixels on a side its text passes
    // (Mermaid 13; 12 clipped it).
    let (left, top) = (x.floor(), y.floor());
    let grown = |end: f64, chart: f64| if end > chart { end.ceil() } else { chart };
    let (width, height) = (grown(x + w, chart.width) - left, grown(y + h, chart.height) - top);
    if (left, top) != (0.0, 0.0) {
        dom.attr_num(background, "x", left);
        dom.attr_num(background, "y", top);
    }
    dom.attr_num(background, "width", width);
    dom.attr_num(background, "height", height);
    dom.attr(background, "class", "background");
    // `configureSvgSize(svg, height, width, true)`.
    dom.attr(root, "style", format!("max-width: {}px;", num(width)));
    dom.attr(root, "viewBox", format!("{} {} {} {}", num(left), num(top), num(width), num(height)));
    dom.attr(background, "fill", theme.background_color.clone());
    // `setA11yDiagramInfo`, `addSVGa11yTitleDescription`.
    crate::diagrams::document::mermaid13_root(
        &mut dom,
        root,
        cfg,
        (id, "mermaid mermaid-xychart", "xychart"),
        &db.acc_title,
        &db.acc_description,
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(dom.document(root, true))
}

#[cfg(test)]
mod tests {
    #[test]
    fn measured_text_reads_character_references() {
        let set = crate::fonts::default();
        let book = set.book().unwrap();
        let icons = crate::engine::IconPacks::new(Default::default());
        let config = serde_json::Value::Null;
        let m = super::Measure {
            book: &book,
            family: "sans-serif".into(),
            icons: &icons,
            labels: crate::diagrams::label::Reader::new(&config, "xyChart"),
        };
        let width = |t: &str| m.max_dimension(&[t.to_owned()], 16.0).unwrap().width;
        assert_eq!(width("R&amp;D"), width("R&D"));
        assert_eq!(width("a&nbsp;b"), width("a\u{a0}b"));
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
    fn each_bar_plot_is_labelled_with_its_own_values() {
        // Mermaid 13 (D382); 12.4.1 labelled every bar plot with the first plot's values.
        let src =
            "%%{init: {\"xyChart\": {\"showDataLabel\": true, \"showLegend\": true}}}%%\nxychart\n x-axis [a, b, c]\n bar p [1]\n bar q [2, 3, 4]";
        let svg = crate::render(src, "x").unwrap();
        assert_eq!(group(&svg, "bar-plot-0").matches("<text").count(), 1);
        let second = group(&svg, "bar-plot-1");
        assert_eq!(second.matches("<rect").count(), 3);
        assert_eq!(second.matches("<text").count(), 3);
        assert!(
            second.contains(">2</text>") && second.contains(">4</text>") && !second.contains(">1</text>"),
            "{second}"
        );
        // The legend markers take none.
        assert!(!group(&svg, "markers").contains("<text"), "{svg}");
    }

    #[test]
    fn charts_are_written_in_mermaid_13_structure() {
        let options = crate::Options {
            embed_fonts: false,
            ..Default::default()
        };
        let svg = crate::render_with("xychart\n accTitle: T\n title \"$$x$$\"\n x-axis [a]\n bar [1]", &options).unwrap();
        // The painters write the attributes: no stylesheet, Mermaid 13's root.
        assert!(!svg.contains("<style"), "{svg}");
        let root = &svg[..svg.find('>').unwrap()];
        for attribute in [
            r#"class="mermaid mermaid-xychart""#,
            r#"role="img""#,
            r##"fill="#333""##,
            r#"font-size="16px""#,
            r#"aria-labelledby="mermaid-title""#,
        ] {
            assert!(root.contains(attribute), "{root}");
        }
        assert!(svg.contains(r#"<title id="mermaid-title">T</title>"#), "{svg}");
        // A label's inline styles are attributes.
        assert!(!svg[svg.find('>').unwrap()..].contains(" style="), "{svg}");
    }

    /// The view box of an SVG and whether its background covers it.
    fn canvas(source: &str) -> [f64; 4] {
        let svg = crate::render(source, "x").unwrap();
        let attribute = |text: &str, name: &str| {
            let (_, rest) = text.split_once(&format!(" {name}=\"")).unwrap_or(("", "0\""));
            rest.split('"').next().unwrap().to_owned()
        };
        let view: Vec<f64> = attribute(&svg, "viewBox").split(' ').map(|n| n.parse().unwrap()).collect();
        let background = svg.split("<rect").nth(1).unwrap().split('>').next().unwrap();
        let covered = ["x", "y", "width", "height"].map(|name| attribute(background, name).parse::<f64>().unwrap());
        assert_eq!(view, covered, "{background}");
        covered
    }

    #[test]
    fn the_canvas_grows_to_text_past_the_chart() {
        let outside = "%%{init: {\"xyChart\": {\"showDataLabel\": true, \"showDataLabelOutsideBar\": true}}}%%\n";
        // Text inside the chart changes nothing.
        assert_eq!(canvas("xychart\n x-axis [a, b]\n bar [1, 2]"), [0.0, 0.0, 700.0, 500.0]);
        // The value beside the longest bar.
        let [x, y, width, height] = canvas(&format!(
            "{outside}xychart horizontal\n x-axis [a, b]\n y-axis 0 --> 110000\n bar [100000, 110000]"
        ));
        assert_eq!([x, y, height], [0.0, 0.0, 500.0]);
        assert!(width > 700.0, "{width}");
        // A turned axis title on a chart that is too low for it.
        let [x, y, width, height] =
            canvas("%%{init: {\"xyChart\": {\"width\": 1200, \"height\": 60}}}%%\nxychart\n y-axis \"Percentage (%)\" 0 --> 100\n line [10, 90]");
        assert_eq!([x, width], [0.0, 1200.0]);
        assert!(y < 0.0 && y + height > 60.0, "{y} {height}");
    }

    #[test]
    fn numeric_x_axes_spread_any_number_of_values() {
        let svg = crate::render("xychart\n x-axis 0 --> 10\n bar [1, 2]\n bar [1, 2, 3, 4, 5]", "x").unwrap();
        assert_eq!(group(&svg, "bar-plot-0").matches("<rect").count(), 2);
        assert_eq!(group(&svg, "bar-plot-1").matches("<rect").count(), 5);
    }
}
