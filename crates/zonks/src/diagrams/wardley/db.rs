//! `wardleyParser.ts`'s `populateDb`: the parsed map (`parser.rs`) into
//! the builder.

use super::parser::{self, Ast};
use super::{Annotation, Builder, Pipeline, WLink, WNode};
use crate::output::dom::num;
use crate::text::sanitize::text_value;
use anyhow::{Context, Result, bail, ensure};

/// `toPercent`.
fn to_percent(value: f64, context: &str) -> Result<f64> {
    let n = if value <= 1.0 { value * 100.0 } else { value };
    if !(0.0..=100.0).contains(&n) {
        bail!("{context} must be between 0-1 (decimal) or 0-100 (percentage). Received: {}", num(value));
    }
    Ok(n)
}

/// `(labelOffsetX, labelOffsetY)`.
fn label_offsets(l: Option<parser::Label>) -> (Option<f64>, Option<f64>) {
    (l.map(|l| l.x), l.map(|l| l.y))
}

/// `getFlowFromPort`.
fn port_flow(port: Option<&str>) -> Option<&'static str> {
    match port? {
        "+<>" => Some("bidirectional"),
        "+<" => Some("backward"),
        "+>" => Some("forward"),
        _ => None,
    }
}

/// `extractFlowFromArrow`: `(flow, label)`.
fn arrow_flow(arrow: Option<&str>) -> (Option<&'static str>, Option<String>) {
    let Some(arrow) = arrow.filter(|a| a.starts_with('+')) else {
        return (None, None);
    };
    // `/^\+'([^']*)'/`.
    let label = arrow.strip_prefix("+'").and_then(|r| r.find('\'').map(|e| r[..e].to_owned()));
    let flow = if arrow.contains("<>") {
        Some("bidirectional")
    } else if arrow.contains('<') {
        Some("backward")
    } else if arrow.contains('>') {
        Some("forward")
    } else {
        None
    };
    (flow, label)
}

/// `populateDb(ast, db)` (after `populateCommonDb`).
pub(super) fn populate(ast: &Ast) -> Result<Builder> {
    let mut b = Builder {
        size: ast.size,
        ..Builder::default()
    };
    if let Some(stages) = &ast.evolution {
        let trim = |t: &str| text_value(t.trim_matches(crate::parse::js_space));
        b.stages = Some(
            stages
                .iter()
                .map(|st| match st.second_name.as_deref().filter(|s| !s.is_empty()) {
                    // `if (stage.secondName)`: truthiness.
                    Some(second) => format!("{} / {}", trim(&st.name), trim(second)),
                    None => trim(&st.name),
                })
                .collect(),
        );
        b.stage_boundaries = Some(stages.iter().filter_map(|st| st.boundary).collect());
    }
    for a in &ast.anchors {
        let ctx = format!("Anchor \"{}\"", a.name);
        let x = to_percent(a.evolution, &format!("{ctx} evolution"))?;
        let y = to_percent(a.visibility, &format!("{ctx} visibility"))?;
        b.add_node(WNode {
            id: a.name.clone(),
            label: text_value(&a.name),
            x: Some(x),
            y: Some(y),
            class_name: Some("anchor".into()),
            ..Default::default()
        });
    }
    for c in &ast.components {
        let ctx = format!("Component \"{}\"", c.name);
        let x = to_percent(c.evolution, &format!("{ctx} evolution"))?;
        let y = to_percent(c.visibility, &format!("{ctx} visibility"))?;
        let (ox, oy) = label_offsets(c.label);
        b.add_node(WNode {
            id: c.name.clone(),
            label: text_value(&c.name),
            x: Some(x),
            y: Some(y),
            class_name: Some("component".into()),
            label_offset_x: ox,
            label_offset_y: oy,
            inertia: Some(c.inertia),
            source_strategy: c.strategy.clone(),
            ..Default::default()
        });
    }
    for n in &ast.notes {
        let ctx = format!("Note \"{}\"", n.name);
        let x = to_percent(n.evolution, &format!("{ctx} evolution"))?;
        let y = to_percent(n.visibility, &format!("{ctx} visibility"))?;
        b.notes.push((text_value(&n.name), x, y));
    }
    for p in &ast.pipelines {
        add_pipeline(&mut b, p)?;
    }
    for l in &ast.links {
        let link = link(&b, l);
        b.links.push(link);
    }
    for (component, target) in &ast.evolves {
        if let Some(y) = b.node(component).and_then(|n| n.y) {
            let target = to_percent(*target, &format!("Evolve target for \"{component}\""))?;
            match b.trends.iter_mut().find(|t| t.0 == *component) {
                Some(t) => *t = (component.clone(), target, y),
                None => b.trends.push((component.clone(), target, y)),
            }
        }
    }
    if let Some(&(bx, by)) = ast.annotations.first() {
        // `toCoordinates(box.x, box.y)`: visibility x, evolution y.
        let x = to_percent(by, "Annotations box evolution")?;
        let y = to_percent(bx, "Annotations box visibility")?;
        b.annotations_box = Some((x, y));
    }
    for a in &ast.annotation {
        let ctx = format!("Annotation {}", num(a.number));
        let x = to_percent(a.y, &format!("{ctx} evolution"))?;
        let y = to_percent(a.x, &format!("{ctx} visibility"))?;
        b.annotations.push(Annotation {
            number: a.number,
            coordinates: vec![(x, y)],
            text: Some(text_value(&a.text)),
        });
    }
    for (list, label) in [(&ast.accelerators, "Accelerator"), (&ast.deaccelerators, "Deaccelerator")] {
        for a in list {
            let ctx = format!("{label} \"{}\"", a.name);
            // `toCoordinates(a.x, a.y)`.
            let x = to_percent(a.y, &format!("{ctx} evolution"))?;
            let y = to_percent(a.x, &format!("{ctx} visibility"))?;
            if label == "Accelerator" {
                b.accelerators.push((text_value(&a.name), x, y));
            } else {
                b.deaccelerators.push((text_value(&a.name), x, y));
            }
        }
    }
    for n in &b.nodes {
        ensure!(n.x.is_some() && n.y.is_some(), "Node \"{}\" is missing coordinates", n.label);
    }
    Ok(b)
}

