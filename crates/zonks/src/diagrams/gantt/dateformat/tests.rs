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
}

const JAN_5: i64 = 1_704_412_800_000; // 2024-01-05
const JAN_9: i64 = 1_704_758_400_000; // 2024-01-09

#[test]
fn strict_parsing_searches_unanchored() {
    let p = |i: &str, f: &str| parse_strict(i, f, NOW).unwrap();
    // Literals only advance the position; a token takes its first match
    // from there and the match leaves the input.
    assert_eq!(p("Friday 2024-01-05", "dddd YYYY-MM-DD"), Some(JAN_5));
    assert_eq!(p("Tuesday 09 Jan 2024", "dddd DD MMM YYYY"), None);
    assert_eq!(p("Tue 09 Jan 2024", "ddd DD MMM YYYY"), None);
    assert_eq!(p("Tuesday 9 January 2024", "dddd D MMMM YYYY"), None);
    assert_eq!(p("2024-01-09T00:00", "YYYY-MM-DDTHH:mm"), Some(JAN_9));
    assert_eq!(p("2024-01-09\u{a0}00", "YYYY-MM-DD\u{a0}HH"), Some(JAN_9));
    assert_eq!(p("\u{1f600} 2024-01-09", "\u{1f600} YYYY-MM-DD"), Some(JAN_9));
    assert_eq!(p("x", "[x]"), Some(NOW));
    assert_eq!(p("Mon", "ddd"), None);
    // Fields as JavaScript's `Date` reads them.
    assert_eq!(p("0050-01-09", "YYYY-MM-DD"), None);
    assert_eq!(p("0th Jan 2024", "Do MMM YYYY"), None);
    assert_eq!(p("2024-01-09 12 AM", "YYYY-MM-DD hh A"), Some(JAN_9));
    assert_eq!(p("2024-01-09 10:00+05:30", "YYYY-MM-DD HH:mmZ"), None);
    assert_eq!(p("2024-01-09 24", "YYYY-MM-DD HH"), None);
    assert_eq!(p("-86400", "X"), Some(-86_400_000));
}

#[test]
fn unloaded_plugin_tokens_follow_mermaid() {
    let p = |i: &str, f: &str| parse_strict(i, f, NOW);
    // `w` reads a week, which needs weekOfYear: an invalid date...
    assert_eq!(p("2024-01-05 1", "YYYY-MM-DD w").unwrap(), None);
    assert_eq!(parse_lenient("2024-01-05 1", "YYYY-MM-DD w", NOW).unwrap(), None);
    // ...unless the week is 0 or an offset is read; then formatting it back
    // throws, as Mermaid does.
    assert!(p("2024-01-05 0", "YYYY-MM-DD w").is_err());
    assert!(p("2024-01-05 3 +00:00", "YYYY-MM-DD w Z").is_err());
    assert!(p("2024-01-05", "gggg-MM-DD").is_err());
    assert!(p("2024-01-05 z", "YYYY-MM-DD z").is_err());
    assert_eq!(parse_lenient("2024-01-05", "gggg-MM-DD", NOW).unwrap(), None);
}

/// `GGGG` (isoWeek's week year) parses nowhere in dayjs, so Mermaid hands
/// the text to `new Date`, which reads the ISO date; the lenient reading
/// must not skip the year's digits and take `now`'s year (jdi #261).
#[test]
fn iso_week_year_is_left_to_new_date() {
    assert_eq!(parse_strict("2024-01-05", "GGGG-MM-DD", NOW).unwrap(), None);
    assert_eq!(parse_lenient("2024-01-05", "GGGG-MM-DD", NOW).unwrap(), None);
    assert_eq!(parse_lenient("2024-01-05 03", "YYYY-MM-DD GGGG", NOW).unwrap(), None);
}

#[test]
fn odd_token_runs_split() {
    let p = |i: &str, f: &str| parse_strict(i, f, NOW).unwrap();
    // `YYY` is `YY` and `Y`: the round trip never matches.
    assert_eq!(p("2024-01-05", "YYY-MM-DD"), None);
    assert_eq!(p("24Y-01-09", "YYY-MM-DD"), None);
    assert_eq!(parse_lenient("2024-01-05", "YYY-MM-DD", NOW).unwrap(), None);
    // `DDD` is `DD` and `D`.
    assert_eq!(p("2024-01-099", "YYYY-MM-DDD"), Some(JAN_9));
    assert_eq!(p("2024-01-09", "YYYY-MM-DDD"), None);
    assert_eq!(p("2024 January1", "YYYY MMMMM"), Some(1_704_067_200_000));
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
    assert_eq!(f("[w] [z] [gggg]"), "w z gggg");
    for token in ["w", "ww", "wo", "gggg", "ggggg", "z", "zzz"] {
        assert!(format(t, token).is_err(), "{token}");
    }
    assert_eq!(f("ggg"), "ggg");
}

#[test]
fn odd_token_runs_format_as_dayjs() {
    let t = 1_751_661_030_000; // 2025-07-04 20:30:30, a Friday
    let f = |s: &str| format(t, s).unwrap();
    assert_eq!(f("YYY DDD YYYYY"), "25Y 044 2025Y");
    assert_eq!(f("MMMMM ddddd HHH"), "July7 Friday5 2020");
    assert_eq!(f("SSSS ZZZ kkk WWW GGGGG QQ"), "000S +0000+00:00 2020 2727 2025G 33");
    // advancedFormat runs first: `Do` becomes an escape for the core pass.
    assert_eq!(f("DDo [Do"), "44th [4th");
    let year_5 = -62_009_366_400_000; // 0005-01-01
    assert_eq!(format(year_5, "YYYY YY GGGG").unwrap(), "0005 5 4");
}
