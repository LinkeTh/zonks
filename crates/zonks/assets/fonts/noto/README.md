# Noto coverage fallbacks (`fallback-fonts` feature)

With the cargo feature `fallback-fonts` (on by default; `zonks/fallback-fonts`, forwarded by `zonks-cli`'s
`fallback-fonts`; `noto` is its former name), `fonts::default()` appends
these faces after the ten default files ([`../core`](../README.md)). They only extend coverage: generic families and
the aliased names resolve to the default faces. A character the label's family list lacks takes a face that covers it
(`text::fonts::FontBook::fallback_face`), resolved per character (marks, joiners and variation selectors stay with
their base): these fallback faces before the faces of the other default families (so `→`, `∈` or `∞` in a Noto Sans
or Noto Serif label come from Noto Sans Math, not from Noto Sans Mono), then the requested style, the nearest weight
and supply order. The rule follows the family names, not the feature: the default families are those the generic
families resolve to, so the same files passed in by a host (`Options.fonts`, `--font`, in this order) draw the same. Without the feature, emoji, CJK, Hangul, Arabic, Devanagari, Hebrew, Coptic and the math symbols the default faces lack draw
as the missing glyph (a `missing-glyph` warning).

Built by [`tools/noto-fonts/build.py`](../../../../../tools/noto-fonts/build.py) (pinned upstream files and
SHA-256, fontTools 4.68.0): static instances (variable sources instanced at their regular default), no hinting, the
control characters dropped (the output draws them as U+FFFD), and only the layout features and language systems
zonks's shaping can reach kept, without Noto Sans Math's MATH table (the layout trim of [`../README.md`](../README.md);
it takes the CJK subset from 2,592,704 to 1,442,616 bytes and Noto Sans Math from 597,068 to 375,880: their
`aalt`/`vert`/`fwid` and Japanese, Korean and Traditional Chinese `locl` forms and their `ssty` script variants and
MATH size variants are unreachable). Regular weight only: bold and
italic text in these scripts is synthesized and keeps the regular advances; `embed_fonts` declares the faces with
their own regular descriptors, so viewers synthesize the same way.

| File (supply order)                | Source                                                          |   Bytes | SHA-256                                                            |
|------------------------------------|-----------------------------------------------------------------|--------:|--------------------------------------------------------------------|
| `NotoSansArabic-Regular.ttf`       | google/fonts `ofl/notosansarabic` (`wdth` 100, `wght` 400), subset |  133120 | `4323cfc6ef5ed23873fc8f715400cdd942cbbfe98450a5ba34dc714c0eacfe54` |
| `NotoSansMath-Regular.ttf`         | google/fonts `ofl/notosansmath`                                 |  375880 | `2a8e5041245c22d0d70d92ea611a118cb6d8335507fd56f91acbde9ebad39d12` |
| `NotoSansDevanagari-Regular.ttf`   | google/fonts `ofl/notosans` (`wdth` 100, `wght` 400), subset    |  153928 | `e107bda5619120d97572b387a903d97874473e05c24fcab7ebacd406d26c5454` |
| `NotoEmoji-Regular.ttf`            | google/fonts `ofl/notoemoji` (monochrome, `wght` 400)           |  862992 | `8b6b6aa2e79f1835996c563dd1c046ad24117464c065371ce195dc57ccfe45dc` |
| `NotoSansSymbols-Regular.ttf`      | google/fonts `ofl/notosanssymbols` (`wght` 400)                 |  175008 | `5febc38a1cd1048d7d75448518a59de5f531291720a9f34e22e6550df0157b63` |
| `NotoSansSymbols2-Regular.ttf`     | google/fonts `ofl/notosanssymbols2`                             |  676792 | `1f9316def9be69d901b6d135355d6e94deaab21733d1bfa21819746b38972114` |
| `NotoSansHebrew-Regular.ttf`       | google/fonts `ofl/notosanshebrew` (`wdth` 100, `wght` 400)      |   43916 | `7845915bfff338118561b54379f5d75421cb38515eb69153a34f8460475ee2f6` |
| `NotoSansCoptic-Regular.ttf`       | google/fonts `ofl/notosanscoptic`                               |   60004 | `fba3b72bf914483bdca6890904f9f61c28521741e4e2fdd7e4829e4e58c201f4` |
| `NotoSansCJKsc-Regular-subset.otf` | noto-cjk `Sans2.004` `Sans/OTF/SimplifiedChinese` (CFF), subset | 1442616 | `7fcf81f52d7e5fec39de6fd30e34ceb4c3bed1613929a686cc92fd4db44e9f4d` |

