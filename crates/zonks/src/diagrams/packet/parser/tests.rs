use super::*;

fn words(input: &str, bits_per_row: u64) -> Result<Vec<Vec<(u64, u64, u64)>>> {
    let ast = parse(input).map_err(|e| anyhow::anyhow!("{e}"))?;
    let db = db(ast, None, &serde_json::json!({}), bits_per_row)?;
    Ok(db.words.iter().map(|w| w.iter().map(|f| (f.start, f.end, f.bits)).collect()).collect())
}

#[test]
fn blocks_split_into_rows() {
    let w = words("packet\n0-5: \"a\"\n+4: 'b'\n10: \"c\"\n11-20: \"d\"\n", 8).unwrap();
    // Split blocks keep Mermaid's `bits` (one less than their width).
    assert_eq!(
        w,
        [vec![(0, 5, 6), (6, 7, 1)], vec![(8, 9, 1), (10, 10, 1), (11, 15, 4)], vec![(16, 20, 4)],]
    );
}

#[test]
fn invalid_blocks_fail() {
    for (input, message) in [
        ("packet\n1: \"a\"\n", "not contiguous"),
        ("packet\n0-5: \"a\"\n4-9: \"b\"\n", "not contiguous"),
        ("packet\n5-3: \"a\"\n", "End must be greater"),
        ("packet\n+0: \"a\"\n", "zero bit field"),
        ("packet\n0-18446744073709551615: \"x\"\n", "size out of range"),
    ] {
        let e = words(input, 32).unwrap_err();
        assert!(format!("{e}").contains(message), "{input:?}: {e}");
    }
    for (input, offset) in [
        ("packet\n0-5 \"a\"\n", 11),
        ("packet\n0-5: a\n", 12),
        ("packet\n01: \"a\"\n", 8),
        ("packet x\n", 7),
    ] {
        let e = parse(input).unwrap_err();
        assert_eq!(e.offset, Some(offset), "{input:?}: {}", e.message);
    }
}
