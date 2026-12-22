//! The tree view's theme as painter-written attributes (Mermaid 13's SVG,
//! jdi #697): `diagrams/treeView/styles.ts`, each rule the paint of the
//! class it selects, written on each element as the painter draws it.
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::Paint;
use crate::theme::stylesheet::{Options, declared, nested_svg_paint};
use crate::theme::vars::Res;
use serde_json::{Value, json};

/// The theme values the tree view's rules fill in, and their paint per
/// element kind.
pub(super) struct Theme {
    /// `styles.ts`' `svg{…}` (an icon's `svg`).
    pub(super) nested_svg: Paint,
    /// The rules in stylesheet order, each for one class ([`Classes`]): an
    /// element's paint is every rule of a class it has, a later one over an
    /// earlier one (one class each, one specificity).
    rules: [Paint; 6],
    /// `labelColor` and `descriptionColor`.
    colors: [Option<String>; 2],
    /// The paint of each set of rule classes, once asked for.
    memo: std::cell::RefCell<[Option<Option<Paint>>; 64]>,
}

/// The classes the tree view's rules select, as bits in stylesheet order:
/// what the painter gives an element, with those of a node's own `class`.
#[derive(Clone, Copy)]
pub(super) struct Classes(u8);

impl Classes {
    pub(super) const LABEL: Self = Self(1);
    pub(super) const DIR: Self = Self(1 << 1);
    pub(super) const LINE: Self = Self(1 << 2);
    pub(super) const ICON: Self = Self(1 << 3);
    pub(super) const DESCRIPTION: Self = Self(1 << 4);
    pub(super) const HIGHLIGHT: Self = Self(1 << 5);
    const NAMES: [&str; 6] = [
        "treeView-node-label",
        "treeView-node-dir",
        "treeView-node-line",
        "treeView-node-icon",
        "treeView-node-description",
        "treeView-highlight-bg",
    ];

    /// A node label's classes: `treeView-node-label`, `treeView-node-dir`
    /// for a directory, and those of the node's own `class` (an annotation
    /// may name the tree view's classes).
    pub(super) fn label(dir: bool, own: Option<&str>) -> Self {
        let mut bits = Self::LABEL.0 | if dir { Self::DIR.0 } else { 0 };
        for class in own.into_iter().flat_map(|c| c.split(crate::parse::js_space)) {
            if let Some(i) = Self::NAMES.iter().position(|n| *n == class) {
                bits |= 1 << i;
            }
        }
        Self(bits)
    }
}

impl Theme {
    /// The values of the render configuration `config`, for the render
    /// id `id`.
    pub(super) fn new(config: &Value, id: &str) -> Res<Self> {
        let o = Options::of(config, id);
        // `cleanAndMerge(defaults, themeVariables.treeView)`.
        let mut options = json!({
            "labelFontSize": "16px",
            "labelColor": "black",
            "lineColor": "black",
            "iconColor": "#546e7a",
            "descriptionColor": "#6a9955",
            "highlightBg": "rgba(255, 193, 7, 0.15)",
            "highlightStroke": "#ffc107",
        });
        if let Some(own) = o.get(crate::theme::vars::Key::name("treeView")).filter(|v| !v.is_null()) {
            crate::config::merge::deep_merge(&mut options, &own);
        }
        let field = |name: &str| declared(&crate::theme::vars::to_string(&options.get(name).cloned()));
        // The size the renderer measures with (an invalid one is 16px).
        let size = declared(&crate::diagrams::px_size_css(options.get("labelFontSize"), 16.0))?;
        let rule = |declarations: &[(&str, &Option<String>)]| {
            let set: Vec<(&str, &str)> = declarations.iter().filter_map(|(n, v)| Some((*n, v.as_deref()?))).collect();
            Paint::checked(&set)
        };
        let (label, line, icon, description) = (field("labelColor")?, field("lineColor")?, field("iconColor")?, field("descriptionColor")?);
        let (bg, stroke) = (field("highlightBg")?, field("highlightStroke")?);
        let pre = Some("pre".to_owned());
        Ok(Self {
            nested_svg: nested_svg_paint(config)?,
            rules: [
                // `.treeView-node-label{font-size:${labelFontSize};fill:${labelColor};white-space:pre;}`
                rule(&[("font-size", &size), ("fill", &label), ("white-space", &pre)]),
                // `.treeView-node-dir{font-weight:bold;}`
                Paint::checked(&[("font-weight", "bold")]),
                // `.treeView-node-line{stroke:${lineColor};}`
                rule(&[("stroke", &line)]),
                // `.treeView-node-icon{color:${iconColor};}`
                rule(&[("color", &icon)]),
                // `.treeView-node-description{font-size:${labelFontSize};fill:${descriptionColor};font-style:italic;white-space:pre;}`
                rule(&[
                    ("font-size", &size),
                    ("fill", &description),
                    ("font-style", &Some("italic".to_owned())),
                    ("white-space", &pre),
                ]),
                // `.treeView-highlight-bg{fill:${highlightBg};stroke:${highlightStroke};stroke-width:1;}`
                rule(&[("fill", &bg), ("stroke", &stroke), ("stroke-width", &Some("1".to_owned()))]),
            ],
            colors: [label, description],
            memo: std::cell::RefCell::new([const { None }; 64]),
        })
    }

    /// The colour the rules of `classes` fill a text with.
    pub(super) fn text_color(&self, classes: Classes) -> Option<&str> {
        self.colors[usize::from(classes.0 & Classes::DESCRIPTION.0 != 0)].as_deref()
    }

    /// Writes the paint of the element `node`, which has the rule classes
    /// `classes`; one paint per set of classes.
    pub(super) fn write(&self, dom: &mut Dom, node: NodeId, classes: Classes) {
        let mut memo = self.memo.borrow_mut();
        let paint = memo[usize::from(classes.0)].get_or_insert_with(|| {
            self.rules
                .iter()
                .enumerate()
                .filter(|(i, _)| classes.0 & (1 << i) != 0)
                .fold(None, |paint: Option<Paint>, (_, rule)| {
                    Some(paint.map_or_else(|| rule.clone(), |p| p.over(rule)))
                })
        });
        if let Some(paint) = paint {
            paint.write(dom, node, None);
        }
    }
}