Total 3,924,256 bytes (3.7 MiB; 2.55 MB with gzip -9, 2.22 MB with brotli 11; without the Arabic face before the layout trim 5,170,660). Upstream pins: google/fonts commit `cc5661d43cd4f9aad5567033a8e15ca28dc35c86`,
notofonts/noto-cjk tag `Sans2.004` (`523d033d6cb47f4a80c58a35753646f5c3608a78`).

Noto Sans Arabic comes first: Noto Sans Math maps 62 Arabic letters and digits (Arabic mathematical notation) without
their joining forms, which would otherwise draw Arabic text unjoined. The Arabic face holds only the Arabic blocks
(U+0600–06FF, U+0750–077F, U+0870–08FF, the presentation forms U+FB50–FDFF and U+FE70–FEFC, U+10EC0–10EFF) with the
joiners, the combining grapheme joiner and the dotted circle, 1,219 characters; the source's Latin, punctuation
and symbols (its `√` would precede the math face's) stay out, so no other character changes face. Its joining and
mark features (`init`, `medi`, `fina`, `rlig`, `mark`, …) are kept; the Urdu, Sindhi and Kashmiri `locl` forms are not
(no buffer language reaches them). The system package's static file is 234,892 bytes. Noto Sans Math comes next so
math symbols and arrows (and other characters several fallbacks have) take the math face, in labels and formulas
alike (the Arabic face has none of them); Noto Sans Mono still draws what no fallback has (most box
drawing). `NotoSansDevanagari-Regular.ttf` is Noto
Sans' Devanagari, which the default faces leave out: the Devanagari blocks (U+0900–097F, U+1CD0–1CFF, U+A8E0–A8FF),
the joiners and the dotted circle (132 characters), so the feature covers what the full Noto Sans covers. The build
renames it Noto Sans Devanagari (PostScript `NotoSansDevanagari-Regular`, Google's name for Noto's Devanagari face;
only the name table differs from the subset): under Noto Sans' names it would be a second upright 400 face of Noto
Sans, which CSS matching could pick for a Noto Sans label. So it is a fallback face like the others, never a face of
the Noto Sans family. Noto Sans Hebrew (462 characters: the Hebrew
block with points and cantillation marks, U+0591–05F4, and the presentation forms U+FB1D–FB4F) is instanced at
`wght` 400 with the regular names and weight class (the source's default instance is Thin); Noto Sans Coptic (516
characters: U+2C80–2CFF, the Coptic letters of the Greek block U+03E2–03EF, the Coptic epact numbers
U+102E0–102FB) is static. Both come after the symbol faces, so punctuation and symbols they share take those; their
Latin and punctuation the default faces draw first. The private-use glyphs Liberation had (U+F001–F00E) are not
covered. The CJK face (Simplified Chinese glyph forms)
holds 7,948 characters: CJK symbols and punctuation (U+3000–303F), Hiragana,
Katakana and its phonetic extensions, Hangul compatibility jamo, halfwidth and fullwidth forms; the level-1 ideographs
of GB 2312 (3,755) and JIS X 0208 (2,965); the 2,350 Hangul syllables of KS X 1001; and the CJK characters of the
checked-in inputs. Other ideographs (GB 2312 level 2, Big5, rarer kanji), other Hangul syllables and scripts outside
these faces (Syriac, other Indic scripts, Thai, …) need an explicitly supplied font (`Options.fonts`, `--font`), which
replaces the whole bundled set.

Licenses: SIL Open Font License 1.1, the files `OFL-*.txt` next to the faces (copied from the sources; `OFL-NotoSansCJK.txt` has the
copyright notice of the font's name table prepended, which the upstream file lacks).
