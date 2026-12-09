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

#[test]
fn legacy_dates_follow_v8() {
    // Expected values from `new Date(text)` in Node with `TZ=UTC`.
    let at = |y, mo, d, h, mi| Some(from_fields(y, mo, d, h * MS_PER_HOUR + mi * MS_PER_MINUTE).unwrap());
    let may1 = at(2024, 5, 1, 0, 0);
    for text in [
        "5/1/24",
        "5/1/2024",
        "May 1, 2024",
        "1 May 2024",
        "Mon 1 May 2024",
        "may 1 2024",
        "Mayo 1 2024",
        "Wednesday, May 1, 2024",
    ] {
        assert_eq!(parse_legacy(text), may1, "{text}");
    }
    for text in [
        "2024 May 1",
        "1-May-2024",
        "5-1-2024",
        "5.1.2024",
        "1. May 2024",
        "5/1/2024 (comment)",
        "May 1, 24",
    ] {
        assert_eq!(parse_legacy(text), may1, "{text}");
    }
    assert_eq!(parse_legacy("5/1/49"), at(2049, 5, 1, 0, 0));
    assert_eq!(parse_legacy("5/1/50"), at(1950, 5, 1, 0, 0));
    assert_eq!(parse_legacy("May 1"), at(2001, 5, 1, 0, 0));
    assert_eq!(parse_legacy("2024"), at(2024, 1, 1, 0, 0));
    assert_eq!(parse_legacy("0049"), at(49, 1, 1, 0, 0));
    assert_eq!(parse_legacy("2/30/2024"), at(2024, 3, 1, 0, 0));
    assert_eq!(parse_legacy("5/1/2024 10:30"), at(2024, 5, 1, 10, 30));
    assert_eq!(parse_legacy("Sept 3 2024 10:30:15.5"), Some(at(2024, 9, 3, 10, 30).unwrap() + 15_500));
    assert_eq!(parse_legacy("5/1/2024 10:30 PM"), at(2024, 5, 1, 22, 30));
    assert_eq!(parse_legacy("5/1/2024 12:00 AM"), may1);
    assert_eq!(parse_legacy("05/01/2024 24:00"), at(2024, 5, 2, 0, 0));
    assert_eq!(parse_legacy("5/1/2024 10:30 GMT+2"), at(2024, 5, 1, 8, 30));
    assert_eq!(
        parse_legacy("Wed May 01 2024 10:30:00 GMT+0200 (Central European Summer Time)"),
        at(2024, 5, 1, 8, 30)
    );
    assert_eq!(parse_legacy("5/1/2024 10:30 -05:00"), at(2024, 5, 1, 15, 30));
    assert_eq!(parse_legacy("5/1/2024 EST"), at(2024, 5, 1, 5, 0));
    for invalid in [
        "13/1/2024",
        "5/0/2024",
        "5/32/2024",
        "5/1/2024 13:00 PM",
        "5/1/2024T10:30",
        "May 1st 2024",
        "Foo1 May 2024",
        "5/1/2024 10",
        "5/1/2024 PM",
        "5/1/2024 10:30 -",
        "5/1/2024)",
        "1 2 3 4",
        "May",
        "x",
        "5/1/20000",
        "-000000",
    ] {
        assert_eq!(parse_legacy(invalid), None, "{invalid}");
    }
}
