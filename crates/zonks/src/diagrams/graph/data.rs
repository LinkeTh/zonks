//! The layout data the unified renderer receives (`data4Layout`): nodes,
//! edges and the layout settings, with the per-family node data.
use crate::config::js;
use serde_json::{Map, Value};

type Res<T> = Result<T, String>;

/// A member or method of a class box (`ClassMember`).
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct ClassMember {
    pub(crate) id: String,
    /// `method` or `attribute`.
    pub(crate) member_type: &'static str,
    pub(crate) visibility: String,
    pub(crate) classifier: String,
    pub(crate) text: String,
    /// Methods only.
    pub(crate) parameters: Option<String>,
    pub(crate) return_type: Option<String>,
}

impl ClassMember {
    /// `parseClassifier()`: the label style of the classifier.
    pub(crate) fn classifier_style(&self) -> &'static str {
        match self.classifier.as_str() {
            "*" => "font-style:italic;",
            "$" => "text-decoration:underline;",
            _ => "",
        }
    }
}

/// The class fields of a `classBox` node (`ClassNode`).
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct ClassBox {
    /// The display name (`text`, with generics as `&lt;…&gt;`).
    pub(crate) text: String,
    pub(crate) members: Vec<ClassMember>,
    pub(crate) methods: Vec<ClassMember>,
    pub(crate) annotations: Vec<String>,
    /// `styles` (from `style` and `classDef` statements).
    pub(crate) styles: Vec<String>,
    /// The namespace (`parent`, set by `addClassesToNamespace`).
    pub(crate) parent: Option<String>,
    pub(crate) have_callback: Option<bool>,
}

/// An ER entity attribute (`Attribute`).
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct ErAttribute {
    pub(crate) kind: String,
    pub(crate) name: String,
    pub(crate) keys: Vec<String>,
    pub(crate) comment: String,
}

/// The entity fields of an `erBox` node (`EntityNode`).
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct ErBox {
    pub(crate) attributes: Vec<ErAttribute>,
    pub(crate) alias: String,
}

/// The fields of a `requirementBox` node: a requirement or an element.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RequirementBox {
    Requirement {
        kind: String,
        id: String,
        text: String,
        risk: String,
        verify_method: String,
    },
    Element {
        kind: String,
        doc_ref: String,
    },
}

impl LayoutNode {
    /// `padding` as a number (a numeric string reads as its number), or
    /// `default` when unset or invalid (a warning when invalid).
    pub(crate) fn padding(&self, default: f64) -> f64 {
        crate::config::number_at(Some(&self.padding), default, Some("padding"))
    }
}

/// A node of the layout data (`getData().nodes[i]`); `None` fields are
/// `undefined` in the original.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct LayoutNode {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) label_type: String,
    pub(crate) parent_id: Option<String>,
    /// `flowchart.padding || 8` for vertices, `8` for subgraphs.
    pub(crate) padding: Value,
    pub(crate) css_styles: Option<Vec<String>>,
    pub(crate) css_compiled_styles: Vec<String>,
    pub(crate) css_classes: String,
    pub(crate) dir: Option<String>,
    pub(crate) dom_id: Option<String>,
    pub(crate) look: Option<Value>,
    pub(crate) link: Option<String>,
    pub(crate) link_target: Option<String>,
    pub(crate) tooltip: Option<String>,
    pub(crate) icon: Option<String>,
    pub(crate) pos: Option<String>,
    pub(crate) img: Option<String>,
    pub(crate) asset_width: Option<f64>,
    pub(crate) asset_height: Option<f64>,
    pub(crate) constraint: Option<String>,
    pub(crate) is_group: bool,
    pub(crate) shape: String,
    pub(crate) min_width: Option<Value>,
    pub(crate) color_index: Option<usize>,
    pub(crate) metadata: Option<Map<String, Value>>,
    /// `placementId`: the authored id `grid.placements` names the node by
    /// where the node's id is generated (ER entities, mindmap nodes).
    pub(crate) placement_id: Option<String>,
    /// Class diagram nodes (`shape: classBox`).
    pub(crate) class_box: Option<ClassBox>,
    /// `rx`/`ry` (state diagram states: `insertNode` turns `rect` into
    /// `roundedRect`).
    pub(crate) rx: Option<f64>,
    pub(crate) ry: Option<f64>,
    /// `centerLabel` (state diagrams).
    pub(crate) center_label: bool,
    /// A note's `position` (`left of`, `right of`).
    pub(crate) position: Option<String>,
    /// `wrappingWidth` (state diagrams: `state.wrappingWidth`).
    pub(crate) wrapping_width: Option<Value>,
    /// The further descriptions of a `rectWithTitle` state.
    pub(crate) description: Option<Vec<String>>,
    /// ER diagram entities (`shape: erBox`).
    pub(crate) er_box: Option<ErBox>,
    /// Requirement diagram nodes (`shape: requirementBox`).
    pub(crate) requirement_box: Option<RequirementBox>,
    /// A mindmap node's `type` (`defaultMindmapNode`'s `node-<type>`).
    pub(crate) node_type: Option<u8>,
    /// Use-case diagram nodes.
    pub(crate) usecase: Option<Box<UsecaseFields>>,
    /// Block diagram nodes (`getNodeFromBlock`): sizes the layout set.
    pub(crate) preset: Option<Box<Preset>>,
    /// C4 elements (`buildC4Node`): the stacked `c4LabelHelper` label.
    pub(crate) c4: Option<Box<C4Node>>,
    /// Embedded diagram blocks (shape `embed`): the diagram or the folded
    /// block's type ([`super::embed`]).
    pub(crate) embed: Option<Box<super::embed::EmbedNode>>,
}

