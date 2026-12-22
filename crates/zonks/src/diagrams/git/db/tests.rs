use serde_json::json;

fn ids(source: &str) -> Vec<String> {
    let db = crate::parse::from_source(super::super::parse_db_with, source, &json!({})).unwrap();
    db.commits.iter().map(|(id, _)| id.clone()).collect()
}

/// Mermaid 13's derived ids (D260), computed with its formula in Node:
/// `seq + '-' + (Math.imul(salt, 0x9e3779b1) >>> 0).toString(16).padStart(8, '0').slice(0, 7)`.
#[test]
fn derived_ids_follow_mermaid_13() {
    assert_eq!(
        ids("gitGraph\ncommit\nbranch dev\ncommit\ncheckout main\nmerge dev\ncherry-pick id: \"1-3c6ef36\"\n"),
        ["0-9e3779b", "1-3c6ef36", "2-daa66d1", "3-78dde6c"]
    );
    // An id written anywhere in the text moves the salt on (salt
    // `1 + 0x9e3779b1`), also when the commit writing it comes later.
    assert_eq!(ids("gitGraph\ncommit\ncommit id: \"0-9e3779b\"\n"), ["0-9e1e461", "0-9e3779b"]);
}
