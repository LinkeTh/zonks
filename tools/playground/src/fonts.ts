// The faces the engine measures with, for the page that draws its SVG
// (ported from Mermaider's src/fonts.rs).
//
// The engine lays text out with the Liberation faces it is given, resolving
// CSS family names as its reference environment does: Arial, Helvetica,
// Courier and Times (with their longer spellings) are metric-compatible
// aliases of Liberation Sans, Mono and Serif, and families it lacks are
// skipped. The browser resolves the same names against the system's fonts,
// so labels could come out wider or narrower than the boxes the engine sized.
// Registering the package's faces under those names makes the page draw what
// was measured. Mermaid's themes name `"trebuchet ms", verdana, arial` first:
// the engine skips the first two and lands on Arial (Liberation Sans), so
// they map to Liberation Sans as well. Generic families (`sans-serif`) cannot
// be redefined by a page and still follow the system.

import manifest from "zonks-fonts/fonts.json";

/** The package's font files by file name (`cargo xtask wasm build`). */
export const FONT_URLS: Record<string, string> = Object.fromEntries(
  Object.entries(
    import.meta.glob<string>("zonks-fonts/*.{ttf,otf}", { query: "?url", import: "default", eager: true }),
  ).map(([path, url]) => [path.slice(path.lastIndexOf("/") + 1), url]),
);

export interface FontEntry {
  file: string;
  family: string;
  weight: number;
  style: "normal" | "italic";
  /** A Noto fallback (after the Liberation set). */
  fallback: boolean;
}

/** The files in the order the engine falls back through them. */
export const FONTS = manifest as FontEntry[];

/** CSS family names that resolve to each family. */
const NAMES: Record<string, string[]> = {
  "Liberation Sans": ["Liberation Sans", "Arial", "Helvetica", "Trebuchet MS", "Verdana"],
  "Liberation Serif": ["Liberation Serif", "Times", "Times New Roman"],
  "Liberation Mono": ["Liberation Mono", "Courier", "Courier New"],
};

/** Fetches a package font file (cached by the browser after the first time). */
export async function fontBytes(file: string): Promise<ArrayBuffer> {
  const url = FONT_URLS[file];
  if (!url) throw new Error(`font ${file} is missing from the package`);
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  return response.arrayBuffer();
}

/** Registers every face under the names that resolve to its family. */
export async function registerDiagramFonts() {
  await Promise.all(
    // The fallbacks are named by no SVG `font-family`; the page's own
    // fallback draws those characters unless the fonts are embedded.
    FONTS.filter((font) => !font.fallback).map(async (font) => {
      const bytes = await fontBytes(font.file);
      for (const name of NAMES[font.family] ?? [font.family]) {
        const face = new FontFace(name, bytes, { weight: String(font.weight), style: font.style });
        document.fonts.add(await face.load());
      }
    }),
  );
}
