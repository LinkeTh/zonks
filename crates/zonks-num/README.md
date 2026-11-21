# zonks-num

Numeric and string helpers shared by the zonks crates. The rules that come from Mermaid's JavaScript origin (`Math.round` ties, `\s` white space, NaN
in `min`/`max`) are stated explicitly; there is no JavaScript runtime
emulation.

It owns:

- `math`: elementary functions on the pure-Rust `libm`, plus `round`/`min`/`max` with JavaScript's NaN and tie rules.
- `order`: a total order on numbers (NaN last) for `slice::sort_by`.
- `number`: number spelling on Rust formatting: shortest round-trip (`to_string`, `to_string_finite`) and fixed fraction digits (`to_fixed`, half to
  even).
- `string`: ECMAScript white space and `trim`.

Library ports of specific JavaScript packages (d3-format, khroma, ...) stay with the code that uses them.
