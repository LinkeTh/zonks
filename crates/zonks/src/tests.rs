use super::*;

/// Shapes whose text is part of the shape (class and entity boxes, laid
/// out again when they grow) and the small pseudo-state symbols (which keep
/// their measured size under a crowd of connectors, `fixed_size`) are never
/// painted scaled: no text stretches and the start state keeps its disc.
/// The value of the inherited property `name` at `node` as the SVG states
/// it: its own attribute or its nearest ancestor's.
pub(crate) fn effective<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.ancestors().find_map(|n| n.attribute(name))
}

#[test]
fn boxes_with_their_own_text_and_symbols_are_never_scaled() {
    let lines = |head: &str, line: &str| {
        let mut source = format!("{head}\n");
        for i in 0..30 {
            source.push_str(&line.replace("{i}", &i.to_string()));
            source.push('\n');
        }
        source
    };
    for source in [
        lines("classDiagram\ndirection LR\nclass A {\n+int a\n+go() void\n}", "A --> B : r{i}"),
        lines("erDiagram\ndirection LR\nA {\nint id PK\n}", "A ||--o{ B : r{i}"),
        lines("stateDiagram-v2", "[*] --> S{i}"),
    ] {
        let svg = render(&source, "grow").unwrap_or_else(|e| panic!("{source}: {e}"));
        assert!(!svg.contains("scale("), "{source}");
    }
}

/// The numbers of an attribute value (path data, points), in order.
fn numbers(value: &str) -> Vec<f64> {
    value
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e'))
        .filter_map(|v| v.parse().ok())
        .collect()
}

/// The node group whose `data-id` starts with `prefix`.
fn node_group<'a, 'i>(doc: &'a roxmltree::Document<'i>, prefix: &str) -> roxmltree::Node<'a, 'i> {
    doc.descendants()
        .find(|n| {
            n.has_tag_name("g")
                && n.attribute("class").is_some_and(|c| c.split(' ').any(|c| c == "node"))
                && n.attribute("data-id").is_some_and(|id| id.starts_with(prefix))
        })
        .unwrap_or_else(|| panic!("node {prefix}"))
}

/// The node group's translation and its first path's box `(x0, y0, x1, y1)`
/// (the outline of a box drawn as a fragment), in the node's coordinates.
fn node_outline(doc: &roxmltree::Document, id_part: &str) -> ((f64, f64), (f64, f64, f64, f64)) {
    let g = node_group(doc, id_part);
    let t = numbers(g.attribute("transform").unwrap());
    let d = numbers(g.descendants().find(|n| n.has_tag_name("path")).unwrap().attribute("d").unwrap());
    let (xs, ys) = (d.iter().step_by(2), d.iter().skip(1).step_by(2));
    let (x0, x1) = xs.fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let (y0, y1) = ys.fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    ((t[0], t[1]), (x0, y0, x1, y1))
}

/// A crowded class, entity or requirement box grows instead of merging
/// its connectors' ports: wider than with one connector, every connector
/// ending at its own point of the box.
#[test]
fn crowded_text_boxes_grow_and_keep_their_ports_apart() {
    let lines = |head: &str, line: &str, count: usize| {
        let mut source = format!("{head}\n");
        for i in 0..count {
            source.push_str(&line.replace("{i}", &i.to_string()));
            source.push('\n');
        }
        source
    };
    let cases = [
        ("classDiagram\nclass A {\n+int a\n+go() void\n}", "A --> B{i}", "classId-A-"),
        ("erDiagram\nA {\nint id PK\nstring name\n}", "A ||--o{ B{i} : r{i}", "entity-A-"),
        (
            "requirementDiagram\nrequirement r {\nid: 1\ntext: t\n}",
            "element e{i} {\ntype: s\n}\ne{i} - satisfies -> r",
            "r",
        ),
    ];
    for (head, line, id) in cases {
        let size = |count: usize| {
            let svg = render(&lines(head, line, count), "grow").unwrap();
            let doc = roxmltree::Document::parse(&svg).unwrap();
            let ((tx, ty), (x0, y0, x1, y1)) = node_outline(&doc, id);
            // The connectors' ends on the box.
            let near = |x: f64, y: f64| x >= tx + x0 - 12.0 && x <= tx + x1 + 12.0 && y >= ty + y0 - 12.0 && y <= ty + y1 + 12.0;
            let mut ends: Vec<(f64, f64)> = doc
                .descendants()
                .filter(|n| n.attribute("data-edge") == Some("true"))
                .flat_map(|n| {
                    let d = numbers(n.attribute("d").unwrap());
                    [(d[0], d[1]), (d[d.len() - 2], d[d.len() - 1])]
                })
                .filter(|&(x, y)| near(x, y))
                .collect();
            ends.sort_by(|a, b| a.partial_cmp(b).unwrap());
            for w in ends.windows(2) {
                assert!((w[0].0 - w[1].0).abs() + (w[0].1 - w[1].1).abs() > 1.0, "{head}: merged ends {w:?}");
            }
            assert!(!svg.contains("scale("), "{head}");
            (x1 - x0, ends.len())
        };
        let ((sparse, _), (crowded, ends)) = (size(1), size(20));
        assert_eq!(ends, 20, "{head}");
        assert!(crowded > sparse + 10.0, "{head}: {sparse} -> {crowded}");
    }
}

/// A grown class box is laid out at its new size: the dividers span the
/// whole box and the members keep the padding to its left side.
#[test]
fn grown_class_boxes_lay_out_their_compartments_at_the_grown_size() {
    let mut source = "classDiagram\nclass A {\n+int a\n+go() void\n}\n".to_owned();
    for i in 0..20 {
        source.push_str(&format!("A --> B{i}\n"));
    }
    let svg = render(&source, "grow").unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let (_, (x0, _, x1, _)) = node_outline(&doc, "classId-A-");
    let a = node_group(&doc, "classId-A-");
    let dividers: Vec<_> = a
        .descendants()
        .filter(|n| n.attribute("class").is_some_and(|c| c.starts_with("divider")))
        .collect();
    assert_eq!(dividers.len(), 2);
    for divider in dividers {
        let d = numbers(divider.descendants().find(|n| n.has_tag_name("path")).unwrap().attribute("d").unwrap());
        assert_eq!((d[0], d[2]), (x0, x1));
    }
    let members = a.descendants().find(|n| n.attribute("class") == Some("members-group text")).unwrap();
    // `class.padding`, 12 by default.
    assert!((numbers(members.attribute("transform").unwrap())[0] - (x0 + 12.0)).abs() < 1e-9);
}

/// A crowded use-case actor and ellipse grow (the actor's outline around
/// its figure, the ellipse's radii) and are drawn at that size: nothing is
/// scaled, and the label keeps its place at the centre.
#[test]
fn crowded_usecase_shapes_grow_without_scaling() {
    let cases = [
        (
            "direction TB\nactor Clerk",
            "U{i}(\"Task {i}\")\nU{i} --o Clerk",
            "usecase-Clerk",
            "rect",
            "width",
        ),
        (
            "direction LR\nCheckout(\"Checkout\")",
            "actor A{i}\nA{i} --o Checkout",
            "usecase-Checkout",
            "ellipse",
            "ry",
        ),
    ];
    for (head, line, id, tag, extent) in cases {
        let shape = |count: usize| {
            let mut source = format!("usecase-beta\n{head}\n");
            for i in 0..count {
                source.push_str(&line.replace("{i}", &i.to_string()));
                source.push('\n');
            }
            let svg = render(&source, "grow").unwrap();
            assert!(!svg.contains("scale("), "{id}");
            let doc = roxmltree::Document::parse(&svg).unwrap();
            let g = node_group(&doc, id);
            let size: f64 = g
                .descendants()
                .find(|n| n.has_tag_name(tag))
                .unwrap()
                .attribute(extent)
                .unwrap()
                .parse()
                .unwrap();
            let label = g
                .descendants()
                .find(|n| n.attribute("class").is_some_and(|c| c.split(' ').any(|c| c == "label")))
                .and_then(|n| n.attribute("transform"))
                .unwrap()
                .to_owned();
            (size, label)
        };
        let ((sparse, sparse_label), (crowded, crowded_label)) = (shape(1), shape(14));
        assert!(crowded > sparse + 10.0, "{id}: {sparse} -> {crowded}");
        assert_eq!(sparse_label, crowded_label, "{id}");
    }
}

