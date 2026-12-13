//! Declarations of an inline `style` attribute: the adapter over
//! `cssparser` (MPL-2.0; no other module uses it). It tokenizes like a
//! browser (comments, escapes, strings, blocks) and hands out own types
//! only: each declaration's lower-case property name, its value as simple
//! components and as source text, and its `!important` flag. Computing
//! styles (precedence, validity, units) is the caller's; [`is_colour`]
//! checks one colour value.
use cssparser::{Delimiter, Parser, Token};

mod colour;

/// A component of a declaration value.
#[derive(Clone, Debug, PartialEq)]
pub enum Component {
    /// A number, from its source text (not cssparser's `f32`).
    Number(f64),
    /// A number with a unit (lower case).
    Dimension(f64, String),
    /// A percentage (`50%` is 50).
    Percentage(f64),
    /// An identifier (lower case).
    Ident(String),
    /// A hash (`#fff`), without its `#`.
    Hash(String),
    /// A function (`rgb(…)`), by its lower-case name, with its arguments
    /// as components (whitespace skipped). `url(…)` is a function whether
    /// quoted or not; its argument is [`Component::Other`].
    Function(String, Vec<Component>),
    /// A comma.
    Comma,
    /// A delimiter such as `/`.
    Delim(char),
    /// Anything else (strings, blocks, bad strings and URLs, unmatched
    /// brackets).
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Declaration {
    /// The property name, lower case (custom properties keep `--`).
    pub name: String,
    pub value: Vec<Component>,
    /// The value's source text, trimmed, without `!important`.
    pub source: String,
    pub important: bool,
}

/// The declarations of `style` in order; a part that is not a declaration
/// (`foo`, `: x`) is skipped, as browsers skip it. At-rules and `{}` blocks
/// (whose error recovery differs: the browser resumes after the block)
/// fail.
pub fn declarations(style: &str) -> Result<Vec<Declaration>, String> {
    let mut parser = Parser::new(style);
    let mut out = vec![];
    while !parser.is_exhausted() {
        let result: Result<Option<Result<Declaration, ()>>, cssparser::ParseError<()>> = parser.parse_until_after(Delimiter::Semicolon, |p| {
            let start = p.state();
            if let Ok(Token::AtKeyword(_) | Token::CurlyBracketBlock) = p.next() {
                while p.next().is_ok() {}
                return Ok(Some(Err(())));
            }
            p.reset(&start);
            let Ok(name) = p.expect_ident().map(|n| n.to_ascii_lowercase()) else {
                // Not a declaration: skipped like an invalid one (a later
                // `{}` block still fails).
                while let Ok(token) = p.next() {
                    if matches!(token, Token::CurlyBracketBlock) {
                        while p.next().is_ok() {}
                        return Ok(Some(Err(())));
                    }
                }
                return Ok(None);
            };
            let before = p.state();
            if p.expect_colon().is_err() {
                p.reset(&before);
                let mut block = false;
                while let Ok(token) = p.next() {
                    block |= matches!(token, Token::CurlyBracketBlock);
                }
                return Ok(block.then_some(Err(())));
            }
            let mut value = vec![];
            let mut important = false;
            let value_start = p.position();
            let mut value_end = value_start;
            loop {
                let start = p.position();
                let Ok(token) = p.next() else { break };
                let important_start = start;
                let token = token.clone();
                let component = match token {
                    Token::Delim('!') => {
                        if p.expect_ident_matching("important").is_ok() && p.is_exhausted() {
                            important = true;
                            value_end = important_start;
                            break;
                        }
                        Component::Delim('!')
                    }
                    token => component(p, start, &token, true),
                };
                value.push(component);
                value_end = p.position();
            }
            let source = p.slice(value_start..value_end).trim().to_owned();
            Ok(Some(Ok(Declaration {
                name,
                value,
                source,
                important,
            })))
        });
        match result {
            Ok(Some(Ok(declaration))) => out.push(declaration),
            Ok(Some(Err(()))) => {
                return Err(format!("at-rules and blocks in the style {style:?} are not implemented"));
            }
            _ => {}
        }
    }
    Ok(out)
}

/// Whether `value` is one CSS colour as browsers read it, with numeric
/// arguments (CSS Color 4 and 5, checked, not evaluated):
///
/// - a named colour, `transparent`, `currentcolor`, `#rgb`, `#rgba`,
///   `#rrggbb` or `#rrggbbaa`;
/// - `rgb()`/`rgba()` and `hsl()`/`hsla()` in the legacy comma syntax
///   (three numbers or three percentages for `rgb`; a hue and two
///   percentages for `hsl`; an optional alpha);
/// - `rgb`, `rgba`, `hsl`, `hsla`, `hwb`, `lab`, `lch`, `oklab`, `oklch`
///   and `color()` (the predefined RGB and XYZ spaces) in the modern
///   syntax: space-separated channels (numbers or percentages, a number or
///   angle for a hue, or `none`) and an optional `/ alpha`; a relative
///   colour (`from <color>`) also takes its channel names and `alpha`;
/// - `color-mix(in <space> [<hue-method> hue]?, <color> <percentage>?,
///   <color> <percentage>?)`.
///
/// Whitespace around it is allowed. `calc()`, `var()`, `attr()`, system
/// colours and custom colour spaces fail, so a value is identifiers this
/// knows, numbers, hashes, commas, `/` and parentheses only: never `;`,
/// braces, quotes or `url()`.
pub fn is_colour(value: &str) -> bool {
    // shortcut: escapes and comments fail though browsers read them (callers write the value as
    // is, and some split on `;`); read them once a real diagram needs one. A form feed, CSS
    // whitespace, becomes U+FFFD in XML output.
    if value.contains(['\\', '\x0c']) || value.contains("/*") || !closed(value) {
        return false;
    }
    let mut p = Parser::new(value);
    colour::colour(&mut p, 0) && p.is_exhausted()
}

/// Whether every function (`url()` included) at the top level of the
/// declaration value `source` is a colour ([`is_colour`]).
pub(crate) fn functions_are_colours(source: &str) -> bool {
    let mut p = Parser::new(source);
    loop {
        let start = p.state();
        match p.next() {
            Err(_) => return true,
            Ok(Token::Function(_)) => {
                p.reset(&start);
                // A function that is no colour is skipped by `next`.
                let colour = colour::colour(&mut p, 0);
                if !(colour && is_colour(p.slice_from(start.position()))) {
                    return false;
                }
            }
            Ok(Token::UnquotedUrl(_) | Token::BadUrl(_)) => return false,
            Ok(_) => {}
        }
    }
}

/// Whether every parenthesis of `value` is closed (cssparser closes a
/// function at the end of the input; a written value must close it).
fn closed(value: &str) -> bool {
    let mut depth = 0usize;
    for b in value.bytes() {
        match b {
            b'(' => depth += 1,
            b')' => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return false,
            },
            _ => {}
        }
    }
    depth == 0
}

