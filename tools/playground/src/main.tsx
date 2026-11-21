import { host } from "./host";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app";
import { AppController } from "./app-controller";
import { backend } from "./backend";
import { registerDiagramFonts } from "./fonts";
import { applyTheme, PALETTE_LABELS, ZONKS } from "./theme";
import "./styles.css";

const root = createRoot(document.getElementById("root")!);
let disposed = false;
applyTheme(ZONKS, true);
root.render(<p className="startup" role="status">Loading the zonks engine…</p>);
// Without the diagram fonts the preview falls back to the system's, so their
// failure is reported but does not stop the application.
const fonts = registerDiagramFonts().then(() => null, (error) => `Diagram fonts could not be loaded: ${String(error)}`);
async function startEditor() {
  const loaded = await host.loadSession();
  if (!Object.hasOwn(PALETTE_LABELS, loaded.session.palette)) loaded.session.palette = ZONKS;
  applyTheme(loaded.session.palette, loaded.session.dark ?? true);
  backend.start(loaded.session.settings.fallbackFonts);
  const [engine, fontError] = await Promise.all([backend.ready(), fonts]);
  if (disposed) return;
  const app = new AppController(loaded.session, backend.samples(), loaded.notice ?? fontError, engine.version.mermaidSyntax);
  root.render(<StrictMode><App app={app} /></StrictMode>);
}
void startEditor().catch((error) => {
  if (!disposed) root.render(<p className="startup" role="alert">Could not start the engine: {String(error)}</p>);
});
import.meta.hot?.dispose(() => { disposed = true; root.unmount(); });
