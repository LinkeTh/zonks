//! Native desktop smoke check; no user session or dialogs are used.
//! Build with `cargo build --example png_capture_check`, then run via
//! `node scripts/test-native-png.mjs` (under xvfb-run on headless Linux).
#![allow(dead_code)]
#[path = "../src/application.rs"]
mod application;
#[path = "../src/commands.rs"]
mod commands;
#[path = "../src/diagram/mod.rs"]
mod diagram;
#[path = "../src/files.rs"]
mod files;
#[path = "../src/session.rs"]
mod session;

use diagram::worker::Cancel;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tauri::Manager;

fn main() {
    if std::env::args().any(|arg| arg == "--renderer-worker") {
        if let Err(error) = diagram::worker::run() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    let output = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("output directory is required"),
    );
    std::fs::create_dir_all(&output).unwrap();
    eprintln!("Native PNG check: starting Tauri");
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows[0].visible = false;
    context.config_mut().app.windows[0].focus = false;
    application::builder()
        .setup(move |app| {
            application::main_window(app.handle())?;
            eprintln!("Native PNG check: Tauri ready");
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let result = check(handle.clone(), output.clone()).await;
                let report = match &result {
                    Ok(()) => "Native PNG checks passed".to_owned(),
                    Err(error) => format!("Native PNG check failed: {error}"),
                };
                eprintln!("{report}");
                let _ = std::fs::write(output.join("result.txt"), report);
                handle.exit(if result.is_ok() { 0 } else { 1 });
            });
            Ok(())
        })
        .run(context)
        .expect("Cannot start native PNG check");
}

