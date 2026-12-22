//! Mermaid 13's `c4-beta` diagrams (spec #730; `packages/diagram-c4/src/beta`):
//! its own language, drawn through the C4 database and renderer.
//!
//! The statements become C4 bags: a leaf element an element of its legacy
//! kind (`person`, `system`, `container`, `component`, `external_…` for an
//! element tagged `external`; an infrastructure node is a container), a
//! boundary (an element with a body, a `group`, a `deploymentNode`) a
//! boundary, a relation a relationship. What legacy C4 has no field for
//! (the type lines, arrowheads, dashes, the legend) is in [`Beta`].
//! Mermaid 13 lays c4-beta out with its layered engine; zonks keeps the C4
//! grid (layout and look may differ, the content is the same).
use super::db::{Bag, C4Db, Direction, ROOT, Val};
use anyhow::{Result, bail};
use parser::{DiagramKind, Document, ElementKind, ElementNode, Statement, StyleNode};
use serde_json::Value;

mod parser;

/// What a c4-beta diagram draws beyond legacy C4's bags.
#[derive(Clone, Debug, Default)]
pub(crate) struct Beta {
    /// Per element (index into `shapes`): its type line, `[Container: Java]`.
    pub(crate) stereotypes: Vec<String>,
    /// Per boundary (index into `boundaries`): its header's type line,
    /// `[Linux] x2..4`, empty for none.
    pub(crate) boundary_types: Vec<String>,
    /// Per relationship (index into `rels`).
    pub(crate) rels: Vec<RelLook>,
    /// The legend's rows; none for `legend off` or nothing to show.
    pub(crate) legend: Vec<LegendRow>,
    /// `c4beta.useMaxWidth`, which wins over `c4.useMaxWidth`.
    pub(crate) use_max_width: Option<bool>,
}

/// A relationship's arrowheads and dash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RelLook {
    pub(crate) start: bool,
    pub(crate) end: bool,
    /// `stroke-dasharray`: `line:dashed` or `line:dotted`.
    pub(crate) dash: Option<&'static str>,
}

/// A legend row: a kind of element drawn as a shape, or a tag style with a
/// colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LegendRow {
    pub(crate) label: String,
    /// The legacy kind whose palette the swatch takes (`external_system`);
    /// none for a tag row.
    pub(crate) kind: Option<String>,
    pub(crate) fill: Option<String>,
    pub(crate) stroke: Option<String>,
}

/// The `c4-beta` diagram of `code` as a C4 database.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, cfg: &std::sync::Arc<Value>) -> Result<C4Db> {
    let (doc, _) = crate::parse::langium_input_with(code, cfg, parser::parse)?;
    let mut db = C4Db::new(cfg.clone());
    build(doc, &mut db)?;
    if let Some(title) = code.title.as_deref().filter(|_| db.title.is_empty()) {
        db.set_title(title)?;
    }
    Ok(db)
}

/// A flattened element: its node and the id of the element whose body
/// holds it.
struct Flat<'d> {
    node: &'d ElementNode,
    parent: Option<&'d str>,
    boundary: bool,
}

/// `[Kind: techn]` names.
fn kind_name(kind: ElementKind) -> &'static str {
    match kind {
        ElementKind::Person => "Person",
        ElementKind::SoftwareSystem => "Software System",
        ElementKind::Container => "Container",
        ElementKind::Component => "Component",
        ElementKind::Group => "Group",
        ElementKind::DeploymentNode => "Deployment Node",
        ElementKind::InfrastructureNode => "Infrastructure Node",
    }
}

/// The legacy C4 kind whose fonts and colours an element takes.
fn legacy_kind(kind: ElementKind, tags: &[String]) -> String {
    let base = match kind {
        ElementKind::Person => "person",
        ElementKind::SoftwareSystem => "system",
        ElementKind::Component => "component",
        _ => "container",
    };
    if tags.iter().any(|t| t == "external") {
        format!("external_{base}")
    } else {
        base.to_owned()
    }
}

/// The kinds that have no technology.
fn no_technology(kind: ElementKind) -> bool {
    matches!(kind, ElementKind::Person | ElementKind::SoftwareSystem)
}

/// Text as the C4 renderer reads it: a written `\n` (a line break after
/// unquoting) is a `<br>`.
fn text(s: &str) -> Val {
    Val::Text(s.replace('\n', "<br>"))
}

