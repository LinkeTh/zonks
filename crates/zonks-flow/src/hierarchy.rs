//! Scope projection preserves semantic orientation even when ranking reverses an arc.
use crate::ancestry::{Span, Tree};
use crate::{diagnostics::*, model::*};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortalKind {
    Transit,
    GroupEndpoint,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Portal {
    pub id: PortalId,
    pub edge: EdgeId,
    pub group: GroupId,
    pub kind: PortalKind,
    /// The side a group endpoint's edge requests at this border in the
    /// graph the hierarchy is built from, the input's: the sides authored
    /// cells derive (`scope::grid::sided`) are not the input's requests.
    #[serde(default)]
    pub requested: Option<Side>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Terminal {
    Item(Endpoint),
    Boundary(PortalId),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScopeSegment {
    pub edge: EdgeId,
    pub scope: ScopeId,
    pub source: Terminal,
    pub target: Terminal,
    pub min_span: u32,
}
impl ScopeSegment {
    pub fn terminal(&self, source: bool) -> Terminal {
        if source { self.source } else { self.target }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EdgePlan {
    pub edge: EdgeId,
    pub owner: ScopeId,
    pub segments: Vec<ScopeSegment>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScopePlan {
    pub id: ScopeId,
    pub group: Option<GroupId>,
    pub parent: Option<ScopeId>,
    pub direction: Direction,
    /// Containment children: nodes, then groups, each in declaration order.
    pub children: Vec<Endpoint>,
    /// Segments of the edges routed in this layout scope (empty for an open group).
    pub segments: Vec<ScopeSegment>,
    /// An open group has an edge with exactly one end inside it (an edge
    /// ending on the group itself does not count, as in Mermaid). It joins its
    /// layout scope's layering and ignores its own direction, as in Mermaid.
    /// Only lane mode, which keeps shared layers, opens groups
    /// ([`LayoutOptions::lanes`]).
    pub open: bool,
    /// The scope whose layering places this scope's children: itself for the
    /// root and a closed group, the nearest closed ancestor for an open group.
    pub layout: ScopeId,
    /// Items placed in this scope's layering: the nodes and closed groups whose
    /// containment parent maps to it, nodes before groups, each in declaration
    /// order (empty for an open group).
    pub items: Vec<Endpoint>,
    /// Its isolated items wrap into rows (`scope::ranking`,
    /// [`LayoutOptions::wrap_isolated`]): its group or a containment
    /// ancestor declares a direction, and no group from it up to that one is
    /// linked to the outside.
    pub wraps: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hierarchy {
    pub scopes: Vec<ScopePlan>,
    pub portals: Vec<Portal>,
    pub edges: Vec<EdgePlan>,
    /// The lanes in declaration order (lane mode; empty otherwise).
    #[serde(default)]
    pub lanes: Vec<GroupId>,
}
impl Hierarchy {
    /// Call after input validation. Public entry points never rely on unchecked IDs.
    pub fn build(graph: &MeasuredGraph, options: &LayoutOptions) -> Result<Self, LayoutError> {
        crate::validate::input(graph, options)?;
        Self::build_checked(graph, options)
    }
    /// [`Hierarchy::build`] of a graph `validate::input` accepted.
    pub(crate) fn build_checked(graph: &MeasuredGraph, options: &LayoutOptions) -> Result<Self, LayoutError> {
        let sem = &graph.semantic;
        let mut group_scope = BTreeMap::new();
        for (i, g) in sem.groups.iter().enumerate() {
            group_scope.insert(g.id, ScopeId((i + 1) as u32));
        }
        // Grid columns are the physical rightward ranks in every scope.
        // Grid groups always own their frames, including groups linked outside.
        let (direction, (linked, open)) = match options.placement {
            Placement::Layered => (options.direction, open_groups(sem, options.lanes)),
            Placement::Grid | Placement::Cells => (Direction::Right, Default::default()),
        };
        let mut scopes = vec![ScopePlan {
            id: ScopeId(0),
            group: None,
            parent: None,
            direction,
            children: vec![],
            segments: vec![],
            open: false,
            layout: ScopeId(0),
            items: vec![],
            wraps: false,
        }];
        for g in &sem.groups {
            let id = group_scope[&g.id];
            scopes.push(ScopePlan {
                id,
                group: Some(g.id),
                parent: Some(g.parent.map_or(ScopeId(0), |p| group_scope[&p])),
                direction,
                children: vec![],
                segments: vec![],
                open: open.contains(&g.id),
                layout: id,
                items: vec![],
                wraps: false,
            });
        }
        // Layout scopes and directions follow the containment tree,
        // independent of declaration order. As in Mermaid, a group linked to
        // the outside ignores its own direction, open or nested (an open one
        // takes its layout scope's, a nested one its parent's: its portals
        // then face its incoming and outgoing sides, where they become
        // border ports, `layering::border_ports`, but for one beside the
        // group or rotated by a repair), and descendants inherit through it.
        if options.placement == Placement::Layered {
            for (scope, g) in scopes.iter_mut().skip(1).zip(&sem.groups) {
                let mut current = Some(g.id);
                while let Some(id) = current.filter(|id| open.contains(id)) {
                    current = sem.groups[group_scope[&id].0 as usize - 1].parent;
                }
                scope.layout = current.map_or(ScopeId(0), |id| group_scope[&id]);
                let mut current = Some(g.id);
                while let Some(id) = current {
                    let g = &sem.groups[group_scope[&id].0 as usize - 1];
                    if let Some(d) = g.direction.filter(|_| !linked.contains(&id)) {
                        scope.direction = d;
                        break;
                    }
                    current = g.parent;
                }
                let mut current = options.wrap_isolated.then_some(g.id);
                while let Some(id) = current.filter(|id| !linked.contains(id)) {
                    let g = &sem.groups[group_scope[&id].0 as usize - 1];
                    if g.direction.is_some() {
                        scope.wraps = true;
                        break;
                    }
                    current = g.parent;
                }
            }
        }
        for n in &sem.nodes {
            let p = n.parent.map_or(ScopeId(0), |p| group_scope[&p]);
            scopes[p.0 as usize].children.push(Endpoint::Node(n.id));
            let layout = scopes[p.0 as usize].layout;
            scopes[layout.0 as usize].items.push(Endpoint::Node(n.id));
        }
        for g in &sem.groups {
            let p = g.parent.map_or(ScopeId(0), |p| group_scope[&p]);
            scopes[p.0 as usize].children.push(Endpoint::Group(g.id));
            if !open.contains(&g.id) {
                let layout = scopes[p.0 as usize].layout;
                scopes[layout.0 as usize].items.push(Endpoint::Group(g.id));
            }
        }
        let node_parents = node_parents(sem);
        let parent_of = |e: Endpoint| -> ScopeId {
            match e {
                Endpoint::Node(id) => node_parents[&id].map_or(ScopeId(0), |p| group_scope[&p]),
                Endpoint::Group(id) => scopes[group_scope[&id].0 as usize].parent.unwrap(),
            }
        };
        let tree = Tree::new(|s: ScopeId| scopes[s.0 as usize].parent);
        let mut portals = Vec::new();
        let mut edges = Vec::new();
        for edge in &sem.edges {
            let Span { start, end, owner } = tree.span(edge.source, edge.target, parent_of, |g| group_scope[&g]);
            let mut a = match edge.source {
                Endpoint::Group(g) => add_portal(&mut portals, edge.id, g, PortalKind::GroupEndpoint, edge.source_side),
                e => Terminal::Item(e),
            };
            let mut b = match edge.target {
                Endpoint::Group(g) => add_portal(&mut portals, edge.id, g, PortalKind::GroupEndpoint, edge.target_side),
                e => Terminal::Item(e),
            };
            // Every crossed border gets a portal identity; only a closed
            // border splits the edge, since an open group's interior belongs
            // to the layering outside it.
            let mut source_segments = Vec::new();
            let mut target_segments = Vec::new();
            for start in tree.below(start, owner) {
                let scope = &scopes[start.0 as usize];
                let p = add_portal(&mut portals, edge.id, scope.group.unwrap(), PortalKind::Transit, None);
                if !scope.open {
                    source_segments.push(ScopeSegment {
                        edge: edge.id,
                        scope: start,
                        source: a,
                        target: p,
                        min_span: 1,
                    });
                    a = p;
                }
            }
            for end in tree.below(end, owner) {
                let scope = &scopes[end.0 as usize];
                let p = add_portal(&mut portals, edge.id, scope.group.unwrap(), PortalKind::Transit, None);
                if !scope.open {
                    target_segments.push(ScopeSegment {
                        edge: edge.id,
                        scope: end,
                        source: p,
                        target: b,
                        min_span: 1,
                    });
                    b = p;
                }
            }
            source_segments.push(ScopeSegment {
                edge: edge.id,
                scope: scopes[owner.0 as usize].layout,
                source: a,
                target: b,
                min_span: edge.min_span,
            });
            source_segments.extend(target_segments.into_iter().rev());
            edges.push(EdgePlan {
                edge: edge.id,
                owner,
                segments: source_segments,
            });
        }
        for edge in &edges {
            for segment in &edge.segments {
                scopes[segment.scope.0 as usize].segments.push(segment.clone());
            }
        }
        let lanes = if options.lanes {
            sem.groups.iter().filter(|g| g.parent.is_none()).map(|g| g.id).collect()
        } else {
            vec![]
        };
        Ok(Self {
            scopes,
            portals,
            edges,
            lanes,
        })
    }
    pub fn scope(&self, group: Option<GroupId>) -> ScopeId {
        // Group scopes follow the groups' declaration order, which usually
        // matches their ids: try that slot before scanning.
        // (`GroupId(u32::MAX)` has no slot on 32-bit targets.)
        let slot = group.map_or(Some(0), |g| (g.0 as usize).checked_add(1));
        match slot.and_then(|slot| self.scopes.get(slot)) {
            Some(s) if s.group == group => s.id,
            _ => self.scopes.iter().find(|s| s.group == group).unwrap().id,
        }
    }
    /// The group of a group's scope (any scope but the root's).
    pub fn group_of(&self, scope: ScopeId) -> GroupId {
        self[scope].group.expect("a group's scope")
    }
    /// The layout scope that places a group's box or, for an open group, its members.
    pub fn outer(&self, group: GroupId) -> ScopeId {
        let parent = self[self.scope(Some(group))].parent.unwrap();
        self[parent].layout
    }
    /// Whether a group is open (laid out in its layout scope's layering).
    /// The lane index of `group` (lane mode).
    pub fn lane(&self, group: GroupId) -> Option<usize> {
        self.lanes.iter().position(|&g| g == group)
    }
    pub fn is_open(&self, group: GroupId) -> bool {
        self[self.scope(Some(group))].open
    }
    /// The plan of edge `id`, as a scan would find it.
    pub(crate) fn edge_plan(&self, id: EdgeId) -> Option<&EdgePlan> {
        match self.edges.get(id.0 as usize) {
            Some(e) if e.edge == id => Some(e),
            _ => self.edges.iter().find(|e| e.edge == id),
        }
    }
    /// The layout scope that hosts an edge's owning segment and its label.
    pub fn layout_owner(&self, edge: &EdgePlan) -> ScopeId {
        self[edge.owner].layout
    }
    pub fn project(&self, scope: ScopeId, terminal: Terminal) -> Option<Endpoint> {
        match terminal {
            Terminal::Item(item) => Some(item),
            Terminal::Boundary(id) => {
                let g = self.portals[id.0 as usize].group;
                if self[scope].group == Some(g) { None } else { Some(Endpoint::Group(g)) }
            }
        }
    }
    pub fn postorder(&self) -> Vec<ScopeId> {
        let mut order = Vec::new();
        let mut stack = vec![(ScopeId(0), false)];
        while let Some((id, done)) = stack.pop() {
            if done {
                order.push(id);
            } else {
                stack.push((id, true));
                for c in self[id].children.iter().rev() {
                    if let Endpoint::Group(g) = c {
                        stack.push((self.scope(Some(*g)), false));
                    }
                }
            }
        }
        order
    }
}
impl std::ops::Index<ScopeId> for Hierarchy {
    type Output = ScopePlan;
    fn index(&self, id: ScopeId) -> &ScopePlan {
        &self.scopes[id.0 as usize]
    }
}
/// Each node's containment parent (the first node of an id, as a scan
/// finds it).
fn node_parents(sem: &SemanticGraph) -> BTreeMap<NodeId, Option<GroupId>> {
    let mut parents = BTreeMap::new();
    for n in &sem.nodes {
        parents.entry(n.id).or_insert(n.parent);
    }
    parents
}
/// Groups linked to the outside, and the open ones among them. A group is
/// linked when an edge has exactly one end strictly inside it (Mermaid's
/// `isDescendant`): an edge ending on the group itself crosses its parents'
/// borders, not its own. Such an edge still links a nested group for its
/// direction (only) where its other end does not lie strictly inside the
/// group's parent (the parent itself counts as outside), as Mermaid 12.2.0
/// draws it: the group then takes its parent's direction; a top-level group
/// keeps its own. A linked group is open unless it is empty, is named by a rank
/// or order constraint (it needs one rank and one position) or is the endpoint
/// of an edge to itself or into its own interior: those keep a separate layout.
/// Only lane mode opens groups (outside it every group is nested): there every
/// lane (a top-level group) is linked and open, as lanes rank and order with
/// the whole layout and ignore their own direction.
fn open_groups(sem: &SemanticGraph, lanes: bool) -> (BTreeSet<GroupId>, BTreeSet<GroupId>) {
    let parents_of: BTreeMap<GroupId, Option<GroupId>> = sem.groups.iter().map(|g| (g.id, g.parent)).collect();
    let node_parents = node_parents(sem);
    let groups = Tree::new(|g: GroupId| parents_of[&g]);
    // The groups an end lies strictly inside.
    let chain = |e: Endpoint| {
        let mut set = BTreeSet::new();
        set.extend(groups.chain(match e {
            Endpoint::Node(id) => node_parents[&id],
            Endpoint::Group(id) => parents_of[&id],
        }));
        set
    };
    let mut linked = BTreeSet::new();
    for edge in &sem.edges {
        let (a, b) = (chain(edge.source), chain(edge.target));
        linked.extend(a.symmetric_difference(&b).copied());
    }
    // A group that is an edge's end, with the other end in it or on it.
    let inward = sem.edges.iter().flat_map(|e| {
        [(e.source, e.target), (e.target, e.source)]
            .into_iter()
            .filter(|&(end, other)| matches!(end, Endpoint::Group(g) if other == end || chain(other).contains(&g)))
            .map(|(end, _)| end)
    });
    let pinned: BTreeSet<Endpoint> = sem
        .rank_constraints
        .iter()
        .flat_map(|c| [c.source, c.target])
        .chain(sem.order_constraints.iter().flat_map(|c| [c.before, c.after]))
        .chain(inward)
        .collect();
    let parents: BTreeSet<GroupId> = sem
        .nodes
        .iter()
        .filter_map(|n| n.parent)
        .chain(sem.groups.iter().filter_map(|g| g.parent))
        .collect();
    let mut open: BTreeSet<GroupId> = linked
        .iter()
        .copied()
        .filter(|g| lanes && parents.contains(g) && !pinned.contains(&Endpoint::Group(*g)))
        .collect();
    // After the open groups: an edge to the group itself opens nothing.
    for e in &sem.edges {
        for (end, other) in [(e.source, e.target), (e.target, e.source)] {
            if let Endpoint::Group(g) = end
                && let Some(parent) = parents_of[&g]
                && !chain(other).contains(&parent)
            {
                linked.insert(g);
            }
        }
    }
    if lanes {
        for g in sem.groups.iter().filter(|g| g.parent.is_none()) {
            linked.insert(g.id);
            open.insert(g.id);
        }
    }
    (linked, open)
}
fn add_portal(portals: &mut Vec<Portal>, edge: EdgeId, group: GroupId, kind: PortalKind, requested: Option<Side>) -> Terminal {
    let id = PortalId(portals.len() as u32);
    portals.push(Portal {
        id,
        edge,
        group,
        kind,
        requested,
    });
    Terminal::Boundary(id)
}

#[cfg(test)]
mod tests;
