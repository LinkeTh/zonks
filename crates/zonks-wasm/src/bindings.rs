//! The wasm-bindgen exports: [`api`](crate::api) with JSON values as
//! JavaScript values. Options and resolved icon packs cross as JSON strings
//! (`JSON.stringify` them); results are plain objects. Failures throw an
//! `Error` named `zonksError` whose `detail` is the error object; the
//! instance and its renderers stay usable. A panic aborts the instance
//! (WebAssembly traps): its message goes to `console.error`, every
//! [`Renderer`] of the instance is lost with it, and the host must create a
//! new instance (and its renderers, fonts and packs) to go on.
//!
//! Every argument crosses as a plain JavaScript value and is checked here
//! before anything is copied into the module: text must be a primitive
//! string within its limit ([`api::MAX_TEXT_BYTES`], or the library's source
//! limit), numbers must be numbers, font files genuine `Uint8Array`s within
//! the font limits. Any other input throws a `ConfigurationError`; the
//! generated glue never converts a host object. The only host code that
//! can run is what Rust reads through caught reads: a font array's length
//! and elements (proxy traps, getters) and a caught exception's `message`.
//!
//! Two ways to render: [`Renderer`], one long-lived engine session with its
//! own fonts and icon packs (what an editor wants), and the free [`render`],
//! one fresh session per call with the instance's font set ([`set_fonts`])
//! and the packs in its options.
use crate::api;
use serde_json::Value;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use zonks::fonts::FontSet;

thread_local! {
    /// The free functions' font set: the build's default (the bundled
    /// Noto set, or empty without `bundled-fonts`) until `setFonts`.
    static FONTS: RefCell<FontSet> = RefCell::new(zonks::fonts::default());
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(message: &str);
    /// `Array.isArray(value)`; an exception (a revoked proxy) is returned.
    #[wasm_bindgen(catch, js_namespace = Array, js_name = isArray)]
    fn is_array(value: &JsValue) -> Result<bool, JsValue>;
    /// A `Uint8Array` made by [`Snapshot::new`].
    #[wasm_bindgen(js_name = Uint8Array)]
    type Snapshot;
    /// `new Uint8Array(source)`: a copy in a buffer of its own (JavaScript
    /// memory); an exception is returned, not thrown through the module.
    #[wasm_bindgen(catch, constructor, js_class = "Uint8Array")]
    fn new(source: &js_sys::Uint8Array) -> Result<Snapshot, JsValue>;
}

/// [`Snapshot::new`] as the `Uint8Array` it is.
fn snapshot(source: &js_sys::Uint8Array) -> Result<js_sys::Uint8Array, JsValue> {
    Snapshot::new(source).map(JsCast::unchecked_into)
}

/// Runs when the module is instantiated.
#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| {
        console_error(&format!("zonks panicked: {info}"));
    }));
}

/// `Date.now()`: an integral number of milliseconds.
fn host_now() -> i64 {
    js_sys::Date::now() as i64
}

/// A thrown `ConfigurationError` for an invalid argument.
fn invalid(message: String) -> JsValue {
    thrown(&api::configuration_error(message))
}

/// The primitive string `value` as Rust text, at most `max_bytes` long in
/// UTF-8 (refused from its UTF-16 length first: a string of more units than
/// `max_bytes` has more bytes than that, so it is never copied in; one
/// within it is copied, at most three times `max_bytes`, and then checked).
fn text(value: &JsValue, what: &str, max_bytes: usize) -> Result<String, JsValue> {
    let string = value
        .dyn_ref::<js_sys::JsString>()
        .ok_or_else(|| invalid(format!("{what} must be a string")))?;
    let too_long = || invalid(format!("{what} exceeds {} MiB", max_bytes >> 20));
    if string.length() as usize > max_bytes {
        return Err(too_long());
    }
    let text = string.as_string().ok_or_else(|| invalid(format!("{what} must be a string")))?;
    if text.len() > max_bytes {
        return Err(too_long());
    }
    Ok(text)
}

