import { host } from "./host";
import { useEffect, useLayoutEffect, useSyncExternalStore } from "react";
import { AppController, fileName } from "./app-controller";
import { closePopups } from "./dropdown";
import { applyTheme } from "./theme";
import { Footer } from "./components/footer";
import { PreviewPane } from "./components/preview-pane";
import { SourcePane } from "./components/source-pane";
import { Toolbar } from "./components/toolbar";
import { Workspace } from "./components/workspace";
import { SettingsPanel } from "./components/settings";

export function App({ app }: { app: AppController }) {
  const state = useSyncExternalStore(app.subscribe, app.getSnapshot);
  const { session } = state;
  const dirty = session.code !== session.saved;
  useLayoutEffect(() => applyTheme(session.palette, session.dark ?? true), [session.palette, session.dark]);
  useEffect(() => {
    void Promise.resolve(host.setTitle(`${fileName(session.path) ?? "Untitled"}${dirty ? " •" : ""} — ${host.title}`)).catch((error) => app.setStatus(String(error)));
  }, [session.path, dirty, app]);
  useEffect(() => app.mount(), [app]);
  useEffect(() => {
    const events = new AbortController();
    const { signal } = events;
    window.addEventListener("blur", () => closePopups(), { signal });
    window.addEventListener("resize", () => closePopups(), { signal });
    document.addEventListener("keydown", (event) => {
      // Alt+Z: line wrapping, as in VS Code. Only where Alt+Z still reads "z"
      // (macOS's Option+Z types a character, such as Polish ż, and stays
      // typing), and not in the settings' fields.
      const field = event.target instanceof HTMLElement && event.target.closest("input, textarea, select");
      if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey && event.key === "z"
        && !event.repeat && !event.isComposing && !field) {
        event.preventDefault();
        app.toggleWrap();
        return;
      }
      // Shift+Alt+F: format, as in VS Code; likewise only where it reads "F".
      if (event.altKey && event.shiftKey && !event.ctrlKey && !event.metaKey && event.key.toLowerCase() === "f"
        && !event.repeat && !event.isComposing && !field) {
        event.preventDefault();
        void app.format();
        return;
      }
      if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
      const actions: Record<string, () => unknown> = {
        n: app.newDocument, o: app.openDocument, s: () => app.saveDocument(event.shiftKey), b: app.toggleSource, f: app.find,
      };
      const action = actions[event.key.toLowerCase()];
      if (action) {
        event.preventDefault();
        event.stopPropagation();
        closePopups();
        void action();
      }
    }, { capture: true, signal });
    return () => { events.abort(); closePopups(); };
  }, [app]);
  return <>
    <Toolbar app={app} state={state} />
    <Workspace app={app} ratio={session.ratio} visible={session.source}>
      <SourcePane app={app} state={state} />
      <PreviewPane app={app} state={state} />
    </Workspace>
    <SettingsPanel app={app} state={state} />
    <Footer app={app} state={state} />
  </>;
}
