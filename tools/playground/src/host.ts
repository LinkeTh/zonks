import { DEFAULT_SESSION, DEFAULT_SETTINGS, type Session } from "./backend";
import type { EditorHost } from "./host-types";

const SESSION_KEY = "zonks-playground:session";

/** Session fields that may be `null`, and their type otherwise. */
const NULLABLE: Record<string, "string" | "boolean"> = { path: "string", dark: "boolean" };

/** The most pixels per side and in all of a PNG export (as Mermaider). */
const PNG_SIDE = 8192;
const PNG_PIXELS = 16_000_000;

/** Draws `svg` on a canvas filled with `fill`, at 2× or as large as the
 * limits allow: a PNG. */
async function png(svg: string, fill: string): Promise<Blob> {
  // The engine sizes its SVG to the container (`width="100%"`); an image
  // needs the drawing's own size, its viewBox.
  const doc = new DOMParser().parseFromString(svg, "image/svg+xml");
  const root = doc.documentElement;
  const box = root.getAttribute("viewBox")?.trim().split(/[\s,]+/).map(Number);
  if (!box || box.length !== 4 || !(box[2] > 0) || !(box[3] > 0)) throw new Error("PNG export: the SVG has no viewBox");
  const [, , width, height] = box;
  root.setAttribute("width", String(width));
  root.setAttribute("height", String(height));
  root.style.removeProperty("max-width");
  const scale = Math.min(2, PNG_SIDE / width, PNG_SIDE / height, Math.sqrt(PNG_PIXELS / (width * height)));
  const url = URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(doc)], { type: "image/svg+xml" }));
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.floor(width * scale));
    canvas.height = Math.max(1, Math.floor(height * scale));
    const context = canvas.getContext("2d");
    if (!context) throw new Error("PNG export: no 2D canvas");
    context.fillStyle = fill;
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    return await new Promise((resolve, reject) =>
      canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error("PNG export failed"))), "image/png"));
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** Offers `blob` as a download named `name`. */
function download(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export const host: EditorHost = {
  renderer: "WebAssembly",
  title: "zonks Playground",
  setTitle(title) { document.title = title; },
  confirm: (message) => window.confirm(message),
  onClose(flush, dirty) {
    const close = (event: BeforeUnloadEvent) => {
      if (!flush() && dirty()) event.preventDefault();
    };
    window.addEventListener("beforeunload", close);
    return () => window.removeEventListener("beforeunload", close);
  },
  async exportFile(asPng, name, fill, render) {
    const svg = await render();
    download(asPng ? await png(svg, fill) : new Blob([svg], { type: "image/svg+xml" }), name);
    return true;
  },
  /** A Mermaid file the user picks; `null` when they cancel. */
  openFile(): Promise<{ name: string; text: string } | null> {
    return new Promise((resolve, reject) => {
      const input = document.createElement("input");
      input.type = "file";
      input.accept = ".mmd,.mermaid,text/plain";
      let chosen = false;
      input.addEventListener("change", () => {
        chosen = true;
        const file = input.files?.[0];
        if (!file) return resolve(null);
        file.text().then((text) => resolve({ name: file.name, text }), reject);
      });
      input.addEventListener("cancel", () => resolve(null));
      // Browsers without the `cancel` event: the page gets the focus back
      // when the dialog closes, before any `change`.
      window.addEventListener("focus", () => setTimeout(() => { if (!chosen) resolve(null); }, 1000), { once: true });
      input.click();
    });
  },
  async saveFile(path, contents, saveAs) {
    const name = saveAs || !path ? window.prompt("Save as", path ?? "diagram.mmd")?.trim() : path;
    if (!name) return null;
    download(new Blob([contents], { type: "text/plain" }), name);
    return name;
  },
  /** The stored session, each field checked (an invalid one falls back to
   * its default and is reported). */
  loadSession(): { session: Session; notice: string | null } {
    let stored: unknown;
    try {
      const raw = localStorage.getItem(SESSION_KEY);
      stored = raw === null ? null : JSON.parse(raw);
    } catch (error) {
      return { session: DEFAULT_SESSION, notice: `The last session could not be restored: ${String(error)}` };
    }
    if (stored === null) return { session: DEFAULT_SESSION, notice: null };
    const invalid: string[] = [];
    const take = <T>(from: unknown, defaults: T, prefix = ""): T => {
      const out = { ...defaults } as Record<string, unknown>;
      const source = typeof from === "object" && from !== null ? (from as Record<string, unknown>) : {};
      for (const [key, fallback] of Object.entries(defaults as Record<string, unknown>)) {
        const value = source[key];
        if (value === undefined || key === "settings") continue;
        const ok = key in NULLABLE ? value === null || typeof value === NULLABLE[key] : typeof value === typeof fallback;
        if (ok) out[key] = value;
        else invalid.push(prefix + key);
      }
      return out as T;
    };
    const session = take(stored, DEFAULT_SESSION);
    session.settings = take((stored as { settings?: unknown }).settings, DEFAULT_SETTINGS, "settings.");
    return {
      session,
      notice: invalid.length ? `The last session had invalid fields (${invalid.join(", ")}); they were reset` : null,
    };
  },
  saveSession(session: Session) {
    localStorage.setItem(SESSION_KEY, JSON.stringify(session));
  },
};
