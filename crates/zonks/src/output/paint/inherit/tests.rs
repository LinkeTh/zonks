use super::*;

fn arc(p: Settled) -> Arc<Inherited> {
    p.inner
}

fn written(s: &Settled) -> Vec<(&str, &str)> {
    s.attributes.iter().map(|(n, v)| (*n, &**v)).collect()
}

/// A group stating the fill, a stroke width and a font size, in a document
/// whose root states a fill and a font size.
fn group() -> Arc<Inherited> {
    let root = Paint::of(&[("fill", "#333"), ("font-size", "16px")]);
    let values = Paint::of(&[("fill", "red"), ("stroke-width", "2px"), ("font-size", "14px")]);
    let group = hoist(&values, &root, &Arc::default());
    assert_eq!(written(&group), [("fill", "red"), ("stroke-width", "2px"), ("font-size", "14px")]);
    arc(group)
}

#[test]
fn an_inherited_value_is_left_off() {
    let s = settle(
        &Paint::of(&[("fill", "red"), ("stroke", "blue"), ("stroke-width", "2px")]),
        &[],
        Draws::Shape,
        &group(),
    );
    assert_eq!(written(&s), [("stroke", "blue")]);
    // An attribute the painter would set again goes.
    let s = settle(
        &Paint::of(&[("fill", "red"), ("stroke-width", "2px")]),
        &[(0, "currentColor")],
        Draws::Shape,
        &group(),
    );
    assert_eq!((written(&s), &*s.removed), (vec![], &["fill"][..]));
}

#[test]
fn an_element_without_a_value_keeps_the_one_it_had() {
    // A shape draws with the fill and stroke, not with the font.
    let s = settle(&Paint::default(), &[], Draws::Shape, &group());
    assert_eq!(written(&s), [("fill", "#333"), ("stroke-width", "1")]);
    let s = settle(&Paint::default(), &[], Draws::All, &group());
    assert_eq!(written(&s), [("fill", "#333"), ("stroke-width", "1"), ("font-size", "16px")]);
    // A group leaves it to its content, one level down as well.
    let s = settle(&Paint::default(), &[], Draws::Nothing, &group());
    assert_eq!(written(&s), []);
    let inner = settle(&Paint::default(), &[], Draws::All, &s.inner);
    assert_eq!(written(&inner), [("fill", "#333"), ("stroke-width", "1"), ("font-size", "16px")]);
    // What a shape's stroke refers to: the font of a relative width.
    let s = settle(&Paint::of(&[("fill", "red"), ("stroke-width", "0.1em")]), &[], Draws::Shape, &group());
    assert_eq!(written(&s), [("stroke-width", "0.1em"), ("font-size", "16px")]);
}

#[test]
fn an_elements_own_attribute_is_its_value() {
    let s = settle(&Paint::default(), &[(0, "none")], Draws::Shape, &group());
    assert_eq!(written(&s), [("stroke-width", "1")]);
    let child = settle(&Paint::of(&[("fill", "red")]), &[], Draws::Shape, &s.inner);
    assert_eq!(written(&child), [("fill", "red")]);
}

#[test]
fn a_deferring_group_leaves_its_values_to_the_content() {
    let s = settle(&Paint::of(&[("fill", "blue"), ("stroke", "green")]), &[], Draws::Deferred, &group());
    // Nothing states a stroke above: stated here.
    assert_eq!(written(&s), [("stroke", "green")]);
    let text = settle(&Paint::of(&[("font-size", "14px")]), &[], Draws::All, &s.inner);
    assert_eq!(written(&text), [("fill", "blue"), ("stroke-width", "1")]);
}

#[test]
fn css_wide_keywords_refer_to_the_value_the_parent_had() {
    let paint = Paint::of(&[("fill", "inherit"), ("stroke", "revert"), ("stroke-width", "unset")]);
    let s = settle(&paint, &[], Draws::Shape, &group());
    assert_eq!(written(&s), [("fill", "#333"), ("stroke-width", "1")]);
    assert_eq!(s.style, "stroke: revert");
    let s = settle(&paint, &[], Draws::Shape, &Arc::default());
    assert_eq!(written(&s), [("fill", "inherit")]);
    assert_eq!(s.style, "stroke: revert; stroke-width: unset");
}

#[test]
fn below_a_shorthand_nothing_is_known() {
    let s = settle(&Paint::from_style("font: 20px serif"), &[], Draws::Nothing, &group());
    let text = settle(&Paint::of(&[("fill", "red"), ("font-size", "14px")]), &[], Draws::All, &s.inner);
    assert_eq!(written(&text), [("fill", "red"), ("font-size", "14px")]);
}

#[test]
fn a_group_states_only_values_an_element_can_undo() {
    let root = Paint::of(&[("fill", "#333")]);
    let values = Paint::of(&[
        ("fill", "currentColor"),
        ("stroke", "url(#gradient)"),
        ("color", "red"),
        ("font-family", "serif"),
        ("opacity", "0.5"),
        ("text-anchor", "start"),
    ]);
    // `color` and `font-family`: the root says none, so none can be restored.
    assert_eq!(written(&hoist(&values, &root, &Arc::default())), [("text-anchor", "start")]);
}
