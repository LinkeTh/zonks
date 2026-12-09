use super::*;

const NOW: i64 = 1_767_225_600_000; // 2026-01-01

#[test]
fn strict_parsing_follows_dayjs() {
    let p = |i: &str, f: &str| parse_strict(i, f, NOW).unwrap();
    assert_eq!(p("2014-01-06", "YYYY-MM-DD"), Some(1_388_966_400_000));
    assert_eq!(p("2019-09-1", "YYYY-MM-DD"), None);
    assert_eq!(p("202-12-01", "YYYY-MM-DD"), None);
    assert_eq!(p("2024-02-30", "YYYY-MM-DD"), None);
    assert_eq!(p("2014-01-06", ""), None);
    assert_eq!(p("1", "D"), Some(NOW));
    assert_eq!(p("120", "X"), Some(120_000));
    assert_eq!(p("120", "x"), Some(120));
    assert_eq!(p("0120", "x"), None);
    assert_eq!(p("12:30:00", "HH:mm:ss"), Some(NOW + 45_000_000));
    assert_eq!(p("006", "SSS"), Some(NOW + 6));
    assert_eq!(p("2025-07-04 20:30:30", "YYYY-MM-DD HH:mm:ss"), Some(1_751_661_030_000));
    assert_eq!(p("4th Jul 2025", "Do MMM YYYY"), Some(1_751_587_200_000));
    assert_eq!(p("2025-07-04 08:30 PM", "YYYY-MM-DD hh:mm A"), Some(1_751_661_000_000));
    assert_eq!(p("2025-07-04T20:30:00+00:00", "YYYY-MM-DDTHH:mm:ssZ"), Some(1_751_661_000_000));
    assert_eq!(p("2025 Q3", "YYYY [Q]Q"), Some(1_751_328_000_000));
    let lenient = |i: &str, f: &str| parse_lenient(i, f, NOW).unwrap();
    assert_eq!(lenient("0", "ss"), Some(NOW));
    assert_eq!(lenient("2019-09-1", "YYYY-MM-DD"), Some(1_567_296_000_000));
    assert_eq!(lenient("2019-09-01x", "YYYY-MM-DD"), None);
    // Format-only tokens skip their text; the round trip checks it (dayjs).
    assert_eq!(p("Mon 2024-01-01", "ddd YYYY-MM-DD"), Some(1_704_067_200_000));
    assert_eq!(p("Wed 05/01/24", "ddd MM/DD/YY"), Some(1_714_521_600_000));
    assert_eq!(p("Mon 05/01/24", "ddd MM/DD/YY"), None);
    assert_eq!(p("Tue 2024-01-01", "ddd YYYY-MM-DD"), None);
    assert_eq!(p("2024-01-01 1", "YYYY-MM-DD d"), Some(1_704_067_200_000));
    assert_eq!(p("2024-01-01 W1", "YYYY-MM-DD [W]W"), Some(1_704_067_200_000));
    assert_eq!(p("2024-01-01 24", "YYYY-MM-DD kk"), Some(1_704_067_200_000));
    assert_eq!(p("2024-01-01 1704067200", "YYYY-MM-DD X"), Some(1_704_067_200_000));
    assert_eq!(p("Monday", "dddd"), None);
    // Tokens dayjs's strict parse never accepts: Mermaid uses `new Date`.
    for (input, format) in [("01/05/2024", "L"), ("2024", "Y"), ("2024-01-01 5", "YYYY-MM-DD S"), ("1 05", "SS MM")] {
        assert_eq!(p(input, format), None, "{format}");
        assert_eq!(lenient(input, format), None, "{format}");
    }
    assert!(parse_strict("2024-01-01 1", "YYYY-MM-DD w", NOW).is_err());
}

#[test]
fn formatting_follows_dayjs() {
    let t = 1_751_661_030_000; // 2025-07-04 20:30:30, a Friday
    let f = |s: &str| format(t, s).unwrap();
    assert_eq!(f("YYYY-MM-DD HH:mm:ss"), "2025-07-04 20:30:30");
    assert_eq!(f("dddd ddd dd d"), "Friday Fri Fr 5");
    assert_eq!(f(""), "2025-07-04T20:30:30+00:00");
    assert_eq!(f("Do [of] MMMM, MMM"), "4th of July, Jul");
    assert_eq!(f("W WW GGGG x X"), "27 27 2025 1751661030000 1751661030");
    assert_eq!(f("h hh k a A Q YY SSS ZZ"), "8 08 20 pm PM 3 25 000 +0000");
    assert_eq!(f("[11th] D"), "11th 4");
    assert_eq!(ordinal(11), "11th");
    assert_eq!(ordinal(22), "22nd");
    assert_eq!(f("Y S SS L LT l"), "Y S SS L LT l");
    assert!(format(t, "w").is_err());
    assert!(format(t, "YYY").is_err());
}
