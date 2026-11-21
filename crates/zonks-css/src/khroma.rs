//! Port of the khroma 2.1.0 color functions Mermaid's themes use: parsing
//! (hex, rgb/rgba, hsl/hsla, CSS keywords), lazily converted RGB/HSL channels
//! and stringification, with JavaScript number semantics.
use zonks_num::math::round as js_round;
use zonks_num::number::to_string as number;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    All,
    Rgb,
    Hsl,
}

/// `Channels`: parsed color data; unset channels are derived on demand.
#[derive(Clone)]
pub(crate) struct Channels {
    r: Option<f64>,
    g: Option<f64>,
    b: Option<f64>,
    h: Option<f64>,
    s: Option<f64>,
    l: Option<f64>,
    a: f64,
    kind: Kind,
    changed: bool,
    /// The original color string, returned while unchanged.
    color: Option<String>,
}

const NAN: f64 = f64::NAN;

/// `_.lang.round`.
fn round10(x: f64) -> f64 {
    js_round(x * 10000000000.0) / 10000000000.0
}

fn clamp(channel: char, value: f64) -> f64 {
    // khroma's comparisons; `f64::clamp` keeps NaN as they do.
    match channel {
        'r' | 'g' | 'b' => value.clamp(0.0, 255.0),
        'h' => value % 360.0,
        's' | 'l' => value.clamp(0.0, 100.0),
        _ => value.clamp(0.0, 1.0),
    }
}

fn hue2rgb(p: f64, q: f64, mut t: f64) -> f64 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        return p + (q - p) * 6.0 * t;
    }
    if t < 1.0 / 2.0 {
        return q;
    }
    if t < 2.0 / 3.0 {
        return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
    }
    p
}

fn hsl2rgb(h: f64, s: f64, l: f64, channel: char) -> f64 {
    // `if (!s)`: 0 and NaN are falsy.
    if s == 0.0 || s.is_nan() {
        return l * 2.55;
    }
    let (h, s, l) = (h / 360.0, s / 100.0, l / 100.0);
    let q = if l < 0.5 { l * (1.0 + s) } else { (l + s) - (l * s) };
    let p = 2.0 * l - q;
    match channel {
        'r' => hue2rgb(p, q, h + 1.0 / 3.0) * 255.0,
        'g' => hue2rgb(p, q, h) * 255.0,
        _ => hue2rgb(p, q, h - 1.0 / 3.0) * 255.0,
    }
}

