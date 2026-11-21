//! Package the WebAssembly renderer and the desktop fonts.
//!
//! `build` compiles `zonks-wasm` for `wasm32-unknown-unknown` (profile
//! `wasm`), generates the JavaScript package with `wasm-bindgen --target web`
//! into `target/wasm-pkg` and optimises the module with binaryen's
//! `wasm-opt` (`--no-opt` skips it). The `wasm-bindgen` command must have the
//! version `Cargo.lock` pins. The module bundles no fonts unless asked
//! (`--bundled-fonts`, or `--noto` for the Noto fallbacks too); the
//! Liberation set and the Noto fallbacks are written next to it,
//! `target/wasm-pkg/fonts` (the files in fallback order as `fonts.json` lists
//! them, and their licenses), for hosts to pass in (`setFonts`). The
//! directory is the npm package `@zonks/wasm`: `package.json`, the Node entry
//! (`crates/zonks-wasm/npm`), the crate's README and the licenses.
//!
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The package directory, relative to the repository.
pub(crate) const PKG: &str = "target/wasm-pkg";
const MODULE: &str = "zonks_wasm_bg.wasm";
/// The size limit of the optimised module without bundled fonts: a build
/// above it fails.
const MAX_MODULE: u64 = 9 * 1_048_576;
/// The `wasm32-unknown-unknown` features rustc enables by default (`rustc
/// --print cfg --target wasm32-unknown-unknown`); `wasm-opt` may use them.
const FEATURES: [&str; 6] = [
    "--enable-bulk-memory",
    "--enable-multivalue",
    "--enable-mutable-globals",
    "--enable-nontrapping-float-to-int",
    "--enable-reference-types",
    "--enable-sign-ext",
];

#[derive(clap::Subcommand)]
pub(crate) enum Action {
    /// Prepare the desktop frontend font assets without compiling WebAssembly.
    DesktopFonts,
    /// Build the package into target/wasm-pkg.
    Build(BuildArgs),
}

#[derive(Debug, clap::Args)]
pub(crate) struct BuildArgs {
    /// Skip binaryen's wasm-opt.
    #[arg(long)]
    no_opt: bool,
    /// Bundle the Liberation fonts (`zonks/bundled-fonts`).
    #[arg(long, conflicts_with = "noto")]
    bundled_fonts: bool,
    /// Bundle the Liberation fonts and the Noto fallbacks (`zonks/noto`).
    #[arg(long)]
    noto: bool,
}

pub(crate) fn execute(action: &Action) -> Result<i32> {
    match action {
        Action::DesktopFonts => {
            let repo = crate::repo();
            write_fonts(&repo, &repo.join("target/desktop-assets/fonts"))?;
            Ok(0)
        }
        Action::Build(args) => build(args).map(|()| 0),
    }
}

fn build(args: &BuildArgs) -> Result<()> {
    let optimise = !args.no_opt;
    let features = if args.noto {
        Some("noto")
    } else if args.bundled_fonts {
        Some("bundled-fonts")
    } else {
        None
    };
    let repo = crate::repo();
    let pinned = pinned_bindgen(&repo)?;
    let found = output(Command::new("wasm-bindgen").arg("--version"))
        .context("wasm-bindgen is not installed (cargo install wasm-bindgen-cli --locked --version =<Cargo.lock's wasm-bindgen>)")?;
    ensure!(
        found.trim() == format!("wasm-bindgen {pinned}"),
        "`{}` does not match Cargo.lock's wasm-bindgen {pinned}: cargo install wasm-bindgen-cli --locked --version ={pinned}",
        found.trim()
    );
    let mut cargo = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cargo.current_dir(&repo).args([
        "build",
        "--locked",
        "-p",
        "zonks-wasm",
        "--lib",
        "--target",
        "wasm32-unknown-unknown",
        "--profile",
        "wasm",
    ]);
    if let Some(features) = features {
        cargo.args(["--features", features]);
    }
    run(&mut cargo)?;
    let pkg = repo.join(PKG);
    if pkg.exists() {
        std::fs::remove_dir_all(&pkg).with_context(|| pkg.display().to_string())?;
    }
    run(Command::new("wasm-bindgen")
        .args(["--target", "web", "--out-name", "zonks_wasm", "--out-dir"])
        .arg(&pkg)
        .arg(target_dir(&repo)?.join("wasm32-unknown-unknown/wasm/zonks_wasm.wasm")))?;
    let module = pkg.join(MODULE);
    let before = size(&module)?;
    if optimise {
        let optimised = pkg.join("zonks_wasm_bg.opt.wasm");
        run(Command::new("wasm-opt").arg("-Os").args(FEATURES).arg(&module).arg("-o").arg(&optimised))
            .context("wasm-opt (binaryen) failed or is not installed; --no-opt skips it")?;
        std::fs::rename(&optimised, &module)?;
    }
    let fonts = write_fonts(&repo, &pkg.join(FONTS))?;
    write_package(&repo, &pkg)?;
    println!(
        "{PKG}: {MODULE} {:.2} MiB{} ({}); {FONTS}/: {} files, {:.2} MiB",
        mib(size(&module)?),
        if optimise {
            format!(" (before wasm-opt {:.2} MiB)", mib(before))
        } else {
            String::new()
        },
        features.map_or("no bundled fonts".into(), |f| format!("feature {f}")),
        fonts.0,
        mib(fonts.1),
    );
    if optimise && features.is_none() {
        let size = size(&module)?;
        ensure!(
            size <= MAX_MODULE,
            "{MODULE} is {:.2} MiB, above the limit of {:.2} MiB (MAX_MODULE)",
            mib(size),
            mib(MAX_MODULE)
        );
    }
    Ok(())
}

