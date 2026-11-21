import { invoke } from "@tauri-apps/api/core";
import type { Transport } from "./transport";
import type { ToWorker, FromWorker } from "./protocol";

// Complete the old child's shutdown before initializing its replacement.
let stopping: Promise<void> = Promise.resolve();
export function createTransport(): Transport {
  const id = crypto.getRandomValues(new Uint32Array(4)).join("-");
  let active = true;
  let initialized: Promise<void> = Promise.resolve();
  const transport: Transport = {
    onmessage: null,
    onerror: null,
    postMessage(message) {
      const send = async (request: ToWorker) => {
        let reply: FromWorker;
        try {
          if (request.type === "init") await stopping;
          if (!active) return;
          reply = await invoke<FromWorker>("engine_message", { id, message: request });
        } catch (error) {
          const message = String(error);
          reply = request.type === "init" ? { type: "initError", message }
            : { type: "crashed", reqId: request.reqId, message };
        }
        if (active) transport.onmessage?.(new MessageEvent("message", { data: reply }));
      };
      const sent = send(message);
      if (message.type === "init") initialized = sent;
    },
    terminate() {
      active = false;
      stopping = initialized.then(() => invoke<void>("stop_worker", { id })).catch(console.error);
    },
  };
  return transport;
}
