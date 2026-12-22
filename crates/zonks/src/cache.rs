//! The caches of a reusable [`EngineSession`](crate::engine::EngineSession)
//! (tier 2 of the two cache tiers; constant data lives in process-wide
//! `LazyLock`s): shaped text runs, theme variables computed
//! with overrides and what the painters derive from them. They only
//! memoize: every key holds the full input of what it caches (a run's key
//! is its font and text: the session's font set is part of the input, so
//! [`set_fonts`](crate::engine::EngineSession::set_fonts) empties the
//! caches), so a render in a reused session equals a fresh session's, and
//! other changed settings need no invalidation.
//!
//! One byte budget covers all of them, counted over estimated entry sizes
//! (lengths plus [`ENTRY_OVERHEAD`] per entry; an estimate, not the
//! allocator's figure). An entry that would exceed it clears its own cache,
//! then all of them; an entry larger than the whole budget is not kept.
use crate::text::fonts::FaceKey;
use crate::text::measure::FontRun;
use crate::theme::classes::ClassDef;
use rustc_hash::FxHashMap;
use serde_json::Value;
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::hash::Hash;
use std::sync::Arc;

/// A process-wide memo keyed by `'static` text (tier 1): see [`per_text`].
pub(crate) type TextMemo<T> = std::sync::LazyLock<std::sync::RwLock<FxHashMap<(usize, usize), T>>>;

/// `compute(text)`, computed once per process and kept in `memo`. The text
/// is `'static`, so its address and length identify it.
pub(crate) fn per_text<T: Clone>(memo: &TextMemo<T>, text: &'static str, compute: impl FnOnce(&'static str) -> T) -> T {
    let key = (text.as_ptr() as usize, text.len());
    if let Some(value) = memo.read().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return value.clone();
    }
    let value = compute(text);
    memo.write().unwrap_or_else(|e| e.into_inner()).entry(key).or_insert(value).clone()
}

/// The byte budget of a session's caches unless set otherwise
/// ([`EngineSession::set_cache_budget`](crate::engine::EngineSession::set_cache_budget)).
pub const DEFAULT_CACHE_BUDGET: usize = 16 * 1024 * 1024;

/// The estimated bytes of an entry beyond its contents (map slot, key and
/// value headers).
pub(crate) const ENTRY_OVERHEAD: usize = 64;

/// A shaped text: the font's shaping inputs and the text.
pub(crate) type RunKey = (FaceKey, Cow<'static, str>);

/// A JSON value as a key that stands for its compact text: equal when the
/// texts are (same key order, numbers of the same spelling), hashed
/// without writing the text. The value is shared, not copied; its hash is
/// computed once, so a key kept with the value hashes in constant time.
#[derive(Clone, Debug)]
pub(crate) struct JsonText {
    pub(crate) value: Arc<Value>,
    hash: u64,
}

impl JsonText {
    pub(crate) fn new(value: Arc<Value>) -> Self {
        use std::hash::BuildHasher;
        let hash = rustc_hash::FxBuildHasher.hash_one(Text(&value));
        Self { value, hash }
    }
}

impl PartialEq for JsonText {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.value, &other.value) || (self.hash == other.hash && same_text(&self.value, &other.value))
    }
}

impl Eq for JsonText {}

impl Hash for JsonText {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash);
    }
}

/// A borrowed value hashed by its text ([`hash_text`]).
struct Text<'a>(&'a Value);

impl Hash for Text<'_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        hash_text(self.0, state);
    }
}

/// Whether `a` and `b` serialize to the same compact JSON text.
pub(crate) fn same_text(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Number(x), Value::Number(y)) => number_spelling(x) == number_spelling(y),
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_text(x, y)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().zip(y).all(|((kx, vx), (ky, vy))| kx == ky && same_text(vx, vy)),
        _ => false,
    }
}

/// What a number's text depends on: an integer's value, or a float's
/// bits (each float has its own shortest spelling, `1.0` not `1`).
fn number_spelling(n: &serde_json::Number) -> (u8, u64) {
    match (n.as_u64(), n.as_i64()) {
        (Some(u), _) => (0, u),
        (None, Some(i)) => (1, i.cast_unsigned()),
        _ => (2, n.as_f64().map_or(0, f64::to_bits)),
    }
}

/// A hash consistent with [`same_text`].
fn hash_text<H: std::hash::Hasher>(value: &Value, state: &mut H) {
    match value {
        Value::Null => state.write_u8(0),
        Value::Bool(b) => state.write_u8(1 + u8::from(*b)),
        Value::Number(n) => {
            state.write_u8(3);
            number_spelling(n).hash(state);
        }
        Value::String(s) => {
            state.write_u8(4);
            s.hash(state);
        }
        Value::Array(items) => {
            state.write_u8(5);
            state.write_usize(items.len());
            for item in items {
                hash_text(item, state);
            }
        }
        Value::Object(map) => {
            state.write_u8(6);
            state.write_usize(map.len());
            for (k, v) in map {
                k.hash(state);
                hash_text(v, state);
            }
        }
    }
}

