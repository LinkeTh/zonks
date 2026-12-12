//! Font Awesome references in labels drawn from registered packs (made-up
//! test outlines, not Font Awesome's).
use super::*;

/// A 640 × 640 pack (Font Awesome 7's grid) of squares.
fn pack(name: &str, icons: &[&str]) -> RegisteredIconPack {
    let icons: serde_json::Map<String, Value> = icons
        .iter()
        .map(|i| ((*i).to_owned(), json!({"body": "<path fill=\"currentColor\" d=\"M64 64h512v512H64z\"/>"})))
        .collect();
    serde_json::from_value(json!({
        "name": name,
        "data": {"prefix": name, "width": 640, "height": 640, "icons": icons}
    }))
    .unwrap()
}

fn render(packs: Vec<RegisteredIconPack>, source: &str) -> std::result::Result<String, String> {
    crate::render_with(
        source,
        &crate::Options {
            config: json!({"fontFamily": "courier"}),
            icon_packs: packs,
            ..crate::Options::default()
        },
    )
    .map_err(|e| e.message)
}

/// The numeric attribute `name` of the first `<svg class="label-icon">`.
fn icon_attr(svg: &str, name: &str) -> f64 {
    let at = svg.find("<svg class=\"label-icon\"").expect("an icon");
    let tag = &svg[at..at + svg[at..].find('>').unwrap()];
    let key = format!(" {name}=\"");
    let start = tag.find(&key).unwrap() + key.len();
    tag[start..start + tag[start..].find('"').unwrap()].parse().unwrap()
}

/// The attribute `name` of the label's first text line.
fn line(svg: &str, name: &str) -> f64 {
    let at = svg.find("<tspan x=").unwrap();
    let key = format!(" {name}=\"");
    let start = at + svg[at..].find(&key).unwrap() + key.len();
    svg[start..start + svg[start..].find('"').unwrap()].parse().unwrap()
}

/// The label font size (em).
const EM: f64 = 14.0;

#[test]
fn font_awesome_labels_draw_from_the_free_packs_in_a_fixed_box() {
    let free = || vec![pack("fa7-solid", &["car"]), pack("fa7-brands", &["git"])];
    let source = "flowchart TD\n  A[\"fa:fa-car Car\"]\n";
    let svg = render(free(), source).unwrap();
    let plain = render(free(), "flowchart TD\n  A[\" Car\"]\n").unwrap();
    // A 1.25em box before the text, the 1em square glyph centred in it,
    // its bottom 0.125em below the baseline.
    let (x, y) = (icon_attr(&svg, "x"), icon_attr(&svg, "y"));
    assert_eq!((icon_attr(&svg, "width"), icon_attr(&svg, "height")), (EM, EM));
    let start = line(&svg, "x");
    assert!((x - start - 0.125 * EM).abs() < 1e-9, "{svg}");
    assert!((y - (line(&svg, "y") + 0.125 * EM - EM)).abs() < 1e-9, "{svg}");
    assert!(svg.contains(&format!("<tspan x=\"{}\"> Car", start + 1.25 * EM)), "{svg}");
    assert!(svg.contains("viewBox=\"0 0 640 640\" overflow=\"visible\" style=\"width: 14px; height: 14px;\"><path d=\"M64 64h512v512H64z\" style=\"fill: currentColor; stroke: none;\"></path></svg>"), "{svg}");
    // The line keeps the text's height.
    assert_eq!(line(&svg, "y"), line(&plain, "y"));
    // Brands, in an edge label.
    let svg = render(free(), "flowchart TD\n  A -->|\"fab:fa-git\"| B\n").unwrap();
    assert_eq!(icon_attr(&svg, "width"), EM);
    // Other families measure labels the same way.
    let svg = render(free(), "stateDiagram-v2\n  s : fa:fa-car x\n").unwrap();
    assert!(svg.contains("class=\"label-icon\""), "{svg}");
}

