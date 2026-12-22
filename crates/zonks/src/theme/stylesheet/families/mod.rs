//! The computed values of each diagram family's rules (Mermaid's
//! `getStyles` in `diagrams/<family>/styles.*`): its palette slots and label
//! backgrounds.
use super::Options;
use crate::theme::vars::Res;
use serde_json::Value;

mod agentflow;
pub(crate) mod architecture;
mod block;
pub(crate) mod c4;
mod class;
mod er;
mod flowchart;
pub(crate) mod git;
mod mindmap;
mod palette;
mod requirement;
mod state;
pub(crate) mod timeline;
mod usecase;

pub(in crate::theme::stylesheet) use agentflow::{Slots as AgentflowSlots, slots as agentflow_slots};
pub(in crate::theme::stylesheet) use block::slots as block_slots;
pub(in crate::theme::stylesheet) use class::slots as class_slots;
pub(in crate::theme::stylesheet) use er::{er_label, label_bkg as er_label_bkg, slots as er_slots};
pub(in crate::theme::stylesheet) use flowchart::{fade, slots as flowchart_slots};
pub(in crate::theme::stylesheet) use mindmap::limit as scale_sections;
pub(in crate::theme::stylesheet) use requirement::{label_bkg as requirement_label_bkg, slots as requirement_slots};
pub(in crate::theme::stylesheet) use state::slots as state_slots;
pub(in crate::theme::stylesheet) use usecase::slots as usecase_slots;

/// `cleanAndMerge(defaults, data)`: es-toolkit's `merge({}, defaults, data)`.
pub(crate) fn clean_and_merge(defaults: Option<&Value>, data: Option<&Value>) -> Value {
    let mut merged = Value::Object(serde_json::Map::new());
    crate::config::merge::deep_merge(&mut merged, defaults.unwrap_or(&Value::Null));
    if let Some(data) = data.filter(|v| !v.is_null()) {
        crate::config::merge::deep_merge(&mut merged, data);
    }
    merged
}

/// `cleanAndMerge(getThemeVariables(), getConfig().themeVariables)`: the
/// default theme's variables under the configuration's.
/// The families whose painters write the paint read their theme values so.
pub(crate) fn default_theme_under_config(config: &Value) -> Res<Value> {
    let default = crate::theme::variables("default", None).ok_or("default theme missing")??;
    Ok(clean_and_merge(Some(&default), config.get("themeVariables")))
}

/// `String(object[key])`.
pub(crate) fn field(object: &Value, key: &str) -> String {
    crate::theme::vars::to_string(&object.get(key).cloned())
}
