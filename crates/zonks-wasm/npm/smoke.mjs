// The installed-package smoke test of @zonks/wasm: packs target/wasm-pkg,
// installs the tarball into a fresh directory, renders through the Node entry
// in Node and through the web entry in headless Chromium (the playground's
// Playwright), recovers from a trap through `createInstance()`, and
// type-checks an import with the playground's TypeScript. CI runs it in
// .github/workflows/pages.yml.
//
//   cargo xtask wasm build
//   (cd tools/playground && bun install --frozen-lockfile)
//   node crates/zonks-wasm/npm/smoke.mjs [<empty or missing directory>]
//
// Without an argument it uses a new directory under the system temp dir.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const repo = fileURLToPath(new URL('../../../', import.meta.url));
const pkg = join(repo, 'target/wasm-pkg');
const playground = join(repo, 'tools/playground/node_modules');
const dir = process.argv[2] ? resolve(process.argv[2]) : mkdtempSync(join(tmpdir(), 'zonks-npm-smoke-'));
mkdirSync(dir, { recursive: true });
assert.deepEqual(readdirSync(dir), [], `${dir} is not empty`);
const run = (cmd, args, cwd) => execFileSync(cmd, args, { cwd, env: { ...process.env, npm_config_update_notifier: 'false' }, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });

// Pack and install.
const [packed] = JSON.parse(run('npm', ['pack', '--json', '--pack-destination', dir], pkg));
console.log(`packed ${packed.filename}: ${packed.size} bytes, unpacked ${packed.unpackedSize} bytes, ${packed.entryCount} files`);
for (const f of packed.files) console.log(`  ${String(f.size).padStart(9)}  ${f.path}`);
writeFileSync(join(dir, 'package.json'), '{ "private": true, "type": "module" }\n');
run('npm', ['install', '--no-audit', '--no-fund', '--ignore-scripts', `./${packed.filename}`], dir);
const installed = join(dir, 'node_modules/@zonks/wasm');

// Node, through the package name.
const source = 'flowchart LR\n A --> B';
writeFileSync(
  join(dir, 'node-smoke.mjs'),
  `import assert from 'node:assert/strict';
import init, { createInstance, initSync, loadFonts, render, setFonts, version } from '@zonks/wasm';
const { fonts } = await init({ fallbackFonts: false });
assert.equal(fonts.length, 10);
// loadFonts: the fallbacks by default; a directory path or a reader.
const all = await loadFonts();
assert.equal(all.length, 19);
assert.deepEqual(await loadFonts({ fallback: false }), fonts);
const dir = new URL('./fonts/', import.meta.resolve('@zonks/wasm'));
assert.equal((await loadFonts({ from: dir.pathname, fallback: false })).length, 10);
const { readFile } = await import('node:fs/promises');
assert.equal((await loadFonts({ from: (file) => readFile(new URL(file, dir)) })).length, 19);
await assert.rejects(loadFonts({ from: '/nonexistent/fonts' }));
// No trailing slash, a query kept on every file, a synchronous reader.
assert.equal((await loadFonts({ from: dir.pathname.slice(0, -1), fallback: false })).length, 10);
const seen = [];
const { readFileSync } = await import('node:fs');
await loadFonts({ fallback: false, from: (file) => (seen.push(file), readFileSync(new URL(file, dir))) });
assert.equal(seen[0], 'fonts.json');
assert.equal(seen.length, 11);
const svg = render(${JSON.stringify(source)});
assert.match(svg, /^<svg[^>]*>/);
assert.match(svg, />B</);
const fresh = await createInstance();
assert.equal(fresh.fonts.length, 19);
assert.notEqual(fresh.api.initSync().memory, initSync().memory);
assert.equal(fresh.api.render(${JSON.stringify(source)}), svg);
assert.equal(setFonts(all), fresh.api.setFonts(all));
assert.equal(render(${JSON.stringify(source)}), svg);
console.log('node: version', JSON.stringify(version()), 'svg', svg.length, 'chars; fresh instance renders the same; loadFonts', all.length, 'files');
// A real trap: the memory grown to its limit from outside, a render that
// needs new memory aborts the instance; a new one renders again.
const { memory } = initSync();
for (let pages = 1024; pages >= 1; pages >>= 1) {
  try {
    for (;;) memory.grow(pages);
  } catch {}
}
const big = 'flowchart LR\\n' + Array.from({ length: 450 }, (_, i) => \` n\${i} --> n\${i + 1}\`).join('\\n');
assert.throws(() => render(big), WebAssembly.RuntimeError);
const recovered = await createInstance();
assert.equal(recovered.api.render(${JSON.stringify(source)}), svg);
console.log('node: a render traps; createInstance() renders again');
`,
);
process.stdout.write(run('node', ['node-smoke.mjs'], dir));

// The types, as a Node host resolves them.
writeFileSync(
  join(dir, 'types.ts'),
  `import init, { createInstance, loadFonts, Renderer, type Instance } from '@zonks/wasm';
const a: Instance = await init({ fallbackFonts: false });
const loaded: Uint8Array[] = await loadFonts({ fallback: false, from: async (file: string) => new Uint8Array(file.length) });
const b: Instance = await createInstance();
const r: Renderer = new b.api.Renderer();
const n: number = r.setFonts(a.fonts);
const svg: string = r.render('flowchart LR\\n A', JSON.stringify({ id: 'x' }));
export { loaded, n, svg };
`,
);
run(join(repo, 'tools/playground/node_modules/.bin/tsc'), ['--noEmit', '--strict', '--module', 'nodenext', '--target', 'esnext', '--lib', 'esnext,dom', '--types', '', 'types.ts'], dir);
console.log('types: tsc --module nodenext accepts the Node entry');

// Chromium, through the web entry (`exports["."].default`), served from the installed package.
const manifest = JSON.parse(readFileSync(join(installed, 'package.json'), 'utf8'));
const web = manifest.exports['.'].default.default;
const types = { '.js': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json' };
const server = createServer((req, res) => {
  const path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (path === '/') {
    res.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><title>smoke</title>');
    return;
  }
  const file = join(installed, path);
  if (!file.startsWith(installed + sep)) return res.writeHead(403).end();
  try {
    const body = readFileSync(file);
    res.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((done) => server.listen(0, '127.0.0.1', done));
const { chromium } = await import(join(playground, 'playwright/index.mjs'));
const browser = await chromium.launch();
try {
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(e));
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  const svg = await page.evaluate(
    async ({ web, source }) => {
      const m = await import(`/${web.replace(/^\.\//, '')}`);
      await m.default(); // the glue's default: fetches zonks_wasm_bg.wasm beside itself
      // loadFonts: beside the module by default, or from a directory URL.
      const fonts = await m.loadFonts({ fallback: false });
      if (m.setFonts(fonts) !== 10) throw new Error('setFonts did not take 10 faces');
      const plain = m.render(source);
      const all = await m.loadFonts({ from: '/fonts?v=1' });
      if (all.length !== 19) throw new Error(`loadFonts gave ${all.length} files, not 19`);
      if (m.setFonts(all) <= 10) throw new Error('the fallbacks added no faces');
      if (m.render(source) !== plain) throw new Error('the fallbacks changed a Latin render');
      return plain;
    },
    { web, source },
  );
  assert.deepEqual(errors, []);
  assert.match(svg, /^<svg[^>]*>/);
  assert.match(svg, />B</);
  console.log(`chromium ${browser.version()}: svg ${svg.length} chars through ${web}`);
} finally {
  await browser.close();
  server.close();
}
console.log(`ok: ${dir}`);