fn rgb2hsl(r: f64, g: f64, b: f64, channel: char) -> f64 {
    let (r, g, b) = (r / 255.0, g / 255.0, b / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if channel == 'l' {
        return l * 100.0;
    }
    if max == min {
        return 0.0;
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    if channel == 's' {
        return s * 100.0;
    }
    if max == r {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) * 60.0
    } else if max == g {
        ((b - r) / d + 2.0) * 60.0
    } else if max == b {
        ((r - g) / d + 4.0) * 60.0
    } else {
        -1.0
    }
}

fn or_nan(v: Option<f64>) -> f64 {
    v.unwrap_or(NAN)
}

impl Channels {
    fn rgb(r: f64, g: f64, b: f64, a: f64, color: Option<String>) -> Self {
        Self {
            r: Some(r),
            g: Some(g),
            b: Some(b),
            h: None,
            s: None,
            l: None,
            a,
            kind: Kind::All,
            changed: false,
            color,
        }
    }
    fn ensure_hsl(&mut self) {
        let (r, g, b) = (or_nan(self.r), or_nan(self.g), or_nan(self.b));
        if self.h.is_none() {
            self.h = Some(rgb2hsl(r, g, b, 'h'));
        }
        if self.s.is_none() {
            self.s = Some(rgb2hsl(r, g, b, 's'));
        }
        if self.l.is_none() {
            self.l = Some(rgb2hsl(r, g, b, 'l'));
        }
    }
    fn ensure_rgb(&mut self) {
        let (h, s, l) = (or_nan(self.h), or_nan(self.s), or_nan(self.l));
        if self.r.is_none() {
            self.r = Some(hsl2rgb(h, s, l, 'r'));
        }
        if self.g.is_none() {
            self.g = Some(hsl2rgb(h, s, l, 'g'));
        }
        if self.b.is_none() {
            self.b = Some(hsl2rgb(h, s, l, 'b'));
        }
    }
    /// The channel getters.
    pub fn get(&mut self, channel: char) -> f64 {
        match channel {
            'r' | 'g' | 'b' => {
                let value = match channel {
                    'r' => self.r,
                    'g' => self.g,
                    _ => self.b,
                };
                if self.kind != Kind::Hsl
                    && let Some(v) = value
                {
                    return v;
                }
                self.ensure_hsl();
                hsl2rgb(or_nan(self.h), or_nan(self.s), or_nan(self.l), channel)
            }
            'h' | 's' | 'l' => {
                let value = match channel {
                    'h' => self.h,
                    's' => self.s,
                    _ => self.l,
                };
                if self.kind != Kind::Rgb
                    && let Some(v) = value
                {
                    return v;
                }
                self.ensure_rgb();
                rgb2hsl(or_nan(self.r), or_nan(self.g), or_nan(self.b), channel)
            }
            _ => self.a,
        }
    }
    /// The channel setters.
    pub fn set(&mut self, channel: char, value: f64) -> Result<(), String> {
        let kind = match channel {
            'r' | 'g' | 'b' => Some(Kind::Rgb),
            'h' | 's' | 'l' => Some(Kind::Hsl),
            _ => None,
        };
        if let Some(kind) = kind {
            if self.kind != Kind::All && self.kind != kind {
                return Err("Cannot change both RGB and HSL channels at the same time".into());
            }
            self.kind = kind;
        }
        self.changed = true;
        match channel {
            'r' => self.r = Some(value),
            'g' => self.g = Some(value),
            'b' => self.b = Some(value),
            'h' => self.h = Some(value),
            's' => self.s = Some(value),
            'l' => self.l = Some(value),
            _ => self.a = value,
        }
        Ok(())
    }
}

/// `parseFloat` of a validated numeric literal.
fn float(text: &str) -> f64 {
    text.parse().unwrap_or(NAN)
}

/// `-?(?:\d+(?:\.\d+)?|(?:\.\d+))(?:e<exp>\d+)?` at the start of `s`;
/// returns the literal length.
fn numeric_literal(s: &str, signed_exponent: bool) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    if b.first() == Some(&b'-') {
        i += 1;
    }
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let int = digits(i);
    i += int;
    if b.get(i) == Some(&b'.') && digits(i + 1) > 0 {
        i += 1 + digits(i + 1);
    } else if int == 0 {
        return None;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if signed_exponent && b.get(j) == Some(&b'-') {
            j += 1;
        }
        let exponent = digits(j);
        if exponent > 0 {
            i = j + exponent;
        }
    }
    Some(i)
}

/// `\s*?(?:,|\s)\s*?` between two components.
fn separator(s: &str) -> Option<&str> {
    let trimmed = s.trim_start();
    if let Some(rest) = trimmed.strip_prefix(',') {
        Some(rest.trim_start())
    } else if trimmed.len() < s.len() {
        Some(trimmed)
    } else {
        None
    }
}

/// One component: number, optional unit/percent; returns (number, suffix, rest).
fn component<'a>(s: &'a str, signed_exponent: bool, units: &[&str]) -> Option<(&'a str, &'a str, &'a str)> {
    let len = numeric_literal(s, signed_exponent)?;
    let (number, rest) = s.split_at(len);
    let lower = rest.to_ascii_lowercase();
    let unit = units.iter().find(|u| lower.starts_with(**u)).map_or(0, |u| u.len());
    Some((number, &rest[..unit], &rest[unit..]))
}

fn parse_rgb(color: &str) -> Option<Channels> {
    let lower = color.to_ascii_lowercase();
    let body = lower.strip_prefix("rgba(").or_else(|| lower.strip_prefix("rgb("))?;
    let offset = color.len() - body.len();
    let s = color[offset..].trim_start();
    let (r, rp, s) = component(s, false, &["%"])?;
    let s = separator(s)?;
    let (g, gp, s) = component(s, false, &["%"])?;
    let s = separator(s)?;
    let (b, bp, mut s) = component(s, false, &["%"])?;
    let mut alpha = None;
    let trimmed = s.trim_start();
    if let Some(rest) = trimmed.strip_prefix(',').or_else(|| trimmed.strip_prefix('/')) {
        let rest = rest.trim_start();
        let rest = rest.strip_prefix('+').unwrap_or(rest);
        let (a, ap, rest) = component(rest, false, &["%"])?;
        alpha = Some((a, ap));
        s = rest;
    }
    if s.trim_start() != ")" {
        return None;
    }
    let channel = |v: &str, percent: &str, c: char| clamp(c, if percent.is_empty() { float(v) } else { float(v) * 2.55 });
    let a = alpha.map_or(1.0, |(a, p)| clamp('a', if p.is_empty() { float(a) } else { float(a) / 100.0 }));
    Some(Channels::rgb(
        channel(r, rp, 'r'),
        channel(g, gp, 'g'),
        channel(b, bp, 'b'),
        a,
        Some(color.to_string()),
    ))
}

