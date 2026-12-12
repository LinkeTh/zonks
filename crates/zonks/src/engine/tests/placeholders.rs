//! Entity placeholders in text and attribute values across families and
//! security levels: decoded once, to the characters they stand for.
use super::*;

fn render(config: &serde_json::Value, source: &str) -> Result<String, String> {
    let mut s = EngineSession::new(crate::fonts::default());
    s.initialize(Some(&config.clone()));
    s.render_svg(source, "p").map_err(|e| format!("{e:?}"))
}

/// The document's character data and attribute values, as a parser reads
/// them.
fn contents(svg: &str) -> (String, Vec<String>) {
    let doc = roxmltree::Document::parse(svg).unwrap_or_else(|e| panic!("{e}\n{svg}"));
    let text = doc.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect();
    let attributes = doc.descendants().flat_map(|n| n.attributes().map(|a| a.value().to_owned())).collect();
    (text, attributes)
}

/// Labels and the characters a reader sees: references decoded once (a
/// reference whose result spells another reference, or placeholders, stays
/// those characters), markup characters as text.
const LABELS: [(&str, &str); 6] = [
    ("x #copy; y", "x \u{a9} y"),
    ("x #38; y", "x & y"),
    ("x #60;b#62;z#60;/b#62; y", "x <b>z</b> y"),
    ("x #38;#35;65#59; y", "x &#65; y"),
    ("x #38;amp#59; y", "x &amp; y"),
    ("x #fllig;#deg;#deg;65#para;#szlig; y", "x \u{fb02}\u{b0}\u{b0}65\u{b6}\u{df} y"),
];

type Source = fn(&str) -> String;

/// Where a family shows the label.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    /// As text, references decoded.
    Text,
    /// In an attribute value, references decoded.
    Attribute,
}

/// Families with a label set from the source.
fn families() -> Vec<(&'static str, Source, Shown)> {
    use Shown::*;
    vec![
        ("pie", |l| format!("pie\n \"{l}\" : 3\n"), Text),
        ("flowchart", |l| format!("flowchart LR\nA[\"{l}\"]\n"), Text),
        (
            "flowchart-tooltip",
            |l| format!("flowchart LR\nA[a]\nclick A \"https://x.test/\" \"{l}\"\n"),
            Attribute,
        ),
        ("sequence", |l| format!("sequenceDiagram\nA->>B: {l}\n"), Text),
        ("state", |l| format!("stateDiagram-v2\nA : {l}\n"), Text),
        (
            "state-tooltip",
            |l| format!("stateDiagram-v2\nA --> B\nclick A \"https://x.test/\" \"{l}\"\n"),
            Attribute,
        ),
        ("journey", |l| format!("journey\nsection {l}\n  t: 5: me\n"), Text),
        ("timeline", |l| format!("timeline\n  2020 : {l}\n"), Text),
        ("kanban", |l| format!("kanban\n todo[Todo]\n  t1[{l}]\n"), Text),
        ("mindmap", |l| format!("mindmap\n  root(({l}))\n"), Text),
        ("quadrant", |l| format!("quadrantChart\n title {l}\n"), Text),
        ("class-note", |l| format!("classDiagram\nclass A\nnote for A \"{l}\"\n"), Text),
        (
            "usecase-aria",
            |l| format!("usecase-beta\n actor User\n Login(\"{l}\")\n User --> Login\n"),
            Attribute,
        ),
        ("c4", |l| format!("C4Context\nPerson(a, \"{l}\")\n"), Text),
        (
            "xychart",
            |l| format!("xychart-beta\n title \"{l}\"\n x-axis [a, b]\n bar [1, 2]\n"),
            Text,
        ),
    ]
}