/// A C4 element's label sections and the stylesheet's `.label` font for
/// its type (`<type>FontFamily`, size and weight).
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct C4Node {
    pub(crate) stereotype: String,
    pub(crate) description: Vec<String>,
    pub(crate) font_family: String,
    pub(crate) font_size: f64,
    pub(crate) font_weight: u16,
    /// `config.c4.wrap ?? true`.
    pub(crate) wrap: bool,
    /// The wrap width when zonks' default applies
    /// ([`crate::config::zonks_defaults::c4_wrap_width`]); `None` keeps
    /// Mermaid's `width − 2 × c4ShapePadding`.
    pub(crate) wrap_width: Option<f64>,
}

/// The block renderer's node fields (`getNodeFromBlock`).
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct Preset {
    /// `width` and `height` (`undefined` before the layout).
    pub(crate) width: Option<f64>,
    pub(crate) height: Option<f64>,
    pub(crate) positioned: bool,
    /// `wrappingWidth` (`Infinity` before the layout).
    pub(crate) wrapping: f64,
    /// `directions` (block arrows), as parsed.
    pub(crate) directions: Vec<String>,
    pub(crate) width_in_columns: i64,
    /// `getStylesFromArray(styles)`: `style` and `labelStyle` (composites
    /// and block arrows paint them).
    pub(crate) style: String,
    pub(crate) label_style: String,
}

/// The use-case fields of a node (`usecaseDb.getData`).
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct UsecaseFields {
    pub(crate) actor_type: Option<String>,
    /// The icon actor's `icon`.
    pub(crate) icon: Option<String>,
    pub(crate) business: bool,
    pub(crate) stereotype: Option<String>,
    pub(crate) note_target: Option<String>,
    /// `jsonRows`: key, accessible key and value.
    pub(crate) json_rows: Option<Vec<(String, String, String)>>,
    pub(crate) boundary_type: Option<String>,
    pub(crate) folded_stereotype: bool,
    /// The label font (family, pixel size, CSS weight) the stylesheet's custom
    /// properties give it.
    pub(crate) font: Option<(String, f64, u16)>,
    /// `annotateUsecaseElements`: `data-usecase-kind` and `aria-label`.
    pub(crate) kind: &'static str,
    pub(crate) accessible_name: String,
}

/// An edge of the layout data (`getData().edges[i]`).
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct LayoutEdge {
    pub(crate) id: String,
    pub(crate) is_user_defined_id: bool,
    pub(crate) start: String,
    pub(crate) end: String,
    pub(crate) kind: String,
    pub(crate) label: String,
    pub(crate) label_type: String,
    pub(crate) thickness: Option<String>,
    pub(crate) minlen: Option<f64>,
    pub(crate) classes: String,
    pub(crate) arrow_type_start: String,
    pub(crate) arrow_type_end: String,
    pub(crate) css_compiled_styles: Vec<String>,
    /// Both `labelStyle` and `style`.
    pub(crate) style: Vec<String>,
    pub(crate) pattern: Option<String>,
    pub(crate) look: Option<Value>,
    pub(crate) animate: Option<Value>,
    pub(crate) animation: Option<Value>,
    pub(crate) curve: Option<Value>,
    /// The edge label's `data-id` when it differs from `id` (block edges).
    pub(crate) label_data_id: Option<String>,
    /// `labelStyle` when it differs from `style` (class relations).
    pub(crate) label_style: Option<Vec<String>>,
    /// Terminal labels (`startLabelRight`, `endLabelLeft`; empty when
    /// absent).
    pub(crate) start_label_right: String,
    pub(crate) end_label_left: String,
    /// `label` is `undefined` (class relations without a title).
    pub(crate) label_undefined: bool,
    /// `arrowhead` (state diagrams).
    pub(crate) arrowhead: Option<String>,
    /// `style` is `undefined` (ER relationships): ELK's `buildEdgeData`
    /// gives such edges `computeStroke`'s default.
    pub(crate) style_undefined: bool,
    /// The label's font size from the family stylesheet (use cases:
    /// `.edgeLabel { font-size: 10px }`).
    pub(crate) label_font_size: Option<f64>,
    /// The HTML label's horizontal padding from the family stylesheet
    /// (use cases: `.labelBkg { padding: 0 2px }`).
    pub(crate) label_padding_x: f64,
}

