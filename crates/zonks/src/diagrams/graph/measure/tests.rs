/// `html_lines` with the default style and no stylesheet.
fn test_blocks(html: &str, config: &Value) -> Result<Vec<HtmlBlock>> {
    html_lines(html, config, &crate::engine::NO_ICON_PACKS, TextStyle::default(), None, 16.0, 0.0).map(|(_, b)| b)
}

/// The lines of [`test_blocks`], without empty anonymous blocks.
fn test_lines(html: &str, config: &Value) -> Result<(String, Vec<HtmlLine>)> {
    let (inner, blocks) = html_lines(html, config, &crate::engine::NO_ICON_PACKS, TextStyle::default(), None, 16.0, 0.0)?;
    let lines = blocks
        .into_iter()
        .filter(|b| !(b.line_height == LineHeight::Inherited && b.lines.len() == 1 && b.lines[0].runs.is_empty()))
        .flat_map(|b| b.lines)
        .collect();
    Ok((inner, lines))
}

/// The line boxes of the blocks at their natural width.
fn line_boxes(blocks: &[HtmlBlock]) -> usize {
    blocks
        .iter()
        .map(|b| b.lines.len() - usize::from(b.lines.last().is_some_and(|l| l.runs.is_empty())))
        .sum()
}

use super::geometry::resolve_node_dir;
use super::html::html_lines;
use super::markdown::{
    SvgWord, decode_html_entities, dedent, markdown_to_html, non_markdown_lines, replace_br_tags, replace_icons, split_line_to_fit_width,
    svg_markdown_lines,
};
use super::*;
use crate::diagrams::flowchart::db::FlowDb;
use crate::text::measure::{HtmlBlock, HtmlLine, LineHeight, TextStyle};
use anyhow::Result;

fn words(lines: &[Vec<SvgWord>]) -> Vec<Vec<(String, bool, bool)>> {
    lines
        .iter()
        .map(|l| l.iter().map(|w| (w.content.clone(), w.style.weight == 700, w.style.italic)).collect())
        .collect()
}

#[test]
fn plain_paragraph_preserves_the_measured_dom_run() {
    let config = serde_json::json!({"securityLevel": "strict"});
    for text in ["", "  ", "leading  space", "\ttwo\n words ", "Unicode – naïve", "left\u{2003}right"] {
        for style in [
            TextStyle::default(),
            TextStyle {
                weight: 700,
                mono: true,
                italic: true,
                ..TextStyle::default()
            },
        ] {
            let measure = |html: &str| html_lines(html, &config, &crate::engine::NO_ICON_PACKS, style, None, 18.0, 0.0).unwrap();
            let markup = format!("<p>{text}</p>");
            let (inner, blocks) = measure(&markup);
            // The inert attribute takes the ordinary fragment parser and
            // leaves both the paragraph and its text styling identical.
            let (_, parsed) = measure(&format!("<p data-check=\"reference\">{text}</p>"));
            assert_eq!(inner, markup);
            assert_eq!(blocks.as_slice(), &parsed[1..2]);
            // The blocks the parsed paragraph lies between hold nothing: one
            // empty line, no margin, no paint.
            assert_eq!(parsed.len(), 3);
            assert_eq!(parsed[0], parsed[2]);
            assert!(parsed[0].lines.len() == 1 && parsed[0].lines[0].runs.is_empty());
            assert_eq!((parsed[0].margin_top, parsed[0].margin_bottom), (0.0, 0.0));
            assert_eq!(parsed[0].paint, crate::output::svg_text::Paint::default());
            assert_eq!(line_boxes(&blocks), line_boxes(&parsed));
        }
    }
}

