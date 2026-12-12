//! Edge and node labels: HTML label markup, SVG text lines, terminal labels
//! and the inline styles DOMPurify and the browser leave on them.
use super::Painting;
use super::edges::edge_site;
use crate::diagnostics::Site;
use crate::diagrams::graph::measure::LabelBox;
use crate::output::dom::bbox::grow;
use crate::output::dom::{Dom, NodeId};
use crate::output::svg_text::Background;
use crate::svg::Bounds as Rect;
use crate::svg::common::number as n;
use anyhow::{Context, Result};

/// `createText`'s `nodeLabelTextStyle` for SVG node labels: strokes and
/// fills removed, `color` as `fill`.
pub(crate) fn node_label_text_style(style: &str) -> String {
    let style = if style.contains("stroke:") {
        style.replacen("stroke:", "lineColor:", 1)
    } else {
        style.to_owned()
    };
    static STRIPPED: std::sync::LazyLock<[regex::Regex; 3]> = std::sync::LazyLock::new(|| {
        [r"stroke:[^;]+;?", r"stroke-width:[^;]+;?", r"fill:[^;]+;?"].map(|re| regex::Regex::new(re).expect("style regex"))
    });
    let style = STRIPPED.iter().fold(style, |style, re| re.replace_all(&style, "").into_owned());
    style.replace("color:", "fill:")
}

/// A measured HTML-layout label as SVG text (`addHtmlSpan`'s label drawn
/// natively): the label's lines in its box at the origin, with the span's
/// classes, its label styles (`fill:` counts as `color:`) and the
/// background boxes under it, appended to `parent`.
pub(crate) fn append_html_label(
    dom: &mut Dom,
    parent: NodeId,
    label: &LabelBox,
    span_class: &str,
    background: Background,
    // `createText`'s `style` (the label styles; `fill:` becomes `color:`).
    style: &str,
) -> Result<()> {
    let html = label.html.as_ref().context("SVG text labels are not painted yet")?;
    let style = style.replacen("fill:", "color:", 1);
    crate::output::svg_text::append_label(
        dom,
        parent,
        &html.text,
        &crate::output::svg_text::Look {
            class: &format!("{span_class} {}", html.classes),
            style: &style,
            background,
        },
    )
}

/// An HTML-layout edge label (`insertEdgeLabel`, `addHtmlSpan` with a
/// background): the `div.labelBkg` and, for a label with text, the `<p>`
/// over it (`nonMarkdownToHTML`/`markdownToHTML` wrap the text in one). The
/// div is the label box; where it has horizontal padding (use cases:
/// `.labelBkg { padding: 0 2px }`, measured into the box) the `<p>` and the
/// text sit inside it. The family's stylesheet fills them with the HTML
/// backgrounds (`.edgeLabel .label rect.labelBkg`/`.labelP`), not the SVG
/// labels' half-transparent `.edgeLabel rect`.
fn html_edge_label(dom: &mut Dom, parent: NodeId, label: &LabelBox, has_text: bool, style: &str) -> Result<()> {
    let text_width = label.html.as_ref().map_or(label.width, |h| h.text.width);
    let pad = (label.width - text_width) / 2.0;
    if pad <= 0.0 {
        let background = Background::Html { paragraph: has_text };
        return append_html_label(dom, parent, label, "edgeLabel", background, style);
    }
    let boxes: &[(&str, f64, f64)] = if has_text {
        &[("labelBkg", 0.0, label.width), ("labelP", pad, text_width)]
    } else {
        &[("labelBkg", 0.0, label.width)]
    };
    for &(class, x, width) in boxes {
        dom.append_with(
            parent,
            "rect",
            &[
                ("class", class),
                ("x", &n(x)),
                ("y", "0"),
                ("width", &n(width)),
                ("height", &n(label.height)),
                ("fill", "none"),
                ("style", "stroke: none;"),
            ],
        );
    }
    let inner = dom.append_with(parent, "g", &[("transform", &format!("translate({}, 0)", n(pad)))]);
    append_html_label(dom, inner, label, "edgeLabel", Background::None, style)
}

/// `insertEdgeLabel`'s `edgeTerminals` groups of edge `k` (outside the
/// tree), placed by `positionRenderedEdgeLabel` (`terminalLabelTranslate`:
/// the ELK centres) or `positionEdgeLabel` (along the path).
fn terminal_labels(p: &Painting, dom: &mut Dom, k: usize, labels_box: &mut Option<Rect>) -> Result<Vec<NodeId>> {
    let mut all = vec![];
    let measure = || p.measure.terminal_labels(&p.data.edges[k], &p.settings.diagram_type);
    let measured;
    let terminals = if let Some(saved) = p.terminals.get(k) {
        saved.work.replay(|| measure().map(drop))?;
        &saved.labels
    } else {
        measured = measure()?;
        &measured
    };
    for super::super::measure::TerminalLabel { key, text, label } in terminals {
        let centre = p.edges[k]
            .terminal_centers
            .iter()
            .find(|(c, _)| c == key)
            .map(|(_, c)| *c)
            .context("terminal label without a position")?;
        let group = dom.detached_with(
            "g",
            &[
                ("class", "edgeTerminals"),
                ("transform", &format!("translate({}, {})", n(centre.x), n(centre.y))),
            ],
        );
        let (w, h) = (label.width, label.height);
        // `setTerminalWidth`: the foreignObject's CSS size.
        let css_w = (text.encode_utf16().count() as f64 * 9.0).max(w);
        let inner = dom.append_with(
            group,
            "g",
            &[("class", "inner"), ("transform", &format!("translate({}, {})", n(-w / 2.0), n(-h / 2.0)))],
        );
        append_html_label(dom, inner, label, "edgeLabel", Background::None, "")?;
        // The CSS size is the foreignObject's box.
        let local = Rect { x: 0.0, y: 0.0, w: css_w, h };
        grow(labels_box, local.translated(-w / 2.0, -h / 2.0).translated(centre.x, centre.y));
        all.push(group);
    }
    Ok(all)
}