/// A source to render: a primitive string; one longer than the library's
/// limit ([`zonks::engine::MAX_SOURCE_BYTES`]) in UTF-16 units is not
/// copied in but rendered as [`api::oversized_source`], which fails exactly
/// as it would.
fn source(value: &JsValue) -> Result<String, JsValue> {
    let string = value
        .dyn_ref::<js_sys::JsString>()
        .ok_or_else(|| invalid("the source must be a string".into()))?;
    if string.length() as usize > zonks::engine::MAX_SOURCE_BYTES {
        return Ok(api::oversized_source());
    }
    string.as_string().ok_or_else(|| invalid("the source must be a string".into()))
}

/// Render options: a JSON string (empty or `undefined`: the defaults).
fn options(value: &JsValue) -> Result<api::RenderOptions, JsValue> {
    if value.is_undefined() {
        return Ok(api::RenderOptions::default());
    }
    let json = text(value, "the render options", api::MAX_TEXT_BYTES)?;
    api::parse_options(&json).map_err(|e| thrown(&e))
}

/// Renders Mermaid `source` to SVG in a fresh engine session with the
/// instance's fonts. `options` is a JSON object (`id`, `config`,
/// `background`, `width`, `nowUnixMs`, `embedFonts`, `iconPacks`) as a
/// string, empty or absent; without `nowUnixMs` the host clock
/// (`Date.now()`) is used.
#[wasm_bindgen]
pub fn render(
    #[wasm_bindgen(unchecked_param_type = "string")] source: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string")] options: JsValue,
) -> Result<String, JsValue> {
    let source = self::source(&source)?;
    let options = self::options(&options)?;
    let fonts = FONTS.with_borrow(FontSet::clone);
    api::render(&source, options, &fonts, host_now).map_err(|e| thrown(&e))
}

/// Replaces the instance's fonts for the free [`render`] with these font
/// files (TrueType/OpenType bytes, in fallback order); returns the number of
/// faces. Invalid data throws and keeps the previous set.
#[wasm_bindgen(js_name = setFonts)]
pub fn set_fonts(#[wasm_bindgen(unchecked_param_type = "Uint8Array[]")] files: JsValue) -> Result<u32, JsValue> {
    let (fonts, faces) = font_set(&files)?;
    FONTS.set(fonts);
    Ok(faces)
}

/// `%TypedArray%.prototype`'s intrinsic getters: the `Symbol.toStringTag`
/// one names a typed array's kind from its internal slot (`undefined` for
/// anything else: a forged prototype, a proxy), the `length` one reads its
/// internal length (an own `length` property cannot change it).
struct TypedArrayGetters {
    tag: js_sys::Function,
    length: js_sys::Function,
}

impl TypedArrayGetters {
    fn new() -> Result<Self, JsValue> {
        let uint8: JsValue = js_sys::Uint8Array::new_with_length(0).into();
        // `Uint8Array.prototype`, then `%TypedArray%.prototype`.
        let prototype: JsValue = js_sys::Reflect::get_prototype_of(&uint8)?.into();
        let typed: js_sys::Object = js_sys::Reflect::get_prototype_of(&prototype)?;
        let getter = |key: &JsValue| -> Result<js_sys::Function, JsValue> {
            let descriptor = js_sys::Reflect::get_own_property_descriptor(&typed, key)?;
            js_sys::Reflect::get(&descriptor, &JsValue::from_str("get"))?.dyn_into()
        };
        Ok(Self {
            tag: getter(&js_sys::Symbol::to_string_tag().into())?,
            length: getter(&JsValue::from_str("length"))?,
        })
    }

    /// `value`'s internal length if it is a genuine `Uint8Array`.
    fn uint8_length(&self, value: &JsValue) -> Result<Option<usize>, JsValue> {
        let none = js_sys::Array::new();
        let tag = js_sys::Reflect::apply(&self.tag, value, &none)?;
        if tag.as_string().as_deref() != Some("Uint8Array") {
            return Ok(None);
        }
        let length = js_sys::Reflect::apply(&self.length, value, &none)?;
        // Saturating: anything beyond `usize` exceeds the limits anyway.
        Ok(length.as_f64().map(|n| n as usize))
    }
}

