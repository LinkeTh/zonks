export * from './zonks_wasm.js';

export interface InitOptions {
  /** Also pass the Noto fallbacks after the Liberation set (default false). */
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
 * (about 11 MiB each, 16 MiB with fallbackFonts): recover sparingly, restart the process after repeated
 * panics. */
export function createInstance(options?: InitOptions): Promise<Instance>;
