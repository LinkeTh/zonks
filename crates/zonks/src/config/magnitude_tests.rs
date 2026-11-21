use super::{DEFAULT_CONFIG, PathKey, default_at};

/// `default_at` finds what the JSON pointer of the escaped key path found.
#[test]
fn default_lookup_follows_the_json_pointer() {
    let pointer = |keys: &[PathKey<'_>]| {
        let mut p = String::new();
        for key in keys {
            let token = match key {
                PathKey::Key(k) => k.replace('~', "~0").replace('/', "~1"),
                PathKey::Index(i) => i.to_string(),
            };
            p.push('/');
            p.push_str(&token);
        }
        DEFAULT_CONFIG.pointer(&p)
    };
    let paths: [&[PathKey<'_>]; 10] = [
        &[],
        &[PathKey::Key("fontSize")],
        &[PathKey::Key("flowchart"), PathKey::Key("padding")],
        &[PathKey::Key("themeVariables")],
        &[PathKey::Key("a/b"), PathKey::Key("~1")],
        &[PathKey::Key("")],
        &[PathKey::Key("gantt"), PathKey::Key("sectionFills")],
        &[PathKey::Key("secure"), PathKey::Key("01")],
        &[PathKey::Key("secure"), PathKey::Key("+1")],
        &[PathKey::Key("secure"), PathKey::Index(0)],
    ];
    for keys in paths {
        assert_eq!(default_at(keys), pointer(keys));
    }
    // Array indices in their pointer spellings.
    let secure = [PathKey::Key("secure"), PathKey::Key("0")];
    assert_eq!(default_at(&secure), pointer(&secure));
    assert!(default_at(&secure).is_some());
}

/// The quick refusal of `string_number` never changes what it reads.
#[test]
fn string_numbers_skip_only_texts_without_a_number() {
    let starts = ["", " ", "\u{b}", "\u{feff}", "\u{2003}", "+", "-", "+-", "é", "\t-"];
    let bodies = [
        "",
        "1",
        "1e10",
        "1E400",
        ".5",
        "5.",
        "inf",
        "Infinity",
        "-infinity",
        "NaN",
        "nan",
        "16px",
        "#fff",
        "red",
        "hsl(1,2%,3%)",
        "e5",
        "x1",
        "Inf",
        "infinityx",
        "1.7e308px",
        "1e9999",
        "   2",
        "0x10",
    ];
    for start in starts {
        for body in bodies {
            let text = format!("{start}{body}");
            assert_eq!(
                super::string_number(&text).map(f64::to_bits),
                super::string_number_read(&text).map(f64::to_bits),
                "{text:?}"
            );
        }
    }
}
