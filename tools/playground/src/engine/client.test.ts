// RenderClient against a scripted Worker (`bun test src`): per-request
// results, superseding, exports, crash recovery without a resend loop, icon
// pack bookkeeping and replay.
import { beforeEach, expect, test } from 'bun:test';
import { RenderClient, type EngineState, type RenderResult } from './client';
import type { FromWorker, RenderOptions, ToWorker } from './protocol';

type Sent<T extends ToWorker['type']> = Extract<ToWorker, { type: T }>;

class FakeWorker {
  static all: FakeWorker[] = [];
  sent: ToWorker[] = [];
  /** The `init` message (kept apart from the work messages). */
  init: ToWorker | null = null;
  terminated = false;
  onmessage: ((event: MessageEvent<FromWorker>) => void) | null = null;
  onerror: ((event: ErrorEvent) => void) | null = null;
  constructor() {
    FakeWorker.all.push(this);
  }
  postMessage(message: ToWorker) {
    if (message.type === 'init') this.init = message;
    else this.sent.push(message);
  }
  terminate() {
    this.terminated = true;
  }
  reply(message: FromWorker) {
    this.onmessage?.({ data: message } as MessageEvent<FromWorker>);
  }
  ready() {
    this.reply({
      type: 'ready',
      version: { zonks: '0', mermaidSyntax: '12.4.1', bundledFonts: false, fallbackFonts: false, noto: false },
      themes: ['zonks', 'default'],
      looks: ['default', 'cutwork'],
      wasmBytes: 1,
      fetchMs: 0,
      compileMs: 0,
      fonts: { source: 'files', files: 12, bytes: 1, ms: 0, fallback: false },
    });
  }
  last<T extends ToWorker['type']>(type: T): Sent<T> {
    return this.sent.filter((m) => m.type === type).at(-1) as Sent<T>;
  }
  renders() {
    return this.sent.filter((m) => m.type === 'render') as Sent<'render'>[];
  }
  /** Answers the last render with an SVG naming its source. */
  rendered() {
    const m = this.renders().at(-1)!;
    this.reply({ type: 'rendered', reqId: m.reqId, ms: 1, detected: null, svg: `<svg ${m.source}/>`, warnings: [] });
  }
  /** Acknowledges the last pack message (an add as added, or failed). */
  ackPack(ok = true) {
    const m = this.sent.filter((s) => s.type === 'iconPack' || s.type === 'removeIconPack').at(-1)!;
    if (m.type === 'removeIconPack') return this.reply({ type: 'iconPackRemoved', reqId: m.reqId, name: m.name });
    const error = { category: 'ConfigurationError', display: 'bad pack' } as never;
    this.reply(
      ok
        ? { type: 'iconPackAdded', reqId: m.reqId, name: m.name, icons: 1 }
        : { type: 'iconPackFailed', reqId: m.reqId, name: m.name, error },
    );
  }
  /** The last render, or with `pack` the last pack message, crashes. */
  crash(pack = false) {
    const m = pack
      ? this.sent.filter((s) => s.type === 'iconPack').at(-1)!
      : this.renders().at(-1)!;
    this.reply({ type: 'crashed', reqId: (m as { reqId: number }).reqId, message: 'panicked' });
  }
}

const OPTIONS: RenderOptions = { id: 'p', config: {}, embedFonts: false };
let states: EngineState[];
let client: RenderClient;
const current = () => FakeWorker.all[FakeWorker.all.length - 1];
const sources = () => current().renders().map((m) => m.source);
/** A render whose result can be inspected without awaiting it. */
function track(source: string, exported = false) {
  const out: { result: RenderResult | null } = { result: null };
  void client.render(source, OPTIONS, exported).then((result) => (out.result = result));
  return out;
}
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
/** Registers pack `fa` (acknowledged). */
async function addFa(iconify = '{"v":1}') {
  const adding = client.addIconPack('fa', iconify);
  current().ackPack();
  expect((await adding).ok).toBe(true);
}
/** Crashes the last render and starts the new Worker, acknowledging the
 * replay of each registered pack. */
function crashAndRestart(replays: number) {
  current().crash();
  current().ready();
  for (let i = 0; i < replays; i++) current().ackPack();
}