fn parse_hsl(color: &str) -> Option<Channels> {
    let lower = color.to_ascii_lowercase();
    let body = lower.strip_prefix("hsla(").or_else(|| lower.strip_prefix("hsl("))?;
    let offset = color.len() - body.len();
    let s = color[offset..].trim_start();
    let (h, unit, s) = component(s, true, &["deg", "grad", "rad", "turn"])?;
    let s = separator(s)?;
    let (sat, sp, s) = component(s, true, &["%"])?;
    let s = separator(s)?;
    let (light, lp, mut s) = component(s, true, &["%"])?;
    if sp.is_empty() || lp.is_empty() {
        return None;
    }
    let mut alpha = None;
    let trimmed = s.trim_start();
    if let Some(rest) = trimmed.strip_prefix(',').or_else(|| trimmed.strip_prefix('/')) {
        let rest = rest.trim_start();
        let rest = rest.strip_prefix('+').unwrap_or(rest);
        let (a, ap, rest) = component(rest, true, &["%"])?;
        alpha = Some((a, ap));
        s = rest;
    }
    if s.trim_start() != ")" {
        return None;
    }
    let hue = match unit.to_ascii_lowercase().as_str() {
        "grad" => clamp('h', float(h) * 0.9),
        "rad" => clamp('h', float(h) * 180.0 / std::f64::consts::PI),
        "turn" => clamp('h', float(h) * 360.0),
        _ => clamp('h', float(h)),
    };
    Some(Channels {
        r: None,
        g: None,
        b: None,
        h: Some(hue),
        s: Some(clamp('s', float(sat))),
        l: Some(clamp('l', float(light))),
        a: alpha.map_or(1.0, |(a, p)| clamp('a', if p.is_empty() { float(a) } else { float(a) / 100.0 })),
        kind: Kind::All,
        changed: false,
        color: Some(color.to_string()),
    })
}