#[test]
fn a_pack_named_by_the_prefix_is_mermaids_registered_icon() {
    let mut wide = pack("fa", &["car"]);
    wide.data.width = 960;
    let svg = render(vec![wide], "flowchart TD\n  A[\"fa:fa-car Car\"]\n").unwrap();
    // `getIconSVG`: 1em high, 1.5em wide, at the line start.
    assert_eq!(
        (icon_attr(&svg, "x"), icon_attr(&svg, "width"), icon_attr(&svg, "height")),
        (line(&svg, "x"), 1.5 * EM, EM)
    );
    // A label colour reaches the icon.
    let svg = render(
        vec![pack("fa7-solid", &["car"])],
        "flowchart TD\n  A[\"<span style='color: red'>fa:fa-car</span>\"]\n",
    )
    .unwrap();
    assert!(svg.contains("style=\"width: 14px; height: 14px; color: red;\""), "{svg}");
}

#[test]
fn missing_packs_icons_and_unsupported_placements_fail_explicitly() {
    let solid = || vec![pack("fa7-solid", &["car"])];
    for (packs, source, reason) in [
        (vec![], "flowchart TD\n  A[\"fa:fa-car\"]\n", "registered icon pack"),
        (
            solid(),
            "flowchart TD\n  A[\"fa:fa-bus\"]\n",
            "not in the registered icon pack `fa7-solid`",
        ),
        (solid(), "flowchart TD\n  A[\"fab:fa-car\"]\n", "`fa7-brands`"),
        (solid(), "flowchart TD\n  A[\"fal:fa-car\"]\n", "named `fal`"),
        (solid(), "flowchart TD\n  A[\"x<sup>fa:fa-car</sup>\"]\n", "superscripts"),
        (solid(), "flowchart TD\n  A[\"<i class='fa fa-car'>x</i>\"]\n", "with content"),
        (solid(), "flowchart TD\n  A[\"<i class='other'></i>\"]\n", "Font Awesome references"),
    ] {
        let e = render(packs, source).unwrap_err();
        assert!(e.contains(reason), "{source}: {e}");
    }
    // Icon shapes whose pack is not registered keep the unknown icon.
    assert!(render(solid(), "flowchart TD\n  A@{ icon: 'fa:bell' }\n").is_ok());
}

#[test]
fn iconify_json_sets_become_pack_data() {
    let set = json!({
        "prefix": "test-icons", "info": {"name": "Test"}, "lastModified": 1,
        "width": 24,
        "icons": {"a": {"body": "<path d=\"M0 0h1\"/>", "height": 12}},
        "aliases": {"b": {"parent": "a"}, "c": {"parent": "b", "width": 6}},
        "chars": {"e000": "a"}
    });
    let data = IconPackData::from_iconify_json(&set.to_string()).unwrap();
    assert_eq!((data.prefix.as_str(), data.width, data.height), ("test-icons", 24, 16));
    assert_eq!(data.icons["b"].height, Some(12));
    assert_eq!((data.icons["c"].width, data.icons["c"].height), (Some(6), Some(12)));
    // Offsets (`left`, `top`) default from the set; an icon's own and then
    // an alias's override them, as Iconify merges them.
    let mut offset = set.clone();
    offset["top"] = json!(-1);
    offset["icons"]["a"]["left"] = json!(-2);
    offset["aliases"]["c"]["top"] = json!(3);
    let data = IconPackData::from_iconify_json(&offset.to_string()).unwrap();
    assert_eq!(data.view_box(&data.icons["a"]), (-2, -1, 24, 12));
    assert_eq!(data.view_box(&data.icons["b"]), (-2, -1, 24, 12));
    assert_eq!(data.view_box(&data.icons["c"]), (-2, 3, 6, 12));
    for (change, reason) in [
        (json!({"aliases": {"b": {"parent": "a", "rotate": 1}}}), "rotate"),
        (json!({"aliases": {"b": {"parent": "x"}}}), "no known parent"),
        (json!({"aliases": {"b": {"parent": "b"}}}), "does not reach"),
        (json!({"icons": {"a": {"body": "x", "hFlip": true}}}), "hFlip"),
        (json!({"left": 0.5}), "whole number"),
        (json!({"loader": "x"}), "\"loader\""),
        (json!({"width": 1.5}), "whole number"),
        (json!({"prefix": null}), "needs a prefix"),
        (json!({"icons": {"a": {}}}), "needs a body"),
    ] {
        let mut bad = set.clone();
        for (k, v) in change.as_object().unwrap() {
            bad[k] = v.clone();
        }
        let e = format!("{:#}", IconPackData::from_iconify_json(&bad.to_string()).unwrap_err());
        assert!(e.contains(reason), "{change}: {e}");
    }
}

