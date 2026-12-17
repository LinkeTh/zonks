// Messages between the page and the render Worker.

/** The engine's error object (`zonks_wasm::api`). */
export interface ErrorDetail {
  category: string;
  message: string;
  display: string;
  location: { line: number; column: number } | null;
  node: string | null;
  edge: { id: string; from: string; to: string } | null;
  subgraph: string | null;
  config: string | null;
  stage: string | null;
  diagram: string | null;
  configured: string[];
}

/** A fallback the engine took for input it accepted (`Renderer.lastRenderWarnings`). */
export interface RenderWarning {
  kind: string;
  message: string;
  location: { line: number; column: number } | null;
}

export interface Detected {
  keyword: string;
  family: string;
}

export interface Version {
  zonks: string;
  mermaidSyntax: string;
  bundledFonts: boolean;
  fallbackFonts: boolean;
  /** The former name of `fallbackFonts`. */
  noto: boolean;
}

/** Where the engine's fonts came from: compiled in, or files passed in. */
export type Fonts =
  | { source: 'bundled' }
  /** Files passed in (`setFonts`); `fallback`: with the Noto fallbacks. */
  | { source: 'files'; files: number; bytes: number; ms: number; fallback: boolean };

/** What the page sets per render (the icon packs are registered with the
 * Worker's `Renderer` once, not sent with renders). */
export interface RenderOptions {
  id: string;
  config: Record<string, unknown>;
  background?: string;
  width?: number;
  nowUnixMs?: number;
  embedFonts: boolean;
}

export type ToWorker =
  /** The first message: starts the engine, with or without the Noto fallbacks. */
  | { type: 'init'; fallbackFonts: boolean }
  | { type: 'render'; reqId: number; source: string; options: RenderOptions }
  | { type: 'iconPack'; reqId: number; name: string; iconify: string }
  | { type: 'removeIconPack'; reqId: number; name: string };

/** `themes` and `looks`: the names the engine's `config.theme` and `config.look` accept. */
export type ReadyInfo = { version: Version; fonts: Fonts; themes: string[]; looks: string[] } & (
  | { native: true }
  | { native?: false; wasmBytes: number; fetchMs: number; compileMs: number }
);

export type FromWorker =
  | ({ type: 'ready' } & ReadyInfo)
  | { type: 'initError'; message: string }
  | { type: 'rendered'; reqId: number; ms: number; detected: Detected | null; svg: string; warnings: RenderWarning[] }
  | { type: 'failed'; reqId: number; ms: number; detected: Detected | null; error: ErrorDetail }
  | { type: 'iconPackAdded'; reqId: number; name: string; icons: number }
  | { type: 'iconPackFailed'; reqId: number; name: string; error: ErrorDetail }
  | { type: 'iconPackRemoved'; reqId: number; name: string }
  | { type: 'timedOut'; reqId: number }
  /** The renderer stopped unexpectedly and must be replaced. */
  | { type: 'crashed'; reqId: number; message: string };