/// Without white space (labels wrap, and some families pad words).
fn squeezed(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

#[test]
fn placeholders_decode_once_in_text_and_attributes() {
    let mut failures = vec![];
    for level in ["strict", "loose", "antiscript"] {
        let config = json!({"securityLevel": level});
        for (family, source, shown) in families() {
            for (label, want) in LABELS {
                let want = squeezed(want);
                let svg = match render(&config, &source(label)) {
                    Ok(svg) => svg,
                    Err(e) => {
                        failures.push(format!("{family} {level} {label}: {e}"));
                        continue;
                    }
                };
                let (text, attributes) = contents(&svg);
                let found = if shown == Shown::Attribute {
                    attributes.iter().any(|a| squeezed(a).contains(&want))
                } else {
                    squeezed(&text).contains(&want)
                };
                if !found {
                    failures.push(format!("{family} {level} {label}: no {want:?} in\n{svg}"));
                }
                // No placeholder is left where none was meant.
                if !want.contains('\u{fb02}') && svg.contains('\u{fb02}') {
                    failures.push(format!("{family} {level} {label}: placeholder left\n{svg}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// HTML labels with real elements and attributes: the sanitizer turns the
/// references into characters, and nothing decodes the placeholder
/// characters among them a second time (Mermaid's `createText` does, so
/// `#fllig;#deg;#deg;65#para;#szlig;` would show `A`).
#[test]
fn placeholders_decode_once_in_html_markup() {
    use Shown::{Attribute, Text};
    let families: Vec<(&str, Source)> = vec![
        ("flowchart", |l| format!("flowchart LR\nA[\"{l}\"]\n")),
        ("flowchart-edge", |l| format!("flowchart LR\nA -->|\"{l}\"| B\n")),
        ("flowchart-subgraph", |l| format!("flowchart LR\nsubgraph S[\"{l}\"]\nA\nend\n")),
        ("flowchart-markdown", |l| format!("flowchart LR\nA[\"`{l}`\"]\n")),
        ("class", |l| format!("classDiagram\nclass A[\"{l}\"]\n")),
        ("class-note", |l| format!("classDiagram\nclass A\nnote for A \"{l}\"\n")),
        ("state", |l| format!("stateDiagram-v2\nA : {l}\n")),
        ("state-note", |l| format!("stateDiagram-v2\nA\nnote right of A : {l}\n")),
        ("er", |l| format!("erDiagram\nA[\"{l}\"]\n")),
        ("requirement", |l| {
            format!("requirementDiagram\nrequirement r {{\nid: 1\ntext: \"{l}\"\n}}\n")
        }),
        ("mindmap", |l| format!("mindmap\n  root(({l}))\n")),
        ("kanban", |l| format!("kanban\n todo[Todo]\n  t1[{l}]\n")),
        ("block", |l| format!("block-beta\nA[\"{l}\"]\n")),
        ("sequence", |l| format!("sequenceDiagram\nA->>B: {l}\n")),
        ("sequence-note", |l| format!("sequenceDiagram\nNote over A: {l}\n")),
        ("timeline", |l| format!("timeline\n  2020 : {l}\n")),
        ("journey", |l| format!("journey\nsection {l}\n  t: 5: me\n")),
        ("usecase", |l| format!("usecase-beta\n actor User\n Login(\"{l}\")\n User --> Login\n")),
    ];
    let labels = [
        (
            "<b>x #fllig;#deg;#deg;65#para;#szlig; y</b>",
            "x \u{fb02}\u{b0}\u{b0}65\u{b6}\u{df} y",
            Text,
        ),
        (
            "<span title='#fllig;#deg;#deg;65#para;#szlig;'>x</span>",
            "\u{fb02}\u{b0}\u{b0}65\u{b6}\u{df}",
            Attribute,
        ),
        ("<i>#38;#35;65#59;</i>", "&#65;", Text),
        ("<b>#64258;#176;#176;65#182;#223;</b>", "\u{fb02}\u{b0}\u{b0}65\u{b6}\u{df}", Text),
    ];
    let mut failures = vec![];
    for level in ["strict", "loose", "antiscript"] {
        let config = json!({"securityLevel": level});
        for (family, source) in &families {
            for (label, want, shown) in labels {
                // erDiagram's alias grammar takes no `<b>` text.
                if *family == "er" && label.starts_with("<b>") {
                    continue;
                }
                let want = squeezed(want);
                let svg = match render(&config, &source(label)) {
                    Ok(svg) => svg,
                    Err(e) => {
                        failures.push(format!("{family} {level} {label}: {e}"));
                        continue;
                    }
                };
                let (text, attributes) = contents(&svg);
                // SVG text families (sequence, timeline, journey) show the
                // markup as text.
                let found = squeezed(&text).contains(&want) || (shown == Attribute && attributes.iter().any(|a| squeezed(a).contains(&want)));
                if !found {
                    failures.push(format!("{family} {level} {label}: no {want:?} in\n{svg}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Whether `run(n)` takes about linear time: the fastest of `runs` at
/// `16 * n` takes less than 40 times the fastest at `n` (linear: 16 times,
/// quadratic: 256). The sizes interleave, so machine load slows both
/// alike; no wall-clock limit applies. `n` first doubles until the small
/// run takes a few milliseconds, so a busy machine's scheduling jitter
/// cannot dominate it.
fn assert_linear(what: &str, mut n: usize, runs: usize, run: impl Fn(usize)) {
    use std::time::{Duration, Instant};
    let time = |n| {
        let start = Instant::now();
        run(n);
        start.elapsed()
    };
    // At most 8 doublings (256x): time and memory stay bounded on any machine.
    for _ in 0..8 {
        if (0..runs).map(|_| time(n)).min().unwrap_or(Duration::MAX) >= Duration::from_millis(2) {
            break;
        }
        n *= 2;
    }
    let (mut small, mut large) = (Duration::MAX, Duration::MAX);
    for _ in 0..runs {
        small = small.min(time(n));
        large = large.min(time(16 * n));
    }
    let ratio = large.as_secs_f64() / small.as_secs_f64().max(1e-6);
    assert!(ratio < 40.0, "{what}: 16x the input took {ratio:.1}x ({small:?} -> {large:?})");
}

/// Long inputs full of placeholders render in linear time (checked by
/// scaling, not a wall-clock limit): the decoding is linear.
#[test]
fn long_placeholder_input_renders_in_bounded_time() {
    // Text with a placeholder every few bytes, through the decoding
    // directly (16 × 64 KiB = 1 MiB).
    let unit = "\u{fb02}\u{b0}\u{b0}38\u{b6}\u{df}a\u{fb02}\u{b0}copy\u{b6}\u{df}\u{fb02}\u{b0}";
    assert_linear("placeholder decoding", (64 << 10) / unit.len(), 3, |n| {
        let long = unit.repeat(n);
        let plain = zonks_html::entities::decode_value(&long, zonks_html::entities::Context::Attribute);
        assert!(plain.starts_with("&a\u{a9}&"), "{}", &plain[..20]);
    });
    // Renders with a label of placeholders (16 × 8 KiB = 128 KiB; Mermaid's
    // `maxTextSize` raised for it), and a long link and tooltip.
    for level in ["strict", "loose"] {
        let config = json!({"securityLevel": level, "maxTextSize": 4 << 20});
        assert_linear(&format!("{level} render"), (8 << 10) / 14, 2, |n| {
            let label = "#38;#copy;#35;".repeat(n);
            let link = "#38;#copy;#35;".repeat(n / 16 + 1);
            let source = format!("flowchart LR\nA[\"{label}\"]\nclick A \"/{link}\" \"{link}\"\n");
            let svg = render(&config, &source).unwrap();
            let (text, _) = contents(&svg);
            let text = squeezed(&text);
            assert!(text.contains("&\u{a9}#&\u{a9}#"), "{level}: {}", &text[text.len().saturating_sub(300)..]);
        });
    }
}

/// Every family decodes the entities of its text before it lays the text
/// out: the characters show, and no placeholder reaches the output.
#[test]
fn every_family_decodes_its_text() {
    let l = "x #lt;b#gt;#quot;#9829;#amp;y";
    let sources = [
        format!("pie title {l}\n \"{l}\" : 3\n"),
        format!("gantt\n title {l}\n dateFormat YYYY-MM-DD\n section {l}\n {l} :a1, 2020-01-01, 3d\n"),
        format!("journey\n title {l}\n section {l}\n {l}: 5: {l}\n"),
        format!("timeline\n title {l}\n section {l}\n 2020 : {l}\n"),
        format!("sequenceDiagram\n participant A as {l}\n A->>B: {l}\n Note over A: {l}\n loop {l}\n A->>B: x\n end\n"),
        format!("quadrantChart\n title {l}\n x-axis {l} --> {l}\n y-axis {l} --> {l}\n quadrant-1 {l}\n"),
        format!("xychart-beta\n title \"{l}\"\n x-axis \"{l}\" [a, \"{l}\"]\n y-axis \"{l}\"\n bar [1, 2]\n"),
        format!("gitGraph\n commit id: \"{l}\" tag: \"{l}\"\n commit msg: \"{l}\"\n"),
        format!("radar-beta\n title {l}\n axis A[\"{l}\"], B, C\n curve c[\"{l}\"]{{1, 2, 3}}\n"),
        format!("treeView-beta\n  {l}/\n      {l}.tsx\n"),
        format!("railroad-ebnf-beta\nidentifier = \"{l}\" , {{ letter }} ;\n"),
        format!("wardley-beta\ntitle {l}\nanchor User [0.95, 0.85]\ncomponent App [0.75, 0.70]\nUser -> App\n"),
        format!("ishikawa-beta\n  {l}\n  {l}\n      {l}\n"),
        format!("cynefin-beta\n  title {l}\n  confusion\n  \"{l}\"\n"),
        format!("venn-beta\n  title {l}\n  set A[\"{l}\"]\n  set B\n  union A, B[\"{l}\"]\n"),
        format!("treemap-beta\n  \"{l}\"\n    \"{l}\": 10\n"),
        format!("C4Context\ntitle {l}\nSystem(s, \"{l}\", \"{l}\")\n"),
        format!("packet\n  title {l}\n  0-7: \"{l}\"\n"),
        format!("architecture-beta\n  group g(cloud)[{l}]\n  service a(server)[{l}] in g\n"),
        format!("kanban\n todo[{l}]\n  t1[{l}]\n"),
        format!("block-beta\nA[\"{l}\"]\n"),
        format!("flowchart LR\nA[\"{l}\"] -->|\"{l}\"| B\nsubgraph S[\"{l}\"]\nC\nend\n"),
        format!("classDiagram\nclass A[\"{l}\"]\nnote for A \"{l}\"\n"),
        format!("stateDiagram-v2\nA : {l}\nnote right of A : {l}\n"),
        format!("erDiagram\nA[\"{l}\"]\n"),
        format!("mindmap\n  root(({l}))\n    {l}\n"),
        format!("usecase-beta\n actor User\n Login(\"{l}\")\n User --> Login\n"),
        format!(
            "sequenceDiagram\n box Aqua {l}\n participant A\n end\n rect rgb(1, 2, 3)\n alt {l}\n A->>B: x\n else {l}\n A->>B: y\n end\n end\n critical {l}\n A->>B: z\n option {l}\n A->>B: w\n end\n"
        ),
        format!("classDiagram\nclass A {{\n  +{l}\n  +m({l})\n}}\nA \"{l}\" --> \"{l}\" B : {l}\nnamespace N {{\nclass C\n}}\n"),
        format!("stateDiagram-v2\nstate \"{l}\" as S\nS --> T : {l}\nstate T {{\n  U\n}}\n"),
        format!("erDiagram\nA {{\n  string name \"{l}\"\n}}\nA ||--o{{ B : \"{l}\"\n"),
        format!(
            "requirementDiagram\nrequirement r {{\nid: \"{l}\"\ntext: \"{l}\"\n}}\nelement e {{\ntype: \"{l}\"\ndocref: \"{l}\"\n}}\ne - satisfies -> r\n"
        ),
        format!("C4Context\nEnterprise_Boundary(b, \"{l}\") {{\nPerson(p, \"{l}\", \"{l}\")\n}}\nSystem(s, \"S\")\nRel(p, s, \"{l}\", \"{l}\")\n"),
        format!("gitGraph\n commit\n branch \"{l}\"\n commit\n"),
        format!("quadrantChart\n {l}: [0.3, 0.6]\n"),
        format!("architecture-beta\n  service a(server)[A]\n  service b(server)[B]\n  a:R -[{l}]- L:b\n"),
        format!("block-beta\ncolumns 2\nA[\"{l}\"] B[\"{l}\"]\nA --> B\n"),
        format!("mindmap\n  root\n    ::icon(fa fa-book)\n    {l}\n"),
        format!("journey\n section S\n  {l}: 3: A, B\n"),
    ];
    // With accessibility statements after the header (where the grammar
    // takes them).
    let with_acc: Vec<String> = sources
        .iter()
        .filter(|s| !["venn", "treemap", "block", "mindmap"].iter().any(|f| s.starts_with(f)))
        .map(|s| {
            let (head, rest) = s.split_once('\n').expect("a header line");
            format!("{head}\naccTitle: {l}\naccDescr: {l}\n{rest}")
        })
        .collect();
    let mut failures = vec![];
    for source in sources.iter().chain(&with_acc) {
        let svg = match render(&json!({}), source) {
            Ok(svg) => svg,
            Err(e) => {
                failures.push(format!("{source}: {e}"));
                continue;
            }
        };
        let (text, attributes) = contents(&svg);
        let want = "<b>\"\u{2665}&y";
        let shown = squeezed(&text).contains(want) || attributes.iter().any(|a| squeezed(a).contains(want));
        if !shown || svg.contains('\u{fb02}') || svg.contains('\u{b6}') {
            failures.push(format!("{source}: shown {shown}\n{svg}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
