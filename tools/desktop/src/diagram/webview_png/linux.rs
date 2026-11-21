//! Linux PNG export through WebKitGTK, including SVG foreignObject content.
//! A mapped GtkOffscreenWindow paints without showing a desktop window. It has
//! no GL context, so this view must use WebKit's software compositor.
use super::{PAGE, checkpoint, dimensions};
use crate::diagram::worker::Cancel;
use futures_channel::{mpsc, oneshot};
use futures_util::{
    StreamExt,
    future::{Either, select},
};
use gtk::{cairo, glib, prelude::*};
use javascriptcore::ValueExt;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::mpsc as sync_mpsc,
    time::{Duration, Instant},
};
use webkit2gtk::{
    HardwareAccelerationPolicy, LoadEvent, SettingsExt, SnapshotOptions, SnapshotRegion, WebView,
    WebViewExt,
};

/// Runs on an export worker thread; all GTK/WebKit work is dispatched to the UI
/// thread. Only owned pixel bytes cross back, and PNG encoding runs off the UI.
pub fn render(
    app: &tauri::AppHandle,
    svg: String,
    fill: String,
    cancel: Cancel,
    deadline: Instant,
) -> Result<Vec<u8>, String> {
    checkpoint(&cancel, deadline)?;
    let (send, receive) = sync_mpsc::sync_channel(1);
    let capture_cancel = cancel.clone();
    app.run_on_main_thread(move || {
        glib::MainContext::default().spawn_local(async move {
            let result = capture(&svg, &fill, &capture_cancel, deadline).await;
            let _ = send.send(result);
        });
    })
    .map_err(|error| error.to_string())?;
    let raster = receive
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|error| match error {
            sync_mpsc::RecvTimeoutError::Timeout => "Export deadline exceeded".to_owned(),
            sync_mpsc::RecvTimeoutError::Disconnected => "WebKit PNG capture stopped".to_owned(),
        })??;
    checkpoint(&cancel, deadline)?;
    let png = raster.png()?;
    checkpoint(&cancel, deadline)?;
    Ok(png)
}

