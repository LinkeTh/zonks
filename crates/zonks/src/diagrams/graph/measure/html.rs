//! HTML labels: the sanitized markup as lines and blocks with their styles.
use super::markdown::replace_icons;
use super::style::{ignored_style, inert_style};
use crate::output::svg_text::{Image, ImageSource, Link, Paint, css_paint};
use crate::text::measure::{HtmlBlock, HtmlLine, LineHeight, OBJECT, ObjectSize, Script, TextStyle};
use crate::theme::stylesheet::Mentions;
use anyhow::{Result, ensure};
use serde_json::Value;

/// The lines of an HTML label as the `div` lays them out, given its markup
/// after `markdownToHTML`/`nonMarkdownToHTML`, its entity placeholders
/// already character references (`decodeEntities`, by the caller), which
/// the markup parse decodes in its text: `replaceIconSubstring` (Font Awesome references drawn
/// from `icons`), `addHtmlSpan`'s `sanitizeText` and `innerHTML` parsing,
/// then `white-space: nowrap` collapsing, each line also as `white-space:
/// break-spaces` keeps it ([`HtmlLine::preserved`], for a wrapped label).
/// Paragraphs get
/// `paragraph_padding` (an icon shape's `.icon-shape p`), which their
/// lines then fill alone: text outside them fails.
pub(super) fn html_lines(
    html: &str,
    config: &Value,
    icons: &crate::engine::IconPacks,
    base: TextStyle,
    mentions: Option<&Mentions>,
    size: f64,
    paragraph_padding: f64,
) -> Result<(String, Vec<HtmlBlock>)> {
    if html.is_empty() {
        return Ok((String::new(), vec![]));
    }
    // `replaceIconSubstring`: icon references become empty `<i>` tags.
    let html = replace_icons(html);
    // A lone `$$` is text.
    ensure!(crate::math::row::split(&html).is_none(), "KaTeX labels are not implemented");
    let sanitized = crate::text::sanitize::sanitize_internal(&html, config).map_err(anyhow::Error::new)?;
    sanitized_lines(sanitized, icons, base, mentions, size, paragraph_padding)
}

/// The markup of a label for [`sanitized_lines`]: the label as its source
/// has it, read as Markdown or not (`resolve_label` and `createText`'s
/// steps before `addHtmlSpan`), icon references as `<i>`, sanitized.
pub(crate) fn label_markup(label: &str, markdown: bool, config: &Value) -> Result<String> {
    use super::markdown::{decode_entities, markdown_to_html, non_markdown_to_html};
    use crate::text::sanitize::{sanitize_internal, sanitize_text};
    let resolved = sanitize_text(&decode_entities(label), config).map_err(anyhow::Error::new)?;
    let html = if markdown {
        let auto_wrap = config.get("markdownAutoWrap") != Some(&Value::Bool(false));
        markdown_to_html(&resolved, auto_wrap)?
    } else {
        non_markdown_to_html(&resolved)
    };
    sanitize_internal(&replace_icons(&html), config).map_err(anyhow::Error::new)
}

/// The plain text of the resolved label `label` (sanitized markup), read as
/// Markdown or not: its lines, without its tags, its character references
/// decoded.
pub(crate) fn label_text(label: &str, markdown: bool) -> Result<String> {
    use super::markdown::{markdown_to_html, non_markdown_to_html};
    Ok(markup_text(&if markdown {
        markdown_to_html(label, true)?
    } else {
        non_markdown_to_html(label)
    }))
}

/// The lines of text the label markup `html` holds.
pub(crate) fn markup_text(html: &str) -> String {
    let html = super::markdown::replace_br_tags(html, true, "\n").replace("</p>", "\n</p>");
    let tree = crate::text::html_tree::Tree::parse_fragment(&html, "span");
    let text = tree.text_content(tree.fragment_root());
    let lines: Vec<&str> = text.trim().lines().map(str::trim).collect();
    lines.join("\n")
}