/// The checked font set of `files` (an array of `Uint8Array`s): the count,
/// each element's type and the total size are checked on the JavaScript
/// side before any byte is copied into the module's memory, so oversized or
/// mistyped input throws a `ConfigurationError` instead of exhausting it.
/// Every operation on the input that could throw is caught (it becomes a
/// `ConfigurationError`, and the renderer stays usable; a host that patches
/// the `Uint8Array` or `Array` globals is out of reach). Each element must be
/// a genuine `Uint8Array` (its internal slot, not its prototype), and its
/// internal length counts, read as a JavaScript number (it can exceed
/// `u32`). The bytes are copied from snapshots (`new Uint8Array(file)`,
/// buffers nobody else holds), so a buffer the host resizes or detaches
/// meanwhile cannot change them.
fn font_set(files: &JsValue) -> Result<(FontSet, u32), JsValue> {
    let invalid = |message: String| thrown(&api::font_error(&message));
    let caught = |what: String, e: JsValue| invalid(format!("{what}: {}", exception_text(&e)));
    match is_array(files) {
        Ok(true) => {}
        Ok(false) => return Err(invalid("setFonts takes an array of Uint8Array".into())),
        Err(e) => return Err(caught("the files".into(), e)),
    }
    let getters = TypedArrayGetters::new().map_err(|e| caught("Uint8Array".into(), e))?;
    // The count first: no element is read beyond the limit (and the check
    // looks at no more than one count past it).
    let count = length_of(files).map_err(|e| caught("the array's length".into(), e))?;
    let counted = count.min(zonks::fonts::MAX_FONT_FILES + 1);
    api::check_font_sizes(std::iter::repeat_n(0, counted)).map_err(|e| thrown(&e))?;
    let mut arrays = Vec::with_capacity(count);
    let mut lengths = Vec::with_capacity(count);
    for i in 0..count {
        // At most `MAX_FONT_FILES`: the index fits.
        let file = js_sys::Reflect::get_u32(files, i as u32).map_err(|e| caught(format!("file {i}"), e))?;
        let length = getters
            .uint8_length(&file)
            .map_err(|e| caught(format!("file {i}"), e))?
            .ok_or_else(|| invalid(format!("file {i} is not a Uint8Array")))?;
        lengths.push(length);
        arrays.push(file.unchecked_into::<js_sys::Uint8Array>());
    }
    api::check_font_sizes(lengths).map_err(|e| thrown(&e))?;
    let mut snapshots = Vec::with_capacity(count);
    let mut lengths = Vec::with_capacity(count);
    for (i, file) in arrays.iter().enumerate() {
        let copy = snapshot(file).map_err(|e| caught(format!("file {i}"), e))?;
        let length = getters
            .uint8_length(&copy)
            .map_err(|e| caught(format!("file {i}"), e))?
            .ok_or_else(|| invalid(format!("file {i} could not be copied")))?;
        lengths.push(length);
        snapshots.push(copy);
    }
    // Again on the snapshots, whose lengths are fixed.
    api::check_font_sizes(lengths.iter().copied()).map_err(|e| thrown(&e))?;
    let bytes = snapshots
        .iter()
        .zip(lengths)
        .map(|(copy, length)| {
            let mut data = vec![0; length];
            copy.copy_to(&mut data);
            data
        })
        .collect();
    let (fonts, faces) = api::font_set(bytes).map_err(|e| thrown(&e))?;
    Ok((fonts, u32::try_from(faces).unwrap_or(u32::MAX)))
}

/// A caught exception's `message` (read without calling into it again) or
/// the exception itself when it is a string; only a short one is copied
/// into the module.
fn exception_text(e: &JsValue) -> String {
    const LONGEST: u32 = 256;
    let short = |v: &JsValue| {
        v.dyn_ref::<js_sys::JsString>()
            .filter(|s| s.length() <= LONGEST)
            .and_then(|s| s.as_string())
    };
    js_sys::Reflect::get(e, &JsValue::from_str("message"))
        .ok()
        .and_then(|m| short(&m))
        .or_else(|| short(e))
        .unwrap_or_else(|| "an exception".into())
}

