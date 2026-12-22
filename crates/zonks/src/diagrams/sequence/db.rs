//! Mermaid's `SequenceDB` (`sequenceDb.ts`): actors, boxes, messages and
//! notes, applied from the grammar's statement objects (`apply`).
use super::statement::{BoxData, NoteActors, Text};
use crate::parse::js_space;
use crate::text::sanitize::sanitize_text;
use serde_json::{Map, Value};

mod apply;

type Res<T> = Result<T, String>;

/// `LINETYPE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub(crate) enum LineType {
    Solid = 0,
    Dotted = 1,
    Note = 2,
    SolidCross = 3,
    DottedCross = 4,
    SolidOpen = 5,
    DottedOpen = 6,
    LoopStart = 10,
    LoopEnd = 11,
    AltStart = 12,
    AltElse = 13,
    AltEnd = 14,
    OptStart = 15,
    OptEnd = 16,
    ActiveStart = 17,
    ActiveEnd = 18,
    ParStart = 19,
    ParAnd = 20,
    ParEnd = 21,
    RectStart = 22,
    RectEnd = 23,
    SolidPoint = 24,
    DottedPoint = 25,
    Autonumber = 26,
    CriticalStart = 27,
    CriticalOption = 28,
    CriticalEnd = 29,
    BreakStart = 30,
    BreakEnd = 31,
    ParOverStart = 32,
    BidirectionalSolid = 33,
    BidirectionalDotted = 34,
    SolidTop = 41,
    SolidBottom = 42,
    StickTop = 43,
    StickBottom = 44,
    SolidArrowTopReverse = 45,
    SolidArrowBottomReverse = 46,
    StickArrowTopReverse = 47,
    StickArrowBottomReverse = 48,
    SolidTopDotted = 51,
    SolidBottomDotted = 52,
    StickTopDotted = 53,
    StickBottomDotted = 54,
    SolidArrowTopReverseDotted = 55,
    SolidArrowBottomReverseDotted = 56,
    StickArrowTopReverseDotted = 57,
    StickArrowBottomReverseDotted = 58,
    CentralConnection = 59,
    CentralConnectionReverse = 60,
    CentralConnectionDual = 61,
}

/// `PLACEMENT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub(crate) enum Placement {
    LeftOf = 0,
    RightOf = 1,
    Over = 2,
}

/// A box (`box ... end`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SeqBox {
    /// `undefined` without a title.
    pub(crate) name: Option<String>,
    pub(crate) wrap: bool,
    pub(crate) fill: String,
    pub(crate) actor_keys: Vec<String>,
}

/// A JavaScript object's own properties in insertion order: a repeated key
/// keeps its first position and takes the last value (`JSON.parse`,
/// `object[key] = value`). Iteration still lists array-index keys first
/// (`for…in`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Links(pub(crate) Vec<(String, Value)>);

impl Links {
    pub(crate) fn insert(&mut self, key: String, value: Value) {
        match self.0.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = value,
            None => self.0.push((key, value)),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'de> serde::Deserialize<'de> for Links {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Links;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Links, A::Error> {
                let mut out = Links::default();
                while let Some((k, v)) = map.next_entry::<String, Value>()? {
                    out.insert(k, v);
                }
                Ok(out)
            }
        }
        deserializer.deserialize_map(Visitor)
    }
}

/// Whether `object[key] = value` on a plain object creates an own property:
/// not for `__proto__`, whose setter ignores primitives and replaces the
/// prototype with an object or `null` (inherited links and properties: not
/// modelled, so they fail).
fn own_property(key: &str, value: &Value) -> Res<bool> {
    if key != "__proto__" {
        return Ok(true);
    }
    if value.is_object() || value.is_array() || value.is_null() {
        return Err("actor links and properties replacing __proto__ are not implemented".into());
    }
    Ok(false)
}

/// An actor record.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Actor {
    /// Index into the boxes.
    pub(crate) seq_box: Option<usize>,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) wrap: bool,
    pub(crate) prev_actor: Option<String>,
    pub(crate) next_actor: Option<String>,
    /// `links` (insertion-ordered object).
    pub(crate) links: Links,
    pub(crate) properties: Map<String, Value>,
    pub(crate) kind: String,
}

