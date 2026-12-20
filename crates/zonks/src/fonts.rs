//! The fonts a render measures and draws with. Nothing is discovered from
//! the host: a [`FontSet`] is the entire font universe of a session.
//!
//! [`default()`] is the bundled set (Noto Sans and Noto Serif in regular,
//! bold, italic and bold italic, Noto Sans Mono in regular and bold; with
//! the default `fallback-fonts` feature also the Noto coverage fallbacks
//! after them), read in
//! place from the binary and shared. Without the `bundled-fonts` feature it
//! is empty: text then fails until the caller supplies fonts
//! ([`FontSet::new`]).
//! [`FontSet::database`] gives the same faces as a [`fontdb::Database`] that
//! resolves family names as zonks does (the generic families and the
//! common font names resolve to the Noto families).
use crate::text::fonts::{FaceSet, FontBook, FontFile};
use std::sync::{Arc, LazyLock, OnceLock};

/// The `fontdb` crate zonks uses, so callers building a preview
/// resolve fonts with the same version.
pub use fontdb;

/// A shared, immutable set of font files (TrueType/OpenType bytes). Cloning
/// is cheap; parsed forms are built once per set and shared by every
/// session using it.
#[derive(Clone)]
pub struct FontSet {
    inner: Arc<Inner>,
}

struct Inner {
    files: Vec<FontFile>,
    faces: OnceLock<Result<FaceSet, String>>,
    database: OnceLock<Arc<fontdb::Database>>,
}

impl std::fmt::Debug for FontSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontSet").field("fonts", &self.inner.files.len()).finish()
    }
}

impl FontSet {
    /// A set of exactly these font files; explicit fonts replace the
    /// bundled ones entirely.
    ///
    /// A character a label's families lack is drawn with another face of
    /// the set that covers it: first the faces outside the standard
    /// families (the families the generic `sans-serif`, `serif` and
    /// `monospace` resolve to: Noto Sans, Noto Serif, Noto Sans Mono), then
    /// those of the standard families; among equals the requested style,
    /// then the nearest weight, then the order given here. So the Noto
    /// fallbacks ([`FALLBACK_FILES`]) passed after the default faces draw as
    /// the bundled `fallback-fonts` set does, and in a set without the standard
    /// families the order given decides.
    pub fn new(fonts: Vec<Vec<u8>>) -> Self {
        Self::of(fonts.into_iter().map(|bytes| FontFile::Owned(Arc::new(bytes))).collect())
    }

    fn of(files: Vec<FontFile>) -> Self {
        Self {
            inner: Arc::new(Inner {
                files,
                faces: OnceLock::new(),
                database: OnceLock::new(),
            }),
        }
    }

    /// Parses the set as a render does: the number of faces, or why the set
    /// cannot be used (unreadable data, more than [`MAX_FONT_FILES`] files
    /// or [`MAX_FONT_BYTES`] bytes, see [`check_sizes`]).
    /// An empty set is valid; text then fails to measure.
    pub fn check(&self) -> anyhow::Result<usize> {
        Ok(self.book()?.database().len())
    }

    /// The font files, in order.
    pub fn bytes(&self) -> impl ExactSizeIterator<Item = &[u8]> + DoubleEndedIterator + Clone {
        self.inner.files.iter().map(FontFile::data)
    }

    /// The faces as a `fontdb` database with zonks's family
    /// resolution: each alias (`Arial`, `Helvetica`, `Courier`,
    /// `Courier New`, `Times`, `Times New Roman`, in their usual and
    /// lower-case spellings) is an extra entry of the faces it stands for,
    /// and the generic `sans-serif`, `serif` and `monospace` families
    /// resolve to Noto Sans, Noto Serif and Noto Sans Mono. Weight
    /// and style matching, synthetic styles and per-glyph fallback remain
    /// the renderer's; a family the set cannot satisfy resolves to nothing,
    /// as it fails in zonks.
    pub fn database(&self) -> Arc<fontdb::Database> {
        self.inner.database.get_or_init(|| Arc::new(self.preview_database())).clone()
    }