#[test]
fn svg_lines_follow_mermaids_line_splitting() {
    let plain = |t: &str| -> Vec<Vec<String>> {
        non_markdown_lines(t)
            .into_iter()
            .map(|l| l.into_iter().map(|w| w.content).collect())
            .collect()
    };
    // `<[^>]+>|[^\s<>]+`: tags are words, other angle brackets go.
    assert_eq!(plain(">= v11"), [["=", "v11"]]);
    assert_eq!(plain("<strong>Haiya</strong>"), [["<strong>", "Haiya", "</strong>"]]);
    assert_eq!(plain("a\\n b<BR/>c\n\td"), [vec!["a"], vec!["b"], vec!["c"], vec!["d"]]);
    assert_eq!(dedent("**M**:\n 5 &gt; 3"), "**M**:\n5 &gt; 3");
    // ts-dedent results (Node).
    assert_eq!(dedent("\na\n  b\n c\n  "), "a\n  b\n c");
    assert_eq!(dedent("x\n  b\n c\n  "), "x\n b\nc");
    assert_eq!(dedent("a\n\n  b"), "a\n\nb");
    assert_eq!(
        words(&svg_markdown_lines("Words **strong** then *slanted*:\nnext").unwrap()),
        [
            vec![
                ("Words".into(), false, false),
                ("strong".into(), true, false),
                ("then".into(), false, false),
                ("slanted".into(), false, true),
                (":".into(), false, false),
            ],
            vec![("next".into(), false, false)],
        ]
    );
    assert_eq!(plain("a\\Nb"), [["a"], ["b"]]);
    // HTML tokens inside emphasis are words of their own (normal);
    // escapes vanish.
    assert_eq!(
        words(&svg_markdown_lines("**a <em>b</em> c**").unwrap()),
        [vec![
            ("a".into(), true, false),
            ("<em>".into(), false, false),
            ("b".into(), true, false),
            ("</em>".into(), false, false),
            ("c".into(), true, false),
        ]]
    );
    assert_eq!(
        words(&svg_markdown_lines("a\\+b").unwrap()),
        [vec![("a".into(), false, false), ("b".into(), false, false)]]
    );
    // marked 16: a `**` closer before a letter or digit is right-flanking;
    // after punctuation it must precede white space or punctuation.
    assert_eq!(markdown_to_html("&lt;**1**1", true).unwrap(), "<p>&lt;<strong>1</strong>1</p>");
    assert_eq!(markdown_to_html("a **b**c", true).unwrap(), "<p>a <strong>b</strong>c</p>");
    assert_eq!(markdown_to_html("**b.**c", true).unwrap(), "<p>**b.**c</p>");
    // A list is output as its raw text.
    assert_eq!(markdown_to_html("1.", true).unwrap(), "1.");
    // A single indented paragraph too, with or without auto wrap.
    assert_eq!(markdown_to_html("  Hi", true).unwrap(), "<p>  Hi</p>");
    assert_eq!(markdown_to_html("  Hi", false).unwrap(), "<p>&nbsp;&nbsp;Hi</p>");
    // Paragraphs keep the indentation of their first line as text.
    assert_eq!(
        markdown_to_html("a *b*\n  c\n\n  d e", true).unwrap(),
        "<p>a <em>b</em><br/>c</p><p>  d e</p>"
    );
    // Intraword `_` and shortcut references without definitions are
    // literal (marked 16).
    assert_eq!(markdown_to_html("**a_b** [c, d]", true).unwrap(), "<p><strong>a_b</strong> [c, d]</p>");
    // Mermaid 13's bullets.
    assert_eq!(markdown_to_html("- x", true).unwrap(), "<p>\u{2022} x</p>");
    assert_eq!(
        markdown_to_html("- x\n  - y\n+ z", true).unwrap(),
        "<p>\u{2022} x<br/>&nbsp;&nbsp;\u{25e6} y</p>+ z"
    );
    assert_eq!(
        words(&svg_markdown_lines("- x").unwrap()),
        [vec![("\u{2022}".into(), false, false), ("x".into(), false, false)]]
    );
    assert_eq!(decode_html_entities("&amp;lt; &quot; &gt;"), "&lt; &quot; >");
    assert_eq!(replace_br_tags("a<br >b<BR>", false, "|"), "a|b<BR>");
}

