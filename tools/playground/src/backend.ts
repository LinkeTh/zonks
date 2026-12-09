import {LIFTED} from './components/settings';
import { host } from "./host";
import faBrands from "@iconify-json/fa7-brands/icons.json?url";
import faRegular from "@iconify-json/fa7-regular/icons.json?url";
import faSolid from "@iconify-json/fa7-solid/icons.json?url";
import { RenderClient, type EngineState, type IconPackResult } from "./engine/client";
import type { ErrorDetail, RenderOptions, RenderWarning } from "./engine/protocol";
import { SAMPLES } from "./samples";
import { rendererTheme, ZONKS } from "./theme";

export interface Location {
  line: number;
  column: number;
}

export interface Failure {
  /** The cause alone. */
  message: string;
  /** Where and in which context it failed ("Node A", "Stage: …"). */
  details: string[];
  /** Everything the renderer reported, for copying. */
  report: string;
  location: Location | null;
}

export interface Preview {
  svg: string | null;
  error: Failure | null;
  /** The diagram type Mermaid's detectors see, as a display name. */
  diagram: string | null;
  /** A newer request replaced this one before it was rendered. */
  superseded?: boolean;
  /** How long the engine took (rendered or failed). */
  ms?: number;
  /** Fallbacks the engine took for a rendered diagram. */
  warnings?: RenderWarning[];
}

/** Render settings beyond the source (the settings drawer). */
export interface Settings {
  /** Mermaid site configuration, as JSON text. */
  config: string;
  /** Explicit canvas colour. Empty lets the renderer resolve the canvas. */
  background: string;
  /** Layout width for gantt and C4, in pixels; empty for the family's default. */
  width: string;
  /** Renders at `pinnedAt` instead of the browser's clock. */
  pinClock: boolean;
  pinnedAt: string;
  /** Embeds the fonts in previews too (exports always embed them). */
  embedFonts: boolean;
  /** Passes the Noto fallbacks (math, symbols, emoji, a CJK subset) to the
   * engine after the Liberation set. */
  fallbackFonts: boolean;
  /** Registers Font Awesome Free's Iconify packs (`fa7-solid`,
   * `fa7-regular`, `fa7-brands`) for `fa:`, `fas:`, `far:` and `fab:` icons. */
  fontAwesome: boolean;
}

export interface Session {
  code: string;
  /** The document's file name (browsers give no path). */
  path: string | null;
  saved: string;
  ratio: number;
  dark: boolean | null;
  palette: string;
  samples: boolean;
  source: boolean;
  /** The editor wraps long lines. */
  wrap: boolean;
  settings: Settings;
}

export interface Sample {
  title: string;
  source: string;
}

export interface SampleFamily {
  name: string;
  samples: Sample[];
}

export const DEFAULT_SOURCE =
  "flowchart LR\n    A[Write Mermaid code] --> B{Valid?}\n    B -- yes --> C[See the diagram]\n    B -- no --> D[Read the error]\n    D --> A\n    C --> E[Export as PNG]\n";

/** Initial date for the playground's pinned clock. */
export const DEFAULT_PINNED_DATE = "2026-01-01T00:00:00Z";

export const DEFAULT_SETTINGS: Settings = {
  config: JSON.stringify(LIFTED, null, 2),
  background: "",
  width: "",
  pinClock: false,
  pinnedAt: DEFAULT_PINNED_DATE,
  embedFonts: false,
  fallbackFonts: true,
  fontAwesome: true,
};

export const DEFAULT_SESSION: Session = {
  code: DEFAULT_SOURCE,
  path: null,
  saved: DEFAULT_SOURCE,
  ratio: 0.5,
  dark: null,
  palette: ZONKS,
  samples: false,
  source: true,
  wrap: true,
  settings: DEFAULT_SETTINGS,
};

/** The parsed configuration, or why it is not a JSON object. */
export function parseConfig(text: string): { ok: true; value: Record<string, unknown> } | { ok: false; message: string } {
  try {
    const value: unknown = JSON.parse(text.trim() || "{}");
    if (value === null || typeof value !== "object" || Array.isArray(value)) {
      return { ok: false, message: "the configuration is a JSON object" };
    }
    return { ok: true, value: value as Record<string, unknown> };
  } catch (error) {
    return { ok: false, message: (error as Error).message };
  }
}