#[test]
fn library_renders_engine_families_deterministically() {
    for (source, label) in [
        ("flowchart LR\n A[Source] --> B[Native]", "Source"),
        ("pie\n title Test\n \"A\": 2\n \"B\": 1", "Test"),
        ("packet-beta\n0-15: \"Source Port\"", "Source Port"),
    ] {
        let a = render(source, "test-id").unwrap();
        assert_eq!(a, render(source, "test-id").unwrap());
        assert!(a.contains("test-id") && a.contains(label), "{source}");
        roxmltree::Document::parse(&a).unwrap();
    }
    let error = render_with("flowchart LR\n A[unterminated", &Options::default()).unwrap_err();
    assert_eq!(error.category, ErrorCategory::Parse);
    assert!(render(">", "unknown").is_err());
}
#[test]
fn detects_diagram_types_without_rendering() {
    let d = detect("---\ntitle: T\n---\n%%{init: {}}%%\nxychart-beta\n  x-axis [a]\n").unwrap();
    assert_eq!((d.keyword.as_str(), d.family), ("xychart-beta", "xychart"));
    assert_eq!(detect("graph LR\nA-->B").unwrap().family, "flowchart-v2");
    assert_eq!(detect("flowchart-elk TD\nA-->B").unwrap().family, "flowchart-elk");
    assert_eq!(detect("railroad-ebnf-beta\nx = \"a\";").unwrap().family, "railroadEbnf");
    assert_eq!(detect("stateDiagram-v2\n[*] --> A").unwrap().family, "stateDiagram");
    assert!(detect("nonsense\n").is_none());
    assert_eq!(MERMAID_SYNTAX_VERSION, "13.0.0");
}
#[test]
fn default_widths_are_gantt_1200_and_c4_1440() {
    let with = |source: &str, width: Option<f64>, config: serde_json::Value| {
        render_with(
            source,
            &Options {
                width,
                config,
                now_unix_ms: Some(0),
                ..Options::default()
            },
        )
        .unwrap()
    };
    let none = serde_json::json!({});
    let gantt = "gantt\n dateFormat YYYY-MM-DD\n A :a, 2024-01-01, 3d\n";
    let default = with(gantt, None, none.clone());
    assert_eq!(default, with(gantt, Some(1200.0), none.clone()));
    assert_ne!(default, with(gantt, Some(800.0), none.clone()));
    assert!(default.contains("viewBox=\"0 0 1200 "), "{}", &default[..300]);
    // `gantt.useWidth` sets the chart's width over the layout width.
    let used = with(gantt, Some(1500.0), serde_json::json!({"gantt": {"useWidth": 900}}));
    assert!(used.contains("viewBox=\"0 0 900 "), "{}", &used[..300]);
    let c4 = "C4Context\n Person(a, \"A person with a rather long description\", \"Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore\")\n System(b, \"B\")\n System(c, \"C\")\n System(d, \"D\")\n System(e, \"E\")\n";
    let default = with(c4, None, none.clone());
    assert_eq!(default, with(c4, Some(1440.0), none.clone()));
    assert_ne!(default, with(c4, Some(400.0), none));
}

#[test]
fn checked_detection_reads_the_front_matter() {
    let malformed = "---\nfoo: [\n---\nflowchart LR\n A\n";
    let unchecked = detect(malformed).unwrap();
    assert_eq!(unchecked.family, "flowchart-v2");
    assert!(unchecked.keyword.is_empty());
    let e = detect_checked(malformed).unwrap_err();
    assert_eq!(e.category, ErrorCategory::Preprocess);
    assert!(e.message.contains("invalid YAML frontmatter"), "{}", e.message);
    assert_eq!(detect_checked("nonsense\n").unwrap_err().category, ErrorCategory::UnknownDiagram);
    // Preprocessing normalizes lone carriage returns. Family detection reads the original source.
    let comment = "%% comment\rpie\n";
    assert_eq!(detect(comment), None);
    assert_eq!(detect_checked(comment).unwrap_err().category, ErrorCategory::UnknownDiagram);
    let source = "---\ntitle: T\n---\n%%\ngraph TD;A-->B";
    let checked = detect_checked(source).unwrap();
    assert_eq!(checked.family, "flowchart-v2");
    assert_eq!(checked.keyword, "graph");
    assert_eq!(Some(checked), detect(source));
}
#[test]
fn render_ids_are_checked_before_the_source() {
    // An invalid ID fails first, even for a source that does not parse.
    for source in ["pie\n \"A\": 1", ">", "---\nfoo: [\n---\npie"] {
        let e = render(source, "1x").unwrap_err();
        assert_eq!(e.category, ErrorCategory::Configuration, "{source}");
        assert!(e.message.contains("render ID"), "{}", e.message);
    }
    assert!(check_render_id("a-1.b:c").is_ok());
}
#[test]
fn output_is_xml() {
    // An HTML `<br>` label and a node link.
    let source = "flowchart LR\n A[one<br>two] --> B\n click A \"https://example.com\"";
    let xml = render(source, "x").unwrap();
    roxmltree::Document::parse(&xml).unwrap();
    assert!(!xml.contains("<foreignObject"), "{xml}");
}
#[test]
fn explicit_fonts_clock_width_background_and_limits_are_enforced() {
    let source = "pie\n \"A\": 1";
    for fonts in [vec![], vec![b"bad font".to_vec()]] {
        let options = Options {
            fonts: fonts.into(),
            ..Options::default()
        };
        assert!(render_with(source, &options).is_err());
    }
    assert!(render_with(&"x".repeat(1024 * 1024 + 1), &Options::default()).is_err());
    for invalid in [
        Options {
            width: Some(0.0),
            ..Options::default()
        },
        Options {
            width: Some(f64::NAN),
            ..Options::default()
        },
        Options {
            now_unix_ms: Some(i64::MAX),
            ..Options::default()
        },
    ] {
        let error = render_with(source, &invalid).unwrap_err();
        assert_eq!(error.category, ErrorCategory::Configuration);
    }
    let painted = Options {
        background: Some("lightgray".into()),
        ..Options::default()
    };
    let svg = render_with(source, &painted).unwrap();
    let root = &svg[..svg.find('>').unwrap()];
    assert!(root.contains("background-color: lightgray;"), "{root}");
    let unsafe_color = Options {
        background: Some("red;}".into()),
        ..Options::default()
    };
    assert!(render_with(source, &unsafe_color).is_err());
}
#[test]
fn used_fonts_are_embedded_by_default() {
    let source = "pie\n \"A\": 1";
    let config = serde_json::json!({"fontFamily": "courier"});
    let plain = render_with(
        source,
        &Options {
            config: config.clone(),
            embed_fonts: false,
            ..Options::default()
        },
    )
    .unwrap();
    assert!(!plain.contains("@font-face"));
    let embedded = render_with(
        source,
        &Options {
            config,
            ..Options::default()
        },
    )
    .unwrap();
    roxmltree::Document::parse(&embedded).unwrap();
    assert!(
        embedded.contains("@font-face{font-family:\"courier\";font-weight:400;font-style:normal;src:url(data:font/ttf;base64,"),
        "{}",
        &embedded[..400]
    );
}

