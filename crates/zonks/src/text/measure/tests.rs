use super::*;
use crate::output::svg_text::Paint;

fn book() -> crate::text::fonts::FontBook<'static> {
    static SET: std::sync::LazyLock<crate::fonts::FontSet> = std::sync::LazyLock::new(crate::fonts::default);
    SET.book().unwrap()
}

#[test]
fn repeated_measurements_share_the_shaped_runs() {
    let faces = book();
    let cache = crate::cache::Caches::new(crate::cache::DEFAULT_CACHE_BUDGET);
    let book = crate::text::fonts::FontBook::new(&faces, Some(&cache));
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let first = font_runs(&book, font, "office").unwrap();
    let warm = font_runs(&book, font, "office").unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &warm));
    cache.clear();
    let fresh = font_runs(&book, font, "office").unwrap();
    assert!(!std::sync::Arc::ptr_eq(&first, &fresh));
}

#[test]
fn advances_are_unrounded_shaped_sums() {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let a = advance(book, font, "A").unwrap();
    let v = advance(book, font, "V").unwrap();
    let av = advance(book, font, "AV").unwrap();
    // Kerning pulls the pair together; nothing is rounded to a grid.
    assert!(av < a + v, "{av} {a} {v}");
    let b = svg_text_box_at(book, &[(font, "AV".into())], 0.0).unwrap();
    assert_eq!(b.width, av);
    let (ascent, descent) = ascent_descent(book, font).unwrap();
    assert_eq!((b.y, b.height), (-ascent, ascent + descent));
}

#[test]
fn missing_hhea_ascent_keeps_the_hhea_descent() {
    use read_fonts::{FontRef, TableProvider, types::Tag};

    let mut bytes = include_bytes!("../../../assets/fonts/LiberationSans-Regular.ttf").to_vec();
    let face = FontRef::new(&bytes).unwrap();
    let os2 = face.os2().unwrap();
    let ascent = f64::from(os2.s_typo_ascender());
    let descent = -f64::from(face.hhea().unwrap().descender().to_i16());
    let line_gap = f64::from(os2.s_typo_line_gap());
    let units_per_em = f64::from(face.head().unwrap().units_per_em());
    let hhea = face
        .table_directory()
        .table_records()
        .iter()
        .find(|r| r.tag() == Tag::new(b"hhea"))
        .unwrap();
    let offset = hhea.offset() as usize + 4;
    bytes[offset..offset + 2].copy_from_slice(&0i16.to_be_bytes());
    let set = crate::fonts::FontSet::new(vec![bytes]);
    let book = set.book().unwrap();
    let font = book.font("Arial", 400, false, units_per_em).unwrap();
    assert_eq!(ascent_descent(&book, font).unwrap(), (ascent, descent));
    assert_eq!(normal_line_spacing(&book, font).unwrap(), ascent + descent + line_gap);
}

#[test]
fn normal_line_spacing_rounds_each_metric_like_blink() {
    // Headless Chromium with the bundled Liberation Sans: 18 px at 16 px, 16 px at 14 px.
    let book = &book();
    for (size, line) in [(16.0, 18.0), (14.0, 16.0)] {
        let font = book.font("sans-serif", 400, false, size).unwrap();
        assert_eq!(normal_line_spacing(book, font).unwrap(), line);
    }
}

#[test]
fn character_positions_include_each_runs_byte_offset() {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    // The noncharacter is replaced in a separate run between multibyte
    // characters. The following covered run starts after all their bytes.
    let a = advance(book, font, "é").unwrap();
    let replacement = advance(book, font, "\u{fffd}").unwrap();
    let b = advance(book, font, "ç").unwrap();
    assert_eq!(
        shaping::char_positions(book, font, "é\u{fffe}ç").unwrap(),
        [0.0, a, a + replacement, a + replacement + b]
    );
}

