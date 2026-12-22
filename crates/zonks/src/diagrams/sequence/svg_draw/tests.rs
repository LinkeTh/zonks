/// The widths of the block label tabs (`labelBox` polygons), in drawing
/// order.
fn tab_widths(source: &str) -> Vec<f64> {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap();
    svg.split("<polygon points=\"")
        .skip(1)
        .filter(|p| p[..p.find('>').unwrap()].contains("class=\"labelBox\""))
        .map(|p| {
            let xs: Vec<f64> = p[..p.find('"').unwrap()]
                .split(' ')
                .map(|xy| xy.split(',').next().unwrap().parse().unwrap())
                .collect();
            xs[1] - xs[0]
        })
        .collect()
}

const BLOCKS: &str = "sequenceDiagram
  loop every minute
    A->>B: ping
  end
  critical connect
    A->>B: connect
  end
";

#[test]
fn an_unset_label_tab_grows_with_its_label() {
    let widths = tab_widths(BLOCKS);
    // "loop" fits Mermaid's 50 px; "critical" does not in Noto.
    assert_eq!(widths[0], 50.0, "{widths:?}");
    assert!(widths[1] > 50.0 && widths[1] < 75.0, "{widths:?}");
    assert_eq!(widths[1], widths[1].round(), "{widths:?}");
}

#[test]
fn a_label_tab_stops_at_the_cap() {
    let widths = tab_widths(&format!("---\nconfig:\n  fontSize: 40\n---\n{BLOCKS}"));
    assert_eq!(widths, [75.0, 75.0]);
}

#[test]
fn an_explicit_label_box_width_keeps_mermaids_meaning() {
    // `Math.max(labelBoxWidth ?? 0, 50)`, the default value written included.
    for (value, expected) in [("50", 50.0), ("30", 50.0), ("60", 60.0)] {
        let widths = tab_widths(&format!("---\nconfig:\n  sequence:\n    labelBoxWidth: {value}\n---\n{BLOCKS}"));
        assert_eq!(widths, [expected, expected], "{value}");
    }
}

#[test]
fn the_block_title_moves_with_the_tab() {
    // The title is centred in the room right of the tab: half the tab's
    // growth further right than at Mermaid's 50 px.
    let title_x = |source: &str| -> f64 {
        let mut s = crate::engine::EngineSession::new(crate::fonts::default());
        let svg = s.render_svg(source, "m").unwrap();
        let at = svg.find("class=\"loopText\"").unwrap();
        let text = &svg[svg[..at].rfind("<text").unwrap()..at];
        let x = text.find(" x=\"").unwrap() + 4;
        text[x..x + text[x..].find('"').unwrap()].parse().unwrap()
    };
    let source = "sequenceDiagram\n  critical connect\n    A->>B: connect\n  end\n";
    let fixed = format!("---\nconfig:\n  sequence:\n    labelBoxWidth: 50\n---\n{source}");
    let tab = tab_widths(source)[0];
    assert_eq!(title_x(source) - title_x(&fixed), (tab - 50.0) / 2.0);
}

#[test]
fn quoted_markdown_needs_its_wrapper() {
    assert_eq!(crate::diagrams::label::quoted_markdown(" \"`**b** x`\" "), Some("**b** x"));
    assert_eq!(crate::diagrams::label::quoted_markdown("`**b**`"), None);
    assert_eq!(crate::diagrams::label::quoted_markdown("\"`a`b`\""), None);
}

#[test]
fn drawn_tags_leave_breaks_and_literal_tags_out() {
    assert!(super::rich::drawn_tags("a <b>b</b>", false));
    assert!(super::rich::drawn_tags("<a href=\"x\">x</a>", false));
    assert!(!super::rich::drawn_tags("a<br/>b<br>c", false));
    assert!(!super::rich::drawn_tags("List<T> <div>x</div>", false));
    assert!(!super::rich::drawn_tags("a < b", false));
}

/// The SVG of `source` and its warnings, under `config`.
fn render(source: &str, config: serde_json::Value) -> (String, Vec<crate::engine::Warning>) {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    s.initialize(Some(&config));
    let svg = s.render_svg(source, "m").unwrap();
    (svg, s.warnings().to_vec())
}

/// Every sequence label kind Mermaid 13 lays out as a label.
fn every_kind(write: impl Fn(&str) -> String) -> String {
    let w = |k: &str| write(k);
    format!(
        "sequenceDiagram\n  title {}\n  box {}\n  participant A as {}\n  end\n  participant B\n  A->>B: {}\n  Note over A,B: {}\n  loop {}\n    B-->>A: ok\n  end\n  alt {}\n    B-->>A: ok\n  else {}\n    B-->>A: ok\n  end\n  opt {}\n    B-->>A: ok\n  end\n  par {}\n    B-->>A: ok\n  and {}\n    B-->>A: ok\n  end\n  critical {}\n    B-->>A: ok\n  option {}\n    B-->>A: ok\n  end\n  break {}\n    B-->>A: ok\n  end\n",
        w("title"),
        w("box"),
        w("alias"),
        w("message"),
        w("note"),
        w("loop"),
        w("alt"),
        w("else"),
        w("opt"),
        w("par"),
        w("and"),
        w("critical"),
        w("option"),
        w("break"),
    )
}

