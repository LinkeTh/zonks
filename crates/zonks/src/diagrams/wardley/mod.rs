//! Mermaid's Wardley map (`diagrams/wardley`): the grammar (`parser.rs`)
//! through `wardleyParser.ts`'s `populateDb` (`db.rs`) into
//! `WardleyBuilder`, drawn as `wardleyRenderer.ts` does.
mod components;
mod db;
mod draw;
mod parser;

use crate::output::dom::{Dom, NodeId, num};
use anyhow::{Context, Result, bail};
use components::{draw_links, draw_nodes, draw_pipelines, draw_trends};
use draw::{draw_accelerators, draw_annotations, draw_axes, draw_background, draw_grid, draw_markers, draw_notes, draw_stages};
use serde_json::Value;

#[derive(Clone, Default)]
struct WNode {
    id: String,
    label: String,
    x: Option<f64>,
    y: Option<f64>,
    class_name: Option<String>,
    label_offset_x: Option<f64>,
    label_offset_y: Option<f64>,
    inertia: Option<bool>,
    source_strategy: Option<String>,
    is_pipeline_parent: bool,
    /// `inPipeline` (the renderer does not read it).
    in_pipeline: bool,
}

struct WLink {
    source: String,
    target: String,
    dashed: bool,
    label: Option<String>,
    flow: Option<&'static str>,
}

struct Pipeline {
    node_id: String,
    component_ids: Vec<String>,
}

struct Annotation {
    number: f64,
    coordinates: Vec<(f64, f64)>,
    text: Option<String>,
}

/// `WardleyBuilder` (maps in insertion order).
#[derive(Default)]
struct Builder {
    nodes: Vec<WNode>,
    links: Vec<WLink>,
    /// `(nodeId, targetX, targetY)`.
    trends: Vec<(String, f64, f64)>,
    pipelines: Vec<Pipeline>,
    annotations: Vec<Annotation>,
    /// `(text, x, y)`.
    notes: Vec<(String, f64, f64)>,
    accelerators: Vec<(String, f64, f64)>,
    deaccelerators: Vec<(String, f64, f64)>,
    annotations_box: Option<(f64, f64)>,
    stages: Option<Vec<String>>,
    stage_boundaries: Option<Vec<f64>>,
    size: Option<(f64, f64)>,
}

impl Builder {
    fn node(&self, id: &str) -> Option<&WNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// `addNode`: merged into an existing node (its map position kept);
    /// the node's own keys (even undefined) replace the existing ones but
    /// `className` and the label offsets fall back to them.
    fn add_node(&mut self, n: WNode) {
        match self.nodes.iter_mut().find(|e| e.id == n.id) {
            Some(e) => {
                let merged = WNode {
                    class_name: n.class_name.clone().or(e.class_name.take()),
                    label_offset_x: n.label_offset_x.or(e.label_offset_x),
                    label_offset_y: n.label_offset_y.or(e.label_offset_y),
                    is_pipeline_parent: e.is_pipeline_parent,
                    in_pipeline: e.in_pipeline,
                    ..n
                };
                *e = merged;
            }
            None => self.nodes.push(n),
        }
    }

    /// `resolveNodeId`: the ID, else the first node labelled `name`.
    fn resolve(&self, name: &str) -> String {
        if self.node(name).is_some() {
            return name.to_owned();
        }
        self.nodes
            .iter()
            .find(|n| n.label == name)
            .map_or_else(|| name.to_owned(), |n| n.id.clone())
    }
}

fn attrs(dom: &mut Dom, node: NodeId, list: &[(&str, String)]) {
    for (k, v) in list {
        dom.attr(node, k, v.as_str());
    }
}

/// `getConfigValues`: the `wardley-beta` options.
#[derive(Clone, Copy)]
struct Config {
    padding: f64,
    node_radius: f64,
    node_label_offset: f64,
    axis_font_size: f64,
    label_font_size: f64,
    show_grid: bool,
    use_max_width: bool,
    width: f64,
    height: f64,
}

impl Config {
    /// Reads `wardley-beta`; the map's own `size` replaces width and height.
    fn from_config(wc: &Value, size: Option<(f64, f64)>) -> Result<Self> {
        let n = |key: &str, default: f64| -> Result<f64> {
            match wc.get(key) {
                None | Some(Value::Null) => Ok(default),
                Some(Value::Number(v)) => v.as_f64().context("number"),
                Some(other) => bail!("non-numeric wardley-beta.{key} {other} is not implemented"),
            }
        };
        let padding = n("padding", 48.0)?;
        let node_radius = n("nodeRadius", 6.0)?;
        let node_label_offset = n("nodeLabelOffset", 8.0)?;
        let axis_font_size = n("axisFontSize", 12.0)?;
        let label_font_size = n("labelFontSize", 10.0)?;
        let truthy = |key: &str, default: bool| match wc.get(key) {
            None | Some(Value::Null) => default,
            Some(v) => crate::config::js::truthy(v),
        };
        let show_grid = truthy("showGrid", false);
        let use_max_width = truthy("useMaxWidth", true);
        let (width, height) = match size {
            Some(s) => s,
            None => (n("width", 900.0)?, n("height", 600.0)?),
        };
        Ok(Self {
            padding,
            node_radius,
            node_label_offset,
            axis_font_size,
            label_font_size,
            show_grid,
            use_max_width,
            width,
            height,
        })
    }

