// Chromium reference captures for zonks' unit tests (see README.md).
//
//   node tools/chromium-captures/capture.mjs math     rewrite crates/zonks/fixtures/mathml-{metrics,ink,extended,depth,padded}.json
//   node tools/chromium-captures/capture.mjs probes   print the text and Mermaid probes as JSON
//   node tools/chromium-captures/capture.mjs config   rewrite crates/zonks/fixtures/mermaid-config-keys.json
//
// Every face comes from the repository through `@font-face` (data URLs) under
// the family names given below; host fonts never take part. Each run checks
// with `CSS.getPlatformFontsForNode` that every measured or drawn text node
// used only these faces (`isCustomFont`), and fails otherwise.
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gunzipSync } from 'node:zlib';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '../..');
const require = createRequire(join(process.env.PLAYWRIGHT_FROM ?? join(repo, 'tools/playground'), 'package.json'));
const { chromium } = require('playwright-core');
const CHROMIUM = process.env.CHROMIUM ?? '/usr/bin/chromium';
const MERMAID = process.env.MERMAID ?? resolve(repo, '../zonks-suite/web/vendor/mermaid-12.4.1.min.js.gz');

const core = (file) => join(repo, 'crates/zonks/assets/fonts/core', file);
const fixture = (file) => join(repo, 'crates/zonks/fixtures/fonts', file);

/// The faces: family name -> [file, weight, style].
function fontSet() {
  const sans = [
    [core('NotoSans-Regular.ttf'), 400, 'normal'],
    [core('NotoSans-Bold.ttf'), 700, 'normal'],
    [core('NotoSans-Italic.ttf'), 400, 'italic'],
    [core('NotoSans-BoldItalic.ttf'), 700, 'italic'],
  ];
  const mono = [
    [core('NotoSansMono-Regular.ttf'), 400, 'normal'],
    [core('NotoSansMono-Bold.ttf'), 700, 'normal'],
  ];
  return {
    // The names the tests and Mermaid's configuration use, each resolving
    // to the bundled faces as zonks resolves it (`text::fonts::ALIASES`;
    // the families zonks lacks fall through to `sans-serif`).
    'Noto Sans': sans,
    'trebuchet ms': sans,
    verdana: sans,
    arial: sans,
    'Open Sans': sans,
    'Noto Sans Mono': mono,
    courier: mono,
    // The math family, in the order of `math::fixture_fonts` (zonks falls
    // back in supply order among these faces). Chromium takes the upright
    // face for `<mi>` and never the italic one, so only it is given.
    'ZC Math Serif': [[core('NotoSerif-Regular.ttf'), 400, 'normal']],
    'ZC DejaVu Sans': [[fixture('DejaVuSans.ttf'), 400, 'normal']],
    'ZC DejaVu Serif': [[fixture('DejaVuSerif.ttf'), 400, 'normal']],
    'ZC Noto Sans Math': [[fixture('NotoSansMath-Regular.ttf'), 400, 'normal']],
  };
}

/// The math family list.
const MATH_FAMILY = '"ZC Math Serif", "ZC DejaVu Sans", "ZC DejaVu Serif", "ZC Noto Sans Math"';

function fontFaceCss(set) {
  const rules = [];
  for (const [family, faces] of Object.entries(set)) {
    for (const [file, weight, style] of faces) {
      const data = readFileSync(file).toString('base64');
      rules.push(
        `@font-face { font-family: "${family}"; src: url(data:font/ttf;base64,${data}) format("truetype"); font-weight: ${weight}; font-style: ${style}; }`,
      );
    }
  }
  return rules.join('\n');
}

async function openPage(browser, set) {
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 } });
  page.on('console', (m) => process.stderr.write(`[page] ${m.text()}\n`));
  await page.setContent(
    `<!DOCTYPE html><html><head><meta charset="utf-8"><style>${fontFaceCss(set)}\nbody { margin: 0; font-family: "Noto Sans"; }\nmath { font-family: ${MATH_FAMILY}; }</style></head><body></body></html>`,
  );
  await page.evaluate(async () => {
    await Promise.all([...document.fonts].map((f) => f.load()));
    await document.fonts.ready;
  });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('DOM.enable');
  await cdp.send('CSS.enable');
  return { page, cdp };
}

