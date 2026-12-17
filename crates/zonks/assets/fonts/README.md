# Bundled fonts

The ten files in [`core/`](core/) are the default font set that `fonts::default()` (`src/fonts.rs`) compiles in with
the `bundled-fonts` feature (on by default): Noto Sans and Noto Serif in regular, bold, italic and bold italic, and Noto
Sans Mono in regular and bold, in that order. The generic families (`sans-serif`, `serif`, `monospace`) and the common
font names `Arial`, `Helvetica`, `Times`, `Times New Roman`, `Courier` and `Courier New` resolve to them. Noto is not metric-compatible with those fonts: text measures wider than with Arial in a browser (the line box is
Arial's, see below).
Noto Sans Mono has no italic upstream, so italic monospace is synthesized (slanted regular or bold). Without the
feature the default set is empty and text fails until the caller supplies fonts. Explicit fonts (`--font`,
`Options.fonts`) replace the whole set; nothing is discovered from the host.

Emoji, CJK, Devanagari and the math symbols these faces lack need an explicitly supplied font, or the default
`fallback-fonts` feature, which appends the Noto coverage fallbacks of [`noto/`](noto/README.md).

Built by [`tools/noto-fonts/build.py`](../../../../tools/noto-fonts/build.py) from google/fonts commit
`cc5661d43cd4f9aad5567033a8e15ca28dc35c86` (`ofl/notosans`, `ofl/notoserif`, `ofl/notosansmono`, the variable
`[wdth,wght]` files, pinned by SHA-256) with fontTools 4.68.0: static instances at `wdth` 100 and `wght` 400 (regular)
or 700 (bold), with the instance's names and weight class; no hinting (the renderer never rasterizes); the control
characters dropped (the output draws them as U+FFFD); only the layout zonks's shaping can reach kept (see below). Each face keeps every character of
its source but the Devanagari blocks (U+0900–097F, U+1CD0–1CFF, U+A8E0–A8FF), which move to the Noto fallbacks:
what remains is Latin, Greek and Cyrillic with their combining marks, punctuation and symbols. Subsetting leaves the
advances, the shaping (kerning, marks, ligatures), the x-height and the cap height of the kept characters as in the
full static instance.

Line metrics: the build writes Arial's line metrics to every default face (`LINE_METRICS` in the build script): ascent
0.905 em, descent 0.212 em, line gap 0.033 em (1.150 em; `line-height: normal` 14, 16 and 18 px at 12, 14 and 16 px),
in hhea and OS/2 `sTypoAscender`/`sTypoDescender`/`sTypoLineGap`, for Noto Sans, Noto Serif and Noto Sans Mono alike.
The faces keep `USE_TYPO_METRICS`, so every engine reads these numbers; `usWinAscent`/`usWinDescent` keep upstream's
glyph bounds. Mermaid's spacing constants assume Arial's line box; upstream Noto's (1.069 + 0.293 = 1.362 em) made
every line-height-driven diagram (sequence, timeline, C4, ...) taller. As in Arial, accented capitals reach about
0.039 em above the ascent and ordinary descenders about 0.028 em below the descent; SVG text is never clipped. The
Noto fallbacks keep their upstream metrics.

Layout trim (all bundled faces, here and in [`noto/`](noto/README.md)): zonks shapes with harfrust horizontally, with
no user features and no buffer language. So the faces keep only the features harfrust applies by itself
(`HARFRUST_FEATURES` in the build script: `ccmp`, `locl`, `liga`, `calt`, `kern`, `mark`, `mkmk`, the fraction and
the complex-script features, …) and each script's default language system, and drop the glyphs only the other
features (`smcp`, `onum`, `aalt`, `salt`, `ss0x`, `sups`, `vert`, …) or the language-specific `locl` forms reach;
Noto Sans Math also drops its MATH table, which zonks never reads. The character set and every character's outline,
advance and shaping stay as they were (checked against the untrimmed build: 3.56 million harfrust shaping samples
identical, and no suite SVG changed). The build must keep more if zonks ever passes user features, sets a buffer
language from `lang` or shapes vertical text.

Characters Liberation 2.1.5 covered that these faces lack: Hebrew (U+0591–05F4, U+FB1D–FB4F), the Coptic letters of
the Greek block (U+03E2–03EF), nine private-use glyphs (U+F001–F00E), ∏ ∑ ∕ ∟ ∫, ↨, ⌂ and twenty miscellaneous symbols
(☺ ☻ ☼, the planet and gender signs, the card suits, the notes). The Noto fallbacks cover all of them (Noto Sans
Hebrew and Noto Sans Coptic among them) except the private-use glyphs, which need an explicitly supplied font.

| File                            |   Bytes | Chars | SHA-256                                                            |
|---------------------------------|--------:|------:|--------------------------------------------------------------------|
| `NotoSans-Regular.ttf`          |  352552 |  2963 | `4f7473980cec3535524a820dc878176e13a87e713c2dd310946f37e20b597c1a` |
| `NotoSans-Bold.ttf`             |  353864 |  2963 | `484002535b4da9b335d1c87cb93e119dbd93bcb60eab8509999a717a239939c7` |
| `NotoSans-Italic.ttf`           |  367012 |  2960 | `8af777e74ba1f9a54a2b283a7ce0e2135d1d17f778ee21937c1398bd04813862` |
| `NotoSans-BoldItalic.ttf`       |  368256 |  2960 | `9c75a4a079d48a11d49209002f887d330a890ee1106650e25f6fffe3b6c7c43e` |
| `NotoSerif-Regular.ttf`         |  413012 |  2963 | `d23a8e7a8b46ae1d3bfe8b5b0a34e289d6d8163dfee4a8ddd021caf287287ac3` |
| `NotoSerif-Bold.ttf`            |  414396 |  2963 | `86b77f4b983d57483363c48f975b66d14c542febc365475fa403da65886f2778` |
| `NotoSerif-Italic.ttf`          |  441356 |  2962 | `5ce606d91d4e09636bf0284ced0a6455ec09c1ea78dc07cef8bfd45cd908c6b0` |
| `NotoSerif-BoldItalic.ttf`      |  441620 |  2962 | `12848407aab8025bb870e22ffe8be0aef15b89185dd8e50fd2f2111e0eb25d0c` |
| `NotoSansMono-Regular.ttf`      |  349212 |  3488 | `8876b332b5b7f1bed82b27fc6f8ccde3f4c8c99185f6cd343f209a1edf525dfb` |
| `NotoSansMono-Bold.ttf`         |  348956 |  3488 | `aeb4b687c3b2239b7de662624970b835095ef6a9924b9b47ddef77dfe4e7f94c` |

Total 3,850,236 bytes (3.7 MiB; 2.03 MB with gzip -9, 1.64 MB with brotli 11; before the layout trim 4,325,052; the Liberation set it replaces: 4,119,156 bytes, 2.26 MB and 1.86 MB).

Licenses: SIL Open Font License 1.1, Copyright 2022 The Noto Project Authors; the files `OFL-NotoSans.txt`,
`OFL-NotoSerif.txt` and `OFL-NotoSansMono.txt` next to the faces (copied from the sources). These default faces reserve
no font name; of the Noto fallbacks only the CJK face's license (`noto/OFL-NotoSansCJK.txt`) carries a Reserved Font
Name, Adobe's 'Source', which the face's family name (Noto Sans CJK SC) does not use.
