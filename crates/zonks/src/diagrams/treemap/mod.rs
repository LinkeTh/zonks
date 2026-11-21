//! Mermaid's treemap diagram: `db.ts` (`parser.rs`: `populate`,
//! `buildHierarchy`, class definitions) and `renderer.ts` on
//! d3-hierarchy's squarified treemap and d3-format.
mod db;
mod draw;
mod layout;
mod parser;

use crate::config::js::number_truthy;
use crate::svg::Bounds as Rect;
use crate::svg::{common::number as n, escape as e};
use crate::text::d3_format::Format;
use anyhow::{Context, Result, bail, ensure};
use db::{class_defs, items};
use draw::Draw;
use layout::{hierarchy, layout};
use serde_json::Value;

const DEFAULT_INNER_PADDING: f64 = 10.0;
const SECTION_INNER_PADDING: f64 = 10.0;
const SECTION_HEADER_HEIGHT: f64 = 25.0;

/// A class definition (`addClass`).
struct Class {
    id: String,
    styles: Vec<String>,
    text_styles: Vec<String>,
}

/// A `TreemapNode` of `buildHierarchy`.
#[derive(Default)]
struct Item {
    name: String,
    value: Option<f64>,
    /// `None` for leaves, `Some` (possibly empty) for sections.
    children: Option<Vec<usize>>,
    class_selector: Option<String>,
    css: Vec<String>,
}

/// A d3-hierarchy node over an [`Item`] (`None`: the unnamed root).
struct HNode {
    item: Option<usize>,
    /// Only nodes with at least one child have children.
    children: Vec<usize>,
    parent: Option<usize>,
    depth: usize,
    value: f64,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(source: &str, id: &str, config: &crate::config::RenderConfig, fonts: &crate::fonts::RenderFonts) -> Result<String> {
    let cfg = &config.resolved.config;
    let db = parser::parse_db_with(&*config.code_for(source)?, cfg)?;
    for (field, text) in [
        ("title statements", &db.common.title),
        ("accTitle statements", &db.common.acc_title),
        ("accDescr statements", &db.common.acc_description),
    ] {
        ensure!(text.is_empty(), "treemap {field} are not implemented");
    }
    let classes = class_defs(&db)?;
    let (items, roots) = items(db.root)?;
    let mut h = hierarchy(&items, &roots);
    let Config {
        inner,
        width,
        height,
        show_values,
        use_max_width,
        diagram_padding,
    } = Config::new(&cfg["treemap"])?;
    layout(&mut h, width, height, inner);
    // Finite values can still overflow or underflow in the layout.
    ensure!(
        h.iter()
            .all(|n| n.value.is_finite() && [n.x0, n.y0, n.x1, n.y1].iter().all(|v| v.is_finite() && v.abs() <= 1e9)),
        "treemap values whose layout leaves the finite range are not implemented"
    );
    let format = ValueFormat::new(&cfg["treemap"])?;
    // `scaleOrdinal().range([...])` with implicit domains.
    let theme = &cfg["themeVariables"];
    let palette = |prefix: &str, transparent: bool| -> Result<Vec<String>> {
        let mut out = vec![];
        if transparent {
            out.push("transparent".to_owned());
        }
        for i in 0..12 {
            out.push(
                theme[format!("{prefix}{i}")]
                    .as_str()
                    .with_context(|| format!("themeVariables.{prefix}{i}"))?
                    .to_owned(),
            );
        }
        Ok(out)
    };
    let mut fill_scale = Ordinal {
        range: palette("cScale", true)?,
        domain: vec![],
    };
    let mut peer_scale = Ordinal {
        range: palette("cScalePeer", true)?,
        domain: vec![],
    };
    let mut label_scale = Ordinal {
        range: palette("cScaleLabel", false)?,
        domain: vec![],
    };
    let family = theme["fontFamily"].as_str().context("themeVariables.fontFamily")?.to_owned();
    let book = fonts.book()?;
    let draw = Draw {
        id,
        h: &h,
        items: &items,
        book,
        family: &family,
        show_values,
        format: &format,
    };
    let name = |i: usize| draw.name(i);
    // Breadth-first descendants and pre-order leaves.
    let mut breadth = vec![0];
    let mut at = 0;
    while at < breadth.len() {
        let i = breadth[at];
        breadth.extend(h[i].children.iter().copied());
        at += 1;
    }
    let branches: Vec<usize> = breadth.iter().copied().filter(|&i| !h[i].children.is_empty()).collect();
    let mut leaves = vec![];
    let mut walk = vec![0];
    while let Some(i) = walk.pop() {
        if h[i].children.is_empty() {
            leaves.push(i);
        } else {
            walk.extend(h[i].children.iter().rev());
        }
    }
    ensure!(!leaves.contains(&0), "treemaps without items are not implemented");
    let mut bounds: Option<Rect> = None;
    // Section attributes, each evaluated over all sections in turn.
    let fills: Vec<String> = branches.iter().map(|&i| fill_scale.get(name(i))).collect();
    let peers: Vec<String> = branches.iter().map(|&i| peer_scale.get(name(i))).collect();
    let section_labels: Vec<String> = branches
        .iter()
        .map(|&i| if h[i].depth == 0 { String::new() } else { label_scale.get(name(i)) })
        .collect();
    let mut body = String::from("<g transform=\"translate(0, 0)\" class=\"treemapContainer\">");
    body.push_str(&draw.sections(&branches, &fills, &peers, &section_labels, &mut bounds)?);
    let complex = leaves.len() > 20;
    let leaf_fills: Vec<String> = leaves.iter().map(|&i| fill_scale.get(name(h[i].parent.unwrap_or(i)))).collect();
    let leaf_labels: Vec<String> = leaves.iter().map(|&i| label_scale.get(name(i))).collect();
    draw.leaves(&mut body, &leaves, &leaf_fills, &leaf_labels, complex, &mut bounds)?;
    body.push_str("</g>");
    // `setupViewPortForSVG(svg, diagramPadding, 'flowchart', useMaxWidth)`.
    let b = bounds.context("treemaps without visible boxes are not implemented")?;
    let (vw, vh) = (b.w + diagram_padding * 2.0, b.h + diagram_padding * 2.0);
    let sizing = if use_max_width {
        format!("width=\"100%\" style=\"max-width: {}px;\"", n(vw))
    } else {
        format!("height=\"{}\" width=\"{}\"", n(vh), n(vw))
    };
    let class_defs: Vec<crate::theme::classes::ClassDef> = classes
        .iter()
        .map(|c| crate::theme::classes::ClassDef {
            id: c.id.clone(),
            styles: c.styles.clone(),
            text_styles: c.text_styles.clone(),
        })
        .collect();
    let stylesheet = config.resolved.stylesheet_with(id, &class_defs)?;
    let attrs = crate::svg::common::id_attributes(id)?;
    Ok(format!(
        "<svg{attrs} {sizing} xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" class=\"flowchart\" role=\"graphics-document document\" aria-roledescription=\"treemap\"><style>{}</style><g></g>{body}</svg>",
        n(b.x - diagram_padding),
        n(b.y - diagram_padding),
        n(vw),
        n(vh),
        e(&stylesheet)
    ))
}

/// `treemapDb.getConfig()`: the treemap defaults and user settings.
struct Config {
    inner: f64,
    width: f64,
    height: f64,
    show_values: bool,
    use_max_width: bool,
    diagram_padding: f64,
}

impl Config {
    fn new(tc: &Value) -> Result<Self> {
        let number = |key: &str| -> Result<Option<f64>> {
            match tc.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => Ok(Some(v.as_f64().with_context(|| format!("numeric treemap.{key}"))?)),
            }
        };
        let inner = number("padding")?.unwrap_or(DEFAULT_INNER_PADDING);
        let width = match number("nodeWidth")? {
            Some(w) if number_truthy(w) => w * SECTION_INNER_PADDING,
            _ => 960.0,
        };
        let height = match number("nodeHeight")? {
            Some(v) if number_truthy(v) => v * SECTION_INNER_PADDING,
            _ => 500.0,
        };
        ensure!(
            [inner, width, height].iter().all(|v| v.is_finite() && v.abs() <= 1e6),
            "treemap sizes outside the supported range"
        );
        let show_values = tc.get("showValues") != Some(&Value::Bool(false));
        let use_max_width = tc.get("useMaxWidth").is_some_and(crate::config::js::truthy);
        let diagram_padding = number("diagramPadding")?.unwrap_or(8.0);
        ensure!(
            diagram_padding.is_finite() && diagram_padding.abs() <= 1e6,
            "treemap.diagramPadding outside the supported range"
        );
        Ok(Self {
            inner,
            width,
            height,
            show_values,
            use_max_width,
            diagram_padding,
        })
    }
}

