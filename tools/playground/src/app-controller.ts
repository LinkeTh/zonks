// Document operations and async work, independent of the rendered UI. React
// subscribes to immutable snapshots; CodeMirror and Preview own their DOM.
import { backend, parseConfig, type Failure, type SampleFamily, type Session, type Settings } from "./backend";
import type { RenderWarning } from "./engine/protocol";
import { host } from "./host";
import type { SourceEditor } from "./editor";
import { formatMermaid, whitespaceChanges } from "./format";
import type { Preview } from "./preview";

/** The footer's resting text, naming the Mermaid release zonks reproduces. */
export const idleStatus = (mermaidVersion: string | null) =>
  `Mermaid${mermaidVersion ? ` ${mermaidVersion}` : ""} · UTF-8 · Rendered by zonks (${host.renderer})`;
export const fileName = (path: string | null) => path?.split(/[\\/]/).pop() ?? null;

export interface AppState {
  session: Session;
  rendering: boolean;
  previewCurrent: boolean;
  hasDiagram: boolean;
  error: Failure | null;
  /** The fallbacks the engine took for the diagram shown (none after a failure). */
  warnings: RenderWarning[];
  /** What to do about the warnings, where the playground knows. */
  hint: string | null;
  /** The diagram type of the source last rendered, as Mermaid detects it. */
  diagram: string | null;
  exporting: "running" | null;
  /** A format is being checked against the engine. */
  formatting: boolean;
  status: string;
  canUndo: boolean;
  canRedo: boolean;
  searchOpen: boolean;
  cursor: { line: number; column: number };
  settingsOpen: boolean;
  /** The last render: the engine's time and the SVG's size (none for a failure). */
  metrics: { ms: number; bytes: number | null } | null;
}

export class AppController {
  private state: AppState;
  private readonly listeners = new Set<() => void>();
  private editor: SourceEditor | null = null;
  private preview: Preview | null = null;
  private renderRequest = 0;
  private documentId = 0;
  private fitNext = true;
  private replacing = false;
  private renderTimer: number | undefined;
  private sessionTimer: number | undefined;
  private statusTimer: number | undefined;
  private focusFrame: number | undefined;
  private sessionFailed = false;
  private readonly idleStatus: string;

  constructor(session: Session, readonly samples: SampleFamily[], notice: string | null, mermaidVersion: string | null = null) {
    this.idleStatus = idleStatus(mermaidVersion);
    this.state = {
      session, rendering: false, previewCurrent: false, hasDiagram: false,
      error: null, warnings: [], hint: null, diagram: null, exporting: null, formatting: false, status: notice ?? this.idleStatus,
      canUndo: false, canRedo: false, searchOpen: false, cursor: { line: 1, column: 1 },
      settingsOpen: false, metrics: null,
    };
  }