/// `getData()` without `config` and `other`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LayoutData {
    pub(crate) nodes: Vec<LayoutNode>,
    pub(crate) edges: Vec<LayoutEdge>,
}

/// The fields the flowchart renderer (`flowRenderer-v3-unified.ts` `draw`)
/// adds to `data4Layout` before `render`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LayoutSettings {
    /// `diag.type`.
    pub(crate) diagram_type: String,
    /// `getRegisteredLayoutAlgorithm(layout)`.
    pub(crate) layout_algorithm: String,
    /// `conf?.nodeSpacing || 50`, kept as the configured JSON value, with
    /// the family's [`default_spacing`] in place of Mermaid's literal.
    pub(crate) node_spacing: Value,
    pub(crate) rank_spacing: Value,
    pub(crate) markers: &'static [&'static str],
    pub(crate) diagram_id: String,
}

/// `wouldCreateContainmentCycle` (Mermaid 12.4.1): whether `parent` is
/// `child` itself or one of its descendants under `parent_of`, so that
/// making it `child`'s parent would close a containment cycle.
pub(crate) fn would_create_containment_cycle<'m>(child: &str, parent: &'m str, parent_of: impl Fn(&str) -> Option<&'m str>) -> bool {
    let mut seen = std::collections::HashSet::new();
    let mut current = Some(parent);
    while let Some(c) = current.filter(|c| seen.insert(*c)) {
        if c == child {
            return true;
        }
        current = parent_of(c);
    }
    false
}

/// The layout of a diagram type whose configuration names none (neither
/// `initialize` nor the frontmatter or a directive sets `layout`), in place
/// of Mermaid's default configuration (`elk`; mindmaps: cose-bilkent). The
/// one place a family's default layout is decided.
pub(crate) fn default_layout(diagram_type: &str) -> Option<&'static str> {
    match diagram_type {
        "mindmap" => Some("tidy-tree"),
        "flowchart-v2" | "flowchart-elk" | "agentflow" | "er" | "requirement" | "usecase" | "classDiagram" | "stateDiagram" | "architecture"
        | "swimlane" => Some("zonks-flow"),
        _ => None,
    }
}

/// The layout of a `diagram_type` render whose configuration names
/// `layout` (empty when none): zonks-flow for the graph families, the
/// tidy tree for mindmaps. Mermaid's engines are aliases of it (`dagre`,
/// Mermaid 13's `layered`, `tree`, `compass`, `elk`, `elk.*`, `cose-bilkent`,
/// `swimlane`); any other name falls back to it, as Mermaid 13 falls back
/// to the family's default (with a warning, `engine::dispatch::layout_name_warning`). Only a mindmap
/// in zonks-flow fails: the engine does not lay out trees of that kind.
/// `grid` is Mermaid's grid (authored cells in zonks-flow), mindmaps
/// included.
pub(crate) fn layout_algorithm(diagram_type: &str, layout: &str) -> Result<&'static str, String> {
    match (diagram_type, layout) {
        (_, "grid") => Ok("grid"),
        ("mindmap", "zonks-flow") => Err("the zonks-flow layout for mindmaps is not implemented".into()),
        ("mindmap", _) => Ok("tidy-tree"),
        _ => Ok("zonks-flow"),
    }
}