fn parse_hex(color: &str) -> Option<Channels> {
    let hex = color.strip_prefix('#')?;
    let len = hex.len();
    if !(len == 3 || len == 4 || len == 6 || len == 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let dec = u64::from_str_radix(hex, 16).ok()?;
    let has_alpha = len % 4 == 0;
    let full = len > 4;
    let (multiplier, bits, mask) = if full { (1.0, 8, 255) } else { (17.0, 4, 15) };
    let offset: i64 = if has_alpha { 0 } else { -1 };
    let part = |k: i64| (((dec >> (bits * (offset + k))) & mask) as f64) * multiplier;
    Some(Channels::rgb(
        part(3),
        part(2),
        part(1),
        if has_alpha { ((dec & mask) as f64) * multiplier / 255.0 } else { 1.0 },
        Some(color.to_string()),
    ))
}

fn parse_keyword(color: &str) -> Option<Channels> {
    let lower = color.to_ascii_lowercase();
    KEYWORDS.iter().find(|(name, _)| *name == lower).and_then(|(_, hex)| parse_hex(hex))
}

/// `channel(color, name)`: one rounded channel of a parsed color.
pub fn channel(color: &str, name: &str) -> Result<f64, String> {
    let channel = match name {
        "r" | "g" | "b" | "h" | "s" | "l" | "a" => name.chars().next().unwrap_or('a'),
        other => return Err(format!("unsupported khroma channel {other}")),
    };
    Ok(round10(parse(color)?.get(channel)))
}

/// `Color.parse`.
pub(crate) fn parse(color: &str) -> Result<Channels, String> {
    parse_hex(color)
        .or_else(|| matches!(color.as_bytes().first(), Some(b'r' | b'R')).then(|| parse_rgb(color)).flatten())
        .or_else(|| matches!(color.as_bytes().first(), Some(b'h' | b'H')).then(|| parse_hsl(color)).flatten())
        .or_else(|| parse_keyword(color))
        .ok_or_else(|| format!("Unsupported color format: \"{color}\""))
}

fn dec2hex(value: f64) -> String {
    let v = js_round(value);
    if (0.0..=255.0).contains(&v) {
        format!("{:02x}", v as u32)
    } else {
        "undefined".into()
    }
}

fn is_integer(v: f64) -> bool {
    v.is_finite() && v.fract() == 0.0
}

/// `Color.stringify`.
pub(crate) fn stringify(mut ch: Channels) -> String {
    if !ch.changed
        && let Some(color) = &ch.color
    {
        return color.clone();
    }
    if ch.kind == Kind::Hsl || ch.r.is_none() {
        let (h, s, l, a) = (ch.get('h'), ch.get('s'), ch.get('l'), ch.a);
        return if a < 1.0 {
            format!(
                "hsla({}, {}%, {}%, {})",
                number(round10(h)),
                number(round10(s)),
                number(round10(l)),
                number(a)
            )
        } else {
            format!("hsl({}, {}%, {}%)", number(round10(h)), number(round10(s)), number(round10(l)))
        };
    }
    let (r, g, b, a) = (ch.get('r'), ch.get('g'), ch.get('b'), ch.a);
    if a < 1.0 || !is_integer(r) || !is_integer(g) || !is_integer(b) {
        if a < 1.0 {
            format!(
                "rgba({}, {}, {}, {})",
                number(round10(r)),
                number(round10(g)),
                number(round10(b)),
                number(round10(a))
            )
        } else {
            format!("rgb({}, {}, {})", number(round10(r)), number(round10(g)), number(round10(b)))
        }
    } else if a < 1.0 {
        format!("#{}{}{}{}", dec2hex(r), dec2hex(g), dec2hex(b), dec2hex(a * 255.0))
    } else {
        format!("#{}{}{}", dec2hex(r), dec2hex(g), dec2hex(b))
    }
}

/// `change(color, channels)`.
fn change(color: &str, changes: &[(char, f64)]) -> Result<String, String> {
    let mut ch = parse(color)?;
    for &(channel, value) in changes {
        ch.set(channel, clamp(channel, value))?;
    }
    Ok(stringify(ch))
}

/// `adjust(color, channels)`; zero (falsy) amounts are skipped.
pub fn adjust(color: &str, channels: &[(char, f64)]) -> Result<String, String> {
    let mut ch = parse(color)?;
    let changes: Vec<(char, f64)> = channels
        .iter()
        .filter(|(_, amount)| *amount != 0.0 && !amount.is_nan())
        .map(|&(c, amount)| (c, ch.get(c) + amount))
        .collect();
    change(color, &changes)
}

fn adjust_channel(color: &str, channel: char, amount: f64) -> Result<String, String> {
    let mut ch = parse(color)?;
    let current = ch.get(channel);
    let next = clamp(channel, current + amount);
    if current != next {
        ch.set(channel, next)?;
    }
    Ok(stringify(ch))
}

pub fn lighten(color: &str, amount: f64) -> Result<String, String> {
    adjust_channel(color, 'l', amount)
}

pub fn darken(color: &str, amount: f64) -> Result<String, String> {
    adjust_channel(color, 'l', -amount)
}

/// `transparentize(color, amount)`: the alpha channel lowered by `amount`.
pub fn transparentize(color: &str, amount: f64) -> Result<String, String> {
    adjust_channel(color, 'a', -amount)
}

/// `rgba(r, g, b, a)` from numbers.
pub fn rgba_numbers(r: f64, g: f64, b: f64, a: f64) -> String {
    stringify(Channels::rgb(clamp('r', r), clamp('g', g), clamp('b', b), clamp('a', a), None))
}

/// `rgba(color, alpha)`.
pub fn rgba(color: &str, alpha: f64) -> Result<String, String> {
    change(color, &[('a', alpha)])
}

fn mix(mut c1: Channels, color2: &str, weight: f64) -> Result<String, String> {
    let (r1, g1, b1, a1) = (c1.get('r'), c1.get('g'), c1.get('b'), c1.a);
    let mut c2 = parse(color2)?;
    let (r2, g2, b2, a2) = (c2.get('r'), c2.get('g'), c2.get('b'), c2.a);
    let scale = weight / 100.0;
    let normalized = scale * 2.0 - 1.0;
    let delta = a1 - a2;
    let combined = if normalized * delta == -1.0 {
        normalized
    } else {
        (normalized + delta) / (1.0 + normalized * delta)
    };
    let w1 = (combined + 1.0) / 2.0;
    let w2 = 1.0 - w1;
    Ok(rgba_numbers(
        r1 * w1 + r2 * w2,
        g1 * w1 + g2 * w2,
        b1 * w1 + b2 * w2,
        a1 * scale + a2 * (1.0 - scale),
    ))
}

/// `invert(color, weight = 100)`.
pub fn invert(color: &str, weight: f64) -> Result<String, String> {
    let mut inverse = parse(color)?;
    let (r, g, b) = (inverse.get('r'), inverse.get('g'), inverse.get('b'));
    inverse.set('r', 255.0 - r)?;
    inverse.set('g', 255.0 - g)?;
    inverse.set('b', 255.0 - b)?;
    mix(inverse, color, weight)
}

fn to_linear(c: f64) -> f64 {
    let n = c / 255.0;
    if c > 0.03928 {
        zonks_num::math::pow((n + 0.055) / 1.055, 2.4)
    } else {
        n / 12.92
    }
}

/// `isDark(color)`: luminance below 0.5.
pub fn is_dark(color: &str) -> Result<bool, String> {
    let mut ch = parse(color)?;
    let (r, g, b) = (ch.get('r'), ch.get('g'), ch.get('b'));
    let luminance = round10(0.2126 * to_linear(r) + 0.7152 * to_linear(g) + 0.0722 * to_linear(b));
    Ok(luminance < 0.5)
}

/// khroma's CSS color keywords.
const KEYWORDS: &[(&str, &str)] = &[
    ("aliceblue", "#f0f8ff"),
    ("antiquewhite", "#faebd7"),
    ("aqua", "#00ffff"),
    ("aquamarine", "#7fffd4"),
    ("azure", "#f0ffff"),
    ("beige", "#f5f5dc"),
    ("bisque", "#ffe4c4"),
    ("black", "#000000"),
    ("blanchedalmond", "#ffebcd"),
    ("blue", "#0000ff"),
    ("blueviolet", "#8a2be2"),
    ("brown", "#a52a2a"),
    ("burlywood", "#deb887"),
    ("cadetblue", "#5f9ea0"),
    ("chartreuse", "#7fff00"),
    ("chocolate", "#d2691e"),
    ("coral", "#ff7f50"),
    ("cornflowerblue", "#6495ed"),
    ("cornsilk", "#fff8dc"),
    ("crimson", "#dc143c"),
    ("cyanaqua", "#00ffff"),
    ("darkblue", "#00008b"),
    ("darkcyan", "#008b8b"),
    ("darkgoldenrod", "#b8860b"),
    ("darkgray", "#a9a9a9"),
    ("darkgreen", "#006400"),
    ("darkgrey", "#a9a9a9"),
    ("darkkhaki", "#bdb76b"),
    ("darkmagenta", "#8b008b"),
    ("darkolivegreen", "#556b2f"),
    ("darkorange", "#ff8c00"),
    ("darkorchid", "#9932cc"),
    ("darkred", "#8b0000"),
    ("darksalmon", "#e9967a"),
    ("darkseagreen", "#8fbc8f"),
    ("darkslateblue", "#483d8b"),
    ("darkslategray", "#2f4f4f"),
    ("darkslategrey", "#2f4f4f"),
    ("darkturquoise", "#00ced1"),
    ("darkviolet", "#9400d3"),
    ("deeppink", "#ff1493"),
    ("deepskyblue", "#00bfff"),
    ("dimgray", "#696969"),
    ("dimgrey", "#696969"),
    ("dodgerblue", "#1e90ff"),
    ("firebrick", "#b22222"),
    ("floralwhite", "#fffaf0"),
    ("forestgreen", "#228b22"),
    ("fuchsia", "#ff00ff"),
    ("gainsboro", "#dcdcdc"),
    ("ghostwhite", "#f8f8ff"),
    ("gold", "#ffd700"),
    ("goldenrod", "#daa520"),
    ("gray", "#808080"),
    ("green", "#008000"),
    ("greenyellow", "#adff2f"),
    ("grey", "#808080"),
    ("honeydew", "#f0fff0"),
    ("hotpink", "#ff69b4"),
    ("indianred", "#cd5c5c"),
    ("indigo", "#4b0082"),
    ("ivory", "#fffff0"),
    ("khaki", "#f0e68c"),
    ("lavender", "#e6e6fa"),
    ("lavenderblush", "#fff0f5"),
    ("lawngreen", "#7cfc00"),
    ("lemonchiffon", "#fffacd"),
    ("lightblue", "#add8e6"),
    ("lightcoral", "#f08080"),
    ("lightcyan", "#e0ffff"),
    ("lightgoldenrodyellow", "#fafad2"),
    ("lightgray", "#d3d3d3"),
    ("lightgreen", "#90ee90"),
    ("lightgrey", "#d3d3d3"),
    ("lightpink", "#ffb6c1"),
    ("lightsalmon", "#ffa07a"),
    ("lightseagreen", "#20b2aa"),
    ("lightskyblue", "#87cefa"),
    ("lightslategray", "#778899"),
    ("lightslategrey", "#778899"),
    ("lightsteelblue", "#b0c4de"),
    ("lightyellow", "#ffffe0"),
    ("lime", "#00ff00"),
    ("limegreen", "#32cd32"),
    ("linen", "#faf0e6"),
    ("magenta", "#ff00ff"),
    ("maroon", "#800000"),
    ("mediumaquamarine", "#66cdaa"),
    ("mediumblue", "#0000cd"),
    ("mediumorchid", "#ba55d3"),
    ("mediumpurple", "#9370db"),
    ("mediumseagreen", "#3cb371"),
    ("mediumslateblue", "#7b68ee"),
    ("mediumspringgreen", "#00fa9a"),
    ("mediumturquoise", "#48d1cc"),
    ("mediumvioletred", "#c71585"),
    ("midnightblue", "#191970"),
    ("mintcream", "#f5fffa"),
    ("mistyrose", "#ffe4e1"),
    ("moccasin", "#ffe4b5"),
    ("navajowhite", "#ffdead"),
    ("navy", "#000080"),
    ("oldlace", "#fdf5e6"),
    ("olive", "#808000"),
    ("olivedrab", "#6b8e23"),
    ("orange", "#ffa500"),
    ("orangered", "#ff4500"),
    ("orchid", "#da70d6"),
    ("palegoldenrod", "#eee8aa"),
    ("palegreen", "#98fb98"),
    ("paleturquoise", "#afeeee"),
    ("palevioletred", "#db7093"),
    ("papayawhip", "#ffefd5"),
    ("peachpuff", "#ffdab9"),
    ("peru", "#cd853f"),
    ("pink", "#ffc0cb"),
    ("plum", "#dda0dd"),
    ("powderblue", "#b0e0e6"),
    ("purple", "#800080"),
    ("rebeccapurple", "#663399"),
    ("red", "#ff0000"),
    ("rosybrown", "#bc8f8f"),
    ("royalblue", "#4169e1"),
    ("saddlebrown", "#8b4513"),
    ("salmon", "#fa8072"),
    ("sandybrown", "#f4a460"),
    ("seagreen", "#2e8b57"),
    ("seashell", "#fff5ee"),
    ("sienna", "#a0522d"),
    ("silver", "#c0c0c0"),
    ("skyblue", "#87ceeb"),
    ("slateblue", "#6a5acd"),
    ("slategray", "#708090"),
    ("slategrey", "#708090"),
    ("snow", "#fffafa"),
    ("springgreen", "#00ff7f"),
    ("tan", "#d2b48c"),
    ("teal", "#008080"),
    ("thistle", "#d8bfd8"),
    ("transparent", "#00000000"),
    ("turquoise", "#40e0d0"),
    ("violet", "#ee82ee"),
    ("wheat", "#f5deb3"),
    ("white", "#ffffff"),
    ("whitesmoke", "#f5f5f5"),
    ("yellow", "#ffff00"),
    ("yellowgreen", "#9acd32"),
];

#[cfg(test)]
mod tests;
