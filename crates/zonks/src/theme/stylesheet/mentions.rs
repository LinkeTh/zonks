//! What the selectors of a graph family's rules name ([`Mentions`]). A
//! label may carry `class` and `id` attributes; one a rule names would be
//! restyled in Mermaid, which the label layout does not follow, so the
//! measurement asks here. The rules themselves are written by the painters
//! (`graph/paint/style`); no stylesheet text is made for the question.
use super::families::{agentflow_slots, flowchart_slots, scale_sections};
use super::{Options, drop_shadow, options};
use crate::looks::LookTarget;
use crate::theme::classes::{ClassDef, class_declarations};
use crate::theme::vars::key as K;
use rustc_hash::FxHashSet;
use serde_json::Value;
use std::borrow::Cow;
use std::cell::OnceCell;

/// `styles.ts`'s classes, in every diagram.
const SHARED: &[&str] = &[
    "cluster",
    "cross",
    "edge-animation-fast",
    "edge-animation-slow",
    "edge-pattern-dashed",
    "edge-pattern-dotted",
    "edge-pattern-solid",
    "edge-thickness-invisible",
    "edge-thickness-normal",
    "edge-thickness-thick",
    "error-icon",
    "error-text",
    "icon",
    "icon-shape",
    "marker",
    "node",
    "outer-path",
    "solid-line",
    "state-start",
    "swimlane",
];

/// The classes of the edge labels' rules (and our boxes for Mermaid's HTML
/// ones), in every family but mindmap.
const EDGE_LABEL: &[&str] = &["edgeLabel", "label", "labelBkg", "labelP"];

/// `diagrams/flowchart/styles.ts` and `diagrams/agentflow/styles.ts`.
const FLOWCHART: &[&str] = &[
    "anchor",
    "arrowheadPath",
    "clickable",
    "cluster-label",
    "collapsed-indicator",
    "collapsed-separator",
    "edgePaths",
    "flowchart-link",
    "image-shape",
    "katex",
    "label-icon",
    "mermaidTooltip",
    "path",
    "root",
    "text",
];

/// `diagrams/class/styles.js`.
const CLASS: &[&str] = &[
    "aggregation",
    "box",
    "classGroup",
    "classLabel",
    "classTitle",
    "classTitleText",
    "clickable",
    "cluster-label",
    "composition",
    "dashed-line",
    "dependency",
    "divider",
    "dotted-line",
    "edgeTerminals",
    "extension",
    "label-icon",
    "lollipop",
    "nodeLabel",
    "noteLabel",
    "relation",
    "title",
];

/// `diagrams/er/styles.ts`.
const ER: &[&str] = &["cluster-label", "entityBox", "relationshipLabelBox", "relationshipLine"];

/// `diagrams/requirement/styles.js`.
const REQUIREMENT: &[&str] = &[
    "divider",
    "relationshipLabel",
    "relationshipLine",
    "req-title-line",
    "reqBox",
    "reqLabel",
    "reqLabelBox",
    "reqTitle",
];

/// `diagrams/state/styles.js`.
const STATE: &[&str] = &[
    "alt-composit",
    "basic",
    "box",
    "cluster-label",
    "composit",
    "divider",
    "end-state-inner",
    "fork-join",
    "inner",
    "nodeLabel",
    "note-edge",
    "outer",
    "state-end",
    "state-note",
    "state-title",
    "stateGroup",
    "stateLabel",
    "statediagram",
    "statediagram-cluster",
    "statediagram-cluster-alt",
    "statediagram-note",
    "statediagram-state",
    "statediagramTitleText",
    "title-state",
    "transition",
];

/// `diagrams/usecase/styles.ts`.
const USECASE: &[&str] = &[
    "actor-label",
    "boundary-body",
    "boundary-tab",
    "circle",
    "extension",
    "nodeLabel",
    "point",
    "relationship",
    "relationship-extend",
    "relationship-include",
    "relationship-label",
    "relationship-note",
    "system-boundary",
    "system-boundary-package-tab",
    "system-boundary-title",
    "usecase-actor",
    "usecase-actor-awesome",
    "usecase-actor-glyph",
    "usecase-actor-hollow",
    "usecase-actor-icon",
    "usecase-actor-shape",
    "usecase-business",
    "usecase-business-marker",
    "usecase-element",
    "usecase-json-cell",
    "usecase-json-key",
    "usecase-json-table",
    "usecase-json-title",
    "usecase-json-value",
    "usecase-label",
    "usecase-note",
    "usecase-stereotype",
];

/// `diagrams/mindmap/styles.ts`, besides its sections'.
const MINDMAP: &[&str] = &[
    "edge",
    "icon-container",
    "mindmap-node",
    "mindmap-node-label",
    "section-root",
    "text-inner-tspan",
];

/// The classes and ids the rules of one render name.
pub(crate) struct Mentions<'a> {
    graph_type: &'a str,
    config: &'a Value,
    classes: &'a [ClassDef],
    render_id: &'a str,
    /// Few labels carry a class or an id: found out for the first one.
    named: OnceCell<Named>,
}

