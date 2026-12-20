use super::*;

#[test]
fn the_default_set_is_shared_and_resolves_aliases() {
    let (a, b) = (default(), default());
    assert!(Arc::ptr_eq(&a.inner, &b.inner));
    assert_eq!(a.bytes().len(), 10 + NOTO.len());
    let db = a.database();
    assert!(Arc::ptr_eq(&db, &b.database()));
    let family = |name: &str| {
        let id = db.query(&fontdb::Query {
            families: &[fontdb::Family::Name(name)],
            ..Default::default()
        })?;
        db.face(id).map(|f| f.families[0].0.clone())
    };
    for (alias, face) in [
        ("Arial", "Arial"),
        ("arial", "arial"),
        ("Helvetica", "Helvetica"),
        ("Courier New", "Courier New"),
        ("Times New Roman", "Times New Roman"),
    ] {
        assert_eq!(family(alias).as_deref(), Some(face), "{alias}");
    }
    assert!(family("Trebuchet MS").is_none());
    let sans = db
        .query(&fontdb::Query {
            families: &[fontdb::Family::SansSerif],
            ..Default::default()
        })
        .and_then(|id| db.face(id).map(|f| f.post_script_name.clone()));
    assert_eq!(sans.as_deref(), Some("NotoSans-Regular"));
    let mono = db
        .query(&fontdb::Query {
            families: &[fontdb::Family::Monospace],
            ..Default::default()
        })
        .and_then(|id| db.face(id).map(|f| f.post_script_name.clone()));
    assert_eq!(mono.as_deref(), Some("NotoSansMono-Regular"));
    assert!(a.book().is_ok());
}

#[test]
fn faces_resolve_families_as_the_layout_does() {
    let set = default();
    let db = set.database();
    // Case-insensitive aliases and real names, weight and style.
    for (family, weight, italic, want) in [
        ("COURIER", 400, false, "NotoSansMono-Regular"),
        ("\"noto sans mono\"", 700, false, "NotoSansMono-Bold"),
        ("\"trebuchet ms\",verdana,arial,sans-serif", 400, true, "NotoSans-Italic"),
        ("\"Times New Roman\"", 700, true, "NotoSerif-BoldItalic"),
        // No italic monospace face: the upright one, slanted when drawn.
        ("monospace", 700, true, "NotoSansMono-Bold"),
    ] {
        let face = set.face_for(family, weight, italic).unwrap();
        assert_eq!(db.face(face).unwrap().post_script_name, want, "{family}");
    }
}

#[test]
fn check_parses_the_set() {
    assert_eq!(default().check().unwrap(), 10 + NOTO.len());
    let bytes: Vec<Vec<u8>> = default().bytes().take(2).map(<[u8]>::to_vec).collect();
    assert_eq!(FontSet::new(bytes).check().unwrap(), 2);
    assert_eq!(FontSet::new(vec![]).check().unwrap(), 0);
    let error = FontSet::new(vec![b"not a font".to_vec()]).check().unwrap_err();
    assert!(format!("{error:#}").contains("unreadable font data"), "{error:#}");
}

#[test]
fn size_limits_are_checked_from_lengths_alone() {
    assert!(check_sizes([MAX_FONT_BYTES]).is_ok());
    assert!(check_sizes(vec![0; MAX_FONT_FILES]).is_ok());
    let many = check_sizes(vec![0; MAX_FONT_FILES + 1]).unwrap_err();
    assert_eq!(format!("{many:#}"), "at most 128 fonts are supported");
    let large = check_sizes([MAX_FONT_BYTES, 1]).unwrap_err();
    assert_eq!(format!("{large:#}"), "fonts exceed 256 MiB");
    assert!(check_sizes([usize::MAX, usize::MAX]).is_err());
    // The set's own check fails the same way, before reading any file.
    let set = FontSet::new(vec![vec![]; MAX_FONT_FILES + 1]);
    assert_eq!(format!("{:#}", set.check().unwrap_err()), format!("{many:#}"));
}

#[test]
fn noto_files_name_the_bundled_fallbacks_in_order() {
    assert_eq!(NOTO.len(), if BUNDLES_FALLBACKS { FALLBACK_FILES.len() } else { 0 });
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/noto");
    for (bytes, name) in NOTO.iter().zip(FALLBACK_FILES) {
        assert_eq!(*bytes, std::fs::read(dir.join(name)).unwrap().as_slice(), "{name}");
    }
    for name in FALLBACK_FILES {
        assert!(dir.join(name).is_file(), "{name}");
    }
}

