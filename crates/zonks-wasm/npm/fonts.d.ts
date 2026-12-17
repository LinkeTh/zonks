/** Reads one file of the package's `fonts/` by its name in `fonts.json`. */
export type FontReader = (
  file: string,
) => Response | ArrayBuffer | ArrayBufferView | Promise<Response | ArrayBuffer | ArrayBufferView>;

export interface LoadFontsOptions {
  /** Also load the Noto fallbacks after the default set (default true, as
   * the library's default `fallback-fonts` feature). */
  fallback?: boolean;
  /** Where the fonts are: a directory URL (relative to `location` where
   * there is one; in Node also a directory path), or a reader for each file.
   * Default: the package's `fonts/` beside this module, which a bundler
   * that moves the module loses. */
  from?: string | URL | FontReader;
}

/** The package's fonts in the order `setFonts` takes them: the default Noto
 * set, then the Noto fallbacks. Throws on a missing file. */
export function loadFonts(options?: LoadFontsOptions): Promise<Uint8Array[]>;
