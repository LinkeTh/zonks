//! Windows/macOS capture hosts. This function runs on an export worker thread;
//! Tauri dispatches window operations and native callbacks to its UI thread.
use super::{PAGE, checkpoint, dimensions};
use crate::diagram::worker::Cancel;
use serde_json::Value;
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder, webview::PageLoadEvent};

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;

static NEXT_CAPTURE: AtomicU64 = AtomicU64::new(1);

// Destroy, rather than close: this internal window never asks to save a draft.
struct CaptureWindow(WebviewWindow, mpsc::Receiver<()>);
impl CaptureWindow {
    fn new(window: WebviewWindow) -> Self {
        let (send, destroyed) = mpsc::sync_channel(1);
        window.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                let _ = send.try_send(());
            }
        });
        Self(window, destroyed)
    }
}
impl Drop for CaptureWindow {
    fn drop(&mut self) {
        if self.0.destroy().is_ok() {
            // AppKit destruction is asynchronous. Wait on this export thread
            // for Tauri to remove the old window before another capture can
            // reuse its native ID. Never block the UI thread or wait forever.
            let _ = self.1.recv_timeout(Duration::from_secs(5));
        }
    }
}

pub fn render(
    app: &tauri::AppHandle,
    svg: String,
    fill: String,
    cancel: Cancel,
    deadline: Instant,
) -> Result<Vec<u8>, String> {
    checkpoint(&cancel, deadline)?;
    let (loaded_send, loaded) = mpsc::sync_channel(1);
    let label = format!(
        "png-capture-{}",
        NEXT_CAPTURE.fetch_add(1, Ordering::Relaxed)
    );
    let page_url: tauri::Url = format!("about:blank?{label}").parse().unwrap();
    let allowed_url = page_url.clone();
    let loaded_url = page_url.clone();
    let window = CaptureWindow::new(
        WebviewWindowBuilder::new(
            app,
            label,
            WebviewUrl::External("about:blank".parse().unwrap()),
        )
        .title("PNG export")
        .visible(false)
        .focused(false)
        .focusable(false)
        .skip_taskbar(true)
        .decorations(false)
        .resizable(false)
        // This view stays hidden on macOS. WKWebView otherwise suspends its
        // layout/timers; supported by Tauri on macOS 14 and newer.
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .inner_size(32.0, 32.0)
        .disable_drag_drop_handler()
        .on_navigation(move |url| url.as_str() == "about:blank" || url == &allowed_url)
        .on_page_load(move |_, page| {
            if page.event() == PageLoadEvent::Finished && page.url() == &loaded_url {
                let _ = loaded_send.try_send(Ok(()));
            }
        })
        .build()
        .map_err(|error| format!("Cannot create PNG capture view: {error}"))?,
    );
    checkpoint(&cancel, deadline)?;
    // WKWebView can finish the initial about:blank before Tauri registers the
    // window, dropping that load callback. Navigate after build, and await only
    // this document's event (a query makes it a new document, not an anchor).
    window
        .0
        .navigate(page_url)
        .map_err(|error| error.to_string())?;
    receive(&loaded, &cancel, deadline, "loading capture page")?;
    let page = serde_json::to_string(PAGE).map_err(|error| error.to_string())?;
    let source = serde_json::to_string(&svg).map_err(|error| error.to_string())?;
    // Assign through the DOM so the background is interpreted only as a CSS color.
    let fill = serde_json::to_string(&fill).map_err(|e| e.to_string())?;
    let size = javascript(
        &window.0,
        &format!(
            r#"(() => {{
        try {{
            document.open(); document.write({page}); document.close();
            document.getElementById('diagram').innerHTML = {source};
            document.body.style.backgroundColor = {fill};
        document.documentElement.style.backgroundColor = {fill};
            const svg = document.querySelector('#diagram > svg');
            if (!svg) throw new Error('Missing SVG diagram');
            const box = svg.viewBox.baseVal;
            return {{ width: box.width || svg.width.baseVal.value,
                      height: box.height || svg.height.baseVal.value }};
        }} catch (error) {{ return {{ error: String(error) }}; }}
    }})()"#
        ),
        &cancel,
        deadline,
        "inserting SVG",
    )?;
    let (width, height) = dimensions(
        size["width"].as_f64().ok_or("Missing SVG width")?,
        size["height"].as_f64().ok_or("Missing SVG height")?,
    )?;
    // WebView2's rasterization scale is explicitly set to 1. WKWebView uses
    // its window's backing scale, so keep its physical pixel budget identical.
    #[cfg(target_os = "windows")]
    let scale = 1.0;
    #[cfg(target_os = "macos")]
    let scale = window.0.scale_factor().map_err(|error| error.to_string())?;
    let css_width = f64::from(width) / scale;
    let css_height = f64::from(height) / scale;
    window
        .0
        .set_size(tauri::PhysicalSize::new(width, height))
        .map_err(|error| error.to_string())?;
    let (send, configured) = mpsc::sync_channel(1);
    platform::configure(&window.0, width, height, scale, send)?;
    receive(
        &configured,
        &cancel,
        deadline,
        "configuring native viewport",
    )?;

    javascript(
        &window.0,
        &format!(
            r#"(() => {{
        window.__pngCapture = {{ ready: false, stage: 'fonts' }};
        (async () => {{
            const svg = document.querySelector('#diagram > svg');
            svg.setAttribute('width', '{css_width}');
            svg.setAttribute('height', '{css_height}');
            svg.style.maxWidth = 'none';
            // Force style/layout before awaiting fonts: hidden WKWebViews
            // may not schedule the layout that starts those loads themselves.
            svg.getBoundingClientRect();
            await document.fonts.ready;
            window.__pngCapture.stage = 'images';
            await Promise.all(Array.from(document.images, image => image.decode()));
            svg.getBoundingClientRect();
            // Hidden/occluded views may suspend requestAnimationFrame. The
            // native snapshot paints the laid-out document; yield for updates
            // without depending on a visible desktop compositor frame.
            await new Promise(resolve => setTimeout(resolve, 10));
            window.__pngCapture = {{ ready: true }};
        }})().catch(error => {{ window.__pngCapture = {{ error: String(error) }}; }});
        return true;
    }})()"#
        ),
        &cancel,
        deadline,
        "starting layout",
    )?;
    let mut stage = "waiting for layout".to_owned();
    loop {
        let state = javascript(&window.0, "window.__pngCapture", &cancel, deadline, &stage)?;
        if state["ready"] == true {
            break;
        }
        if let Some(waiting) = state["stage"].as_str() {
            stage = format!("waiting for {waiting}");
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let (send, captured) = mpsc::sync_channel(1);
    platform::snapshot(&window.0, width, height, scale, send)?;
    let png = receive(&captured, &cancel, deadline, "taking native snapshot")?;
    checkpoint(&cancel, deadline)?;
    // Detect DPI or native viewport clamping instead of silently saving a
    // cropped image. Both APIs return PNG, with dimensions in the IHDR chunk.
    if png.len() < 24 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("The native webview did not return a PNG".into());
    }
    let actual_width = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let actual_height = u32::from_be_bytes(png[20..24].try_into().unwrap());
    if actual_width != width || actual_height != height {
        return Err(format!(
            "The native webview returned {actual_width}x{actual_height} pixels; expected {width}x{height} (scale {scale})"
        ));
    }
    Ok(png)
}

