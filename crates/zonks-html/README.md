# zonks-html

HTML parsing and sanitization for the zonks renderer. Labels are drawn as native SVG text, so label markup is
checked against an explicit allowlist (the label subset), not run through a browser sanitizer.

It owns:

- `html_tree`: html5ever trees (`DOMParser`/`innerHTML` fragment parsing, tokens, `innerHTML` serialization). The only
  module that uses `html5ever` (besides the WHATWG named reference table `entities` reads).
- `label`: the label sanitizer. Security-sensitive. A token gate rejects known tags outside the subset (`b`/`strong`,
  `i`/`em`, `code`, `u`, `s`/`del`, `sup`/`sub`, `span`, `br`, `p`, `a`, `img`; known: `KNOWN_ELEMENTS`, the HTML, SVG
  and MathML names of WHATWG HTML and DOMPurify's lists); elements of unknown names (`<atbsuf>`, `x-y`) are unwrapped as
  DOMPurify unwraps them (element and attributes dropped, children kept and checked; character references are checked
  only in text and in every attribute value of elements that remain, attributes the sanitizer then removes included; the
  lists are checked against `fixtures/dompurify-elements.json`); comments (CDATA, bogus tags), doctypes and NUL; the
  html5ever tree is walked iteratively (at most 32 levels deep). Resources are bounded before and during parsing: at
  most 8 MiB of markup and 2048 tags (gate), and tree construction (fed per tag) stops at 8192 nodes, since misnested
  formatting elements are reconstructed in every later paragraph. Global attributes `title`, `class`/`id` (identifiers),
  `style` (per-property allowlist, no `url()`/`expression()`/strings/`var()`/blocks; colour functions
  checked against the CSS Color 4/5 grammar of `is_colour`), `dir`, `lang`, `data-*`, `aria-*`; `a href` and `img src` through
  `sanitize::checked_link` (refused links removed; a raster `data:image/…` `img src` (an allowlist of raster types, no
  SVG) is kept as DOMPurify keeps `data:` URIs on images, with its value checks only), `a target`, `img
  alt/width/height`. Presentational attributes (`hidden`, `align`, `width`, …) fail; other attributes (event handlers,
  `srcdoc`, `xlink:href`, unknown names) are removed.
- `sanitize`: `common.sanitizeText` over `label` (security levels documented in the module), `utils.formatUrl`, the
  link check (`check_link`, and `checked_link` for links with entity placeholders) and the checks of other attribute
  values the renderer writes (trim, `_isUnsafeAttributeValue`). `check_link` decides on the decoded URL (character
  references decoded as HTML does, hexadecimal ones included, as `@braintree/sanitize-url` 7.1.2 decodes; at most 16
  decoding rounds, each removing a layer of percent-encoding too; a URL still encoded after them is refused) and returns
  it as written, or `None` when refused. `link_scheme_allowed` is the link policy (`http:`, `https:`, `mailto:`, `tel:`
  or no scheme), applied with the scheme a browser reads to the written and the decoded URL (also behind leading
  characters that start no URL part); hosts are not checked. Links that could close a comment or a raw-text element
  (`-->`, `</style`) are refused too.
- `entities`: `decode_value` turns Mermaid's entity placeholders (`encodeEntities` of `#name;` and `#123;`) into the
  characters they stand for, as HTML decodes character references (the WHATWG named table, numeric references,
  legacy names without `;`), with characters XML rejects as U+FFFD. The renderer decodes plain text with it once its
  line breaks and label markup are read, and links before they are checked.
- `style_attribute`: inline `style` declarations and the CSS colour grammar (`is_colour`, `is_named_colour`). The only
  module that uses `cssparser` (MPL-2.0).

The renderer supplies what depends on its output (attribute serialization).
