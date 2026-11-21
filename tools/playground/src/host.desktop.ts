import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask } from "@tauri-apps/plugin-dialog";
import type { Session } from "./backend";
import type { EditorHost } from "./host-types";

// File dialogs run natively: the file commands accept only the paths those
// dialogs chose in this session (and the restored session's file).
const windowHandle = getCurrentWindow();
let writes: Promise<void> = Promise.resolve();
/** The export in progress; `sent` once the native side has it. */
let exporting: { id: string; controller: AbortController; sent: boolean } | null = null;

type Destination = "diagram" | "svg" | "png";
const choose = (suggested: string, destination: Destination) =>
  invoke<string | null>("choose_destination", { suggested, destination });

export const host: EditorHost = {
  renderer: "native Rust",
  title: "Zonks Desktop",
  setTitle: (title) => windowHandle.setTitle(title),
  confirm: (message) => ask(message, { title: "Unsaved changes", kind: "warning" }),
  async openFile() {
    const path = await invoke<string | null>("choose_diagram");
    return path ? { name: path, text: await invoke<string>("read_file", { path }) } : null;
  },
  async saveFile(path, contents, saveAs) {
    const destination = !path || saveAs ? await choose(path ?? "diagram.mmd", "diagram") : path;
    if (destination) await invoke("write_file", { path: destination, contents });
    return destination;
  },
  loadSession: () => invoke<{ session: Session; notice: string | null }>("load_session"),
  saveSession(session) {
    const write = writes.then(() => invoke<void>("save_session", { session }));
    writes = write.catch(() => {});
    return write;
  },
  onClose(flush, dirty, error) {
    let active = true;
    let closing = false;
    const unsubscribe = windowHandle.onCloseRequested(async (event) => {
      event.preventDefault();
      if (!active || closing) return;
      closing = true;
      try {
        if (await flush() || !dirty() || await ask("The draft could not be saved. Close anyway?", { kind: "warning" })) {
          await windowHandle.destroy();
        }
      } catch (reason) { error(String(reason)); }
      finally { closing = false; }
    });
    void unsubscribe.catch((reason) => error(String(reason)));
    return () => { active = false; void unsubscribe.then((off) => off(), () => {}); };
  },
  async exportFile(png, name, fill, render) {
    const controller = new AbortController();
    // Random: an id is never reused, not even after a page reload.
    const id = crypto.getRandomValues(new Uint32Array(4)).join("-");
    const current = { id, controller, sent: false };
    exporting = current;
    try {
      const svg = await render(controller.signal);
      if (controller.signal.aborted) return false;
      const path = await choose(name, png ? "png" : "svg");
      if (!path || controller.signal.aborted) return false;
      current.sent = true;
      await invoke("export", { id, svg, png, fill, path });
      return true;
    } catch (error) {
      if (controller.signal.aborted) return false;
      throw error;
    } finally { if (exporting?.id === id) exporting = null; }
  },
  cancelExport() {
    if (!exporting) return;
    exporting.controller.abort();
    // An export not sent yet stops at its next check; nothing native to cancel.
    if (exporting.sent) void invoke("cancel_export", { id: exporting.id }).catch(console.error);
  },
};
