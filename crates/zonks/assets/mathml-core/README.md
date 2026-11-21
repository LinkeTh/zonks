# MathML Core operator data

`operator_dict.rs` is the MathML Core operator dictionary of formel 0.1.0 (MIT, [LICENSE](LICENSE)), generated from
the W3C MathML Core table its header names. formel keeps the table private, so this copy is included as a module by
`src/math/layout.rs`, which takes each operator's form, spacing and stretch flags from it; the form and flag types
come from the `formel` dependency, as does the Unicode math alphabet mapping `src/math/metrics.rs` uses.