/// The platform fonts of every element matching `selector`, in document order.
async function platformFonts(cdp, selector) {
  const { root } = await cdp.send('DOM.getDocument', { depth: -1 });
  const { nodeIds } = await cdp.send('DOM.querySelectorAll', { nodeId: root.nodeId, selector });
  const out = [];
  for (const nodeId of nodeIds) {
    const { fonts } = await cdp.send('CSS.getPlatformFontsForNode', { nodeId });
    out.push(fonts);
  }
  return out;
}

function assertCustom(fonts, what) {
  if (!fonts.length || fonts.some((f) => !f.length)) throw new Error(`${what}: a text node without platform fonts`);
  const host = fonts.flat().filter((f) => !f.isCustomFont);
  if (host.length) throw new Error(`${what}: host fonts used: ${JSON.stringify(host)}`);
}

// ---------------------------------------------------------------- MathML

const MATH_FILES = process.env.FILES?.split(',') ?? ['mathml-metrics.json', 'mathml-ink.json', 'mathml-extended.json', 'mathml-depth.json', 'mathml-padded.json', 'mathml-forms.json', 'mathml-units.json'];

async function measureMath(page, cdp, xml, canvas) {
  const measurement = await page.evaluate(
    ({ xml, canvas }) => {
      document.body.replaceChildren();
      const host = document.createElement('div');
      host.style.cssText = 'position: absolute; left: 0; top: 0; font-size: 14px;';
      host.innerHTML = xml;
      document.body.append(host);
      const div = host.firstElementChild;
      const math = div.querySelector('math');
      const base = math.getBoundingClientRect();
      const ctx = document.createElement('canvas').getContext('2d');
      const keys = [
        'display', 'fontFamily', 'fontSize', 'fontWeight', 'fontStyle', 'mathStyle', 'mathDepth', 'paddingLeft', 'paddingRight',
        'paddingTop', 'paddingBottom', 'marginLeft', 'marginRight', 'lineHeight', 'borderSpacing', 'verticalAlign',
      ];
      const ink = (el, cs) => {
        ctx.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
        const m = ctx.measureText(el.textContent);
        return {
          width: m.width,
          ascent: m.actualBoundingBoxAscent,
          descent: m.actualBoundingBoxDescent,
          fontAscent: m.fontBoundingBoxAscent,
          fontDescent: m.fontBoundingBoxDescent,
        };
      };
      const nodes = [];
      const tokens = [];
      for (const el of [math, ...math.querySelectorAll('*')]) {
        const cs = getComputedStyle(el);
        const r = el.getBoundingClientRect();
        const node = {
          ...(canvas ? { canvas: ink(el, cs) } : {}),
          tag: el.localName,
          attributes: Object.fromEntries([...el.attributes].map((a) => [a.name, a.value])),
          text: el.textContent,
          x: r.left - base.left,
          y: r.top - base.top,
          width: r.width,
          height: r.height,
        };
        nodes.push({ ...node, style: Object.fromEntries(keys.map((k) => [k, cs[k]])) });
        if (['mi', 'mn', 'mo', 'mtext', 'ms'].includes(el.localName)) {
          const style = Object.fromEntries(['fontFamily', 'fontSize', 'fontWeight', 'fontStyle', 'mathStyle', 'mathDepth'].map((k) => [k, cs[k]]));
          if (el.textContent) el.setAttribute('data-zc-token', String(tokens.length));
          tokens.push({ ...node, ...style });
        }
      }
      const outer = div.getBoundingClientRect();
      const mcs = getComputedStyle(math);
      return {
        xml,
        width: outer.width,
        height: outer.height,
        mathWidth: base.width,
        mathHeight: base.height,
        fontFamily: mcs.fontFamily,
        fontSize: mcs.fontSize,
        mathStyle: mcs.mathStyle,
        tokens,
        nodes,
      };
    },
    { xml, canvas },
  );
  const fonts = await platformFonts(cdp, '[data-zc-token]');
  const marked = measurement.tokens.filter((t) => t.text);
  measurement.tokens.forEach((t) => {
    t.fonts = [];
  });
  marked.forEach((t, i) => {
    t.fonts = fonts[i];
  });
  assertCustom(fonts, xml);
  return measurement;
}