type RenderSession = Pick<Session, "palette" | "dark" | "settings">;

/** Shared by preview, export and the formatter's render comparison. */
function options({ settings, palette, dark }: RenderSession, embedFonts: boolean): RenderOptions | Failure {
  const config = parseConfig(settings.config);
  if (!config.ok) return failure(`Configuration: ${config.message}`);
  const width = Number(settings.width);
  return {
    id: "my-svg",
    config: { theme: rendererTheme(palette, dark ?? true), ...config.value },
    background: settings.background.trim() || undefined,
    width: settings.width.trim() && Number.isFinite(width) ? width : undefined,
    nowUnixMs: settings.pinClock ? Date.parse(settings.pinnedAt) : undefined,
    embedFonts,
  };
}

const failure = (message: string): Failure => ({ message, details: [], report: message, location: null });

/** The engine's error with its sites and context as separate details. */
function fromError(error: ErrorDetail, settings: Settings): Failure {
  const details: string[] = [];
  if (!settings.fallbackFonts && error.message.startsWith("no supplied font has a glyph")) {
    details.push("Settings → Fallback fonts (Noto) may cover it");
  }
  if (/needs a registered icon pack: .*fa7-/.test(error.message)) {
    details.push(settings.fontAwesome
      ? `Font Awesome Free icons are not registered${fontAwesomeError ? ` (${fontAwesomeError})` : ""}; the next render tries again`
      : "Settings → Font Awesome Free icons");
  }
  if (error.node) details.push(`Node ${error.node}`);
  if (error.edge) details.push(`Edge ${error.edge.from} → ${error.edge.to}`);
  if (error.subgraph) details.push(`Subgraph ${error.subgraph}`);
  if (error.config) details.push(`Setting ${error.config}`);
  if (error.stage) details.push(`Stage: ${error.stage}`);
  return { message: error.message, details, report: error.display, location: error.location };
}

const NAMES: Record<string, string> = {
  "flowchart-v2": "Flowchart", "flowchart-elk": "Flowchart", sequence: "Sequence diagram",
  classDiagram: "Class diagram", stateDiagram: "State diagram", er: "Entity relationship diagram",
  journey: "User journey", gantt: "Gantt chart", pie: "Pie chart", quadrantChart: "Quadrant chart",
  requirement: "Requirement diagram", gitGraph: "Git graph", c4: "C4 diagram", mindmap: "Mindmap",
  timeline: "Timeline", zenuml: "ZenUML", sankey: "Sankey diagram", xychart: "XY chart",
  block: "Block diagram", packet: "Packet diagram", kanban: "Kanban", architecture: "Architecture diagram",
  radar: "Radar chart", treemap: "Treemap", venn: "Venn diagram", ishikawa: "Ishikawa diagram",
  cynefin: "Cynefin framework", wardley: "Wardley map", treeView: "Tree view", eventmodeling: "Event model",
  swimlane: "Swimlane diagram", usecase: "Use case diagram", agentflow: "Agent flow", info: "Info",
  railroad: "Railroad diagram", railroadEbnf: "Railroad diagram", railroadAbnf: "Railroad diagram",
  railroadPeg: "Railroad diagram",
};

/** The diagram type Mermaid's detectors see, as a display name. */
function describe(family: string | undefined): string | null {
  if (!family || family === "error") return null;
  return NAMES[family] ?? family;
}