/// What the rules name.
pub(super) struct Named {
    pub(super) classes: FxHashSet<Cow<'static, str>>,
    /// The SVG's own id as the selectors write it and the filters and the
    /// gradient the rules refer to, as CSS text (a render id may hold a
    /// `.` or a `:`).
    pub(super) references: String,
}

impl<'a> Mentions<'a> {
    /// The rules of the diagram type `graph_type` with the resolved
    /// configuration `config`, the class definitions `classes` and the
    /// render id `render_id`. Fails on the values no painter reads that
    /// the rules cannot be written with, the user's ([`super::user::check`]).
    pub(crate) fn new(config: &'a Value, graph_type: &'a str, classes: &'a [ClassDef], render_id: &'a str) -> Result<Self, String> {
        super::user::check(config, classes)?;
        Ok(Self {
            graph_type,
            config,
            classes,
            render_id,
            named: OnceCell::new(),
        })
    }

    /// No rules: every class and id is free.
    pub(crate) fn none() -> Self {
        Self {
            graph_type: "",
            config: &Value::Null,
            classes: &[],
            render_id: "",
            named: OnceCell::from(Named {
                classes: FxHashSet::default(),
                references: String::new(),
            }),
        }
    }

    /// Whether a rule names the class `name`.
    pub(crate) fn class(&self, name: &str) -> bool {
        let named = self.named();
        named.classes.contains(name) || mentions(&named.references, '.', name)
    }

    /// Whether a rule names the id `name`.
    pub(crate) fn id(&self, name: &str) -> bool {
        mentions(&self.named().references, '#', name)
    }

    pub(super) fn named(&self) -> &Named {
        self.named.get_or_init(|| {
            let o = options(self.config, self.graph_type, self.render_id);
            Named {
                classes: self.classes(&o),
                references: self.references(&o),
            }
        })
    }

    fn classes(&self, o: &Options) -> FxHashSet<Cow<'static, str>> {
        let family: &[&[&'static str]] = match self.graph_type {
            "flowchart-v2" | "flowchart-elk" | "swimlane" => &[EDGE_LABEL, FLOWCHART, &["flowchartTitleText"]],
            "agentflow" => &[EDGE_LABEL, FLOWCHART, &["agentflowTitleText", "flow-cluster"]],
            "classDiagram" => &[EDGE_LABEL, CLASS],
            "stateDiagram" => &[EDGE_LABEL, STATE],
            "er" => &[EDGE_LABEL, ER],
            "requirement" => &[EDGE_LABEL, REQUIREMENT],
            "usecase" => &[EDGE_LABEL, USECASE],
            "mindmap" => &[MINDMAP],
            _ => &[],
        };
        let mut out: FxHashSet<Cow<'static, str>> = SHARED.iter().chain(family.iter().copied().flatten()).map(|c| Cow::from(*c)).collect();
        // The palette slots' rules.
        match self.graph_type {
            "flowchart-v2" | "flowchart-elk" | "swimlane" if flowchart_slots(o).is_ok_and(|slots| !slots.is_empty()) => {
                out.extend(["collapsed-group", "swimlane-body", "swimlane-title"].map(Cow::from));
            }
            "agentflow" => {
                let kinds = agentflow_slots(o).unwrap_or_default().0;
                out.extend(kinds.iter().map(|(kind, _)| Cow::from(format!("af-kind-{kind}"))));
            }
            "mindmap" => {
                for i in scale_sections(o) {
                    let n = i as i64 - 1;
                    out.extend(["section", "node-icon", "section-edge", "edge-depth"].map(|name| Cow::from(format!("{name}-{n}"))));
                    out.insert("disabled".into());
                }
            }
            _ => {}
        }
        for rule in crate::looks::of(self.config).paint {
            match rule.target {
                LookTarget::NodeClass(class) => out.extend([Cow::from(class)]),
                LookTarget::NodeClasses(classes) => out.extend(classes.iter().map(|c| Cow::from(*c))),
                LookTarget::NodeTags(_) | LookTarget::ShadowFlood => {}
            }
        }
        // A class whose declarations are all left out has no rule.
        let user = class_declarations(self.classes).unwrap_or_default();
        out.extend(
            user.into_iter()
                .filter(|c| !c.shapes.is_empty() || !c.texts.is_empty())
                .map(|c| Cow::from(c.id)),
        );
        out
    }

    fn references(&self, o: &Options) -> String {
        let id = self.render_id;
        let mut out = format!("#{} ", crate::svg::common::css_identifier(id));
        if o.truthy(K::USE_GRADIENT) {
            out.push_str(&format!("url(#{id}-gradient) "));
        }
        if crate::looks::of(self.config).shadow.is_some() {
            out.push_str(&format!("#{id}-look-shadow "));
        }
        out.push_str(&drop_shadow(o, &format!("#{id}")).unwrap_or_default());
        out
    }
}

/// Whether the CSS text `css` has `{sigil}{name}` (a class or an id
/// selector naming `name`, or a reference to the id).
fn mentions(css: &str, sigil: char, name: &str) -> bool {
    let pattern = format!("{sigil}{name}");
    css.match_indices(&pattern).any(|(at, _)| {
        let after = css[at + pattern.len()..].chars().next();
        !after.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_' || c == '\\')
    })
}

#[cfg(test)]
mod tests;
