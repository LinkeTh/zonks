use super::*;

#[test]
fn iso_dates_parse_as_utc() {
    let p = parse_iso;
    assert_eq!(p("2019-05-10"), Some(1_557_446_400_000));
    assert_eq!(p("2019-5-10"), Some(1_557_446_400_000));
    assert_eq!(p("2019/09/01"), Some(1_567_296_000_000));
    assert_eq!(p("2019-09-1 10:00"), Some(1_567_332_000_000));
    assert_eq!(p("2024-02-28T10:00"), Some(1_709_114_400_000));
    assert_eq!(p("2024-02-28T10:00:00.250Z"), Some(1_709_114_400_250));
    assert_eq!(p("2024-02-28T12:00+02:00"), Some(1_709_114_400_000));
    for invalid in [
        "2024-13-01",
        "2024-02-30",
        "2024_01_01",
        "2019-09-01x",
        "12:00:00",
        "1",
        "Jan 5 2020",
        "2024-01-01 24:00",
        "2019-09/01",
        "20-12-01",
    ] {
        assert_eq!(p(invalid), None, "{invalid}");
    }
}

#[test]
fn arithmetic_follows_dayjs() {
    let jan31 = from_fields(2024, 1, 31, 0).unwrap();
    let feb29 = from_fields(2024, 2, 29, 0).unwrap();
    assert_eq!(add(jan31, 1.0, "M").unwrap(), feb29);
    assert_eq!(add(jan31, 1.5, "M").unwrap(), feb29);
    assert_eq!(add(jan31, 1.5, "d").unwrap(), jan31 + 2 * MS_PER_DAY);
    assert_eq!(add(jan31, 0.024, "s").unwrap(), jan31 + 24);
    assert_eq!(add(jan31, 1.0, "w").unwrap(), jan31 + 7 * MS_PER_DAY);
    let feb28_2025 = from_fields(2025, 2, 28, 0).unwrap();
    assert_eq!(add(feb29, 1.0, "y").unwrap(), feb28_2025);
    assert_eq!(weekday(feb29), 4);
    assert_eq!(end_of_day(feb29), feb29 + MS_PER_DAY - 1);
    assert!(fields(i64::MAX / 2).is_err());
    // Years beyond 9999 (JavaScript dates reach 275760).
    let y10k = from_fields(10_000, 1, 1, 0).unwrap();
    assert_eq!(add(y10k, -1.0, "d").map(|t| fields(t).unwrap().year()).unwrap(), 9999);
    assert_eq!(parse_iso("202-12-01").map(|t| fields(t).unwrap().year()), Some(202));
}
