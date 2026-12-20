"""Builds the bundled Noto faces from pinned upstream files: the default
set (crates/zonks/assets/fonts/core: Noto Sans, Noto Serif and Noto Sans
Mono, the `bundled-fonts` feature) and the coverage fallbacks of the default
`fallback-fonts` feature (crates/zonks/assets/fonts/noto).

Run once per refresh (network through the HTTP proxy; urllib honours
HTTPS_PROXY), with the pinned fontTools:

    uv run --no-project --with fonttools==4.68.0 python -I tools/noto-fonts/build.py

Downloads land in target/noto-sources/ and are checked against the SHA-256
values below; the outputs are written to crates/zonks/assets/fonts/{core,noto}/
and their sizes and SHA-256 printed for the READMEs. Every face is a static
instance (variable sources are instanced at `wdth` 100 and the face's weight,
regular 400 or bold 700, with the instance's names and weight class),
without hinting (the renderer never rasterizes) and without the control
characters (C0, DEL, C1: the output draws them as U+FFFD, so no face may
measure them as their own glyphs).

Layout: every face keeps only what zonks's shaping can reach
(`trim_layout`). zonks shapes with harfrust, horizontally, with no user
features and no buffer language (`text::fonts::Face::shape_plan` passes
`&[]`; harfrust's `guess_segment_properties` sets no language). So the
faces keep the features harfrust applies on its own (`HARFRUST_FEATURES`)
and only each script's default language system (and a `dflt` one), and
lose the glyphs only the other features (`smcp`, `onum`, `aalt`, `vert`,
`ssty`, ...) or the language-specific `locl` forms reach. Noto Sans Math
loses its MATH table, which zonks never reads (`math::metrics` uses no
MATH table). The character set is not trimmed: a label may name any
supplied family, so every character a face covers stays reachable. Rebuild
with more features or language systems if zonks ever passes user features,
sets a buffer language or shapes vertically.

Character sets: the default faces keep every character of their source but
the Devanagari blocks (`DEVANAGARI`): Noto Sans, Serif and Sans Mono are the
Latin/Greek/Cyrillic members of Noto, so what remains is Latin, Greek,
Cyrillic, their combining marks, punctuation and symbols. Noto Sans' own
Devanagari moves to the Noto fallbacks as a face of its own
(`devanagari_unicodes`), so the `fallback-fonts` build covers what the full Noto Sans
covers. That face is renamed Noto Sans Devanagari (`RENAMED`, Google's
name for Noto's Devanagari face; the OFL allows it, Noto has no Reserved
Font Name): under Noto Sans' own names it would be a second upright 400
face of the Noto Sans family, which CSS matching may pick for a Noto Sans
label. The CJK face is subset to `cjk_unicodes`, Noto Sans Arabic to its
Arabic blocks (`arabic_unicodes`: its Latin, punctuation and symbols would
take characters from the other faces); the other fallbacks keep their whole
character set.

Line metrics: the default faces get Arial's line metrics (`LINE_METRICS`,
written to hhea and OS/2 sTypo*; `set_line_metrics`). Mermaid's spacing
constants assume Arial's line box, and upstream Noto's (1.362 em) made every
line-height-driven diagram taller. Accented capitals reach about 0.039 em above
the ascent and ordinary descenders 0.028 em below the descent, as in Arial;
SVG text is never clipped. The fallbacks keep their upstream metrics.
"""
import hashlib
import io
import pathlib
import sys
import urllib.request

import fontTools
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

FONTTOOLS = "4.68.0"
GOOGLE_FONTS = "https://raw.githubusercontent.com/google/fonts/cc5661d43cd4f9aad5567033a8e15ca28dc35c86/ofl"
NOTO_CJK = "https://raw.githubusercontent.com/notofonts/noto-cjk/523d033d6cb47f4a80c58a35753646f5c3608a78"  # tag Sans2.004