fn receive<T>(
    receiver: &mpsc::Receiver<Result<T, String>>,
    cancel: &Cancel,
    deadline: Instant,
    stage: &str,
) -> Result<T, String> {
    loop {
        checkpoint(cancel, deadline).map_err(|error| format!("{error} ({stage})"))?;
        match receiver.recv_timeout(Duration::from_millis(25)) {
            Ok(result) => return result,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                checkpoint(cancel, deadline).map_err(|error| format!("{error} ({stage})"))?;
                return Err(format!("Native PNG capture stopped ({stage})"));
            }
        }
    }
}

fn javascript(
    window: &WebviewWindow,
    script: &str,
    cancel: &Cancel,
    deadline: Instant,
    stage: &str,
) -> Result<Value, String> {
    let (send, receiver) = mpsc::sync_channel(1);
    window
        .eval_with_callback(script, move |json| {
            let _ = send
                .try_send(serde_json::from_str::<Value>(&json).map_err(|error| error.to_string()));
        })
        .map_err(|error| error.to_string())?;
    let value = receive(&receiver, cancel, deadline, stage)?;
    if let Some(error) = value.get("error").and_then(Value::as_str) {
        Err(format!("Native PNG layout: {error}"))
    } else if value.is_null() {
        Err("Native PNG layout did not return a result".into())
    } else {
        Ok(value)
    }
}
