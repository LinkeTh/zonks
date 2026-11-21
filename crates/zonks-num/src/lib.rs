//! Numeric and string helpers shared by the zonks crates, with the few
//! rules that come from Mermaid's JavaScript origin stated explicitly
//! (no JavaScript runtime emulation).
//!
//! - [`math`]: elementary functions (over `libm`), JavaScript's
//!   `Math.round`/`min`/`max` rules.
//! - [`order`]: a total order on numbers for sorting.
//! - [`number`]: shortest round-trip and fixed-digit number spelling.
//! - [`string`]: ECMAScript white space and `trim`.
pub mod math;
pub mod number;
pub mod order;
pub mod string;
