use super::*;

fn utc(y: i64, m: i64, d: i64, h: i64) -> i64 {
    calendar::from_fields(y, m, d, h * MS_PER_HOUR).unwrap()
}

fn days(t: &[i64]) -> Vec<i64> {
    t.iter().map(|&t| calendar::fields(t).unwrap().day()).collect()
}

fn range(a: i64, b: i64, interval: Interval) -> Vec<i64> {
    ticks(a as f64, b as f64, &TickArg::Interval(interval)).unwrap()
}

#[test]
fn ticks_follow_d3_time() {
    // 2014-01-06 .. 2014-01-24: ten ticks pick two days.
    let (a, b) = (utc(2014, 1, 6, 0), utc(2014, 1, 24, 0));
    let t = ticks(a as f64, b as f64, &TickArg::Count(10.0)).unwrap();
    assert_eq!(days(&t), [7, 9, 11, 13, 15, 17, 19, 21, 23]);
    let weekly = Interval::every(Unit::Week(1), 1.0).unwrap();
    assert_eq!(days(&range(a, b, weekly)), [6, 13, 20]);
    let fortnightly = Interval::every(Unit::Week(1), 2.0).unwrap();
    assert_eq!(range(a, b, fortnightly).len(), 1);
    let hours = Interval::every(Unit::Hour, 6.0).unwrap();
    assert_eq!(range(a, a + MS_PER_DAY, hours).len(), 5);
    // Days every two restart each month: 29, 31, 1.
    let two = Interval::every(Unit::Day, 2.0).unwrap();
    assert_eq!(days(&range(utc(2014, 1, 28, 0), utc(2014, 2, 2, 0), two)), [29, 31, 1]);
    let ms = Interval::every(Unit::Millisecond, 2.0).unwrap();
    assert_eq!(range(0, 9, ms).len(), 5);
    let months = ticks(a as f64, utc(2015, 1, 1, 0) as f64, &TickArg::Count(10.0)).unwrap();
    assert_eq!(months.len(), 12);
    assert!(ticks(f64::NAN, f64::NAN, &TickArg::Count(10.0)).unwrap().is_empty());
    assert!(Interval::every(Unit::Day, 0.5).is_none());
}

#[test]
fn formats_follow_d3_time_format() {
    let t = utc(2014, 1, 7, 13) + 5 * MS_PER_MINUTE + 9 * MS_PER_SECOND + 42;
    let f = |s: &str| format_axis(s, t).unwrap();
    assert_eq!(f(" %d/%m"), " 07/01");
    assert_eq!(f("%Y-%m-%d %H:%M:%S.%L"), "2014-01-07 13:05:09.042");
    assert_eq!(f("%-d %e %a %A %b %B %p %I"), "7  7 Tue Tuesday Jan January PM 01");
    assert_eq!(f("%j %U %W %V %u %w %q"), "007 01 01 02 2 2 1");
    assert_eq!(f("%c"), "1/7/2014, 1:05:09 PM");
    assert_eq!(f("%s %Q %Z %%"), "1389099909 1389099909042 +0000 %");
    assert_eq!(f("%Lms %k %g %G"), "042ms k 14 2014");
}

#[test]
fn week_steps_jump_to_their_multiple() {
    // The direct computation keeps what stepping one week at a time finds.
    let a = utc(2014, 1, 6, 5);
    for (first, step) in [(0, 3), (1, 5), (4, 52)] {
        let unit = Unit::Week(first);
        let interval = Interval::every(unit, step as f64).unwrap();
        for t in (0..60).map(|d| a + d * MS_PER_DAY) {
            let mut start = unit.floor(t).unwrap();
            while unit.field(start).unwrap().rem_euclid(step) != 0 {
                start = unit.floor(start - 1).unwrap();
            }
            assert_eq!(interval.floor(t).unwrap(), start, "{first} {step} {t}");
            let mut next = t;
            loop {
                next = unit.offset(next, 1).unwrap();
                if unit.field(next).unwrap().rem_euclid(step) == 0 {
                    break;
                }
            }
            assert_eq!(interval.next(t).unwrap(), next, "{first} {step} {t}");
        }
    }
    // A huge step fails at once instead of stepping week by week.
    let huge = Interval::every(Unit::Week(0), 99_999_999_999_999.0).unwrap();
    assert!(ticks(a as f64, (a + 3 * MS_PER_DAY) as f64, &TickArg::Interval(huge)).is_err());
}