# name -> (url, SHA-256)
SOURCES = {
    "NotoSans[wdth,wght].ttf": (
        f"{GOOGLE_FONTS}/notosans/NotoSans%5Bwdth,wght%5D.ttf",
        "bfb7bb691513f12e734dc346c03a03f784912432d7e3fa8e56efcf906fe86b3d",
    ),
    "NotoSans-Italic[wdth,wght].ttf": (
        f"{GOOGLE_FONTS}/notosans/NotoSans-Italic%5Bwdth,wght%5D.ttf",
        "58e6e0ebd1931b29a365aa2d3e2ee9a9e831a3af7cf3ad1462d4e72154f0b291",
    ),
    "NotoSerif[wdth,wght].ttf": (
        f"{GOOGLE_FONTS}/notoserif/NotoSerif%5Bwdth,wght%5D.ttf",
        "4d8e6761424656867019081a1a01336f3cb086982682698714054fc33f782713",
    ),
    "NotoSerif-Italic[wdth,wght].ttf": (
        f"{GOOGLE_FONTS}/notoserif/NotoSerif-Italic%5Bwdth,wght%5D.ttf",
        "e87acbc6c0efd0d9a20d6a8cbbda2b266c14be3a3a6f5af8ec9d7b2460570ad1",
    ),
    "NotoSansMono[wdth,wght].ttf": (
        f"{GOOGLE_FONTS}/notosansmono/NotoSansMono%5Bwdth,wght%5D.ttf",
        "2cb2adb378a8f574213e23df697050b83c54c27df465a2015552740b2769a081",
    ),
    "NotoSansMath-Regular.ttf": (
        f"{GOOGLE_FONTS}/notosansmath/NotoSansMath-Regular.ttf",
        "3f495fe933c06786e4d5f6d86b8ee70b6753a68ee3b9d87528726de0f6e2c47d",
    ),
    "NotoEmoji[wght].ttf": (
        f"{GOOGLE_FONTS}/notoemoji/NotoEmoji%5Bwght%5D.ttf",
        "de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551",
    ),
    "NotoSansSymbols[wght].ttf": (
        f"{GOOGLE_FONTS}/notosanssymbols/NotoSansSymbols%5Bwght%5D.ttf",
        "f7e7e04b4a24b6c78893d50cbfd2b2f6cae49617ab047bfef668d252adb128f7",
    ),
    "NotoSansSymbols2-Regular.ttf": (
        f"{GOOGLE_FONTS}/notosanssymbols2/NotoSansSymbols2-Regular.ttf",
        "7d5fb73b7ca67a6798101741f5d280a3d016a56a197afcd4199dbb57b4b82a21",
    ),
    "NotoSansHebrew[wdth,wght].ttf": (
        f"{GOOGLE_FONTS}/notosanshebrew/NotoSansHebrew%5Bwdth,wght%5D.ttf",
        "7ef36a2c3593758cdb622e1bdef4f84523e92fbc3ccc667438dd80ff54c2de88",
    ),
    "NotoSansArabic[wdth,wght].ttf": (
        f"{GOOGLE_FONTS}/notosansarabic/NotoSansArabic%5Bwdth,wght%5D.ttf",
        "63111b5b2e074dd48cc67692e0a2726d86ee94c1c37fe8598257b7b4e87e869e",
    ),
    "NotoSansCoptic-Regular.ttf": (
        f"{GOOGLE_FONTS}/notosanscoptic/NotoSansCoptic-Regular.ttf",
        "51990af1bb0df7be8bfe98fda97769cecfa36eee15381e5504df400276abd735",
    ),
    "NotoSansCJKsc-Regular.otf": (
        f"{NOTO_CJK}/Sans/OTF/SimplifiedChinese/NotoSansCJKsc-Regular.otf",
        "2c76254f6fc379fddfce0a7e84fb5385bb135d3e399294f6eeb6680d0365b74b",
    ),
    # The licenses, copied next to the faces.
    "OFL-NotoSans.txt": (f"{GOOGLE_FONTS}/notosans/OFL.txt", "cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a"),
    "OFL-NotoSerif.txt": (f"{GOOGLE_FONTS}/notoserif/OFL.txt", "cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a"),
    "OFL-NotoSansMono.txt": (f"{GOOGLE_FONTS}/notosansmono/OFL.txt", "cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a"),
    "OFL-NotoSansMath.txt": (f"{GOOGLE_FONTS}/notosansmath/OFL.txt", "403a95275b469061b7d4371c328e0ada3bc7d63328abe2e88aad5cd243b2fe21"),
    "OFL-NotoEmoji.txt": (f"{GOOGLE_FONTS}/notoemoji/OFL.txt", "500bb1ccf43df7bbb522112f9133a52b16e1c35e809632f5d8609b179152de5b"),
    "OFL-NotoSansSymbols.txt": (f"{GOOGLE_FONTS}/notosanssymbols/OFL.txt", "b118dd41337806a5d4797052c77caf3bd096aed783e5eb21b4d11154351e1ac0"),
    "OFL-NotoSansSymbols2.txt": (f"{GOOGLE_FONTS}/notosanssymbols2/OFL.txt", "b118dd41337806a5d4797052c77caf3bd096aed783e5eb21b4d11154351e1ac0"),
    "OFL-NotoSansHebrew.txt": (f"{GOOGLE_FONTS}/notosanshebrew/OFL.txt", "9b9fe028b5ba74d231659a1bbaf0ed09b11e759d1ca6a070999e16d151616b47"),
    "OFL-NotoSansArabic.txt": (f"{GOOGLE_FONTS}/notosansarabic/OFL.txt", "07fc70bfeb985cc1a87a8587d0a0c80bab11c86c9dc3fd95b6f0cb332f983e96"),
    "OFL-NotoSansCoptic.txt": (f"{GOOGLE_FONTS}/notosanscoptic/OFL.txt", "322570ceef6e9935b2422470682e42481903eb444fc416455c32c2c3c888c78c"),
    "OFL-NotoSansCJK.txt": (
        f"{NOTO_CJK}/LICENSE",
        "6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2",
    ),
}

