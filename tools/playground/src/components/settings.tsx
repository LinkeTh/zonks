// The settings panel: render settings beyond the source (the theme as a
// configuration key, the raw configuration, background, layout width,
// clock, font embedding), Iconify icon packs and the
// engine's build and load figures.
import { useEffect, useState } from "react";
import { X } from "lucide-react";
import type { AppController, AppState } from "../app-controller";
import { backend, DEFAULT_PINNED_DATE, parseConfig } from "../backend";
import type { EngineState } from "../engine/client";
import { engineText } from "../metrics";
import { PALETTE_LABELS, rendererTheme } from "../theme";
import { ToolButton } from "./controls";

/** Labels for the native palettes' themes; other themes show their names. */
const THEME_LABELS: Record<string, string> = Object.fromEntries(Object.entries(PALETTE_LABELS).flatMap(([family, label]) => [
  [rendererTheme(family, false), label + " Light"],
  [rendererTheme(family, true), label + " Dark"],
]));
const capitalized = (name: string) => name.charAt(0).toUpperCase() + name.slice(1);
/** Automatic leaves the saved configuration free of an explicit theme. */
const AUTO = "";
/** Raised Mermaid limits for large diagrams;
 * only the site configuration can set them (not front matter). The engine's
 * own 1 MiB source limit stays. */
export const LIFTED = { maxTextSize: 100_000_000, maxEdges: 1_000_000 };

