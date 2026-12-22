//! CSS `font-family` resolution over the supplied fonts (no host fonts).
//!
//! Each listed family resolves to the supplied faces carrying its name; the
//! generic families and a few common font names resolve to the bundled
//! Noto families ([`family_aliases`]). Families the supplied fonts
//! cannot satisfy are skipped; when none resolves, resolution fails.
//! Within a family, CSS weight and style matching picks the face.
//!
//! Characters the faces of the list do not cover fall back per glyph to a
//! supplied face that covers them ([`FaceSet::fallback_face`]): the
//! dedicated fallback faces (those outside the standard families) before
//! the faces of the standard families, then the requested style, then the
//! nearest weight, then supply order. The standard families are those the
//! generic `sans-serif`, `serif` and `monospace` resolve to in the set
//! (Noto Sans, Noto Serif and Noto Sans Mono in the bundled set), so the
//! rule is the same for the bundled set and a caller-supplied one: in a
//! set without them every face is a fallback face and supply order
//! decides among equal styles. A character no supplied face covers
//! measures as the primary face's missing glyph, with a `missing-glyph`
//! warning (`measure::font_runs`).
use anyhow::{Context, Result, ensure};
use fontdb::{Database, ID, Style};
use harfrust::{Buffer, Direction, Language, Script, ShapeOptions, ShapePlan, ShaperFont, Tag};
use read_fonts::{TableProvider, types::Version16Dot16};
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

mod cmap;

/// The generic families and the common sans, serif and monospace font
/// names, resolved to the bundled Noto families (which are not
/// metric-compatible with the named fonts). `arimo` and `liberation sans`
/// head and follow Arial in Mermaid 13's default font stack.
const ALIASES: &[(&str, &str)] = &[
    ("arial", SANS),
    ("helvetica", SANS),
    ("arimo", SANS),
    ("liberation sans", SANS),
    ("courier", MONO),
    ("courier new", MONO),
    ("times", SERIF),
    ("times new roman", SERIF),
    ("sans-serif", SANS),
    ("serif", SERIF),
    ("monospace", MONO),
];
const SANS: &str = "Noto Sans";
const SERIF: &str = "Noto Serif";
const MONO: &str = "Noto Sans Mono";

/// The aliased font names and generic families (lower case) with the
/// family each resolves to.
pub(crate) fn family_aliases() -> &'static [(&'static str, &'static str)] {
    ALIASES
}

/// The computed CSS `font-weight` for the declared `value` on an element
/// whose parent's weight is `parent`: the keywords (ASCII case
/// insensitive; `bolder` and `lighter` relative to `parent`) and the
/// whole numbers 1 to 1000. `None` for another value.
pub(crate) fn css_font_weight(value: &str, parent: u16) -> Option<u16> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(400),
        "bold" => Some(700),
        "bolder" => Some(bolder(parent)),
        // CSS Fonts 4, "Relative Weights".
        "lighter" => Some(match parent {
            0..100 => parent,
            100..550 => 100,
            550..750 => 400,
            _ => 700,
        }),
        number => number.parse::<u16>().ok().filter(|w| (1..=1000).contains(w)),
    }
}

/// `font-weight: bolder` on an element whose parent's weight is `parent`
/// (CSS Fonts 4, "Relative Weights"): what `strong` and `b` compute to.
pub(crate) fn bolder(parent: u16) -> u16 {
    match parent {
        0..350 => 400,
        350..550 => 700,
        550..900 => 900,
        _ => parent,
    }
}

/// Families after the first a `Font` keeps for per-glyph fallback (each
/// resolves to one face).
const LIST: usize = 3;

