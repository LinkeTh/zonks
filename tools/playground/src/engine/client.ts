// The page's side of the render Worker.
//
// - Renders: each request gets its own promise. One is in flight; a preview
//   waiting behind it is replaced by a newer preview (it resolves
//   `superseded`); exports wait in order and are never replaced. An
//   in-flight request always resolves with its own result (callers drop
//   results they no longer want).
// - Icon packs: one add or remove in flight at a time, each acknowledged by
//   the Worker; the client's packs change only on an acknowledgement, so
//   they always equal the Worker's. Renders wait while a pack operation is
//   pending.
// - Crashes: the Worker is replaced by a fresh one with the same packs
//   (replayed through the same acknowledged queue; a pack whose replay
//   crashes is dropped); the input that crashed (its source, options and
//   pack revisions) is not rendered again until it changes (it resolves
//   `crashed` right away).
import type { Detected, ErrorDetail, ReadyInfo, FromWorker, RenderOptions, RenderWarning, ToWorker } from './protocol';
import { createTransport, type Transport } from './transport';

export type EngineState =
  | { status: 'loading' }
  | ({ status: 'ready' } & ReadyInfo)
  | { status: 'restarting'; reason: string }
  | { status: 'failed'; message: string };

export type RenderResult =
  | { kind: 'rendered'; ms: number; detected: Detected | null; svg: string; warnings: RenderWarning[] }
  | { kind: 'failed'; ms: number; detected: Detected | null; error: ErrorDetail }
  | { kind: 'crashed'; message: string }
  /** The native worker hung past its safety stop and was replaced. */
  | { kind: 'timedOut' }
  /** A newer request replaced this one before it was sent. */
  | { kind: 'superseded' };

export type IconPackResult = { ok: true; icons: number } | { ok: false; message: string };

export interface Listener {
  state(state: EngineState): void;
}

interface Request {
  source: string;
  options: RenderOptions;
  /** Exports are never replaced by a newer request. */
  export: boolean;
  resolve(result: RenderResult): void;
}

type PackOp =
  | { kind: 'add'; name: string; iconify: string; generation: number; resolve(r: IconPackResult): void }
  | { kind: 'remove'; name: string }
  /** A registered pack sent again to a new Worker. */
  | { kind: 'replay'; name: string; iconify: string };

export class RenderClient {
  private worker!: Transport;
  private ready = false;
  private failed = false;
  private disposed = false;
  private seq = 0;

  private inFlight: { reqId: number; key: string; request: Request } | null = null;
  /** Whether the Worker passes the Noto fallbacks to the engine. */
  private fallbackFonts: boolean;
  private crashedKey: string | null = null;
  private crashedMessage = '';
  /** Waiting requests: exports in order, at most one preview. */
  private queue: Request[] = [];

  /** The Worker's packs: Iconify text and the commit that registered it
   * (part of a render's identity). Replayed into every new Worker. */
  private readonly packs = new Map<string, { iconify: string; revision: number }>();
  private commits = 0;
  private readonly packOps: PackOp[] = [];
  private packInFlight: { reqId: number; op: PackOp } | null = null;
  /** Per pack name, bumped by every remove the page asks for: an add that a
   * later remove overtook reports so (the pack is gone again). */
  private readonly removals = new Map<string, number>();

  constructor(private readonly listener: Listener, options: { fallbackFonts?: boolean } = {}) {
    this.fallbackFonts = options.fallbackFonts ?? false;
    this.spawn();
  }

  /** With or without the Noto fallback fonts: a change starts a new Worker
   * with the other set (a render in flight is sent again to it; icon packs
   * are replayed). */
  setFallbackFonts(on: boolean) {
    if (on === this.fallbackFonts || this.failed) return;
    this.fallbackFonts = on;
    if (this.inFlight) this.queue.unshift(this.inFlight.request);
    if (this.packInFlight?.op.kind !== 'replay' && this.packInFlight) this.packOps.unshift(this.packInFlight.op);
    this.inFlight = null;
    this.worker.terminate();
    this.spawn();
  }

