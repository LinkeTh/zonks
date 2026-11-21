//! Mermaid's C4 renderer (`c4Renderer.ts`, `svgDraw.ts`): its own grid
//! layout of boundaries and elements, elements drawn through the shared
//! shapes (`buildC4Node`, `c4LabelHelper`), relationships as lines and
//! quadratic curves.
use super::db::C4Db;
use crate::diagrams::graph::measure::{Measure, Outline};
use crate::output::dom::{Dom, num};
use crate::text::fonts::FontBook;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

mod boundaries;
mod defs;
mod rels;
mod shapes;

/// The `c4` configuration the renderer reads.
struct Conf {
    diagram_margin_x: f64,
    diagram_margin_y: f64,
    shape_margin: f64,
    shape_padding: f64,
    width: f64,
    next_line_padding_x: f64,
    wrap: bool,
    use_max_width: bool,
    boundary: Font,
    message: Font,
    c4: Value,
}

#[derive(Clone, Debug)]
struct Font {
    family: String,
    size: f64,
    weight: String,
}

impl Font {
    fn weight_number(&self) -> Result<u16> {
        css_weight(&self.weight)
    }
}

fn css_weight(w: &str) -> Result<u16> {
    match w {
        "normal" => Ok(400),
        "bold" => Ok(700),
        other => other
            .parse::<u16>()
            .ok()
            .filter(|w| (1..=1000).contains(w))
            .with_context(|| format!("C4 font weight {other} is not implemented")),
    }
}

/// A configuration value as `String(value)`.
fn js_string(v: &Value) -> Option<String> {
    (v.is_string() || v.is_number()).then(|| crate::config::js::string(v))
}

