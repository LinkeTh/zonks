use super::*;

#[test]
fn the_default_set_is_shared_and_resolves_aliases() {
    let (a, b) = (default(), default());
    assert!(Arc::ptr_eq(&a.inner, &b.inner));
    assert_eq!(a.bytes().len(), 12 + NOTO.len());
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
    assert_eq!(sans.as_deref(), Some("LiberationSans"));
    let mono = db
        .query(&fontdb::Query {
            families: &[fontdb::Family::Monospace],
            ..Default::default()
        })
        .and_then(|id| db.face(id).map(|f| f.post_script_name.clone()));
    assert_eq!(mono.as_deref(), Some("LiberationMono"));
    assert!(a.book().is_ok());
}

#[test]
fn faces_resolve_families_as_the_layout_does() {
    let set = default();
    let db = set.database();
    // Case-insensitive aliases and real names, weight and style.
    for (family, weight, italic, want) in [
        ("COURIER", 400, false, "LiberationMono"),
        ("\"liberation mono\"", 700, false, "LiberationMono-Bold"),
        ("\"trebuchet ms\",verdana,arial,sans-serif", 400, true, "LiberationSans-Italic"),
        ("\"Times New Roman\"", 700, true, "LiberationSerif-BoldItalic"),
    ] {
        let face = set.face_for(family, weight, italic).unwrap();
        assert_eq!(db.face(face).unwrap().post_script_name, want, "{family}");
    }
}

#[test]
fn check_parses_the_set() {
    assert_eq!(default().check().unwrap(), 12 + NOTO.len());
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
    assert_eq!(NOTO.len(), if BUNDLES_NOTO { NOTO_FILES.len() } else { 0 });
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/noto");
    for (bytes, name) in NOTO.iter().zip(NOTO_FILES) {
        assert_eq!(*bytes, std::fs::read(dir.join(name)).unwrap().as_slice(), "{name}");
    }
    for name in NOTO_FILES {
        assert!(dir.join(name).is_file(), "{name}");
    }
}
