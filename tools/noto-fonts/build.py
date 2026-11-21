"""Builds the faces of the opt-in `noto` font feature
(crates/zonks/assets/fonts/noto) from pinned upstream files.

Run once per refresh (network through the HTTP proxy; urllib honours
HTTPS_PROXY), with the pinned fontTools:

    uv run --no-project --with fonttools==4.68.0 python -I tools/noto-fonts/build.py

Downloads land in target/noto-sources/ and are checked against the SHA-256
values below; the outputs are written to crates/zonks/assets/fonts/noto/
and their sizes and SHA-256 printed for the README. Every face is a static
instance (variable sources are instanced at their regular default), without
hinting (the renderer never rasterizes), with all layout features and
without the control characters (C0, DEL, C1: the output draws them as
U+FFFD, so no face may measure them as their own glyphs). Only the CJK face
is subset further, to the character set of `cjk_unicodes`.
"""
import hashlib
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
    "NotoSansCJKsc-Regular.otf": (
        f"{NOTO_CJK}/Sans/OTF/SimplifiedChinese/NotoSansCJKsc-Regular.otf",
        "2c76254f6fc379fddfce0a7e84fb5385bb135d3e399294f6eeb6680d0365b74b",
    ),
    # The licenses, copied next to the faces.
    "OFL-NotoSans.txt": (f"{GOOGLE_FONTS}/notosans/OFL.txt", "cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a"),
    "OFL-NotoSansMath.txt": (f"{GOOGLE_FONTS}/notosansmath/OFL.txt", "403a95275b469061b7d4371c328e0ada3bc7d63328abe2e88aad5cd243b2fe21"),
    "OFL-NotoEmoji.txt": (f"{GOOGLE_FONTS}/notoemoji/OFL.txt", "500bb1ccf43df7bbb522112f9133a52b16e1c35e809632f5d8609b179152de5b"),
    "OFL-NotoSansSymbols.txt": (f"{GOOGLE_FONTS}/notosanssymbols/OFL.txt", "b118dd41337806a5d4797052c77caf3bd096aed783e5eb21b4d11154351e1ac0"),
    "OFL-NotoSansSymbols2.txt": (f"{GOOGLE_FONTS}/notosanssymbols2/OFL.txt", "b118dd41337806a5d4797052c77caf3bd096aed783e5eb21b4d11154351e1ac0"),
    "OFL-NotoSansCJK.txt": (
        f"{NOTO_CJK}/LICENSE",
        "6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2",
    ),
}

# output -> (source, axis location of the static instance or None, unicodes or None for all)
FACES = [
    ("NotoSansMath-Regular.ttf", "NotoSansMath-Regular.ttf", None, None),
    ("NotoSans-Regular.ttf", "NotoSans[wdth,wght].ttf", {"wdth": 100, "wght": 400}, None),
    ("NotoEmoji-Regular.ttf", "NotoEmoji[wght].ttf", {"wght": 400}, None),
    ("NotoSansSymbols-Regular.ttf", "NotoSansSymbols[wght].ttf", {"wght": 400}, None),
    ("NotoSansSymbols2-Regular.ttf", "NotoSansSymbols2-Regular.ttf", None, None),
    ("NotoSansCJKsc-Regular-subset.otf", "NotoSansCJKsc-Regular.otf", None, "cjk"),
]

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


def build(source, location, unicodes, out):
    font = TTFont(source, recalcTimestamp=False)
    if location is not None:
        font = instancer.instantiateVariableFont(font, location, static=True)
    cmap = font.getBestCmap()
    wanted = set(cmap) if unicodes is None else cjk_unicodes() & set(cmap)
    wanted -= set(range(0x20)) | set(range(0x7F, 0xA0))
    options = subset.Options()
    options.layout_features = ["*"]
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
    font.recalcTimestamp = False
    font.save(out)
    return len(wanted)


def main():
    if fontTools.version != FONTTOOLS:
        sys.exit(f"fontTools {FONTTOOLS} required, found {fontTools.version}")
    root = pathlib.Path(__file__).resolve().parents[2]
    cache = root / "target" / "noto-sources"
    cache.mkdir(parents=True, exist_ok=True)
    out_dir = root / "crates" / "zonks" / "assets" / "fonts" / "noto"
    out_dir.mkdir(parents=True, exist_ok=True)
    for name in SOURCES:
        path, digest = fetch(cache, name)
        print(f"source {name} {path.stat().st_size} {digest}")
    for name in SOURCES:
        if name.startswith("OFL-"):
            notice = COPYRIGHT.get(name, "").encode()
            (out_dir / name).write_bytes(notice + (cache / name).read_bytes())
    for out, source, location, unicodes in FACES:
        path = out_dir / out
        count = build(cache / source, location, unicodes, path)
        print(f"face {out} {path.stat().st_size} {sha256(path)} chars={count}")


if __name__ == "__main__":
    main()
