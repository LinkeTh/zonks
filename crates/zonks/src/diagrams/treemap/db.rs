//! The renderer's view of the treemap database (`parser.rs`): the class
//! definitions it reproduces and `getRoot()`'s tree as an arena.

use super::parser::{self, Node};
use super::{Class, Item};
use anyhow::{Result, ensure};

/// The class definitions, checked against what the renderer reproduces.
pub(super) fn class_defs(db: &parser::Db) -> Result<Vec<Class>> {
    fn selectors<'a>(nodes: &'a [Node], out: &mut Vec<&'a str>) {
        for n in nodes {
            out.extend(n.class_selector.as_deref());
            selectors(n.children.as_deref().unwrap_or_default(), out);
        }
    }
    let mut selected = vec![];
    selectors(&db.root.children, &mut selected);
    // Class rules reach the SVG through the stylesheet too: names that
    // match generated classes (or `:::name` plus the renderer's `x`) and
    // `display` styles would change measured or visible elements.
    for class in &db.classes {
        ensure!(
            class.styles.iter().all(|s| !s.trim().is_empty()),
            "treemap classDef statements with empty styles are not implemented"
        );
        let generated = [
            "treemapContainer",
            "treemapSection",
            "treemapSectionHeader",
            "treemapSectionLabel",
            "treemapSectionValue",
            "treemapNode",
            "treemapLeafGroup",
            "treemapLeaf",
            "treemapLabel",
            "treemapValue",
            "treemapTitle",
            "flowchart",
        ];
        let numbered = |prefix: &str| {
            class
                .id
                .strip_prefix(prefix)
                .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        };
        let selected_x = class.id.strip_suffix('x').is_some_and(|base| selected.contains(&base));
        ensure!(
            !generated.contains(&class.id.as_str()) && !numbered("leaf") && !numbered("section") && !selected_x,
            "treemap classDef names matching the renderer's classes are not implemented"
        );
        ensure!(
            !class.styles.iter().any(|s| s.split(':').next().unwrap_or("").trim() == "display"),
            "treemap class display styles are not implemented"
        );
    }
    Ok(db
        .classes
        .iter()
        .map(|c| Class {
            id: c.id.clone(),
            styles: c.styles.clone(),
            text_styles: c.text_styles.clone(),
        })
        .collect())
}

/// `getRoot()`'s nodes as an arena in pre-order, and the top-level ones.
pub(super) fn items(root: parser::Root) -> Result<(Vec<Item>, Vec<usize>)> {
    fn add(items: &mut Vec<Item>, n: Node) -> usize {
        let index = items.len();
        items.push(Item {
            name: n.name,
            value: n.value,
            children: n.children.as_ref().map(|_| vec![]),
            class_selector: n.class_selector,
            css: n.css_compiled_styles.unwrap_or_default(),
        });
        for child in n.children.unwrap_or_default() {
            let c = add(items, child);
            items[index].children.get_or_insert_with(Vec::new).push(c);
        }
        index
    }
    let mut items = vec![];
    let roots: Vec<usize> = root.children.into_iter().map(|n| add(&mut items, n)).collect();
    ensure!(!roots.is_empty(), "empty treemaps are not implemented");
    Ok((items, roots))
}