/// A message's `message` field: text, or the autonumber settings.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MessageText {
    Text(String),
    Autonumber { start: Option<f64>, step: Option<f64>, visible: bool },
}

/// One entry of `messages`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Message {
    pub(crate) id: String,
    /// `from`/`to`: actor keys (`undefined` for blocks).
    pub(crate) from: Option<String>,
    pub(crate) to: Option<String>,
    pub(crate) message: MessageText,
    pub(crate) wrap: bool,
    pub(crate) kind: LineType,
    pub(crate) activate: bool,
    pub(crate) central_connection: i64,
    pub(crate) placement: Option<i64>,
}

/// One entry of `notes`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Note {
    pub(crate) actor: Value,
    pub(crate) placement: Option<i64>,
    pub(crate) message: String,
    pub(crate) wrap: bool,
}

pub(crate) struct SequenceDb {
    /// The render's configuration, shared.
    pub(super) config: std::sync::Arc<Value>,
    prev_actor: Option<String>,
    /// `actors` (a `Map`: insertion order).
    pub(crate) actors: Vec<(String, Actor)>,
    pub(crate) created_actors: Vec<(String, usize)>,
    pub(crate) destroyed_actors: Vec<(String, usize)>,
    pub(crate) boxes: Vec<SeqBox>,
    pub(crate) messages: Vec<Message>,
    pub(crate) notes: Vec<Note>,
    /// What ZenUML text still being typed lacks, each at its input offset
    /// (the diagram is drawn without it, with a warning).
    pub(super) unfinished: Vec<(usize, &'static str)>,
    /// `autoWrap()`: `wrap` when set, else `sequence.wrap` (the
    /// configuration does not change while the diagram is parsed).
    auto_wrap: bool,
    current_box: Option<usize>,
    last_created: Option<String>,
    last_destroyed: Option<String>,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
    /// The title as sanitized markup (its entity placeholders not decoded).
    pub(crate) diagram_title: String,
}

impl SequenceDb {
    pub(crate) fn new(config: std::sync::Arc<Value>) -> Self {
        // `this.setWrap(getConfig().wrap)`.
        let wrap_enabled = config.get("wrap").filter(|v| !v.is_null()).map(crate::config::js::truthy);
        let auto_wrap = wrap_enabled.unwrap_or_else(|| crate::config::js::truthy_opt(config.pointer("/sequence/wrap")));
        Self {
            config,
            prev_actor: None,
            actors: vec![],
            created_actors: vec![],
            destroyed_actors: vec![],
            boxes: vec![],
            messages: vec![],
            notes: vec![],
            unfinished: vec![],
            auto_wrap,
            current_box: None,
            last_created: None,
            last_destroyed: None,
            acc_title: String::new(),
            acc_description: String::new(),
            diagram_title: String::new(),
        }
    }

    /// `Diagram.fromText` for a sequence diagram, in either syntax
    /// (`sequenceDiagram` or ZenUML).
    pub(crate) fn from_input(input: &str, title: Option<&str>, config: std::sync::Arc<Value>) -> Result<Self, crate::diagnostics::ParseFailure> {
        let mut db = Self::new(config);
        let title = title.filter(|t| !t.is_empty());
        if crate::config::detect_type(input) == Some("zenuml") {
            if let Some(title) = title {
                db.set_diagram_title(&super::zenuml::decoded(title))?;
            }
            super::zenuml::parse(input, &mut db)?;
        } else {
            if let Some(title) = title {
                db.set_diagram_title(title)?;
            }
            super::parser::parse(input, &mut db)?;
        }
        db.drop_unknown_activations();
        Ok(db)
    }

