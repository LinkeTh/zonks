#[test]
fn marker_indentation_is_ignored_but_other_content_is_rejected() {
    let config = serde_json::json!({});
    let parse = |asset| super::markers::marker_assets(asset, &config, "d", None);
    let compact = "<marker><path></path></marker><marker></marker>";
    let formatted = "\n<marker>\n  <path/>\n</marker>\n<marker/>\n";
    assert_eq!(parse(formatted).unwrap().markup(), compact);
    for invalid in ["<marker>label</marker>", "<marker><!-- comment --></marker>", "<?marker test?><marker/>"] {
        assert!(parse(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn marker_theme_placeholders_drop_values_a_browser_rejects() {
    let markers = r#"<path fill="MERMAID_THEME_transitionColor" d="M0"></path><circle fill="MERMAID_THEME_mainBkg" stroke-width="MERMAID_THEME_strokeWidth" r="6"></circle>"#;
    let config = serde_json::json!({"themeVariables": {"mainBkg": "#eee", "strokeWidth": 2, "transitionColor": {"a": 1}}});
    let assets = |config| super::markers::marker_assets(markers, config, "d", None).unwrap().markup();
    assert_eq!(
        assets(&config),
        r##"<path d="M0"></path><circle fill="#eee" stroke-width="2" r="6"></circle>"##
    );
    assert_eq!(assets(&serde_json::json!({})), r#"<path d="M0"></path><circle r="6"></circle>"#);
}

#[test]
fn coloured_marker_clones_paint_their_shapes() {
    let markers = r#"<marker id="d_x-pointEnd" class="marker x"><path d="M0"></path><g><circle r="1"></circle></g></marker><marker id="d_x-circleEnd"><circle fill="white" r="2"></circle></marker>"#;
    let markers = super::markers::marker_assets(markers, &serde_json::json!({}), "d", None).unwrap();
    let clone = |original: &str, fill| {
        super::markers::clone_marker(
            &markers,
            &super::edges::ColoredMarker {
                original: original.to_owned(),
                id: format!("{original}_red"),
                color: " red ".to_owned(),
                fill,
            },
        )
        .map(|f| f.markup())
    };
    assert_eq!(
        clone("d_x-pointEnd", true).unwrap(),
        r#"<marker id="d_x-pointEnd_red" class="marker x"><path d="M0" stroke="red" fill="red"></path><g><circle r="1" stroke="red" fill="red"></circle></g></marker>"#
    );
    assert!(clone("d_x-circleEnd", false).is_ok());
    // A shape with its own fill cannot take the clone's.
    assert!(clone("d_x-circleEnd", true).is_err());
    assert!(clone("d_x-missing", true).is_err());
}

#[test]
fn only_the_layouts_growth_scales_a_shape() {
    use super::nodes::grown_factor;
    // A grown outline scales by its growth; none, a sub-pixel difference
    // (a state end) or an empty outline does not.
    assert_eq!(grown_factor(40.0, 80.0), 1.5);
    assert_eq!(grown_factor(0.6, 60.0), 1.01);
    for (grown, outline) in [(0.0, 80.0), (0.5, 80.0), (0.3, 14.0), (-0.4, 14.0), (10.0, 0.0)] {
        assert_eq!(grown_factor(grown, outline), 1.0, "{grown} on {outline}");
    }
}

#[test]
fn grown_paths_scale_their_own_coordinates() {
    use super::nodes::scaled_path;
    // Relative and shorthand commands come out absolute and scaled.
    assert_eq!(
        scaled_path("M1 2 h3 v4 l1 1 z", (2.0, 0.5)).as_deref(),
        Some("M 2 1 L 8 1 L 8 3 L 10 3.5 Z")
    );
    // Arcs become curves through scaled points.
    let arc = scaled_path("M0 0 A5 5 0 0 1 10 0", (2.0, 1.0)).unwrap();
    let end: Vec<f64> = arc.rsplit(' ').take(2).map(|v| v.parse().unwrap()).collect();
    assert!(
        arc.starts_with("M 0 0 C ") && (end[1] - 20.0).abs() < 1e-9 && end[0].abs() < 1e-9,
        "{arc}"
    );
    assert_eq!(scaled_path("M0 0 X", (1.0, 1.0)), None);
}
