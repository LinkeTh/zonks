//! `zonks`: the command line of the native Mermaid renderer. It only loads
//! inputs into [`zonks::Options`] and
//! writes the output; rendering is the library's.
mod args;
mod io;
#[cfg(feature = "png")]
mod png;
mod render;

use clap::Parser;

fn main() {
    let cli = args::Cli::parse();
    let result = match cli.command {
        args::Command::Render(args) => render::run(*args),
        args::Command::Detect { input } => render::detect(&input),
    };
    if let Err(error) = result {
        eprintln!("error: {error:#}");
        std::process::exit(1);
    }
}