async fn check(app: tauri::AppHandle, output: PathBuf) -> Result<(), String> {
    // Exercise the embedded production frontend, its font/icon assets, the
    // Tauri transport and the child renderer before the platform PNG checks.
    let window = app
        .get_webview_window("main")
        .ok_or("Missing main window")?;
    tauri::async_runtime::spawn_blocking(move || {
        let deadline = Instant::now() + Duration::from_secs(45);
        loop {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            window.eval_with_callback(
                r##"document.querySelector("#diagram svg") && document.querySelector("#engine-metrics")?.textContent.includes("Native Rust") ? "ready" : document.body?.innerText?.slice(-600)"##,
                move |value| { let _ = tx.send(value); },
            ).map_err(|e| e.to_string())?;
            let status = rx.recv_timeout(Duration::from_secs(2)).unwrap_or_else(|error| error.to_string());
            if status == r#""ready""# { return Ok(()); }
            if Instant::now() >= deadline { return Err(format!("Desktop editor startup: {status}")); }
            std::thread::sleep(Duration::from_millis(100));
        }
    }).await.map_err(|e| e.to_string())??;
    for (name, source) in [
        (
            "flowchart",
            "flowchart LR\n A[\"<b>Bold HTML</b><br/>Second line\"] --> B[\"<i>Italic</i> and normal\"]",
        ),
        ("sequence", "sequenceDiagram\n Alice->>Bob: Hello"),
    ] {
        eprintln!("Native PNG check: exporting {name}");
        let path = output.join(format!("{name}.png"));
        let svg = zonks::render_with(
            source,
            &zonks::Options {
                embed_fonts: true,
                ..Default::default()
            },
        )
        .map_err(|e| e.to_string())?;
        let export = |id: &str, svg| {
            commands::export(
                id.to_owned(),
                svg,
                true,
                "white".into(),
                path.clone(),
                app.clone(),
                app.state(),
                app.state(),
            )
        };
        // Only a destination the save dialog chose may be written, once.
        if export("unchosen", svg.clone()).await.is_ok() {
            return Err(format!("{name}: an export to an unchosen path succeeded"));
        }
        let grants: tauri::State<files::Grants> = app.state();
        grants.grant(path.clone(), files::Purpose::Export);
        export("chosen", svg)
            .await
            .map_err(|error| format!("{name}: {error}"))?;
        let png = std::fs::read(path).map_err(|error| error.to_string())?;
        let image = tiny_skia::Pixmap::decode_png(&png).map_err(|error| error.to_string())?;
        if image.pixels().iter().any(|p| p.alpha() != 255)
            || image.pixels().iter().filter(|p| p.red() < 200).count() < 100
        {
            return Err(format!(
                "{name} PNG is blank or transparent ({}x{})",
                image.width(),
                image.height()
            ));
        }
    }
    let capture_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        eprintln!("Native PNG check: HTML labels and resize regression");
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 80"><foreignObject width="120" height="80"><div xmlns="http://www.w3.org/1999/xhtml" style="width:120px;height:80px;background:#ff0000;color:#fff;font:16px sans-serif">HTML <b>bold</b><br/>Second line</div></foreignObject></svg>"#;
        let capture = |svg: &str, cancel, budget| diagram::webview_png::render(
            &capture_app, svg.into(), "white".into(), cancel, Instant::now() + budget,
        );
        let budget = Duration::from_secs(20);
        let png = capture(svg, Cancel::default(), budget)?;
        std::fs::write(output.join("html-labels.png"), &png).map_err(|error| error.to_string())?;
        let image = tiny_skia::Pixmap::decode_png(&png).map_err(|error| error.to_string())?;
        let red = image.pixels().iter().filter(|p| p.red() > 240 && p.green() < 20 && p.blue() < 20).count();
        let white = image.pixels().iter().filter(|p| p.red() > 240 && p.green() > 240 && p.blue() > 240).count();
        if image.width() != 240 || image.height() != 160 || red < 30_000 || white < 100 {
            return Err("HTML label pixels or 2x/DPI sizing are incorrect".into());
        }
        let transparent = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"/>"#;
        let png = diagram::webview_png::render(&capture_app, transparent.into(),
            "rgb(36, 48, 60)".into(), Cancel::default(), Instant::now() + budget)?;
        let image = tiny_skia::Pixmap::decode_png(&png).map_err(|e| e.to_string())?;
        if image.pixels().iter().any(|p| p.alpha() != 255 || p.red().abs_diff(36) > 2
            || p.green().abs_diff(48) > 2 || p.blue().abs_diff(60) > 2) {
            return Err("Transparent SVG did not capture the preview background".into());
        }
        // Several consecutive captures with different allocations catch the
        // GTK/WebKit race that can turn a 1x1 snapshot into a white PNG.
        for (width, height) in [(640, 360), (37, 19), (450, 265), (120, 80)] {
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}"><rect width="100%" height="100%" fill="red"/></svg>"#);
            let png = capture(&svg, Cancel::default(), budget)?;
            std::fs::write(output.join(format!("resize-{width}-{height}.png")), &png).map_err(|error| error.to_string())?;
            let image = tiny_skia::Pixmap::decode_png(&png).map_err(|error| error.to_string())?;
            if image.width() != width * 2 || image.height() != height * 2
                || image.pixels().iter().any(|p| p.red() != 255 || p.green() != 0 || p.blue() != 0 || p.alpha() != 255)
            {
                return Err(format!("Capture viewport was not ready for {width}x{height}"));
            }
        }
        eprintln!("Native PNG check: errors, cancellation and recovery");
        if capture("<not-svg/>", Cancel::default(), budget).is_ok() {
            return Err("Invalid SVG unexpectedly succeeded".into());
        }
        let cancelled = Cancel::default();
        let trigger = cancelled.clone();
        let task = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(5));
            trigger.cancel();
        });
        let result = capture(svg, cancelled, budget);
        task.join().map_err(|_| "Cancellation trigger failed")?;
        match result {
            Err(error) if error.contains("cancelled") => {}
            Err(error) => return Err(format!("Capture returned a different cancellation error: {error}")),
            Ok(_) => return Err("Capture completed before cancellation was observed".into()),
        }
        if !capture(svg, Cancel::default(), Duration::ZERO).is_err_and(|error| error.contains("deadline")) {
            return Err("Capture did not honour its deadline".into());
        }
        // Errors/cancellation must not affect the next export.
        capture(svg, Cancel::default(), budget)?;
        Ok::<_, String>(())
    }).await.map_err(|error| error.to_string())??;
    // destroy() posts a native event. AppKit may deliver WindowEvent::Destroyed
    // after the next main-thread callback, so allow that event to be processed.
    // A genuinely leaked capture window must still fail within five seconds.
    tauri::async_runtime::spawn_blocking(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let (send, receive) = std::sync::mpsc::sync_channel(1);
            let inspect = app.clone();
            app.run_on_main_thread(move || {
                let remaining = inspect
                    .webview_windows()
                    .keys()
                    .any(|label| label.starts_with("png-capture-"));
                let _ = send.send(remaining);
            })
            .map_err(|error| error.to_string())?;
            if !receive
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|error| error.to_string())?
            {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("Capture window was not destroyed".into());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    })
    .await
    .map_err(|error| error.to_string())?
}
