use super::v13_names;

#[test]
fn family_names_follow_mermaid_13() {
    let names = |name: &str, description: &str| (name.to_owned(), description.to_owned());
    assert_eq!(v13_names("stateDiagram"), names("state statediagram", "stateDiagram"));
    assert_eq!(v13_names("flowchart-v2"), names("flowchart", "flowchart"));
    assert_eq!(v13_names("swimlane"), names("flowchart", "swimlane"));
    assert_eq!(v13_names("pie"), names("pie", "pie"));
}