  /** Renders `source` for the preview (a newer preview replaces it while it
   * waits) or, with `exported`, for an export (never replaced). While a pack
   * operation is pending the packs may still change, so the request waits
   * and is checked against the crashed input when it is sent. */
  render(source: string, options: RenderOptions, exported = false, signal?: AbortSignal): Promise<RenderResult> {
    return new Promise((resolve) => {
      if (this.failed) return resolve({ kind: 'crashed', message: this.crashedMessage || 'the engine is unavailable' });
      if (!this.packsPending() && this.keyOf({ source, options }) === this.crashedKey) {
        // Rendering it again would crash again (and replace the Worker again).
        return resolve({ kind: 'crashed', message: this.crashedMessage });
      }
      if (!exported) {
        for (const waiting of this.queue.filter((r) => !r.export)) waiting.resolve({ kind: 'superseded' });
        this.queue = this.queue.filter((r) => r.export);
      }
      if (signal?.aborted) return resolve({ kind: 'superseded' });
      const request: Request = { source, options, export: exported, resolve: (result) => {
        signal?.removeEventListener('abort', cancel);
        resolve(result);
      } };
      const cancel = () => {
        this.queue = this.queue.filter((r) => r !== request);
        request.resolve({ kind: 'superseded' });
        if (this.inFlight?.request === request) {
          this.worker.terminate();
          this.spawn();
        }
      };
      signal?.addEventListener('abort', cancel, { once: true });
      this.queue.push(request);
      this.pump();
    });
  }

  addIconPack(name: string, iconify: string): Promise<IconPackResult> {
    if (this.failed) return Promise.resolve({ ok: false, message: 'the engine is unavailable' });
    const generation = this.removals.get(name) ?? 0;
    return new Promise((resolve) => {
      this.packOps.push({ kind: 'add', name, iconify, generation, resolve });
      this.pumpPacks();
    });
  }

  removeIconPack(name: string) {
    if (this.failed) return;
    this.removals.set(name, (this.removals.get(name) ?? 0) + 1);
    this.packOps.push({ kind: 'remove', name });
    this.pumpPacks();
  }

  /** Stops the Worker; everything outstanding resolves as failed. */
  dispose() {
    this.fail('the engine was shut down');
    this.disposed = true;
    this.worker.terminate();
  }

  private packsPending() {
    return this.packOps.length > 0 || this.packInFlight !== null;
  }

  /** A request's identity: source, options and the Worker's packs. */
  private keyOf({ source, options }: { source: string; options: RenderOptions }): string {
    const packs = [...this.packs]
      .map(([name, pack]) => [name, pack.revision] as const)
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
    return JSON.stringify([source, options, packs, this.fallbackFonts]);
  }

  private spawn() {
    this.ready = false;
    this.inFlight = null;
    this.packInFlight = null;
    this.listener.state({ status: 'loading' });
    const worker = createTransport();
    this.worker = worker;
    // A replaced Worker's late messages (already queued when it was
    // terminated) are not about the current one.
    worker.onmessage = (event: MessageEvent<FromWorker>) => {
      if (worker === this.worker) this.receive(event.data);
    };
    this.send({ type: 'init', fallbackFonts: this.fallbackFonts });
    // The Worker script itself failed (not a render: those report
    // `crashed`). There is no recovery short of reloading the page.
    worker.onerror = (event) => {
      event.preventDefault();
      if (worker !== this.worker) return;
      this.fail(`${event.message || 'the render Worker failed'}; reload the page`);
    };
  }

  private fail(message: string) {
    this.failed = true;
    this.ready = false;
    this.crashedMessage = message;
    for (const op of [...(this.packInFlight ? [this.packInFlight.op] : []), ...this.packOps]) {
      if (op.kind === 'add') op.resolve({ ok: false, message });
    }
    this.packOps.length = 0;
    this.packInFlight = null;
    this.inFlight?.request.resolve({ kind: 'crashed', message });
    for (const request of this.queue) request.resolve({ kind: 'crashed', message });
    this.inFlight = null;
    this.queue = [];
    this.listener.state({ status: 'failed', message });
  }

  private send(message: ToWorker) {
    this.worker.postMessage(message);
  }

  private pumpPacks() {
    if (!this.ready || this.packInFlight !== null || this.inFlight !== null) return;
    const op = this.packOps.shift();
    if (!op) return;
    const reqId = ++this.seq;
    this.packInFlight = { reqId, op };
    this.send(
      op.kind === 'remove'
        ? { type: 'removeIconPack', reqId, name: op.name }
        : { type: 'iconPack', reqId, name: op.name, iconify: op.iconify },
    );
  }

  private pump() {
    // Pack operations go first: a render's identity must name the packs
    // the Worker renders with.
    if (!this.ready || this.inFlight !== null || this.packInFlight !== null) return;
    if (this.packOps.length > 0) return this.pumpPacks();
    let request = this.queue.shift();
    // Requests still equal to the crashed input are answered, not sent.
    while (request && this.keyOf(request) === this.crashedKey) {
      request.resolve({ kind: 'crashed', message: this.crashedMessage });
      request = this.queue.shift();
    }
    if (!request) return;
    const key = this.keyOf(request);
    const reqId = ++this.seq;
    this.inFlight = { reqId, key, request };
    this.send({ type: 'render', reqId, source: request.source, options: request.options });
  }

