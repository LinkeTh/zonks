import type { FromWorker, ToWorker } from "./protocol";

export interface Transport {
  postMessage(message: ToWorker): void;
  terminate(): void;
  onmessage: ((event: MessageEvent<FromWorker>) => void) | null;
  onerror: ((event: ErrorEvent) => void) | null;
}

export function createTransport(): Transport {
  return new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
}