// The engine: one Worker for the page. Its state is observable for the
// footer; `ready` resolves on its first start.
type EngineListener = (state: EngineState) => void;
let engineState: EngineState = { status: "loading" };
const engineListeners = new Set<EngineListener>();
let resolveReady: (state: Extract<EngineState, { status: "ready" }>) => void;
let rejectReady: (error: Error) => void;
const ready = new Promise<Extract<EngineState, { status: "ready" }>>((resolve, reject) => {
  resolveReady = resolve;
  rejectReady = reject;
});
let engine: RenderClient | null = null;
/** The engine, started by `backend.start` (with the session's fonts). */
function client(): RenderClient {
  if (!engine) throw new Error("the engine was not started");
  return engine;
}
function start(fallbackFonts: boolean) {
  engine ??= new RenderClient({
    state(state) {
      engineState = state;
      if (state.status === "ready") resolveReady(state);
      if (state.status === "failed") rejectReady(new Error(state.message));
      engineListeners.forEach((listener) => listener(state));
    },
  }, { fallbackFonts });
}

/** The legacy day canvas is white when the renderer leaves it unpainted.
 * Resolve this after rendering: the document can select a native canvas in
 * frontmatter or an init directive. Only touch the generated SVG's root tag. */
function dayCanvas(svg: string): string {
  return svg.replace(/<svg\b[^>]*>/, (tag) => {
    if (!tag.includes(' style="')) return tag.replace("<svg", '<svg style="background-color: white;"');
    return tag.replace(/ style="([^"]*)"/, (attribute, style: string) =>
      /(?:^|;)\s*background(?:-color)?\s*:/.test(style) ? attribute : ` style="background-color: white; ${style}"`);
  });
}

/** A preview (a newer one replaces it while it waits), an export (queued,
 * never replaced; fonts embedded) or a check (queued, as the preview embeds). */
type Mode = "preview" | "export" | "check";

async function render(source: string, session: RenderSession, mode: Mode, signal?: AbortSignal): Promise<Preview> {
  const { settings } = session;
  const exported = mode !== "preview";
  const request = options(session, mode === "export" || settings.embedFonts);
  if (!("id" in request)) return { svg: null, error: request, diagram: null };
  const turn = turns.then(async () => {
    client().setFallbackFonts(settings.fallbackFonts);
    await syncFontAwesome(settings.fontAwesome);
    return { pending: client().render(source, request, exported, signal) };
  });
  // An export or formatting check keeps its font set and registered packs
  // until rendering finishes. Preview handoffs can still supersede each other.
  turns = turn.then(({ pending }) => exported ? pending : undefined).catch(() => {});
  const result = await (await turn).pending;
  switch (result.kind) {
    case "rendered": {
      const svg = session.dark === false && !request.background ? dayCanvas(result.svg) : result.svg;
      return { svg, error: null, diagram: describe(result.detected?.family), ms: result.ms, warnings: result.warnings };
    }
    case "failed":
      return { svg: null, error: fromError(result.error, settings), diagram: describe(result.detected?.family), ms: result.ms };
    case "crashed":
      return {
        svg: null,
        error: {
          ...failure(`The engine crashed: ${result.message}`),
          details: ["The engine was restarted; this source is not rendered again until it changes"],
        },
        diagram: null,
      };
    case "timedOut":
      return { svg: null, error: failure("Renderer deadline exceeded"), diagram: null };
    case "superseded":
      return { svg: null, error: null, diagram: null, superseded: true };
  }
}

/** Font Awesome Free 7's Iconify packs (CC BY 4.0), under the names the
 * engine looks the `fa`, `far` and `fab` styles up by. */
const FONT_AWESOME: [string, string][] = [["fa7-solid", faSolid], ["fa7-regular", faRegular], ["fa7-brands", faBrands]];
const FONT_AWESOME_NAMES = new Set(FONT_AWESOME.map(([name]) => name));
/** The packs' Iconify texts, downloaded once (again after a failure). */
let fontAwesomeTexts: Promise<string[]> | null = null;
/** Whether the client has (or is about to have) the packs registered. */
let fontAwesomeRegistered = false;
/** Why the last download or registration failed, until one succeeds. */
let fontAwesomeError: string | null = null;
/** Bumped by every registration or removal: a late outcome of an earlier
 * one (an add the client overtook with a removal) changes nothing. */
let fontAwesomeEpoch = 0;
/** How long the packs' download may take before it counts as failed. */
const FONT_AWESOME_TIMEOUT_MS = 30_000;

