//! ZenUML, the second syntax of sequence diagrams: its statements become the
//! sequence grammar's statement objects, which `SequenceDb::apply` applies
//! as for `sequenceDiagram` text. ZenUML diagrams so take the sequence
//! diagrams' look, configuration (`sequence.*`) and themes.
//!
//! ```text
//! document: "zenuml" (statement ";"?)*
//! statement: "title" restOfLine                                     (a text required)
//!          | annotator? name ("as" (ID | STRING))?            (alone on its line, outside blocks)
//!          | "@Starter" ("(" name? ")")?                (once, outside blocks, before any message)
//!          | "@return"? name "->" name (":" restOfLine)?
//!          | assign? call block? | assign? "new" ID args? block?
//!          | "return" expression
//!          | "if" cond block ("else" "if" cond block)* ("else" block)?
//!          | ("opt" | "par" | "while" | "for" | "forEach" | "loop") cond? block
//!          | "try" block ("catch" cond? block)* ("finally" block)?
//!          | "group" (ID | STRING)? "{" …                             (fails: not implemented)
//! assign: ID? ID "="                                         (the type, if any, is not drawn)
//! call: name "->" name "." ID args | name "." ID args | ID args
//! name: ID | STRING                                                 (a participant: the content)
//! annotator: "@Actor" | "@Database" | "@Boundary" | "@Control" | "@Entity"
//!          | "@Collections" | "@Queue"
//! ```
//!
//! The translation: a declaration is a participant (an annotator its
//! type, `as` its label); a synchronous call is a solid message to the
//! callee, which a block or an assignment activates (the block's calls
//! come from the callee); `return x` is a dotted reply to the caller, and
//! an assignment `x = A.m()` without one replies `x` at the call's end;
//! `A->B: text` is an asynchronous (`-)`) message (its text, or a `"…"`,
//! ends at the line, a `;` before another statement or, in a block, its `}`), dotted after `@return`, which then is the
//! block's reply;
//! `new A()` creates `A` with a dotted `«create»` message. Calls outside
//! any block come from ZenUML's starter, an unnamed actor drawn first (its
//! key `_STARTER_` is reserved), or from `@Starter`'s participant, then
//! drawn first. A participant takes its figure and label
//! from its first declaration or use; a later one may not change them.
//! `if`/`else` is `alt`, `opt` is `opt`, `while`/`for`/`forEach`/`loop`
//! are `loop`, `par` is `par`, `try`/`catch`/`finally` is `critical` with
//! an option per `catch` and `finally`; a fragment without messages is
//! drawn around the participant its statements run at (its end's anchor).
//! `//` comments are skipped. Anything
//! else fails at its position.
use super::db::{LineType, SequenceDb};
use super::statement::{Draw, Participant, Statement, Text};
use crate::diagnostics::ParseFailure;
use crate::parse::{failure_at, found};

/// The deepest nesting of blocks.
const MAX_DEPTH: usize = 16;
const LIMIT_STAGE: &str = "ZenUML parsing";
/// The key of ZenUML's starter, the caller of calls outside any block.
const STARTER: &str = "_STARTER_";

type Res<T> = Result<T, ParseFailure>;

/// Where statements run: the participant their calls come from (`None`:
/// the starter) and the one a `return` answers.
#[derive(Clone)]
struct Scope {
    current: Option<String>,
    caller: Option<String>,
    depth: usize,
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
    /// The statements, each with the position of the ZenUML statement it
    /// comes from (where a failure to apply it is reported).
    out: Vec<(usize, Statement)>,
    /// The position of the ZenUML statement being translated.
    at: usize,
    /// The participants named so far (a creation must introduce its own).
    known: Vec<String>,
    /// Whether a call came from the implicit starter.
    starter: bool,
    /// The participant `@Starter(…)` names: the caller of calls outside
    /// any block in the implicit starter's stead.
    explicit_starter: Option<String>,
    title: Option<(usize, String)>,
}

fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether a statement ends at `rest`: a line break, a comment, a `;`, the
/// input's end or, in a block, its `}`.
fn statement_ends(rest: &str, depth: usize) -> bool {
    rest.is_empty() || rest.starts_with(['\n', '\r', ';']) || rest.starts_with("//") || rest.starts_with("%%") || (depth > 0 && rest.starts_with('}'))
}

