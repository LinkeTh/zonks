use super::*;
use crate::fonts::FontSet;

const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" id=\"a\">";

/// The `@font-face` rules of `out`, base64 data elided.
fn faces(out: &str) -> Vec<String> {
    out.split("@font-face{")
        .skip(1)
        .map(|rule| {
            let (head, rest) = rule.split_once("src:").unwrap();
            let format = rest.split(") ").nth(1).unwrap().split('}').next().unwrap();
            format!("{head}{format}")
        })
        .collect()
}

/// `supplied` subset to `chars` as an embedded face is.
fn subset_of(supplied: &[u8], chars: &str) -> Vec<u8> {
    let font = read_fonts::FontRef::new(supplied).unwrap();
    subset::subset(&font, &chars.chars().collect(), false).unwrap()
}

/// [`embed_fonts`] outside a session (no caches).
fn embed<'a>(svg: &'a str, fonts: &FontSet) -> Result<Cow<'a, str>> {
    embed_fonts(svg, &RenderFonts::new(fonts, None))
}

#[test]
fn first_families_that_can_be_shadowed() {
    assert_eq!(first_family("\"trebuchet ms\", verdana, arial").as_deref(), Some("trebuchet ms"));
    assert_eq!(first_family("courier").as_deref(), Some("courier"));
    assert_eq!(first_family(" 'Open  Sans' ").as_deref(), Some("Open  Sans"));
    assert_eq!(first_family("sans-serif, arial"), None);
    assert_eq!(first_family("\"a;b\""), None);
}

#[test]
fn used_faces_are_embedded_once_under_their_first_family() {
    let fonts = crate::fonts::default();
    let svg = format!(
        "{SVG}<style>#a{{font-family:sans-serif;}}</style>\
        <text style=\"font-family: courier; font-weight: 400; font-style: normal;\">a</text>\
        <text style=\"font-family: courier; font-weight: 700;\">b</text>\
        <text font-family=\"courier\">c</text></svg>"
    );
    let out = embed(&svg, &fonts).unwrap();
    roxmltree::Document::parse(&out).unwrap();
    assert_eq!(
        faces(&out),
        [
            "font-family:\"courier\";font-weight:400;font-style:normal;format(\"truetype\");",
            "font-family:\"courier\";font-weight:700;font-style:normal;format(\"truetype\");"
        ]
    );
    // The embedded bytes are the bundled face subset to its characters.
    let start = out.find("base64,").unwrap() + "base64,".len();
    let end = start + out[start..].find(')').unwrap();
    let bytes = STANDARD.decode(&out[start..end]).unwrap();
    assert!(fonts.bytes().any(|b| subset_of(b, "ac") == bytes));
    assert!(bytes.len() < 20_000, "{}", bytes.len());
    // Nothing to shadow: unchanged.
    let generic = "<svg xmlns=\"http://www.w3.org/2000/svg\"><text font-family=\"serif\">a</text></svg>";
    assert_eq!(embed(generic, &fonts).unwrap(), generic);
    // A family the fonts cannot satisfy was never measured: nothing to embed.
    let missing = "<svg xmlns=\"http://www.w3.org/2000/svg\"><text font-family=\"Nope\">a</text></svg>";
    assert_eq!(embed(missing, &fonts).unwrap(), missing);
}

#[test]
fn weights_and_styles_are_inherited_by_label_spans() {
    let svg = format!(
        "{SVG}<text style=\"font-family: times; font-weight: 400;\"><tspan>\
        <tspan style=\"font-weight: 700;\">bold</tspan><tspan style=\"font-style: italic;\">it</tspan>\
        <tspan style=\"font-weight: bolder;\"><tspan style=\"font-style: oblique 10deg\">x</tspan></tspan>\
        </tspan></text></svg>"
    );
    // Times (Noto Serif) has italic faces; Noto Sans Mono has none.
    let out = embed(&svg, &crate::fonts::default()).unwrap();
    assert_eq!(
        faces(&out),
        [
            "font-family:\"times\";font-weight:400;font-style:italic;format(\"truetype\");",
            "font-family:\"times\";font-weight:700;font-style:normal;format(\"truetype\");",
            "font-family:\"times\";font-weight:700;font-style:italic;format(\"truetype\");",
        ]
    );
    // A space between the spans draws (advances) with the regular face.
    let spaced = svg.replace("</tspan><tspan", "</tspan> <tspan");
    let out = embed(&spaced, &crate::fonts::default()).unwrap();
    assert_eq!(faces(&out).len(), 4);
}

