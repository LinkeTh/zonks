# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.4.0] - 2026-12-23

### Added

- `click <task> href "…"` links a gantt task's bar and label, under the link policy (Mermaid 13); before, the task was only
  drawn as clickable.
- Mermaid 13 headers: `usecase`, `swimlane`, `treeView`, `architecture`, `radar` (and `radar:`), `venn`, `wardley`,
  `cynefin` (and `cynefin:`), `railroad`, `railroad-ebnf`, `railroad-abnf` and `railroad-peg` start a diagram without
  `-beta`; the `-beta` forms keep working. The bare word is the header only at the start; after it, it is an ordinary
  name (`set venn`, `axis radar`, `swimlane --> B`).
- Theme names `classic` and `classic-dark`, Mermaid 13's names for Mermaid 12's `default` and `dark`, select those
  themes (at the site, in front matter, in directives and in a diagram's section). The default theme is unchanged.
- `securityLevel: stricter` (Mermaid 13): links and label image sources must be relative; a link with a scheme
  (`https:`, `mailto:`) or a network path (`//host`) is dropped. Labels sanitize as under `strict`.
- `linkSchemes` (Mermaid 13, integrator only): the list of schemes links may have, in label anchors, Markdown links and
  clicks, in place of `http`, `https` and `mailto` (`["https", "tel"]`; lower case, without `:`). `javascript`,
  `vbscript`, `data` and `file` stay refused when listed, `securityLevel: stricter` still keeps relative links only, and
  image sources do not follow it. An entry that allows nothing warns (`invalid-setting`); front matter and directives
  cannot set it.
- `c4-beta` diagrams (Mermaid 13's C4 language): `person`, `softwareSystem`, `container`, `component`, `group`,
  `deploymentNode` and `infrastructureNode` elements with `{ … }` bodies, relations `-->`, `<--`, `<-->` and `---` with
  labels, technologies and `dynamic` steps, tags (`:::external`), `style` by tag or kind (`fill`, `stroke`, `color`,
  `line`, `shape:cylinder`), `direction`, `legend on|off`, titles and the `c4beta` section's `useMaxWidth`,
  `showStereotypes` and `hideStereotypes`. They are drawn with the C4 grid and shapes (Mermaid 13 uses its layered
  layout) and a legend below. Fields Mermaid 13 drops (a person's technology, `instances` off a deployment node, a step
  outside `dynamic`, unknown style entries, colours that are none) warn (`invalid-value`).
- Fonts: `Arimo` and `Liberation Sans` (Mermaid 13's default font stack) resolve to the bundled Noto Sans, as `Arial`
  and `Helvetica` do.
- Flowchart image nodes (`A@{ img: "…", label: "…", pos: "t", w: …, h: …, constraint: "on" }`) draw their image as an
  SVG `<image>` above or below the label, 80 px by default as in Mermaid 13 (zonks never fetches the image, so its
  natural size is not read; `constraint: on` keeps its aspect inside the box). The source passes Mermaid 13's image
  rules (`http:`, `https:`, relative or a raster `data:image`; only relative under `securityLevel: stricter`); a
  refused one leaves the box empty. Before, image nodes failed the render.
- Mindmap `::icon(…)` (Mermaid 13): the icon is drawn 40 px in a 50 px slot before the label (above it in a circle),
  in the label's colour, and the node grows by the slot. References follow Mermaid 13 (`pack:name`, `mdi mdi-fire`,
  `fa fa-book`, `fab fa-github`) and draw from the registered packs; Font Awesome references fall back to the Font
  Awesome Free packs as label icons do. A reference no pack holds is shown as written in its slot with a
  `missing-icon` warning. Before, icons were not drawn (`unsupported-markup`).
- JSON and YAML diagrams (Mermaid 13): `json` (one strict RFC 8259 value) and `yaml` (one YAML document, anchors and
  aliases included) draw as boxes of key/value rows, nested objects and arrays as boxes of their own joined by edges,
  arrays of objects fanning out, YAML aliases as dashed edges. Statements `direction`, `classDef`/`class`/`style` by
  JSON path (`a.b`, `x[1]`, `["k"]`, `$`), `path@{ view: collapsed | expanded }`, `accTitle` and `accDescr`; config
  section `json` (`maxValueWidth`, `collapseDepth`, `useMaxWidth`). `zonks detect` reports `json` and `yaml`. A
  repeated key draws every row with the new warning kind `duplicate-key`; a path that names nothing warns
  `unknown-target`. Layout and look are zonks's own (zonks-flow), the content Mermaid 13's.
- Embedded diagram blocks (Mermaid 13): `mermaid <id>["Title"] {` … `}` in a flowchart or a state diagram holds a whole
  diagram of any type, drawn at its natural size as a nested `<svg>` inside a framed node that edges, `class`, `style`
  and notes reach; its ids are prefixed by the block id. Blocks nest four deep; `<id>@{ view: collapsed }` folds one
  (not parsed, drawn as its title and type). The block starts from the host's configuration; its own front matter may
  set diagram sections only (anything else warns `ignored-setting`, a new warning kind). Errors inside a block fail
  the render at the author's line and column. The host's theme rules, look, `class` and `style` paint the frame and
  the title; the diagram inside keeps the paint it has on its own.
- Playground and Zonks Desktop: completion and highlighting know the headers without `-beta` (`architecture`, `radar`,
  `treemap`, `venn`, …), `usecase`, `c4-beta`, `json`, `yaml` and the railroad dialects, with keywords for the new
  types; inside an embedded `mermaid id {` block completion offers the headers, keywords and ids of the block's own
  diagram. Format re-indents `architecture` and `radar` as it does their `-beta` forms.

### Changed

- A theme variable or `fontFamily` that cannot stand in a style declaration (unbalanced quotes or brackets, braces,
  backslashes, comments, several declarations, a `url()` outside the document, a font family that is none) is dropped
  with a warning (`invalid-setting`) and the theme's own value applies, in every diagram family (Mermaid 13). Before,
  such a value failed the render, was drawn black, or was written into the SVG, depending on the family and on where it
  was set. A theme variable written with `!important` is read as important among the theme's rules instead of failing or
  being ignored; a diagram's `style` and `classDef` still win over it.
- A colour, size, font weight or text alignment that cannot be read (`primaryColor: notacolor`, `fontSize: big`,
  `usecase.actorFontSize: large`, a colour that is a number or a list) is dropped with an `invalid-setting` warning, in
  the theme variables and in the diagram sections, and the setting below it or the default applies (Mermaid 13). Before,
  it failed the render or was written into the SVG. So is a CSS colour the theme cannot derive others from
  (`primaryColor: oklch(…)`, `none`, `var(…)`) and a `background` of `none` or `currentColor` in one of zonks's own
  themes. A theme `fontSize` without a unit is pixels (`20` is `20px`). `usecase.actorFontSize` and `usecaseFontSize`
  also take fractions and `px`.
- The fonts, colours, sizes and weights of the diagram sections (`c4.personFontFamily`, `sequence.actorFontFamily`,
  `usecase.actorFontFamily`, `journey.titleColor`, `sankey.linkColor`, …) are checked the same way: a value that cannot
  stand in a style is dropped with an `invalid-setting` warning, and the site's value or the default applies (Mermaid 13).
  Before, a font setting that is no font family failed the render.
- The pinned Mermaid syntax version is now 13.0.0 (`MERMAID_SYNTAX_VERSION`, the WebAssembly `version().mermaidSyntax`,
  the `info` diagram and the playground's status line).
- Markdown in a label that is not read as Markdown (Mermaid 13's `MARKDOWN_NOT_READ`): a plain label with an emphasis
  pair (`*x*`, `__x__`) or a Markdown link is drawn as written and warns once per render (`unsupported-markup`). Write
  the label as a Markdown string (`"`…`"`) or set `markdownAlwaysOn: true`. Names such as `snake_case` do not warn.
- Markdown strings (`"`…`"`), tags and `markdownAlwaysOn` in the diagrams that draw their own labels (Mermaid 13): C4,
  Cynefin, Gantt, Ishikawa, journey, packet, pie, quadrant, radar, railroad special sequences, Sankey, timeline,
  treemap, tree view names, Venn, Wardley and XY chart labels and titles, quoted architecture labels, and the front
  matter title of graph diagrams. Before, the backticks, asterisks and tags were drawn as written. Architecture reads
  Markdown in every label by default, the others in Markdown strings only; `markdownAlwaysOn` decides per section
  (`wardley-beta`, `xyChart`, `quadrantChart`, `treeView`) or for all. Git graph, event modeling and JSON texts, tree
  view descriptions and XY chart numbers stay as written, as in Mermaid 13. Labels these diagrams draw as written while
  they hold Markdown warn (`unsupported-markup`).
- Character references written with `&` (`&lt;`, `&amp;`, `&copy;`) and a bare `<` are drawn as their characters in the
  labels and titles of those diagrams (Mermaid 13); before, `a < b` in a title was drawn as `a &lt; b`.
- `markdownAlwaysOn` resolves by layer as in Mermaid 13: a top-level value in the diagram's front matter or directives
  wins over a section's value from the site configuration.
- SVG output moves to Mermaid 13's structure (jdi #697), with the same drawing: the diagram stylesheet is resolved
  into presentation attributes (`fill`, `stroke`, `font-family`, …) and the `<style>` element is gone. What has no
  attribute stays in the element's `style` (animations, transforms); a `<style>` remains only for the `@keyframes`
  an animated edge uses and for embedded fonts. CSS that styled zonks SVG by its stylesheet now meets attributes,
  which a host rule overrides.
  Declarations CSS drops as invalid (an unreadable colour, a doubled `!important`) are left out, so the rule or
  attribute they would have hidden still applies.
  PNG output now draws CSS `drop-shadow()` filters given in a style (resvg skipped them there).
- Every family writes its paint (theme rules, class definitions, inline styles) as attributes while drawing and
  draws its arrowheads in place, with no stylesheet and no pass over the finished SVG: the engine's post-pass that
  resolved a stylesheet into attributes is gone (same output; renders take fewer instructions). An embedded diagram
  block is drawn as its family wrote it. A git commit whose id equals one of the git stylesheet's class names
  (`id: "branch"`) no longer takes that class's paint. `cargo xtask looks` generates each look's
  paint and fails on a look rule it cannot map.
- Graph diagrams (flowcharts, class, state, ER, block and others) state the values their elements share once, on the
  groups around them: the label font on `g.root`, in flowcharts also the default node, arrowhead and edge label paint
  on `g.nodes`, `g.edgePaths` and `g.edgeLabels`. An element with another value keeps it on itself. Same drawing,
  smaller SVG; a consumer that reads `fill` or `font-size` off an element finds it on an ancestor when it has none.
- `themeCSS` is no longer applied (Mermaid 13 removed it): a configuration that sets it renders without it and
  warns (`unsupported-setting`); style with `classDef`, `style` or `themeVariables`. A `themeCSS` zonks rejected
  before (comments, other selectors) no longer fails the render.
- SVG output has no `<marker>` elements any more (Mermaid 13): each arrowhead and edge end is drawn in place, right
  after its edge, as a `<g class="marker …">` copy turned and scaled as the marker drew it (a nested `<svg>` where
  the marker clipped its content). Rasterized output is unchanged up to anti-aliasing.
- SVG ids follow Mermaid 13: an element keeps its `id` only where the SVG refers to it (filters, gradients, clip
  paths, `<use>`, the accessible title and description), with the render id as its prefix (`<id>-drop-shadow`,
  `<id>-title`, `<id>-desc`); every other id moves to `data-id` without the render id's prefix. The root is
  `class="mermaid mermaid-<type>"` (`mermaid-flowchart`, `mermaid-state statediagram`, …) with `role="img"`, and a
  flowchart's `aria-roledescription` is `flowchart`; the root keeps the render id as its `id`.
- Math and icons in every family (Mermaid 13, jdi #707): `$$…$$` formulas and Font Awesome icons (`fa:fa-car`) are
  typeset in the labels Mermaid 13 lays out with its inline boxes, also in the families that draw their own text:
  architecture (services, group titles, edge labels, icon text), C4 (elements, boundaries, relations, title), cynefin
  (items, transitions, title), gantt (title, sections, task labels), ishikawa, journey, packet (fields, title), pie
  (title, legend), quadrant chart, radar, sankey (node names), timeline, treemap (title, sections, leaves), venn,
  wardley and XY chart (title, axis titles, categories, legend). The boxes count in the measurement, so these layouts
  can move. Labels Mermaid 13 keeps plain stay text without a warning: git graphs, railroad diagrams, tree view
  names, cynefin domain names, packet bit numbers, gantt ticks, treemap and sankey values, XY chart numeric ticks and
  bar data labels. A label without a formula or icon draws as before. The family warnings (`unrendered-math`, and
  `unsupported-markup` for icons) are gone; a formula that does not typeset or an icon no pack holds still warns.
- Detection follows Mermaid 13: the C4 headers count only at the start of the diagram and as whole words, so a
  flowchart or sequence diagram that mentions `C4Container` is no longer taken for C4, and `C4Contextx` is no
  diagram; `zenuml` needs a word boundary too.
- A byte order mark at the start of the source is skipped (Mermaid 13), so the diagram, its front matter and its
  directives are read; before the header it counts as white space. Before, such a source had no diagram type.
- Layout names: a graph family's `layout` that Mermaid 13 does not know (`tala`, `tree` outside mindmaps, a typo)
  warns (`invalid-setting`) and draws with the family's default layout, as before. Mermaid 13's `layered`, `tree`
  (mindmaps), `compass`, `elk.radial` and the other `elk.*` names render without a warning.
- `securityLevel`: as in Mermaid 13, the retired levels `antiscript`, `sandbox` and `default` and unknown values
  (`bogus`, `5`) render as `strict` with an `unsupported-setting` warning; before, an unknown level failed the render
  and `antiscript` rendered silently.
- `maxEdges` defaults to 5000 (Mermaid 13), up from 500: a flowchart with more edges renders without raising it.
- Fonts: a `font-family` list fails with "more than 3 fallback families" only when it resolves to more than four
  distinct faces; families that resolve to a face already in the list (`Arial, Helvetica, sans-serif` and the other
  aliases of one Noto face) no longer count.
- Sequence (Mermaid 13, D875): a `-` or `+` right after an arrow, blanks between allowed, is always the activation
  shortcut, so `John-->>-xAlice: hi`, `Bob-x-x: Bye` and `John-->> -Xavier: Bye` parse (deactivate the sender, send
  to `xAlice`/`x`/`Xavier`); Mermaid 12.4.1 lexed `-x` as a cross arrow and rejected them.
- Sequence (Mermaid 13, D123): `create`/`destroy` bind to their own message, so a note or block line between the
  declaration and the message no longer drops the creation (the participant drawn at the top) or the destruction.
- Sequence (Mermaid 13, D132/D620): a set `sequence.actorFontSize`/`noteFontSize`/`messageFontSize` (and the
  matching `…FontFamily`/`…FontWeight`) takes effect; Mermaid 12.4.1 let the top-level `fontSize`/`fontFamily`
  overwrite it. Unset keys still follow the top-level settings (Mermaid 13 falls back to the theme's size instead).
- Sequence (Mermaid 13): an `activate`/`deactivate` of a participant nothing declares is left out with an
  `unknown-target` warning instead of failing the render; `links`/`properties` JSON that is no object (an array, a
  string, a number) merges by index or not at all instead of failing; `details A: …` parses and draws no menu.
- Sequence and ZenUML: a participant named `__proto__` renders (Mermaid 13 keys participants in a `Map`).
- Sequence (Mermaid 13): an empty `loop`/`alt`/`opt`/`par`/`critical`/`break` block or `rect` draws a frame across
  the participants instead of failing the render (12.4.1 drew no frame). Without any participant the frame is as wide
  as its titles' longest word, as in Mermaid 13.
- Sequence and ZenUML (Mermaid 13): the title, participant, box, message, note and block (`loop`, `alt`/`else`,
  `opt`, `par`/`and`, `critical`/`option`, `break`) labels draw the label tags (`<b>`, `<i>`, `<u>`, `<s>`, `<sub>`,
  `<sup>`, links, `span` colours), Font Awesome icons from the registered packs and Markdown strings (`"`…`"`, or every
  label with `markdownAlwaysOn`), measured and wrapped as drawn; before, they were drawn as written. Tags Mermaid 13
  does not draw stay text and now warn `unsupported-markup`; a title breaks at `<br>` and a written `\n`. Labels
  without markup keep their SVG text and layout.
- Sequence (Mermaid 13): a participant `alias` that is an array or object is ignored with a warning instead of
  failing the render.
- Sequence (Mermaid 13): participant `properties` with an `icon` (12.4.1 loaded it as an image; Mermaid 13 draws
  none) or a `class` that is no text, and actor links whose value is an array or object, render with a warning
  instead of failing.
- Gantt (Mermaid 13, D273): the `topAxis` statement is accepted and draws the top axis, as `gantt.topAxis: true`
  does; Mermaid 12.4.1 failed with `yy.TopAxis is not a function`.
- Gantt (Mermaid 13, #4424): `after` and `until` lists resolve fully, also for tasks defined later: `after a b` starts
  at the latest end of every task it names, `until x y` ends at the earliest start, and chains of forward references of
  any length resolve. Mermaid 12.4.1 took only the tasks resolved so far and gave up after ten passes. Tasks whose lists
  wait for each other keep their row without a bar, with a `ConflictingConstraint` warning; zonks failed the render.
- `#name;` with a name Mermaid 13 does not decode is drawn as written (`#bogus;`; zonks drew `&bogus;`), also where
  HTML knows the name (`#alpha;`, `#heart;`; some diagrams drew the character), and stays as written in link targets
  (`https://a.example/p#sec;q`). Write such characters themselves or by number (`#945;`).
- The link check also reads an entity code left in a URL as the character it could stand for, as Mermaid 13 does:
  `java%23Tab;script:…` is refused.
- A link in the label of a linked node (`click A "https://…"`, a class `link`) is drawn as its text and warns
  (`unsupported-markup`): links do not nest, and the node's link wins, as in Mermaid 13. An `<a>` inside an `<a>` was
  written before.
- Gantt (Mermaid 13, D279): the `gantt.weekday` setting starts the weeks of a `tickInterval` in weeks; a `weekday`
  statement wins. Mermaid 12.4.1 and zonks ignored it.
- Gantt (Mermaid 13, D276, D727): fallbacks that were silent warn: an `after`, `until` or `click` id no task has
  (`unknown-target`), a task end that is no date or duration (`invalid-value`), a `tickInterval` past 10,000 ticks
  (`out-of-range-setting`) and excluded days left out of a chart of six years or more (`ignored-statement`).
- Gantt (Mermaid 13): a negative length, `numberSectionStyles` below 1 and a font size of 0 or less take their
  defaults with a warning; `fontSize` and `sectionFontSize` accept CSS sizes (`14px`, `1.5em`).
- Git graph (Mermaid 13, D260): commits without an `id:` take Mermaid 13's derived ids (`0-9e3779b`, `1-3c6ef36`, ...:
  the sequence number and a golden-ratio hash of it, moved on while the id is in use or written by an `id:` anywhere in
  the text), so their default labels match Mermaid 13. zonks hashed the branch, parent and message before; Mermaid
  12.4.1 drew random digits.
- Journey (Mermaid 13): a `journey.actorColours` list replaces the six default actor colours and cycles from the first
  actor; Mermaid 12.4.1 appended it after the defaults, so it coloured only the seventh actor on. Front matter and
  directives may now set the key (12.4.1's sanitizer dropped it).
- XY chart (Mermaid 13, #683): blanks inside text outside quotes are kept as one space, so `title Sales Report` draws
  `Sales Report` and `x-axis [jan feb, mar]` has the category `jan feb`; Mermaid 12.4.1 joined the words without a
  blank (`SalesReport`, `janfeb`). A line break after a blank still continues the text.
- XY chart (Mermaid 13, D382): with `showDataLabel`, each bar plot is labelled with its own values and the legend
  markers get no labels; Mermaid 12.4.1 wrote the first plot's values on every bar plot and on the legend.
- Quadrant chart (Mermaid 13, D226): a point whose coordinates lex but are no numbers from 0 to 1 (`[0x5, 0.5]`,
  `[0a5, 0a5]`, `[0.5, 0 5]`) is left out with an `invalid-value` warning; before, the render failed. It still counts
  as a point for the layout, as in Mermaid. New warning kind `WarningKind::InvalidValue` (`invalid-value`).
- Quadrant chart (Mermaid 13, D231): points are filled with `quadrantPointFill`, which now defaults to `textColor` and
  honours an author's value; Mermaid 12.4.1's rule wrote `hsl(…, NaN%)` and ignored the author's value. A point gets a
  `stroke` only where a `stroke-color` style sets one.
- Sankey (Mermaid 13, D394): a value that is no finite number of 0 or more (`x`, `-1`, `Infinity`) counts as 0, with
  one `invalid-value` warning for all such links; before, a non-numeric value failed the render and a negative one
  drew a negative flow.
- Packet (Mermaid 13, D342/D343): labels and titles with `<`, `>`, `&`, `#` or `\` draw as their text (markup such as
  `<b>` as written); before, zonks rejected them. Invalid `packet` lengths (`bitsPerRow: 1.5`, `paddingX: -1`, a
  non-number) take their defaults with an `invalid-setting` warning, numeric strings (`"8"`) are numbers, `showBits`
  and `useMaxWidth` are read as truthy, any `bitOrder` but `descending` is ascending, and unknown keys (`useWidth`,
  `look`) are ignored with an `unknown-key` warning; before, each failed the render. Bits past 10,000 rows are not
  drawn, with an `invalid-value` warning, instead of failing.
- Treemap (Mermaid 13, D900): a `$` value format passes its whole specifier to d3-format, so `$,.2f` prints
  `$1,234.50` (Mermaid 12.4.1 kept only the precision and printed `$1.2e+3`), and a `$` specifier d3 rejects (`$abc`)
  falls back to `,` instead of failing the render.
- Treemap (Mermaid 13): a leaf's class attribute no longer ends in a stray `x` (`leaf0 myClass`, D403), so CSS for the
  class matches; section fills cycle through `cScale1`..`cScale12` and the 13th section is no longer `transparent`
  (D612); a treemap whose only leaves are `NaN` (`"a": .`) draws without boxes instead of failing (D402).
- Radar (Mermaid 13, D353/D356): curve and legend colours cycle through the twelve slots, so the 13th curve is no
  longer black; a chart whose `max` equals its `min` draws the curves at the centre with an `invalid-value` warning
  instead of failing; a curve with the wrong number of values is still left out, now with an `invalid-value` warning;
  `ticks` above 32 warns `out-of-range-setting` (32 rings are drawn, as before).
- Pie (Mermaid 13, D226): a value too large for a double (309 digits or more) is left out with an `invalid-value`
  warning and the other slices are drawn; before, no slice was drawn. Values whose sum overflows are divided by the
  largest first, so they still share the pie.
- ZenUML (Mermaid 13): declarations follow `@zenuml/core` 4.17.0 as Mermaid 13 reads it. Several participants on one
  line (`A B C`), `<<stereotype>>`s (drawn before the label), colours and widths (accepted, not drawn: a warning), a
  later `as` label or annotator for a participant already used, any annotator (`@EC2` draws a plain participant) and
  `accTitle`/`accDescr`. After the diagram's head and inside blocks a bare name is a self call (`doWork { … }`); calls
  may drop their parentheses and chain (`A.m1().m2(x)`, one call labelled with the chain); `C: text` sends from the
  participant the statement runs at; `A-->B: text` and `@return` on its own line reply; `A->new B()` creates;
  `return` outside a call replies to the participant itself, and a quoted return value is drawn without its quotes.
  Quoted texts read ZenUML's escapes (`\n`, `""`). Before, these failed.
- ZenUML (Mermaid 13): emoji shortcodes. `[rocket]Prod` (also `[rocket] Prod`, after an annotator or before a call's
  target or method) gives the participant its emoji, drawn before its label; `[name]` and `[a, b]` in message, return,
  fragment and title texts draw as their emoji (`[:name:]` too; an unknown name stays as written). ZenUML's built-in
  table of 93 shortcodes. Before, a `[` failed.
- ZenUML (Mermaid 13): `group` blocks render as sequence boxes: `group Backend #F5F5F5 { API @Database DB }`, the label
  words, quoted texts and shortcodes, a `#hex` colour (any other colour is dropped with a warning), several
  participants on a line; a group inside a group ends the outer one, as Mermaid recovers it. Before, a group failed as
  not implemented.
- ZenUML (Mermaid 13): text still being typed renders as far as it goes, with an `ignored-statement` warning at the
  first place of each kind: a fragment without its `{ … }` body (`par`, `if(x)`, `else`) is drawn empty; a block or
  `group` that is not closed ends with the text, a `(` with its line; at the end of the text, a call without its method
  (`A.`), half an arrow after a declaration (`A -`) and `A as` keep their participant. `/* … */` comments are skipped.
  Before, these failed. What Mermaid 13 rejects still fails at its position (`A->`, `x =`, `try` without a block, a
  stray `}`).
- ZenUML (Mermaid 13): names may hold a `-` (`order-service`) or start with digits (`3rdParty`), `new "My Repo"()`
  takes a quoted name, arguments may hold an apostrophe (`A.m(it's)`), a message in a block may hold `{…}`, a quote that
  is not the whole message text stays text, a statement may follow a declaration on its line (`A B->C: x`), and `if` may
  come without a condition. `@Starter(…)` may come late or again (the calls after it start there; replacing one warns),
  `@Starter A` names the starter, and dividers draw without participants (before, a `== text ==` alone was dropped). A
  `return` value ends at a `//` comment.
- ZenUML (Mermaid 13): a message's text runs to the end of its line, any `;` included (in a block to its `}`), so
  `A->B: hi; B->C: x` is one message from `A` to `B`; before, a `;` before another statement ended the text. A `return`
  value reads its text after a `:` the same way. After a call or a creation, a `{ … }` block that starts on the next
  line is a section of its own (an `opt` frame), no longer the call's block; so is one after a `//` comment that ends a
  fragment's header (`if(x) // why`), whose frame stays empty. A fragment's block may still follow on the next line.
- ZenUML (Mermaid 13): a `;` may follow a participant's colour (`A #fff;`, `A #fff; B #red; C`); before, `#fff;` was
  read as an entity and failed.
- ZenUML (Mermaid 13): `//` comments are drawn, as a note above the message, fragment, `ref` or divider they stand
  before, with their Markdown. One before a declaration or at a block's end is still skipped.
- ZenUML (Mermaid 13): `@startuml` and `@enduml` may also stand before an `else`, `catch` or `finally` and inside
  `ref(…)`; a fragment's label ends at a word that starts another fragment (`opt a try { … }`) and at `accTitle:`; a
  participant that two `group`s name is drawn in the first, with a warning; the `{` of a `group` without a name may stand
  on the next line, and a group's name may start with a digit (`group 1st { … }`).
- ZenUML (Mermaid 13): blocks nest 100 deep, up from 16; deeper ones still fail as an input limit. The parser keeps the
  open blocks in a list, so the call stack does not grow with them.
- ZenUML (Mermaid 13): `ref("Title", A, B)` draws a note `ref Title` over the participants it names (none: over the one
  the statement runs at), a statement may follow on its line, and a caption after the parentheses fails as in Mermaid;
  a `== text ==` divider draws a note across every participant. Before, both failed.
- ZenUML (Mermaid 13): an assigned creation `r = new Repo()` (also `Repo r = new Repo()`) creates the participant
  `r:Repo`, so two objects of one type get two lifelines; a participant only declared so far is created where its
  creation stands, and one already in use gets the creation as a message. Before, creating a participant the diagram
  had failed, and `r = new Repo()` created `Repo`.
- ZenUML (Mermaid 13): `critical` fragments, `section`/`frame` and anonymous `{ … }` sections (drawn as `opt` frames),
  and single-section fragment labels written as a quoted text or words (`section [rocket] Deploy {`,
  `opt Some guard {`) besides `(…)`. Before, these failed.
- ZenUML (Mermaid 13): a bare `title` is an empty title; PlantUML wrapper lines (`@startuml`, `@enduml`,
  `@startzenuml`, `@endzenuml`) are skipped; `const`, `readonly`, `static` and `await` before an assignment or a call are
  read and not drawn; names may hold `$`. Before, these failed.
- ZenUML (Mermaid 13): an assigned call replies its variable also when its block replies: `r = A.m() { return y }` draws
  `y` and then `r`. Before, a `return`, `@return` or `-->` in the block dropped the `r`.
- ZenUML (Mermaid 13): a message's text keeps its quotes (`A->B: "quoted"`), and a quoted backtick string there
  (`` A->B: "`**bold**`" ``) is Markdown. `section("Name")` and `frame("Name")` draw their name without its quotes. In a
  divider and in a participant's message to itself a quoted backtick string is drawn as written.
- ZenUML (Mermaid 13): `#35;` and `#lt;` are no entity codes in ZenUML: they are drawn as written, and in a `return`
  value the `;` ends the statement. Character references (`&amp;`, `&#35;`, `&copy`) are decoded in messages, calls,
  return values, comments, `ref` titles, participant names and labels and the title, and drawn as written in fragment
  labels and conditions, dividers, group names, a creation's arguments and a participant's messages to itself. Before,
  `#…;` was decoded everywhere and `&…;` mostly nowhere. A plain `&` in a ZenUML title (`title R&D`) is no longer drawn
  as `&amp;`.
- Math (Mermaid 13): a formula that does not typeset (TeX that does not parse, a construct the math layout lacks) is
  drawn as written, `$$` and all, with the new `unrendered-math` warning (`WarningKind::UnrenderedMath`), where the
  render failed before; so are the formulas of a label past its 32nd and one nested deeper than 128 levels. A formula
  past the other input limits (expansion, size) still fails the render. Each formula is drawn in a `<g role="math" aria-label="…">` named by its
  TeX, as Mermaid 13 does. The formula size stays KaTeX's (1.21 em; Mermaid 13's MathJax uses 1.13 em).
- Icons (Mermaid 13): a Font Awesome label icon (`fa:fa-car`) that no registered pack holds is shown as written with
  the new `missing-icon` warning (`WarningKind::MissingIcon`), where the render failed before; so is one in a superscript
  or subscript (`unsupported-markup`). The duotone prefix `fad:` is recognized (drawn from a pack named `fad`). A label
  icon's body is rebuilt to the shapes Mermaid 13 keeps (`g`, `path`, `rect`, `circle`, `ellipse`, `line`, `polyline`,
  `polygon`, with transforms and `style` declarations) instead of failing for anything but `<path d fill>`; what that
  drops (`defs`, gradients, `use`, `image`, `text`) or repaints (`url(…)` paints become the text colour) warns
  `unsupported-markup`. The Font Awesome Free fallback (`fa7-solid`, then `fa7-regular`, `fa7-brands`) stays, a
  deliberate difference from Mermaid 13, which looks only in the pack named by the prefix. Icons zonks keeps as text
  (families without HTML labels) and mindmap node icons (`::icon()`, drawn by Mermaid 13, not by
  (sequence labels) and mindmap node icons (`::icon()`, drawn by Mermaid 13, not by
  zonks) warn `unsupported-markup`.
- Labels (Mermaid 13): a label draws only Mermaid 13's tags, `b`/`strong`, `i`/`em`, `u`/`ins`, `s`/`strike`/`del`,
  `sub`, `sup`, `br` and `<a>`; every other tag is drawn as written text, with one `unsupported-markup` warning per
  render. Labels with `<div>`, `<table>`, `<script>`, comments or attributes outside the old subset rendered nothing
  before (an error); `List<T>` now keeps its `<T>`, and `<code>` and `<p>` are text. zonks keeps `<span
  style="color:…">` colouring, which Mermaid 13 draws as text. Attribute values outside their rules are dropped.
- Labels (Mermaid 13): only Mermaid 13's entity names decode (`&amp;`, `&copy;`, `&rarr;`, `&colon;`, … and numeric
  references); others are drawn as written (`&alpha;`), where a name such as `&notanentity;` failed the render.
- Labels (Mermaid 13): `<img>` is drawn only when the integrator sets `imageLabels: true` (`initialize`, never front
  matter); otherwise it is text. Images take Mermaid 13's sizes (one given side makes a square, none five times the
  font size) and `preserveAspectRatio="xMidYMid meet"`. `dompurifyConfig` is ignored instead of failing the render,
  also with tree view icons, and warns (`unsupported-setting`).
- Labels (Mermaid 13): a written `\n` (either case) breaks the line in every label of every diagram type, outside
  `$$…$$` math; sequence messages and notes, class notes, Markdown strings and state transitions drew it as text.
- Markdown (Mermaid 13): `markdownAlwaysOn` (top level or per diagram type) reads every label as Markdown; it is on by
  default for `state`, `er`, `requirement`, `kanban`, `architecture` and `mindmap` and off elsewhere. Class labels
  are now plain by default (`**x**` and `-String id` draw as written; Mermaid 12 read their emphasis). Markdown
  reads Mermaid 13's subset: code spans draw monospace without their backticks, `-`/`*` lists draw as `•` bullets
  (one nested level `◦`), and `[text](url "title")` is a link.
- Links (Mermaid 13): label links open in `_blank` with `rel="noopener noreferrer"` unless they name another allowed
  target. Every link, in labels and `click`/`link` statements, refuses `tel:`, network paths (`//host`) and URLs
  holding `<` or `>`; the policy is `http:`, `https:`, `mailto:` and relative links. Under `securityLevel: stricter`
  label links and images are relative only.

- Mermaid 13: a flowchart `subgraph` without an id takes a generated one (`subGraph<n>`) and no title; 12.4.1 failed
  with `Cannot read properties of undefined`. An ellipse vertex `A(-text-)` draws as an ellipse; 12.4.1 failed with
  `No such shape: ellipse` (`ellipse` stays no shape-data name).
- Mermaid 13: a comma inside a `style` or `classDef` value no longer cuts it (D706). State, class and block diagrams keep
  `fill:rgb(255, 200, 200)`, `hsl(…)` and font lists whole; flowchart `style`, `classDef` and `linkStyle` keep a
  `font-family` list (`Georgia, Times New Roman, serif`), where 12.4.1 kept only its first name. A declaration that
  stays invalid (a parenthesis left open, a `\`) is dropped alone with an `unsupported-style` warning.
- Mermaid 13: a `classDef` declaration outside the supported subset (an unknown property such as
  `stroke-dashoffset`, a value such as `font-style:bold`, `font-size:50%` or `fill:notacolor`, a character outside
  printable ASCII) is left out of the stylesheet with an `unsupported-style` warning, as Mermaid 13 drops it; before,
  the render failed. A label `font-size` zonks does not measure is measured rounded (`16.1px`) or at the inherited size
  (`50%`, `1.5em`), with a warning, instead of failing.
- Mermaid 13: a class diagram's `classDef` applies to every class with its CSS class, also to classes given it after
  the `classDef` line (`classDef pet …` then `class Cat:::pet`); 12.4.1 styled only the classes that had it already.
- Mermaid 13: a state composite whose last concurrency region is empty (a trailing `--`) draws without regions, with
  the new `ignored-statement` warning (`WarningKind::IgnoredStatement`), instead of failing with `No such shape:
  divider` (D115).
- Block diagrams follow Mermaid 13's model (D442, D443, D445): an edge chain `a --> b --> c` declares every block
  and edge (Mermaid 12 kept an unnamed block and `c`); `class` reaches blocks declared later and trims its ids
  (`class a, b`); `root` is an ordinary id; a block later opened as `block:a … end`, or a composite opened again,
  keeps its place and adds the new children; the rest of a chain in a composite header (`block:a --> b`) stands
  beside the composite; `style` applies after every statement, and ids no block declares are skipped with an
  `unknown-target` warning instead of failing. Generated ids (`id-<n>`) are numbered in source order.
- Block diagrams: `columns 0` reads as `columns auto` and a span `:0` as `:1`; spans are capped at 1,000 columns and
  `space:n` at 100,000 cells; block-arrow directions are trimmed (`( right , left )` draws); `block.padding` below 0
  lays out at 8 and above 1,000 at 1,000. Each fallback warns `out-of-range-setting`; before, these failed.
- Block diagrams without blocks (only `columns`, `classDef`, `class` or `style` statements) draw an empty document
  instead of failing with `an empty block diagram`.
- Block diagrams: a composite whose body holds no block (`block:a`, `columns 1`, `end`; also only `classDef` or
  `space:0`) draws its empty box when it is the only block, as in Mermaid 13, instead of failing with `block diagrams
  without height`. A body without any statement stays a parse error, as in Mermaid 13.
- Requirement diagrams follow Mermaid 13's syntax: blanks before a line end no longer swallow the line break, so
  `requirementDiagram `, `requirement a { ` or `risk: high ` with trailing blanks parse (D431); `direction` is a
  statement only at the start of a line and ends its line, so `a - traces -> b direction LR` is a relation to
  `b direction LR` and `direction LR;` is a syntax error (D432).
- Requirement diagrams: a relationship that names no requirement or element is left out with an `ignored-statement`
  warning, and an element that shares a requirement's name is drawn as a box of its own (D434); both failed the render.
- Kanban diagrams follow Mermaid 13: `accTitle: …`, `accDescr: …` and `accDescr { … }` set the accessible title and
  description instead of adding an item (D742); a column id used again names the first column, retitled by a later
  shape or `@{ label }`, with its cards appended, where each column drew the cards of both (D855); only the four
  priorities with a colour draw a bar (D375); shape data that is a scalar or a list is ignored, and a board without
  columns renders, where both failed; data that is `null`, a bad `shape` and a decoration before any item fail with
  Mermaid 13's messages.
- New warning kind `IgnoredStatement` (`ignored-statement`): a statement that is accepted but draws nothing.
- Architecture (Mermaid 13, D504): two edges between the same ordered pair of ends both draw, on separate routes,
  where Mermaid 12 failed with `Can not create second element with ID`. An edge end that names a group fails with
  `The left-hand id [g] is a group. Add {group} to a service inside it instead.` instead of v12's `TypeError` text.
  `{group}` on an end whose service or junction is in no group is ignored with a `conflicting-constraint` warning;
  before, the end still moved to the (absent) group border.
- C4 (Mermaid 13, D452/D453/D454, #683, #730): `direction TB|BT|LR|RL` is a statement at the top level or in a
  boundary's braces (inherited by nested boundaries, the last wins) and sets the grid's fill order: in LR and RL a line
  of `c4ShapeInRow` elements is a column, BT and RL put the lines in the opposite order (approximated in the Mermaid 12
  packer zonks keeps; nested boundaries are only reversed); Mermaid 12 refused any line holding the words. An unquoted
  argument stops at `)` and at the line end, a tab may come before an opening quote, a trailing `%%` comment keeps its
  line break, a lone `title` is an empty title, `title` and `accDescription` run over a `#`, and the title is trimmed.
  A `$name="value"` argument where an alias or a label belongs sets the field it names and leaves the slot empty
  (Mermaid 12 stored the object, which drew `[object Object]` or failed in a boundary). `accTitle:` sets the
  accessible `<title>` instead of the drawn title, the front-matter title is drawn when the text has none, and
  `Boundary(global, …)` is an ordinary boundary instead of merging into the top level.
- C4: an empty `%%` line between statements counts as a line break (Mermaid 13's `nl`); before, it failed with
  `expected a statement`.
- C4 (Mermaid 13, D808, D457): an `UpdateRelStyle` `$name="value"` sets the field it names in any slot (`$lineColor`
  after the offsets no longer becomes a `NaN` offset), and an offset that is no number counts as 0 with an
  `invalid-setting` warning instead of failing the render.
- ZenUML (Mermaid 13): a call to oneself shows its assignment (`r = m()`, typed `r:T = m()`) and no longer replies it;
  the reply of a typed assignment names the type (`T r = A.m()` replies `r : T`). A creation is labelled `«args»`
  instead of `«create»(args)`, and a signature with arguments loses the spaces around its punctuation (`m(1 , 2)` is
  `m(1,2)`).
- ZenUML (Mermaid 13): conditions, section and group names, dividers, creation arguments and messages to oneself draw
  tags, a written `\n` and Markdown (also with `markdownAlwaysOn`) as written; a Markdown string there no longer warns.
  The `=` left at a divider's ends are not drawn.

### Fixed

- A font family nobody supplied, without a generic family after it (`fontFamily: Open Sans`,
  `sequence.actorFontFamily: Open Sans`), no longer fails sequence, ZenUML, class and ER diagrams: the text is laid out in
  `serif`, as in the other diagram types, and every type warns (`unsupported-setting`).
- An XY chart switch that is no boolean (`xyChart.showLegend: maybe`, `"false"` included), a group of theme variables
  that is none (`themeVariables.xyChart: [1]`), a negative `sankey` `width`, `height`, `nodeWidth` or `nodePadding`,
  `kanban.sectionWidth` or `architecture.padding`, and an `architecture.iconSize` of 0 or less are dropped with an
  `invalid-setting` warning, as in Mermaid 13 (which draws an icon size of 0). Most failed the render.
  `themeVariables.xyChart.plotColorPalette` may be a list.
- Notes in state diagrams with a `noteBkgColor` or `noteBorderColor` of `none` or `transparent`, and flowchart shapes with
  `fill:none` or `stroke:none` (`doc`, `win-pane`, `cross-circ`, …), are drawn; they failed the render.
- Labels: the space between text and a `$$…$$` formula is kept, as in Mermaid 13.
- Sequence notes and git tags in zonks's default theme and the `redux` themes have the shadow of the other boxes, as in
  Mermaid 13; they referred to a filter the SVG does not define.
- XY charts, quadrant charts and empty pies are no longer clipped: the view box grows to hold a value beside the longest
  bar, a point or axis label past the edge and the whole circle of a pie without slices, as in Mermaid 13. A quadrant
  chart does so with a `chartWidth` or `chartHeight` too, so its SVG can be larger than the chart size set, by at
  most a quarter per side, and wraps its long axis labels there. Charts whose text fits are unchanged.
- Graph labels: an HTML `id` that spells a colour of the theme (`<span id="efefef" style="color:red">`) no longer makes
  the label lose its inline styles.
- Security: a diagram's `journey.titleColor`, `titleFontFamily`, `titleFontSize` and `actorColours`, `sankey.linkColor`
  (site configuration also `nodeColors`), `c4.fontWeight`, `boundaryFontWeight` and `messageFontWeight`, and
  `sequence.messageAlign` and `noteAlign` could write an external `url(…)` into the SVG. They are dropped with a
  warning; no setting of any diagram type puts a reference outside the document into the SVG.
- XY charts render with the themes `redux`, `redux-dark`, `redux-color`, `redux-dark-color`, `neo` and `neo-dark`; every
  one failed with `themeVariables.xyChart.dataLabelColor`. Data labels take the theme's `primaryTextColor`.
- Graph labels: Markdown, tags, line breaks and icons beside a `$$…$$` formula are drawn, and the label wraps, as in
  Mermaid 13; Markdown was drawn with its asterisks and tags as written text.
- Sankey, Venn and Ishikawa diagrams: the title is the SVG's accessible title (`<title>`, `aria-labelledby`); an Ishikawa
  diagram without a front matter title takes its effect. As in Mermaid 13.
- Cynefin: `accTitle` and `accDescr` are written once; the SVG held a second `<title>` and `<desc>`.
- Git graph: a `<br>` in a branch name is text, as in commit ids and tags and as in Mermaid 13; a written `\n` still
  breaks the line.
- Event modeling: a namespace has one lane per band, as in Mermaid 13; a lane was drawn for each of its frames.
- Markdown labels: a code span ends in its line, so a label in single backticks over two lines (a mindmap's
  `` id[`**Start** with `` … `` a second line`] ``) draws its backticks and its Markdown, as in Mermaid 13; it was one code
  span with `**` in it.
- Flowchart, swimlane and agentflow: a shape data label (`A@{ label: "a_b **c**" }`) is drawn as written; Markdown is
  read in it only in backticks (``label: "`a **c**`"``, which was drawn as code) or with `labelType: markdown`, as in
  Mermaid 13.
- Use case diagrams: `<`, `>` and `&` in a label are drawn as the characters (`x < y` was `x &lt; y`), and `<b>`, `<br>`
  and the other label tags are drawn as in every other label; stereotypes and JSON texts are drawn as written, Markdown
  in them too (`<<*Core*>>` was italic). The accessible names hold the same text. As in Mermaid 13.
- Journey: the axis arrow of a journey without tasks (or with a large `journey.height`) and without a title is no longer
  cut off at the bottom.
- Venn: quotes around a `title` are no part of it, as in Mermaid 13.
- Wardley map: a stage with an empty second name (`"Genesis" / ""`) keeps its `/`, as in Mermaid 13.
- Timeline: a front matter `title` is drawn where the text has none, and `accTitle`/`accDescr` are written, as in
  Mermaid 13.
- Event modeling: a frame's quoted data (`tf 01 ui Cart "hello"`) is drawn, and data is drawn as written, as in
  Mermaid 13: its lines and indentation are kept, tags and `&name;` are text, and `{a:1}` no longer loses its last
  character. A box is as large as its text; it was sized from a third of the text's markup before.
- Flowchart: the `state` shape (`A@{shape: state}`) is drawn, as `rounded`, instead of failing the render, as in
  Mermaid 13.
- Mermaid 13: front matter may follow blank lines, `%%` comments and whole directives (which still apply), also
  indented, and may be empty (`---` twice); it failed with "frontmatter not recognized" before. An indented block closed
  only by a `---` at the line start, and a second block, are skipped with an `ignored-setting` warning.
- Treemap: a class's `fill`, `stroke` and `stroke-width` paint a leaf's box only, not its label and value; `color` and
  the font styles paint the texts, as in Mermaid 13.
- Texts that are no labels are drawn as written, as in Mermaid 13: git commit ids, tags and branch names (`R&D` was
  `R&amp;D`, `x=1` was `x&equals;1`; character references are read, tags are text), railroad terminals, nonterminals
  and rule names (`&name;` stays as written), tree view descriptions, sequence diagram titles, and the accessible title
  and description (`accTitle`, `accDescr`) of every diagram.
- A `&name;` Mermaid 13 does not decode (`&alpha;`) is drawn as written in the diagrams that draw their own text, as
  graph labels draw it.
- Math in graph labels, Markdown strings, notes and Ishikawa diagrams reads its TeX as written: the `&` of
  `\begin{cases}a&b\end{cases}` separates columns (it drew `amp;`), and `<`, `&lt;` and `#lt;` are the relation. The
  text beside a formula may hold `&` and character references. In sequence diagrams an entity code (`#35;`) beside a
  formula, or in the text of one that does not typeset, is its character.
- An `<i class="…">` in a label that is no empty Font Awesome reference (`<i class="foo">x</i>`,
  `<i class="mdi mdi-home"></i>`, `<i class="fa fa-car">x</i>`) no longer fails the render; its text is italic, as in
  Mermaid 13.
- A front matter title with `<`, `>` or `&` in a graph diagram no longer fails the render ("flowchart titles with markup
  are not implemented"); it is drawn.
- Flowchart: a node text with an `@` (`A[me@example.com] --> B`) parses again: brackets, parentheses, braces and `|`
  end an edge id, as in Mermaid 12.3.0 and later (jdi #692), so an edge id may also follow a node's brackets or shape
  data directly (`A[bla]e1@--> B`, `A@{shape: circle}e1@--> B`) and an id holding a bracket (`A e[1]@--> B`) is an
  error. Shape data may be followed by blanks before an edge id or the line end (`A@{shape: circle} e1@--> B`), as in
  Mermaid 12.4.1 (#7032). Agentflow keeps its own rules.
- Block diagrams: edges render with any `flowchart.curve` (`linear`, `rounded`, `step`, ...) as in Mermaid 12.4.1;
  before, every curve but `basis` failed the render (jdi #693). An unknown curve draws as `basis`.
- Mermaid 13, agentflow: a lone `%` in a label or edge text is text (`a[50% done]`, D463); `%%` still starts a comment.
- Mermaid 13, agentflow: a comment before the header is skipped whatever it holds (`%% direction LR`, `%%x@y`, D691).
- Agentflow: multi-line shape data with commas ending its lines (`protocol: "mcp",`) reads as Mermaid's one retry
  without them reads it (D464), also with quoted values, comments, block scalars and flow lists; it failed before.
- Agentflow: the reserved id `connectors` draws no node, and its edges are left out with an `ignored-statement`
  warning, instead of failing the layout with `edge source`.
- Mermaid 13: flowchart and agentflow shape data with YAML anchors, aliases or tags (`x: &a 1`) is a parse error.
- Math: content a negative space (`\kern-1em`, `\hspace{-1em}`, `\mkern-18mu`) moves left of the formula, or leaves
  past its right edge (`a\kern-1em b`, a trailing `\kern`), stays inside its label; before, the label was cut to the
  formula's narrower box (no room at all for a formula of negative width), so the ink crossed the node border. Negative
  spaces keep TeX's meaning on purpose (what follows moves left); Mermaid in Chromium draws them as no space.
- Math: `\!` (`\negthinspace`), `\negmedspace`, `\negthickspace` and `\mkern-1mu`/`-3mu`/`-4mu`/`-5mu` now take
  their negative TeX widths (-3mu, -4mu, -5mu, ...): `a\!b` sets `b` closer to `a`. Before, they drew as positive
  spaces, as Mermaid in Chromium does (KaTeX writes them as space characters); zonks follows TeX here on purpose.
- Layout: a forced `layout: grid` no longer fails with `No route in the current scope geometry` where a label sat just
  beyond the arrow stubs of a node side with several connectors (`fuzz-elk-random-840`, broken since 0.2.5, and
  `content-processing-solution-accelerator` at grid `rowGap` 150 / `columnGap` 50). When the first pass finds no
  route, the retry keeps labels a turning room beyond the stubs; layouts the first pass routes are unchanged.
- Forced grid (`layout: grid`): edge labels keep off the side a self-loop docks on, so a loop no longer runs through
  another edge's label or arrowhead, or fails to find room for its ends; a self-loop's label also clears an arrowhead
  that reaches past its node's corner.
- Forced grid (`layout: grid`): where grid cells or columns sit closer than the edge clearance, an edge no longer runs
  through or along a neighbouring node or another edge's arrowhead; the layout widens the gaps it needs.
- Forced grid (`layout: grid`): several edges ending on one subgraph from the same side keep their arrowheads apart.
- Layout: an arrow into a node only a few pixels wide (a thin trapezoid) stays on the node's side that it enters,
  rather than following a straight line onto the slanted outline next to another edge, where its arrowhead ran into
  that edge (seen in swimlanes; broken since 0.3.0).
- Grid layouts (`layout: grid`, architecture diagrams): an edge label no longer overlaps a label in the row the grid
  adds below its contents for labels without room (seen with a labelled self-loop turned to another side); such a
  layout failed with an `InvalidGeometry` label-overlap error instead of a drawing.
- Grid layouts without cells (architecture diagrams, `Placement::Grid`): an edge label moved to a row of its own below
  the content no longer meets an arrowhead that reaches past the bottom corner of a flat node.
- Grid layouts without cells (`Placement::Grid`): where every pass of a layout with edge labels fails, the passes run
  once more with the labels placed beside the ends' flow sides instead of the sides the ends dock on; neither placement
  routes every layout the other does. Layouts that routed are unchanged.
- Playground and Zonks Desktop: the preview draws text set in `Arimo` or `Liberation Sans` with the Noto Sans the
  engine measured it with, instead of a font of the system.
- Playground and Zonks Desktop: a diagram with Font Awesome icons while the Font Awesome Free packs are off (or failed
  to load) names the setting under the `missing-icon` warning, as it did when a missing icon was an error.
- ZenUML (Mermaid 13): a quoted assignee (`"r s" = A.m()`) and a stereotype with a `>` or a tag (`<<a > b>> A`) failed.
- ZenUML (Mermaid 13): an escaped `\n` in a quoted method, label, reply or `ref` title breaks the line (in a method with
  arguments it is a space).
- Deeply nested blocks in the `pixel` look took time cubic in their depth, outside the work budget (400 levels: 29 s);
  the outlines now take time linear in it and count against the budget. Same output.

## [0.3.1] - 2026-12-20

### Added

- Themes: the native theme `phosphor`, in terminal style. `phosphor-dark` draws phosphor green lines and text on a
  near-black screen, with amber notes and twelve series colours (pie slices, git branches, chart lines, container
  colours) in ANSI-like hues as bright as the green; `phosphor` draws deep green ink on pale paper with light green
  nodes and a darker set of the same hues. Colours only: the theme keeps the default font. The playground and the
  desktop app offer it as the Phosphor palette.

### Fixed

- Fonts: the `fallback-fonts` feature also bundles Noto Sans Arabic (`NotoSansArabic-Regular.ttf`, first in
  `fonts::FALLBACK_FILES`; the Arabic blocks only, 130 KiB, the feature 3.7 MiB), so Arabic labels draw joined with
  the default fonts. Before, Noto Sans Math drew 62 Arabic letters unjoined without a warning, and teh marbuta,
  the Persian and Urdu letters and the vowel marks as missing glyphs. `fonts::FALLBACK_FILES` (and the deprecated
  `NOTO_FILES`) now hold 9 names, so their type changes from `[&str; 8]` to `[&str; 9]` (code that names the
  array type or destructures it needs the new length); the `@zonks/wasm` package ships the face (19 font files) with its OFL text.
- Text: a base character with a combining mark, joiner or variation selector its face lacks no longer fails the render
  (`no supplied font shapes "…"`, exit 1 since 0.3.0 for `محمّد`, `한` or `😀` with U+0301). The cluster takes the first
  face that shapes it whole (keycaps such as `1️⃣` and `9⃣` from Noto Emoji, which failed in 0.2.6 too); without one
  its base draws in its own face and the mark as the missing glyph, with a `missing-glyph` warning.
- PNG output: text that needs more than one face draws each character with the face the layout measured it with, as
  the SVG does (since 0.3.0 a label with `→`, `≥`, `≤` or `∞` came out entirely in Noto Sans Mono, wider than its box;
  multi-word Devanagari and Arabic, and emoji flag, ZWJ and skin-tone sequences inside text drew missing glyphs).
  The command line splits each such label line of the inlined SVG into one positioned span per face (an internal,
  hidden helper of the library, `split_text_by_face`) and rasterizes that with usvg's own fallback off for those
  spans.
- Documentation: the native theme `hornet` (yellow on white, `hornet-dark` yellow on charcoal; built in since 0.1.2)
  is named in every theme list: the README, the command line's `-t, --theme` help in its README, the library's crate
  documentation, the playground README and the desktop app's session. A test keeps these lists equal to the native
  themes of `zonks::themes()`.
- Themes: a colour variable that is not a string (`gradientStart: [null]`, an array, `true`, an object) is written
  into its attribute as Mermaid writes it, JavaScript's `String(value)` (`[null]` empty, `["#f00","#0f0"]` as
  `#f00,#0f0`, an object `[object Object]`). Before, a timeline gradient failed the render
  (`themeVariables.gradientStart`), gitGraph wrote JSON (`[null]`) and the other families left the attribute out.
- Themes: class-diagram notes draw their text in the theme's note text colour (`noteTextColor`), as Mermaid's HTML
  note labels show it; before, they took the class text colour, light on the light note of `hornet-dark`. The
  journey title no longer carries an empty `fill=""` (Mermaid's default `journey.titleColor`), which resvg and the
  command line's PNG output painted black; it takes the diagram's text colour in every viewer.
- Math: the labels of `\xrightarrow`, `\xleftarrow` and the other extensible arrows stretch the arrow under them, and
  the next symbol starts after the label. A `+`/`-`-signed `mpadded` width, height or depth is read as an increment
  over the content's size (MathML 3); before, a label wider than the arrow overlapped the following symbols and the
  node border, as in Chromium.
- Configuration: an explicit `elk.lineHops`, `layered.lineHops` or `swimlane.lineHops` other than `false` for the
  layout in use warns `unsupported-setting` (line hops are not drawn yet; crossings stay plain). Front matter and
  directives keep Mermaid's `layered` and `edgeRouting` sections, which they used to drop. Under `layout: grid` an
  explicit `grid.lineHops` other than `false` warns the same way. Front matter and directives also keep
  `flowchart.stepDuration` and `flowchart.stepNumbers`, and the default configuration gains Mermaid's `layered`
  section (no rendering change).
- Math: `\colorbox`, `\fcolorbox` (with its border), `\raisebox`, `\llap`/`\rlap`/`\clap` and their `\math…` forms,
  `\phantom`/`\hphantom`/`\vphantom` and `\begin{CD}` render instead of failing the label. Lengths take the CSS
  absolute units (`pt`, `pc`, `in`, `cm`, `mm`, `Q`) and the MathML 3 pseudo-units (`width`, `height`, `depth`), so
  `\llap` and `\clap` overlap as in TeX (Chromium, without pseudo-units, draws them as `\rlap`). `scriptlevel` is
  honoured, so `\displaystyle` inside a script returns to full size as in Mermaid.
- Math: `\raisebox` lengths in `ex` render (the font's x-height), and TeX-only units (`mu`, `bp`, `dd`, `sp`, …) are
  ignored as in Chromium instead of failing the label. A leading `\llap`/`\clap` or a `CD` left label stays inside its
  node: the label grows by the part left of the formula.

## [0.3.0] - 2026-12-17

### Added

- Themes: `containerColors: true` colours containers with the native themes: subgraphs, swimlanes, collapsed
  subgraphs, composite states, use-case system boundaries, composite blocks and agentflow groups each take the next
  colour in rotation, as under Mermaid's `redux-color` (which still colours them on its own). Borders are the palette's
  twelve series colours (those of its pie and XY charts), fills the same colour mixed into the canvas (12 % in light
  variants, 22 % in dark ones); `themeVariables.containerBorderColors` and `containerFillColors` override them, also
  with a Mermaid theme. Without such colours the setting warns (`unsupported-setting`); a value other than `true` or
  `false` warns `invalid-setting`. The command line takes `--container-colors`, the playground and the desktop app a
  "Container colours" setting. Off by default: no output changes.
- WebAssembly: `loadFonts({ fallback, from })` in `@zonks/wasm` (web and Node entries) reads the packaged fonts in the
  order `setFonts` takes them, the Noto fallbacks included unless `fallback: false`: from `fonts/` beside the module
  by default, or from a directory URL (a path in Node) or a reader function. The package's web entry is now
  `index.js` (the glue and `loadFonts`). The Node entry's `init()` and `createInstance()` pass the Noto fallbacks by
  default (`fallbackFonts: false` leaves them out).
- Fonts: embedded faces are subset to the characters the SVG draws with them (skera, the fontations subsetter; the
  glyphs those characters reach through the default layout features stay), so an embedded face is a few KiB instead
  of its whole file: over the playground samples an SVG grows by 8 KB (median) instead of 470 KB, a flowchart with
  CJK, emoji and math labels is 42 KB instead of 4.1 MB, and embedding costs about 0.4 ms per render. Chromium draws
  the subsets with the advances of the whole files. Tabs and line breaks keep the space they draw as. CSS in the
  diagram that changes the drawn characters widens the subsets: `text-transform` and small caps keep the case
  variants, `content` and `quotes` strings, emphasis marks and `text-overflow: ellipsis` their characters,
  `font-variant`/`font-feature-settings` every layout feature. Where the characters cannot be
  determined (`content: attr(…)`, a `var()` in these properties), and for faces that cannot be subset (OS/2 `fsType`
  forbidding it, OpenType-SVG glyphs, bitmap glyphs only, AAT or Graphite layout, kerning from a `kern` table without a
  GPOS `kern` feature, a subsetting error), the face is embedded whole with the new `whole-font` warning
  (`WarningKind::WholeFont`).

- Fonts: the `fallback-fonts` feature also bundles Noto Sans Hebrew and Noto Sans Coptic (`NotoSansHebrew-Regular.ttf`,
  `NotoSansCoptic-Regular.ttf` in `fonts::NOTO_FILES`, after the symbol faces and before the CJK subset; 103 KiB
  together, the feature 3.6 MiB), so Hebrew and the Coptic letters the Liberation set had draw again with it. The
  `@zonks/wasm` package and the desktop fonts ship them with their OFL texts.
- Architecture: an `align` statement that conflicts with the earlier ones, the groups or the edge sides is left out
  with the new `conflicting-constraint` warning (`WarningKind::ConflictingConstraint`) at its source position instead
  of failing the render. The statements are added in declaration order, each kept while the layout still has a
  solution; diagrams whose alignments all hold render as before.

### Changed

- `zonks-katex` 0.3.1: code cleanups for Clippy 1.100, no change in behaviour.

- Fonts: the cargo feature `noto` is renamed `fallback-fonts` and is on by default in `zonks` and `zonks-cli`, so the
  library and the command line draw math, emoji, symbols, Devanagari, Hebrew, Coptic and the CJK subset without a
  supplied font (3.6 MiB more; `--no-default-features --features png` builds the CLI without them). `noto` stays as an
  alias of `fallback-fonts`; `fonts::FALLBACK_FILES` and `fonts::BUNDLES_FALLBACKS` replace the deprecated
  `fonts::NOTO_FILES` and `fonts::BUNDLES_NOTO`; the WebAssembly `version()` reports `fallbackFonts` (and still
  `noto`), and `cargo xtask wasm build --fallback-fonts` replaces `--noto`. `zonks-wasm` still bundles no fonts by
  default.

- Fonts (breaking): font embedding is on by default (`Options::embed_fonts`, `EngineSession::set_embed_fonts`, the
  WebAssembly `embedFonts` option), so an SVG draws as laid out in viewers without the fonts. The command line
  embeds in SVG output and takes `--no-embed-fonts` to leave the fonts out (`--embed-fonts` is still accepted); PNG
  output never embeds them. An SVG whose fonts cannot be embedded (a CSS value or selector the embedding cannot
  resolve, a font collection, a face whose licence forbids embedding, more than 32 MiB of font data) is returned
  without them and the new `fonts-not-embedded` warning (`WarningKind::FontsNotEmbedded`) instead of failing the
  render. Embedding is not charged to the work budget, so a render that fits its budget keeps its fonts and spends
  the same units with or without them. The playground and desktop previews still register the fonts with the page
  and embed nothing; their exports embed subsets.

- Fonts: the bundled Noto faces keep only the layout features and language systems zonks's shaping can reach
  (harfrust's default features, each script's default language system; no user features, buffer language or vertical
  text), and Noto Sans Math drops its MATH table, which zonks never reads: 1.8 MiB less in all (the CJK subset 1.4
  instead of 2.5 MiB). Every character and its shaping stay as they were, so renders do not change; embedded faces
  (`embed_fonts`) are smaller by as much.
- Fonts (breaking): the bundled default set (`bundled-fonts`) is Noto Sans and Noto Serif (regular, bold, italic,
  bold italic) and Noto Sans Mono (regular, bold) instead of Liberation Sans, Serif and Mono, subset to Latin, Greek
  and Cyrillic (`crates/zonks/assets/fonts/core`, 3.7 MiB). The generic families and `Arial`, `Helvetica`, `Times`,
  `Times New Roman`, `Courier` and `Courier New` resolve to them, in any font set (a set without the Noto families
  leaves them unresolved). Noto is not metric-compatible with Arial, Times or Courier: text measures wider than in a
  browser with those fonts, so every diagram with text changes width. Italic monospace is synthesized (Noto
  Sans Mono has no italic). The default set no longer covers Hebrew, the Coptic letters of the Greek block, the
  private-use glyphs and a few symbols Liberation had (∏ ∑ ∫ ∟ ∕ ↨ ⌂, ☺ ☻ ☼, the planet and gender signs, the card
  suits, the notes); the Noto fallbacks draw the symbols, Hebrew and Coptic. The `fallback-fonts` feature's `NotoSans-Regular.ttf` becomes
  `NotoSansDevanagari-Regular.ttf` (`fonts::NOTO_FILES`), Noto Sans' Devanagari, which the default faces leave out,
  under its own family name Noto Sans Devanagari (a fallback face, never a face of the Noto Sans family);
  the feature is 3.6 MiB instead of 5.2 MiB. The `@zonks/wasm` package and the desktop fonts ship the Noto files and
  their OFL texts, 18 font files as before.
- Fonts: the bundled default faces (Noto Sans, Noto Serif, Noto Sans Mono) carry Arial's line metrics (ascent 0.905,
  descent 0.212, line gap 0.033 em in hhea and OS/2 typo metrics, instead of upstream Noto's 1.069 + 0.293 em), the
  line box Mermaid's spacing assumes: `line-height: normal` is 18 px at 16 px again, and sequence, timeline, C4,
  railroad, zenuml and other line-height-driven diagrams have the heights they had with Liberation. Accented capitals
  reach slightly above the ascent, as in Arial. The Noto fallbacks keep their metrics.
- Fonts: a character a label's families lack is drawn with a dedicated fallback face before a face of another
  default family (`sans-serif`, `serif`, `monospace`: Noto Sans, Noto Serif, Noto Sans Mono). With the `fallback-fonts`
  feature, arrows and math symbols (`→`, `∈`, `∞`) in Noto Sans and Noto Serif labels and math text come from Noto
  Sans Math (or Noto Sans Symbols 2) instead of Noto Sans Mono; without it Noto Sans Mono still draws them.
  Caller-supplied sets follow the same rule by family name; in a set without these families supply order decides as
  before.
- Git graphs: a theme lacking `gradientStart`, `gradientStop` or `dropShadow` falls back to the default theme's value
  instead of writing Mermaid's `undefined` into `stop-color` or the branch labels' `filter`; a missing `filterColor`
  (which the default theme lacks too) leaves `flood-color` out, so the drop shadow is SVG's black. Built-in themes
  render as before.
- Errors name where the failing element is declared (line and column) in every graph family: requirement, use case,
  mindmap, ER, state and agentflow diagrams now do as flowcharts and class nodes did, and class diagrams also for
  relation edges, notes and namespaces. Rendered SVG output is unchanged.
- Treemap: a leaf label or value whose inline style Mermaid re-writes (`style("font-size", …)` to a new size, or
  hidden) carries its colours as Chromium's CSSOM serializes them: hex and `hsl()` colours become `rgb()`/`rgba()`,
  colour keywords lower case (`fill: rgb(255, 255, 255);` instead of `fill: #ffffff;`). Colour forms whose serialization zonks
  does not port (`oklch()`, `lab()`, `color()`, `color-mix()`, relative colours) stay as written with an
  `unsupported-style` warning.
- Venn: subset ids named like `Object.prototype` members (`constructor`, `toString`, …) render as in Mermaid 12.4.1
  instead of failing: venn.js finds them through the prototype chain, so the layout counts them as positioned early and
  inside every label area, their venn.js colour is dropped, and an unlabelled one fails as Mermaid does
  (`label.split is not a function`). `__proto__` still fails, as it does in Mermaid.
- Venn: `fill-opacity` and `stroke-width` style values follow Chromium's CSSOM for comments, escapes, the newer length
  units (`lh`, `cap`, `svh`, `cqw`, …), `var()` (kept as written) and `calc()`, `min()`, `max()`, `clamp()` (simplified
  as Chromium serializes them, e.g. `calc(1in + 1em)` → `calc(1em + 96px)`) instead of failing. Values Chromium keeps
  unsimplified (`min(1px, 2em)`, typed division, `pi`), other functions and typed products still fail explicitly.
- Wrapped HTML labels keep their white space, as Chromium does under Mermaid's `white-space: break-spaces`: runs of
  spaces, leading and trailing spaces and tabs (advanced to their tab stops, eight spaces apart) are measured and drawn,
  a line may break between spaces and after a space before punctuation such as `!` or `)`, and segment breaks force a
  line break. Labels at their natural width still collapse white space. Graph layouts with wrapped labels that hold
  such white space can change.

### Removed

- The Liberation fonts, among them the GNU GPL Liberation Serif 1.07.4 regular face of the default set: the bundled
  fonts are all under the SIL Open Font License 1.1. Liberation is gone entirely: no family name resolves to it any
  more, and the tests compare against Chromium measurements made with the bundled Noto faces.
- `zonks_flow::LayoutOptions::nested_groups` and the shared-layer group layout it switched to outside lane mode:
  nested groups have been the default since 0.1.0, and every layered layout outside lane mode now nests linked groups.
  Lane mode keeps shared layers (lanes, and the groups in them linked to the outside, stay open). Rendered output is
  unchanged. Code that names the field (struct literals, field access) no longer compiles; an options JSON that still
  carries `nested_groups` deserializes, the key ignored. Also removed: the tooling switch
  `zonks::inspect::with_shared_groups` (feature `inspect`).

### Fixed

- Themes: a `theme` that names no built-in theme (`zonks render -t nope`, `theme: nope` in front matter or a directive,
  or in a diagram's section) now warns `invalid-setting` and names the theme the render uses instead; it was ignored
  silently. As in Mermaid, an unknown name at initialization draws the `default` theme, one in front matter or a
  directive the theme that applies without it. `theme: null` stays silent.
- Looks: a `look` that names neither a zonks look nor one of Mermaid's (`classic`, `handDrawn`, `neo`, which are
  skipped silently as before: the site look, else `default`) now warns `invalid-setting` and names the look drawn instead; it was ignored silently.
- Labels: a node label `font-weight` of any whole number from 1 to 1000, `bolder` or `lighter` (not only `normal`,
  `bold`, 400 and 700) is measured and drawn with the face CSS font matching picks (with the bundled Regular and Bold
  faces: up to 500 the regular face, from 600 the bold one; a variable face at the weight itself) instead of warning
  `unsupported-style` and laying the label out regular; the SVG keeps the value. `<b>` and `<strong>` in such a label
  are `bolder` than it. Class definitions accept any such weight (they failed for values other than the multiples of
  100), and so do requirement styles, use case `actorFontWeight`/`usecaseFontWeight` and treemap classes.
- Fonts: of two supplied faces of one family, weight and style, CSS font matching takes the first supplied also when
  the requested weight falls back to a lighter face (it took the last; an exact or heavier match took the first).
- Layout: a subgraph is only as large across its flow as its members and the edges crossing its border need. Each
  side reserved room for every crossing edge's arrowhead plus two spare slots, so a subgraph with several edges
  leaving it, or with one node fanning out through its border, stood far taller or wider than its nodes (a box of
  66 px nodes was 347 px tall, now under 180 px). Graph layouts with subgraphs can change.
- Layout: edges between nested subgraphs run straight through their borders where they can. The places where an
  edge crosses a subgraph's border follow those of the subgraph inside it, and sibling subgraphs are aligned on the
  edges' real crossing places instead of even slots below the title. Edges through several nested boxes no longer
  zigzag at each border, and links between two subgraphs no longer take a small Z step.
- Layout: an edge end a fraction of a clearance off the node or border place facing it moves onto that line instead
  of taking a small Z step, also where the other edges of its side do not fit.
- Layout: two edges that leave a subgraph through its border and meet at one node outside it are ordered at the
  border as they arrive there, so they no longer cross inside the subgraph and loop around their shared node.
- Layout: in grid layouts (architecture diagrams, forced `grid` layouts), two labelled edges sharing their groups'
  sides find a straight path instead of detouring around the drawing.

## [0.2.6] - 2026-12-14

### Added

- Gantt: `dateFormat` follows dayjs's strict parse and formatting for every token as Mermaid 12.4.1 loads it
  (unanchored token search, JavaScript `Date` defaults and overflow, the round trip; odd runs such as `YYY` split, and
  `w`, `gggg` and `z` fail where Mermaid's missing plugins throw). A date the strict parse rejects is read as
  `new Date` reads it.
- C4: `$key=value` pairs in alias and label slots are kept as objects in their slot, as Mermaid's c4Db does, instead of
  failing; `c4.textPlacement: "old"` draws relationship and boundary texts by text.
- Use case: a `font-size` label style sizes the label, stereotype and JSON table text; JSON table borders take
  Mermaid's numeric stroke width.
- ER: angled labels with line breaks, icons and entity placeholders render (as their text content, as in Mermaid)
  instead of failing.
- Block: a redeclared `block:g … end` and padded class ids (`class a, b foo`) follow Mermaid instead of failing.

### Changed

- Wrapped HTML labels keep the space before each line break, as Chromium does under Mermaid's
  `white-space: break-spaces`: wrapped lines sit about half a space further left, a line must fit with its trailing
  space, and a box widened by a long word is one space wider. Graph layouts with wrapped labels can change.
- No `undefined` class token any more: kanban items (`node`) and sections (`cluster section-N`), class namespaces
  (`cluster`), notes and interfaces (`node`). Mermaid writes this JavaScript artefact; zonks deliberately leaves it out.
  Class notes fall back to the default theme's note colours when the theme lacks them, and sequence `create`/`destroy`
  errors name the participant instead of `undefined`.
- Block diagrams: nested blocks size in linear time (1,000 levels in milliseconds; 28 levels used to exceed the work
  budget), with identical output.
- Limits of the input: the label sanitizer's resource bounds fail as `LimitError` (stage `label sanitizing`); math
  labels bound the tokens macro expansions produce (65,536), so a `\def`-amplified formula fails in milliseconds
  instead of seconds; the MathML node bound rises to 32,768, so dense formulas without macros render.
- `zonks-katex` is versioned on its own and is now 0.3.0: `Settings` gains `max_expanded_tokens`, `ParseErrorKind`
  gains `TooManyExpandedTokens`, and both are `#[non_exhaustive]` (build `Settings` with `Settings::builder()`).
- `zonks-html`: `sanitize::sanitize_text` keeps its `String` error; the new `sanitize_text_classified` returns the typed
  `SanitizeError`.

### Fixed

- Gantt: with `dateFormat GGGG-MM-DD`, a date takes its own year instead of the clock's.

## [0.2.5] - 2026-12-13

### Added

- CSS Color 4/5 colour grammar for every colour check: `hwb`, `lab`, `lch`, `oklab`, `oklch`, `color()` (predefined RGB
  and XYZ spaces), `color-mix()`, relative colours (`from <color>`) and `none` channels, numeric arguments only (no
  `calc()`/`var()`). Class definitions, inline styles, pie legends, renderer-set paints and the HTML label sanitizer use
  it; the canvas background rejects colours built on `currentColor`. PNG output rewrites space-separated `rgb()`/`hsl()`
  to the form the rasterizer reads and fails for paints it cannot evaluate exactly.
- A character no supplied font covers (also in math) draws as the font's missing glyph with the new `missing-glyph`
  warning (`WarningKind::MissingGlyph`) instead of failing the render; the SVG keeps the character.
- ZenUML: `@Starter(name)`, quoted participant names, typed assignments (`Type x = A.m()`) and empty fragments, drawn
  around the participant their statements run at.
- Treemap: `titleFontSize` in em, rem, % and pt; class `font-weight`, `font-style` and `font-size` are measured and drawn
  as Mermaid does in Chromium; an empty `classDef` is a no-op.
- d3-format: `d` formats integers from 1e21 and the binary, octal and hex types any integer exactly; a specifier with a
  character outside the BMP is invalid (as in d3).

### Changed

- Rendering is much faster, with byte-identical output: the base layout of large flowcharts (100 nodes and more about a quarter
  faster; ordering, routing, label alignment, the flowchart lexer and HTML labels), and the other
  families about 2x faster (sequence, C4, gantt, kanban, timeline, xychart and others: no copies of the configuration per
  render, C4 lookups linear in its boundaries instead of quadratic, a cheaper SVG tree, and the final XML check made
  while the SVG is written instead of by re-reading it).
- Layered layout: hierarchies of 1,024 or more vertices try three seeded orderings instead of six (no suite output
  changes).
- The final SVG check removes attributes whose values Mermaid's DOMPurify URI check removes (e.g. a link style
  `stroke:foo:bar` no longer reaches a marker clone), keeping the element.
- `flowchart.wrappingWidth`, node wrapping and minimum widths, `flowchart.subGraphTitleMargin.top` and node padding
  given as numeric strings (`"80"`) are read as numbers. A negative C4 per-kind font size warns
  `out-of-range-setting` and falls back to the theme size.

### Fixed

- Math labels lay out every formula the parser accepts: the MathML tree is no longer cut at 64 levels (63 nested
  scripts, fractions or `\left` pairs, 120 combining accents), and deep scripts and fractions shrink below 1 px as in
  Chromium instead of failing.
- Use cases with colliding DOM ids (`A` and `_A`) render as in Mermaid (the id written twice, the first element
  annotated) instead of failing.
- Treemap: a one-character `classDef` name fails with an error that says so (Mermaid needs two or more characters).
- Layered routing: shared trunks whose corners drift by less than the tolerance no longer count as separate tracks.

## [0.2.4] - 2026-12-12

### Added

- Right-to-left text: Hebrew and Arabic labels shape and measure per run (Unicode bidirectional algorithm via
  `unicode-bidi`), Arabic letters join, and mixed-direction lines measure as the viewer draws them. The SVG keeps
  logical order; browsers and the CLI's PNG output reorder it. The bundled fonts cover Hebrew; Arabic needs a supplied
  font.
- Crowded class, entity, requirement and use-case boxes grow instead of merging their connectors' ports, and are laid
  out again at the grown size (compartments, columns and rows share the room; no text is scaled).
- Registered icon packs: bodies with `g`, `circle`, `ellipse`, `rect`, `line`, `polyline` and `polygon` elements and
  stroke attributes draw (path arcs too), and Iconify `left`/`top` offsets shift the icon's `viewBox` as Mermaid does
  (set, icon and alias levels).
- Icon shapes: `assetWidth`/`assetHeight` size the icon, and every paragraph of an icon label gets Mermaid's padding.
- Architecture: bare URLs and email addresses in Markdown labels are links, as Mermaid's Markdown parser makes them;
  `iconText` words wider than the icon are clipped as Chromium clips them.
- Warnings: `out-of-range-setting` (negative graph spacings and C4 sizes); `invalid-setting` for non-finite front-matter
  values (`.inf`, `.nan`) with their position, for non-numeric `nodeSpacing`/`rankSpacing` and unreadable pie font
  sizes; `unsupported-style` for label paragraph line heights and margins the layout does not measure. An unsupported
  registered icon body draws the unknown icon with an `unsupported-markup` warning instead of failing the render.
- zonks-flow: `QualityMetrics::shared_track`, the track length distinct routes run along together.

### Changed

- `nodeSpacing`/`rankSpacing` given as numeric strings (`'100'`) are read as numbers, as Mermaid reads them.
- Grown shapes are written with their own scaled coordinates instead of a scale transform, so strokes keep their width
  in every renderer, PNG output included.
- Sequence actor links with number or boolean values draw as their string with a `non-text-value` warning (falsy values
  give no link); objects and arrays still fail.
- Use-case diagrams report parse problems (unknown statements, styles without a value, invalid JSON) as parse errors at
  their position.
- Use-case edge-label backgrounds take Mermaid's 2 px horizontal padding; flowchart composite shapes no longer write an
  empty `style` attribute.
- Library API: `IconPackData` and `IconData` are `#[non_exhaustive]` (build them with `from_iconify_json` or by
  deserializing), and so is zonks-flow's `QualityMetrics` (it gained `shared_track`; read its fields, as before).

### Fixed

- Layered layouts: a loop no longer crosses itself (its label stays between its ports; a route's search counts crossing
  its own stubs); facing stubs of two connectors part where their lines differ only by rounding, and a group-to-member
  link's facing stubs meet; labels beside a dock keep off other nodes' stubs and leave lanes for the side's other ends;
  stacked beside-labels leave a lane between them; nodes regrow sides the growth prediction missed; an edge between
  sibling boxes docks on its facing portal; edges to a titled group itself centre on its top.
- A port on a group title's edge keeps its side at every scale (uniformly scaled diagrams lay out alike).
- `layout: grid` (authored cells): the label shelf lies below the bottom padding, so bottom stubs no longer run through
  shelf labels; the shared-track retry also runs in release builds, so release and debug layouts agree. Grid placement
  without cells (library API) grows nodes to their ends and keeps group-end arrowheads apart.
- Labels: control characters render (as U+FFFD) instead of failing; empty SVG label lines and a lone `$$` render;
  graph labels mixing HTML and math draw as raw text with a warning; numeric shape-data labels draw as their string with
  a warning; shape-data YAML scalars resolve as js-yaml's JSON schema.
- Swimlanes accept a node named `__swimlane_default__`; tree views draw bold italic labels; user journeys order numeric
  and `__proto__` actors as Mermaid does and never split a surrogate pair when wrapping; Sankey diagrams with no flow in
  any column render; XY charts draw plots shorter than the category list; Kanban items keep inside narrow sections;
  ER attributes with formulas, treemap labels in a class's font family, block-diagram composite and arrow styles and
  `font-family` in `classDef`, Venn diagram debug layouts and `Object.prototype` names, architecture backtick titles and
  edge-label midpoints, and empty math tokens render as Mermaid does.

## [0.2.3] - 2026-12-10

### Added

- zonks's own `info` and `error` drawings: the zonks dragon with the zonks version and the Mermaid syntax version (12.4.1;
  was v12.2.0), and for `error` a warning badge and "Syntax error in text" (Mermaid draws a bomb).
- PNG output draws images embedded as `data:` URIs (linked images still fail).
- Flowchart shapes `console`, `browser` and `bucket`, and `composite` outside block diagrams.
- Math: stretchy arrows, bars and braces (`\mapsto`, `\implies`, `\xrightarrow`, `\overline`, `\underbrace`, …),
  vertical delimiters (‖, ⟨⟩, ⌊⌋, ⌈⌉), `mpadded`, operators of any length and Chromium's spacing of the `<mo>` solidus.
- Sequence diagrams: formulas measured at the body's 16 px as Mermaid does, and labels mixing formulas with `<br/>`
  lines.
- Architecture: `iconSize` and `padding` settings, service `iconText`, self-loops, edge labels wrapped at Mermaid's
  edge length and turned as Mermaid turns them, group titles beside the group icon.
- Block diagrams: chained edges and edges in a block header (Mermaid's `undefined` block), double circles, and font
  styles in `classDef default`.
- Treemaps draw their title (also from front matter), accessibility statements and empty treemaps.
- Warnings: `unsupported-style` (label styles the layout does not measure), `unsupported-markup` (ignored label
  attributes) and `collapsed-white-space` (tree views). Warnings carry a source location where known; the WebAssembly
  `lastRenderWarnings()` returns `{kind, message, location}`.

### Changed

- Duplicate YAML keys (front matter and `@{…}` metadata) are rejected, as js-yaml does, with the key and its line.
- Fixed-box text lines (architecture `iconText`, journey, Venn, event modeling, sequence formulas) use Blink's rounded
  `line-height: normal` (18 px at 16 px, was 18.4).
- Use-case diagrams with colliding DOM ids (`A` and `_A`) fail explicitly.

### Fixed

- XY chart text containing `&`; Kanban ticket links with `$` patterns; empty pies; soft hyphens in HTML labels; wide
  treemap labels; click links on composite states are dropped as in Mermaid; the pixel look's small rings.
- Layered layouts: loop labels in lanes and open groups no longer cover nodes, labels or group titles; lane members keep
  clear of a shared lane border (lane and shared-layer fuzz seeds now lay out, except contradictory constraints).
- `layout: grid`: gaps keep room for every connector, groups grow their portal sides, labels keep clear of crowded
  stub tips, and a last pass shelves labels, so more large diagrams lay out within the work budget.

## [0.2.2] - 2026-12-09

### Added

- Render warnings: a render that accepts input with a fallback records a warning instead of staying silent.
  `EngineSession::warnings()` returns the last render's (`Warning`, `WarningKind` with stable codes such as
  `invalid-setting`); `Options::render_with_warnings` returns them with a one-shot render. The CLI prints them to stderr
  (`warning: …`, exit code unchanged); the WebAssembly `Renderer` returns them from `lastRenderWarnings()`. Reported:
  mistyped numeric settings, `securityLevel: sandbox` drawn as `strict`, KaTeX drawn as raw text, front-matter titles a
  family does not draw, and grid's unknown keys, unknown placement targets and extra placement entries. Output is
  unchanged.
- The playground and Zonks Desktop show render warnings beside the rendered diagram (and as editor diagnostics when
  a warning names a line); the desktop's render worker returns them with the SVG.
- Math labels mix formulas and text: `text $$x^2$$ more` (several formulas per label) lays out as Mermaid's flex row in
  every graph family.
- Sequence diagrams draw KaTeX (`$$…$$`) in actor descriptions, messages, notes and loop and section titles as
  formulas, where Mermaid's `drawKatex` places them. Formulas beside line breaks or markup still draw as raw text, with a
  warning.
- `\tilde` accents in math labels (drawn at their natural size, like `\hat`).
- HTML labels follow `text-align: right` and `end`; `justify` draws left-aligned lines (a multi-line label warns), and
  other values keep the centred lines with a warning. Icon-shape labels can be aligned left or right.
- Architecture services and groups, tree views and use-case icon actors draw icons from registered icon packs.
- Gantt task dates outside the `dateFormat` are read as JavaScript's `new Date` reads them (`5/1/24`, `May 1, 2024`,
  `1 May 2024 10:30 PM`, `GMT+0200`), and formats with weekday, week, hour (`k`) and timestamp tokens parse.

### Changed

- Wardley maps keep their stylesheet (Mermaid removes it): `themeVariables.wardley.*` colours and the theme font apply,
  and annotation boxes are measured in the theme font instead of serif.
- `layout: grid` grows crowded nodes to fit their connector ends, as the layered layout does, so a grid node with many
  ends on one side is taller or wider than before.
- `detect` no longer recognises uppercase `RAILROAD-BETA` and `WARDLEY-BETA` headers, which rendering rejects.

### Fixed

- Cynefin diagrams render with the Neo and Redux themes, which lack `themeVariables.cynefin` (each missing value comes
  from the default theme).
- Flowchart edge ids are unique: `A_B --> C` and `A --> B_C` no longer both get `L_A_B_C_0`.
- An uppercase `ISHIKAWA` header renders, as `detect` already accepted it.
- Gantt sections named after `Object.prototype` members (`constructor`) render outside compact mode, and a string
  `gantt.sectionFontSize` (`"24px"`) is written as given.
- Layered layouts no longer let routes share a connector's stub, part facing stubs of two connectors, keep loops off a
  side holding a flat edge's end, and keep a loop label's open group box off other labels.
- `layout: grid` widens the gaps between items stacked in one cell when routes need room.

## [0.2.1] - 2026-12-09

### Changed

- update serde (1.0.229 was yanked)

## 0.2.0 (alpha) - 07-12-2026

### Added

- `zonks_flow::LayoutOptions::refinement` and `zonks::engine::EngineSession::set_layout_refinement`: the layered layout's
  quality passes can be turned off to measure its base layout (on by default; output unchanged).
- `zonks_svg::path::PathBounds` (the bounds of a path from its coordinates) and `zonks_html::label::plain_paragraph`
  are public.
- Looks: `look: cutwork` draws the shared node shapes (flowchart, swimlane, agentflow, state, block, mindmap, C4) from
  the Cutwork symbol set: cut corners and planar edges, BPMN elements at their specified sizes with a caption below,
  icon shapes in a frame. Class, ER and requirement boxes and the architecture and kanban drawings keep their shapes.
- Look `softform` draws the shared node shapes from the Softform symbol set (sculpted curves, a corner curl on the
  process, decision and terminal shapes), as `cutwork` does.
- `zonks::themes()` and `zonks::looks()`, and the WebAssembly `themes()` and `looks()`: the built-in theme and look
  names the configuration accepts. The playground's settings list them (a Look choice next to the theme).
- Looks `relief`, `fillet`, `pixel`, `inline`, `comic`, `weighted` and `askew` draw the default shapes with a rule or
  their own stroke and shadow: an offset shadow (`relief`), every corner rounded (`fillet`), outlines stepped on a 5 px
  grid (`pixel`), bodies as a double rule (`inline`), heavy ink with a hard shadow (`comic`), a hairline heavy below
  and to the right (`weighted`), shapes slanted over a soft shadow with the label upright (`askew`, which docks on and
  makes room for the slanted outline). A redrawn shape is a `<path data-shape="rect">` (its former tag) that keeps its
  tag's stylesheet rules. A look
  is data (`crates/zonks/assets/looks/*.json`) compiled into the engine by `cargo xtask looks`; `default` stays the
  default, and an unknown `look` still draws it. Image nodes (`img`) remain unsupported in every look.

### Fixed

- Node shadows show in the desktop app on Linux: WebKitGTK dropped CSS `drop-shadow()` on SVG shapes in the zoomed
  preview. The looks' shadows and a theme's `drop-shadow()` (graph families and kanban) are SVG filters (`{id}-look-shadow`, `{id}-theme-shadow`) now.
- Kanban section titles no longer overlap the first item: the items start below the title margin (`flowchart.subGraphTitleMargin.top`, 10 by default)
  as the title does.
- Edge labels sit on their routes again: they were moved down by half the subgraph title margins (Mermaid's
  `positionRenderedEdgeLabel`), 5 px with the default `flowchart.subGraphTitleMargin.top` of 10, though the
  layout already places them.
- The label of an invisible link (`~~~`) or of an invisible self-loop takes room in the layout instead of being
  painted over its neighbours.
- With `flowchart.inheritDir`, a nested subgraph without a direction of its own takes the nearest direction a
  subgraph around it states, not the diagram's (flowchart and agentflow).

### Changed

- The layered layout no longer compacts or balances the finished drawing (and drops the `compaction-skipped` and
  `balance-skipped` diagnostics) and orders one layering instead of choosing between two (the dense one only where
  the label-ranked one cannot be placed; `QualityMetrics::exploration_expansions` is gone): drawings may be wider or
  taller and take more bends (still fewer than the base layout), route pairs crossing twice fall and crossings rise
  slightly on average; layouts take about 40 % less time.
- A node that is shorter than its rank and has exactly one visible link to a neighbouring rank moves toward that link inside the
  rank, so the link is drawn straight (nested layouts without lanes).
- Among the layouts it tries, the engine now picks by route pairs crossing more than once, then crossings, bends
  and area, in that order, and a labelled link gets ranks of its own for its label; some diagrams are drawn
  differently.
- `zonks_flow::validate::scene` requires every measured connector label exactly once, also on an invisible
  connector, and `validate::input` names the connector (`edge`, `provenance`) whose minimum span takes a
  layout over its extent.
- The layered layout places each graph once in the Brandes–Köpf alignment whose links run straight most often and
  routes another alignment only where that one fails (about 10 % faster; some diagrams take fewer bends, some a
  crossing more).
- A release build of `zonks-flow` no longer validates the scene it returns (about 5 % of a layout); a debug build
  still does, and a caller that needs the guarantee calls `zonks_flow::validate::scene` itself.
- Work units changed (`--work-budget`, `workBudget`, `last_render_work()`): placement and routing work weigh more and
  cached layout results are charged once, so a layout spends about 1.4 times the units it did and they follow its
  time more closely. A budget sized from the old units may need raising; the default budget is unchanged.
  `zonks_flow::meter::charge` applies the stage weights, `Meter::charge` does not.
- The pinned Mermaid syntax version is now 12.4.1 (`MERMAID_SYNTAX_VERSION`, the WebAssembly `version().mermaidSyntax`
  and the playground's status line).
- Every diagram renders with zonks' `default` look (Mermaid's `neo` look), including the families that defaulted to
  `classic`. Any `look` value (`neo`, `classic`, `handDrawn` or another) is accepted and draws `default`;
  `handDrawnSeed` is accepted and ignored. Drawn elements carry `data-look="default"`, the stylesheet selects
  `[data-look]`, and the class diagram's divider class `neo-line` is now `solid-line`.
- `securityLevel: sandbox` renders as `strict` instead of failing; an unknown level fails in every diagram family (before, only the graph families
  checked it).
- Settings of the wrong type (a numeric string reads as its number) and some out-of-range settings fall back to their defaults, and
  unknown or invalid styles, label markup and collapsible white space are ignored or collapsed, instead of failing
  the render.
- KaTeX (`$$…$$`) in sequence diagrams draws as its raw text.
- A front-matter title on a family that draws none (block, kanban, Ishikawa, mindmap, tree view, treemap, railroad)
  is ignored instead of failing.

### Removed

- `zonks_flow::LayoutOptions::large_layout_connectors` and the layout structure it switched to from 100 connectors
  on (line spacing between the vertices of long links): every diagram is laid out by the same rules. Diagrams
  with 100 or more links are drawn slightly differently and 3 to 22 % faster.
- The `handDrawn` look, and with it the `zonks-svg` `sketch` module and the vendored rough-rs generator.
- `zonks_flow::attribution::CandidateRecord::phase` (feature `attribution`): with one layering ordered there is no
  exploration phase left to name.

## 0.1.2 (pre-alpha) - 03-12-2026

### Added

- Mermaid 12.4 grid layout (`layout: grid`) lets you place nodes in specific rows and columns.
- Flowcharts support Mermaid 12.4 BPMN shapes, including events, activities, gateways and data stores.

### Changed

- zonks now draws flowchart shapes, edge markers and built-in architecture icons directly in SVG,
  replacing the corresponding vendored Mermaid assets.
- Text shaping moved from `rustybuzz` to `harfrust`, and font parsing moved from `ttf-parser` to `read-fonts`.
- YAML front matter and `@{...}` diagram metadata now use `serde-saphyr` in place of `serde_yaml_ng`.
  Remove explicit `!!timestamp` tags from dates. Quote very large numeric IDs or labels to preserve their exact spelling.

## 0.1.1 (pre-alpha) - 02-12-2026

### Fixed

- Sequence and ZenUML diagrams accept a front matter `title` and paint it like a `title` statement.
- Sequence notes, actor boxes and messages are sized in the font their text is drawn in. Mermaid measures a `;`-ended
  `fontFamily` in the page's serif, so text overflowed its box. An unwrapped note over two actors now also widens
  to fit its text, centred on the span between them; Mermaid lets that text overflow.

## 0.1.0 (pre-alpha) - 01-12-2026

The first public release. zonks is a native Rust Mermaid renderer: the library `zonks` and its command line
`zonks` (crate `zonks-cli`) render Mermaid source to SVG (the CLI also to PNG) without JavaScript, a browser,
network access or host fonts. Syntax follows the pinned Mermaid 12.2.0. Every graph family is laid out
by zonks' own engine, `zonks-flow`.

### Added

- Diagram families: flowchart (`graph`, `flowchart`, `flowchart-elk`), sequence, class, state, entity
  relationship, requirement, gantt, pie, git graph, user journey, timeline, mindmap, kanban, quadrant chart,
  XY chart, sankey, packet, block, C4, architecture, radar, treemap, tree view, railroad (plain, EBNF, ABNF, PEG),
  Venn, Wardley map, Cynefin, use case, agent flow, swimlane, event modeling, Ishikawa, ZenUML and `info`.
- The `zonks` command line: `render` (SVG or PNG, themes, configuration, fonts, icon packs, a work budget)
  and `detect`.
- A WebAssembly build, a browser playground and the Zonks Desktop app.
- The npm package `@zonks/wasm` (ESM, `cargo xtask wasm build` writes it to `target/wasm-pkg`): the web glue for browsers
  and bundlers, a Node entry whose `init()` loads the module and the Liberation fonts from the package (Noto fallbacks
  on request) and `createInstance()` for a new instance after a panic, and the fonts with their licenses. An
  installed-tarball smoke test renders in Node and headless Chromium (`node crates/zonks-wasm/npm/smoke.mjs`).
- Crowded nodes grow: in layered layouts a node too small for its connectors grows along the crowded side so that
  each end gets its own port instead of a shared trunk, and its shape paints at the grown size. zonks-flow's
  validation checks each outline against the size the layout grows the node to. Class, entity, requirement and
  use-case boxes and the small symbols (pseudo states, fork and join bars) keep their size.
- Crowded sides pack filled arrowheads: connectors ending in a filled arrowhead (flowchart, state, use case and agent
  flow points and barbs) dock a quarter clearance (2 px) apart on a crowded side, their arrowheads overlapping as
  Mermaid's ELK layout draws them, so a node grows far less for many parallel connectors (100 parallel flowchart
  connectors: 236 instead of 786 px wide). Hollow and composite markers (circles, crosses, class, ER and requirement
  markers) keep their spacing. zonks-flow's `Marker` gains `stacks`.
- `RenderError` holds its sites as one public field, `sites: Sites` (`node`, `edge`, `subgraph`, `config`,
  `stage`, `diagram`, `configured`); `error.node` is now `error.sites.node`. `RenderError::new(category, message)`
  is public, for adapters reporting their own input failures. The WebAssembly error object is unchanged.
- `zonks render --font`: the library's limits on font files (count and total size) apply as the files are read,
  and a file the library cannot read is named.
- `zonks render -o` through a symbolic link writes the link's target and keeps the link (it replaced the link
  with a regular file); a dangling link fails.
- Links are checked against the link policy on the written and the decoded value, so a refused scheme is caught
  behind character references, percent-encoding, leading characters or non-ASCII white space; a refused or empty
  link's `href` is left out.
- Entities (`#quot;`, `#9829;`) are written as the characters they stand for.
- Numbers are written plain in [1e-5, 1e16) and in exponent form (`1.5e-7`) outside it.
- Labels of neighbouring Ishikawa cause pairs no longer overlap: a pair whose labels would overlap those of an
  earlier pair moves further along the spine, so the diagram grows wider instead.

### Known limitations

- Inputs zonks does not implement fail with an explicit error; there is no fallback renderer.
- `htmlLabels` (also `flowchart.htmlLabels`) is accepted and ignored: every label takes one layout and is written as
  SVG text.
- `securityLevel` only changes how label markup is sanitized: every level writes the same SVG (no link `target`s,
  no click handlers), and every link is checked against the link policy (`http:`, `https:`, `mailto:`, `tel:` or
  relative).
