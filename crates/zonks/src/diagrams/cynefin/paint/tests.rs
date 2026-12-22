use super::{Paints, Theme};
use crate::output::paint::{assert_paint, captured_rule};

/// Each element kind's paint is the pinned Mermaid's rule for it.
#[test]
fn paints_are_mermaids_rules() {
    const MODULE: &str = "diagrams/cynefin/styles.ts";
    let (config, _) = captured_rule(MODULE, ".cynefinDomain");
    let p = Paints::of(&Theme::of(&config).unwrap()).unwrap();
    for (selector, paint) in [
        (".cynefinDomain", &p.domain),
        (".cynefinDomainLabel", &p.domain_label),
        (".cynefinSubtitle", &p.subtitle),
        (".cynefinItem", &p.item),
        (".cynefinItemText", &p.item_text),
        (".cynefinItemOverflow", &p.item_overflow),
        (".cynefinBoundary", &p.boundary),
        (".cynefinCliff", &p.cliff),
        (".cynefinConfusion", &p.confusion),
        (".cynefinArrowLine", &p.arrow_line),
        (".cynefinArrowHead", &p.arrow_head),
        (".cynefinArrowLabel", &p.arrow_label),
        (".cynefinTitle", &p.title),
    ] {
        assert_paint(paint, &captured_rule(MODULE, selector).1, selector);
    }
}

/// The render is Mermaid 13's structure: no stylesheet or `<marker>`, the
/// rules' paint on the elements, the arrowhead drawn in place.
#[test]
fn renders_write_the_paint_and_draw_arrowheads_in_place() {
    let options = crate::Options {
        embed_fonts: false,
        ..Default::default()
    };
    let svg = crate::render_with("cynefin-beta\n  complex\n    \"a\"\n  complex --> clear : \"go\"", &options).unwrap();
    assert!(
        !svg.contains("<style") && !svg.contains("<marker") && !svg.contains("marker-end"),
        "{svg}"
    );
    assert!(svg.contains(r#"class="mermaid mermaid-cynefin""#), "{svg}");
    assert!(
        svg.contains(r##"class="cynefinArrowLine" d="M200,150 Q355,360 600,450" fill="none" stroke="#333333" stroke-width="2"></path><g class="marker" transform="matrix(1.126403711,0.413780955,-0.413780955,1.126403711,591.931271373,440.643952846)">"##),
        "{svg}"
    );
    assert!(
        svg.contains(r##"<path d="M 0 0 L 10 5 L 0 10 z" class="cynefinArrowHead" fill="#333333" stroke="none"></path>"##),
        "{svg}"
    );
}