#[test]
fn only_families_of_drawn_text_are_embedded() {
    // The stylesheet names Courier for a class no text has and for
    // `#a` (the root): only the text's own family list counts.
    let svg = format!(
        "{SVG}<style>#a{{font-family:\"Noto Serif\";}}.unused{{font-family:courier;}}\
        .t{{font-weight:bold}}</style><g><text class=\"t\">a</text><text class=\"unused\"/></g></svg>"
    );
    let out = embed(&svg, &crate::fonts::default()).unwrap();
    assert_eq!(
        faces(&out),
        ["font-family:\"Noto Serif\";font-weight:700;font-style:normal;format(\"truetype\");"]
    );
}

#[test]
fn lists_selecting_different_faces_get_distinct_names() {
    let svg = format!(
        "{SVG}<text style=\"font-family: Foo, serif\">a</text>\
        <text font-family=\"Foo, sans-serif\">b</text><text font-family=\"Foo, serif\">c</text></svg>"
    );
    let fonts = crate::fonts::default();
    let out = embed(&svg, &fonts).unwrap();
    let doc = roxmltree::Document::parse(&out).unwrap();
    assert_eq!(
        faces(&out),
        [
            "font-family:\"Foo\";font-weight:400;font-style:normal;format(\"truetype\");",
            "font-family:\"Foo 2\";font-weight:400;font-style:normal;format(\"truetype\");",
        ]
    );
    let texts: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("text"))
        .map(|n| (n.attribute("style"), n.attribute("font-family")))
        .collect();
    assert_eq!(
        texts,
        [
            (Some("font-family: Foo, serif"), None),
            (Some("font-family: \"Foo 2\", Foo, sans-serif !important;"), Some("Foo, sans-serif")),
            (None, Some("Foo, serif")),
        ]
    );
    // The faces differ: Noto Serif first, then Noto Sans.
    let decoded: Vec<Vec<u8>> = out
        .split("base64,")
        .skip(1)
        .map(|s| STANDARD.decode(&s[..s.find(')').unwrap()]).unwrap())
        .collect();
    assert_eq!(decoded[0], subset_of(fonts.bytes().nth(4).unwrap(), "ac"));
    assert_eq!(decoded[1], subset_of(fonts.bytes().next().unwrap(), "b"));
}

