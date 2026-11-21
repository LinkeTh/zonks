//! The engine's side of preprocessing: Mermaid's `preprocessDiagram`
//! (`config::preprocess_diagram`, the one reading of a source's front matter
//! and directives) with the engine's limits, and the text detection and
//! dispatch read from its result.
use crate::config::Preprocessed;

use super::MAX_SOURCE_BYTES;

/// Mermaid's preprocessing of `source`. Beyond Mermaid, a source over
/// 1 MiB fails, and so does one whose text still begins with `---`: front
/// matter Mermaid's matcher did not recognize (Mermaid's detection reports
/// it as an invalid diagram).
pub(crate) fn preprocess(source: &str) -> Result<Preprocessed, String> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err("source exceeds 1 MiB".into());
    }
    let code = crate::config::preprocess_diagram(source)?;
    if code.detected == Some("---") {
        return Err(if unterminated(&code.normalized) {
            format!("unterminated YAML frontmatter: {UNRECOGNIZED_FRONT_MATTER}")
        } else {
            UNRECOGNIZED_FRONT_MATTER.into()
        });
    }
    Ok(code)
}

/// Whether `text` opens with a `---` line that no later `---` line closes.
fn unterminated(text: &str) -> bool {
    let mut lines = text.lines();
    lines.next().is_some_and(|first| first.trim() == "---") && lines.all(|l| l.trim() != "---")
}

/// The failure of a diagram text that begins with `---`.
const UNRECOGNIZED_FRONT_MATTER: &str = "frontmatter not recognized: the diagram begins with \
     `---` (front matter opens on the first line and closes with a `---` line at the opening's \
     indentation)";

/// The diagram text after preprocessing as detection and dispatch read it:
/// the cleaned code without the comment lines Mermaid's cleanup keeps (a
/// bare `%%`), from its first non-blank character.
pub(crate) fn body(code: &Preprocessed) -> String {
    let text = code
        .cleaned
        .split_inclusive('\n')
        .filter(|line| !line.trim_start().starts_with("%%"))
        .collect::<String>();
    text.trim_start().to_owned()
}

/// The first word of a preprocessed diagram `body`.
pub(crate) fn head(body: &str) -> &str {
    body.split(|c: char| c.is_whitespace() || c == ';').next().unwrap_or("")
}

/// The diagram keyword after preprocessing has removed front matter,
/// directives and comments.
pub(crate) fn diagram_head(code: &Preprocessed) -> String {
    head(&body(code)).to_owned()
}
