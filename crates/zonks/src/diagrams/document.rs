//! The SVG document every non-graph family opens and finishes the same way.
use crate::output::dom::{Dom, NodeId};
use crate::svg::common::number as num;
use anyhow::Result;

/// The svg root (`appendDivSvgG`): its id, `width="100%"`, the namespace,
/// the stylesheet and an empty first group.
pub(crate) fn svg_root(id: &str, stylesheet: &str) -> Result<Dom> {
    crate::svg::common::id_attributes(id)?;
    let mut dom = Dom::new("svg");
    let root = Dom::ROOT;
    dom.attr(root, "id", id);
    dom.attr(root, "width", "100%");
    dom.attr(root, "xmlns", "http://www.w3.org/2000/svg");
    let style = dom.append(root, "style");
    dom.text(style, stylesheet);
    dom.append(root, "g");
    Ok(dom)
}

/// The bare svg root of the families whose renderer omits the literal
/// render id `id` (restored where a native theme needs it,
/// [`crate::output::restore_scope_id`]): their id, else no attribute.
pub(crate) fn svg_root_without_default_id(id: &str) -> Result<Dom> {
    crate::svg::common::id_attributes(id)?;
    let mut dom = Dom::new("svg");
    if id != "id" {
        dom.attr(Dom::ROOT, "id", id);
    }
    Ok(dom)
}

/// `configureSvgSize(svg, height, width, useMaxWidth)`.
pub(crate) fn configure_size(dom: &mut Dom, root: NodeId, use_max_width: bool, w: f64, h: f64) {
    if use_max_width {
        dom.attr(root, "width", "100%");
        dom.attr(root, "style", format!("max-width: {}px;", num(w)));
    } else {
        dom.remove_attr(root, "width");
        dom.attr_num(root, "height", h);
        dom.attr_num(root, "width", w);
    }
}

/// `setA11yDiagramInfo` and `addSVGa11yTitleDescription`: the role, the
/// description and the title (inserted first, the title before the
/// description).
pub(crate) fn a11y(dom: &mut Dom, root: NodeId, id: &str, kind: &str, title: &str, description: &str) {
    dom.attr(root, "role", "graphics-document document");
    dom.attr(root, "aria-roledescription", kind);
    if !description.is_empty() {
        dom.attr(root, "aria-describedby", format!("chart-desc-{id}"));
        let desc = dom.insert_first(root, "desc");
        dom.attr(desc, "id", format!("chart-desc-{id}"));
        dom.text(desc, description);
    }
    if !title.is_empty() {
        dom.attr(root, "aria-labelledby", format!("chart-title-{id}"));
        let t = dom.insert_first(root, "title");
        dom.attr(t, "id", format!("chart-title-{id}"));
        dom.text(t, title);
    }
}

/// The serialized document, as the final DOMPurify pass leaves it
/// ([`Dom::document`], trimmed).
pub(crate) fn finish(dom: &Dom, root: NodeId) -> crate::output::Rendered {
    dom.document(root, true)
}