/// A style colour (D635): a CSS colour, `currentColor` included; any other
/// value is dropped and named in `invalid`.
fn colour(value: &str, invalid: &mut Vec<String>, key: &str, target: &str) -> Option<String> {
    if crate::theme::classes::color(value) || value.eq_ignore_ascii_case("currentColor") {
        Some(value.to_owned())
    } else {
        let named = format!("`{key}:{value}` in `style {target}`");
        if !invalid.contains(&named) {
            invalid.push(named);
        }
        None
    }
}

/// What `style` statements say of one item: for each paint key the last
/// value, its kind's statements first, then each tag's in order.
fn keys_of<'s>(styles: &'s [StyleNode], targets: &[&str]) -> Vec<(&'s str, &'s str, &'s str)> {
    let mut keys: Vec<(&str, &str, &str)> = vec![];
    for target in targets {
        for style in styles.iter().filter(|s| s.target == *target) {
            for (key, value) in &style.entries {
                keys.retain(|(k, ..)| k != key);
                keys.push((key, value, &style.target));
            }
        }
    }
    keys
}

/// The checked `fill`, `stroke` (the `fill` when only it is given) and
/// `color` of `keys`.
fn colours(keys: &[(&str, &str, &str)], invalid: &mut Vec<String>) -> [Option<String>; 3] {
    let mut get = |want: &str| keys.iter().find(|(k, ..)| *k == want).and_then(|(k, v, t)| colour(v, invalid, k, t));
    let fill = get("fill");
    let stroke = get("stroke").or_else(|| fill.clone());
    let color = get("color");
    [fill, stroke, color]
}

fn warn(message: String) {
    crate::engine::warn(crate::engine::WarningKind::InvalidValue, message);
}

/// One warning naming every place `what` happened.
fn warn_all(text: &str, places: &[String]) {
    if !places.is_empty() {
        warn(format!("c4-beta: {text}: {}", places.join(", ")));
    }
}

/// The c4beta section's setting `key`.
fn section<'c>(cfg: &'c Value, key: &str) -> Option<&'c Value> {
    cfg.get("c4beta").and_then(|s| s.get(key))
}

