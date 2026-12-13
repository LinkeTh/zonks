//! d3-format 3.1.0's `format(specifier)` in the default (en-US) locale.
//! The digits come from Rust's float formatting: fixed and exponent types
//! round the exact binary value half to even (JavaScript's `toFixed`,
//! `toExponential` and `toPrecision`, which d3 uses, round exact ties such
//! as 2.5 up); `d` and the radix types round half up as d3 does.
use anyhow::{Result, bail, ensure};
use zonks_num::math::round as js_round;
use zonks_num::number::{to_fixed, to_string_finite as js_string};

/// `x.toExponential(digits)` for a finite `x`: `d[.ddd]e±n`, with `digits`
/// fraction digits or (`None`) the shortest round-trip digits.
fn to_exponential(x: f64, digits: Option<usize>) -> String {
    let s = match digits {
        Some(f) => format!("{x:.f$e}"),
        None => format!("{x:e}"),
    };
    match s.split_once("e-") {
        Some(_) => s,
        None => s.replacen('e', "e+", 1),
    }
}

/// `x.toPrecision(p)` for a finite `x >= 0` and `p >= 1`: `p` significant
/// digits, in exponent form when the exponent is below -6 or at least `p`.
fn to_precision(x: f64, p: usize) -> String {
    let s = format!("{x:.prec$e}", prec = p - 1);
    let (m, e) = s.split_once('e').expect("LowerExp writes an exponent");
    let e: i32 = e.parse().expect("LowerExp exponent");
    if e < -6 || e >= p as i32 {
        return to_exponential(x, Some(p - 1));
    }
    let digits = m.replace('.', "");
    if e < 0 {
        format!("0.{}{digits}", "0".repeat((-e - 1) as usize))
    } else if e + 1 == p as i32 {
        digits
    } else {
        format!("{}.{}", &digits[..=e as usize], &digits[e as usize + 1..])
    }
}

/// `Math.round(x).toString(radix)` for a finite, non-negative `x` and a
/// radix of 2, 8 or 16: V8 writes such an integer exactly, whatever its
/// size.
fn radix(x: f64, radix: u32) -> String {
    let r = js_round(x);
    // `r = m * 2^e` with an integer `m` below 2^53.
    let (m, e) = if r < 9_007_199_254_740_992.0 {
        (r as u64, 0)
    } else {
        let bits = r.to_bits();
        ((bits & ((1 << 52) - 1)) | (1 << 52), ((bits >> 52) & 0x7ff) as u32 - 1075)
    };
    let digit_bits = radix.trailing_zeros();
    // The exponent's remainder shifts `m` (at most 3 bits: below 2^56);
    // the rest are whole zero digits.
    let v = m << (e % digit_bits);
    let zeros = "0".repeat((e / digit_bits) as usize);
    match radix {
        2 => format!("{v:b}{zeros}"),
        8 => format!("{v:o}{zeros}"),
        _ => format!("{v:x}{zeros}"),
    }
}

/// `formatDecimalParts(x, p)`: the coefficient digits and exponent.
fn decimal_parts(x: f64, p: usize) -> Result<(String, i32)> {
    let s = to_exponential(x, p.checked_sub(1));
    let (coefficient, e) = s.split_once('e').expect("exponent");
    let coefficient = if coefficient.len() > 1 {
        format!("{}{}", &coefficient[..1], &coefficient[2..])
    } else {
        coefficient.to_owned()
    };
    Ok((coefficient, e.parse()?))
}

/// `formatRounded(x, p)`.
fn rounded(x: f64, p: usize) -> Result<String> {
    let (c, e) = decimal_parts(x, p)?;
    Ok(if e < 0 {
        format!("0.{}{c}", "0".repeat((-e - 1) as usize))
    } else if c.len() as i32 > e + 1 {
        format!("{}.{}", &c[..=e as usize], &c[e as usize + 1..])
    } else {
        format!("{c}{}", "0".repeat((e + 1 - c.len() as i32) as usize))
    })
}

/// `formatPrefixAuto(x, p)` and the `prefixExponent` it sets.
fn prefix_auto(x: f64, p: usize) -> Result<(String, i32)> {
    let (c, e) = decimal_parts(x, p)?;
    let pe = (e as f64 / 3.0).floor().clamp(-8.0, 8.0) as i32 * 3;
    let i = e - pe + 1;
    let n = c.len() as i32;
    let out = if i == n {
        c
    } else if i > n {
        format!("{c}{}", "0".repeat((i - n) as usize))
    } else if i > 0 {
        format!("{}.{}", &c[..i as usize], &c[i as usize..])
    } else {
        let (inner, _) = decimal_parts(x, (p as i32 + i - 1).max(0) as usize)?;
        format!("0.{}{inner}", "0".repeat((-i) as usize))
    };
    Ok((out, pe))
}