# The licenses of each output directory.
LICENSES = {
    "core": ["OFL-NotoSans.txt", "OFL-NotoSerif.txt", "OFL-NotoSansMono.txt"],
    "noto": [
        "OFL-NotoSans.txt",
        "OFL-NotoSansArabic.txt",
        "OFL-NotoSansMath.txt",
        "OFL-NotoEmoji.txt",
        "OFL-NotoSansSymbols.txt",
        "OFL-NotoSansSymbols2.txt",
        "OFL-NotoSansHebrew.txt",
        "OFL-NotoSansCoptic.txt",
        "OFL-NotoSansCJK.txt",
    ],
}

# The default set's order (`fonts::default()`) and the Noto fallbacks'
# (`fonts::FALLBACK_FILES`): (directory, output, source, axis location of the
# static instance or None, character set: None for all, or "core",
# "devanagari", "arabic" or "cjk").
REGULAR = {"wdth": 100, "wght": 400}
BOLD = {"wdth": 100, "wght": 700}
FACES = [
    ("core", "NotoSans-Regular.ttf", "NotoSans[wdth,wght].ttf", REGULAR, "core"),
    ("core", "NotoSans-Bold.ttf", "NotoSans[wdth,wght].ttf", BOLD, "core"),
    ("core", "NotoSans-Italic.ttf", "NotoSans-Italic[wdth,wght].ttf", REGULAR, "core"),
    ("core", "NotoSans-BoldItalic.ttf", "NotoSans-Italic[wdth,wght].ttf", BOLD, "core"),
    ("core", "NotoSerif-Regular.ttf", "NotoSerif[wdth,wght].ttf", REGULAR, "core"),
    ("core", "NotoSerif-Bold.ttf", "NotoSerif[wdth,wght].ttf", BOLD, "core"),
    ("core", "NotoSerif-Italic.ttf", "NotoSerif-Italic[wdth,wght].ttf", REGULAR, "core"),
    ("core", "NotoSerif-BoldItalic.ttf", "NotoSerif-Italic[wdth,wght].ttf", BOLD, "core"),
    ("core", "NotoSansMono-Regular.ttf", "NotoSansMono[wdth,wght].ttf", REGULAR, "core"),
    ("core", "NotoSansMono-Bold.ttf", "NotoSansMono[wdth,wght].ttf", BOLD, "core"),
    # Before Noto Sans Math: the math face maps 62 Arabic letters and digits
    # (Arabic mathematical notation) without their joining forms.
    ("noto", "NotoSansArabic-Regular.ttf", "NotoSansArabic[wdth,wght].ttf", REGULAR, "arabic"),
    ("noto", "NotoSansMath-Regular.ttf", "NotoSansMath-Regular.ttf", None, None),
    ("noto", "NotoSansDevanagari-Regular.ttf", "NotoSans[wdth,wght].ttf", REGULAR, "devanagari"),
    ("noto", "NotoEmoji-Regular.ttf", "NotoEmoji[wght].ttf", {"wght": 400}, None),
    ("noto", "NotoSansSymbols-Regular.ttf", "NotoSansSymbols[wght].ttf", {"wght": 400}, None),
    ("noto", "NotoSansSymbols2-Regular.ttf", "NotoSansSymbols2-Regular.ttf", None, None),
    # The Hebrew source's default instance is Thin: instanced as the
    # default faces are, with the regular names and weight class.
    ("noto", "NotoSansHebrew-Regular.ttf", "NotoSansHebrew[wdth,wght].ttf", REGULAR, None),
    ("noto", "NotoSansCoptic-Regular.ttf", "NotoSansCoptic-Regular.ttf", None, None),
    ("noto", "NotoSansCJKsc-Regular-subset.otf", "NotoSansCJKsc-Regular.otf", None, "cjk"),
]

