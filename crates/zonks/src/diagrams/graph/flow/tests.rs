use crate::{
    Options,
    config::{ConfigState, RenderConfig, Resolved},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
fn render_with(source: &str, options: &Options) -> anyhow::Result<String> {
    let mut state = ConfigState::new();
    state.initialize(&options.config).unwrap();
    let resolved = Resolved::render(&state, source).map_err(anyhow::Error::msg)?;
    let config = RenderConfig {
        user: options.config.clone(),
        resolved,
    };
    crate::diagrams::flowchart::general::render(
        source,
        &options.id,
        &config,
        &crate::fonts::RenderFonts::new(&options.fonts, None),
        &crate::engine::NO_ICON_PACKS,
    )
}
/// What a zonks-flow render of `source` recorded, with shared layers
/// (linked subgraphs open; the default nests).
fn inspected_shared(source: &str, id: &str) -> crate::inspect::Inspection {
    crate::inspect::with_shared_groups(true, || inspected(source, id))
}
/// What a zonks-flow render of `source` recorded.
fn inspected(source: &str, id: &str) -> crate::inspect::Inspection {
    let options = Options {
        id: id.into(),
        config: json!({"layout": "zonks-flow", "handDrawnSeed": 1}),
        ..Default::default()
    };
    let (svg, inspection) = crate::inspect::capture(|| render_with(source, &options));
    svg.unwrap();
    inspection
}
/// Node centers of a zonks-flow layout, nested or with shared layers.
fn centers(source: &str, nested: bool) -> BTreeMap<String, (f64, f64)> {
    let mut inspection = if nested {
        inspected(source, "direction")
    } else {
        inspected_shared(source, "direction")
    };
    let layout = inspection.layouts.pop().unwrap();
    layout.nodes.into_iter().map(|n| (n.id, (n.x, n.y))).collect()
}
#[test]
fn token_exchange_orders_groups_without_detours() {
    // Four linked systems in an LR flow. Their declared TB directions must
    // not force the signing-keys and order links to cross in either mode.
    let source = "flowchart LR
        subgraph IDP
            direction TB
            OP
            JWKS
        end
        subgraph APP
            direction TB
            FE --- BE
        end
        subgraph PLAT
            direction TB
            API --> AUTH
        end
        subgraph SYS
            direction TB
            ACC
            GW
        end
        USER --> FE
        BE --> OP
        OP -.-> BE
        BE --> AUTH
        AUTH --> JWKS
        AUTH --> ACC
        AUTH -.-> BE
        BE --> API
        API --> GW";
    for shared in [true, false] {
        let mut inspection = if shared {
            inspected_shared(source, "order")
        } else {
            inspected(source, "order")
        };
        let metrics = inspection.flow_metrics.pop().unwrap();
        assert_eq!(metrics.crossings, 0, "shared {shared}");
    }
}
#[test]
fn a_subgraph_first_named_as_a_node_paints_after_its_parent() {
    // B is named inside A before it is declared as a subgraph: its frame
    // must be painted after A's, or A's frame covers it.
    let options = Options {
        config: json!({"layout": "zonks-flow", "handDrawnSeed": 1}),
        ..Default::default()
    };
    let svg = render_with("flowchart LR\n  a --> b\n  subgraph A\n  B\n  end\n  subgraph B\n  b\n  end\n", &options).unwrap();
    let at = |id: &str| svg.find(&format!("-{id}\" data-look")).unwrap();
    assert!(at("A") < at("B"));
}
#[test]
fn a_visible_edge_is_routed_or_fails_explicitly() {
    // An edge to a group: either zonks-flow routes it, or the layout
    // fails naming the edge; it is never silently dropped.
    let options = Options {
        config: json!({"layout": "zonks-flow", "handDrawnSeed": 1}),
        ..Default::default()
    };
    match render_with("flowchart TD\n subgraph G\n a\n end\n b --> G", &options) {
        Ok(svg) => {
            let doc = roxmltree::Document::parse(&svg).unwrap();
            let edge = doc
                .descendants()
                .find(|n| n.attribute("data-edge") == Some("true"))
                .expect("the edge is painted");
            let d = edge.attribute("d").unwrap_or_default();
            assert!(d.contains('L') || d.contains('C'), "unrouted edge: {d}");
        }
        Err(e) => {
            let message = format!("{e:#}");
            assert!(message.contains("no route for the visible edge b --> G"), "{message}");
        }
    }
}
#[test]
fn er_spacing_follows_the_top_level_node_spacing() {
    // As under dagre, a top-level `nodeSpacing` wins over the spacing ER
    // sets: B and C share a rank, so the drawing widens.
    let source = "erDiagram\n  A ||--o{ B : has\n  A ||--o{ C : has\n";
    let width = |config: Value| {
        let options = Options {
            config,
            ..Default::default()
        };
        let svg = crate::render_with(source, &options).unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let view_box = doc.root_element().attribute("viewBox").unwrap();
        view_box.split_whitespace().nth(2).unwrap().parse::<f64>().unwrap()
    };
    let default = width(json!({"layout": "zonks-flow", "handDrawnSeed": 1}));
    let wide = width(json!({"layout": "zonks-flow", "handDrawnSeed": 1, "nodeSpacing": 400}));
    assert!(wide > default + 100.0, "{default} {wide}");
}
#[test]
fn an_unlinked_member_stays_beside_its_group_mate() {
    // Upstream issue 7213: N21 has no edges and nothing to align with;
    // it must not drift to the far end of its layer and stretch G2 (both
    // modes).
    for nested in [false, true] {
        let centers = centers(
            "flowchart LR\n  subgraph G1\n  N00\n  N11\n  N12\n  N13\n  end\n  subgraph G2\n  N21\n  N22\n  end\n  N00 --- N01 & N02 & N03 & N04 & N05\n  N00 --- N11 & N12 & N13 & N22\n  N11 --- N22\n  N11 --- N22\n  N11 --- N22\n  N11 --- N22\n  N11 --- N22\n",
            nested,
        );
        let (a, b) = (centers["N21"], centers["N22"]);
        assert!((a.1 - b.1).abs() < 120.0, "{nested}: {a:?} {b:?}");
    }
}
#[test]
fn subgraph_direction_applies_only_without_outside_links() {
    // Mermaid ignores `direction` once a subgraph links outside it, and so
    // do both modes: the subgraph takes its parent's.
    let linked = "flowchart LR\n  X --> A\n  subgraph G\n    direction TB\n    A --> B\n  end\n";
    for nested in [false, true] {
        let centers = centers(linked, nested);
        let (a, b) = (centers["A"], centers["B"]);
        assert!(b.0 > a.0 + 1.0 && (a.1 - b.1).abs() < 1.0, "{nested}: {a:?} {b:?}");
    }
    // An unlinked subgraph keeps its own direction. An edge to the subgraph
    // itself does not cross its border (as in Mermaid): it keeps its own
    // direction, also between two subgraphs. Both modes.
    for source in [
        "flowchart LR\n  X --> Y\n  subgraph G\n    direction TB\n    A --> B\n  end\n",
        "flowchart LR\n  X --> G\n  subgraph G\n    direction TB\n    A --> B\n  end\n",
        "flowchart LR\n  subgraph H\n    direction TB\n    C --> D\n  end\n  subgraph G\n    direction TB\n    A --> B\n  end\n  H ~~~ G\n",
    ] {
        for nested in [false, true] {
            let closed = centers(source, nested);
            let (a, b) = (closed["A"], closed["B"]);
            assert!(b.1 > a.1 + 1.0 && (a.0 - b.0).abs() < 1.0, "{a:?} {b:?}");
        }
    }
}
/// A state's notes share its rank, `left of` before it and `right of`
/// after it, in both flow directions.
#[test]
fn state_notes_lie_beside_their_state() {
    let translate = |svg: &str, id: &str| -> (f64, f64) {
        let doc = roxmltree::Document::parse(svg).unwrap();
        let node = doc
            .descendants()
            .find(|n| n.attribute("id").is_some_and(|i| i.ends_with(id)) && n.attribute("class").is_some_and(|c| c.starts_with("node")))
            .unwrap_or_else(|| panic!("{id}"));
        let t = node.attribute("transform").unwrap();
        let (x, y) = t.trim_start_matches("translate(").trim_end_matches(')').split_once(',').unwrap();
        (x.trim().parse().unwrap(), y.trim().parse().unwrap())
    };
    for (direction, horizontal) in [("", false), ("direction LR\n", true)] {
        let source = format!("stateDiagram-v2\n{direction}A --> B\nnote left of A : left\nnote right of A : right\n");
        let options = crate::Options {
            config: json!({"layout": "zonks-flow"}),
            ..Default::default()
        };
        let svg = crate::render_with(&source, &options).unwrap();
        let state = translate(&svg, "-state-A-2");
        let left = translate(&svg, "A----note-1");
        let right = translate(&svg, "A----note-2");
        let split = |p: (f64, f64)| if horizontal { (p.0, p.1) } else { (p.1, p.0) };
        assert_eq!(split(left).0, split(state).0, "{direction}");
        assert_eq!(split(right).0, split(state).0, "{direction}");
        assert!(split(left).1 < split(state).1, "{direction}");
        assert!(split(state).1 < split(right).1, "{direction}");
    }
}

/// Several notes on each side of a state, also of a state inside a
/// composite state: all share the state's rank, the first-declared nearest
/// the state, and the notes of the nested state lie inside the composite.
#[test]
fn several_and_nested_state_notes_lie_beside_their_state() {
    let boxes = |svg: &str| -> BTreeMap<String, (f64, f64, f64, f64)> {
        let doc = roxmltree::Document::parse(svg).unwrap();
        let mut out = BTreeMap::new();
        for n in doc.descendants() {
            let (Some(id), Some(class)) = (n.attribute("id"), n.attribute("class")) else {
                continue;
            };
            if class.starts_with("node") {
                let t = n.attribute("transform").unwrap();
                let (x, y) = t.trim_start_matches("translate(").trim_end_matches(')').split_once(',').unwrap();
                let (x, y): (f64, f64) = (x.trim().parse().unwrap(), y.trim().parse().unwrap());
                out.insert(id.to_owned(), (x, y, x, y));
            } else if class.contains("cluster") {
                let rect = n.children().find(|c| c.has_tag_name("rect")).unwrap();
                let f = |a: &str| rect.attribute(a).unwrap().parse::<f64>().unwrap();
                let (x, y) = (f("x"), f("y"));
                out.insert(id.to_owned(), (x, y, x + f("width"), y + f("height")));
            }
        }
        out
    };
    // The box whose id, without its trailing `-<count>`, ends with `name`.
    let find = |b: &BTreeMap<String, (f64, f64, f64, f64)>, name: &str| {
        *b.iter()
            .find(|(id, _)| id.rsplit_once('-').is_some_and(|(s, _)| s.ends_with(name)))
            .unwrap_or_else(|| panic!("{name} in {:?}", b.keys()))
            .1
    };
    for (direction, horizontal) in [("", false), ("direction LR\n", true)] {
        for nested in [false, true] {
            let body = "A --> B\nnote left of A : l1\nnote left of A : l2\nnote right of A : r1\nnote right of A : r2\nnote right of A : r3\n";
            let source = if nested {
                format!("stateDiagram-v2\n{direction}X --> C\nstate C {{\n{direction}{body}}}\n")
            } else {
                format!("stateDiagram-v2\n{direction}{body}")
            };
            let options = crate::Options {
                config: json!({"layout": "zonks-flow"}),
                ..Default::default()
            };
            let svg = crate::render_with(&source, &options).unwrap_or_else(|e| panic!("{source}: {e:#}"));
            let b = boxes(&svg);
            let split = |p: (f64, f64, f64, f64)| {
                if horizontal { (p.0, p.1) } else { (p.1, p.0) }
            };
            let state = split(find(&b, "-state-A"));
            // The notes in declaration order (their ids count on).
            let mut notes: Vec<(u32, (f64, f64, f64, f64))> = b
                .iter()
                .filter_map(|(id, &r)| {
                    let (_, n) = id.split_once("A----note-")?;
                    Some((n.parse().ok()?, r))
                })
                .collect();
            notes.sort_by_key(|n| n.0);
            assert_eq!(notes.len(), 5, "{source}");
            let note = |n: usize| notes[n - 1].1;
            let across = |n: usize| {
                let p = split(note(n));
                assert_eq!(p.0, state.0, "{source}: note {n} off the state's rank");
                p.1
            };
            // Notes 1, 2 left (1 nearest), 3..5 right (3 nearest).
            let [l1, l2, r1, r2, r3] = [1, 2, 3, 4, 5].map(across);
            assert!(l2 < l1 && l1 < state.1, "{source}");
            assert!(state.1 < r1 && r1 < r2 && r2 < r3, "{source}");
            if nested {
                let c = find(&b, "-state-C");
                for n in 1..=5 {
                    let (x, y, ..) = note(n);
                    assert!(c.0 < x && x < c.2 && c.1 < y && y < c.3, "{source}: note {n} outside the composite state");
                }
            }
        }
    }
}

/// The note group of a composite state inside another composite state lies
/// in the outer one.
#[test]
fn a_nested_composite_states_note_lies_in_its_scope() {
    let source = "stateDiagram-v2\nX --> P\nstate P {\nY --> C\nstate C {\nA --> B\n}\nnote right of C : n\n}\n";
    let options = crate::Options {
        config: json!({"layout": "zonks-flow"}),
        ..Default::default()
    };
    let svg = crate::render_with(source, &options).unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let rect = |name: &str| {
        let g = doc
            .descendants()
            .find(|n| {
                n.attribute("class").is_some_and(|c| c.contains("cluster"))
                    && n.attribute("id")
                        .is_some_and(|i| i.rsplit_once('-').is_some_and(|(s, _)| s.ends_with(name)))
            })
            .unwrap_or_else(|| panic!("{name}"));
        let rect = g.children().find(|c| c.has_tag_name("rect")).unwrap();
        let f = |a: &str| rect.attribute(a).unwrap().parse::<f64>().unwrap();
        (f("x"), f("y"), f("x") + f("width"), f("y") + f("height"))
    };
    let outer = rect("-state-P");
    let note = rect("C----parent");
    assert!(
        outer.0 < note.0 && note.2 < outer.2 && outer.1 < note.1 && note.3 < outer.3,
        "{outer:?} {note:?}"
    );
}
#[test]
fn collapsed_terminal_labels_sit_at_their_dock() {
    // `<br>` alone measures zero wide: the engine lays out no box for it,
    // the painter still gets a centre (the dock), beside a laid-out label.
    for (source, expected) in [
        ("classDiagram\nA \"<br>\" --> B", 1),
        ("classDiagram\nA \"<br>\" --> \"1\" B", 2),
        ("classDiagram\nA \"1\" --> \"<br>\" B", 2),
    ] {
        let svg = crate::render_with(source, &Options::default()).expect(source);
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let terminals = doc.descendants().filter(|n| n.attribute("class") == Some("edgeTerminals")).count();
        assert_eq!(terminals, expected, "{source}");
    }
}
#[test]
fn a_title_is_painted_where_the_layout_floats_it() {
    // Shared layers: the groups are open, every route enters a box's top.
    let source = "flowchart TD\n subgraph Main\n a[Open] --> b[Choose]\n end\n subgraph Red\n c[Red job] --> d[(Red data)]\n end\n subgraph Green\n e[Green job] --> f[(Green data)]\n end\n subgraph Blue\n g[Blue job] --> h[(Blue data)]\n end\n b --> c\n b --> e\n b --> g\n";
    assert_eq!(painted_titles(source, false), (3, 3));
    // Nested (the default): a closed group's title floats beside the top
    // border ports of the routes entering it.
    let fan = "flowchart TD\n a --> m\n b --> m\n c --> m\n subgraph G[A fairly long subgraph title]\n m[Member node]\n end\n";
    let (_, floated) = painted_titles(fan, true);
    assert_eq!(floated, 1);
}
/// Renders `source` nested or with shared layers, checks that
/// every title is painted where the layout placed it and that no route
/// entering a box's top crosses its title band; returns how many routes
/// entered beside a title and how many titles floated off-centre.
fn painted_titles(source: &str, nested: bool) -> (usize, usize) {
    // cli-page/flowchart: the routes into Red, Green and Blue enter at their
    // members' centres. The titles float beside the entries; painted
    // centred, they would stand over the routes.
    let options = Options {
        id: "float".into(),
        config: json!({"layout": "zonks-flow", "handDrawnSeed": 1}),
        ..Default::default()
    };
    let (svg, mut inspection) = crate::inspect::with_shared_groups(!nested, || crate::inspect::capture(|| render_with(source, &options)));
    let svg = svg.unwrap();
    let layout = inspection.layouts.pop().unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let clearance = zonks_flow::LayoutOptions::default().edge_clearance;
    // Every route's vertical runs (x, top, bottom).
    let mut runs = vec![];
    for path in doc.descendants().filter(|n| n.attribute("data-edge") == Some("true")) {
        use svgtypes::PathSegment::{LineTo, MoveTo, Quadratic};
        let mut previous = (0.0_f64, 0.0_f64);
        for segment in svgtypes::PathParser::from(path.attribute("d").unwrap()) {
            previous = match segment.unwrap() {
                MoveTo { abs: true, x, y } | Quadratic { abs: true, x, y, .. } => (x, y),
                LineTo { abs: true, x, y } => {
                    if (previous.0 - x).abs() < 1e-9 {
                        runs.push((x, previous.1.min(y), previous.1.max(y)));
                    }
                    (x, y)
                }
                other => panic!("unexpected edge path segment {other:?}"),
            };
        }
    }
    let (mut beside, mut floated) = (0, 0);
    for group in layout.nodes.iter().filter(|n| n.group) {
        let (centre, width) = group.title.unwrap();
        let cluster = doc
            .descendants()
            .find(|n| n.attribute("id") == Some(&*format!("float-{}", group.id)))
            .unwrap();
        let label = cluster.children().find(|n| n.attribute("class") == Some("cluster-label")).unwrap();
        let (lx, ly) = label
            .attribute("transform")
            .unwrap()
            .trim_start_matches("translate(")
            .trim_end_matches(')')
            .split_once(", ")
            .unwrap();
        let (lx, ly): (f64, f64) = (lx.parse().unwrap(), ly.parse().unwrap());
        assert!((lx - (centre - width / 2.0)).abs() < 1e-6, "{}", group.id);
        if (centre - group.x).abs() > 1.0 {
            floated += 1;
        }
        // A route entering the frame's top keeps out of the title's columns
        // plus a clearance.
        let (left, right) = (group.x - group.width / 2.0, group.x + group.width / 2.0);
        let top = group.y - group.height / 2.0;
        let band = (lx - clearance, lx + width + clearance);
        for &(x, _, _) in runs.iter().filter(|&&(x, from, to)| left < x && x < right && from <= ly && to >= top) {
            assert!(
                x <= band.0 + 1e-6 || x >= band.1 - 1e-6,
                "a route at x {x} crosses the title band {band:?} of {}",
                group.id
            );
            beside += 1;
        }
    }
    (beside, floated)
}

#[test]
fn routed_corners_follow_the_resolved_edge_curve() {
    let source = "flowchart TD\n A e1@--> A\n B e2@--> B\n";
    let mut previous_routes = None;
    for (config, styles, rounded) in [
        (json!({}), "", [true, true]),
        (json!({"flowchart": {"curve": "linear"}}), "e2@{ curve: rounded }", [false, true]),
        (
            json!({}),
            "linkStyle default interpolate linear\nlinkStyle 0 interpolate rounded",
            [true, false],
        ),
        (json!({}), "e2@{ curve: linear }", [true, false]),
    ] {
        let svg = render_with(
            &format!("{source}{styles}"),
            &Options {
                config,
                ..Options::default()
            },
        )
        .unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let routes = ["e1", "e2"].map(|id| {
            let edge = doc
                .descendants()
                .find(|n| n.has_tag_name("path") && n.attribute("data-id") == Some(id))
                .unwrap();
            (edge.attribute("d").unwrap(), edge.attribute("data-points").unwrap())
        });
        assert_eq!(routes.map(|(d, _)| d.contains('Q')), rounded, "{styles}");
        let waypoints = routes.map(|(_, points)| points.to_owned());
        if let Some(previous) = &previous_routes {
            assert_eq!(previous, &waypoints);
        } else {
            previous_routes = Some(waypoints);
        }
    }
}

#[test]
fn invisible_links_keep_their_svg_path_and_have_no_inspected_route() {
    let (svg, inspection) = crate::inspect::capture(|| crate::render("flowchart LR\nA ~~~ B\n", "chart").unwrap());
    let doc = roxmltree::Document::parse(&svg).unwrap();
    assert!(doc.descendants().any(|n| {
        n.has_tag_name("path")
            && n.attribute("class")
                .is_some_and(|s| s.split_whitespace().any(|c| c == "edge-thickness-invisible"))
            && n.attribute("d")
                .is_some_and(|d| d.starts_with('M') && d.contains('L') && !d.contains('Q'))
    }));
    assert!(inspection.graphs[0].edges[0].invisible);
    assert!(inspection.layouts[0].edges.is_empty());
}
/// An invisible link's label is drawn (as Mermaid draws it) where its label
/// vertex reserved room: clear of every node and of other labels, also with
/// a node between its ends and beside a parallel hidden link.
#[test]
fn invisible_link_labels_take_room_clear_of_nodes() {
    let boxes = |source: &str| {
        let (svg, mut inspection) = crate::inspect::capture(|| crate::render(source, "chart"));
        let svg = svg.unwrap();
        let layout = inspection.layouts.pop().unwrap();
        let nodes: Vec<_> = layout.nodes.iter().map(|n| (n.x, n.y, n.width, n.height)).collect();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let labels: Vec<_> = doc
            .descendants()
            .filter(|n| n.attribute("class") == Some("edgeLabel"))
            .filter_map(|n| {
                let t = n.attribute("transform")?.strip_prefix("translate(")?.strip_suffix(')')?;
                let (x, y) = t.split_once(", ")?;
                let bkg = n.descendants().find(|r| r.attribute("class") == Some("labelBkg"))?;
                let w: f64 = bkg.attribute("width")?.parse().ok()?;
                let h: f64 = bkg.attribute("height")?.parse().ok()?;
                Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?, w, h))
            })
            .collect();
        (nodes, labels)
    };
    let overlap =
        |a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)| (a.0 - b.0).abs() < (a.2 + b.2) / 2.0 - 0.5 && (a.1 - b.1).abs() < (a.3 + b.3) / 2.0 - 0.5;
    for (source, count) in [
        ("flowchart LR\nA ~~~|loop text| A\n", 1),
        ("---\nconfig:\n  layout: grid\n---\nflowchart LR\nA ~~~|loop text| A\nA --> B\n", 1),
        ("flowchart LR\nA ~~~|a rather long hidden label| B\n", 1),
        ("flowchart LR\nA --> B --> C\nA ~~~|hidden label text| C\n", 1),
        ("flowchart LR\nA ~~~|hidden one| B\nA ~~~|hidden two| B\n", 2),
    ] {
        let (nodes, labels) = boxes(source);
        assert_eq!(labels.len(), count, "{source}");
        for (i, &l) in labels.iter().enumerate() {
            assert!(nodes.iter().all(|&n| !overlap(l, n)), "{source}: label {l:?} over a node {nodes:?}");
            assert!(labels[i + 1..].iter().all(|&m| !overlap(l, m)), "{source}: labels overlap {labels:?}");
        }
    }
}
#[test]
fn authored_arrow_spans_reach_the_layout_and_separate_the_endpoints() {
    for header in ["flowchart TB", "agentflow TB"] {
        let mut previous = 0.0;
        for span in [1, 2, 3, 10] {
            let arrow = "-".repeat(span + 1);
            let source = format!("{header}\nA {arrow}> B\n");
            let (svg, inspection) = crate::inspect::capture(|| crate::render(&source, "span"));
            svg.unwrap();
            assert_eq!(inspection.graphs[0].edges[0].minlen, Some(span as f64), "{source}");
            let nodes = &inspection.layouts[0].nodes;
            let y = |id| nodes.iter().find(|n| n.id == id).unwrap().y;
            let gap = y("B") - y("A");
            assert!(gap > previous, "{source}: {gap} <= {previous}");
            previous = gap;
        }
    }
}