/// Whether `rest`, after a `;`, starts another statement (a call, a
/// message, an assignment, a typed one, an annotated or keyword statement)
/// or nothing does on the line.
fn starts_statement(rest: &str, depth: usize) -> bool {
    let rest = rest.trim_start_matches([' ', '\t']);
    let len = rest.find(|c: char| !ident(c)).unwrap_or(rest.len());
    let (word, after) = rest.split_at(len);
    let after = after.trim_start_matches([' ', '\t']);
    let assignee = after.find(|c: char| !ident(c)).unwrap_or(after.len());
    let typed = assignee > 0 && after[assignee..].trim_start_matches([' ', '\t']).starts_with('=');
    statement_ends(rest, depth)
        || rest.starts_with('@')
        || matches!(
            word,
            "title" | "return" | "new" | "if" | "try" | "opt" | "par" | "while" | "for" | "forEach" | "loop"
        )
        || (!word.is_empty() && (typed || after.starts_with(['.', '(', '=']) || after.starts_with("->")))
}

fn annotator(name: &str) -> Option<Draw> {
    Some(match name {
        "Actor" => Draw::Actor,
        "Database" => Draw::Database,
        "Boundary" => Draw::Boundary,
        "Control" => Draw::Control,
        "Entity" => Draw::Entity,
        "Collections" => Draw::Collections,
        "Queue" => Draw::Queue,
        _ => return None,
    })
}

