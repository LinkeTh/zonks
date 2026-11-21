import { defineConfig } from '@playwright/test';

const desktop = Boolean(process.env.PLAYGROUND_DESKTOP);
const PORT = desktop ? 4181 : 4179;
// `PLAYGROUND_DIST=1`: the production build (`vite build` + `vite preview`)
// instead of the dev server.
const dist = Boolean(process.env.PLAYGROUND_DIST);

export default defineConfig({
  testDir: 'tests',
  testMatch: desktop ? '**/desktop.spec.ts' : '**/smoke.spec.ts',
  timeout: 60_000,
  use: { baseURL: `http://localhost:${PORT}`, browserName: 'chromium', viewport: { width: 1600, height: 1000 } },
  webServer: {
    command: desktop
      ? `bunx vite preview --mode desktop --port ${PORT} --strictPort`
      : dist
      ? `bunx vite build && bunx vite preview --port ${PORT} --strictPort`
      : `bunx vite --port ${PORT} --strictPort`,
    url: `http://localhost:${PORT}`,
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