export function SettingsPanel({ app, state }: { app: AppController; state: AppState }) {
  const settings = state.session.settings;
  const config = parseConfig(settings.config);
  const [engine, setEngine] = useState<EngineState>(backend.engine());
  const [packs, setPacks] = useState<{ name: string; icons: number }[]>([]);
  const [packError, setPackError] = useState<string | null>(null);
  useEffect(() => backend.onEngine(setEngine), []);

  const theme = config.ok && typeof config.value.theme === "string" ? config.value.theme : AUTO;
  const look = config.ok && typeof config.value.look === "string" ? config.value.look : AUTO;
  const containerColors = config.ok && config.value.containerColors === true;
  // The engine reports what `theme` and `look` accept once it is ready.
  const themes = engine.status === "ready" ? engine.themes : [];
  const looks = engine.status === "ready" ? engine.looks.filter((name) => name !== "default") : [];
  const limitsLifted = config.ok && config.value.maxTextSize === LIFTED.maxTextSize && config.value.maxEdges === LIFTED.maxEdges;
  const liftLimits = (on: boolean) => {
    if (!config.ok) return;
    const next = { ...config.value };
    if (on) Object.assign(next, LIFTED);
    else { delete next.maxTextSize; delete next.maxEdges; }
    app.setSettings({ config: JSON.stringify(next, null, 2) });
  };
  const setKey = (key: string, value: unknown) => {
    if (!config.ok) return;
    const next = { ...config.value };
    if (value === undefined) delete next[key];
    else next[key] = value;
    app.setSettings({ config: JSON.stringify(next, null, 2) });
  };

  async function addPacks(input: HTMLInputElement) {
    setPackError(null);
    for (const file of input.files ?? []) {
      const text = await file.text();
      let name = file.name.replace(/\.json$/, "");
      try {
        const prefix = (JSON.parse(text) as { prefix?: unknown }).prefix;
        if (typeof prefix === "string") name = prefix;
      } catch {
        // The engine reports the invalid JSON.
      }
      const added = await backend.addIconPack(name, text);
      if (added.ok) setPacks((p) => [...p.filter((x) => x.name !== name), { name, icons: added.icons }]);
      else setPackError(`${file.name}: ${added.message}`);
    }
    input.value = "";
    app.refresh();
  }

  return <aside className="card settings-panel" id="settings" aria-label="Settings" hidden={!state.settingsOpen}>
    <div className="pane-header">
      <span className="pane-title">Settings</span>
      <span className="spacer" />
      <ToolButton className="compact" icon={X} label="Close settings" onClick={app.toggleSettings} />
    </div>
    <div className="settings-body">
      <h3>Rendering</h3>
      <label>Theme
        <select value={theme} disabled={!config.ok}
          onChange={(e) => setKey("theme", e.target.value === AUTO ? undefined : e.target.value)}>
          <option value={AUTO}>Automatic (follow app appearance)</option>
          {theme !== AUTO && !themes.includes(theme) && <option value={theme}>{theme}</option>}
          {themes.map((name) => <option key={name} value={name}>{THEME_LABELS[name] ?? name}</option>)}
        </select>
      </label>
      <label>Look
        <select value={look} disabled={!config.ok}
          onChange={(e) => setKey("look", e.target.value === AUTO ? undefined : e.target.value)}>
          <option value={AUTO}>Default</option>
          {look !== AUTO && !looks.includes(look) && <option value={look}>{look}</option>}
          {looks.map((name) => <option key={name} value={name}>{capitalized(name)}</option>)}
        </select>
      </label>
      <label className="check">
        <input type="checkbox" checked={containerColors} disabled={!config.ok}
          onChange={(e) => setKey("containerColors", e.target.checked ? true : undefined)} />
        <span>Container colours (subgraphs, composite states, lanes: <code>containerColors</code>)</span>
      </label>
      <label>Background
        <input type="text" value={settings.background} placeholder="Automatic (theme canvas)" aria-label="Background CSS colour"
          onChange={(e) => app.setSettings({ background: e.target.value })} />
      </label>
      <label>Layout width (gantt, C4)
        <input type="number" min={1} max={100000} value={settings.width} placeholder="family default"
          onChange={(e) => app.setSettings({ width: e.target.value })} />
      </label>
      <label className="check">
        <input type="checkbox" checked={settings.pinClock} onChange={(e) => app.setSettings({ pinClock: e.target.checked })} />
        <span>Pin the clock to {settings.pinnedAt.replace(/T00:00:00(\.000)?Z$/, "")}</span>
      </label>
      {settings.pinnedAt !== DEFAULT_PINNED_DATE && <button type="button" className="chip" onClick={() => app.setSettings({ pinnedAt: DEFAULT_PINNED_DATE })}>Reset the date</button>}
      <label className="check">
        <input type="checkbox" checked={limitsLifted} disabled={!config.ok} onChange={(e) => liftLimits(e.target.checked)} />
        <span>Lift Mermaid's size limits (<code>maxTextSize</code>, <code>maxEdges</code>)</span>
      </label>
      <label className="check">
        <input type="checkbox" checked={settings.fallbackFonts} onChange={(e) => app.setSettings({ fallbackFonts: e.target.checked })} />
        <span>Fallback fonts (Noto: Arabic, math, symbols, emoji, Hebrew, Coptic, a CJK subset; 3.7 MiB more)</span>
      </label>
      <label className="check">
        <input type="checkbox" checked={settings.fontAwesome} onChange={(e) => app.setSettings({ fontAwesome: e.target.checked })} />
        <span>Font Awesome Free icons (<code>fa:</code>, <code>far:</code>, <code>fab:</code>; CC BY 4.0; 1.9 MiB)</span>
      </label>
      <label className="check">
        <input type="checkbox" checked={settings.embedFonts} onChange={(e) => app.setSettings({ embedFonts: e.target.checked })} />
        <span>Embed fonts in the preview (exports always embed them)</span>
      </label>

      <h3>Configuration</h3>
      <textarea className={`config${config.ok ? "" : " invalid"}`} value={settings.config} spellCheck={false}
        aria-label="Mermaid configuration (JSON)" onChange={(e) => app.setSettings({ config: e.target.value })} />
      {!config.ok && <p className="field-error">{config.message}</p>}

      <h3>Icon packs</h3>
      <p className="muted small">Iconify JSON sets (an <code>@iconify-json/*</code> package's <code>icons.json</code>), registered under their prefix.</p>
      <input type="file" accept=".json,application/json" multiple aria-label="Add Iconify icon packs"
        disabled={engine.status !== "ready"} onChange={(e) => void addPacks(e.currentTarget)} />
      {packError && <p className="field-error">{packError}</p>}
      <ul className="packs">
        {packs.map((p) => <li key={p.name}>
          <code>{p.name}</code> {p.icons} icons
          <button type="button" className="chip" onClick={() => {
            backend.removeIconPack(p.name);
            setPacks((list) => list.filter((x) => x.name !== p.name));
            app.refresh();
          }}>Remove</button>
        </li>)}
      </ul>

      <h3>Engine</h3>
      <p className="muted small" id="engine-info">{engineText(engine)}</p>
    </div>
  </aside>;
}