/// One font file: bytes in the binary (the bundled fonts), or bytes an
/// application supplied, owned by its set.
#[derive(Clone)]
pub(crate) enum FontFile {
    /// The bundled fonts, compiled in (feature `bundled-fonts`).
    #[cfg_attr(all(not(feature = "bundled-fonts"), not(test)), expect(dead_code))]
    Static(&'static [u8]),
    Owned(Arc<Vec<u8>>),
}

impl FontFile {
    pub(crate) fn data(&self) -> &[u8] {
        match self {
            Self::Static(bytes) => bytes,
            Self::Owned(bytes) => bytes,
        }
    }

    /// The file as a `fontdb` source, sharing the bytes.
    pub(crate) fn source(&self) -> fontdb::Source {
        fontdb::Source::Binary(match self {
            Self::Static(bytes) => Arc::new(*bytes),
            Self::Owned(bytes) => bytes.clone(),
        })
    }
}

/// The supplied fonts, indexed and parsed: built once per font set and
/// shared by every render using it.
pub(crate) struct FaceSet {
    database: Database,
    files: Vec<FontFile>,
    faces: BTreeMap<ID, Slot>,
    /// Per family name (ASCII lowercase), the faces naming it, in database
    /// order: id, weight and whether the style is not normal.
    families: rustc_hash::FxHashMap<String, Vec<(ID, u16, bool)>>,
    /// [`Self::resolve_list`]'s results by CSS `font-family` value, weight
    /// and style: labels resolve the same few lists over and over, and the
    /// set never changes.
    lists: Mutex<FxHashMap<String, Vec<ListStyle>>>,
}

/// A list's resolution at a weight and style (italic or not).
type ListStyle = (u16, bool, ResolvedList);

/// A CSS `font-family` list resolved over a [`FaceSet`]: the face of each
/// resolvable family (duplicates dropped), and how many families resolved.
#[derive(Clone, Copy)]
struct ResolvedList {
    faces: [Option<ID>; LIST + 1],
    /// The distinct faces in `faces`; more than `LIST + 1` are counted, not kept.
    distinct: usize,
    resolved: usize,
}

/// The most `font-family` values a [`FaceSet`] keeps resolved (then it
/// starts afresh).
const LISTS_KEPT: usize = 256;

/// A render's view of a [`FaceSet`]: the faces, with the session's
/// caches when the render runs in one (shaped runs are memoized there,
/// `measure::font_runs`). Dereferences to the set.
#[derive(Clone, Copy)]
pub(crate) struct FontBook<'a> {
    faces: &'a FaceSet,
    caches: Option<&'a crate::cache::Caches>,
}

impl<'a> FontBook<'a> {
    pub(crate) fn new(faces: &'a FaceSet, caches: Option<&'a crate::cache::Caches>) -> Self {
        Self { faces, caches }
    }

    /// The session's caches, if the render runs in one.
    pub(crate) fn caches(&self) -> Option<&'a crate::cache::Caches> {
        self.caches
    }
}

impl std::ops::Deref for FontBook<'_> {
    type Target = FaceSet;
    fn deref(&self) -> &FaceSet {
        self.faces
    }
}

/// A face of the set: its file and its index there, and the face parsed
/// for shaping on first use, kept with the set, as are its shape plans.
struct Slot {
    file: usize,
    index: u32,
    /// Whether the face belongs to a standard family (one the generic
    /// families resolve to): it falls back after the other faces.
    standard: bool,
    parsed: OnceLock<Option<Face>>,
}

/// One font instance shared by shaping and metrics.
pub(crate) struct Face {
    pub(crate) font: read_fonts::model::Font,
    plans: Mutex<FxHashMap<PlanKey, Arc<ShapePlan>>>,
}

/// What a face's shape plan depends on besides the face: the weight (the
/// variation coordinates of a variable face) and the segment properties.
type PlanKey = (Option<u16>, Direction, Option<Script>, Option<Language>);

/// The most shape plans a face keeps.
const PLANS_PER_FACE: usize = 64;

