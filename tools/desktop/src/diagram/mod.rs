pub mod webview_png;
pub mod worker;

pub const SAMPLE: &str = "flowchart LR\n    A[Write Mermaid code] --> B{Valid?}\n    B -- yes --> C[See the diagram]\n    B -- no --> D[Read the error]\n    D --> A\n    C --> E[Export as PNG]\n";
