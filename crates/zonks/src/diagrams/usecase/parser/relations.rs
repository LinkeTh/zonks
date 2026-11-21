//! The actor, entity and relation rules with their arrows and labels.
use super::{
    Arrow, Entity, LABEL_PATHS, NAME_PATHS, Parser, Relation, RelationDraft, RelationType, Res, arrow, arrow_start, endpoint, generate_id,
    label_start,
};
use crate::diagrams::usecase::lexer::{Kind, Token};
use crate::diagrams::usecase::{Label, LabelType};

impl Parser<'_> {
    pub(super) fn actor_statement(&mut self) -> Res<()> {
        self.take();
        let mut items = vec![self.actor_item()?];
        let mut relation = None;
        let first = self.at;
        if self.kind(1) == Kind::Comma {
            while self.kind(1) == Kind::Comma {
                self.take();
                items.push(self.actor_item()?);
            }
        } else if self.kind(1) == Kind::Identifier || arrow_start(self.kind(1)) {
            relation = Some(self.relation_tail()?);
        }
        let location = relation.as_ref().map(|_| self.node_location(first));
        for item in &items {
            let draft = self.actor_draft(item);
            self.drafts.elements.push(draft);
        }
        if let Some(relation) = relation {
            if relation.target.explicit_declaration {
                let draft = self.entity_draft(&relation.target);
                self.drafts.elements.push(draft);
            }
            let source = endpoint(&items[0], Some(true));
            let target = endpoint(&relation.target, None);
            self.drafts.relationships.push(RelationDraft {
                source,
                target,
                location: location.unwrap(),
                explicit_id: relation.explicit_id,
                arrow: relation.arrow,
            });
        }
        self.line_end()
    }

    pub(super) fn actor_item(&mut self) -> Res<Entity> {
        let mut entity = match self.kind(1) {
            Kind::Identifier => {
                let t = self.take();
                let label = if self.kind(1) == Kind::LeftParen {
                    self.take();
                    let label = self.node_label()?;
                    self.consume(Kind::RightParen)?;
                    label
                } else {
                    self.token_label(t)
                };
                Entity {
                    id: self.image(t).to_owned(),
                    label,
                    location: self.token_location(t),
                    generated: false,
                    shape: None,
                    metadata: None,
                    stereotype: None,
                    classes: vec![],
                    explicit_declaration: false,
                }
            }
            Kind::PlainString | Kind::MarkdownString => {
                let t = self.take();
                let label = self.token_label(t);
                Entity {
                    id: generate_id(&label.text),
                    label,
                    location: self.token_location(t),
                    generated: true,
                    shape: None,
                    metadata: None,
                    stereotype: None,
                    classes: vec![],
                    explicit_declaration: false,
                }
            }
            _ => return Err(self.no_viable(NAME_PATHS)),
        };
        if self.kind(1) == Kind::MetadataStart {
            entity.metadata = Some(self.metadata()?);
        }
        if self.kind(1) == Kind::StereotypeStart {
            entity.stereotype = Some(self.stereotype()?);
        }
        if self.kind(1) == Kind::ClassSeparator {
            entity.classes = self.class_suffix()?;
        }
        Ok(entity)
    }

    pub(super) fn entity_statement(&mut self) -> Res<()> {
        let mut source = self.entity_name()?;
        if !(self.kind(1) == Kind::Identifier || arrow_start(self.kind(1))) {
            source.explicit_declaration = true;
            source.shape.get_or_insert("ellipse");
            let draft = self.entity_draft(&source);
            self.drafts.elements.push(draft);
            return self.line_end();
        }
        if source.explicit_declaration {
            let draft = self.entity_draft(&source);
            self.drafts.elements.push(draft);
        }
        let first = self.at;
        let relation = self.relation_tail()?;
        let location = self.node_location(first);
        if relation.target.explicit_declaration {
            let draft = self.entity_draft(&relation.target);
            self.drafts.elements.push(draft);
        }
        self.drafts.relationships.push(RelationDraft {
            source: endpoint(&source, None),
            target: endpoint(&relation.target, None),
            location,
            explicit_id: relation.explicit_id,
            arrow: relation.arrow,
        });
        self.line_end()
    }

    pub(super) fn entity_name(&mut self) -> Res<Entity> {
        let mut entity = match self.kind(1) {
            Kind::Identifier => {
                let t = self.take();
                let mut shape = None;
                let label = match self.kind(1) {
                    Kind::LeftParen => {
                        self.take();
                        let label = self.node_label()?;
                        self.consume(Kind::RightParen)?;
                        shape = Some("ellipse");
                        label
                    }
                    Kind::LeftBracket => {
                        self.take();
                        let label = self.node_label()?;
                        self.consume(Kind::RightBracket)?;
                        shape = Some("rect");
                        label
                    }
                    _ => self.token_label(t),
                };
                Entity {
                    id: self.image(t).to_owned(),
                    label,
                    location: self.token_location(t),
                    generated: false,
                    shape,
                    metadata: None,
                    stereotype: None,
                    classes: vec![],
                    explicit_declaration: false,
                }
            }
            Kind::PlainString | Kind::MarkdownString => {
                let t = self.take();
                let label = self.token_label(t);
                Entity {
                    id: generate_id(&label.text),
                    label,
                    location: self.token_location(t),
                    generated: true,
                    shape: None,
                    metadata: None,
                    stereotype: None,
                    classes: vec![],
                    explicit_declaration: false,
                }
            }
            _ => return Err(self.no_viable(NAME_PATHS)),
        };
        if self.kind(1) == Kind::MetadataStart {
            entity.metadata = Some(self.metadata()?);
        }
        if self.kind(1) == Kind::StereotypeStart {
            entity.stereotype = Some(self.stereotype()?);
        }
        if self.kind(1) == Kind::ClassSeparator {
            entity.classes = self.class_suffix()?;
        }
        entity.explicit_declaration = entity.shape.is_some() || entity.metadata.is_some() || entity.stereotype.is_some();
        Ok(entity)
    }

    /// `nodeLabel` / `edgeLabel`: a string, or the source text of a run of
    /// label tokens.
    pub(super) fn node_label(&mut self) -> Res<Label> {
        match self.kind(1) {
            Kind::PlainString | Kind::MarkdownString => {
                let t = self.take();
                Ok(self.token_label(t))
            }
            k if k.is_label_text() => {
                let t = self.take();
                let start = self.span(t).0;
                let mut end = self.span(self.la(0)).1;
                while self.kind(1).is_label_text() {
                    let t = self.take();
                    end = self.span(t).1;
                }
                Ok(Label {
                    text: self.text[start..end].to_owned(),
                    kind: LabelType::Text,
                })
            }
            _ => Err(self.no_viable(LABEL_PATHS)),
        }
    }

    fn relation_tail(&mut self) -> Res<Relation> {
        let mut explicit_id = None;
        if self.kind(1) == Kind::Identifier && self.kind(2) == Kind::At {
            let t = self.take();
            self.take();
            explicit_id = Some((self.image(t).to_owned(), self.token_location(t)));
        }
        let arrow = self.arrow()?;
        let target = self.entity_name()?;
        Ok(Relation { explicit_id, arrow, target })
    }

    /// `solidMinlen(token)`.
    fn solid_minlen(&self, t: Token) -> f64 {
        let dashes = self.image(t).matches('-').count();
        let dashes = if dashes == 0 { 2 } else { dashes };
        (dashes as f64 - 1.0).max(1.0)
    }

    /// `hasLabeledRight(allowed)`.
    fn has_labeled_right(&self, allowed: &[Kind]) -> bool {
        if !label_start(self.kind(1)) {
            return false;
        }
        let mut k = 2;
        loop {
            let kind = self.kind(k);
            if allowed.contains(&kind) {
                return true;
            }
            if !label_start(kind) {
                return false;
            }
            k += 1;
        }
    }

    pub(super) fn arrow(&mut self) -> Res<Arrow> {
        use Kind::*;
        let association = |arrow_type, minlen, label| Arrow {
            kind: RelationType::Association,
            arrow_type,
            label,
            minlen,
        };
        match self.kind(1) {
            DependencyArrow => {
                self.take();
                self.consume(Colon)?;
                let t = self.la(1);
                let kind = match t.kind {
                    Include => RelationType::Include,
                    Extend => RelationType::Extend,
                    _ => return Err(self.no_viable(&["INCLUDE", "EXTEND"])),
                };
                self.take();
                Ok(Arrow {
                    kind,
                    arrow_type: arrow::SOLID_ARROW,
                    label: Some(Label {
                        text: kind.name().to_owned(),
                        kind: LabelType::Text,
                    }),
                    minlen: 1.0,
                })
            }
            Generalization => {
                self.take();
                Ok(Arrow {
                    kind: RelationType::Generalization,
                    arrow_type: arrow::SOLID_ARROW,
                    label: None,
                    minlen: 1.0,
                })
            }
            ForwardSolid => {
                let t = self.take();
                Ok(association(arrow::SOLID_ARROW, self.solid_minlen(t), None))
            }
            BackwardSolid => {
                let t = self.take();
                if self.image(t) == "<--" && self.has_labeled_right(&[MarkerlessSolid]) && label_start(self.kind(1)) {
                    let label = self.edge_label()?;
                    let end = self.consume(MarkerlessSolid)?;
                    return Ok(association(arrow::BACK_ARROW, self.solid_minlen(end), Some(label)));
                }
                Ok(association(arrow::BACK_ARROW, self.solid_minlen(t), None))
            }
            MarkerlessSolid => {
                let t = self.take();
                if self.image(t) == "--"
                    && self.has_labeled_right(&[ForwardSolid, MarkerlessSolid, ForwardCircle, ForwardCross])
                    && label_start(self.kind(1))
                {
                    let label = self.edge_label()?;
                    let end = self.la(1);
                    let arrow_type = match end.kind {
                        ForwardSolid => arrow::SOLID_ARROW,
                        MarkerlessSolid => arrow::LINE_SOLID,
                        ForwardCircle => arrow::CIRCLE_ARROW,
                        ForwardCross => arrow::CROSS_ARROW,
                        _ => {
                            return Err(self.no_viable(&["FORWARD_SOLID", "MARKERLESS_SOLID", "FORWARD_CIRCLE", "FORWARD_CROSS"]));
                        }
                    };
                    self.take();
                    let minlen = if matches!(arrow_type, arrow::SOLID_ARROW | arrow::LINE_SOLID) {
                        self.solid_minlen(end)
                    } else {
                        1.0
                    };
                    return Ok(association(arrow_type, minlen, Some(label)));
                }
                Ok(association(arrow::LINE_SOLID, self.solid_minlen(t), None))
            }
            ForwardCircle => {
                self.take();
                Ok(association(arrow::CIRCLE_ARROW, 1.0, None))
            }
            ForwardCross => {
                self.take();
                Ok(association(arrow::CROSS_ARROW, 1.0, None))
            }
            BackwardCircle | BackwardCross => {
                let t = self.take();
                let arrow_type = if t.kind == BackwardCircle {
                    arrow::CIRCLE_ARROW_REVERSED
                } else {
                    arrow::CROSS_ARROW_REVERSED
                };
                let mut label = None;
                if self.has_labeled_right(&[MarkerlessSolid]) && label_start(self.kind(1)) {
                    label = Some(self.edge_label()?);
                    self.consume(MarkerlessSolid)?;
                }
                Ok(association(arrow_type, 1.0, label))
            }
            _ => Err(self.no_viable(&[
                "DEPENDENCY_ARROW",
                "GENERALIZATION",
                "FORWARD_SOLID",
                "BACKWARD_SOLID",
                "MARKERLESS_SOLID",
                "FORWARD_CIRCLE",
                "BACKWARD_CIRCLE",
                "FORWARD_CROSS",
                "BACKWARD_CROSS",
            ])),
        }
    }

    fn edge_label(&mut self) -> Res<Label> {
        self.node_label()
    }
}
