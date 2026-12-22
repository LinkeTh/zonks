//! The flowchart grammar (`flow.jison`) and its agentflow fork
//! (`agentflow.jison`): the lexer reproduces the grammars' rules in order
//! ([`lexer`]), the parser their productions, calling the database
//! ([`Sink`], FlowDB's and AgentFlowDB's methods) in the order the
//! grammars' actions do.
//!
//! ```text
//! start: (SPACE | NEWLINE | COMMENT)* GRAPH (NODIR | DIR (SEMI | NEWLINE | COMMENT | SPACE+ NEWLINE))
//!        document
//! document: (statement | SEMI | NEWLINE | SPACE | EOF | COMMENT)*
//! statement: vertexStatement sep | style sep | linkStyle sep | classDef sep | class sep | click sep
//!          | "subgraph" (SPACE textNoTags ("[" text "]")?)? sep document "end"
//!          | "flow" (SPACE textNoTags ("[" text "]")? shapeData?)? sep document "end"
//!          | "global" sep document "end" | "connector" SPACE textNoTags ("[" text "]")? shapeData? sep
//!          | DIRECTION | accTitle | accDescr
//! vertexStatement: node (link node)*      node: styledVertex (shapeData? SPACE+ "&" SPACE+ styledVertex)*
//!                                               (shapeData | SPACE+)?
//! styledVertex: idString shape? (":::" idString)?
//! link: (LINK_ID? LINK ("|" text "|" SPACE?)?) | LINK_ID? START_LINK edgeText LINK
//! sep: NEWLINE | SEMI | EOF | COMMENT
//! ```
//!
//! `COMMENT`, `flow`, `global` and `connector` are agentflow's; the lexer
//! never produces them for a flowchart (nor `subgraph` for agentflow).
mod lexer;

use crate::diagnostics::ParseFailure;
use crate::parse::jison_lex::Token;
use crate::parse::{failure_at, found, js_space};
use lexer::K;

/// Which of the two grammars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dialect {
    Flowchart,
    Agentflow,
}

impl Dialect {
    /// Encodes entities, appends the parser newline and applies the grammar's brace rewrite.
    pub(crate) fn parser_input(self, text: &str) -> String {
        let input = crate::config::parser_input(text);
        match self {
            Self::Flowchart => rewrite_closing_braces(&input),
            Self::Agentflow => rewrite_closing_braces_on_line(&input),
        }
    }
}

/// A label: `{text, type}` with type `text`, `string` or `markdown`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FlowText {
    pub(crate) text: String,
    pub(crate) kind: &'static str,
}

/// `destructLink(...)`: the link's type, stroke and length (`None` for an
/// `INVALID` link).
#[derive(Clone, Debug)]
pub(crate) struct LinkInfo {
    pub(crate) kind: String,
    pub(crate) stroke: String,
    pub(crate) length: Option<f64>,
}

/// A link of a vertex statement: its arrow, label and user id (`e1@`).
#[derive(Clone, Debug)]
pub(crate) struct Link {
    pub(crate) info: LinkInfo,
    pub(crate) text: Option<FlowText>,
    pub(crate) id: Option<String>,
}

