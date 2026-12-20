use super::preprocess::preprocess;
use super::*;

mod deep_parse;
mod errors;
mod families;
mod html_labels;
mod label_icons;
mod links;
mod placeholders;
mod session;
mod split_styles;

/// A render's outcome as optional fields, for compact assertions.
struct Outcome {
    svg: Option<String>,
    error: Option<RenderError>,
}

trait Render {
    fn outcome(&mut self, source: &str, render_id: &str) -> Outcome;
}

impl Render for EngineSession {
    fn outcome(&mut self, source: &str, render_id: &str) -> Outcome {
        match self.render_svg(source, render_id) {
            Ok(svg) => Outcome { svg: Some(svg), error: None },
            Err(error) => Outcome {
                svg: None,
                error: Some(error),
            },
        }
    }
}