beforeEach(() => {
  FakeWorker.all = [];
  (globalThis as unknown as { Worker: unknown }).Worker = FakeWorker;
  states = [];
  client = new RenderClient({ state: (s) => states.push(s) });
});

test('renders wait for the engine; a waiting preview is superseded, the in-flight one resolves', async () => {
  const a = track('a');
  expect(sources()).toEqual([]);
  current().ready();
  expect(sources()).toEqual(['a']);
  const b = track('b');
  const c = track('c');
  await settle();
  expect(b.result).toEqual({ kind: 'superseded' });
  current().rendered();
  await settle();
  // `a` gets its own result although `c` waits; then `c` goes out.
  expect(a.result).toEqual({ kind: 'rendered', ms: 1, detected: null, svg: '<svg a/>', warnings: [] });
  expect(sources()).toEqual(['a', 'c']);
  current().rendered();
  await settle();
  expect(c.result).toEqual({ kind: 'rendered', ms: 1, detected: null, svg: '<svg c/>', warnings: [] });
});

test('exports and previews never replace each other', async () => {
  current().ready();
  track('a'); // in flight
  const b = track('b'); // a waiting preview
  const exported = track('x', true);
  const c = track('c'); // replaces b, not the export
  await settle();
  expect(b.result).toEqual({ kind: 'superseded' });
  expect(exported.result).toBeNull();
  current().rendered(); // a
  current().rendered(); // x
  current().rendered(); // c
  await settle();
  expect(sources()).toEqual(['a', 'x', 'c']);
  expect(exported.result).toMatchObject({ kind: 'rendered', svg: '<svg x/>' });
  expect(c.result).toMatchObject({ kind: 'rendered', svg: '<svg c/>' });
});

test('a crash replaces the Worker and does not resend the crashing input', async () => {
  current().ready();
  const boom = track('boom');
  const first = current();
  first.crash();
  await settle();
  expect(boom.result).toEqual({ kind: 'crashed', message: 'panicked' });
  expect(first.terminated).toBe(true);
  expect(FakeWorker.all).toHaveLength(2);
  current().ready();
  // The page renders the same input again when the engine is ready again.
  expect(await client.render('boom', OPTIONS)).toEqual({ kind: 'crashed', message: 'panicked' });
  expect(sources()).toEqual([]);
  track('fixed');
  expect(sources()).toEqual(['fixed']);
  expect(states.map((s) => s.status)).toEqual(['loading', 'ready', 'restarting', 'loading', 'ready']);
});

test('the crashing input stays blocked when it waits again behind itself', async () => {
  current().ready();
  track('A');
  track('B');
  const again = track('A'); // edited away and back while A renders
  current().crash();
  await settle();
  expect(again.result?.kind).toBe('crashed');
  current().ready();
  expect(sources()).toEqual([]);
});

test('a pack replaced under the same name unblocks the crashed input', async () => {
  current().ready();
  await addFa();
  track('x');
  crashAndRestart(1);
  expect((await client.render('x', OPTIONS)).kind).toBe('crashed');
  await addFa('{"v":2}');
  track('x');
  expect(sources()).toEqual(['x']);
});

test('pack operations go one at a time and renders wait for them', async () => {
  current().ready();
  const v1 = client.addIconPack('fa', '{"v":1}');
  const v2 = client.addIconPack('fa', '{"v":2}');
  track('x');
  expect(current().sent.map((m) => m.type)).toEqual(['iconPack']);
  current().ackPack();
  expect(current().sent.map((m) => m.type)).toEqual(['iconPack', 'iconPack']);
  current().ackPack(false); // v2 is invalid: the Worker keeps v1
  expect(await v1).toEqual({ ok: true, icons: 1 });
  expect(await v2).toEqual({ ok: false, message: 'bad pack' });
  expect(sources()).toEqual(['x']);
  // x crashes with v1; the new Worker gets v1 back, and x stays blocked.
  current().crash();
  current().ready();
  expect(current().last('iconPack').iconify).toBe('{"v":1}');
  current().ackPack();
  expect((await client.render('x', OPTIONS)).kind).toBe('crashed');
});