#[test]
fn node_dirs_fall_back_to_the_diagram_direction() {
    let input = crate::diagrams::flowchart::parser::Dialect::Flowchart
        .parser_input("flowchart LR\n  a@{ shape: fork }\n  subgraph s\n    b\n  end\n  subgraph t\n    direction TB\n    c\n  end");
    let db = FlowDb::from_input(&input, None, std::borrow::Cow::Owned(serde_json::json!({}))).unwrap();
    let data = db.data().unwrap();
    let dir = |id: &str| {
        let node = data.nodes.iter().find(|n| n.id == id).unwrap();
        resolve_node_dir(&data, node, db.direction())
    };
    assert_eq!((dir("a"), dir("b"), dir("c")), (Some("LR"), Some("LR"), Some("TB")));
}

#[test]
fn nested_subgraphs_with_inherit_dir_preserve_the_nearest_authored_frame() {
    use crate::diagrams::flowchart::parser::Dialect;
    // `Top` has no parent and takes the root's direction; `Mid` and `Inner`
    // stay open (the layout and `resolve_node_dir` walk up to `Outer`); the
    // later declaration of `Outer` without a direction keeps the authored one.
    let body =
        " subgraph Outer\n direction RL\n subgraph Mid\n subgraph Inner\n x --> y\n end\n end\n end\n subgraph Top\n z\n end\n subgraph Outer\n end";
    let config = |inherit: bool| std::borrow::Cow::Owned(serde_json::json!({"flowchart": {"inheritDir": inherit}}));
    let dirs = |data: &crate::diagrams::graph::data::LayoutData, root: Option<&str>| {
        let dir = |id: &str| data.nodes.iter().find(|n| n.id == id).unwrap().dir.clone();
        let x = data.nodes.iter().find(|n| n.id == "x").unwrap();
        (
            [dir("Outer"), dir("Mid"), dir("Inner"), dir("Top")],
            resolve_node_dir(data, x, root).map(str::to_owned),
        )
    };
    let some = |d: &str| Some(d.to_owned());
    for inherit in [true, false] {
        let flow = FlowDb::from_input(&Dialect::Flowchart.parser_input(&format!("flowchart BT\n{body}")), None, config(inherit)).unwrap();
        let top = inherit.then(|| some("BT")).flatten();
        let want = ([some("RL"), None, None, top], some("RL"));
        assert_eq!(dirs(&flow.data().unwrap(), flow.direction()), want, "inheritDir {inherit}");
    }
}

#[test]
fn svg_lines_split_like_split_line_to_fit_width() {
    let word = |c: &str| SvgWord {
        content: c.into(),
        style: TextStyle::default(),
    };
    // One unit per character, spaces included; fits within 5.
    let fits = |line: &[SvgWord]| -> Result<bool> {
        let len: usize = line.iter().enumerate().map(|(i, w)| w.run_text(i).chars().count()).sum();
        Ok(len <= 5)
    };
    let lines = split_line_to_fit_width(vec![word("ab"), word("cd"), word("abcdefgh"), word("x")], &fits).unwrap();
    let text: Vec<Vec<String>> = lines.iter().map(|l| l.iter().map(|w| w.content.clone()).collect()).collect();
    assert_eq!(text, [vec!["ab", "cd"], vec!["abcde"], vec!["fgh", "x"]]);
}

#[test]
fn replaces_icons_like_replace_icon_substring() {
    assert_eq!(replace_icons("<p>fa:fa-car Car</p>"), "<p><i class='fa fa-car'></i> Car</p>");
    assert_eq!(
        replace_icons("xfab:fa-git-x y far:fa- fa:fa"),
        "x<i class='fab fa-git-x'></i> y far:fa- fa:fa"
    );
    assert_eq!(replace_icons("plain"), "plain");
}

