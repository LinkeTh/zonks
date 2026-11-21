// Release builds are GUI-only on Windows; debug builds keep the console for output.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod application;
#[cfg(test)]
mod command_names;
mod commands;
mod diagram;
mod files;
mod session;

fn main() {
    // The same executable is the renderer worker: Zonks runs in a
    // supervised child process, isolated from the UI.
    if std::env::args().any(|arg| arg == "--renderer-worker") {
        if let Err(error) = diagram::worker::run() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    application::builder()
        .setup(|app| Ok(application::main_window(app.handle())?))
        .run(tauri::generate_context!())
        .expect("Zonks Desktop failed to start");
}