test('a replacement queued during the crashing render applies after the replay', async () => {
  current().ready();
  await addFa();
  track('x');
  // A replacement waits while x renders; x crashes before it is sent.
  const v2 = client.addIconPack('fa', '{"v":2}');
  current().crash();
  current().ready();
  // The new Worker gets v1 back first, acknowledged, then the queued v2.
  expect(current().sent.map((m) => m.type === 'iconPack' && m.iconify)).toEqual(['{"v":1}']);
  current().ackPack();
  expect(current().sent.map((m) => m.type === 'iconPack' && m.iconify)).toEqual(['{"v":1}', '{"v":2}']);
  track('x');
  expect(sources()).toEqual([]);
  current().ackPack();
  expect((await v2).ok).toBe(true);
  // With v2, x is a new input.
  expect(sources()).toEqual(['x']);
});

test('a retry waiting behind pending pack changes survives the crash', async () => {
  current().ready();
  await addFa();
  track('x'); // in flight, with fa
  client.removeIconPack('fa');
  const retry = track('x'); // queued: it renders without fa once the removal applies
  current().crash();
  await settle();
  expect(retry.result).toBeNull();
  current().ready();
  current().ackPack(); // the replay of fa
  current().ackPack(); // the removal
  expect(sources()).toEqual(['x']);
});

test('a pending pack removal can unblock the crashed input', async () => {
  current().ready();
  await addFa();
  track('x');
  crashAndRestart(1); // x crashed with fa
  track('y'); // a slow render
  client.removeIconPack('fa');
  // fa's removal is still pending: x may render without it, so it waits.
  const x = track('x');
  current().rendered(); // y
  current().ackPack(); // the removal
  await settle();
  expect(x.result).toBeNull();
  expect(sources()).toEqual(['y', 'x']);
});

test('a request that waited and is still the crashed input reports it', async () => {
  current().ready();
  await addFa();
  track('x');
  crashAndRestart(1);
  void client.addIconPack('other', '{}');
  const x = track('x'); // a pack add is pending
  current().ackPack(false); // the add fails: the packs are unchanged
  await settle();
  expect(sources()).toEqual([]);
  expect(x.result).toEqual({ kind: 'crashed', message: 'panicked' });
});

test('a blocked request does not stop the queue behind it', async () => {
  current().ready();
  await addFa();
  track('x');
  crashAndRestart(1); // x crashed with fa
  void client.addIconPack('other', '{}');
  const x = track('x'); // waits for the add
  const exported = track('e', true);
  current().ackPack(false); // the add fails: x is still the crashed input
  await settle();
  expect(x.result?.kind).toBe('crashed');
  expect(sources()).toEqual(['e']);
  current().rendered();
  await settle();
  expect(exported.result?.kind).toBe('rendered');
});

test('replays queued for a crashed Worker are not sent again', async () => {
  current().ready();
  void client.addIconPack('a', '{}');
  current().ackPack();
  void client.addIconPack('b', '{}');
  current().ackPack();
  track('x');
  current().crash();
  current().ready(); // replays a, then b
  current().crash(true); // a's replay crashes: a is dropped, b still queued
  current().ready(); // replays b only
  expect(current().sent.map((m) => m.type === 'iconPack' && m.name)).toEqual(['b']);
  current().crash(true); // b's replay crashes: b is dropped
  current().ready();
  expect(current().sent.filter((m) => m.type === 'iconPack')).toHaveLength(0);
});

test('a pack whose replay crashes the new Worker is dropped', async () => {
  current().ready();
  await addFa();
  track('x');
  current().crash();
  current().ready();
  const waiting = track('y'); // waits for the replay
  current().crash(true); // the replay of fa crashes
  current().ready();
  // No replay this time: fa is gone, and y renders.
  expect(current().sent.filter((m) => m.type === 'iconPack')).toHaveLength(0);
  expect(sources()).toEqual(['y']);
  current().rendered();
  await settle();
  expect(waiting.result?.kind).toBe('rendered');
});

test('a pack removed while it is being added stays removed', async () => {
  current().ready();
  const adding = client.addIconPack('fa', '{"prefix":"fa"}');
  client.removeIconPack('fa');
  current().ackPack(); // the add
  current().ackPack(); // the remove
  expect((await adding).ok).toBe(false);
  // A crash and a new Worker: nothing to replay.
  track('x');
  current().crash();
  current().ready();
  expect(current().sent.filter((m) => m.type === 'iconPack')).toHaveLength(0);
});