    /// Mermaid 13 leaves out an `activate`/`deactivate` of a participant
    /// nothing declares, with a warning (12.4.1's renderer failed on it).
    /// The create/destroy indices move with the messages after it.
    fn drop_unknown_activations(&mut self) {
        let unknown = |db: &Self, m: &Message| {
            matches!(m.kind, LineType::ActiveStart | LineType::ActiveEnd) && m.from.as_deref().is_some_and(|a| db.actor(a).is_none())
        };
        let dropped: Vec<usize> = (0..self.messages.len()).filter(|&i| unknown(self, &self.messages[i])).collect();
        if dropped.is_empty() {
            return;
        }
        let mut names: Vec<&str> = dropped.iter().filter_map(|&i| self.messages[i].from.as_deref()).collect();
        names.sort_unstable();
        names.dedup();
        crate::engine::warn(
            crate::engine::WarningKind::UnknownTarget,
            format!("left out the activations of undeclared sequence participants: {}", names.join(", ")),
        );
        let shift = |index: usize| index - dropped.iter().filter(|&&d| d < index).count();
        for (_, index) in self.created_actors.iter_mut().chain(self.destroyed_actors.iter_mut()) {
            *index = shift(*index);
        }
        let mut i = 0;
        self.messages.retain(|_| {
            i += 1;
            !dropped.contains(&(i - 1))
        });
    }

    /// The title as written: the renderer reads its markup and character
    /// references when it draws it.
    pub(super) fn set_diagram_title(&mut self, text: &str) -> Res<()> {
        self.diagram_title = text.to_owned();
        Ok(())
    }

    pub(super) fn set_acc_title(&mut self, text: &str) -> Res<()> {
        self.acc_title = crate::parse::common::acc_title(text);
        Ok(())
    }

    pub(super) fn set_acc_description(&mut self, text: &str) -> Res<()> {
        self.acc_description = crate::parse::common::acc_description(text);
        Ok(())
    }

    /// `autoWrap()`: `setWrap`'s value, else `sequence.wrap ?? false`.
    pub(crate) fn auto_wrap(&self) -> bool {
        self.auto_wrap
    }

    pub(crate) fn actor(&self, id: &str) -> Option<&Actor> {
        self.actors.iter().find(|(k, _)| k == id).map(|(_, a)| a)
    }

    fn actor_mut(&mut self, id: &str) -> Option<&mut Actor> {
        self.actors.iter_mut().find(|(k, _)| k == id).map(|(_, a)| a)
    }

    /// `addBox({text, color, wrap})`.
    fn add_box(&mut self, data: &BoxData) {
        let wrap = data.wrap.unwrap_or_else(|| self.auto_wrap());
        self.boxes.push(SeqBox {
            name: data.text.clone(),
            wrap,
            fill: data.color.clone(),
            actor_keys: vec![],
        });
        self.current_box = Some(self.boxes.len() - 1);
    }

