use super::{Label, Paints};
use crate::output::paint::{assert_paint, captured_rule};

/// Each element kind's paint is the pinned Mermaid's rule for it.
#[test]
fn paints_are_mermaids_rules() {
    const MODULE: &str = "diagrams/ishikawa/ishikawaStyles.ts";
    let rule = |selector: &str| captured_rule(MODULE, selector).1;
    let (config, _) = captured_rule(MODULE, ".ishikawa .ishikawa-arrow");
    let p = Paints::of(&config).unwrap();
    let bone = rule(".ishikawa .ishikawa-spine,#probe-svg .ishikawa .ishikawa-branch,#probe-svg .ishikawa .ishikawa-sub-branch");
    assert_paint(&p.bone, &bone, "bones");
    let mut sub: Vec<(String, String)> = bone.into_iter().filter(|(n, _)| n != "stroke-width").collect();
    sub.extend(rule(".ishikawa .ishikawa-sub-branch"));
    assert_paint(&p.sub_branch, &sub, "sub-branch");
    for (selector, paint) in [
        (".ishikawa .ishikawa-arrow", &p.arrow),
        (".ishikawa .ishikawa-head", &p.head),
        (".ishikawa .ishikawa-label-box", &p.label_box),
        (".ishikawa text", &p.text),
        (".ishikawa .ishikawa-head-label", &p.label(Label::Head)),
        (".ishikawa .ishikawa-label.up", &p.up),
        (".ishikawa .ishikawa-label.down", &p.down),
        (".ishikawa .ishikawa-label.cause", &p.cause),
        (".ishikawa .ishikawa-label.align", &p.align),
        (".ishikawa .ishikawa-label", &p.label),
    ] {
        assert_paint(paint, &rule(selector), selector);
    }
}

/// The render is Mermaid 13's structure: no stylesheet or `<marker>`, the
/// rules' paint on the elements, the arrowheads drawn in place.
#[test]
fn renders_write_the_paint_and_draw_arrowheads_in_place() {
    let options = crate::Options {
        embed_fonts: false,
        ..Default::default()
    };
    let svg = crate::render_with("ishikawa-beta\n  Problem\n    Cause\n      Sub", &options).unwrap();
    assert!(
        !svg.contains("<style") && !svg.contains("<marker") && !svg.contains("marker-start"),
        "{svg}"
    );
    assert!(svg.contains(r#"class="mermaid mermaid-ishikawa""#), "{svg}");
    assert!(
        svg.contains(r##"<path d="M 10 0 L 0 5 L 10 10 Z" class="ishikawa-arrow" fill="#333333"></path>"##),
        "{svg}"
    );
    assert!(
        svg.contains(r##"class="ishikawa-sub-branch" "##)
            && svg.contains(r##"fill="none" stroke="#333333" stroke-width="1"></line><g class="marker" transform="##),
        "{svg}"
    );
    assert!(svg.contains(r##"<text class="ishikawa-label cause" text-anchor="middle" "##), "{svg}");
}
