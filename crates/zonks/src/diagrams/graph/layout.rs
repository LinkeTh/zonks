//! The layout boundary of the shared graph renderer: [`place`] builds
//! zonks-flow's measured graph from the measured layout data and lays it
//! out. Families never talk to the engine: the shared renderer measures
//! their layout data, [`place`] resolves the family-specific parts (marker
//! sizes from the family's marker definitions, group padding from its
//! configuration), and the painter reads the [`Placed`] geometry.
use super::data::{LayoutData, LayoutSettings, default_spacing};
use super::measure::Outline;
use super::placed::{NodeInput, Placed};
use crate::config::js;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use zonks_flow::{self as flow, Direction, Insets, Size};

mod entry;
mod grid;
pub(crate) use grid::{CURVES, check_placements};
mod markers;

/// A data node as the engine sees it.
pub(super) struct Item {
    /// The enclosing group's index.
    pub(super) parent: Option<usize>,
    pub(super) kind: ItemKind,
}

pub(super) enum ItemKind {
    /// A node: its layout box and the outline edges attach to.
    Node { size: Size, outline: Outline, fixed_size: bool },
    /// A group: its title box (`None` without a title), the padding between
    /// its border and its members (the top one below the title), and its own
    /// flow direction.
    Group {
        title: Option<Size>,
        padding: Insets,
        direction: Option<Direction>,
    },
    /// A group the engine does not lay out (a state's note group): no item
    /// names it as parent, and its box is that of `members` (its items, or
    /// some of them) plus `padding`.
    Wrapper { members: Vec<usize>, padding: Insets },
}

/// The measured terminal label keys in the order of an edge's terminal
/// slots: start-left, start-right, end-left, end-right.
pub(crate) const TERMINAL_KEYS: [&str; 4] = ["startLeft", "startRight", "endLeft", "endRight"];

/// `place`'s measurements: per data node the layout input, per data edge
/// the centre label size and the terminal labels.
pub(crate) struct Measured<'a> {
    pub(crate) inputs: &'a [NodeInput],
    pub(crate) edge_sizes: &'a [(f64, f64)],
    pub(crate) terminals: &'a [super::measure::MeasuredTerminals<'a>],
}

