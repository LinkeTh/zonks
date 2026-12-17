//! Theme variables: the values Mermaid's theme classes compute, in
//! [`ThemeVars`] (known variables by typed [`Key`]), and the operations the theme code needs
//! (JavaScript's `||`, `??`, truthiness and `Number()` on those values, the
//! khroma colour functions).
//!
//! `V` is a variable's value; `None` is an unset (`undefined`) variable, which
//! the JSON output omits.
use super::khroma;
use serde_json::{Map, Value};

pub(crate) type Res<T> = Result<T, String>;
pub(crate) type V = Option<Value>;

pub(crate) mod key;

/// A theme variable's name: one of the variables Mermaid's themes and
/// stylesheets name (`key::*`, a fixed slot of [`ThemeVars`]), or any other
/// name (indexed families such as `cScale{i}`, unknown user keys).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Key(Slot);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Slot {
    Known(u16),
    Other(Box<str>),
}

impl Key {
    const fn known(index: u16) -> Self {
        Self(Slot::Known(index))
    }
    /// The variable's name.
    pub(crate) fn as_str(&self) -> &str {
        match &self.0 {
            Slot::Known(index) => key::NAMES[*index as usize],
            Slot::Other(name) => name,
        }
    }
    /// The variable named `name` (a known slot when the name is one).
    pub(crate) fn name(name: &str) -> Self {
        match key::NAMES.binary_search(&name) {
            Ok(index) => Self(Slot::Known(index as u16)),
            Err(_) => Self(Slot::Other(name.into())),
        }
    }
}

/// The variables of one theme: Mermaid's known variables in fixed slots,
/// every other name in a map. A value is a JavaScript value (`V`): user
/// overrides may set any JSON value, and the themes compute on them as
/// JavaScript does.
#[derive(Debug, Clone)]
pub(crate) struct ThemeVars {
    known: Vec<V>,
    other: Map<String, Value>,
}

impl Default for ThemeVars {
    fn default() -> Self {
        Self {
            known: vec![None; key::NAMES.len()],
            other: Map::new(),
        }
    }
}

impl ThemeVars {
    /// The variables of a JSON object (its keys as names).
    pub(crate) fn from_json(map: &Map<String, Value>) -> Self {
        let mut vars = Self::default();
        for (name, value) in map {
            vars.set(Key::name(name), Some(value.clone()));
        }
        vars
    }
    pub(crate) fn get(&self, key: Key) -> V {
        match key.0 {
            Slot::Known(index) => self.known[index as usize].clone(),
            Slot::Other(name) => self.other.get(&*name).cloned(),
        }
    }
    pub(crate) fn set(&mut self, key: Key, value: V) {
        match (key.0, value) {
            (Slot::Known(index), value) => self.known[index as usize] = value,
            (Slot::Other(name), Some(value)) => {
                self.other.insert(name.into(), value);
            }
            (Slot::Other(name), None) => {
                self.other.remove(&*name);
            }
        }
    }
    pub(crate) fn truthy(&self, key: Key) -> bool {
        truthy(&self.get(key))
    }
    /// `this[key] = this[key] || value`.
    pub(crate) fn or(&mut self, key: Key, value: V) {
        if !self.truthy(key.clone()) {
            self.set(key, value);
        }
    }
    /// `this[key] = this[key] || value()`, the fallback evaluated only when needed.
    pub(crate) fn or_with(&mut self, key: Key, value: impl FnOnce(&Self) -> Res<V>) -> Res<()> {
        if !self.truthy(key.clone()) {
            let value = value(self)?;
            self.set(key, value);
        }
        Ok(())
    }
    /// `this[key] = this[key] ?? value`.
    pub(crate) fn nullish(&mut self, key: Key, value: V) {
        if is_nullish(&self.get(key.clone())) {
            self.set(key, value);
        }
    }
    /// `this[key] = this[key] ?? value()`.
    pub(crate) fn nullish_with(&mut self, key: Key, value: impl FnOnce(&Self) -> Res<V>) -> Res<()> {
        if is_nullish(&self.get(key.clone())) {
            let value = value(self)?;
            self.set(key, value);
        }
        Ok(())
    }
    /// The set variables' names.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        let known = self
            .known
            .iter()
            .zip(key::NAMES)
            .filter(|(value, _)| value.is_some())
            .map(|(_, name)| name);
        known.chain(self.other.keys().map(String::as_str))
    }
    /// The set variables.
    pub(crate) fn keys(&self) -> Vec<Key> {
        self.names().map(Key::name).collect()
    }
    /// The variables as a JSON object (unset ones omitted).
    pub(crate) fn into_json(self) -> Value {
        let mut map = self.other;
        for (value, name) in self.known.into_iter().zip(key::NAMES) {
            if let Some(value) = value {
                map.insert(name.to_owned(), value);
            }
        }
        Value::Object(map)
    }
}

pub(crate) fn s(text: &str) -> V {
    Some(Value::String(text.to_owned()))
}
/// A number as JSON keeps it: integral values as integers, non-finite ones as `null`.
pub(crate) fn n(number: f64) -> V {
    Some(if !number.is_finite() {
        Value::Null
    } else if number.fract() == 0.0 && number.abs() < 9.0e15 {
        Value::from(number as i64)
    } else {
        Value::from(number)
    })
}
pub(crate) fn b(value: bool) -> V {
    Some(Value::Bool(value))
}

