//! Mermaid's git graph renderer (`gitGraphRenderer.ts`) on the d3 DOM model
//! of the sequence port: the elements in Mermaid's order with their
//! attributes as d3 writes them, and the `getBBox()` boxes the renderer and
//! `setupGraphViewbox` read, computed from the final attributes (boxes,
//! transforms and their union) and the SVG text boxes of `text::measure`.
use super::db::{CHERRY_PICK, Commit, GitDb, HIGHLIGHT, MERGE, NORMAL, REVERSE};
use crate::output::dom::{Dom, NodeId, num};
use crate::svg::Bounds;
use crate::text::fonts::FontBook;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::collections::HashMap;

mod arrows;
mod bbox;
mod branches;
mod commits;

const LAYOUT_OFFSET: f64 = 10.0;
const COMMIT_STEP: f64 = 40.0;
const PX: f64 = 4.0;
const PY: f64 = 2.0;
const THEME_COLOR_LIMIT: i64 = 8;
const DEFAULT_POS: f64 = 30.0;
const REDUX_BRANCH_LABEL_PADDING_Y: f64 = 12.0;

fn redux_geometry(theme: &str) -> bool {
    matches!(theme, "redux" | "redux-dark" | "redux-color" | "redux-dark-color")
}
fn color_theme(theme: &str) -> bool {
    matches!(theme, "redux-color" | "redux-dark-color")
}
fn dark_theme(theme: &str) -> bool {
    matches!(theme, "dark" | "redux-dark" | "redux-dark-color" | "neo-dark")
}

/// `calcColorIndex(rawIndex, limit, avoidDefaultColor)`.
fn color_index(raw: i64, limit: i64, avoid_default: bool) -> i64 {
    if avoid_default && raw > 0 {
        return (raw - 1) % (limit - 1) + 1;
    }
    raw % limit
}

#[derive(Clone, Copy)]
struct BranchPos {
    pos: f64,
    index: i64,
}

#[derive(Clone, Copy, Debug)]
struct Pos {
    x: f64,
    y: f64,
}

#[derive(Clone, Copy)]
struct PosOffset {
    x: f64,
    y: f64,
    with_offset: f64,
}

/// What a `<text>` holds, for its box.
enum TextKind {
    /// Text content at the element's `x`/`y`.
    Plain(String),
    /// `drawText`: rows of `<tspan dy="1em" x="0">`.
    Rows(Vec<String>),
}

struct TextInfo {
    kind: TextKind,
    size: f64,
    /// The CSS `font-weight` the stylesheet gives the text.
    weight: u16,
    /// `text-anchor: middle` (the title).
    middle: bool,
}

/// The git graph options (`db.getConfig()`).
struct GitConfig {
    show_branches: bool,
    show_commit_label: bool,
    rotate_commit_label: bool,
    parallel_commits: bool,
    title_top_margin: f64,
    diagram_padding: f64,
    use_max_width: bool,
}

impl GitConfig {
    /// Reads the `gitGraph` options, rejecting values of other types.
    fn from_config(git: &Value) -> Result<Self> {
        let flag = |k: &str, default: bool| match &git[k] {
            Value::Bool(b) => Ok(*b),
            Value::Null => Ok(default),
            other => Err(crate::diagnostics::unsupported_setting(&format!("gitGraph.{k}"), other)),
        };
        let number = |k: &str, default: f64| match &git[k] {
            Value::Number(n) => n.as_f64().context("number"),
            Value::Null => Ok(default),
            other => Err(crate::diagnostics::unsupported_setting(&format!("gitGraph.{k}"), other)),
        };
        Ok(GitConfig {
            show_branches: flag("showBranches", true)?,
            show_commit_label: flag("showCommitLabel", true)?,
            rotate_commit_label: flag("rotateCommitLabel", true)?,
            parallel_commits: flag("parallelCommits", false)?,
            title_top_margin: number("titleTopMargin", 0.0)?,
            diagram_padding: number("diagramPadding", 8.0)?,
            use_max_width: flag("useMaxWidth", true)?,
        })
    }
}

pub(crate) struct Renderer<'a> {
    dom: Dom,
    book: &'a FontBook<'a>,
    family: String,
    texts: HashMap<NodeId, TextInfo>,
    branch_pos: HashMap<String, BranchPos>,
    commit_pos: HashMap<String, Pos>,
    lanes: Vec<f64>,
    max_pos: f64,
    dir: String,
    theme: String,
    look: String,
    theme_vars: Value,
    conf: GitConfig,
    id: String,
}

