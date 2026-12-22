//! The paint the graph painter writes itself (Mermaid 13's SVG, jdi #697):
//! each element's presentation attributes from the family's theme values
//! and the user's declarations, set in code where the element is painted.
//! Every function ports the v12 stylesheet rules it names (`styles.ts`,
//! the family's `getStyles`, `theme/stylesheet/families`); the precedence
//! between them is the cascade's (specificity, then order, `!important`
//! on top, an element's own `style` above the rules), decided here per
//! element kind with no stylesheet text and no selector matching.
//!
//! The values are those the stylesheet templates fill in, read once per
//! render ([`Style::new`]).
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::inherit::{Draws, Inherited, Settled, own_attributes, settle};
use crate::output::paint::{Paint, own};
use crate::theme::stylesheet::{Options, fade, filled};
use crate::theme::vars::{Key, nullish, or, to_string};
use anyhow::Result;
use std::sync::Arc;

mod block;
mod class;
mod clusters;
mod entity;
mod groups;
mod kanban;
mod mindmap;
mod nodes;
mod state;
mod usecase;
pub(crate) use groups::Groups;
use serde_json::Value;

/// The graph families, as their stylesheets tell them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
    /// Flowcharts and swimlanes.
    Flowchart,
    Agentflow,
    State,
    Class,
    Er,
    Requirement,
    Usecase,
    Mindmap,
    Block,
    Kanban,
    Other,
}

impl Family {
    /// Painted by the generic tree walk (`style::state`).
    pub(super) fn walks_trees(self) -> bool {
        matches!(
            self,
            Family::State | Family::Class | Family::Er | Family::Requirement | Family::Usecase | Family::Mindmap | Family::Block | Family::Kanban
        )
    }
}

impl Family {
    /// Agentflow's rules are the flowchart's with a few of their own.
    pub(super) fn flowchart_like(self) -> bool {
        matches!(self, Family::Flowchart | Family::Agentflow)
    }
}

/// A rule's specificity without the SVG's `#id` every rule starts with:
/// (classes and attributes, types).
pub(super) type Specificity = (u8, u8);

/// The rules that apply to one element, in stylesheet order, resolved as
/// the cascade resolves them.
#[derive(Default)]
pub(super) struct Layers<'a>(Vec<(Specificity, &'a Paint)>);

impl<'a> Layers<'a> {
    pub(super) fn push(&mut self, specificity: Specificity, paint: &'a Paint) {
        if !paint.is_empty() {
            self.0.push((specificity, paint));
        }
    }

    /// The winning declarations: by specificity, then stylesheet order;
    /// the element's own `inline` style above every rule; `!important`
    /// over all plain ones ([`Paint::layer`]).
    pub(super) fn resolve(mut self, inline: Option<&Paint>) -> Paint {
        self.0.sort_by_key(|(s, _)| *s);
        let mut out = Paint::default();
        for (_, paint) in self.0 {
            out.layer(paint);
        }
        if let Some(inline) = inline {
            out.layer(inline);
        }
        out
    }
}

/// A memo key ([`Style::memo`]) written field by field: each text with
/// its length first, so no two field lists write the same key.
pub(super) struct MemoKey(String);

impl MemoKey {
    /// A key of the element kinds of `kind` (one letter per call site),
    /// written into `buffer` (cleared).
    fn new(kind: char, mut buffer: String) -> Self {
        buffer.clear();
        buffer.push(kind);
        Self(buffer)
    }

    pub(super) fn text(mut self, text: &str) -> Self {
        self = self.number(text.len() as u64);
        self.0.push_str(text);
        self
    }

    /// What `node` states itself ([`own`]).
    pub(super) fn own(mut self, dom: &Dom, node: NodeId) -> Self {
        self = self.some_text(dom.get_attr(node, "style"));
        let Some(declarations) = dom.declarations(node) else {
            return self.flag(false);
        };
        self = self.flag(true);
        for (name, value) in declarations {
            self = self.text(name).text(value);
        }
        self.flag(false)
    }

    pub(super) fn some_text(self, text: Option<&str>) -> Self {
        match text {
            Some(text) => self.flag(true).text(text),
            None => self.flag(false),
        }
    }

    pub(super) fn number(mut self, n: u64) -> Self {
        // Most are small: one character, which no byte count is.
        if n < 64 {
            self.0.push(char::from(b'@' + n as u8));
            return self;
        }
        // Its byte count, then each byte as one character.
        let bytes = n.to_le_bytes();
        let count = bytes.iter().rposition(|&b| b != 0).map_or(0, |at| at + 1);
        self.0.push(char::from(b'0' + count as u8));
        for &b in &bytes[..count] {
            self.0.push(char::from(b));
        }
        self
    }

    pub(super) fn some_number(self, n: Option<u64>) -> Self {
        match n {
            Some(n) => self.flag(true).number(n),
            None => self.flag(false),
        }
    }

    pub(super) fn signed(self, n: Option<i64>) -> Self {
        self.some_number(n.map(i64::cast_unsigned))
    }