/// The workspace's `cargo metadata` (without dependencies).
fn metadata(repo: &Path) -> Result<Value> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let metadata = output(
        Command::new(cargo)
            .current_dir(repo)
            .args(["metadata", "--format-version", "1", "--no-deps", "--locked"]),
    )?;
    serde_json::from_str(&metadata).context("cargo metadata")
}

/// Cargo's target directory (`CARGO_TARGET_DIR`, configuration or
/// `target`), as the build above used it.
fn target_dir(repo: &Path) -> Result<PathBuf> {
    metadata(repo)?["target_directory"]
        .as_str()
        .map(PathBuf::from)
        .context("cargo metadata has no target_directory")
}

/// The Node entry, the README, the license and the third-party notices (the
/// module embeds assets derived from Mermaid and its libraries) beside
/// `package.json`.
const PACKAGE_FILES: [(&str, &str); 5] = [
    ("crates/zonks-wasm/npm/node.js", "node.js"),
    ("crates/zonks-wasm/npm/node.d.ts", "node.d.ts"),
    ("crates/zonks-wasm/README.md", "README.md"),
    ("LICENSE", "LICENSE"),
    ("THIRD_PARTY_NOTICES.md", "THIRD_PARTY_NOTICES.md"),
];

/// Writes `package.json` and copies [`PACKAGE_FILES`] into `pkg`. Version,
/// description, license, repository and homepage are `zonks-wasm`'s (the
/// workspace's). ESM only: Node takes the Node entry (`init` reads the module
/// and fonts from the package), everything else the web glue.
fn write_package(repo: &Path, pkg: &Path) -> Result<()> {
    let metadata = metadata(repo)?;
    let krate = metadata["packages"]
        .as_array()
        .and_then(|packages| packages.iter().find(|p| p["name"] == "zonks-wasm"))
        .context("cargo metadata has no zonks-wasm")?;
    let field = |name: &str| krate[name].as_str().with_context(|| format!("zonks-wasm has no {name}"));
    for (from, to) in PACKAGE_FILES {
        std::fs::copy(repo.join(from), pkg.join(to)).with_context(|| from.to_owned())?;
    }
    // A template, not `json!`: serde_json sorts keys, and the order of the
    // export conditions (`node` first, `types` first) is what Node resolves.
    let text = |name: &str| field(name).map(|v| json!(v));
    let package = format!(
        r#"{{
  "name": "@zonks/wasm",
  "version": {version},
  "description": {description},
  "license": {license},
  "homepage": {homepage},
  "repository": {{ "type": "git", "url": {url}, "directory": "crates/zonks-wasm" }},
  "type": "module",
  "exports": {{
    ".": {{
      "node": {{ "types": "./node.d.ts", "default": "./node.js" }},
      "default": {{ "types": "./zonks_wasm.d.ts", "default": "./zonks_wasm.js" }}
    }},
    "./zonks_wasm_bg.wasm": "./{MODULE}",
    "./fonts/*": "./{FONTS}/*",
    "./package.json": "./package.json"
  }},
  "types": "./zonks_wasm.d.ts",
  "files": ["{MODULE}", "zonks_wasm_bg.wasm.d.ts", "zonks_wasm.js", "zonks_wasm.d.ts", "node.js", "node.d.ts", "THIRD_PARTY_NOTICES.md", "{FONTS}/"],
  "sideEffects": false
}}
"#,
        version = text("version")?,
        description = text("description")?,
        license = text("license")?,
        homepage = text("homepage")?,
        url = json!(format!("git+{}.git", field("repository")?)),
    );
    // The template stays valid JSON whatever the fields hold.
    serde_json::from_str::<Value>(&package).context("package.json")?;
    std::fs::write(pkg.join("package.json"), package)?;
    Ok(())
}