#[test]
fn wrapping_breaks_greedily_and_hangs_spaces() {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let runs = vec![("lined-rectangle shape".to_owned(), TextStyle::default(), Paint::default())];
    let text =
        |lines: &[Vec<(String, TextStyle, Paint)>]| -> Vec<String> { lines.iter().map(|l| l.iter().map(|r| r.0.as_str()).collect()).collect() };
    let (one, widest) = wrap(book, &fonts, &runs, 1000.0, WhiteSpace::Normal).unwrap();
    assert_eq!(text(&one), ["lined-rectangle shape"]);
    assert_eq!(widest, advance(book, font, "rectangle").unwrap());
    let (two, _) = wrap(book, &fonts, &runs, 120.0, WhiteSpace::Normal).unwrap();
    assert_eq!(text(&two), ["lined-rectangle", "shape"]);
    let (three, _) = wrap(book, &fonts, &runs, 10.0, WhiteSpace::Normal).unwrap();
    assert_eq!(text(&three), ["lined-", "rectangle", "shape"]);
}

#[test]
fn soft_hyphens_are_invisible_unless_a_line_breaks_there() {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let runs = vec![("ab\u{ad}cd".to_owned(), TextStyle::default(), Paint::default())];
    let text: fn(&[Vec<html::PaintedRun>]) -> Vec<String> = |lines| lines.iter().map(|l| l.iter().map(|r| r.0.as_str()).collect()).collect();
    assert_eq!(advance(book, font, "ab\u{ad}cd").unwrap(), advance(book, font, "abcd").unwrap());
    let (one, _) = wrap(book, &fonts, &runs, 1000.0, WhiteSpace::Normal).unwrap();
    assert_eq!(text(&one), ["ab\u{ad}cd"]);
    // The broken line draws a hyphen, and its width counts it.
    let (two, widest) = wrap(book, &fonts, &runs, 1.0, WhiteSpace::Normal).unwrap();
    assert_eq!(text(&two), ["ab-", "cd"]);
    let hyphenated = advance(book, font, "ab").unwrap() + advance(book, font, "-").unwrap();
    assert!((widest - hyphenated.max(advance(book, font, "cd").unwrap())).abs() < 1e-9);
}

#[test]
fn end_spaces_do_not_count_when_fitting() {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let runs = vec![("aa bb cc".to_owned(), TextStyle::default(), Paint::default())];
    // Exactly "aa bb" wide: the space after "bb" hangs.
    let width = advance(book, font, "aa bb").unwrap();
    let (lines, _) = wrap(book, &fonts, &runs, width, WhiteSpace::Normal).unwrap();
    let text: Vec<String> = lines.iter().map(|l| l.iter().map(|r| r.0.as_str()).collect()).collect();
    assert_eq!(text, ["aa bb", "cc"]);
}

/// A one-line HTML block of plain `text`.
fn text_block(text: &str) -> HtmlBlock {
    HtmlBlock {
        lines: vec![HtmlLine {
            runs: vec![(text.to_owned(), TextStyle::default())],
            paints: vec![Paint::default()],
        }],
        line_height: LineHeight::Inherited,
        margin_top: 0.0,
        margin_bottom: 0.0,
        padding: 0.0,
        paint: Paint::default(),
    }
}

#[test]
fn break_spaces_keep_a_broken_line_s_trailing_space_for_centring() {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let first_line = |white_space| {
        let ((width, _, layout), (lines, _)) = html_blocks_text(book, &fonts, &[text_block("aaaa bbbb")], 60.0, 0.0, white_space).unwrap();
        assert_eq!((width, layout), (60.0, HtmlLayout::Wrapped));
        assert_eq!(lines.len(), 2);
        let text: String = lines[0].runs.iter().map(|r| r.text.as_str()).collect();
        // The left edge of the centred line.
        (text, (width - lines[0].width) / 2.0)
    };
    // Chromium (16px sans-serif, 60px box, `text-align: center`): line 1
    // starts at 9.97 under `break-spaces` and at 12.20 under `normal`.
    let (text, x) = first_line(WhiteSpace::BreakSpaces);
    assert_eq!(text, "aaaa ");
    assert!((x - 9.97).abs() < 0.02, "{x}");
    let (text, x) = first_line(WhiteSpace::Normal);
    assert_eq!(text, "aaaa");
    assert!((x - 12.20).abs() < 0.01, "{x}");
}