    fn preview_database(&self) -> fontdb::Database {
        // Cloning the layout database preserves the identity of each file and
        // collection face, including subsets sharing a PostScript name.
        let mut db = match self.faces() {
            Ok(faces) => faces.database().clone(),
            Err(_) => {
                // The public preview database also exposes readable files in a
                // set that the renderer rejects.
                let mut db = fontdb::Database::new();
                for file in &self.inner.files {
                    db.load_font_source(file.source());
                }
                db
            }
        };
        add_aliases(&mut db);
        db
    }

    /// The face of [`Self::database`] zonks's text layout selects for
    /// the CSS `families` list (aliases and generic families resolved
    /// case-insensitively), CSS `weight` and `italic` (font embedding).
    /// `None` when the set cannot satisfy the list.
    /// Synthetic bold and oblique styles are not represented.
    pub fn face_for(&self, families: &str, weight: u16, italic: bool) -> Option<fontdb::ID> {
        let book = self.book().ok()?;
        let resolved = book.font(families, weight, italic, 16.0).ok()?;
        Some(resolved.face)
    }

    /// The parsed set the text layout uses (built on first use).
    fn faces(&self) -> Result<&FaceSet, &str> {
        self.inner
            .faces
            .get_or_init(|| FaceSet::new(&self.inner.files).map_err(|e| format!("{e:#}")))
            .as_ref()
            .map_err(String::as_str)
    }

    /// The parsed set as the text layout reads it, outside a session (no
    /// caches).
    pub(crate) fn book(&self) -> anyhow::Result<FontBook<'_>> {
        self.faces().map(|faces| FontBook::new(faces, None)).map_err(|e| anyhow::anyhow!("{e}"))
    }
}

/// A render's fonts: the session's set, read through the session's caches
/// (`cache::Caches`). Dereferences to the set.
pub(crate) struct RenderFonts<'a> {
    set: &'a FontSet,
    book: Result<FontBook<'a>, &'a str>,
}

impl<'a> RenderFonts<'a> {
    pub(crate) fn new(set: &'a FontSet, caches: Option<&'a crate::cache::Caches>) -> Self {
        Self {
            set,
            book: set.faces().map(|faces| FontBook::new(faces, caches)),
        }
    }

    /// The parsed set the text layout uses; an error for a set that does
    /// not index.
    pub(crate) fn book(&self) -> anyhow::Result<&FontBook<'a>> {
        self.book.as_ref().map_err(|e| anyhow::anyhow!("{e}"))
    }

    /// Each character of `text` in the CSS `families` list at `weight` and
    /// style, with the face of [`FontSet::database`] the text layout draws
    /// it with (`text::measure::font_runs`, the measurement's own
    /// resolution, so runs the layout shaped in the session are reused).
    pub(crate) fn drawn_faces(&self, families: &str, weight: u16, italic: bool, text: &str) -> anyhow::Result<Vec<(char, fontdb::ID)>> {
        let book = self.book()?;
        let font = book.font(families, weight, italic, 16.0)?;
        let mut out = vec![];
        for run in crate::text::measure::font_runs(book, font, text)?.iter() {
            out.extend(text[run.range.clone()].chars().map(|c| (c, run.face)));
        }
        Ok(out)
    }
}

impl RenderFonts<'_> {
    /// The runs of `text` in the CSS `families` list at `weight`, style and
    /// `size` (px) as the text layout draws them, in logical order: each
    /// byte range with its face and advance (px).
    pub(crate) fn drawn_runs(
        &self,
        families: &str,
        weight: u16,
        italic: bool,
        size: f64,
        text: &str,
    ) -> anyhow::Result<Vec<(std::ops::Range<usize>, fontdb::ID, f64)>> {
        let book = self.book()?;
        let font = book.font(families, weight, italic, size)?;
        Ok(crate::text::measure::font_runs(book, font, text)?
            .iter()
            .map(|run| (run.range.clone(), run.face, run.glyphs.iter().map(|g| run.advance(g, size)).sum()))
            .collect())
    }
}