#[test]
fn rejects_inputs_outside_the_measured_subset() {
    let config = serde_json::json!({"securityLevel": "strict"});
    assert!(test_lines("<p>A<br />B</p>", &config).is_ok());
    // A final `<br>` leaves an empty last line (`html_label_box` gives it
    // no line box).
    let (_, lines) = test_lines("<p>A<br /></p>", &config).unwrap();
    assert_eq!(lines.len(), 2);
    assert!(lines[1].runs.is_empty());
    // Inline styles that cannot change the metrics; a font size can.
    assert!(test_lines("<p><span style=\"--x:\">a</span><br style=\"color: red\">b</p>", &config).is_ok());
    // A span closing at the start of a line (after a `<br>`), and an empty
    // span at a line's end.
    for html in ["<p><span>a<br></span>b</p>", "<p>a b<span></span></p>"] {
        assert!(test_lines(html, &config).is_ok(), "{html}");
    }
    // A comment could hide a declaration from the split: the style is
    // dropped.
    let hidden = "<p><span style=\"/*;color:*/font-size:100px\">a</span></p>";
    assert!(test_lines(hidden, &config).is_ok());
    // A final `<br>` and an empty paragraph take no line box; paragraphs
    // are blocks of their own.
    for html in ["<p>a<br></p><p>b</p>", "<p>a</p><p></p><p>b</p>"] {
        assert_eq!(line_boxes(&test_blocks(html, &config).unwrap()), 2, "{html}");
    }
    // A non-breaking space is no collapsible white space: its line stays.
    assert_eq!(line_boxes(&test_blocks("<p>&nbsp;</p><p>x</p>", &config).unwrap()), 2);
    // Spaces after a final `<br>` collapse away.
    let blocks = test_blocks("<p>a<br>   </p><p>x</p>", &config).unwrap();
    assert_eq!(line_boxes(&blocks), 2);
    // A font size is outside the label styles: dropped.
    assert!(test_lines("<p><span style=\"font-size: 20px\">a</span></p>", &config).is_ok());
    let (_, lines) = test_lines("<p>a   b</p>", &config).unwrap();
    assert_eq!(lines[0].text(), "a b");
    // `font-weight: bolder` steps 400 -> 700 -> 900, also from a bold
    // label base, and from any other base weight by CSS's relative
    // weights.
    let weights = |base: TextStyle| {
        let (_, blocks) = html_lines(
            "<p>a<b>b<strong>c</strong></b></p>",
            &config,
            &crate::engine::NO_ICON_PACKS,
            base,
            None,
            16.0,
            0.0,
        )
        .unwrap();
        blocks
            .iter()
            .flat_map(|b| &b.lines)
            .flat_map(|l| &l.runs)
            .map(|(_, s)| s.weight)
            .collect::<Vec<_>>()
    };
    assert_eq!(weights(TextStyle::default()), [400, 700, 900]);
    let base = |weight| TextStyle {
        weight,
        ..TextStyle::default()
    };
    // Runs of one style merge.
    assert_eq!(weights(base(700)), [700, 900]);
    assert_eq!(weights(base(100)), [100, 400, 700]);
    assert_eq!(weights(base(600)), [600, 900]);
    assert_eq!(weights(base(950)), [950]);
    // Expectations from marked 16.3.0 with Mermaid's markdownToHTML.
    // Backslash escapes of inert punctuation are literal; placeholders
    // never collide with the text, lists keep their raw text, and
    // underscore thematic breaks are block structure.
    assert_eq!(markdown_to_html("\\+String name", true).unwrap(), "<p>+String name</p>");
    assert_eq!(markdown_to_html("int[] id", true).unwrap(), "<p>int[] id</p>");
    assert_eq!(markdown_to_html("a _ b", true).unwrap(), "<p>a _ b</p>");
    // Tokens other than paragraphs, text and emphasis are raw text.
    assert_eq!(markdown_to_html("- \\+x", true).unwrap(), "<p>\u{2022} +x</p>");
    assert_eq!(markdown_to_html("___", true).unwrap(), "___");
    assert_eq!(markdown_to_html("# a", true).unwrap(), "# a");
    assert_eq!(markdown_to_html("~a~", true).unwrap(), "<p>~a~</p>");
    // Code spans and links (Mermaid 13).
    assert_eq!(
        markdown_to_html("a `c` [l](u)", true).unwrap(),
        "<p>a <code>c</code> <a href=\"u\">l</a></p>"
    );
    assert_eq!(markdown_to_html("#int a", true).unwrap(), "<p>#int a</p>");
    assert_eq!(markdown_to_html("**bold**", true).unwrap(), "<p><strong>bold</strong></p>");
    assert_eq!(markdown_to_html("**bold**", false).unwrap(), "<p><strong>bold</strong></p>");
    assert_eq!(
        markdown_to_html("The **cat**\n  in the hat", true).unwrap(),
        "<p>The <strong>cat</strong><br/>in the hat</p>"
    );
    assert_eq!(
        markdown_to_html("The **cat**\n  in the hat", false).unwrap(),
        "<p>The&nbsp;<strong>cat</strong><br/>in&nbsp;the&nbsp;hat</p>"
    );
    assert_eq!(markdown_to_html("A *b* c", true).unwrap(), "<p>A <em>b</em> c</p>");
    assert_eq!(markdown_to_html("A *b* c", false).unwrap(), "<p>A&nbsp;<em>b</em>&nbsp;c</p>");
    assert_eq!(
        markdown_to_html("First line<br/>Second line", true).unwrap(),
        "<p>First line<br/>Second line</p>"
    );
    assert_eq!(
        markdown_to_html("First line<br/>Second line", false).unwrap(),
        "<p>First&nbsp;line<br/>Second&nbsp;line</p>"
    );
    assert_eq!(markdown_to_html("x-y (1).", true).unwrap(), "<p>x-y (1).</p>");
    assert_eq!(markdown_to_html("x-y (1).", false).unwrap(), "<p>x-y&nbsp;(1).</p>");
    assert_eq!(markdown_to_html("a &lt; b", true).unwrap(), "<p>a &lt; b</p>");
    assert_eq!(markdown_to_html("a &lt; b", false).unwrap(), "<p>a&nbsp;&lt;&nbsp;b</p>");
    assert_eq!(
        markdown_to_html("One two **three** four *five* six", true).unwrap(),
        "<p>One two <strong>three</strong> four <em>five</em> six</p>"
    );
    assert_eq!(
        markdown_to_html("One two **three** four *five* six", false).unwrap(),
        "<p>One&nbsp;two&nbsp;<strong>three</strong>&nbsp;four&nbsp;<em>five</em>&nbsp;six</p>"
    );
    assert_eq!(markdown_to_html("plain text", true).unwrap(), "<p>plain text</p>");
}

