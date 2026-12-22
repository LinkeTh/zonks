use super::*;

#[test]
fn declarations_layer_in_the_cascades_precedence() {
    let theme = Paint::of(&[("fill", "#fff"), ("stroke", "#333"), ("stroke-width", "1px")]);
    let hot = Paint::from_style("fill:#f96;stroke:#f00 !important");
    let cold = Paint::from_style("fill:#00f");
    let inline = Paint::from_style("fill:red;stroke:blue");
    let classes = theme.over(&hot).over(&cold);
    let p = classes.clone().over(&inline);
    // The inline style beats a plain class value, not an important one.
    assert_eq!(p.get("fill"), Some("red"));
    assert_eq!(p.get("stroke"), Some("#f00"));
    // Unset properties keep the theme's.
    assert_eq!(p.get("stroke-width"), Some("1px"));
    // A later class beats an earlier one.
    assert_eq!(classes.get("fill"), Some("#00f"));
}

#[test]
fn declarations_css_drops_are_left_out() {
    let p = Paint::from_style("fill:notacolour;stroke:#333 !important !important;color:red;padding:4px;animation:dash 5s");
    assert_eq!(p.get("fill"), None);
    assert_eq!(p.get("stroke"), None);
    assert_eq!(p.get("color"), Some("red"));
    assert_eq!(p.get("padding"), None);
    assert_eq!(p.get("animation"), Some("dash 5s"));
}

#[test]
fn records_write_attributes_and_leave_inherited_values_out() {
    let mut dom = Dom::new("svg");
    let g = dom.append(Dom::ROOT, "g");
    let rect = dom.append(g, "rect");
    let group = Paint::of(&[("fill", "#333")]);
    let own = Paint::of(&[("fill", "#333"), ("stroke", "red"), ("opacity", "0.5"), ("animation", "dash 5s")]);
    group.write(&mut dom, g, None);
    own.write(&mut dom, rect, Some(&group));
    assert_eq!(
        dom.markup(Dom::ROOT),
        r##"<svg><g fill="#333"><rect stroke="red" opacity="0.5" style="animation: dash 5s"></rect></g></svg>"##
    );
}

#[test]
fn arrowheads_stand_where_the_marker_drew_them() {
    // An `ARROW` marker at the end of a downward path.
    let spec = MarkerSpec {
        view_box: Some((0.0, 0.0, 10.0, 10.0)),
        reference: (10.0, 5.0),
        size: (10.0, 10.0),
        stroke_units: false,
        orient: Orient::Auto,
        aspect: None,
        bounds: Some((0.0, 0.0, 10.0, 10.0)),
    };
    let mut dom = Dom::new("svg");
    let path = dom.append(Dom::ROOT, "path");
    let end = EdgeEnd {
        x: 0.0,
        y: 20.0,
        angle: 90.0,
        start: false,
    };
    let g = arrowhead(&mut dom, path, "marker x", &spec, end, 1.0);
    dom.append(g, "path");
    assert_eq!(
        dom.markup(Dom::ROOT),
        r#"<svg><path></path><g class="marker x" transform="matrix(0,1,-1,0,5,10)"><path></path></g></svg>"#
    );
    // Content that may leave the viewport is clipped by a nested one.
    let spec = MarkerSpec { bounds: None, ..spec };
    let mut dom = Dom::new("svg");
    let path = dom.append(Dom::ROOT, "path");
    arrowhead(
        &mut dom,
        path,
        "marker",
        &spec,
        EdgeEnd {
            angle: 0.0,
            x: 20.0,
            y: 0.0,
            start: false,
        },
        1.0,
    );
    assert_eq!(
        dom.markup(Dom::ROOT),
        r#"<svg><path></path><g class="marker" transform="translate(20,0)"><svg x="-10" y="-5" width="10" height="10" viewBox="0 0 10 10" overflow="hidden"></svg></g></svg>"#
    );
}

