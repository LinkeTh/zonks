//! `UsecaseModelBuilder.finalize`: the declaration pass and the
//! materialization phases, in the builder's order.
use super::{
    Boundary, BoundaryState, Builder, JsonNode, Model, Note, Ordered, Origin, Relationship, Res, State, first_of, push_unique, record_first,
};
use crate::diagrams::usecase::json::{self, Json};
use crate::diagrams::usecase::parser::{BoundaryDraft, Drafts, ElementDraft, ElementKind, JsonDraft, MetaValue, MetadataAssignment};
use crate::diagrams::usecase::{Failure, Location};

/// A declaration in source order.
enum Decl<'a> {
    Element(&'a ElementDraft),
    Boundary(&'a BoundaryDraft),
    Json(&'a JsonDraft),
    Edge(&'a (String, Location)),
}

/// A class or style target of `applyClassesAndStyles`.
enum Stylable {
    Actor,
    UseCase,
    Boundary,
    Json,
    Edge(usize),
}

/// The builder with its symbol tables during `finalize`.
struct Finalizer<'a> {
    b: Builder<'a>,
    symbols: Ordered<Origin>,
    elements: Ordered<State>,
    boundaries: Ordered<BoundaryState>,
    /// The first source offset of each id.
    first: Vec<(String, usize)>,
    /// Explicit and anonymous edge ids to relationship indices.
    edges: Ordered<usize>,
}

/// `finalize(headerSpan)` and `db.commit(model)`.
pub(crate) fn finalize<'a>(text: &'a str, map: &'a crate::diagnostics::SourceMap<'a>, d: Drafts) -> Result<Model, Failure> {
    // `parseOrderedJsonObject`, which the visitor runs while visiting.
    let mut json_values = vec![];
    for draft in &d.json {
        json_values.push(json::parse_object(&text[draft.literal.0..draft.literal.1], draft.literal.0)?);
    }
    let mut f = Finalizer {
        b: Builder {
            map,
            model: Model {
                direction: "LR".into(),
                ..Model::default()
            },
        },
        symbols: Ordered::default(),
        elements: Ordered::default(),
        boundaries: Ordered::default(),
        first: vec![],
        edges: Ordered::default(),
    };
    f.collect_declarations(&d)?;
    f.materialize_elements();
    f.materialize_boundaries();
    f.materialize_json(&d, &json_values);
    f.materialize_relationships(&d)?;
    f.reorder_elements();
    for a in &d.metadata_assignments {
        f.apply_metadata_assignment(a)?;
    }
    for &index in f.edges.values() {
        let r = &mut f.b.model.relationships[index];
        if r.animation.is_some() {
            r.animate = true;
        }
    }
    f.validate_and_refresh_elements()?;
    f.refresh_boundaries(&d)?;
    f.materialize_notes(&d)?;
    // `applyClassDefinitions`.
    for (ids, styles) in &d.class_definitions {
        for id in ids {
            f.b.model.class_defs.set(id, styles.clone());
        }
    }
    f.apply_classes_and_styles(&d)?;
    let mut model = f.b.model;
    if let Some(direction) = d.directions.last() {
        model.direction = direction.clone();
    }
    model.acc_title = d.acc_title.unwrap_or_default();
    model.acc_description = d.acc_description.unwrap_or_default();
    model.declared = f.first;
    Ok(model)
}

impl Finalizer<'_> {
    /// Records the first offsets and collects the declarations in source
    /// order into the symbol tables.
    fn collect_declarations(&mut self, d: &Drafts) -> Res<()> {
        for r in &d.relationships {
            record_first(&mut self.first, &r.source.id, r.source.location.span.0);
            record_first(&mut self.first, &r.target.id, r.target.location.span.0);
        }
        for e in &d.elements {
            record_first(&mut self.first, &e.id, e.location.span.0);
        }
        for e in &d.boundaries {
            record_first(&mut self.first, &e.id, e.location.span.0);
        }
        for e in &d.json {
            record_first(&mut self.first, &e.id, e.location.span.0);
        }
        let mut declarations: Vec<(usize, Decl)> = d
            .elements
            .iter()
            .map(|e| (e.location.span.0, Decl::Element(e)))
            .chain(d.boundaries.iter().map(|e| (e.location.span.0, Decl::Boundary(e))))
            .chain(d.json.iter().map(|e| (e.location.span.0, Decl::Json(e))))
            .chain(
                d.relationships
                    .iter()
                    .filter_map(|r| r.explicit_id.as_ref())
                    .map(|e| (e.1.span.0, Decl::Edge(e))),
            )
            .collect();
        declarations.sort_by_key(|(o, _)| *o);
        let b = &mut self.b;
        for (_, decl) in &declarations {
            match decl {
                Decl::Element(e) => b.collect_element(e, &mut self.symbols, &mut self.elements)?,
                Decl::Boundary(e) => {
                    b.collect_boundary(e, &mut self.symbols, &mut self.boundaries)?;
                }
                Decl::Json(e) => b.register_unique(&mut self.symbols, &e.id, "json", &e.location)?,
                Decl::Edge((id, location)) => {
                    b.register_unique(&mut self.symbols, id, "edge", location)?;
                }
            }
        }
        Ok(())
    }

    /// The ids of `map` sorted by their first source offset.
    fn by_first<V>(&self, map: &Ordered<V>) -> Vec<String> {
        let mut ids: Vec<String> = map.0.iter().map(|(k, _)| k.clone()).collect();
        ids.sort_by_key(|id| first_of(&self.first, id));
        ids
    }

    /// `materializeElements`.
    fn materialize_elements(&mut self) {
        for id in self.by_first(&self.elements) {
            let s = self.elements.get(&id).unwrap().clone();
            self.b.set_element_model(&s);
        }
    }

    /// `materializeBoundaries`.
    fn materialize_boundaries(&mut self) {
        for id in self.by_first(&self.boundaries) {
            let s = self.boundaries.get(&id).unwrap();
            self.b.model.boundaries.set(
                &id,
                Boundary {
                    id: id.clone(),
                    label: s.label.clone(),
                    kind: s.kind.clone().unwrap_or_else(|| "rect".into()),
                    members: vec![],
                    classes: s.classes.clone(),
                    styles: vec![],
                },
            );
        }
    }

    /// `materializeJson`.
    fn materialize_json(&mut self, d: &Drafts, json_values: &[Json]) {
        let mut json_order: Vec<usize> = (0..d.json.len()).collect();
        json_order.sort_by_key(|&i| first_of(&self.first, &d.json[i].id));
        for i in json_order {
            let draft = &d.json[i];
            self.b.model.json_nodes.set(
                &draft.id,
                JsonNode {
                    id: draft.id.clone(),
                    value: json_values[i].clone(),
                    classes: draft.classes.clone(),
                    styles: vec![],
                },
            );
        }
    }

    /// `materializeRelationships`: edge ids to relationship indices.
    fn materialize_relationships(&mut self, d: &Drafts) -> Res<()> {
        let mut anonymous = 0;
        for r in &d.relationships {
            let source = self
                .b
                .resolve_endpoint(&r.source, &mut self.symbols, &mut self.elements, &mut self.first)?;
            let target = self
                .b
                .resolve_endpoint(&r.target, &mut self.symbols, &mut self.elements, &mut self.first)?;
            self.b.validate_relationship(r, source, target, &self.symbols)?;
            let id = match &r.explicit_id {
                Some((id, _)) => id.clone(),
                None => {
                    anonymous += 1;
                    format!("edge-{}", anonymous - 1)
                }
            };
            self.b.model.relationships.push(Relationship {
                id: id.clone(),
                explicit_id: r.explicit_id.is_some(),
                source: r.source.id.clone(),
                target: r.target.id.clone(),
                kind: r.arrow.kind,
                arrow_type: r.arrow.arrow_type,
                label: r.arrow.label.clone(),
                minlen: r.arrow.minlen,
                classes: vec![],
                styles: vec![],
                animate: false,
                animation: None,
                at: r.location.span.0.min(r.source.location.span.0),
            });
            self.edges.set(&id, self.b.model.relationships.len() - 1);
        }
        Ok(())
    }

    /// `reorderElements`.
    fn reorder_elements(&mut self) {
        let actors = std::mem::take(&mut self.b.model.actors);
        let use_cases = std::mem::take(&mut self.b.model.use_cases);
        for id in self.by_first(&self.elements) {
            if !actors.contains(&id) && !use_cases.contains(&id) {
                let s = self.elements.get(&id).unwrap().clone();
                self.b.set_element_model(&s);
            }
            let model = &mut self.b.model;
            let actor = actors.get(&id).or(model.actors.get(&id)).cloned();
            let use_case = use_cases.get(&id).or(model.use_cases.get(&id)).cloned();
            if let Some(actor) = actor {
                model.actors.set(&id, actor);
            } else if let Some(use_case) = use_case {
                model.use_cases.set(&id, use_case);
            }
        }
    }

    /// `applyMetadataAssignments` for one assignment.
    fn apply_metadata_assignment(&mut self, a: &MetadataAssignment) -> Res<()> {
        let b = &mut self.b;
        let Some(origin) = self.symbols.get(&a.target) else {
            let inferred = Builder::infer_metadata_kind(&a.metadata)
                .map(|k| format!(" (metadata implies {k})"))
                .unwrap_or_default();
            return Err(b.error(format!(
                "Metadata target '{}' is unresolved{inferred} at {}",
                a.target,
                b.loc(&a.target_location)
            )));
        };
        match origin.kind {
            "actor" | "usecase" => {
                let mut state = self.elements.get(&a.target).unwrap().clone();
                for p in &a.metadata.properties {
                    if state.kind == ElementKind::Actor {
                        b.apply_actor_property(&mut state, p, true)?;
                    } else if let ("business", MetaValue::Bool(v)) = (p.key.as_str(), &p.value) {
                        state.business = Some(*v);
                    } else {
                        return Err(b.invalid_metadata(&state.id, state.kind.name(), p));
                    }
                }
                self.elements.set(&a.target, state);
            }
            "boundary" => {
                for p in &a.metadata.properties {
                    match (&p.key[..], &p.value) {
                        ("type", MetaValue::Str(v)) if v == "rect" || v == "package" => {
                            let mut s = self.boundaries.get(&a.target).unwrap().clone();
                            s.kind = Some(v.clone());
                            self.boundaries.set(&a.target, s);
                        }
                        _ => return Err(b.invalid_metadata(&a.target, origin.kind, p)),
                    }
                }
            }
            "edge" => {
                let Some(&index) = self.edges.get(&a.target) else {
                    return Err(b.error(format!(
                        "Metadata target '{}' is not an explicit edge at {}",
                        a.target,
                        b.loc(&a.target_location)
                    )));
                };
                for p in &a.metadata.properties {
                    let r = &mut b.model.relationships[index];
                    match (&p.key[..], &p.value) {
                        ("animate", MetaValue::Bool(v)) => r.animate = *v,
                        ("animation", MetaValue::Str(v)) if v == "fast" || v == "slow" => {
                            r.animation = Some(v.clone());
                            r.animate = true;
                        }
                        _ => return Err(b.invalid_metadata(&a.target, origin.kind, p)),
                    }
                }
            }
            kind => {
                if let Some(p) = a.metadata.properties.first() {
                    return Err(b.invalid_metadata(&a.target, kind, p));
                }
            }
        }
        Ok(())
    }

    /// `validateAndRefreshElements`.
    fn validate_and_refresh_elements(&mut self) -> Res<()> {
        let b = &mut self.b;
        for s in self.elements.values().cloned().collect::<Vec<_>>() {
            let has_icon = s.icon.as_ref().is_some_and(|i| !i.is_empty());
            let kind = if has_icon { "icon" } else { s.actor_type.as_deref().unwrap_or("normal") };
            if s.kind == ElementKind::Actor {
                if has_icon && s.actor_type.as_ref().is_some_and(|t| t != "normal") {
                    return Err(b.error(format!(
                        "Actor '{}' cannot combine icon with type '{}' at {}",
                        s.id,
                        s.actor_type.as_ref().unwrap(),
                        b.loc(&s.location)
                    )));
                }
                if s.business == Some(true) && matches!(kind, "icon" | "awesome") {
                    return Err(b.error(format!(
                        "Business actor '{}' must use normal or hollow geometry at {}",
                        s.id,
                        b.loc(&s.location)
                    )));
                }
            } else if s.shape.unwrap_or("ellipse") == "rect" && s.business == Some(true) {
                return Err(b.error(format!(
                    "Rectangular use case '{}' cannot be a business use case at {}",
                    s.id,
                    b.loc(&s.location)
                )));
            }
            b.set_element_model(&s);
        }
        Ok(())
    }

    /// `refreshBoundaries`: the members in source order.
    fn refresh_boundaries(&mut self, d: &Drafts) -> Res<()> {
        let b = &mut self.b;
        for (_, s) in self.boundaries.0.iter_mut() {
            s.members.clear();
        }
        let mut members: Vec<&ElementDraft> = d.elements.iter().collect();
        members.sort_by_key(|e| e.location.span.0);
        for draft in members {
            let Some((parent, parent_location)) = &draft.parent else {
                continue;
            };
            let Some(boundary) = self.boundaries.get_mut(parent) else {
                return Err(b.error(format!(
                    "Parent boundary '{parent}' for '{}' is unresolved at {}",
                    draft.id,
                    b.loc(parent_location)
                )));
            };
            if !boundary.members.contains(&draft.id) {
                boundary.members.push(draft.id.clone());
            }
        }
        for s in self.elements.values() {
            if let Some((parent, location)) = &s.parent
                && !self.boundaries.contains(parent)
            {
                return Err(b.error(format!("Parent boundary '{parent}' for '{}' is unresolved at {}", s.id, b.loc(location))));
            }
        }
        for (id, s) in &self.boundaries.0 {
            let m = b.model.boundaries.get_mut(id).unwrap();
            m.kind = s.kind.clone().unwrap_or_else(|| "rect".into());
            m.members = s.members.clone();
            m.classes = s.classes.clone();
            m.styles = vec![];
        }
        Ok(())
    }

    /// `materializeNotes`.
    fn materialize_notes(&mut self, d: &Drafts) -> Res<()> {
        let b = &mut self.b;
        for (n, note) in d.notes.iter().enumerate() {
            let Some(origin) = self.symbols.get(&note.target) else {
                return Err(b.error(format!("Note target '{}' is unresolved at {}", note.target, b.loc(&note.target_location))));
            };
            if !matches!(origin.kind, "actor" | "usecase") {
                return Err(b.conflict(
                    format!("Note target '{}' must be an actor or use case, not {}", note.target, origin.kind),
                    &note.target_location,
                    &origin.location,
                    None,
                    None,
                ));
            }
            let id = format!("note-{n}");
            b.model.notes.set(
                &id,
                Note {
                    id: id.clone(),
                    target: note.target.clone(),
                    label: note.label.clone(),
                    at: note.target_location.span.0,
                },
            );
        }
        Ok(())
    }

    /// `applyClassesAndStyles`.
    fn apply_classes_and_styles(&mut self, d: &Drafts) -> Res<()> {
        for (targets, classes) in &d.class_assignments {
            for (id, location) in targets {
                let s = self.stylable(id, location)?;
                push_unique(stylable_list(&mut self.b.model, &s, id, false), classes);
            }
        }
        for (id, location, styles) in &d.style_assignments {
            let s = self.stylable(id, location)?;
            stylable_list(&mut self.b.model, &s, id, true).extend(styles.iter().cloned());
        }
        Ok(())
    }

    /// The class or style target `id` (an error when unresolved or anonymous).
    fn stylable(&self, id: &str, location: &Location) -> Res<Stylable> {
        let b = &self.b;
        let target = match self.symbols.get(id).map(|o| o.kind) {
            Some("actor") if b.model.actors.contains(id) => Some(Stylable::Actor),
            Some("usecase") if b.model.use_cases.contains(id) => Some(Stylable::UseCase),
            Some("boundary") if b.model.boundaries.contains(id) => Some(Stylable::Boundary),
            Some("json") if b.model.json_nodes.contains(id) => Some(Stylable::Json),
            Some("edge") => self.edges.get(id).map(|i| Stylable::Edge(*i)),
            _ => None,
        };
        target.ok_or_else(|| b.error(format!("Class/style target '{id}' is unresolved or anonymous at {}", b.loc(location))))
    }
}

/// The class (or with `styles` the style) list of a stylable target.
fn stylable_list<'m>(m: &'m mut Model, s: &Stylable, id: &str, styles: bool) -> &'m mut Vec<String> {
    let (classes, style) = match s {
        Stylable::Actor => {
            let a = m.actors.get_mut(id).unwrap();
            (&mut a.classes, &mut a.styles)
        }
        Stylable::UseCase => {
            let a = m.use_cases.get_mut(id).unwrap();
            (&mut a.classes, &mut a.styles)
        }
        Stylable::Boundary => {
            let a = m.boundaries.get_mut(id).unwrap();
            (&mut a.classes, &mut a.styles)
        }
        Stylable::Json => {
            let a = m.json_nodes.get_mut(id).unwrap();
            (&mut a.classes, &mut a.styles)
        }
        Stylable::Edge(i) => {
            let a = &mut m.relationships[*i];
            (&mut a.classes, &mut a.styles)
        }
    };
    if styles { style } else { classes }
}
