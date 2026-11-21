import { host } from "../host";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { backend } from "../backend";
import type { EngineState } from "../engine/client";
import { engineSummary, engineText } from "../metrics";
import { Moon, Palette, Sun } from "lucide-react";
import type WaSelect from "@awesome.me/webawesome/dist/components/select/select.js";
import type { AppController, AppState } from "../app-controller";
import { coordinate } from "../dropdown";
import { PALETTE_LABELS } from "../theme";
import { BusyIndicator, ToolButton } from "./controls";

export function Footer({ app, state }: { app: AppController; state: AppState }) {
  const select = useRef<WaSelect>(null);
  const [engine, setEngine] = useState<EngineState>(backend.engine());
  useEffect(() => backend.onEngine(setEngine), []);
  useLayoutEffect(() => {
    const events = new AbortController();
    coordinate(select.current!, events.signal);
    return () => events.abort();
  }, []);
  return <footer className="app-footer">
    {state.exporting === "running" && <BusyIndicator />}
    {state.exporting && host.cancelExport && <button onClick={host.cancelExport}>Cancel export</button>}
    <span className="muted" id="status" role="status">{state.status}</span>
    <span className="spacer" />
    <span className="muted" id="engine-metrics" title={engineText(engine)}>{engineSummary(engine)}</span>
    <span className="muted" aria-hidden="true">·</span>
    <span className="muted">Scroll to zoom · Drag to pan · Double-click to fit</span>
    <span className="muted" aria-hidden="true">·</span>
    {/* CC BY 4.0 attribution of the bundled Font Awesome Free icon packs. */}
    <span className="muted attribution" id="icon-attribution">
      Icons: <a href="https://fontawesome.com" target="_blank" rel="noreferrer">Font Awesome Free</a> by Fonticons, Inc., <a href="https://creativecommons.org/licenses/by/4.0/" target="_blank" rel="license noreferrer">CC BY 4.0</a>
    </span>
    <Palette className="muted" aria-hidden="true" />
    <wa-select ref={(element) => { select.current = element; }} id="palette" label="Palette" size="s" pill placement="top" value={state.session.palette} onChange={(event) => {
      const value = (event.target as WaSelect).value;
      if (typeof value === "string") app.setPalette(value);
    }}>
      {Object.entries(PALETTE_LABELS).map(([value, label]) => <wa-option key={value} value={value}>{label}</wa-option>)}
    </wa-select>
    <ToolButton className="compact" id="dark-toggle" icon={(state.session.dark ?? true) ? Sun : Moon} label="Switch between day and night" onClick={app.toggleDark} />
  </footer>;
}
