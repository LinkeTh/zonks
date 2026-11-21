//! Phase 1: arcs from segments and constraints, feedback selection and ranks;
//! also run ahead of placement for the sides of the closed children's
//! portals (`ranks_ahead`, `scope::portal_faces`).
use super::*;

/// Rank weight of an open group's span (its bottom minus its top).
const GROUP_SPAN_WEIGHT: i64 = 2;
/// Phase 1 (`rank`), reused across the layout's candidates (`Orders::ranks`):
/// a scope's ranking reads only the input, the hierarchy, the budget and of
/// a candidate's spec `Variant::label_ranks`, except where
/// the scope wraps its isolated items (`wrap_isolated`, which reads the
/// closed children's sizes and a replayed or earlier trace): such a scope
/// ranks anew.
pub(super) fn ranked(cx: &Scope<'_>, metrics: &mut QualityMetrics, diagnostics: &mut Vec<Diagnostic>) -> Result<Ranked, LayoutError> {
    if cx.scope.wraps {
        return rank(cx, true, metrics, diagnostics);
    }
    let key = rank_key(cx, true);
    let entry = match cx.orders.ranks.find(key) {
        Some(entry) => {
            // A known ranking costs what ranking it charged.
            crate::meter::charge(entry.units, crate::meter::Stage::Ranking)?;
            entry
        }
        None => {
            // The ranking's units, counted apart and then charged.
            crate::meter::check(crate::meter::Stage::Ranking)?;
            let meter = crate::meter::child();
            let mut counted = QualityMetrics::default();
            let mut noted = vec![];
            let result = crate::meter::scope(meter.clone(), || rank(cx, true, &mut counted, &mut noted));
            let units = meter.map_or(0, |m| m.spent());
            crate::meter::charge(units, crate::meter::Stage::Ranking)?;
            let entry = super::orders::RankEntry {
                ranked: result?,
                units,
                feedback_arcs: counted.feedback_arcs,
                rank_pivots: counted.rank_pivots,
                diagnostics: noted,
            };
            cx.orders.ranks.insert(key, entry.clone());
            entry
        }
    };
    metrics.feedback_arcs += entry.feedback_arcs;
    metrics.rank_pivots += entry.rank_pivots;
    diagnostics.extend(entry.diagnostics);
    Ok(entry.ranked)
}

/// The key of a scope's ranking among the candidates' (`Orders::ranks`),
/// with or without its rows (`RankKey::rows`).
fn rank_key(cx: &Scope<'_>, rows: bool) -> super::orders::RankKey {
    super::orders::RankKey {
        scope: cx.id,
        rows,
        label_ranks: cx.variant.label_ranks
            && (cx.scope.segments.iter()).any(|s| owns_label(cx, cx.graph.semantic_edge(s.edge).expect("a validated edge"))),
    }
}

/// `f` of the scope's ranking before its closed children are placed, for
/// the sides their portals face (`scope::portal_faces`), charging nothing.
/// It runs on the current thread's meter, which `portal_faces`' caller
/// limits to what remains of the candidate's budget, shared by every scope
/// ranked ahead (`meter::uncharged`). A ranking found in `Orders::ranks`
/// costs nothing here; one ranked here is kept there with its units: a
/// scope that does not wrap ranks as [`ranked`] will, so that call finds
/// and charges it; one that wraps ranks without its rows (which move only
/// isolated items, never a portal's end) under a key of its own, so each
/// layout ranks it ahead once and its own placement ranks it again with
/// its rows and charges that. Every unit spent here is therefore charged
/// again by the placements that follow (at least as many units: a wrapping
/// scope's placement repeats the work), so a meter that runs out here
/// means those placements run out too. `None` then, or when the ranking
/// fails: the scope's own ranking reports that where it ran before.
pub(super) fn ranks_ahead<R>(cx: &Scope<'_>, f: impl FnOnce(&Ranked) -> R) -> Option<R> {
    let key = rank_key(cx, !cx.scope.wraps);
    let mut f = Some(f);
    if let Some(r) = cx.orders.ranks.read(key, |e| (f.take().unwrap())(&e.ranked)) {
        return Some(r);
    }
    let meter = crate::meter::current();
    let before = meter.as_ref().map_or(0, |m| m.spent());
    let (mut metrics, mut diagnostics) = (QualityMetrics::default(), vec![]);
    let ranked = rank(cx, key.rows, &mut metrics, &mut diagnostics).ok()?;
    if meter.as_ref().is_some_and(|m| m.exceeded()) {
        return None;
    }
    let r = (f.take().unwrap())(&ranked);
    cx.orders.ranks.insert(
        key,
        super::orders::RankEntry {
            ranked,
            units: meter.map_or(0, |m| m.spent() - before),
            feedback_arcs: metrics.feedback_arcs,
            rank_pivots: metrics.rank_pivots,
            diagnostics,
        },
    );
    Some(r)
}

