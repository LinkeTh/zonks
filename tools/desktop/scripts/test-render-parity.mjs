// Compare the actual desktop worker's replies against the browser's Renderer.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const desktop = fileURLToPath(new URL('../', import.meta.url));
const pkg = resolve(desktop, '../../target/wasm-pkg');
const api = await import(pathToFileURL(resolve(pkg, 'zonks_wasm.js')));
api.initSync({ module: readFileSync(resolve(pkg, 'zonks_wasm_bg.wasm')) });
const target = resolve(desktop, process.env.CARGO_TARGET_DIR ?? 'target');
const bin = resolve(target, 'debug', process.platform === 'win32' ? 'zonks-desktop.exe' : 'zonks-desktop');
const faces = JSON.parse(readFileSync(resolve(pkg, 'fonts/fonts.json'), 'utf8'));
const pack = readFileSync(resolve(desktop, '../playground/node_modules/@iconify-json/fa7-solid/icons.json'), 'utf8');
const settings = { id: 'my-svg', config: { theme: 'dark' }, nowUnixMs: Date.parse("2024-03-08T12:00:00Z"), embedFonts: false };
const renders = [
  ['flowchart LR\n A-->B', settings],
  ['flowchart LR\n    A-->B', settings],
  ['flowchart LR\n A[fa:fa-car]', settings],
  ['flowchart LR\n A["x ∈ S"]', settings],
  ['flowchart TD\n A[Unclosed', settings],
  ['sequenceDiagram\n Alice->>Bob: Hello', { ...settings, embedFonts: true }],
  ['gantt\n dateFormat YYYY-MM-DD\n section Build\n Design :des, 2024-03-04, 2d\n Review :after des, 1d', { ...settings, config: { fontFamily: 'courier' }, background: 'white', width: 1424 }],
  [' '.repeat(1048577), settings],
];

function exchange(requests) {
  const input = requests.flatMap((request) => {
    const body = Buffer.from(JSON.stringify(request));
    const header = Buffer.alloc(4);
    header.writeUInt32BE(body.length);
    return [header, body];
  });
  const child = spawnSync(bin, ['--renderer-worker'], { input: Buffer.concat(input), maxBuffer: 64 << 20, timeout: 60000 });
  if (child.error) throw child.error;
  assert.equal(child.status, 0, child.stderr.toString());
  let offset = 0;
  const replies = requests.map(() => {
    const size = child.stdout.readUInt32BE(offset);
    offset += 4;
    const body = child.stdout.subarray(offset, offset + size);
    offset += size;
    return JSON.parse(body);
  });
  assert.equal(offset, child.stdout.length);
  return replies;
}

for (const fallbackFonts of [false, true]) {
  const wasm = new api.Renderer();
  const fonts = faces.filter((face) => fallbackFonts || !face.fallback);
  wasm.setFonts(fonts.map(({ file }) => new Uint8Array(readFileSync(resolve(pkg, 'fonts', file)))));
  const [ready, added, ...results] = exchange([
    { type: 'init', fallbackFonts },
    { type: 'iconPack', reqId: 1, name: 'fa7-solid', iconify: pack },
    ...renders.map(([source, options], i) => ({ type: 'render', reqId: i + 2, source, options })),
  ]);
  assert.equal(ready.native, true);
  assert.equal(added.icons, wasm.registerIconifyPack('fa7-solid', pack));
  renders.forEach(([source, options], i) => {
    const reply = results[i];
    assert.equal(reply.reqId, i + 2);
    let svg;
    try {
      svg = wasm.render(source, JSON.stringify(options));
    } catch (error) {
      if (!error.detail) throw error;
      assert.equal(reply.type, 'failed');
      assert.deepEqual(reply.error, error.detail);
      return;
    }
    assert.equal(reply.type, 'rendered');
    assert.equal(reply.svg, svg);
    assert.deepEqual(reply.warnings, wasm.lastRenderWarnings());
  });
  wasm.free();
  console.log(`Matched ${results.length} native and WASM render results with ${fonts.length} font files.`);
}
