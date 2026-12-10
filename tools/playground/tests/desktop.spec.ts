// Delay the native writes to exercise edits while Save and Close are pending.
import { expect, test } from '@playwright/test';
import type { Session } from '../src/backend';
import type { ToWorker } from '../src/engine/protocol';

interface PendingWrites {
  file?: string;
  draft?: string;
  finishFile?: () => void;
  finishSession?: () => void;
  holdSession: boolean;
  close?: () => Promise<void>;
  destroyed: boolean;
}
declare global { interface Window { writes: PendingWrites } }

test('native save and close retain edits made during the write', async ({ page }) => {
  await page.addInitScript(() => {
    const state: PendingWrites = { holdSession: false, destroyed: false };
    window.writes = state;
    const code = 'flowchart LR; A --> B';
    const callbacks = new Map<number, (event: unknown) => Promise<void>>();
    const metadata = { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } };
    Object.assign(window, {
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        metadata,
        transformCallback(handler: (event: unknown) => Promise<void>) {
          const id = callbacks.size + 1;
          callbacks.set(id, handler);
          return id;
        },
        async invoke(command: string, args: Record<string, unknown>) {
          switch (command) {
            case 'load_session':
              return { session: { code, saved: code, path: 'test.mmd', ratio: 0.5, palette: 'Yeti', samples: true,
                dark: false, source: true, wrap: true, settings: { config: '{}', width: '', background: '',
                  pinnedAt: '', pinClock: false, embedFonts: false, fallbackFonts: false, fontAwesome: false },
              } satisfies Session, notice: null };
            case 'engine_message': {
              const msg = args.message as ToWorker;
              if (msg.type === 'init') return { type: 'ready', version: { zonks: '0', mermaidSyntax: '12' },
                fonts: { source: 'bundled' }, themes: [], looks: [], native: true };
              if (msg.type === 'render') return { type: 'rendered', reqId: msg.reqId, detected: null, ms: 1,
                svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle r="2"/></svg>' };
              break;
            }
            case 'plugin:event|listen': {
              const id = Number(args.handler);
              if (args.event === 'tauri://close-requested') {
                state.close = () => callbacks.get(id)!({ event: args.event, id, payload: null });
              }
              return id;
            }
            case 'plugin:event|unlisten':
            case 'plugin:window|set_title': return;
            case 'plugin:window|destroy': state.destroyed = true; return;
            case 'write_file':
              await new Promise<void>((resolve) => { state.finishFile = resolve; });
              state.file = String(args.contents);
              return;
            case 'save_session':
              if (state.holdSession) {
                state.holdSession = false;
                await new Promise<void>((resolve) => { state.finishSession = resolve; });
              }
              state.draft = (args.session as Session).code;
              return;
          }
          throw new Error(`Unexpected desktop command ${command}`);
        },
      },
    });
  });
  await page.goto('/');
  await expect(page.locator('#palette')).toHaveJSProperty('value', 'Yeti');
  await expect(page.locator('html')).toHaveAttribute('data-dark', 'false');
  const editor = page.locator('.cm-content');
  const type = async (source: string) => {
    await editor.click();
    await page.keyboard.press('ControlOrMeta+A');
    await page.keyboard.insertText(source);
  };
  await type('flowchart LR; B --> C');
  await page.locator('#save-button').click();
  await page.waitForFunction(() => !!window.writes.finishFile);
  await type('flowchart LR; C --> D');
  await page.evaluate(() => window.writes.finishFile!());
  await expect.poll(() => page.evaluate(() => window.writes.file)).toBe('flowchart LR; B --> C');
  await expect(page.locator('#unsaved')).toBeVisible();

  await page.evaluate(() => { window.writes.holdSession = true; void window.writes.close!(); });
  await page.waitForFunction(() => !!window.writes.finishSession);
  await type('flowchart LR; D --> E');
  await page.evaluate(() => window.writes.finishSession!());
  await page.waitForFunction(() => window.writes.destroyed);
  expect(await page.evaluate(() => window.writes.draft)).toBe('flowchart LR; D --> E');
});