#[test]
fn bold_and_italic_label_faces_are_embedded() {
    let embedded = render_with(
        "flowchart LR\n A[\"`**bold** *it*`\"]",
        &Options {
            // Times (Noto Serif) has an italic face; Noto Sans Mono has none.
            config: serde_json::json!({"fontFamily": "times"}),
            embed_fonts: true,
            ..Options::default()
        },
    )
    .unwrap();
    for (weight, style) in [(400, "normal"), (700, "normal"), (400, "italic")] {
        assert!(
            embedded.contains(&format!("@font-face{{font-family:\"times\";font-weight:{weight};font-style:{style};")),
            "{weight} {style}"
        );
    }
    assert_eq!(embedded.matches("@font-face").count(), 3);
}

/// Mermaid's layout names are aliases of zonks-flow (mindmaps: of the
/// tidy tree), and other names fall back to it: each renders exactly as the
/// family's own layout.
#[test]
fn mermaid_layout_names_are_aliases() {
    let with = |layout: &str, body: &str| format!("---\nconfig:\n  layout: {layout}\n---\n{body}");
    let families = [
        ("zonks-flow", "flowchart LR\n A --> B\n B --> C"),
        ("zonks-flow", "stateDiagram-v2\n a --> b"),
        ("zonks-flow", "classDiagram\n A <|-- B"),
        ("zonks-flow", "erDiagram\n A ||--o{ B : has"),
        ("zonks-flow", "architecture-beta\n service a(server)[A]\n service b(disk)[B]\n a:R -- L:b"),
        ("zonks-flow", "swimlane-beta LR\n subgraph L1\n  a --> b\n end"),
        ("tidy-tree", "mindmap\n root\n  child"),
    ];
    for (own, body) in families {
        let expected = render(&with(own, body), "alias").unwrap();
        for alias in ["elk", "elk.stress", "dagre", "cose-bilkent", "fcose", "swimlane", "unregistered"] {
            assert_eq!(render(&with(alias, body), "alias").unwrap(), expected, "{alias}: {body}");
        }
    }
    // Mindmaps are not laid out by zonks-flow.
    let e = render(&with("zonks-flow", "mindmap\n root"), "flow").unwrap_err();
    assert_eq!(e.category, ErrorCategory::Unsupported);
}

