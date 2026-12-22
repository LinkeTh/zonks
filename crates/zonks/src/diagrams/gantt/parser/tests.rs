use super::super::{Db, parse_db};

/// 2024-01-01T00:00:00Z.
const NOW: i64 = 1_704_067_200_000;

fn db(source: &str) -> anyhow::Result<Db<'static>> {
    let cfg = crate::config::Resolved::render(&crate::config::ConfigState::new(), source)
        .map_err(anyhow::Error::msg)?
        .config;
    parse_db(source, Box::leak(Box::new(cfg)), NOW)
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
        ("gantt\n  click a1 x\n", 2, 12),
    ] {
        let e = db(source).unwrap_err();
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

#[test]
fn excludes_over_a_huge_task_span_fail_as_a_limit() {
    let mut d = db("gantt\ndateFormat YYYY-MM-DD\nexcludes 2019-01-01\nA : 2020-01-01, 200000y\n").unwrap();
    let e = d.compile().unwrap_err();
    assert!(e.downcast_ref::<crate::diagnostics::InputLimit>().is_some(), "{e}");
    // A long but bounded span still compiles.
    let mut d = db("gantt\ndateFormat YYYY-MM-DD\nexcludes 2019-01-01\nA : 2020-01-01, 200y\n").unwrap();
    d.compile().unwrap();
    // A task ending before its start gives no credit against the bound.
    let back = "gantt\ndateFormat DD-MM-YYYY\nexcludes 01-01-2019\nN : 01-01-2020, 01-01-1000\n".to_owned() + &"A : 01-01-2020, 200y\n".repeat(2);
    let e = db(&back).unwrap().compile().unwrap_err();
    assert!(e.downcast_ref::<crate::diagnostics::InputLimit>().is_some(), "{e}");
    // The bound holds over all tasks, not per task.
    let many = "gantt\ndateFormat YYYY-MM-DD\nexcludes 2019-01-01\n".to_owned() + &"A : 2020-01-01, 200y\n".repeat(2);
    let e = db(&many).unwrap().compile().unwrap_err();
    assert!(e.downcast_ref::<crate::diagnostics::InputLimit>().is_some(), "{e}");
}

/// `dateFormat GGGG-MM-DD`: dayjs reads no `GGGG`, so Mermaid's
/// `new Date` reads the ISO date, year included, not the clock's year
/// (jdi #261).
#[test]
fn iso_week_year_format_reads_the_input_year() {
    let mut d = db("gantt\ndateFormat GGGG-MM-DD\nA : 2020-01-05, 1d\n").unwrap();
    d.compile().unwrap();
    // 2020-01-05T00:00:00Z.
    assert_eq!(d.tasks[0].start_time, Some(1_578_182_400_000));
}

#[test]
fn the_top_axis_statement_is_accepted() {
    // Mermaid 13 (D273); Mermaid 12.4.1 threw `yy.TopAxis is not a function`.
    let d = db("gantt\n  topAxis\n  A : 2024-01-01, 1d\n").unwrap();
    assert!(d.top_axis);
    assert!(!db("gantt\n  A : 2024-01-01, 1d\n").unwrap().top_axis);
}

/// Mermaid 13 (#4424): `after` waits for every task it names, also those
/// defined later, and takes the latest end; `until` the earliest start.
/// Mermaid 12.4.1 took the tasks resolved so far and stopped after ten
/// passes.
#[test]
fn forward_references_resolve_fully() {
    const DAY: i64 = 86_400_000;
    let d0 = 1_704_067_200_000; // 2024-01-01
    let mut d = db("gantt\ndateFormat YYYY-MM-DD\nA : a, 2024-01-01, 1d\nC : c, after a b, 1d\nB : b, 2024-01-01, 5d\n").unwrap();
    d.compile().unwrap();
    assert_eq!(d.tasks[1].start_time, Some(d0 + 5 * DAY));
    let mut d = db("gantt\ndateFormat YYYY-MM-DD\nU : u, 2024-01-01, until x y\nX : x, 2024-01-09, 1d\nY : y, 2024-01-05, 1d\n").unwrap();
    d.compile().unwrap();
    assert_eq!(d.tasks[0].end_time, Some(d0 + 4 * DAY));
    // A chain of forward references longer than ten passes.
    let mut chain = "gantt\ndateFormat YYYY-MM-DD\n".to_owned();
    for i in 0..30 {
        chain += &format!("T{i} : t{i}, after t{}, 1d\n", i + 1);
    }
    chain += "T30 : t30, 2024-01-01, 1d\n";
    let mut d = db(&chain).unwrap();
    d.compile().unwrap();
    assert_eq!(d.tasks[0].start_time, Some(d0 + 30 * DAY));
    // A cycle stays unresolved; the others resolve.
    let mut d = db("gantt\ndateFormat YYYY-MM-DD\nA : a, after b, 1d\nB : b, after a, 1d\nC : c, 2024-01-01, 1d\n").unwrap();
    d.compile().unwrap();
    assert_eq!((d.tasks[0].start_time, d.tasks[1].start_time), (None, None));
    assert_eq!(d.tasks[2].end_time, Some(d0 + DAY));
}