/// The `key` spacing (`nodeSpacing`, `rankSpacing`) a `diagram_type`
/// render uses when its configuration sets none: the value an unset key
/// renders with. Mermaid's renderers fall back to a literal (`conf?.nodeSpacing
/// || 50`; `er`: 140 and 80) when a setting is falsy, so a configured 0,
/// `null`, `false` or `""` counts as unset; zonks keeps that, but falls back
/// to this family default instead of the literal (jdi #329,
/// `config::zonks_defaults::GRAPH_SPACING`): zonks' 10 for flowcharts,
/// swimlanes and the families that reach `flowchart`'s spacing, Mermaid's
/// own defaults where they are the family's (agentflow and usecase 50, er
/// 140/80; state, class, requirement and mindmap take the literal 50, as
/// `defaults.json` has no `state` spacing). requirement (`?? 50`) and
/// usecase (as given) pass a falsy value on to dagre's chain, which reaches
/// `flowchart`'s spacing (`graph/layout.rs` `layout_spacing`), as in
/// Mermaid. A negative spacing falls back to this default as well
/// (`graph/layout.rs` `place`).
pub(crate) fn default_spacing(diagram_type: &str, key: &str) -> u32 {
    match (diagram_type, key) {
        ("er", "rankSpacing") => 80,
        ("er", _) => 140,
        ("agentflow" | "usecase" | "classDiagram" | "stateDiagram" | "requirement" | "mindmap", _) => 50,
        // A whole number: `defaults.json`'s `flowchart` value.
        _ => crate::config::zonks_defaults::GRAPH_SPACING as u32,
    }
}