async function captureMath(browser, set) {
  for (const file of MATH_FILES) {
    const path = join(repo, 'crates/zonks/fixtures', file);
    const fixture = JSON.parse(readFileSync(path, 'utf8'));
    const canvas = file === 'mathml-ink.json';
    for (const c of fixture.cases) {
      const xml = c.measurement.xml;
      const attempts = [];
      let measurement;
      // Two fresh pages must agree.
      for (let k = 0; k < 2; k++) {
        const { page, cdp } = await openPage(browser, set);
        measurement = await measureMath(page, cdp, xml, canvas);
        attempts.push(createHash('sha256').update(JSON.stringify(measurement)).digest('hex'));
        await page.close();
      }
      if (attempts[0] !== attempts[1]) throw new Error(`${file} ${c.name}: attempts differ`);
      c.attempts = attempts;
      c.measurement = measurement;
    }
    // OUT_DIR writes elsewhere (to compare without touching the fixtures).
    writeFileSync(process.env.OUT_DIR ? join(process.env.OUT_DIR, file) : path, `${JSON.stringify(fixture, null, 2)}\n`);
    process.stderr.write(`${file}: ${fixture.cases.length} cases\n`);
  }
}

// ---------------------------------------------------------------- Probes

/// Text measurements in plain HTML (16px Noto Sans unless given).
const TEXT_PROBES = [
  // normal_line_spacing_rounds_each_metric_like_blink
  { kind: 'lineHeight', size: 16 },
  { kind: 'lineHeight', size: 14 },
  // break_spaces_keep_a_broken_line_s_trailing_space_for_centring
  { kind: 'lines', text: 'aaaa bbbb', width: 60, ws: 'break-spaces' },
  { kind: 'lines', text: 'aaaa bbbb', width: 60, ws: 'normal' },
  // break_spaces_min_content_counts_the_space_after_a_long_word
  { kind: 'lines', text: 'GITHUB_STEP_SUMMARY · GITHUB_OUTPUT', width: 100, ws: 'break-spaces' },
  { kind: 'lines', text: 'GITHUB_STEP_SUMMARY · GITHUB_OUTPUT', width: 100, ws: 'normal' },
  { kind: 'lines', text: 'GITHUB_STEP_SUMMARY', width: 100, ws: 'nowrap' },
  // the break_spaces_* line tests
  { kind: 'lines', text: 'aaa  bbb  ccc  ddd', width: 60, ws: 'break-spaces' },
  // white_space_kept_only_when_breaking_spaces
  { kind: 'lines', text: 'aaa  bbb  ccc  ddd', width: 60, ws: 'normal' },
  { kind: 'lines', text: '  aaa bbb ccc ddd', width: 60, ws: 'break-spaces' },
  { kind: 'lines', text: 'aaa bbb ccc ddd  ', width: 60, ws: 'break-spaces' },
  { kind: 'lines', text: 'aaa      bbb', width: 40, ws: 'break-spaces' },
  { kind: 'lines', text: 'aaa    bbb', width: 1, ws: 'break-spaces' },
  { kind: 'lines', text: 'aaa !!!', width: 1, ws: 'break-spaces' },
  { kind: 'lines', text: 'aaa\tbbb ccc ddd', width: 60, ws: 'break-spaces' },
  { kind: 'lines', text: 'aaa\t\tbbb ccc', width: 60, ws: 'break-spaces' },
  { kind: 'lines', text: '\taaa bbb ccc ddd', width: 60, ws: 'break-spaces' },
  { kind: 'lines', text: 'aaa \nbbb ccc ddd eee fff ggg hhh', width: 60, ws: 'break-spaces' },
  { kind: 'lines', text: 'aaaaaaaaaaaa bbb\n', width: 60, ws: 'break-spaces' },
  // break_spaces_advance_tabs_to_their_stops, ..._draw_tabs_as_placed_runs:
  // where `b` starts after a tab (one line, `pre`).
  ...['aaaii\tb', 'aaaf\tb', 'aaaa\tb', 'aaaai\tb', 'aaaaf\tb', 'aaaaa\tb', 'aaai\tb', 'aaa\tb', 'aa\t\tb c', 'aaaaaai\tb', 'aaaaaa\tb'].map((text) => ({
    kind: 'lines',
    text,
    width: 1000,
    ws: 'pre',
  })),
  { kind: 'advance', text: ' ' },
  { kind: 'advance', text: 'b' },
  // numeric_font_weights_measure_the_css_matched_face
  ...[100, 500, 600, 900].map((weight) => ({ kind: 'advance', text: 'Weighted label', weight })),
];

