import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { defineConfig, type Plugin, type Rolldown } from 'vite';
import react from '@vitejs/plugin-react';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '../..');
const FONT = /\.(ttf|otf|woff2)$/;

function fontDir(pkg: string, font: string): string {
  return font.endsWith('.woff2') ? path.join(here, 'src/assets') : path.join(pkg, 'fonts');
}

/** The licenses alongside each UI or diagram font. An unknown font fails the build. */
function fontLicenseFiles(font: string): string[] {
  if (font === 'dm-sans-latin-wght-normal.woff2') return ['DM-Sans-OFL.txt'];
  if (font === 'spectral-latin-500-italic.woff2') return ['Spectral-OFL.txt'];
  // Liberation 2.1.5 (SIL OFL 1.1); the Regular Serif is the sequence
  // diagrams' build, which keeps its package COPYRIGHT and GPL-2 notices.
  if (/^Liberation(Sans|Serif|Mono)(-(Bold|Italic|BoldItalic))?\.ttf$/.test(font)) {
    return font === 'LiberationSerif.ttf' ? ['LICENSE', 'LiberationSerif-Regular.COPYRIGHT', 'GPL-2'] : ['LICENSE'];
  }
  // Noto (SIL OFL 1.1): one `OFL-<family>.txt` per family; the CJK faces of
  // every region share one.
  const noto = /^(Noto[A-Za-z0-9]+)-[A-Za-z]+\.(ttf|otf)$/.exec(font);
  if (noto) return [`OFL-${noto[1].replace(/CJK(sc|tc|jp|kr|hk)$/, 'CJK')}.txt`];
  throw new Error(`font ${font}: no license rule (vite.config.ts fontLicenseFiles)`);
}

/** The licenses of the font files the build emits (the renderer's faces
 * from the package and the UI's web fonts from `src/assets`),
 * written to `dist/fonts/`, and the playground's third-party licenses
 * (`licenses/`, among them Font Awesome Free's for the bundled icons),
 * written to `dist/licenses/`. The licenses are derived from the font
 * assets the bundles contain (the Worker's bundle is generated before the
 * page's); a font without a license rule or license file, or a font file in
 * `dist` no bundle accounted for, fails the build. One instance serves the
 * page's and the Worker's builds. */
function shippedLicenses(pkg: string): { worker: Plugin; page: Plugin } {
  /** Source font file names, and the output file names of their assets. */
  const fonts = new Set<string>();
  const outputs = new Set<string>();
  let outDir = '';
  const record = (bundle: Rolldown.OutputBundle) => {
    for (const output of Object.values(bundle)) {
      if (output.type !== 'asset' || !FONT.test(output.fileName)) continue;
      if (output.originalFileNames.length === 0) {
        // Vite copies the Worker's assets into the page's bundle without
        // their source; those were recorded with the Worker's bundle.
        if (outputs.has(output.fileName)) continue;
        throw new Error(`${output.fileName}: a font asset without a source file`);
      }
      for (const source of output.originalFileNames) {
        // Relative to the root (this directory).
        const name = path.basename(source);
        if (path.resolve(here, path.dirname(source)) !== fontDir(pkg, name)) {
          throw new Error(`${output.fileName}: unexpected font source ${source}`);
        }
        fonts.add(name);
      }
      outputs.add(output.fileName);
    }
  };
  const worker: Plugin = {
    name: 'zonks-shipped-fonts',
    apply: 'build',
    generateBundle(_, bundle) {
      record(bundle);
    },
  };
  const page: Plugin = {
    name: 'zonks-shipped-licenses',
    apply: 'build',
    enforce: 'post',
    configResolved(config) {
      outDir = path.resolve(config.root, config.build.outDir);
    },
    buildStart() {
      // Before the Worker's bundle (built while the page's modules load).
      fonts.clear();
      outputs.clear();
    },
    generateBundle(_, bundle) {
      record(bundle);
      if (fonts.size === 0) throw new Error('the build emits no fonts: the license check found nothing to check');
      const licenses = new Set<string>();
      for (const font of fonts) {
        for (const file of fontLicenseFiles(font)) licenses.add(path.join(fontDir(pkg, font), file));
      }
      for (const license of licenses) {
        this.emitFile({ type: 'asset', fileName: `fonts/${path.basename(license)}`, source: readFileSync(license) });
      }
      for (const file of readdirSync(path.join(here, 'licenses'))) {
        this.emitFile({ type: 'asset', fileName: `licenses/${file}`, source: readFileSync(path.join(here, 'licenses', file)) });
      }
    },
    writeBundle() {
      // Every font file written (`public/` copies included) is one whose
      // license was emitted.
      const unknown = readdirSync(outDir, { recursive: true, encoding: 'utf8' })
        .map((file) => file.split(path.sep).join('/'))
        .filter((file) => FONT.test(file) && !outputs.has(file));
      if (unknown.length > 0) throw new Error(`fonts in ${outDir} without a checked license: ${unknown.join(', ')}`);
    },
  };
  return { worker, page };
}

export default defineConfig(({ mode }) => {
  const desktop = mode === 'desktop';
  const pkg = path.join(repo, desktop ? 'target/desktop-assets' : 'target/wasm-pkg');
  if (!desktop && !existsSync(path.join(pkg, 'zonks_wasm_bg.wasm'))) {
    throw new Error("Run cargo xtask wasm build before starting the playground");
  }
  const shipped = shippedLicenses(pkg);
  return {
    plugins: [react(), shipped.page],
    resolve: { alias: [
      { find: 'zonks-fonts', replacement: path.join(pkg, 'fonts') },
      { find: 'zonks-wasm', replacement: pkg },
      ...(desktop ? [
        { find: /^(?:\.\.\/|\.\/)host$/, replacement: path.join(here, 'src/host.desktop.ts') },
        { find: /^\.\/transport$/, replacement: path.join(here, 'src/engine/transport.desktop.ts') },
      ] : []),
    ] },
    worker: { format: 'es', plugins: () => [shipped.worker] },
    server: { fs: { allow: [repo] } },
    build: {
      target: 'es2022',
      outDir: desktop ? 'dist-desktop' : 'dist',
      license: desktop && { fileName: 'licenses/Frontend.md' },
    },
  };
});