/// [`html_lines`] of markup that is `sanitized` already.
pub(crate) fn sanitized_lines(
    sanitized: String,
    icons: &crate::engine::IconPacks,
    base: TextStyle,
    mentions: Option<&Mentions>,
    size: f64,
    paragraph_padding: f64,
) -> Result<(String, Vec<HtmlBlock>)> {
    if let Some(text) = zonks_html::label::plain_paragraph(&sanitized) {
        // With no attributes, inline objects or nested tags, the DOM walk
        // produces one paragraph with a single collapsed run, between two
        // anonymous blocks whose only line is empty: they take no line box
        // (`HtmlBlock::kept_lines`), margin or paint.
        let mut words = text.split_ascii_whitespace();
        let mut runs = Vec::new();
        let mut paints = Vec::new();
        let style = TextStyle {
            weight: base.weight,
            italic: base.italic,
            mono: base.mono,
            ..TextStyle::default()
        };
        if let Some(first) = words.next() {
            let mut collapsed = String::with_capacity(text.len());
            collapsed.push_str(first);
            for word in words {
                collapsed.push(' ');
                collapsed.push_str(word);
            }
            runs.push((collapsed, style));
            paints.push(Paint::default());
        }
        let kept = preserve_white_space(text.chars().map(|c| (c, style, 0)));
        let differs = !kept.iter().map(|&(c, _, _)| c).eq(runs.iter().flat_map(|(t, _)| t.chars()));
        let preserved = differs.then(|| {
            let (runs, _) = split_runs(kept);
            runs.into_iter().map(|(t, s)| (t, s, Paint::default())).collect()
        });
        let block = HtmlBlock {
            lines: vec![HtmlLine { runs, paints, preserved }],
            line_height: LineHeight::Inherited,
            margin_top: 0.0,
            margin_bottom: 0.0,
            padding: paragraph_padding,
            paint: Paint::default(),
        };
        return Ok((sanitized, vec![block]));
    }
    // The label's DOM: the sanitized string assigned to `span.nodeLabel`'s
    // `innerHTML`.
    let tree = crate::text::html_tree::Tree::parse_fragment(&sanitized, "span");
    let mut walk = LineWalk {
        blocks: vec![BlockBuild::anonymous()],
        weight: base.weight,
        italic: u32::from(base.italic),
        mono: u32::from(base.mono),
        script: Script::default(),
        icons,
        mentions,
        size,
        palette: vec![Paint::default()],
        paint: 0,
        paragraph_padding,
    };
    walk.top(&tree, tree.fragment_root())?;
    let palette = std::mem::take(&mut walk.palette);
    // White space collapses (spaces, tabs and segment breaks to one space
    // with the style of the first collapsed character) and goes at line
    // starts and ends.
    let space = |c: char| matches!(c, '\t' | '\n' | ' ' | '\r' | '\u{c}');
    // Under `break-spaces` the white space stays, but Chromium gives no
    // line box to white space beside a paragraph (`</p> <p>`): an
    // anonymous block of white space only keeps none.
    let paragraphs = walk.blocks.iter().any(|b| b.paragraph);
    let convert = |lines: Vec<Vec<(char, TextStyle)>>, paints: Vec<Vec<u32>>, paragraph: bool| -> Vec<HtmlLine> {
        let keep = paragraph || !paragraphs || !lines.iter().flatten().all(|&(c, _)| space(c));
        lines
            .into_iter()
            .enumerate()
            .map(|(index, line)| {
                let kept = if keep {
                    preserve_white_space(line.iter().zip(&paints[index]).map(|(&(c, s), &p)| (c, s, p)))
                } else {
                    vec![]
                };
                let mut out: Vec<(char, TextStyle, u32)> = vec![];
                for (k, &(c, style)) in line.iter().enumerate() {
                    if space(c) {
                        if out.last().is_some_and(|(p, _, _)| *p != ' ') {
                            out.push((' ', style, paints[index][k]));
                        }
                    } else {
                        out.push((c, style, paints[index][k]));
                    }
                }
                if out.last().is_some_and(|(c, _, _)| *c == ' ') {
                    out.pop();
                }
                let preserved = (!kept.iter().map(|&(c, _, _)| c).eq(out.iter().map(|&(c, _, _)| c))).then(|| {
                    let (runs, run_paints) = split_runs(kept);
                    runs.into_iter()
                        .zip(run_paints)
                        .map(|((t, s), p)| (t, s, palette[p as usize].clone()))
                        .collect()
                });
                let (runs, run_paints) = split_runs(out);
                HtmlLine {
                    runs,
                    paints: run_paints.into_iter().map(|p| palette[p as usize].clone()).collect(),
                    preserved,
                }
            })
            .collect()
    };
    // Empty lines take a line's height except after a final `<br>`
    // (`html_label_box`). A single line of collapsed white space (`<p> </p>`)
    // has no line box at all, unless the label wraps (`break-spaces` keeps
    // the space: `HtmlBlock::source_lines`).
    let blocks: Vec<HtmlBlock> = walk
        .blocks
        .into_iter()
        .map(|b| HtmlBlock {
            lines: convert(b.lines, b.paints, b.paragraph),
            line_height: b.line_height,
            margin_top: b.margin_top,
            margin_bottom: b.margin_bottom,
            padding: b.padding,
            paint: b.paint,
        })
        .collect();
    ensure!(
        paragraph_padding == 0.0 || blocks.iter().all(|b| b.padding != 0.0 || b.lines.iter().all(|l| l.runs.is_empty())),
        "icon shape labels with content outside their paragraphs are not implemented"
    );
    // The label as the SVG serializes it: the DOM, not the assigned string
    // (DOMPurify returns text without `<` unchanged, so a bare `&` or a
    // named reference would reach the output as written).
    Ok((tree.inner_html(tree.fragment_root()), blocks))
}

