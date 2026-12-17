//! `zonks render`: configuration, fonts and the source into
//! [`zonks::Options`], one library render, the output.
use crate::{
    args::{Format, Render},
    io::{self, FONT_LIMIT, ICON_BODY_LIMIT, ICON_PACK_COUNT, ICON_PACK_LIMIT, SOURCE_LIMIT},
};
use anyhow::{Context, Result, bail, ensure};
use std::path::{Path, PathBuf};
use zonks::{
    Options,
    engine::{IconPackData, RegisteredIconPack},
    fonts::FontSet,
};

/// The `--config` file's object, with `--theme` over its `theme` and
/// `--container-colors` over its `containerColors`.
fn configuration(file: Option<&Path>, theme: Option<String>, container_colors: bool) -> Result<serde_json::Value> {
    let mut config = match file {
        Some(path) => {
            let value: serde_json::Value =
                serde_json::from_slice(&io::read(path, SOURCE_LIMIT)?).with_context(|| format!("{} is not JSON", path.display()))?;
            let serde_json::Value::Object(map) = value else {
                bail!("{}: the configuration must be a JSON object", path.display());
            };
            map
        }
        None => serde_json::Map::new(),
    };
    if let Some(theme) = theme {
        config.insert("theme".into(), theme.into());
    }
    if container_colors {
        config.insert("containerColors".into(), true.into());
    }
    Ok(config.into())
}

/// The `--font` files, or the bundled set, within the library's limits
/// (checked as the files are read) and readable as the library reads them;
/// a file it cannot read is named.
fn fonts(paths: &[PathBuf]) -> Result<FontSet> {
    if paths.is_empty() {
        return Ok(zonks::fonts::default());
    }
    zonks::fonts::check_sizes(std::iter::repeat_n(0, paths.len()))?;
    let mut files: Vec<Vec<u8>> = vec![];
    for path in paths {
        files.push(io::read(path, FONT_LIMIT)?);
        zonks::fonts::check_sizes(files.iter().map(Vec::len)).with_context(|| path.display().to_string())?;
    }
    let set = FontSet::new(files);
    if let Err(error) = set.check() {
        // Only on failure: find the file the set fails on.
        let bad = paths
            .iter()
            .zip(set.bytes())
            .find(|(_, bytes)| FontSet::new(vec![bytes.to_vec()]).check().is_err());
        return Err(match bad {
            Some((path, _)) => error.context(format!("{}: not a TrueType or OpenType font", path.display())),
            None => error,
        });
    }
    Ok(set)
}

/// The `--icon-pack [NAME=]FILE` sets: Iconify JSON, registered under
/// `NAME` or else the set's `prefix`. The text before the first `=` is a
/// name when it is one (lowercase letters, digits, `-`). The sets load one
/// at a time within the limits for all of them (64 packs, 16 MiB of files,
/// 16 MiB of expanded icon bodies), each file read only up to what remains;
/// a name given twice fails.
fn icon_packs(specs: &[String]) -> Result<Vec<RegisteredIconPack>> {
    ensure!(specs.len() <= ICON_PACK_COUNT, "at most {ICON_PACK_COUNT} icon packs are supported");
    let mut packs: Vec<RegisteredIconPack> = vec![];
    let (mut files, mut bodies) = (0u64, 0usize);
    for spec in specs {
        let (name, path) = match spec.split_once('=') {
            Some((name, path)) if !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') => {
                (Some(name), path)
            }
            _ => (None, spec.as_str()),
        };
        let path = Path::new(path);
        // What remains of the limit for all packs.
        let bytes = io::read(path, ICON_PACK_LIMIT - files)?;
        files += bytes.len() as u64;
        let text = String::from_utf8(bytes).with_context(|| format!("{} is not UTF-8", path.display()))?;
        let data = IconPackData::from_iconify_json(&text).with_context(|| format!("{}: not an Iconify icon set", path.display()))?;
        drop(text);
        bodies += data.icons.values().map(|i| i.body.len()).sum::<usize>();
        ensure!(
            bodies <= ICON_BODY_LIMIT,
            "{}: the icon packs exceed {ICON_BODY_LIMIT} bytes of icon data together",
            path.display()
        );
        let name = name.unwrap_or(&data.prefix).to_owned();
        // CLI policy: the session would replace a pack of the same name.
        ensure!(
            packs.iter().all(|p| p.name != name),
            "{}: the icon pack name {name:?} is given twice",
            path.display()
        );
        packs.push(RegisteredIconPack { name, data });
    }
    Ok(packs)
}