/// The value format (`config.valueFormat || ','`): a d3 format, or the
/// specifier of a dollar variant (`Err`), which d3 parses when formatting.
struct ValueFormat(std::result::Result<Format, String>);

impl ValueFormat {
    fn new(tc: &Value) -> Result<Self> {
        let format_str = match tc.get("valueFormat") {
            Some(Value::String(s)) if !s.is_empty() => s.clone(),
            None | Some(Value::Null) | Some(Value::String(_)) => ",".into(),
            Some(other) => bail!("treemap.valueFormat {other} is not implemented"),
        };
        let make = |spec: &str| -> Result<Format> {
            match Format::new(spec) {
                Ok(f) => Ok(f),
                // `catch`: the default format.
                Err(err) if err.to_string().starts_with("invalid format:") => Format::new(","),
                Err(err) => Err(err),
            }
        };
        // The dollar variants call `format(…)` inside their closures, outside
        // the creation-time `catch`: an invalid specifier fails when a value is
        // formatted.
        let format = if format_str == "$0,0" {
            Err(",".to_owned())
        } else if format_str.starts_with('$') && format_str.contains(',') {
            static PRECISION: std::sync::LazyLock<regex::Regex> =
                std::sync::LazyLock::new(|| regex::Regex::new(r"\.[0-9]+").expect("precision regex"));
            let precision = PRECISION.find(&format_str).map_or("", |m| m.as_str());
            Err(format!(",{precision}"))
        } else if let Some(rest) = format_str.strip_prefix('$') {
            Err(rest.to_owned())
        } else {
            Ok(make(&format_str)?)
        };
        Ok(Self(format))
    }

    fn format(&self, v: f64) -> Result<String> {
        match &self.0 {
            Ok(f) => f.format(v),
            Err(spec) => Ok(format!("${}", Format::new(spec)?.format(v)?)),
        }
    }
}

/// d3's `scaleOrdinal().range([...])` with an implicit domain.
struct Ordinal {
    range: Vec<String>,
    domain: Vec<String>,
}
impl Ordinal {
    fn get(&mut self, name: &str) -> String {
        let i = match self.domain.iter().position(|d| d == name) {
            Some(i) => i,
            None => {
                self.domain.push(name.to_owned());
                self.domain.len() - 1
            }
        };
        self.range[i % self.range.len()].clone()
    }
}
