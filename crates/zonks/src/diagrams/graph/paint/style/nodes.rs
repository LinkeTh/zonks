//! Nodes' paint: the node group, its shapes and its label, each element
//! with the rules that reach it from the node's classes, look and palette
//! slot (the flowchart rules, `styles.ts`' tail, the icon styles, the
//! user's classes).
use super::{Arc, Family, Inherited, Layers, Paint, Painted, Style, draws, has, own, own_attributes};
use crate::output::dom::{Dom, NodeId};

/// The node an element belongs to, as the rules test it.
pub(super) struct Node<'a> {
    /// The node group's classes.
    pub(super) classes: &'a str,
    /// The group has `data-look`.
    pub(super) look: bool,
    /// The group's `data-look` is the render's look (its rules apply).
    pub(super) this_look: bool,
    /// The group's palette slot (`data-color-id="color-N"`), with `data-look`.
    pub(super) slot: Option<usize>,
}

/// Where an element stands inside its node.
#[derive(Clone, Copy, Default)]
pub(super) struct Place {
    /// A child of the node group.
    child: bool,
    in_label: bool,
    in_label_icon: bool,
    in_outer_path: bool,
    in_solid_line: bool,
    in_collapsed_group: bool,
    in_anchor: bool,
    /// Inside an element of class `node` within the node group (a
    /// look's symbol drawn in a `g.node`).
    in_inner_node: bool,
}

impl Style {
    /// A node group and everything in it, below `above`.
    pub(crate) fn paint_node(&self, dom: &mut Dom, group: NodeId, above: &Arc<Inherited>) {
        if self.family.walks_trees() {
            return self.paint_state_tree(dom, group, super::state::StatePlace::default(), None, above);
        }
        // A linked node: the link around the node group.
        if dom.tag(group) == Some("a") {
            let inline = own(dom, group);
            let inner = self.put_below(dom, group, &Layers::default().resolve(inline.as_ref()), above);
            for child in dom.children(group).to_vec() {
                if dom.is_element(child) {
                    self.paint_node(dom, child, &inner);
                }
            }
            return;
        }
        let classes = dom.get_attr(group, "class").unwrap_or_default().to_owned();
        let look = dom.get_attr(group, "data-look").is_some();
        let slot = dom
            .get_attr(group, "data-color-id")
            .and_then(|c| c.strip_prefix("color-"))
            .and_then(|n| n.parse().ok())
            .filter(|_| look);
        let this_look = r_look(self, dom.get_attr(group, "data-look"));
        let node = Node {
            classes: &classes,
            look,
            this_look,
            slot,
        };
        let inline = own(dom, group);
        let mut layers = Layers::default();
        let r = &self.rules;
        if self.family.flowchart_like() && has(&classes, "node") && has(&classes, "clickable") {
            layers.push((2, 0), &r.clickable);
        }
        let paint = layers.resolve(inline.as_ref());
        let inner = self.put_below(dom, group, &paint, above);
        let place = Place {
            child: true,
            in_anchor: has(&classes, "anchor"),
            ..Place::default()
        };
        for child in dom.children(group).to_vec() {
            self.paint_in_node(dom, child, &node, place, &inner);
        }
    }

