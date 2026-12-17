//! Colours as Chromium's CSSOM serializes a declaration it re-writes (an
//! inline style edited through `style.setProperty`): sRGB colours become
//! `rgb()`/`rgba()`, keywords are lower-cased. Checked against Chromium
//! (Mermaid 12.4.1's pinned browser behaviour); other colour forms are an
//! error here instead of a guessed serialization (the caller keeps them as
//! written and warns).

use crate::svg::values::css_number;

/// `value`, a colour [`super::color`] accepts, as the CSSOM serializes it:
/// a keyword (named colour, `transparent`, `currentcolor`) in lower case;
/// a hex colour, `rgb()`, `rgba()`, `hsl()`, `hsla()` or `hwb()` with plain
/// channels as `rgb(r, g, b)` or `rgba(r, g, b, a)`.
pub(crate) fn colour(value: &str) -> Result<String, String> {
    let value = value.trim_ascii();
    if !super::color(value) {
        return Err(format!("unsupported colour {value:?}"));
    }
    let lower = value.to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix('#') {
        return hex_colour(hex).ok_or_else(|| format!("unsupported colour {value:?}"));
    }
    let Some((name, args)) = lower.strip_suffix(')').and_then(|v| v.split_once('(')) else {
        // `is_colour` passed: a keyword.
        return Ok(lower);
    };
    let unsupported = || format!("the serialization of the colour {value:?} is not implemented");
    let (channels, alpha) = arguments(args).ok_or_else(unsupported)?;
    let rgb = match name {
        "rgb" | "rgba" => {
            let channel = |c: &str| match c.strip_suffix('%') {
                Some(p) => p.parse::<f64>().ok().map(|p| p / 100.0 * 255.0),
                None => c.parse::<f64>().ok(),
            };
            [channel(channels[0]), channel(channels[1]), channel(channels[2])]
        }
        "hsl" | "hsla" => {
            let (h, s, l) = (hue(channels[0]), percent(channels[1]), percent(channels[2]));
            match (h, s, l) {
                (Some(h), Some(s), Some(l)) => hsl(h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0)).map(Some),
                _ => [None; 3],
            }
        }
        "hwb" => {
            let (h, w, b) = (hue(channels[0]), percent(channels[1]), percent(channels[2]));
            match (h, w, b) {
                (Some(h), Some(w), Some(b)) => hwb(h, w.clamp(0.0, 1.0), b.clamp(0.0, 1.0)).map(Some),
                _ => [None; 3],
            }
        }
        _ => [None; 3],
    };
    let [Some(r), Some(g), Some(b)] = rgb else {
        return Err(unsupported());
    };
    let alpha = match alpha {
        None => 1.0,
        Some(a) => match a.strip_suffix('%') {
            Some(p) => p.parse::<f64>().map_err(|_| unsupported())? / 100.0,
            None => a.parse::<f64>().map_err(|_| unsupported())?,
        },
    };
    Ok(rgba(r, g, b, alpha.clamp(0.0, 1.0)))
}

/// The channels and alpha of a colour function's arguments, legacy
/// (`a, b, c[, alpha]`) or modern (`a b c[ / alpha]`); `None` for `none`,
/// a relative colour or another arity.
fn arguments(args: &str) -> Option<([&str; 3], Option<&str>)> {
    let (channels, alpha) = match args.split_once('/') {
        Some((channels, alpha)) => (channels, Some(alpha.trim_ascii())),
        None => (args, None),
    };
    let parts: Vec<&str> = if channels.contains(',') {
        channels.split(',').map(str::trim_ascii).collect()
    } else {
        channels.split_ascii_whitespace().collect()
    };
    let (channels, alpha) = match (parts.as_slice(), alpha) {
        ([a, b, c], alpha) => ([*a, *b, *c], alpha),
        ([a, b, c, alpha], None) => ([*a, *b, *c], Some(*alpha)),
        _ => return None,
    };
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b"+-.e%degradtun".contains(&b)) && s != "none";
    (channels.iter().all(|c| plain(c)) && alpha.is_none_or(plain)).then_some((channels, alpha))
}

/// A hue in degrees: a number or an angle.
fn hue(s: &str) -> Option<f64> {
    let (number, per_degree) = [("deg", 1.0), ("grad", 0.9), ("rad", 180.0 / std::f64::consts::PI), ("turn", 360.0)]
        .iter()
        .find_map(|&(unit, factor)| s.strip_suffix(unit).map(|n| (n, factor)))
        .unwrap_or((s, 1.0));
    number.parse::<f64>().ok().map(|h| h * per_degree)
}

/// A percentage, or a plain number read as one (modern `hsl()`), as a
/// fraction.
fn percent(s: &str) -> Option<f64> {
    s.strip_suffix('%').unwrap_or(s).parse::<f64>().ok().map(|p| p / 100.0)
}

