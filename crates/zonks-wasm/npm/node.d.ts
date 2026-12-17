export * from './zonks_wasm.js';
export { loadFonts, type FontReader, type LoadFontsOptions } from './fonts.js';

export interface InitOptions {
  /** Also pass the Noto fallbacks after the default set (default true, as
   * the library's default `fallback-fonts` feature). */
  fallbackFonts?: boolean;
}

export interface Instance {
  /** The glue's API, bound to this instance. */
  api: typeof import('./zonks_wasm.js');
  /** The font files passed to the free `setFonts`, for `Renderer.setFonts`. */
  fonts: Uint8Array[];
}

/** Initialises the instance behind this module's exports and sets its fonts
 * (again on later calls; the instance stays the same). */
export default function init(options?: InitOptions): Promise<Instance>;

/** A new instance with its own memory, e.g. after a panic trapped the last
 * one (a trapped instance cannot be initialised again). Node's module cache
 * keeps every instance, with its memory and fonts, until the process exits
 * (about 16 MiB each, 11 MiB with `fallbackFonts: false`): recover sparingly, restart the process after repeated
 * panics. */
export function createInstance(options?: InitOptions): Promise<Instance>;