/// `createText`'s SVG `<text>` (`createFormattedText`): one outer tspan
/// per line (`createTspan`: `y = index * 1.1 - 0.1` em); as markup.
pub(crate) fn svg_text_lines(label: &LabelBox, style: &str) -> String {
    let mut dom = Dom::new("text");
    text_lines(&mut dom, Dom::ROOT, label, Some(style));
    dom.markup(Dom::ROOT)
}

/// [`svg_text_lines`] appended to `parent` (`style: None`: no `style`
/// attribute).
pub(crate) fn append_svg_text_lines(dom: &mut Dom, parent: NodeId, label: &LabelBox, style: Option<&str>) -> NodeId {
    let text = dom.append(parent, "text");
    text_lines(dom, text, label, style);
    text
}

/// The `<text>` element `text`'s attributes and lines.
fn text_lines(dom: &mut Dom, text: NodeId, label: &LabelBox, style: Option<&str>) {
    dom.attr(text, "y", "-10.1");
    if let Some(style) = style {
        dom.attr(text, "style", style);
    }
    for (i, line) in label.svg_lines.iter().enumerate() {
        let y = i as f64 * 1.1 - 0.1;
        let row = dom.append_with(
            text,
            "tspan",
            &[
                ("class", "text-outer-tspan row"),
                ("x", "0"),
                ("y", &format!("{}em", n(y))),
                ("dy", "1.1em"),
            ],
        );
        // `updateTextContentAndStyles`.
        for (i, word) in line.iter().enumerate() {
            let tspan = dom.append_with(
                row,
                "tspan",
                &[
                    ("font-style", if word.style.italic { "italic" } else { "normal" }),
                    ("class", "text-inner-tspan"),
                    ("font-weight", if word.style.bold { "bold" } else { "normal" }),
                ],
            );
            dom.text(tspan, &word.run_text(i));
        }
    }
}

/// The edge labels, in the order `createGraphWithElements` inserted them:
/// per visible edge, its index and its elements (outside the tree).
pub(super) fn edge_labels(
    p: &Painting,
    dom: &mut Dom,
    current: &std::cell::RefCell<Option<Site>>,
    labels_box: &mut Option<Rect>,
) -> Result<Vec<(usize, Vec<NodeId>)>> {
    let data = p.data;
    let mut labels: Vec<(usize, Vec<NodeId>)> = vec![];
    for k in 0..data.edges.len() {
        let (edge, placed) = (&data.edges[k], &p.edges[k]);
        *current.borrow_mut() = Some(edge_site(edge));
        labels.push((k, vec![]));
        let Some(label) = &p.edge_labels[k] else {
            continue;
        };
        let label_id = edge.label_data_id.as_deref().unwrap_or(&edge.id);
        // `insertEdgeLabel`: `styles2String(edge).labelStyles`, for the empty
        // label too.
        let (label_style, _) = crate::diagrams::graph::measure::edge_styles_to_strings(edge);
        // The terminal labels, edge by edge.
        let terminals = terminal_labels(p, dom, k, labels_box)?;
        let mut elements = vec![];
        if edge.label.is_empty() {
            // Not positioned (`positionEdgeLabel` skips edges without text).
            let outer = dom.detached_with("g", &[("class", "edgeLabel")]);
            let inner = dom.append_with(
                outer,
                "g",
                &[
                    ("class", "label"),
                    ("data-id", label_id),
                    ("transform", &format!("translate({}, {})", n(-label.width / 2.0), n(-label.height / 2.0))),
                ],
            );
            html_edge_label(dom, inner, label, false, &label_style)?;
            elements.push(outer);
            elements.extend(terminals);
            labels.last_mut().expect("pushed").1 = elements;
            continue;
        }
        let (x, y) = (
            placed.x.context("edge label position")?,
            // Not `positionRenderedEdgeLabel`'s half title margins: the
            // layout places the label on its route.
            placed.y.context("edge label position")?,
        );
        let outer = dom.detached_with("g", &[("class", "edgeLabel"), ("transform", &format!("translate({}, {})", n(x), n(y)))]);
        let inner = dom.append_with(
            outer,
            "g",
            &[
                ("class", "label"),
                ("data-id", label_id),
                ("transform", &format!("translate({}, {})", n(-label.width / 2.0), n(-label.height / 2.0))),
            ],
        );
        html_edge_label(dom, inner, label, true, &label_style)?;
        elements.push(outer);
        elements.extend(terminals);
        labels.last_mut().expect("pushed").1 = elements;
        let local = Rect {
            x: 0.0,
            y: 0.0,
            w: label.width,
            h: label.height,
        };
        grow(labels_box, local.translated(-label.width / 2.0, -label.height / 2.0).translated(x, y));
    }

    Ok(labels)
}