/** Registers or removes the Font Awesome packs to match `on` (the client
 * queues renders behind pack operations). Called only in render order
 * (`turns`), so pack changes reach the client in the order they were asked
 * for. A failed download or registration is reported with the icon errors
 * it causes (`fromError`) and tried again on the next render; diagrams
 * without Font Awesome icons render regardless. */
async function syncFontAwesome(on: boolean) {
  if (on && !fontAwesomeRegistered) {
    fontAwesomeTexts ??= Promise.all(FONT_AWESOME.map(async ([, url]) => {
      const response = await fetch(url, { signal: AbortSignal.timeout(FONT_AWESOME_TIMEOUT_MS) });
      if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
      return response.text();
    }));
    let texts: string[];
    try {
      texts = await fontAwesomeTexts;
    } catch (error) {
      fontAwesomeTexts = null;
      fontAwesomeError = `the download failed: ${String(error)}`;
      return;
    }
    const epoch = ++fontAwesomeEpoch;
    fontAwesomeRegistered = true;
    fontAwesomeError = null;
    texts.forEach((text, i) => {
      const [name] = FONT_AWESOME[i]!;
      void client().addIconPack(name, text).then((added) => {
        if (added.ok || epoch !== fontAwesomeEpoch) return;
        // Registered again on the next render.
        fontAwesomeRegistered = false;
        fontAwesomeError = added.message;
      });
    });
  } else if (!on && fontAwesomeRegistered) {
    fontAwesomeEpoch++;
    fontAwesomeRegistered = false;
    FONT_AWESOME.forEach(([name]) => client().removeIconPack(name));
  }
}

/** Each render's preparation and its hand-off to the client, one after the
 * other, so a render never overtakes a newer one. */
let turns: Promise<unknown> = Promise.resolve();

export const backend = {
  render: (source: string, session: RenderSession) => render(source, session, "preview"),
  /** Whether `after` renders the identical SVG to `before` with these
   * settings: queued renders (never replaced), both at one clock, `after`
   * only once `before` rendered. A failure names the source that failed. */
  async sameDiagram(before: string, after: string, session: RenderSession): Promise<
    { kind: "same" } | { kind: "differs" } | { kind: "failed"; source: "before" | "after"; message: string }
  > {
    const { settings } = session;
    const pinned = settings.pinClock ? session : { ...session, settings: { ...settings, pinClock: true, pinnedAt: new Date().toISOString() } };
    const a = await render(before, pinned, "check");
    if (a.svg === null) return { kind: "failed", source: "before", message: a.error?.message ?? "it did not render" };
    const b = await render(after, pinned, "check");
    if (b.svg === null) return { kind: "failed", source: "after", message: b.error?.message ?? "it did not render" };
    return a.svg === b.svg ? { kind: "same" } : { kind: "differs" };
  },
  /** Exports what the preview shows, with the fonts embedded so the file
   * shows the text as measured anywhere; a PNG at 2× (within the limits) on
   * `fill` (what is behind a transparent diagram). */
  async export(source: string, session: RenderSession, asPng: boolean, name: string, fill: string) {
    return host.exportFile(asPng, name, fill, async (signal) => {
      const result = await render(source, session, "export", signal);
      if (result.svg === null) throw new Error(result.error?.report ?? "Export cancelled");
      return result.svg;
    });
  },
  samples: () => SAMPLES,
  /** Starts the engine (once), with or without the Noto fallbacks. */
  start,
  ready: () => ready,
  engine: () => engineState,
  onEngine(listener: EngineListener) {
    engineListeners.add(listener);
    return () => { engineListeners.delete(listener); };
  },
  addIconPack(name: string, iconify: string): Promise<IconPackResult> {
    const added = turns.then(() => client().addIconPack(name, iconify));
    turns = added.catch(() => {});
    return added;
  },
  removeIconPack(name: string) {
    // Removing an uploaded pack of a Font Awesome name removes the built-in
    // one too: the next render registers it again (if the setting is on).
    turns = turns.then(() => {
      if (FONT_AWESOME_NAMES.has(name)) {
        fontAwesomeEpoch++;
        fontAwesomeRegistered = false;
      }
      client().removeIconPack(name);
    });
  },
};