/// Phase 1: rank the scope's items and its open groups' tops and bottoms;
/// with `rows`, isolated items wrap into rows where the scope wraps
/// (`wrap_isolated`, the only part that reads the closed children's sizes:
/// it moves isolated items only).
pub(super) fn rank(cx: &Scope<'_>, rows: bool, metrics: &mut QualityMetrics, diagnostics: &mut Vec<Diagnostic>) -> Result<Ranked, LayoutError> {
    let Scope {
        request,
        h,
        id,
        scope,
        graph,
        ..
    } = *cx;
    // Only the scope's items are laid out. A segment ending on the scope's
    // own boundary is routed to its portal; ranking it would reserve an empty
    // rank (and its gap) inside the group for a zero-size point.
    let terms: Vec<_> = scope.items.iter().copied().map(Terminal::Item).collect();
    let n = terms.len();
    let mut clusters = crate::clusters::Clusters::new(h, id, &terms);
    // Same-rank classes rank as one vertex, their first member's: the
    // others take its rank, and a flat edge between two of them has no arc.
    let same_rank = crate::flat::SameRank::new(&graph.semantic);
    let mut rep: Vec<usize> = (0..n).collect();
    if !same_rank.is_empty() {
        let mut first = BTreeMap::new();
        for (i, term) in terms.iter().enumerate() {
            if let Terminal::Item(item) = term
                && let Some(class) = same_rank.class(*item)
            {
                rep[i] = *first.entry(class).or_insert(i);
            }
        }
    }
    // Each item's first position among the terms.
    let mut declared = BTreeMap::new();
    for (i, &item) in scope.items.iter().enumerate() {
        declared.entry(item).or_insert(i);
    }
    // Rank nodes: the items, then a top and a bottom per open group. An edge
    // to an open group itself first names the group's top; once feedback
    // selection has oriented it, it attaches to the border nearest its other
    // end (the bottom when the group comes first).
    // `own_index` is a terminal's own rank node, `index_of` its class's.
    let own_index = |term: Terminal| {
        let item = h.project(id, term)?;
        (declared.get(&item).copied()).or_else(|| match item {
            Endpoint::Group(g) => clusters.of_scope(h.scope(Some(g))).map(|c| c.start_node(n)),
            Endpoint::Node(_) => None,
        })
    };
    let index_of = |term: Terminal| own_index(term).map(|i| if i < n { rep[i] } else { i });
    let mut arcs = Vec::new();
    let mut segment_arc = Vec::with_capacity(scope.segments.len());
    // Per segment and rank constraint arc, its own ends (restored after
    // ranking).
    let mut own_ends = vec![];
    for segment in &scope.segments {
        let (Some(source), Some(target)) = (index_of(segment.source), index_of(segment.target)) else {
            segment_arc.push(None);
            continue;
        };
        if source == target {
            segment_arc.push(None);
            continue;
        }
        segment_arc.push(Some(arcs.len()));
        own_ends.push((own_index(segment.source).unwrap_or(source), own_index(segment.target).unwrap_or(target)));
        let e = graph.semantic_edge(segment.edge).expect("a validated edge");
        let min_span = if cx.variant.label_ranks && owns_label(cx, e) {
            segment.min_span.max(2)
        } else {
            segment.min_span
        };
        arcs.push(rank::Arc {
            edge: Some(segment.edge),
            source,
            target,
            // Ranks are doubled: odd ranks host label layers.
            span: min_span as i64 * 2,
            weight: e.weight as i64,
            reversed: false,
        });
    }
    for constraint in &graph.semantic.rank_constraints {
        if let (Some(&own_source), Some(&own_target)) = (declared.get(&constraint.source), declared.get(&constraint.target)) {
            let (source, target) = (rep[own_source], rep[own_target]);
            if source == target {
                // A positive span between two items of one same-rank class.
                let mut diagnostic = Diagnostic::new("hard-rank-cycle", "A hard rank constraint separates items that share a rank");
                diagnostic.scope = Some(id);
                diagnostic.provenance = constraint.provenance.clone();
                return Err(LayoutError::ConstraintConflict(diagnostic));
            }
            own_ends.push((own_source, own_target));
            arcs.push(rank::Arc {
                edge: None,
                source,
                target,
                span: constraint.min_span as i64 * 2,
                weight: 0,
                reversed: false,
            });
        }
    }
    let hard: Vec<_> = arcs.iter().filter(|a| a.edge.is_none()).cloned().collect();
    rank::longest_path(terms.len(), &hard).map_err(|_| {
        let mut diagnostic = Diagnostic::new("hard-rank-cycle", "Contradictory hard rank constraints in this scope");
        diagnostic.scope = Some(id);
        diagnostic.provenance = graph
            .semantic
            .rank_constraints
            .iter()
            .find(|c| declared.contains_key(&c.source))
            .and_then(|c| c.provenance.clone());
        LayoutError::ConstraintConflict(diagnostic)
    })?;
    // Model order: the first declared segment touching each child (its
    // source before its target), then the children's own order. A segment
    // whose ends are one child (a loop, or two members of one same-rank
    // class) is not an arc and does not order it, as Mermaid's subgraph
    // feedback pass skips self-loops (`findSubgraphFeedbackEdges`).
    let mut first_use = vec![usize::MAX; terms.len()];
    for (order, segment) in scope.segments.iter().enumerate() {
        let ends = (index_of(segment.source), index_of(segment.target));
        if ends.0.is_some() && ends.0 == ends.1 {
            continue;
        }
        for (k, term) in [segment.source, segment.target].into_iter().enumerate() {
            if let Some(i) = index_of(term).filter(|&i| i < n) {
                first_use[i] = first_use[i].min(order * 2 + k);
            }
        }
    }
    let mut model: Vec<usize> = (0..terms.len()).collect();
    model.sort_by_key(|&i| (first_use[i], i));
    let mut priority = vec![0; terms.len()];
    for (rank, &i) in model.iter().enumerate() {
        priority[i] = rank;
    }
    metrics.feedback_arcs += clusters.acyclic(&mut arcs, &priority)?;
    for a in &mut arcs {
        if a.target >= n {
            a.target = n + (a.target - n) / 2 * 2;
        }
        if a.source >= n {
            a.source = n + (a.source - n) / 2 * 2 + 1;
        }
    }
    // An open group's top and bottom enclose its items and nested groups;
    // these arcs only rank (and keep the group short) and are dropped
    // afterwards.
    let ranked = arcs.len();
    let contain = |source: usize, target: usize| rank::Arc {
        edge: None,
        source,
        target,
        span: 0,
        weight: 0,
        reversed: false,
    };
    for (i, &c) in clusters.items.iter().enumerate() {
        if let Some(c) = c.filter(|_| rep[i] == i) {
            arcs.push(contain(c.start_node(n), i));
            arcs.push(contain(i, c.end_node(n)));
        }
    }
    for (k, &parent) in clusters.parent.iter().enumerate() {
        let k = ClusterIx::new(k);
        // The group's span is weighed like two connectors: a member moves
        // toward the rest of its group when that shortens the group more
        // than it lengthens one connector pair (a request and its response).
        // A lane spans the whole layout anyway: no pull on its members.
        let weight = if clusters.lanes[k.index()].is_some() { 0 } else { GROUP_SPAN_WEIGHT };
        arcs.push(rank::Arc {
            weight,
            ..contain(k.start_node(n), k.end_node(n))
        });
        if let Some(c) = parent {
            arcs.push(contain(c.start_node(n), k.start_node(n)));
            arcs.push(contain(k.end_node(n), c.end_node(n)));
        }
    }
    // Bands: an arc between two top-level units (an item, or an open group as
    // a whole) puts its source unit entirely before its target unit, so
    // top-level groups stack along the flow instead of sharing ranks, as
    // Mermaid's ELK draws them. Edges to a group itself keep their anchors.
    let top = |v: usize| -> Option<ClusterIx> {
        let c = if v < n { clusters.items[v] } else { Some(ClusterIx::of_node(v, n)) };
        // Lanes are no units: their children stack as the top level.
        clusters.chain(c).into_iter().rfind(|&k| clusters.lanes[k.index()].is_none())
    };
    let mut bands = vec![];
    for a in &arcs[..ranked] {
        if a.edge.is_none() || a.source >= n || a.target >= n {
            continue;
        }
        let (s, t) = (top(a.source), top(a.target));
        if s == t || (s.is_none() && t.is_none()) {
            continue;
        }
        let end = s.map_or(a.source, |c| c.end_node(n));
        let start = t.map_or(a.target, |c| c.start_node(n));
        // Two ranks: items stay on even ranks (labels between).
        bands.push(rank::Arc {
            span: 2,
            ..contain(end, start)
        });
    }
    arcs.extend(bands);
    let (mut ranks, pivots, exhausted) = rank::solve(n + 2 * clusters.scopes.len(), &arcs, request.budget.rank_pivots)?;
    if arcs.iter().any(|a| ranks[a.target] - ranks[a.source] < a.span) {
        // `rank::solve` refuses infeasible arcs: its result must satisfy them.
        let mut d = Diagnostic::new("rank-feasibility", "Rank assignment violated a minimum span");
        d.scope = Some(id);
        return Err(LayoutError::Internal(d));
    }
    if rows {
        wrap_isolated(cx, &terms, &arcs, &rep, &clusters, &mut ranks);
    }
    // Each class member takes its class's rank, and each segment arc gets
    // its own item ends back (in its feedback orientation): ordering and
    // placement see the items an edge really connects. These arcs come
    // first; the arcs after them only rank.
    for i in 0..n {
        ranks[i] = ranks[rep[i]];
    }
    for (a, &(source, target)) in arcs.iter_mut().zip(&own_ends) {
        let (source, target) = if a.reversed { (target, source) } else { (source, target) };
        if a.source < n {
            a.source = source;
        }
        if a.target < n {
            a.target = target;
        }
    }
    arcs.truncate(ranked);
    metrics.rank_pivots += pivots;
    if exhausted {
        let mut d = Diagnostic::new("rank-pivot-budget", "Kept the current feasible ranking after the pivot budget");
        d.scope = Some(id);
        diagnostics.push(d);
    }
    clusters.rank(&ranks[..n])?;
    Ok(Ranked {
        terms,
        clusters,
        arcs,
        segment_arc,
        ranks,
    })
}

