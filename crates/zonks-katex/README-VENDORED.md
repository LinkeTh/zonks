# zonks-katex: katex-rs, vendored

Published as `zonks-katex` (library name `katex`, versioned on its own from 0.3.0) so the `zonks` crate can depend on
the patched parser from crates.io; upstream `katex-rs` lacks the nesting and expansion bounds.
The changes below are zonks', under its MIT license (`ZONKS-LICENSE`).

katex-rs 0.3.0 (MIT, `LICENSE`, taken from the upstream repository's
`katex-rs-v0.3.0` tag as the crates.io package omits it; a Rust port of
KaTeX, whose MIT licence is `KATEX-LICENSE`), copied from the crates.io package: `src`, `build.rs` and
`data` unchanged but for:

- `Settings::max_nesting` and `ParseErrorKind::TooDeeplyNested`: the parser
  counts its recursion (`Parser::parse_expression` and `parse_group`, which
  every nesting passes, macro expansions included) and fails beyond the
  bound, unbounded by default as upstream; a symbol's trailing combining
  marks (each an accent around it) count a level each; zonks sets it (`crates/zonks/src/math/labels.rs`) so math labels cannot overflow a
  1 MiB stack;
- `Settings::max_expanded_tokens` and `ParseErrorKind::TooManyExpandedTokens`:
  the macro expander sums the tokens its expansions produce (checked while
  arguments are pasted too) and fails beyond the bound, unbounded by default
  as upstream; `max_expand` counts expansions, not their size, and zonks sets
  this bound so `\def` bodies cannot amplify a label to millions of nodes;
- the square-root and fraction handlers move their owned arguments so nested
  formulas build the parse tree once;
- `Settings` and `ParseErrorKind` are `#[non_exhaustive]` (from 0.3.0), so a
  new setting or error kind is not a breaking change: build `Settings` with
  `Settings::builder()`;
- the `wasm` feature (a browser DOM backend) is not vendored;
- a crate-level `allow` of three Clippy style lints the upstream code trips;
- `strum`'s derive feature serves the one `strum_macros` import; the
  separate `strum_macros` dependency is dropped.

`README.md` is upstream's.