/// The font directory in the package.
const FONTS: &str = "fonts";

/// Writes the font files hosts pass in to `dir`, named `<PostScript
/// name>.ttf|otf`, with their licenses and `fonts.json`: every file in
/// fallback order with its family, CSS weight and style (for hosts that also
/// register the faces with the page) and whether it is a Noto fallback
/// (`fallback`). First the Liberation set (`zonks::fonts::default()`,
/// which the tooling builds with), then the Noto fallbacks in the order the
/// `noto` feature appends them (`zonks::fonts::NOTO_FILES`): (files,
/// bytes).
fn write_fonts(repo: &Path, dir: &Path) -> Result<(usize, u64)> {
    // Noto faces are appended explicitly below.
    ensure!(!zonks::fonts::BUNDLES_NOTO, "the tooling bundles Noto: build xtask without `zonks/noto`");
    std::fs::create_dir_all(dir)?;
    let assets = repo.join("crates/zonks/assets/fonts");
    let liberation = zonks::fonts::default().bytes().map(|data| (data.to_vec(), false)).collect::<Vec<_>>();
    let mut noto = vec![];
    for name in zonks::fonts::NOTO_FILES {
        let path = assets.join("noto").join(name);
        noto.push((std::fs::read(&path).with_context(|| path.display().to_string())?, true));
    }
    let mut names: Vec<String> = vec![];
    let mut manifest = vec![];
    let mut bytes = 0;
    for (data, fallback) in liberation.into_iter().chain(noto) {
        let mut db = zonks::fonts::fontdb::Database::new();
        db.load_font_data(data.clone());
        let face = db.faces().next().context("a font file has no face")?;
        let ext = if data.starts_with(b"OTTO") { "otf" } else { "ttf" };
        let name = format!("{}.{ext}", face.post_script_name);
        ensure!(!names.contains(&name), "two font files are named {name}");
        std::fs::write(dir.join(&name), &data)?;
        bytes += data.len() as u64;
        manifest.push(json!({
            "file": name,
            "family": face.families.first().context("a font file has no family")?.0,
            "weight": face.weight.0,
            "style": if face.style == zonks::fonts::fontdb::Style::Normal { "normal" } else { "italic" },
            "fallback": fallback,
        }));
        names.push(name);
    }
    std::fs::write(dir.join("fonts.json"), serde_json::to_string_pretty(&manifest)? + "\n")?;
    for (from, to) in [
        ("LICENSE", "LICENSE"),
        ("sequence/COPYRIGHT", "LiberationSerif-Regular.COPYRIGHT"),
        ("sequence/GPL-2", "GPL-2"),
    ] {
        std::fs::copy(assets.join(from), dir.join(to)).with_context(|| from.to_owned())?;
    }
    for entry in std::fs::read_dir(assets.join("noto"))? {
        let path = entry?.path();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        if file.starts_with("OFL-") && file.ends_with(".txt") {
            std::fs::copy(&path, dir.join(&*file))?;
        }
    }
    Ok((names.len(), bytes))
}

/// The wasm-bindgen version `Cargo.lock` resolves.
fn pinned_bindgen(repo: &Path) -> Result<String> {
    let lock = std::fs::read_to_string(repo.join("Cargo.lock"))?;
    let mut lines = lock.lines();
    while let Some(line) = lines.next() {
        if line == "name = \"wasm-bindgen\"" {
            let version = lines.next().unwrap_or_default();
            if let Some(v) = version.strip_prefix("version = \"").and_then(|v| v.strip_suffix('"')) {
                return Ok(v.to_owned());
            }
        }
    }
    bail!("Cargo.lock has no wasm-bindgen package")
}

fn run(command: &mut Command) -> Result<()> {
    let status = command.status().with_context(|| format!("cannot start {command:?}"))?;
    ensure!(status.success(), "{command:?} failed ({status})");
    Ok(())
}

fn output(command: &mut Command) -> Result<String> {
    let out = command.output().with_context(|| format!("cannot start {command:?}"))?;
    ensure!(out.status.success(), "{command:?} failed ({})", out.status);
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn size(path: &PathBuf) -> Result<u64> {
    Ok(std::fs::metadata(path).with_context(|| path.display().to_string())?.len())
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / 1_048_576.0
}
