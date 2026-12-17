// The web entry of @zonks/wasm (`cargo xtask wasm build` copies it into the
// package): the glue's API and its `init`, plus `loadFonts`.
export * from './zonks_wasm.js';
export { default } from './zonks_wasm.js';
export { loadFonts } from './fonts.js';
