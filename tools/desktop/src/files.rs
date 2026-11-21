//! The files the webview may name: only paths the native file dialogs
//! returned in this session (and the session's restored diagram), each for
//! what it was chosen for. Writes replace a file atomically.

use std::{
    collections::HashMap,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

/// What a path was chosen for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// A diagram source: opened, saved, saved again.
    Diagram,
    /// One export's destination.
    Export,
}

#[derive(Debug, Default, Clone, Copy)]
struct Access {
    diagram: bool,
    export: bool,
}
impl Access {
    fn get(&mut self, purpose: Purpose) -> &mut bool {
        match purpose {
            Purpose::Diagram => &mut self.diagram,
            Purpose::Export => &mut self.export,
        }
    }
}

/// The granted paths, keyed by path.
#[derive(Debug, Default)]
pub struct Grants(Mutex<HashMap<PathBuf, Access>>);
impl Grants {
    pub fn grant(&self, path: PathBuf, purpose: Purpose) {
        *self.lock().entry(path).or_default().get(purpose) = true;
    }

    /// Fails unless `path` was granted for `purpose`.
    pub fn check(&self, path: &Path, purpose: Purpose) -> Result<(), String> {
        let granted = self
            .lock()
            .get_mut(path)
            .is_some_and(|access| *access.get(purpose));
        granted.then_some(()).ok_or_else(|| refused(path))
    }

    /// Checks and withdraws a grant: an export destination serves one export.
    pub fn take(&self, path: &Path, purpose: Purpose) -> Result<(), String> {
        let mut grants = self.lock();
        let access = grants.get_mut(path).ok_or_else(|| refused(path))?;
        let granted = std::mem::take(access.get(purpose));
        granted.then_some(()).ok_or_else(|| refused(path))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Access>> {
        // The map holds no invariant a panic elsewhere could break.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn refused(path: &Path) -> String {
    format!(
        "{}: not chosen in a file dialog of this session",
        path.display()
    )
}

static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);

/// Writes `bytes` to a temporary file next to `path`, then renames it over
/// `path`: readers see the old file or the new one, never a partial one. A
/// replaced file keeps its permissions (set before any byte is written); a
/// temporary name already taken fails the write and is left alone.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("the path names no file"))?;
    let mut temporary_name = std::ffi::OsString::from(".");
    temporary_name.push(name);
    temporary_name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed)
    ));
    write_through(path, &path.with_file_name(temporary_name), bytes)
}

fn write_through(path: &Path, temporary: &Path, bytes: &[u8]) -> io::Result<()> {
    let permissions = match std::fs::metadata(path) {
        Ok(metadata) => Some(metadata.permissions()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    // Replacing a file: the temporary starts private, then takes its mode.
    #[cfg(unix)]
    if permissions.is_some() {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(temporary)?;
    let written = permissions
        .map_or(Ok(()), |permissions| file.set_permissions(permissions))
        .and_then(|()| file.write_all(bytes))
        .and_then(|()| file.sync_all())
        .and_then(|()| {
            drop(file);
            std::fs::rename(temporary, path)
        });
    if written.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_granted_paths_pass_and_an_export_grant_serves_once() {
        let grants = Grants::default();
        let diagram = PathBuf::from("/tmp/a.mmd");
        let export = PathBuf::from("/tmp/a.png");
        assert!(grants.check(&diagram, Purpose::Diagram).is_err());
        grants.grant(diagram.clone(), Purpose::Diagram);
        grants.grant(export.clone(), Purpose::Export);
        assert!(grants.check(&diagram, Purpose::Diagram).is_ok());
        assert!(grants.check(&diagram, Purpose::Diagram).is_ok());
        // Each path only for what it was chosen for.
        assert!(grants.check(&diagram, Purpose::Export).is_err());
        assert!(grants.check(&export, Purpose::Diagram).is_err());
        assert!(grants.take(&export, Purpose::Export).is_ok());
        let error = grants.take(&export, Purpose::Export).unwrap_err();
        assert!(error.contains("not chosen in a file dialog"), "{error}");
        // A path that merely resembles a granted one is another path.
        assert!(
            grants
                .check(Path::new("/tmp/../tmp/a.mmd"), Purpose::Diagram)
                .is_err()
        );
    }

    #[test]
    fn an_atomic_write_replaces_the_file_and_leaves_no_temporary() {
        let folder =
            std::env::temp_dir().join(format!("zonks-desktop-files-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("out.svg");
        std::fs::write(&path, "old").unwrap();
        write_atomically(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let names: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["out.svg"]);
        // A destination in a missing folder fails and leaves nothing behind.
        assert!(write_atomically(&folder.join("missing/out.svg"), b"x").is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_atomic_write_keeps_the_permissions_and_spares_a_taken_temporary_name() {
        let folder =
            std::env::temp_dir().join(format!("zonks-desktop-modes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("private.mmd");
        std::fs::write(&path, "old").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        write_atomically(&path, b"new").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // A taken temporary name: the write fails, that file stays.
        let taken = folder.join(".private.mmd.taken.tmp");
        std::fs::write(&taken, "someone else's").unwrap();
        let error = write_through(&path, &taken, b"newer").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&taken).unwrap(), b"someone else's");
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
