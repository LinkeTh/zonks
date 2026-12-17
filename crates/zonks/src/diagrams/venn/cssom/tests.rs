use super::{Fail, parse};

/// Values and what Chromium 's CSSOM kept of them under Mermaid 12.4.1
/// (`None`: rejected), probed with `setProperty` (jdi #99).
#[test]
fn values_serialize_as_in_chromium() {
    for (property, value, kept) in [
        ("stroke-width", "5lh", Some("5lh")),
        ("stroke-width", "5RLH", Some("5rlh")),
        ("stroke-width", "5cqmin", Some("5cqmin")),
        ("stroke-width", "5x", None),
        ("stroke-width", "5deg", None),
        ("fill-opacity", "0.5lh", None),
        ("stroke-width", "5/**/", Some("5")),
        ("stroke-width", "/**/5px", Some("5px")),
        ("stroke-width", "5px/*x", Some("5px")),
        ("stroke-width", "5\\70x", Some("5px")),
        ("stroke-width", "5\\50X", Some("5px")),
        ("stroke-width", "5\\px", Some("5px")),
        ("stroke-width", "5\\", None),
        ("stroke-width", "\\69nherit", Some("inherit")),
        ("fill-opacity", "\\30.5", None),
        ("stroke-width", "calc(1px)", Some("calc(1px)")),
        ("stroke-width", "CALC(1px)", Some("calc(1px)")),
        ("stroke-width", "\\63 alc(1px)", Some("calc(1px)")),
        ("stroke-width", "calc(5)", Some("calc(5)")),
        ("stroke-width", "calc(1px + 2px)", Some("calc(3px)")),
        ("stroke-width", "calc(2px*3)", Some("calc(6px)")),
        ("stroke-width", "calc(1px + 1em)", Some("calc(1em + 1px)")),
        ("stroke-width", "calc(1px + 0em)", Some("calc(0em + 1px)")),
        ("stroke-width", "calc(1px - 1em)", Some("calc(-1em + 1px)")),
        ("stroke-width", "calc(-1px - 1em)", Some("calc(-1em - 1px)")),
        ("stroke-width", "calc((1px + 1em) / 2)", Some("calc(0.5em + 0.5px)")),
        ("stroke-width", "calc(10% + 1px + 2em - 3%)", Some("calc(7% + 2em + 1px)")),
        (
            "stroke-width",
            "calc(1em + 1rem + 1ex + 1ch + 1px)",
            Some("calc(1ch + 1em + 1ex + 1px + 1rem)"),
        ),
        ("stroke-width", "calc(1px - 1px)", Some("calc(0px)")),
        ("stroke-width", "calc(0px * -1)", Some("calc(0px)")),
        ("stroke-width", "calc(1in)", Some("calc(96px)")),
        ("stroke-width", "calc(1q + 1mm)", Some("calc(4.72441px)")),
        ("stroke-width", "calc(1pt + 1pc)", Some("calc(17.3333px)")),
        ("stroke-width", "calc(1mm + 1em)", Some("calc(1em + 3.77953px)")),
        ("stroke-width", "calc(1/3*1px)", Some("calc(0.333333px)")),
        ("stroke-width", "calc(4e38px)", Some("calc(3.40282e+38px)")),
        ("stroke-width", "calc(1px * 1e30 * 1e30)", Some("calc(1e+60px)")),
        ("stroke-width", "calc(1px", Some("calc(1px)")),
        ("stroke-width", "calc((1px)", Some("calc(1px)")),
        ("stroke-width", "calc(1px /**/ + 2px)", Some("calc(3px)")),
        ("stroke-width", "calc(-1px)", Some("calc(-1px)")),
        ("stroke-width", "min(1px,2px)", Some("calc(1px)")),
        ("stroke-width", "min(1in, 50px)", Some("calc(50px)")),
        ("stroke-width", "clamp(1px,2px,3px)", Some("calc(2px)")),
        ("stroke-width", "calc(min(1px,2px) + 1em)", Some("calc(1em + 1px)")),
        ("stroke-width", "calc(1px+2px)", None),
        ("stroke-width", "calc(1px +2px)", None),
        ("stroke-width", "calc(1px + 2)", None),
        ("stroke-width", "calc()", None),
        ("stroke-width", "calc(1px,2px)", None),
        ("stroke-width", "calc(1px) 2px", None),
        ("fill-opacity", "calc(1)", Some("calc(1)")),
        ("fill-opacity", "calc(50%)", Some("calc(50%)")),
        ("fill-opacity", "calc(1 / 7)", Some("calc(0.142857)")),
        ("fill-opacity", "calc(100000000)", Some("calc(1e+08)")),
        ("fill-opacity", "calc(-0)", Some("calc(0)")),
        ("fill-opacity", "max(0.2, 0.3)", Some("calc(0.3)")),
        ("fill-opacity", "calc(0.5px)", None),
        ("fill-opacity", "calc(50% + 0.1)", None),
        ("stroke-width", "var(--x)", Some("var(--x)")),
        ("stroke-width", " var(--x) /**/", Some("var(--x)")),
        ("stroke-width", "VAR(--x)", Some("VAR(--x)")),
        ("stroke-width", "var( --x )", Some("var( --x )")),
        ("stroke-width", "5   var(--x)", Some("5   var(--x)")),
        ("stroke-width", "var(--x)/**/5", Some("var(--x)/**/5")),
        ("stroke-width", "var(--x, /**/ 1)", Some("var(--x, /**/ 1)")),
        ("stroke-width", "var(--x,)", Some("var(--x,)")),
        ("stroke-width", "calc(var(--x))", Some("calc(var(--x))")),
        ("stroke-width", "var(--x) !important", Some("var(--x) !important")),
        ("fill-opacity", "var(--a) 1", Some("var(--a) 1")),
        ("stroke-width", "var(x)", None),
        ("stroke-width", "var()", None),
        ("stroke-width", "var(--x) ;", None),
        ("stroke-width", "var(--x)}", None),
        ("stroke-width", "var(--x))", None),
    ] {
        let got = parse(property, value);
        match kept {
            Some(k) => assert_eq!(got.as_deref(), Ok(k), "{property}: {value:?}"),
            None => assert_eq!(got, Err(Fail::Invalid), "{property}: {value:?}"),
        }
    }
}

/// What Chromium keeps unsimplified, constants, other functions.
#[test]
fn unemulated_values_fail() {
    for (property, value) in [
        ("stroke-width", "min(1px, 2em)"),
        ("stroke-width", "max(10%, 1px)"),
        ("stroke-width", "max(1em, 2em)"),
        ("stroke-width", "clamp(1px, 2em, 3px)"),
        ("fill-opacity", "min(10%, 20%)"),
        ("stroke-width", "calc(1px / 0)"),
        ("fill-opacity", "calc(1px / 1px)"),
        ("stroke-width", "calc(pi*1px)"),
        ("stroke-width", "abs(1px)"),
        ("stroke-width", "url(x)"),
        ("stroke-width", "env(x)"),
        ("stroke-width", "/**/"),
    ] {
        assert_eq!(parse(property, value), Err(Fail::Unsupported), "{property}: {value:?}");
    }
}
