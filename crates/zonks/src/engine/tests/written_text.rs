//! Texts that are no labels: Mermaid 13 draws them as written, so a tag in
//! one is text and `R&D` stays `R&D`.
use super::super::*;

fn drawn(source: &str) -> String {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(None);
    s.render_svg(source, "m").unwrap_or_else(|e| panic!("{source}: {e}"))
}

/// The texts of the elements `name` of `svg`.
fn texts(svg: &str, name: &str) -> Vec<String> {
    let doc = roxmltree::Document::parse(svg).unwrap();
    doc.descendants()
        .filter(|n| n.has_tag_name(("http://www.w3.org/2000/svg", name)))
        .map(|n| n.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect())
        .collect()
}

#[test]
fn git_texts_are_drawn_as_written() {
    let svg = drawn(
        "gitGraph\n  commit id: \"R&D <b>x</b>\" tag: \"T&D &lt;y&gt; #35;1\"\n  branch \"b&c <i>d</i>\"\n  \
         commit id: \"<script>alert(1)</script>\" tag: \"<img src=x onerror=alert(1)>\"\n  checkout main\n  \
         merge \"b&c <i>d</i>\" id: \"m&n &alpha;\" tag: \"v&1\"\n",
    );
    let texts = texts(&svg, "text");
    for text in [
        "R&D <b>x</b>",
        "T&D <y> #1",
        "b&c <i>d</i>",
        "<script>alert(1)</script>",
        "<img src=x onerror=alert(1)>",
        "m&n &alpha;",
        "v&1",
    ] {
        assert!(texts.iter().any(|t| t == text), "{text}: {texts:?}");
    }
    assert!(!svg.contains("<script") && !svg.contains("<img"), "{svg}");
}

/// Terminals, nonterminals and rule names read no `&name;` either.
#[test]
fn railroad_tokens_are_drawn_as_written() {
    let svg = drawn(
        "railroad\nE = sequence(terminal(\"R&D <b>x</b> &lt;y&gt; #35;1\"), nonterminal(\"N&D <i>x</i>\"), terminal(\"<script>alert(1)</script>\")) ;\n",
    );
    let found = texts(&svg, "text");
    for text in ["R&D <b>x</b> &lt;y&gt; #1", "N&D <i>x</i>", "<script>alert(1)</script>"] {
        assert!(found.iter().any(|t| t == text), "{text}: {found:?}");
    }
    assert!(!svg.contains("<script"), "{svg}");
    let found = texts(&drawn("railroad-peg\nE <- &S 'x&y' ;\n"), "text");
    assert!(found.contains(&"? &S ?".to_owned()) && found.contains(&"x&y".to_owned()), "{found:?}");
}

#[test]
fn tree_view_descriptions_are_drawn_as_written() {
    let found = texts(&drawn("treeView\n  \"a\"  ## x & y &lt;z&gt; <b>q</b>\n"), "text");
    assert!(found.contains(&"x & y <z> <b>q</b>".to_owned()), "{found:?}");
}

#[test]
fn accessible_titles_and_descriptions_are_as_written() {
    for source in [
        "flowchart LR\n{a}  a\n",
        "swimlane\n{a}  subgraph a\n  x\n  end\n",
        "agentflow\n{a}  a[b]\n",
        "stateDiagram-v2\n{a}  a --> b\n",
        "classDiagram\n{a}  class A\n",
        "erDiagram\n{a}  A ||--o{ B : x\n",
        "requirementDiagram\n{a}  requirement a {\n  id: 1\n  }\n",
        "sequenceDiagram\n{a}  A->>B: x\n",
        "pie\n{a}  \"a\": 3\n",
        "gantt\n{a}  section s\n  a :a, 2024-01-01, 3d\n",
        "timeline\n{a}  2020 : a\n",
        "journey\n{a}  section s\n  a: 3: b\n",
        "gitGraph\n{a}  commit id: \"a\"\n",
        "kanban\n{a}  a[b]\n",
        "quadrantChart\n{a}  a: [0.3, 0.6]\n",
        "xychart\n{a}  bar [1, 2]\n",
        "treemap\n{a}  \"a\": 3\n",
        "treeView\n{a}  \"a\"\n",
        "radar\n{a}  axis a, b, c\n  curve k{1,2,3}\n",
        "packet\n{a}  0-7: \"a\"\n",
        "architecture\n{a}  service s(disk)[a]\n",
        "C4Context\n{a}  Person(a, \"a\", \"b\")\n",
        "wardley\n{a}  component a [0.5, 0.5]\n",
        "cynefin\n{a}  complex\n    \"a\"\n",
        "usecase\n{a}  actor a\n  a --> u\n",
        "railroad\n{a}  E = terminal(\"a\") ;\n",
    ] {
        let source = source.replace(
            "{a}",
            "  accTitle: R&D &lt;x&gt; #lt;y <b>z</b>\n  accDescr: Q&A <script>alert(1)</script> &amp;\n",
        );
        let svg = drawn(&source);
        assert_eq!(texts(&svg, "title")[0], "R&D &lt;x&gt; <y <b>z</b>", "{source}");
        assert_eq!(texts(&svg, "desc")[0], "Q&A <script>alert(1)</script> &amp;", "{source}");
        assert!(!svg.contains("<script"), "{source}: {svg}");
    }
}

