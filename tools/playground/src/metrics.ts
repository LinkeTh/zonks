// Figures the page shows: the engine's size and load times, a render's time
// and output size.
import type { EngineState } from "./engine/client";

export const mib = (n: number) => `${(n / 1048576).toFixed(1)} MiB`;
export const kib = (n: number) => `${(n / 1024).toFixed(1)} KiB`;
export const ms = (n: number) => `${n < 10 ? n.toFixed(1) : Math.round(n)} ms`;

/** The engine's state with its build and load figures. */
export function engineText(engine: EngineState) {
  switch (engine.status) {
    case "loading": return "Loading…";
    case "restarting": return `Restarting after a crash: ${engine.reason}`;
    case "failed": return `Unavailable: ${engine.message}`;
    case "ready": {
      if (engine.native) return `zonks ${engine.version.zonks} · Native Rust renderer`;
      const fonts = engine.fonts.source === "bundled"
        ? "bundled fonts"
        : `fonts ${mib(engine.fonts.bytes)} (${engine.fonts.files} files, ${ms(engine.fonts.ms)})`;
      return `zonks ${engine.version.zonks} · WebAssembly ${mib(engine.wasmBytes)} (download ${ms(engine.fetchMs)}, compile ${ms(engine.compileMs)}) · ${fonts}`;
    }
  }
}

/** The engine's figures in brief, for the footer. */
export function engineSummary(engine: EngineState): string {
  if (engine.status !== "ready" || engine.native) return engineText(engine);
  const fonts = engine.fonts.source === "bundled" ? "bundled fonts" : `fonts ${mib(engine.fonts.bytes)} loaded in ${ms(engine.fonts.ms)}`;
  return `WebAssembly ${mib(engine.wasmBytes)} loaded in ${ms(engine.fetchMs + engine.compileMs)} · ${fonts}`;
}