/// `SOURCE_DATE_EPOCH` (seconds), the reproducible-builds convention, as
/// the render clock; unset or empty leaves the system clock.
fn clock() -> Result<Option<i64>> {
    clock_from(std::env::var_os("SOURCE_DATE_EPOCH"))
}

fn clock_from(epoch: Option<std::ffi::OsString>) -> Result<Option<i64>> {
    let Some(epoch) = epoch.filter(|e| !e.is_empty()) else {
        return Ok(None);
    };
    let epoch = epoch.to_str().context("SOURCE_DATE_EPOCH is not UTF-8")?;
    let seconds: i64 = epoch.trim().parse().context("SOURCE_DATE_EPOCH must be an integer number of seconds")?;
    seconds.checked_mul(1000).map(Some).context("SOURCE_DATE_EPOCH out of range")
}

/// Renders the input; nothing is written on failure.
pub(crate) fn run(args: Render) -> Result<()> {
    let Render {
        input,
        output,
        format,
        scale,
        config,
        theme,
        container_colors,
        background,
        fonts: font_paths,
        id,
        width,
        no_embed_fonts,
        embed_fonts: _,
        icon_packs: icon_pack_specs,
        work_budget,
    } = args;
    zonks::check_render_id(&id).map_err(|e| anyhow::anyhow!("--id {id:?}: {}", e.message))?;
    let format = format.unwrap_or_else(|| format_of(&output));
    ensure!(scale.is_none() || format == Format::Png, "--scale applies to PNG output only");
    #[cfg(not(feature = "png"))]
    ensure!(format == Format::Svg, "this zonks was built without PNG output (the `png` feature)");
    let font_set = fonts(&font_paths)?;
    let options = Options {
        id,
        config: configuration(config.as_deref(), theme, container_colors)?,
        fonts: font_set.clone(),
        background,
        now_unix_ms: clock()?,
        width,
        // The rasterizer reads the supplied fonts themselves.
        embed_fonts: format == Format::Svg && !no_embed_fonts,
        icon_packs: icon_packs(&icon_pack_specs)?,
        work_budget: work_budget.unwrap_or_default(),
    };
    let source = io::read_source(&input)?;
    let (svg, warnings) = options.render_with_warnings(&source);
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    let svg = svg?;
    match format {
        Format::Svg => io::write(&output, svg.as_bytes()),
        #[cfg(feature = "png")]
        Format::Png => io::write(&output, &crate::png::rasterize(&svg, &font_set, scale.unwrap_or(1.0))?),
        #[cfg(not(feature = "png"))]
        Format::Png => unreachable!("checked above"),
    }
}

/// The format an output path asks for: PNG for a `.png` file, else SVG
/// (also for stdout).
fn format_of(output: &str) -> Format {
    let png = Path::new(output).extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
    if png { Format::Png } else { Format::Svg }
}

/// `zonks detect`: the diagram type, or a failure when none matches.
pub(crate) fn detect(input: &str) -> Result<()> {
    let source = io::read_source(input)?;
    // Malformed front matter or directives are reported as such.
    let diagram = zonks::detect_checked(&source).map_err(|e| anyhow::anyhow!(e.message))?;
    io::write("-", format!("{}\n", diagram.family).as_bytes())
}

#[cfg(test)]
mod tests;