pub(crate) fn truthy(value: &V) -> bool {
    crate::config::js::truthy_opt(value.as_ref())
}
fn is_nullish(value: &V) -> bool {
    matches!(value, None | Some(Value::Null))
}

/// `a || b`.
pub(crate) fn or(a: V, b: V) -> V {
    if truthy(&a) { a } else { b }
}
/// `a || b()`.
pub(crate) fn or_with(a: V, b: impl FnOnce() -> Res<V>) -> Res<V> {
    if truthy(&a) { Ok(a) } else { b() }
}

/// `a ?? b`.
pub(crate) fn nullish(a: V, b: V) -> V {
    if is_nullish(&a) { b } else { a }
}

/// `String(value)` as a template literal interpolates it.
pub(crate) fn to_string(value: &V) -> String {
    crate::config::js::string_opt(value.as_ref())
}

/// `Number(value)`, strings trimmed with Rust's `str::trim` (see
/// `config::js::number_unicode_trim`).
pub(crate) fn number(value: &V) -> f64 {
    value.as_ref().map_or(f64::NAN, crate::config::js::number_unicode_trim)
}

/// `a === b` for the primitive values the themes compare.
pub(crate) fn strict_eq(a: &V, b: &V) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(Value::Array(_) | Value::Object(_)), _) => false,
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// `value?.name`.
pub(crate) fn member(value: &V, name: &str) -> V {
    match value {
        Some(Value::Object(map)) => map.get(name).cloned(),
        _ => None,
    }
}
/// `value.length` of an array or string (`NaN` otherwise).
pub(crate) fn length(value: &V) -> f64 {
    match value {
        Some(Value::Array(items)) => items.len() as f64,
        Some(Value::String(s)) => s.encode_utf16().count() as f64,
        _ => f64::NAN,
    }
}
/// `value[index]` of an array (`undefined` otherwise).
pub(crate) fn index(value: &V, index: f64) -> V {
    let Some(Value::Array(items)) = value else {
        return None;
    };
    if index.fract() != 0.0 || index < 0.0 {
        return None;
    }
    items.get(index as usize).cloned()
}

/// An object literal; `undefined` properties are left out.
pub(crate) fn object<const N: usize>(entries: [(&str, V); N]) -> V {
    Some(Value::Object(
        entries.into_iter().filter_map(|(k, v)| v.map(|v| (k.to_owned(), v))).collect(),
    ))
}
/// An array literal (`undefined` items become `null`, as JSON writes them).
pub(crate) fn array(items: Vec<V>) -> V {
    Some(Value::Array(items.into_iter().map(|v| v.unwrap_or(Value::Null)).collect()))
}
/// The items `forEach` visits.
pub(crate) fn items(value: &V) -> Vec<V> {
    match value {
        Some(Value::Array(items)) => items.iter().cloned().map(Some).collect(),
        _ => vec![],
    }
}

/// The indices `for (let i = 0; i < limit; i++)` visits.
pub(crate) fn upto(limit: f64) -> std::ops::Range<usize> {
    let mut end = 0usize;
    while (end as f64) < limit {
        end += 1;
    }
    0..end
}

fn color(value: &V) -> Res<&str> {
    match value {
        Some(Value::String(s)) => Ok(s),
        other => Err(format!("unsupported color value {}", to_string(other))),
    }
}
pub(crate) fn adjust(value: &V, channels: &[(char, f64)]) -> Res<V> {
    Ok(s(&khroma::adjust(color(value)?, channels)?))
}
pub(crate) fn darken(value: &V, amount: f64) -> Res<V> {
    Ok(s(&khroma::darken(color(value)?, amount)?))
}
pub(crate) fn lighten(value: &V, amount: f64) -> Res<V> {
    Ok(s(&khroma::lighten(color(value)?, amount)?))
}
pub(crate) fn invert(value: &V, weight: f64) -> Res<V> {
    Ok(s(&khroma::invert(color(value)?, weight)?))
}
pub(crate) fn is_dark(value: &V) -> Res<bool> {
    khroma::is_dark(color(value)?)
}
/// `color` mixed into `base` at `weight` (0: `base`, 1: `color`), per RGB
/// channel, as `#rrggbb`.
pub(crate) fn mix(base: &V, color: &V, weight: f64) -> Res<V> {
    let (base, color) = (self::color(base)?, self::color(color)?);
    let mut hex = String::from("#");
    for name in ["r", "g", "b"] {
        let (a, b) = (khroma::channel(base, name)?, khroma::channel(color, name)?);
        let value = (a + (b - a) * weight).round().clamp(0.0, 255.0);
        hex.push_str(&format!("{:02x}", value as u8));
    }
    Ok(s(&hex))
}
pub(crate) fn rgba_numbers(r: f64, g: f64, b: f64, a: f64) -> V {
    s(&khroma::rgba_numbers(r, g, b, a))
}
/// `theme-helpers.js` `mkBorder(col, darkMode)`.
pub(crate) fn mk_border(value: &V, dark: bool) -> Res<V> {
    adjust(value, &[('s', -40.0), ('l', if dark { 10.0 } else { -10.0 })])
}

#[cfg(test)]
mod tests {
    use super::{Key, key};

    /// `Key::name` binary-searches `NAMES`: it must be sorted and unique.
    #[test]
    fn known_names_are_sorted_and_unique() {
        assert!(key::NAMES.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(Key::name("xyChart"), key::XY_CHART);
        assert_eq!(Key::name("cScale999"), Key(super::Slot::Other("cScale999".into())));
    }
}
