//! Mermaid's treemap diagram: `db.ts` (`parser.rs`: `populate`,
//! `buildHierarchy`, class definitions) and `renderer.ts` on
//! d3-hierarchy's squarified treemap and d3-format.
mod db;
mod draw;
mod layout;
mod paint;
mod parser;

use crate::config::js::number_truthy;
use crate::output::dom::Dom;
use crate::output::dom::bbox::{grow, rect};
use crate::svg::Bounds as Rect;
use crate::svg::common::number as n;
use crate::text::d3_format::Format;
use anyhow::{Context, Result, ensure};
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
    name: crate::diagrams::label::LabelText,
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
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parser::parse_db_with(&*config.code_for(source)?, cfg)?;
    let common = db.common.clone();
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
        reserved: 1,
    };
    let mut peer_scale = Ordinal {
        range: palette("cScalePeer", true)?,
        domain: vec![],
        reserved: 1,
    };
    let mut label_scale = Ordinal {
        range: palette("cScaleLabel", false)?,
        domain: vec![],
        reserved: 0,
    };
    let family = theme["fontFamily"].as_str().context("themeVariables.fontFamily")?.to_owned();
    let book = fonts.book()?;
    let class_defs: Vec<crate::theme::classes::ClassDef> = classes
        .iter()
        .map(|c| crate::theme::classes::ClassDef {
            id: c.id.clone(),
            styles: c.styles.clone(),
            text_styles: c.text_styles.clone(),
            comma_split: true,
        })
        .collect();
    // Mermaid's treemap renderer omits the literal id `id` (restored where
    // a native theme needs it, `output::restore_scope_id`): the
    // stylesheet's rules, scoped by that id, then paint nothing.
    let scoped = crate::diagrams::document::scoped_without_default_id(id, cfg);
    let paints = config
        .resolved
        .shared("treemap", id, &class_defs, crate::config::SHARED_THEME_BYTES, || {
            paint::Theme::new(cfg, &class_defs, scoped)
        })?;
    let mut dom = crate::diagrams::document::painted_root(id)?;
    let root = Dom::ROOT;
    if id == "id" {
        dom.remove_attr(root, "id");
    }
    let draw = Draw {
        id,
        h: &h,
        items: &items,
        book,
        family: &family,
        show_values,
        format: &format,
        icons,
        theme: &paints,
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
    let mut bounds: Option<Rect> = None;
    // Section attributes, each evaluated over all sections in turn.
    let fills: Vec<String> = branches.iter().map(|&i| fill_scale.get(name(i))).collect();
    let peers: Vec<String> = branches.iter().map(|&i| peer_scale.get(name(i))).collect();
    let section_labels: Vec<String> = branches
        .iter()
        .map(|&i| if h[i].depth == 0 { String::new() } else { label_scale.get(name(i)) })
        .collect();
    // The title above a container moved down by its 30px.
    let title_height = if common.title.is_empty() { 0.0 } else { 30.0 };
    let mut title_drawn = false;
    if title_height > 0.0 {
        let size = title_font_size(theme);
        // Mermaid 13 lays the title out with its inline boxes.
        let title_color = theme
            .pointer("/treemap/titleColor")
            .and_then(Value::as_str)
            .or_else(|| theme["titleColor"].as_str());
        let at = crate::text::inline::Placed {
            x: width / 2.0,
            y: title_height / 2.0,
            anchor: crate::text::inline::Anchor::Middle,
            baseline: crate::text::inline::Baseline::Middle,
            class: "treemapTitle",
            color: title_color,
            ..Default::default()
        };
        let font = crate::text::inline::LabelFont::new(&family, size);
        if let Some((label, b)) = draw::inline_label(book, icons, font, &common.title, &at)? {
            grow(&mut bounds, b);
            let g = draw::append_inline(&mut dom, root, &label, &at, None)?;
            paints.title(&mut dom, g);
            title_drawn = true;
        }
    }
    if title_height > 0.0 && !title_drawn {
        let size = title_font_size(theme);
        let font = book.font_or_standard(&family, 400, false, size)?;
        let shift = crate::text::measure::dominant_baseline_shift(book, font, "middle")?;
        let b = crate::text::measure::svg_text_box_at(book, &[(font, common.title.to_string())], title_height / 2.0 + shift)?;
        if b.width > 0.0 {
            grow(&mut bounds, rect(width / 2.0 + b.x, b.y, b.width, b.height));
        }
        let t = dom.append(root, "text");
        dom.attrs(
            t,
            &[
                ("x", &n(width / 2.0)),
                ("y", &n(title_height / 2.0)),
                ("class", "treemapTitle"),
                ("text-anchor", "middle"),
                ("dominant-baseline", "middle"),
            ],
        );
        dom.text(t, &common.title);
        paints.title(&mut dom, t);
    }
    let container = dom.append(root, "g");
    dom.attr(container, "transform", format!("translate(0, {})", n(title_height)));
    dom.attr(container, "class", "treemapContainer");
    let mut drawn: Option<Rect> = None;
    draw.sections((&mut dom, container), &branches, &fills, &peers, &section_labels, &mut drawn)?;
    let complex = leaves.len() > 20;
    let leaf_fills: Vec<String> = leaves.iter().map(|&i| fill_scale.get(name(h[i].parent.unwrap_or(i)))).collect();
    let leaf_labels: Vec<String> = leaves.iter().map(|&i| label_scale.get(name(i))).collect();
    draw.leaves((&mut dom, container), &leaves, &leaf_fills, &leaf_labels, complex, &mut drawn)?;
    if let Some(d) = drawn {
        grow(&mut bounds, rect(d.x, d.y + title_height, d.w, d.h));
    }
    // `setupViewPortForSVG(svg, diagramPadding, 'flowchart', useMaxWidth)`.
    // Nothing visible (every leaf `NaN`, `"a": .`): the canvas, as an empty
    // treemap's (Mermaid 13 draws such a treemap without boxes, D402).
    let b = bounds.unwrap_or_else(|| rect(0.0, 0.0, width, height));
    let (vw, vh) = (b.w + diagram_padding * 2.0, b.h + diagram_padding * 2.0);
    crate::diagrams::document::configure_size(&mut dom, root, use_max_width, vw, vh);
    dom.attr(
        root,
        "viewBox",
        format!("{} {} {} {}", n(b.x - diagram_padding), n(b.y - diagram_padding), n(vw), n(vh)),
    );
    crate::diagrams::document::mermaid13_root(
        &mut dom,
        root,
        cfg,
        (id, "mermaid mermaid-treemap", "treemap"),
        &common.acc_title,
        &common.acc_description,
        scoped.then_some(&crate::output::paint::Paint::default()),
    )?;
    Ok(dom.document(root, true))
}

