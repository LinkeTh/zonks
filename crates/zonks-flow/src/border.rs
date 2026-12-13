//! Where a route may meet a group's border, written once per relation of
//! its edge to the group: the router blocks moves by these predicates and
//! the validator checks routes by the same border hits. Labels have one
//! relation of their own (`LabelHosts`).
use crate::{
    geometry::*,
    hierarchy::Hierarchy,
    model::{Endpoint, GroupId, NodeId, ScopeId, Side},
};
use std::collections::BTreeSet;

/// The groups an edge's label may lie in: its owner's group and the groups
/// around it. A label belongs to its edge's owner (as ELK keeps label
/// dummies in the graph of the edge's common ancestor) and stays clear of
/// every other box, open or closed, even an open box its connector crosses
/// (`Relation::Unrelated`): a label there would read as that group's. Its
/// label vertex is ordered in the owner's cluster, so an unrelated open
/// group's contiguous members (and its box, a rectangle across its layers)
/// never enclose it; the label placements beside docks and the alignment
/// moves keep to the same rule, and the validator checks it. In lane mode
/// every label lies wholly in one lane (any lane: connectors cross lanes),
/// never across a lane border.
pub(crate) struct LabelHosts {
    hosts: BTreeSet<GroupId>,
    lanes: BTreeSet<GroupId>,
}
impl LabelHosts {
    pub fn new(h: &Hierarchy, owner: ScopeId) -> Self {
        let mut hosts = BTreeSet::new();
        let mut scope = Some(owner);
        while let Some(s) = scope {
            hosts.extend(h[s].group);
            scope = h[s].parent;
        }
        Self {
            hosts,
            lanes: h.lanes.iter().copied().collect(),
        }
    }
    /// Whether the label may lie inside group `g`'s box.
    pub fn admits(&self, g: GroupId) -> bool {
        self.hosts.contains(&g) || self.lanes.contains(&g)
    }
    /// Whether group `g`'s box `bounds` keeps a label at `label` out: the
    /// label stays a clearance away from a box it may not lie in, and does
    /// not reach into a lane that does not hold all of it.
    pub fn excludes(&self, g: GroupId, bounds: Rect, label: Rect, clearance: f64) -> bool {
        if self.lanes.contains(&g) {
            return bounds.overlaps(label) && !bounds.contains_rect(label);
        }
        !self.admits(g) && bounds.inflate(clearance).overlaps(label)
    }
    pub fn is_lane(&self, g: GroupId) -> bool {
        self.lanes.contains(&g)
    }
    /// Whether no lane holds the label in lane mode (`groups`: every box).
    pub fn outside_lanes(&self, groups: &[crate::model::GroupPlacement], label: Rect) -> bool {
        !self.lanes.is_empty() && !groups.iter().any(|g| self.lanes.contains(&g.id) && g.bounds.contains_rect(label))
    }
}

/// Which ends of an edge lie strictly inside a group (an edge ending on a
/// group lies inside its ancestors, not inside the group), and whether the
/// edge ends on the group itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Ends {
    pub source: bool,
    pub target: bool,
    /// The edge ends on the group itself: it docks on the box from outside,
    /// and an open box blocks it as an area (`route::Tag::Open`).
    pub docked: bool,
}
impl Ends {
    /// How the edge's route may meet the group's border.
    pub fn relation(self) -> Relation {
        match (self.source, self.target) {
            (false, false) => Relation::Unrelated,
            (true, true) => Relation::Inside,
            (leaving, _) => Relation::OneEnd { leaving },
        }
    }
}

/// The groups an edge end lies strictly inside: an end on a group lies
/// inside its ancestors, not inside the group.
pub(crate) fn around(
    end: Endpoint,
    node_parent: impl Fn(NodeId) -> Option<GroupId>,
    group_parent: impl Fn(GroupId) -> Option<GroupId>,
) -> BTreeSet<GroupId> {
    let mut current = match end {
        Endpoint::Node(n) => node_parent(n),
        Endpoint::Group(g) => group_parent(g),
    };
    let mut groups = BTreeSet::new();
    while let Some(g) = current {
        groups.insert(g);
        current = group_parent(g);
    }
    groups
}
impl Ends {
    /// The ends of the edge `source -> target` inside group `g`, given the
    /// groups `around` each end.
    pub fn new(g: GroupId, (source, target): (Endpoint, Endpoint), (source_in, target_in): (&BTreeSet<GroupId>, &BTreeSet<GroupId>)) -> Self {
        Self {
            source: source_in.contains(&g),
            target: target_in.contains(&g),
            docked: source == Endpoint::Group(g) || target == Endpoint::Group(g),
        }
    }
}

