//! Native browser PNG capture, with a common scale, budget and cancellation policy.
use crate::diagram::worker::Cancel;
use std::time::Instant;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::render;
#[cfg(any(target_os = "windows", target_os = "macos"))]
mod desktop;
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub use desktop::render;

// Keep the base typography and box sizing aligned with the playground stylesheet;
// diagram-specific styles come from Zonks's SVG itself.
const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'">
<style>*{box-sizing:border-box}html,body{margin:0;overflow:hidden;background:white;color:black;font:13px/1.4 Inter,Cantarell,"Segoe UI",system-ui,sans-serif}svg{display:block}</style>
</head><body><div id="diagram"></div></body></html>"#;

fn checkpoint(cancel: &Cancel, deadline: Instant) -> Result<(), String> {
    if cancel.is_cancelled() {
        Err("Export cancelled".into())
    } else if Instant::now() >= deadline {
        Err("Export deadline exceeded".into())
    } else {
        Ok(())
    }
}

/// The same 2× scale and allocation limits as the existing PNG exporter.
fn dimensions(width: f64, height: f64) -> Result<(u32, u32), String> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err("The diagram has invalid SVG dimensions".into());
    }
    let scale = 2.0_f64
        .min(8192.0 / width.max(height))
        .min((16_000_000.0 / width / height).sqrt());
    let width = (width * scale).floor().max(1.0) as u32;
    let height = (height * scale).floor().max(1.0) as u32;
    if width > 8192 || height > 8192 || u64::from(width) * u64::from(height) > 16_000_000 {
        return Err("PNG dimensions exceed the export limit".into());
    }
    Ok((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_dimensions_keep_scale_and_bound_memory() {
        assert_eq!(dimensions(300.0, 200.0).unwrap(), (600, 400));
        for (width, height) in [
            (1.0, 1.0),
            (100_000.0, 10.0),
            (10.0, 100_000.0),
            (10_000.0, 10_000.0),
        ] {
            let (w, h) = dimensions(width, height).unwrap();
            assert!(w > 0 && h > 0 && w <= 8192 && h <= 8192);
            assert!(u64::from(w) * u64::from(h) <= 16_000_000);
        }
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(dimensions(bad, 100.0).is_err());
        }
    }
}