impl<'a> Renderer<'a> {
    pub(crate) fn render(db: &GitDb, id: &str, cfg: &Value, stylesheet: &str, book: &'a FontBook<'a>) -> Result<String> {
        let conf = GitConfig::from_config(&cfg["gitGraph"])?;
        let theme_vars = cfg["themeVariables"].clone();
        let family = theme_vars["fontFamily"].as_str().context("themeVariables.fontFamily")?.to_owned();
        let mut r = Renderer {
            dom: Dom::new("svg"),
            book,
            family,
            texts: HashMap::new(),
            branch_pos: HashMap::new(),
            commit_pos: HashMap::new(),
            lanes: vec![],
            max_pos: 0.0,
            dir: db.direction.clone(),
            theme: cfg["theme"].as_str().unwrap_or("default").to_owned(),
            look: cfg["look"].as_str().unwrap_or("classic").to_owned(),
            theme_vars,
            conf,
            id: id.to_owned(),
        };
        ensure!(
            matches!(r.dir.as_str(), "LR" | "TB" | "BT"),
            "git graph direction {} is not implemented",
            r.dir
        );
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
        r.draw(db)?;
        // `setA11yDiagramInfo`, `addSVGa11yTitleDescription`.
        crate::diagrams::document::a11y(&mut r.dom, root, id, "gitGraph", &db.acc_title, &db.acc_description);
        Ok(crate::diagrams::document::finish(&r.dom, root))
    }

    fn vertical(&self) -> bool {
        self.dir == "TB" || self.dir == "BT"
    }

    fn draw(&mut self, db: &GitDb) -> Result<()> {
        self.draw_defs();
        // Branch positions from their measured labels (the measuring groups
        // are removed again).
        let branches = db.branches_by_order();
        let mut pos = 0.0;
        // The measuring label has only `.branch-label`, which sets no
        // font weight (the numbered classes do).
        for (index, name) in branches.iter().enumerate() {
            let b = self.rows_box(name, 400)?;
            self.branch_pos.insert(name.clone(), BranchPos { pos, index: index as i64 });
            pos += 50.0 + if self.conf.rotate_commit_label { 40.0 } else { 0.0 } + if self.vertical() { b.w / 2.0 } else { 0.0 };
        }
        let commits: Vec<&Commit> = db.commits.iter().map(|(_, c)| c).collect();
        self.draw_commits(&commits, false)?;
        if self.conf.show_branches {
            self.draw_branches(&branches)?;
        }
        self.draw_arrows(&commits)?;
        self.draw_commits(&commits, true)?;
        if !db.title.is_empty() {
            self.insert_title(&db.title)?;
        }
        self.setup_viewbox()
    }

    /// The gradient and drop-shadow definitions of the themes that use them.
    fn draw_defs(&mut self) {
        let root = Dom::ROOT;
        let tv = self.theme_vars.clone();
        if crate::config::js::truthy(&tv["useGradient"]) {
            let defs = self.dom.append(root, "defs");
            let g = self.dom.append(defs, "linearGradient");
            self.dom.attr(g, "id", format!("{}-gradient", self.id));
            self.dom.attr(g, "gradientUnits", "objectBoundingBox");
            for (k, v) in [("x1", "0%"), ("y1", "0%"), ("x2", "100%"), ("y2", "0%")] {
                self.dom.attr(g, k, v);
            }
            for (offset, key) in [("0%", "gradientStart"), ("100%", "gradientStop")] {
                let stop = self.dom.append(g, "stop");
                self.dom.attr(stop, "offset", offset);
                self.dom.attr(stop, "stop-color", attr_string(&tv[key]));
                self.dom.attr(stop, "stop-opacity", "1");
            }
        }
        if self.look == "neo" && redux_geometry(&self.theme) {
            let defs = self.dom.append(root, "defs");
            let f = self.dom.append(defs, "filter");
            self.dom.attr(f, "id", format!("{}-drop-shadow", self.id));
            self.dom.attr(f, "height", "130%");
            self.dom.attr(f, "width", "130%");
            let s = self.dom.append(f, "feDropShadow");
            for (k, v) in [("dx", "4"), ("dy", "4"), ("stdDeviation", "0"), ("flood-opacity", "0.06")] {
                self.dom.attr(s, k, v);
            }
            self.dom.attr(s, "flood-color", attr_string(&tv["filterColor"]));
        }
    }

    /// `utils.insertTitle`.
    fn insert_title(&mut self, title: &str) -> Result<()> {
        let b = self.local(Dom::ROOT)?.context("diagram bounds")?;
        let t = self.dom.append(Dom::ROOT, "text");
        self.dom.text(t, title);
        self.dom.attr(t, "text-anchor", "middle");
        self.dom.attr_num(t, "x", b.x + b.w / 2.0);
        self.dom.attr_num(t, "y", -self.conf.title_top_margin);
        self.dom.attr(t, "class", "gitTitleText");
        self.texts.insert(
            t,
            TextInfo {
                kind: TextKind::Plain(title.to_owned()),
                size: 18.0,
                weight: 400,
                middle: true,
            },
        );
        Ok(())
    }

