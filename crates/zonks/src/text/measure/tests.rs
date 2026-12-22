use super::*;
use crate::output::svg_text::Paint;

/// The bundled faces, the fonts of the Chromium measurements below
/// (`tools/chromium-captures`); `sans-serif` resolves to Noto Sans.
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

/// Any numeric weight measures with the face CSS font matching picks from
/// Noto Sans' Regular and Bold (Chromium 159, `tools/chromium-captures`
/// probes: a `white-space: pre` span's width).
#[test]
fn numeric_font_weights_measure_the_css_matched_face() {
    let book = &book();
    for (weight, chromium) in [(100, 112.34375), (500, 112.34375), (600, 119.5625), (900, 119.5625)] {
        let font = book.font("Noto Sans", weight, false, 16.0).unwrap();
        let width = advance(book, font, "Weighted label").unwrap();
        assert!((width - chromium).abs() < 0.02, "{weight}: {width}, Chromium {chromium}");
    }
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

    let mut bytes = include_bytes!("../../../assets/fonts/core/NotoSans-Regular.ttf").to_vec();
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
    // Headless Chromium with Noto Sans (Arial's line metrics, 0.905 +
    // 0.212 + 0.033 em): 18 px at 16 px (14 + 3 + 1), 16 px at 14 px (13 +
    // 3 + 0).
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
            preserved: None,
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
    // Chromium (16px Noto Sans, 60px box, `text-align: center`): line 1
    // starts at 9.953 under `break-spaces` and at 12.047 under `normal`.
    let (text, x) = first_line(WhiteSpace::BreakSpaces);
    assert_eq!(text, "aaaa ");
    assert!((x - 9.953).abs() < 0.02, "{x}");
    let (text, x) = first_line(WhiteSpace::Normal);
    assert_eq!(text, "aaaa");
    assert!((x - 12.047).abs() < 0.01, "{x}");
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
    // Shaped together (Noto Sans does not kern "Y" and the space).
    let spaced = advance(book, font, "GITHUB_STEP_SUMMARY ").unwrap();
    assert!(spaced > word);
    let measure = |white_space| {
        let ((width, _, layout), (lines, _)) = html_blocks_text(book, &fonts, &[text_block(label)], 100.0, 0.0, white_space).unwrap();
        assert_eq!(layout, HtmlLayout::Wrapped);
        (width, lines[0].width)
    };
    // Chromium: a 189.13px word makes the table 193.28px wide (one space more).
    let (table, line) = measure(WhiteSpace::BreakSpaces);
    assert!((table - spaced).abs() < 1e-9, "{table}");
    assert_eq!(line, table);
    // Under `normal` the space hangs: one space narrower, the word's width
    // (Chromium: 189.13px).
    let (table, _) = measure(WhiteSpace::Normal);
    assert!((spaced - table - advance(book, font, " ").unwrap()).abs() < 1e-9, "{table}");
    assert!((table - word).abs() < 1e-9, "{table} {word}");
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
            preserved: None,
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
    // Written `\n`s break too (Mermaid 13), but not in `$$…$$` math.
    assert_eq!(split_line_breaks("a\\nb<br>c\\Nd"), ["a", "b", "c", "d"]);
    assert_eq!(split_line_breaks("$$\\neq$$\\nx"), ["$$\\neq$$", "x"]);
    assert_eq!(split_line_breaks("a\\tb\\"), ["a\\tb\\"]);
}