#[test]
fn break_spaces_fit_a_line_with_its_trailing_space() {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let runs = vec![("aa bb cc".to_owned(), TextStyle::default(), Paint::default())];
    let text = |lines: Vec<Vec<html::PaintedRun>>| -> Vec<String> { lines.iter().map(|l| l.iter().map(|r| r.0.as_str()).collect()).collect() };
    // Exactly "aa bb" wide: "aa bb " no longer fits, so the break moves
    // before "bb"; the text's end still hangs nothing.
    let width = advance(book, font, "aa bb").unwrap();
    let (lines, _) = wrap(book, &fonts, &runs, width, WhiteSpace::BreakSpaces).unwrap();
    assert_eq!(text(lines), ["aa ", "bb cc"]);
    let (lines, _) = wrap(book, &fonts, &runs, width, WhiteSpace::Normal).unwrap();
    assert_eq!(text(lines), ["aa bb", "cc"]);
    // A line that breaks at a soft hyphen or after a hyphen has no space.
    let runs = vec![("ab\u{ad}cd ef-gh".to_owned(), TextStyle::default(), Paint::default())];
    let (lines, _) = wrap(book, &fonts, &runs, 1.0, WhiteSpace::BreakSpaces).unwrap();
    assert_eq!(text(lines), ["ab-", "cd ", "ef-", "gh"]);
}

#[test]
fn break_spaces_min_content_counts_the_space_after_a_long_word() {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let label = "GITHUB_STEP_SUMMARY \u{b7} GITHUB_OUTPUT";
    let word = advance(book, font, "GITHUB_STEP_SUMMARY").unwrap();
    // Shaped together: the face kerns "Y" and the space.
    let spaced = advance(book, font, "GITHUB_STEP_SUMMARY ").unwrap();
    assert!(spaced > word);
    let measure = |white_space| {
        let ((width, _, layout), (lines, _)) = html_blocks_text(book, &fonts, &[text_block(label)], 100.0, 0.0, white_space).unwrap();
        assert_eq!(layout, HtmlLayout::Wrapped);
        (width, lines[0].width)
    };
    // Chromium: a 278px word makes the table 282.44px wide (one space more).
    let (table, line) = measure(WhiteSpace::BreakSpaces);
    assert!((table - spaced).abs() < 1e-9, "{table}");
    assert_eq!(line, table);
    // Under `normal` the space hangs: one space narrower (the word kerned
    // against it as Chromium shapes the run).
    let (table, _) = measure(WhiteSpace::Normal);
    assert!((spaced - table - advance(book, font, " ").unwrap()).abs() < 1e-9, "{table}");
    assert!(table < word);
}

#[test]
fn run_places_come_from_one_shaping_pass() {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let yellow = Paint {
        background: Some("yellow".into()),
        ..Paint::default()
    };
    // Many highlighted runs: each placed at the advance before it.
    let runs: Vec<(String, TextStyle, Paint)> = (0..200).map(|k| (format!("w{k} "), TextStyle::default(), yellow.clone())).collect();
    let line = super::lines::text_line(book, &fonts, &runs, 0.0).unwrap();
    let whole: String = runs.iter().map(|r| r.0.as_str()).collect();
    assert!((line.width - advance(book, font, &whole).unwrap()).abs() < 1e-6);
    for pair in line.runs.windows(2) {
        assert!((pair[0].x + pair[0].width - pair[1].x).abs() < 1e-6);
    }
}