#[test]
fn devanagari_is_a_noto_fallback() {
    // The default faces leave Noto Sans' Devanagari to the `fallback-fonts` feature's
    // face of its own.
    let set = default();
    let book = set.book().unwrap();
    let face = book.fallback_face('\u{915}', 400, false).unwrap();
    if BUNDLES_FALLBACKS {
        let face = face.unwrap();
        let info = book.database().face(face).unwrap();
        assert_eq!(info.families[0].0, "Noto Sans Devanagari");
        assert_eq!(info.post_script_name, "NotoSansDevanagari-Regular");
        assert!(!book.covers(face, 'a').unwrap());
        // A face of its own family: Noto Sans names only the default faces.
        assert_eq!(set.database().faces().filter(|f| f.families[0].0 == "Noto Sans").count(), 4);
    } else {
        assert_eq!(face, None);
    }
}

#[test]
fn weights_401_to_500_resolve_to_the_regular_faces() {
    // CSS matching takes the lighter Regular face for 401 to 500 (no face
    // between the weight and 500); the fallback Devanagari face, also an
    // upright 400, must never be the family's face (jdi #314).
    let set = default();
    let db = set.database();
    // The first supplied face: Noto Sans Regular of the default set.
    let regular = db.faces().next().unwrap();
    assert_eq!(regular.post_script_name, "NotoSans-Regular");
    for family in ["sans-serif", "arial", "Noto Sans", "\"noto sans\""] {
        for weight in [401, 450, 500] {
            assert_eq!(set.face_for(family, weight, false), Some(regular.id), "{family} {weight}");
            for (_, id) in RenderFonts::new(&set, None).drawn_faces(family, weight, false, "Ab").unwrap() {
                assert_eq!(id, regular.id, "{family} {weight}");
            }
        }
        let face = set.face_for(family, 500, true).unwrap();
        assert_eq!(db.face(face).unwrap().post_script_name, "NotoSans-Italic", "{family}");
    }
}

/// The family of the face `set` draws each character of `text` with in
/// `families`.
fn drawn_families(set: &FontSet, families: &str, weight: u16, text: &str) -> Vec<String> {
    RenderFonts::new(set, None)
        .drawn_faces(families, weight, false, text)
        .unwrap()
        .into_iter()
        .map(|(_, id)| set.database().face(id).unwrap().families[0].0.clone())
        .collect()
}

#[test]
fn dedicated_fallbacks_precede_the_other_default_families() {
    // Noto Sans and Noto Serif lack `→`, `∈`, `∞` and `❙`; with the `fallback-fonts`
    // feature Noto Sans Math and Noto Sans Symbols 2 draw them, without it
    // Noto Sans Mono. Box drawing only Noto Sans Mono has.
    let set = default();
    let (math, symbols2) = if BUNDLES_FALLBACKS {
        ("Noto Sans Math", "Noto Sans Symbols 2")
    } else {
        ("Noto Sans Mono", "Noto Sans Mono")
    };
    for (families, weight, primary) in [
        ("arial", 400, "Noto Sans"),
        ("sans-serif", 700, "Noto Sans"),
        ("times", 400, "Noto Serif"),
        ("serif", 700, "Noto Serif"),
    ] {
        assert_eq!(
            drawn_families(&set, families, weight, "a\u{2192}\u{2208}\u{221e}\u{2759}\u{2503}"),
            [primary, math, math, math, symbols2, "Noto Sans Mono"],
            "{families} {weight}"
        );
    }
    // A monospace label draws them itself.
    assert_eq!(drawn_families(&set, "monospace", 400, "\u{2192}\u{2208}"), ["Noto Sans Mono"; 2]);
    // Math text (the serif family) falls back the same way.
    let book = set.book().unwrap();
    let face = book.fallback_face('\u{2208}', 400, false).unwrap().unwrap();
    assert_eq!(book.database().face(face).unwrap().families[0].0, math);
}

