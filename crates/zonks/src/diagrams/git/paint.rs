//! The git graph's paint (Mermaid 13's SVG, jdi #697): the rules of
//! `diagrams/git/styles.js` ([`crate::theme::stylesheet::families::git`])
//! and the shared `styles.ts` root rule, resolved once per render for each
//! element kind and written by the drawing code on each element it
//! creates.
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::Paint;
use crate::theme::stylesheet::families::git::Theme;

/// Git's own root rule over `styles.ts`'s: `&{font-size:16px}` where the
/// theme's size is not one the renderer measures with.
pub(super) fn root(t: &Theme) -> Paint {
    match &t.root_font_size {
        Some(size) => Paint::checked::<&str>(&[("font-size", size)]),
        None => Paint::default(),
    }
}

/// The paint of the elements of one colour index, with the fixed rules
/// their other classes add (the indexed rules come first in the sheet).
#[derive(Default)]
pub(super) struct Slot {
    /// `rect.commit-highlight${i}` (a highlight's outer square).
    pub(super) highlight: Paint,
    /// `.commit${i}` (a bullet).
    pub(super) commit: Paint,
    /// `.commit${i}.commit-highlight-inner`.
    pub(super) highlight_inner: Paint,
    /// `.commit${i}.commit-merge` (a merge's inner circle).
    pub(super) merge: Paint,
    /// `.commit${i}.commit-reverse` (a reverse commit's cross).
    pub(super) reverse: Paint,
    /// `.branchLabelBkg.label${i}`.
    pub(super) label_bkg: Paint,
    /// `.label.branch-label${i}`.
    pub(super) branch_label: Paint,
    /// `.arrow.arrow${i}`.
    pub(super) arrow: Paint,
}

/// Every element kind's paint for one render. Without the render id the
/// stylesheet was scoped by (the renderer omits the literal id `id`, which
/// only a native theme restores, [`crate::output::restore_scope_id`]) the
/// rules style nothing: every paint is empty.
#[derive(Default)]
pub(super) struct Paints {
    slots: Vec<Slot>,
    /// The paint of a colour index past the theme's slots.
    none: Slot,
    pub(super) bullets: Paint,
    pub(super) branch: Paint,
    pub(super) commit_label: Paint,
    pub(super) commit_label_bkg: Paint,
    pub(super) tag_label: Paint,
    pub(super) tag_label_bkg: Paint,
    pub(super) tag_hole: Paint,
    pub(super) title: Paint,
}

impl Paints {
    pub(super) fn new(t: &Theme, scoped: bool) -> Self {
        if !scoped {
            return Self::default();
        }
        let slot = |s: &crate::theme::stylesheet::families::git::Slot| Slot {
            highlight: s.highlight.clone(),
            commit: s.commit.clone(),
            highlight_inner: s.commit.clone().over(&t.highlight_inner),
            merge: s.commit.clone().over(&t.commit_merge),
            reverse: s.commit.clone().over(&t.commit_reverse),
            label_bkg: s.label.clone(),
            branch_label: s.branch_label.clone(),
            arrow: s.arrow.clone().over(&t.arrow),
        };
        Paints {
            slots: t.slots.iter().map(slot).collect(),
            none: slot(&Default::default()),
            bullets: t.bullets.clone(),
            branch: t.branch.clone(),
            commit_label: t.commit_label.clone(),
            commit_label_bkg: t.commit_label_bkg.clone(),
            tag_label: t.tag_label.clone(),
            tag_label_bkg: t.tag_label_bkg.clone(),
            tag_hole: t.tag_hole.clone(),
            title: t.title.clone(),
        }
    }

    /// The paint of colour index `i`.
    pub(super) fn slot(&self, i: i64) -> &Slot {
        usize::try_from(i).ok().and_then(|i| self.slots.get(i)).unwrap_or(&self.none)
    }
}

/// `paint` written on `node`, a git element without a `style` of its own.
pub(super) fn put(dom: &mut Dom, node: NodeId, paint: &Paint) {
    if !paint.is_empty() {
        paint.write(dom, node, None);
    }
}

/// `paint` written on `node` with the element's own `style` over it
/// ([`crate::output::paint::inline_styles`]).
pub(super) fn put_styled(dom: &mut Dom, node: NodeId, paint: &Paint) {
    crate::output::paint::inline_styles(dom, node, &|_, n| (n == node).then(|| paint.clone()));
}
