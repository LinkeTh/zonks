import type { Session } from "./backend";

export interface EditorHost {
  title: string;
  renderer: string;
  setTitle(title: string): void | Promise<void>;
  confirm(message: string): boolean | Promise<boolean>;
  openFile(): Promise<{ name: string; text: string } | null>;
  saveFile(path: string | null, text: string, saveAs: boolean): Promise<string | null>;
  loadSession(): { session: Session; notice: string | null } | Promise<{ session: Session; notice: string | null }>;
  saveSession(session: Session): void | Promise<void>;
  onClose(flush: () => boolean | Promise<boolean>, dirty: () => boolean, error: (message: string) => void): () => void;
  exportFile(png: boolean, name: string, fill: string, render: (signal?: AbortSignal) => Promise<string>): Promise<boolean>;
  cancelExport?: () => void;
}
