import { readdirSync, readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';

/** The preview's SVG markup, or null. */
const previewSvg = (page: Page) =>
  page.locator('#diagram').evaluate((host) => host.querySelector('svg')?.outerHTML ?? null);

async function start(page: Page) {
  page.on('dialog', (dialog) => void dialog.accept());
  await page.goto('./'); // relative to baseURL, which may carry a base path
  await expect(page.locator('#workspace')).toBeVisible({ timeout: 30_000 });
  await expect.poll(() => previewSvg(page), { timeout: 30_000 }).toContain('<svg');
}

/** Expands the sample list, which starts collapsed. */
async function openSamples(page: Page) {
  await page.getByRole('button', { name: 'Sample Diagrams' }).click();
  await expect(page.locator('#sample-list')).toBeVisible();
}

/** Replaces the editor's text (CodeMirror). */
async function typeSource(page: Page, source: string) {
  await page.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+A');
  await page.keyboard.insertText(source);
}

async function openSettings(page: Page) {
  if (await page.locator('#settings').isHidden()) await page.locator('#settings-button').click();
  await expect(page.locator('#settings')).toBeVisible();
}

test('renders the default diagram with the fonts passed in and registered', async ({ page }) => {
  await start(page);
  await expect(page.locator('#diagram-type')).toHaveText('Flowchart');
  await expect(page.locator('#status')).toContainText('Mermaid 13.0.0');
  await expect(page.locator('#render-metrics')).toHaveText(/^[\d.]+ ms · [\d.]+ KiB$/);
  await expect(page.locator('#engine-metrics')).toContainText(/WebAssembly [\d.]+ MiB loaded in [\d.]+ ms · fonts 7\.4 MiB loaded in/);
  // The page draws the families the SVG names with the faces the engine measured.
  const registered = await page.evaluate(() =>
    [...document.fonts].filter((f) => f.status === 'loaded').map((f) => f.family.replace(/"/g, '')));
  for (const family of ['Trebuchet MS', 'Arial', 'Arimo', 'Liberation Sans', 'Noto Sans', 'Courier New', 'Times New Roman']) {
    expect(registered).toContain(family);
  }
  await openSettings(page);
  // The default Noto set and the fallbacks (on by default), passed in as files.
  await expect(page.locator('#engine-info')).toContainText(/fonts 7\.4 MiB \(19 files/);
});

test('a phone stacks source above preview without sideways scrolling', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await start(page);
  const source = (await page.getByRole('region', { name: 'Source', exact: true }).boundingBox())!;
  const preview = (await page.getByRole('region', { name: 'Preview', exact: true }).boundingBox())!;
  expect(preview.y).toBeGreaterThanOrEqual(source.y + source.height - 1);
  expect(preview.width).toBeGreaterThan(300);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
});

test('every sample renders', async ({ page }) => {
  test.setTimeout(240_000);
  await start(page);
  await openSettings(page);
  await page.getByLabel(/Lift Mermaid's size limits/).uncheck();
  await page.getByRole('button', { name: 'Close settings' }).click();
  await openSamples(page);
  const families = page.locator('#sample-list > .chip, #sample-list > .sample-menu');
  const count = await families.count();
  expect(count).toBeGreaterThan(25);
  let samples = 0;
  for (let i = 0; i < count; i++) {
    const family = families.nth(i);
    const menu = await family.evaluate((el) => el.classList.contains('sample-menu'));
    const trigger = menu ? family.locator('.dropdown-trigger') : family;
    // Scrolling the list closes an open menu, so reveal its trigger first.
    await trigger.scrollIntoViewIfNeeded();
    const items = menu ? await family.locator('wa-dropdown-item').count() : 1;
    for (let j = 0; j < items; j++) {
      const before = await previewSvg(page);
      await trigger.click();
      const item = family.locator('wa-dropdown-item').nth(j);
      const name = await (menu ? item : trigger).textContent() ?? '';
      if (menu) await item.click();
      await expect.poll(() => previewSvg(page), { message: name }).not.toBe(before);
      await expect(page.locator('#error'), name).toBeHidden();
      samples++;
    }
  }
  const files = readdirSync(new URL('../samples/', import.meta.url), { recursive: true, encoding: 'utf8' });
  expect(samples).toBe(files.filter((file) => file.endsWith('.mmd')).length);
});

test('the page loads with no failed request (favicon included)', async ({ page }) => {
  const failed: string[] = [];
  page.on('requestfailed', (request) => failed.push(request.url()));
  page.on('response', (response) => { if (response.status() >= 400) failed.push(`${response.status()} ${response.url()}`); });
  await start(page);
  const icon = await page.locator('link[rel="icon"]').getAttribute('href');
  const response = await page.request.get(icon!);
  expect(response.ok()).toBe(true);
  expect(response.headers()['content-type']).toContain('image/png');
  await expect.poll(() => page.locator('.brand img').evaluate((img) => (img as HTMLImageElement).naturalWidth)).toBeGreaterThan(0);
  await page.evaluate(() => document.fonts.ready);
  const faces = await page.evaluate(() => [...document.fonts].filter((face) => face.status === 'loaded').map((face) => face.family));
  expect(faces).toEqual(expect.arrayContaining([expect.stringMatching(/DM Sans/), 'Spectral']));
  expect(failed).toEqual([]);
});

test('sample buttons: text on the left, the chevron on the right, ER shortened', async ({ page }) => {
  await start(page);
  await openSamples(page);
  const list = page.locator('#sample-list');
  const trigger = list.getByRole('button', { name: 'ER', exact: true });
  await expect(trigger).toBeVisible();
  const [leftGap, rightGap] = await trigger.evaluate((el) => {
    const range = document.createRange();
    range.selectNodeContents(el.firstChild!);
    const box = el.getBoundingClientRect();
    return [range.getBoundingClientRect().left - box.left, box.right - el.querySelector('svg')!.getBoundingClientRect().right];
  });
  expect(leftGap).toBeLessThan(14);
  expect(rightGap).toBeLessThan(14);
});

test('completion offers keywords and the ids in the document', async ({ page }) => {
  await start(page);
  await typeSource(page, 'flowchart LR\n    Alpha --> Beta\n    ');
  await page.keyboard.type('Al');
  const options = page.locator('.cm-tooltip-autocomplete li');
  await expect(page.locator('.cm-tooltip-autocomplete li[aria-selected]')).toContainText('Alpha');
  // CodeMirror refuses to accept a list shown less than its
  // `interactionDelay` (75 ms) ago; a person is never that quick, a test
  // is (faster renders let it reach Tab sooner).
  await page.waitForTimeout(100);
  await page.keyboard.press('Tab');
  await page.keyboard.type(' --> Gamma\n    sub');
  await expect(options.filter({ hasText: 'subgraph' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator('.cm-content')).toContainText('Alpha --> Gamma');
  // Enter starts a new line with the list open; it does not take the offered id.
  await page.keyboard.press('Backspace');
  await page.keyboard.press('Backspace');
  await page.keyboard.press('Backspace');
  await page.keyboard.type('Bet');
  await expect(options.filter({ hasText: 'Beta' })).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(page.locator('.cm-content')).toContainText('Bet');
  await expect(page.locator('.cm-content')).not.toContainText('Beta\n    Bet');
  await expect.poll(() => page.locator('.cm-line').count()).toBe(5);
});

test('completion offers the bare Mermaid 13 headers, also in an embedded block', async ({ page }) => {
  await start(page);
  const labels = page.locator('.cm-tooltip-autocomplete .cm-completionLabel');
  await typeSource(page, '');
  await page.keyboard.type('rad');
  await expect(labels.filter({ hasText: /^radar$/ })).toBeVisible();
  await expect(labels.filter({ hasText: /^radar-beta$/ })).toBeVisible();
  await page.keyboard.press('Escape');
  await typeSource(page, 'flowchart LR\n    A --> stats\n    mermaid stats["Stats"] {\n        ');
  await page.keyboard.type('js');
  await expect(labels.filter({ hasText: /^json$/ })).toBeVisible();
  await page.waitForTimeout(100); // CodeMirror's `interactionDelay`, see above
  await page.keyboard.press('Tab');
  await page.keyboard.insertText('\n{ "visits": 3 }\n    }');
  await expect.poll(() => previewSvg(page)).toContain('visits');
  await expect(page.locator('#error')).toBeHidden();
});

test('the page draws the Noto Sans aliases of the engine as Noto Sans', async ({ page }) => {
  await start(page);
  const widths = await page.evaluate(() => {
    const context = document.createElement('canvas').getContext('2d')!;
    return ['Noto Sans', 'Arial', 'Arimo', 'Liberation Sans'].map((family) => {
      context.font = `16px "${family}", monospace`;
      return context.measureText('Measured Width').width;
    });
  });
  expect(new Set(widths).size).toBe(1);
});

test('format re-indents, keeps the diagram and undoes in one step', async ({ page }) => {
  await start(page);
  const messy = 'flowchart LR\nsubgraph one\nA --> B   \nend\n\n\nB --> C\n';
  await typeSource(page, messy);
  await page.locator('#format-button').click();
  await expect(page.locator('#status')).toContainText('Formatted');
  await expect.poll(() => page.locator('.cm-content').evaluate((el) =>
    [...el.querySelectorAll('.cm-line')].map((l) => l.textContent).join('\n')))
    .toBe('flowchart LR\n    subgraph one\n        A --> B\n    end\n\n    B --> C\n');
  await page.locator('.cm-content').click();
  await page.keyboard.press('Shift+Alt+F');
  await expect(page.locator('#status')).toContainText('Already formatted');
  await page.keyboard.press('ControlOrMeta+z');
  await expect(page.locator('.cm-content')).toContainText('A --> B   ');
  await typeSource(page, 'flowchart LR\n  A[unterminated --> B');
  await page.locator('#format-button').click();
  await expect(page.locator('#status')).toContainText('Not formatted: the diagram has errors');
});

test('line wrapping switches without losing the undo history and is kept', async ({ page }) => {
  await start(page);
  const wrap = page.locator('#wrap-button');
  await expect(wrap).toHaveAttribute('aria-pressed', 'true');
  await typeSource(page, `flowchart LR\n    A["${'long '.repeat(80)}"] --> B`);
  const lineHeight = () => page.locator('.cm-line').first().evaluate((el) => el.nextElementSibling!.getBoundingClientRect().height);
  await expect.poll(lineHeight).toBeGreaterThan(40);
  await page.keyboard.press('Alt+z');
  await expect(wrap).toHaveAttribute('aria-pressed', 'false');
  await expect.poll(lineHeight).toBeLessThan(30);
  await page.keyboard.press('ControlOrMeta+z');
  await expect(page.locator('.cm-content')).not.toContainText('long long');
  await wrap.click();
  await expect(wrap).toHaveAttribute('aria-pressed', 'true');
  await wrap.click();
  await expect.poll(() => page.evaluate(() => localStorage.getItem('zonks-playground:session'))).toContain('"wrap":false');
  await page.reload();
  await expect(page.locator('#wrap-button')).toHaveAttribute('aria-pressed', 'false');
});

test('a parse error keeps the last diagram and jumps to its location', async ({ page }) => {
  await start(page);
  await typeSource(page, 'flowchart LR\n    A --> B\n    C[unterminated --> D');
  await expect(page.locator('#error')).toBeVisible();
  await expect(page.locator('#error-message')).toContainText('Parse error');
  await expect(page.locator('#preview-state')).toHaveText('Last valid diagram');
  expect(await previewSvg(page)).toContain('<svg');
  await page.locator('#go-to-error').click();
  await expect(page.locator('#cursor')).toContainText('Ln 3');
  await typeSource(page, 'flowchart LR\n    A --> B');
  await expect(page.locator('#error')).toBeHidden();
  // An empty source clears the diagram and its figures.
  await typeSource(page, '');
  await expect(page.locator('#placeholder')).toBeVisible();
  await expect(page.locator('#render-metrics')).toHaveCount(0);
});

test('a render with a fallback shows its warning beside the diagram', async ({ page }) => {
  await start(page);
  // Mindmaps draw no front-matter title: rendered, with a warning.
  await typeSource(page, '---\ntitle: Ignored\n---\nmindmap\n  root');
  await expect(page.locator('#warnings')).toBeVisible();
  await expect(page.locator('#warning-message')).toContainText('Line 2: mindmap diagrams draw no front-matter title');
  await expect(page.locator('#error')).toBeHidden();
  await expect(page.locator('#diagram-type')).toHaveText('Mindmap');
  expect(await previewSvg(page)).toContain('<svg');
  await typeSource(page, 'mindmap\n  root');
  await expect(page.locator('#warnings')).toBeHidden();
});

test('zoom buttons and fit', async ({ page }) => {
  await start(page);
  const zoom = page.locator('#zoom');
  const fitted = await zoom.textContent();
  await page.getByRole('button', { name: 'Zoom in' }).click();
  await expect(zoom).not.toHaveText(fitted!);
  await page.getByRole('button', { name: 'Fit', exact: true }).click();
  await expect(zoom).toHaveText(fitted!);
});

test('settings: theme and configuration', async ({ page }) => {
  await start(page);
  await openSettings(page);
  const before = await previewSvg(page);
  await page.getByLabel('Theme').selectOption('forest');
  await expect.poll(() => previewSvg(page)).not.toBe(before);
  await expect(page.getByLabel('Mermaid configuration (JSON)')).toHaveValue(/"theme": "forest"/);
  await page.getByLabel('Mermaid configuration (JSON)').fill('{');
  await expect(page.locator('#error-message')).toContainText('Configuration');
  await page.getByLabel('Mermaid configuration (JSON)').fill('{}');
  await expect(page.locator('#error')).toBeHidden();
});

test('settings: the look redraws the shapes and Default clears it', async ({ page }) => {
  await start(page);
  await openSettings(page);
  // Both lists are the engine's: Default and its nine other looks; every built-in theme.
  await expect(page.getByLabel('Look').locator('option')).toHaveCount(10);
  await expect(page.getByLabel('Theme').locator('option[value="neo-dark"]')).toHaveCount(1);
  await page.getByLabel('Look').selectOption('cutwork');
  await expect.poll(() => previewSvg(page)).toContain('data-look="cutwork"');
  await expect(page.getByLabel('Mermaid configuration (JSON)')).toHaveValue(/"look": "cutwork"/);
  await page.getByLabel('Look').selectOption('');
  await expect.poll(() => previewSvg(page)).toContain('data-look="default"');
  await expect(page.getByLabel('Mermaid configuration (JSON)')).not.toHaveValue(/"look"/);
});

test('settings: container colours colour the subgraphs and clear again', async ({ page }) => {
  await start(page);
  await typeSource(page, 'flowchart LR\n  subgraph S\n    A --> B\n  end\n  subgraph T\n    C\n  end\n  B --> C');
  await openSettings(page);
  await expect.poll(() => previewSvg(page)).not.toContain('data-color-id');
  await page.getByLabel(/Container colours/).check();
  await expect.poll(() => previewSvg(page)).toContain('data-color-id="color-1"');
  await expect(page.getByLabel('Mermaid configuration (JSON)')).toHaveValue(/"containerColors": true/);
  await page.getByLabel(/Container colours/).uncheck();
  await expect.poll(() => previewSvg(page)).not.toContain('data-color-id');
  await expect(page.getByLabel('Mermaid configuration (JSON)')).not.toHaveValue(/containerColors/);
});

test('an uploaded Iconify pack draws Font Awesome labels', async ({ page }) => {
  await start(page);
  await typeSource(page, 'flowchart LR\n    A["fa:fa-dot dot"] --> B');
  // No pack holds the icon: the reference is shown as written, with a warning.
  await expect(page.locator('#warning-message')).toContainText('`dot` (`fa:fa-dot`)');
  await expect(page.locator('#error')).toBeHidden();
  // The Font Awesome packs are registered, so there is nothing to switch on.
  await expect(page.locator('#warning-hint')).toHaveCount(0);
  await openSettings(page);
  const iconify = JSON.stringify({ prefix: 'fa', icons: { dot: { body: '<path d="M0 0h16v16H0z"/>' } } });
  await page.getByLabel('Add Iconify icon packs').setInputFiles({
    name: 'fa.json', mimeType: 'application/json', buffer: Buffer.from(iconify),
  });
  await expect(page.locator('#settings .packs')).toContainText('1 icons');
  await expect(page.locator('#warnings')).toBeHidden();
  await expect.poll(() => previewSvg(page)).toContain('M0 0h16v16H0z');
});

test('exports SVG with embedded fonts and PNG', async ({ page }) => {
  await start(page);
  const [svg] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Export SVG' }).click()]);
  expect(svg.suggestedFilename()).toBe('diagram.svg');
  expect(readFileSync((await svg.path())!, 'utf8')).toContain('@font-face');
  const [png] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Export PNG' }).click()]);
  expect(png.suggestedFilename()).toBe('diagram.png');
  const bytes = readFileSync((await png.path())!);
  expect(bytes.subarray(1, 4).toString()).toBe('PNG');
});

test('the session survives a reload', async ({ page }) => {
  await start(page);
  await typeSource(page, 'pie\n    "kept" : 1');
  await expect(page.locator('#diagram-type')).toHaveText('Pie chart');
  await page.waitForTimeout(600); // the session is written 400 ms after the last change
  await page.reload();
  await expect.poll(() => previewSvg(page), { timeout: 30_000 }).toContain('<svg');
  await expect(page.locator('.cm-content')).toContainText('"kept" : 1');
});

test('a selection within the active line is visible in both Zonks modes', async ({ page }) => {
  await start(page);
  const editor = page.locator('.cm-content');
  const selection = page.locator('.cm-selectionBackground');
  for (const mode of ['dark', 'light']) {
    if (mode === 'light') await page.locator('#dark-toggle').click();
    await editor.press('ControlOrMeta+Home');
    await editor.press('Shift+ArrowRight');
    const selected = await selection.screenshot();
    const hidden = await selection.screenshot({ style: '.cm-selectionBackground { opacity: 0 }' });
    expect(selected.equals(hidden), `visible selection in ${mode} mode`).toBe(false);
  }
});

test('Zonks follows day and night, retaining pinned themes and explicit canvases', async ({ page }) => {
  await start(page);
  const diagram = page.locator('#diagram svg');
  const stage = page.locator('#stage');
  const night = 'rgb(16, 28, 37)';
  const paper = 'rgb(245, 240, 229)';
  await expect(page.locator('#palette')).toHaveJSProperty('value', 'Zonks');
  await expect(stage).toHaveCSS('background-color', night);
  await expect(diagram).toHaveCSS('background-color', night);
  await page.locator('#dark-toggle').click();
  await expect(stage).toHaveCSS('background-color', paper);
  await expect(diagram).toHaveCSS('background-color', paper);
  await openSettings(page);
  await page.getByLabel('Theme').selectOption({ label: 'Zonks Dark' });
  await expect(diagram).toHaveCSS('background-color', night);
  await page.getByRole('button', { name: 'Close settings' }).click();
  await page.locator('#dark-toggle').click();
  await openSettings(page);
  await expect(page.getByLabel('Theme')).toHaveValue('zonks-dark');
  await page.getByLabel('Background CSS colour').fill('transparent');
  await expect(diagram).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  await page.getByRole('button', { name: 'Close settings' }).click();
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Export SVG' }).click()]);
  expect(readFileSync((await download.path())!, 'utf8')).toContain('background-color: transparent;');
});

test('switching palettes in Auto refreshes the diagram and honors its frontmatter', async ({ page }) => {
  await start(page);
  const config = page.getByLabel('Mermaid configuration (JSON)');
  const initialConfig = await config.inputValue();
  await page.locator('#dark-toggle').click();
  await page.locator('#palette').click();
  await page.getByRole('option', { name: 'Nord', exact: true }).click();
  const diagram = page.locator('#diagram svg');
  await expect(diagram).toHaveCSS('background-color', 'rgb(236, 239, 244)');
  await page.locator('#palette').click();
  await page.getByRole('option', { name: 'Tokyo Night', exact: true }).click();
  await expect(diagram).toHaveCSS('background-color', 'rgb(225, 226, 231)');
  await page.locator('#dark-toggle').click();
  await expect(diagram).toHaveCSS('background-color', 'rgb(26, 27, 38)');
  await expect(page.locator('#stage')).toHaveCSS('background-color', 'rgb(26, 27, 38)');
  const [svg] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Export SVG' }).click()]);
  expect(readFileSync((await svg.path())!, 'utf8')).toContain('background-color: #1a1b26;');
  await typeSource(page, '---\nconfig:\n  theme: zonks-dark\n---\nflowchart LR\n    A --> B');
  await expect(diagram).toHaveCSS('background-color', 'rgb(16, 28, 37)');
  await openSettings(page);
  await expect(config).toHaveValue(initialConfig);
  await expect.poll(() => page.evaluate(() => localStorage.getItem('zonks-playground:session'))).toContain('"palette":"TokyoNight"');
  await page.reload();
  await expect(page.locator('#palette')).toHaveJSProperty('value', 'TokyoNight');
  await expect(page.locator('html')).toHaveAttribute('data-dark', 'true');
  await expect(diagram).toHaveCSS('background-color', 'rgb(16, 28, 37)');
});

test('a pinned native theme survives an app palette switch', async ({ page }) => {
  await start(page);
  await openSettings(page);
  await page.getByLabel('Theme').selectOption({ label: 'Catppuccin Light' });
  const diagram = page.locator('#diagram svg');
  await expect(diagram).toHaveCSS('background-color', 'rgb(239, 241, 245)');
  await page.getByRole('button', { name: 'Close settings' }).click();
  await page.locator('#palette').click();
  await page.getByRole('option', { name: 'Dracula', exact: true }).click();
  await expect(page.locator('#stage')).toHaveCSS('background-color', 'rgb(40, 42, 54)');
  await expect(diagram).toHaveCSS('background-color', 'rgb(239, 241, 245)');
});

test('an unknown saved palette falls back to Zonks while retaining day mode', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('zonks-playground:session', JSON.stringify({ palette: 'constructor', dark: false })));
  await start(page);
  await expect(page.locator('#palette')).toHaveJSProperty('value', 'Zonks');
  await expect(page.locator('#stage')).toHaveCSS('background-color', 'rgb(245, 240, 229)');
});

test('PNG export is the diagram at 2x its own size', async ({ page }) => {
  await start(page);
  const box = await page.locator('#diagram svg').evaluate((svg) => {
    const { width, height } = (svg as SVGSVGElement).viewBox.baseVal;
    return { width, height };
  });
  const [png] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Export PNG' }).click()]);
  const bytes = readFileSync((await png.path())!);
  expect([bytes.readUInt32BE(16), bytes.readUInt32BE(20)]).toEqual([Math.floor(box.width * 2), Math.floor(box.height * 2)]);
});

test('a corrupted session field is reset and reported', async ({ page }) => {
  await page.addInitScript(() => {
    if (sessionStorage.getItem('seeded')) return;
    sessionStorage.setItem('seeded', '1');
    localStorage.setItem('zonks-playground:session', JSON.stringify({ code: 7, path: true, palette: 'Nord', settings: { pinnedAt: null } }));
  });
  await start(page);
  await expect(page.locator('#status')).toContainText('invalid fields (code, path, settings.pinnedAt)');
  await expect(page.locator('#diagram-type')).toHaveText('Flowchart');
});

test('the Noto fallback fonts cover characters the default set lacks', async ({ page }) => {
  await start(page);
  await typeSource(page, 'flowchart LR\n    A["x ∝ S"] --> B["∑ ≤ ∞"]');
  await expect(page.locator('#diagram-type')).toHaveText('Flowchart');
  await expect(page.locator('#error')).toBeHidden();
  await expect.poll(() => previewSvg(page)).toContain('x ∝ S');
  await openSettings(page);
  await page.getByLabel(/Fallback fonts/).uncheck();
  // Without them '∝' draws as the missing glyph, with a warning.
  await expect(page.locator('#warning-message')).toContainText("no supplied font has a glyph for '∝'");
  await expect(page.locator('#engine-info')).toContainText(/fonts 3\.7 MiB \(10 files/);
  await page.getByLabel(/Fallback fonts/).check();
  await expect(page.locator('#warnings')).toBeHidden();
});

test("lifting Mermaid's size limits", async ({ page }) => {
  await start(page);
  await openSettings(page);
  const liftLimits = page.getByLabel(/Lift Mermaid's size limits/);
  await expect(liftLimits).toBeChecked();
  await liftLimits.uncheck();
  // One edge over `maxEdges` (5000), under `maxTextSize`; on few lines, as
  // typing thousands of them takes the browser most of a minute.
  const edges = Array.from({ length: 5001 }, (_, i) => `${i % 60}-->${(i * 7 + 1) % 60}${i % 100 === 99 ? '\n' : ';'}`).join('');
  await typeSource(page, `flowchart LR\n${edges}`);
  await expect(page.locator('#error-message')).toContainText('Edge limit exceeded');
  await expect(page.getByLabel('Mermaid configuration (JSON)')).not.toHaveValue(/maxEdges/);
  await liftLimits.check();
  await expect(page.getByLabel('Mermaid configuration (JSON)')).toHaveValue(/"maxEdges": 1000000/);
  await expect(page.locator('#error')).toBeHidden({ timeout: 30_000 });
});

test('the preview and size indicator handle large SVG output', async ({ page }) => {
  test.setTimeout(120_000);
  await start(page);
  await openSettings(page);
  await page.getByLabel(/Lift Mermaid's size limits/).check();
  const edges = Array.from({ length: 700 }, (_, i) => `    a${i} --> b${i}`).join('\n');
  const source = `flowchart LR\n${edges}`;
  await typeSource(page, source);
  await expect(page.locator('#render-metrics')).toHaveText(/ms · [\d.]+ KiB$/, { timeout: 60_000 });
  await expect(page.locator('#error')).toBeHidden();
  await expect.poll(async () => (await previewSvg(page))?.length ?? 0, { timeout: 60_000 }).toBeGreaterThan(1_000_000);
  const svg = (await previewSvg(page))!;
  expect(svg).not.toContain('Maximum text size');
});

test('Font Awesome Free icons are registered by default', async ({ page }) => {
  await start(page);
  // `fa:fa-creative-commons`: a brand icon under the solid prefix (Font
  // Awesome 4's name), taken from the brands pack.
  await typeSource(page, 'flowchart LR\n    A[fa:fa-car Car] --> B[fab:fa-github GitHub] --> C[far:fa-bell Bell] --> D[fa:fa-creative-commons CC]');
  await expect(page.locator('#error')).toBeHidden();
  await expect.poll(async () => (await previewSvg(page))?.match(/class="label-icon"/g)?.length ?? 0).toBe(4);
  await openSettings(page);
  // Without them the references are shown as written, with a warning.
  await page.getByLabel(/Font Awesome Free icons/).uncheck();
  await expect(page.locator('#warning-message')).toContainText('needs a registered icon pack');
  await expect(page.locator('#warning-hint')).toHaveText('Settings → Font Awesome Free icons');
  await expect(page.locator('#error')).toBeHidden();
  await page.getByLabel(/Font Awesome Free icons/).check();
  await expect(page.locator('#warnings')).toBeHidden();
});

test('the footer credits the Font Awesome Free icons (CC BY 4.0)', async ({ page }) => {
  await start(page);
  const credit = page.locator('#icon-attribution');
  await expect(credit).toBeVisible();
  await expect(credit).toHaveText('Icons: Font Awesome Free by Fonticons, Inc., CC BY 4.0');
  await expect(credit.getByRole('link', { name: 'CC BY 4.0' })).toHaveAttribute('href', 'https://creativecommons.org/licenses/by/4.0/');
});

test('the production build ships every license with its fonts and icons', async ({ page }) => {
  test.skip(!process.env.PLAYGROUND_DIST, 'the licenses are written by `vite build` only');
  const fonts = new URL('../../../target/wasm-pkg/fonts/', import.meta.url);
  const licenses = [
    'fonts/DM-Sans-OFL.txt', 'fonts/Spectral-OFL.txt',
    ...readdirSync(fonts).filter((file) => /^OFL-.*\.txt$/.test(file)).map((file) => `fonts/${file}`),
    ...readdirSync(new URL('../licenses/', import.meta.url)).map((file) => `licenses/${file}`),
  ];
  expect(licenses).toContain('licenses/Font-Awesome-Free-LICENSE');
  for (const license of licenses) {
    const response = await page.request.get(license);
    expect(response.ok(), license).toBe(true);
  }
  expect(await (await page.request.get('licenses/Font-Awesome-Free-LICENSE')).text()).toContain('Creative Commons Attribution 4.0 International Public License');
});

test('toggling Font Awesome quickly ends in the last state', async ({ page }) => {
  await start(page);
  await typeSource(page, 'flowchart LR\n    A[fa:fa-car Car] --> B');
  await expect(page.locator('#error')).toBeHidden();
  await openSettings(page);
  const box = page.getByLabel(/Font Awesome Free icons/);
  await box.uncheck();
  await box.check();
  await box.uncheck();
  await expect(page.locator('#warning-message')).toContainText('needs a registered icon pack');
  await expect(page.locator('#preview-state')).not.toHaveText('Rendering…');
  await box.check();
  await expect(page.locator('#warnings')).toBeHidden();
  await expect.poll(async () => (await previewSvg(page))?.includes('label-icon')).toBe(true);
  // Off/on/off/on, then off: a late outcome of an earlier registration must
  // not keep the packs registered.
  await box.uncheck();
  await box.check();
  await box.uncheck();
  await box.check();
  await expect(page.locator('#error')).toBeHidden();
  await box.uncheck();
  await expect(page.locator('#warning-message')).toContainText('needs a registered icon pack');
});