#[test]
fn caller_sets_rank_their_fallbacks_by_family() {
    // The fallback files passed after the default faces draw as the bundled
    // `fallback-fonts` set: the rule depends on the families, not on the bundling.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let read = |name: &str| std::fs::read(dir.join(name)).unwrap();
    let mono = read("core/NotoSansMono-Regular.ttf");
    let math = read("noto/NotoSansMath-Regular.ttf");
    let sans = read("core/NotoSans-Regular.ttf");
    let set = FontSet::new(vec![sans.clone(), mono.clone(), math]);
    assert_eq!(drawn_families(&set, "sans-serif", 400, "\u{2192}"), ["Noto Sans Math"]);
    // Without a dedicated fallback, Noto Sans Mono draws it.
    let set = FontSet::new(vec![sans, mono]);
    assert_eq!(drawn_families(&set, "sans-serif", 400, "\u{2192}"), ["Noto Sans Mono"]);
}

#[test]
fn hebrew_and_coptic_are_noto_fallbacks() {
    // Hebrew (right to left), the Coptic block and the Coptic letters of
    // the Greek block, which the default faces lack.
    let set = default();
    if BUNDLES_FALLBACKS {
        for families in ["arial", "times", "courier"] {
            assert_eq!(
                drawn_families(&set, families, 700, "\u{5e9}\u{5dc}\u{5d5}\u{5dd}\u{2c80}\u{3e2}"),
                [&["Noto Sans Hebrew"; 4][..], &["Noto Sans Coptic"; 2]].concat(),
                "{families}"
            );
        }
    } else {
        let book = set.book().unwrap();
        for c in ['\u{5d0}', '\u{2c80}', '\u{3e2}'] {
            assert_eq!(book.fallback_face(c, 400, false).unwrap(), None, "{c}");
        }
    }
}

#[test]
fn arabic_is_a_noto_fallback_with_its_joining_forms() {
    // Noto Sans Math maps 62 Arabic letters without joining forms; the
    // Arabic face precedes it, so Arabic draws joined (jdi #450). A plain,
    // a hamza and teh marbuta, and a vocalized label.
    let set = default();
    let book = set.book().unwrap();
    if !BUNDLES_FALLBACKS {
        assert_eq!(book.fallback_face('\u{627}', 400, false).unwrap(), None);
        return;
    }
    for text in ["كتاب جديد", "سؤال أخير في المدرسة", "محمّد شكرًا مَن"] {
        let expected: Vec<&str> = text.chars().map(|c| if c == ' ' { "Noto Sans" } else { "Noto Sans Arabic" }).collect();
        assert_eq!(drawn_families(&set, "arial", 400, text), expected, "{text}");
    }
    // Joined: initial, medial and final forms are narrower than the
    // isolated letters.
    let font = book.font("arial", 400, false, 16.0).unwrap();
    let advance = |text: &str| crate::text::measure::advance(&book, font, text).unwrap();
    let word = "جديد";
    let isolated: f64 = word.chars().map(|c| advance(&c.to_string())).sum();
    assert!(advance(word) < isolated, "{} {isolated}", advance(word));
    // The face holds the Arabic blocks only: the math face keeps `√`, the
    // default faces their Latin.
    let arabic = book.fallback_face('\u{628}', 400, false).unwrap().unwrap();
    assert!(!book.covers(arabic, 'a').unwrap() && !book.covers(arabic, '\u{221a}').unwrap());
    assert_eq!(drawn_families(&set, "arial", 400, "\u{221a}"), ["Noto Sans Math"]);
}

#[test]
fn a_cluster_takes_the_first_face_that_shapes_it_whole() {
    // The label's face lacks the keycap, and `1`'s fallback face (Noto Sans
    // Math) too; Noto Emoji shapes the whole sequence (jdi #449).
    let set = default();
    if BUNDLES_FALLBACKS {
        assert_eq!(drawn_families(&set, "arial", 400, "1\u{fe0f}\u{20e3}"), ["Noto Emoji"; 3]);
        assert_eq!(drawn_families(&set, "arial", 400, "9\u{20e3}"), ["Noto Emoji"; 2]);
    }
    // A mark no face has with its base: the base's own face, the mark its
    // missing glyph.
    assert_eq!(drawn_families(&set, "arial", 400, "a\u{1ac6}"), ["Noto Sans"; 2]);
}