  /** Applies the acknowledged pack operation and starts the next work. */
  private packDone(reqId: number, outcome: { icons: number } | { error: string }) {
    if (this.packInFlight?.reqId !== reqId) return;
    const { op } = this.packInFlight;
    this.packInFlight = null;
    if (op.kind === 'add') {
      if ('icons' in outcome) {
        this.packs.set(op.name, { iconify: op.iconify, revision: ++this.commits });
        op.resolve(
          (this.removals.get(op.name) ?? 0) === op.generation
            ? { ok: true, icons: outcome.icons }
            : { ok: false, message: `icon pack ${op.name} was removed while it was being added` },
        );
      } else {
        op.resolve({ ok: false, message: outcome.error });
      }
    } else if (op.kind === 'remove') {
      this.packs.delete(op.name);
    } else if (!('icons' in outcome)) {
      // A replay the new Worker refuses: the pack is gone.
      this.dropPack(op.name);
    }
    this.pump();
  }

  /** Forgets a pack the engine cannot take back (its revision leaves every
   * render identity, so inputs blocked with it may render again). */
  private dropPack(name: string) {
    this.packs.delete(name);
  }

  private receive(message: FromWorker) {
    if (this.disposed || this.failed) return;
    switch (message.type) {
      case 'ready': {
        // The packs are registered again, acknowledged one at a time, before
        // anything else.
        // Replays queued for an earlier Worker are rebuilt from the packs.
        const replays: PackOp[] = [...this.packs].map(([name, pack]) => ({ kind: 'replay', name, iconify: pack.iconify }));
        this.packOps.splice(0, this.packOps.length, ...replays, ...this.packOps.filter((op) => op.kind !== 'replay'));
        this.ready = true;
        this.listener.state({ status: 'ready', ...message });
        this.pump();
        return;
      }
      case 'initError':
        this.fail(message.message);
        return;
      case 'rendered':
      case 'failed': {
        if (message.reqId !== this.inFlight?.reqId) return;
        const { resolve } = this.inFlight.request;
        this.inFlight = null;
        resolve(
          message.type === 'rendered'
            ? { kind: 'rendered', ms: message.ms, detected: message.detected, svg: message.svg, warnings: message.warnings }
            : { kind: 'failed', ms: message.ms, detected: message.detected, error: message.error },
        );
        this.pump();
        return;
      }
      case 'iconPackAdded':
        this.packDone(message.reqId, { icons: message.icons });
        return;
      case 'iconPackFailed':
        this.packDone(message.reqId, { error: message.error.display });
        return;
      case 'iconPackRemoved':
        this.packDone(message.reqId, { icons: 0 });
        return;
      case 'timedOut':
        if (this.inFlight?.reqId !== message.reqId) return;
        this.inFlight.request.resolve({ kind: 'timedOut' });
        this.worker.terminate();
        this.spawn();
        return;
      case 'crashed': {
        if (this.packInFlight?.reqId === message.reqId) {
          // The Worker's packs are unknown past this point; the new Worker
          // gets the acknowledged ones. A failed add reports, a remove is
          // tried again.
          const { op } = this.packInFlight;
          if (op.kind === 'add') op.resolve({ ok: false, message: `the engine crashed: ${message.message}` });
          else if (op.kind === 'remove') this.packOps.unshift(op);
          // A pack whose replay crashes the engine would crash every new Worker.
          else this.dropPack(op.name);
          this.packInFlight = null;
        }
        if (message.reqId === this.inFlight?.reqId) {
          this.crashedKey = this.inFlight.key;
          this.crashedMessage = message.message;
          this.inFlight.request.resolve({ kind: 'crashed', message: message.message });
          // The same input may already wait again (edited away and back);
          // while pack operations are pending it is checked when sent.
          if (!this.packsPending()) {
            for (const request of this.queue.filter((r) => this.keyOf(r) === this.crashedKey)) {
              request.resolve({ kind: 'crashed', message: message.message });
            }
            this.queue = this.queue.filter((r) => this.keyOf(r) !== this.crashedKey);
          }
        }
        this.inFlight = null;
        this.worker.terminate();
        this.listener.state({ status: 'restarting', reason: message.message });
        this.spawn();
        return;
      }
    }
  }
}
