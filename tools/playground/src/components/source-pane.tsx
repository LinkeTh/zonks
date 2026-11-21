import { useLayoutEffect, useRef } from "react";
import { AlignLeft, CodeXml, PanelLeftClose, Search, WrapText } from "lucide-react";
import type { AppController, AppState } from "../app-controller";
import { SourceEditor } from "../editor";
import { CopyButton, ToolButton } from "./controls";
import { Samples } from "./samples";

export function SourcePane({ app, state }: { app: AppController; state: AppState }) {
  const host = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const { code, wrap } = app.getSnapshot().session;
    const editor = new SourceEditor(host.current!, code, wrap, {
      onChange: app.edit, onCursor: app.cursor, onState: app.editorState,
    });
    const detach = app.attachEditor(editor);
    return () => { detach(); editor.destroy(); };
  }, [app]);
  return <section slot="start" className="card source-pane" aria-label="Source" hidden={!state.session.source}>
    <div className="pane-header">
      <span className="pane-title"><CodeXml aria-hidden="true" />Source</span>
      <span className="spacer" />
      <span className="muted small" id="cursor">Ln {state.cursor.line}, Col {state.cursor.column}</span>
      <ToolButton className={`compact${state.searchOpen ? " toggled" : ""}`} id="find-button" icon={Search} label="Find" hint="Find — Ctrl/Cmd+F" onClick={app.find} aria-pressed={state.searchOpen} />
      <ToolButton className="compact" id="format-button" icon={AlignLeft} label="Format" hint="Format — Shift+Alt+F" onClick={() => void app.format()} disabled={state.formatting} />
      <ToolButton className={`compact${state.session.wrap ? " toggled" : ""}`} id="wrap-button" icon={WrapText} label="Wrap lines" hint="Wrap lines — Alt+Z" onClick={app.toggleWrap} aria-pressed={state.session.wrap} />
      <CopyButton label="Copy the Mermaid source" text={state.session.code} onError={app.setStatus} />
      <ToolButton className="compact" icon={PanelLeftClose} label="Hide source" hint="Hide source — Ctrl/Cmd+B" onClick={app.toggleSource} />
    </div>
    <div className="editor" id="editor" ref={host} />
    <Samples app={app} open={state.session.samples} visible={state.session.source} />
  </section>;
}
