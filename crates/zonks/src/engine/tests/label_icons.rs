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

/// The nested `<svg>` elements whose `viewBox` is `view_box`, each with
/// its elements' tag and the attributes `names` asks for (a shape's `fill`
/// and `stroke`: also as it inherits them).
fn icons(svg: &str, view_box: &str, names: &[&str]) -> Vec<Vec<(String, Vec<Option<String>>)>> {
    let doc = roxmltree::Document::parse(svg).unwrap_or_else(|e| panic!("{e}\n{svg}"));
    doc.descendants()
        .filter(|n| n.has_tag_name("svg") && n.attribute("viewBox") == Some(view_box))
        .map(|icon| {
            icon.descendants()
                .skip(1)
                .filter(roxmltree::Node::is_element)
                .map(|n| {
                    let value = |name: &str| match name {
                        "fill" | "stroke" if !n.has_tag_name("g") => crate::tests::effective(n, name),
                        _ => n.attribute(name),
                    };
                    let values = names.iter().map(|name| value(name).map(str::to_owned)).collect();
                    (n.tag_name().name().to_owned(), values)
                })
                .collect()
        })
        .collect()
}

/// A `(tag, values)` entry of [`icons`].
fn drawn(tag: &str, values: &[Option<&str>]) -> (String, Vec<Option<String>>) {
    (tag.to_owned(), values.iter().map(|v| v.map(str::to_owned)).collect())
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
    assert!(
        svg.contains("viewBox=\"0 0 640 640\" overflow=\"visible\"")
            && (svg.contains("style=\"height: 14px; width: 14px\"") || svg.contains("style=\"width: 14px; height: 14px\"")),
        "{svg}"
    );
    assert_eq!(
        icons(&svg, "0 0 640 640", &["d", "fill", "stroke"]),
        [[drawn("path", &[Some("M64 64h512v512H64z"), Some("currentColor"), Some("none")])]],
        "{svg}"
    );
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
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let icon = doc.descendants().find(|n| n.attribute("class") == Some("label-icon")).unwrap();
    assert_eq!(crate::tests::effective(icon, "color"), Some("red"), "{svg}");
}

/// A reference no registered pack holds is shown as written with a
/// `missing-icon` warning (Mermaid 13's `ICON_NOT_RENDERED`), as is one in
/// a superscript; an `<i>` with content or another class still fails.
#[test]
fn missing_icons_are_shown_as_written() {
    let solid = || vec![pack("fa7-solid", &["car"])];
    let rendered = |packs: Vec<RegisteredIconPack>, source: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        for pack in packs {
            session.register_icon_pack(pack).unwrap();
        }
        session.initialize(Some(&json!({"fontFamily": "courier"})));
        let svg = session.render_svg(source, "i");
        let warnings: Vec<_> = session.warnings().iter().map(|w| (w.kind, w.message.clone())).collect();
        (svg, warnings)
    };
    for (packs, source, written, kind, reason) in [
        (
            vec![],
            "flowchart TD\n  A[\"fa:fa-car\"]\n",
            "fa:fa-car",
            WarningKind::MissingIcon,
            "registered icon pack",
        ),
        (
            solid(),
            "flowchart TD\n  A[\"fa:fa-bus\"]\n",
            "fa:fa-bus",
            WarningKind::MissingIcon,
            "not in the registered icon pack `fa7-solid`",
        ),
        (
            solid(),
            "flowchart TD\n  A[\"fab:fa-car\"]\n",
            "fab:fa-car",
            WarningKind::MissingIcon,
            "`fa7-brands`",
        ),
        (
            solid(),
            "flowchart TD\n  A[\"fal:fa-car\"]\n",
            "fal:fa-car",
            WarningKind::MissingIcon,
            "named `fal`",
        ),
        // Mermaid 13's duotone prefix: a pack named `fad` or nothing.
        (
            solid(),
            "flowchart TD\n  A[\"fad:fa-car\"]\n",
            "fad:fa-car",
            WarningKind::MissingIcon,
            "named `fad`",
        ),
        (
            solid(),
            "flowchart TD\n  A[\"x<sup>fa:fa-car</sup>\"]\n",
            "fa:fa-car",
            WarningKind::UnsupportedMarkup,
            "superscript",
        ),
    ] {
        let (svg, warnings) = rendered(packs, source);
        let svg = svg.unwrap_or_else(|e| panic!("{source}: {e}"));
        assert!(svg.contains(written) && !svg.contains("label-icon\""), "{source}: {svg}");
        assert_eq!(warnings.len(), 1, "{source}: {warnings:?}");
        assert_eq!(warnings[0].0, kind, "{source}: {warnings:?}");
        assert!(warnings[0].1.contains(reason), "{source}: {warnings:?}");
    }
    // A registered `fad` pack draws.
    let (svg, warnings) = rendered(vec![pack("fad", &["car"])], "flowchart TD\n  A[\"fad:fa-car\"]\n");
    assert!(svg.unwrap().contains("class=\"label-icon\""));
    assert!(warnings.is_empty(), "{warnings:?}");
    // Icon shapes whose pack is not registered keep the unknown icon.
    assert!(render(solid(), "flowchart TD\n  A@{ icon: 'fa:bell' }\n").is_ok());
}

