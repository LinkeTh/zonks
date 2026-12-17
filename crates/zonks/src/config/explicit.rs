//! Which settings the user set explicitly for a render.
//!
//! zonks may use its own default where Mermaid's (tuned for Arial at
//! 16 px) does not fit its fonts ([`super::zonks_defaults`]), but a value the
//! user set keeps exactly Mermaid's meaning. [`Explicit`] tells the two
//! apart: it holds only what the user wrote, never the default
//! configuration, Mermaid's default merging or derived theme variables.

use serde_json::Value;
use std::sync::Arc;

/// The settings the user set for one render, as they reach its resolved
/// configuration: the session's `initialize` input (`Options::config`, the
/// CLI's `--config` and `--theme`, the WebAssembly render options' `config`),
/// then the render's front matter `config:` and `%%{init}%%`/`%%{wrap}%%`
/// directives, sanitized as `addDirective` does (keys outside Mermaid's
/// configuration, `__`/`proto` keys, `null` members and the site's `secure`
/// keys are dropped, so they are not explicit).
///
/// A setting is explicit when a layer holds a non-`null` value at its
/// dotted path (`kanban.sectionWidth`, `flowchart.wrappingWidth`); the
/// directive layer wins over the site one, as the resolved configuration's
/// merge does. Explicit means "written", whatever the value: the default
/// value itself, `0` or a value Mermaid's validation rejects are explicit,
/// and the renderer reads them along Mermaid's code path (its fallbacks
/// included). An object written without the key (`flowchart: {}`) does not
/// make the key explicit; a non-object at an object's place (`flowchart: 5`)
/// does not hide the other layer's keys (Mermaid's merge ignores it too).
#[derive(Clone, Debug, Default)]
pub(crate) struct Explicit {
    /// `initialize`'s options as `ConfigState` keeps them (`assign({},
    /// options)`: `null` members dropped, the legacy top-level `fontFamily`
    /// copied into `themeVariables`).
    site: Arc<Value>,
    /// The render's sanitized front matter and directive configuration.
    directive: Arc<Value>,
}

impl Explicit {
    pub(crate) fn new(site: Arc<Value>, directive: Arc<Value>) -> Self {
        Self { site, directive }
    }

    /// The value the user set at the dotted `path`, or `None` when no
    /// layer sets it (or sets it to `null`).
    pub(crate) fn get(&self, path: &str) -> Option<&Value> {
        [&*self.directive, &*self.site].into_iter().find_map(|layer| at(layer, path))
    }

    /// Whether the user set the dotted `path` ([`Explicit::get`]).
    pub(crate) fn contains(&self, path: &str) -> bool {
        self.get(path).is_some()
    }
}

/// The non-`null` value at the dotted `path` of `value`.
fn at<'v>(value: &'v Value, path: &str) -> Option<&'v Value> {
    path.split('.').try_fold(value, |v, key| v.as_object()?.get(key)).filter(|v| !v.is_null())
}

#[cfg(test)]
mod tests;
