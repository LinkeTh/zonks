use super::*;

fn widening(svg: &str) -> Widening {
    Widening::of(&Document::parse(svg).unwrap())
}

#[test]
fn plain_documents_widen_nothing() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"><style>#a .label{font-family:x;color:red;text-transform:none;}</style>\
        <text style=\"content: normal\">a</text></svg>";
    assert_eq!(widening(svg), Widening::default());
}

#[test]
fn css_that_changes_the_drawn_text_widens_it() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"><style>@media screen{.a{text-transform:uppercase}}\
        .b::before{content:\"\\2192  x\" 'y'}.c{text-overflow:ellipsis}</style><text>a</text></svg>";
    let w = widening(svg);
    assert!(w.case && !w.features && w.whole.is_none());
    assert_eq!(w.chars, BTreeSet::from(['→', ' ', 'x', 'y', '…']));
    let caps = "<svg xmlns=\"http://www.w3.org/2000/svg\"><text font-variant=\"small-caps\">a</text></svg>";
    assert!(widening(caps).case && widening(caps).features);
    let shorthand = "<svg xmlns=\"http://www.w3.org/2000/svg\"><text style=\"font: small-caps 12px serif\">a</text></svg>";
    assert!(widening(shorthand).features);
}

#[test]
fn undeterminable_characters_embed_whole() {
    for css in [
        ".a::after{content:attr(title)}",
        ".a{text-transform:var(--t)}",
        ".a{text-transform:full-width}",
        ".a::before{content:counter(c)}",
    ] {
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\"><style>{css}</style><text>a</text></svg>");
        assert!(widening(&svg).whole.is_some(), "{css}");
    }
}

#[test]
fn case_variants() {
    assert_eq!(
        with_cases(&BTreeSet::from(['a', 'ß', 'Σ'])),
        BTreeSet::from(['a', 'A', 'ß', 'S', 'Σ', 'σ'])
    );
}

#[test]
fn subsets_keep_the_characters_and_their_names() {
    let bytes = include_bytes!("../../../../assets/fonts/core/NotoSans-Regular.ttf");
    let font = FontRef::new(bytes).unwrap();
    assert_eq!(unsubsettable(&font), None);
    let out = subset(&font, &BTreeSet::from(['f', 'i', 'A']), false).unwrap();
    assert!(out.len() * 20 < bytes.len(), "{}", out.len());
    let small = FontRef::new(&out).unwrap();
    let cmap = small.cmap().unwrap();
    for c in ['f', 'i', 'A'] {
        assert!(cmap.map_codepoint(c).is_some(), "{c}");
    }
    assert!(cmap.map_codepoint('B').is_none());
    let family = small.name().unwrap().name_record().iter().any(|r| r.name_id() == NameId::FAMILY_NAME);
    assert!(family);
    // Deterministic.
    assert_eq!(subset(&font, &BTreeSet::from(['f', 'i', 'A']), false).unwrap(), out);
}

#[test]
fn nested_rules_and_braces_in_strings_are_read() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"><style>.a{content:\"{\";&amp; .b{x:y}text-transform:lowercase}\
        @font-face{font-family:x}.c::before{content:'}'}</style><text>a</text></svg>";
    let w = widening(svg);
    assert!(w.case && w.whole.is_none());
    assert_eq!(w.chars, BTreeSet::from(['{', '}']));
    let marks = "<svg xmlns=\"http://www.w3.org/2000/svg\"><text style=\"-webkit-text-emphasis: 'x'; quotes: '«' '»'\">a</text></svg>";
    assert_eq!(widening(marks).chars, BTreeSet::from(['x', '«', '»']));
}