/// A front matter title no label reader reads (git) and a sequence
/// diagram's titles keep their `&`; character references are read.
#[test]
fn titles_draw_their_ampersands() {
    for (source, title) in [
        ("---\ntitle: R&D <b>x</b> &lt;y&gt;\n---\ngitGraph\n  commit\n", "R&D <b>x</b> <y>"),
        ("---\ntitle: R&D &lt;y&gt;\n---\nsequenceDiagram\n  A->>B: x\n", "R&D <y>"),
        (
            "---\ntitle: R&D <i>x</i> <script>q</script>\n---\nsequenceDiagram\n  A->>B: x\n",
            "R&D x <script>q</script>",
        ),
        ("sequenceDiagram\n  title R&D\n  A->>B: x\n", "R&D"),
        ("sequenceDiagram\n  title: Q&A < 3\n  A->>B: x\n", "Q&A < 3"),
    ] {
        let svg = drawn(source);
        assert!(texts(&svg, "text").iter().any(|t| t == title), "{source}: {svg}");
        assert!(!svg.contains("<script"), "{source}: {svg}");
    }
}

/// A class's `fill` and `stroke` paint a treemap leaf's box, not its label
/// and value; its `color` does.
#[test]
fn treemap_class_fills_leave_the_texts_alone() {
    let paint = |class: &str| {
        let svg = drawn(&format!(
            "treemap\n\"S\":::cc\n  \"a\": 10:::cc\n  \"<b>b</b>\": 10:::cc\nclassDef cc {class}\n"
        ));
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let of = |class: &str| {
            doc.descendants()
                .filter(|n| n.attribute("class").is_some_and(|c| c.split(' ').any(|c| c == class)))
                .map(|n| (n.attribute("fill").map(str::to_owned), n.attribute("stroke").map(str::to_owned)))
                .collect::<Vec<_>>()
        };
        let texts = [
            of("treemapLabel"),
            of("treemapValue"),
            of("treemapSectionLabel"),
            of("treemapSectionValue"),
        ]
        .concat();
        (of("treemapLeaf"), texts)
    };
    let red = Some("#ff0001".to_owned());
    let (boxes, texts) = paint("fill:#ff0001,stroke:#00ff01");
    assert_eq!(boxes, vec![(red.clone(), Some("#00ff01".to_owned())); 2]);
    assert!(texts.len() > 4 && texts.iter().all(|(f, s)| *f != red && s.is_none()), "{texts:?}");
    let (_, texts) = paint("color:#ff0001");
    assert!(texts.contains(&(red, None)), "{texts:?}");
}

/// An event model frame's data is drawn as written: quoted or in braces,
/// its lines and indentation kept, long ones wrapped.
#[test]
fn event_model_data_is_drawn_as_written() {
    let word = "w".repeat(80);
    let long = "carrier ".repeat(20);
    let svg = drawn(&format!(
        "eventmodeling\ntf 01 ui A \"hello\"\ntf 02 cmd B 'R&D &lt;y&gt; #35;1 a\\nb'\ntf 03 evt C {{a:1}}\n\
         tf 04 evt D [[Data1]] {{ inline }}\ntf 05 evt E \"\"\ntf 06 evt F {{ {word} }}\ntf 07 evt G \"{long}\"\n\
         tf 08 evt H \"<script>alert(1)</script> <img src=x onerror=alert(1)>\"\n\n\
         data Data1 {{\n  {{\n    \"id\":  1,\n\t\"name\": <b>x</b>\n\n  }}\n}}\n"
    ));
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let boxes: Vec<Vec<String>> = doc
        .descendants()
        .filter(|n| n.attribute("class") == Some("em-box"))
        .map(|b| {
            b.descendants()
                .filter(|n| n.has_tag_name(("http://www.w3.org/2000/svg", "tspan")) && !n.children().any(|c| c.is_element()))
                .map(|n| n.text().unwrap_or_default().replace('\u{a0}', " "))
                .collect()
        })
        .collect();
    let of = |i: usize| boxes[i].iter().map(String::as_str).collect::<Vec<_>>();
    assert_eq!(of(0), ["A", "hello"]);
    assert_eq!(of(1), ["B", "R&D &lt;y&gt; #1 a\\nb"]);
    assert_eq!(of(2), ["C", "a:1"]);
    assert_eq!(of(3), ["D", "{", "  \"id\":  1,", "  \"name\": <b>x</b>", "}"]);
    assert_eq!(of(4), ["E"]);
    assert!(boxes[5].len() > 2 && boxes[5][1..].concat() == word, "{:?}", boxes[5]);
    assert!(boxes[6].len() > 2 && boxes[6][1..].join(" ") == long.trim_end(), "{:?}", boxes[6]);
    assert_eq!(of(7), ["H", "<script>alert(1)</script> <img src=x onerror=alert(1)>"]);
    assert!(!svg.contains("<script") && !svg.contains("<img"), "{svg}");
}