#[test]
fn every_label_kind_draws_tags() {
    let (svg, warnings) = render(&every_kind(|k| format!("{k} <b>bold</b> <i>ital</i>")), serde_json::json!({}));
    assert!(!svg.contains("&lt;b&gt;") && !svg.contains("&lt;i&gt;"), "{svg}");
    // Fourteen kinds, the participant drawn at the top and the bottom.
    assert_eq!(svg.matches("<tspan font-weight=\"700\">bold</tspan>").count(), 15, "{svg}");
    assert_eq!(svg.matches("<tspan font-style=\"italic\">ital</tspan>").count(), 15, "{svg}");
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn every_label_kind_breaks_at_a_written_newline_and_br() {
    let (plain, _) = render(&every_kind(|k| format!("{k} one\\ntwo")), serde_json::json!({}));
    let (tagged, _) = render(&every_kind(|k| format!("{k} <b>one</b><br>two")), serde_json::json!({}));
    for svg in [&plain, &tagged] {
        assert!(!svg.contains("\\n") && !svg.contains("&lt;br"), "{svg}");
    }
    // The label path stacks two lines per label.
    assert_eq!(tagged.matches("\">two").count(), 15, "{tagged}");
}

#[test]
fn labels_without_markup_keep_their_svg_text() {
    // Only labels the label path draws become a laid-out label (and a
    // title with a break, which Mermaid 12 drew on one line).
    let (svg, _) = render(&every_kind(|k| format!("{k} plain<br/>text #35; a < b")), serde_json::json!({}));
    assert_eq!(svg.matches("xml:space").count(), 1, "{svg}");
    assert!(svg.contains(">text # a &lt; b</tspan>"), "{svg}");
    let (svg, _) = render("sequenceDiagram\n  A->>B: plain <b>bold</b>\n  B->>A: reply\n", serde_json::json!({}));
    assert_eq!(svg.matches("xml:space").count(), 1, "{svg}");
}

/// The x of participant `name`'s lifeline.
fn lifeline_x(svg: &str, name: &str) -> f64 {
    let end = svg.find(&format!("data-et=\"life-line\" data-id=\"{name}\"")).unwrap();
    let at = svg[..end].rfind("<line").unwrap();
    let x = at + svg[at..].find(" x1=\"").unwrap() + 5;
    svg[x..x + svg[x..].find('"').unwrap()].parse().unwrap()
}

#[test]
fn widths_follow_the_drawn_text() {
    let long = "a rather long message to measure";
    let x = |message: &str| lifeline_x(&render(&format!("sequenceDiagram\n  A->>B: {message}\n"), serde_json::json!({})).0, "B");
    let plain = x(long);
    let tagged = x(&format!("<u>{long}</u>"));
    let literal = x(&format!("<code>{long}</code>"));
    // Tags take no room; tags drawn as written do.
    assert!((tagged - plain).abs() < 10.0, "{tagged} {plain}");
    assert!(literal > plain + 50.0, "{literal} {plain}");
}

#[test]
fn wrapped_labels_with_tags_wrap_at_their_drawn_words() {
    let (svg, _) = render(
        "sequenceDiagram\n  A->>B: wrap: a long <b>message</b> that should wrap across <a href=\"https://example.org/x\">several lines</a> of text\n",
        serde_json::json!({}),
    );
    let at = svg.find("class=\"messageText\"").unwrap();
    let text = &svg[at..at + svg[at..].find("</text>").unwrap()];
    // Lines of the one label, none cutting a tag.
    assert!(text.matches("<tspan x=").count() >= 3, "{text}");
    assert!(text.contains("<tspan font-weight=\"700\">message</tspan>"), "{text}");
    assert!(text.contains("href=\"https://example.org/x\""), "{text}");
    assert!(!text.contains("&lt;"), "{text}");
}

#[test]
fn markdown_strings_and_markdown_always_on() {
    let (svg, _) = render("sequenceDiagram\n  A->>B: \"`**md** _it_`\"\n  B->>A: **plain**\n", serde_json::json!({}));
    assert!(svg.contains("<tspan font-weight=\"700\">md</tspan>"), "{svg}");
    assert!(svg.contains("**plain**") && !svg.contains('`'), "{svg}");
    let (svg, _) = render(
        "sequenceDiagram\n  A->>B: **on**\n",
        serde_json::json!({"sequence": {"markdownAlwaysOn": true}}),
    );
    assert!(svg.contains("<tspan font-weight=\"700\">on</tspan>"), "{svg}");
}

#[test]
fn tags_mermaid_does_not_draw_are_text_with_a_warning() {
    let (svg, warnings) = render("sequenceDiagram\n  A->>B: x <div>y</div>\n", serde_json::json!({}));
    assert!(svg.contains("x &lt;div&gt;y&lt;/div&gt;"), "{svg}");
    assert_eq!(
        warnings.iter().map(|w| (w.kind, w.message.as_str())).collect::<Vec<_>>(),
        [(crate::engine::WarningKind::UnsupportedMarkup, crate::text::sanitize::LITERAL_TAGS)]
    );
}

#[test]
fn zenuml_labels_draw_tags() {
    let (svg, _) = render(
        "zenuml\n  title Order <b>flow</b>\n  A.method(\"x <i>y</i>\") {\n    B->C: hi <b>there</b>\n  }\n  if(<u>ok</u>) {\n    A->B: yes\n  }\n",
        serde_json::json!({}),
    );
    for drawn in [
        "<tspan font-weight=\"700\">flow</tspan>",
        "<tspan font-style=\"italic\">y</tspan>",
        "<tspan font-weight=\"700\">there</tspan>",
        // Mermaid 13 draws a condition as written.
        "[&lt;u&gt;ok&lt;/u&gt;]",
    ] {
        assert!(svg.contains(drawn), "{drawn}: {svg}");
    }
}
