//! The builder steps: collecting declarations, resolving endpoints and
//! validating relationships and metadata.
use super::{Actor, BoundaryState, Builder, Ordered, Origin, Res, State, UseCase, generated_from, push_unique, record_first};
use crate::diagrams::usecase::parser::{
    BoundaryDraft, ElementDraft, ElementKind, Endpoint, MetaValue, Metadata, Property, RelationDraft, RelationType, arrow,
};
use crate::diagrams::usecase::{Failure, Location, location_text};

impl Builder<'_> {
    pub(super) fn loc(&self, l: &Location) -> String {
        location_text(self.map, l)
    }

    pub(super) fn error(&self, message: String) -> Failure {
        Failure::Error(message.into())
    }

    /// `conflict(message, current, previous, currentLabel, previousLabel)`.
    pub(super) fn conflict(
        &self,
        message: String,
        current: &Location,
        previous: &Location,
        current_label: Option<String>,
        previous_label: Option<String>,
    ) -> Failure {
        let suffix = |l: Option<String>| l.map(|l| format!(" (label \"{l}\")")).unwrap_or_default();
        self.error(format!(
            "{message} at {}{}; previous declaration at {}{}",
            self.loc(current),
            suffix(current_label),
            self.loc(previous),
            suffix(previous_label)
        ))
    }

    pub(super) fn invalid_metadata(&self, id: &str, kind: &str, p: &Property) -> Failure {
        self.error(format!(
            "Metadata property '{}' is invalid for {kind} '{id}' at {}",
            p.key,
            self.loc(&p.location)
        ))
    }

    pub(super) fn collect_element(&self, draft: &ElementDraft, symbols: &mut Ordered<Origin>, states: &mut Ordered<State>) -> Res<()> {
        let draft_label = draft.generated.then(|| draft.label.text.clone());
        if let Some(origin) = symbols.get(&draft.id) {
            if origin.kind != draft.kind.name() {
                return Err(self.conflict(
                    format!("ID '{}' is declared as both {} and {}", draft.id, origin.kind, draft.kind.name()),
                    &draft.location,
                    &origin.location,
                    draft_label,
                    generated_from(origin),
                ));
            }
            if origin.generated || draft.generated {
                return Err(self.conflict(
                    format!("Generated ID '{}' collides with another declaration", draft.id),
                    &draft.location,
                    &origin.location,
                    draft_label,
                    generated_from(origin),
                ));
            }
        }
        let Some(existing) = states.get(&draft.id).cloned() else {
            let mut state = State {
                kind: draft.kind,
                id: draft.id.clone(),
                label: draft.label.clone(),
                location: draft.location.clone(),
                classes: draft.classes.clone(),
                parent: draft.parent.clone(),
                shape: draft.shape,
                stereotype_location: draft.stereotype.as_ref().map(|_| draft.location.clone()),
                stereotype: draft.stereotype.clone(),
                business: None,
                actor_type: None,
                icon: None,
            };
            self.apply_declaration_metadata(&mut state, draft.metadata.as_ref())?;
            states.set(&draft.id, state);
            symbols.set(
                &draft.id,
                Origin {
                    kind: draft.kind.name(),
                    location: draft.location.clone(),
                    generated: draft.generated,
                    label: Some(draft.label.text.clone()),
                },
            );
            return Ok(());
        };
        let mut existing = existing;
        if existing.label != draft.label {
            return Err(self.conflict(
                format!("ID '{}' has conflicting labels", draft.id),
                &draft.location,
                &existing.location,
                None,
                None,
            ));
        }
        if let (Some(a), Some(b)) = (draft.shape, existing.shape)
            && a != b
        {
            return Err(self.conflict(
                format!("Use case '{}' has conflicting shapes", draft.id),
                &draft.location,
                &existing.location,
                None,
                None,
            ));
        }
        if let (Some(a), Some(b)) = (&draft.parent, &existing.parent)
            && a.0 != b.0
        {
            return Err(self.conflict(
                format!("Element '{}' belongs to more than one system boundary", draft.id),
                &a.1,
                &b.1,
                None,
                None,
            ));
        }
        if let (Some(a), Some(b)) = (&draft.stereotype, &existing.stereotype)
            && a != b
        {
            return Err(self.conflict(
                format!("Element '{}' has conflicting stereotypes", draft.id),
                &draft.location,
                existing.stereotype_location.as_ref().unwrap_or(&existing.location),
                None,
                None,
            ));
        }
        if existing.shape.is_none() {
            existing.shape = draft.shape;
        }
        if existing.parent.is_none() {
            existing.parent = draft.parent.clone();
        }
        if existing.stereotype.is_none() {
            existing.stereotype = draft.stereotype.clone();
        }
        if existing.stereotype_location.is_none() && draft.stereotype.is_some() {
            existing.stereotype_location = Some(draft.location.clone());
        }
        push_unique(&mut existing.classes, &draft.classes);
        self.apply_declaration_metadata(&mut existing, draft.metadata.as_ref())?;
        states.set(&draft.id, existing);
        Ok(())
    }

    fn apply_declaration_metadata(&self, state: &mut State, metadata: Option<&Metadata>) -> Res<()> {
        let Some(metadata) = metadata else {
            return Ok(());
        };
        for p in &metadata.properties {
            if state.kind == ElementKind::Actor {
                self.apply_actor_property(state, p, false)?;
            } else if let ("business", MetaValue::Bool(b)) = (p.key.as_str(), &p.value) {
                if state.business.is_some_and(|x| x != *b) {
                    return Err(self.conflict(
                        format!("Use case '{}' has conflicting business metadata", state.id),
                        &p.location,
                        &state.location,
                        None,
                        None,
                    ));
                }
                state.business = Some(*b);
            } else {
                return Err(self.invalid_metadata(&state.id, state.kind.name(), p));
            }
        }
        Ok(())
    }

    pub(super) fn apply_actor_property(&self, state: &mut State, p: &Property, replace: bool) -> Res<()> {
        let conflict = |what: &str| {
            self.conflict(
                format!("Actor '{}' has conflicting {what} metadata", state.id),
                &p.location,
                &state.location,
                None,
                None,
            )
        };
        match (p.key.as_str(), &p.value) {
            ("type", MetaValue::Str(v)) if matches!(v.as_str(), "normal" | "hollow" | "awesome") => {
                if !replace && state.actor_type.as_ref().is_some_and(|t| t != v) {
                    return Err(conflict("type"));
                }
                state.actor_type = Some(v.clone());
            }
            ("icon", MetaValue::Str(v)) => {
                if !replace && state.icon.as_ref().is_some_and(|t| t != v) {
                    return Err(conflict("icon"));
                }
                state.icon = Some(v.clone());
            }
            ("business", MetaValue::Bool(b)) => {
                if !replace && state.business.is_some_and(|x| x != *b) {
                    return Err(conflict("business"));
                }
                state.business = Some(*b);
            }
            _ => return Err(self.invalid_metadata(&state.id, state.kind.name(), p)),
        }
        Ok(())
    }

    pub(super) fn collect_boundary(&self, draft: &BoundaryDraft, symbols: &mut Ordered<Origin>, states: &mut Ordered<BoundaryState>) -> Res<()> {
        let draft_label = draft.generated.then(|| draft.label.text.clone());
        if let Some(origin) = symbols.get(&draft.id) {
            if origin.kind != "boundary" {
                return Err(self.conflict(
                    format!("ID '{}' is declared as both {} and boundary", draft.id, origin.kind),
                    &draft.location,
                    &origin.location,
                    draft_label,
                    generated_from(origin),
                ));
            }
            if origin.generated || draft.generated {
                return Err(self.conflict(
                    format!("Generated ID '{}' collides with another declaration", draft.id),
                    &draft.location,
                    &origin.location,
                    draft_label,
                    generated_from(origin),
                ));
            }
        }
        if let Some(existing) = states.get(&draft.id) {
            if existing.label != draft.label {
                return Err(self.conflict(
                    format!("Boundary '{}' has conflicting titles", draft.id),
                    &draft.location,
                    &existing.location,
                    None,
                    None,
                ));
            }
            let mut existing = existing.clone();
            push_unique(&mut existing.classes, &draft.classes);
            states.set(&draft.id, existing);
            return Ok(());
        }
        states.set(
            &draft.id,
            BoundaryState {
                label: draft.label.clone(),
                location: draft.location.clone(),
                classes: draft.classes.clone(),
                members: vec![],
                kind: None,
            },
        );
        symbols.set(
            &draft.id,
            Origin {
                kind: "boundary",
                location: draft.location.clone(),
                generated: draft.generated,
                label: Some(draft.label.text.clone()),
            },
        );
        Ok(())
    }

    pub(super) fn register_unique(&self, symbols: &mut Ordered<Origin>, id: &str, kind: &'static str, location: &Location) -> Res<()> {
        if let Some(previous) = symbols.get(id) {
            return Err(self.conflict(
                format!("ID '{id}' is declared more than once ({} and {kind})", previous.kind),
                location,
                &previous.location,
                None,
                generated_from(previous),
            ));
        }
        symbols.set(
            id,
            Origin {
                kind,
                location: location.clone(),
                generated: false,
                label: None,
            },
        );
        Ok(())
    }

    /// `setElementModel(state)`.
    pub(super) fn set_element_model(&mut self, s: &State) {
        if s.kind == ElementKind::Actor {
            // JavaScript truthiness: an empty icon is none.
            let icon = s.icon.clone().filter(|i| !i.is_empty());
            let kind = if icon.is_some() {
                "icon".to_owned()
            } else {
                s.actor_type.clone().unwrap_or_else(|| "normal".into())
            };
            let styles = self.model.actors.get(&s.id).map(|a| a.styles.clone()).unwrap_or_default();
            self.model.use_cases.delete(&s.id);
            self.model.actors.set(
                &s.id,
                Actor {
                    id: s.id.clone(),
                    label: s.label.clone(),
                    kind,
                    icon,
                    business: s.business.unwrap_or(false),
                    stereotype: s.stereotype.clone(),
                    parent_id: s.parent.as_ref().map(|p| p.0.clone()),
                    classes: s.classes.clone(),
                    styles,
                },
            );
        } else {
            let styles = self.model.use_cases.get(&s.id).map(|a| a.styles.clone()).unwrap_or_default();
            self.model.actors.delete(&s.id);
            self.model.use_cases.set(
                &s.id,
                UseCase {
                    id: s.id.clone(),
                    label: s.label.clone(),
                    shape: s.shape.unwrap_or("ellipse").to_owned(),
                    business: s.business.unwrap_or(false),
                    stereotype: s.stereotype.clone(),
                    parent_id: s.parent.as_ref().map(|p| p.0.clone()),
                    classes: s.classes.clone(),
                    styles,
                },
            );
        }
    }

    pub(super) fn resolve_endpoint(
        &self,
        e: &Endpoint,
        symbols: &mut Ordered<Origin>,
        states: &mut Ordered<State>,
        first: &mut Vec<(String, usize)>,
    ) -> Res<&'static str> {
        if e.classes_on_reference && !e.declaration {
            return Err(self.error(format!(
                "Relationship endpoint '{}' uses ::: without declaring the node at {}",
                e.id,
                self.loc(&e.location)
            )));
        }
        if let Some(origin) = symbols.get(&e.id) {
            return Ok(origin.kind);
        }
        states.set(
            &e.id,
            State {
                kind: ElementKind::Usecase,
                id: e.id.clone(),
                label: e.label.clone(),
                location: e.location.clone(),
                classes: vec![],
                parent: None,
                shape: Some("ellipse"),
                stereotype: None,
                stereotype_location: None,
                business: None,
                actor_type: None,
                icon: None,
            },
        );
        symbols.set(
            &e.id,
            Origin {
                kind: "usecase",
                location: e.location.clone(),
                generated: e.generated,
                label: Some(e.label.text.clone()),
            },
        );
        record_first(first, &e.id, e.location.span.0);
        Ok("usecase")
    }

    pub(super) fn validate_relationship(&self, d: &RelationDraft, source: &str, target: &str, symbols: &Ordered<Origin>) -> Res<()> {
        let allowed = |k: &str| matches!(k, "actor" | "usecase" | "json");
        if !allowed(source) {
            return Err(self.conflict(
                format!("Relationship source '{}' cannot be {source}", d.source.id),
                &d.source.location,
                &symbols.get(&d.source.id).unwrap().location,
                None,
                None,
            ));
        }
        if !allowed(target) {
            return Err(self.conflict(
                format!("Relationship target '{}' cannot be {target}", d.target.id),
                &d.target.location,
                &symbols.get(&d.target.id).unwrap().location,
                None,
                None,
            ));
        }
        let kind = d.arrow.kind;
        if matches!(kind, RelationType::Include | RelationType::Extend) && (source != "usecase" || target != "usecase") {
            return Err(self.error(format!(
                "{} relationship requires use-case endpoints at {}",
                kind.name(),
                self.loc(&d.location)
            )));
        }
        if kind == RelationType::Generalization && (!matches!(source, "actor" | "usecase") || source != target) {
            return Err(self.error(format!(
                "Generalization requires actor-to-actor or use-case-to-use-case endpoints at {}",
                self.loc(&d.location)
            )));
        }
        if kind == RelationType::Association && (source == "json" || target == "json") && d.arrow.arrow_type > arrow::LINE_SOLID {
            return Err(self.error(format!(
                "JSON relationship '{}' to '{}' permits only point, reversed-point, or markerless solid association at {}",
                d.source.id,
                d.target.id,
                self.loc(&d.location)
            )));
        }
        Ok(())
    }

    /// `inferMetadataKind(metadata)`.
    pub(super) fn infer_metadata_kind(metadata: &Metadata) -> Option<&'static str> {
        let mut possible = vec!["actor", "usecase", "boundary", "edge"];
        for p in &metadata.properties {
            match p.key.as_str() {
                "icon" => possible = vec!["actor"],
                "animate" | "animation" => possible = vec!["edge"],
                "type" => {
                    possible = match &p.value {
                        MetaValue::Str(v) if v == "rect" || v == "package" => vec!["boundary"],
                        MetaValue::Str(v) if matches!(v.as_str(), "normal" | "hollow" | "awesome") => {
                            vec!["actor"]
                        }
                        _ => vec![],
                    }
                }
                "business" => possible.retain(|k| !matches!(*k, "boundary" | "edge")),
                _ => return None,
            }
        }
        (possible.len() == 1).then(|| possible[0])
    }
}