/// A `pipeline` statement: the parent becomes a pipeline of its components.
fn add_pipeline(b: &mut Builder, p: &parser::Pipeline) -> Result<()> {
    let parent = &p.parent;
    let parent_y = b
        .node(parent)
        .and_then(|n| n.y)
        .with_context(|| format!("Pipeline \"{parent}\" must reference an existing component with coordinates."))?;
    // `startPipeline`.
    match b.pipelines.iter_mut().find(|q| q.node_id == *parent) {
        Some(q) => q.component_ids.clear(),
        None => b.pipelines.push(Pipeline {
            node_id: parent.clone(),
            component_ids: vec![],
        }),
    }
    if let Some(n) = b.nodes.iter_mut().find(|n| n.id == *parent) {
        n.is_pipeline_parent = true;
    }
    for c in &p.components {
        let id = format!("{parent}_{}", c.name);
        let (ox, oy) = label_offsets(c.label);
        let x = to_percent(c.evolution, &format!("Pipeline component \"{}\" evolution", c.name))?;
        b.add_node(WNode {
            id: id.clone(),
            label: text_value(&c.name),
            x: Some(x),
            y: Some(parent_y),
            class_name: Some("pipeline-component".into()),
            label_offset_x: ox,
            label_offset_y: oy,
            ..Default::default()
        });
        // `addPipelineComponent`.
        if let Some(q) = b.pipelines.iter_mut().find(|q| q.node_id == *parent) {
            q.component_ids.push(id.clone());
        }
        if let Some(n) = b.nodes.iter_mut().find(|n| n.id == id) {
            n.in_pipeline = true;
        }
    }
    Ok(())
}

/// A link statement with its flow (ports, then the arrow) and label.
fn link(b: &Builder, l: &parser::Link) -> WLink {
    let arrow = l.arrow.as_deref();
    let dashed = arrow.is_some_and(|a| a.contains("-.->") || a.contains(".-."));
    let mut flow = port_flow(l.from_port.as_deref()).or_else(|| port_flow(l.to_port.as_deref()));
    let (arrow_flow, flow_label) = arrow_flow(arrow);
    if flow.is_none() && arrow_flow.is_some() {
        flow = arrow_flow;
    }
    WLink {
        source: b.resolve(&l.from),
        target: b.resolve(&l.to),
        dashed,
        label: flow_label.or_else(|| l.label.clone()).map(|l| text_value(&l)),
        flow,
    }
}

/// The common database and the builder of a Wardley map source.
pub(super) fn parse_db_with(code: &crate::config::Preprocessed, config: &serde_json::Value) -> Result<(crate::parse::common::CommonDb, Builder)> {
    let (ast, title) = crate::parse::langium_input_with(code, config, parser::parse)?;
    let common = crate::parse::common::populate(&ast.common, title.as_deref(), config)?;
    Ok((common, populate(&ast)?))
}
