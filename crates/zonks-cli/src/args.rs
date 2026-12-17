//! The command line: `zonks render` and `zonks detect`.
use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "zonks",
    version,
    about = "Render Mermaid diagrams to SVG or PNG, natively (no browser, no JavaScript)",
    long_about = "Render Mermaid diagrams to SVG or PNG, natively (no browser, no JavaScript).\n\n\
        Inputs follow Mermaid's syntax; what the engine does not implement falls back\n\
        where it can and fails explicitly otherwise.\n\
        Set SOURCE_DATE_EPOCH (seconds; empty: unset) to pin the clock that date-relative output reads\n\
        (gantt's today marker)."
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Subcommand, Debug)]
pub(crate) enum Command {
    /// Render a diagram to SVG (or PNG).
    Render(Box<Render>),
    /// Print a diagram's type (Mermaid's diagram id, e.g. `flowchart-v2`) without rendering it.
    Detect {
        /// Mermaid source file; `-` reads stdin.
        #[arg(value_name = "INPUT", default_value = "-")]
        input: String,
    },
}

#[derive(Args, Debug)]
pub(crate) struct Render {
    /// Mermaid source file; `-` reads stdin.
    #[arg(value_name = "INPUT", default_value = "-")]
    pub(crate) input: String,
    /// Output file; `-` writes stdout. Nothing is written when rendering fails.
    #[arg(short, long, value_name = "FILE", default_value = "-")]
    pub(crate) output: String,
    /// Output format; by default PNG for an output file ending in `.png`, else SVG.
    #[arg(short, long, value_enum)]
    pub(crate) format: Option<Format>,
    /// PNG pixels per SVG pixel (PNG output only).
    #[arg(long, value_name = "FACTOR", value_parser = scale)]
    pub(crate) scale: Option<f32>,
    /// Mermaid configuration as a JSON object (as `mermaid.initialize` takes it).
    #[arg(short, long, value_name = "FILE")]
    pub(crate) config: Option<PathBuf>,
    /// Theme name, e.g. `zonks`, `nord-dark`, `tokyo-night`, `default`, or `forest`. Overrides the configuration file's theme.
    #[arg(short, long, value_name = "NAME")]
    pub(crate) theme: Option<String>,
    /// Colour each container (subgraph, composite state, lane, …) from the native theme's palette (`containerColors: true`). Overrides the configuration file's setting.
    #[arg(long)]
    pub(crate) container_colors: bool,
    /// Background colour (CSS: a colour name, `#` hex, `rgb()`/`hsl()`); defaults to the native theme canvas or transparent for other themes.
    #[arg(short, long, value_name = "COLOR")]
    pub(crate) background: Option<String>,
    /// Font file (TrueType/OpenType); repeatable. Replaces the bundled fonts.
    #[arg(long = "font", value_name = "FILE")]
    pub(crate) fonts: Vec<PathBuf>,
    /// Render id: the SVG's `id` and the prefix of its generated ids.
    #[arg(long, value_name = "ID", default_value = "mermaid")]
    pub(crate) id: String,
    /// Layout width in pixels where a diagram needs one (gantt charts: 1200, C4 wrapping: 1440).
    #[arg(long, value_name = "PX")]
    pub(crate) width: Option<f64>,
    /// Leave the fonts out of SVG output: by default it embeds the faces the text uses, subset to
    /// its characters, so viewers draw it as laid out. PNG output never embeds them.
    #[arg(long)]
    pub(crate) no_embed_fonts: bool,
    /// The default since 0.3 (before it, the switch that embedded whole font files); kept so
    /// scripts that pass it still run.
    #[arg(long, hide = true, conflicts_with = "no_embed_fonts")]
    pub(crate) embed_fonts: bool,
    /// Iconify JSON icon set, registered under NAME or else its `prefix`; repeatable. Font Awesome
    /// labels (`fa:fa-user`) draw from `fa7-solid`, `fa7-regular`, `fa7-brands` (or a pack named `fa`, …).
    #[arg(long = "icon-pack", value_name = "[NAME=]FILE")]
    pub(crate) icon_packs: Vec<String>,
    /// Work units a render may spend before it fails (`unlimited` lifts the limit) [default: 33554432, scaled up with `maxTextSize` above 50,000]
    #[arg(long, value_name = "N|unlimited", value_parser = work_budget)]
    pub(crate) work_budget: Option<zonks::engine::WorkBudget>,
}

/// The output format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Format {
    Svg,
    Png,
}

/// A `--scale` factor: above 0, at most 16.
fn scale(value: &str) -> Result<f32, String> {
    match value.parse::<f32>() {
        Ok(f) if f.is_finite() && f > 0.0 && f <= 16.0 => Ok(f),
        _ => Err(format!("expected a factor above 0 and at most 16: {value:?}")),
    }
}

/// A `--work-budget` value: units (not scaled with `maxTextSize`), or
/// `unlimited`.
fn work_budget(value: &str) -> Result<zonks::engine::WorkBudget, String> {
    use zonks::engine::WorkBudget;
    if value == "unlimited" {
        return Ok(WorkBudget::Unlimited);
    }
    value
        .parse()
        .map(WorkBudget::Units)
        .map_err(|_| format!("expected a whole number of units or `unlimited`: {value:?}"))
}

#[cfg(test)]
mod tests;
