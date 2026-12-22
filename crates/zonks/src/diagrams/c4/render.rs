//! Mermaid's C4 renderer (`c4Renderer.ts`, `svgDraw.ts`): its own grid
//! layout of boundaries and elements, elements drawn through the shared
//! shapes (`buildC4Node`, `c4LabelHelper`), relationships as lines and
//! quadratic curves.
use super::db::{C4Db, Children, Key};
use crate::diagrams::graph::measure::{Measure, Outline};
use crate::output::dom::{Dom, num};
use crate::text::fonts::FontBook;
use anyhow::{Context, Result};
use serde_json::Value;

mod boundaries;
mod defs;
mod legend;
mod paint;
mod rels;
mod shapes;

/// The `c4` configuration the renderer reads.
struct Conf<'a> {
    diagram_margin_x: f64,
    diagram_margin_y: f64,
    shape_margin: f64,
    shape_padding: f64,
    width: f64,
    /// The elements' wrap width when zonks' default applies (neither
    /// `c4.width` nor `c4.c4ShapePadding` set).
    wrap_width: Option<f64>,
    next_line_padding_x: f64,
    wrap: bool,
    use_max_width: bool,
    /// `textPlacement` is `"old"`: texts are drawn `byText`.
    text_by_text: bool,
    /// The boundaries' fonts: label (`boundary`, 2 larger, bold), `[type]`
    /// (`boundary`) and description (`boundary`, 2 smaller).
    boundary: std::rc::Rc<[Font; 3]>,
    message: Font,
    /// The resolved `c4` section, read through [`Conf::c4`].
    c4: &'a Value,
    /// The user's `c4` section.
    user_c4: &'a Value,
    /// The native theme's variables, which colour the element types the
    /// user leaves unset.
    theme: Option<&'a Value>,
}

#[derive(Clone, Debug)]
struct Font {
    family: String,
    size: f64,
    weight: String,
    /// The size as a CSS length (`{size}px`).
    px: String,
}

impl Font {
    fn new(family: String, size: f64, weight: String) -> Self {
        let px = format!("{}px", num(size));
        Self { family, size, weight, px }
    }

    fn weight_number(&self) -> u16 {
        css_weight(&self.weight)
    }
}

/// A CSS font weight as a number; an unreadable one is normal (400).
fn css_weight(w: &str) -> u16 {
    match w {
        "bold" => 700,
        other => other.parse::<u16>().ok().filter(|w| (1..=1000).contains(w)).unwrap_or(400),
    }
}

/// A configuration value as `String(value)`.
fn js_string(v: &Value) -> Option<String> {
    (v.is_string() || v.is_number()).then(|| crate::config::js::string(v))
}

impl<'a> Conf<'a> {
    fn new(cfg: &'a Value, user: &'a Value) -> Result<Self> {
        let c4 = &cfg["c4"];
        // A value of the wrong type falls back to its default.
        let number = |k: &str| crate::config::number_or_default(c4.get(k), &format!("c4.{k}"));
        // A negative size or margin draws as in Mermaid (degenerate shapes).
        let size = |k: &str| crate::config::warn_negative(number(k), &format!("c4.{k}"), "it is used as given, as in Mermaid");
        let default = |k: &str| crate::config::default_value(&format!("c4.{k}")).unwrap_or(&Value::Null);
        let font = |prefix: &str| -> Font {
            let family = format!("{prefix}FontFamily");
            let weight = format!("{prefix}FontWeight");
            Font::new(
                c4[&family].as_str().or(default(&family).as_str()).unwrap_or_default().to_owned(),
                size(&format!("{prefix}FontSize")),
                js_string(&c4[&weight]).or_else(|| js_string(default(&weight))).unwrap_or_default(),
            )
        };
        // `setConf`: `fontFamily`, `fontSize` and `fontWeight` of the c4
        // section replace the person, system and message fonts (only the
        // message font is the renderer's own; elements take theirs from
        // the stylesheet).
        let mut message = font("message");
        let truthy = crate::config::js::truthy;
        if let Some(family) = c4["fontFamily"].as_str().filter(|s| !s.is_empty()) {
            message.family = family.to_owned();
        }
        if let Some(size) = c4["fontSize"].as_f64().filter(|n| crate::config::js::number_truthy(*n)) {
            message.size = size;
        }
        if let Some(weight) = js_string(&c4["fontWeight"]).filter(|_| truthy(&c4["fontWeight"])) {
            message.weight = weight;
        }
        let message = Font::new(message.family, message.size, message.weight);
        let boundary = font("boundary");
        let boundary = [
            Font::new(boundary.family.clone(), boundary.size + 2.0, "bold".into()),
            Font::new(boundary.family.clone(), boundary.size - 2.0, boundary.weight.clone()),
            boundary,
        ];
        let [label, descr, kind] = boundary;
        Ok(Self {
            diagram_margin_x: size("diagramMarginX"),
            diagram_margin_y: size("diagramMarginY"),
            shape_margin: size("c4ShapeMargin"),
            shape_padding: size("c4ShapePadding"),
            width: size("width"),
            wrap_width: None,
            next_line_padding_x: number("nextLinePaddingX"),
            wrap: c4["wrap"].as_bool().unwrap_or(false),
            use_max_width: crate::config::js::truthy(&c4["useMaxWidth"]),
            text_by_text: c4["textPlacement"].as_str() == Some("old"),
            boundary: std::rc::Rc::new([label, kind, descr]),
            message,
            c4,
            user_c4: &user["c4"],
            theme: crate::theme::native_variables(cfg),
        })
    }