    /// `element` (in a node) and its descendants.
    fn paint_in_node(&self, dom: &mut Dom, element: NodeId, node: &Node, place: Place, above: &Arc<Inherited>) {
        if !dom.is_element(element) || self.paint_embedded(dom, element, above) {
            return;
        }
        // What the paint depends on, read from the element before it is
        // painted (borrowed until then).
        let (paint, inner) = {
            let tag = dom.tag(element).unwrap_or_default();
            let classes = dom.get_attr(element, "class").unwrap_or_default();
            let shape_tag = dom.get_attr(element, "data-shape").filter(|_| tag == "path");
            let bits = [
                place.child,
                place.in_label,
                place.in_label_icon,
                place.in_outer_path,
                place.in_solid_line,
                place.in_collapsed_group,
                place.in_anchor,
                place.in_inner_node,
                node.look,
                node.this_look,
            ]
            .iter()
            .fold(0u16, |acc, &b| acc << 1 | u16::from(b));
            let draws = draws(dom, element, has(classes, "label"));
            let key = self
                .key('n')
                .number(u64::from(bits))
                .number(draws as u64)
                .number(above.id())
                .attributes(own_attributes(dom, element))
                .some_number(node.slot.map(|s| s as u64))
                .text(node.classes)
                .text(tag)
                .text(classes)
                .text(shape_tag.unwrap_or(""))
                .own(dom, element);
            let paint = self.memo(key, || {
                let inline = own(dom, element);
                let paint = self.node_element(tag, classes, shape_tag, node, place).resolve(inline.as_ref());
                let attributes: Vec<(usize, &str)> = own_attributes(dom, element).collect();
                Painted::below(paint, &attributes, draws, above)
            });
            let inner = if classes.is_empty() {
                Place { child: false, ..place }
            } else {
                Place {
                    child: false,
                    in_label: place.in_label || has(classes, "label"),
                    in_label_icon: place.in_label_icon || has(classes, "label-icon"),
                    in_outer_path: place.in_outer_path || has(classes, "outer-path"),
                    in_solid_line: place.in_solid_line || has(classes, "solid-line"),
                    in_collapsed_group: place.in_collapsed_group || has(classes, "collapsed-group"),
                    in_anchor: place.in_anchor || has(classes, "anchor"),
                    in_inner_node: place.in_inner_node || has(classes, "node"),
                }
            };
            (paint, inner)
        };
        self.put(dom, element, &paint.settled);
        super::expand_raw(dom, element);
        // Painting a child changes only its own subtree.
        for i in 0..dom.children(element).len() {
            let child = dom.children(element)[i];
            self.paint_in_node(dom, child, node, inner, &paint.settled.inner);
        }
    }