    fn chart_w(&self) -> f64 {
        self.width - self.padding * 2.0
    }

    fn chart_h(&self) -> f64 {
        self.height - self.padding * 2.0
    }

    /// The side of a pipeline parent's square.
    fn square(&self) -> f64 {
        self.node_radius * 1.6
    }

    /// The x of an evolution percentage.
    fn px(&self, v: f64) -> f64 {
        self.padding + (v / 100.0) * self.chart_w()
    }

    /// The y of a visibility percentage.
    fn py(&self, v: f64) -> f64 {
        self.height - self.padding - (v / 100.0) * self.chart_h()
    }
}

/// `getTheme`: `themeVariables.wardley` with its fallbacks.
struct Theme {
    background: String,
    axis_color: String,
    axis_text: String,
    grid_color: String,
    component_fill: String,
    component_stroke: String,
    component_label: String,
    link_stroke: String,
    evolution_stroke: String,
}

impl Theme {
    fn from_config(tv: &Value) -> Result<Self> {
        let pick = |key: &str, fallbacks: &[&str], default: &str| -> Result<String> {
            let mut candidates = vec![&tv["wardley"][key]];
            candidates.extend(fallbacks.iter().map(|k| &tv[*k]));
            for c in candidates {
                match c {
                    Value::Null => continue,
                    Value::String(s) => return Ok(s.clone()),
                    Value::Number(v) => return Ok(num(v.as_f64().context("number")?)),
                    other => bail!("unsupported wardley theme value {other}"),
                }
            }
            Ok(default.to_owned())
        };
        Ok(Self {
            background: pick("backgroundColor", &["background"], "#fff")?,
            axis_color: pick("axisColor", &[], "#000")?,
            axis_text: pick("axisTextColor", &["primaryTextColor"], "#222")?,
            grid_color: pick("gridColor", &[], "rgba(100, 100, 100, 0.2)")?,
            component_fill: pick("componentFill", &[], "#fff")?,
            component_stroke: pick("componentStroke", &[], "#000")?,
            component_label: pick("componentLabelColor", &["primaryTextColor"], "#222")?,
            link_stroke: pick("linkStroke", &[], "#000")?,
            evolution_stroke: pick("evolutionStroke", &[], "#dc3545")?,
        })
    }
}

/// What the drawing steps share.
struct Ctx<'a> {
    id: &'a str,
    title: &'a str,
    data: &'a Builder,
    conf: Config,
    theme: Theme,
    native_canvas: Option<&'a str>,
}

impl Ctx<'_> {
    /// The index of the node `id`.
    fn index(&self, id: &str) -> Option<usize> {
        self.data.nodes.iter().position(|n| n.id == id)
    }
}

pub(crate) fn render(source: &str, id: &str, config: &crate::config::RenderConfig, fonts: &crate::fonts::RenderFonts) -> Result<String> {
    let cfg = &config.resolved.config;
    let (common, data) = db::parse_db_with(&*config.code_for(source)?, cfg)?;

    let conf = Config::from_config(&cfg["wardley-beta"], data.size)?;
    let theme = Theme::from_config(&cfg["themeVariables"])?;
    let ctx = Ctx {
        id,
        title: &common.title,
        data: &data,
        conf,
        theme,
        native_canvas: crate::theme::native_variables(cfg).and_then(|v| v["background"].as_str()),
    };
    let Config {
        width,
        height,
        use_max_width,
        ..
    } = conf;

    let mut dom = Dom::new("svg");
    let svg = Dom::ROOT;
    crate::svg::common::id_attributes(id)?;
    dom.attr(svg, "id", id);
    dom.attr(svg, "width", "100%");
    dom.attr(svg, "xmlns", "http://www.w3.org/2000/svg");
    // `svg.selectAll('*').remove()` drops the style and the empty group.
    crate::diagrams::document::configure_size(&mut dom, svg, use_max_width, width, height);
    dom.attr(svg, "viewBox", format!("0 0 {} {}", num(width), num(height)));
    let root = dom.append(svg, "g");
    dom.attr(root, "class", "wardley-map");
    draw_markers(&mut dom, svg, &ctx);
    draw_background(&mut dom, root, &ctx);
    draw_axes(&mut dom, root, &ctx);
    draw_stages(&mut dom, root, &ctx);
    if ctx.conf.show_grid {
        draw_grid(&mut dom, root, &ctx);
    }
    let pos = draw_pipelines(&mut dom, root, &ctx);
    draw_links(&mut dom, root, &ctx, &pos)?;
    draw_trends(&mut dom, root, &ctx, &pos);
    draw_nodes(&mut dom, root, &ctx, &pos);
    if !ctx.data.annotations.is_empty() {
        draw_annotations(&mut dom, root, &ctx, fonts)?;
    }
    if !ctx.data.notes.is_empty() {
        draw_notes(&mut dom, root, &ctx);
    }
    draw_accelerators(&mut dom, root, &ctx);
    crate::diagrams::document::a11y(&mut dom, svg, id, "wardley", &common.acc_title, &common.acc_description);
    Ok(crate::diagrams::document::finish(&dom, svg))
}