/// A line's characters (each with its style and paint) as `white-space:
/// break-spaces` keeps them: CR LF and lone CRs become segment breaks (the
/// HTML parser's newline normalization); form feeds go (Chromium gives
/// them no width and no break).
fn preserve_white_space(line: impl Iterator<Item = (char, TextStyle, u32)>) -> Vec<(char, TextStyle, u32)> {
    let mut out: Vec<(char, TextStyle, u32)> = vec![];
    let mut after_cr = false;
    for (c, style, paint) in line {
        match c {
            '\r' => out.push(('\n', style, paint)),
            '\n' if after_cr => {}
            '\u{c}' => {}
            _ => out.push((c, style, paint)),
        }
        after_cr = c == '\r';
    }
    out
}

/// Characters as runs, split at style and paint changes, and each run's
/// paint.
fn split_runs(chars: Vec<(char, TextStyle, u32)>) -> (Vec<(String, TextStyle)>, Vec<u32>) {
    let mut runs: Vec<(String, TextStyle)> = vec![];
    let mut paints: Vec<u32> = vec![];
    for (c, style, paint) in chars {
        match (runs.last_mut(), paints.last()) {
            (Some((t, s)), Some(&p)) if *s == style && p == paint => t.push(c),
            _ => {
                runs.push((c.to_string(), style));
                paints.push(paint);
            }
        }
    }
    (runs, paints)
}

/// A block box being built by [`html_lines`]' walk.
struct BlockBuild {
    /// A paragraph (else an anonymous block).
    paragraph: bool,
    /// Characters with the inline style in effect, per line.
    lines: Vec<Vec<(char, TextStyle)>>,
    /// Per character: its paint (an index into the walk's palette).
    paints: Vec<Vec<u32>>,
    line_height: LineHeight,
    margin_top: f64,
    margin_bottom: f64,
    padding: f64,
    /// A paragraph's own paint (its background).
    paint: Paint,
}

impl BlockBuild {
    fn anonymous() -> Self {
        BlockBuild {
            paragraph: false,
            lines: vec![vec![]],
            paints: vec![vec![]],
            line_height: LineHeight::Inherited,
            margin_top: 0.0,
            margin_bottom: 0.0,
            padding: 0.0,
            paint: Paint::default(),
        }
    }
}

/// The state of [`html_lines`]' walk over a label's DOM.
struct LineWalk<'a> {
    blocks: Vec<BlockBuild>,
    /// The computed `font-weight` in effect (`strong` and `b` are
    /// `bolder`).
    weight: u16,
    italic: u32,
    /// The `code` nesting depth.
    mono: u32,
    /// The `sup`/`sub` in effect.
    script: Script,
    /// The registered icon packs.
    icons: &'a crate::engine::IconPacks,
    /// What the diagram's rules name, against which retained `class` and
    /// `id` attributes are checked (`None`: they are not supported).
    mentions: Option<&'a Mentions<'a>>,
    /// The label's font size (em units).
    size: f64,
    /// The paints in use; `paint` is the current one.
    palette: Vec<Paint>,
    paint: u32,
    /// Each paragraph's vertical padding.
    paragraph_padding: f64,
}