/// Whether `lower` (lower case) is a CSS Color 4 named colour.
pub fn is_named_colour(lower: &str) -> bool {
    NAMED_COLOURS.contains(&lower)
}

/// CSS Color 4 named colours.
const NAMED_COLOURS: [&str; 148] = [
    "aliceblue",
    "antiquewhite",
    "aqua",
    "aquamarine",
    "azure",
    "beige",
    "bisque",
    "black",
    "blanchedalmond",
    "blue",
    "blueviolet",
    "brown",
    "burlywood",
    "cadetblue",
    "chartreuse",
    "chocolate",
    "coral",
    "cornflowerblue",
    "cornsilk",
    "crimson",
    "cyan",
    "darkblue",
    "darkcyan",
    "darkgoldenrod",
    "darkgray",
    "darkgreen",
    "darkgrey",
    "darkkhaki",
    "darkmagenta",
    "darkolivegreen",
    "darkorange",
    "darkorchid",
    "darkred",
    "darksalmon",
    "darkseagreen",
    "darkslateblue",
    "darkslategray",
    "darkslategrey",
    "darkturquoise",
    "darkviolet",
    "deeppink",
    "deepskyblue",
    "dimgray",
    "dimgrey",
    "dodgerblue",
    "firebrick",
    "floralwhite",
    "forestgreen",
    "fuchsia",
    "gainsboro",
    "ghostwhite",
    "gold",
    "goldenrod",
    "gray",
    "green",
    "greenyellow",
    "grey",
    "honeydew",
    "hotpink",
    "indianred",
    "indigo",
    "ivory",
    "khaki",
    "lavender",
    "lavenderblush",
    "lawngreen",
    "lemonchiffon",
    "lightblue",
    "lightcoral",
    "lightcyan",
    "lightgoldenrodyellow",
    "lightgray",
    "lightgreen",
    "lightgrey",
    "lightpink",
    "lightsalmon",
    "lightseagreen",
    "lightskyblue",
    "lightslategray",
    "lightslategrey",
    "lightsteelblue",
    "lightyellow",
    "lime",
    "limegreen",
    "linen",
    "magenta",
    "maroon",
    "mediumaquamarine",
    "mediumblue",
    "mediumorchid",
    "mediumpurple",
    "mediumseagreen",
    "mediumslateblue",
    "mediumspringgreen",
    "mediumturquoise",
    "mediumvioletred",
    "midnightblue",
    "mintcream",
    "mistyrose",
    "moccasin",
    "navajowhite",
    "navy",
    "oldlace",
    "olive",
    "olivedrab",
    "orange",
    "orangered",
    "orchid",
    "palegoldenrod",
    "palegreen",
    "paleturquoise",
    "palevioletred",
    "papayawhip",
    "peachpuff",
    "peru",
    "pink",
    "plum",
    "powderblue",
    "purple",
    "rebeccapurple",
    "red",
    "rosybrown",
    "royalblue",
    "saddlebrown",
    "salmon",
    "sandybrown",
    "seagreen",
    "seashell",
    "sienna",
    "silver",
    "skyblue",
    "slateblue",
    "slategray",
    "slategrey",
    "snow",
    "springgreen",
    "steelblue",
    "tan",
    "teal",
    "thistle",
    "tomato",
    "turquoise",
    "violet",
    "wheat",
    "white",
    "whitesmoke",
    "yellow",
    "yellowgreen",
];