    /// The presentation attributes an element has, by slot.
    pub(super) fn attributes<'v>(mut self, own: impl Iterator<Item = (usize, &'v str)>) -> Self {
        for (slot, value) in own {
            self = self.number(slot as u64 + 1).text(value);
        }
        self.flag(false)
    }

    pub(super) fn flag(mut self, on: bool) -> Self {
        self.0.push(if on { '1' } else { '0' });
        self
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whether the class attribute `classes` holds `class`.
pub(super) fn has(classes: &str, class: &str) -> bool {
    classes.split_ascii_whitespace().any(|c| c == class)
}

/// The rules of the shared head (`styles.ts`) and the families' rules,
/// with the theme values filled in: each field names its rule.
#[derive(Default)]
pub(super) struct Rules {
    /// `&{font-family:${fontFamily};font-size:${fontSize};fill:${textColor}}`
    /// (the root).
    root: Paint,
    /// `.edge-animation-slow{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 50s linear infinite;stroke-linecap:round}`
    animation_slow: Paint,
    /// `.edge-animation-fast{…animation:dash 20s linear infinite…}`
    animation_fast: Paint,
    /// `.edge-thickness-normal{stroke-width:${strokeWidth ?? 1}px}`
    thickness_normal: Paint,
    /// `.edge-thickness-thick{stroke-width:3.5px}`
    thickness_thick: Paint,
    /// `.edge-pattern-solid{stroke-dasharray:0}`
    pattern_solid: Paint,
    /// `.edge-thickness-invisible{stroke-width:0;fill:none}`
    thickness_invisible: Paint,
    /// `.edge-pattern-dashed{stroke-dasharray:3}`
    pattern_dashed: Paint,
    /// `.edge-pattern-dotted{stroke-dasharray:2}`
    pattern_dotted: Paint,
    /// `.marker{fill:${lineColor};stroke:${lineColor}}`
    marker: Paint,
    /// The family's title rule (flowchart `.flowchartTitleText`).
    title: Paint,
    /// `svg{font-family:${fontFamily};font-size:${fontSize}}` (a nested `<svg>`).
    svg: Paint,
    /// `.marker.cross{stroke:${lineColor}}`
    marker_cross: Paint,
    /// Flowchart `.label{font-family:${fontFamily};color:${text}}`
    /// (`text`: `nodeTextColor || textColor`).
    label: Paint,
    /// Flowchart `.label text,span{fill:${text};color:${text}}`.
    label_text: Paint,
    /// Flowchart `.edgePaths .path{stroke:${lineColor};stroke-width:${strokeWidth ?? 2}px}`.
    edge_paths_path: Paint,
    /// Flowchart `.flowchart-link{stroke:${lineColor};fill:none}`.
    flowchart_link: Paint,
    /// Flowchart `.edgeLabel rect{opacity:0.5;background-color:…;fill:${edgeLabelBackground}}`.
    edge_label_rect: Paint,
    /// Our `.edgeLabel .label rect.labelBkg{opacity:1;fill:${div}}`
    /// (`families::native`: Mermaid's `div.labelBkg` drawn in SVG).
    edge_label_bkg: Paint,
    /// Our `.edgeLabel .label rect.labelP{opacity:1;fill:${p}}`.
    edge_label_p: Paint,
    /// `.node rect,.node circle,.node ellipse,.node polygon,.node path{fill:${mainBkg};stroke:${nodeBorder};stroke-width:${strokeWidth ?? 1}px}`.
    node_shape: Paint,
    /// `.node .label text,.image-shape .label,.icon-shape .label{text-anchor:middle}`.
    middle: Paint,
    /// `.node.clickable{cursor:pointer}`.
    clickable: Paint,
    /// `.root .anchor path{fill:${lineColor}!important;stroke-width:0;stroke:${lineColor}}`.
    anchor_path: Paint,
    /// `.arrowheadPath{fill:${arrowheadColor}}`.
    arrowhead_path: Paint,
    /// `.node .collapsed-indicator{fill:${clusterBorder};stroke:none;opacity:0.6}`.
    collapsed_indicator: Paint,
    /// `.node .collapsed-separator{stroke:${clusterBorder};stroke-width:0.75px}`.
    collapsed_separator: Paint,
    /// `rect.text{fill:none;stroke-width:0}`.
    rect_text: Paint,
    /// `.icon-shape .label rect,.image-shape .label rect{opacity:0.5;background-color:…;fill:${edgeLabelBackground}}`.
    icon_label_rect: Paint,
    /// `getIconStyles()`'s `.label-icon{display:inline-block;height:1em;overflow:visible;vertical-align:-0.125em}`.
    label_icon: Paint,
    /// `.node .label-icon path{fill:currentColor;stroke:revert;stroke-width:revert}`.
    label_icon_path: Paint,
    /// `genColor`'s slots, by slot number.
    slots: Vec<Slot>,
    /// The tail's `[data-look].node rect,[data-look].cluster rect,[data-look].node polygon{stroke:${paint};filter:${shadow}}`.
    look_rect: Paint,
    /// `[data-look].swimlane.cluster rect{filter:none}`.
    look_swimlane_rect: Paint,
    /// Agentflow's `.flow-cluster rect{fill:none;stroke:${clusterBorder};stroke-width:0.75px}`.
    flow_cluster_rect: Paint,
    /// Agentflow's `[data-look].node.af-kind-<kind> rect,… path,… polygon` per kind.
    agentflow_kinds: Vec<(&'static str, Paint)>,
    /// Agentflow's `[data-look][data-color-id="color-N"].cluster rect,….node rect,….cluster path,….node path`.
    agentflow_containers: Vec<(usize, Paint)>,
    /// Swimlanes' `.swimlane.cluster:not([data-color-id]) rect{stroke:${clusterBorder}!important}`
    /// (empty in flowcharts).
    lane_rect: Paint,
    /// Swimlanes' `[data-look].cluster rect{filter:none}` (empty in flowcharts).
    lane_look_rect: Paint,
    /// `[data-look].node path{stroke:${paint};stroke-width:${strokeWidth ?? 1}px}`.
    look_path: Paint,
    /// `[data-look].node .outer-path{filter:${shadow}}`.
    look_outer_path: Paint,
    /// `[data-look].node .solid-line path{stroke:${nodeBorder};filter:none}`.
    look_solid_line_path: Paint,
    /// `[data-look].node circle{stroke:${paint};filter:${shadow}}`.
    look_circle: Paint,
    /// `[data-look].icon-shape .icon{fill:${paint};filter:${shadow}}`.
    look_icon: Paint,
    /// Our `.icon-shape .label rect.labelBkg,.image-shape .label rect.labelBkg{opacity:1;fill:${div}}`.
    icon_label_bkg: Paint,
    /// Our `.icon-shape .label rect.labelP,.image-shape .label rect.labelP{opacity:1;fill:${p}}`.
    icon_label_p: Paint,
    /// `.cluster-label text{fill:${titleColor}}`, `.cluster text{fill:${titleColor}}`.
    cluster_text: Paint,
    /// `.cluster rect{fill:${clusterBkg};stroke:${clusterBorder};stroke-width:1px}`.
    cluster_rect: Paint,
    /// The render's look (`config.look`, when it is one of ours).
    look_name: Option<&'static str>,
    /// The look redraws shapes as paths: rules naming shape tags have
    /// twins for `path[data-shape="<tag>"]` (`stylesheet::reshaped_tags`).
    reshapes: bool,
    /// The look's rules (`looks::LookPaint`) with their values filled in.
    look_paints: Vec<(crate::looks::LookTarget, Paint)>,
    /// Our `.edgeLabel .label rect.labelBkg{opacity:1;fill:${div}}` of the
    /// families painted by the generic tree walk (`families::native`).
    tree_bkg: Paint,
    /// Our `.edgeLabel .label rect.labelP{opacity:1;fill:${p}}` of those.
    tree_p: Paint,
    /// The ER rules.
    er: Option<Box<entity::ErRules>>,
    /// The requirement rules.
    requirement: Option<Box<entity::RequirementRules>>,
    /// The kanban rules.
    kanban: Option<Box<kanban::KanbanRules>>,
    /// The block rules.
    block: Option<Box<block::BlockRules>>,
    /// The mindmap rules.
    mindmap: Option<Box<mindmap::MindmapRules>>,
    /// The use case rules.
    usecase: Option<Box<usecase::UsecaseRules>>,
    /// The class diagram rules.
    class: Option<Box<class::ClassRules>>,
    /// The state rules (state diagrams only).
    state: Option<Box<state::StateRules>>,
    /// The user's classes (`classDef`): `.c > *` and `.c tspan`, each
    /// declaration `!important`, in definition order.
    classes: Vec<UserClass>,
}

/// A palette slot's rules (`genColor`, `[data-look][data-color-id="color-N"]`).
#[derive(Default)]
pub(super) struct Slot {
    /// `….cluster:not(.swimlane) rect`, `… path`: `stroke:${color}` (and the lane fill).
    pub(super) cluster: Paint,
    /// `….node .collapsed-group, ….node .collapsed-group path`.
    pub(super) collapsed_group: Paint,
    /// `….node .collapsed-indicator{fill:${color}}`.
    pub(super) collapsed_indicator: Paint,
    /// `….node .collapsed-separator{stroke:${color}}`.
    pub(super) collapsed_separator: Paint,
    /// `….swimlane.cluster rect.swimlane-title, ….swimlane.cluster rect.swimlane-body`.
    pub(super) lane_rect: Paint,
    /// `….swimlane.cluster .swimlane-title path:nth-of-type(2), …`: `stroke:${color}`.
    pub(super) lane_second_path: Paint,
    /// `….swimlane.cluster .swimlane-title path:first-of-type, …`: `stroke:${fill}` (filled slots only).
    pub(super) lane_first_path: Paint,
}

/// A user class's rules (`createCssStyles`' `cssImportantStyles`).
pub(super) struct UserClass {
    pub(super) name: String,
    /// `.c > *`.
    pub(super) children: Paint,
    /// `.c tspan` (the text styles).
    pub(super) tspan: Paint,
}

/// The paint the graph painter writes, for one render.
pub(crate) struct Style {
    pub(super) family: Family,
    /// The rules and what was resolved of them, shared by the renders of a
    /// session with the same inputs ([`Style::in_render`]).
    pub(super) rules: Arc<Shared>,
    /// The `animation` values painted so far (the keyframes they name stay).
    animations: std::cell::RefCell<Vec<String>>,
    /// The buffer the memo keys are written into ([`Style::key`]).
    key_buffer: std::cell::RefCell<String>,
    /// The paint resolved in this render beyond what [`Shared`] keeps.
    resolved: std::cell::RefCell<rustc_hash::FxHashMap<String, Arc<Painted>>>,
    /// The marker kinds drawn in this render beyond what [`Shared`] keeps.
    markers: std::cell::RefCell<rustc_hash::FxHashMap<String, Arc<super::arrowheads::Kind>>>,
}

/// An element kind's paint, and how it is written where it stands.
#[derive(Default)]
pub(crate) struct Painted {
    /// The whole paint, where a painter reads it (edge paths).
    pub(crate) paint: Paint,
    pub(crate) settled: Settled,
}

impl Painted {
    /// `paint` on an element with the attributes `own` that draws with
    /// `draws`, below `above`.
    fn below(paint: Paint, own: &[(usize, &str)], draws: Draws, above: &Arc<Inherited>) -> Self {
        Self {
            settled: settle(&paint, own, draws, above),
            paint,
        }
    }
}

/// What `node` draws with; `deferred`: a group whose whole content the
/// painter paints.
pub(super) fn draws(dom: &Dom, node: NodeId, deferred: bool) -> Draws {
    if dom.children(node).iter().any(|&c| dom.raw(c).is_some()) {
        return Draws::All;
    }
    match Draws::of(dom.tag(node).unwrap_or_default()) {
        Draws::Nothing if deferred => Draws::Deferred,
        draws => draws,
    }
}

/// The most element kinds and marker kinds [`Shared`] remembers each: a
/// bound on what a cached entry grows to beyond its estimate.
const SHARED_KINDS: usize = 4096;

/// A render's rules with the paint resolved of them so far: a memo of the
/// rules (each key holds what the paint depends on beyond them), so the
/// renders of a session with the same configuration, diagram type, render
/// id and class definitions share it.
pub(super) struct Shared {
    rules: Rules,
    /// The paint resolved so far, by element kind (its tag, classes, own
    /// style and what the rules test of its place): most elements of a
    /// diagram share a kind.
    resolved: std::sync::Mutex<rustc_hash::FxHashMap<String, Arc<Painted>>>,
    /// The marker kinds drawn so far, by marker id (and colour).
    markers: std::sync::Mutex<rustc_hash::FxHashMap<String, Arc<super::arrowheads::Kind>>>,
}

impl std::ops::Deref for Shared {
    type Target = Rules;
    fn deref(&self) -> &Rules {
        &self.rules
    }
}

impl Style {
    /// The style of a render of `diagram_type` with the resolved
    /// configuration of `config` and the render id `id`, its rules shared
    /// through the session's caches.
    pub(crate) fn in_render(
        config: &crate::config::RenderConfig,
        diagram_type: &str,
        id: &str,
        classes: &[crate::theme::classes::ClassDef],
    ) -> Result<Self> {
        let family = family(diagram_type);
        let cfg = &config.resolved.config;
        let shared = config
            .resolved
            .shared(&format!("graph-style\u{1}{diagram_type}"), id, classes, SHARED_BYTES, || {
                shared(cfg, family, diagram_type, id, classes)
            })?;
        Ok(Self {
            family,
            rules: shared,
            animations: Default::default(),
            key_buffer: Default::default(),
            resolved: Default::default(),
            markers: Default::default(),
        })
    }

    /// The marker kind `id` (a marker id, with the colour of a coloured
    /// clone), built by `build` the first time.
    pub(crate) fn marker_kind(&self, id: &str, build: impl FnOnce() -> Result<super::arrowheads::Kind>) -> Result<Arc<super::arrowheads::Kind>> {
        let shared = &self.rules.markers;
        if let Some(kind) = lock(shared).get(id).cloned().or_else(|| self.markers.borrow().get(id).cloned()) {
            return Ok(kind);
        }
        let kind = Arc::new(build()?);
        let mut map = lock(shared);
        if map.len() < SHARED_KINDS {
            map.insert(id.to_owned(), kind.clone());
        } else {
            self.markers.borrow_mut().insert(id.to_owned(), kind.clone());
        }
        Ok(kind)
    }

    /// A memo key of the element kinds of `kind`, in the reused buffer.
    pub(super) fn key(&self, kind: char) -> MemoKey {
        MemoKey::new(kind, std::mem::take(&mut *self.key_buffer.borrow_mut()))
    }

    /// The paint of the element kind `key` (in the reused buffer),
    /// resolved by `resolve` the first time.
    pub(super) fn memo(&self, key: MemoKey, resolve: impl FnOnce() -> Painted) -> Arc<Painted> {
        let shared = &self.rules.resolved;
        let known = lock(shared).get(key.as_str()).cloned();
        let painted = known.or_else(|| self.resolved.borrow().get(key.as_str()).cloned()).unwrap_or_else(|| {
            let painted = Arc::new(resolve());
            let mut map = lock(shared);
            if map.len() < SHARED_KINDS {
                map.insert(key.as_str().to_owned(), painted.clone());
            } else {
                self.resolved.borrow_mut().insert(key.as_str().to_owned(), painted.clone());
            }
            painted
        });
        *self.key_buffer.borrow_mut() = key.0;
        painted
    }

    /// Writes `painted` on `node`, in place of its inline style.
    pub(super) fn put(&self, dom: &mut Dom, node: NodeId, painted: &Settled) {
        if let Some(animation) = &painted.animation {
            self.animations.borrow_mut().push(animation.to_string());
        }
        painted.write(dom, node);
    }

    /// Writes `paint` on `node`, in place of its inline style, below
    /// `above`; what the children inherit.
    fn put_below(&self, dom: &mut Dom, node: NodeId, paint: &Paint, above: &Arc<Inherited>) -> Arc<Inherited> {
        let settled = {
            let own: Vec<(usize, &str)> = own_attributes(dom, node).collect();
            settle(paint, &own, draws(dom, node, false), above)
        };
        self.put(dom, node, &settled);
        settled.inner
    }

    /// Paints `element` if it is a part of an embedded block's frame that no
    /// rule of the host reaches (Mermaid 13 paints the frame and the title
    /// only): the panel keeps its own paint, and the inner diagram stays the
    /// render it is, below a group that restates what the host's groups
    /// state for their own elements. Whether it was one.
    pub(super) fn paint_embedded(&self, dom: &mut Dom, element: NodeId, above: &Arc<Inherited>) -> bool {
        let classes = dom.get_attr(element, "class").unwrap_or_default();
        let part = match dom.tag(element) {
            Some("rect") => has(classes, "embed-panel"),
            // A user's class may have the name: only the frame's group holds
            // the diagram.
            Some("g") => has(classes, "embedded-diagram") && dom.children(element).iter().any(|&c| dom.raw(c).is_some()),
            _ => false,
        };
        if part {
            let own = own(dom, element).unwrap_or_default();
            self.put_below(dom, element, &own, above);
        }
        part
    }

    /// The `@keyframes` rules of the shared head that a painted animation
    /// names, as the stylesheet writes them.
    pub(crate) fn keyframes(&self) -> String {
        let animations = self.animations.borrow();
        let names = |name: &str| {
            animations.iter().any(|a| {
                a.match_indices(name).any(|(at, _)| {
                    let ident = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_');
                    !a[..at].chars().next_back().is_some_and(ident) && !a[at + name.len()..].chars().next().is_some_and(ident)
                })
            })
        };
        [
            ("edge-animation-frame", "@keyframes edge-animation-frame{from{stroke-dashoffset:0;}}"),
            ("dash", "@keyframes dash{to{stroke-dashoffset:0;}}"),
        ]
        .iter()
        .filter(|(name, _)| names(name))
        .map(|(_, rule)| *rule)
        .collect()
    }

    /// The look shadow's `<feDropShadow>`: the look's
    /// `${svgId}-look-shadow feDropShadow{flood-color:…}`.
    pub(crate) fn paint_look_shadow(&self, dom: &mut Dom, flood: NodeId) {
        let mut layers = Layers::default();
        for (target, paint) in &self.rules.look_paints {
            if *target == crate::looks::LookTarget::ShadowFlood {
                layers.push((0, 1), paint);
            }
        }
        let paint = layers.resolve(None);
        self.put_below(dom, flood, &paint, &Arc::default());
    }

    /// The diagram title (`insertTitle`): the family's title rule
    /// (flowchart `.flowchartTitleText{text-anchor:middle;font-size:18px;fill:${textColor}}`).
    pub(crate) fn paint_title(&self, dom: &mut Dom, title: NodeId) {
        let mut layers = Layers::default();
        if self.family.flowchart_like() {
            layers.push((1, 0), &self.rules.title);
        }
        if let Some(state) = &self.rules.state {
            layers.push((1, 0), &state.title);
        }
        // Class diagrams name their title `classDiagramTitleText`, which no
        // rule (`.classTitleText`) reaches.
        let paint = layers.resolve(None);
        self.put_below(dom, title, &paint, &Arc::default());
    }

    /// The root's paint (what every element inherits).
    pub(crate) fn root(&self) -> &Paint {
        &self.rules.root
    }

    /// An edge path's paint: the edge classes' rules and the path's own
    /// `style` (`insertEdge`'s path style), written below `above`. `dash`:
    /// the dash array between the marker offsets of a path without styles
    /// of its own (`stroke-dashoffset: 0` with it).
    pub(crate) fn paint_edge_path(&self, dom: &mut Dom, path: NodeId, dash: Option<&str>, above: &Arc<Inherited>) -> Arc<Painted> {
        let styled = dom.get_attr(path, "style").is_some() || dom.declarations(path).is_some();
        let painted = {
            let classes = dom.get_attr(path, "class").unwrap_or_default();
            let look = dom.get_attr(path, "data-look").is_some();
            let resolve = || {
                let mut paint = self.edge_path_rules(classes, look);
                if dash.is_some() {
                    // The array itself differs from edge to edge: written
                    // below, where no rule's beats it.
                    paint.layer(&Paint::of(&[("stroke-dashoffset", "0")]));
                    if !paint.value("stroke-dasharray").is_some_and(|v| v.important) {
                        paint.remove("stroke-dasharray");
                    }
                }
                if let Some(own) = own(dom, path) {
                    paint.layer(&own);
                }
                let own: Vec<(usize, &str)> = own_attributes(dom, path).collect();
                Painted::below(paint, &own, Draws::Shape, above)
            };
            if styled {
                Arc::new(resolve())
            } else {
                let key = self
                    .key('e')
                    .flag(look)
                    .flag(dash.is_some())
                    .number(above.id())
                    .attributes(own_attributes(dom, path))
                    .text(classes);
                self.memo(key, resolve)
            }
        };
        self.put(dom, path, &painted.settled);
        if let Some(dash) = dash
            && painted.paint.get("stroke-dasharray").is_none()
        {
            dom.attr_static(path, "stroke-dasharray", dash);
        }
        painted
    }

    /// The rules an edge path's classes give it.
    fn edge_path_rules(&self, classes: &str, look: bool) -> Paint {
        let r = &self.rules;
        let mut layers = Layers::default();
        // The shared head, in its order.
        for (class, paint) in [
            ("edge-animation-slow", &r.animation_slow),
            ("edge-animation-fast", &r.animation_fast),
            ("edge-thickness-normal", &r.thickness_normal),
            ("edge-thickness-thick", &r.thickness_thick),
            ("edge-pattern-solid", &r.pattern_solid),
            ("edge-thickness-invisible", &r.thickness_invisible),
            ("edge-pattern-dashed", &r.pattern_dashed),
            ("edge-pattern-dotted", &r.pattern_dotted),
        ] {
            if has(classes, class) {
                layers.push((1, 0), paint);
            }
        }
        if self.family.flowchart_like() {
            // `.edgePaths .path`: the path is in `g.edgePaths`.
            if has(classes, "path") {
                layers.push((2, 0), &r.edge_paths_path);
            }
            if has(classes, "flowchart-link") {
                layers.push((1, 0), &r.flowchart_link);
            }
        }
        if self.family == Family::State {
            self.state_edge(classes, &mut layers);
        }
        if self.family == Family::Class {
            self.class_edge(classes, &mut layers);
        }
        self.entity_edge(classes, &mut layers);
        if self.family == Family::Usecase {
            self.usecase_edge(classes, &mut layers);
        }
        if let Some(block) = self.rules.block.as_deref()
            && has(classes, "flowchart-link")
        {
            layers.push((1, 0), &block.link);
        }
        if self.family == Family::Mindmap {
            let place = state::StatePlace {
                look_on_element: look,
                ..Default::default()
            };
            for (score, paint) in self.mindmap_element("path", classes, None, place).0 {
                layers.push(score, paint);
            }
        }
        layers.resolve(None)
    }

    /// A `<marker>` element's own paint (`.marker`, `.marker.cross`): what
    /// its content inherits there.
    pub(crate) fn marker_paint(&self, classes: &str, id: &str, in_defs: bool) -> Paint {
        let r = &self.rules;
        let mut layers = Layers::default();
        if has(classes, "marker") {
            layers.push((1, 0), &r.marker);
            if has(classes, "cross") {
                layers.push((2, 0), &r.marker_cross);
            }
        }
        if self.family == Family::State {
            self.state_marker(id, in_defs, &mut layers);
        }
        if self.family == Family::Class {
            self.class_marker(id, classes, &mut layers);
        }
        self.entity_marker(classes, &mut layers);
        if self.family == Family::Usecase {
            self.usecase_marker(classes, &mut layers);
        }
        layers.resolve(None)
    }

    /// A marker content element's paint (no family rule reaches the
    /// arrowhead shapes): its presentation attributes under its own
    /// `style`, below `above`.
    pub(crate) fn paint_marker_content(&self, dom: &mut Dom, node: NodeId, above: &Arc<Inherited>) -> Arc<Inherited> {
        let inline = own(dom, node);
        self.put_below(dom, node, &Layers::default().resolve(inline.as_ref()), above)
    }

    /// An edge label (`g.edgeLabel`: its `g.label`, the HTML boxes and the
    /// text): `.edgeLabel` paints nothing an SVG element takes; the label
    /// group takes `.label`, its rects `.edgeLabel rect` under our
    /// `rect.labelBkg`/`rect.labelP` rules, its text `.label text`.
    pub(crate) fn paint_edge_label(&self, dom: &mut Dom, outer: NodeId, above: &Arc<Inherited>) {
        if self.family.walks_trees() {
            return self.paint_state_tree(dom, outer, state::StatePlace::default(), None, above);
        }
        let ctx = LabelContext {
            in_label: false,
            in_edge_label: true,
        };
        for &child in &dom.children(outer).to_vec() {
            self.paint_label_tree(dom, child, ctx, above);
        }
    }

    /// An edge's terminal labels (`g.edgeTerminals`, its `g.inner` and the
    /// text): no family rule reaches them; the text keeps its own style.
    pub(crate) fn paint_terminal_label(&self, dom: &mut Dom, group: NodeId, above: &Arc<Inherited>) {
        let ctx = LabelContext {
            in_label: false,
            in_edge_label: false,
        };
        self.paint_label_tree(dom, group, ctx, above);
    }

    /// A node drawn as a bare label (`g.label.edgeLabel`, `Painted::LabelRect`).
    pub(crate) fn paint_label_node(&self, dom: &mut Dom, group: NodeId, above: &Arc<Inherited>) {
        let ctx = LabelContext {
            in_label: false,
            in_edge_label: false,
        };
        self.paint_label_tree(dom, group, ctx, above);
    }

    /// `node` and its descendants in a label's context.
    fn paint_label_tree(&self, dom: &mut Dom, node: NodeId, ctx: LabelContext, above: &Arc<Inherited>) {
        if !dom.is_element(node) {
            return;
        }
        if self.family.walks_trees() {
            let place = state::StatePlace {
                in_edge_label: ctx.in_edge_label,
                in_label: ctx.in_label,
                ..Default::default()
            };
            return self.paint_state_tree(dom, node, place, None, above);
        }
        // What the paint depends on, borrowed from the element until it is
        // painted.
        let (paint, inner) = {
            let tag = dom.tag(node).unwrap_or_default();
            let classes = dom.get_attr(node, "class").unwrap_or_default();
            let draws = draws(dom, node, has(classes, "label"));
            let key = self
                .key('l')
                .flag(ctx.in_label)
                .flag(ctx.in_edge_label)
                .number(draws as u64)
                .number(above.id())
                .attributes(own_attributes(dom, node))
                .text(tag)
                .text(classes)
                .own(dom, node);
            let paint = self.memo(key, || {
                let attributes: Vec<(usize, &str)> = own_attributes(dom, node).collect();
                Painted::below(self.label_element(tag, classes, own(dom, node).as_ref(), ctx), &attributes, draws, above)
            });
            let inner = LabelContext {
                in_label: ctx.in_label || has(classes, "label"),
                in_edge_label: ctx.in_edge_label || has(classes, "edgeLabel"),
            };
            (paint, inner)
        };
        self.put(dom, node, &paint.settled);
        expand_raw(dom, node);
        // Painting a child changes only its own subtree.
        for i in 0..dom.children(node).len() {
            let child = dom.children(node)[i];
            self.paint_label_tree(dom, child, inner, &paint.settled.inner);
        }
    }

    /// One label element's paint.
    fn label_element(&self, tag: &str, classes: &str, inline: Option<&Paint>, ctx: LabelContext) -> Paint {
        let r = &self.rules;
        let mut layers = Layers::default();
        let is_label = has(classes, "label");
        if tag == "svg" {
            layers.push((0, 1), &r.svg);
        }
        if self.family.flowchart_like() {
            match tag {
                "g" if is_label => layers.push((1, 0), &r.label),
                "rect" if ctx.in_edge_label => {
                    layers.push((1, 1), &r.edge_label_rect);
                    if ctx.in_label && has(classes, "labelBkg") {
                        layers.push((3, 1), &r.edge_label_bkg);
                    }
                    if ctx.in_label && has(classes, "labelP") {
                        layers.push((3, 1), &r.edge_label_p);
                    }
                }
                "text" if ctx.in_label => layers.push((1, 1), &r.label_text),
                _ => {}
            }
        }
        layers.resolve(inline)
    }
}

/// Where a label element stands, as the label rules test it.
#[derive(Clone, Copy)]
struct LabelContext {
    /// Inside a `.label`.
    in_label: bool,
    /// Inside an `.edgeLabel`.
    in_edge_label: bool,
}

/// `parent`'s verbatim children (icon bodies) as elements of the tree, so
/// they are painted like the rest (owned, checked markup: parsed once
/// here); markup that does not parse stays verbatim.
pub(super) fn expand_raw(dom: &mut Dom, parent: NodeId) {
    if !dom.children(parent).iter().any(|&c| dom.raw(c).is_some()) {
        return;
    }
    for child in dom.children(parent).to_vec() {
        let Some(markup) = dom.raw(child).map(str::to_owned) else {
            dom.adopt(parent, child);
            continue;
        };
        let wrapped = format!(r#"<w xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">{markup}</w>"#);
        let Ok(doc) = roxmltree::Document::parse(&wrapped) else {
            dom.adopt(parent, child);
            continue;
        };
        dom.remove(child);
        for node in doc.root_element().children() {
            append_parsed(dom, parent, node);
        }
    }
}

/// A parsed node appended to `parent`.
fn append_parsed(dom: &mut Dom, parent: NodeId, node: roxmltree::Node) {
    if let Some(text) = node.text().filter(|_| node.is_text()) {
        dom.append_text(parent, text);
        return;
    }
    if !node.is_element() {
        return;
    }
    let element = dom.append(parent, node.tag_name().name());
    for a in node.attributes() {
        let name = match a.namespace() {
            Some("http://www.w3.org/1999/xlink") => format!("xlink:{}", a.name()),
            Some("http://www.w3.org/XML/1998/namespace") => format!("xml:{}", a.name()),
            _ => a.name().to_owned(),
        };
        dom.attr(element, &name, a.value());
    }
    for child in node.children() {
        append_parsed(dom, element, child);
    }
}

/// The estimated bytes of a cached [`Shared`] beyond its key: its rules
/// and what it may resolve.
const SHARED_BYTES: usize = 64 * 1024;

/// A map of [`Shared`], which a panic while it was held leaves usable: its
/// entries are inserted whole.
fn lock<T>(map: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    map.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The graph family `diagram_type` belongs to.
fn family(diagram_type: &str) -> Family {
    match diagram_type {
        "flowchart-v2" | "flowchart-elk" | "swimlane" => Family::Flowchart,
        "agentflow" => Family::Agentflow,
        "stateDiagram" => Family::State,
        "classDiagram" => Family::Class,
        "er" => Family::Er,
        "requirement" => Family::Requirement,
        "usecase" => Family::Usecase,
        "mindmap" => Family::Mindmap,
        "block" => Family::Block,
        "kanban" => Family::Kanban,
        _ => Family::Other,
    }
}

/// The rules of a render of `diagram_type` (family `family`) with `config`
/// and the render id `id`, nothing resolved yet.
fn shared(config: &Value, family: Family, diagram_type: &str, id: &str, classes: &[crate::theme::classes::ClassDef]) -> Result<Shared> {
    // Under the render id `id` without a native theme the root has no id
    // and no rule of the stylesheet applies (`document::scoped_without_default_id`).
    let rules = if !crate::diagrams::document::scoped_without_default_id(id, config) {
        Rules {
            state: (family == Family::State).then(Box::default),
            class: (family == Family::Class).then(Box::default),
            er: (family == Family::Er).then(Box::default),
            requirement: (family == Family::Requirement).then(Box::default),
            usecase: (family == Family::Usecase).then(Box::default),
            mindmap: (family == Family::Mindmap).then(Box::default),
            block: (family == Family::Block).then(Box::default),
            kanban: (family == Family::Kanban).then(Box::default),
            ..Rules::default()
        }
    } else {
        let o = crate::theme::stylesheet::options(config, diagram_type, id);
        rules(&o, family, diagram_type, id, classes).map_err(anyhow::Error::msg)?
    };
    Ok(Shared {
        rules,
        resolved: Default::default(),
        markers: Default::default(),
    })
}

/// The rules with the theme values of `o` filled in.
fn rules(o: &Options, family: Family, diagram_type: &str, id: &str, classes: &[crate::theme::classes::ClassDef]) -> crate::theme::vars::Res<Rules> {
    let var = |name: &str| filled(&o.text(Key::name(name)));
    let value = |v: crate::theme::vars::V| filled(&to_string(&v));
    let stroke = value(nullish(o.get(Key::name("strokeWidth")), Some(1.into())))?;
    let line = var("lineColor")?;
    let mut r = Rules {
        root: Paint::checked(&crate::theme::stylesheet::root_declarations(o.config)?),
        animation_slow: animation("50s"),
        animation_fast: animation("20s"),
        thickness_normal: Paint::rule(&[("stroke-width", &format!("{stroke}px"))]),
        thickness_thick: Paint::rule(&[("stroke-width", "3.5px")]),
        pattern_solid: Paint::rule(&[("stroke-dasharray", "0")]),
        thickness_invisible: Paint::rule(&[("stroke-width", "0"), ("fill", "none")]),
        pattern_dashed: Paint::rule(&[("stroke-dasharray", "3")]),
        pattern_dotted: Paint::rule(&[("stroke-dasharray", "2")]),
        marker: Paint::rule(&[("fill", &line), ("stroke", &line)]),
        marker_cross: Paint::rule(&[("stroke", &line)]),
        svg: crate::theme::stylesheet::nested_svg_paint(o.config)?,
        ..Rules::default()
    };
    if family.flowchart_like() {
        let text = value(or(o.get(Key::name("nodeTextColor")), o.get(Key::name("textColor"))))?;
        let edge_stroke = value(nullish(o.get(Key::name("strokeWidth")), Some(2.into())))?;
        let edge_label = var("edgeLabelBackground")?;
        r.label = Paint::rule(&[("font-family", &var("fontFamily")?), ("color", &text)]);
        r.label_text = Paint::rule(&[("fill", &text), ("color", &text)]);
        r.edge_paths_path = Paint::rule(&[("stroke", &line), ("stroke-width", &format!("{edge_stroke}px"))]);
        r.flowchart_link = Paint::rule(&[("stroke", &line), ("fill", "none")]);
        r.edge_label_rect = Paint::rule(&[("opacity", "0.5"), ("fill", &edge_label)]);
        r.edge_label_bkg = Paint::rule(&[
            ("opacity", "1"),
            ("fill", &filled(&fade(&o.text(Key::name("edgeLabelBackground")), 0.5)?)?),
        ]);
        r.edge_label_p = Paint::rule(&[("opacity", "1"), ("fill", &edge_label)]);
        let node_stroke = format!("{stroke}px");
        r.node_shape = Paint::rule(&[
            ("fill", &var("mainBkg")?),
            ("stroke", &var("nodeBorder")?),
            ("stroke-width", &node_stroke),
        ]);
        r.middle = Paint::rule(&[("text-anchor", "middle")]);
        r.clickable = Paint::rule(&[("cursor", "pointer")]);
        r.anchor_path = Paint::rule(&[("fill", &format!("{line}!important")), ("stroke-width", "0"), ("stroke", &line)]);
        r.arrowhead_path = Paint::rule(&[("fill", &var("arrowheadColor")?)]);
        let cluster_border = var("clusterBorder")?;
        r.collapsed_indicator = Paint::rule(&[("fill", &cluster_border), ("stroke", "none"), ("opacity", "0.6")]);
        r.collapsed_separator = Paint::rule(&[("stroke", &cluster_border), ("stroke-width", "0.75px")]);
        r.rect_text = Paint::rule(&[("fill", "none"), ("stroke-width", "0")]);
        r.icon_label_rect = Paint::rule(&[("opacity", "0.5"), ("fill", &edge_label)]);
        r.icon_label_bkg = r.edge_label_bkg.clone();
        r.icon_label_p = r.edge_label_p.clone();
        r.cluster_text = Paint::rule(&[("fill", &var("titleColor")?)]);
        r.title = Paint::rule(&[("text-anchor", "middle"), ("font-size", "18px"), ("fill", &var("textColor")?)]);
        r.cluster_rect = Paint::rule(&[("fill", &var("clusterBkg")?), ("stroke", &cluster_border), ("stroke-width", "1px")]);
        if family == Family::Agentflow {
            // `diagrams/agentflow/styles.ts`' own values.
            r.collapsed_indicator = Paint::rule(&[
                ("fill", &var("nodeBorder")?),
                ("stroke", "none"),
                ("stroke-width", "0"),
                ("opacity", "0.5"),
            ]);
            r.collapsed_separator = Paint::rule(&[("stroke-width", "0.75px")]);
            r.flow_cluster_rect = Paint::rule(&[("fill", "none"), ("stroke", &cluster_border), ("stroke-width", "0.75px")]);
            let (kinds, containers) = crate::theme::stylesheet::agentflow_slots(o)?;
            let slot = |(color, fill): &crate::theme::stylesheet::SlotPaint| -> crate::theme::vars::Res<Paint> {
                let color = filled(color)?;
                Ok(match fill {
                    Some(f) => Paint::rule(&[("stroke", &color), ("fill", &filled(f)?)]),
                    None => Paint::rule(&[("stroke", &color)]),
                })
            };
            r.agentflow_kinds = kinds.iter().map(|(k, p)| Ok((*k, slot(p)?))).collect::<crate::theme::vars::Res<_>>()?;
            r.agentflow_containers = containers
                .iter()
                .map(|(n, p)| Ok((*n, slot(p)?)))
                .collect::<crate::theme::vars::Res<_>>()?;
        }
        r.slots = (if family == Family::Flowchart {
            crate::theme::stylesheet::flowchart_slots(o)?
        } else {
            vec![]
        })
        .into_iter()
        .map(|(color, fill)| {
            let color = filled(&color)?;
            let fill = fill.map(|f| filled(&f)).transpose()?;
            let stroke_fill = |fill: &Option<String>| match fill {
                Some(f) => Paint::rule(&[("stroke", &color), ("fill", f)]),
                None => Paint::rule(&[("stroke", &color)]),
            };
            Ok(Slot {
                cluster: stroke_fill(&fill),
                collapsed_group: stroke_fill(&fill),
                collapsed_indicator: Paint::rule(&[("fill", &color)]),
                collapsed_separator: Paint::rule(&[("stroke", &color)]),
                lane_rect: stroke_fill(&fill),
                lane_second_path: Paint::rule(&[("stroke", &color)]),
                lane_first_path: fill.as_ref().map_or_else(Paint::default, |f| Paint::rule(&[("stroke", f)])),
            })
        })
        .collect::<crate::theme::vars::Res<_>>()?;
    }
    if family.flowchart_like() || matches!(family, Family::Class | Family::Block | Family::Kanban) {
        r.label_icon = Paint::rule(&[
            ("display", "inline-block"),
            ("height", "1em"),
            ("overflow", "visible"),
            ("vertical-align", "-0.125em"),
        ]);
        r.label_icon_path = Paint::rule(&[("fill", "currentColor"), ("stroke", "revert"), ("stroke-width", "revert")]);
    }
    if family != Family::Other {
        // The shared tail.
        let svg_id = format!("#{id}");
        let paint = if o.truthy(Key::name("useGradient")) {
            format!("url({svg_id}-gradient)")
        } else {
            var("nodeBorder")?
        };
        let shadow = filled(&crate::theme::stylesheet::drop_shadow(o, &svg_id)?)?;
        r.look_rect = Paint::rule(&[("stroke", &paint), ("filter", &shadow)]);
        r.look_swimlane_rect = Paint::rule(&[("filter", "none")]);
        if diagram_type == "swimlane" {
            r.lane_rect = Paint::rule(&[("stroke", &format!("{}!important", var("clusterBorder")?))]);
            r.lane_look_rect = Paint::rule(&[("filter", "none")]);
        }
        r.look_path = Paint::rule(&[("stroke", &paint), ("stroke-width", &format!("{stroke}px"))]);
        r.look_outer_path = Paint::rule(&[("filter", &shadow)]);
        r.look_solid_line_path = Paint::rule(&[("stroke", &var("nodeBorder")?), ("filter", "none")]);
        r.look_circle = Paint::rule(&[("stroke", &paint), ("filter", &shadow)]);
        r.look_icon = Paint::rule(&[("fill", &paint), ("filter", &shadow)]);
    }
    if family == Family::State {
        r.state = Some(Box::new(state::StateRules::new(o, &format!("#{id}"))?));
        r.tree_bkg = Paint::rule(&[("opacity", "1"), ("fill", "none")]);
        r.tree_p = Paint::rule(&[("opacity", "1"), ("fill", &var("edgeLabelBackground")?)]);
    }
    if family == Family::Er {
        r.er = Some(Box::new(entity::ErRules::new(o)?));
        r.tree_bkg = Paint::rule(&[("opacity", "1"), ("fill", &filled(&crate::theme::stylesheet::er_labels(o)?.0)?)]);
        r.tree_p = Paint::rule(&[("opacity", "1"), ("fill", "none")]);
    }
    if family == Family::Requirement {
        r.requirement = Some(Box::new(entity::RequirementRules::new(o)?));
        r.tree_bkg = Paint::rule(&[("opacity", "1"), ("fill", &filled(&crate::theme::stylesheet::requirement_label_bkg(o))?)]);
        r.tree_p = Paint::rule(&[("opacity", "1"), ("fill", "none")]);
    }
    if family == Family::Kanban {
        r.kanban = Some(Box::new(kanban::KanbanRules::new(o)?));
    }
    if family == Family::Block {
        r.block = Some(Box::new(block::BlockRules::new(o)?));
        r.tree_bkg = Paint::rule(&[("opacity", "1"), ("fill", &var("edgeLabelBackground")?)]);
        r.tree_p = Paint::rule(&[("opacity", "1"), ("fill", "none")]);
    }
    if family == Family::Mindmap {
        r.mindmap = Some(Box::new(mindmap::MindmapRules::new(o, &format!("#{id}"))?));
    }
    if family == Family::Usecase {
        r.usecase = Some(Box::new(usecase::UsecaseRules::new(o)?));
        let label = var("edgeLabelBackground")?;
        r.tree_bkg = Paint::rule(&[("opacity", "1"), ("fill", &label)]);
        r.tree_p = Paint::rule(&[("opacity", "1"), ("fill", &label)]);
    }
    if family == Family::Class {
        r.class = Some(Box::new(class::ClassRules::new(o)?));
        r.tree_bkg = Paint::rule(&[("opacity", "1"), ("fill", &var("mainBkg")?)]);
        r.tree_p = Paint::rule(&[("opacity", "1"), ("fill", "none")]);
    }
    r.classes = user_classes(classes)?;
    let look = crate::looks::of(o.config);
    r.look_name = Some(look.name);
    r.reshapes = look.reshapes();
    let svg_id = format!("#{id}");
    for rule in look.paint {
        let declarations = rule
            .declarations
            .iter()
            .map(|(name, value)| {
                Ok((
                    *name,
                    fill_template(value, &|name| if name == "svgId" { svg_id.clone() } else { o.text(Key::name(name)) })?,
                ))
            })
            .collect::<crate::theme::vars::Res<Vec<_>>>()?;
        let pairs: Vec<(&str, &str)> = declarations.iter().map(|(n, v)| (*n, v.as_str())).collect();
        r.look_paints.push((rule.target, Paint::rule(&pairs)));
    }
    Ok(r)
}

/// A look value with its `${name}` references filled by `lookup`, as the
/// template fills them ([`filled`]).
fn fill_template(value: &str, lookup: &dyn Fn(&str) -> String) -> crate::theme::vars::Res<String> {
    let mut out = String::new();
    let mut rest = value;
    while let Some(at) = rest.find("${") {
        out.push_str(&rest[..at]);
        let end = rest[at..].find('}').ok_or("an unclosed look reference")? + at;
        out.push_str(&lookup(&rest[at + 2..end]));
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    filled(&out)
}

/// The shape tags a look that redraws shapes names as `data-shape`.
pub(super) const RESHAPED_TAGS: [&str; 6] = ["rect", "polygon", "polyline", "circle", "ellipse", "line"];

/// The user's classes as their rules hold them.
fn user_classes(classes: &[crate::theme::classes::ClassDef]) -> crate::theme::vars::Res<Vec<UserClass>> {
    let paint = |declarations: &[(String, String, bool)]| -> crate::theme::vars::Res<Paint> {
        let mut paint = Paint::default();
        for (name, value, important) in declarations {
            let value = filled(value)?;
            paint.layer(&Paint::rule(&[(name, &if *important { format!("{value}!important") } else { value })]));
        }
        Ok(paint)
    };
    crate::theme::classes::class_declarations(classes)?
        .iter()
        .map(|class| {
            Ok(UserClass {
                name: class.id.clone(),
                children: paint(&class.shapes)?,
                tspan: paint(&class.texts)?,
            })
        })
        .collect()
}

/// `.edge-animation-*{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash ${speed} linear infinite;stroke-linecap:round}`.
fn animation(speed: &str) -> Paint {
    Paint::rule(&[
        ("stroke-dasharray", "9,5!important"),
        ("stroke-dashoffset", "900"),
        ("animation", &format!("dash {speed} linear infinite")),
        ("stroke-linecap", "round"),
    ])
}
