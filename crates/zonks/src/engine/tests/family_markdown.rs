//! Markdown strings, tags and `markdownAlwaysOn` in the diagrams that draw
//! their own labels, as Mermaid 13 reads them.
use super::super::*;
use serde_json::json;

/// Per family its configuration section and a source with `{t}` for a
/// label as written and `{q}` for one inside quotes.
const FAMILIES: [(&str, &str); 23] = [
    ("pie", "pie\n  title {t}\n  \"{q}\" : 3\n  \"b\" : 5\n"),
    (
        "gantt",
        "gantt\n  title {t}\n  dateFormat YYYY-MM-DD\n  section {t}\n  {t} :a1, 2024-01-01, 30d\n",
    ),
    ("journey", "journey\n  title {t}\n  section {t}\n    {t}: 5: Me\n"),
    ("timeline", "timeline\n  title {t}\n  section {t}\n    {t} : {t}\n"),
    ("packet", "packet\n  title {t}\n  0-15: \"{q}\"\n"),
    (
        "quadrantChart",
        "quadrantChart\n  title {t}\n  x-axis \"{q}\" --> \"{q}\"\n  quadrant-1 \"{q}\"\n  \"{q}\": [0.3, 0.6]\n",
    ),
    (
        "radar",
        "radar\n  title {t}\n  axis a[\"{q}\"], b[\"B\"], c[\"C\"]\n  curve k[\"{q}\"]{1,2,3}\n",
    ),
    ("sankey", "sankey\n\n\"{q}\",B,5\n"),
    ("treemap", "treemap\ntitle {t}\n\"{q}\"\n    \"{q}\": 10\n"),
    ("treeView", "treeView\n  \"{q}\"\n    \"b.txt\"\n"),
    ("venn", "venn\n  title {t}\n  set A[\"{q}\"]\n  set B\n  union A,B[\"{q}\"]\n"),
    ("wardley-beta", "wardley\ntitle {t}\nanchor \"{q}\" [0.9, 0.5]\nnote \"{q}\" [0.3, 0.3]\n"),
    (
        "xyChart",
        "xychart\n  title \"{q}\"\n  x-axis \"{q}\" [\"{q}\", b]\n  line \"{q}\" [1, 2]\n",
    ),
    ("cynefin", "cynefin\n  title {t}\n  complex\n    \"{q}\"\n"),
    ("ishikawa", "ishikawa\n  {t}\n  {t}\n    {t}\n"),
    ("c4", "C4Context\n  title {t}\n  Person(a, \"{q}\", \"{q}\")\n"),
    (
        "architecture",
        "architecture\n  group g(cloud)[\"{q}\"]\n  service s(server)[\"{q}\"] in g\n",
    ),
    ("railroad", "railroad-ebnf\n  a = \"x\" , ? {t} ? ;\n"),
    ("kanban", "kanban\n  a[\"{q}\"]\n"),
    ("flowchart", "---\ntitle: '{t}'\n---\nflowchart LR\n  a\n"),
    ("class", "---\ntitle: '{t}'\n---\nclassDiagram\n  class A\n"),
    ("state", "---\ntitle: '{t}'\n---\nstateDiagram-v2\n  a-->b\n"),
    ("er", "---\ntitle: '{t}'\n---\nerDiagram\n  A ||--o{ B : x\n"),
];

/// The families that read Markdown in every label by default.
const ALWAYS_ON: [&str; 4] = ["architecture", "kanban", "state", "er"];

/// The render of `source`, and how often it warned about unread Markdown.
fn drawn(config: &serde_json::Value, source: &str) -> (String, usize) {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(config));
    let svg = s.render_svg(source, "m").unwrap_or_else(|e| panic!("{source}: {e}"));
    let unread = s.warnings().iter().filter(|w| w.message == crate::text::not_read::MARKDOWN_NOT_READ);
    (svg, unread.count())
}

/// The texts of `svg` in one string.
fn text(svg: &str) -> String {
    let xml = roxmltree::Document::parse(svg).unwrap();
    let texts = xml.descendants().filter(|n| n.is_text());
    let texts = texts.filter(|n| !n.ancestors().any(|a| matches!(a.tag_name().name(), "style" | "title" | "desc")));
    texts.filter_map(|n| n.text()).collect()
}

/// How many text runs `word` of `svg` are bold.
fn bold(svg: &str, word: &str) -> usize {
    let xml = roxmltree::Document::parse(svg).unwrap();
    xml.descendants()
        .filter(|n| n.is_text() && n.text().is_some_and(|t| t.trim() == word))
        .filter(|n| {
            let weight = n.ancestors().find_map(|a| a.attribute("font-weight"));
            weight.is_some_and(|w| matches!(w, "bold" | "bolder" | "600" | "700" | "900"))
        })
        .count()
}

fn filled(template: &str, label: &str, quoted: bool) -> String {
    let written = if quoted { format!("\"{label}\"") } else { label.to_owned() };
    template.replace("{t}", &written).replace("{q}", label)
}

