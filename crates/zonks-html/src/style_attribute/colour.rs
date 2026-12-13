//! CSS Color 4/5 colour syntax with numeric arguments: checked, not
//! evaluated. Callers write an accepted value as is, so the grammar only
//! lets through identifiers it knows (named colours, keywords, channel
//! names, colour spaces), numbers, hashes, commas, `/` and parentheses.
use cssparser::{ParseError, Parser, Token};

use super::{is_named_colour, number};

/// Nested colours (`from <color>`, `color-mix()`) deeper than this fail.
const MAX_DEPTH: usize = 8;

/// One argument of a colour function.
#[derive(Debug, PartialEq)]
enum Arg {
    Number(f64),
    Percentage(f64),
    /// A number with a unit (lower case).
    Dimension(f64, String),
    /// An identifier (lower case).
    Ident(String),
    /// A valid colour given as a function or a hash.
    Colour,
    Comma,
    Slash,
}

/// Whether the next token of `p` starts one colour, consumed with its
/// arguments.
pub(super) fn colour(p: &mut Parser, depth: usize) -> bool {
    let Ok(token) = p.next().cloned() else {
        return false;
    };
    match token {
        Token::Ident(name) => keyword_colour(&name.to_ascii_lowercase()),
        Token::Hash(hex) | Token::IDHash(hex) => matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        Token::Function(name) if depth < MAX_DEPTH => {
            let name = name.to_ascii_lowercase();
            p.parse_nested_block(|b| Ok::<_, ParseError<()>>(arguments(b, depth).is_some_and(|args| function(&name, &args))))
                .unwrap_or(false)
        }
        _ => false,
    }
}

/// A colour keyword: a named colour, `transparent` or `currentcolor`.
fn keyword_colour(lower: &str) -> bool {
    matches!(lower, "transparent" | "currentcolor") || is_named_colour(lower)
}

/// The arguments of the function `b` is in; `None` if one is no number,
/// identifier, comma, `/` or valid nested colour.
fn arguments(b: &mut Parser, depth: usize) -> Option<Vec<Arg>> {
    let mut out = vec![];
    loop {
        let start = b.state();
        let Ok(token) = b.next().cloned() else { break };
        let source = b.slice_from(start.position()).trim();
        let finite = |n: f64| n.is_finite().then_some(n);
        out.push(match token {
            Token::Number { .. } => Arg::Number(finite(number(source))?),
            Token::Percentage { .. } => Arg::Percentage(finite(number(source))?),
            Token::Dimension { unit, .. } => Arg::Dimension(finite(number(source))?, unit.to_ascii_lowercase()),
            Token::Ident(name) => Arg::Ident(name.to_ascii_lowercase()),
            Token::Comma => Arg::Comma,
            Token::Delim('/') => Arg::Slash,
            Token::Hash(_) | Token::IDHash(_) | Token::Function(_) => {
                b.reset(&start);
                if !colour(b, depth + 1) {
                    return None;
                }
                Arg::Colour
            }
            _ => return None,
        });
    }
    Some(out)
}

/// `color()`'s predefined RGB spaces (channels `r g b`).
const RGB_SPACES: [&str; 6] = ["srgb", "srgb-linear", "display-p3", "a98-rgb", "prophoto-rgb", "rec2020"];
/// `color()`'s XYZ spaces (channels `x y z`).
const XYZ_SPACES: [&str; 3] = ["xyz", "xyz-d50", "xyz-d65"];

/// The kind of a channel position.
#[derive(Clone, Copy)]
enum Channel {
    /// A number or percentage.
    Plain,
    /// A number or angle.
    Hue,
}

/// Whether `args` follow the grammar of the colour function `name`.
fn function(name: &str, args: &[Arg]) -> bool {
    use Channel::{Hue, Plain};
    let (channels, keywords): ([Channel; 3], [&str; 3]) = match name {
        "rgb" | "rgba" => ([Plain; 3], ["r", "g", "b"]),
        "hsl" | "hsla" => ([Hue, Plain, Plain], ["h", "s", "l"]),
        "hwb" => ([Hue, Plain, Plain], ["h", "w", "b"]),
        "lab" | "oklab" => ([Plain; 3], ["l", "a", "b"]),
        "lch" | "oklch" => ([Plain, Plain, Hue], ["l", "c", "h"]),
        "color" => return color(args),
        "color-mix" => return color_mix(args),
        _ => return false,
    };
    if args.contains(&Arg::Comma) {
        return matches!(name, "rgb" | "rgba" | "hsl" | "hsla") && legacy(name.starts_with("hsl"), args);
    }
    let (relative, rest) = origin(args);
    relative.is_some_and(|relative| modern(channels, &keywords, relative, rest))
}

/// `from <color>` at the start of `args`: whether there is one (`None`
/// if it is not followed by a colour) and the arguments after it.
fn origin(args: &[Arg]) -> (Option<bool>, &[Arg]) {
    match args {
        [Arg::Ident(from), origin, rest @ ..] if from == "from" => {
            let valid = match origin {
                Arg::Colour => true,
                Arg::Ident(name) => keyword_colour(name),
                _ => false,
            };
            (valid.then_some(true), rest)
        }
        [Arg::Ident(from), ..] if from == "from" => (None, args),
        _ => (Some(false), args),
    }
}