impl Face {
    fn parse(file: &FontFile, index: u32) -> Option<Self> {
        use read_fonts::model::Blob;
        let bytes = match file {
            FontFile::Static(bytes) => Blob::Static(bytes),
            FontFile::Owned(bytes) => Blob::Shared(bytes.clone()),
        };
        let font = read_fonts::model::Font::new(bytes, index)?;
        // The font model supplies defaults for absent tables. Layout needs a valid SFNT face.
        let tables = font.tables();
        let head = tables.head().ok()?;
        let maxp = tables.maxp().ok()?;
        tables.hhea().ok()?;
        if !(16..=16384).contains(&head.units_per_em())
            || !matches!(head.index_to_loc_format(), 0 | 1)
            || !matches!(maxp.version(), Version16Dot16::VERSION_0_5 | Version16Dot16::VERSION_1_0)
            || maxp.num_glyphs() == 0
        {
            return None;
        }
        Some(Self {
            font,
            plans: Mutex::default(),
        })
    }

    /// Shape at the default location, or at the CSS weight on a variable face.
    pub(crate) fn shape(&self, buffer: &mut Buffer, weight: Option<u16>) -> Result<()> {
        const WGHT: Tag = Tag::new(b"wght");
        let weight = weight.filter(|_| self.font.axes().get_by_tag(WGHT).is_some());
        let varied = weight.map(|w| self.font.instance_builder().variations([(WGHT, f32::from(w))]).build());
        let font = varied.as_ref().unwrap_or(&self.font);
        let plan = self.shape_plan(font, weight, buffer);
        harfrust::shape(&ShaperFont::new(font), buffer, ShapeOptions::new().plan(Some(&plan)))?;
        ensure!(buffer.allocation_successful(), "insufficient space to shape text");
        Ok(())
    }

    fn shape_plan(&self, font: &harfrust::Font, weight: Option<u16>, buffer: &Buffer) -> Arc<ShapePlan> {
        let key = (weight, buffer.direction(), buffer.script(), buffer.language().cloned());
        if let Some(plan) = self.plans.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return plan.clone();
        }
        let plan = Arc::new(ShapePlan::new(font, buffer.direction(), buffer.script(), buffer.language(), &[]));
        let mut plans = self.plans.lock().unwrap_or_else(|e| e.into_inner());
        if plans.len() < PLANS_PER_FACE {
            plans.entry(key).or_insert_with(|| plan.clone());
        }
        plan
    }
}

/// A resolved face and the size it is used at, with the style requested
/// (a face lighter or more upright than requested is synthesized) and the
/// faces of the further families of its CSS list (per-glyph fallback).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Font {
    pub(crate) face: ID,
    pub(crate) size: f64,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    pub(crate) list: [Option<ID>; LIST],
}

/// What shaping reads of a [`Font`] (`measure::font_runs`): everything
/// but the size.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FaceKey {
    face: ID,
    weight: u16,
    italic: bool,
    list: [Option<ID>; LIST],
}

impl Font {
    pub(crate) fn face_key(&self) -> FaceKey {
        FaceKey {
            face: self.face,
            weight: self.weight,
            italic: self.italic,
            list: self.list,
        }
    }
}

impl FaceSet {
    pub(crate) fn new(files: &[FontFile]) -> Result<Self> {
        crate::fonts::check_sizes(files.iter().map(|f| f.data().len()))?;
        let mut database = Database::new();
        let mut faces = BTreeMap::new();
        for (i, file) in files.iter().enumerate() {
            let before = database.len();
            for id in database.load_font_source(file.source()) {
                let index = database.face(id).context("unknown face")?.index;
                faces.insert(
                    id,
                    Slot {
                        file: i,
                        index,
                        standard: false,
                        parsed: OnceLock::new(),
                    },
                );
            }
            ensure!(database.len() > before, "unreadable font data");
        }
        let mut families = rustc_hash::FxHashMap::<String, Vec<(ID, u16, bool)>>::default();
        for face in database.faces() {
            for (name, _) in &face.families {
                let named = families.entry(name.to_ascii_lowercase()).or_default();
                if named.last().is_none_or(|last| last.0 != face.id) {
                    named.push((face.id, face.weight.0, face.style != Style::Normal));
                }
            }
        }
        let mut set = Self {
            database,
            files: files.to_vec(),
            faces,
            families,
            lists: Mutex::default(),
        };
        // The standard families: every face sharing a family name with the
        // face a generic family resolves to.
        let mut standard = vec![];
        for generic in ["sans-serif", "serif", "monospace"] {
            let Some(id) = set.family_face(generic, 400, false) else {
                continue;
            };
            for named in set.families.values().filter(|named| named.iter().any(|f| f.0 == id)) {
                standard.extend(named.iter().map(|f| f.0));
            }
        }
        for id in standard {
            if let Some(slot) = set.faces.get_mut(&id) {
                slot.standard = true;
            }
        }
        Ok(set)
    }