/// Use case labels draw tags and character references, stereotypes and JSON
/// texts draw them as written; the accessible names hold the same text.
#[test]
fn use_case_texts_draw_their_characters() {
    let svg = drawn(
        "usecase\n  actor A(\"a < b\") <<k&l *m*>>\n  C(\"x &lt; y & <b>z</b><br>q\") <<<b>S</b> t>>\n  \
         note for C \"n > m\"\n  json P@{ \"a<b\": \"1 & 2 &lt; <b>*x*</b>\" }\n  A e1@-- \"p < q\" --> C\n",
    );
    let found = texts(&svg, "text");
    for text in [
        "a < b",
        "\u{ab}k&l *m*\u{bb}",
        "\u{ab}<b>S</b> t\u{bb}x < y & zq",
        "n > m",
        "a<b",
        "1 & 2 &lt; <b>*x*</b>",
        "p < q",
    ] {
        assert!(found.iter().any(|t| t == text), "{text}: {found:?}");
    }
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let names: Vec<_> = doc.descendants().filter_map(|n| n.attribute("aria-label")).collect();
    for name in [
        "actor a < b, stereotype k&l *m*",
        "use case x < y & z\nq, stereotype <b>S</b> t",
        "Note for x < y & z\nq: n > m",
        "P: a<b: 1 & 2 &lt; <b>*x*</b>",
        "association p < q from a < b to x < y & z\nq",
    ] {
        assert!(names.contains(&name), "{name}: {names:?}");
    }
}

/// Only a line break breaks a branch name: `<br>` is a tag, so text.
#[test]
fn git_branch_names_draw_br_tags() {
    let svg = drawn("gitGraph\n  commit\n  branch \"a<br>b\"\n  commit\n  branch \"c\\nd\"\n  commit\n");
    let rows = texts(&svg, "tspan");
    assert_eq!(rows, ["main", "a<br>b", "c", "d"]);
}

/// Sankey, Venn and Ishikawa diagrams have no `accTitle`: their title (an
/// Ishikawa's effect without one) is the accessible title, without markup.
#[test]
fn titles_name_the_diagrams_without_acc_title() {
    let front = "---\ntitle: 'A <b>b</b> &lt; c'\n---\n";
    for (source, title) in [
        (format!("{front}sankey\na,b,3\n"), Some("A b < c")),
        ("sankey\na,b,3\n".into(), None),
        (format!("{front}venn\n  set A\n"), Some("A b < c")),
        ("venn\n  title \"`Two **sets**`\"\n  set A\n".into(), Some("Two sets")),
        ("venn\n  set A\n".into(), None),
        (format!("{front}ishikawa\n  Effect\n    Cause\n"), Some("A b < c")),
        (
            "ishikawa\n  The **late**<br>effect $$x^2$$\n    Cause\n".into(),
            Some("The **late** effect $$x^2$$"),
        ),
    ] {
        let svg = drawn(&source);
        let doc = roxmltree::Document::parse(&svg).unwrap();
        assert_eq!(texts(&svg, "title"), title.into_iter().collect::<Vec<_>>(), "{source}");
        assert_eq!(doc.root_element().attribute("aria-labelledby"), title.map(|_| "m-title"), "{source}");
    }
}

#[test]
fn cynefin_writes_its_accessible_title_and_description_once() {
    let svg = drawn("cynefin\n  accTitle: T\n  accDescr: D\n  complex\n    \"A\"\n");
    assert_eq!((texts(&svg, "title"), texts(&svg, "desc")), (vec!["T".to_owned()], vec!["D".to_owned()]));
}
