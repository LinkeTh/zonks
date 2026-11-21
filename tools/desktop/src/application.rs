use crate::{commands, diagram, files};
use tauri::{Url, WebviewWindowBuilder, webview::NewWindowResponse};

/// The app without its setup: a caller's `setup` creates the main window
/// ([`main_window`]; Tauri keeps one setup hook, the last one set).
pub fn builder() -> tauri::Builder<tauri::Wry> {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(std::sync::Arc::new(diagram::worker::Supervisor::default()))
        .manage(commands::Exports::default())
        .manage(files::Grants::default())
        .invoke_handler(tauri::generate_handler![
            commands::engine_message,
            commands::stop_worker,
            commands::choose_diagram,
            commands::choose_destination,
            commands::export,
            commands::cancel_export,
            commands::read_file,
            commands::write_file,
            commands::load_session,
            commands::save_session,
        ])
}

/// The editor window (`tauri.conf.json`, created here). It stays on the
/// app: a link in a diagram (`click A href "…"`) does not navigate it away
/// and opens no window. The app has no opener, so links are not followed.
pub fn main_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .ok_or_else(|| tauri::Error::WindowNotFound)?;
    let origins: Vec<Url> = std::iter::once(bundled_origin(config.use_https_scheme))
        .chain(
            tauri::is_dev()
                .then(|| app.config().build.dev_url.clone())
                .flatten(),
        )
        .collect();
    WebviewWindowBuilder::from_config(app, config)?
        .on_navigation(move |url| {
            let allowed = is_app_url(url, &origins);
            if !allowed {
                eprintln!("Zonks Desktop: not following the link {url}");
            }
            allowed
        })
        .on_new_window(|url, _| {
            eprintln!("Zonks Desktop: not opening the link {url}");
            NewWindowResponse::Deny
        })
        .build()?;
    Ok(())
}

/// Where Tauri serves the bundled frontend: `tauri://localhost`, on Windows
/// `http://tauri.localhost` (`https` with the window's `useHttpsScheme`).
fn bundled_origin(use_https_scheme: bool) -> Url {
    let origin = if cfg!(windows) {
        if use_https_scheme {
            "https://tauri.localhost"
        } else {
            "http://tauri.localhost"
        }
    } else {
        "tauri://localhost"
    };
    origin.parse().expect("a valid origin")
}

/// Whether `url` is on one of `origins` (the bundled frontend and, in
/// development, the dev server): the same scheme, host and port. (`Url::origin`
/// is opaque, never equal, for the custom `tauri` scheme.)
fn is_app_url(url: &Url, origins: &[Url]) -> bool {
    origins.iter().any(|origin| {
        url.scheme() == origin.scheme()
            && url.host_str().is_some()
            && url.host_str() == origin.host_str()
            && url.port_or_known_default() == origin.port_or_known_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command_names::COMMANDS;

    fn url(text: &str) -> Url {
        text.parse().unwrap()
    }

    #[test]
    fn the_main_window_stays_on_the_app() {
        let linux = [url("tauri://localhost")];
        for app in ["tauri://localhost/", "tauri://localhost/index.html#x"] {
            assert!(is_app_url(&url(app), &linux), "{app}");
        }
        let windows = [url("http://tauri.localhost"), url("http://localhost:5174")];
        for app in [
            "http://tauri.localhost/",
            "http://tauri.localhost:80/assets/a.js",
            "http://localhost:5174/src/main.tsx",
        ] {
            assert!(is_app_url(&url(app), &windows), "{app}");
        }
        for away in [
            "https://example.com/",
            "http://localhost:5174/",
            "tauri://evil/",
            "tauri://localhost:8000/",
            "http://tauri.localhost/",
            "http://tauri.localhost.example.com/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,x",
            "about:blank",
        ] {
            assert!(!is_app_url(&url(away), &linux), "{away}");
        }
        // Only the exact origins: another scheme or port is another site.
        for away in [
            "https://tauri.localhost/",
            "http://tauri.localhost:8000/",
            "http://localhost:5175/",
            "tauri://localhost/",
        ] {
            assert!(!is_app_url(&url(away), &windows), "{away}");
        }
        assert_eq!(
            bundled_origin(false).scheme(),
            if cfg!(windows) { "http" } else { "tauri" }
        );
    }

    #[test]
    fn the_main_window_may_call_every_command_and_only_it() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(capability["windows"], serde_json::json!(["main"]));
        let granted = capability["permissions"].as_array().unwrap();
        for command in COMMANDS {
            let permission = format!("allow-{}", command.replace('_', "-"));
            assert!(granted.contains(&permission.clone().into()), "{permission}");
        }
        // The webview's own file dialogs are not granted: their paths would
        // bypass the grants.
        for dialog in ["dialog:default", "dialog:allow-open", "dialog:allow-save"] {
            assert!(!granted.contains(&dialog.into()), "{dialog}");
        }
        assert_eq!(
            include_str!("commands.rs")
                .matches("#[tauri::command]")
                .count(),
            COMMANDS.len()
        );
    }
}