impl Conf {
    fn new(cfg: &Value) -> Result<Self> {
        let c4 = &cfg["c4"];
        let number = |k: &str| c4[k].as_f64().with_context(|| format!("numeric c4.{k} required"));
        let font = |prefix: &str| -> Result<Font> {
            Ok(Font {
                family: c4[format!("{prefix}FontFamily")]
                    .as_str()
                    .with_context(|| format!("c4.{prefix}FontFamily"))?
                    .to_owned(),
                size: number(&format!("{prefix}FontSize"))?,
                weight: js_string(&c4[format!("{prefix}FontWeight")]).with_context(|| format!("c4.{prefix}FontWeight"))?,
            })
        };
        ensure!(
            c4.get("textPlacement").is_none_or(|v| v.as_str() == Some("tspan")),
            "C4 text placements other than tspan are not implemented"
        );
        // `setConf`: `fontFamily`, `fontSize` and `fontWeight` of the c4
        // section replace the person, system and message fonts (only the
        // message font is the renderer's own; elements take theirs from
        // the stylesheet).
        let mut message = font("message")?;
        let truthy = crate::config::js::truthy;
        if truthy(&c4["fontFamily"]) {
            message.family = c4["fontFamily"].as_str().context("string c4.fontFamily required")?.to_owned();
        }
        if truthy(&c4["fontSize"]) {
            message.size = c4["fontSize"].as_f64().context("numeric c4.fontSize required")?;
        }
        if truthy(&c4["fontWeight"]) {
            message.weight = js_string(&c4["fontWeight"]).context("c4.fontWeight")?;
        }
        Ok(Self {
            diagram_margin_x: number("diagramMarginX")?,
            diagram_margin_y: number("diagramMarginY")?,
            shape_margin: number("c4ShapeMargin")?,
            shape_padding: number("c4ShapePadding")?,
            width: number("width")?,
            next_line_padding_x: number("nextLinePaddingX")?,
            wrap: c4["wrap"].as_bool().unwrap_or(false),
            use_max_width: crate::config::js::truthy(&c4["useMaxWidth"]),
            boundary: font("boundary")?,
            message,
            c4: c4.clone(),
        })
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Data {
    startx: Option<f64>,
    stopx: Option<f64>,
    starty: Option<f64>,
    stopy: Option<f64>,
}

/// `class Bounds`.
#[derive(Clone, Debug, Default)]
struct Bounds {
    data: Data,
    width_limit: f64,
    next: Data,
    cnt: i64,
}

fn update(v: &mut Option<f64>, val: f64, f: fn(f64, f64) -> f64) {
    *v = Some(match *v {
        None => val,
        Some(old) => f(val, old),
    });
}

impl Bounds {
    fn set_data(&mut self, startx: f64, stopx: f64, starty: f64, stopy: f64) {
        self.data.startx = Some(startx);
        self.next.startx = Some(startx);
        self.data.stopx = Some(stopx);
        self.next.stopx = Some(stopx);
        self.data.starty = Some(starty);
        self.next.starty = Some(starty);
        self.data.stopy = Some(stopy);
        self.next.stopy = Some(stopy);
    }
}

/// An element's grid geometry (`c4Shape.x/y/width/height/margin`).
#[derive(Clone, Copy, Debug, Default)]
struct Geom {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// A measured text (`calcC4ShapeTextWH`) and its `Y`.
#[derive(Clone, Debug, Default)]
struct Text {
    text: String,
    width: f64,
    height: f64,
    y: f64,
}

/// A boundary's label, `[type]` and description.
type BoundaryTexts = (Text, Option<Text>, Option<Text>);

struct Renderer<'a> {
    db: &'a C4Db,
    conf: Conf,
    cfg: &'a Value,
    zonks: Option<&'a Value>,
    measure: Measure<'a>,
    book: &'a FontBook<'a>,
    dom: Dom,
    id: String,
    shape_geom: Vec<Option<Geom>>,
    /// Per element: the outline and size its `intersect` uses.
    shape_outline: Vec<Option<(Outline, f64, f64)>>,
    boundary_geom: Vec<Option<Geom>>,
    boundary_texts: Vec<Option<BoundaryTexts>>,
    global_max_x: f64,
    global_max_y: f64,
}

/// `draw(text, id, version, diagObj)`: the SVG document.
pub(crate) fn draw(
    db: &C4Db,
    id: &str,
    config: &crate::config::RenderConfig,
    stylesheet: &str,
    book: &FontBook,
    screen_width: f64,
) -> Result<String> {
    let cfg = &config.resolved.config;
    let mut conf = Conf::new(cfg)?;
    let zonks = crate::theme::native_variables(cfg);
    if let Some(theme) = zonks
        && let Some(c4) = conf.c4.as_object_mut()
    {
        for (key, value) in c4 {
            if config.user["c4"].get(key).is_none() {
                if key.ends_with("_bg_color") {
                    *value = theme[if key.starts_with("external_") {
                        "secondaryColor"
                    } else {
                        "primaryColor"
                    }]
                    .clone();
                } else if key.ends_with("_border_color") {
                    *value = theme["primaryBorderColor"].clone();
                }
            }
        }
    }
    let mut r = Renderer {
        db,
        conf,
        cfg,
        zonks,
        measure: Measure {
            config: cfg,
            fonts: book,
            icons: &crate::engine::NO_ICON_PACKS,
            merged_svg: true,
            stylesheet: None,
        },
        book,
        dom: Dom::new("svg"),
        id: id.to_owned(),
        shape_geom: vec![None; db.shapes.len()],
        shape_outline: vec![None; db.shapes.len()],
        boundary_geom: vec![None; db.boundaries.len()],
        boundary_texts: vec![None; db.boundaries.len()],
        global_max_x: 0.0,
        global_max_y: 0.0,
    };
    let root = Dom::ROOT;
    crate::svg::common::id_attributes(id)?;
    if id != "id" {
        r.dom.attr(root, "id", id);
    }
    r.dom.attr(root, "width", "100%");
    r.dom.attr(root, "xmlns", "http://www.w3.org/2000/svg");
    let style = r.dom.append(root, "style");
    r.dom.text(style, stylesheet);
    r.dom.append(root, "g");
    r.insert_icons();
    let mut screen = Bounds::default();
    let (mx, my) = (r.conf.diagram_margin_x, r.conf.diagram_margin_y);
    screen.set_data(mx, mx, my, my);
    screen.width_limit = screen_width;
    r.global_max_x = mx;
    r.global_max_y = my;
    let top = db.boundaries_in("");
    r.draw_inside(&mut screen, &top)?;
    r.insert_markers()?;
    r.draw_rels()?;
    let startx = screen.data.startx.context("bounds")?;
    let starty = screen.data.starty.context("bounds")?;
    let box_height = r.global_max_y - starty;
    let height = box_height + 2.0 * my;
    let box_width = r.global_max_x - startx;
    let width = box_width + 2.0 * mx;
    if !db.title.is_empty() {
        let t = r.dom.append(root, "text");
        r.dom.text(t, &db.title);
        r.dom.attr_num(t, "x", box_width / 2.0 - 4.0 * mx);
        r.dom.attr_num(t, "y", starty + my);
    }
    // `configureSvgSize(diagram, height, width, useMaxWidth)`.
    if r.conf.use_max_width {
        r.dom.attr(root, "width", "100%");
        r.dom.attr(root, "style", format!("max-width: {}px;", num(width)));
    } else {
        r.dom.attr_num(root, "height", height);
        r.dom.attr_num(root, "width", width);
    }
    let extra = if db.title.is_empty() { 0.0 } else { 60.0 };
    r.dom.attr(
        root,
        "viewBox",
        format!("{} -{} {} {}", num(startx - mx), num(my + extra), num(width), num(height + extra)),
    );
    // `setA11yDiagramInfo`, `addSVGa11yTitleDescription`.
    r.dom.attr(root, "role", "graphics-document document");
    r.dom.attr(root, "aria-roledescription", "c4");
    if !db.acc_description.is_empty() {
        r.dom.attr(root, "aria-describedby", format!("chart-desc-{id}"));
        let desc = r.dom.insert_first(root, "desc");
        r.dom.attr(desc, "id", format!("chart-desc-{id}"));
        r.dom.text(desc, &db.acc_description);
    }
    let mut out = String::new();
    r.dom.serialize(root, &mut out);
    Ok(out)
}
