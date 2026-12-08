const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const path = require('node:path');
const { test } = require('node:test');
const { pathToFileURL } = require('node:url');
const { createRequire } = require('node:module');
const playground = createRequire(path.resolve(__dirname, '../playground/package.json'));
const { chromium } = playground('@playwright/test');

test('every flowchart symbol has nine studies and picks survive reload and export', async t => {
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await page.goto(pathToFileURL(path.join(__dirname, 'index.html')).href);

  const registry = await fs.readFile(path.join(__dirname, '../../crates/zonks/src/diagrams/graph/measure/shape.rs'), 'utf8');
  const map = registry.split('const SHAPE_MAP:')[1].split('];')[0];
  const aliases = [...map.matchAll(/\("([a-z0-9-]+)", "[^"]+"\)/g)].map(match => match[1]);
  const catalog = await page.evaluate(() => shapes.map(({ id, aliases, y }) => ({ id, aliases, y })));
  const keys = catalog.flatMap(shape => shape.aliases);
  assert.equal(new Set(keys).size, keys.length, 'each alias belongs to a single shape');
  for (const alias of [...aliases, 'iconSquare', 'iconRounded', 'iconCircle', 'imageSquare']) {
    assert.ok(keys.includes(alias), 'missing ' + alias);
  }
  for (const shape of catalog) {
    await page.locator('#library [data-shape="' + shape.id + '"]').click();
    const cards = page.getByRole('radio');
    assert.equal(await cards.count(), 9);
    if (shape.y >= 90) {
      const gaps = await page.locator('#cards svg').evaluateAll(svgs => svgs.map(svg =>
        svg.querySelector('text').getBoundingClientRect().top - svg.querySelector('g').getBoundingClientRect().bottom));
      assert.ok(gaps.every(gap => gap > 0), shape.id + ' caption overlaps its symbol');
    }
    const drawings = await page.locator('#cards svg').evaluateAll(svgs => svgs.map(svg =>
      [...svg.querySelectorAll('path, text')].map(element => [
        element.getAttribute('d'), element.getAttribute('transform'), element.getAttribute('x'), element.textContent,
      ])));
    assert.equal(new Set(drawings.map(drawing => JSON.stringify(drawing))).size, 9, shape.id + ' needs nine different drawings');
  }
  await page.getByRole('searchbox').fill('database');
  await page.getByRole('button', { name: 'Database', exact: true }).click();
  await page.getByRole('radio', { name: 'Pick Relief' }).check();
  await page.locator('#preview-choice').selectOption('classic');
  const gaps = await page.locator('#diagram').evaluate(diagram => {
    const body = diagram.querySelector('#subject path').getBoundingClientRect();
    const [input, output] = [...diagram.querySelectorAll('#wires path')].map(wire => wire.getBoundingClientRect());
    return [body.left - input.right, output.left - body.right];
  });
  assert.ok(gaps.every(gap => gap >= -1 && gap < 6), 'the connectors meet the database outline');
  assert.equal(await page.getByRole('radio', { name: 'Pick Relief' }).isChecked(), true);
  await page.reload();
  assert.equal(await page.locator('#title').innerText(), 'Database');
  await page.locator('.skip').focus();
  await page.keyboard.press('Enter');
  assert.equal(await page.locator('#title').innerText(), 'Database');
  assert.equal(new URL(page.url()).hash, '#cyl');
  assert.equal(await page.locator('#preview-choice').inputValue(), 'relief');
  assert.equal(await page.getByRole('radio', { name: 'Pick Relief' }).isChecked(), true);
  await page.getByRole('radio', { name: 'Pick Softform' }).check();
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Export picks' }).click();
  const draft = JSON.parse(await fs.readFile(await (await download).path(), 'utf8'));
  assert.equal(draft.base, 'release/v0.1.3');
  assert.equal(draft.totalShapes, catalog.length);
  assert.deepEqual(draft.selections, [{ shape: 'cyl', name: 'Database', candidate: 'softform' }]);
  await page.getByRole('button', { name: 'Clear pick' }).click();
  assert.equal(await page.getByRole('button', { name: 'Export picks' }).isDisabled(), true);
  await page.setViewportSize({ width: 320, height: 800 });
  await page.getByRole('searchbox').fill('communication');
  await page.getByRole('button', { name: 'Communication link', exact: true }).click();
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true);
  assert.deepEqual(errors, []);
});