/// Bodies are rebuilt to the drawable shapes as Mermaid 13 does; what
/// that drops or repaints warns once.
#[test]
fn label_icon_bodies_outside_the_shapes_draw_simplified() {
    let pack: RegisteredIconPack = serde_json::from_value(json!({
        "name": "fa", "data": {"prefix": "fa", "width": 24, "height": 24, "icons": {
            "car": {"body": "<defs><linearGradient id=\"g\"/></defs><rect width=\"24\" height=\"24\" fill=\"url(#g)\"/><image href=\"x.png\"/>"},
            "bus": {"body": "<g fill=\"red\"><circle cx=\"12\" cy=\"12\" r=\"8\"/></g>"}
        }}
    }))
    .unwrap();
    let mut session = EngineSession::new(crate::fonts::default());
    session.register_icon_pack(pack).unwrap();
    session.initialize(Some(&json!({"fontFamily": "courier"})));
    let svg = session
        .render_svg("flowchart TD\n  A[\"fa:fa-car\"] --> B[\"fa:fa-bus\"]\n", "i")
        .unwrap();
    // Each element carries its own paint; the group's moves to its shapes.
    assert_eq!(
        icons(&svg, "0 0 24 24", &["width", "r", "fill", "stroke"]),
        [
            vec![drawn("rect", &[Some("24"), None, Some("currentColor"), Some("none")])],
            vec![
                drawn("g", &[None, None, None, None]),
                drawn("circle", &[None, Some("8"), Some("#ff0000"), Some("none")]),
            ],
        ],
        "{svg}"
    );
    assert!(!svg.contains("x.png") && !svg.contains("linearGradient"), "{svg}");
    let warnings: Vec<_> = session.warnings().iter().map(|w| (w.kind, w.message.as_str())).collect();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].0, WarningKind::UnsupportedMarkup);
    assert!(warnings[0].1.contains("`fa:car`") && warnings[0].1.contains("simplified"), "{warnings:?}");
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
    assert!(
        svg.contains("style=\"height: 40px; width: 40px\"") || svg.contains("style=\"width: 40px; height: 40px\""),
        "{svg}"
    );
    // Subgraph titles and edge labels: the paths carry their own paint,
    // which cluster and edge rules on `path` cannot override.
    let svg = render(
        solid(),
        "flowchart TD\n  subgraph S[\"fa:fa-car Header\"]\n    A\n  end\n  A -->|fa:fa-car| B\n",
    )
    .unwrap();
    assert_eq!(svg.matches("class=\"label-icon\"").count(), 2, "{svg}");
    let own = drawn("path", &[Some("currentColor"), Some("none")]);
    assert_eq!(icons(&svg, "0 0 640 640", &["fill", "stroke"]), [[own.clone()], [own]], "{svg}");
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
    // The body as written (`fill`, then `d`); the stylesheet may only add paint after.
    let body = "<path fill=\"currentColor\" d=\"M64 64h512v512H64z\"";
    let sized = |size: u32| format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 640 640\"");
    let icon = &svg[svg.find(&sized(48)).unwrap_or_else(|| panic!("{svg}"))..];
    assert!(icon[icon.find('>').unwrap() + 1..].starts_with(body), "{svg}");
    assert_eq!(icons(&svg, "0 0 640 640", &[]), [[drawn("path", &[])]], "{svg}");
    assert!(!svg.contains("ArialMT"), "{svg}");
    // The other families draw it too, `getIconSVG`'s size each.
    for (source, size) in [
        ("architecture-beta\n  service b(fa:bell)[B]\n", 80),
        ("architecture-beta\n  group g(fa:bell)[G]\n  service b(server)[B] in g\n", 30),
        ("treeView-beta\n  b icon(fa:bell)\n", 14),
        // A bare name takes the fallback prefix `fa`; the symbol is no fallback.
        ("usecase-beta\n  actor I(\"I\")@{ icon: \"user\" }\n  U(\"U\")\n  I --> U\n", 42),
    ] {
        let svg = render(fa(), source).unwrap();
        let icon = &svg[svg.find(&sized(size)).unwrap_or_else(|| panic!("{source}: {svg}"))..];
        assert!(icon[icon.find('>').unwrap() + 1..].starts_with(body), "{source}: {svg}");
        assert_eq!(icons(&svg, "0 0 640 640", &[]), [[drawn("path", &[])]], "{source}: {svg}");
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
    // The icon path's own paint is replaced by the node styles.
    assert_eq!(
        icons(&svg, "0 0 640 640", &["d", "fill", "style"]),
        [[drawn("path", &[Some("M64 64h512v512H64z"), Some("#f9f"), None])]],
        "{svg}"
    );
    assert!(!svg.contains("currentColor"), "{svg}");
}

