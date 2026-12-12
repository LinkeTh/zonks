//! The metadata, system boundary, note, JSON, class and style rules.
use super::{
    BoundaryDraft, Error, JsonDraft, MetaValue, Metadata, MetadataAssignment, NAME_PATHS, NoteDraft, Parser, Property, Res, generate_id, name_start,
    style_component,
};
use crate::diagrams::usecase::Location;
use crate::diagrams::usecase::lexer::Kind;

impl Parser<'_> {
    pub(super) fn metadata(&mut self) -> Res<Metadata> {
        use Kind::*;
        self.take();
        let mut properties = vec![];
        while self.kind(1) == NewLine {
            self.take();
        }
        if matches!(self.kind(1), Identifier | PlainString) {
            properties.push(self.metadata_property()?);
            // `MANY2(metadataSeparator metadataProperty)`: its lookahead
            // paths (to depth 3) against the closing `OPTION2(,)`,
            // `MANY3(NEWLINE)` and `}`.
            loop {
                let (a, b, c) = (self.kind(1), self.kind(2), self.kind(3));
                let property = |k: Kind| matches!(k, Identifier | PlainString);
                let more = (a == Comma && property(b))
                    || (a == NewLine && (b == Comma || property(b)))
                    || (a == Comma && b == NewLine && (c == NewLine || property(c)))
                    || (a == NewLine && b == NewLine && (matches!(c, NewLine | Comma) || property(c)));
                if !more {
                    break;
                }
                if self.kind(1) == Comma {
                    self.take();
                    while self.kind(1) == NewLine {
                        self.take();
                    }
                } else {
                    while self.kind(1) == NewLine {
                        self.take();
                    }
                    if self.kind(1) == Comma {
                        self.take();
                    }
                    while self.kind(1) == NewLine {
                        self.take();
                    }
                }
                properties.push(self.metadata_property()?);
            }
            if self.kind(1) == Comma {
                self.take();
            }
            while self.kind(1) == NewLine {
                self.take();
            }
        }
        self.consume(RightBrace)?;
        Ok(Metadata { properties })
    }

    fn metadata_property(&mut self) -> Res<Property> {
        use Kind::*;
        let key = self.la(1);
        if !matches!(key.kind, Identifier | PlainString) {
            return Err(self.no_viable(&["IDENTIFIER", "PLAIN_STRING"]));
        }
        self.take();
        self.consume(Colon)?;
        let value = self.la(1);
        let value = match value.kind {
            Identifier | PlainString => MetaValue::Str(self.decode_plain(value)),
            True => MetaValue::Bool(true),
            False => MetaValue::Bool(false),
            _ => {
                return Err(self.no_viable(&["IDENTIFIER", "PLAIN_STRING", "TRUE", "FALSE"]));
            }
        };
        self.take();
        Ok(Property {
            key: self.decode_plain(key),
            value,
            location: self.token_location(key),
        })
    }

    pub(super) fn system_boundary_statement(&mut self) -> Res<()> {
        use Kind::*;
        self.take();
        let (id, label, location, generated) = match self.kind(1) {
            Identifier => {
                let t = self.take();
                let label = match self.kind(1) {
                    LeftParen => {
                        self.take();
                        let label = self.node_label()?;
                        self.consume(RightParen)?;
                        label
                    }
                    LeftBracket => {
                        self.take();
                        let label = self.node_label()?;
                        self.consume(RightBracket)?;
                        label
                    }
                    _ => self.token_label(t),
                };
                (self.image(t).to_owned(), label, self.token_location(t), false)
            }
            PlainString | MarkdownString => {
                let t = self.take();
                let label = self.token_label(t);
                (generate_id(&label.text), label, self.token_location(t), true)
            }
            _ => return Err(self.no_viable(NAME_PATHS)),
        };
        let metadata = if self.kind(1) == MetadataStart { Some(self.metadata()?) } else { None };
        let classes = if self.kind(1) == ClassSeparator { self.class_suffix()? } else { vec![] };
        self.line_end()?;
        self.drafts.boundaries.push(BoundaryDraft {
            id: id.clone(),
            label,
            location: location.clone(),
            generated,
            classes,
        });
        let previous = self.parent.replace((id.clone(), location.clone()));
        while matches!(self.kind(1), NewLine | Comment | Actor) || name_start(self.kind(1)) {
            match self.kind(1) {
                NewLine => {
                    self.take();
                }
                Comment => {
                    self.take();
                    self.line_end()?;
                }
                Actor => {
                    self.take();
                    let mut items = vec![self.actor_item()?];
                    while self.kind(1) == Comma {
                        self.take();
                        items.push(self.actor_item()?);
                    }
                    self.line_end()?;
                    for item in &items {
                        let draft = self.actor_draft(item);
                        self.drafts.elements.push(draft);
                    }
                }
                _ => {
                    let mut entity = self.entity_name()?;
                    self.line_end()?;
                    entity.explicit_declaration = true;
                    entity.shape.get_or_insert("ellipse");
                    let draft = self.entity_draft(&entity);
                    self.drafts.elements.push(draft);
                }
            }
        }
        self.parent = previous;
        self.consume(End)?;
        self.line_end()?;
        if let Some(metadata) = metadata {
            self.drafts.metadata_assignments.push(MetadataAssignment {
                target: id,
                target_location: location,
                metadata,
            });
        }
        Ok(())
    }

    pub(super) fn metadata_assignment_statement(&mut self) -> Res<()> {
        let t = self.take();
        let id = if t.kind == Kind::Identifier {
            self.image(t).to_owned()
        } else {
            generate_id(&self.token_label(t).text)
        };
        let target_location = self.token_location(t);
        let metadata = self.metadata()?;
        self.line_end()?;
        self.drafts.metadata_assignments.push(MetadataAssignment {
            target: id,
            target_location,
            metadata,
        });
        Ok(())
    }

    pub(super) fn note_statement(&mut self) -> Res<()> {
        self.take();
        self.consume(Kind::For)?;
        let target = self.consume(Kind::Identifier)?;
        let label = self.node_label()?;
        self.line_end()?;
        self.drafts.notes.push(NoteDraft {
            target: self.image(target).to_owned(),
            target_location: self.token_location(target),
            label,
        });
        Ok(())
    }

    pub(super) fn stereotype(&mut self) -> Res<String> {
        self.take();
        let t = self.consume(Kind::StereotypeText)?;
        self.consume(Kind::StereotypeEnd)?;
        Ok(self.image(t).trim_matches(crate::parse::js_space).to_owned())
    }

    pub(super) fn class_suffix(&mut self) -> Res<Vec<String>> {
        self.take();
        let mut classes = vec![self.ident()?];
        while self.kind(1) == Kind::Comma {
            self.take();
            classes.push(self.ident()?);
        }
        Ok(classes)
    }

    pub(super) fn json_statement(&mut self) -> Res<()> {
        let start = self.take();
        let literal = self.consume(Kind::JsonObjectLiteral)?;
        let classes = if self.kind(1) == Kind::ClassSeparator {
            self.class_suffix()?
        } else {
            vec![]
        };
        self.line_end()?;
        // `/^json[\t ]+(\w+)/`.
        let image = self.image(start);
        let after = image[4..].trim_start_matches([' ', '\t']);
        let id_len = after.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
        let relative = image.len() - after.len();
        let a = self.span(start).0 + relative;
        self.drafts.json.push(JsonDraft {
            id: after[..id_len].to_owned(),
            literal: self.span(literal),
            location: Location { span: (a, a + id_len) },
            classes,
        });
        Ok(())
    }

    pub(super) fn class_def_statement(&mut self) -> Res<()> {
        self.take();
        let mut ids = vec![self.ident()?];
        while self.kind(1) == Kind::Comma {
            self.take();
            ids.push(self.ident()?);
        }
        let styles = self.styles()?;
        self.line_end()?;
        self.drafts.class_definitions.push((ids, styles));
        Ok(())
    }

    pub(super) fn class_statement(&mut self) -> Res<()> {
        self.take();
        let mut ids = vec![self.consume(Kind::Identifier)?];
        while self.kind(1) == Kind::Comma {
            self.take();
            ids.push(self.consume(Kind::Identifier)?);
        }
        ids.push(self.consume(Kind::Identifier)?);
        while self.kind(1) == Kind::Comma {
            self.take();
            ids.push(self.consume(Kind::Identifier)?);
        }
        self.line_end()?;
        // The targets end where no comma separates two identifiers.
        let mut split = 1;
        while split < ids.len() {
            let between = &self.text[self.span(ids[split - 1]).1..self.span(ids[split]).0];
            if !between.contains(',') {
                break;
            }
            split += 1;
        }
        let targets = ids[..split]
            .iter()
            .map(|t| (self.image(*t).to_owned(), self.token_location(*t)))
            .collect();
        let classes = ids[split..].iter().map(|t| self.image(*t).to_owned()).collect();
        self.drafts.class_assignments.push((targets, classes));
        Ok(())
    }

    pub(super) fn style_statement(&mut self) -> Res<()> {
        self.take();
        let target = self.consume(Kind::Identifier)?;
        let styles = self.styles()?;
        self.line_end()?;
        self.drafts
            .style_assignments
            .push((self.image(target).to_owned(), self.token_location(target), styles));
        Ok(())
    }

    pub(super) fn styles(&mut self) -> Res<Vec<String>> {
        let mut styles = vec![self.style_value()?];
        while self.kind(1) == Kind::Comma {
            self.take();
            styles.push(self.style_value()?);
        }
        Ok(styles)
    }

    fn style_value(&mut self) -> Res<String> {
        let first = self.la(1);
        match first.kind {
            k if k.is_word() => {
                self.take();
            }
            Kind::CssIdentifier => {
                self.take();
            }
            Kind::MarkerlessSolid => {
                self.take();
                let t = self.la(1);
                if !t.kind.is_word() {
                    return Err(Error::Recognition(
                        format!("Expecting token of type --> WORD <-- but found --> '{}' <--", self.image(t)),
                        t,
                    ));
                }
                self.take();
            }
            _ => return Err(self.no_viable(&["WORD", "CSS_IDENTIFIER", "MARKERLESS_SOLID"])),
        }
        self.consume(Kind::Colon)?;
        if !style_component(self.kind(1)) {
            // Chevrotain's `EarlyExitException` lists every style component.
            let t = self.la(1);
            return Err(Error::Recognition(
                format!("Expecting: at least one style component but found: '{}'", self.image(t)),
                t,
            ));
        }
        while style_component(self.kind(1)) {
            self.take();
        }
        let start = self.span(first).0;
        let end = self.span(self.la(0)).1;
        Ok(self.text[start..end].replace("\\,", ","))
    }
}
