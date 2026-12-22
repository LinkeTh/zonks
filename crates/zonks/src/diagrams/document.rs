//! The SVG document every non-graph family opens and finishes the same way.
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::Paint;
use crate::svg::common::number as num;
use anyhow::Result;

/// The svg root (`appendDivSvgG`) of a family whose painters write the
/// paint (Mermaid 13's structure): its id, `width="100%"` and the
/// namespace, with no stylesheet.
pub(crate) fn painted_root(id: &str) -> Result<Dom> {
    crate::svg::common::id_attributes(id)?;
    let mut dom = Dom::new("svg");
    let root = Dom::ROOT;
    dom.attr(root, "id", id);
    dom.attr(root, "width", "100%");
    dom.attr(root, "xmlns", "http://www.w3.org/2000/svg");
    dom.append(root, "g");
    Ok(dom)
}

/// Mermaid 13's root, as the families whose painters write the paint draw
/// it: `class` (`mermaid mermaid-<name>`, then the family's own classes),
/// `role="img"`, `aria-roledescription` (`kind`), the paint of
/// `styles.ts`'s root rule ([`crate::theme::stylesheet::root_declarations`])
/// under the family's own (`over`; `None`: no rule reached the root), and the accessible title and
/// description as `<id>-title` and `<id>-desc`.
pub(crate) fn mermaid13_root(
    dom: &mut Dom,
    root: NodeId,
    config: &serde_json::Value,
    (id, class, kind): (&str, &str, &str),
    title: &str,
    description: &str,
    over: Option<&Paint>,
) -> Result<()> {
    dom.attr(root, "class", class);
    dom.attr(root, "role", "img");
    dom.attr(root, "aria-roledescription", kind);
    if let Some(over) = over {
        let declarations = crate::theme::stylesheet::root_declarations(config).map_err(anyhow::Error::msg)?;
        Paint::checked(&declarations).over(over).write(dom, root, None);
    }
    if !description.is_empty() {
        dom.attr(root, "aria-describedby", format!("{id}-desc"));
        let desc = dom.insert_first(root, "desc");
        dom.attr(desc, "id", format!("{id}-desc"));
        dom.text(desc, description);
    }
    if !title.is_empty() {
        dom.attr(root, "aria-labelledby", format!("{id}-title"));
        let t = dom.insert_first(root, "title");
        dom.attr(t, "id", format!("{id}-title"));
        dom.text(t, title);
    }
    Ok(())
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

/// Whether the stylesheet's rules reached a root [`svg_root_without_default_id`]
/// opened: they were scoped by the root's id, which such a root lacks for
/// the render id `id` unless a native theme restores it
/// ([`crate::output::restore_scope_id`]). Its painters write the rules'
/// paint only then.
pub(crate) fn scoped_without_default_id(id: &str, config: &serde_json::Value) -> bool {
    id != "id" || crate::theme::native_variables(config).is_some()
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

/// The v13 name (`mermaid-<name>` classes) of a diagram by its v12
/// `aria-roledescription`, and the role description v13 writes.
pub(crate) fn v13_names(role: &str) -> (String, String) {
    let (name, description) = match role {
        "flowchart-v2" | "flowchart" => ("flowchart", "flowchart"),
        "swimlane" => ("flowchart", "swimlane"),
        "classDiagram" => ("class", "classDiagram"),
        "stateDiagram" => ("state statediagram", "stateDiagram"),
        "er" => ("er erDiagram", "er"),
        "requirement" => ("requirement requirementDiagram", "requirement"),
        "quadrantChart" => ("quadrant", "quadrantChart"),
        r if r.starts_with("railroad") => ("railroad railroad-diagram", r),
        r => (r, r),
    };
    (name.to_owned(), description.to_owned())
}

#[cfg(test)]
mod tests;