#[test]
fn stroke_and_label_syntax_keep_their_own_span_units() {
    for (arrow, expected) in [("====>", 3), ("-...->", 3), ("~~~~", 2), ("-- text ---->", 3), ("---->|text|", 3)] {
        let source = format!("flowchart TB\nA {arrow} B");
        let graph = inspected(&source, "spans").graphs.pop().unwrap();
        assert_eq!(graph.edges[0].minlen, Some(f64::from(expected)), "{source}");
        assert_eq!(graph.edges[0].has_label, arrow.contains("text"));
    }
}

/// Node centers of a render of `source` with `config`.
fn centers_with(source: &str, config: Value) -> BTreeMap<String, (f64, f64)> {
    let options = Options {
        id: "entry".into(),
        config,
        ..Default::default()
    };
    let (svg, mut inspection) = crate::inspect::capture(|| render_with(source, &options));
    svg.unwrap();
    let layout = inspection.layouts.pop().unwrap();
    layout.nodes.into_iter().map(|n| (n.id, (n.x, n.y))).collect()
}
/// The node nearest the top.
fn top(centers: &BTreeMap<String, (f64, f64)>) -> &str {
    centers.iter().min_by(|a, b| a.1.1.total_cmp(&b.1.1)).unwrap().0
}
#[test]
fn keep_entry_node_on_top_pins_the_entry_of_a_recursive_flow() {
    // Mermaid's visual check 79: a back edge feeds the entry, `stockholm`,
    // and `san_francisco` is declared first.
    let source = "---
config:
  layout: elk
  elk:
    keepEntryNodeOnTop: true
---
flowchart TD
  san_francisco[Check San Francisco time]
  stockholm[Check the current local time in Stockholm]
  new_york[Check New York time]
  decide[Propose a meeting slot]
  end_decision{\"End?\"}
  format_json[\"Format JSON\"]
  stockholm --> new_york --> san_francisco --> decide --> end_decision
  end_decision -->|Yes| format_json
  end_decision -->|No| stockholm";
    let c = centers_with(source, json!({}));
    assert_eq!(top(&c), "stockholm");
    // The entry is the greedy one (`c`: `b --> c` closes the cycle), not the
    // first used; the option takes effect under every layout name, and only
    // when set.
    let source = "flowchart TD\n  a --> b\n  c --> a\n  b --> c";
    for layout in ["elk", "dagre"] {
        let on = json!({"layout": layout, "elk": {"keepEntryNodeOnTop": true}});
        assert_eq!(top(&centers_with(source, on)), "c", "{layout}");
        let off = json!({"layout": layout, "elk": {"keepEntryNodeOnTop": false}});
        assert_eq!(top(&centers_with(source, off)), "a", "{layout}");
    }
    // In a subgraph, fed from outside: the cycle is source-less in its
    // container, so its entry `brief` is pinned there.
    let source = "flowchart TD
  start --> research
  subgraph research
  decision --> done
  brief --> web --> decision
  decision --> brief
  end";
    let on = centers_with(source, json!({"elk": {"keepEntryNodeOnTop": true}}));
    let inner = ["brief", "web", "decision", "done"].map(|k| (k, on[k].1));
    assert!(inner.iter().all(|&(k, y)| k == "brief" || y > on["brief"].1), "{inner:?}");
}
/// The entries are found on the data's containers, before a state's notes
/// join its scope: a note is never an entry, and no pin separates a state
/// from the notes that share its rank (that is a hard-rank-cycle).
#[test]
fn keep_entry_node_on_top_leaves_state_notes_beside_their_state() {
    let source = "stateDiagram-v2\nB --> C\nA --> B\nC --> A\nnote right of A : hello\n";
    let options = crate::Options {
        config: json!({"layout": "zonks-flow", "elk": {"keepEntryNodeOnTop": true}}),
        ..Default::default()
    };
    let (svg, mut inspection) = crate::inspect::capture(|| crate::render_with(source, &options).map_err(|e| e.to_string()));
    svg.unwrap();
    let c: BTreeMap<_, _> = inspection.layouts.pop().unwrap().nodes.into_iter().map(|n| (n.id, n.y)).collect();
    // `C --> A` closes the cycle `A --> B --> C`: the greedy entry is `A`.
    assert!(c["A"] < c["B"] && c["A"] < c["C"], "{c:?}");
}

/// A route with no visibility path in its first alignment goes straight to
/// the repair it asks for (`engine::finish::alignment_independent`): no
/// other alignment is routed first. The source is the
/// suite case fuzz-elk-random-613: two repair rounds, at most two solves
/// in each of its three rounds.
#[test]
fn a_failure_no_alignment_avoids_goes_straight_to_repair() {
    let source = r#"flowchart LR
  subgraph G0
    n0
    n7(n7 sendwwwwwwwwwwww)
    n9[n9 load storew]
    n10[n10 retry x sendwww]
  end
  subgraph G1
    direction BT
    n1[[n1 route load data check retry check x route store parse data parse]]
  end
  subgraph G2
    n2(n2 parse loadwwwww)
    n4
  end
  n3[[n3 checkwwwww]]
  n5[n5 store send send send send send store retry retry route data load retry]
  n6[n6 storewwwwww]
  n8[[n8 parse]]
  n11([n11 data retrywwwwwwwww])
  n1 ---|store data xwwwwwwwwwwww| n1
  n2 --> n0
  n5 --> n5
  n1 --- n1
  n10 -.-> n6
  n0 -.-> n4
  n8 --- n9
  n7 --- n9
  n6 ==> n6
  n7 --> n11
  n4 --> n2
  n5 --> n4
  n1 -.->|route storewwwww| n11
  n6 -.->|check route routewwwww| n6"#;
    let inspection = inspected(source, "repair");
    let [metrics] = &inspection.flow_metrics[..] else { panic!("one layout") };
    assert_eq!(metrics.refinement_rounds, 2);
    assert!(metrics.candidates <= 2 * (metrics.refinement_rounds + 1), "{} solves", metrics.candidates);
}
