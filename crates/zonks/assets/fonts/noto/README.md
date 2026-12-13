# Noto coverage fallbacks (`noto` feature)

With the cargo feature `noto` (`zonks/noto`, forwarded by `zonks-cli`'s `noto`), `fonts::default()` appends
these faces after the twelve Liberation files. They only extend coverage: generic families and the metric-compatible
names resolve to Liberation, and a character the label's family list lacks takes the first supplied face that
covers it in the requested style (`text::fonts::FontBook::fallback_face`, supplied order on a tie), resolved per
character (marks, joiners and variation selectors stay with their base). Without the
feature, emoji, CJK, Hangul and the math symbols Liberation lacks draw as the missing glyph
(a `missing-glyph` warning).

Built by [`tools/noto-fonts/build.py`](../../../../../tools/noto-fonts/build.py) (pinned upstream files and
SHA-256, fontTools 4.68.0): static instances (variable sources instanced at their regular default), no hinting, all
layout features kept, the control characters dropped (the output draws them as U+FFFD). Regular weight only: bold and
italic text in these scripts is synthesized and keeps the regular advances; `embed_fonts` declares the faces with
their own regular descriptors, so viewers synthesize the same way.

| File (supply order)                | Source                                                          |   Bytes | SHA-256                                                            |
|------------------------------------|-----------------------------------------------------------------|--------:|--------------------------------------------------------------------|
| `NotoSansMath-Regular.ttf`         | google/fonts `ofl/notosansmath`                                 |  597068 | `1f8382a6b6f0498896a3c48094f5cec688738a2db0e95a4b42156ec6a9f8a2c2` |
| `NotoSans-Regular.ttf`             | google/fonts `ofl/notosans` (`wdth` 100, `wght` 400)            |  591076 | `ef6174d7ced669314a1ab3f22996a89d34cd7a72ca209e77586856d3ca15c0bb` |
| `NotoEmoji-Regular.ttf`            | google/fonts `ofl/notoemoji` (monochrome, `wght` 400)           |  862992 | `8b6b6aa2e79f1835996c563dd1c046ad24117464c065371ce195dc57ccfe45dc` |
| `NotoSansSymbols-Regular.ttf`      | google/fonts `ofl/notosanssymbols` (`wght` 400)                 |  175372 | `48ffa5367b14cc5a835dfd8b7ae3f67bfed630bfd02f813d9257467e95a4995f` |
| `NotoSansSymbols2-Regular.ttf`     | google/fonts `ofl/notosanssymbols2`                             |  677144 | `2d282a08112cd86139fb7c915935004e80c07b4a43bd37bee3a0abe14a51edfc` |
| `NotoSansCJKsc-Regular-subset.otf` | noto-cjk `Sans2.004` `Sans/OTF/SimplifiedChinese` (CFF), subset | 2592704 | `4c17f32fa0d57ba6422c5941412b1ca37b54f51beec8077537fc215989bd1194` |

Total 5,496,356 bytes (5.2 MiB). Upstream pins: google/fonts commit `cc5661d43cd4f9aad5567033a8e15ca28dc35c86`,
notofonts/noto-cjk tag `Sans2.004` (`523d033d6cb47f4a80c58a35753646f5c3608a78`).

Noto Sans Math comes first so math symbols (and other characters both faces have) take the math face. The CJK face (Simplified Chinese glyph forms)
holds 7,948 characters: CJK symbols and punctuation (U+3000–303F), Hiragana,
Katakana and its phonetic extensions, Hangul compatibility jamo, halfwidth and fullwidth forms; the level-1 ideographs
of GB 2312 (3,755) and JIS X 0208 (2,965); the 2,350 Hangul syllables of KS X 1001; and the CJK characters of the
checked-in inputs. Other ideographs (GB 2312 level 2, Big5, rarer kanji), other Hangul syllables and scripts outside
these faces (Arabic, Hebrew, Indic, Thai, …) need an explicitly supplied font (`Options.fonts`, `--font`), which
replaces the whole bundled set.

Licenses: SIL Open Font License 1.1, the files `OFL-*.txt` next to the faces (copied from the sources; `OFL-NotoSansCJK.txt` has the
copyright notice of the font's name table prepended, which the upstream file lacks).