/// The aspect (width over height) of ELK's row placement of disconnected
/// components (`elk.aspectRatio`).
const WRAP_ASPECT: f64 = 1.6;

/// Isolated items (no arc, no same-rank partner in the scope, no order
/// constraint, no open group) would all share the first rank, a strip across
/// the flow. In a scope that wraps ([`ScopePlan::wraps`]) they are placed as
/// ELK places disconnected components, in drawn coordinates: in model order
/// left to right, a new row once an item would end past both the widest of
/// them and the square root of their area times [`WRAP_ASPECT`]. In a
/// vertical flow a row is a rank. In a horizontal one an item's place in its
/// row is its rank, so the rows share each place's width.
fn wrap_isolated(cx: &Scope<'_>, terms: &[Terminal], arcs: &[rank::Arc], rep: &[usize], clusters: &crate::clusters::Clusters, ranks: &mut [i64]) {
    let Scope {
        scope, graph, direction, o, ..
    } = *cx;
    if !scope.wraps {
        return;
    }
    let n = terms.len();
    let mut linked = vec![false; n];
    for a in arcs {
        for v in [a.source, a.target] {
            if v < n {
                linked[v] = true;
            }
        }
    }
    for (i, &r) in rep.iter().enumerate() {
        if r != i {
            linked[i] = true;
            linked[r] = true;
        }
    }
    for c in &graph.semantic.order_constraints {
        for item in [c.before, c.after] {
            if let Some(i) = terms.iter().position(|t| *t == Terminal::Item(item)) {
                linked[i] = true;
            }
        }
    }
    let isolated: Vec<usize> = (0..n).filter(|&i| !linked[i] && clusters.items[i].is_none()).collect();
    if isolated.len() < 2 {
        return;
    }
    if let Some(trace) = cx.replay {
        // A replay keeps the rows its trace was laid out with: they depend on
        // the closed children's sizes, which a replay may change. The items are
        // the first working vertices and their ranks are dense from 0, so an
        // item's rank follows from its layer's place among theirs.
        let layer_of = |i: usize| trace.layers.iter().position(|layer| layer.contains(&VertexIx::new(i)));
        if let Some(layers) = isolated.iter().map(|&i| layer_of(i)).collect::<Option<Vec<_>>>() {
            let mut distinct = layers.clone();
            distinct.sort_unstable();
            distinct.dedup();
            for (&i, layer) in isolated.iter().zip(&layers) {
                let place = distinct.partition_point(|l| l < layer);
                ranks[i] = 2 * place as i64;
            }
            return;
        }
    }
    let sizes: Vec<Size> = isolated.iter().map(|&i| cx.item_size(terms[i])).collect();
    let widest = sizes.iter().map(|s| s.width).fold(0.0, f64::max);
    let area: f64 = sizes.iter().map(|s| s.width * s.height).sum();
    let limit = widest.max(area.sqrt() * WRAP_ASPECT);
    // Gaps between neighbours in a row come from the options alone (not
    // repairs), so the rows depend on the input and the children's sizes.
    // Isolated items rank first (ranks are normalized to start at 0).
    if direction.horizontal() {
        // A rank is as wide as its widest item: every row gets as many
        // places as fit (the most of any count) when each place takes its
        // widest item.
        let width = |places: usize| {
            let widest_at = |p: usize| sizes.iter().skip(p).step_by(places).map(|s| s.width).fold(0.0, f64::max);
            (0..places).map(widest_at).sum::<f64>() + o.rank_spacing * (places - 1) as f64
        };
        let places = (2..=sizes.len()).rev().find(|&p| width(p) <= limit).unwrap_or(1);
        for (k, &i) in isolated.iter().enumerate() {
            ranks[i] = 2 * (k % places) as i64;
        }
    } else {
        // A row is a rank; its items pack independently.
        let spacing = o.node_spacing + 2.0 * o.edge_clearance;
        let (mut row, mut x) = (0i64, 0.0);
        for (&i, size) in isolated.iter().zip(&sizes) {
            if x > 0.0 && x + size.width > limit {
                (row, x) = (row + 1, 0.0);
            }
            ranks[i] = 2 * row;
            x += size.width + spacing;
        }
    }
}