    /// `addActor(id, name, description, type, metadata)`.
    fn add_actor(&mut self, id: &str, name: &str, description: Option<&Text>, kind: Option<&str>, metadata: Option<&str>) -> Res<()> {
        let mut assigned_box = self.current_box;
        let mut doc = Value::Null;
        if let Some(metadata) = metadata {
            let yaml = if !metadata.contains('\n') {
                format!("{{\n{metadata}\n}}")
            } else {
                format!("{metadata}\n")
            };
            doc = crate::parse::load_yaml(&yaml)?;
        }
        // `type = doc?.type ?? type`.
        let mut kind = match doc.get("type") {
            Some(t) if !t.is_null() => t.clone(),
            _ => kind.map_or(Value::Null, Value::from),
        };
        let mut description = description.cloned();
        // A non-text alias fails upstream later on (`t.match is not a
        // function`); a number is drawn as its string.
        let alias = match doc.get("alias").filter(|a| crate::config::js::truthy(a)) {
            None => None,
            Some(Value::String(a)) => Some(a.clone()),
            Some(a @ Value::Number(_)) => {
                crate::parse::warn_non_text(&format!("participant alias {}", crate::config::js::string(a)));
                Some(crate::config::js::string(a))
            }
            // Mermaid 13 ignores an alias that is not text (12.4.1 failed).
            Some(a) => {
                crate::engine::warn(
                    crate::engine::WarningKind::NonTextValue,
                    format!("the sequence participant alias {a} is not text; it is ignored"),
                );
                None
            }
        };
        // An alias in the metadata when no other description is given.
        if let Some(alias) = alias
            && description.as_ref().is_none_or(|d| d.text == name)
        {
            let wrap = description.and_then(|d| d.wrap);
            description = Some(Text { text: alias, wrap });
        }
        if let Some(index) = self.actors.iter().position(|(k, _)| k == id) {
            let old = &mut self.actors[index].1;
            if let (Some(current), Some(old_box)) = (self.current_box, old.seq_box)
                && current != old_box
            {
                return Err(format!(
                    "A same participant should only be defined in one Box: {} can't be in '{}' and in '{}' at the same time.",
                    old.name,
                    self.boxes[old_box].name.as_deref().unwrap_or("undefined"),
                    self.boxes[current].name.as_deref().unwrap_or("undefined"),
                ));
            }
            assigned_box = old.seq_box.or(self.current_box);
            old.seq_box = assigned_box;
            if name == old.name && description.is_none() {
                return Ok(());
            }
        }
        // `description?.text == null`, `type == null`: the name (without a
        // `wrap`).
        let description = match description {
            Some(d) if !kind.is_null() => d,
            _ => Text {
                text: name.to_owned(),
                wrap: None,
            },
        };
        let text = description.text;
        let wrap = description.wrap.unwrap_or_else(|| self.auto_wrap());
        if kind.is_null() {
            kind = Value::from("participant");
        }
        let kind = match kind {
            Value::String(s) => s,
            // Mermaid draws an unknown (numeric) type as a participant, as
            // it does an unknown name (probed).
            Value::Number(_) => crate::config::js::string(&kind),
            other => return Err(format!("participant type {other} is not text")),
        };
        let actor = Actor {
            seq_box: assigned_box,
            name: name.to_owned(),
            description: text,
            wrap,
            prev_actor: self.prev_actor.clone(),
            next_actor: None,
            links: Links::default(),
            properties: Map::new(),
            kind,
        };
        // `actors.set(id, …)` keeps an existing key's position.
        match self.actors.iter().position(|(k, _)| k == id) {
            Some(i) => self.actors[i].1 = actor,
            None => self.actors.push((id.to_owned(), actor)),
        }
        if let Some(prev) = self.prev_actor.clone()
            && let Some(p) = self.actor_mut(&prev)
        {
            p.next_actor = Some(id.to_owned());
        }
        if let Some(b) = self.current_box {
            self.boxes[b].actor_keys.push(id.to_owned());
        }
        self.prev_actor = Some(id.to_owned());
        Ok(())
    }

    /// `activationCount(part)`.
    fn activation_count(&self, part: &str) -> i64 {
        if part.is_empty() {
            return 0;
        }
        let mut count = 0;
        for m in &self.messages {
            if m.kind == LineType::ActiveStart && m.from.as_deref() == Some(part) {
                count += 1;
            }
            if m.kind == LineType::ActiveEnd && m.from.as_deref() == Some(part) {
                count -= 1;
            }
        }
        count
    }

    /// `addSignal(from, to, message, type, activate, centralConnection)`.
    fn add_signal(
        &mut self,
        from: Option<String>,
        to: Option<String>,
        message: Option<&Text>,
        kind: LineType,
        activate: bool,
        central: i64,
    ) -> Res<()> {
        if kind == LineType::ActiveEnd {
            let part = from.clone().unwrap_or_default();
            if self.activation_count(&part) < 1 {
                return Err(format!(
                    "Trying to inactivate an inactive participant ({})",
                    from.as_deref().unwrap_or("undefined")
                ));
            }
        }
        let text = message.map(|m| m.text.clone()).unwrap_or_default();
        let wrap = message.and_then(|m| m.wrap).unwrap_or_else(|| self.auto_wrap());
        self.messages.push(Message {
            id: self.messages.len().to_string(),
            from,
            to,
            message: MessageText::Text(text),
            wrap,
            kind,
            activate,
            central_connection: central,
            placement: None,
        });
        Ok(())
    }