/// `formatTrim(s)`: insignificant trailing zeros removed.
fn trim(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let (mut i0, mut i1): (isize, isize) = (-1, -1);
    for (i, ch) in c.iter().enumerate().skip(1) {
        let i = i as isize;
        match ch {
            '.' => {
                i0 = i;
                i1 = i;
            }
            '0' => {
                if i0 == 0 {
                    i0 = i;
                }
                i1 = i;
            }
            other => {
                // `!+s[i]`: not a nonzero digit.
                if !matches!(other, '1'..='9') {
                    break;
                }
                if i0 > 0 {
                    i0 = 0;
                }
            }
        }
    }
    if i0 > 0 {
        let head: String = c[..i0 as usize].iter().collect();
        let tail: String = c[i1 as usize + 1..].iter().collect();
        head + &tail
    } else {
        s.to_owned()
    }
}

/// `formatGroup([3], ",")(value, width)` over UTF-16 units.
fn group(value: &[u16], width: f64) -> Vec<u16> {
    let mut i = value.len() as isize;
    let mut t: Vec<&[u16]> = vec![];
    let mut length = 0.0;
    let mut g = 3.0_f64;
    while i > 0 && g > 0.0 {
        if length + g + 1.0 > width {
            g = (width - length).max(1.0);
        }
        let end = i;
        i -= g as isize;
        t.push(&value[i.max(0) as usize..end as usize]);
        length += g + 1.0;
        if length > width {
            break;
        }
        g = 3.0;
    }
    t.reverse();
    t.join(&[u16::from(b',')][..])
}

/// A parsed `formatSpecifier`.
#[derive(Clone, Debug)]
pub(crate) struct Format {
    fill: String,
    align: char,
    sign: char,
    symbol: String,
    zero: bool,
    width: Option<usize>,
    comma: bool,
    precision: usize,
    trim: bool,
    kind: char,
}

const PREFIXES: [&str; 17] = ["y", "z", "a", "f", "p", "n", "\u{b5}", "m", "", "k", "M", "G", "T", "P", "E", "Z", "Y"];

impl Format {
    /// `format(specifier)`; an invalid specifier is `invalid format: …`.
    pub(crate) fn new(specifier: &str) -> Result<Self> {
        // The regular expression has no `u` flag: its `.` (the fill) is one
        // UTF-16 unit and every other part ASCII, so an astral character
        // never matches.
        if specifier.chars().any(|c| (c as u32) >= 0x10000) {
            bail!("invalid format: {specifier}");
        }
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let re = RE.get_or_init(|| {
            regex::Regex::new("^(?:([^\n\r\u{2028}\u{2029}])?([<>=^]))?([+\\-( ])?([$#])?(0)?([0-9]+)?(,)?(\\.[0-9]+)?(~)?([a-zA-Z%])?$")
                .expect("format specifier regex")
        });
        let Some(m) = re.captures(specifier) else {
            bail!("invalid format: {specifier}");
        };
        let get = |i: usize| m.get(i).map(|v| v.as_str());
        let mut fill = get(1).unwrap_or(" ").to_owned();
        let mut align = get(2).map_or('>', |s| s.chars().next().expect("align"));
        let sign = get(3).map_or('-', |s| s.chars().next().expect("sign"));
        let symbol = get(4).unwrap_or("").to_owned();
        let mut zero = get(5).is_some();
        let width = match get(6) {
            None => None,
            Some(w) => {
                let w: f64 = w.parse()?;
                ensure!(w <= 10_000.0, "format widths above 10000 are not implemented");
                Some(w as usize)
            }
        };
        let mut comma = get(7).is_some();
        let precision: Option<f64> = get(8).map(|p| p[1..].parse()).transpose()?;
        let mut trim = get(9).is_some();
        let mut kind = get(10).map_or(' ', |s| s.chars().next().expect("type"));
        let mut precision = precision;
        if kind == 'n' {
            comma = true;
            kind = 'g';
        } else if !"%bcdefgoprsXx".contains(kind) || kind == ' ' {
            if precision.is_none() {
                precision = Some(12.0);
            }
            trim = true;
            kind = 'g';
        }
        if zero || (fill == "0" && align == '=') {
            zero = true;
            fill = "0".into();
            align = '=';
        }
        let precision = match precision {
            None => 6.0,
            Some(p) if "gprs".contains(kind) => p.clamp(1.0, 21.0),
            Some(p) => p.clamp(0.0, 20.0),
        } as usize;
        Ok(Self {
            fill,
            align,
            sign,
            symbol,
            zero,
            width,
            comma,
            precision,
            trim,
            kind,
        })
    }