test('file dialogs and exports go through the native commands', async ({ page }) => {
  await page.addInitScript(() => {
    const calls: [string, Record<string, unknown>][] = [];
    Object.assign(window, {
      calls,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
        transformCallback: () => 1,
        async invoke(command: string, args: Record<string, unknown>) {
          calls.push([command, args]);
          switch (command) {
            case 'load_session': {
              const code = 'flowchart LR; A --> B';
              return { session: { code, saved: code, path: null, ratio: 0.5, palette: 'Zonks', samples: true,
                dark: null, source: true, wrap: true, settings: { config: '{}', width: '', background: '',
                  pinnedAt: '', pinClock: false, embedFonts: false, fallbackFonts: false, fontAwesome: false },
              } satisfies Session, notice: null };
            }
            case 'engine_message': {
              const msg = args.message as ToWorker;
              if (msg.type === 'init') return { type: 'ready', version: { zonks: '0', mermaidSyntax: '12' },
                fonts: { source: 'bundled' }, themes: [], looks: [], native: true };
              if (msg.type === 'render') return { type: 'rendered', reqId: msg.reqId, detected: null, ms: 1,
                svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle r="2"/></svg>' };
              break;
            }
            case 'choose_diagram': return '/work/opened.mmd';
            case 'read_file': return 'flowchart LR; X --> Y';
            case 'choose_destination': return args.destination === 'svg' ? '/work/out.svg' : null;
            case 'plugin:event|listen': return 1;
            case 'plugin:event|unlisten':
            case 'plugin:window|set_title':
            case 'save_session':
            case 'export': return;
          }
          throw new Error(`Unexpected desktop command ${command}`);
        },
      },
    });
  });
  type Calls = [string, Record<string, unknown>][];
  const calls = (name: string) => page.evaluate((name) =>
    (window as unknown as { calls: Calls }).calls.filter(([command]) => command === name).map(([, args]) => args), name);
  await page.goto('/');
  await page.getByRole('button', { name: 'Open', exact: true }).click();
  await expect(page.locator('#document-name')).toHaveText('opened.mmd');
  expect(await calls('read_file')).toEqual([{ path: '/work/opened.mmd' }]);
  await page.getByRole('button', { name: 'Export SVG' }).click();
  await expect.poll(() => calls('export')).toHaveLength(1);
  const [exported] = await calls('export');
  expect(exported).toMatchObject({ id: expect.stringMatching(/^\d+-\d+-\d+-\d+$/), png: false, path: '/work/out.svg' });
  const requests = (await calls('engine_message')).map((args) => args.message as ToWorker)
    .filter((msg) => msg.type === 'render');
  expect(requests.some(({ options }) => options.embedFonts)).toBe(true);
  expect(requests.every(({ options }) => options.config.theme === 'zonks-dark' && !options.background)).toBe(true);
  expect(await calls('choose_destination')).toEqual([{ suggested: expect.stringMatching(/\.svg$/), destination: 'svg' }]);
  // The webview's own file dialogs are not used.
  expect(await calls('plugin:dialog|open')).toEqual([]);
  expect(await calls('plugin:dialog|save')).toEqual([]);
});

test('native render warnings show with the diagram and as editor diagnostics', async ({ page }) => {
  await page.addInitScript(() => {
    Object.assign(window, {
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
        transformCallback: () => 1,
        async invoke(command: string, args: Record<string, unknown>) {
          switch (command) {
            case 'load_session': {
              const code = 'flowchart LR; A --> B';
              return { session: { code, saved: code, path: null, ratio: 0.5, palette: 'Zonks', samples: true,
                dark: null, source: true, wrap: true, settings: { config: '{}', width: '', background: '',
                  pinnedAt: '', pinClock: false, embedFonts: false, fallbackFonts: false, fontAwesome: false },
              } satisfies Session, notice: null };
            }
            case 'engine_message': {
              const msg = args.message as ToWorker;
              if (msg.type === 'init') return { type: 'ready', version: { zonks: '0', mermaidSyntax: '12' },
                fonts: { source: 'bundled' }, themes: [], looks: [], native: true };
              if (msg.type === 'render') return { type: 'rendered', reqId: msg.reqId, detected: null, ms: 1,
                svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle r="2"/></svg>',
                warnings: msg.source.includes('C') ? [{ kind: 'k', message: 'fell back', location: { line: 1, column: 1 } }] : [] };
              break;
            }
            case 'plugin:event|listen': return 1;
            case 'plugin:event|unlisten':
            case 'plugin:window|set_title':
            case 'save_session': return;
          }
          throw new Error(`Unexpected desktop command ${command}`);
        },
      },
    });
  });
  await page.goto('/');
  await expect(page.locator('#diagram svg')).toBeVisible();
  await expect(page.locator('#warnings')).toBeHidden();
  await page.locator('.cm-content').click();
  await page.keyboard.press('End');
  await page.keyboard.insertText(' --> C');
  await expect(page.locator('#warning-message')).toHaveText('Line 1: fell back');
  await expect(page.locator('.cm-lintRange-warning')).toHaveCount(1);
  await expect(page.locator('#diagram svg')).toBeVisible();
  await page.keyboard.press('ControlOrMeta+z');
  await expect(page.locator('#warnings')).toBeHidden();
  await expect(page.locator('.cm-lintRange-warning')).toHaveCount(0);
});