test('a Worker that fails to load reports it and settles every request', async () => {
  const a = track('a');
  current().onerror?.({ message: 'syntax error', preventDefault() {} } as ErrorEvent);
  await settle();
  expect(states.at(-1)).toEqual({ status: 'failed', message: 'syntax error; reload the page' });
  expect(a.result).toEqual({ kind: 'crashed', message: 'syntax error; reload the page' });
  expect(await client.render('b', OPTIONS)).toEqual({ kind: 'crashed', message: 'syntax error; reload the page' });
});

test('a Worker failing after start settles the render and the pack requests', async () => {
  current().ready();
  const a = track('a');
  const adding = client.addIconPack('fa', '{}');
  current().onerror?.({ message: 'gone', preventDefault() {} } as ErrorEvent);
  await settle();
  expect(a.result).toEqual({ kind: 'crashed', message: 'gone; reload the page' });
  expect(await adding).toEqual({ ok: false, message: 'gone; reload the page' });
});

test('each Worker starts with the fallback font setting', () => {
  expect(current().init).toEqual({ type: 'init', fallbackFonts: false });
});

test('switching the fallback fonts starts a new Worker and sends the render in flight again', async () => {
  current().ready();
  await addFa();
  const x = track('x');
  const first = current();
  client.setFallbackFonts(true);
  expect(first.terminated).toBe(true);
  expect(current().init).toEqual({ type: 'init', fallbackFonts: true });
  current().ready();
  current().ackPack(); // the replay of fa
  expect(sources()).toEqual(['x']);
  current().rendered();
  await settle();
  expect(x.result?.kind).toBe('rendered');
  client.setFallbackFonts(true); // unchanged: no restart
  expect(FakeWorker.all).toHaveLength(2);
});

test("a replaced Worker's late messages are ignored", async () => {
  current().ready();
  const x = track('x');
  const old = current();
  client.setFallbackFonts(true);
  old.crash(); // queued before the termination
  old.reply({ type: 'initError', message: 'late' });
  expect(FakeWorker.all).toHaveLength(2);
  current().ready();
  expect(sources()).toEqual(['x']);
  current().rendered();
  await settle();
  expect(x.result?.kind).toBe('rendered');
  expect(states.at(-1)?.status).toBe('ready');
});

test('an input that crashed may render with the other font set', async () => {
  current().ready();
  track('x');
  crashAndRestart(0);
  expect((await client.render('x', OPTIONS)).kind).toBe('crashed');
  client.setFallbackFonts(true);
  current().ready();
  track('x');
  expect(sources()).toEqual(['x']);
});

test('dispose settles everything outstanding', async () => {
  current().ready();
  const a = track('a');
  const b = track('b', true);
  const adding = client.addIconPack('fa', '{}');
  client.dispose();
  await settle();
  expect(a.result).toEqual({ kind: 'crashed', message: 'the engine was shut down' });
  expect(b.result).toEqual({ kind: 'crashed', message: 'the engine was shut down' });
  expect((await adding).ok).toBe(false);
  expect((await client.render('c', OPTIONS)).kind).toBe('crashed');
  expect(current().terminated).toBe(true);
});

test('a timed-out preview restarts with its packs and the same input can be exported', async () => {
  current().ready();
  const added = client.addIconPack('fa', '{}');
  current().ackPack();
  expect((await added).ok).toBe(true);
  const preview = client.render('slow', OPTIONS);
  const exported = client.render('slow', OPTIONS, true);
  current().reply({ type: 'timedOut', reqId: current().renders()[0]!.reqId });
  expect(await preview).toEqual({ kind: 'timedOut' });
  current().ready();
  expect(current().renders()).toHaveLength(0);
  current().ackPack();
  current().rendered();
  expect((await exported).kind).toBe('rendered');
});

test('cancelling an active export releases the renderer and keeps the next preview', async () => {
  current().ready();
  const cancel = new AbortController();
  const exporting = client.render('large', OPTIONS, true, cancel.signal);
  const waiting = client.render('edit', OPTIONS);
  cancel.abort();
  expect(await exporting).toEqual({ kind: 'superseded' });
  current().ready();
  current().rendered();
  expect((await waiting).kind).toBe('rendered');
});