    /// `addNote(actor, placement, message)`.
    fn add_note(&mut self, actors: &NoteActors, placement: Placement, message: &Text) -> Res<()> {
        let text = message.text.clone();
        let wrap = message.wrap.unwrap_or_else(|| self.auto_wrap());
        let placement = Some(placement as i64);
        // The note's `actor`: the key, or the pair `over` names.
        let (actor, from, to) = match actors {
            NoteActors::Beside(a) => (Value::from(a.as_str()), a, a),
            NoteActors::Over(a, b) => (serde_json::json!([a, b]), a, b),
        };
        self.notes.push(Note {
            actor,
            placement,
            message: text.clone(),
            wrap,
        });
        // `[].concat(actor, actor)`: the first two.
        self.messages.push(Message {
            id: self.messages.len().to_string(),
            from: Some(from.clone()),
            to: Some(to.clone()),
            message: MessageText::Text(text),
            wrap,
            kind: LineType::Note,
            activate: false,
            central_connection: 0,
            placement,
        });
        Ok(())
    }

    /// `JSON.parse` of a statement's sanitized text: links and properties
    /// merge into the actor (a parse failure is only logged).
    fn merge_json(&mut self, actor: &str, text: &str, links: bool) -> Res<()> {
        let mut sanitized = sanitize_text(text, &self.config)?;
        if links {
            sanitized = sanitized.replace("&equals;", "=").replace("&amp;", "&");
        }
        let Ok(parsed) = serde_json::from_str::<Value>(&sanitized) else {
            return Ok(());
        };
        // The value's `for … in` keys (Mermaid 13 as 12.4.1's merge): an
        // array merges by index, a string by character, other scalars
        // merge nothing (12.4.1 merged them the same; zonks failed).
        let entries = match parsed {
            // The same text again, in `JSON.parse`'s key order.
            Value::Object(_) => serde_json::from_str::<Links>(&sanitized).map_err(|e| e.to_string())?.0,
            Value::Array(items) => items.into_iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
            Value::String(text) => text
                .encode_utf16()
                .enumerate()
                .map(|(i, u)| (i.to_string(), Value::String(String::from_utf16_lossy(&[u]))))
                .collect(),
            _ => Vec::new(),
        };
        let a = self.actor_mut(actor).ok_or_else(|| format!("no actor {actor}"))?;
        for (k, v) in entries {
            // `actor.links[key] = links[key]` on a plain object.
            if !own_property(&k, &v)? {
                continue;
            }
            if links {
                a.links.insert(k, v);
            } else {
                a.properties.insert(k, v);
            }
        }
        Ok(())
    }

    /// `addALink(actorId, text)`: `label @ link`.
    fn add_a_link(&mut self, actor: &str, text: &str) -> Res<()> {
        let sanitized = sanitize_text(text, &self.config)?;
        // `indexOf('@')` on the text before the entity replacements.
        let units: Vec<u16> = sanitized.encode_utf16().collect();
        let sep = units.iter().position(|&u| u == u16::from(b'@'));
        let replaced = sanitized.replace("&equals;", "=").replace("&amp;", "&");
        let units: Vec<u16> = replaced.encode_utf16().collect();
        let len = units.len() as i64;
        // `slice(0, sep - 1)` and `slice(sep + 1)` with JS index rules.
        let sep = sep.map_or(-1, |s| s as i64);
        let clamp = |i: i64| -> usize { if i < 0 { (len + i).max(0) as usize } else { i.min(len) as usize } };
        let (a, b) = (clamp(0), clamp(sep - 1));
        let label = String::from_utf16_lossy(&units[a..b.max(a)]);
        let start = clamp(sep + 1);
        let link = String::from_utf16_lossy(&units[start..]);
        let label = label.trim_matches(js_space).to_owned();
        let link = link.trim_matches(js_space).to_owned();
        let a = self.actor_mut(actor).ok_or_else(|| format!("no actor {actor}"))?;
        // `links[label] = link` on `{}`: `__proto__` creates nothing.
        let link = Value::String(link);
        if own_property(&label, &link)? {
            a.links.insert(label, link);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
