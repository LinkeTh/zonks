//! Mermaid's tree view (`diagrams/treeView`): the parse into `db.addNode`'s
//! tree (`parser.rs`), drawn as `renderer.ts` does.
use crate::output::dom::{Dom, NodeId, num};
use crate::text::fonts::{Font, FontBook};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

mod parser;

const ICON_SIZE: f64 = 14.0;
const ICON_GAP: f64 = 4.0;
const DESC_GAP: f64 = 16.0;
const PREFIX: &str = "mermaid-treeview";
const FOLDER: &str =
    "<path fill=\"currentColor\" d=\"M10.59 4.59A2 2 0 0 0 9.17 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.17z\"></path>";
const FILE: &str = "<path fill=\"currentColor\" fill-rule=\"evenodd\" d=\"M6 2a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8.83a2 2 0 0 0-.59-1.42l-4.82-4.82A2 2 0 0 0 13.17 2H6Zm7.5 1.9l4.6 4.6h-3.6a1 1 0 0 1-1-1V3.9Z\" clip-rule=\"evenodd\"></path>";
/// `unknownIcon` (80×80), as the purified markup serializes.
const UNKNOWN: &str = "<g><rect width=\"80\" height=\"80\" style=\"fill: #087ebf; stroke-width: 0px;\"></rect><text transform=\"translate(21.16 64.67)\" style=\"fill: #fff; font-family: ArialMT, Arial; font-size: 67.75px;\"><tspan x=\"0\" y=\"0\">?</tspan></text></g>";

struct Node {
    name: String,
    dir: bool,
    icon: Option<String>,
    class: Option<String>,
    description: Option<String>,
    children: Vec<usize>,
    bbox: (f64, f64, f64, f64),
}

struct Config {
    row_indent: f64,
    padding_x: f64,
    padding_y: f64,
    line_thickness: f64,
    show_icons: bool,
    default_pack: String,
    filename_icons: serde_json::Map<String, Value>,
    extension_icons: serde_json::Map<String, Value>,
}

/// `getNodeIcon`: the qualified iconify name, if any.
fn node_icon(n: &Node, c: &Config) -> Result<Option<String>> {
    let qualify = |icon: &str| {
        if icon.contains(':') {
            icon.to_owned()
        } else if matches!(icon, "folder" | "file") || c.default_pack.is_empty() {
            format!("{PREFIX}:{icon}")
        } else {
            format!("{}:{icon}", c.default_pack)
        }
    };
    if n.icon.as_deref() == Some("none") {
        return Ok(None);
    }
    if let Some(i) = n.icon.as_deref().filter(|i| !i.is_empty()) {
        return Ok(Some(qualify(i)));
    }
    if !c.show_icons {
        return Ok(None);
    }
    if !n.dir {
        // `detectIcon`: a truthy filename icon, else the extension's
        // (`?.[ext] ?? ?.[ext.slice(1)]`); a truthy non-string throws in
        // `qualifyIcon`.
        let truthy = crate::config::js::truthy;
        let mut detected = c.filename_icons.get(&n.name).filter(|v| truthy(v)).cloned();
        if detected.is_none()
            && let Some(dot) = n.name.rfind('.').filter(|&d| d > 0)
        {
            let ext = n.name[dot..].to_lowercase();
            detected = c
                .extension_icons
                .get(&ext)
                .filter(|v| !v.is_null())
                .or_else(|| c.extension_icons.get(&ext[1..]))
                .cloned();
        }
        match detected {
            Some(Value::String(d)) if d == "none" => return Ok(None),
            Some(Value::String(d)) if !d.is_empty() => return Ok(Some(qualify(&d))),
            Some(v) if truthy(&v) => {
                bail!("icon.includes is not a function (tree view icon {v})")
            }
            _ => {}
        }
    }
    Ok(Some(format!("{PREFIX}:{}", if n.dir { "folder" } else { "file" })))
}

