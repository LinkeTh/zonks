//! `UsecaseParser` (a Chevrotain `CstParser`, `maxLookahead: 3`, no error
//! recovery) fused with `UsecaseVisitor`: each rule returns what the
//! visitor computes from its CST node, and the builder calls are recorded
//! in visiting order for [`super::model`].
use super::lexer::{Kind, Token};
use super::{Label, LabelType, Location};

mod drafts;
mod relations;
mod statements;

pub(crate) use drafts::{
    Arrow, BoundaryDraft, Drafts, ElementDraft, ElementKind, Endpoint, JsonDraft, MetaValue, Metadata, MetadataAssignment, NoteDraft, Property,
    RelationDraft, RelationType, arrow,
};

/// A recognition exception.
#[derive(Debug)]
pub(crate) enum Error {
    /// Chevrotain's message (or, for a decision whose message this port
    /// does not build, a shorter one) and the offending token.
    Recognition(String, Token),
}

type Res<T> = Result<T, Error>;

/// An entity of `entityName` (or `actorName`) before it becomes a draft.
#[derive(Clone, Debug)]
struct Entity {
    id: String,
    label: Label,
    location: Location,
    generated: bool,
    shape: Option<&'static str>,
    metadata: Option<Metadata>,
    stereotype: Option<String>,
    classes: Vec<String>,
    explicit_declaration: bool,
}

struct Relation {
    explicit_id: Option<(String, Location)>,
    arrow: Arrow,
    target: Entity,
}

const NAME_PATHS: &[&str] = &["IDENTIFIER", "PLAIN_STRING", "MARKDOWN_STRING"];
const LABEL_PATHS: &[&str] = &["PLAIN_STRING", "MARKDOWN_STRING", "LABEL_TEXT"];

fn statement_start(kind: Kind) -> bool {
    use Kind::*;
    matches!(
        kind,
        AccTitleLine
            | AccDescrLine
            | AccDescrBlock
            | Direction
            | Actor
            | SystemBoundary
            | Note
            | JsonDeclarationStart
            | ClassDef
            | Class
            | Style
            | Identifier
            | PlainString
            | MarkdownString
    )
}

fn arrow_start(kind: Kind) -> bool {
    use Kind::*;
    matches!(
        kind,
        DependencyArrow
            | Generalization
            | ForwardSolid
            | BackwardSolid
            | MarkerlessSolid
            | ForwardCircle
            | BackwardCircle
            | ForwardCross
            | BackwardCross
    )
}

fn label_start(kind: Kind) -> bool {
    matches!(kind, Kind::PlainString | Kind::MarkdownString) || kind.is_label_text()
}

fn name_start(kind: Kind) -> bool {
    matches!(kind, Kind::Identifier | Kind::PlainString | Kind::MarkdownString)
}

/// `FIRST(styleComponent)`.
fn style_component(kind: Kind) -> bool {
    use Kind::*;
    kind.is_word()
        || matches!(
            kind,
            PlainString
                | Number
                | HashColor
                | CssIdentifier
                | CssEscapedComma
                | Dash
                | Dot
                | Percent
                | CssPunctuation
                | Colon
                | LeftParen
                | RightParen
                | LeftBracket
                | RightBracket
                | LeftBrace
                | RightBrace
                | At
                | MarkerlessSolid
        )
}

/// `generateId`: `label.replace(/\W/g, '_')` (per UTF-16 unit).
pub(crate) fn generate_id(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    for c in label.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else {
            for _ in 0..c.len_utf16() {
                out.push('_');
            }
        }
    }
    out
}

pub(crate) struct Parser<'a> {
    text: &'a str,
    tokens: &'a [Token],
    at: usize,
    parent: Option<(String, Location)>,
    pub(crate) drafts: Drafts,
}

impl<'a> Parser<'a> {
    pub(crate) fn new(text: &'a str, tokens: &'a [Token]) -> Self {
        Self {
            text,
            tokens,
            at: 0,
            parent: None,
            drafts: Drafts::default(),
        }
    }

    const EOF: Token = Token { kind: Kind::Eof, span: None };

    /// `LA(k)`; `LA(0)` is the last consumed token.
    fn la(&self, k: usize) -> Token {
        (self.at + k)
            .checked_sub(1)
            .and_then(|i| self.tokens.get(i))
            .copied()
            .unwrap_or(Self::EOF)
    }

