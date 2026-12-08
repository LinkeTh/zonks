//! Prepare the WebAssembly package and desktop font assets, and generate the look tables.
mod looks;
mod wasm;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

fn repo() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_owned()
}

#[derive(Parser)]
#[command(name = "cargo xtask", bin_name = "cargo xtask", about = "zonks developer tasks")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// The WebAssembly package.
    #[command(subcommand)]
    Wasm(wasm::Action),
    /// Generate the engine's look tables from `crates/zonks/assets/looks`.
    Looks(looks::Action),
}

fn execute() -> Result<i32> {
    match Cli::parse().command {
        Command::Wasm(action) => wasm::execute(&action),
        Command::Looks(action) => looks::execute(&action),
    }
}

fn main() {
    match execute() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("build error: {e:#}");
            std::process::exit(2)
        }
    }
}