    /// Face `id` parsed for shaping and metrics; `None` for a face not in
    /// the set or whose data does not parse. Each face is parsed once and
    /// kept with the set.
    pub(crate) fn face(&self, id: ID) -> Option<&Face> {
        let slot = self.faces.get(&id)?;
        slot.parsed.get_or_init(|| Face::parse(&self.files[slot.file], slot.index)).as_ref()
    }

    /// [`Self::font`], or the generic `serif` when no family of the list is
    /// available. Renderers whose text needs a supplied family use
    /// [`Self::font`].
    pub(crate) fn font_or_standard(&self, families: &str, weight: u16, italic: bool, size: f64) -> Result<Font> {
        self.font(self.standard_or(families, weight, italic)?, weight, italic, size)
    }

    /// The `font-family` text draws with for [`Self::font_or_standard`]:
    /// `families`, or `serif` when none of them is available.
    pub(crate) fn drawn_family(&self, families: &str, weight: u16, italic: bool) -> Result<String> {
        self.standard_or(families, weight, italic).map(Into::into)
    }

    /// Whether a family of the list `families` is available, generic ones
    /// included: text in it is not drawn in [`INITIAL_FAMILY`] instead.
    pub(crate) fn has_family_of(&self, families: &str) -> Result<bool> {
        Ok(self.resolve_list(families, 400, false)?.resolved > 0)
    }