/// A subgraph's document item after `list.flat()`: a member (node ids,
/// nested subgraph ids, statement values and separator tokens) or a
/// `direction` statement.
#[derive(Clone, Debug)]
pub(crate) enum Member {
    Str(String),
    Dir(&'static str),
}

/// A `linkStyle` position: `default` or an index token.
#[derive(Clone, Debug)]
pub(crate) enum Position {
    Default,
    Index(String),
}

type Res<T> = Result<T, String>;

/// The database methods the grammars call, with their arguments.
pub(crate) trait Sink {
    /// Where the production being reduced starts in the parser input.
    fn at(&mut self, offset: usize);
    fn set_direction(&mut self, dir: &str);
    /// `addVertex(id, textObj, type, style, undefined, undefined, {}, shapeData)`.
    fn add_vertex(&mut self, id: &str, text: Option<&FlowText>, kind: Option<&str>, style: Option<&[String]>, shape_data: Option<&str>) -> Res<()>;
    fn destruct_link(&self, end: &str, start: Option<&str>) -> LinkInfo;
    fn add_link(&mut self, starts: &[String], ends: &[String], link: &Link) -> Res<()>;
    /// `addSubGraph(id, list, title)`; `same`: the id and title are one
    /// object.
    fn add_sub_graph(&mut self, id: Option<&FlowText>, members: &[Member], title: Option<&FlowText>, same: bool) -> Res<String>;
    fn set_acc_title(&mut self, text: &str) -> Res<()>;
    fn set_acc_description(&mut self, text: &str) -> Res<()>;
    fn add_class(&mut self, ids: &str, styles: &[String]);
    fn set_class(&mut self, ids: &str, class: &str);
    fn set_tooltip(&mut self, ids: &str, tooltip: &str) -> Res<()>;
    fn set_link(&mut self, ids: &str, url: &str, target: Option<&str>) -> Res<()>;
    fn set_click_event(&mut self, ids: &str);
    fn update_link(&mut self, positions: &[Position], style: &[String]) -> Res<()>;
    fn update_link_interpolate(&mut self, positions: &[Position], interpolate: &str) -> Res<()>;
    /// Agentflow's `addGlobal(list)`.
    fn add_global(&mut self, members: &[Member]) -> Res<()>;
    /// Agentflow's `addConnector(textObj, titleObj)`.
    fn add_connector(&mut self, text: &FlowText, title: &FlowText) -> Res<String>;
    /// An embedded diagram block (Mermaid 13, flowcharts only).
    fn add_embed(&mut self, id: &str, title: Option<&FlowText>) -> Res<()> {
        let _ = title;
        Err(format!("the `mermaid {id}` block: embedded diagrams are not supported here"))
    }
}

/// Mermaid's `}\s*\n` → `}\n` rewrite (`flowParser.parse`), with
/// JavaScript `\s` (greedy, so the match ends at the last line feed of a
/// white space run).
fn rewrite_closing_braces(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(i) = rest.find('}') {
        out.push_str(&rest[..=i]);
        rest = &rest[i + 1..];
        let ws = rest.find(|c: char| !js_space(c)).unwrap_or(rest.len());
        if let Some(nl) = rest[..ws].rfind('\n') {
            out.push('\n');
            rest = &rest[nl + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// Agentflow's `src.replace(/}[^\S\n]*\n/g, '}\n')`: only white space on
/// the brace's own line goes, so blank lines after it stay.
fn rewrite_closing_braces_on_line(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(i) = rest.find('}') {
        out.push_str(&rest[..=i]);
        rest = &rest[i + 1..];
        let gap = rest.find(|c: char| c == '\n' || !js_space(c)).unwrap_or(rest.len());
        if rest[gap..].starts_with('\n') {
            out.push('\n');
            rest = &rest[gap + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// Parses the prepared input. Failure offsets index this same string.
pub(crate) fn parse(input: &str, dialect: Dialect, sink: &mut impl Sink) -> Result<(), ParseFailure> {
    let (tokens, error) = lexer::tokens(input, dialect);
    let mut p = Parser {
        text: input,
        tokens,
        error,
        next: 0,
        sink,
        dialect,
    };
    p.start()
}

type Tok<'a> = Token<'a, K>;

/// A document item: a statement's value (`vertexStatement`'s nodes, a
/// subgraph id, a trimmed accessibility text, a separator token's text) or
/// a direction.
enum Item {
    Nodes(Vec<String>),
    Str(String),
    Dir(&'static str),
}

/// A block whose lines are being read, up to its `end`.
enum Block {
    /// `global`.
    Global { start: usize },
    /// `subgraph` or `flow`; an anonymous `subgraph` has no header.
    Subgraph { start: usize, header: Option<SubgraphHeader> },
}

/// A named subgraph's header: its id, `[title]`, whether it is agentflow's
/// `flow` and that block's shape data.
struct SubgraphHeader {
    id: FlowText,
    title: Option<FlowText>,
    flow: bool,
    data: Option<String>,
}

/// `list.flat()`.
fn members(items: Vec<Item>) -> Vec<Member> {
    let mut out = vec![];
    for item in items {
        match item {
            Item::Nodes(nodes) => out.extend(nodes.into_iter().map(Member::Str)),
            Item::Str(s) => out.push(Member::Str(s)),
            Item::Dir(d) => out.push(Member::Dir(d)),
        }
    }
    out
}

/// How a node group ends: bare, after white space or with shape data.
enum Ending {
    Bare,
    Spaces,
    ShapeData(String),
}

fn is_id_token(k: K) -> bool {
    matches!(
        k,
        K::Num | K::NodeString | K::Down | K::Minus | K::Default | K::Comma | K::Colon | K::Amp | K::Brkt | K::Mult | K::UnicodeText
    )
}

fn is_alpha_num_token(k: K) -> bool {
    matches!(
        k,
        K::Num | K::UnicodeText | K::NodeString | K::Dir | K::Down | K::Minus | K::Comma | K::Colon | K::Amp | K::Brkt | K::Mult
    )
}

fn is_text_token(k: K) -> bool {
    matches!(k, K::Text | K::TagStart | K::TagEnd | K::UnicodeText)
}

fn is_text_no_tags_token(k: K) -> bool {
    matches!(
        k,
        K::Num
            | K::NodeString
            | K::Space
            | K::Minus
            | K::Amp
            | K::UnicodeText
            | K::Colon
            | K::Mult
            | K::Brkt
            | K::StartLink
            // `keywords`.
            | K::Style
            | K::LinkStyle
            | K::ClassDef
            | K::Class
            | K::Click
            | K::Graph
            | K::Dir
            | K::Subgraph
            | K::Flow
            | K::Connector
            | K::Global
            | K::End
            | K::Down
            | K::Up
    )
}

fn is_edge_text_token(k: K) -> bool {
    matches!(k, K::EdgeText | K::UnicodeText)
}

fn is_style_component(k: K) -> bool {
    matches!(k, K::Num | K::NodeString | K::Colon | K::Space | K::Brkt | K::Style)
}

fn is_shape_data(k: K) -> bool {
    matches!(k, K::ShapeDataOpen | K::ShapeData | K::ShapeDataStr)
}

fn is_separator(k: K) -> bool {
    matches!(k, K::Newline | K::Semi | K::Eof | K::Comment)
}

/// `yytext.replace(/\n\s*/g, '<br/>')`.
fn shape_data_str(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('\n') {
        out.push_str(&rest[..i]);
        out.push_str("<br/>");
        rest = rest[i + 1..].trim_start_matches(js_space);
    }
    out.push_str(rest);
    out
}

struct Parser<'a, 's, S: Sink> {
    text: &'a str,
    tokens: Vec<Tok<'a>>,
    /// Where the lexer found no rule, after the last token.
    error: Option<usize>,
    next: usize,
    sink: &'s mut S,
    dialect: Dialect,
}

impl<'a, S: Sink> Parser<'a, '_, S> {
    fn peek(&self) -> Result<Tok<'a>, ParseFailure> {
        if let Some(&t) = self.tokens.get(self.next) {
            return Ok(t);
        }
        if let Some(at) = self.error {
            let what = match self.dialect {
                Dialect::Flowchart => "flowchart",
                Dialect::Agentflow => "agentflow diagram",
            };
            return Err(failure_at(at, format!("unexpected {} in a {what}", found(&self.text[at..]))));
        }
        Ok(Token {
            kind: K::Finish,
            text: "",
            at: self.text.len(),
        })
    }

    fn kind(&self) -> Result<K, ParseFailure> {
        Ok(self.peek()?.kind)
    }

    fn bump(&mut self) -> Result<Tok<'a>, ParseFailure> {
        let t = self.peek()?;
        if self.next < self.tokens.len() {
            self.next += 1;
        }
        Ok(t)
    }

    fn fail(&self, t: &Tok<'_>, what: &str) -> ParseFailure {
        let found = match t.kind {
            K::Finish => "the end of the input".to_owned(),
            // The token starts after its opening quote.
            K::Str | K::MdStr => "a quoted string".to_owned(),
            // A link takes the white space before it, line breaks included:
            // name the link itself, where it starts.
            K::Link | K::StartLink => {
                let link = t.text.trim_start();
                let at = t.at + (t.text.len() - link.len());
                let link = link.trim_end();
                // Mermaid's lexer reads `x--`/`o--` as a link with that
                // arrowhead, so such a node id cannot start a statement.
                let hint = if link.starts_with(['x', 'o']) {
                    "; a node named `x` or `o` right before a link reads as its arrowhead (write `x --> y`)"
                } else {
                    ""
                };
                return failure_at(at, format!("expected {what}, found the link `{link}`{hint}"));
            }
            _ => found(&self.text[t.at..]),
        };
        failure_at(t.at, format!("expected {what}, found {found}"))
    }

    fn expect(&mut self, kind: K, what: &str) -> Result<Tok<'a>, ParseFailure> {
        let t = self.bump()?;
        if t.kind == kind { Ok(t) } else { Err(self.fail(&t, what)) }
    }

    /// Runs a database call for the production starting at `start`.
    fn call<T>(&mut self, start: usize, f: impl FnOnce(&mut S) -> Res<T>) -> Result<T, ParseFailure> {
        self.sink.at(start);
        f(self.sink).map_err(|e| failure_at(start, e))
    }

    fn start(&mut self) -> Result<(), ParseFailure> {
        while matches!(self.kind()?, K::Space | K::Newline | K::Comment) {
            self.bump()?;
        }
        let graph = self.expect(K::Graph, "a flowchart header")?;
        let t = self.bump()?;
        match t.kind {
            K::NoDir => self.call(graph.at, |s| {
                s.set_direction("TB");
                Ok(())
            })?,
            K::Dir => {
                let sep = self.bump()?;
                match sep.kind {
                    K::Semi | K::Newline | K::Comment => {}
                    K::Space => {
                        while self.kind()? == K::Space {
                            self.bump()?;
                        }
                        self.expect(K::Newline, "a line break")?;
                    }
                    _ => return Err(self.fail(&sep, "a line break")),
                }
                self.call(graph.at, |s| {
                    s.set_direction(t.text);
                    Ok(())
                })?;
            }
            _ => return Err(self.fail(&t, "a direction or a line break")),
        }
        self.document()?;
        let end = self.peek()?;
        if end.kind != K::Finish {
            return Err(self.fail(&end, "a statement"));
        }
        Ok(())
    }

    /// `document`: lines up to the end of the input. Blocks (`subgraph`,
    /// `flow`, `global`) nest on an explicit stack, each open block holding
    /// its lines up to its `end`, so nesting depth is not bounded by the
    /// call stack.
    fn document(&mut self) -> Result<Vec<Item>, ParseFailure> {
        // The open blocks, innermost last, with their lines so far; the
        // document itself is the first and has no block.
        let mut stack: Vec<(Option<Block>, Vec<Item>)> = vec![(None, vec![])];
        loop {
            let nested = stack.len() > 1;
            let t = self.peek()?;
            let item = match t.kind {
                K::End if nested => {
                    let (block, items) = stack.pop().expect("an open block");
                    self.close(block.expect("a nested block"), items)?
                }
                K::Finish if nested => return Err(self.fail(&t, "`end`")),
                K::Finish => return Ok(stack.pop().expect("the document").1),
                K::Semi | K::Newline | K::Space | K::Eof => {
                    self.bump()?;
                    Some(Item::Str(t.text.to_owned()))
                }
                K::Comment => {
                    self.bump()?;
                    None
                }
                K::Subgraph | K::Flow => {
                    let block = self.subgraph()?;
                    stack.push((Some(block), vec![]));
                    None
                }
                K::Global => {
                    self.bump()?;
                    self.separator()?;
                    stack.push((Some(Block::Global { start: t.at }), vec![]));
                    None
                }
                _ => self.statement()?,
            };
            if let Some(item) = item {
                stack.last_mut().expect("the document").1.push(item);
            }
        }
    }

    /// The `end` of `block`, whose lines are `doc`: consumes it and adds the
    /// block to the database; a subgraph is an item of the enclosing lines.
    fn close(&mut self, block: Block, doc: Vec<Item>) -> Result<Option<Item>, ParseFailure> {
        self.bump()?;
        let doc = members(doc);
        let (start, header) = match block {
            Block::Global { start } => {
                self.call(start, |s| s.add_global(&doc))?;
                return Ok(None);
            }
            Block::Subgraph { start, header } => (start, header),
        };
        let Some(SubgraphHeader { id, title, flow, data }) = header else {
            let id = self.call(start, |s| s.add_sub_graph(None, &doc, None, false))?;
            return Ok(Some(Item::Str(id)));
        };
        let id = match (&title, flow) {
            (Some(title), _) => self.call(start, |s| s.add_sub_graph(Some(&id), &doc, Some(title), false))?,
            // Agentflow's title `{text: '', type: 'text'}`.
            (None, true) => self.call(start, |s| s.add_sub_graph(Some(&id), &doc, Some(&empty_title()), false))?,
            (None, false) => self.call(start, |s| s.add_sub_graph(Some(&id), &doc, Some(&id), true))?,
        };
        if let Some(data) = data {
            self.call(start, |s| s.add_vertex(&id, None, None, None, Some(&data)))?;
        }
        Ok(Some(Item::Str(id)))
    }

    fn separator(&mut self) -> Result<(), ParseFailure> {
        let t = self.bump()?;
        if is_separator(t.kind) {
            Ok(())
        } else {
            Err(self.fail(&t, "a line break or `;`"))
        }
    }

    fn space(&mut self) -> Result<(), ParseFailure> {
        self.expect(K::Space, "a space").map(|_| ())
    }

    /// `SPACE+`.
    fn spaces(&mut self) -> Result<(), ParseFailure> {
        self.space()?;
        while self.kind()? == K::Space {
            self.bump()?;
        }
        Ok(())
    }

    fn statement(&mut self) -> Result<Option<Item>, ParseFailure> {
        let t = self.peek()?;
        let start = t.at;
        match t.kind {
            k if is_id_token(k) => {
                let nodes = self.vertex_statement()?;
                self.separator()?;
                Ok(Some(Item::Nodes(nodes)))
            }
            K::Style => {
                self.bump()?;
                self.space()?;
                let id = self.id_string()?;
                self.space()?;
                let styles = self.styles()?;
                self.separator()?;
                self.call(start, |s| s.add_vertex(&id, None, None, Some(&styles), None))?;
                Ok(None)
            }
            K::ClassDef => {
                self.bump()?;
                self.space()?;
                let id = self.id_string()?;
                self.space()?;
                let styles = self.styles()?;
                self.separator()?;
                self.call(start, |s| {
                    s.add_class(&id, &styles);
                    Ok(())
                })?;
                Ok(None)
            }
            K::Class => {
                self.bump()?;
                self.space()?;
                let ids = self.id_string()?;
                self.space()?;
                let class = self.id_string()?;
                self.separator()?;
                self.call(start, |s| {
                    s.set_class(&ids, &class);
                    Ok(())
                })?;
                Ok(None)
            }
            K::LinkStyle => {
                self.link_style()?;
                self.separator()?;
                Ok(None)
            }
            K::Click => {
                self.click()?;
                self.separator()?;
                Ok(None)
            }
            K::Connector => {
                self.bump()?;
                self.space()?;
                let id = self.text_no_tags()?;
                let title = if self.kind()? == K::Sqs {
                    self.bump()?;
                    let title = self.text()?;
                    self.expect(K::Sqe, "`]`")?;
                    title
                } else {
                    empty_title()
                };
                let data = self.shape_data()?;
                self.separator()?;
                let id = self.call(start, |s| s.add_connector(&id, &title))?;
                if let Some(data) = data {
                    self.call(start, |s| s.add_vertex(&id, None, None, None, Some(&data)))?;
                }
                Ok(Some(Item::Str(id)))
            }
            K::Direction(value) => {
                self.bump()?;
                Ok(Some(Item::Dir(value)))
            }
            K::Embed => self.embed().map(Some),
            K::AccTitle => {
                self.bump()?;
                let v = self.expect(K::AccTitleValue, "an accessible title")?;
                let text = zonks_num::string::trim(v.text).to_owned();
                self.call(start, |s| s.set_acc_title(&text))?;
                Ok(Some(Item::Str(text)))
            }
            K::AccDescr | K::AccDescrMultilineValue => {
                let v = if t.kind == K::AccDescr {
                    self.bump()?;
                    self.expect(K::AccDescrValue, "an accessible description")?
                } else {
                    self.bump()?
                };
                let text = zonks_num::string::trim(v.text).to_owned();
                self.call(start, |s| s.set_acc_description(&text))?;
                Ok(Some(Item::Str(text)))
            }
            _ => Err(self.fail(&t, "a statement")),
        }
    }

    /// `mermaid id["Title"] {` … `}`, an embedded diagram block (Mermaid
    /// 13, ADR-15), its body blanked (`graph::embed::extract`): a node of
    /// its subgraph.
    fn embed(&mut self) -> Result<Item, ParseFailure> {
        let start = self.bump()?.at;
        self.spaces()?;
        let id = self.id_string()?;
        let title = if self.kind()? == K::Sqs {
            self.bump()?;
            let title = self.text()?;
            self.expect(K::Sqe, "`]`")?;
            Some(title)
        } else {
            None
        };
        while self.kind()? == K::Space {
            self.bump()?;
        }
        self.expect(K::DiamondStart, "`{` at the end of the line")?;
        while matches!(self.kind()?, K::Text | K::Space | K::Newline) {
            self.bump()?;
        }
        self.expect(K::DiamondStop, "`}` on its own line, closing the block")?;
        self.separator()?;
        self.call(start, |s| s.add_embed(&id, title.as_ref()))?;
        Ok(Item::Nodes(vec![id]))
    }

    /// The header of `subgraph …` (flowchart) or `flow …` (agentflow); its
    /// lines and `end` follow ([`Self::document`], [`Self::close`]).
    fn subgraph(&mut self) -> Result<Block, ParseFailure> {
        let keyword = self.bump()?;
        let start = keyword.at;
        let flow = keyword.kind == K::Flow;
        if self.kind()? != K::Space {
            self.separator()?;
            return Ok(Block::Subgraph { start, header: None });
        }
        self.bump()?;
        let id = self.text_no_tags()?;
        let title = if self.kind()? == K::Sqs {
            self.bump()?;
            let title = self.text()?;
            self.expect(K::Sqe, "`]`")?;
            Some(title)
        } else {
            None
        };
        let data = if flow { self.shape_data()? } else { None };
        self.separator()?;
        Ok(Block::Subgraph {
            start,
            header: Some(SubgraphHeader { id, title, flow, data }),
        })
    }

    /// `shapeData`: consecutive `SHAPE_DATA` tokens, concatenated.
    fn shape_data(&mut self) -> Result<Option<String>, ParseFailure> {
        let mut data: Option<String> = None;
        while is_shape_data(self.kind()?) {
            let t = self.bump()?;
            let out = data.get_or_insert_with(String::new);
            match t.kind {
                K::ShapeDataOpen => {}
                K::ShapeDataStr => out.push_str(&shape_data_str(t.text)),
                _ => out.push_str(t.text),
            }
        }
        Ok(data)
    }

    /// `idString`: `idStringToken+`.
    fn id_string(&mut self) -> Result<String, ParseFailure> {
        let t = self.peek()?;
        if !is_id_token(t.kind) {
            return Err(self.fail(&t, "an id"));
        }
        let mut out = String::new();
        while is_id_token(self.kind()?) {
            out.push_str(self.bump()?.text);
        }
        Ok(out)
    }

    /// `alphaNum`: `alphaNumToken+`.
    fn alpha_num(&mut self) -> Result<String, ParseFailure> {
        let mut out = String::new();
        while is_alpha_num_token(self.kind()?) {
            out.push_str(self.bump()?.text);
        }
        Ok(out)
    }

    /// A label: `STR`, `MD_STR` or a token of `more`, then tokens of
    /// `more`; `string` is the type of a quoted label.
    fn label(&mut self, more: fn(K) -> bool, string: &'static str) -> Result<FlowText, ParseFailure> {
        let t = self.bump()?;
        let kind = match t.kind {
            K::Str => string,
            K::MdStr => "markdown",
            k if more(k) => "text",
            _ => return Err(self.fail(&t, "a label")),
        };
        let mut text = t.text.to_owned();
        while more(self.kind()?) {
            text.push_str(self.bump()?.text);
        }
        Ok(FlowText { text, kind })
    }

    fn text(&mut self) -> Result<FlowText, ParseFailure> {
        self.label(is_text_token, "string")
    }

    fn text_no_tags(&mut self) -> Result<FlowText, ParseFailure> {
        self.label(is_text_no_tags_token, "text")
    }

    fn edge_text(&mut self) -> Result<FlowText, ParseFailure> {
        self.label(is_edge_text_token, "string")
    }

    /// `vertex`: an id and its shape.
    fn vertex(&mut self) -> Result<(String, usize), ParseFailure> {
        let start = self.peek()?.at;
        let id = self.id_string()?;
        let open = self.peek()?;
        let closed = |p: &mut Self, close: K, shape: &'static str| -> Result<(FlowText, &'static str), ParseFailure> {
            p.bump()?;
            let text = p.text()?;
            p.expect(close, "the end of the shape")?;
            Ok((text, shape))
        };
        let (text, shape) = match open.kind {
            K::Sqs => closed(self, K::Sqe, "square")?,
            K::DoubleCircleStart => closed(self, K::DoubleCircleEnd, "doublecircle")?,
            K::EllipseStart => closed(self, K::EllipseEnd, "ellipse")?,
            K::StadiumStart => closed(self, K::StadiumEnd, "stadium")?,
            K::SubroutineStart => closed(self, K::SubroutineEnd, "subroutine")?,
            K::CylinderStart => closed(self, K::CylinderEnd, "cylinder")?,
            K::TagEnd => closed(self, K::Sqe, "odd")?,
            K::Ps => {
                self.bump()?;
                if self.kind()? == K::Ps {
                    let (text, shape) = closed(self, K::Pe, "circle")?;
                    self.expect(K::Pe, "`))`")?;
                    (text, shape)
                } else {
                    let text = self.text()?;
                    self.expect(K::Pe, "`)`")?;
                    (text, "round")
                }
            }
            K::DiamondStart => {
                self.bump()?;
                if self.kind()? == K::DiamondStart {
                    let (text, shape) = closed(self, K::DiamondStop, "hexagon")?;
                    self.expect(K::DiamondStop, "`}}`")?;
                    (text, shape)
                } else {
                    let text = self.text()?;
                    self.expect(K::DiamondStop, "`}`")?;
                    (text, "diamond")
                }
            }
            K::TrapStart | K::InvTrapStart => {
                self.bump()?;
                let text = self.text()?;
                let close = self.bump()?;
                let shape = match (open.kind, close.kind) {
                    (K::TrapStart, K::TrapEnd) => "trapezoid",
                    (K::TrapStart, K::InvTrapEnd) => "lean_right",
                    (K::InvTrapStart, K::InvTrapEnd) => "inv_trapezoid",
                    (K::InvTrapStart, K::TrapEnd) => "lean_left",
                    _ => return Err(self.fail(&close, "the end of the shape")),
                };
                (text, shape)
            }
            // `id[|field:value|text]` (the property is not used).
            K::PropsStart => {
                self.bump()?;
                self.expect(K::NodeString, "a property name")?;
                self.expect(K::Colon, "`:`")?;
                self.expect(K::NodeString, "a property value")?;
                self.expect(K::Pipe, "`|`")?;
                let text = self.text()?;
                self.expect(K::Sqe, "`]`")?;
                (text, "rect")
            }
            _ => {
                self.call(start, |s| s.add_vertex(&id, None, None, None, None))?;
                return Ok((id, start));
            }
        };
        self.call(start, |s| s.add_vertex(&id, Some(&text), Some(shape), None, None))?;
        Ok((id, start))
    }

    /// `styledVertex`: a vertex and its `:::class`.
    fn styled_vertex(&mut self) -> Result<String, ParseFailure> {
        let (id, start) = self.vertex()?;
        if self.kind()? == K::StyleSeparator {
            self.bump()?;
            let class = self.id_string()?;
            self.call(start, |s| {
                s.set_class(&id, &class);
                Ok(())
            })?;
        }
        Ok(id)
    }

    /// `node` (`a & b`) and how it ends.
    fn node(&mut self) -> Result<(Vec<String>, Ending), ParseFailure> {
        let start = self.peek()?.at;
        let mut nodes = vec![self.styled_vertex()?];
        loop {
            // `withShape: node SPACE shapeData` (flowchart only, Mermaid
            // 12.4): one `SPACE` token may precede `@{`.
            if self.dialect == Dialect::Flowchart
                && self.kind()? == K::Space
                && self.tokens.get(self.next + 1).is_some_and(|t| t.kind == K::ShapeDataOpen)
            {
                self.bump()?;
            }
            let data = self.shape_data()?;
            if self.kind()? != K::Space {
                let ending = data.map_or(Ending::Bare, Ending::ShapeData);
                return Ok((nodes, ending));
            }
            self.spaces()?;
            if self.kind()? != K::Amp {
                // `withShape spaceList` (flowchart only, Mermaid 12.4.1,
                // #7032; Mermaid 13's agentflow still rejects it).
                match data {
                    Some(_) if self.dialect == Dialect::Agentflow => {
                        let t = self.peek()?;
                        return Err(self.fail(&t, "`&`"));
                    }
                    data => return Ok((nodes, data.map_or(Ending::Spaces, Ending::ShapeData))),
                }
            }
            self.bump()?;
            self.spaces()?;
            let next = self.styled_vertex()?;
            // `node shapeData spaceList AMP spaceList styledVertex`: the
            // shape data applies once the next vertex is reduced.
            if let Some(data) = data {
                let last = nodes.last().cloned().unwrap_or_default();
                self.call(start, |s| s.add_vertex(&last, None, None, None, Some(&data)))?;
            }
            nodes.push(next);
        }
    }

    /// `vertexStatement`: its nodes, the last group first.
    fn vertex_statement(&mut self) -> Result<Vec<String>, ParseFailure> {
        let start = self.peek()?.at;
        let (mut stmt, ending) = self.node()?;
        self.node_shape_data(start, &stmt, ending)?;
        let mut all = stmt.clone();
        while matches!(self.kind()?, K::Link | K::StartLink | K::LinkId) {
            let link = self.link()?;
            let (nodes, ending) = self.node()?;
            self.node_shape_data(start, &nodes, ending)?;
            self.call(start, |s| s.add_link(&stmt, &nodes, &link))?;
            all = nodes.iter().cloned().chain(all).collect();
            stmt = nodes;
        }
        Ok(all)
    }

    /// The shape data ending a node group applies to its last vertex.
    fn node_shape_data(&mut self, start: usize, nodes: &[String], ending: Ending) -> Result<(), ParseFailure> {
        if let Ending::ShapeData(data) = ending {
            let last = nodes.last().cloned().unwrap_or_default();
            self.call(start, |s| s.add_vertex(&last, None, None, None, Some(&data)))?;
        }
        Ok(())
    }

    fn link(&mut self) -> Result<Link, ParseFailure> {
        let mut t = self.bump()?;
        let id = if t.kind == K::LinkId {
            let id = t.text.to_owned();
            t = self.bump()?;
            Some(id)
        } else {
            None
        };
        match t.kind {
            K::StartLink => {
                let text = self.edge_text()?;
                let end = self.expect(K::Link, "the end of the link")?;
                let info = self.sink.destruct_link(end.text, Some(t.text));
                Ok(Link { info, text: Some(text), id })
            }
            K::Link => {
                let info = self.sink.destruct_link(t.text, None);
                let mut text = None;
                if self.kind()? == K::Pipe {
                    self.bump()?;
                    text = Some(self.text()?);
                    self.expect(K::Pipe, "`|`")?;
                    if self.kind()? == K::Space {
                        self.bump()?;
                    }
                }
                Ok(Link { info, text, id })
            }
            _ => Err(self.fail(&t, "a link")),
        }
    }

    /// `stylesOpt`: comma separated styles of `styleComponent`s.
    fn styles(&mut self) -> Result<Vec<String>, ParseFailure> {
        let mut styles = vec![];
        loop {
            let t = self.peek()?;
            if !is_style_component(t.kind) {
                return Err(self.fail(&t, "a style"));
            }
            let mut style = String::new();
            while is_style_component(self.kind()?) {
                style.push_str(self.bump()?.text);
            }
            styles.push(style);
            if self.kind()? != K::Comma {
                return Ok(styles);
            }
            self.bump()?;
        }
    }

    fn link_style(&mut self) -> Result<(), ParseFailure> {
        let start = self.bump()?.at;
        self.space()?;
        let mut positions = vec![];
        if self.kind()? == K::Default {
            self.bump()?;
            positions.push(Position::Default);
        } else {
            loop {
                let n = self.expect(K::Num, "a link index")?;
                positions.push(Position::Index(n.text.to_owned()));
                if self.kind()? != K::Comma {
                    break;
                }
                self.bump()?;
            }
        }
        self.space()?;
        if self.kind()? == K::Interpolate {
            self.bump()?;
            self.space()?;
            let t = self.peek()?;
            if !is_alpha_num_token(t.kind) {
                return Err(self.fail(&t, "an interpolation"));
            }
            let curve = self.alpha_num()?;
            let styles = if self.kind()? == K::Space {
                self.bump()?;
                Some(self.styles()?)
            } else {
                None
            };
            self.call(start, |s| s.update_link_interpolate(&positions, &curve))?;
            if let Some(styles) = styles {
                self.call(start, |s| s.update_link(&positions, &styles))?;
            }
        } else {
            let styles = self.styles()?;
            self.call(start, |s| s.update_link(&positions, &styles))?;
        }
        Ok(())
    }

    fn click(&mut self) -> Result<(), ParseFailure> {
        let click = self.bump()?;
        let (start, id) = (click.at, click.text);
        let t = self.peek()?;
        // `SPACE STR` after a callback: the tooltip.
        let tooltip = |p: &mut Self| -> Result<Option<String>, ParseFailure> {
            if p.kind()? != K::Space {
                return Ok(None);
            }
            p.bump()?;
            Ok(Some(p.expect(K::Str, "a tooltip")?.text.to_owned()))
        };
        match t.kind {
            K::CallbackName
            | K::Num
            | K::UnicodeText
            | K::NodeString
            | K::Dir
            | K::Down
            | K::Minus
            | K::Comma
            | K::Colon
            | K::Amp
            | K::Brkt
            | K::Mult => {
                if t.kind == K::CallbackName {
                    self.bump()?;
                    if self.kind()? == K::CallbackArgs {
                        self.bump()?;
                    }
                } else {
                    self.alpha_num()?;
                }
                let tip = tooltip(self)?;
                self.call(start, |s| {
                    s.set_click_event(id);
                    match &tip {
                        Some(tip) => s.set_tooltip(id, tip),
                        None => Ok(()),
                    }
                })
            }
            K::Href | K::Str => {
                if t.kind == K::Href {
                    self.bump()?;
                }
                let url = self.expect(K::Str, "a link")?.text;
                let (mut tip, mut target) = (None, None);
                if self.kind()? == K::Space {
                    self.bump()?;
                    let t = self.bump()?;
                    match t.kind {
                        K::Str => {
                            tip = Some(t.text);
                            if self.kind()? == K::Space {
                                self.bump()?;
                                target = Some(self.expect(K::LinkTarget, "a link target")?.text);
                            }
                        }
                        K::LinkTarget => target = Some(t.text),
                        _ => return Err(self.fail(&t, "a tooltip or a link target")),
                    }
                }
                self.call(start, |s| {
                    s.set_link(id, url, target)?;
                    match tip {
                        Some(tip) => s.set_tooltip(id, tip),
                        None => Ok(()),
                    }
                })
            }
            _ => Err(self.fail(&t, "a click action")),
        }
    }
}

/// Agentflow's `{text: '', type: 'text'}`.
fn empty_title() -> FlowText {
    FlowText {
        text: String::new(),
        kind: "text",
    }
}

#[cfg(test)]
mod tests;