#[test]
fn aliases_preserve_quoted_attributes() {
    let svg =
        r#"<svg data-comparison="a>b"><text font-family="Foo, serif">a</text><text style='font-family:&apos;Foo&apos;, sans-serif'>b</text></svg>"#;
    let out = embed(svg, &crate::fonts::default()).unwrap();
    let doc = roxmltree::Document::parse(&out).unwrap();
    assert_eq!(doc.root_element().attribute("data-comparison"), Some("a>b"));
    let style = doc.descendants().rfind(|n| n.has_tag_name("text")).unwrap().attribute("style").unwrap();
    assert!(style.contains(r#""Foo 2", 'Foo', sans-serif"#), "{style}");
    assert!(!safe_family_name(r#"Foo", Bar"#));
}

fn table_offset(bytes: &[u8], tag: &[u8; 4]) -> usize {
    read_fonts::FontRef::new(bytes)
        .unwrap()
        .table_directory()
        .table_records()
        .iter()
        .find(|r| r.tag() == read_fonts::types::Tag::new(tag))
        .unwrap()
        .offset() as usize
}

#[test]
fn faces_with_the_same_postscript_name_embed_the_selected_file() {
    let regular = crate::fonts::default().bytes().next().unwrap().to_vec();
    let mut medium = regular.clone();
    // A separately supplied face with the same names but a different OS/2 weight.
    let weight = table_offset(&medium, b"OS/2") + 4;
    medium[weight..weight + 2].copy_from_slice(&500u16.to_be_bytes());
    let fonts = FontSet::new(vec![regular, medium]);
    let svg = format!(r#"{SVG}<text font-family="arial">A</text><text font-family="arial" font-weight="500">x</text></svg>"#);
    let out = embed(&svg, &fonts).unwrap();
    let files: Vec<_> = out
        .split("base64,")
        .skip(1)
        .map(|s| STANDARD.decode(s.split_once(')').unwrap().0).unwrap())
        .collect();
    assert_eq!(files.len(), 2);
    for ((embedded, supplied), chars) in files.iter().zip(fonts.bytes()).zip(["A", "x"]) {
        assert!(*embedded == subset_of(supplied, chars));
    }
}

#[test]
fn collections_and_restricted_fonts_fail_explicitly() {
    let svg = format!("{SVG}<text font-family=\"Noto Sans\">a</text></svg>");
    let regular = crate::fonts::default().bytes().next().unwrap().to_vec();
    // A one-face collection holding the regular face.
    let mut collection = b"ttcf\0\x01\0\0\0\0\0\x01\0\0\0\x10".to_vec();
    let mut face = regular.clone();
    let tables = u16::from_be_bytes([face[4], face[5]]) as usize;
    for t in 0..tables {
        let at = 12 + t * 16 + 8;
        let offset = u32::from_be_bytes(face[at..at + 4].try_into().unwrap()) + 16;
        face[at..at + 4].copy_from_slice(&offset.to_be_bytes());
    }
    collection.extend(face);
    let e = embed(&svg, &FontSet::new(vec![collection])).unwrap_err();
    assert!(format!("{e:#}").contains("font collection"), "{e:#}");
    // fsType 0x0002: restricted license embedding.
    let mut restricted = regular;
    let offset = table_offset(&restricted, b"OS/2");
    restricted[offset + 8..offset + 10].copy_from_slice(&2u16.to_be_bytes());
    let e = embed(&svg, &FontSet::new(vec![restricted.clone()])).unwrap_err();
    assert!(format!("{e:#}").contains("restricted license embedding"), "{e:#}");
    // OS/2 v2 permits preview and print even when the restricted bit is also set.
    restricted[offset..offset + 2].copy_from_slice(&2u16.to_be_bytes());
    restricted[offset + 8..offset + 10].copy_from_slice(&6u16.to_be_bytes());
    assert!(embed(&svg, &FontSet::new(vec![restricted])).unwrap().contains("@font-face"));
}

/// Noto Sans Mono, Noto Sans Math and DejaVu Sans: `∑` is in both of the
/// latter (Noto Sans Math first), the snowman only in DejaVu Sans.
fn overlapping() -> FontSet {
    FontSet::new(vec![
        include_bytes!("../../../assets/fonts/core/NotoSansMono-Regular.ttf").to_vec(),
        include_bytes!("../../../assets/fonts/core/NotoSansMono-Bold.ttf").to_vec(),
        include_bytes!("../../../fixtures/fonts/NotoSansMath-Regular.ttf").to_vec(),
        include_bytes!("../../../fixtures/fonts/DejaVuSans.ttf").to_vec(),
    ])
}

/// The family of the face `fonts` draws `c` with in `text` (courier).
fn drawn(fonts: &FontSet, text: &str, c: char) -> String {
    let (_, id) = RenderFonts::new(fonts, None)
        .drawn_faces("courier", 400, false, text)
        .unwrap()
        .into_iter()
        .find(|&(d, _)| d == c)
        .unwrap();
    fonts.database().face(id).unwrap().families[0].0.clone()
}

/// Embedding through a session's caches reuses and keeps shaped runs
/// within the budget and embeds as without them.
#[test]
fn cached_runs_embed_as_uncached_ones() {
    let fonts = overlapping();
    let svg = format!(
        "{SVG}<text font-family=\"courier\">a \u{2603}\u{2211}</text>\
        <text font-family=\"courier\" font-weight=\"700\">\u{2211}b</text>\
        <text font-family=\"courier\">a \u{2603}\u{2211}</text></svg>"
    );
    let expected = embed(&svg, &fonts).unwrap().into_owned();
    assert!(expected.contains("unicode-range"), "{expected}");
    for budget in [crate::cache::DEFAULT_CACHE_BUDGET, 200, 0] {
        let caches = crate::cache::Caches::new(budget);
        for _ in 0..2 {
            assert_eq!(embed_fonts(&svg, &RenderFonts::new(&fonts, Some(&caches))).unwrap(), expected, "{budget}");
            assert!(caches.used() <= budget);
        }
        if budget == crate::cache::DEFAULT_CACHE_BUDGET {
            // The two distinct texts, the repeated one reused.
            assert_eq!(caches.runs.len(), 2);
        }
    }
}

#[test]
fn each_character_takes_its_own_fallback_face() {
    let fonts = overlapping();
    // The snowman's face covers `∑` too, but `∑` keeps its own fallback
    // face in either order.
    for text in ["\u{2603}\u{2211}\u{2211}", "\u{2211}\u{2211}\u{2603}"] {
        assert_eq!(drawn(&fonts, text, '\u{2211}'), "Noto Sans Math", "{text}");
        assert_eq!(drawn(&fonts, text, '\u{2603}'), "DejaVu Sans", "{text}");
    }
}

#[test]
fn fallback_faces_are_declared_once_for_the_characters_they_draw() {
    let fonts = overlapping();
    let svg = format!(
        "{SVG}<text font-family=\"courier\">a\u{2603}\u{2211}</text>\
        <text font-family=\"courier\" font-weight=\"700\">\u{2211}\u{2211}\u{2603}</text>\
        <text font-family=\"courier\">b</text></svg>"
    );
    let out = embed(&svg, &fonts).unwrap();
    let doc = roxmltree::Document::parse(&out).unwrap();
    // The measured faces, each declared once with its own descriptors and
    // exactly the characters it draws.
    assert_eq!(
        faces(&out),
        [
            "font-family:\"courier\";font-weight:400;font-style:normal;format(\"truetype\");",
            "font-family:\"courier\";font-weight:700;font-style:normal;format(\"truetype\");",
            "font-family:\"DejaVu Sans\";font-weight:400;font-style:normal;format(\"truetype\");unicode-range:U+2603;",
            "font-family:\"Noto Sans Math\";font-weight:400;font-style:normal;format(\"truetype\");unicode-range:U+2211;",
        ]
    );
    // The bold face draws none of its own: it is declared with .notdef
    // only, so bold text still finds the measured fallbacks.
    assert_eq!(files(&out)[1], subset_of(fonts.bytes().nth(1).unwrap(), ""));
    let data = out.split("base64,").nth(3).unwrap();
    let data = &data[..data.find(')').unwrap()];
    assert_eq!(STANDARD.decode(data).unwrap(), subset_of(fonts.bytes().nth(3).unwrap(), "\u{2603}"));
    // The text elements name them after their first family, in the order
    // they use them; text without fallback characters is unchanged.
    let styles: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("text"))
        .map(|n| n.attribute("style"))
        .collect();
    assert_eq!(
        styles,
        [
            Some("font-family: \"courier\", \"DejaVu Sans\", \"Noto Sans Math\", courier !important;"),
            Some("font-family: \"courier\", \"Noto Sans Math\", \"DejaVu Sans\", courier !important;"),
            None
        ]
    );
    assert_eq!(unicode_range(&BTreeSet::from(['a', 'c', 'b', 'x'])), "U+61-63,U+78");
}

#[test]
fn the_bundled_set_embeds_its_other_faces_as_fallbacks() {
    // Noto Sans lacks the arrow, which Noto Sans Mono draws (Noto Sans
    // Math with the `fallback-fonts` feature).
    let fonts = crate::fonts::default();
    let svg = format!("{SVG}<text font-family=\"arial\">x\u{2192}</text></svg>");
    let out = embed(&svg, &fonts).unwrap();
    let family = if crate::fonts::BUNDLES_FALLBACKS {
        "Noto Sans Math"
    } else {
        "Noto Sans Mono"
    };
    assert_eq!(
        faces(&out),
        [
            "font-family:\"arial\";font-weight:400;font-style:normal;format(\"truetype\");".to_owned(),
            format!("font-family:\"{family}\";font-weight:400;font-style:normal;format(\"truetype\");unicode-range:U+2192;"),
        ]
    );
}

#[cfg(feature = "fallback-fonts")]
#[test]
fn noto_fallbacks_are_embedded_once_for_emoji_and_cjk() {
    let fonts = crate::fonts::default();
    let mut svg = SVG.to_owned();
    for family in ["arial", "courier", "times"] {
        for weight in [400, 700] {
            svg += &format!(
                "<text font-family=\"{family}\" font-weight=\"{weight}\">Go \u{1f680}\u{2196} \u{65e5}\u{672c}</text>\
                <text font-family=\"{family}\" font-weight=\"{weight}\">\u{2196}\u{1f680}</text>"
            );
        }
    }
    svg += "</svg>";
    let out = embed(&svg, &fonts).unwrap();
    let rules = faces(&out);
    let fallbacks: Vec<_> = rules.iter().filter(|r| r.contains("unicode-range")).collect();
    // `↖` is drawn with Noto Sans Math before or after the rocket.
    assert_eq!(
        fallbacks,
        [
            "font-family:\"Noto Emoji\";font-weight:400;font-style:normal;format(\"truetype\");unicode-range:U+1F680;",
            "font-family:\"Noto Sans Math\";font-weight:400;font-style:normal;format(\"truetype\");unicode-range:U+2196;",
            "font-family:\"Noto Sans CJK SC\";font-weight:400;font-style:normal;format(\"opentype\");unicode-range:U+65E5,U+672C;",
        ]
    );
    assert_eq!(rules.len(), 6 + 3);
    // Within the limit: each fallback file once.
    let decoded: usize = out
        .split("base64,")
        .skip(1)
        .map(|s| STANDARD.decode(&s[..s.find(')').unwrap()]).unwrap().len())
        .sum();
    assert!(decoded <= MAX_EMBEDDED_BYTES);
    assert_eq!(out.matches("format(\"opentype\")").count(), 1);
    // Joiners and variation selectors stay with their emoji.
    let sequence = RenderFonts::new(&fonts, None)
        .drawn_faces("arial", 400, false, "\u{1f468}\u{200d}\u{1f469}\u{fe0f}")
        .unwrap();
    assert!(sequence.iter().all(|&(_, f)| f == sequence[0].1));
}

#[cfg(feature = "fallback-fonts")]
#[test]
fn mixed_scripts_embed_the_faces_that_draw_them() {
    // An arrow, Hebrew and Coptic in a sans and a serif label: each
    // character's face is declared once with exactly its characters, and
    // the arrow takes Noto Sans Math, not Noto Sans Mono.
    let fonts = crate::fonts::default();
    let svg = format!(
        "{SVG}<text font-family=\"arial\">a \u{2192} \u{5e9}\u{5dc}</text>\
        <text font-family=\"times\">\u{2c81}\u{2192}b</text></svg>"
    );
    let out = embed(&svg, &fonts).unwrap();
    assert_eq!(
        faces(&out),
        [
            "font-family:\"arial\";font-weight:400;font-style:normal;format(\"truetype\");",
            "font-family:\"times\";font-weight:400;font-style:normal;format(\"truetype\");",
            "font-family:\"Noto Sans Math\";font-weight:400;font-style:normal;format(\"truetype\");unicode-range:U+2192;",
            "font-family:\"Noto Sans Hebrew\";font-weight:400;font-style:normal;format(\"truetype\");unicode-range:U+5DC,U+5E9;",
            "font-family:\"Noto Sans Coptic\";font-weight:400;font-style:normal;format(\"truetype\");unicode-range:U+2C81;",
        ]
    );
    let doc = roxmltree::Document::parse(&out).unwrap();
    let styles: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("text"))
        .map(|n| n.attribute("style"))
        .collect();
    assert_eq!(
        styles,
        [
            Some("font-family: \"arial\", \"Noto Sans Math\", \"Noto Sans Hebrew\", arial !important;"),
            Some("font-family: \"times\", \"Noto Sans Coptic\", \"Noto Sans Math\", times !important;"),
        ]
    );
}

#[test]
fn rewritten_styles_keep_character_references_for_white_space() {
    let fonts = crate::fonts::default();
    // The second list is renamed (`Foo 2`), so its style is rewritten.
    let svg = format!("{SVG}<text style=\"font-family: Foo, serif\">a</text><text style=\"--x:a&#10;b;font-family: Foo, sans-serif\">b</text></svg>");
    let out = embed(&svg, &fonts).unwrap();
    let doc = roxmltree::Document::parse(&out).unwrap();
    let style = doc
        .descendants()
        .filter(|n| n.has_tag_name("text"))
        .nth(1)
        .unwrap()
        .attribute("style")
        .unwrap();
    assert!(style.starts_with("--x:a\nb;"), "{style:?}");
}

/// The embedded files of `out`, decoded.
fn files(out: &str) -> Vec<Vec<u8>> {
    out.split("base64,")
        .skip(1)
        .map(|s| STANDARD.decode(s.split_once(')').unwrap().0).unwrap())
        .collect()
}

#[test]
fn css_that_transforms_text_widens_the_subsets() {
    let fonts = crate::fonts::default();
    let regular = fonts.bytes().next().unwrap();
    let svg = format!(
        "{SVG}<style>.a{{text-transform:uppercase}}.a::after{{content:\"!\"}}</style>\
        <text class=\"a\" font-family=\"arial\">ab</text></svg>"
    );
    let out = embed(&svg, &fonts).unwrap();
    assert_eq!(files(&out), [subset_of(regular, "abAB!")]);
}

#[test]
fn line_breaks_keep_the_space_they_draw_as() {
    let fonts = crate::fonts::default();
    let svg = format!("{SVG}<text font-family=\"arial\">a\nb</text></svg>");
    let out = embed(&svg, &fonts).unwrap();
    assert_eq!(files(&out), [subset_of(fonts.bytes().next().unwrap(), "a\nb ")]);
}

#[test]
fn undeterminable_characters_and_unsubsettable_faces_embed_whole() {
    let fonts = crate::fonts::default();
    let regular = fonts.bytes().next().unwrap().to_vec();
    let svg = format!("{SVG}<style>.a::after{{content:attr(title)}}</style><text class=\"a\" font-family=\"arial\">a</text></svg>");
    let (out, warnings) = crate::engine::collect_warnings(|| embed(&svg, &fonts).unwrap().into_owned());
    assert_eq!(files(&out), std::slice::from_ref(&regular));
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].kind, crate::engine::WarningKind::WholeFont);
    assert!(warnings[0].message.contains("content: attr(title)"), "{}", warnings[0].message);
    // fsType 0x0100: no subsetting.
    let mut whole = regular;
    let offset = table_offset(&whole, b"OS/2") + 8;
    whole[offset..offset + 2].copy_from_slice(&0x0100u16.to_be_bytes());
    let fonts = FontSet::new(vec![whole.clone()]);
    let svg = format!("{SVG}<text font-family=\"Noto Sans\">a</text></svg>");
    let (out, warnings) = crate::engine::collect_warnings(|| embed(&svg, &fonts).unwrap().into_owned());
    assert_eq!(files(&out), [whole]);
    assert!(warnings[0].message.contains("does not allow subsetting"), "{}", warnings[0].message);
}