/// Every family draws `fa:` icons (Mermaid 13), so text that only looks
/// like one warns nothing.
#[test]
fn text_without_an_icon_reference_warns_nothing() {
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"fontFamily": "courier"})));
    // A sequence label without a reference warns nothing.
    session.render_svg("sequenceDiagram\n  A->>B: fa-car\n", "i").unwrap();
    assert!(session.warnings().is_empty());
}

/// Sequence labels (messages, notes, participants, boxes, block labels)
/// draw icons from the registered packs (Mermaid 13's label path).
#[test]
fn sequence_labels_draw_icons() {
    let source = "sequenceDiagram\n  box fa:fa-car Cars\n  participant A as fa:fa-car Alice\n  end\n  A->>B: fa:fa-car go\n  Note over B: fa:fa-car note\n  loop fa:fa-car each\n    B->>A: ok\n  end\n";
    let svg = render(vec![pack("fa7-solid", &["car"])], source).unwrap();
    // The box, the participant (top and bottom), the message, the note and
    // the loop title.
    assert_eq!(svg.matches("<svg class=\"label-icon\"").count(), 6, "{svg}");
    assert!(!svg.contains("fa:fa-car"), "{svg}");
    // Without a pack: shown as written, with the label path's warning.
    let mut session = EngineSession::new(crate::fonts::default());
    session.initialize(Some(&json!({"fontFamily": "courier"})));
    let svg = session.render_svg("sequenceDiagram\n  A->>B: fa:fa-car go\n", "i").unwrap();
    assert!(svg.contains("fa:fa-car go"), "{svg}");
    assert!(
        session.warnings().iter().all(|w| w.kind == WarningKind::MissingIcon),
        "{:?}",
        session.warnings()
    );
}

/// The `x`, `y` of a `translate(x, y)` after `at` in `svg`.
fn translate_after(svg: &str, at: usize) -> (f64, f64) {
    let start = at + svg[at..].find("translate(").unwrap() + "translate(".len();
    let inner = &svg[start..start + svg[start..].find(')').unwrap()];
    let (x, y) = inner.split_once(',').unwrap();
    (x.trim().parse().unwrap(), y.trim().parse().unwrap())
}