  getSnapshot = () => this.state;
  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };
  private update(patch: Partial<AppState>) {
    this.state = { ...this.state, ...patch };
    this.listeners.forEach((listener) => listener());
  }
  private updateSession(patch: Partial<Session>) {
    this.update({ session: { ...this.state.session, ...patch } });
    window.clearTimeout(this.sessionTimer);
    this.sessionTimer = window.setTimeout(() => this.saveSession(), 400);
  }

  attachEditor(editor: SourceEditor) {
    this.editor = editor;
    return () => { if (this.editor === editor) this.editor = null; };
  }
  attachPreview(preview: Preview) {
    this.preview = preview;
    return () => { if (this.preview === preview) this.preview = null; };
  }

  /** Each mount owns its timers and page event subscription, including HMR. */
  mount() {
    this.refresh();
    const unlisten = host.onClose(() => this.saveSession(true), () => this.dirty, (message) => this.setStatus(message));
    return () => {
      this.renderRequest++;
      window.clearTimeout(this.renderTimer);
      window.clearTimeout(this.sessionTimer);
      window.clearTimeout(this.statusTimer);
      if (this.focusFrame !== undefined) cancelAnimationFrame(this.focusFrame);
      unlisten();
    };
  }

  get dirty() { return this.state.session.code !== this.state.session.saved; }
  edit = (code: string) => {
    this.updateSession({ code });
    this.scheduleRender(0);
  };
  cursor = (line: number, column: number) => this.update({ cursor: { line, column } });
  editorState = (state: { canUndo: boolean; canRedo: boolean; searchOpen: boolean }) => {
    if (state.canUndo !== this.state.canUndo || state.canRedo !== this.state.canRedo || state.searchOpen !== this.state.searchOpen) this.update(state);
  };

  private scheduleRender(delay: number) {
    window.clearTimeout(this.renderTimer);
    // Invalidate on an edit, including the time before the debounce fires.
    const request = ++this.renderRequest;
    this.update({ previewCurrent: false, rendering: false });
    this.renderTimer = window.setTimeout(() => void this.render(request), delay);
  }
  refresh = () => this.scheduleRender(0);
  private async render(request: number) {
    const source = this.state.session.code;
    if (!source.trim()) {
      this.preview?.clear();
      this.editor?.showDiagnostics([]);
      this.update({ error: null, warnings: [], hint: null, diagram: null, hasDiagram: false, previewCurrent: true, rendering: false, metrics: null });
      return;
    }
    this.update({ rendering: true });
    let result;
    try { result = await backend.render(source, this.state.session); }
    catch (error) {
      const message = String(error);
      result = { svg: null, error: { message, details: [], report: message, location: null }, diagram: null };
    }
    if (request !== this.renderRequest || result.superseded) return;
    if (result.svg !== null) {
      this.preview?.show(result.svg, this.fitNext);
      this.fitNext = false;
      const warnings = result.warnings ?? [];
      this.editor?.showDiagnostics(warnings.flatMap(({ message, location }) =>
        location ? [{ message, ...location, severity: "warning" as const }] : []));
      this.update({
        rendering: false, previewCurrent: true, hasDiagram: this.preview?.hasDiagram ?? false, error: null, warnings,
        hint: result.hint ?? null, diagram: result.diagram,
        metrics: result.ms === undefined ? null : { ms: result.ms, bytes: new Blob([result.svg]).size },
      });
    } else {
      const error = result.error;
      this.editor?.showDiagnostics(error?.location ? [{ message: error.message, ...error.location, severity: "error" }] : []);
      this.update({
        rendering: false, previewCurrent: false, error, warnings: [], hint: null, diagram: result.diagram,
        metrics: result.ms === undefined ? null : { ms: result.ms, bytes: null },
      });
    }
  }

  private loadDocument(path: string | null, code: string) {
    this.documentId++;
    this.updateSession({ path, code, saved: code });
    this.editor?.load(code);
    this.update({ cursor: { line: 1, column: 1 }, canUndo: false, canRedo: false, searchOpen: false, error: null, warnings: [], hint: null });
    this.fitNext = true;
    this.refresh();
  }
  private async replaceDocument(action: () => void | Promise<void>) {
    if (this.replacing) return;
    this.replacing = true;
    try {
      if (this.dirty && !(await host.confirm("The document has unsaved changes. Discard them?"))) return;
      await action();
    } catch (error) { this.setStatus(String(error)); }
    finally { this.replacing = false; }
  }
  newDocument = () => this.replaceDocument(() => this.loadDocument(null, ""));
  loadSample = (source: string) => this.replaceDocument(() => this.loadDocument(null, source));
  openDocument = () => this.replaceDocument(async () => {
    const file = await host.openFile();
    if (!file) return;
    this.loadDocument(file.name, file.text);
    this.setStatus(`Opened ${file.name}`);
  });

  private saving = false;
  saveDocument = async (saveAs = false) => {
    if (this.saving) return;
    this.saving = true;
    const { code, path } = this.state.session;
    const document = this.documentId;
    try {
      const name = await host.saveFile(path, code, saveAs);
      if (name && document === this.documentId) {
        this.updateSession({ path: name, saved: code });
        this.setStatus(`Saved ${name}`);
      }
    } catch (error) { this.setStatus(String(error)); }
    finally { this.saving = false; }
  };

  exportDiagram = async (png: boolean) => {
    if (this.state.exporting || !this.state.session.code.trim()) return;
    const session = this.state.session;
    const { code, path: documentPath } = session;
    const base = (fileName(documentPath) ?? "diagram").replace(/\.(mmd|mermaid)$/i, "");
    this.update({ exporting: "running" });
    this.setStatus("Exporting…", true);
    try {
      // A transparent diagram is exported on what the preview shows behind it.
      const fill = getComputedStyle(document.getElementById("stage") ?? document.body).backgroundColor || "white";
      const saved = await backend.export(code, session, png, `${base}.${png ? "png" : "svg"}`, fill);
      this.setStatus(saved ? "Exported" : "Export cancelled");
    } catch (error) { this.setStatus(String(error)); }
    finally { this.update({ exporting: null }); }
  };

  setStatus = (status: string, sticky = false) => {
    window.clearTimeout(this.statusTimer);
    this.update({ status });
    if (!sticky) this.statusTimer = window.setTimeout(() => this.update({ status: this.idleStatus }), 6000);
  };
  saveSession(flush = false): boolean | Promise<boolean> {
    window.clearTimeout(this.sessionTimer);
    const failed = (error: unknown) => {
      if (!this.sessionFailed) this.setStatus(`The session could not be saved: ${String(error)}`);
      this.sessionFailed = true;
      return false;
    };
    const saved = () => { this.sessionFailed = false; return true; };
    try {
      const snapshot = this.state.session;
      const write = host.saveSession(snapshot);
      if (!write) return saved();
      return write.then(() => flush && this.state.session !== snapshot ? this.saveSession(true) : saved(), failed);
    } catch (error) { return failed(error); }
  }

  /** Changes render settings and renders again. */
  setSettings = (patch: Partial<Settings>) => {
    this.updateSession({ settings: { ...this.state.session.settings, ...patch } });
    this.scheduleRender(0);
  };

  toggleSettings = () => this.update({ settingsOpen: !this.state.settingsOpen });
  toggleSource = () => this.updateSession({ source: !this.state.session.source });
  toggleSamples = () => this.updateSession({ samples: !this.state.session.samples });
  toggleWrap = () => {
    const wrap = !this.state.session.wrap;
    this.updateSession({ wrap });
    this.editor?.setWrap(wrap);
  };
  /** Day and night: the preview follows (theme and background, unless set). */
  toggleDark = () => {
    this.updateSession({ dark: !(this.state.session.dark ?? true) });
    this.scheduleRender(0);
  };
  setPalette = (palette: string) => {
    if (palette === this.state.session.palette) return;
    this.updateSession({ palette });
    const config = parseConfig(this.state.session.settings.config);
    if (config.ok && !("theme" in config.value)) this.refresh();
  };
  setRatio = (ratio: number) => {
    if (!this.state.session.source || !Number.isFinite(ratio)) return;
    const next = Math.min(0.85, Math.max(0.15, ratio));
    if (Math.abs(next - this.state.session.ratio) > 0.00001) this.updateSession({ ratio: next });
  };
  undo = () => this.editor?.undo();
  redo = () => this.editor?.redo();
  private revealSource(action: () => void) {
    if (this.focusFrame !== undefined) cancelAnimationFrame(this.focusFrame);
    if (this.state.session.source) action();
    else {
      this.updateSession({ source: true });
      this.focusFrame = requestAnimationFrame(action);
    }
  }
  find = () => this.revealSource(() => { this.editor?.toggleSearch(); });
  /** Re-indents the source (`formatMermaid`), applied only if the engine
   * renders the formatted source to the identical SVG. */
  format = async () => {
    if (this.state.formatting || !this.editor) return;
    const before = this.editor.text;
    if (!before.trim()) return this.setStatus("Nothing to format");
    const after = formatMermaid(before);
    if (after === before) return this.setStatus("Already formatted");
    // The preview of this very source failed (or crashed the engine): say so
    // without rendering it again.
    const failed = this.state.previewCurrent ? this.state.error : null;
    if (failed) {
      return this.setStatus(failed.message.startsWith("The engine crashed")
        ? `Not formatted: ${failed.message}` : `Not formatted: the diagram has errors (${failed.message})`);
    }
    const changes = whitespaceChanges(before, after);
    if (!changes) return this.setStatus("Not formatted: the formatter changed more than whitespace");
    const session = this.state.session;
    this.update({ formatting: true });
    this.setStatus("Formatting…", true);
    try {
      const check = await backend.sameDiagram(before, after, session);
      if (check.kind === "failed") {
        // A crash says so itself ("The engine crashed: …").
        const crashed = check.message.startsWith("The engine crashed");
        if (check.source === "before") {
          return this.setStatus(crashed ? `Not formatted: ${check.message}` : `Not formatted: the diagram has errors (${check.message})`);
        }
        return this.setStatus(`Not formatted: the formatted source does not render (${check.message})`);
      }
      if (check.kind === "differs") return this.setStatus("Not formatted: the formatted source renders differently");
      if (!this.editor?.applyChanges(before, changes)) return this.setStatus("Not formatted: the source changed meanwhile");
      this.setStatus("Formatted");
    } catch (error) {
      this.setStatus(`Not formatted: ${String(error)}`);
    } finally {
      this.update({ formatting: false });
    }
  };
  goToError = () => {
    const location = this.state.error?.location;
    if (!location) return;
    this.revealSource(() => this.editor?.goTo(location.line, location.column));
  };
  zoomIn = () => this.preview?.zoomBy(1.25);
  zoomOut = () => this.preview?.zoomBy(1 / 1.25);
  fit = () => this.preview?.fit();
}