/// The component of `token`, which started at `start`. At the top level
/// (`top`), a function's arguments are read; inside a function, a nested
/// function's arguments are not read (`[Other]`), which bounds the
/// recursion. cssparser skips unread function and block contents.
fn component<'i>(p: &mut Parser<'i>, start: cssparser::SourcePosition, token: &Token<'i>, top: bool) -> Component {
    let source = p.slice_from(start).trim();
    match token {
        Token::Number { .. } => Component::Number(number(source)),
        Token::Dimension { unit, .. } => Component::Dimension(number(source), unit.to_ascii_lowercase()),
        Token::Percentage { .. } => Component::Percentage(number(source)),
        Token::Ident(i) => Component::Ident(i.to_ascii_lowercase()),
        Token::Hash(h) | Token::IDHash(h) => Component::Hash(h.to_string()),
        Token::UnquotedUrl(_) => Component::Function("url".into(), vec![Component::Other]),
        Token::Comma => Component::Comma,
        Token::Delim(c) => Component::Delim(*c),
        Token::Function(name) => {
            let name = name.to_ascii_lowercase();
            let arguments = if top { arguments(p) } else { vec![Component::Other] };
            Component::Function(name, arguments)
        }
        _ => Component::Other,
    }
}

/// The arguments of the function `p` is at.
fn arguments(p: &mut Parser) -> Vec<Component> {
    p.parse_nested_block(|b| {
        let mut out = vec![];
        loop {
            let start = b.position();
            let Ok(token) = b.next() else { break };
            let token = token.clone();
            out.push(component(b, start, &token, false));
        }
        Ok::<_, cssparser::ParseError<()>>(out)
    })
    // The closure never fails; a failure would be cssparser's own.
    .unwrap_or_else(|_| vec![Component::Other])
}

/// The number at the start of a numeric token's source text as `f64`
/// (Blink parses doubles): `[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?`, the
/// unit (possibly escaped) or `%` after it ignored.
fn number(source: &str) -> f64 {
    let b = source.as_bytes();
    let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let digits = |i: &mut usize| {
        let start = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i > start
    };
    let whole = digits(&mut i);
    if i < b.len() && b[i] == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i += 1;
        digits(&mut i);
    } else if !whole {
        return f64::NAN;
    }
    if i < b.len() && matches!(b[i], b'e' | b'E') {
        let mut j = i + 1;
        if j < b.len() && matches!(b[j], b'+' | b'-') {
            j += 1;
        }
        if digits(&mut j) {
            i = j;
        }
    }
    source[..i].parse().unwrap_or(f64::NAN)
}

#[cfg(test)]
mod tests;