impl std::ops::Deref for RenderFonts<'_> {
    type Target = FontSet;
    fn deref(&self) -> &FontSet {
        self.set
    }
}

impl From<Vec<Vec<u8>>> for FontSet {
    fn from(fonts: Vec<Vec<u8>>) -> Self {
        Self::new(fonts)
    }
}

impl Default for FontSet {
    fn default() -> Self {
        default()
    }
}

/// The Noto coverage fallbacks of the `fallback-fonts` feature, after the default
/// faces: Arabic, math symbols, Devanagari, monochrome emoji, symbols,
/// Hebrew, Coptic and a CJK subset (`assets/fonts/noto/README.md`).
#[cfg(feature = "fallback-fonts")]
const NOTO: &[&[u8]] = &[
    include_bytes!("../assets/fonts/noto/NotoSansArabic-Regular.ttf"),
    include_bytes!("../assets/fonts/noto/NotoSansMath-Regular.ttf"),
    include_bytes!("../assets/fonts/noto/NotoSansDevanagari-Regular.ttf"),
    include_bytes!("../assets/fonts/noto/NotoEmoji-Regular.ttf"),
    include_bytes!("../assets/fonts/noto/NotoSansSymbols-Regular.ttf"),
    include_bytes!("../assets/fonts/noto/NotoSansSymbols2-Regular.ttf"),
    include_bytes!("../assets/fonts/noto/NotoSansHebrew-Regular.ttf"),
    include_bytes!("../assets/fonts/noto/NotoSansCoptic-Regular.ttf"),
    include_bytes!("../assets/fonts/noto/NotoSansCJKsc-Regular-subset.otf"),
];
#[cfg(all(feature = "bundled-fonts", not(feature = "fallback-fonts")))]
const NOTO: &[&[u8]] = &[];

/// The most font files a set may hold.
pub const MAX_FONT_FILES: usize = 128;
/// The most bytes a set's files may hold together (256 MiB).
pub const MAX_FONT_BYTES: usize = 256 * 1024 * 1024;

/// Checks a set's size limits from its files' lengths alone, as
/// [`FontSet::check`] does first: at most [`MAX_FONT_FILES`] files of at
/// most [`MAX_FONT_BYTES`] together. Lets a host refuse oversized input
/// before it copies the bytes.
pub fn check_sizes(lengths: impl IntoIterator<Item = usize>) -> anyhow::Result<()> {
    let (files, bytes) = lengths
        .into_iter()
        .fold((0usize, 0usize), |(n, sum), len| (n + 1, sum.saturating_add(len)));
    anyhow::ensure!(files <= MAX_FONT_FILES, "at most {MAX_FONT_FILES} fonts are supported");
    anyhow::ensure!(bytes <= MAX_FONT_BYTES, "fonts exceed {} MiB", MAX_FONT_BYTES >> 20);
    Ok(())
}

/// Whether [`default()`] bundles the Noto coverage fallbacks (the default
/// `fallback-fonts` feature).
pub const BUNDLES_FALLBACKS: bool = cfg!(feature = "fallback-fonts");

/// The former name of [`BUNDLES_FALLBACKS`].
#[deprecated(since = "0.3.0", note = "renamed to `BUNDLES_FALLBACKS`")]
pub const BUNDLES_NOTO: bool = BUNDLES_FALLBACKS;

/// The former name of [`FALLBACK_FILES`].
#[deprecated(since = "0.3.0", note = "renamed to `FALLBACK_FILES`")]
pub const NOTO_FILES: [&str; 9] = FALLBACK_FILES;