# The line metrics of the default faces, in em: (ascent, descent, line gap),
# Arial's (and Liberation Sans') hhea values, the line box Mermaid's spacing
# constants assume (1.150 em: 14/16/18 px at 12/14/16 px). Upstream Noto is
# 1.069, 0.293, 0 (1.362 em). Noto Serif and Noto Sans Mono get the same
# numbers (Liberation Mono's 0.833 + 0.300 gives the same whole pixels).
LINE_METRICS = (0.905, 0.212, 0.033)


def set_line_metrics(font):
    """Writes `LINE_METRICS` to hhea and OS/2 sTypo*. The faces set
    USE_TYPO_METRICS, so every engine reads the same numbers; usWin* keep
    their upstream values (the glyph bounds, Windows' clipping box), which no
    engine reads while USE_TYPO_METRICS is set."""
    os2 = font["OS/2"]
    assert os2.version >= 4 and os2.fsSelection & (1 << 7), "USE_TYPO_METRICS expected"
    ascent, descent, gap = (round(v * font["head"].unitsPerEm) for v in LINE_METRICS)
    hhea = font["hhea"]
    hhea.ascent, hhea.descent, hhea.lineGap = ascent, -descent, gap
    os2.sTypoAscender, os2.sTypoDescender, os2.sTypoLineGap = ascent, -descent, gap


# The Devanagari blocks (Devanagari, Vedic Extensions, Devanagari Extended):
# the only script of the sources outside Latin, Greek and Cyrillic.
DEVANAGARI = set(range(0x0900, 0x0980)) | set(range(0x1CD0, 0x1D00)) | set(range(0xA8E0, 0xA900))


def devanagari_unicodes():
    """The Devanagari face: the Devanagari blocks, the joiners (they stay
    with their base character) and the dotted circle (the shaper's base of
    a mark without one)."""
    return DEVANAGARI | {0x200C, 0x200D, 0x25CC}

# The Arabic blocks (Arabic, Arabic Supplement, Arabic Extended-B and -A,
# the presentation forms A and B but U+FEFF, Arabic Extended-C).
ARABIC = (
    set(range(0x0600, 0x0700))
    | set(range(0x0750, 0x0780))
    | set(range(0x0870, 0x0900))
    | set(range(0xFB50, 0xFE00))
    | set(range(0xFE70, 0xFEFF))
    | set(range(0x10EC0, 0x10F00))
)


def arabic_unicodes():
    """The Arabic face: the Arabic blocks, the joiners (they stay with their
    base character), the combining grapheme joiner and the dotted circle.
    Its Latin, punctuation and symbols stay out, so no character outside
    Arabic changes face (the source's U+221A would take the square root
    from Noto Sans Math)."""
    return ARABIC | {0x034F, 0x200C, 0x200D, 0x25CC}


# Faces renamed from their source's family: output -> (family, PostScript
# family prefix). Only the names change: the family (name ID 1, and 16 if
# present), the full and PostScript names (4, 6), the unique ID (3) and
# the variations PostScript prefix (25) take the new family where they
# hold the source's (`Noto Sans`, `NotoSans`).
RENAMED = {
    "NotoSansDevanagari-Regular.ttf": ("Noto Sans Devanagari", "NotoSansDevanagari"),
}
RENAMED_IDS = (1, 3, 4, 6, 16, 25)