    fn kind(&self, k: usize) -> Kind {
        self.la(k).kind
    }

    fn image(&self, t: Token) -> &'a str {
        t.image(self.text)
    }

    fn ident(&mut self) -> Res<String> {
        let t = self.consume(Kind::Identifier)?;
        Ok(self.image(t).to_owned())
    }

    fn consume(&mut self, kind: Kind) -> Res<Token> {
        let t = self.la(1);
        if t.kind == kind {
            self.at += 1;
            Ok(t)
        } else {
            Err(Error::Recognition(
                format!("Expecting token of type --> {} <-- but found --> '{}' <--", kind.name(), self.image(t)),
                t,
            ))
        }
    }

    /// Consumes LA(1), which a decision has checked.
    fn take(&mut self) -> Token {
        let t = self.la(1);
        self.at += 1;
        t
    }

    fn no_viable(&self, paths: &[&str]) -> Error {
        let t = self.la(1);
        let items: Vec<String> = paths.iter().enumerate().map(|(i, p)| format!("  {}. [{p}]", i + 1)).collect();
        Error::Recognition(
            format!(
                "Expecting: one of these possible Token sequences:\n{}\nbut found: '{}'",
                items.join("\n"),
                self.image(t)
            ),
            t,
        )
    }

    fn span(&self, t: Token) -> (usize, usize) {
        t.span.expect("a consumed token has a span")
    }

    /// `tokenLocation(token)`: string quotes trimmed.
    fn token_location(&self, t: Token) -> Location {
        let trim = match t.kind {
            Kind::PlainString => 1,
            Kind::MarkdownString => 2,
            _ => 0,
        };
        let (a, b) = self.span(t);
        Location { span: (a + trim, b - trim) }
    }

    /// `tokenLabel(token)`.
    fn token_label(&self, t: Token) -> Label {
        let (kind, trim) = match t.kind {
            Kind::MarkdownString => (LabelType::Markdown, 2),
            Kind::PlainString => (LabelType::Text, 1),
            _ => (LabelType::Text, 0),
        };
        let (a, b) = self.span(t);
        Label {
            text: self.text[a + trim..b - trim].to_owned(),
            kind,
        }
    }

    /// `decodePlain(token)`.
    fn decode_plain(&self, t: Token) -> String {
        let image = self.image(t);
        if t.kind == Kind::PlainString {
            image[1..image.len() - 1].to_owned()
        } else {
            image.to_owned()
        }
    }

    /// The location of a rule's tokens from `first` (`nodeLocation`).
    fn node_location(&self, first: usize) -> Location {
        let start = self.span(self.tokens[first]).0;
        let end = self.tokens[first..self.at]
            .iter()
            .rev()
            .find(|t| t.kind != Kind::NewLine)
            .map_or(start, |t| self.span(*t).1);
        Location { span: (start, end) }
    }

    // ---- rules ----

    /// `start`: `usecase-beta`, or Mermaid 13's bare `usecase` (D946), a
    /// header only as the first token (later it is an `IDENTIFIER`).
    pub(crate) fn start(&mut self) -> Res<()> {
        let first = self.la(1);
        let bare = first.kind == Kind::Identifier && self.image(first) == "usecase" && !self.text[self.span(first).1..].starts_with('-');
        if bare {
            self.take();
        } else {
            self.consume(Kind::Usecase)?;
        }
        self.line_end()?;
        while matches!(self.kind(1), Kind::NewLine | Kind::Comment) || statement_start(self.kind(1)) {
            self.line()?;
        }
        let t = self.la(1);
        if t.kind != Kind::Eof {
            return Err(Error::Recognition(
                format!("Redundant input, expecting EOF but found: {}", self.image(t)),
                t,
            ));
        }
        Ok(())
    }

    fn line_end(&mut self) -> Res<()> {
        match self.kind(1) {
            Kind::NewLine => {
                self.take();
                Ok(())
            }
            // `CONSUME(EOF)` does not advance past the end.
            Kind::Eof => Ok(()),
            _ => Err(self.no_viable(&["NEWLINE", "EOF"])),
        }
    }

    fn line(&mut self) -> Res<()> {
        match self.kind(1) {
            Kind::NewLine => {
                self.take();
                Ok(())
            }
            Kind::Comment => {
                self.take();
                self.line_end()
            }
            _ => self.statement(),
        }
    }

    fn statement(&mut self) -> Res<()> {
        use Kind::*;
        match self.kind(1) {
            AccTitleLine => {
                let t = self.take();
                let image = self.image(t);
                self.drafts.acc_title = Some(image[image.find(':').unwrap() + 1..].trim_matches(crate::parse::js_space).to_owned());
                self.line_end()
            }
            AccDescrLine | AccDescrBlock => {
                let t = self.take();
                let image = self.image(t);
                let text = if t.kind == AccDescrLine {
                    &image[image.find(':').unwrap() + 1..]
                } else {
                    &image[image.find('{').unwrap() + 1..image.rfind('}').unwrap()]
                };
                self.drafts.acc_description = Some(text.trim_matches(crate::parse::js_space).to_owned());
                self.line_end()
            }
            Direction => self.direction_statement(),
            Actor => self.actor_statement(),
            SystemBoundary => self.system_boundary_statement(),
            Note => self.note_statement(),
            JsonDeclarationStart => self.json_statement(),
            ClassDef => self.class_def_statement(),
            Class => self.class_statement(),
            Style => self.style_statement(),
            Identifier | PlainString | MarkdownString => {
                // `metadataAssignmentStatement` (gated on `LA(2)`) and
                // `entityStatement` share the prefix `name @{`; the
                // former's lookahead paths end at depth 3.
                let metadata_third = matches!(self.kind(3), NewLine | Identifier | PlainString | RightBrace);
                if self.kind(2) == MetadataStart && metadata_third {
                    return self.metadata_assignment_statement();
                }
                let forbidden = self.kind(1) == Identifier
                    && matches!(
                        self.image(self.la(1)).to_lowercase().as_str(),
                        "allowmixing" | "newpage" | "package" | "rectangle" | "skinparam"
                    );
                let second = self.kind(2);
                let entity_path = if second == MetadataStart {
                    metadata_third
                } else {
                    matches!(second, StereotypeStart | ClassSeparator | Identifier | NewLine | Eof)
                        || arrow_start(second)
                        || (self.kind(1) == Identifier && matches!(second, LeftParen | LeftBracket))
                };
                if forbidden || !entity_path {
                    // Chevrotain lists every statement path here.
                    let t = self.la(1);
                    return Err(Error::Recognition(
                        format!("Expecting: one of the statement token sequences but found: '{}'", self.image(t)),
                        t,
                    ));
                }
                self.entity_statement()
            }
            _ => unreachable!("`line` checked the statement start"),
        }
    }

    fn direction_statement(&mut self) -> Res<()> {
        self.take();
        let t = self.la(1);
        if !matches!(t.kind, Kind::Td | Kind::Tb | Kind::Bt | Kind::Lr | Kind::Rl) {
            return Err(self.no_viable(&["TD", "TB", "BT", "LR", "RL"]));
        }
        self.take();
        let dir = self.image(t);
        self.drafts.directions.push(if dir == "TD" { "TB" } else { dir }.to_owned());
        self.line_end()
    }

    // ---- visitor helpers ----

    fn actor_draft(&self, item: &Entity) -> ElementDraft {
        ElementDraft {
            id: item.id.clone(),
            kind: ElementKind::Actor,
            label: item.label.clone(),
            location: item.location.clone(),
            generated: item.generated,
            parent: self.parent.clone(),
            shape: None,
            metadata: item.metadata.clone(),
            stereotype: item.stereotype.clone(),
            classes: item.classes.clone(),
        }
    }

    fn entity_draft(&self, entity: &Entity) -> ElementDraft {
        ElementDraft {
            id: entity.id.clone(),
            kind: ElementKind::Usecase,
            label: entity.label.clone(),
            location: entity.location.clone(),
            generated: entity.generated,
            parent: self.parent.clone(),
            shape: entity.shape,
            metadata: entity.metadata.clone(),
            stereotype: entity.stereotype.clone(),
            classes: entity.classes.clone(),
        }
    }
}

/// `endpoint(entity, declaration = entity.explicitDeclaration ?? true)`.
fn endpoint(entity: &Entity, declaration: Option<bool>) -> Endpoint {
    Endpoint {
        id: entity.id.clone(),
        label: entity.label.clone(),
        location: entity.location.clone(),
        generated: entity.generated,
        declaration: declaration.unwrap_or(entity.explicit_declaration),
        classes_on_reference: !entity.classes.is_empty(),
    }
}