fn text(text: impl Into<String>) -> Text {
    Text {
        text: text.into(),
        wrap: None,
    }
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.input[self.pos..]
    }

    fn fail(&self, what: &str) -> ParseFailure {
        failure_at(self.pos, format!("Expecting {what}, got {}", found(self.rest())))
    }

    /// Spaces and tabs.
    fn skip_inline(&mut self) {
        self.pos += self.rest().len() - self.rest().trim_start_matches([' ', '\t']).len();
    }

    /// White space, line breaks and comments (`//` and `%%` to the end of
    /// the line).
    fn skip_space(&mut self) {
        loop {
            self.pos += self.rest().len() - self.rest().trim_start().len();
            if self.rest().starts_with("//") || self.rest().starts_with("%%") {
                self.rest_of_line();
            } else {
                return;
            }
        }
    }

    fn rest_of_line(&mut self) -> &str {
        let start = self.pos;
        self.pos += self.rest().find('\n').unwrap_or(self.rest().len());
        &self.input[start..self.pos]
    }

    fn word(&mut self, what: &str) -> Res<String> {
        let len = self.rest().find(|c: char| !ident(c)).unwrap_or(self.rest().len());
        if len == 0 {
            return Err(self.fail(what));
        }
        let word = self.rest()[..len].to_owned();
        if word == STARTER {
            return Err(failure_at(self.pos, format!("the name {STARTER} is reserved for ZenUML's starter")));
        }
        self.pos += len;
        Ok(word)
    }

    /// A participant's name: a word or a `"…"` (its content, not empty).
    fn name(&mut self, what: &str) -> Res<String> {
        if !self.rest().starts_with('"') {
            return self.word(what);
        }
        let at = self.pos;
        let name = self.quoted()?;
        if name.trim().is_empty() {
            return Err(failure_at(at, format!("Expecting {what}, got an empty name")));
        }
        if name == STARTER {
            return Err(failure_at(at, format!("the name {STARTER} is reserved for ZenUML's starter")));
        }
        Ok(name)
    }

    /// The caller of calls outside any block: `@Starter`'s participant,
    /// else the implicit starter.
    fn starter(&mut self) -> String {
        self.explicit_starter.clone().unwrap_or_else(|| {
            self.starter = true;
            STARTER.into()
        })
    }

    /// `kw` as a whole word after white space.
    fn keyword(&mut self, kw: &str) -> bool {
        let save = self.pos;
        self.skip_space();
        if self.rest().strip_prefix(kw).is_some_and(|r| !r.starts_with(ident)) {
            self.pos += kw.len();
            return true;
        }
        self.pos = save;
        false
    }

    /// `(…)` with balanced parentheses and quoted strings: its trimmed
    /// content.
    fn parenthesized(&mut self) -> Res<String> {
        let open = self.pos;
        let mut depth = 0usize;
        let mut quote = None;
        for (i, c) in self.rest().char_indices() {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(c),
                (None, '(') => depth += 1,
                (None, ')') => {
                    depth -= 1;
                    if depth == 0 {
                        self.pos += i + 1;
                        return Ok(self.input[open + 1..self.pos - 1].trim().to_owned());
                    }
                }
                _ => {}
            }
        }
        Err(failure_at(open, "Expecting a closing `)`"))
    }

    /// A `"…"` closed on its line: its content.
    fn quoted(&mut self) -> Res<String> {
        let open = self.pos;
        let rest = &self.rest()[1..];
        let len = rest
            .find(['"', '\n'])
            .filter(|&i| rest[i..].starts_with('"'))
            .ok_or_else(|| failure_at(open, "Expecting a closing `\"` on the line"))?;
        let text = rest[..len].to_owned();
        self.pos += len + 2;
        Ok(text)
    }

    /// An optional `(condition)`.
    fn condition(&mut self) -> Res<Option<String>> {
        self.skip_space();
        if self.rest().starts_with('(') {
            self.parenthesized().map(Some)
        } else {
            Ok(None)
        }
    }

    fn participant(&mut self, name: &str) {
        if !self.known.iter().any(|k| k == name) {
            self.known.push(name.to_owned());
        }
        self.push(Statement::AddParticipant(Participant::named(name.to_owned())));
    }

    fn push(&mut self, statement: Statement) {
        self.out.push((self.at, statement));
    }

    fn message(&mut self, from: String, to: String, line: LineType, label: String, activate: bool) {
        self.push(Statement::AddMessage {
            from,
            to,
            line,
            msg: text(label),
            activate,
            central: None,
        });
    }

    /// `{ statement* }` run in `scope`, one level deeper: whether a
    /// `return` answered the scope's caller.
    fn block(&mut self, scope: Scope) -> Res<bool> {
        self.skip_space();
        if !self.rest().starts_with('{') {
            return Err(self.fail("`{`"));
        }
        if scope.depth >= MAX_DEPTH {
            return Err(failure_at(self.pos, format!("ZenUML blocks nest deeper than {MAX_DEPTH} levels")).input_limit(LIMIT_STAGE));
        }
        self.pos += 1;
        self.statements(&Scope {
            depth: scope.depth + 1,
            ..scope
        })
    }

    /// The statements up to a block's `}` (consumed) or, at the top, the
    /// end of the input.
    fn statements(&mut self, scope: &Scope) -> Res<bool> {
        let mut returned = false;
        loop {
            self.skip_space();
            if scope.depth > 0 && self.rest().starts_with('}') {
                self.pos += 1;
                return Ok(returned);
            }
            if self.rest().is_empty() {
                return if scope.depth > 0 { Err(self.fail("`}`")) } else { Ok(returned) };
            }
            let outer = std::mem::replace(&mut self.at, self.pos);
            returned |= self.statement(scope)?;
            self.at = outer;
            self.skip_inline();
            if self.rest().starts_with(';') {
                self.pos += 1;
            }
        }
    }

    fn statement(&mut self, scope: &Scope) -> Res<bool> {
        let at = self.pos;
        if self.rest().starts_with('@') {
            self.pos += 1;
            let name = self.word("an annotator")?;
            if matches!(name.as_str(), "Starter" | "starter") {
                self.starter_exp(scope, at)?;
                return Ok(false);
            }
            let draw = match name.as_str() {
                "return" => None,
                _ => Some(annotator(&name).ok_or_else(|| failure_at(at, format!("the ZenUML annotator @{name} is not implemented")))?),
            };
            self.skip_inline();
            let participant = self.name("a participant")?;
            let Some(draw) = draw else {
                self.skip_inline();
                if !self.rest().starts_with("->") {
                    return Err(self.fail("`->`"));
                }
                self.pos += 2;
                self.asynchronous(participant, LineType::Dotted, scope)?;
                // An explicit reply: no automatic one for an assignment.
                return Ok(true);
            };
            self.declaration(participant, draw, scope, at)?;
            return Ok(false);
        }
        if self.rest().starts_with('"') {
            let name = self.name("a statement")?;
            return self.after_name(name, true, scope, at);
        }
        let word = self.word("a statement")?;
        let (start, end) = match word.as_str() {
            "title" if self.rest().is_empty() || self.rest().starts_with(char::is_whitespace) => {
                let title = self.rest_of_line().trim().to_owned();
                if title.is_empty() {
                    return Err(failure_at(at, "Expecting the title's text after `title`"));
                }
                self.title = Some((at, title));
                return Ok(false);
            }
            "return" => return self.reply(scope, at),
            "else" | "catch" | "finally" => return Err(failure_at(at, format!("`{word}` without the block it continues"))),
            "new" => return self.creation(scope, None, at),
            "group" if self.group_follows() => return Err(failure_at(at, "the ZenUML group is not implemented")),
            "if" => return self.alt(scope),
            "try" => return self.critical(scope),
            "opt" => (LineType::OptStart, LineType::OptEnd),
            "par" => (LineType::ParStart, LineType::ParEnd),
            "while" | "for" | "forEach" | "loop" => (LineType::LoopStart, LineType::LoopEnd),
            _ => return self.after_name(word, false, scope, at),
        };
        let label = self.condition()?.unwrap_or_default();
        let first = self.out.len();
        self.push(Statement::BlockStart {
            line: start,
            text: text(label),
        });
        let returned = self.block(scope.clone())?;
        self.end_fragment(end, first, scope);
        Ok(returned)
    }

    /// Whether `group` (just read) starts a group, `group Name {`,
    /// `group "Name" {` or `group {`, and does not name a participant
    /// (`group`, `group->B: x`, `group as G`).
    fn group_follows(&self) -> bool {
        let rest = self.rest().trim_start_matches([' ', '\t']);
        let spaced = rest.len() < self.rest().len();
        let declaration = rest.strip_prefix("as").is_some_and(|r| r.starts_with([' ', '\t']));
        rest.starts_with(['{', '"']) || (spaced && rest.starts_with(ident) && !declaration)
    }

    /// `@Starter(name)` (the name optional), before the diagram's first
    /// message: the caller of the calls outside any block.
    fn starter_exp(&mut self, scope: &Scope, at: usize) -> Res<()> {
        let messages = self.out.iter().any(|(_, s)| matches!(s, Statement::AddMessage { .. }));
        if scope.depth > 0 || messages || self.starter || self.explicit_starter.is_some() {
            return Err(failure_at(at, "Expecting `@Starter` once, before the diagram's messages"));
        }
        self.skip_inline();
        if !self.rest().starts_with('(') {
            return Ok(());
        }
        self.pos += 1;
        self.skip_inline();
        if self.rest().starts_with(')') {
            self.pos += 1;
            return Ok(());
        }
        let name = self.name("a participant")?;
        self.skip_inline();
        if !self.rest().starts_with(')') {
            return Err(self.fail("`)`"));
        }
        self.pos += 1;
        if !self.known.contains(&name) {
            self.known.push(name.clone());
        }
        self.explicit_starter = Some(name);
        Ok(())
    }

    /// A fragment's end (`first`: the index of its start). An empty one is
    /// drawn around the participant its statements run at.
    fn end_fragment(&mut self, line: LineType, first: usize, scope: &Scope) {
        let empty = !self.out[first..]
            .iter()
            .any(|(_, s)| matches!(s, Statement::AddMessage { .. } | Statement::AddNote { .. }));
        let anchor = empty.then(|| self.from(scope.current.clone()));
        self.push(Statement::BlockEnd { line, anchor });
    }

    fn alt(&mut self, scope: &Scope) -> Res<bool> {
        let condition = self.condition()?.ok_or_else(|| self.fail("`(`"))?;
        let first = self.out.len();
        self.push(Statement::BlockStart {
            line: LineType::AltStart,
            text: text(condition),
        });
        let mut returned = self.block(scope.clone())?;
        while self.keyword("else") {
            let label = if self.keyword("if") {
                Some(self.condition()?.ok_or_else(|| self.fail("`(`"))?)
            } else {
                None
            };
            let last = label.is_none();
            self.push(Statement::BlockStart {
                line: LineType::AltElse,
                text: text(label.unwrap_or_else(|| "else".into())),
            });
            returned |= self.block(scope.clone())?;
            if last {
                break;
            }
        }
        self.end_fragment(LineType::AltEnd, first, scope);
        Ok(returned)
    }

    fn critical(&mut self, scope: &Scope) -> Res<bool> {
        let first = self.out.len();
        self.push(Statement::BlockStart {
            line: LineType::CriticalStart,
            text: text("try"),
        });
        let mut returned = self.block(scope.clone())?;
        while self.keyword("catch") {
            let label = self.condition()?.map_or_else(|| "catch".into(), |c| format!("catch({c})"));
            self.push(Statement::BlockStart {
                line: LineType::CriticalOption,
                text: text(label),
            });
            returned |= self.block(scope.clone())?;
        }
        if self.keyword("finally") {
            self.push(Statement::BlockStart {
                line: LineType::CriticalOption,
                text: text("finally"),
            });
            returned |= self.block(scope.clone())?;
        }
        self.end_fragment(LineType::CriticalEnd, first, scope);
        Ok(returned)
    }

    /// `return expression`: a reply to the scope's caller, up to the end
    /// of the line, a `;` or a `}`.
    fn reply(&mut self, scope: &Scope, at: usize) -> Res<bool> {
        let (Some(from), Some(to)) = (scope.current.clone(), scope.caller.clone()) else {
            return Err(failure_at(at, "a ZenUML return outside a call is not implemented"));
        };
        // Up to a line break, a `;` or a `}`; a `"` at its start quotes
        // a text that may hold them.
        self.skip_inline();
        let start = self.pos;
        if self.rest().starts_with('"') {
            self.quoted()?;
        }
        self.pos += self.rest().find(['\n', ';', '}']).unwrap_or(self.rest().len());
        let value = self.input[start..self.pos].trim().to_owned();
        self.message(from, to, LineType::Dotted, value, false);
        Ok(true)
    }

    /// What follows a statement's first name (`quoted`: a `"…"`, which
    /// only a participant can be): an assignment, a call, an asynchronous
    /// message or a declaration.
    fn after_name(&mut self, mut name: String, quoted: bool, scope: &Scope, at: usize) -> Res<bool> {
        self.skip_inline();
        if !quoted && self.rest().starts_with(ident) {
            // A typed assignment, `Type x = …`: the type is not drawn.
            let save = self.pos;
            let assignee = self.word("an assignee")?;
            self.skip_inline();
            if self.rest().starts_with('=') {
                name = assignee;
            } else {
                self.pos = save;
            }
        }
        if !quoted && self.rest().starts_with('=') {
            self.pos += 1;
            self.skip_space();
            let at = self.pos;
            let quoted = self.rest().starts_with('"');
            let first = self.name("a call")?;
            if first == "new" && !quoted {
                return self.creation(scope, Some(name), at);
            }
            self.skip_inline();
            let call = self.rest().starts_with('.') || self.rest().starts_with("->") || (!quoted && self.rest().starts_with('('));
            if !call {
                return Err(self.fail("a call"));
            }
            return self.call(first, scope, Some(name));
        }
        if self.rest().starts_with('.') || self.rest().starts_with("->") || !quoted && self.rest().starts_with('(') {
            return self.call(name, scope, None);
        }
        self.declaration(name, Draw::Participant, scope, at)?;
        Ok(false)
    }

    /// A call after its first name: `A->B.m()`, `A.m()` or `m()` (a self
    /// call), or the asynchronous `A->B: text`.
    fn call(&mut self, name: String, scope: &Scope, assign: Option<String>) -> Res<bool> {
        let current = scope.current.clone();
        let (from, to, method) = if self.rest().starts_with('(') {
            // A self call: the name is the method.
            let to = current.clone().unwrap_or_else(|| self.starter());
            (current, to, name)
        } else {
            let (from, to) = if self.rest().starts_with("->") {
                self.pos += 2;
                self.skip_space();
                let to = self.name("a participant")?;
                self.skip_inline();
                if !self.rest().starts_with('.') {
                    if assign.is_some() {
                        return Err(self.fail("`.`"));
                    }
                    self.asynchronous_to(name, to, LineType::SolidPoint, scope)?;
                    return Ok(false);
                }
                (Some(name), to)
            } else {
                (current, name)
            };
            self.pos += 1;
            (from, to, self.word("a method")?)
        };
        self.skip_inline();
        if !self.rest().starts_with('(') {
            return Err(self.fail("`(`"));
        }
        let args = self.parenthesized()?;
        let from = self.from(from);
        self.participant(&to);
        self.invoke(scope, from, to, format!("{method}({args})"), assign, false)?;
        Ok(false)
    }

    /// The sender: the named one, else the starter.
    fn from(&mut self, from: Option<String>) -> String {
        let from = from.unwrap_or_else(|| self.starter());
        self.participant(&from);
        from
    }

    /// `new A(args)`.
    fn creation(&mut self, scope: &Scope, assign: Option<String>, at: usize) -> Res<bool> {
        self.skip_space();
        let name = self.word("a participant")?;
        if self.known.contains(&name) {
            return Err(failure_at(
                at,
                format!("creating the participant {name}, which the diagram already has, is not implemented"),
            ));
        }
        self.skip_inline();
        let args = if self.rest().starts_with('(') {
            self.parenthesized()?
        } else {
            String::new()
        };
        let label = if args.is_empty() {
            "«create»".to_owned()
        } else {
            format!("«create»({args})")
        };
        let from = self.from(scope.current.clone());
        self.known.push(name.clone());
        self.push(Statement::CreateParticipant(Participant::named(name.clone())));
        self.invoke(scope, from, name, label, assign, true)?;
        Ok(false)
    }

    /// The message of a call or creation, the callee's activation over
    /// its block, and the assignment's reply.
    fn invoke(&mut self, scope: &Scope, from: String, to: String, label: String, assign: Option<String>, create: bool) -> Res<()> {
        self.skip_space();
        let body = self.rest().starts_with('{');
        let activate = body || assign.is_some();
        let line = if create { LineType::DottedPoint } else { LineType::Solid };
        self.message(from.clone(), to.clone(), line, label, activate);
        if activate {
            self.push(Statement::ActorSignal {
                line: LineType::ActiveStart,
                actor: to.clone(),
            });
        }
        let returned = body
            && self.block(Scope {
                current: Some(to.clone()),
                caller: Some(from.clone()),
                depth: scope.depth,
            })?;
        if let Some(variable) = assign.filter(|_| !returned) {
            self.message(to.clone(), from, LineType::Dotted, variable, false);
        }
        if activate {
            self.push(Statement::ActorSignal {
                line: LineType::ActiveEnd,
                actor: to,
            });
        }
        Ok(())
    }

    /// `A->B` after the arrow: the receiver and the optional `: text`.
    fn asynchronous(&mut self, from: String, line: LineType, scope: &Scope) -> Res<()> {
        self.skip_space();
        let to = self.name("a participant")?;
        self.asynchronous_to(from, to, line, scope)
    }

    /// The optional `: text` of `from->to`: the rest of the line, inside a
    /// block up to its `}`.
    fn asynchronous_to(&mut self, from: String, to: String, line: LineType, scope: &Scope) -> Res<()> {
        self.skip_inline();
        let label = if self.rest().starts_with(':') {
            self.pos += 1;
            self.skip_inline();
            if self.rest().starts_with('"') {
                let label = self.quoted()?;
                self.skip_inline();
                if !statement_ends(self.rest(), scope.depth) {
                    return Err(self.fail("the end of the message"));
                }
                label
            } else {
                // The rest of the line, in a block up to its `}`; a `;`
                // ends it only before another statement.
                let stops: &[char] = if scope.depth > 0 { &['\n', ';', '}'] } else { &['\n', ';'] };
                let mut len = 0;
                loop {
                    len += self.rest()[len..].find(stops).unwrap_or(self.rest().len() - len);
                    let after = &self.rest()[len..];
                    if after.starts_with(';') && !starts_statement(&after[1..], scope.depth) {
                        len += 1;
                    } else {
                        break;
                    }
                }
                let label = self.rest()[..len].trim().to_owned();
                self.pos += len;
                label
            }
        } else {
            String::new()
        };
        self.participant(&from);
        self.participant(&to);
        self.message(from, to, line, label, false);
        Ok(())
    }

    /// A participant declaration, alone on its line: `as` and a label
    /// (a name or a quoted text) may follow.
    fn declaration(&mut self, name: String, draw: Draw, scope: &Scope, at: usize) -> Res<()> {
        if scope.depth > 0 {
            return Err(failure_at(
                at,
                "Expecting a call, a message or a fragment in a block, got a participant declaration",
            ));
        }
        self.skip_inline();
        let description = if self.rest().strip_prefix("as").is_some_and(|r| r.starts_with([' ', '\t'])) {
            self.pos += 2;
            self.skip_inline();
            Some(text(if let Some(quoted) = self.rest().strip_prefix('"') {
                let len = quoted.find(['"', '\n']).filter(|&i| quoted[i..].starts_with('"'));
                let len = len.ok_or_else(|| self.fail("a closing `\"`"))?;
                let label = quoted[..len].to_owned();
                self.pos += len + 2;
                label
            } else {
                self.word("a label")?
            }))
        } else {
            None
        };
        self.skip_inline();
        if self.rest().starts_with(';') {
            self.pos += 1;
            self.skip_inline();
        }
        let r = self.rest();
        if !(r.is_empty() || r.starts_with(['\n', '\r', '}']) || r.starts_with("//") || r.starts_with("%%")) {
            return Err(self.fail("a line break after the participant"));
        }
        if self.known.contains(&name) {
            // The sequence database keeps the figure and label it has.
            if draw != Draw::Participant || description.is_some() {
                return Err(failure_at(
                    at,
                    format!("declaring the participant {name} after its first use or declaration is not implemented"),
                ));
            }
        } else {
            self.known.push(name.clone());
        }
        self.push(Statement::AddParticipant(Participant {
            actor: name,
            draw: Some(draw),
            config: None,
            description,
        }));
        Ok(())
    }
}

