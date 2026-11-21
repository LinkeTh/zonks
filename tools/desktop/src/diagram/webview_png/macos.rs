//! WKWebView's native snapshot API, including Retina pixel sizing.
use block2::RcBlock;
use objc2::{AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSBitmapImageFileType, NSBitmapImageRep, NSImage};
use objc2_foundation::{NSDictionary, NSError, NSNumber, NSPoint, NSRect, NSSize};
use objc2_web_kit::{WKSnapshotConfiguration, WKWebView};
use std::sync::mpsc::SyncSender;
use tauri::WebviewWindow;

pub fn configure(
    window: &WebviewWindow,
    width: u32,
    height: u32,
    scale: f64,
    send: SyncSender<Result<(), String>>,
) -> Result<(), String> {
    window
        .with_webview(move |native| {
            // SAFETY: Tauri supplies a live WKWebView on the main thread. Keep all
            // Objective-C references inside this callback; do not send raw pointers.
            let view = unsafe { &*native.inner().cast::<WKWebView>() };
            // A pending AppKit host resize can otherwise change the capture
            // height after configuration. This private view owns its geometry.
            view.setAutoresizingMask(NSAutoresizingMaskOptions::empty());
            view.setFrameSize(NSSize::new(
                f64::from(width) / scale,
                f64::from(height) / scale,
            ));
            let _ = send.send(Ok(()));
        })
        .map_err(|error| error.to_string())
}

pub fn snapshot(
    window: &WebviewWindow,
    width: u32,
    height: u32,
    scale: f64,
    send: SyncSender<Result<Vec<u8>, String>>,
) -> Result<(), String> {
    window
        .with_webview(move |native| {
            let Some(main_thread) = MainThreadMarker::new() else {
                let _ = send.send(Err("WKWebView capture must run on the main thread".into()));
                return;
            };
            // SAFETY: view/configuration and the completion block are used on the
            // main thread. WebKit retains the block until its asynchronous reply.
            unsafe {
                let view = &*native.inner().cast::<WKWebView>();
                let config = WKSnapshotConfiguration::new(main_thread);
                config.setRect(NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(f64::from(width) / scale, f64::from(height) / scale),
                ));
                config.setSnapshotWidth(Some(&NSNumber::new_f64(f64::from(width) / scale)));
                // A hidden window has no presentation update to wait for. Fonts,
                // images and layout have already completed before this request.
                config.setAfterScreenUpdates(false);
                let completed = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
                    let result = if let Some(error) = error.as_ref() {
                        Err(format!(
                            "WKWebView PNG snapshot: {}",
                            error.localizedDescription()
                        ))
                    } else if let Some(image) = image.as_ref() {
                        png(image)
                    } else {
                        Err("WKWebView returned no snapshot".into())
                    };
                    let _ = send.send(result);
                });
                view.takeSnapshotWithConfiguration_completionHandler(Some(&config), &completed);
            }
        })
        .map_err(|error| error.to_string())
}

fn png(image: &NSImage) -> Result<Vec<u8>, String> {
    // Preserve the native bitmap's pixels; NSImage's logical size is in points.
    let tiff = image
        .TIFFRepresentation()
        .ok_or("Cannot read WKWebView snapshot")?;
    let bitmap = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &tiff)
        .ok_or("Cannot decode WKWebView snapshot")?;
    // SAFETY: an empty dictionary satisfies the typed PNG property contract.
    let data = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .ok_or("Cannot encode WKWebView snapshot as PNG")?;
    if data.len() > 64 << 20 {
        return Err("WKWebView PNG size exceeds the export limit".into());
    }
    Ok(data.to_vec())
}