/// CSS Color 4 `hslToRgb`, channels 0-255.
fn hsl(h: f64, s: f64, l: f64) -> [f64; 3] {
    let h = h.rem_euclid(360.0);
    let a = s * l.min(1.0 - l);
    let f = |n: f64| {
        let k = (n + h / 30.0).rem_euclid(12.0);
        (l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0
    };
    [f(0.0), f(8.0), f(4.0)]
}

/// CSS Color 4 `hwbToRgb`, channels 0-255.
fn hwb(h: f64, w: f64, b: f64) -> [f64; 3] {
    if w + b >= 1.0 {
        let gray = w / (w + b) * 255.0;
        return [gray; 3];
    }
    hsl(h, 1.0, 0.5).map(|c| c * (1.0 - w - b) + w * 255.0)
}

/// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa` (digits lower case).
fn hex_colour(hex: &str) -> Option<String> {
    let digit = |i: usize| u8::from_str_radix(hex.get(i..=i)?, 16).ok();
    let pair = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    let [r, g, b, a] = match hex.len() {
        3 | 4 => [
            digit(0)? * 17,
            digit(1)? * 17,
            digit(2)? * 17,
            if hex.len() == 4 { digit(3)? * 17 } else { 255 },
        ],
        6 | 8 => [pair(0)?, pair(2)?, pair(4)?, if hex.len() == 8 { pair(6)? } else { 255 }],
        _ => return None,
    };
    Some(rgba(f64::from(r), f64::from(g), f64::from(b), f64::from(a) / 255.0))
}

/// Blink's legacy colour serialization: channels rounded to whole numbers
/// in 0-255; an alpha below 1 with two decimals when they keep its 8-bit
/// value, else three.
fn rgba(r: f64, g: f64, b: f64, alpha: f64) -> String {
    // `+ 0.0` turns a rounded `-0` into `0`.
    let channel = |c: f64| c.round().clamp(0.0, 255.0) + 0.0;
    let (r, g, b) = (channel(r), channel(g), channel(b));
    if alpha >= 1.0 {
        return format!("rgb({r}, {g}, {b})");
    }
    let two = (alpha * 100.0).round() / 100.0;
    let alpha = if (two * 255.0).round() == (alpha * 255.0).round() {
        two
    } else {
        (alpha * 1000.0).round() / 1000.0
    };
    format!("rgba({r}, {g}, {b}, {})", css_number(alpha))
}

#[cfg(test)]
mod tests {
    use super::colour;

    /// Each value as Chromium 159 serializes `fill: <value>` after
    /// `style.setProperty` re-writes the inline style.
    #[test]
    fn colours_serialize_as_chromium_does() {
        for (value, chromium) in [
            ("#ffffff", "rgb(255, 255, 255)"),
            ("#FFF", "rgb(255, 255, 255)"),
            ("#fff8", "rgba(255, 255, 255, 0.533)"),
            ("#ffffff80", "rgba(255, 255, 255, 0.5)"),
            ("#12345678", "rgba(18, 52, 86, 0.47)"),
            ("#ff000033", "rgba(255, 0, 0, 0.2)"),
            ("#00000001", "rgba(0, 0, 0, 0.004)"),
            ("#000000fe", "rgba(0, 0, 0, 0.996)"),
            ("black", "black"),
            ("Black", "black"),
            ("RED", "red"),
            ("transparent", "transparent"),
            ("currentColor", "currentcolor"),
            ("rgb(1,2,3)", "rgb(1, 2, 3)"),
            ("RGB(1,2,3)", "rgb(1, 2, 3)"),
            ("rgba(1,2,3,0.5)", "rgba(1, 2, 3, 0.5)"),
            ("rgba(1,2,3,1)", "rgb(1, 2, 3)"),
            ("rgb(1.5,2.4,3.6)", "rgb(2, 2, 4)"),
            ("rgb(10%,20%,30%)", "rgb(26, 51, 77)"),
            ("rgb(300,-2,3)", "rgb(255, 0, 3)"),
            ("rgba(1,2,3,.333333)", "rgba(1, 2, 3, 0.333)"),
            ("rgba(1,2,3,0.123456789)", "rgba(1, 2, 3, 0.12)"),
            ("rgba(1,2,3,50%)", "rgba(1, 2, 3, 0.5)"),
            ("rgb(1 2 3)", "rgb(1, 2, 3)"),
            ("rgb(1 2 3 / 0.5)", "rgba(1, 2, 3, 0.5)"),
            ("hsl(240, 100%, 76.2745098039%)", "rgb(134, 134, 255)"),
            ("hsl(60,100%,50%)", "rgb(255, 255, 0)"),
            ("hsla(60,100%,50%,0.3)", "rgba(255, 255, 0, 0.3)"),
            ("hsl(60 100% 50%)", "rgb(255, 255, 0)"),
            ("hsl(0, 0%, 83.5294117647%)", "rgb(213, 213, 213)"),
            ("hsl(120deg, 50%, 50%)", "rgb(64, 191, 64)"),
            ("hsl(-120, 100%, 50%)", "rgb(0, 0, 255)"),
            ("hsl(240 100 76.27)", "rgb(134, 134, 255)"),
            ("hsl(200, 50%, 33.3%)", "rgb(42, 99, 127)"),
            ("hwb(120 0% 0%)", "rgb(0, 255, 0)"),
            ("rgba(0,0,0,0)", "rgba(0, 0, 0, 0)"),
            ("rgb(127.5, 0, 0)", "rgb(128, 0, 0)"),
            ("rgb(0.4,0.5,0.6)", "rgb(0, 1, 1)"),
            ("rgba(1,2,3,0.0039)", "rgba(1, 2, 3, 0.004)"),
            ("rgba(1,2,3,0.001)", "rgba(1, 2, 3, 0)"),
            ("rgb(1e2, 0, 0)", "rgb(100, 0, 0)"),
            ("rgb(-0.4, 0, 0)", "rgb(0, 0, 0)"),
        ] {
            assert_eq!(colour(value).as_deref(), Ok(chromium), "{value}");
        }
    }
}
