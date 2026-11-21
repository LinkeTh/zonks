//! WebView2 CapturePreview. All COM objects stay on Tauri's UI/STA thread.
use std::sync::mpsc::SyncSender;
use tauri::WebviewWindow;
use webview2_com::{
    CapturePreviewCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, ICoreWebView2Controller3,
    },
};
use windows::{
    Win32::{
        Foundation::RECT,
        System::Com::{IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET},
        UI::Shell::SHCreateMemStream,
    },
    core::Interface,
};

pub fn configure(
    window: &WebviewWindow,
    width: u32,
    height: u32,
    _: f64,
    send: SyncSender<Result<(), String>>,
) -> Result<(), String> {
    // CapturePreview may never complete for a hidden host HWND. Put a visible,
    // non-focusable tool window entirely left of every monitor, without a
    // taskbar entry. Move it before showing it so it never flashes on screen.
    // https://github.com/MicrosoftEdge/WebView2Feedback/issues/579
    let left = window
        .available_monitors()
        .map_err(|error| error.to_string())?
        .iter()
        .map(|monitor| monitor.position().x)
        .min()
        .unwrap_or(0);
    window
        .set_position(tauri::PhysicalPosition::new(
            left.saturating_sub(width as i32 + 64),
            0,
        ))
        .map_err(|error| error.to_string())?;
    window.show().map_err(|error| error.to_string())?;
    window
        .with_webview(move |native| {
            // SAFETY: Tauri calls this on the COM apartment owning this controller.
            let result = unsafe {
                (|| -> windows::core::Result<()> {
                    let controller = native.controller();
                    let dpi: ICoreWebView2Controller3 = controller.cast()?;
                    dpi.SetShouldDetectMonitorScaleChanges(false)?;
                    dpi.SetRasterizationScale(1.0)?;
                    controller.SetBoundsAndZoomFactor(
                        RECT {
                            left: 0,
                            top: 0,
                            right: width as i32,
                            bottom: height as i32,
                        },
                        1.0,
                    )?;
                    controller.SetIsVisible(true)
                })()
            };
            let _ = send.send(result.map_err(|error| format!("WebView2 PNG setup: {error}")));
        })
        .map_err(|error| error.to_string())
}

pub fn snapshot(
    window: &WebviewWindow,
    _: u32,
    _: u32,
    _: f64,
    send: SyncSender<Result<Vec<u8>, String>>,
) -> Result<(), String> {
    window
        .with_webview(move |native| {
            // SAFETY: the stream and callback remain in the controller's apartment.
            // WebView2 retains both until completion; only copied PNG bytes leave it.
            let result = unsafe {
                (|| -> Result<(), String> {
                    let stream = SHCreateMemStream(None).ok_or("Cannot allocate PNG stream")?;
                    let captured_stream = stream.clone();
                    let completed_send = send.clone();
                    let callback =
                        CapturePreviewCompletedHandler::create(Box::new(move |status| {
                            let result = status
                                .map_err(|error| error.to_string())
                                .and_then(|()| read_png(&captured_stream));
                            let _ = completed_send.send(result);
                            Ok(())
                        }));
                    native
                        .controller()
                        .CoreWebView2()
                        .map_err(|error| error.to_string())?
                        .CapturePreview(
                            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                            &stream,
                            &callback,
                        )
                        .map_err(|error| error.to_string())
                })()
            };
            if let Err(error) = result {
                let _ = send.try_send(Err(format!("WebView2 PNG snapshot: {error}")));
            }
        })
        .map_err(|error| error.to_string())
}

fn read_png(stream: &IStream) -> Result<Vec<u8>, String> {
    // SAFETY: the stream belongs to this UI thread. The allocated buffer is
    // bounded before Read, and every pointer is valid for the supplied length.
    unsafe {
        let mut stat = STATSTG::default();
        stream
            .Stat(&mut stat, STATFLAG_NONAME)
            .map_err(|error| error.to_string())?;
        if stat.cbSize == 0 || stat.cbSize > 64 << 20 {
            return Err("WebView2 PNG size exceeds the export limit".into());
        }
        stream
            .Seek(0, STREAM_SEEK_SET, None)
            .map_err(|error| error.to_string())?;
        let mut png = vec![0; stat.cbSize as usize];
        let mut read = 0;
        stream
            .Read(png.as_mut_ptr().cast(), png.len() as u32, Some(&mut read))
            .ok()
            .map_err(|error| error.to_string())?;
        if read as usize != png.len() {
            return Err("WebView2 returned a truncated PNG".into());
        }
        Ok(png)
    }
}