#[test]
fn iconify_aliases_accept_hidden_and_respect_the_budgets_before_copying() {
    let body = "<path d=\"M0 0h1\"/>";
    let set = json!({
        "prefix": "t", "icons": {"a": {"body": body}},
        "aliases": {"b": {"parent": "a", "hidden": true}, "c": {"parent": "b", "hidden": true}}
    });
    let data = IconPackData::from_iconify_json(&set.to_string()).unwrap();
    assert_eq!(data.icons["c"].body, body);
    // One 250 KB body and 1,000 aliases would copy 250 MB.
    let big = format!("<path d=\"M0 0{}\"/>", "h1".repeat(125_000));
    let aliases: serde_json::Map<String, Value> = (0..1000).map(|i| (format!("a{i}"), json!({"parent": "a"}))).collect();
    let set = json!({"prefix": "t", "icons": {"a": {"body": big}}, "aliases": aliases});
    let e = format!("{:#}", IconPackData::from_iconify_json(&set.to_string()).unwrap_err());
    assert!(e.contains("budget"), "{e}");
    let aliases: serde_json::Map<String, Value> = (0..5000).map(|i| (format!("a{i}"), json!({"parent": "a"}))).collect();
    let set = json!({"prefix": "t", "icons": {"a": {"body": body}}, "aliases": aliases});
    let e = format!("{:#}", IconPackData::from_iconify_json(&set.to_string()).unwrap_err());
    assert!(e.contains("inventory"), "{e}");
}

#[test]
fn icon_size_and_paint_resist_the_stylesheet() {
    let solid = || vec![pack("fa7-solid", &["car"])];
    // The measured 40px is inline, over `.label-icon { height: 1em }` and
    // the nested viewport's font size.
    let svg = render(solid(), "flowchart TD\n  A[\"fa:fa-car x\"]\n  style A font-size:40px\n").unwrap();
    assert_eq!(icon_attr(&svg, "height"), 40.0, "{svg}");
    assert!(svg.contains("style=\"width: 40px; height: 40px;\""), "{svg}");
    // Subgraph titles and edge labels: the paths carry their own paint,
    // which cluster and edge rules on `path` cannot override.
    let svg = render(
        solid(),
        "flowchart TD\n  subgraph S[\"fa:fa-car Header\"]\n    A\n  end\n  A -->|fa:fa-car| B\n",
    )
    .unwrap();
    assert_eq!(svg.matches("class=\"label-icon\"").count(), 2, "{svg}");
    assert_eq!(svg.matches("style=\"fill: currentColor; stroke: none;\"").count(), 2, "{svg}");
}

#[test]
fn many_references_to_a_large_icon_stop_at_the_render_budget() {
    let mut big = pack("fa7-solid", &["big"]);
    let d = format!("M0 0{}z", "h123456.125".repeat(8_000));
    big.data.icons.get_mut("big").unwrap().body = format!("<path d=\"{d}\"/>");
    let label = "fa:fa-big ".repeat(60);
    let e = render(vec![big], &format!("flowchart TD\n  A[\"{label}\"]\n")).unwrap_err();
    assert!(e.contains("budget"), "{e}");
}

