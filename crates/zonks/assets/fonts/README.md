# Bundled fonts

The twelve files here are the default font set that `fonts::default()` (`src/fonts.rs`) compiles in with the
`bundled-fonts` feature (on by default): Liberation Sans, Serif and Mono in regular, bold, italic and bold italic,
in that order. The generic families and the metric-compatible names resolve to them. Without the feature the default
set is empty and text fails until the caller supplies fonts. Explicit fonts (`--font`, `Options.fonts`) replace the
whole set; nothing is discovered from the host.

- `LiberationSans-Regular.ttf` and `default/`: unmodified Liberation 2.1.5 (Debian `fonts-liberation 1:2.1.5-3`),
  SIL Open Font License 1.1 ([LICENSE](LICENSE)).
- `sequence/LiberationSerif-Regular.ttf`: unmodified Liberation Serif 1.07.4, under the GNU GPL v2 with the font
  exception ([COPYRIGHT](sequence/COPYRIGHT), [GPL-2](sequence/GPL-2)). It is the set's regular serif face and the
  Liberation Serif of the MathML test fonts (`math::fixture_fonts`).

Emoji, CJK and the math symbols Liberation lacks need an explicitly supplied font, or the opt-in `noto` feature,
which appends the Noto coverage fallbacks of [`noto/`](noto/README.md).

| File                                     |  Bytes | SHA-256                                                            |
|------------------------------------------|-------:|--------------------------------------------------------------------|
| `LiberationSans-Regular.ttf`             | 410820 | `baccc64becc3eb7d104b7c84d99f5314a0a1f896e2b3ea6c2f22fc08d2003bee` |
| `default/LiberationSans-Bold.ttf`        | 414568 | `3973aa5054fb467dd5627245d3dc82e37bf16fe075756156a570455871351582` |
| `default/LiberationSans-Italic.ttf`      | 415920 | `830c5fa600505fb4c1a271b4271c53c44bae43f492b2a240d0e98a3a7a380121` |
| `default/LiberationSans-BoldItalic.ttf`  | 409108 | `c80fa7f2ffa0e01d4d8dcd6a6d1e43eda665222d1b4db597dde1174c456006cf` |
| `sequence/LiberationSerif-Regular.ttf`   | 152408 | `1c9c77c2cd0f3c2d2aeef53ea50a4d5d3d684ac73a431d7c70d7864887d194a3` |
| `default/LiberationSerif-Bold.ttf`       | 370196 | `9e66c25e20868756bf12eb24a520a4552727c9cd108f577f7ae33e3c0110e39c` |
| `default/LiberationSerif-Italic.ttf`     | 375760 | `eaeaf7f2b12544ecde64290c1fa7ec403ff70fd58b313637b265400b20249242` |
| `default/LiberationSerif-BoldItalic.ttf` | 376892 | `379010e87421a883f7bbfa7936d23dfe0257a54ce850819b74556e9f2c615a8a` |
| `default/LiberationMono-Regular.ttf`     | 319624 | `395fa5ab8d40c8eba390ced528744ea75a7f69aabf3e68b6f925ca0e39a27370` |
| `default/LiberationMono-Bold.ttf`        | 308068 | `626655e94dd82f3f42549daf995c921b0915fa8ab1f4b839559e8892ea41d240` |
| `default/LiberationMono-Italic.ttf`      | 281608 | `a71b2c25c89da05cf0e7c4dbba8d473fdead0b181ae56165217747d2c1f39215` |
| `default/LiberationMono-BoldItalic.ttf`  | 284184 | `15eb161953e3ecc7fc05a3fec8a59e0f4e0a54a4e375736adf8e98d65981f813` |
