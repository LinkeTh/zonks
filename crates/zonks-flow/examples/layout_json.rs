//! Read frozen measurements from a file or stdin and emit a complete LayoutResult.
//! An optional second argument names a `LayoutOptions` JSON file (default options otherwise).
use std::io::{Read, Write};
use zonks_flow::*;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let input = match args.next().filter(|path| path != "-") {
        Some(path) => std::fs::read_to_string(path)?,
        None => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            s
        }
    };
    let graph: MeasuredGraph = serde_json::from_str(&input)?;
    let options: LayoutOptions = match args.next() {
        Some(path) => serde_json::from_str(&std::fs::read_to_string(path)?)?,
        None => LayoutOptions::default(),
    };
    let result = layout(LayoutRequest::new(&graph, &options))?;
    let mut out = std::io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, &result)?;
    out.write_all(b"\n")?;
    Ok(())
}