impl LineWalk<'_> {
    /// The inline style in effect (an image's when `object` is set).
    fn text_style(&self, object: Option<ObjectSize>) -> TextStyle {
        TextStyle {
            weight: self.weight,
            italic: self.italic > 0,
            mono: self.mono > 0,
            script: self.script,
            object,
        }
    }

    /// Appends `chars` in `style` with the current paint.
    fn push(&mut self, chars: impl Iterator<Item = char>, style: TextStyle) {
        let paint = self.paint;
        let block = self.block();
        for c in chars {
            block.lines.last_mut().expect("a line").push((c, style));
            block.paints.last_mut().expect("a line").push(paint);
        }
    }

    /// An image (`<img src width height alt>`, drawn with the integrator's
    /// `imageLabels` only): an inline box of Mermaid 13's size, drawn as an SVG `<image>` with its source through the link
    /// policy; a missing or refused source draws nothing in its box.
    fn image(&mut self, e: &crate::text::html_tree::Element) -> Result<()> {
        let attr = |name: &str| e.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v);
        // Other attributes are ignored.
        // The sanitizer drops a `src` outside its URI policy, but keeps a
        // raster `data:image/…` one (`zonks_html::label::data_image`): an
        // image without a source keeps its box, empty.
        let href = attr("src").and_then(|s| crate::text::sanitize::checked_image_source(s));
        // Mermaid 13's sizes (`image-label.ts`; images are not fetched or
        // probed): a side of `\d+(\.\d+)?(px)?` above 0 and at most 4000,
        // one given side for both, none five times the font size.
        let length = |name: &str| {
            attr(name)
                .map(|v| v.trim())
                .map(|v| v.strip_suffix("px").or_else(|| v.strip_suffix("PX")).unwrap_or(v).trim_end())
                .filter(|v| {
                    !v.is_empty()
                        && v.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                        && !v.starts_with('.')
                        && !v.ends_with('.')
                        && v.matches('.').count() <= 1
                })
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|n| *n > 0.0 && *n <= 4000.0)
        };
        let (w, h) = (length("width"), length("height"));
        let side = w.or(h).unwrap_or(5.0 * self.size);
        let (width, height) = (w.unwrap_or(side), h.unwrap_or(side));
        let source = match href {
            Some(href) => ImageSource::Link {
                href,
                alt: attr("alt").filter(|a| !a.is_empty()).cloned(),
            },
            None => ImageSource::Missing,
        };
        self.object(source, width, height, 0.0)
    }

    /// A Font Awesome reference (`replaceIconSubstring`'s `<i class='fa
    /// fa-user'>`, or the same element written in the label) drawn from a
    /// registered pack (`icons::label`): an inline box 1em high (the
    /// label's font size) with its bottom 0.125em below the baseline
    /// (`.label-icon`'s `vertical-align: -0.125em`, the Font Awesome font's
    /// descent). One no registered pack holds, or one in a superscript or
    /// subscript, is shown as written (`fa:fa-user`) with a warning.
    fn icon(&mut self, prefix: &str, name: &str) -> Result<()> {
        // Shown as written: Mermaid 13's text for an icon it cannot draw.
        let as_written = |walk: &mut Self| {
            let style = walk.text_style(None);
            walk.push(format!("{prefix}:fa-{name}").chars(), style);
        };
        if !self.script.is_baseline() {
            crate::engine::warn(
                crate::engine::WarningKind::UnsupportedMarkup,
                format!("the icon `{prefix}:fa-{name}` in a superscript or subscript is shown as written"),
            );
            as_written(self);
            return Ok(());
        }
        let icon = match crate::icons::label::lookup(self.icons, prefix, name) {
            Ok(icon) => icon,
            Err(e) if e.is::<crate::icons::label::MissingIcon>() => {
                crate::engine::warn(crate::engine::WarningKind::MissingIcon, format!("{e:#}; it is shown as written"));
                as_written(self);
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        let size = self.size;
        let width = icon.box_em * size;
        self.object(ImageSource::Icon(icon), width, size, 0.125 * size)
    }

    /// An atomic inline box drawing `source`.
    fn object(&mut self, source: ImageSource, width: f64, height: f64, drop: f64) -> Result<()> {
        let paint = Paint {
            image: Some(Image { source, width, height, drop }),
            ..Paint::default()
        };
        let style = self.text_style(Some(ObjectSize { width, height, drop }));
        self.painted(&paint, |walk| {
            walk.push(std::iter::once(OBJECT), style);
            Ok(())
        })
    }

    fn block(&mut self) -> &mut BlockBuild {
        self.blocks.last_mut().expect("a block")
    }

    fn new_line(&mut self) {
        let block = self.block();
        block.lines.push(vec![]);
        block.paints.push(vec![]);
    }

    /// Runs `inside` with `paint` applied over the current paint.
    fn painted(&mut self, paint: &Paint, inside: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let nested = self.palette[self.paint as usize].nested(paint);
        if nested == self.palette[self.paint as usize] {
            return inside(self);
        }
        let outer = self.paint;
        self.paint = self.palette.len() as u32;
        self.palette.push(nested);
        let result = inside(self);
        self.paint = outer;
        result
    }

    /// The children of `span.nodeLabel`: paragraphs are blocks, the inline
    /// content around them forms anonymous blocks.
    fn top(&mut self, tree: &crate::text::html_tree::Tree, root: usize) -> Result<()> {
        self.children(tree, root)
    }

    /// A paragraph: a block of its own. Inside an inline element (the parser
    /// leaves `<s><p>` nested) the inline element is split around it; the
    /// inline elements here have no boxes of their own, and their text
    /// styles carry into the paragraph.
    fn paragraph(&mut self, tree: &crate::text::html_tree::Tree, id: usize, e: &crate::text::html_tree::Element) -> Result<()> {
        let (line_height, margin_top, margin_bottom, paint) = self.paragraph_style(e)?;
        self.blocks.push(BlockBuild {
            paragraph: true,
            line_height,
            margin_top,
            margin_bottom,
            padding: self.paragraph_padding,
            paint: Paint {
                background: paint.background.clone(),
                ..Paint::default()
            },
            ..BlockBuild::anonymous()
        });
        // The paragraph's colour and title reach its text; its background
        // is the block's.
        let inherited = Paint {
            background: None,
            title: e.attrs.iter().find(|(n, _)| n == "title").map(|(_, v)| v.clone()),
            ..paint
        };
        self.painted(&inherited, |walk| walk.children(tree, id))?;
        self.blocks.push(BlockBuild::anonymous());
        Ok(())
    }

    fn children(&mut self, tree: &crate::text::html_tree::Tree, id: usize) -> Result<()> {
        for &child in &tree.nodes[id].children {
            self.node(tree, child)?;
        }
        Ok(())
    }

    fn node(&mut self, tree: &crate::text::html_tree::Tree, id: usize) -> Result<()> {
        use crate::text::html_tree::Kind;
        match &tree.nodes[id].kind {
            Kind::Text(text) => {
                let style = self.text_style(None);
                self.push(text.chars(), style);
                Ok(())
            }
            Kind::Element(e) => self.element(tree, id, e),
            // Comments and other nodes draw nothing.
            _ => Ok(()),
        }
    }

    /// Checks an element's attributes: `style` by `style_ok`, `dir="ltr"`,
    /// `title`, `data-*`, `aria-*`, and `class`/`id` values no rule can
    /// match.
    fn check_attributes(&self, e: &crate::text::html_tree::Element, style_ok: &mut dyn FnMut(&str) -> Result<bool>) -> Result<bool> {
        // Every attribute is visited: `style` counts wherever it stands.
        let mut all = true;
        for (name, value) in &e.attrs {
            let ok = match name.as_str() {
                "style" => style_ok(value)?,
                "dir" => value.eq_ignore_ascii_case("ltr"),
                "title" => true,
                n if n.starts_with("data-") || n.starts_with("aria-") => true,
                "class" => self.mentions.is_some_and(|rules| {
                    value
                        .split_ascii_whitespace()
                        .all(|token| !token.starts_with("fa") && !token.starts_with("katex") && !rules.class(token))
                }),
                "id" => self.mentions.is_some_and(|rules| !rules.id(value)),
                _ => false,
            };
            if !ok && name != "style" {
                crate::engine::warn(
                    crate::engine::WarningKind::UnsupportedMarkup,
                    format!("label attribute `{name}` on <{}> is ignored by the layout", e.name),
                );
            }
            all &= ok;
        }
        Ok(all)
    }

    /// A paragraph's line-height and vertical margins from its attributes.
    fn paragraph_style(&self, e: &crate::text::html_tree::Element) -> Result<(LineHeight, f64, f64, Paint)> {
        let mut style = (LineHeight::Inherited, 0.0, 0.0, Paint::default());
        let mut found = None;
        let size = self.size;
        // Other attributes are ignored.
        self.check_attributes(e, &mut |value| {
            found = Some(block_style(value, size)?);
            Ok(true)
        })?;
        if let Some(computed) = found {
            style = computed;
        }
        Ok(style)
    }

    fn element(&mut self, tree: &crate::text::html_tree::Tree, id: usize, e: &crate::text::html_tree::Element) -> Result<()> {
        let name = e.name.as_str();
        if name == "img" {
            return self.image(e);
        }
        // A link: its target through the link policy; a refused or
        // missing `href` leaves the text unlinked.
        let mut link = None;
        let linked;
        let e = if name == "a" {
            let attr = |n: &str| e.attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v);
            // Another target is ignored.
            let target = attr("target")
                .filter(|t| matches!(t.as_str(), "_blank" | "_self" | "_parent" | "_top"))
                .cloned();
            if let Some(href) = attr("href") {
                link = crate::text::sanitize::checked_plain_link(href).map(|href| Link { href, target });
            }
            linked = without(e, &["href", "target", "rel"]);
            &linked
        } else {
            e
        };
        // `replaceIconSubstring`'s empty icon element. Any other `<i>` is
        // italic text, whatever its class, as in Mermaid 13.
        if name == "i"
            && let [(n, class)] = e.attrs.as_slice()
            && n == "class"
            && let Some((prefix, icon)) = crate::icons::label::reference(class)
            && tree.inner_html(id).is_empty()
        {
            return self.icon(prefix, icon);
        }
        // Only inline styles that cannot change the text's metrics paint;
        // other styles and attributes are ignored.
        let mut paint = Paint::default();
        let inert = self.check_attributes(e, &mut |value| {
            if !inert_style(value) {
                // A paragraph reads its block styles itself.
                if name != "p" {
                    warn_inline_styles(value);
                }
                return Ok(false);
            }
            paint = inline_paint(value)?;
            Ok(true)
        })?;
        if !inert {
            paint = Paint::default();
        }
        let (mut weight, mut italic, mut mono, mut script) = (self.weight, 0, 0, self.script);
        match name {
            "p" => return self.paragraph(tree, id, e),
            "br" => self.new_line(),
            // `font-weight: bolder`.
            "strong" | "b" => weight = crate::text::fonts::bolder(self.weight),
            "em" | "i" => italic = 1,
            // The UA's `code { font-family: monospace }` (the size stays
            // inherited inside a label: probed in Mermaid 12.2.0).
            "code" => mono = 1,
            // Runs shape across span boundaries. Strike-through and
            // underline paint only.
            "a" => paint.link = link,
            "sup" | "sub" => script = self.script.nested(name == "sup")?,
            "u" | "ins" => paint.underline = true,
            "s" | "strike" | "del" => paint.strike = true,
            // `span` and unknown elements: their children as text.
            _ => {}
        }
        paint.title = e.attrs.iter().find(|(n, _)| n == "title").map(|(_, v)| v.clone());
        let outer_weight = std::mem::replace(&mut self.weight, weight);
        self.italic += italic;
        self.mono += mono;
        let outer = std::mem::replace(&mut self.script, script);
        self.painted(&paint, |walk| walk.children(tree, id))?;
        self.script = outer;
        self.weight = outer_weight;
        self.italic -= italic;
        self.mono -= mono;
        Ok(())
    }
}