/// Noto Sans with DejaVu Sans as the face for Hebrew and Arabic.
fn rtl_set() -> crate::fonts::FontSet {
    crate::fonts::FontSet::new(vec![
        include_bytes!("../../../assets/fonts/core/NotoSans-Regular.ttf").to_vec(),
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

/// A one-line HTML block of `text` as `white-space: nowrap` collapses it,
/// with `text` itself kept for `break-spaces`.
fn spaced_block(text: &str) -> HtmlBlock {
    let collapsed = text.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
    let mut block = text_block(&collapsed);
    block.lines[0].preserved = Some(vec![(text.to_owned(), TextStyle::default(), Paint::default())]);
    block
}

/// Each line of a wrapped `break-spaces` label of `text` in a box `width`
/// wide (16px sans-serif): its text and the left edge of the centred line.
fn spaced_lines(text: &str, width: f64) -> (f64, Vec<(String, f64)>) {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let ((table, _, layout), (lines, _)) = html_blocks_text(book, &fonts, &[spaced_block(text)], width, 0.0, WhiteSpace::BreakSpaces).unwrap();
    assert_eq!(layout, HtmlLayout::Wrapped);
    let lines = lines
        .iter()
        .map(|l| (l.runs.iter().map(|r| r.text.as_str()).collect(), (table - l.width) / 2.0))
        .collect();
    (table, lines)
}

/// Asserts the lines' texts and left edges (Chromium's, to 0.02px).
fn assert_lines(lines: &[(String, f64)], expected: &[(&str, f64)]) {
    let texts: Vec<&str> = lines.iter().map(|(t, _)| t.as_str()).collect();
    let wanted: Vec<&str> = expected.iter().map(|(t, _)| *t).collect();
    assert_eq!(texts, wanted);
    for ((_, x), (t, want)) in lines.iter().zip(expected) {
        assert!((x - want).abs() < 0.02, "{t:?} starts at {x}, Chromium at {want}");
    }
}

// The expected edges below are Chromium's (16px Noto Sans, a
// `display: table` div `width` px wide, `white-space: break-spaces`,
// `text-align: center`; jdi #280).

#[test]
fn break_spaces_keep_runs_of_spaces() {
    let (_, lines) = spaced_lines("aaa  bbb  ccc  ddd", 60.0);
    assert_lines(&lines, &[("aaa  ", 12.375), ("bbb  ", 11.078), ("ccc  ", 14.313), ("ddd", 15.234)]);
}

#[test]
fn break_spaces_keep_leading_and_trailing_spaces() {
    let (_, lines) = spaced_lines("  aaa bbb ccc ddd", 60.0);
    assert_lines(&lines, &[("  aaa ", 10.281), ("bbb ", 13.156), ("ccc ddd", 1.625)]);
    // The text's end takes its width too.
    let (_, lines) = spaced_lines("aaa bbb ccc ddd  ", 60.0);
    assert_lines(&lines, &[("aaa ", 14.453), ("bbb ", 13.156), ("ccc ", 16.391), ("ddd  ", 11.078)]);
}

#[test]
fn break_spaces_break_between_spaces() {
    let (_, lines) = spaced_lines("aaa      bbb", 40.0);
    assert_lines(&lines, &[("aaa   ", 0.281), ("   ", 13.75), ("bbb", 5.234)]);
    // A space at a line's start stays; the min-content width is the word
    // with one space.
    let (table, lines) = spaced_lines("aaa    bbb", 1.0);
    assert!((table - 31.094).abs() < 0.01, "{table}");
    assert_lines(&lines, &[("aaa ", 0.0), ("   ", 9.297), ("bbb", 0.781)]);
    // Also before a character UAX #14 keeps with the space (`!`).
    let (table, lines) = spaced_lines("aaa !!!", 1.0);
    assert!((table - 31.094).abs() < 0.01, "{table}");
    assert_lines(&lines, &[("aaa ", 0.0), ("!!!", 9.078)]);
}

#[test]
fn break_spaces_advance_tabs_to_their_stops() {
    // Stops every eight spaces (33.28px) from the line start.
    let (_, lines) = spaced_lines("aaa\tbbb ccc ddd", 60.0);
    assert_lines(&lines, &[("aaa\t", 13.359), ("bbb ", 13.156), ("ccc ddd", 1.625)]);
    let (_, lines) = spaced_lines("aaa\t\tbbb ccc", 60.0);
    assert_lines(&lines, &[("aaa\t", 13.359), ("\t", 13.359), ("bbb ccc", 1.625)]);
    let (_, lines) = spaced_lines("\taaa bbb ccc ddd", 60.0);
    assert_lines(&lines, &[("\t", 13.359), ("aaa ", 14.453), ("bbb ", 13.156), ("ccc ddd", 1.625)]);
    // A stop less than half a space away is skipped (`aaaf` ends 0.85px
    // before it; `aaai` 2.22px). Chromium's positions (33.28125 and
    // 66.5625) are whole 1/64 px, the stops 8 * 4.16px.
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let width = |text: &str| {
        let runs = [(text.to_owned(), TextStyle::default(), Paint::default())];
        super::lines::text_line(book, &fonts, &runs, 0.0).unwrap().width
    };
    let b = advance(book, font, "b").unwrap();
    assert!((width("aaai\tb") - b - 33.28125).abs() < 1.0 / 64.0);
    assert!((width("aaaf\tb") - b - 66.5625).abs() < 1.0 / 64.0);
    assert!((width("aaaa\tb") - b - 66.5625).abs() < 1.0 / 64.0);
}

#[test]
fn break_spaces_draw_tabs_as_placed_runs() {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let runs = [("aa\t\tb c".to_owned(), TextStyle::default(), Paint::default())];
    let line = super::lines::text_line(book, &fonts, &runs, 0.0).unwrap();
    let pieces: Vec<(&str, f64)> = line.runs.iter().map(|r| (r.text.as_str(), r.x)).collect();
    assert_eq!(pieces.iter().map(|p| p.0).collect::<Vec<_>>(), ["aa", "\t\t", "b c"]);
    // Chromium: 66.5625 (two stops, whole 1/64 px).
    assert!((pieces[2].1 - 66.5625).abs() < 1.0 / 64.0, "{pieces:?}");
}

#[test]
fn break_spaces_break_at_segment_breaks() {
    let (_, lines) = spaced_lines("aaa \nbbb ccc ddd eee fff ggg hhh", 60.0);
    assert_lines(
        &lines,
        &[
            ("aaa ", 14.453),
            ("bbb ", 13.156),
            ("ccc ", 16.391),
            ("ddd ", 13.156),
            ("eee fff ", 4.047),
            ("ggg ", 13.156),
            ("hhh", 15.156),
        ],
    );
    // A last segment break opens no line.
    let (_, lines) = spaced_lines("aaaaaaaaaaaa bbb\n", 60.0);
    assert_eq!(lines.len(), 2);
}

#[test]
fn white_space_kept_only_when_breaking_spaces() {
    let book = &book();
    let font = book.font("sans-serif", 400, false, 16.0).unwrap();
    let fonts = |_: TextStyle| Ok(font);
    let block = spaced_block("aaa  bbb  ccc  ddd");
    let text = |white_space| {
        let (_, (lines, _)) = html_blocks_text(book, &fonts, std::slice::from_ref(&block), 60.0, 0.0, white_space).unwrap();
        lines
            .iter()
            .map(|l| l.runs.iter().map(|r| r.text.as_str()).collect::<String>())
            .collect::<Vec<_>>()
    };
    // Chromium (16px Noto Sans, `normal`): "aaa", "bbb ccc", "ddd".
    assert_eq!(text(WhiteSpace::Normal), ["aaa", "bbb ccc", "ddd"]);
    // At its natural width a label is `nowrap`: collapsed.
    let (_, (lines, _)) = html_blocks_text(book, &fonts, &[spaced_block("a  b")], 100.0, 0.0, WhiteSpace::BreakSpaces).unwrap();
    assert_eq!(lines[0].runs[0].text, "a b");
}
