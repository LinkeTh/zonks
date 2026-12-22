//! Arrowheads drawn in place (Mermaid 13's `g.marker`): each marker an
//! edge names becomes a copy of the marker's content right after the edge
//! path, placed, turned and scaled as the `<marker>` drew it, with the
//! paint the marker gave its content.
use super::Painting;
use super::edges::ColoredMarker;
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::output::paint::inherit::{Draws, Inherited, Settled, settle};
use crate::output::paint::{MarkerSpec, Paint, arrowhead_clipped, inherited_differences, marker_spec, path_ends};
use anyhow::{Context, Result};
use std::sync::Arc;

/// One marker kind as its copies draw it.
pub(crate) struct Kind {
    spec: MarkerSpec,
    clips: bool,
    /// The `g.marker`'s class.
    class: String,
    /// What the copy states of the marker's own paint.
    own: Settled,
    /// The content, painted.
    content: Fragment,
}

/// The markers `marks` (attribute name, marker id) of the edge `path`
/// (painted `paint`) drawn after it, below `above`, from the marker assets
/// `assets` and the coloured clones `clones`. A path whose opacity, filter, clip or
/// mask applies to it with its markers moves into a group with them.
#[expect(clippy::too_many_arguments, reason = "an edge, its markers and what they are drawn from")]
pub(super) fn arrowheads(
    p: &Painting,
    dom: &mut Dom,
    above: &Arc<Inherited>,
    path: NodeId,
    paint: &Paint,
    marks: &[(&'static str, String)],
    assets: &Fragment,
    clones: &[ColoredMarker],
) -> Result<()> {
    if marks.is_empty() || paint.get("display") == Some("none") {
        return Ok(());
    }
    let Some(ends) = path_ends(dom.get_attr(path, "d").unwrap_or_default()) else {
        return Ok(());
    };
    let stroke_width = paint.get("stroke-width").map_or(1.0, |w| {
        let w = w.trim();
        w.strip_suffix("px").unwrap_or(w).trim().parse().unwrap_or(f64::NAN)
    });
    let moved: Vec<(&str, String)> = ["opacity", "filter", "clip-path", "mask"]
        .into_iter()
        .filter_map(|name| paint.get(name).map(|v| (name, v.to_owned())))
        .filter(|(name, v)| !(*name == "opacity" && v.trim() == "1") && v.trim() != "none")
        .collect();
    let mut after = path;
    for (name, id) in marks {
        // A clone's id stands for its colour only up to the characters
        // the id cannot hold: the colour is part of the key.
        let key = match clones.iter().find(|c| c.id == *id) {
            Some(c) => format!("{}\u{1}{id}\u{1}{}\u{1}{}\u{1}{}", above.id(), c.original, c.color, c.fill),
            None => format!("{}\u{1}{id}", above.id()),
        };
        let kind = p.style.marker_kind(&key, || kind(p, above, assets, clones, id))?;
        let end = if *name == "marker-start" { ends[0] } else { ends[1] };
        let (g, into) = arrowhead_clipped(dom, after, &kind.class, &kind.spec, Some(kind.clips), end, stroke_width);
        kind.own.write(dom, g);
        dom.append_fragment(into, &kind.content);
        after = g;
    }
    if !moved.is_empty() {
        let mut group: Vec<NodeId> = vec![path];
        let parent = dom.parent(path).context("a placed edge")?;
        let at = dom.children(parent).iter().position(|&c| c == path).context("a child")?;
        group.extend(dom.children(parent)[at + 1..].iter().take(marks.len()).copied());
        let wrap = dom.wrap(&group, "g").context("a placed edge")?;
        let transform = dom.get_attr(path, "transform").map(str::to_owned);
        for (name, value) in moved
            .iter()
            .map(|(n, v)| (*n, v.as_str()))
            .chain(transform.as_deref().map(|t| ("transform", t)))
        {
            dom.attr(wrap, name, value);
            dom.remove_attr(path, name);
        }
    }
    Ok(())
}

/// The marker `id` of the assets (or a coloured clone of one) as a kind
/// drawn below `above`.
fn kind(p: &Painting, above: &Arc<Inherited>, assets: &Fragment, clones: &[ColoredMarker], id: &str) -> Result<Kind> {
    let clone = clones.iter().find(|c| c.id == id);
    let original = clone.map_or(id, |c| c.original.as_str());
    let marker = assets
        .descendants(Fragment::ROOT)
        .into_iter()
        .find(|&n| assets.tag(n) == Some("marker") && assets.get_attr(n, "id") == Some(original))
        .with_context(|| format!("marker {original} is not defined"))?;
    let class = assets.get_attr(marker, "class").unwrap_or_default().to_owned();
    let in_defs = assets.parent(marker).is_some_and(|parent| assets.tag(parent) == Some("defs"));
    // The marker's paint: its presentation attributes under its rules.
    let attributes: Vec<(&str, &str)> = assets
        .attributes(marker)
        .filter(|(name, _)| crate::output::paint::INHERITED_NAMES.contains(name))
        .collect();
    let own = Paint::of(&attributes).over(&p.style.marker_paint(&class, original, in_defs));
    let mut content = Fragment::new();
    for &child in assets.children(marker) {
        if assets.is_element(child) {
            content.append_copy(Fragment::ROOT, assets, child);
        }
    }
    if let Some(clone) = clone {
        let color = clone.color.trim_matches(crate::parse::js_space);
        for node in content.descendants(Fragment::ROOT) {
            if matches!(content.tag(node), Some("path" | "circle" | "line")) {
                for name in ["stroke", "fill"].iter().take(if clone.fill { 2 } else { 1 }) {
                    content.attr(node, name, color);
                }
            }
        }
    }
    let mut whole = content.clone();
    for &child in &content.children(Fragment::ROOT).to_vec() {
        paint_content(p, &mut whole, child, &Arc::default());
    }
    // The marker as its geometry is read (`marker_spec`): in a group
    // holding what it inherits, with its own paint.
    let root = p.style.root();
    let mut markup = String::from("<g");
    for (name, value) in root.entries() {
        if crate::output::paint::INHERITED_NAMES.contains(&name) {
            markup.push_str(&format!(" {name}=\"{}\"", crate::output::dom::escape_attribute(&value.text)));
        }
    }
    markup.push_str("><marker");
    for (name, value) in assets.attributes(marker).filter(|(name, _)| own.get(name).is_none()) {
        markup.push_str(&format!(" {name}=\"{}\"", crate::output::dom::escape_attribute(value)));
    }
    for (name, value) in own.entries() {
        markup.push_str(&format!(" {name}=\"{}\"", crate::output::dom::escape_attribute(&value.text)));
    }
    markup.push('>');
    markup.push_str(&whole.markup());
    markup.push_str("</marker></g>");
    let (spec, clips) = marker_spec(&markup).with_context(|| format!("marker {original} cannot be drawn in place"))?;
    let class = if has_marker(&class) {
        class
    } else if class.is_empty() {
        "marker".to_owned()
    } else {
        format!("marker {class}")
    };
    // Below a group that states values for the edges, the copy says all the
    // marker's own values; else those the root does not give it already.
    let stated: Vec<(&str, Arc<str>)> = if above.id() == 0 {
        inherited_differences(&own, root)
    } else {
        crate::output::paint::INHERITED_NAMES
            .iter()
            .filter_map(|name| {
                let value = own.get(name)?;
                (above.states(name) || root.get(name) != Some(value)).then(|| (*name, value.into()))
            })
            .collect()
    };
    let stated: Vec<(&str, &str)> = stated.iter().map(|(name, value)| (*name, &**value)).collect();
    let own = settle(&Paint::of(&stated), &[], Draws::Nothing, above);
    for &child in &content.children(Fragment::ROOT).to_vec() {
        paint_content(p, &mut content, child, &own.inner);
    }
    Ok(Kind {
        spec,
        clips,
        class,
        own,
        content,
    })
}

/// A marker content element and everything in it, painted below `above`.
fn paint_content(p: &Painting, content: &mut Fragment, node: NodeId, above: &Arc<Inherited>) {
    if !content.is_element(node) {
        return;
    }
    let inner = p.style.paint_marker_content(content, node, above);
    for &child in &content.children(node).to_vec() {
        paint_content(p, content, child, &inner);
    }
}

fn has_marker(class: &str) -> bool {
    class.split_ascii_whitespace().any(|c| c == "marker")
}