/// `input` (a ZenUML diagram) into `db`.
pub(super) fn parse(input: &str, db: &mut SequenceDb) -> Result<(), ParseFailure> {
    let mut p = Parser {
        input,
        pos: 0,
        out: vec![],
        at: 0,
        known: vec![],
        starter: false,
        explicit_starter: None,
        title: None,
    };
    p.skip_space();
    let at = p.pos;
    if p.word("`zenuml`")? != "zenuml" {
        return Err(failure_at(at, "Expecting `zenuml`"));
    }
    p.statements(&Scope {
        current: None,
        caller: None,
        depth: 0,
    })?;
    if let Some(name) = &p.explicit_starter {
        // `@Starter`'s participant is drawn first, as it is declared.
        let declared = p.out.iter().find_map(|(at, s)| match s {
            Statement::AddParticipant(d) if &d.actor == name => Some((*at, Statement::AddParticipant(d.clone()))),
            _ => None,
        });
        p.out.insert(
            0,
            declared.unwrap_or_else(|| (0, Statement::AddParticipant(Participant::named(name.clone())))),
        );
    } else if p.starter {
        // The starter is drawn first, as an actor without a name.
        p.out.insert(
            0,
            (
                0,
                Statement::AddParticipant(Participant {
                    actor: STARTER.into(),
                    draw: Some(Draw::Actor),
                    config: None,
                    description: Some(text("")),
                }),
            ),
        );
    }
    if let Some((at, title)) = &p.title {
        db.set_diagram_title(title).map_err(|m| failure_at(*at, m))?;
    }
    p.out
        .into_iter()
        .try_for_each(|(at, statement)| db.apply(vec![statement]).map_err(|m| failure_at(at, m)))
}

#[cfg(test)]
mod tests;