#[test]
fn other_icon_features_keep_their_fallbacks_unless_a_pack_has_the_icon() {
    let solid = || vec![pack("fa7-solid", &["car"])];
    for source in [
        "flowchart TD\n  A@{ icon: 'fa:bell' }\n",
        "architecture-beta\n  service a(server)[A]\n  service b(fa:bell)[B]\n",
        "treeView-beta\n  docs/\n    a icon(file)\n    b icon(fa:bell)\n",
        "usecase-beta\n  actor I(\"I\")@{ icon: \"fa:user\" }\n  U(\"U\")\n  I --> U\n",
    ] {
        let without = render(vec![], source).unwrap();
        assert_eq!(render(solid(), source).unwrap(), without, "{source}");
    }
    // A flowchart icon shape draws the pack's icon (`getIconSVG`), in
    // place of the unknown icon, centred by its content box.
    let fa = || vec![pack("fa", &["bell", "user"])];
    let svg = render(fa(), "flowchart TD\n  A@{ icon: 'fa:bell' }\n").unwrap();
    assert!(
        svg.contains(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"48\" height=\"48\" viewBox=\"0 0 640 640\"><path fill=\"currentColor\" d=\"M64 64h512v512H64z\"/></svg>"
        ),
        "{svg}"
    );
    assert!(!svg.contains("ArialMT"), "{svg}");
    // The other families draw it too, `getIconSVG`'s size each.
    let body = "viewBox=\"0 0 640 640\"><path fill=\"currentColor\" d=\"M64 64h512v512H64z\"/></svg>";
    for (source, size) in [
        ("architecture-beta\n  service b(fa:bell)[B]\n", 80),
        ("architecture-beta\n  group g(fa:bell)[G]\n  service b(server)[B] in g\n", 30),
        ("treeView-beta\n  b icon(fa:bell)\n", 14),
        // A bare name takes the fallback prefix `fa`; the symbol is no fallback.
        ("usecase-beta\n  actor I(\"I\")@{ icon: \"user\" }\n  U(\"U\")\n  I --> U\n", 42),
    ] {
        let svg = render(fa(), source).unwrap();
        let drawn = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" {body}");
        assert!(svg.contains(&drawn), "{source}: {svg}");
        assert!(!svg.contains("usecase-actor-icon-fallback"), "{source}: {svg}");
    }
    // Architecture's built-in pack replaces a registered one of its name.
    let source = "architecture-beta\n  service b(server)[B]\n";
    assert_eq!(
        render(vec![pack("mermaid-architecture", &["server"])], source).unwrap(),
        render(vec![], source).unwrap()
    );
}

#[test]
fn each_drawn_icon_counts_once_whatever_the_measurement_passes() {
    // 24 references of about 99 KB fit the 4 MiB budget once, not twice.
    let mut big = pack("fa7-solid", &["big"]);
    let d = format!("M0 0{}z", "h123456.123456".repeat(7_000));
    big.data.icons.get_mut("big").unwrap().body = format!("<path d=\"{d}\"/>");
    let label = "fa:fa-big ".repeat(24);
    for source in [
        format!("flowchart TD\n  A[\"{label}\"]\n"),
        format!("flowchart TD\n  A -->|\"{label}\"| B\n"),
    ] {
        let svg = render(vec![big.clone()], &source).unwrap();
        assert_eq!(svg.matches("class=\"label-icon\"").count(), 24);
    }
}

#[test]
fn embedded_fonts_ignore_label_icons() {
    let svg = crate::render_with(
        "flowchart TD\n  A[\"fa:fa-car Car\"]\n",
        &crate::Options {
            icon_packs: vec![pack("fa7-solid", &["car"])],
            embed_fonts: true,
            ..crate::Options::default()
        },
    )
    .unwrap();
    assert!(svg.contains("class=\"label-icon\"") && svg.contains("@font-face"));
    // Only the text's faces: the icon's object character takes none.
    let plain = crate::render_with(
        "flowchart TD\n  A[\"Car\"]\n",
        &crate::Options {
            embed_fonts: true,
            ..crate::Options::default()
        },
    )
    .unwrap();
    assert_eq!(svg.matches("@font-face").count(), plain.matches("@font-face").count());
}

#[test]
fn requirement_node_styles_replace_a_label_icon_path_style_in_place() {
    // `selectAll('path').attr('style', nodeStyles)` sets the style of every
    // path in the box, the label icon's included, in place.
    let source = "---\nconfig:\n  htmlLabels: true\n  themeVariables:\n    requirementEdgeLabelBackground: '#eee'\n---\nrequirementDiagram\n  requirement \"fa:fa-car r\" {\n    id: 1\n  }\n  style \"fa:fa-car r\" fill:#f9f\n";
    let svg = render(vec![pack("fa7-solid", &["car"])], source).unwrap();
    roxmltree::Document::parse(&svg).expect("well-formed");
    // The icon path's own style is replaced by the node styles.
    assert!(svg.contains(r#"<path d="M64 64h512v512H64z" style="fill:#f9f !important">"#), "{svg}");
}