/// `value.length` as a JavaScript number (a getter that throws is caught),
/// saturated to `usize`; anything but a non-negative whole number fails.
fn length_of(value: &JsValue) -> Result<usize, JsValue> {
    let length = js_sys::Reflect::get(value, &JsValue::from_str("length"))?
        .as_f64()
        .filter(|n| *n >= 0.0 && n.fract() == 0.0)
        .ok_or_else(|| JsValue::from(js_sys::Error::new("its length is not a whole number")))?;
    // Saturating: anything beyond `usize` exceeds the limits anyway.
    Ok(length as usize)
}

/// One long-lived engine session: fonts and icon packs are set once, and
/// its caches make repeated renders (an editor's keystrokes) faster. Every
/// render equals the free [`render`] in a fresh session with the same
/// fonts, packs and options. `free()` releases it. Called from inside one
/// of the renderer's own calls (a host getter), `free()` throws
/// wasm-bindgen's "attempted to take ownership of Rust value while it was
/// borrowed" but still releases it when that call returns; later calls
/// throw "null pointer passed to rust", as for any freed object (the
/// instance stays usable).
#[wasm_bindgen]
pub struct Renderer {
    inner: api::Renderer,
}

#[wasm_bindgen]
impl Renderer {
    /// A renderer with the build's default fonts (the bundled Noto set, or
    /// none without `bundled-fonts`: call `setFonts`) and no icon
    /// packs.
    #[wasm_bindgen(constructor)]
    #[expect(clippy::new_without_default)]
    pub fn new() -> Renderer {
        Renderer {
            inner: api::Renderer::new(zonks::fonts::default()),
        }
    }

    /// Replaces the renderer's fonts (as the free `setFonts`); returns the
    /// number of faces. Empties the caches and keeps the icon packs.
    /// Invalid data throws and keeps the previous set.
    #[wasm_bindgen(js_name = setFonts)]
    pub fn set_fonts(&mut self, #[wasm_bindgen(unchecked_param_type = "Uint8Array[]")] files: JsValue) -> Result<u32, JsValue> {
        let (fonts, faces) = font_set(&files)?;
        self.inner.set_fonts(fonts);
        Ok(faces)
    }

    /// Registers a resolved pack (`{name, data}`, as `iconPackFromIconify`
    /// returns it, as a JSON string), replacing one of that name; returns
    /// its number of icons. An invalid pack throws and changes nothing.
    #[wasm_bindgen(js_name = registerIconPack)]
    pub fn register_icon_pack(&mut self, #[wasm_bindgen(unchecked_param_type = "string")] pack: JsValue) -> Result<u32, JsValue> {
        let pack = text(&pack, "the icon pack", api::MAX_TEXT_BYTES)?;
        let icons = self.inner.register_icon_pack(&pack).map_err(|e| thrown(&e))?;
        Ok(u32::try_from(icons).unwrap_or(u32::MAX))
    }