def rename(font, family, prefix):
    old_family = font["name"].getDebugName(16) or font["name"].getDebugName(1)
    old_prefix = font["name"].getDebugName(6).split("-")[0]
    for record in font["name"].names:
        if record.nameID in RENAMED_IDS:
            text = record.toUnicode()
            if record.nameID in (3, 6, 25):
                text = text.replace(old_prefix, prefix)
            else:
                text = text.replace(old_family, family)
            record.string = text
    for name_id in RENAMED_IDS:
        text = font["name"].getDebugName(name_id)
        if text is not None:
            assert (prefix if name_id in (3, 6, 25) else family) in text, (name_id, text)


# Copyright notices the upstream license file lacks (from the font's name
# table), prepended so the license file is self-contained.
COPYRIGHT = {
    "OFL-NotoSansCJK.txt": "Copyright © 2014-2021 Adobe (http://www.adobe.com/), "
    "with Reserved Font Name 'Source'.\n\n",
}

# CJK characters of the Mermaid sample corpus outside
# the standard sets below.
CORPUS_CJK = "こちにはぼんカタナ㌕世主交京人光大头子审尾强执批提日本束東梁熊申界确管结美茹行語认请负责阿静"


def legacy_set(codec, rows, cells=range(0xA1, 0xFF)):
    """The characters of a two-byte EUC code set's rows (undefined cells skipped)."""
    out = set()
    for row in rows:
        for cell in cells:
            try:
                out.add(ord(bytes([row, cell]).decode(codec)))
            except UnicodeDecodeError:
                pass
    return out


def cjk_unicodes():
    """The CJK subset: CJK punctuation, kana, Hangul compatibility jamo,
    halfwidth and fullwidth forms; the level-1 ideographs of GB 2312
    (3,755) and JIS X 0208 (2,965); the 2,350 Hangul syllables of KS X 1001;
    and the corpus characters."""
    out = set()
    for lo, hi in [
        (0x3000, 0x303F),  # CJK symbols and punctuation
        (0x3040, 0x309F),  # Hiragana
        (0x30A0, 0x30FF),  # Katakana
        (0x3130, 0x318F),  # Hangul compatibility jamo
        (0x31F0, 0x31FF),  # Katakana phonetic extensions
        (0xFF00, 0xFFEF),  # Halfwidth and fullwidth forms
    ]:
        out.update(range(lo, hi + 1))
    out |= legacy_set("gb2312", range(0xB0, 0xD8))  # GB 2312 level 1 (rows 16-55)
    out |= legacy_set("euc_jp", range(0xB0, 0xD0))  # JIS X 0208 level 1 (rows 16-47)
    out |= legacy_set("euc_kr", range(0xB0, 0xC9))  # KS X 1001 Hangul (rows 16-40)
    out.update(ord(c) for c in CORPUS_CJK)
    return out


# The features harfrust 0.16 applies without user features in horizontal
# text (`planner::collect_features` and the shapers' `collect_features`):
# the common, horizontal and direction features, automatic fractions,
# `rand`, `trak`, HarfBuzz's own `Harf`/`Buzz` tags, and the features of the
# Arabic, Indic, Khmer, Myanmar, USE and Hangul shapers. Recheck on a
# harfrust upgrade.
HARFRUST_FEATURES = sorted(
    {
        *("rvrn", "ltra", "ltrm", "rtla", "rtlm", "frac", "numr", "dnom", "rand", "trak", "Harf", "HARF", "Buzz", "BUZZ"),
        *("abvm", "blwm", "ccmp", "locl", "mark", "mkmk", "rlig"),
        *("calt", "clig", "curs", "dist", "kern", "liga", "rclt"),
        *("isol", "fina", "fin2", "fin3", "medi", "med2", "init", "mset", "stch"),
        *("nukt", "akhn", "rphf", "rkrf", "pref", "blwf", "abvf", "half", "pstf", "vatu", "cjct", "cfar"),
        *("pres", "abvs", "blws", "psts", "haln"),
        *("ljmo", "vjmo", "tjmo"),
    }
)