#[test]
fn markdown_strings_and_tags_draw_in_every_family() {
    for (section, template) in FAMILIES {
        let labels = template.matches("{t}").count() + template.matches("{q}").count();
        for (label, quoted) in [("`**bo** pl`", true), ("<b>bo</b> pl", false)] {
            let (svg, unread) = drawn(&json!({}), &filled(template, label, quoted));
            assert_eq!(unread, 0, "{section}");
            assert_eq!(bold(&svg, "bo"), labels, "{section} {label}: {svg}");
            let text = text(&svg);
            assert!(!text.contains(['`', '*', '<']), "{section} {label}: {text}");
        }
        // Without markup only the backticks go.
        let text = text(&drawn(&json!({}), &filled(template, "`x-7`", true)).0);
        assert!(text.contains("x-7") && !text.contains('`'), "{section}: {text}");
    }
}

#[test]
fn markdown_always_on_has_the_defaults_of_mermaid_13() {
    for (section, template) in FAMILIES {
        let source = filled(template, "**bo** pl", false);
        let on = ALWAYS_ON.contains(&section);
        for (config, read) in [
            (json!({}), on),
            (json!({"markdownAlwaysOn": true}), true),
            (json!({"markdownAlwaysOn": false}), false),
            (json!({section: {"markdownAlwaysOn": !on}}), !on),
            (json!({"markdownAlwaysOn": on, section: {"markdownAlwaysOn": !on}}), !on),
        ] {
            let (svg, unread) = drawn(&config, &source);
            assert_eq!(unread, usize::from(!read), "{section} {config}");
            assert_eq!(text(&svg).contains("**bo**"), !read, "{section} {config}: {svg}");
        }
    }
}

/// Texts Mermaid 13 draws as written, without a warning.
#[test]
fn texts_no_markdown_is_read_in() {
    let on = json!({"markdownAlwaysOn": true});
    for source in [
        "gitGraph\n  commit id: \"**bo** pl\"\n",
        "railroad-peg\n  a <- \"**bo** pl\" ;\n",
        "treeView\n  \"a.txt\" ## **bo** pl\n",
    ] {
        let (svg, unread) = drawn(&on, source);
        assert_eq!(unread, 0, "{source}");
        assert!(text(&svg).contains("**bo** pl"), "{source}: {svg}");
    }
}

/// A graph's title takes the characters of markup as text.
#[test]
fn graph_titles_draw_markup_characters() {
    let (svg, _) = drawn(&json!({}), "---\ntitle: a < b & c > d\n---\nflowchart LR\n  A\n");
    assert!(text(&svg).contains("a < b & c > d"), "{svg}");
}

/// Two lines of a label take the room of two.
#[test]
fn rows_grow_with_broken_labels() {
    let height = |label: &str| {
        let (svg, _) = drawn(&json!({}), &format!("pie\n  \"{label}\" : 3\n  \"last\" : 5\n"));
        let xml = roxmltree::Document::parse(&svg).unwrap();
        let last = xml.descendants().find(|n| n.is_text() && n.text() == Some("last")).unwrap();
        let ys = last.ancestors().filter_map(|n| n.attribute("transform"));
        ys.filter_map(|t| t.rsplit([',', ' ']).next()?.trim_end_matches(')').parse::<f64>().ok())
            .sum::<f64>()
    };
    assert!(height("a<br>b") > height("a"));
}

/// A shape data label is Markdown in backticks or with a `labelType` only.
#[test]
fn shape_data_labels_read_markdown_in_backticks_only() {
    for (data, bold, warnings) in [
        ("label: \"a_b **bo** *it*\"", None, 1),
        ("label: \"`a_b **bo** it`\"", Some("bo"), 0),
        ("label: '`**bo** it`'", Some("bo"), 0),
        ("label: \"**bo** it\", labelType: markdown", Some("bo"), 0),
        ("label: \"`bo`\", labelType: text", None, 0),
    ] {
        for source in [
            format!("flowchart LR\n  c@{{ {data} }}\n"),
            format!("swimlane LR\n  subgraph L\n    c@{{ {data} }}\n  end\n"),
            format!("agentflow\n  c@{{ {data} }}\n"),
        ] {
            let (svg, unread) = drawn(&json!({}), &source);
            assert_eq!(unread, warnings, "{source}");
            let doc = roxmltree::Document::parse(&svg).unwrap();
            let found = doc
                .descendants()
                .find(|n| n.attribute("font-weight") == Some("700") && n.has_tag_name("tspan"));
            assert_eq!(found.and_then(|n| n.text()), bold, "{source}: {svg}");
            assert_eq!(svg.contains("**bo** *it*"), warnings == 1, "{source}: {svg}");
            assert_eq!(svg.contains('`'), data.ends_with("labelType: text"), "{source}: {svg}");
        }
    }
    // Lines break where they are written, and list marks are text.
    let (svg, _) = drawn(&json!({}), "flowchart LR\n  c@{ label: \"- one\n- two\" }\n");
    assert!(svg.contains("- one") && svg.contains("- two") && !svg.contains('\u{2022}'), "{svg}");
}

/// An unquoted label in backticks over two lines is no code span: its
/// backticks and its Markdown are drawn.
#[test]
fn mindmap_labels_read_markdown_line_by_line() {
    let (svg, _) = drawn(
        &json!({}),
        "mindmap\n  root\n    a[`**Start** with\na second line`]\n    b[`**one** line`]\n",
    );
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let lines: Vec<String> = doc
        .descendants()
        .filter(|n| n.has_tag_name("tspan") && n.has_attribute("y"))
        .map(|n| n.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect())
        .collect();
    assert_eq!(lines, ["root", "`Start with", "a second line`", "**one** line"], "{svg}");
    assert!(svg.contains(r#"<tspan font-weight="700">Start</tspan>"#), "{svg}");
}
