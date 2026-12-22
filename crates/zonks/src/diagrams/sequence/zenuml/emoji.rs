//! ZenUML's emoji shortcodes (`[rocket]`), as `@zenuml/core` 4.17.0 draws
//! them (Mermaid 13's `diagram-zenuml/src/emoji.ts`): its built-in table.

/// The shortcodes and their glyphs.
const EMOJI: &[(&str, &str)] = &[
    ("check", "✅"),
    ("x", "❌"),
    ("warning", "⚠️"),
    ("exclamation", "❗"),
    ("question", "❓"),
    ("bulb", "💡"),
    ("eyes", "👀"),
    ("rocket", "🚀"),
    ("fire", "🔥"),
    ("zap", "⚡"),
    ("boom", "💥"),
    ("sparkles", "✨"),
    ("tada", "🎉"),
    ("confetti_ball", "🎊"),
    ("lock", "🔒"),
    ("unlock", "🔓"),
    ("key", "🔑"),
    ("gear", "⚙️"),
    ("hammer", "🔨"),
    ("wrench", "🔧"),
    ("package", "📦"),
    ("email", "📧"),
    ("link", "🔗"),
    ("clipboard", "📋"),
    ("bookmark", "🔖"),
    ("speech_balloon", "💬"),
    ("thought_balloon", "💭"),
    ("bell", "🔔"),
    ("megaphone", "📣"),
    ("cloud", "☁️"),
    ("sun", "☀️"),
    ("star", "⭐"),
    ("globe", "🌐"),
    ("arrow_right", "➡️"),
    ("arrow_left", "⬅️"),
    ("arrow_up", "⬆️"),
    ("arrow_down", "⬇️"),
    ("wave", "👋"),
    ("thumbsup", "👍"),
    ("thumbsdown", "👎"),
    ("computer", "💻"),
    ("iphone", "📱"),
    ("robot", "🤖"),
    ("bug", "🐛"),
    ("database", "🗄️"),
    ("server", "🖥️"),
    ("api", "🔌"),
    ("gateway", "🚪"),
    ("queue", "📬"),
    ("cache", "⚡"),
    ("service", "⚙️"),
    ("processor", "🔄"),
    ("store", "🏪"),
    ("worker", "👷"),
    ("container", "📦"),
    ("network", "🌐"),
    ("chart", "📊"),
    ("chart_with_upwards_trend", "📈"),
    ("chart_with_downwards_trend", "📉"),
    ("inbox_tray", "📥"),
    ("outbox_tray", "📤"),
    ("file_folder", "📁"),
    ("hourglass", "⏳"),
    ("clock", "🕐"),
    ("stopwatch", "⏱️"),
    ("heavy_check_mark", "✔️"),
    ("heavy_multiplication_x", "✖️"),
    ("red", "🔴"),
    ("red_circle", "🔴"),
    ("green_circle", "🟢"),
    ("blue_circle", "🔵"),
    ("white_circle", "⚪"),
    ("black_circle", "⚫"),
    ("heart", "❤️"),
    ("shield", "🛡️"),
    ("coffee", "☕"),
    ("pizza", "🍕"),
    ("car", "🚗"),
    ("bus", "🚌"),
    ("airplane", "✈️"),
    ("ship", "🚢"),
    ("floppy_disk", "💾"),
    ("cd", "💿"),
    ("satellite", "🛰️"),
    ("factory", "🏭"),
    ("hospital", "🏥"),
    ("bank", "🏦"),
    ("construction", "🚧"),
    ("recycle", "♻️"),
    ("receipt", "🧾"),
    ("cart", "🛒"),
    ("cylinder", "🪨"),
    ("dollar", "💵"),
];

/// The glyph of a shortcode, or the shortcode itself when it is not known
/// (ZenUML draws it as text).
pub(super) fn glyph(name: &str) -> &str {
    EMOJI.iter().find(|(k, _)| *k == name).map_or(name, |(_, g)| g)
}

fn known(name: &str) -> Option<&'static str> {
    EMOJI.iter().find(|(k, _)| *k == name).map(|(_, g)| *g)
}

/// `text` with each `[name]` or `[a, b]` whose names include a known
/// shortcode (or a `:name:` one) replaced by the glyphs; other bracket
/// text stays as written (`resolveEmoji`). `red` alone is a text style,
/// not the emoji.
pub(super) fn resolve(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains('[') {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after.find([']', '[', '\n']).filter(|&i| i > 0 && after[i..].starts_with(']'));
        let Some(close) = close else {
            out.push('[');
            rest = after;
            continue;
        };
        let glyphs: String = after[..close]
            .split(',')
            .map(str::trim)
            .filter_map(|value| match value.strip_prefix(':').and_then(|v| v.strip_suffix(':')) {
                Some(name) if !name.is_empty() => Some(glyph(name)),
                _ if value != "red" => known(value),
                _ => None,
            })
            .collect();
        if glyphs.is_empty() {
            out.push_str(&rest[open..open + close + 2]);
        } else {
            out.push_str(&glyphs);
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out.into()
}

/// A `[name]` shortcode at the start of `rest` that a name follows (spaces
/// and tabs between): the bytes it and the blanks take, and its name.
pub(super) fn shortcode(rest: &str) -> Option<(usize, &str)> {
    let inner = rest.strip_prefix('[')?;
    let close = inner.find([']', '[', '\n', '\r']).filter(|&i| i > 0 && inner[i..].starts_with(']'))?;
    let after = &inner[close + 1..];
    let blanks = after.len() - after.trim_start_matches([' ', '\t']).len();
    let next = after[blanks..].chars().next()?;
    (next.is_alphabetic() || next == '_' || next == '"').then(|| (close + 2 + blanks, inner[..close].trim()))
}
