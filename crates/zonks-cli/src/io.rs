//! Input loading and output writing with the size limits.
use anyhow::{Context, Result, ensure};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

/// Diagram sources and configuration files are limited to 1 MiB.
pub(crate) const SOURCE_LIMIT: u64 = 1024 * 1024;
/// Font files are limited to 64 MiB.
pub(crate) const FONT_LIMIT: u64 = 64 * 1024 * 1024;
/// Icon pack files (Iconify JSON) are limited to 16 MiB together (the
/// CLI's own bound on what it reads; the session's limits apply to the
/// parsed packs).
pub(crate) const ICON_PACK_LIMIT: u64 = 16 * 1024 * 1024;
/// At most this many icon packs (the session's limit, checked before the
/// files are read).
pub(crate) const ICON_PACK_COUNT: usize = zonks::engine::MAX_ICON_PACKS;
/// The icon bodies of all packs, aliases expanded (the session's limit,
/// checked while the packs load so memory stays bounded).
pub(crate) const ICON_BODY_LIMIT: usize = zonks::engine::MAX_ICON_BYTES;

/// Reads at most `max` bytes from `reader`; more fail (whatever the file's
/// metadata says, so FIFOs and devices are limited too).
fn read_limited(reader: impl Read, max: u64, name: &str) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    reader.take(max + 1).read_to_end(&mut bytes).with_context(|| name.to_owned())?;
    ensure!(bytes.len() as u64 <= max, "{name} exceeds the limit of {max} bytes");
    Ok(bytes)
}

/// Reads a file of at most `max` bytes.
pub(crate) fn read(path: &Path, max: u64) -> Result<Vec<u8>> {
    let name = path.display().to_string();
    let file = File::open(path).with_context(|| name.clone())?;
    read_limited(file, max, &name)
}

/// The diagram source from `input` (a path; `-` is stdin), as UTF-8.
pub(crate) fn read_source(input: &str) -> Result<String> {
    let bytes = if input == "-" {
        read_limited(std::io::stdin().lock(), SOURCE_LIMIT, "stdin")?
    } else {
        read(Path::new(input), SOURCE_LIMIT)?
    };
    String::from_utf8(bytes).with_context(|| format!("{input} is not UTF-8"))
}

/// Writes `bytes` to `output` (a path; `-` is stdout). A file is replaced
/// atomically: written to a temporary file in its directory, then renamed
/// over it, so a failed write leaves the previous file. A symbolic link is
/// written through: its target is replaced, the link stays. A device or a
/// pipe (`/dev/null`, `/dev/stdout`, a FIFO) is written in place.
pub(crate) fn write(output: &str, bytes: &[u8]) -> Result<()> {
    if output == "-" {
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(bytes)?;
        stdout.flush()?;
        return Ok(());
    }
    // No temporary file can replace a device or a pipe (also behind a link,
    // as `/dev/stdout` is).
    if let Ok(metadata) = std::fs::metadata(output)
        && !metadata.is_file()
        && !metadata.is_dir()
    {
        let mut file = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(output)
            .with_context(|| output.to_owned())?;
        return file.write_all(bytes).and_then(|()| file.flush()).with_context(|| output.to_owned());
    }
    let resolved;
    let path = match std::fs::symlink_metadata(output) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            resolved = std::fs::canonicalize(output).with_context(|| format!("{output}: the symbolic link's target"))?;
            resolved.as_path()
        }
        _ => Path::new(output),
    };
    let name = path.file_name().with_context(|| format!("{output} is not a file path"))?;
    let dir = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let permissions = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata.is_file().then(|| metadata.permissions()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error).with_context(|| output.to_owned()),
    };
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if permissions.is_some() {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let (temp, mut file) = temporary(dir, name, &options)?;
    let written = file
        .write_all(bytes)
        .and_then(|()| permissions.map_or(Ok(()), |permissions| file.set_permissions(permissions)))
        .and_then(|()| file.sync_all())
        .and_then(|()| {
            drop(file);
            std::fs::rename(&temp, path)
        });
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written.with_context(|| output.to_owned())
}

/// A new temporary file next to the output.
fn temporary(dir: &Path, name: &std::ffi::OsStr, options: &OpenOptions) -> Result<(PathBuf, File)> {
    for attempt in 0..100 {
        let mut temp_name = std::ffi::OsString::from(".");
        temp_name.push(name);
        temp_name.push(format!(".{}-{attempt}.tmp", std::process::id()));
        let temp = dir.join(temp_name);
        match options.open(&temp) {
            Ok(file) => return Ok((temp, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| temp.display().to_string()),
        }
    }
    anyhow::bail!("no temporary file name in {}", dir.display())
}

#[cfg(test)]
mod tests;
