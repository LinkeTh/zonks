//! Mermaid's tree view (`diagrams/treeView`): the parse into `db.addNode`'s
//! tree (`parser.rs`), drawn as `renderer.ts` does.
use crate::diagrams::label::{self, LabelText};
use crate::output::dom::{Dom, NodeId, num};
use crate::output::svg_text::TextLabel;
use crate::text::fonts::{Font, FontBook};
use crate::text::inline::{Baseline, LabelFont, Placed, append};
use anyhow::{Context, Result, bail};
use serde_json::Value;

mod paint;
use paint::Classes;
mod parser;

const ICON_SIZE: f64 = 14.0;
const ICON_GAP: f64 = 4.0;
const DESC_GAP: f64 = 16.0;
const PREFIX: &str = "mermaid-treeview";
const FOLDER: &str =
    "<path fill=\"currentColor\" d=\"M10.59 4.59A2 2 0 0 0 9.17 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.17z\"></path>";
const FILE: &str = "<path fill=\"currentColor\" fill-rule=\"evenodd\" d=\"M6 2a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8.83a2 2 0 0 0-.59-1.42l-4.82-4.82A2 2 0 0 0 13.17 2H6Zm7.5 1.9l4.6 4.6h-3.6a1 1 0 0 1-1-1V3.9Z\" clip-rule=\"evenodd\"></path>";

struct Node {
    name: LabelText,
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
        let mut detected = c.filename_icons.get(n.name.as_str()).filter(|v| truthy(v)).cloned();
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
    bold_italic: Font,
    shift: (f64, f64, f64, f64),
    c: Config,
    icons: &'a crate::engine::IconPacks,
    theme: paint::Theme,
}

impl Draw<'_> {
    /// `getBBox()` `(width, height)` of a `dominant-baseline: middle` text.
    fn bbox(&self, font: Font, shift: f64, text: &str) -> Result<(f64, f64)> {
        // Tabs and line breaks draw as spaces.
        crate::engine::warn_collapsed("tree view", text);
        let text = text.replace(['\t', '\n', '\r'], " ");
        Ok(match crate::text::measure::svg_line_edges_pre(self.book, font, &text, shift)? {
            Some(e) => (e.width, e.bottom - e.top),
            None => (0.0, 0.0),
        })
    }

    /// `text` laid out in the family and size `font`; `None` for text
    /// without markup, whose formulas and icons stay as written.
    fn laid(&self, text: &LabelText, (family, size): (&str, f64), bold: bool, italic: bool) -> Result<Option<TextLabel>> {
        if !text.is_rich() {
            return Ok(None);
        }
        let font = LabelFont {
            weight: if bold { 700 } else { 400 },
            italic,
            ..LabelFont::new(family, size)
        };
        label::label(self.book, self.icons, font, text, Default::default())
    }

    /// Appends the label `laid` to `parent`, starting at `x` and centred on
    /// `y`, with the class attribute `class` and the colour of `classes`.
    fn append_laid(&mut self, parent: NodeId, laid: &TextLabel, (x, y): (f64, f64), class: &str, classes: Classes) -> Result<()> {
        let at = Placed {
            x,
            y,
            baseline: Baseline::Middle,
            class,
            color: self.theme.text_color(classes),
            ..Default::default()
        };
        let g = append(&mut self.dom, parent, laid, &at)?;
        crate::output::paint::label(&mut self.dom, g, &self.theme.nested_svg);
        Ok(())
    }

    /// `getIconSVG(icon, {height: 14, width: 14})`.
    fn icon_svg(&self, icon: &str) -> Result<String> {
        let (prefix, name) = icon.split_once(':').unwrap_or(("", icon));
        let (body, size) = match (prefix, name) {
            (PREFIX, "folder") => (FOLDER.to_owned(), 24),
            (PREFIX, "file") => (FILE.to_owned(), 24),
            _ => match self.icons.registered(prefix, name, 14.0) {
                Some((svg, _)) => {
                    let mut f = crate::output::dom::Fragment::new();
                    crate::diagrams::graph::measure::append_icon_svg(&mut f, crate::output::dom::Fragment::ROOT, "14", Some(svg));
                    return Ok(self.nested_svg(f.markup()));
                }
                None => (crate::icons::builtin::unknown_icon_small(), 80),
            },
        };
        Ok(self.nested_svg(format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"14\" height=\"14\" viewBox=\"0 0 {size} {size}\">{body}</svg>"
        )))
    }

    /// `markup` with the theme's `svg` rule on its outer `<svg>` (the
    /// diagram's font, `#id svg{…}`).
    fn nested_svg(&self, mut markup: String) -> String {
        if let Some(rest) = markup.strip_prefix("<svg") {
            let end = rest.find('>').map_or(0, |at| at - usize::from(rest[..at].ends_with('/')));
            markup.insert_str("<svg".len() + end, &self.theme.nested_svg.markup());
        }
        markup
    }
}

pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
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
    // A value that is not a number is the default.
    let n = |key: &str, default: f64| crate::config::number_or(tc.get(key), default);
    let map = |key: &str| match tc.get(key) {
        Some(Value::Object(o)) => o.clone(),
        _ => serde_json::Map::new(),
    };
    let c = Config {
        row_indent: n("rowIndent", 10.0),
        padding_x: n("paddingX", 5.0),
        padding_y: n("paddingY", 5.0),
        line_thickness: n("lineThickness", 1.0),
        show_icons: tc.get("showIcons").is_some_and(crate::config::js::truthy),
        default_pack: tc["defaultIconPack"].as_str().unwrap_or("").to_owned(),
        filename_icons: map("filenameIcons"),
        extension_icons: map("extensionIcons"),
    };
    // `BaseDiagramConfig.useMaxWidth` defaults to true.
    let use_max_width = tc.get("useMaxWidth").is_none_or(crate::config::js::truthy);
    let tv = &cfg["themeVariables"];
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    // A positive pixel size; others (0, negative, unitless) are 16px, as
    // Chromium ignores the invalid declaration.
    let size = crate::diagrams::theme_px(&tv["treeView"], "labelFontSize", 16.0);
    let book = fonts.book()?;
    let regular = book.font_or_standard(family, 400, false, size)?;
    let bold = book.font_or_standard(family, 700, false, size)?;
    let italic = book.font_or_standard(family, 400, true, size)?;
    let bold_italic = book.font_or_standard(family, 700, true, size)?;
    let shift_of = |f: Font| crate::text::measure::dominant_baseline_shift(book, f, "middle");
    let mut d = Draw {
        dom: crate::diagrams::document::painted_root(id)?,
        book,
        regular,
        bold,
        italic,
        bold_italic,
        shift: (shift_of(regular)?, shift_of(bold)?, shift_of(italic)?, shift_of(bold_italic)?),
        c,
        icons,
        theme: paint::Theme::new(cfg, id).map_err(anyhow::Error::msg)?,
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
            d.theme.write(&mut d.dom, ig, Classes::ICON);
            d.dom.attr(
                ig,
                "transform",
                format!("translate({}, {})", num(indent + d.c.padding_x), num(y + d.c.padding_y)),
            );
            let markup = d.icon_svg(icon)?;
            d.dom.append_raw(ig, markup);
        }
        let label_classes = Classes::label(nodes[i].dir, nodes[i].class.as_deref());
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
        let (font, shift) = if bold && italic {
            (d.bold_italic, d.shift.3)
        } else if bold {
            (d.bold, d.shift.1)
        } else if italic {
            (d.italic, d.shift.2)
        } else {
            (d.regular, d.shift.0)
        };
        let laid = d.laid(&nodes[i].name, (family, size), bold, italic)?;
        let (lw, lh) = match &laid {
            Some(laid) => (laid.width, laid.height),
            None => d.bbox(font, shift, &nodes[i].name)?,
        };
        let height = lh + d.c.padding_y * 2.0;
        let label_x = indent + d.c.padding_x + if icon.is_some() { offset } else { 0.0 };
        if let Some(laid) = &laid {
            d.append_laid(g, laid, (label_x, y + height / 2.0), &classes, label_classes)?;
        } else {
            let label = d.dom.append(g, "text");
            d.dom.text(label, &nodes[i].name);
            d.dom.attr(label, "dominant-baseline", "middle");
            d.theme.write(&mut d.dom, label, label_classes);
            d.dom.attr(label, "class", classes);
            d.dom.attr_num(label, "x", label_x);
            d.dom.attr_num(label, "y", y + height / 2.0);
        }
        let width = lw + d.c.padding_x * 2.0 + if icon.is_some() { offset } else { 0.0 };
        nodes[i].bbox = (indent, y, width, height);
        let highlight = nodes[i]
            .class
            .as_deref()
            .is_some_and(|c| c.split(crate::parse::js_space).any(|w| w == "highlight"));
        if highlight {
            let r = d.dom.insert_first(g, "rect");
            d.dom.attr_num(r, "x", indent);
            d.dom.attr_num(r, "y", y + 1.0);
            d.dom.attr(r, "width", "0");
            d.dom.attr_num(r, "height", height - 2.0);
            d.dom.attr(r, "rx", "3");
            d.dom.attr(r, "class", "treeView-highlight-bg");
            d.theme.write(&mut d.dom, r, Classes::HIGHLIGHT);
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
            d.theme.write(&mut d.dom, t, Classes::DESCRIPTION);
            d.dom.attr_num(t, "x", desc_x);
            d.dom.attr_num(t, "y", cy);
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
            d.dom.attr_num(r, "width", w);
            total_w = total_w.max(nodes[i].bbox.0 + w + 2.0);
        }
    }
    d.dom.attr(
        svg,
        "viewBox",
        format!("-{} 0 {} {}", num(d.c.line_thickness / 2.0), num(total_w), num(total_h)),
    );
    crate::diagrams::document::configure_size(&mut d.dom, svg, use_max_width, total_w, total_h);
    crate::diagrams::document::mermaid13_root(
        &mut d.dom,
        svg,
        cfg,
        (id, "mermaid mermaid-treeView", "treeView"),
        &common.acc_title,
        &common.acc_description,
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(d.dom.document(svg, true))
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
    d.theme.write(&mut d.dom, l, Classes::LINE);
}
