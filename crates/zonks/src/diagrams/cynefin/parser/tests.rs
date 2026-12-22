use super::*;

fn db_of(input: &str) -> Result<Db> {
    let ast = parse(input).map_err(|e| anyhow::anyhow!("{} at {:?}", e.message, e.offset))?;
    db(ast, None, &serde_json::json!({}))
}

#[test]
fn statements() {
    let d = db_of("cynefin-beta:\ntitle T\ncomplex\n  \"a\" 'b'\n\n  \"c\"\nclear --> chaotic : \"go\"\nclear --> clear\ncomplex \"d\"\n").unwrap();
    assert_eq!(d.common.title, "T");
    assert_eq!(d.domains.len(), 1);
    assert_eq!(d.domains[0].items.len(), 1);
    assert_eq!(d.domains[0].items[0].label, "d");
    assert_eq!(d.transitions.len(), 1);
    assert_eq!(d.transitions[0].label.as_deref(), Some("go"));
}

#[test]
fn errors() {
    for (input, offset) in [
        ("cynefin-beta\ncomplexity\n", 20),
        ("cynefin-beta\nclear --> \"x\"\n", 23),
        ("cynefin-beta\nclear --> chaotic \"x\"\n", 31),
        ("cynefinx\n", 0),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
}

#[test]
fn bare_header() {
    for input in ["cynefin\ncomplex \"a\"\n", "cynefin:\ncomplex \"a\"\n", "cynefin%% c\ncomplex \"a\"\n"] {
        let d = db_of(input).unwrap_or_else(|e| panic!("{input:?}: {e}"));
        assert_eq!(d.domains[0].items[0].label, "a", "{input:?}");
    }
}
