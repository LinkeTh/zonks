use super::super::{Db, parse_db};

/// 2024-01-01T00:00:00Z.
const NOW: i64 = 1_704_067_200_000;

fn db(source: &str) -> anyhow::Result<Db> {
    let cfg = crate::config::Resolved::render(&crate::config::ConfigState::new(), source)
        .map_err(anyhow::Error::msg)?
        .config;
    parse_db(source, &cfg, NOW)
}

#[test]
fn statements() {
    let d = db("gantt\n  dateFormat YYYY-MM-DD\n  excludes weekends, 2024-01-02\n\
         weekday monday\nsection A %% note\n  Task one :a1, 2024-01-01, 3d\n\
         click a1 call cb(1) href \"x\"\n")
    .unwrap();
    assert_eq!(d.date_format, "YYYY-MM-DD");
    assert_eq!(d.excludes, ["weekends", "2024-01-02"]);
    assert_eq!(d.weekday, "monday");
    assert_eq!(d.sections, ["A %% note"]);
    assert_eq!(d.tasks[0].task, "Task one ");
    assert_eq!(d.tasks[0].classes, ["clickable", "clickable"]);
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("gantt\n  Task one\n", 2, 11),
        ("gantt\n  2024-01-01 : x\n", 2, 3),
        ("gantt\n  topAxis\n", 2, 3),
        ("gantt\n  click a1 x\n", 2, 12),
    ] {
        let e = db(source).unwrap_err();
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}