async function textProbes(page) {
  return page.evaluate((probes) => {
    const results = [];
    for (const p of probes) {
      document.body.replaceChildren();
      const div = document.createElement('div');
      const font = `${p.weight ?? 400} ${p.size ?? 16}px "Noto Sans"`;
      div.setAttribute('data-zc-probe', '');
      if (p.kind === 'lineHeight') {
        div.style.cssText = `position: absolute; font: ${font}; line-height: normal;`;
        div.textContent = 'x';
        document.body.append(div);
        results.push({ ...p, height: div.getBoundingClientRect().height });
        continue;
      }
      if (p.kind === 'advance') {
        const span = document.createElement('span');
        span.style.cssText = `font: ${font}; white-space: pre;`;
        span.textContent = p.text;
        span.setAttribute('data-zc-probe', '');
        document.body.append(span);
        results.push({ ...p, width: span.getBoundingClientRect().width });
        continue;
      }
      div.style.cssText = `position: absolute; display: table; width: ${p.width}px; white-space: ${p.ws}; text-align: center; font: ${font}; line-height: 1.5;`;
      div.textContent = p.text;
      document.body.append(div);
      const box = div.getBoundingClientRect();
      const node = div.firstChild;
      const range = document.createRange();
      const lines = [];
      let i = 0;
      for (const ch of p.text) {
        range.setStart(node, i);
        range.setEnd(node, i + ch.length);
        i += ch.length;
        const rects = [...range.getClientRects()].filter((r) => r.width > 0 || ch !== '\n');
        if (!rects.length || ch === '\n') continue;
        const r = rects[0];
        let line = lines.find((l) => Math.abs(l.top - r.top) < 1);
        if (!line) {
          line = { top: r.top, text: '', x: Infinity, chars: [] };
          lines.push(line);
        }
        line.text += ch;
        line.x = Math.min(line.x, r.left - box.left);
        line.chars.push([ch, r.left - box.left, r.width]);
      }
      results.push({ ...p, table: box.width, lines: lines.map(({ text, x, chars }) => ({ text, x, chars })) });
    }
    return results;
  }, TEXT_PROBES);
}