/// A render's shared derived data ([`crate::config::Resolved::shared`]):
/// the render configuration, what it is (a family's name and its own
/// inputs as text), the class definitions and the render id.
pub(crate) type SharedKey = (JsonText, String, Vec<ClassDef>, String);

/// A value of [`Caches::shared`], of the type its key's kind names.
pub(crate) type SharedValue = Arc<dyn std::any::Any + Send + Sync>;

/// A theme with overrides: the theme name and the overrides (as JSON text).
pub(crate) type ThemeKey = (String, String);

/// One cache: its entries and their estimated bytes.
pub(crate) struct Memo<K, V> {
    map: RefCell<FxHashMap<K, V>>,
    bytes: Cell<usize>,
}

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Self {
            map: RefCell::default(),
            bytes: Cell::new(0),
        }
    }
}

impl<K, V> Memo<K, V> {
    fn clear(&self) -> usize {
        self.map.borrow_mut().clear();
        self.bytes.replace(0)
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.map.borrow().len()
    }
}

/// A session's caches under one byte budget.
pub(crate) struct Caches {
    budget: usize,
    used: Cell<usize>,
    pub(crate) runs: Memo<RunKey, Arc<[FontRun]>>,
    pub(crate) themes: Memo<ThemeKey, Value>,
    /// What the painters derive from the configuration once per render
    /// (their rules with the theme values filled in, and what they resolve
    /// of them).
    pub(crate) shared: Memo<SharedKey, SharedValue>,
}

impl Caches {
    pub(crate) fn new(budget: usize) -> Self {
        Self {
            budget,
            used: Cell::new(0),
            runs: Memo::default(),
            themes: Memo::default(),
            shared: Memo::default(),
        }
    }

    /// Lookup with borrowed text. Only a newly cached run owns its key.
    pub(crate) fn shaped(&self, face: FaceKey, text: &str) -> Option<Arc<[FontRun]>> {
        self.runs.map.borrow().get(&(face, Cow::Borrowed(text))).cloned()
    }

    /// Whether the budget keeps anything (0 keeps nothing).
    pub(crate) fn keeps(&self) -> bool {
        self.budget > 0
    }

    /// The estimated bytes held.
    pub(crate) fn used(&self) -> usize {
        self.used.get()
    }

    pub(crate) fn clear(&self) {
        self.runs.clear();
        self.themes.clear();
        self.shared.clear();
        self.used.set(0);
    }

    /// The value of `key` in `memo` (one of this session's caches), else
    /// `compute`'s, kept when it succeeds and fits the budget; `bytes`
    /// estimates the entry's contents.
    pub(crate) fn remember<K: Eq + Hash, V: Clone, E>(
        &self,
        memo: &Memo<K, V>,
        key: K,
        compute: impl FnOnce() -> Result<V, E>,
        bytes: impl FnOnce(&K, &V) -> usize,
    ) -> Result<V, E> {
        if let Some(value) = memo.map.borrow().get(&key) {
            return Ok(value.clone());
        }
        let value = compute()?;
        let size = bytes(&key, &value);
        self.insert(memo, || key, &value, size);
        Ok(value)
    }

    pub(crate) fn insert<K: Eq + Hash, V: Clone>(&self, memo: &Memo<K, V>, key: impl FnOnce() -> K, value: &V, bytes: usize) {
        let size = ENTRY_OVERHEAD.saturating_add(bytes);
        if size > self.budget {
            return;
        }
        let key = key();
        let over = |caches: &Self| caches.used.get().saturating_add(size) > caches.budget;
        if !memo.map.borrow().contains_key(&key) {
            if over(self) {
                self.used.set(self.used.get() - memo.clear());
            }
            if over(self) {
                self.clear();
            }
            memo.map.borrow_mut().insert(key, value.clone());
            memo.bytes.set(memo.bytes.get() + size);
            self.used.set(self.used.get() + size);
        }
    }
}

/// A JSON value's compact text as a cache key (what `Display` writes,
/// serialized straight into the buffer).
pub(crate) fn json_key(value: &Value) -> String {
    serde_json::to_string(value).expect("a JSON value serializes")
}

/// The estimated bytes of a JSON value: its strings and keys plus a fixed
/// size per node.
pub(crate) fn json_bytes(value: &Value) -> usize {
    const NODE: usize = 32;
    NODE + match value {
        Value::String(s) => s.len(),
        Value::Array(items) => items.iter().map(json_bytes).sum(),
        Value::Object(map) => map.iter().map(|(k, v)| k.len() + json_bytes(v)).sum(),
        Value::Null | Value::Bool(_) | Value::Number(_) => 0,
    }
}

#[cfg(test)]
mod tests;