    /// The `c4` setting `key`: under a native theme, an element type's
    /// background or border colour the user leaves unset is the theme's
    /// (`primaryColor`, `secondaryColor` for external types,
    /// `primaryBorderColor`).
    fn c4(&self, key: &str) -> &'a Value {
        let value = &self.c4[key];
        let Some(theme) = self.theme else {
            return value;
        };
        if self.c4.get(key).is_none() || self.user_c4.get(key).is_some() {
            return value;
        }
        if key.ends_with("_bg_color") {
            &theme[if key.starts_with("external_") {
                "secondaryColor"
            } else {
                "primaryColor"
            }]
        } else if key.ends_with("_border_color") {
            &theme["primaryBorderColor"]
        } else {
            value
        }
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

/// A text's font (family, size bits, weight), wrap and width limit bits.
type TextKey = (String, u64, u16, bool, u64);

/// A boundary's label, `[type]` and description.
type BoundaryTexts = (Text, Option<Text>, Option<Text>);

struct Renderer<'a> {
    db: &'a C4Db,
    children: Children<'a>,
    conf: Conf<'a>,
    cfg: &'a Value,
    zonks: Option<&'a Value>,
    measure: Measure<'a>,
    book: &'a FontBook<'a>,
    /// The render's icon packs (label icons).
    icons: &'a crate::engine::IconPacks,
    dom: Dom,
    id: String,
    shape_geom: Vec<Option<Geom>>,
    /// Per element: the outline and size its `intersect` uses.
    shape_outline: Vec<Option<(Outline, f64, f64)>>,
    boundary_geom: Vec<Option<Geom>>,
    boundary_texts: Vec<Option<BoundaryTexts>>,
    /// [`Renderer::text`]'s measures by text, font, wrap and width limit.
    text_memo: std::cell::RefCell<rustc_hash::FxHashMap<String, Vec<(TextKey, Text)>>>,
    global_max_x: f64,
    global_max_y: f64,
    /// `marker path{…}`'s paint for the arrowheads (native themes).
    marker_path: Option<crate::output::paint::Paint>,
    /// The rules' paint, by what they select.
    paints: paint::Paints,
}