/// Mermaid 12.4.1 renders: [name, render id, config, source].
const ER = (comment) => `erDiagram\nA {\n  int name "${comment}"\n}\n`;
const MERMAID_PROBES = [
  // er_angled_label_* (families.rs)
  ...['&lt;a<br>b&gt; c', '&lt;a<br/>b&gt; c', '&lt;a\nb', '&lt;a `x\ny` b', '&lt;a\\n  b', '&lt;a fa:fa-user b', '&lt;fa#58;fa-user b', '&lt;a #169; b', '&lt;a #quot; b'].map(
    (c) => [`er ${JSON.stringify(c)}`, 'a', { fontFamily: 'Noto Sans' }, ER(c)],
  ),
  // treemap_class_font_styles_measure_the_labels
  ...['color:red', 'font-weight:bold', 'font-style:italic', 'font-weight:bold,font-style:italic,font-size:36.9px'].map((c) => [
    `treemap styles ${c}`,
    'a',
    { fontFamily: 'Noto Sans' },
    `treemap-beta\n"Section"\n  "a fairly long leaf name": 10:::cc\n  "b": 30\nclassDef cc ${c}\n`,
  ]),
  ...['color:black', 'font-size:30px'].map((c) => [
    `treemap section ${c}`,
    'a',
    { fontFamily: 'Noto Sans' },
    `treemap-beta\n"Section"\n  "x": 50\n"Second section with a long name":::big\n  "e": 2\nclassDef big ${c}\n`,
  ]),
  // treemap_rewritten_label_styles_serialize_colours / _keep_unported_colours
  ['treemap colours 1', 'a', { fontFamily: 'Noto Sans' }, 'treemap-beta\n"S1"\n  "a": 10\n"S2"\n  "b": 7\n"S3"\n  "c": 7\n'],
  ['treemap colours 2', 'a', { fontFamily: 'Noto Sans' }, 'treemap-beta\n"S"\n  "long leaf name": 1000:::cc\n  "tiny": 1:::cc\nclassDef cc color:#F008\n'],
  ['treemap colours 3', 'a', { fontFamily: 'Noto Sans' }, 'treemap-beta\n"S"\n  "a": 10:::cc\n  "b": 30\nclassDef cc color:Red,font-size:30px\n'],
  [
    'treemap oklch',
    'a',
    { fontFamily: 'Noto Sans' },
    'treemap-beta\n"S"\n  "long leaf name": 1000:::cc\n  "tiny": 1:::cc\nclassDef cc color:oklch(0.5 0.1 120)\n',
  ],
  // treemap_edge_cases_fail_explicitly (default fontFamily)
  ['treemap tiny section', 'a', {}, 'treemap-beta\n"Big"\n  "x": 100000\n"Tiny Section With Long Name"\n  "y": 1000\n'],
  // use_case_shapes_measure_their_font_size_style (tests.rs, default fontFamily)
  [
    'use case font sizes',
    'ucfs',
    {},
    'usecase-beta\n actor Customer\n actor Staff("Order staff")@{ type: hollow, business: true } <<Employee>>\n Checkout("Checkout") <<Core>>\n Pay("Pay")@{ business: true } <<Biz>>\n json Data@{ "status": "pending", "total": 29.95 }\n Customer --> Checkout\n Staff --> Pay\n Pay --> Data\n style Customer font-size:20px\n style Staff font-size:22px\n style Checkout font-size:18px\n classDef small font-size:9px\n class Pay small\n style Data font-size:17px',
  ],
];