#[test]
fn line_boxes_grow_for_scripts_and_images() {
    use super::html::{HtmlBlock, HtmlLine, LineHeight};
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let line = |runs: Vec<(&str, TextStyle)>| HtmlBlock {
        lines: vec![HtmlLine {
            paints: runs.iter().map(|_| Paint::default()).collect(),
            runs: runs.into_iter().map(|(t, s)| (t.to_owned(), s)).collect(),
        }],
        line_height: LineHeight::Inherited,
        margin_top: 0.0,
        margin_bottom: 0.0,
        padding: 0.0,
        paint: Paint::default(),
    };
    let height = |b: HtmlBlock| {
        super::html::html_blocks_box(book, &fonts, &[b], 1e6, 0.0, WhiteSpace::Normal)
            .unwrap()
            .0
            .1
    };
    let plain = height(line(vec![("x", TextStyle::default())]));
    assert_eq!(plain, 24.0);
    let sup = TextStyle {
        script: Script::default().nested(true).unwrap(),
        ..TextStyle::default()
    };
    let sub = TextStyle {
        script: Script::default().nested(false).unwrap(),
        ..TextStyle::default()
    };
    let raised = height(line(vec![("x", TextStyle::default()), ("2", sup)]));
    assert!(raised > plain, "{raised}");
    let lowered = height(line(vec![("x", TextStyle::default()), ("2", sub)]));
    assert!(lowered >= plain, "{lowered}");
    let image = TextStyle {
        object: Some(ObjectSize {
            width: 10.0,
            height: 50.0,
            drop: 0.0,
        }),
        ..TextStyle::default()
    };
    let tall = height(line(vec![("x", TextStyle::default()), ("\u{fffc}", image)]));
    // The image above the baseline plus the strut below it.
    let (ascent, descent) = ascent_descent(book, font).unwrap();
    let below = descent + (24.0 - ascent - descent) / 2.0;
    assert!((tall - (50.0 + below)).abs() < 1e-9, "{tall}");
    // Its width is its own, not a glyph's.
    let width = super::html::html_blocks_box(book, &fonts, &[line(vec![("\u{fffc}", image)])], 1e6, 0.0, WhiteSpace::Normal)
        .unwrap()
        .0
        .0;
    assert_eq!(width, 10.0);
}

#[test]
fn line_breaks_split_on_javascript_white_space() {
    assert_eq!(
        split_line_breaks("a<br>b<BR />c<bR\u{feff}/>d<br\u{85}>e<br/ >f<"),
        ["a", "b", "c", "d<br\u{85}>e<br/ >f<"]
    );
    assert_eq!(split_line_breaks(""), [""]);
    assert_eq!(split_line_breaks("<br>"), ["", ""]);
}

/// Liberation Sans with DejaVu Sans as the face for Hebrew and Arabic.
fn rtl_set() -> crate::fonts::FontSet {
    crate::fonts::FontSet::new(vec![
        include_bytes!("../../../assets/fonts/LiberationSans-Regular.ttf").to_vec(),
        include_bytes!("../../../fixtures/fonts/DejaVuSans.ttf").to_vec(),
    ])
}

#[test]
fn bidi_splits_text_into_directional_level_runs() {
    assert_eq!(shaping::directional_runs("plain text"), [(0..10, false)]);
    // UAX #9 at a left-to-right paragraph level: the space after the
    // Hebrew word joins it, the digits after it take level 2.
    assert_eq!(
        shaping::directional_runs("Hello שלום 123 world"),
        [(0..6, false), (6..15, true), (15..18, false), (18..24, false)]
    );
    assert_eq!(shaping::directional_runs("مرحبا بالعالم"), [(0..25, true)]);
}

#[test]
fn right_to_left_runs_shape_joined_in_logical_order() {
    let set = rtl_set();
    let book = &set.book().unwrap();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let word = "سلم";
    let runs = font_runs(book, font, word).unwrap();
    assert_eq!(runs.len(), 1);
    let clusters: Vec<u32> = runs[0].glyphs.iter().map(|g| g.cluster).collect();
    assert!(clusters.is_sorted(), "{clusters:?}");
    // Joined (initial, medial, final forms), not the isolated letters.
    let isolated: f64 = word.chars().map(|c| advance(book, font, &c.to_string()).unwrap()).sum();
    let joined = advance(book, font, word).unwrap();
    assert!(joined < isolated, "{joined} {isolated}");
    let positions = shaping::char_positions(book, font, word).unwrap();
    assert!(positions.is_sorted() && positions[3] == joined, "{positions:?}");
}

#[test]
fn mixed_direction_text_measures_each_run_on_its_own() {
    let set = rtl_set();
    let book = &set.book().unwrap();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let whole = advance(book, font, "Hello שלום 123 world").unwrap();
    let parts: f64 = ["Hello ", "שלום ", "123", " world"].iter().map(|t| advance(book, font, t).unwrap()).sum();
    assert_eq!(whole, parts);
    let arabic = advance(book, font, "السعر 250 دينار").unwrap();
    let parts: f64 = ["السعر ", "250", " دينار"].iter().map(|t| advance(book, font, t).unwrap()).sum();
    assert_eq!(arabic, parts);
}
