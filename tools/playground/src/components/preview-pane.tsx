import { useLayoutEffect, useRef, useState } from "react";
import { Image, LocateFixed, Maximize, Minus, PanelLeftOpen, Plus, RefreshCw, TriangleAlert } from "lucide-react";
import type { AppController, AppState } from "../app-controller";
import { Preview } from "../preview";
import { BusyIndicator, CopyButton, ToolButton } from "./controls";
import { kib, ms } from "../metrics";

export function PreviewPane({ app, state }: { app: AppController; state: AppState }) {
  const stage = useRef<HTMLDivElement>(null);
  const diagram = useRef<HTMLDivElement>(null);
  const [zoom, setZoom] = useState(100);
  useLayoutEffect(() => {
    const preview = new Preview(stage.current!, diagram.current!, setZoom);
    const detach = app.attachPreview(preview);
    return () => { detach(); preview.destroy(); };
  }, [app]);
  const status = state.rendering ? "Rendering…" : !state.previewCurrent && state.hasDiagram ? "Last valid diagram" : "";
  return <section slot="end" className="card preview-pane" aria-label="Preview">
    <div className="pane-header">
      <ToolButton className="compact" icon={PanelLeftOpen} id="show-source" label="Show source" hint="Show source — Ctrl/Cmd+B" onClick={app.toggleSource} hidden={state.session.source} />
      <span className="pane-title"><Image aria-hidden="true" />Preview</span>
      {state.diagram && <span className="muted small" id="diagram-type">{state.diagram}</span>}
      {state.rendering && <BusyIndicator />}
      <span className="muted small" id="preview-state" role="status">{status}</span>
      {state.metrics && !state.rendering && <span className="muted small" id="render-metrics" title="engine render time · SVG size">
        {state.metrics.bytes === null ? `error after ${ms(state.metrics.ms)}` : `${ms(state.metrics.ms)} · ${kib(state.metrics.bytes)}`}
      </span>}
      <span className="spacer" />
      <ToolButton className="compact" icon={RefreshCw} label="Refresh" hint="Refresh — render the current source again" onClick={app.refresh} />
      <ToolButton className="compact" icon={Minus} label="Zoom out" onClick={app.zoomOut} />
      <span className="muted small zoom" id="zoom">{zoom}%</span>
      <ToolButton className="compact" icon={Plus} label="Zoom in" onClick={app.zoomIn} />
      <ToolButton className="compact" icon={Maximize} label="Fit" hint="Fit — reset pan and zoom" onClick={app.fit} />
    </div>
    <div className="stage" id="stage" ref={stage}>
      <div className="diagram" id="diagram" ref={diagram} />
      <div className="placeholder" id="placeholder" hidden={state.hasDiagram}>
        <Image aria-hidden="true" /><strong>Your diagram appears here</strong>
        <span className="muted">Write Mermaid source, open a file or pick a sample diagram.</span>
      </div>
      <div className="error-overlay" id="error" hidden={!state.error}>
        <TriangleAlert className="danger" aria-hidden="true" />
        <div className="error-text">
          <pre id="error-message">{state.error?.message}</pre>
          {!!state.error?.details.length && <p className="muted small" id="error-details">{state.error.details.join(" · ")}</p>}
        </div>
        <div className="error-actions">
          <CopyButton text={state.error?.report ?? ""} label="Copy the full error report" onError={app.setStatus} />
          <button className="chip" type="button" id="go-to-error" hidden={!state.error?.location} onClick={app.goToError}>
            <LocateFixed aria-hidden="true" /><span>Line {state.error?.location?.line}, column {state.error?.location?.column}</span>
          </button>
        </div>
      </div>
      <div className="error-overlay warning-overlay" id="warnings" hidden={!!state.error || !state.warnings.length}>
        <TriangleAlert aria-hidden="true" />
        <div className="error-text">
          <pre id="warning-message">
            {state.warnings.map((w) => w.location ? `Line ${w.location.line}: ${w.message}` : w.message).join("\n")}
          </pre>
          {state.hint && <p className="muted small" id="warning-hint">{state.hint}</p>}
        </div>
      </div>
    </div>
  </section>;
}