struct Draw<'a> {
    dom: Dom,
    book: &'a FontBook<'a>,
    regular: Font,
    bold: Font,
    italic: Font,
    shift: (f64, f64, f64),
    c: Config,
    icons: &'a crate::engine::IconPacks,
}

impl Draw<'_> {
    /// `getBBox()` `(width, height)` of a `dominant-baseline: middle` text.
    fn bbox(&self, font: Font, shift: f64, text: &str) -> Result<(f64, f64)> {
        ensure!(
            !text.contains(['\t', '\n', '\r']),
            "tree view labels with tabs or line breaks are not implemented"
        );
        Ok(match crate::text::measure::svg_line_edges_pre(self.book, font, text, shift)? {
            Some(e) => (e.width, e.bottom - e.top),
            None => (0.0, 0.0),
        })
    }

    /// `getIconSVG(icon, {height: 14, width: 14})`.
    fn icon_svg(&self, icon: &str) -> Result<String> {
        let (prefix, name) = icon.split_once(':').unwrap_or(("", icon));
        let (body, size) = match (prefix, name) {
            (PREFIX, "folder") => (FOLDER, 24),
            (PREFIX, "file") => (FILE, 24),
            _ if self.icons.resolves(prefix, name) => {
                bail!("icons from registered icon packs in tree views are not implemented")
            }
            _ => (UNKNOWN, 80),
        };
        Ok(format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"14\" height=\"14\" viewBox=\"0 0 {size} {size}\">{body}</svg>"
        ))
    }
}

pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<String> {
    let cfg = &config.resolved.config;
    let db = parser::parse_db_with(&*config.code_for(source)?, cfg)?;
    let common = db.common;
    // `db.getRoot()`'s tree as an arena, in pre-order.
    let mut nodes = vec![];
    fn add(nodes: &mut Vec<Node>, n: parser::Node) -> usize {
        let id = nodes.len();
        nodes.push(Node {
            name: n.name,
            dir: n.node_type == parser::NodeType::Directory,
            icon: n.icon,
            class: n.css_class,
            description: n.description,
            children: vec![],
            bbox: (0.0, 0.0, 0.0, 0.0),
        });
        for child in n.children {
            let c = add(nodes, child);
            nodes[id].children.push(c);
        }
        id
    }
    add(&mut nodes, db.root);

    let tc = &cfg["treeView"];
    let n = |key: &str, default: f64| -> Result<f64> {
        match tc.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(Value::Number(v)) => v.as_f64().context("number"),
            Some(other) => bail!("non-numeric treeView.{key} {other} is not implemented"),
        }
    };
    let map = |key: &str| match tc.get(key) {
        Some(Value::Object(o)) => o.clone(),
        _ => serde_json::Map::new(),
    };
    let c = Config {
        row_indent: n("rowIndent", 10.0)?,
        padding_x: n("paddingX", 5.0)?,
        padding_y: n("paddingY", 5.0)?,
        line_thickness: n("lineThickness", 1.0)?,
        show_icons: tc.get("showIcons").is_some_and(crate::config::js::truthy),
        default_pack: tc["defaultIconPack"].as_str().unwrap_or("").to_owned(),
        filename_icons: map("filenameIcons"),
        extension_icons: map("extensionIcons"),
    };
    // `BaseDiagramConfig.useMaxWidth` defaults to true.
    let use_max_width = tc.get("useMaxWidth").is_none_or(crate::config::js::truthy);
    let tv = &cfg["themeVariables"];
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    // A positive pixel size; others (0, negative, unitless) are not
    // reproduced (Chromium ignores invalid declarations).
    let size_text = match &tv["treeView"]["labelFontSize"] {
        Value::Null => "16px".to_owned(),
        Value::String(s) => s.clone(),
        other => bail!("unsupported themeVariables.treeView.labelFontSize {other}"),
    };
    let size: f64 = size_text
        .strip_suffix("px")
        .and_then(|v| v.parse().ok())
        .filter(|v: &f64| v.is_finite() && *v > 0.0)
        .with_context(|| format!("treeView labelFontSize {size_text:?} (not a positive px size) is not implemented"))?;
    let book = fonts.book()?;
    let regular = book.font_or_standard(family, 400, false, size)?;
    let bold = book.font_or_standard(family, 700, false, size)?;
    let italic = book.font_or_standard(family, 400, true, size)?;
    let shift_of = |f: Font| crate::text::measure::dominant_baseline_shift(book, f, "middle");
    let mut d = Draw {
        dom: crate::diagrams::document::svg_root(id, &config.stylesheet(id)?)?,
        book,
        regular,
        bold,
        italic,
        shift: (shift_of(regular)?, shift_of(bold)?, shift_of(italic)?),
        c,
        icons,
    };
    let svg = Dom::ROOT;
    let tree = d.dom.append(svg, "g");
    d.dom.attr(tree, "class", "tree-view");

    // `drawTree`.
    let (mut total_h, mut total_w) = (0.0_f64, 0.0_f64);
    // `(node, group, labelRightEdge, centerY)`.
    let mut infos: Vec<(usize, NodeId, f64, f64)> = vec![];
    let mut order: Vec<(usize, usize, bool)> = vec![(0, 0, false)];
    while let Some((i, depth, closing)) = order.pop() {
        if closing {
            // The vertical line down to the last child's middle.
            let (x, y, _, h) = nodes[i].bbox;
            if let Some(&last) = nodes[i].children.last() {
                let (_, ey, _, eh) = nodes[last].bbox;
                let (px, lt) = (d.c.padding_x, d.c.line_thickness);
                line(&mut d, tree, x + px, y + h, x + px, ey + eh / 2.0 + lt / 2.0);
            }
            continue;
        }
        // `drawNode` with `positionLabel`.
        let indent = depth as f64 * (d.c.row_indent + d.c.padding_x);
        let y = total_h;
        let g = d.dom.append(tree, "g");
        let mut classes = "treeView-node-label".to_owned();
        if nodes[i].dir {
            classes += " treeView-node-dir";
        }
        if let Some(cl) = &nodes[i].class {
            classes += &format!(" {cl}");
        }
        let icon = node_icon(&nodes[i], &d.c)?;
        let offset = ICON_SIZE + ICON_GAP;
        if let Some(icon) = &icon {
            let ig = d.dom.append(g, "g");
            d.dom.attr(ig, "class", "treeView-node-icon");
            d.dom.attr(
                ig,
                "transform",
                format!("translate({}, {})", num(indent + d.c.padding_x), num(y + d.c.padding_y)),
            );
            ensure!(
                cfg.get("dompurifyConfig")
                    .is_none_or(|v| v.as_object().is_some_and(serde_json::Map::is_empty)),
                "tree view icons under a custom dompurifyConfig are not implemented"
            );
            let markup = d.icon_svg(icon)?;
            d.dom.append_raw(ig, markup);
        }
        let label = d.dom.append(g, "text");
        d.dom.text(label, &nodes[i].name);
        d.dom.attr(label, "dominant-baseline", "middle");
        d.dom.attr(label, "class", classes);
        // The classes' CSS decides the face: `.treeView-node-dir` is bold,
        // `.treeView-node-description` italic (annotations can add them).
        let has = |c: &str| {
            nodes[i].dir && c == "treeView-node-dir"
                || nodes[i]
                    .class
                    .as_deref()
                    .is_some_and(|cl| cl.split(crate::parse::js_space).any(|w| w == c))
        };
        let (bold, italic) = (has("treeView-node-dir"), has("treeView-node-description"));
        ensure!(!(bold && italic), "bold italic tree view labels are not implemented");
        let (font, shift) = if bold {
            (d.bold, d.shift.1)
        } else if italic {
            (d.italic, d.shift.2)
        } else {
            (d.regular, d.shift.0)
        };
        let (lw, lh) = d.bbox(font, shift, &nodes[i].name)?;
        let height = lh + d.c.padding_y * 2.0;
        let label_x = indent + d.c.padding_x + if icon.is_some() { offset } else { 0.0 };
        d.dom.attr(label, "x", num(label_x));
        d.dom.attr(label, "y", num(y + height / 2.0));
        let width = lw + d.c.padding_x * 2.0 + if icon.is_some() { offset } else { 0.0 };
        nodes[i].bbox = (indent, y, width, height);
        let highlight = nodes[i]
            .class
            .as_deref()
            .is_some_and(|c| c.split(crate::parse::js_space).any(|w| w == "highlight"));
        if highlight {
            let r = d.dom.insert_first(g, "rect");
            d.dom.attr(r, "x", num(indent));
            d.dom.attr(r, "y", num(y + 1.0));
            d.dom.attr(r, "width", "0");
            d.dom.attr(r, "height", num(height - 2.0));
            d.dom.attr(r, "rx", "3");
            d.dom.attr(r, "class", "treeView-highlight-bg");
        }
        infos.push((i, g, label_x + lw, y + height / 2.0));
        // The connector from the parent's line; Mermaid also draws one left
        // of the root, outside the viewBox, which is left out.
        if depth > 0 {
            let ri = d.c.row_indent;
            line(&mut d, tree, indent - ri, y + height / 2.0, indent, y + height / 2.0);
        }
        total_w = total_w.max(indent + width);
        total_h += height;
        order.push((i, depth, true));
        for &ch in nodes[i].children.iter().rev() {
            order.push((ch, depth + 1, false));
        }
    }
    // Phase 2: descriptions in a common column.
    if infos.iter().any(|(i, ..)| nodes[*i].description.is_some()) {
        let max_right = infos.iter().map(|x| x.2).fold(f64::NEG_INFINITY, f64::max);
        let desc_x = max_right + DESC_GAP;
        for &(i, g, _, cy) in &infos {
            let Some(desc) = &nodes[i].description else {
                continue;
            };
            let t = d.dom.append(g, "text");
            d.dom.text(t, desc);
            d.dom.attr(t, "dominant-baseline", "middle");
            d.dom.attr(t, "class", "treeView-node-description");
            d.dom.attr(t, "x", num(desc_x));
            d.dom.attr(t, "y", num(cy));
            let (w, _) = d.bbox(d.italic, d.shift.2, desc)?;
            total_w = total_w.max(desc_x + w + d.c.padding_x);
        }
    }
    // Phase 3: highlight rectangles across the tree.
    for &(i, g, ..) in &infos {
        let highlight = nodes[i]
            .class
            .as_deref()
            .is_some_and(|c| c.split(crate::parse::js_space).any(|w| w == "highlight"));
        if highlight {
            let r = d.dom.children(g)[0];
            let w = total_w - nodes[i].bbox.0 + 8.0;
            d.dom.attr(r, "width", num(w));
            total_w = total_w.max(nodes[i].bbox.0 + w + 2.0);
        }
    }
    d.dom.attr(
        svg,
        "viewBox",
        format!("-{} 0 {} {}", num(d.c.line_thickness / 2.0), num(total_w), num(total_h)),
    );
    crate::diagrams::document::configure_size(&mut d.dom, svg, use_max_width, total_w, total_h);
    crate::diagrams::document::a11y(&mut d.dom, svg, id, "treeView", &common.acc_title, &common.acc_description);
    Ok(crate::diagrams::document::finish(&d.dom, svg))
}

/// `positionLine`.
fn line(d: &mut Draw, parent: NodeId, x1: f64, y1: f64, x2: f64, y2: f64) {
    let l = d.dom.append(parent, "line");
    for (k, v) in [
        ("x1", num(x1)),
        ("y1", num(y1)),
        ("x2", num(x2)),
        ("y2", num(y2)),
        ("stroke-width", num(d.c.line_thickness)),
        ("class", "treeView-node-line".into()),
    ] {
        d.dom.attr(l, k, v);
    }
}
