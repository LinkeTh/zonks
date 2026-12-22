//! The shared graph renderer of every graph family: a family's front end
//! hands it `data4Layout` ([`Front`]); it measures, lays out on
//! zonks-flow or the tidy tree and paints. Inputs outside the
//! supported subset fail with an error.
use super::data::{LayoutData, LayoutSettings};
use super::measure::Measure;
use super::placed::{NodeInput, PlacedEdge, PlacedNode};
use crate::config::RenderConfig;
use crate::config::zonks_defaults::GRAPH_NODE_WRAP;
use crate::diagnostics::{At, Site};
use crate::theme::stylesheet::Mentions;
use anyhow::{Context, Result, ensure};

/// What a diagram's front end (parser and database) hands the shared
/// renderer: `data4Layout` with the renderer's settings, and the texts
/// `draw` paints around it.
pub(crate) struct Front<'a> {
    pub(crate) data: LayoutData,
    pub(crate) settings: LayoutSettings,
    pub(crate) direction: Option<String>,
    pub(crate) title: String,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
    /// Where an element is declared in the source (diagnostics).
    pub(crate) site: &'a dyn Fn(crate::diagnostics::Element, &str) -> Option<Site>,
    /// The database's class definitions when the stylesheet takes them from
    /// it rather than from the source text.
    pub(crate) class_defs: Option<Vec<crate::theme::classes::ClassDef>>,
}

/// A graph family's preprocessed source.
pub(crate) struct Source<'c> {
    pub(crate) code: std::borrow::Cow<'c, crate::config::Preprocessed>,
    /// The cleaned code exceeds `maxTextSize`: the parser reads Mermaid's
    /// replacement text.
    exceeded: bool,
}

impl Source<'_> {
    /// The text the parser reads.
    pub(crate) fn text(&self) -> &str {
        if self.exceeded {
            crate::config::MAX_TEXTLENGTH_EXCEEDED_MSG
        } else {
            &self.code.cleaned
        }
    }
}

/// `source` as a graph family's front end reads it, whose detected type
/// must be one of `types` (`renderer` names the family in the error), and
/// its layout settings.
pub(crate) fn source<'c>(config: &'c RenderConfig, source: &str, id: &str, types: &[&str], renderer: &str) -> Result<(Source<'c>, LayoutSettings)> {
    let cfg = &config.resolved.config;
    let code = config.code_for(source)?;
    let text = crate::config::render_text(&code.cleaned, cfg).map_err(anyhow::Error::msg)?;
    let exceeded = !std::ptr::eq(text, code.cleaned.as_str());
    let diagram_type = crate::config::detect_type(text).context("no diagram type")?;
    ensure!(
        types.contains(&diagram_type),
        "diagram type {diagram_type} is not rendered by the {renderer} renderer"
    );
    // A layout alias is a name only: `flowchart-elk` is a flowchart.
    let diagram_type = match diagram_type {
        "flowchart-elk" => "flowchart-v2",
        other => other,
    };
    let settings = LayoutSettings::new(diagram_type, cfg, id).map_err(anyhow::Error::msg)?;
    Ok((Source { code, exceeded }, settings))
}

/// [`render_front_dom`] serialized ([`finish`]).
pub(crate) fn render_front(
    front: Front,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let dom = render_front_dom(front, id, config, fonts, icons)?;
    Ok(finish(dom, id))
}

/// A graph family's finished tree as its document (the family's own
/// annotations made): the ids nothing refers to become `data-id`s, as
/// Mermaid 13 writes them.
pub(crate) fn finish(mut dom: crate::output::dom::Dom, id: &str) -> crate::output::Rendered {
    let root = crate::output::dom::Dom::ROOT;
    crate::output::paint::unreferenced_ids(&mut dom, id);
    dom.document(root, false)
}

