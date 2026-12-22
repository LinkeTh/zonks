//! Clusters' paint: the cluster group, its frame and its title, with the
//! rules that reach them from the cluster's classes, look and palette
//! slot.
use super::{Arc, Family, Inherited, Layers, Painted, Style, draws, has, own, own_attributes};
use crate::output::dom::{Dom, NodeId};

/// The cluster an element belongs to, as the rules test it.
struct Cluster<'a> {
    classes: &'a str,
    look: bool,
    slot: Option<usize>,
    /// The group has `data-color-id`.
    colored: bool,
}

/// Where an element stands inside its cluster.
#[derive(Clone, Copy, Default)]
struct Place {
    child: bool,
    in_title: bool,
    /// Inside a lane's `.swimlane-title` or `.swimlane-body`.
    in_lane_part: bool,
}

impl Style {
    /// A cluster group and everything in it.
    pub(crate) fn paint_cluster(&self, dom: &mut Dom, group: NodeId, above: &Arc<Inherited>) {
        if self.family.walks_trees() {
            return self.paint_state_tree(dom, group, super::state::StatePlace::default(), None, above);
        }
        let classes = dom.get_attr(group, "class").unwrap_or_default().to_owned();
        let look = dom.get_attr(group, "data-look").is_some();
        let slot = dom
            .get_attr(group, "data-color-id")
            .and_then(|c| c.strip_prefix("color-"))
            .and_then(|n| n.parse().ok())
            .filter(|_| look);
        let colored = dom.get_attr(group, "data-color-id").is_some();
        let cluster = Cluster {
            classes: &classes,
            look,
            slot,
            colored,
        };
        let inline = own(dom, group);
        let inner = self.put_below(dom, group, &Layers::default().resolve(inline.as_ref()), above);
        let place = Place {
            child: true,
            ..Place::default()
        };
        for child in dom.children(group).to_vec() {
            self.paint_in_cluster(dom, child, &cluster, place, &inner);
        }
    }

    fn paint_in_cluster(&self, dom: &mut Dom, element: NodeId, cluster: &Cluster, place: Place, above: &Arc<Inherited>) {
        if !dom.is_element(element) {
            return;
        }
        let tag = dom.tag(element).unwrap_or_default().to_owned();
        let classes = dom.get_attr(element, "class").unwrap_or_default().to_owned();
        // Its position among its parent's elements of its tag (`:first-of-type`,
        // `:nth-of-type(2)`), where a lane rule tests it.
        let of_type = if place.in_lane_part && tag == "path" {
            let parent = dom.parent(element).expect("a placed element");
            dom.children(parent)
                .iter()
                .filter(|&&c| dom.tag(c) == Some("path"))
                .position(|&c| c == element)
                .map_or(0, |i| i + 1)
        } else {
            0
        };
        let draws = draws(dom, element, has(&classes, "label"));
        let key = self
            .key('c')
            .number(draws as u64)
            .number(above.id())
            .attributes(own_attributes(dom, element))
            .flag(place.child)
            .flag(place.in_title)
            .flag(cluster.look)
            .flag(cluster.colored)
            .number(of_type as u64)
            .some_number(cluster.slot.map(|s| s as u64))
            .text(cluster.classes)
            .text(&tag)
            .text(&classes)
            .own(dom, element);
        let paint = self.memo(key, || {
            let inline = own(dom, element);
            let paint = self.cluster_element(&tag, &classes, cluster, place, of_type).resolve(inline.as_ref());
            let attributes: Vec<(usize, &str)> = own_attributes(dom, element).collect();
            Painted::below(paint, &attributes, draws, above)
        });
        self.put(dom, element, &paint.settled);
        let inner = Place {
            child: false,
            in_title: place.in_title || has(&classes, "cluster-label"),
            in_lane_part: place.in_lane_part || has(&classes, "swimlane-title") || has(&classes, "swimlane-body"),
        };
        // Painting a child changes only its own subtree.
        for i in 0..dom.children(element).len() {
            let child = dom.children(element)[i];
            self.paint_in_cluster(dom, child, cluster, inner, &paint.settled.inner);
        }
    }

    /// The rules of one element of a cluster, in stylesheet order.
    fn cluster_element<'a>(&'a self, tag: &str, classes: &str, cluster: &Cluster, place: Place, of_type: usize) -> Layers<'a> {
        let r = &self.rules;
        let mut layers = Layers::default();
        let in_cluster = has(cluster.classes, "cluster");
        let lane = has(cluster.classes, "swimlane");
        if tag == "svg" {
            layers.push((0, 1), &r.svg);
        }
        if self.family == Family::Agentflow && cluster.look && in_cluster && matches!(tag, "rect" | "path") {
            for (slot, paint) in &r.agentflow_containers {
                if cluster.slot == Some(*slot) {
                    layers.push((3, 1), paint);
                }
            }
        }
        if self.family.flowchart_like() {
            // `genColor`: `[data-look][data-color-id="color-N"].cluster:not(.swimlane) rect`, `… path`.
            if let Some(slot) = cluster.slot.and_then(|s| r.slots.get(s))
                && in_cluster
                && !lane
                && matches!(tag, "rect" | "path")
            {
                layers.push((4, 1), &slot.cluster);
            }
            if let Some(slot) = cluster.slot.and_then(|s| r.slots.get(s))
                && in_cluster
                && lane
            {
                if tag == "rect" && (has(classes, "swimlane-title") || has(classes, "swimlane-body")) {
                    layers.push((5, 1), &slot.lane_rect);
                }
                if tag == "path" && place.in_lane_part && of_type == 2 {
                    layers.push((6, 1), &slot.lane_second_path);
                }
                if tag == "path" && place.in_lane_part && of_type == 1 {
                    layers.push((6, 1), &slot.lane_first_path);
                }
            }
            if has(classes, "label") {
                layers.push((1, 0), &r.label);
            }
            // `.cluster-label text{fill:${titleColor}}`.
            if tag == "text" && place.in_title {
                layers.push((1, 1), &r.cluster_text);
            }
            if in_cluster && tag == "rect" {
                layers.push((1, 1), &r.cluster_rect);
            }
            if in_cluster && tag == "rect" && has(cluster.classes, "flow-cluster") {
                layers.push((1, 1), &r.flow_cluster_rect);
            }
            // `.cluster text{fill:${titleColor}}`.
            if in_cluster && tag == "text" {
                layers.push((1, 1), &r.cluster_text);
            }
            if tag == "rect" && has(classes, "text") {
                layers.push((1, 1), &r.rect_text);
            }
            if has(classes, "label-icon") {
                layers.push((1, 0), &r.label_icon);
            }
            // Swimlanes' own rules (after the flowchart ones).
            if lane && in_cluster && tag == "rect" && !cluster.colored {
                layers.push((3, 1), &r.lane_rect);
            }
            if cluster.look && in_cluster && tag == "rect" {
                layers.push((2, 1), &r.lane_look_rect);
            }
            if cluster.look && in_cluster && tag == "rect" {
                layers.push((2, 1), &r.look_rect);
                if lane {
                    layers.push((3, 1), &r.look_swimlane_rect);
                }
            }
        }
        for class in &r.classes {
            if place.child && has(cluster.classes, &class.name) {
                layers.push((1, 0), &class.children);
            }
            if tag == "tspan" && has(cluster.classes, &class.name) {
                layers.push((1, 1), &class.tspan);
            }
        }
        layers
    }
}
