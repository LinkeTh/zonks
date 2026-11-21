use super::*;

#[cfg(unix)]
#[test]
fn source_date_epoch_empty_is_unset_non_utf8_fails() {
    use std::os::unix::ffi::OsStringExt;
    assert_eq!(clock_from(None).unwrap(), None);
    assert_eq!(clock_from(Some("".into())).unwrap(), None);
    assert_eq!(clock_from(Some("2".into())).unwrap(), Some(2000));
    let invalid = std::ffi::OsString::from_vec(vec![0xff]);
    let e = clock_from(Some(invalid)).unwrap_err();
    assert_eq!(e.to_string(), "SOURCE_DATE_EPOCH is not UTF-8");
}

#[test]
fn the_output_extension_picks_the_format() {
    assert_eq!(format_of("a.png"), Format::Png);
    assert_eq!(format_of("dir/A.PNG"), Format::Png);
    for svg in ["-", "a.svg", "png", "a.png.svg"] {
        assert_eq!(format_of(svg), Format::Svg, "{svg}");
    }
}

#[test]
fn font_files_are_checked_as_the_library_checks_them() {
    let dir = tempfile::tempdir().unwrap();
    let font = dir.path().join("good.ttf");
    std::fs::write(&font, zonks::fonts::default().bytes().next().unwrap()).unwrap();
    let junk = dir.path().join("junk.ttf");
    std::fs::write(&junk, b"not a font").unwrap();
    assert_eq!(fonts(std::slice::from_ref(&font)).unwrap().check().unwrap(), 1);
    let e = format!("{:#}", fonts(&[font.clone(), junk.clone()]).unwrap_err());
    assert!(e.starts_with(&format!("{}: not a TrueType or OpenType font", junk.display())), "{e}");
    let many = vec![font; zonks::fonts::MAX_FONT_FILES + 1];
    assert!(fonts(&many).unwrap_err().to_string().contains("fonts are supported"));
}