/// Mermaid's `render(data4Layout, svg)` (measurement, the layout, painting)
/// and the renderer's title and viewport.
pub(crate) fn render_front_dom(
    mut front: Front,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::dom::Dom> {
    use crate::diagnostics::Element;
    let cfg = &config.resolved.config;
    let settings = &front.settings;
    // `buildEdgeData`: an edge without `style` takes `computeStroke`'s
    // default, `["fill:none"]`, and no label style.
    for edge in front.data.edges.iter_mut().filter(|e| e.style_undefined) {
        edge.style = vec!["fill:none".into()];
        edge.label_style = Some(vec![]);
        edge.style_undefined = false;
    }
    let (data, site) = (&front.data, front.site);
    crate::inspect::record_data(&settings.diagram_type, &settings.layout_algorithm, data);
    let diagram_type = settings.diagram_type.as_str();
    let book = fonts.book()?;
    let class_defs = front.class_defs.as_deref().unwrap_or_default();
    crate::theme::classes::warn_split_values(class_defs);
    crate::theme::classes::warn_unsupported_declarations(class_defs);
    let mentions = Mentions::new(cfg, diagram_type, class_defs, id).map_err(anyhow::Error::msg)?;
    let measure = Measure {
        config: cfg,
        fonts: book,
        icons,
        merged_svg: false,
        mentions: Some(&mentions),
        overrides: super::measure::Overrides {
            wrapping_width: super::wrap::node_wrapping(config, "flowchart.wrappingWidth", GRAPH_NODE_WRAP),
            edge_wrapping_width: Some(super::wrap::edge_wrapping(config)),
            ..Default::default()
        },
    };
    // The title, at the baseline `insertTitle` puts it on.
    let title = if front.title.is_empty() {
        None
    } else {
        let margin = super::paint::title_top_margin(diagram_type, cfg)?;
        let size = super::paint::chrome(diagram_type)?.title_font_size;
        let labels = crate::diagrams::label::Reader::new(cfg, crate::config::config_key(diagram_type));
        let title = labels.label(&front.title)?;
        Some(measure.title(title, -margin, size)?)
    };
    if settings.layout_algorithm == "tidy-tree" {
        // It needs the `rootNode` only MindmapDB's data carries ("Root node
        // is required").
        anyhow::ensure!(diagram_type == "mindmap", "the tidy-tree layout for {diagram_type} is not implemented");
        let style = super::paint::style::Style::in_render(config, diagram_type, id, class_defs)?;
        return render_tidy_tree(&front, data, id, cfg, &style, &measure, title.as_ref());
    }
    // Swimlanes on zonks-flow: lanes and the default lane in the data.
    let lanes = diagram_type == "swimlane";
    if lanes {
        super::lanes::prepare(&mut front.data, cfg).at(Site::Stage("flowchart layout (zonks-flow)"))?;
    }
    let data = &front.data;
    let (mut inputs, mut measured, group_labels) = measure_nodes(&measure, data, &front)?;
    // A lane's title as the lane painter draws it (unwrapped): its box.
    let lane_titles = if lanes { super::lanes::titles(&measure, data)? } else { vec![] };
    for ((input, node), title) in inputs.iter_mut().zip(&data.nodes).zip(&lane_titles) {
        if super::lanes::is_lane(node) {
            input.size = title.as_ref().map_or((0.0, 0.0), |t| (t.width, t.height));
        }
    }
    // `hasEdgeLabel`: an edge with terminal labels only gets an empty one.
    let meter = zonks_flow::meter::current();
    let central_label = |edge: &super::data::LayoutEdge| {
        let terminal = !edge.start_label_right.is_empty() || !edge.end_label_left.is_empty();
        if edge.label.is_empty() && terminal {
            return measure.empty_edge_label().map(Some);
        }
        measure
            .edge_label_box(edge)
            .at_with(|| edge_site(edge))
            .at_some(|| site(Element::Edge, &edge.id))
            .at(Site::Stage("flowchart measurement"))
    };
    let (edge_labels, work) =
        super::measure::LabelWork::measure(meter.as_deref(), || data.edges.iter().map(central_label).collect::<Result<Vec<_>>>())?;
    // Layout reads the same boxes as painting.
    work.replay(|| data.edges.iter().try_for_each(|e| central_label(e).map(drop)))?;
    let edge_sizes: Vec<_> = edge_labels
        .iter()
        .map(|label| label.as_ref().map_or((0.0, 0.0), |b| (b.width, b.height)))
        .collect();
    let terminals = data
        .edges
        .iter()
        .map(|edge| {
            let (labels, work) = super::measure::LabelWork::measure(meter.as_deref(), || {
                measure
                    .terminal_labels(edge, diagram_type)
                    .at_with(|| edge_site(edge))
                    .at_some(|| site(Element::Edge, &edge.id))
                    .at(Site::Stage("flowchart measurement"))
            })?;
            Ok(super::measure::MeasuredTerminals { labels, work })
        })
        .collect::<Result<Vec<_>>>()?;
    let placed = super::layout::place(
        data,
        settings,
        front.direction.as_deref(),
        cfg,
        super::layout::Measured {
            inputs: &inputs,
            edge_sizes: &edge_sizes,
            terminals: &terminals,
        },
    )
    .at(Site::Stage("flowchart layout (zonks-flow)"))?;
    if let Some(metrics) = &placed.metrics {
        crate::inspect::record_metrics(|| metrics.clone());
    }
    let (mut nodes, edges, order) = (placed.nodes, placed.edges, placed.order);
    // Boxes with text of their own are laid out again at the size the
    // layout grew them to; the painter then has nothing to scale.
    for ((placed, slot), node) in nodes.iter_mut().zip(&mut measured).zip(&data.nodes) {
        if let Some(shape) = slot
            && super::measure::relaid(&node.shape)
            && matches!(shape.painted, super::measure::Painted::Split { .. })
            && super::paint::grown_scale(shape, placed).is_some()
        {
            *shape = measure
                .text_box(node, placed.grown)
                .at_with(|| Site::Node { id: node.id.clone() })
                .at_some(|| site(Element::Node, &node.id))?;
            placed.grown = (0.0, 0.0);
        }
    }
    let horizontal = matches!(front.direction.as_deref(), Some("LR" | "RL"));
    let extras = lanes.then(|| super::lanes::extras(data, &nodes, &lane_titles, horizontal));
    let painted = super::paint::paint(&super::paint::Painting {
        id,
        config: cfg,
        style: &super::paint::style::Style::in_render(config, diagram_type, id, class_defs)?,
        data,
        settings,
        measured: &measured,
        group_labels: &group_labels,
        edge_labels: &edge_labels,
        terminals: &terminals,
        nodes: &nodes,
        order: &order,
        edges: &edges,
        measure: &measure,
        title: title.as_ref(),
        acc_title: &front.acc_title,
        acc_description: &front.acc_description,
        swimlane: extras.as_ref(),
    });
    declared(painted, site).at(Site::Stage("flowchart painting"))
}

/// A painting failure names its element: adds where it is declared.
fn declared<T>(painted: Result<T>, site: &dyn Fn(crate::diagnostics::Element, &str) -> Option<Site>) -> Result<T> {
    painted.map_err(|e| match crate::diagnostics::element_id(&e).and_then(|(k, id)| site(k, &id)) {
        Some(position) => Err::<(), _>(e).at(position).unwrap_err(),
        None => e,
    })
}

/// [`measure_nodes`]: the layout inputs, measured shapes and group titles.
type MeasuredNodes = (
    Vec<NodeInput>,
    Vec<Option<super::measure::MeasuredNode>>,
    Vec<Option<super::measure::LabelBox>>,
);

/// Groups measure their title (`measureGroupLabel`), other nodes their shape
/// (`insertMeasuredNode`): the layout inputs, the measured shapes and the
/// group titles, per data node.
fn measure_nodes(measure: &Measure, data: &super::data::LayoutData, front: &Front) -> Result<MeasuredNodes> {
    use crate::diagnostics::Element;
    let site = front.site;
    let mut inputs = vec![];
    let mut measured = vec![];
    let mut group_labels = vec![];
    for node in &data.nodes {
        if node.is_group {
            let label = measure
                .group_label(node)
                .at_with(|| Site::Subgraph { id: node.id.clone() })
                .at_some(|| site(Element::Subgraph, &node.id))
                .at(Site::Stage("flowchart measurement"))?;
            inputs.push(NodeInput {
                outline: None,
                size: label.as_ref().map_or((0.0, 0.0), |l| (l.width, l.height)),
                fixed_size: false,
            });
            measured.push(None);
            group_labels.push(label);
        } else {
            let shape = measure
                .shape(node, super::measure::resolve_node_dir(data, node, front.direction.as_deref()))
                .at_with(|| Site::Node { id: node.id.clone() })
                .at_some(|| site(Element::Node, &node.id))
                .at(Site::Stage("flowchart measurement"))?;
            inputs.push(NodeInput {
                outline: Some(shape.outline.clone()),
                size: (shape.width, shape.height),
                // The painter scales a grown shape, which suits neither a
                // fragment with text of its own (icon shapes; class, entity,
                // requirement and use-case shapes are laid out again at the
                // grown size) nor the small symbols drawn without a
                // label (pseudo states, fork and join bars, choices), whose
                // ends keep sharing ports.
                fixed_size: !super::measure::relaid(&node.shape)
                    && (matches!(shape.painted, super::measure::Painted::Split { .. }) || !shape.labelled),
            });
            measured.push(Some(shape));
            group_labels.push(None);
        }
    }
    Ok((inputs, measured, group_labels))
}

/// The tidy-tree layout renderer (`render.ts`): every node inserted and
/// measured by its group's box, the layout on those boxes, then the edges.
fn render_tidy_tree(
    front: &Front,
    data: &super::data::LayoutData,
    id: &str,
    cfg: &serde_json::Value,
    style: &super::paint::style::Style,
    measure: &Measure,
    title: Option<&super::measure::Title>,
) -> Result<crate::output::dom::Dom> {
    use crate::diagnostics::Element;
    let site = front.site;
    let mut measured = vec![];
    let mut sizes = vec![];
    for node in &data.nodes {
        ensure!(!node.is_group, "groups in the tidy-tree layout are not implemented");
        let shape = measure
            .shape(node, Some(front.direction.as_deref().unwrap_or("TB")))
            .at_with(|| Site::Node { id: node.id.clone() })
            .at_some(|| site(Element::Node, &node.id))
            .at(Site::Stage("flowchart measurement"))?;
        // `nodeEl.node().getBBox()`.
        sizes.push((shape.bbox.w, shape.bbox.h));
        measured.push(Some(shape));
    }
    let inputs: Vec<crate::diagrams::mindmap::tidy_tree::Input> = data
        .nodes
        .iter()
        .zip(&sizes)
        .map(|(n, &(width, height))| crate::diagrams::mindmap::tidy_tree::Input {
            id: &n.id,
            width,
            height,
            shape: &n.shape,
        })
        .collect();
    let pairs: Vec<(String, String)> = data.edges.iter().map(|e| (e.start.clone(), e.end.clone())).collect();
    let (centres, paths) = crate::diagrams::mindmap::tidy_tree::layout(&inputs, &pairs).at(Site::Stage("flowchart layout (tidy-tree)"))?;
    let placed_nodes: Vec<PlacedNode> = centres
        .iter()
        .zip(&sizes)
        .map(|(c, &(width, height))| PlacedNode {
            x: c.x,
            y: c.y,
            width,
            height,
            title_x: None,
            grown: (0.0, 0.0),
        })
        .collect();
    let placed_edges = paths
        .into_iter()
        .map(|points| PlacedEdge {
            points,
            x: None,
            y: None,
            curve: "basis",
            radius: 5.0,
            data_points: None,
            terminal_centers: vec![],
        })
        .collect();
    paint_tree_layout(front, data, id, cfg, style, measure, title, &measured, &placed_nodes, placed_edges)
}

/// The tree layout's painting: every edge with its (empty) label.
#[expect(clippy::too_many_arguments)]
fn paint_tree_layout(
    front: &Front,
    data: &super::data::LayoutData,
    id: &str,
    cfg: &serde_json::Value,
    style: &super::paint::style::Style,
    measure: &Measure,
    title: Option<&super::measure::Title>,
    measured: &[Option<super::measure::MeasuredNode>],
    placed_nodes: &[PlacedNode],
    placed_edges: Vec<PlacedEdge>,
) -> Result<crate::output::dom::Dom> {
    use crate::diagnostics::Element;
    let site = front.site;
    let edge_labels = data
        .edges
        .iter()
        .map(|edge| {
            // `insertEdgeLabel` for every edge, also without a label.
            if edge.label.is_empty() {
                return measure.empty_edge_label().map(Some);
            }
            measure
                .edge_label_box(edge)
                .at_with(|| edge_site(edge))
                .at_some(|| site(Element::Edge, &edge.id))
                .at(Site::Stage("flowchart measurement"))
        })
        .collect::<Result<Vec<_>>>()?;
    let order: Vec<usize> = (0..data.nodes.len()).collect();
    let group_labels = vec![None; data.nodes.len()];
    let painted = super::paint::paint(&super::paint::Painting {
        id,
        config: cfg,
        style,
        data,
        settings: &front.settings,
        measured,
        group_labels: &group_labels,
        edge_labels: &edge_labels,
        terminals: &[],
        nodes: placed_nodes,
        order: &order,
        edges: &placed_edges,
        measure,
        title,
        acc_title: &front.acc_title,
        acc_description: &front.acc_description,
        swimlane: None,
    });
    declared(painted, site).at(Site::Stage("flowchart painting"))
}

/// The edge as a site.
fn edge_site(edge: &super::data::LayoutEdge) -> Site {
    Site::Edge {
        id: edge.id.clone(),
        from: edge.start.clone(),
        to: edge.end.clone(),
    }
}