    /// Registers an Iconify JSON icon set (text) under `name` without the
    /// resolved pack crossing to JavaScript; returns its number of icons.
    #[wasm_bindgen(js_name = registerIconifyPack)]
    pub fn register_iconify_pack(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] name: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] iconify_json: JsValue,
    ) -> Result<u32, JsValue> {
        let name = text(&name, "the icon pack name", api::MAX_TEXT_BYTES)?;
        let iconify = text(&iconify_json, "the Iconify set", api::MAX_TEXT_BYTES)?;
        let icons = self.inner.register_iconify_pack(&name, &iconify).map_err(|e| thrown(&e))?;
        Ok(u32::try_from(icons).unwrap_or(u32::MAX))
    }

    /// Unregisters the pack named `name`; whether there was one.
    #[wasm_bindgen(js_name = removeIconPack)]
    pub fn remove_icon_pack(&mut self, #[wasm_bindgen(unchecked_param_type = "string")] name: JsValue) -> Result<bool, JsValue> {
        let name = text(&name, "the icon pack name", api::MAX_TEXT_BYTES)?;
        Ok(self.inner.remove_icon_pack(&name))
    }

    /// Unregisters every icon pack.
    #[wasm_bindgen(js_name = clearIconPacks)]
    pub fn clear_icon_packs(&mut self) {
        self.inner.clear_icon_packs();
    }

    /// Sets the caches' byte budget (a whole number; 0 keeps nothing;
    /// 16 MiB by default) and empties them; anything else throws.
    #[wasm_bindgen(js_name = setCacheBudget)]
    pub fn set_cache_budget(&mut self, #[wasm_bindgen(unchecked_param_type = "number")] bytes: JsValue) -> Result<(), JsValue> {
        let bytes = bytes.as_f64().ok_or_else(|| invalid("the cache budget must be a number".into()))?;
        self.inner.set_cache_budget(bytes).map_err(|e| thrown(&e))
    }

    /// Empties the caches.
    #[wasm_bindgen(js_name = clearCaches)]
    pub fn clear_caches(&mut self) {
        self.inner.clear_caches();
    }

    /// The estimated bytes the caches hold.
    #[wasm_bindgen(js_name = cacheBytes)]
    pub fn cache_bytes(&self) -> f64 {
        self.inner.cache_bytes() as f64
    }

    /// The work units the last render spent (to size `workBudget`).
    #[wasm_bindgen(js_name = lastRenderWork)]
    pub fn last_render_work(&self) -> f64 {
        self.inner.last_render_work()
    }

    /// The last render's warnings: input it accepted with a fallback.
    #[wasm_bindgen(
        js_name = lastRenderWarnings,
        unchecked_return_type = "{ kind: string; message: string; location: { line: number; column: number } | null }[]"
    )]
    pub fn last_render_warnings(&self) -> JsValue {
        to_js(&self.inner.last_render_warnings())
    }

    /// Renders Mermaid `source` to SVG: `options` as for the free `render`,
    /// without `iconPacks` (they throw: register packs once instead).
    pub fn render(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] source: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "string")] options: JsValue,
    ) -> Result<String, JsValue> {
        let source = self::source(&source)?;
        let options = self::options(&options)?;
        self.inner.render(&source, options, host_now).map_err(|e| thrown(&e))
    }
}

/// The diagram type (`{keyword, family}`) or `null`; a source that is not a
/// string (or longer than [`api::MAX_TEXT_BYTES`]) throws.
#[wasm_bindgen]
pub fn detect(#[wasm_bindgen(unchecked_param_type = "string")] source: JsValue) -> Result<JsValue, JsValue> {
    let source = text(&source, "the source", api::MAX_TEXT_BYTES)?;
    Ok(to_js(&api::detect(&source)))
}

/// `{zonks, mermaidSyntax, bundledFonts, fallbackFonts, noto}`.
#[wasm_bindgen]
pub fn version() -> JsValue {
    to_js(&api::version())
}

/// The built-in theme names `config.theme` accepts (`zonks`, `zonks-dark`, …,
/// then Mermaid's).
#[wasm_bindgen(unchecked_return_type = "string[]")]
pub fn themes() -> JsValue {
    to_js(&api::themes())
}

/// The look names `config.look` accepts, `default` first; any other value
/// draws `default`.
#[wasm_bindgen(unchecked_return_type = "string[]")]
pub fn looks() -> JsValue {
    to_js(&api::looks())
}

/// An Iconify JSON icon set (text) as a resolved pack for `iconPacks` (or
/// `Renderer.registerIconPack`, stringified).
#[wasm_bindgen(js_name = iconPackFromIconify)]
pub fn icon_pack_from_iconify(
    #[wasm_bindgen(unchecked_param_type = "string")] name: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] iconify_json: JsValue,
) -> Result<JsValue, JsValue> {
    let name = text(&name, "the icon pack name", api::MAX_TEXT_BYTES)?;
    let iconify = text(&iconify_json, "the Iconify set", api::MAX_TEXT_BYTES)?;
    api::icon_pack_from_iconify(&name, &iconify)
        .map(|pack| to_js(&pack))
        .map_err(|e| thrown(&e))
}

fn to_js(value: &Value) -> JsValue {
    js_sys::JSON::parse(&value.to_string()).expect("serde_json writes valid JSON")
}

/// The `zonksError` thrown for an error object.
fn thrown(detail: &Value) -> JsValue {
    let error = js_sys::Error::new(detail["display"].as_str().unwrap_or("render failed"));
    error.set_name("zonksError");
    js_sys::Reflect::set(&error, &JsValue::from_str("detail"), &to_js(detail)).expect("an Error object takes properties");
    error.into()
}
