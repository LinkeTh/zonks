import { host } from "../host";
import { Download, FileCode, FilePlus, FolderOpen, Redo2, Save, SaveAll, Settings, Undo2 } from "lucide-react";
import { fileName, type AppController, type AppState } from "../app-controller";
import { ToolButton } from "./controls";

export function Toolbar({ app, state }: { app: AppController; state: AppState }) {
  const dirty = state.session.code !== state.session.saved;
  const exportDisabled = !!state.exporting || !state.session.code.trim();
  return <header className="app-header">
    <div className="brand">
      <img src={`${import.meta.env.BASE_URL}zonks-dragon.png`} alt="" width={32} height={32} />
      <span className="wordmark">zonks</span> <span>{host.title.replace(/^zonks /i, "")}</span>
    </div>
    <span className="separator" />
    <div className="document" id="document" title={state.session.path ?? ""}>
      <FileCode aria-hidden="true" /><span id="document-name">{fileName(state.session.path) ?? "Untitled diagram"}</span>
      <span className="badge" id="unsaved" hidden={!dirty}>Unsaved</span>
    </div>
    <span className="spacer" />
    <nav className="toolbar" aria-label="Document actions">
      <ToolButton icon={FilePlus} label="New" hint="New — Ctrl/Cmd+N" onClick={() => void app.newDocument()} />
      <ToolButton icon={FolderOpen} label="Open" hint="Open… — Ctrl/Cmd+O" onClick={() => void app.openDocument()} />
      <ToolButton icon={Save} label="Save" hint="Save — Ctrl/Cmd+S" id="save-button" className={dirty ? "accent" : ""} onClick={() => void app.saveDocument()} />
      <ToolButton icon={SaveAll} label="Save as" hint="Save as… — Ctrl/Cmd+Shift+S" onClick={() => void app.saveDocument(true)} />
      <span className="separator" />
      <ToolButton icon={Undo2} label="Undo" hint="Undo — Ctrl/Cmd+Z" id="undo-button" disabled={!state.canUndo} onClick={app.undo} />
      <ToolButton icon={Redo2} label="Redo" hint="Redo — Ctrl/Cmd+Shift+Z" id="redo-button" disabled={!state.canRedo} onClick={app.redo} />
      <span className="separator" />
      <ToolButton icon={Download} label="Export SVG" hint="Export SVG — vector diagram" className="labelled" disabled={exportDisabled} onClick={() => void app.exportDiagram(false)}>SVG</ToolButton>
      <ToolButton icon={Download} label="Export PNG" hint="Export PNG — 2× on the preview background" className="labelled" disabled={exportDisabled} onClick={() => void app.exportDiagram(true)}>PNG</ToolButton>
      <span className="separator" />
      <ToolButton icon={Settings} label="Settings" hint="Settings — theme, configuration, icon packs" id="settings-button"
        className={state.settingsOpen ? "toggled" : ""} aria-pressed={state.settingsOpen} onClick={app.toggleSettings} />
    </nav>
  </header>;
}