#[test]
fn html_lines_keep_white_space_for_break_spaces() {
    let config = serde_json::json!({"securityLevel": "strict"});
    let preserved = |html: &str| -> Vec<Option<String>> {
        test_blocks(html, &config)
            .unwrap()
            .iter()
            .flat_map(|b| &b.lines)
            .filter(|l| !l.runs.is_empty() || l.preserved.is_some())
            .map(|l| l.preserved.as_ref().map(|runs| runs.iter().map(|r| r.0.as_str()).collect()))
            .collect()
    };
    // Collapsed white space needs no second copy.
    assert_eq!(preserved("<p>aaa bbb</p>"), [None]);
    assert_eq!(preserved("<p>  aaa \t bbb  </p>"), [Some("  aaa \t bbb  ".to_owned())]);
    // Across runs, with a CR LF as one segment break and form feeds gone.
    assert_eq!(preserved("<p><b>aaa</b>  bbb\r\nccc\u{c}d</p>"), [Some("aaa  bbb\ncccd".to_owned())]);
    // A paragraph of a space keeps it; white space beside a paragraph has
    // no line box in Chromium.
    assert_eq!(preserved("<p>a</p> <p> </p>"), [None, Some(" ".to_owned())]);
    // Outside paragraphs it stays.
    assert_eq!(preserved("aaa<br> "), [None, Some(" ".to_owned())]);
    let blocks = test_blocks("<p>a  b</p>", &config).unwrap();
    let line = blocks.iter().flat_map(|b| &b.lines).find(|l| !l.runs.is_empty()).unwrap();
    assert_eq!(line.runs[0].0, "a b");
}