/// The Noto fallback files in the order the `fallback-fonts` feature
/// appends them to the default set, relative to the crate's
/// `assets/fonts/noto` (with their `OFL-*.txt` licenses there), for hosts
/// that pass them in as files.
pub const FALLBACK_FILES: [&str; 9] = [
    "NotoSansArabic-Regular.ttf",
    "NotoSansMath-Regular.ttf",
    "NotoSansDevanagari-Regular.ttf",
    "NotoEmoji-Regular.ttf",
    "NotoSansSymbols-Regular.ttf",
    "NotoSansSymbols2-Regular.ttf",
    "NotoSansHebrew-Regular.ttf",
    "NotoSansCoptic-Regular.ttf",
    "NotoSansCJKsc-Regular-subset.otf",
];

/// Whether [`default()`] is the bundled Noto set (the `bundled-fonts`
/// feature) rather than empty.
pub const BUNDLES_FONTS: bool = cfg!(feature = "bundled-fonts");

#[cfg(not(feature = "bundled-fonts"))]
static DEFAULT: LazyLock<FontSet> = LazyLock::new(|| FontSet::of(vec![]));

#[cfg(feature = "bundled-fonts")]
static DEFAULT: LazyLock<FontSet> = LazyLock::new(|| {
    FontSet::of(
        [
            &include_bytes!("../assets/fonts/core/NotoSans-Regular.ttf")[..],
            include_bytes!("../assets/fonts/core/NotoSans-Bold.ttf"),
            include_bytes!("../assets/fonts/core/NotoSans-Italic.ttf"),
            include_bytes!("../assets/fonts/core/NotoSans-BoldItalic.ttf"),
            include_bytes!("../assets/fonts/core/NotoSerif-Regular.ttf"),
            include_bytes!("../assets/fonts/core/NotoSerif-Bold.ttf"),
            include_bytes!("../assets/fonts/core/NotoSerif-Italic.ttf"),
            include_bytes!("../assets/fonts/core/NotoSerif-BoldItalic.ttf"),
            include_bytes!("../assets/fonts/core/NotoSansMono-Regular.ttf"),
            include_bytes!("../assets/fonts/core/NotoSansMono-Bold.ttf"),
        ]
        .iter()
        .chain(NOTO)
        .map(|&bytes| FontFile::Static(bytes))
        .collect(),
    )
});

/// The bundled default set, shared: the files are read in place from the
/// binary and parsed once per process. Empty without the `bundled-fonts`
/// feature.
pub fn default() -> FontSet {
    DEFAULT.clone()
}

/// Add preview aliases after all original face IDs are in place.
fn add_aliases(database: &mut fontdb::Database) {
    for (alias, family) in crate::text::fonts::family_aliases() {
        if alias.ends_with("serif") || *alias == "monospace" {
            continue;
        }
        // The faces of the alias's family (as `FaceSet::family_face`
        // resolves it).
        let faces: Vec<fontdb::FaceInfo> = database
            .faces()
            .filter(|f| f.families.iter().any(|(name, _)| name.eq_ignore_ascii_case(family)))
            .cloned()
            .collect();
        for spelling in spellings(alias) {
            for face in &faces {
                let mut face = face.clone();
                face.families = vec![(spelling.clone(), fontdb::Language::English_UnitedStates)];
                database.push_face_info(face);
            }
        }
    }
    for (generic, family) in crate::text::fonts::family_aliases() {
        match *generic {
            "sans-serif" => database.set_sans_serif_family(*family),
            "serif" => database.set_serif_family(*family),
            "monospace" => database.set_monospace_family(*family),
            _ => {}
        }
    }
}

/// An alias as written lower-case and title-cased (`courier new`,
/// `Courier New`).
fn spellings(alias: &str) -> Vec<String> {
    let title: String = alias
        .split(' ')
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map_or(String::new(), |c| c.to_uppercase().collect::<String>() + chars.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ");
    if title == alias { vec![title] } else { vec![alias.to_owned(), title] }
}

// The tests are about the bundled set.
#[cfg(all(test, feature = "bundled-fonts"))]
mod tests;