#[test]
fn class_declarations_are_important() {
    let theme = Paint::of(&[("fill", "#fff")]);
    let class = Paint::from_style("fill:#f96").important();
    // A class's (important) value beats a plain inline one, not an important one.
    let classed = theme.over(&class);
    assert_eq!(classed.clone().over(&Paint::from_style("fill:red")).get("fill"), Some("#f96"));
    assert_eq!(classed.over(&Paint::from_style("fill:red !important")).get("fill"), Some("red"));
}

#[test]
fn declarations_go_where_the_post_pass_puts_them() {
    let p = Paint::from_style("shape-rendering:crispEdges;stroke:revert;stroke-dasharray: 1, 0;rx:5px;padding:2px");
    assert_eq!(p.get("stroke-dasharray"), Some("1, 0"));
    let mut dom = Dom::new("svg");
    let rect = dom.append(Dom::ROOT, "rect");
    p.write(&mut dom, rect, None);
    assert_eq!(
        dom.markup(Dom::ROOT),
        r#"<svg><rect stroke-dasharray="1, 0" shape-rendering="crispEdges" style="stroke: revert; rx: 5px"></rect></svg>"#
    );
    // A later plain value moves a keyword out of `style`.
    let p = p.over(&Paint::of(&[("stroke", "red")]));
    assert_eq!(p.get("stroke"), Some("red"));
    // Within one block an important declaration beats a later plain one.
    assert_eq!(Paint::from_style("fill:red !important;fill:blue").get("fill"), Some("red"));
}

#[test]
fn an_inline_var_takes_its_fallback() {
    let mut dom = Dom::new("svg");
    let path = dom.append(Dom::ROOT, "path");
    dom.attr(path, "style", "stroke-width: var(--w, 2px); fill: var(--f)");
    inline_styles(&mut dom, path, &|_, _| None);
    assert_eq!(dom.markup(Dom::ROOT), r#"<svg><path stroke-width="2px"></path></svg>"#);
}

/// What the label writers declare is written as the same text in a
/// `style` attribute is, with and without a rule under it.
#[test]
fn declarations_are_written_as_their_style_text_is() {
    let cases: &[&[(&'static str, &str)]] = &[
        &[
            ("font-family", "\"trebuchet ms\", verdana"),
            ("font-size", "16px"),
            ("text-anchor", "start"),
            ("fill", "rgb(1, 2, 3)"),
            ("opacity", "0.5"),
        ],
        &[("width", "16px"), ("height", "16px"), ("color", "red")],
        &[("font-family", ""), ("fill", "notacolour"), ("stroke", "none")],
        &[("stroke", "revert"), ("fill", "var(--f, blue)"), ("opacity", "var(--o)")],
        &[("font-family", "a; opacity: 0.2"), ("fill", "red !important"), ("stroke", "blue")],
        &[("font-family", "\"open"), ("fill", "red")],
        &[("font-family", "f(a"), ("fill", "red")],
    ];
    let rule = Paint::from_style("fill:#333;font-size:12px;cursor:pointer");
    for case in cases {
        for rule in [None, Some(&rule)] {
            let written = |set: &dyn Fn(&mut Dom, NodeId)| {
                let mut dom = Dom::new("svg");
                let text = dom.append_with(Dom::ROOT, "text", &[("class", "c"), ("fill", "currentColor"), ("x", "0")]);
                set(&mut dom, text);
                inline_styles(&mut dom, text, &|_, _| rule.cloned());
                dom.markup(Dom::ROOT)
            };
            let style: Vec<String> = case.iter().map(|(name, value)| format!("{name}: {value};")).collect();
            let expected = written(&|dom, text| dom.attr(text, "style", style.join(" ")));
            let declared = written(&|dom, text| case.iter().for_each(|(name, value)| dom.declare(text, name, value)));
            assert_eq!(declared, expected, "{case:?}");
        }
    }
}