/// `doc` into `db`: Mermaid 13's model rules (`beta/build.ts`), then the
/// bags.
fn build(doc: Document, db: &mut C4Db) -> Result<()> {
    let config = db.config().clone();
    let mut title = None;
    let (mut acc_title, mut acc_descr) = (String::new(), String::new());
    let mut direction = Direction::TB;
    let mut legend = true;
    let mut styles: Vec<StyleNode> = vec![];
    let mut top = vec![];
    let mut relations = vec![];
    for statement in &doc.statements {
        match statement {
            Statement::Title(t) => title = Some(t.as_str()),
            Statement::AccTitle(t) => acc_title.clone_from(t),
            Statement::AccDescr(t) => acc_descr.clone_from(t),
            Statement::Direction(d) => direction = *d,
            Statement::Legend(on) => legend = *on,
            Statement::Style(s) => styles.push(s.clone()),
            Statement::Element(e) => top.push(e),
            Statement::Relation(r) => relations.push(r),
        }
    }
    // Style entries the renderer has no use for.
    let mut ignored = vec![];
    for style in &mut styles {
        style.entries.retain(|(key, value)| {
            let ok = match key.as_str() {
                "fill" | "stroke" | "color" => true,
                "line" => matches!(value.as_str(), "solid" | "dashed" | "dotted"),
                "shape" => value == "cylinder",
                _ => false,
            };
            if !ok {
                ignored.push(format!("`{key}:{value}`"));
            }
            ok
        });
    }
    // The elements, a parent before its children.
    let mut flat: Vec<Flat<'_>> = vec![];
    let mut work: Vec<(&ElementNode, Option<&str>)> = top.iter().rev().map(|e| (*e, None)).collect();
    while let Some((node, parent)) = work.pop() {
        if let Some(first) = flat.iter().find(|f| f.node.id == node.id) {
            bail!(
                "c4-beta: the id `{}` is already declared (first by `{} {} …`); every element needs its own id",
                node.id,
                first.node.kind.word(),
                first.node.id
            );
        }
        flat.push(Flat {
            node,
            parent,
            boundary: !node.children.is_empty() || matches!(node.kind, ElementKind::Group | ElementKind::DeploymentNode),
        });
        work.extend(node.children.iter().rev().map(|c| (c, Some(node.id.as_str()))));
    }
    let (mut dropped_techn, mut dropped_instances, mut dropped_steps) = (vec![], vec![], vec![]);
    for f in &flat {
        let n = f.node;
        if no_technology(n.kind) && n.technology.as_deref().is_some_and(|t| !t.is_empty()) {
            dropped_techn.push(format!("`{}`", n.id));
        }
        if n.instances.is_some() && n.kind != ElementKind::DeploymentNode {
            dropped_instances.push(format!("`{}`", n.id));
        }
    }
    for r in &relations {
        for end in [&r.from, &r.to] {
            if !flat.iter().any(|f| f.node.id == *end) {
                bail!(
                    "c4-beta: the relation `{} --> {}` names `{end}`, which is no element; declare it with a statement such as `person {end} \"Name\"`",
                    r.from,
                    r.to
                );
            }
        }
        if let Some(step) = r.step.filter(|_| doc.kind != DiagramKind::Dynamic) {
            dropped_steps.push(format!("`{step}:`"));
        }
    }
    warn_all("a person and a software system have no technology; it is not drawn", &dropped_techn);
    warn_all("`instances` belongs to a deployment node; it is not drawn", &dropped_instances);
    warn_all("a step number counts in a `dynamic` diagram; it is not drawn", &dropped_steps);
    warn_all(
        "these style entries are ignored (`fill`, `stroke` and `color` take a colour; `line` takes `solid`, `dashed` or `dotted`; `shape` takes `cylinder`)",
        &ignored,
    );
    warn_all("these style lines are not drawn, as a value is not a colour", &doc.unreadable);

    let shown = section(&config, "showStereotypes") != Some(&Value::Bool(false));
    let hidden = section(&config, "hideStereotypes").and_then(Value::as_array).cloned().unwrap_or_default();
    let wrap = db.auto_wrap();
    let mut beta = Beta {
        boundary_types: vec![String::new()],
        use_max_width: section(&config, "useMaxWidth").and_then(Value::as_bool),
        ..Beta::default()
    };
    let mut invalid = vec![];
    let parent_of = |p: Option<&str>| p.map_or(ROOT, |p| Val::Str(p.to_owned()));
    for f in &flat {
        let n = f.node;
        let mut targets = vec![n.kind.word()];
        targets.extend(n.tags.iter().map(String::as_str));
        let keys = keys_of(&styles, &targets);
        let [fill, stroke, color] = colours(&keys, &mut invalid);
        let mut bag = Bag::default();
        bag.set("alias", Val::Str(n.id.clone()));
        bag.set("label", text(&n.name));
        if let Some(fill) = fill {
            bag.set("bgColor", Val::Str(fill));
        }
        if let Some(stroke) = stroke {
            bag.set("borderColor", Val::Str(stroke));
        }
        let technology = n.technology.as_deref().filter(|_| !no_technology(n.kind)).unwrap_or("");
        if f.boundary {
            bag.set("type", Val::Text(String::new()));
            bag.set("descr", text(n.description.as_deref().unwrap_or("")));
            if n.kind == ElementKind::DeploymentNode {
                bag.set("nodeType", Val::Str("node".into()));
            }
            bag.set("parentBoundary", parent_of(f.parent));
            bag.set("wrap", wrap.clone());
            let mut line = if technology.is_empty() {
                String::new()
            } else {
                format!("[{technology}]")
            };
            if let Some(instances) = n.instances.as_deref().filter(|i| !i.is_empty() && n.kind == ElementKind::DeploymentNode) {
                line.push_str(if line.is_empty() { "x" } else { " x" });
                line.push_str(instances);
            }
            beta.boundary_types.push(line.replace('\n', "<br>"));
            db.boundaries.push(bag);
        } else {
            bag.set("descr", text(n.description.as_deref().unwrap_or("")));
            bag.set("techn", text(technology));
            if let Some(color) = color {
                bag.set("fontColor", Val::Str(color));
            }
            if keys.iter().any(|(k, v, _)| *k == "shape" && *v == "cylinder") {
                bag.set("shape", Val::Str("cylinder".into()));
            }
            bag.set("typeC4Shape", Val::Text(legacy_kind(n.kind, &n.tags)));
            bag.set("parentBoundary", parent_of(f.parent));
            bag.set("wrap", wrap.clone());
            let show = shown && !hidden.iter().any(|h| h.as_str() == Some(n.kind.word()));
            let line = match (show, technology.is_empty()) {
                (true, true) => format!("[{}]", kind_name(n.kind)),
                (true, false) => format!("[{}: {technology}]", kind_name(n.kind)),
                (false, true) => String::new(),
                (false, false) => format!("[{technology}]"),
            };
            beta.stereotypes.push(line.replace('\n', "<br>"));
            db.shapes.push(bag);
        }
    }
    for r in &relations {
        let tags: Vec<&str> = r.tags.iter().map(String::as_str).collect();
        let keys = keys_of(&styles, &tags);
        let [_, stroke, color] = colours(&keys, &mut invalid);
        let description = r.description.as_deref().unwrap_or("");
        let label = match r.step.filter(|_| doc.kind == DiagramKind::Dynamic) {
            Some(step) => format!("{step}. {description}"),
            None => description.to_owned(),
        };
        let mut bag = Bag::default();
        bag.set("type", Val::Str("rel".into()));
        bag.set("from", Val::Str(r.from.clone()));
        bag.set("to", Val::Str(r.to.clone()));
        bag.set("label", text(&label));
        bag.set("techn", text(r.technology.as_deref().unwrap_or("")));
        bag.set("descr", Val::Text(String::new()));
        if let Some(stroke) = stroke {
            bag.set("lineColor", Val::Str(stroke));
        }
        if let Some(color) = color {
            bag.set("textColor", Val::Str(color));
        }
        bag.set("wrap", wrap.clone());
        db.rels.push(bag);
        let dash = keys.iter().find(|(k, ..)| *k == "line").and_then(|(_, v, _)| match *v {
            "dashed" => Some("3"),
            "dotted" => Some("2"),
            _ => None,
        });
        beta.rels.push(RelLook {
            start: r.start,
            end: r.end,
            dash,
        });
    }
    if legend {
        beta.legend = legend_rows(&flat, &relations, &styles, &mut invalid);
    }
    if !invalid.is_empty() {
        warn(format!(
            "c4-beta: not a colour, so the theme colour is drawn instead: {}",
            invalid.join(", ")
        ));
    }
    if let Some(title) = title {
        db.set_title(title)?;
    }
    db.set_acc_title(&acc_title);
    db.set_acc_description(&acc_descr);
    db.set_direction(direction);
    db.c4_type = "c4-beta".into();
    db.beta = Some(Box::new(beta));
    Ok(())
}

