//! Session recovery: the draft, its file and the appearance, kept in the
//! platform config folder between runs.

use crate::diagram;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::Manager;

/// Fields missing from an older or partial file take these defaults one by one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub code: String,
    pub path: Option<PathBuf>,
    pub saved: String,
    pub ratio: f32,
    pub dark: Option<bool>,
    /// Palette family name (`Zonks`, `Yeti`, `Nord`, `Dracula`, `TokyoNight`, `Catppuccin`, `Hornet`, `Phosphor`).
    pub palette: String,
    pub samples: bool,
    pub source: bool,
    pub wrap: bool,
    pub settings: Settings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    config: String,
    background: String,
    width: String,
    pin_clock: bool,
    pinned_at: String,
    embed_fonts: bool,
    fallback_fonts: bool,
    font_awesome: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            config: "{}".into(),
            background: String::new(),
            width: String::new(),
            pin_clock: false,
            pinned_at: "2026-01-01T00:00:00Z".into(),
            embed_fonts: false,
            fallback_fonts: true,
            font_awesome: true,
        }
    }
}

impl Default for Session {
    fn default() -> Self {
        Self {
            code: diagram::SAMPLE.into(),
            path: None,
            saved: diagram::SAMPLE.into(),
            ratio: 0.5,
            dark: None,
            palette: "Zonks".into(),
            samples: true,
            source: true,
            wrap: true,
            settings: Settings::default(),
        }
    }
}

/// Where the session lives: the app's config folder; `None` in unit tests,
/// which never touch the developer's own session.
pub fn session_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    // Verification drivers isolate their session with this override.
    if let Some(path) = std::env::var_os("ZONKS_DESKTOP_SESSION_FILE") {
        return Some(path.into());
    }
    app.path()
        .app_config_dir()
        .ok()
        .map(|p| p.join("session.json"))
}

/// Reads the session. An unreadable file is copied aside before the next save
/// replaces it, and reported, because it may hold an unsaved draft. A session
/// without unsaved changes follows its file: it is reloaded from disk.
pub fn load(path: &Path) -> (Session, Option<String>) {
    let Ok(bytes) = std::fs::read(path) else {
        return (Session::default(), None);
    };
    let (mut session, notice) = match serde_json::from_slice::<Session>(&bytes) {
        Ok(session) => (session, None),
        Err(error) => {
            let backup = path.with_extension("unreadable.json");
            let kept = match std::fs::copy(path, &backup) {
                Ok(_) => format!(" A copy was kept at {}.", backup.display()),
                Err(_) => String::new(),
            };
            (
                Session::default(),
                Some(format!(
                    "The previous session could not be read ({error}).{kept}"
                )),
            )
        }
    };
    if session.code == session.saved
        && let Some(code) = session
            .path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
    {
        session.code = normalize_newlines(&code);
        session.saved = session.code.clone();
    }
    (session, notice)
}

/// Writes atomically: a temporary file next to the session, then a rename.
pub fn save(path: &Path, session: &Session) -> Result<(), String> {
    let write = || -> Result<(), Box<dyn std::error::Error>> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec(session)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    };
    write().map_err(|e| format!("Session could not be saved: {e}"))
}

/// The editor works with `\n` line endings only.
pub fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("zonks-desktop-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn partial_session_keeps_its_draft_and_unreadable_one_is_copied_aside() {
        let folder = folder("session");
        let path = folder.join("session.json");
        std::fs::write(&path, r#"{"code":"flowchart LR\nA-->B","saved":""}"#).unwrap();
        let (session, notice) = load(&path);
        assert_eq!(session.code, "flowchart LR\nA-->B");
        assert_eq!((session.ratio, session.dark, notice), (0.5, None, None));
        assert_eq!(session.palette, "Zonks");
        assert!(session.samples && session.source);
        std::fs::write(&path, b"{\"code\":\"draft").unwrap();
        let (session, notice) = load(&path);
        assert_eq!(session.code, diagram::SAMPLE);
        assert!(notice.unwrap().contains("session.unreadable.json"));
        assert_eq!(
            std::fs::read(folder.join("session.unreadable.json")).unwrap(),
            b"{\"code\":\"draft"
        );
        let (session, notice) = load(&folder.join("missing.json"));
        assert!(session.code == diagram::SAMPLE && notice.is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn saved_session_round_trips_and_a_clean_one_follows_its_file() {
        let folder = folder("roundtrip");
        let path = folder.join("session.json");
        let file = folder.join("diagram.mmd");
        std::fs::write(&file, "flowchart LR\r\n    A --> B\r\n").unwrap();
        let session = Session {
            code: "old".into(),
            saved: "old".into(),
            path: Some(file.clone()),
            palette: "Nord".into(),
            dark: Some(false),
            ..Session::default()
        };
        save(&path, &session).unwrap();
        // Clean: reloaded from the file, line endings normalized.
        let (loaded, _) = load(&path);
        assert_eq!(loaded.code, "flowchart LR\n    A --> B\n");
        assert_eq!(loaded.saved, loaded.code);
        assert_eq!(
            (loaded.palette.as_str(), loaded.dark),
            ("Nord", Some(false))
        );
        // Dirty: the draft is kept.
        save(
            &path,
            &Session {
                code: "draft".into(),
                ..session
            },
        )
        .unwrap();
        assert_eq!(load(&path).0.code, "draft");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