/// `e` without the attributes `names`.
fn without(e: &crate::text::html_tree::Element, names: &[&str]) -> crate::text::html_tree::Element {
    let mut out = e.clone();
    out.attrs.retain(|(n, _)| !names.contains(&n.as_str()));
    out
}

/// The paint of an inline element's metric-neutral `style` (its `color`
/// and background; `!important` declarations win).
fn inline_paint(style: &str) -> Result<Paint> {
    let mut paint: [Option<(String, bool)>; 2] = [None, None];
    for d in crate::text::style_attribute::declarations(style).map_err(anyhow::Error::msg)? {
        let k = match d.name.as_str() {
            "color" => 0,
            "background" | "background-color" => 1,
            _ => continue,
        };
        if d.source.is_empty() {
            continue;
        }
        if (d.important || !paint[k].as_ref().is_some_and(|p| p.1))
            && let Some(value) = css_paint(&d.name, &d.source)?
        {
            paint[k] = Some((value, d.important));
        }
    }
    let [color, background] = paint.map(|p| p.map(|p| p.0));
    Ok(Paint {
        color,
        background,
        ..Paint::default()
    })
}

/// Warns for the declarations of an inline `style` the label layout
/// ignores (all but custom properties, empty values and colours).
fn warn_inline_styles(style: &str) {
    for d in crate::text::style_attribute::declarations(style).unwrap_or_default() {
        if !(d.name.starts_with("--") || d.value.is_empty() || matches!(d.name.as_str(), "color" | "background" | "background-color")) {
            ignored_style(&d.name);
        }
    }
}