/// `draw(text, id, version, diagObj)`: the SVG document.
pub(crate) fn draw(
    db: &C4Db,
    id: &str,
    config: &crate::config::RenderConfig,
    theme: &crate::theme::stylesheet::families::c4::Theme,
    book: &FontBook,
    icons: &crate::engine::IconPacks,
    screen_width: f64,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let mut conf = Conf::new(cfg, &config.user)?;
    let explicit = config.explicit();
    if !explicit.contains("c4.width") && !explicit.contains("c4.c4ShapePadding") {
        conf.wrap_width = Some(crate::config::zonks_defaults::c4_wrap_width());
    }
    let zonks = conf.theme;
    let mut r = Renderer {
        db,
        children: Children::new(db),
        conf,
        cfg,
        zonks,
        measure: Measure {
            config: cfg,
            fonts: book,
            icons,
            merged_svg: true,
            mentions: None,
            overrides: Default::default(),
        },
        book,
        icons,
        dom: Dom::new("svg"),
        id: id.to_owned(),
        shape_geom: vec![None; db.shapes.len()],
        shape_outline: vec![None; db.shapes.len()],
        boundary_geom: vec![None; db.boundaries.len()],
        boundary_texts: vec![None; db.boundaries.len()],
        text_memo: Default::default(),
        global_max_x: 0.0,
        global_max_y: 0.0,
        marker_path: theme.marker_path.clone(),
        paints: paint::Paints::new(theme, crate::diagrams::document::scoped_without_default_id(id, cfg)),
    };
    let root = Dom::ROOT;
    crate::svg::common::id_attributes(id)?;
    if id != "id" {
        r.dom.attr(root, "id", id);
    }
    r.dom.attr(root, "width", "100%");
    r.dom.attr(root, "xmlns", "http://www.w3.org/2000/svg");
    r.dom.append(root, "g");
    r.insert_icons();
    let mut screen = Bounds::default();
    let (mx, my) = (r.conf.diagram_margin_x, r.conf.diagram_margin_y);
    screen.set_data(mx, mx, my, my);
    screen.width_limit = screen_width;
    r.global_max_x = mx;
    r.global_max_y = my;
    let top = r.children.boundaries_in(Key::Name("")).to_vec();
    r.draw_inside(&mut screen, &top)?;
    r.draw_rels()?;
    if let Some(beta) = db.beta.as_deref().filter(|b| !b.legend.is_empty()) {
        let x = screen.data.startx.context("bounds")?;
        r.draw_legend(&beta.legend, x)?;
    }
    let startx = screen.data.startx.context("bounds")?;
    let starty = screen.data.starty.context("bounds")?;
    let box_height = r.global_max_y - starty;
    let height = box_height + 2.0 * my;
    let box_width = r.global_max_x - startx;
    let width = box_width + 2.0 * mx;
    if !db.title.is_empty() {
        // In the diagram's font.
        let theme = &cfg["themeVariables"];
        let family = theme["fontFamily"].as_str().unwrap_or("sans-serif");
        let size = crate::diagrams::theme_px(theme, "fontSize", 16.0);
        let font = crate::text::inline::LabelFont::new(family, size);
        match crate::diagrams::label::label(book, icons, font, &db.title, Default::default())? {
            Some(label) => {
                let at = crate::text::inline::Placed {
                    x: box_width / 2.0 - 4.0 * mx,
                    y: starty + my,
                    color: theme["textColor"].as_str(),
                    ..Default::default()
                };
                let before = r.dom.children(root).len();
                crate::text::inline::append(&mut r.dom, root, &label, &at)?;
                for at in before..r.dom.children(root).len() {
                    let node = r.dom.children(root)[at];
                    r.paints.drawn(&mut r.dom, node);
                }
            }
            None => {
                let t = r.dom.append(root, "text");
                r.dom.text(t, &db.title);
                r.dom.attr_num(t, "x", box_width / 2.0 - 4.0 * mx);
                r.dom.attr_num(t, "y", starty + my);
            }
        }
    }
    // `configureSvgSize(diagram, height, width, useMaxWidth)`.
    if db.beta.as_deref().and_then(|b| b.use_max_width).unwrap_or(r.conf.use_max_width) {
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
    // `setA11yDiagramInfo`, `addSVGa11yTitleDescription`, as Mermaid 13 writes them.
    let kind = if db.beta.is_some() { "c4beta" } else { "c4" };
    let scoped = crate::diagrams::document::scoped_without_default_id(id, cfg);
    crate::output::paint::unreferenced_ids(&mut r.dom, id);
    let none = crate::output::paint::Paint::default();
    let class = if db.beta.is_some() {
        "mermaid mermaid-c4beta"
    } else {
        "mermaid mermaid-c4"
    };
    crate::diagrams::document::mermaid13_root(
        &mut r.dom,
        root,
        cfg,
        (id, class, kind),
        &db.acc_title,
        &db.acc_description,
        scoped.then_some(&none),
    )?;
    Ok(r.dom.document(root, true))
}