/// `data` measured as `measured` and laid out by zonks-flow; `config` is
/// the render's configuration.
pub(crate) fn place(data: &LayoutData, settings: &LayoutSettings, direction: Option<&str>, config: &Value, measured: Measured<'_>) -> Result<Placed> {
    let Measured {
        inputs,
        edge_sizes,
        terminals,
    } = measured;
    ensure!(
        inputs.len() == data.nodes.len() && edge_sizes.len() == data.edges.len() && terminals.len() == data.edges.len(),
        "one measurement per node and edge required"
    );
    // dagre's precedence (`dagre::graph::prepare`): the top-level
    // `config.nodeSpacing`, the family's setting, then `config.flowchart`;
    // 10 by default (zonks's own, `config/defaults.json`, not Mermaid's 50:
    // `zonks_defaults::GRAPH_SPACING`). A chain without a truthy value, a
    // numeric string "0" and a negative spacing (with a warning) take the
    // family's default (`default_spacing`), never a literal 0: zonks-flow's
    // work grows as the spacing nears 0 (jdi #333). A numeric string reads
    // as its number; another value warns and is 10.
    let spacing = |value: &Value, key: &str| {
        let default = f64::from(default_spacing(&settings.diagram_type, key));
        let Some(value) = layout_spacing(config, key, value) else {
            return default;
        };
        let n = crate::config::number_at(Some(&value), crate::config::zonks_defaults::GRAPH_SPACING, Some(key));
        // A numeric string "0" reads as 0, which is unset as well.
        if n <= 0.0 {
            crate::config::warn_negative(n, key, &format!("{default} is used"));
            return default;
        }
        n
    };
    let diagram_type = settings.diagram_type.as_str();
    let table = markers::table(diagram_type).with_context(|| format!("zonks-flow does not lay out {diagram_type} diagrams"))?;
    let index: std::collections::BTreeMap<&str, usize> = data.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    ensure!(index.len() == data.nodes.len(), "duplicate node identities");
    let title_margin = crate::config::number_at(
        config.pointer("/flowchart/subGraphTitleMargin/top"),
        0.0,
        Some("flowchart.subGraphTitleMargin.top"),
    );
    // Mermaid's `layout: grid`: authored cells instead of layers.
    let grid = (settings.layout_algorithm == "grid").then(|| grid::settings(config));
    if grid.is_some() {
        ensure!(diagram_type != "swimlane", "the grid layout for swimlane diagrams is not implemented");
        grid::check_placements(config)?;
    }
    let mut items = Vec::with_capacity(data.nodes.len());
    for (n, input) in data.nodes.iter().zip(inputs) {
        let parent = match n.parent_id.as_deref() {
            None => None,
            Some(id) => Some(
                *index
                    .get(id)
                    .filter(|&&p| data.nodes[p].is_group)
                    .with_context(|| format!("missing parent group {id}"))?,
            ),
        };
        let (w, h) = input.size;
        let kind = if n.is_group {
            // Groups keep at least 24px around their members, the title
            // band at least the configured title margin.
            let padding = n.padding(8.0);
            // The grid keeps Mermaid's padding (at least `grid.containerPadding`).
            let mut insets = Insets::uniform(if grid.is_some() { padding } else { padding.max(24.0) });
            insets.top = title_margin.max(padding);
            ItemKind::Group {
                // A state's note group and concurrency regions paint no
                // title (`noteGroup`, `divider`).
                title: (w > 0.0 && h > 0.0 && !matches!(n.shape.as_str(), "noteGroup" | "divider")).then(|| Size::new(w, h)),
                padding: insets,
                direction: n.dir.as_deref().filter(|d| !d.is_empty()).map(|d| direction_of(Some(d))),
            }
        } else {
            ItemKind::Node {
                size: Size::new(w, h),
                outline: input.outline.clone().context("missing measured outline")?,
                fixed_size: input.fixed_size,
            }
        };
        items.push(Item { parent, kind });
    }
    let ends = data
        .edges
        .iter()
        .map(|e| {
            Ok((
                *index.get(e.start.as_str()).context("edge source")?,
                *index.get(e.end.as_str()).context("edge target")?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    // Mermaid's `elk.keepEntryNodeOnTop` (`applyCyclicEntryConstraint`), on
    // the data's containers (before notes move to their states' scopes).
    let pins = if grid.is_none() && js::truthy_opt(config.pointer("/elk/keepEntryNodeOnTop")) {
        let parents: Vec<_> = items.iter().map(|i| i.parent).collect();
        entry::pins(&parents, &ends)?
    } else {
        vec![]
    };
    // The grid places a state's note group as Mermaid's data has it.
    let (order, same_rank) = if grid.is_some() {
        (vec![], vec![])
    } else {
        notes_beside(data, &mut items, &ends)
    };
    let lanes = if diagram_type == "swimlane" {
        lanes(data, inputs, &mut items, direction_of(direction))
    } else {
        vec![]
    };
    let mut graph = super::flow::graph(data, &items, &lanes);
    let wrapper = |i: usize| matches!(items[i].kind, ItemKind::Wrapper { .. });
    ensure!(
        ends.iter().all(|&(s, t)| !wrapper(s) && !wrapper(t)),
        "zonks-flow does not lay out edges to a note group"
    );
    let marker = |name: &str| markers::size(table, name).with_context(|| format!("zonks-flow does not support marker {name}"));
    let mut end_labels = Vec::with_capacity(data.edges.len());
    for (i, ((e, &(w, h)), terminal)) in data.edges.iter().zip(edge_sizes).zip(terminals).enumerate() {
        let span = e.minlen.unwrap_or(1.0);
        ensure!(
            span.is_finite() && span >= 0.0 && span <= u32::MAX as f64,
            "invalid minimum edge span {span} for {}",
            e.id
        );
        let mut slots = [None; 4];
        for t in &terminal.labels {
            let key = t.key;
            let slot = TERMINAL_KEYS
                .iter()
                .position(|k| *k == key)
                .with_context(|| format!("unknown terminal label {key}"))?;
            ensure!(slots[slot].is_none(), "duplicate terminal label {key}");
            slots[slot] = Some(Size::new(t.label.width, t.label.height));
        }
        let (source, target) = ends[i];
        let id = i as u32;
        let mut edge = flow::Edge::new(id, endpoint(&items, source), endpoint(&items, target));
        // The grid has no ranks to span.
        edge.min_span = if grid.is_some() { 1 } else { span.ceil() as u32 };
        edge.visible = e.thickness.as_deref() != Some("invisible");
        edge.label = Some(e.label.clone());
        let mut m = flow::EdgeMeasurement::new(id);
        m.label = (!e.label.is_empty() && w > 0.0 && h > 0.0).then(|| Size::new(w, h));
        m.source_marker = marker(&e.arrow_type_start)?;
        m.target_marker = marker(&e.arrow_type_end)?;
        // One terminal label per end, beside its dock; collapsed ones take
        // no room.
        let [source_label, target_label] = super::flow::terminal_slots(&slots)?;
        m.source_label = source_label.and_then(|k| slots[k]);
        m.target_label = target_label.and_then(|k| slots[k]);
        ensure!(
            edge.visible || (m.source_label.is_none() && m.target_label.is_none()),
            "zonks-flow does not lay out terminal labels on an invisible edge"
        );
        graph.add_edge(edge, m);
        end_labels.push(slots);
    }
    graph.semantic.order_constraints = order;
    graph.semantic.same_rank_constraints = same_rank;
    // Each entry ranks above the rest of its flow, as under ELK's `FIRST`
    // layer constraint; the engine never reverses a hard rank constraint.
    graph.semantic.rank_constraints = pins
        .into_iter()
        .map(|(entry, member)| flow::RankConstraint {
            source: endpoint(&items, entry),
            target: endpoint(&items, member),
            min_span: 1,
            provenance: None,
        })
        .collect();
    let mut options = flow::LayoutOptions {
        direction: direction_of(direction),
        node_spacing: spacing(&settings.node_spacing, "nodeSpacing"),
        rank_spacing: spacing(&settings.rank_spacing, "rankSpacing"),
        lanes: !lanes.is_empty(),
        // Mermaid's ELK flowcharts only: a state's composite always carries
        // its document's direction, and swimlanes have a layout of their own.
        wrap_isolated: diagram_type == "flowchart-v2",
        refinement: crate::engine::layout_refinement(),
        ..Default::default()
    };
    if let Some(grid) = &grid {
        graph.semantic.cells = grid.cells(data, &items)?;
        options = grid::options(grid, options);
    }
    let curve = grid.as_ref().map(|g| (g.curve, g.corner_radius));
    super::flow::apply(&graph, &options, data, &items, &ends, &end_labels, curve)
}

/// Item `i` as an edge or constraint end (a wrapper is neither).
fn endpoint(items: &[Item], i: usize) -> flow::Endpoint {
    match items[i].kind {
        ItemKind::Node { .. } => flow::Endpoint::Node(flow::NodeId(i as u32)),
        ItemKind::Group { .. } | ItemKind::Wrapper { .. } => flow::Endpoint::Group(flow::GroupId(i as u32)),
    }
}

/// A state's notes beside it. Each note sits in a `noteGroup` of its own
/// (with the state's other notes), joined to its state by an edge; the data
/// puts the group at the top level wherever the state is, so the group
/// moves to the state's scope. When the state is a node, the group becomes
/// a [`ItemKind::Wrapper`] (its notes move to the state's scope) and every
/// note shares the state's rank: `left of` notes before the state, the
/// others after it, each side in declaration order with the first nearest
/// the state. Every note also has an order constraint with the state
/// itself: the engine docks a flat edge by the constraint between its own
/// ends. The group's box surrounds the notes on its first note's side. A
/// note of a composite state stays in its group, along the flow, as
/// Mermaid's layouts draw it. `ends` are the edges' (source, target).
fn notes_beside(data: &LayoutData, items: &mut [Item], ends: &[(usize, usize)]) -> (Vec<flow::OrderConstraint>, Vec<flow::SameRankConstraint>) {
    let node = |i: usize| flow::Endpoint::Node(flow::NodeId(i as u32));
    let mut order = vec![];
    let mut same_rank = vec![];
    for (group, n) in data.nodes.iter().enumerate() {
        if !n.is_group || n.shape != "noteGroup" {
            continue;
        }
        let notes: Vec<usize> = (0..items.len()).filter(|&i| items[i].parent == Some(group)).collect();
        // Each note's state: the other end of its one edge.
        let state_of = |note: usize| {
            let mut others = ends.iter().filter_map(|&(source, target)| {
                if source == note {
                    Some(target)
                } else if target == note {
                    Some(source)
                } else {
                    None
                }
            });
            others.next().filter(|_| others.next().is_none())
        };
        let Some(state) = notes.first().and_then(|&note| state_of(note)) else {
            continue;
        };
        // The group holds only notes, so the state lies outside it.
        if notes
            .iter()
            .any(|&i| data.nodes[i].shape != "note" || !matches!(items[i].kind, ItemKind::Node { .. }) || state_of(i) != Some(state))
        {
            continue;
        }
        // The state's scope, which the group joins.
        let parent = items[state].parent;
        items[group].parent = parent;
        if !matches!(items[state].kind, ItemKind::Node { .. }) {
            // A composite state's notes stay in their group.
            continue;
        }
        let ItemKind::Group { padding, .. } = items[group].kind else {
            continue;
        };
        let (left, right): (Vec<usize>, Vec<usize>) = notes.iter().partition(|&&i| data.nodes[i].position.as_deref() == Some("left of"));
        // A box around notes on both sides would cover the state: the
        // group's box keeps to the first note's side.
        let first_left = left.first() == notes.first();
        items[group].kind = ItemKind::Wrapper {
            members: if first_left { left.clone() } else { right.clone() },
            padding,
        };
        for &note in &notes {
            items[note].parent = parent;
        }
        // Each side chains outwards from the state; a note beyond the
        // nearest also gets its own constraint with the state.
        for (side, after_state) in [(&left, false), (&right, true)] {
            let mut previous = state;
            for &note in side {
                let pair = |near: usize| {
                    let (before, after) = if after_state { (near, note) } else { (note, near) };
                    flow::OrderConstraint {
                        before: node(before),
                        after: node(after),
                        provenance: None,
                    }
                };
                order.push(pair(previous));
                if previous != state {
                    order.push(pair(state));
                }
                previous = note;
            }
        }
        same_rank.extend(notes.iter().map(|&note| flow::SameRankConstraint {
            first: node(state),
            second: node(note),
            provenance: None,
        }));
    }
    (order, same_rank)
}

/// A swimlane diagram's lanes (`lanes::prepare`): the top-level groups, in
/// reverse data order (Mermaid's `topLaneOrder`), each with the title the
/// lane painter draws (`inputs`: measured unwrapped) and the padding of
/// `prepareSwimlaneLayout`'s lanes (20px); the title stands on the border:
/// on top in vertical flows, as a rotated strip at the left in horizontal
/// ones (its box rotated, with the strip's padding).
fn lanes(data: &LayoutData, inputs: &[NodeInput], items: &mut [Item], direction: Direction) -> Vec<usize> {
    let order: Vec<usize> = (0..data.nodes.len()).rev().filter(|&i| super::lanes::is_lane(&data.nodes[i])).collect();
    for &i in &order {
        let (w, h) = inputs[i].size;
        let mut padding = Insets::uniform(20.0);
        let title = (w > 0.0 && h > 0.0).then(|| {
            if direction.horizontal() {
                padding.left = 0.0;
                Size::new(h + super::lanes::STRIP_PADDING, w)
            } else {
                padding.top = 0.0;
                Size::new(w, h)
            }
        });
        items[i].kind = ItemKind::Group {
            title,
            padding,
            direction: None,
        };
    }
    order
}

/// Mermaid's direction keyword.
fn direction_of(value: Option<&str>) -> Direction {
    match value {
        Some("LR") => Direction::Right,
        Some("RL") => Direction::Left,
        Some("BT") => Direction::Up,
        _ => Direction::Down,
    }
}

/// A layout's `key` spacing (`nodeSpacing`, `rankSpacing`) given the
/// family's own setting `own`: `config.nodeSpacing || data4Layout.nodeSpacing
/// || flowchart.nodeSpacing`, the first truthy operand; `None` where
/// JavaScript's `||` would end on a falsy last operand (0, `null`, `false`,
/// `""`, `undefined`): the caller takes the family's default then, not
/// that value (jdi #329).
fn layout_spacing(config: &Value, key: &str, own: &Value) -> Option<Value> {
    [config.get(key), Some(own), config.get("flowchart").and_then(|f| f.get(key))]
        .into_iter()
        .flatten()
        .find(|v| js::truthy(v))
        .cloned()
}