    /// The rules of one element of a node (tag `tag`, classes `classes`),
    /// in stylesheet order.
    pub(super) fn node_element<'a>(&'a self, tag: &str, classes: &str, shape_tag: Option<&str>, node: &Node, place: Place) -> Layers<'a> {
        let r = &self.rules;
        let mut layers = Layers::default();
        // A rule naming shape tags, with its twin for a shape the look
        // redrew as a path (`path[data-shape="<tag>"]`, one attribute more).
        let twin = shape_tag.filter(|_| r.reshapes);
        let on = |layers: &mut Layers<'a>, tags: &[&str], (b, c): (u8, u8), paint: &'a Paint| {
            if tags.contains(&tag) {
                layers.push((b, c), paint);
            }
            if let Some(shape) = twin
                && tags.contains(&shape)
                && super::RESHAPED_TAGS.contains(&shape)
            {
                layers.push((b + 1, c), paint);
            }
        };
        // `.node X`: the node group, or a `g.node` inside it.
        let in_node = has(node.classes, "node") || place.in_inner_node;
        // `[data-look].node X`: the node group itself bears both.
        let look_node = has(node.classes, "node");
        let icon_or_image = has(node.classes, "icon-shape") || has(node.classes, "image-shape");
        if tag == "svg" {
            layers.push((0, 1), &r.svg);
        }
        if self.family == Family::Agentflow && node.look && look_node {
            for (kind, paint) in &r.agentflow_kinds {
                if has(node.classes, &format!("af-kind-{kind}")) {
                    on(&mut layers, &["rect", "path", "polygon"], (3, 1), paint);
                }
            }
            for (slot, paint) in &r.agentflow_containers {
                if node.slot == Some(*slot) {
                    on(&mut layers, &["rect", "path"], (3, 1), paint);
                }
            }
        }
        if self.family.flowchart_like() {
            // The palette slots come first (`genColor` opens the sheet).
            if let Some(slot) = node.slot.and_then(|s| r.slots.get(s))
                && look_node
            {
                if has(classes, "collapsed-group") {
                    layers.push((4, 0), &slot.collapsed_group);
                }
                if tag == "path" && place.in_collapsed_group {
                    layers.push((4, 1), &slot.collapsed_group);
                }
                if has(classes, "collapsed-indicator") {
                    layers.push((4, 0), &slot.collapsed_indicator);
                }
                if has(classes, "collapsed-separator") {
                    layers.push((4, 0), &slot.collapsed_separator);
                }
            }
            if has(classes, "label") {
                layers.push((1, 0), &r.label);
            }
            if tag == "text" && place.in_label {
                layers.push((1, 1), &r.label_text);
            }
            if in_node {
                on(&mut layers, &["rect", "circle", "ellipse", "polygon", "path"], (1, 1), &r.node_shape);
            }
            if (in_node && tag == "text" && place.in_label) || (icon_or_image && has(classes, "label")) {
                // `.node .label text` (0,2,1) or `.image-shape .label` (0,2,0).
                let specificity = if in_node && tag == "text" && place.in_label { (2, 1) } else { (2, 0) };
                layers.push(specificity, &r.middle);
            }
            if tag == "path" && place.in_anchor {
                layers.push((2, 1), &r.anchor_path);
            }
            if has(classes, "arrowheadPath") {
                layers.push((1, 0), &r.arrowhead_path);
            }
            if in_node && has(classes, "collapsed-indicator") {
                layers.push((2, 0), &r.collapsed_indicator);
            }
            if in_node && has(classes, "collapsed-separator") {
                layers.push((2, 0), &r.collapsed_separator);
            }
            if has(classes, "text") {
                on(&mut layers, &["rect"], (1, 1), &r.rect_text);
            }
            if icon_or_image && place.in_label {
                on(&mut layers, &["rect"], (2, 1), &r.icon_label_rect);
            }
            // `getIconStyles()`.
            if has(classes, "label-icon") {
                layers.push((1, 0), &r.label_icon);
            }
            if in_node && tag == "path" && place.in_label_icon {
                layers.push((2, 1), &r.label_icon_path);
            }
            // The shared tail.
            if node.look && look_node {
                on(&mut layers, &["rect", "polygon"], (2, 1), &r.look_rect);
                if tag == "path" {
                    layers.push((2, 1), &r.look_path);
                }
                if has(classes, "outer-path") {
                    layers.push((3, 0), &r.look_outer_path);
                }
                if tag == "path" && place.in_solid_line {
                    layers.push((3, 1), &r.look_solid_line_path);
                }
                on(&mut layers, &["circle"], (2, 1), &r.look_circle);
            }
            if node.look && has(node.classes, "icon-shape") && has(classes, "icon") {
                layers.push((3, 0), &r.look_icon);
            }
            // The look's own rules (`cargo xtask looks`).
            if node.this_look && look_node {
                for (target, paint) in &r.look_paints {
                    match target {
                        crate::looks::LookTarget::NodeTags(tags) => on(&mut layers, tags, (2, 1), paint),
                        crate::looks::LookTarget::NodeClass(class) if has(classes, class) => layers.push((3, 0), paint),
                        crate::looks::LookTarget::NodeClasses(list) if list.iter().any(|c| has(classes, c)) => layers.push((3, 0), paint),
                        _ => {}
                    }
                }
            }
            // Our rules for the HTML label boxes.
            if icon_or_image && place.in_label {
                if has(classes, "labelBkg") {
                    on(&mut layers, &["rect"], (3, 1), &r.icon_label_bkg);
                }
                if has(classes, "labelP") {
                    on(&mut layers, &["rect"], (3, 1), &r.icon_label_p);
                }
            }
        }
        // The user's classes.
        for class in &r.classes {
            if place.child && has(node.classes, &class.name) {
                layers.push((1, 0), &class.children);
            }
            if tag == "tspan" && has(node.classes, &class.name) {
                layers.push((1, 1), &class.tspan);
            }
        }
        layers
    }
}

/// Whether a node's `data-look` names the render's look.
fn r_look(style: &Style, look: Option<&str>) -> bool {
    look.is_some_and(|l| style.rules.look_name == Some(l))
}
