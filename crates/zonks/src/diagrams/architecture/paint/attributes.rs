//! The architecture diagram's paint (Mermaid 13's SVG, jdi #697): the
//! rules of `architectureStyles.ts`
//! ([`crate::theme::stylesheet::families::architecture`]) and the shared
//! `styles.ts` rules that reach its elements, written by the drawing code
//! on each element it creates.
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::Paint;
use crate::theme::stylesheet::families::architecture::Theme;

/// The paint the rules give an element of verbatim markup (an icon body)
/// by its tag: `svg{font-family;font-size}` for an `<svg>`.
pub(super) fn nested(tag: &str, t: &Theme) -> Paint {
    if tag == "svg" { t.shared.svg.clone() } else { Paint::default() }
}

/// `paint` written on `node`, an element without a `style` of its own.
pub(super) fn put(dom: &mut Dom, node: NodeId, paint: &Paint) {
    if !paint.is_empty() {
        paint.write(dom, node, None);
    }
}

/// What a shared writer drew at `node` (a label, an icon or an icon's
/// text), painted: an `<svg>` with `svg{font-family;font-size}`, the
/// icon text with `.node-icon-text{display:flex}`, each element's own
/// `style` over them ([`crate::output::paint::inline_styles`]).
pub(super) fn drawn(dom: &mut Dom, node: NodeId, t: &Theme) {
    crate::output::paint::inline_styles(dom, node, &|d, n| {
        if d.tag(n) == Some("svg") {
            return Some(t.shared.svg.clone());
        }
        let icon_text = d
            .get_attr(n, "class")
            .is_some_and(|c| c.split_ascii_whitespace().any(|c| c == "node-icon-text"));
        icon_text.then(|| t.icon_text.clone())
    });
}