/// The legend's rows (`beta/legend.ts`): a row per kind of element drawn as
/// a shape in first-use order (`External …` for an element tagged
/// `external`), then a row per tag style with a colour that an element or
/// relation carries.
fn legend_rows(flat: &[Flat<'_>], relations: &[&parser::RelationNode], styles: &[StyleNode], invalid: &mut Vec<String>) -> Vec<LegendRow> {
    let mut rows: Vec<LegendRow> = vec![];
    for f in flat.iter().filter(|f| !f.boundary) {
        let kind = legacy_kind(f.node.kind, &f.node.tags);
        let name = kind_name(f.node.kind);
        let label = if kind.starts_with("external_") {
            format!("External {name}")
        } else {
            name.to_owned()
        };
        if !rows.iter().any(|r| r.label == label) {
            let [fill, stroke, _] = colours(&keys_of(styles, &[f.node.kind.word()]), invalid);
            rows.push(LegendRow {
                label,
                kind: Some(kind),
                fill,
                stroke,
            });
        }
    }
    let used = |tag: &str| flat.iter().any(|f| f.node.tags.iter().any(|t| t == tag)) || relations.iter().any(|r| r.tags.iter().any(|t| t == tag));
    let mut targets: Vec<&str> = vec![];
    for style in styles {
        if used(&style.target) && !targets.contains(&style.target.as_str()) {
            targets.push(&style.target);
        }
    }
    for target in targets {
        let keys = keys_of(styles, &[target]);
        let mut get = |want: &str| keys.iter().find(|(k, ..)| *k == want).and_then(|(k, v, t)| colour(v, invalid, k, t));
        let (fill, stroke) = (get("fill"), get("stroke"));
        if fill.is_some() || stroke.is_some() {
            rows.push(LegendRow {
                label: target.to_owned(),
                kind: None,
                fill,
                stroke,
            });
        }
    }
    rows
}

#[cfg(test)]
mod tests;
