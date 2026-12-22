//! Ishikawa's rules (`diagrams/ishikawa/ishikawaStyles.ts`) as code: each
//! element kind's paint from the theme variables, written by the painter
//! as attributes (Mermaid 13). Every element but the root sits in the
//! `.ishikawa` group the rules are confined to.
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::{Paint, Value as V};
use crate::theme::stylesheet::variable;
use anyhow::Result;
use serde_json::Value;

/// A label's class (its `<text>`'s or, laid out with inline boxes, its
/// group's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Label {
    /// `ishikawa-head-label`.
    Head,
    /// `ishikawa-label cause`.
    Cause,
    /// `ishikawa-label align`.
    Align,
    /// `ishikawa-label up`.
    Up,
    /// `ishikawa-label down`.
    Down,
}

impl Label {
    pub(super) fn class(self) -> &'static str {
        match self {
            Self::Head => "ishikawa-head-label",
            Self::Cause => "ishikawa-label cause",
            Self::Align => "ishikawa-label align",
            Self::Up => "ishikawa-label up",
            Self::Down => "ishikawa-label down",
        }
    }
}

/// Each element kind's paint, computed once per render from the theme
/// variables (`lineColor`, `mainBkg`, `fontFamily`, `fontSize`,
/// `textColor`).
pub(super) struct Paints {
    /// `.ishikawa .ishikawa-spine,.ishikawa .ishikawa-branch,.ishikawa
    /// .ishikawa-sub-branch{stroke:${lineColor};stroke-width:2;fill:none;}`
    pub(super) bone: Paint,
    /// The bone rule, then `.ishikawa .ishikawa-sub-branch{stroke-width:1;}`.
    pub(super) sub_branch: Paint,
    /// `.ishikawa .ishikawa-arrow{fill:${lineColor};}`
    pub(super) arrow: Paint,
    /// `.ishikawa .ishikawa-head{fill:${mainBkg};stroke:${lineColor};stroke-width:2;}`
    pub(super) head: Paint,
    /// `.ishikawa .ishikawa-label-box{fill:${mainBkg};stroke:${lineColor};stroke-width:2;}`
    pub(super) label_box: Paint,
    /// `.ishikawa text{font-family:${fontFamily};font-size:${fontSize};fill:${textColor};}`:
    /// every `<text>`, a label writer's too.
    pub(super) text: Paint,
    /// `.ishikawa .ishikawa-head-label{font-weight:600;text-anchor:middle;dominant-baseline:middle;font-size:14px;}`
    head_label: Paint,
    /// `.ishikawa .ishikawa-label{text-anchor:end;}`
    label: Paint,
    /// `.ishikawa .ishikawa-label.cause{text-anchor:middle;dominant-baseline:middle;}`
    cause: Paint,
    /// `.ishikawa .ishikawa-label.align{text-anchor:end;dominant-baseline:middle;}`
    align: Paint,
    /// `.ishikawa .ishikawa-label.up{dominant-baseline:baseline;}`
    up: Paint,
    /// `.ishikawa .ishikawa-label.down{dominant-baseline:hanging;}`
    down: Paint,
}

impl Paints {
    pub(super) fn of(cfg: &Value) -> Result<Self> {
        let rule = |themed: &[(&str, &str)], constant: &[(&str, &str)]| -> Result<Paint> {
            let mut paint = Paint::default();
            for (property, name) in themed {
                let value = variable(cfg, name).map_err(anyhow::Error::msg)?;
                paint = paint.over(&Paint::checked(&[(*property, value)]));
            }
            for (property, value) in constant {
                paint.set(property, V::new(value));
            }
            Ok(paint)
        };
        let bone = rule(&[("stroke", "lineColor")], &[("stroke-width", "2"), ("fill", "none")])?;
        let sub_branch = bone.clone().over(&Paint::of(&[("stroke-width", "1")]));
        Ok(Self {
            bone,
            sub_branch,
            arrow: rule(&[("fill", "lineColor")], &[])?,
            head: rule(&[("fill", "mainBkg"), ("stroke", "lineColor")], &[("stroke-width", "2")])?,
            label_box: rule(&[("fill", "mainBkg"), ("stroke", "lineColor")], &[("stroke-width", "2")])?,
            text: rule(&[("font-family", "fontFamily"), ("font-size", "fontSize"), ("fill", "textColor")], &[])?,
            head_label: Paint::of(&[
                ("font-weight", "600"),
                ("text-anchor", "middle"),
                ("dominant-baseline", "middle"),
                ("font-size", "14px"),
            ]),
            label: Paint::of(&[("text-anchor", "end")]),
            cause: Paint::of(&[("text-anchor", "middle"), ("dominant-baseline", "middle")]),
            align: Paint::of(&[("text-anchor", "end"), ("dominant-baseline", "middle")]),
            up: Paint::of(&[("dominant-baseline", "baseline")]),
            down: Paint::of(&[("dominant-baseline", "hanging")]),
        })
    }

    /// The label rules a label of `kind` matches, in cascade order
    /// (specificity, then source order).
    pub(super) fn label(&self, kind: Label) -> Paint {
        match kind {
            Label::Head => self.head_label.clone(),
            Label::Cause => self.label.clone().over(&self.cause),
            Label::Align => self.label.clone().over(&self.align),
            Label::Up => self.label.clone().over(&self.up),
            Label::Down => self.label.clone().over(&self.down),
        }
    }

    /// A label's `<text>`: `.ishikawa text`, then its class's rules (more
    /// specific).
    pub(super) fn label_text(&self, kind: Label) -> Paint {
        self.text.clone().over(&self.label(kind))
    }

    /// A label writer's markup at `node` (a label with inline boxes): its
    /// `<text>`s painted as `.ishikawa text`, then nested `<svg>`s and
    /// inline styles as everywhere ([`crate::output::paint::label`]).
    pub(super) fn label_markup(&self, dom: &mut Dom, node: NodeId, svg: &Paint) {
        for n in dom.descendants(node) {
            if dom.tag(n) == Some("text") {
                self.text.write(dom, n, None);
            }
        }
        crate::output::paint::label(dom, node, svg);
    }
}

#[cfg(test)]
mod tests;