/// Mindmap `::icon(…)` (Mermaid 13): the glyph from the registered packs,
/// 40 px in a 50 px slot before the label (a circle's above it), the node
/// grown by the slot; Font Awesome references fall back to the Free packs.
#[test]
fn mindmap_icons_draw_in_a_slot_beside_the_label() {
    let node = |svg: &str, id: &str| -> String {
        let at = svg.find(&format!("data-id=\"node_{id}\"")).unwrap();
        let end = svg[at..].find("<g class=\"node ").map_or(svg.len(), |e| at + e);
        svg[at..end].to_owned()
    };
    let width = |node: &str| -> f64 {
        let at = node.find("width=\"").unwrap() + 7;
        node[at..at + node[at..].find('"').unwrap()].parse().unwrap()
    };
    let packs = || vec![pack("fa7-solid", &["book"]), pack("mdi", &["fire"])];
    let plain = render(packs(), "mindmap\n  root\n    a[Alpha]\n").unwrap();
    for reference in ["fa fa-book", "fa:book", "fas:fa-book", "mdi:fire", "mdi mdi-fire"] {
        let source = format!("mindmap\n  root\n    a[Alpha]\n    ::icon({reference})\n");
        let svg = render(packs(), &source).unwrap();
        roxmltree::Document::parse(&svg).expect("well-formed");
        let a = node(&svg, "1");
        assert!(a.contains("<g class=\"mindmap-icon node-icon-0\""), "{reference}: {a}");
        assert!(a.contains("<svg width=\"40\" height=\"40\" viewBox=\"0 0 640 640\""), "{reference}: {a}");
        assert!(a.contains("M64 64h512v512H64z"), "{reference}: {a}");
        // The rect grows by the slot; the label moves over by half of it,
        // and the icon ends where the label's slot ends.
        assert_eq!(width(&a) - width(&node(&plain, "1")), 50.0, "{reference}");
        let label = translate_after(&a, a.find("class=\"label\"").unwrap());
        let plain_label = translate_after(&node(&plain, "1"), node(&plain, "1").find("class=\"label\"").unwrap());
        assert_eq!(label.0 - plain_label.0, 25.0, "{reference}");
        let icon = translate_after(&a, a.find("class=\"mindmap-icon").unwrap());
        assert_eq!(icon.0, label.0 - 45.0, "{reference}");
    }
    // A circle puts its icon above the label.
    let svg = render(packs(), "mindmap\n  root((Root))\n  ::icon(fa fa-book)\n").unwrap();
    let root = node(&svg, "0");
    assert!(root.contains("<g class=\"mindmap-icon node-icon--1\""), "{root}");
    let label = translate_after(&root, root.find("class=\"label\"").unwrap());
    let icon = translate_after(&root, root.find("class=\"mindmap-icon").unwrap());
    assert!(icon.1 + 40.0 <= label.1 + 1e-9, "{root}");
}

/// An `::icon(…)` no registered pack holds, or in no form Mermaid 13 reads,
/// is shown as written in its slot, with a `missing-icon` warning.
#[test]
fn mindmap_icons_without_a_glyph_are_shown_as_written() {
    for (packs, reference) in [
        (vec![], "fa fa-book"),
        (vec![pack("fa7-solid", &["car"])], "fa fa-book"),
        (vec![], "star"),
    ] {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&json!({"fontFamily": "courier"})));
        for p in packs {
            session.register_icon_pack(p).unwrap();
        }
        let svg = session
            .render_svg(&format!("mindmap\n  root\n    a\n    ::icon({reference})\n"), "i")
            .unwrap();
        assert!(svg.contains(&format!(">{reference}</text>")), "{svg}");
        assert!(svg.contains("<text class=\"mindmap-icon\""), "{svg}");
        let warnings: Vec<_> = session.warnings().iter().map(|w| w.kind).collect();
        assert_eq!(warnings, [WarningKind::MissingIcon], "{reference}");
    }
}

/// An `<i>` with a class that is no empty icon reference is italic text, as
/// in Mermaid 13; an empty one draws nothing.
#[test]
fn classed_italics_that_are_no_icons_draw_as_italic_text() {
    let label = |label: &str| {
        let mut session = EngineSession::new(crate::fonts::default());
        let svg = session.render_svg(&format!("flowchart LR\n  a[\"{label}\"]\n"), "x").unwrap();
        let text = &svg[svg.find("<text").unwrap()..svg.find("</text>").unwrap()];
        let tspans = text.split_once("<tspan").unwrap().1.split_once('>').unwrap().1;
        tspans.trim_end_matches("</tspan>").to_owned()
    };
    for class in ["foo", "", "mdi mdi-home", "fa fa-car", "fa fa-car foo"] {
        assert_eq!(label(&format!("<i class='{class}'>x</i>")), "<tspan font-style=\"italic\">x", "{class}");
    }
    for class in ["foo", "", "mdi mdi-home", "fa fa-car foo"] {
        assert_eq!(label(&format!("<i class='{class}'></i>x")), "x", "{class}");
    }
    assert_eq!(label("<i class='fa fa-car'></i>x"), "fa:fa-carx");
}