    /// The formatted `value`.
    pub(crate) fn format(&self, value: f64) -> Result<String> {
        ensure!(value.is_finite(), "formatting non-finite numbers is not implemented");
        let kind = self.kind;
        let mut prefix = if self.symbol == "$" {
            "$".to_owned()
        } else if self.symbol == "#" && "boxX".contains(kind) {
            format!("0{}", kind.to_ascii_lowercase())
        } else {
            String::new()
        };
        let mut suffix = if self.symbol != "$" && "%p".contains(kind) {
            "%".to_owned()
        } else {
            String::new()
        };
        let mut body;
        if kind == 'c' {
            suffix = js_string(value) + &suffix;
            body = String::new();
        } else {
            let mut negative = value < 0.0 || (1.0 / value) < 0.0;
            let x = value.abs();
            let p = self.precision;
            let mut prefix_exponent = 0;
            body = match kind {
                '%' => to_fixed(x * 100.0, p)?,
                'b' => radix(x, 2),
                // From 1e21, `toLocaleString("en")` without its commas: the
                // shortest round-trip digits padded with zeros, as Rust's
                // `Display` writes them.
                'd' => {
                    let r = js_round(x);
                    if r < 1e21 { js_string(r) } else { format!("{r}") }
                }
                'e' => to_exponential(x, Some(p)),
                'f' => to_fixed(x, p)?,
                'g' => to_precision(x, p),
                'o' => radix(x, 8),
                'p' => rounded(x * 100.0, p)?,
                'r' => rounded(x, p)?,
                's' => {
                    let (s, pe) = prefix_auto(x, p)?;
                    prefix_exponent = pe;
                    s
                }
                'X' => radix(x, 16).to_ascii_uppercase(),
                'x' => radix(x, 16),
                other => bail!("format type {other}"),
            };
            if self.trim {
                body = trim(&body);
            }
            // `+value === 0`.
            if negative && body.parse::<f64>().is_ok_and(|v| v == 0.0) && self.sign != '+' {
                negative = false;
            }
            let lead = if negative {
                if self.sign == '(' { "(".to_owned() } else { "\u{2212}".to_owned() }
            } else if matches!(self.sign, '-' | '(') {
                String::new()
            } else {
                self.sign.to_string()
            };
            prefix = lead + &prefix;
            let unit = if kind == 's' { PREFIXES[(8 + prefix_exponent / 3) as usize] } else { "" };
            suffix = format!("{unit}{suffix}{}", if negative && self.sign == '(' { ")" } else { "" });
            if "defgprs%".contains(kind)
                && let Some(i) = body.find(|c: char| !c.is_ascii_digit())
            {
                let rest = if body.as_bytes()[i] == b'.' {
                    format!(".{}", &body[i + 1..])
                } else {
                    body[i..].to_owned()
                };
                suffix = rest + &suffix;
                body.truncate(i);
            }
        }
        let units = |s: &str| s.encode_utf16().count();
        let mut value16: Vec<u16> = body.encode_utf16().collect();
        if self.comma && !self.zero {
            value16 = group(&value16, f64::INFINITY);
        }
        let length = units(&prefix) + value16.len() + units(&suffix);
        let mut padding = match self.width {
            Some(w) if length < w => self.fill.repeat(w - length),
            _ => String::new(),
        };
        if self.comma && self.zero {
            let mut padded: Vec<u16> = padding.encode_utf16().collect();
            padded.extend(&value16);
            let width = if padding.is_empty() {
                f64::INFINITY
            } else {
                self.width.unwrap_or(0) as f64 - units(&suffix) as f64
            };
            value16 = group(&padded, width);
            padding.clear();
        }
        let value = String::from_utf16(&value16)?;
        Ok(match self.align {
            '<' => format!("{prefix}{value}{suffix}{padding}"),
            '=' => format!("{prefix}{padding}{value}{suffix}"),
            '^' => {
                let p: Vec<u16> = padding.encode_utf16().collect();
                let half = p.len() >> 1;
                format!(
                    "{}{prefix}{value}{suffix}{}",
                    String::from_utf16(&p[..half])?,
                    String::from_utf16(&p[half..])?
                )
            }
            _ => format!("{padding}{prefix}{value}{suffix}"),
        })
    }
}

#[cfg(test)]
mod tests;