def trim_layout(font):
    """Drops the language systems but `dflt` from GSUB and GPOS: without a
    buffer language harfrust selects a script's default language system (or
    one tagged `dflt`), never another."""
    for tag in ("GSUB", "GPOS"):
        if tag in font and font[tag].table.ScriptList:
            for record in font[tag].table.ScriptList.ScriptRecord:
                kept = [r for r in record.Script.LangSysRecord if r.LangSysTag == "dflt"]
                record.Script.LangSysRecord = kept
                record.Script.LangSysCount = len(kept)


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fetch(cache, name):
    url, digest = SOURCES[name]
    path = cache / name
    if not path.exists():
        print(f"fetch {url}", file=sys.stderr)
        with urllib.request.urlopen(url) as response:
            data = response.read()
        path.write_bytes(data)
    actual = sha256(path)
    if actual != digest:
        sys.exit(f"{name}: SHA-256 {actual} differs from the pinned {digest}")
    return path, actual


def instance(source, location):
    """The static instance of `source` at `location` (the font itself
    without one), reloaded: subsetting an instance in memory fails."""
    font = TTFont(source, recalcTimestamp=False)
    if location is None:
        return font
    if "wdth" in location:
        # The default faces: the names and weight class of the instance.
        # The italic sources' PostScript prefix is `NotoSansItalic`; as the
        # upstream static faces, the instances are `NotoSans-Italic`.
        name = font["name"]
        prefix = name.getDebugName(25)
        if prefix and prefix.endswith("Italic"):
            name.setName(prefix.removesuffix("Italic"), 25, 3, 1, 0x409)
        font = instancer.instantiateVariableFont(font, location, static=True, updateFontNames=True)
        font["OS/2"].usWeightClass = location["wght"]
    else:
        font = instancer.instantiateVariableFont(font, location, static=True)
    buffer = io.BytesIO()
    font.save(buffer)
    buffer.seek(0)
    return TTFont(buffer, recalcTimestamp=False)


def build(source, location, unicodes, out, renamed=None):
    font = instance(source, location)
    cmap = set(font.getBestCmap())
    if unicodes == "core":
        wanted = cmap - DEVANAGARI
    elif unicodes == "devanagari":
        wanted = cmap & devanagari_unicodes()
    elif unicodes == "arabic":
        wanted = cmap & arabic_unicodes()
    elif unicodes == "cjk":
        wanted = cmap & cjk_unicodes()
    else:
        wanted = cmap
    wanted -= set(range(0x20)) | set(range(0x7F, 0xA0))
    trim_layout(font)
    options = subset.Options()
    options.layout_features = HARFRUST_FEATURES
    options.drop_tables = [*options.drop_tables, "MATH"]
    options.name_IDs = ["*"]
    options.name_languages = ["*"]
    options.name_legacy = True
    options.notdef_outline = True
    options.hinting = False
    options.legacy_kern = True
    options.prune_unicode_ranges = True
    subsetter = subset.Subsetter(options=options)
    subsetter.populate(unicodes=sorted(wanted))
    subsetter.subset(font)
    if renamed:
        rename(font, *renamed)
    if unicodes == "core":
        set_line_metrics(font)
    font.recalcTimestamp = False
    font.save(out)
    return len(wanted)


def main():
    if fontTools.version != FONTTOOLS:
        sys.exit(f"fontTools {FONTTOOLS} required, found {fontTools.version}")
    root = pathlib.Path(__file__).resolve().parents[2]
    cache = root / "target" / "noto-sources"
    cache.mkdir(parents=True, exist_ok=True)
    fonts = root / "crates" / "zonks" / "assets" / "fonts"
    for name in SOURCES:
        path, digest = fetch(cache, name)
        print(f"source {name} {path.stat().st_size} {digest}")
    for directory, names in LICENSES.items():
        (fonts / directory).mkdir(parents=True, exist_ok=True)
        for name in names:
            notice = COPYRIGHT.get(name, "").encode()
            (fonts / directory / name).write_bytes(notice + (cache / name).read_bytes())
    for directory, out, source, location, unicodes in FACES:
        path = fonts / directory / out
        count = build(cache / source, location, unicodes, path, RENAMED.get(out))
        print(f"face {directory}/{out} {path.stat().st_size} {sha256(path)} chars={count}")


if __name__ == "__main__":
    main()