/// The title's font size in pixels ([`written_title_size`]), 14 without one.
fn title_font_size(theme: &Value) -> f64 {
    written_title_size(theme).map_or(14.0, |(size, _)| size)
}

/// The title's computed font size and unit: `.treemapTitle{font-size:…}`
/// from `themeVariables.treemap.titleFontSize`, relative units resolved
/// against the SVG's `font-size` (`themeVariables.fontSize`) and the page
/// root's 16px; a bare number is pixels. `None` without a setting and for a
/// size of nothing or in another unit (`1vw`).
fn written_title_size(theme: &Value) -> Option<(f64, String)> {
    let text = match theme.pointer("/treemap/titleFontSize")? {
        Value::Number(n) => n.to_string(),
        value => value.as_str()?.trim().to_owned(),
    };
    let unit_at = text.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(text.len());
    let (number, unit) = text.split_at(unit_at);
    let number: f64 = number.parse().ok().filter(|_| !number.ends_with('.'))?;
    let parent = || crate::diagrams::px_size(theme.get("fontSize"));
    let unit = unit.to_ascii_lowercase();
    let size = match unit.as_str() {
        "px" | "" => number,
        "pt" => number * 4.0 / 3.0,
        "em" => number * parent()?,
        "%" => number / 100.0 * parent()?,
        "rem" => number * 16.0,
        _ => return None,
    };
    (size.is_finite() && size > 0.0 && size <= 1e4).then_some((size, unit))
}

/// The title's `font-size` as written, in pixels where that is no size:
/// `14px` with a warning for an unusable one.
fn title_size_css(theme: &Value, written: &str) -> String {
    match written_title_size(theme) {
        Some((size, unit)) if unit.is_empty() => format!("{}px", crate::svg::common::number(size)),
        Some(_) => written.to_owned(),
        None => {
            if theme.pointer("/treemap/titleFontSize").is_some_and(|v| !v.is_null()) {
                crate::engine::warn(
                    crate::engine::WarningKind::InvalidSetting,
                    format!("themeVariables.treemap.titleFontSize `{written}` is not a size in px, pt, em, rem or %; it is ignored and 14px is used"),
                );
            }
            "14px".to_owned()
        }
    }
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
        // A value that is neither a number nor a numeric string is absent.
        let number =
            |key: &str| -> Result<Option<f64>> { Ok(tc.get(key).map(|v| crate::config::number_or(Some(v), f64::NAN)).filter(|v| !v.is_nan())) };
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

/// The value format (`config.valueFormat || ','`), as Mermaid 13 reads it
/// (D409, D900): `$0,0` is `$` and `,`; any other `$x` formats with the
/// full specifier `x` and prefixes `$` (12.4.1 kept only the precision of a
/// `$` specifier with a comma, so `$,.2f` printed `$1.2e+3`); a specifier
/// d3 rejects is `,` (12.4.1 failed on `$abc`).
struct ValueFormat {
    format: Format,
    dollar: bool,
}

impl ValueFormat {
    fn new(tc: &Value) -> Result<Self> {
        let format_str = match tc.get("valueFormat") {
            Some(Value::String(s)) if !s.is_empty() => s.as_str(),
            _ => ",",
        };
        // `None` where d3 rejects the specifier.
        let make = |spec: &str| -> Result<Option<Format>> {
            match Format::new(spec) {
                Ok(f) => Ok(Some(f)),
                Err(err) if err.to_string().starts_with("invalid format:") => Ok(None),
                Err(err) => Err(err),
            }
        };
        let (spec, dollar) = match format_str {
            "$0,0" => (",", true),
            s => s.strip_prefix('$').map_or((s, false), |rest| (rest, true)),
        };
        Ok(match make(spec)? {
            Some(format) => Self { format, dollar },
            None => Self {
                format: Format::new(",")?,
                dollar: false,
            },
        })
    }

    fn format(&self, v: f64) -> Result<String> {
        let text = self.format.format(v)?;
        Ok(if self.dollar { format!("${text}") } else { text })
    }
}

/// d3's `scaleOrdinal().range([...])` with an implicit domain. The first
/// `reserved` names keep their own slots and the rest cycle through the
/// slots past them, so the hidden root keeps the fills' `transparent`
/// (Mermaid 13, D612; 12.4.1 wrapped the 13th section name onto it).
struct Ordinal {
    range: Vec<String>,
    domain: Vec<String>,
    reserved: usize,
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
        let r = self.reserved;
        let slot = if i < r { i } else { r + (i - r) % (self.range.len() - r) };
        self.range[slot].clone()
    }
}