/// A paragraph's computed `line-height` and vertical margins from its
/// `style` (declarations in order, `!important` ones winning; empty values
/// are invalid and dropped). Other declarations are ignored; unreadable
/// line heights and margins are ignored and margins clamped to 0..=10000px,
/// both with an `unsupported-style` warning.
fn block_style(style: &str, size: f64) -> Result<(LineHeight, f64, f64, Paint)> {
    use crate::text::style_attribute::{Component, declarations};
    let mut line_height = (LineHeight::Inherited, false);
    // Colour and background, with their `!important` flags.
    let mut paint: [Option<(String, bool)>; 2] = [None, None];
    let mut margins = [(0.0, false), (0.0, false)];
    let length = |value: &[Component]| -> Option<f64> {
        let px = match value {
            [Component::Number(n)] if *n == 0.0 => 0.0,
            [Component::Dimension(v, unit)] => match unit.as_str() {
                "px" => *v,
                "pt" => v * 4.0 / 3.0,
                "em" => v * size,
                _ => return None,
            },
            _ => return None,
        };
        px.is_finite().then_some(px)
    };
    let dropped = |name: &str, source: &str, fallback: &str| {
        crate::engine::warn(
            crate::engine::WarningKind::UnsupportedStyle,
            format!("label paragraph style `{name}: {source}` is not measured; {fallback}"),
        );
    };
    for d in declarations(style).map_err(anyhow::Error::msg)? {
        if d.name.starts_with("--") || d.value.is_empty() {
            continue;
        }
        match d.name.as_str() {
            "color" | "background" | "background-color" => {
                let k = usize::from(d.name != "color");
                if (d.important || !paint[k].as_ref().is_some_and(|p| p.1))
                    && let Some(value) = css_paint(&d.name, &d.source)?
                {
                    paint[k] = Some((value, d.important));
                }
            }
            "line-height" => {
                let value = match d.value.as_slice() {
                    // Bounded: larger values are not verified (and overflow).
                    [Component::Number(n)] if (0.0..=100.0).contains(n) => LineHeight::Number(*n),
                    [Component::Dimension(v, unit)] if unit == "px" && (0.0..=10_000.0).contains(v) => LineHeight::Px(*v),
                    [Component::Percentage(p)] if (0.0..=10_000.0).contains(p) => LineHeight::Px(p / 100.0 * size),
                    _ => {
                        dropped(&d.name, &d.source, "the paragraph keeps the inherited line height");
                        continue;
                    }
                };
                if d.important || !line_height.1 {
                    line_height = (value, d.important);
                }
            }
            "margin-top" | "margin-bottom" => {
                let k = usize::from(d.name == "margin-bottom");
                let Some(px) = length(&d.value) else {
                    dropped(&d.name, &d.source, "the paragraph is laid out without it");
                    continue;
                };
                let value = px.clamp(0.0, 10_000.0);
                if value != px {
                    dropped(&d.name, &d.source, &format!("{value}px is used"));
                }
                if d.important || !margins[k].1 {
                    margins[k] = (value, d.important);
                }
            }
            _ => {}
        }
    }
    let [color, background] = paint.map(|p| p.map(|p| p.0));
    Ok((
        line_height.0,
        margins[0].0,
        margins[1].0,
        Paint {
            color,
            background,
            ..Paint::default()
        },
    ))
}