async function mermaidProbes(page, cdp, only) {
  await page.addScriptTag({ content: gunzipSync(readFileSync(MERMAID)).toString('utf8') });
  const out = [];
  for (const [name, id, config, source] of MERMAID_PROBES) {
    if (only && !name.includes(only)) continue;
    const svg = await page.evaluate(
      async ({ id, config, source }) => {
        document.body.replaceChildren();
        mermaid.initialize({ startOnLoad: false, ...config });
        const { svg } = await mermaid.render(id, source);
        const holder = document.createElement('div');
        holder.innerHTML = svg;
        document.body.append(holder);
        for (const el of holder.querySelectorAll('text, tspan, span, div, p')) {
          // Text Mermaid hid after measuring has no layout to check.
          const shown = el.closest('svg').getAttribute('display') !== 'none' && getComputedStyle(el).display !== 'none';
          if (shown && [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) el.setAttribute('data-zc-text', '');
        }
        holder.getBoundingClientRect();
        return svg;
      },
      { id, config, source },
    );
    const fonts = await platformFonts(cdp, '[data-zc-text]');
    assertCustom(fonts, name);
    out.push({ name, svg, fonts: [...new Set(fonts.flat().map((f) => f.familyName))] });
  }
  return out;
}

/// MathML layouts the math layout tests quote ([TeX, MathML as zonks'
/// `math::labels::render` writes it]).
const MATH_PROBES = [
  [String.raw`\xrightarrow{abc}`, '<mrow><mover><mo minsize="3.0em" stretchy="true">→</mo><mpadded lspace="0.3em" width="+0.6em"><mrow><mi>a</mi><mi>b</mi><mi>c</mi></mrow></mpadded></mover></mrow>'],
  [String.raw`a \overset{f}{\longrightarrow} b (sanitized)`, '<mrow><mi>a</mi><mo/><mi>b</mi></mrow>'],
  ['a b', '<mrow><mi>a</mi><mi>b</mi></mrow>'],
  ['x', '<mrow><mi>x</mi></mrow>'],
];

async function mathProbes(page, cdp) {
  const out = [];
  for (const [tex, mrow] of MATH_PROBES) {
    const xml = `<div xmlns="http://www.w3.org/1999/xhtml" style="display: flex; align-items: center; justify-content: center; white-space: nowrap;"><span class="katex"><math xmlns="http://www.w3.org/1998/Math/MathML" display="block"><semantics>${mrow}</semantics></math></span></div>`;
    const m = await measureMath(page, cdp, xml, false);
    out.push({ tex, nodes: m.nodes.map(({ tag, text, x, width }) => ({ tag, text, x, width })), fonts: m.tokens.map((t) => t.fonts) });
  }
  return out;
}

/// The advances of the math spaces at 14px in a face that has their
/// glyphs and in one without them (metrics::tests::math_spaces_take_the_glyph_or_its_em_fraction).
const SPACE_PROBES = ['ZC DejaVu Serif', 'ZC Noto Sans Math'];

async function spaceProbes(page) {
  return page.evaluate((families) => {
    const out = [];
    for (const family of families) {
      for (const ch of ['\u2005', '\u2009', '\u200a']) {
        document.body.replaceChildren();
        const span = document.createElement('span');
        span.style.cssText = `font: 14px "${family}"; white-space: pre;`;
        span.textContent = ch;
        span.setAttribute('data-zc-probe', '');
        document.body.append(span);
        out.push({ family, char: `U+${ch.codePointAt(0).toString(16).toUpperCase()}`, width: span.getBoundingClientRect().width });
      }
    }
    return out;
  }, SPACE_PROBES);
}

async function captureProbes(browser, set, only) {
  const { page, cdp } = await openPage(browser, set);
  const math = await mathProbes(page, cdp);
  const spaces = await spaceProbes(page);
  assertCustom(await platformFonts(cdp, '[data-zc-probe]'), 'space probes');
  const text = await textProbes(page);
  assertCustom(await platformFonts(cdp, '[data-zc-probe]'), 'text probes');
  const renders = await mermaidProbes(page, cdp, only);
  process.stdout.write(`${JSON.stringify({ math, spaces, text, renders }, null, 2)}\n`);
}

/// Mermaid's `configKeys` (`src/defaultConfig.ts`): `keyify` of
/// `defaultConfig`, which the bundle does not export, so it is repeated
/// here as Mermaid writes it: every key, recursing into objects, while a
/// key whose value is an array is skipped.
async function captureConfig(browser) {
  const page = await browser.newPage();
  await page.setContent('<!DOCTYPE html><html><head><meta charset="utf-8"></head><body></body></html>');
  await page.addScriptTag({ content: gunzipSync(readFileSync(MERMAID)).toString('utf8') });
  const keys = await page.evaluate(() => {
    const keyify = (obj) =>
      Object.keys(obj).reduce((res, el) => {
        if (Array.isArray(obj[el])) return res;
        if (typeof obj[el] === 'object' && obj[el] !== null) return [...res, el, ...keyify(obj[el])];
        return [...res, el];
      }, []);
    return [...new Set(keyify(mermaid.mermaidAPI.defaultConfig))];
  });
  // Sorted by UTF-16 code units, which for these ASCII keys is the bytes' order.
  keys.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  const path = join(process.env.OUT_DIR ?? join(repo, 'crates/zonks/fixtures'), 'mermaid-config-keys.json');
  writeFileSync(path, `${JSON.stringify({ mermaid: '12.4.1', source: 'keyify(mermaidAPI.defaultConfig)', keys }, null, 2)}\n`);
}

const mode = process.argv[2];
const set = fontSet();
const browser = await chromium.launch({ executablePath: CHROMIUM });
try {
  if (mode === 'math') await captureMath(browser, set);
  else if (mode === 'probes') await captureProbes(browser, set, process.env.ONLY);
  else if (mode === 'config') await captureConfig(browser);
  else throw new Error('usage: capture.mjs math|probes|config');
} finally {
  await browser.close();
}