    /// `families`, or `serif` when no family of the list is available.
    fn standard_or<'f>(&self, families: &'f str, weight: u16, italic: bool) -> Result<&'f str> {
        Ok(if self.resolve_list(families, weight, italic)?.resolved == 0 {
            "serif"
        } else {
            families
        })
    }

    /// The font for a CSS `font-family` list at `weight` and style: the
    /// first resolvable family's face (CSS font matching within the
    /// family; a missing bold or italic face is synthesized), and up to
    /// three further distinct faces of the list for per-glyph fallback.
    pub(crate) fn font(&self, families: &str, weight: u16, italic: bool, size: f64) -> Result<Font> {
        let resolved = self.resolve_list(families, weight, italic)?;
        let face = resolved.faces[0].with_context(|| format!("no supplied font matches font-family {families:?}"))?;
        // Families that resolve to a face already in the list add nothing:
        // Mermaid 13's default stack (`Arimo, Arial, "Liberation Sans",
        // Helvetica, sans-serif`) is one face here.
        ensure!(
            resolved.distinct <= LIST + 1,
            "font-family lists with more than {LIST} fallback families are not implemented"
        );
        let mut list = [None; LIST];
        list.copy_from_slice(&resolved.faces[1..]);
        Ok(Font {
            face,
            size,
            weight,
            italic,
            list,
        })
    }

    /// The faces of the families of `families` ([`Self::family_face`] of
    /// each), kept per list.
    fn resolve_list(&self, families: &str, weight: u16, italic: bool) -> Result<ResolvedList> {
        let lists = || self.lists.lock().unwrap_or_else(|e| e.into_inner());
        let kept = lists()
            .get(families)
            .and_then(|styles| styles.iter().find(|s| (s.0, s.1) == (weight, italic)).map(|s| s.2));
        if let Some(resolved) = kept {
            return Ok(resolved);
        }
        let mut resolved = ResolvedList {
            faces: [None; LIST + 1],
            distinct: 0,
            resolved: 0,
        };
        for family in parse_family_list(families)? {
            if let Some(face) = self.family_face(&family, weight, italic) {
                resolved.resolved += 1;
                let kept = &resolved.faces[..resolved.distinct.min(LIST + 1)];
                if !kept.contains(&Some(face)) {
                    if let Some(slot) = resolved.faces.get_mut(resolved.distinct) {
                        *slot = Some(face);
                    }
                    resolved.distinct += 1;
                }
            }
        }
        let mut lists = lists();
        if lists.len() >= LISTS_KEPT {
            lists.clear();
        }
        lists.entry(families.to_owned()).or_default().push((weight, italic, resolved));
        Ok(resolved)
    }

    /// CSS font matching within one family (aliases applied): the
    /// requested slope if the family has it, then the weight (exact; for
    /// 400 to 500 heavier up to 500, then lighter, then heavier; below 400
    /// lighter first; above 500 heavier first). Of faces of equal weight,
    /// the first supplied.
    fn family_face(&self, family: &str, weight: u16, italic: bool) -> Option<ID> {
        let lower = family.to_lowercase();
        // The faces with a family name equal to `name` ignoring ASCII case.
        let named = |name: &str| self.families.get(&name.to_ascii_lowercase()).map(Vec::as_slice);
        let candidates: &[(ID, u16, bool)] = match ALIASES.iter().find(|(alias, _)| *alias == lower) {
            Some((_, target)) => named(target),
            None => named(family),
        }
        .unwrap_or_default();
        let styled: Vec<(ID, u16)> = candidates.iter().filter(|f| f.2 == italic).map(|f| (f.0, f.1)).collect();
        let pool: Vec<(ID, u16)> = if styled.is_empty() {
            candidates.iter().map(|f| (f.0, f.1)).collect()
        } else {
            styled
        };
        // Equal weights: the first supplied face (`max_by_key` keeps the
        // last maximum, so the lighter faces are searched in reverse).
        let lighter = || pool.iter().filter(|f| f.1 < weight).rev().max_by_key(|f| f.1);
        let heavier = || pool.iter().filter(|f| f.1 > weight).min_by_key(|f| f.1);
        pool.iter()
            .find(|f| f.1 == weight)
            .or_else(|| {
                if (400..=500).contains(&weight) {
                    pool.iter()
                        .filter(|f| f.1 > weight && f.1 <= 500)
                        .min_by_key(|f| f.1)
                        .or_else(lighter)
                        .or_else(heavier)
                } else if weight < 400 {
                    lighter().or_else(heavier)
                } else {
                    heavier().or_else(lighter)
                }
            })
            .map(|f| f.0)
    }

    /// Whether face `id` has a glyph for `c`.
    pub(crate) fn covers(&self, id: ID, c: char) -> Result<bool> {
        ensure!(self.faces.contains_key(&id), "font data unavailable");
        Ok(self.face(id).is_some_and(|f| f.glyph_index(c).is_some()))
    }

    /// The supplied faces that have a glyph for `c`,
    /// in the order they were supplied.
    pub(crate) fn covering_faces(&self, c: char) -> Result<Vec<ID>> {
        let mut out = vec![];
        for face in self.database.faces() {
            if self.covers(face.id, c)? {
                out.push(face.id);
            }
        }
        Ok(out)
    }

    /// The supplied face that draws `c` when no face of the CSS family
    /// list covers it: of the faces covering `c`, a dedicated fallback face
    /// before a face of a standard family (Noto Sans Math draws `→` in a
    /// Noto Sans label before Noto Sans Mono does; see the module
    /// documentation), then the one with the requested style, then the
    /// nearest weight; the first supplied on a tie.
    pub(crate) fn fallback_face(&self, c: char, weight: u16, italic: bool) -> Result<Option<ID>> {
        let mut best: Option<((bool, bool, u16), ID)> = None;
        for face in self.covering_faces(c)? {
            let key = self.fallback_key(face, weight, italic)?;
            if best.is_none_or(|(k, _)| key < k) {
                best = Some((key, face));
            }
        }
        Ok(best.map(|(_, face)| face))
    }

    /// Every supplied face that covers `c`, in the order
    /// [`Self::fallback_face`] prefers them (its choice first).
    pub(crate) fn fallback_faces(&self, c: char, weight: u16, italic: bool) -> Result<Vec<ID>> {
        let mut faces = vec![];
        for face in self.covering_faces(c)? {
            faces.push((self.fallback_key(face, weight, italic)?, face));
        }
        // Stable: supply order among equal keys.
        faces.sort_by_key(|&(key, _)| key);
        Ok(faces.into_iter().map(|(_, face)| face).collect())
    }

    /// A face's rank for drawing a character the CSS family list lacks:
    /// a standard family's face after a dedicated fallback, then the
    /// other style, then the weight distance.
    fn fallback_key(&self, face: ID, weight: u16, italic: bool) -> Result<(bool, bool, u16)> {
        let info = self.database.face(face).context("unknown face")?;
        let standard = self.faces.get(&face).is_some_and(|slot| slot.standard);
        Ok((standard, (info.style != Style::Normal) != italic, info.weight.0.abs_diff(weight)))
    }

    pub(crate) fn database(&self) -> &Database {
        &self.database
    }
}