/// The modern syntax: three channels, then an optional `/ alpha`. Each
/// takes `none`, and in a relative colour (`relative`) the origin's
/// channel `keywords` and `alpha`.
fn modern(channels: [Channel; 3], keywords: &[&str; 3], relative: bool, args: &[Arg]) -> bool {
    let keyword = |arg: &Arg| matches!(arg, Arg::Ident(k) if k == "none" || relative && (k == "alpha" || keywords.contains(&k.as_str())));
    let value = |arg: &Arg, kind: Channel| {
        keyword(arg)
            || match (arg, kind) {
                (Arg::Number(_), _) | (Arg::Percentage(_), Channel::Plain) => true,
                (Arg::Dimension(_, unit), Channel::Hue) => matches!(unit.as_str(), "deg" | "grad" | "rad" | "turn"),
                _ => false,
            }
    };
    let (values, alpha) = match args {
        [a, b, c] => ([a, b, c], None),
        [a, b, c, Arg::Slash, alpha] => ([a, b, c], Some(alpha)),
        _ => return false,
    };
    values.iter().zip(channels).all(|(arg, kind)| value(arg, kind)) && alpha.is_none_or(|a| value(a, Channel::Plain))
}

/// The legacy comma syntax of `rgb()` (three numbers or three
/// percentages) and `hsl()` (a hue and two percentages), with an optional
/// fourth alpha; no `none`, no relative colour.
fn legacy(hsl: bool, args: &[Arg]) -> bool {
    let items: Vec<&[Arg]> = args.split(|a| *a == Arg::Comma).collect();
    let values: Vec<&Arg> = items.iter().filter_map(|i| if let [a] = i { Some(a) } else { None }).collect();
    if !matches!(items.len(), 3 | 4) || values.len() != items.len() {
        return false;
    }
    let number = |a: &Arg| matches!(a, Arg::Number(_));
    let percentage = |a: &Arg| matches!(a, Arg::Percentage(_));
    let hue = |a: &Arg| number(a) || matches!(a, Arg::Dimension(_, unit) if matches!(unit.as_str(), "deg" | "grad" | "rad" | "turn"));
    let channels = if hsl {
        hue(values[0]) && percentage(values[1]) && percentage(values[2])
    } else {
        values[..3].iter().all(|a| number(a)) || values[..3].iter().all(|a| percentage(a))
    };
    channels && values.get(3).is_none_or(|a| number(a) || percentage(a))
}

/// `color([from <color>]? <space> c1 c2 c3 [/ alpha]?)` for the
/// predefined RGB and XYZ spaces; channels are numbers or percentages.
fn color(args: &[Arg]) -> bool {
    let (relative, rest) = origin(args);
    let Some(relative) = relative else { return false };
    let [Arg::Ident(space), rest @ ..] = rest else {
        return false;
    };
    let keywords = if RGB_SPACES.contains(&space.as_str()) {
        ["r", "g", "b"]
    } else if XYZ_SPACES.contains(&space.as_str()) {
        ["x", "y", "z"]
    } else {
        return false;
    };
    modern([Channel::Plain; 3], &keywords, relative, rest)
}

/// `color-mix(in <space> [<hue-method> hue]?, <color> <percentage>?,
/// <color> <percentage>?)` as browsers read it: the interpolation method
/// and two colours, each percentage within 0% and 100%, not both 0%.
fn color_mix(args: &[Arg]) -> bool {
    let parts: Vec<&[Arg]> = args.split(|a| *a == Arg::Comma).collect();
    let [method, first, second] = parts[..] else {
        return false;
    };
    let ident = |a: &Arg, set: &[&str]| matches!(a, Arg::Ident(k) if set.contains(&k.as_str()));
    const RECTANGULAR: [&str; 11] = [
        "srgb",
        "srgb-linear",
        "display-p3",
        "a98-rgb",
        "prophoto-rgb",
        "rec2020",
        "lab",
        "oklab",
        "xyz",
        "xyz-d50",
        "xyz-d65",
    ];
    const POLAR: [&str; 4] = ["hsl", "hwb", "lch", "oklch"];
    let method = match method {
        [Arg::Ident(i), space] if i == "in" => ident(space, &RECTANGULAR) || ident(space, &POLAR),
        [Arg::Ident(i), space, hue_method, Arg::Ident(hue)] if i == "in" && hue == "hue" => {
            ident(space, &POLAR) && ident(hue_method, &["shorter", "longer", "increasing", "decreasing"])
        }
        _ => false,
    };
    let is_colour = |a: &Arg| match a {
        Arg::Colour => true,
        Arg::Ident(name) => keyword_colour(name),
        _ => false,
    };
    // A colour and its optional percentage, in either order: `Some` of the percentage.
    let item = |item: &[Arg]| -> Option<Option<f64>> {
        match item {
            [c] if is_colour(c) => Some(None),
            [c, Arg::Percentage(p)] | [Arg::Percentage(p), c] if is_colour(c) && (0.0..=100.0).contains(p) => Some(Some(*p)),
            _ => None,
        }
    };
    match (item(first), item(second)) {
        (Some(Some(a)), Some(Some(b))) => method && a + b > 0.0,
        (Some(_), Some(_)) => method,
        _ => false,
    }
}