impl LayoutSettings {
    /// The settings for a render of `diagram_type` with id `diagram_id`.
    pub(crate) fn new(diagram_type: &str, config: &Value, diagram_id: &str) -> Res<Self> {
        // `getRegisteredLayoutAlgorithm(algorithm = '')`: a value that is
        // not text is the default.
        let layout = config.get("layout").and_then(Value::as_str).unwrap_or("");
        let layout_algorithm = layout_algorithm(diagram_type, layout)?.to_owned();
        // The renderer's configuration section and `markers`.
        let (section, markers): (&'static str, &'static [&'static str]) = match diagram_type {
            "flowchart-v2" | "swimlane" => ("flowchart", &["point", "circle", "cross"]),
            // `conf?.nodeSpacing || 50` from `agentflow`.
            "agentflow" => ("agentflow", &["point", "circle", "cross", "hierarchy"]),
            "classDiagram" => ("state", &["aggregation", "extension", "composition", "dependency", "lollipop"]),
            // `state` spacing.
            "stateDiagram" => ("state", &["barbNeo"]),
            // `conf?.nodeSpacing ?? 50` from `state` (nullish, a zero
            // stays).
            "requirement" => {
                let spacing = |key: &str| {
                    config
                        .get("state")
                        .and_then(|f| f.get(key))
                        .filter(|v| !v.is_null())
                        .cloned()
                        .unwrap_or_else(|| Value::from(50))
                };
                return Ok(Self {
                    diagram_type: diagram_type.to_owned(),
                    layout_algorithm,
                    node_spacing: spacing("nodeSpacing"),
                    rank_spacing: spacing("rankSpacing"),
                    markers: &["requirement_contains_neo", "requirement_arrow_neo"],
                    diagram_id: diagram_id.to_owned(),
                });
            }
            // `getData`: `config.usecase` spacing as given, its `markers`.
            "usecase" => {
                let spacing = |key: &str| config["usecase"][key].clone();
                return Ok(Self {
                    diagram_type: diagram_type.to_owned(),
                    layout_algorithm,
                    node_spacing: spacing("nodeSpacing"),
                    rank_spacing: spacing("rankSpacing"),
                    markers: &["point", "circle", "cross", "extension"],
                    diagram_id: diagram_id.to_owned(),
                });
            }
            // Mindmaps: `getData`'s `markers`.
            "mindmap" => ("mindmap", &["point"]),
            // `conf?.nodeSpacing || 140` (rank spacing `|| 80`) from `er`.
            "er" => ("er", &["only_one_neo", "zero_or_one_neo", "one_or_more_neo", "zero_or_more_neo"]),
            other => return Err(format!("no layout settings for diagram type {other}")),
        };
        let spacing = |key: &str| {
            config
                .get(section)
                .and_then(|f| f.get(key))
                .filter(|v| js::truthy(v))
                .cloned()
                .unwrap_or_else(|| Value::from(default_spacing(diagram_type, key)))
        };
        Ok(Self {
            diagram_type: diagram_type.to_owned(),
            layout_algorithm,
            node_spacing: spacing("nodeSpacing"),
            rank_spacing: spacing("rankSpacing"),
            markers,
            diagram_id: diagram_id.to_owned(),
        })
    }

    /// The settings as `data4Layout` properties (test comparison).
    #[cfg(test)]
    pub(crate) fn to_json(&self) -> Value {
        serde_json::json!({
            "other": {},
            "type": self.diagram_type,
            "layoutAlgorithm": self.layout_algorithm,
            "nodeSpacing": self.node_spacing,
            "rankSpacing": self.rank_spacing,
            "markers": self.markers,
            "diagramId": self.diagram_id,
        })
    }
}

impl LayoutData {
    /// `JSON.stringify` of the recorded `data4Layout` fields this module
    /// produces (`nodes`, `edges`).
    #[cfg(test)]
    pub(crate) fn to_json(&self) -> Value {
        fn put<T: Into<Value>>(m: &mut Map<String, Value>, k: &str, v: Option<T>) {
            if let Some(v) = v {
                m.insert(k.into(), v.into());
            }
        }
        let num = |n: f64| serde_json::Number::from_f64(n).map_or(Value::Null, Value::Number);
        let nodes = self
            .nodes
            .iter()
            .map(|n| {
                let mut m = Map::new();
                put(&mut m, "id", Some(n.id.clone()));
                put(&mut m, "label", Some(n.label.clone()));
                put(&mut m, "labelType", Some(n.label_type.clone()));
                put(&mut m, "labelStyle", Some(""));
                put(&mut m, "parentId", n.parent_id.clone());
                put(&mut m, "padding", Some(n.padding.clone()));
                put(&mut m, "cssStyles", n.css_styles.clone());
                put(&mut m, "cssCompiledStyles", Some(n.css_compiled_styles.clone()));
                put(&mut m, "cssClasses", Some(n.css_classes.clone()));
                put(&mut m, "dir", n.dir.clone());
                put(&mut m, "domId", n.dom_id.clone());
                put(&mut m, "look", n.look.clone());
                put(&mut m, "link", n.link.clone());
                put(&mut m, "linkTarget", n.link_target.clone());
                put(&mut m, "tooltip", n.tooltip.clone());
                put(&mut m, "icon", n.icon.clone());
                put(&mut m, "pos", n.pos.clone());
                put(&mut m, "img", n.img.clone());
                put(&mut m, "assetWidth", n.asset_width.map(num));
                put(&mut m, "assetHeight", n.asset_height.map(num));
                put(&mut m, "constraint", n.constraint.clone());
                put(&mut m, "isGroup", Some(n.is_group));
                put(&mut m, "shape", Some(n.shape.clone()));
                put(&mut m, "wrappingWidth", n.wrapping_width.clone());
                put(&mut m, "minWidth", n.min_width.clone());
                put(&mut m, "colorIndex", n.color_index.map(|i| i as u64));
                put(&mut m, "metadata", n.metadata.clone());
                Value::Object(m)
            })
            .collect::<Vec<_>>();
        let edges = self
            .edges
            .iter()
            .map(|e| {
                let mut m = Map::new();
                put(&mut m, "id", Some(e.id.clone()));
                put(&mut m, "isUserDefinedId", Some(e.is_user_defined_id));
                put(&mut m, "start", Some(e.start.clone()));
                put(&mut m, "end", Some(e.end.clone()));
                put(&mut m, "type", Some(e.kind.clone()));
                put(&mut m, "label", Some(e.label.clone()));
                put(&mut m, "labelType", Some(e.label_type.clone()));
                put(&mut m, "labelpos", Some("c"));
                put(&mut m, "thickness", e.thickness.clone());
                put(&mut m, "minlen", e.minlen.map(num));
                put(&mut m, "classes", Some(e.classes.clone()));
                put(&mut m, "arrowTypeStart", Some(e.arrow_type_start.clone()));
                put(&mut m, "arrowTypeEnd", Some(e.arrow_type_end.clone()));
                put(&mut m, "arrowheadStyle", Some("fill: #333"));
                put(&mut m, "cssCompiledStyles", Some(e.css_compiled_styles.clone()));
                put(&mut m, "labelStyle", Some(e.style.clone()));
                put(&mut m, "style", Some(e.style.clone()));
                put(&mut m, "pattern", e.pattern.clone());
                put(&mut m, "look", e.look.clone());
                put(&mut m, "animate", e.animate.clone());
                put(&mut m, "animation", e.animation.clone());
                put(&mut m, "curve", e.curve.clone());
                Value::Object(m)
            })
            .collect::<Vec<_>>();
        serde_json::json!({"nodes": nodes, "edges": edges})
    }
}
