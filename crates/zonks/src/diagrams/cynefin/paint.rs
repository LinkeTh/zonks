//! Cynefin's rules (`diagrams/cynefin/styles.ts`) as code: each element
//! kind's paint from the typed theme ([`Theme`]), written by the painter
//! as attributes (Mermaid 13).
use crate::output::paint::{Paint, Value as V};
use crate::theme::stylesheet::filled_before;
use anyhow::{Context, Result};
use serde_json::Value;

/// The theme values of a render: `themeVariables.cynefin` over the
/// default theme's (`cleanAndMerge`, as `styles.ts` reads them; Neo and
/// Redux define no `cynefin` block), read by measurement and painting.
pub(super) struct Theme {
    /// The merged `cynefin` block.
    block: Value,
    /// The default theme's `cynefin` block.
    default: Value,
}

impl Theme {
    pub(super) fn of(cfg: &Value) -> Result<Self> {
        let default = crate::theme::variables("default", None)
            .context("default theme")?
            .map_err(anyhow::Error::msg)?;
        let mut merged = default.clone();
        if let Some(user) = cfg.get("themeVariables").filter(|v| !v.is_null()) {
            crate::config::merge::deep_merge(&mut merged, user);
        }
        Ok(Self {
            block: merged["cynefin"].clone(),
            default: default["cynefin"].clone(),
        })
    }

    /// The value `key` measurement reads: the configured one, else the
    /// default theme's.
    pub(super) fn get(&self, key: &str) -> Option<&Value> {
        self.block.get(key).filter(|v| !v.is_null()).or_else(|| self.default.get(key))
    }

    /// `${key}` in a rule: `String(t[key])`.
    fn text(&self, key: &str) -> String {
        crate::theme::vars::to_string(&self.block.get(key).cloned())
    }

    /// `t.key - 1` (a number).
    fn minus_one(&self, key: &str) -> String {
        zonks_num::number::to_string(crate::theme::vars::number(&self.block.get(key).cloned()) - 1.0)
    }

    /// `t.domainFontSize + 2` (a string concatenates).
    fn title_size(&self) -> String {
        match self.block.get("domainFontSize") {
            Some(Value::String(text)) => format!("{text}2"),
            value => zonks_num::number::to_string(crate::theme::vars::number(&value.cloned()) + 2.0),
        }
    }

    /// A rule's paint: its theme declarations (`property`, value,
    /// suffix), then its constant ones.
    fn rule(&self, themed: &[(&str, String, &str)], constant: &[(&str, &str)]) -> Result<Paint> {
        let mut paint = Paint::default();
        for (property, value, suffix) in themed {
            let value = filled_before(value, suffix).map_err(anyhow::Error::msg)?;
            paint = paint.over(&Paint::checked(&[(*property, value)]));
        }
        for (property, value) in constant {
            paint.set(property, V::new(value));
        }
        Ok(paint)
    }
}

/// Each element kind's paint, computed once per render.
pub(super) struct Paints {
    /// `.cynefinDomain{stroke:none;}`
    pub(super) domain: Paint,
    /// `.cynefinDomainLabel{font-size:${domainFontSize}px;font-weight:bold;fill:${labelColor};}`
    pub(super) domain_label: Paint,
    /// `.cynefinSubtitle{font-size:${itemMinusOne}px;fill:${textColor};font-style:italic;}`
    pub(super) subtitle: Paint,
    /// `.cynefinItem{fill-opacity:0.95;stroke:${boundaryColor};stroke-width:1;}`
    pub(super) item: Paint,
    /// `.cynefinItemText{font-size:${itemFontSize}px;fill:${textColor};}`
    pub(super) item_text: Paint,
    /// `.cynefinItemOverflow{fill-opacity:0.6;stroke:${boundaryColor};stroke-width:1;stroke-dasharray:3 2;}`
    pub(super) item_overflow: Paint,
    /// `.cynefinBoundary{stroke:${boundaryColor};stroke-width:${boundaryWidth};stroke-dasharray:6 3;}`
    pub(super) boundary: Paint,
    /// `.cynefinCliff{stroke:${cliffColor};stroke-width:${cliffWidth};}`
    pub(super) cliff: Paint,
    /// `.cynefinConfusion{stroke:${boundaryColor};stroke-width:1.5;stroke-dasharray:4 2;}`
    pub(super) confusion: Paint,
    /// `.cynefinArrowLine{stroke:${arrowColor};stroke-width:${arrowWidth};fill:none;}`
    pub(super) arrow_line: Paint,
    /// `.cynefinArrowHead{fill:${arrowColor};stroke:none;}`
    pub(super) arrow_head: Paint,
    /// `.cynefinArrowLabel{font-size:${itemMinusOne}px;fill:${textColor};}`
    pub(super) arrow_label: Paint,
    /// `.cynefinTitle{font-size:${titleSize}px;font-weight:bold;fill:${labelColor};}`
    pub(super) title: Paint,
}

impl Paints {
    pub(super) fn of(t: &Theme) -> Result<Self> {
        let text = |key: &str| t.text(key);
        let item_minus_one = t.minus_one("itemFontSize");
        Ok(Self {
            domain: t.rule(&[], &[("stroke", "none")])?,
            domain_label: t.rule(
                &[("font-size", text("domainFontSize"), "px"), ("fill", text("labelColor"), "")],
                &[("font-weight", "bold")],
            )?,
            subtitle: t.rule(
                &[("font-size", item_minus_one.clone(), "px"), ("fill", text("textColor"), "")],
                &[("font-style", "italic")],
            )?,
            item: t.rule(
                &[("stroke", text("boundaryColor"), "")],
                &[("fill-opacity", "0.95"), ("stroke-width", "1")],
            )?,
            item_text: t.rule(&[("font-size", text("itemFontSize"), "px"), ("fill", text("textColor"), "")], &[])?,
            item_overflow: t.rule(
                &[("stroke", text("boundaryColor"), "")],
                &[("fill-opacity", "0.6"), ("stroke-width", "1"), ("stroke-dasharray", "3 2")],
            )?,
            boundary: t.rule(
                &[("stroke", text("boundaryColor"), ""), ("stroke-width", text("boundaryWidth"), "")],
                &[("stroke-dasharray", "6 3")],
            )?,
            cliff: t.rule(&[("stroke", text("cliffColor"), ""), ("stroke-width", text("cliffWidth"), "")], &[])?,
            confusion: t.rule(
                &[("stroke", text("boundaryColor"), "")],
                &[("stroke-width", "1.5"), ("stroke-dasharray", "4 2")],
            )?,
            arrow_line: t.rule(
                &[("stroke", text("arrowColor"), ""), ("stroke-width", text("arrowWidth"), "")],
                &[("fill", "none")],
            )?,
            arrow_head: t.rule(&[("fill", text("arrowColor"), "")], &[("stroke", "none")])?,
            arrow_label: t.rule(&[("font-size", item_minus_one, "px"), ("fill", text("textColor"), "")], &[])?,
            title: t.rule(
                &[("font-size", t.title_size(), "px"), ("fill", text("labelColor"), "")],
                &[("font-weight", "bold")],
            )?,
        })
    }
}

#[cfg(test)]
mod tests;