    /// `setupGraphViewbox`.
    fn setup_viewbox(&mut self) -> Result<()> {
        let b = self.local(Dom::ROOT)?.context("diagram bounds")?;
        let pad = self.conf.diagram_padding;
        let width = b.w + pad * 2.0;
        let height = b.h + pad * 2.0;
        if self.conf.use_max_width {
            self.dom.attr(Dom::ROOT, "width", "100%");
            self.dom.attr(Dom::ROOT, "style", format!("max-width: {}px;", num(width)));
        } else {
            self.dom.attr_num(Dom::ROOT, "height", height);
            self.dom.attr_num(Dom::ROOT, "width", width);
        }
        self.dom.attr(
            Dom::ROOT,
            "viewBox",
            format!("{} {} {} {}", num(b.x - pad), num(b.y - pad), num(width), num(height)),
        );
        Ok(())
    }

    /// `.branch-label{i}`: `noteFontWeight` for the redux themes.
    fn branch_label_weight(&self) -> Result<u16> {
        if redux_geometry(&self.theme) { self.note_weight() } else { Ok(400) }
    }

    /// `.commit-label`: `noteFontWeight` for the neo and redux themes.
    fn commit_label_weight(&self) -> Result<u16> {
        if matches!(
            self.theme.as_str(),
            "redux" | "redux-dark" | "redux-color" | "redux-dark-color" | "neo" | "neo-dark"
        ) {
            self.note_weight()
        } else {
            Ok(400)
        }
    }

    fn label_size(&self, key: &str) -> Result<f64> {
        crate::diagrams::theme_px(&self.theme_vars, key)
    }

    /// The box of `drawText(rows)` (tspans at `x = 0`, `dy = 1em` each).
    fn rows_box(&self, text: &str, weight: u16) -> Result<Bounds> {
        let size = self.label_size("fontSize")?;
        self.text_bounds(
            &TextInfo {
                kind: TextKind::Rows(rows(text)),
                size,
                weight,
                middle: false,
            },
            0.0,
            0.0,
        )
    }

    /// A text element's `getBBox()` at `(x, y)`.
    fn text_bounds(&self, info: &TextInfo, x: f64, y: f64) -> Result<Bounds> {
        let font = self.book.font_or_standard(&self.family, info.weight, false, info.size)?;
        let measure = |text: &str, baseline: f64| -> Result<Bounds> {
            ensure!(
                !text.contains("  ") && !text.contains('\t'),
                "git labels with runs of white space are not implemented"
            );
            let b = crate::text::measure::svg_text_box_at(self.book, &[(font, text.to_owned())], baseline)?;
            Ok(Bounds {
                x: if info.middle { b.x } else { b.start_x },
                y: b.y,
                w: b.width,
                h: b.height,
            }
            .translated(x, 0.0))
        };
        match &info.kind {
            TextKind::Plain(text) => measure(text, y),
            TextKind::Rows(rows) => {
                let mut out: Option<Bounds> = None;
                for (i, row) in rows.iter().enumerate() {
                    ensure!(!row.is_empty(), "empty git label rows are not implemented");
                    let b = measure(row, y + (i + 1) as f64 * info.size)?;
                    out = Some(match out {
                        None => b,
                        Some(a) => crate::svg::path::union(a, b),
                    });
                }
                out.context("empty git label")
            }
        }
    }

    /// `themeVariables.noteFontWeight` as a CSS `font-weight`: keywords
    /// and numbers; relative or invalid values fail.
    fn note_weight(&self) -> Result<u16> {
        let v = &self.theme_vars["noteFontWeight"];
        let text = match v {
            Value::String(s) => s.trim().to_owned(),
            Value::Number(n) => n.to_string(),
            other => bail!("noteFontWeight {other} is not implemented"),
        };
        match text.as_str() {
            "normal" => Ok(400),
            "bold" => Ok(700),
            t => t
                .parse::<u16>()
                .ok()
                .filter(|w| (1..=1000).contains(w))
                .with_context(|| format!("noteFontWeight {t} is not implemented")),
        }
    }
}

/// `drawText`'s rows: split on `\n`, `\\n` and `<br>` tags, trimmed.
fn rows(text: &str) -> Vec<String> {
    static ROWS: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(&format!(r"(?i)\\n|\n|<br{}*/?>", crate::parse::JS_SPACE_CLASS)).expect("rows"));
    ROWS.split(text)
        .map(|r| crate::text::sanitize::text_value(r.trim_matches(crate::parse::js_space)))
        .collect()
}

fn commit_class_type(commit: &Commit) -> &'static str {
    match commit.custom_type.unwrap_or(commit.kind) {
        NORMAL => "commit-normal",
        REVERSE => "commit-reverse",
        HIGHLIGHT => "commit-highlight",
        MERGE => "commit-merge",
        CHERRY_PICK => "commit-cherry-pick",
        _ => "commit-normal",
    }
}

fn attr_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "undefined".into(),
        other => other.to_string(),
    }
}