/// Emoji, CJK and Hangul render with the `fallback-fonts` feature's bundled fallbacks;
/// without them they draw as the missing glyph, with a warning.
#[test]
fn emoji_cjk_and_hangul_need_the_fallback_fonts() {
    let source = "flowchart LR\n A[Go 🚀] --> B[日本語] --> C[한국어 ひらがな]";
    let result = render(source, "noto");
    if cfg!(feature = "fallback-fonts") {
        let svg = result.unwrap();
        roxmltree::Document::parse(&svg).unwrap();
        assert!(svg.contains("🚀") && svg.contains("日本語") && svg.contains("한국어"));
        // `↖` (Noto Emoji, Symbols 2 and Sans Math cover it) measures alike
        // before and after the rocket.
        let view_box = |label: &str| {
            let svg = render(&format!("flowchart LR\n A[\"{label}\"]"), "noto").unwrap();
            let doc = roxmltree::Document::parse(&svg).unwrap();
            doc.root_element().attribute("viewBox").unwrap().to_owned()
        };
        assert_eq!(view_box("🚀↖↖↖↖↖↖↖↖"), view_box("↖↖↖↖↖↖↖↖🚀"));
    } else {
        let (svg, warnings) = Options::default().render_with_warnings(source);
        assert!(svg.unwrap().contains("日本語"));
        assert!(
            warnings
                .iter()
                .any(|w| w.kind == WarningKind::MissingGlyph && w.message.contains("U+1F680")),
            "{warnings:?}"
        );
    }
}
#[test]
fn theme_color_limits_are_bounded() {
    use engine::MAX_THEME_COLOR_LIMIT as MAX;
    use serde_json::{Map, Value, json};
    // A palette of the most colours, as a configuration must supply beyond
    // the themes' twelve.
    let variables = |limit: Value| {
        let mut v: Map<String, Value> = (0..MAX).map(|i| (format!("cScale{i}"), json!(format!("#{:06x}", i * 0x10101)))).collect();
        v.insert("THEME_COLOR_LIMIT".into(), limit);
        Value::Object(v)
    };
    let options = |limit: Value| Options {
        config: json!({"theme": "dark", "themeVariables": variables(limit)}),
        ..Options::default()
    };
    let pie = "pie\n \"A\": 1";
    let svg = render_with(pie, &options(json!(MAX))).unwrap();
    // The pie's theme paint on its slice.
    assert!(
        svg.contains(r#"class="pieCircle" stroke="black" stroke-width="2px" opacity="0.7""#),
        "{svg}"
    );
    let refused = format!("themeVariables.THEME_COLOR_LIMIT {} exceeds the maximum of {MAX}", MAX + 1);
    let error = render_with(pie, &options(json!(MAX + 1))).unwrap_err();
    assert_eq!(error.category, ErrorCategory::Configuration);
    assert_eq!((error.message.as_str(), error.to_string()), (&*refused, refused.clone()));
    // Huge values (`Number` coerces strings) fail before any work (theme
    // derivation would count up to them).
    for (limit, shown) in [
        (json!(1e12), "1000000000000"),
        (json!(" 1e300 "), "1e300"),
        (json!("Infinity"), "Infinity"),
    ] {
        let error = render_with(pie, &options(limit.clone())).unwrap_err();
        assert_eq!(error.category, ErrorCategory::Configuration);
        assert!(error.message.contains(&format!("LIMIT {shown} exceeds")), "{error}");
        // Front matter and directives are refused alike.
        for source in [
            format!("%%{{init: {{\"theme\": \"dark\", \"themeVariables\": {{\"THEME_COLOR_LIMIT\": {limit}}}}}}}%%\nmindmap\n  root\n"),
            format!("---\nconfig:\n  themeVariables:\n    THEME_COLOR_LIMIT: {limit}\n---\ngitGraph\n  commit\n"),
        ] {
            let error = render(&source, "a").unwrap_err();
            assert_eq!(error.category, ErrorCategory::Preprocess, "{source}");
            assert!(error.message.contains(&format!("LIMIT {shown} exceeds")), "{error}");
        }
    }
}

#[test]
fn blank_subgraph_titles_paint_an_empty_cluster_label() {
    // `subgraph S[" "]` trims to an empty title, which Mermaid still paints.
    let body = "flowchart LR\n subgraph S[\" \"]\n  a --> b\n end\n c --> a";
    let svg = render(body, "blank").unwrap();
    assert!(svg.contains(r#"<g class="cluster" data-id="S""#), "{svg}");
    let label = svg.split(r#"<g class="cluster-label" transform=""#).nth(1).expect("cluster label");
    assert!(label.split_once('>').is_some_and(|(_, rest)| rest.starts_with("</g>")), "{svg}");
}

#[test]
fn nowrap_class_notes_draw_the_lines_they_are_measured_with() {
    // In courier the note is wider than the wrapping width: Mermaid's
    // `white-space: nowrap` keeps it on one line, in a box that fits it.
    let svg = render_with(
        "classDiagram\n note for C1 \"This is a outer note for C1\"\n class C1",
        &Options {
            config: serde_json::json!({"fontFamily": "courier"}),
            ..Options::default()
        },
    )
    .unwrap();
    let note = svg.split(r#"data-id="note0""#).nth(1).expect("the note");
    let text = &note[..note.find("</text>").expect("its text")];
    assert_eq!(text.matches("<tspan").count(), 1, "{text}");
    assert!(text.contains(">This is a outer note for C1</tspan>"), "{text}");
}

#[test]
fn a_left_text_align_style_starts_every_line_at_the_label_start() {
    // Probed in Mermaid 12.2.0: plain and markdown (class note) labels alike.
    let xs = |source: &str, id: &str| {
        let svg = render(source, "align").unwrap();
        let at = svg.find(&format!(r#"data-id="{id}"#)).expect("the node");
        let text = &svg[at..at + svg[at..].find("</text>").expect("its text")];
        text.split("<tspan x=\"")
            .skip(1)
            .map(|t| t[..t.find('"').unwrap()].to_owned())
            .collect::<Vec<_>>()
    };
    let flow = xs(
        "flowchart TB\n B[\"short<br>and a much longer second line\"]\n style B text-align:left",
        "flowchart-B",
    );
    assert!(flow.len() > 2 && flow.iter().all(|x| x == "0"), "{flow:?}");
    let note = xs(
        "classDiagram\n note for C1 \"short<br>and a much longer second line\"\n class C1",
        "note0",
    );
    assert!(note.len() == 2 && note.iter().all(|x| x == "0"), "{note:?}");
}

#[test]
fn text_align_styles_take_the_last_value_and_warn_on_unsupported_ones() {
    use crate::engine::{EngineSession, WarningKind};
    // The tspans' starts and the warnings of a two-line label with `style`.
    let flow = |shape: &str, style: &str| {
        let mut engine = EngineSession::new(crate::fonts::default());
        let svg = engine.render_svg(&format!("flowchart TB\n B{shape}\n style B {style}"), "align").unwrap();
        let at = svg.find(r#"data-id="flowchart-B-"#).expect("the node");
        let text = &svg[at..at + svg[at..].find("</text>").expect("its text")];
        let xs: Vec<f64> = text
            .split("<tspan x=\"")
            .skip(1)
            .map(|t| t[..t.find('"').unwrap()].parse().unwrap())
            .collect();
        (xs, engine.warnings().iter().map(|w| w.kind).collect::<Vec<_>>())
    };
    let plain = "[\"short<br>and a much longer second line\"]";
    let (left, none) = flow(plain, "text-align:left");
    assert!(left.iter().all(|&x| x == 0.0) && none.is_empty(), "{left:?}");
    let (centred, _) = flow(plain, "text-align:center");
    // The last declaration wins.
    assert_eq!(flow(plain, "text-align:left,text-align:center").0, centred);
    assert_eq!(flow(plain, "text-align:LEFT !important").0, left);
    // `right` and `end` (left to right) end every line at the box's end:
    // twice as far in as the centred line.
    let (right, none) = flow(plain, "text-align:right");
    assert!(none.is_empty());
    assert!(
        right.iter().zip(&centred).all(|(r, c)| (r - 2.0 * c).abs() < 1e-9),
        "{right:?} {centred:?}"
    );
    assert!(right[0] > 0.0);
    // (`End`: a lowercase `end` is the flowchart keyword.)
    assert_eq!(flow(plain, "text-align:End").0, right);
    // `justify` is drawn left-aligned with a warning (its last line is
    // left-aligned in a browser too).
    assert_eq!(flow(plain, "text-align:justify"), (left.clone(), vec![WarningKind::UnsupportedSetting]));
    assert_eq!(flow("[one line]", "text-align:justify").1, []);
    // A value a browser drops leaves the lines centred.
    assert_eq!(flow(plain, "text-align:sideways"), (centred, vec![WarningKind::UnsupportedSetting]));
    // A math label ignores it (its marks stay centred).
    let mut engine = EngineSession::new(crate::fonts::default());
    assert!(
        engine
            .render_svg("flowchart TB\n B[\"$$x^2$$\"]\n style B text-align:right", "align")
            .is_ok()
    );
    // So does a row of text and formulas.
    let row = "[\"area $$x^2$$\"]";
    assert_eq!(flow(row, "text-align:right"), flow(row, "text-align:center"));
    // An icon shape's paragraph padding (2 px) keeps aligned lines off the
    // label box's edges.
    let icon = "@{ icon: \"fa:user\", form: square, label: \"short<br>and a much longer second line\" }";
    let (icon_left, _) = flow(icon, "text-align:left");
    assert!(icon_left.iter().all(|&x| x == 2.0), "{icon_left:?}");
    let (icon_centred, _) = flow(icon, "text-align:center");
    let (icon_right, _) = flow(icon, "text-align:right");
    // Centred lines sit at 2 + c, right-aligned ones at 2 + 2c.
    assert!(
        icon_right
            .iter()
            .zip(&icon_centred)
            .all(|(r, c)| (r - 2.0 - 2.0 * (c - 2.0)).abs() < 1e-9),
        "{icon_right:?} {icon_centred:?}"
    );
}

#[test]
fn kanban_item_lines_start_at_the_label_start() {
    // Probed in Mermaid 12.2.0: the items' `text-align: left` label style.
    let svg = render(
        "kanban\n  Todo\n    a[short<br>and a considerably longer second line that wraps around]",
        "kanban",
    )
    .unwrap();
    let title = svg.split("<text").find(|t| t.contains(">short</tspan>")).expect("the title");
    let xs: Vec<&str> = title.split("<tspan x=\"").skip(1).map(|t| &t[..t.find('"').unwrap()]).collect();
    assert!(xs.len() > 2 && xs.iter().all(|&x| x == "0"), "{xs:?}");
}

#[test]
fn kanban_items_start_below_the_section_title_and_its_margin() {
    // `flowchart.subGraphTitleMargin.top` moves the title down; the items follow.
    let svg = render("kanban\n  todo[Todo]\n    a[Write]\n", "kanban").unwrap();
    let number = |s: &str, from: &str| -> f64 {
        let s = &s[s.find(from).unwrap() + from.len()..];
        s[..s.find([',', ')', '"']).unwrap()].trim().parse().unwrap()
    };
    let label = &svg[svg.find("class=\"cluster-label\"").unwrap()..];
    let title_y = number(&label[label.find("translate(").unwrap()..], ", ");
    let item = &svg[svg.find("data-id=\"a\"").unwrap()..];
    let item_top = number(&item[item.find("translate(").unwrap()..], ", ") + number(item, " y=\"");
    // The title's line (24 px with these fonts) ends above the item.
    assert!(title_y + 24.0 <= item_top, "title at {title_y}, item at {item_top}");
}

#[test]
fn numeric_string_title_margin_and_padding_read_as_their_numbers() {
    // `Number("30")` is 30, as in the spacing settings; these were dropped.
    let src = |v: &str| {
        format!(
            "%%{{init: {{\"flowchart\": {{\"padding\": {v}, \"subGraphTitleMargin\": {{\"top\": {v}}}}}}}}}%%\n\
             flowchart TD\n  subgraph S[Title]\n    a --> b\n  end"
        )
    };
    let number = render(&src("30"), "n").unwrap();
    assert_eq!(render(&src("\"30\""), "n").unwrap(), number);
    assert_ne!(render(&src("0"), "n").unwrap(), number);
}

#[test]
fn a_numeric_string_wrapping_width_reads_as_its_number() {
    let src = |v: &str| {
        format!(
            "%%{{init: {{\"flowchart\": {{\"wrappingWidth\": {v}}}}}}}%%\n\
             flowchart TD\n  a[\"a label long enough to wrap at a narrow width\"]"
        )
    };
    let number = render(&src("80"), "w").unwrap();
    assert_eq!(render(&src("\"80\""), "w").unwrap(), number);
    assert_ne!(render(&src("400"), "w").unwrap(), number);
}

#[test]
fn sequence_actor_menus_write_a_numeric_font_size_in_pixels() {
    // d3 writes `conf.actorFontSize` without a unit; Chromium serializes it
    // as pixels (probed in Mermaid 12.2.0).
    let svg = render(
        "sequenceDiagram\n participant A\n link A: Dashboard @ https://example.com/a\n A->>A: hi",
        "menu",
    )
    .unwrap();
    let menu = svg.split(r#"class="actorPopupMenu""#).nth(1).expect("the menu");
    let text = &menu[menu.find("<text").expect("a menu item")..];
    let style = &text[..text.find('>').unwrap()];
    assert!(style.contains(r#"font-size="16px""#), "{style}");
}

#[test]
fn sequence_per_key_font_sizes_beat_the_top_level_one() {
    // Mermaid 13 (D132/D620): a set `actorFontSize`/`messageFontSize`
    // wins over the top-level `fontSize`; an unset key follows it.
    let svg = render(
        "%%{init: {\"fontSize\": 18, \"sequence\": {\"messageFontSize\": 12, \"actorFontFamily\": \"serif\"}}}%%\nsequenceDiagram\n A->>B: hi",
        "fonts",
    )
    .unwrap();
    let style_of = |class: &str| {
        let at = svg.find(&format!("class=\"{class}\"")).unwrap_or_else(|| panic!("no {class} in {svg}"));
        let text = &svg[at..];
        text[..text.find('>').unwrap()].to_owned()
    };
    assert!(style_of("messageText").contains(r#"font-size="12px""#), "{}", style_of("messageText"));
    let actor = style_of("actor actor-box");
    assert!(
        actor.contains(r#"font-size="18px""#) && actor.contains(r#"font-family="serif""#),
        "{actor}"
    );
}

#[test]
fn a_written_code_tag_is_text() {
    // Mermaid 13 draws `<code>` as written (only Markdown code spans are
    // monospace).
    let svg = render("classDiagram\n class T\n note for T \"<code>note about mermaid</code>\"", "code").unwrap();
    assert!(svg.contains("&lt;code&gt;note about mermaid&lt;/code&gt;"), "{svg}");
    assert!(!svg.contains("font-family: monospace;"), "{svg}");
}

#[test]
fn label_images_without_a_usable_source_or_size_take_a_placeholder() {
    let render = |source: &str, id: &str| {
        let mut s = EngineSession::new(crate::fonts::default());
        s.initialize(Some(&serde_json::json!({"imageLabels": true})));
        s.render_svg(source, id)
    };
    let image = |label: &str| {
        let svg = render(&format!("flowchart LR\n A[\"{label}\"]"), "img").unwrap();
        svg.find("<image ").map(|at| svg[at..at + svg[at..].find('>').unwrap()].to_owned())
    };
    // No source, or one DOMPurify removes: an empty box, nothing drawn.
    assert_eq!(image("<img>"), None);
    assert_eq!(image("<img src='javascript:alert(1)' width='20' height='20'>"), None);
    // DOMPurify keeps `data:` URIs on images; zonks raster ones only.
    let data = image("<img src='data:image/png;base64,AAAA' width='30' height='10'>").expect("the data image");
    assert!(
        data.contains(r#"xlink:href="data:image/png;base64,AAAA""#) && data.contains(r#"height="10""#),
        "{data}"
    );
    assert_eq!(image("<img src='data:image/svg+xml,%3Csvg/%3E' width='30' height='10'>"), None);
    assert_eq!(image("<img src='data:image/s\tvg+xml,%3Csvg/%3E' width='30' height='10'>"), None);
    // A missing image inside a link writes no link, title or alt text.
    let svg = render("flowchart LR\n A[\"<a href='https://e.com' title='T'><img alt='Alt'></a>\"]", "img").unwrap();
    assert!(!svg.contains("<a ") && !svg.contains("Alt") && !svg.contains(">T<"), "{svg}");
    // Sizes are not probed: open sides are five times the font size (14 px here)
    // (Mermaid 13).
    let open = image("text <img src='https://example.com/a.png'>").expect("the linked image");
    assert!(open.contains(r#"width="70""#) && open.contains(r#"height="70""#), "{open}");
}

#[test]
fn padding_and_italic_node_styles_render_as_mermaid_draws_them() {
    // `padding` lands on the SVG shape, where it changes nothing (probed in
    // Mermaid 12.2.0): the node keeps its size.
    let with = render("flowchart TB\n A((User))\n style A padding:40", "pad").unwrap();
    let without = render("flowchart TB\n A((User))", "pad").unwrap();
    // `padding` is no SVG property: the shipped SVG drops it.
    assert!(!with.contains("padding"), "{with}");
    let viewbox = |svg: &str| svg[svg.find("viewBox=").unwrap()..][..40].to_owned();
    assert_eq!(viewbox(&with), viewbox(&without));
    // A class's `font-style: italic` reaches the state's label.
    let svg = render("stateDiagram-v2\n classDef moving font-style:italic;\n A --> B\n class A moving", "ital").unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let label_style = |name: &str| {
        doc.descendants()
            .find(|n| {
                n.has_tag_name("text")
                    && n.attribute("class").is_some_and(|c| c.contains("nodeLabel"))
                    && n.descendants().any(|t| t.text() == Some(name))
            })
            .map(|n| effective(n, "font-style"))
            .unwrap_or_else(|| panic!("label {name}"))
    };
    assert_eq!((label_style("A"), label_style("B")), (Some("italic"), Some("normal")), "{svg}");
}

#[test]
fn use_case_stereotypes_draw_a_label_above_the_name() {
    // Mermaid 12.2.0 (probed): the actor's outline grows by the stereotype
    // and 2 px, the business ellipse by its height and 2 px.
    let svg = render(
        "usecase-beta\n actor A(\"Sales agent\")@{ business: true } <<Employee>>\n Q(\"Prepare quote\")@{ business: true } <<Core>>\n A --> Q",
        "st",
    )
    .unwrap();
    assert_eq!(svg.matches(r#"<g class="label usecase-stereotype""#).count(), 2, "{svg}");
    assert!(svg.contains("«Employee»") && svg.contains("«Core»"), "{svg}");
    assert!(svg.contains(r#"y="-72" width="#) && svg.contains(r#"height="144""#), "{svg}");
    assert!(svg.contains(r#"rx="80" ry="39""#), "{svg}");
}

#[test]
fn use_case_shapes_measure_their_font_size_style() {
    // Mermaid 12.4.1 (probed in Chromium with the bundled Noto Sans,
    // `tools/chromium-captures`): the inline `font-size … !important` of
    // `labelStyle` beats the use-case stylesheet's font size, on the label,
    // the stereotype and the JSON table's title, keys and values alike.
    let svg = render_with(
        "usecase-beta\n actor Customer\n actor Staff(\"Order staff\")@{ type: hollow, business: true } <<Employee>>\n Checkout(\"Checkout\") <<Core>>\n Pay(\"Pay\")@{ business: true } <<Biz>>\n json Data@{ \"status\": \"pending\", \"total\": 29.95 }\n Customer --> Checkout\n Staff --> Pay\n Pay --> Data\n style Customer font-size:20px\n style Staff font-size:22px\n style Checkout font-size:18px\n classDef small font-size:9px\n class Pay small\n style Data font-size:17px",
        &Options {
            id: "ucfs".into(),
            ..Options::default()
        },
    )
    .unwrap();
    // A rect's x, y, width and height: the heights exact, the widths
    // within Chromium's 1/64 px rounding of the text advances.
    let rects = |class: &str| -> Vec<[f64; 4]> {
        let doc = roxmltree::Document::parse(&svg).unwrap();
        doc.descendants()
            .filter(|n| n.has_tag_name("rect") && n.attribute("class") == Some(class))
            .map(|n| ["x", "y", "width", "height"].map(|k| n.attribute(k).unwrap().parse().unwrap()))
            .collect()
    };
    let near = |actual: &[[f64; 4]], wanted: [f64; 4]| actual.iter().any(|r| (0..4).all(|i| (r[i] - wanted[i]).abs() < 0.02));
    // Actors: 121 and 144 high at the default 14 px.
    let actors = rects("usecase-actor-outline");
    assert!(near(&actors, [-56.0703125, -65.0, 112.140625, 130.0]), "{actors:?}");
    assert!(near(&actors, [-71.65625, -84.0, 143.3125, 168.0]), "{actors:?}");
    assert!(svg.contains(r#"font-size="20px""#) && svg.contains(r#"font-size="22px""#), "{svg}");
    // Ellipses: ry 38 and 39 at the default 12 px.
    assert!(svg.contains(r#"rx="80" ry="47""#), "{svg}");
    assert!(svg.contains(r#"rx="80" ry="34.5""#), "{svg}");
    // The JSON table: 29 px rows at the default 14 px.
    let border = rects("label-container usecase-json-border");
    assert!(near(&border, [-74.484375, -51.25, 148.96875, 102.5]), "{border:?}");
    let keys = rects("usecase-json-cell usecase-json-key-cell");
    assert_eq!(keys.len(), 2, "{keys:?}");
    assert!(keys.iter().all(|k| near(&[*k], [-73.484375, 0.0, 64.609375, 33.5])), "{keys:?}");
    // An unmeasurable size is measured at the inherited size, with a warning.
    assert!(render("usecase-beta\n A(Alpha)\n style A font-size:1.5em", "ucfs").is_ok());
}

#[test]
fn use_case_json_table_borders_take_parse_float_of_the_stroke_width() {
    // Mermaid 12.4.1 (probed in Chromium): `numericStrokeWidth` is
    // `parseFloat` of the raw value, 1 unless finite and nonnegative; the
    // `style` keeps the value as written. The table's inner box is 136 × 58.
    for (value, border) in [
        ("2.5px", 2.5),
        ("2em", 2.0),
        ("4rem", 4.0),
        ("50%", 50.0),
        ("1.5", 1.5),
        (".5px", 0.5),
        ("1e1px", 10.0),
        ("3px !important", 3.0),
        ("calc(3px)", 1.0),
        ("-2px", 1.0),
        ("abc", 1.0),
    ] {
        let svg = render(
            &format!("usecase-beta\n json T@{{ \"a\": \"b\" }}\n style T stroke-width:{value}"),
            "ucsw",
        )
        .unwrap_or_else(|e| panic!("{value}: {e}"));
        let n = crate::svg::common::number;
        let expected = format!(
            r##"<rect class="label-container usecase-json-border" x="{}" y="{}" width="{}" height="{}""##,
            n(-68.0 - border),
            n(-29.0 - border),
            n(136.0 + border * 2.0),
            n(58.0 + border * 2.0),
        );
        assert!(svg.contains(&expected), "{value}: {expected}\n{svg}");
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let rect = doc
            .descendants()
            .find(|n| n.attribute("class") == Some("label-container usecase-json-border"))
            .unwrap();
        assert_eq!(
            (effective(rect, "fill"), rect.attribute("filter"), effective(rect, "stroke")),
            (Some("#ffffff"), Some("url(#ucsw-drop-shadow)"), Some("#28253D")),
            "{value}: {svg}"
        );
        // The renderer writes a value with `!important` with a second one,
        // which CSS drops as invalid, and so does the shipped output: only
        // the geometry is checked for it.
        assert_eq!(
            effective(rect, "stroke-width") == Some(value),
            !value.contains("!important"),
            "{value}: {svg}"
        );
    }
}

/// `htmlLabels` (top-level or `flowchart.htmlLabels`) is accepted and
/// ignored: every label takes the one (HTML) label layout.
#[test]
fn html_labels_false_renders_like_the_default() {
    for body in [
        "flowchart LR\n subgraph S[\"Group\"]\n  a[\"*x*<br>y\"] -- edge --> b@{ shape: tri }\n end",
        "usecase-beta\n actor U(\"User\") <<Employee>>\n L(\"Log in\")\n U --> L",
        "erDiagram\n A {\n  *__List~int~x__* name\n }",
        "requirementDiagram\nrequirement \"a<br/>bbbbbbbb\" {\nid: 1\n}\n",
        "kanban\n  a[A]\n",
        "classDiagram\n class C1 {\n  +int x\n }",
    ] {
        let default = render(body, "h").unwrap_or_else(|e| panic!("{body}: {e}"));
        for config in ["htmlLabels: false", "flowchart:\n    htmlLabels: false", "htmlLabels: true"] {
            let set = render(&format!("---\nconfig:\n  {config}\n---\n{body}"), "h").unwrap_or_else(|e| panic!("{config}: {body}: {e}"));
            assert_eq!(set, default, "{config}: {body}");
        }
    }
}

#[test]
fn use_case_stereotypes_are_drawn_as_written_without_the_label_classes() {
    let svg = render("usecase-beta\n actor A(\"`Sales`\") <<*Core*>>", "stmd").unwrap();
    let stereotype = &svg[svg.find(r#"<g class="label usecase-stereotype""#).unwrap()..];
    let stereotype = &stereotype[..stereotype.find("</g>").unwrap()];
    assert!(
        stereotype.contains("\u{ab}*Core*\u{bb}") && !stereotype.contains("italic"),
        "{stereotype}"
    );
    assert!(!stereotype.contains("markdown-node-label"), "{stereotype}");
}

#[test]
fn device_shapes_and_composites_render_in_flowcharts() {
    // Mermaid 12.4.1 (probed, padding 15, a 120 × 21 label).
    let svg = render(
        "flowchart LR\n a@{ shape: console, label: \"Run import\" }\n b@{ shape: browser, label: \"Run import\" }\n c@{ shape: bucket, label: \"Run import\" }\n d@{ shape: composite, label: \"Run import\" }\n style d fill:#f00",
        "dev",
    )
    .unwrap();
    assert!(
        svg.contains(r#"<rect x="-75" y="-35.5" width="150" height="71" rx="12" ry="12""#),
        "{svg}"
    );
    assert!(svg.contains(r#"class="console-glyph""#) && svg.contains("&gt;_</text>"), "{svg}");
    assert!(
        svg.contains(r#"class="browser-address-bar" x="-31" y="-30.5" width="94" height="10""#),
        "{svg}"
    );
    assert!(
        svg.contains(r#"d="M-75,-19.5 L-54,31.5 A54,12 0 0 0 54,31.5 L75,-19.5 A75,12 0 0 0 -75,-19.5 Z""#),
        "{svg}"
    );
    // Composites ignore flowchart styles and write no `style` (`node.style ?? null`).
    assert!(
        svg.contains(r#"<rect class="basic cluster composite label-container" x="-67.5" y="-18" width="135" height="36""#),
        "{svg}"
    );
}

/// A C4 label line left empty (`nonMarkdownToLines` of two `<br/>` in a
/// row) is an outer tspan without words that keeps its line index.
#[test]
fn empty_c4_label_lines_keep_their_index() {
    let svg = render("C4Context\n Person(a, \"A<br/><br/>B\", \"x\")\n", "c4").unwrap();
    let xml = roxmltree::Document::parse(&svg).unwrap();
    let name = xml.descendants().find(|e| e.attribute("class") == Some("c4-name")).unwrap();
    let rows: Vec<(&str, usize)> = name
        .descendants()
        .filter(|e| e.attribute("class") == Some("text-outer-tspan row"))
        .map(|e| (e.attribute("y").unwrap(), e.children().filter(|c| c.is_element()).count()))
        .collect();
    assert_eq!(rows, [("-0.1em", 1), ("1em", 0), ("2.1em", 1)]);
}

#[test]
fn fonts_that_cannot_be_embedded_leave_the_svg_as_rendered() {
    // OS/2 fsType 0x0002: restricted license embedding.
    let mut font = crate::fonts::default().bytes().next().unwrap().to_vec();
    let record = font.windows(4).position(|tag| tag == b"OS/2").unwrap();
    let table = u32::from_be_bytes(font[record + 8..record + 12].try_into().unwrap()) as usize;
    font[table + 8..table + 10].copy_from_slice(&2u16.to_be_bytes());
    let source = "gitGraph\n  commit\n";
    let options = |embed_fonts| Options {
        fonts: crate::fonts::FontSet::new(vec![font.clone()]),
        embed_fonts,
        ..Options::default()
    };
    let (embedded, warnings) = options(true).render_with_warnings(source);
    assert_eq!(embedded.unwrap(), render_with(source, &options(false)).unwrap());
    let kinds: Vec<_> = warnings.iter().map(|w| w.kind).collect();
    assert_eq!(kinds, [crate::engine::WarningKind::FontsNotEmbedded], "{warnings:?}");
    assert!(warnings[0].message.contains("restricted license"), "{}", warnings[0].message);
}

/// The `data-color-id` slots of an SVG's elements of `class`.
fn color_slots(svg: &str, class: &str) -> Vec<String> {
    let doc = roxmltree::Document::parse(svg).unwrap();
    doc.descendants()
        .filter(|n| n.attribute("class").is_some_and(|c| c.split(' ').any(|c| c == class)))
        .filter_map(|n| n.attribute("data-color-id").map(str::to_owned))
        .collect()
}

/// The `stroke` and `fill` of the first rect of the (first) element of
/// `class` in colour slot `slot`.
fn slot_paint(svg: &str, class: &str, slot: &str) -> [String; 2] {
    let doc = roxmltree::Document::parse(svg).unwrap();
    let rect = doc
        .descendants()
        .find(|n| n.attribute("data-color-id") == Some(slot) && n.attribute("class").is_some_and(|c| c.split(' ').any(|c| c == class)))
        .and_then(|n| n.descendants().find(|r| r.has_tag_name("rect")))
        .unwrap_or_else(|| panic!("no {class} rect in {slot}"));
    ["stroke", "fill"].map(|k| rect.attribute(k).unwrap_or_default().to_owned())
}

#[test]
fn container_colors_colour_the_containers_of_native_themes() {
    use serde_json::json;
    let options = |config| Options {
        config,
        embed_fonts: false,
        ..Options::default()
    };
    let flow = "flowchart LR\n subgraph S\n A --> B\n end\n subgraph T\n C\n end\n B --> C";
    // Off by default.
    let plain = render_with(flow, &options(json!({"theme": "nord"}))).unwrap();
    assert!(!plain.contains("data-color-id"), "{plain}");
    // On: each subgraph takes a slot, nodes none; the slots are the series
    // colours, filled 12 % (light) or 22 % (dark) into the canvas.
    let (svg, warnings) = options(json!({"theme": "nord", "containerColors": true})).render_with_warnings(flow);
    let svg = svg.unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut slots = color_slots(&svg, "cluster");
    slots.sort();
    assert_eq!(slots, ["color-0", "color-1"]);
    assert!(color_slots(&svg, "node").is_empty());
    assert_eq!(slot_paint(&svg, "cluster", "color-0"), ["#506e92", "#d9e0e8"], "{svg}");
    let dark = render_with(flow, &options(json!({"theme": "nord-dark", "containerColors": true}))).unwrap();
    assert_eq!(slot_paint(&dark, "cluster", "color-0"), ["#88c0d0", "#425360"], "{dark}");
    // Front matter turns it on too (the key passes directive sanitizing).
    let front = format!("---\nconfig:\n  theme: nord\n  containerColors: true\n---\n{flow}");
    assert_eq!(render_with(&front, &options(json!({}))).unwrap(), svg);
    // Overridden borders: the fills follow them.
    let own = json!({"theme": "zonks", "containerColors": true, "themeVariables": {"containerBorderColors": ["#ff0000"]}});
    let own = render_with(flow, &options(own)).unwrap();
    assert_eq!(slot_paint(&own, "cluster", "color-0"), ["#ff0000", "#f6d3ca"], "{own}");
    assert_eq!(color_slots(&own, "cluster"), ["color-0", "color-0"]);
    // The colour themes colour containers anyway: the setting changes nothing.
    let redux = |extra: bool| render_with(flow, &options(json!({"theme": "redux-color", "containerColors": extra}))).unwrap();
    assert_eq!(redux(true), redux(false));
}

#[test]
fn container_colors_colour_composites_lanes_and_boundaries_only() {
    use serde_json::json;
    let options = Options {
        config: json!({"theme": "catppuccin", "containerColors": true}),
        embed_fonts: false,
        ..Options::default()
    };
    let state = render_with("stateDiagram-v2\n state Outer {\n  A --> B\n }\n C --> Outer", &options).unwrap();
    assert_eq!(color_slots(&state, "statediagram-cluster"), ["color-0"]);
    assert_eq!(slot_paint(&state, "statediagram-cluster", "color-0")[0], "#8839ef", "{state}");
    let block = render_with("block-beta\n block:group\n  a b\n end\n c", &options).unwrap();
    assert_eq!(color_slots(&block, "node"), ["color-0"]);
    // Use case: the system boundary, not the actors and use cases (which
    // only the colour themes rotate).
    let usecase = "usecase-beta\n actor User\n systemBoundary \"Shop\"\n  Buy(\"Buy\")\n end\n User --> Buy";
    let usecase = render_with(usecase, &options).unwrap();
    assert_eq!(color_slots(&usecase, "cluster"), ["color-0"]);
    assert!(color_slots(&usecase, "node").is_empty(), "{usecase}");
}

#[test]
fn agentflow_groups_rotate_container_colours_from_the_first() {
    use serde_json::json;
    let source = "agentflow-beta TB\n  flow a[\"A\"]\n    x[\"x\"]@{ shape: task }\n  end\n  flow b[\"B\"]\n    y[\"y\"]@{ shape: task }\n  end\n  flow c[\"C\"]\n    z[\"z\"]@{ shape: task }\n  end";
    // A user `borderColorArray` under a native theme does not move them.
    for variables in [
        json!({}),
        json!({"borderColorArray": ["#111111", "#222222", "#333333", "#444444", "#555555", "#666666", "#777777", "#888888", "#999999"]}),
    ] {
        let config = json!({"theme": "nord", "containerColors": true, "themeVariables": variables});
        let svg = render_with(
            source,
            &Options {
                config,
                embed_fonts: false,
                ..Options::default()
            },
        )
        .unwrap();
        let mut slots = color_slots(&svg, "cluster");
        slots.sort();
        assert_eq!(slots, ["color-0", "color-1", "color-2"], "{variables}");
    }
}

#[test]
fn container_colors_warn_where_they_cannot_apply() {
    use crate::engine::WarningKind;
    use serde_json::json;
    let flow = "flowchart LR\n subgraph S\n A\n end";
    let warnings = |config| {
        Options {
            config,
            embed_fonts: false,
            ..Options::default()
        }
        .render_with_warnings(flow)
    };
    let (svg, found) = warnings(json!({"theme": "default", "containerColors": true}));
    assert!(!svg.unwrap().contains("data-color-id"));
    assert_eq!(
        found.iter().map(|w| w.kind).collect::<Vec<_>>(),
        [WarningKind::UnsupportedSetting],
        "{found:?}"
    );
    assert!(found[0].message.contains("`default` has no container colours"), "{}", found[0].message);
    let (_, found) = warnings(json!({"theme": "nord", "containerColors": "yes"}));
    assert_eq!(
        found.iter().map(|w| w.kind).collect::<Vec<_>>(),
        [WarningKind::InvalidSetting],
        "{found:?}"
    );
    // An override that is no list of colours.
    let (_, found) = warnings(json!({"theme": "nord", "containerColors": true, "themeVariables": {"containerBorderColors": "red"}}));
    assert_eq!(
        found.iter().map(|w| w.kind).collect::<Vec<_>>(),
        [WarningKind::InvalidSetting],
        "{found:?}"
    );
    assert!(found[0].message.contains("containerBorderColors is not a list"), "{}", found[0].message);
    // A Mermaid theme with the user's own container colours (no fills).
    let own = json!({"theme": "default", "containerColors": true, "themeVariables": {"containerBorderColors": ["#123456"]}});
    let (svg, found) = warnings(own);
    assert!(found.is_empty(), "{found:?}");
    // Only the border: the fill stays the theme's cluster background.
    assert_eq!(slot_paint(&svg.unwrap(), "cluster", "color-0"), ["#123456", "#ffffde"]);
}

#[test]
fn an_unknown_theme_warns_and_names_the_theme_used() {
    use serde_json::json;
    let render = |config, source: &str| {
        Options {
            config,
            embed_fonts: false,
            ..Options::default()
        }
        .render_with_warnings(source)
    };
    let messages = |found: Vec<crate::engine::Warning>| {
        found
            .into_iter()
            .inspect(|w| assert_eq!(w.kind, crate::engine::WarningKind::InvalidSetting))
            .map(|w| w.message)
            .collect::<Vec<_>>()
    };
    let flow = "flowchart LR\n A-->B";
    let (svg, found) = render(json!({"theme": "nope"}), flow);
    // Mermaid's `initialize` derives `theme.default` for an unknown name (not
    // the default configuration's `redux-color`).
    assert_eq!(svg.unwrap(), render(json!({"theme": "default"}), flow).0.unwrap());
    assert_eq!(
        messages(found),
        ["theme `nope` is not a built-in theme; it is ignored and `default` is used"]
    );
    // A directive's or a section's unknown theme leaves the site theme.
    let (_, found) = render(
        json!({"theme": "nord"}),
        "---\nconfig:\n  theme: nordx\n  flowchart:\n    theme: 5\n---\nflowchart LR\n A-->B",
    );
    assert_eq!(
        messages(found),
        [
            "theme `nordx` is not a built-in theme; it is ignored and `nord` is used",
            "flowchart.theme `5` is not a built-in theme; it is ignored and `nord` is used",
        ]
    );
    // Built-in themes and Mermaid's `null` theme are silent.
    for theme in [json!("nord-dark"), json!("null"), json!(null)] {
        let (_, found) = render(json!({"theme": theme}), flow);
        assert!(found.is_empty(), "{theme}: {found:?}");
    }
}

#[test]
fn an_unknown_look_warns_and_names_the_look_used() {
    use serde_json::json;
    let render = |config, source: &str| {
        Options {
            config,
            embed_fonts: false,
            ..Options::default()
        }
        .render_with_warnings(source)
    };
    let messages = |found: Vec<crate::engine::Warning>| {
        found
            .into_iter()
            .inspect(|w| assert_eq!(w.kind, crate::engine::WarningKind::InvalidSetting))
            .map(|w| w.message)
            .collect::<Vec<_>>()
    };
    let flow = "flowchart LR\n A-->B";
    let (svg, found) = render(json!({"look": "nope"}), flow);
    assert_eq!(svg.unwrap(), render(json!({}), flow).0.unwrap());
    assert_eq!(
        messages(found),
        ["look `nope` is not a built-in look; it is ignored and `default` is used"]
    );
    // Front matter's unknown look leaves the site look.
    let (svg, found) = render(json!({"look": "pixel"}), "---\nconfig:\n  look: blob\n---\nflowchart LR\n A-->B");
    assert!(svg.unwrap().contains(r#"data-look="pixel""#));
    assert_eq!(messages(found), ["look `blob` is not a built-in look; it is ignored and `pixel` is used"]);
    // The native looks and Mermaid's (drawn as `default`) are silent.
    for look in [json!("pixel"), json!("classic"), json!("handDrawn"), json!("neo"), json!(null)] {
        let (_, found) = render(json!({"look": look}), flow);
        assert!(found.is_empty(), "{look}: {found:?}");
    }
}

/// Arabic draws from the bundled Noto Sans Arabic, joined, without a
/// warning; the embedded subset keeps the joining forms (jdi #450).
#[test]
fn arabic_labels_render_joined_with_the_fallback_fonts() {
    let source = "flowchart LR\n A[كتاب جديد] -->|سلام عليكم| B[\"مدرسة سؤال\"] --> C[\"محمّد شكرًا\"]";
    let (svg, warnings) = Options::default().render_with_warnings(source);
    let svg = svg.unwrap();
    if !cfg!(feature = "fallback-fonts") {
        assert!(warnings.iter().any(|w| w.kind == WarningKind::MissingGlyph), "{warnings:?}");
        return;
    }
    assert!(warnings.is_empty(), "{warnings:?}");
    let at = svg.find("font-family:\"Noto Sans Arabic\"").expect("the Arabic face is embedded");
    let data = &svg[at..];
    let data = &data[data.find("base64,").unwrap() + 7..];
    let data = &data[..data.find(['"', ')']).unwrap()];
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).unwrap();
    let font = read_fonts::FontRef::new(&bytes).unwrap();
    use read_fonts::TableProvider;
    let gsub = font.gsub().unwrap();
    let features: Vec<String> = gsub
        .feature_list()
        .unwrap()
        .feature_records()
        .iter()
        .map(|r| r.feature_tag().to_string())
        .collect();
    for tag in ["init", "medi", "fina"] {
        assert!(features.iter().any(|f| f == tag), "{tag} in {features:?}");
    }
    // More glyphs than letters: the joining forms are in the subset.
    let chars = source
        .chars()
        .filter(|c| ('\u{600}'..='\u{6ff}').contains(c))
        .collect::<std::collections::BTreeSet<_>>();
    assert!(usize::from(font.maxp().unwrap().num_glyphs()) > 2 * chars.len(), "{chars:?}");
}

/// A cluster whose base face lacks its mark renders (jdi #449): from a face
/// that has the whole cluster, else with the mark as the missing glyph and
/// a `missing-glyph` warning.
#[test]
fn clusters_their_base_face_cannot_shape_whole_render() {
    use crate::engine::{EngineSession, WarningKind};
    let render = |fonts: crate::fonts::FontSet, label: &str| {
        let mut engine = EngineSession::new(fonts);
        let svg = engine
            .render_svg(&format!("flowchart LR\n A[\"{label}\"]"), "cluster")
            .unwrap_or_else(|e| panic!("{label}: {}", e.message));
        let warnings: Vec<(WarningKind, String)> = engine.warnings().iter().map(|w| (w.kind, w.message.clone())).collect();
        (svg, warnings)
    };
    let missing = |warnings: &[(WarningKind, String)], code: &str| {
        warnings.len() == 1 && warnings[0].0 == WarningKind::MissingGlyph && warnings[0].1.contains(code)
    };
    // A Latin letter with a mark no supplied face has.
    let (_, warnings) = render(crate::fonts::default(), "a\u{1ac6}b");
    assert!(missing(&warnings, "U+1AC6"), "{warnings:?}");
    // An Arabic letter with shadda in a set whose only Arabic letters are
    // Noto Sans Math's (no shadda).
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let read = |name: &str| std::fs::read(dir.join(name)).unwrap();
    let set = crate::fonts::FontSet::new(vec![read("core/NotoSans-Regular.ttf"), read("noto/NotoSansMath-Regular.ttf")]);
    let (_, warnings) = render(set, "\u{645}\u{62d}\u{645}\u{651}\u{62f}");
    assert!(missing(&warnings, "U+0651"), "{warnings:?}");
    // A keycap: Noto Emoji has the whole sequence.
    let (svg, warnings) = render(crate::fonts::default(), "Key 1\u{fe0f}\u{20e3} step");
    if cfg!(feature = "fallback-fonts") {
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(svg.contains("unicode-range:U+31,U+20E3,U+FE0F"), "{svg}");
    }
}

/// A colour variable that is no string is dropped with a warning, as
/// Mermaid 13 does (jdi #461 wrote it as JavaScript's `String(value)`).
#[test]
fn colour_variables_of_other_types_are_dropped() {
    use serde_json::json;
    let render = |source: &str, theme: &str, vars: serde_json::Value| {
        let options = Options {
            config: json!({"theme": theme, "themeVariables": vars}),
            ..Options::default()
        };
        let (svg, warnings) = options.render_with_warnings(source);
        (svg.unwrap_or_else(|e| panic!("{source}: {e}")), warnings.len())
    };
    for source in ["flowchart LR\n  A --> B\n", "gitGraph\n  commit\n", "timeline\n  2024 : a\n  2025 : b\n"] {
        let (plain, _) = render(source, "base", json!({"useGradient": true}));
        for [start, stop] in [[json!([null]), json!(["#ff0000", "#00ff00"])], [json!(true), json!({"a": 1})]] {
            let vars = json!({"useGradient": true, "gradientStart": start, "gradientStop": stop});
            assert_eq!(render(source, "base", vars), (plain.clone(), 2), "{source}");
        }
    }
}