/// The family of text whose `font-family` is never set: the generic
/// `serif`.
pub(crate) const INITIAL_FAMILY: &str = "serif";

/// Whether CSSOM's `setProperty('font-family', value)` drops `value`: a `;`
/// outside strings ends the declaration (Mermaid's default `fontFamily`
/// ends with one).
pub(crate) fn dropped_family(value: &str) -> bool {
    let mut quote = None;
    let mut escaped = false;
    for c in value.chars() {
        match (quote, c) {
            _ if escaped => escaped = false,
            (_, '\\') => escaped = true,
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, ';') => return true,
            _ => {}
        }
    }
    false
}

/// The family names of a CSS `font-family` value: comma separated, each
/// either a quoted string or a sequence of identifiers joined by single
/// spaces.
pub(crate) fn parse_family_list(value: &str) -> Result<Vec<String>> {
    let mut families = vec![];
    for part in value.split(',') {
        let part = part.trim_matches(|c: char| c.is_ascii_whitespace());
        let name = if let Some(quoted) = part
            .strip_prefix('"')
            .and_then(|p| p.strip_suffix('"'))
            .or_else(|| part.strip_prefix('\'').and_then(|p| p.strip_suffix('\'')))
        {
            ensure!(!quoted.contains(['"', '\'', '\\']), "unsupported font-family {value:?}");
            quoted.to_owned()
        } else {
            // Unquoted names are CSS identifiers; a CSS-wide keyword or
            // `default` invalidates the whole declaration (Chromium then
            // inherits the font), which is not modeled.
            let idents: Vec<&str> = part.split_ascii_whitespace().collect();
            let ident = |w: &str| {
                let body = w.strip_prefix('-').unwrap_or(w);
                body.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            };
            let keyword = |w: &str| {
                ["inherit", "initial", "unset", "revert", "revert-layer", "default"]
                    .iter()
                    .any(|k| w.eq_ignore_ascii_case(k))
            };
            ensure!(
                !idents.is_empty() && idents.iter().all(|w| ident(w)) && !(idents.len() == 1 && keyword(idents[0])),
                "unsupported font-family {value:?}"
            );
            idents.join(" ")
        };
        families.push(name);
    }
    Ok(families)
}

#[cfg(test)]
mod tests;