/// An edge's relation to a group's border.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Relation {
    /// No end inside: an open group is crossed freely (as ELK draws such
    /// connectors).
    Unrelated,
    /// One end inside: the route crosses the border exactly once, outward
    /// when its source is inside (`leaving`), inward otherwise.
    OneEnd { leaving: bool },
    /// Both ends inside, as every route in a closed group's own scope: the
    /// route never meets the border.
    Inside,
}
impl Relation {
    /// Whether the move `a -> b` meets `r`'s border against the relation.
    pub fn blocks(self, r: Rect, a: Point, b: Point) -> bool {
        match self {
            Relation::Unrelated => false,
            Relation::OneEnd { leaving } => wrong_way(r, a, b, leaving),
            Relation::Inside => !hits(r, &[a, b]).is_empty(),
        }
    }
}

/// Where a route meets a box's border, with the side met: a segment
/// running through the box's interior band hits the borders it reaches.
pub(crate) fn hits(r: Rect, points: &[Point]) -> Vec<(Point, Side)> {
    let mut hits = vec![];
    for p in points.windows(2) {
        if (p[0].x - p[1].x).abs() < EPSILON && p[0].x > r.x + EPSILON && p[0].x < r.right() - EPSILON {
            for (y, side) in [(r.y, Side::Top), (r.bottom(), Side::Bottom)] {
                if y >= p[0].y.min(p[1].y) - EPSILON && y <= p[0].y.max(p[1].y) + EPSILON {
                    hits.push((Point::new(p[0].x, y), side));
                }
            }
        } else if (p[0].y - p[1].y).abs() < EPSILON && p[0].y > r.y + EPSILON && p[0].y < r.bottom() - EPSILON {
            for (x, side) in [(r.x, Side::Left), (r.right(), Side::Right)] {
                if x >= p[0].x.min(p[1].x) - EPSILON && x <= p[0].x.max(p[1].x) + EPSILON {
                    hits.push((Point::new(x, p[0].y), side));
                }
            }
        }
    }
    hits
}

/// Whether the move `a -> b` meets `r`'s border against the allowed
/// direction: entering when `leaving`, leaving otherwise. Meeting the border
/// counts as `hits` counts it.
fn wrong_way(r: Rect, a: Point, b: Point, leaving: bool) -> bool {
    let reaches = |v: f64, p: f64, q: f64| v >= p.min(q) - EPSILON && v <= p.max(q) + EPSILON;
    // Running along the border line is no crossing either way: the route
    // must cross the border once, not follow it.
    let overlap = |p: f64, q: f64, lo: f64, hi: f64| p.max(q).min(hi) - p.min(q).max(lo) > EPSILON;
    let along_side = ((a.x - b.x).abs() < EPSILON
        && ((a.x - r.x).abs() < EPSILON || (a.x - r.right()).abs() < EPSILON)
        && overlap(a.y, b.y, r.y, r.bottom()))
        || ((a.y - b.y).abs() < EPSILON && ((a.y - r.y).abs() < EPSILON || (a.y - r.bottom()).abs() < EPSILON) && overlap(a.x, b.x, r.x, r.right()));
    if along_side {
        return true;
    }
    if (a.x - b.x).abs() < EPSILON && a.x > r.x + EPSILON && a.x < r.right() - EPSILON {
        (reaches(r.y, a.y, b.y) && (b.y > a.y) == leaving) || (reaches(r.bottom(), a.y, b.y) && (b.y < a.y) == leaving)
    } else if (a.y - b.y).abs() < EPSILON && a.y > r.y + EPSILON && a.y < r.bottom() - EPSILON {
        (reaches(r.x, a.x, b.x) && (b.x > a.x) == leaving) || (reaches(r.right(), a.x, b.x) && (b.x < a.x) == leaving)
    } else {
        false
    }
}

#[cfg(test)]
mod tests;