#[derive(Debug)]
struct Raster {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Raster {
    fn png(self) -> Result<Vec<u8>, String> {
        // tiny-skia is only the PNG encoder here; WebKit painted every pixel.
        let size =
            tiny_skia::IntSize::from_wh(self.width, self.height).ok_or("Invalid PNG dimensions")?;
        let pixmap =
            tiny_skia::Pixmap::from_vec(self.rgba, size).ok_or("Invalid WebKit pixel buffer")?;
        pixmap.encode_png().map_err(|error| error.to_string())
    }
}

async fn capture(
    svg: &str,
    fill: &str,
    cancel: &Cancel,
    deadline: Instant,
) -> Result<Raster, String> {
    checkpoint(cancel, deadline)?;
    let window = gtk::OffscreenWindow::new();
    let view = WebView::new();
    WebViewExt::settings(&view)
        .ok_or("Missing WebKit settings")?
        .set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
    view.set_size_request(1, 1);
    window.add(&view);

    let (loaded_send, loaded_receive) = oneshot::channel();
    let loaded_send = Rc::new(RefCell::new(Some(loaded_send)));
    let loaded = view.connect_load_changed(move |_, event| {
        if event == LoadEvent::Finished
            && let Some(send) = loaded_send.borrow_mut().take()
        {
            let _ = send.send(());
        }
    });
    let (errors, mut error_receive) = mpsc::unbounded();
    let failed_send = errors.clone();
    let failed = view.connect_load_failed(move |_, _, _, error| {
        let _ = failed_send.unbounded_send(format!("WebKit export page: {error}"));
        true
    });
    let terminated = view.connect_web_process_terminated(move |_, reason| {
        let _ = errors.unbounded_send(format!("WebKit export process stopped: {reason:?}"));
    });
    // Native JS calls initialize the page. Diagram markup is inserted with
    // innerHTML, as in the preview; CSP blocks its scripts and network access.
    view.load_html(PAGE, Some("about:blank"));
    window.show_all();
    let work = async {
        loaded_receive
            .await
            .map_err(|_| "WebKit export page did not load")?;
        render_view(&window, &view, svg, fill).await
    };
    let stopped = async {
        loop {
            checkpoint(cancel, deadline)?;
            match select(
                Box::pin(error_receive.next()),
                Box::pin(glib::timeout_future(Duration::from_millis(25))),
            )
            .await
            {
                Either::Left((Some(error), _)) => return Err(error),
                Either::Left((None, _)) => return Err("WebKit export stopped".into()),
                Either::Right(_) => {}
            }
        }
    };
    let result = match select(Box::pin(work), Box::pin(stopped)).await {
        Either::Left((result, _)) | Either::Right((result, _)) => result,
    };
    view.disconnect(loaded);
    view.disconnect(failed);
    view.disconnect(terminated);
    view.stop_loading();
    window.close();
    result
}

async fn javascript(view: &WebView, body: &str) -> Result<String, String> {
    view.call_async_javascript_function_future(body, None, None, None)
        .await
        .map(|value| value.to_str().to_string())
        .map_err(|error| format!("WebKit PNG layout: {error}"))
}

async fn render_view(
    window: &gtk::OffscreenWindow,
    view: &WebView,
    svg: &str,
    fill: &str,
) -> Result<Raster, String> {
    let source = serde_json::to_string(svg).map_err(|error| error.to_string())?;
    // Assign through the DOM so the background is interpreted only as a CSS color.
    let fill = serde_json::to_string(fill).map_err(|e| e.to_string())?;
    let size = javascript(
        view,
        &format!(
            r#"
        document.getElementById('diagram').innerHTML = {source};
        document.body.style.backgroundColor = {fill};
        document.documentElement.style.backgroundColor = {fill};
        const svg = document.querySelector('#diagram > svg');
        if (!svg) throw new Error('Missing SVG diagram');
        const box = svg.viewBox.baseVal;
        const width = box.width > 0 ? box.width : svg.width.baseVal.value;
        const height = box.height > 0 ? box.height : svg.height.baseVal.value;
        return JSON.stringify([width, height]);
    "#
        ),
    )
    .await?;
    let [width, height]: [f64; 2] =
        serde_json::from_str(&size).map_err(|error| error.to_string())?;
    let (width, height) = dimensions(width, height)?;
    let device_scale = f64::from(window.scale_factor().max(1));
    let css_width = f64::from(width) / device_scale;
    let css_height = f64::from(height) / device_scale;
    view.set_size_request(css_width.ceil() as i32, css_height.ceil() as i32);
    window.resize(css_width.ceil() as i32, css_height.ceil() as i32);
    // GTK allocates on its own frame clock. WebKit's animation frames can run
    // before this resize, especially under Xvfb, and snapshot a 1x1 viewport.
    // The outer capture future still enforces cancellation and the deadline.
    while view.allocated_width() != css_width.ceil() as i32
        || view.allocated_height() != css_height.ceil() as i32
    {
        glib::timeout_future(Duration::from_millis(10)).await;
    }
    // GTK's allocation must also reach the web process before laying out SVG.
    loop {
        let size = javascript(view, "return JSON.stringify([innerWidth, innerHeight]);").await?;
        let [w, h]: [i32; 2] = serde_json::from_str(&size).map_err(|error| error.to_string())?;
        if w == css_width.ceil() as i32 && h == css_height.ceil() as i32 {
            break;
        }
        glib::timeout_future(Duration::from_millis(10)).await;
    }
    javascript(
        view,
        &format!(
            r#"
        const svg = document.querySelector('#diagram > svg');
        svg.setAttribute('width', '{css_width}');
        svg.setAttribute('height', '{css_height}');
        svg.style.maxWidth = 'none';
        svg.getBoundingClientRect();
        await document.fonts.ready;
        await Promise.all(Array.from(document.images, image => image.decode()));
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        return 'ready';
    "#
        ),
    )
    .await?;
    let snapshot = view
        .snapshot_future(SnapshotRegion::Visible, SnapshotOptions::NONE)
        .await
        .map_err(|error| format!("WebKit PNG snapshot: {error}"))?;
    let snapshot = cairo::ImageSurface::try_from(snapshot)
        .map_err(|_| "WebKit did not return a bitmap snapshot")?;
    let (scale_x, scale_y) = snapshot.device_scale();
    if f64::from(snapshot.width()) / scale_x < css_width
        || f64::from(snapshot.height()) / scale_y < css_height
    {
        return Err(format!(
            "WebKit PNG snapshot is too small: {}x{} for {width}x{height}",
            snapshot.width(),
            snapshot.height(),
        ));
    }
    // Paint into an exact-size, opaque image, accounting for native device
    // scale and cropping any extra pixel from rounding the GTK allocation.
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, width as i32, height as i32)
            .map_err(|error| error.to_string())?;
    {
        let context = cairo::Context::new(&surface).map_err(|error| error.to_string())?;
        context.set_source_rgb(1.0, 1.0, 1.0);
        context.paint().map_err(|error| error.to_string())?;
        context.scale(device_scale, device_scale);
        context
            .set_source_surface(&snapshot, 0.0, 0.0)
            .map_err(|error| error.to_string())?;
        context.paint().map_err(|error| error.to_string())?;
    }
    let stride = surface.stride() as usize;
    let data = surface.data().map_err(|error| error.to_string())?;
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for row in data.chunks_exact(stride).take(height as usize) {
        for pixel in row[..width as usize * 4].chunks_exact(4) {
            let argb = u32::from_ne_bytes(pixel.try_into().unwrap());
            rgba.extend_from_slice(&[
                (argb >> 16) as u8,
                (argb >> 8) as u8,
                argb as u8,
                (argb >> 24) as u8,
            ]);
        }
    }
    Ok(Raster {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a Linux desktop display; run alone with --test-threads=1"]
    fn native_webkit_captures_html_and_handles_failure_and_cancellation() {
        gtk::init().unwrap();
        glib::MainContext::default().block_on(async {
            let windows_before = gtk::Window::list_toplevels().len();
            let cancel = Cancel::default();
            let deadline = || Instant::now() + Duration::from_secs(10);
            let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 80"><foreignObject width="120" height="80"><div xmlns="http://www.w3.org/1999/xhtml" style="width:120px;height:80px;background:#ff0000;color:#ffffff;font:16px sans-serif">HTML <b>bold</b><br/>Second line</div></foreignObject></svg>"#;
            let raster = capture(svg, "white", &cancel, deadline()).await.unwrap();
            assert_eq!((raster.width, raster.height), (240, 160));
            let pixels: Vec<_> = raster.rgba.chunks_exact(4).collect();
            assert!(pixels.iter().all(|p| p[3] == 255));
            assert!(pixels.iter().filter(|p| p[0] > 240 && p[1] < 20 && p[2] < 20).count() > 30_000);
            assert!(pixels.iter().filter(|p| p[0] > 240 && p[1] > 240 && p[2] > 240).count() > 100);
            assert!(capture("<not-svg/>", "white", &cancel, deadline()).await.is_err());
            let cancelled = Cancel::default();
            let trigger = cancelled.clone();
            glib::timeout_add_local_once(Duration::from_millis(1), move || trigger.cancel());
            assert!(capture(svg, "white", &cancelled, deadline()).await.unwrap_err().contains("cancelled"));
            assert!(capture(svg, "white", &cancel, Instant::now()).await.unwrap_err().contains("deadline"));
            // A failed/cancelled export must not poison the next capture.
            assert!(capture(svg, "white", &cancel, deadline()).await.is_ok());

            // Exercise the renderer's styled SVG text through the same
            // snapshot and PNG encoder.
            for source in [
                "flowchart LR\n A[\"<b>Bold</b><br/>Second line\"] --> B[Done]",
                "sequenceDiagram\n Alice->>Bob: Hello",
            ] {
                let svg = zonks::render_with(source, &zonks::Options::default()).unwrap();
                let root = roxmltree::Document::parse(&svg).unwrap();
                let box_: Vec<f64> = root.root_element().attribute("viewBox").unwrap()
                    .split_whitespace().map(|v| v.parse().unwrap()).collect();
                let raster = capture(&svg, "white", &cancel, deadline()).await.unwrap();
                assert_eq!((raster.width, raster.height), dimensions(box_[2], box_[3]).unwrap());
                let png = raster.png().unwrap();
                let decoded = tiny_skia::Pixmap::decode_png(&png).unwrap();
                assert!(decoded.pixels().iter().all(|p| p.alpha() == 255));
                assert!(decoded.pixels().iter().filter(|p| p.red() < 200).count() > 100);
            }
            // Closing the offscreen windows must release them after every path.
            while glib::MainContext::default().pending() {
                glib::MainContext::default().iteration(false);
            }
            assert_eq!(gtk::Window::list_toplevels().len(), windows_before);
        });
    }
}
