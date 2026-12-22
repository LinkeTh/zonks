// Mermaid completion (`bun test src`): headers, family keywords, directions,
// shape names, document ids, and the places it stays quiet.
import { expect, test } from 'bun:test';
import { CompletionContext } from '@codemirror/autocomplete';
import { EditorState } from '@codemirror/state';
import { readFileSync } from 'node:fs';
import { detect, initSync } from 'zonks-wasm/zonks_wasm.js';
import { DESCRIBED, HEADERS } from './diagram-types';
import { family, mermaidCompletions } from './completion';

/** The completions at `|` in `text`, or null. */
function complete(text: string, explicit = false) {
  const pos = text.indexOf('|');
  const state = EditorState.create({ doc: text.slice(0, pos) + text.slice(pos + 1) });
  const result = mermaidCompletions(new CompletionContext(state, pos, explicit));
  return result && { from: result.from, labels: result.options.map((o) => o.label) };
}

test('the first line offers the headers', () => {
  const result = complete('seq|');
  expect(result?.from).toBe(0);
  expect(result?.labels).toContain('sequenceDiagram');
  expect(result?.labels).toContain('flowchart');
});

test('comments and frontmatter before the header are skipped', () => {
  expect(complete('%% a note\nfl|')?.labels).toContain('flowchart');
  expect(complete('---\ntitle: x\n---\nfl|')?.labels).toContain('flowchart');
  expect(complete('---\nti|\n---\nflowchart LR')).toBeNull();
});

test('the family decides the keywords', () => {
  const flow = complete('flowchart LR\n    A --> B\n    sub|')!.labels;
  expect(flow).toContain('subgraph');
  expect(flow).not.toContain('participant');
  const sequence = complete('sequenceDiagram\n    par|')!.labels;
  expect(sequence).toContain('participant');
  expect(sequence).not.toContain('subgraph');
  expect(complete('stateDiagram-v2\n    s|')!.labels).toContain('state');
  expect(complete('gitGraph\n    ch|')!.labels).toContain('cherry-pick');
});

test('directions after the header and `direction`', () => {
  expect(complete('flowchart |', true)?.labels).toEqual(['LR', 'RL', 'TB', 'TD', 'BT']);
  expect(complete('flowchart TD\n    subgraph a\n        direction L|')?.labels).toContain('LR');
});

test('shape names inside @{ shape: … }', () => {
  const result = complete('flowchart LR\n    A@{ shape: cy|');
  expect(result?.labels).toContain('cyl');
  expect(result?.labels).toContain('lean-r');
  expect(result?.from).toBe('flowchart LR\n    A@{ shape: '.length);
});

test('ids already in the document, without keywords, labels or the word typed', () => {
  const labels = complete('flowchart LR\n    Start[Begin here] --> Check{Valid?}\n    Check -- yes --> Done\n    Ch|')!.labels;
  expect(labels).toContain('Start');
  expect(labels).toContain('Check');
  expect(labels).toContain('Done');
  expect(labels).not.toContain('Begin');
  expect(labels).not.toContain('Valid');
  expect(labels).not.toContain('Ch');
  expect(labels).not.toContain('flowchart');
  const sequence = complete('sequenceDiagram\n    participant Alice\n    Alice->>Bob: Hi\n    B|')!.labels;
  expect(sequence).toContain('Alice');
  expect(sequence).toContain('Bob');
});

test('after an arrow only the word after it is replaced', () => {
  expect(complete('flowchart LR\n    A --> B\n    A-->B|')?.from).toBe('flowchart LR\n    A --> B\n    A-->'.length);
});

test('quiet in strings, comments, without a word, and on the header line after its first word', () => {
  expect(complete('flowchart LR\n    A["lab|')).toBeNull();
  expect(complete('flowchart LR\n    %% sub|')).toBeNull();
  expect(complete('flowchart LR\n    A --> |')).toBeNull();
  expect(complete('sequenceDiagram tit|')).toBeNull();
});

test('Ctrl+Space completes without a word', () => {
  expect(complete('flowchart LR\n    A --> |', true)?.labels).toContain('A');
});

test('family of a header line', () => {
  expect(family('graph TD')).toBe('flowchart');
  expect(family('  stateDiagram-v2')).toBe('state');
  expect(family('C4Context')).toBe('c4');
  expect(family('block-beta')).toBe('block');
  expect(family('kanban')).toBe('kanban');
  expect(family('nonsense')).toBeNull();
});

test('ids leave out message texts, styles, edge texts and colours', () => {
  const labels = complete('sequenceDiagram\n    Alice->>Bob: Hello there world\n    B|')!.labels;
  expect(labels).toContain('Alice');
  expect(labels).toContain('Bob');
  for (const word of ['Hello', 'there', 'world']) expect(labels).not.toContain(word);
  const flow = complete('flowchart LR\n    Start -- yes --> Done\n    classDef hot fill:#f9f\n    style Start stroke:#333\n    S|')!.labels;
  expect(flow).toContain('Start');
  expect(flow).toContain('Done');
  for (const word of ['yes', 'fill', 'f9f', 'stroke', 'hot']) expect(flow).not.toContain(word);
});

test('the word as typed is not offered; multi-word keywords are single words', () => {
  expect(complete('flowchart LR\n    Beta --> B\n    Beta|')!.labels).not.toContain('Beta');
  const sequence = complete('sequenceDiagram\n    Note le|')!.labels;
  expect(sequence).toContain('left');
  expect(sequence).not.toContain('left of');
});

test('quiet inside unquoted labels and sequence messages', () => {
  expect(complete('flowchart LR\n    A[Some te|')).toBeNull();
  expect(complete('flowchart LR\n    A -->|lab|')).toBeNull();
  expect(complete('sequenceDiagram\n    Alice->>Bob: hel|')).toBeNull();
});

test('ids are skipped above the scan limit', () => {
  const big = 'flowchart LR\n' + '    Node1 --> Node2\n'.repeat(20_000) + '    No|';
  const labels = complete(big)!.labels;
  expect(labels).not.toContain('Node1');
});

test('ids after dash links and ER cardinalities', () => {
  const flow = complete('flowchart LR\n    A---Bob\n    A-.-Cat\n    x|')!.labels;
  expect(flow).toContain('Bob');
  expect(flow).toContain('Cat');
  // `|` marks the cursor, so this cardinality has none.
  const er = complete('erDiagram\n    CUSTOMER }o--o{ ORDER : places\n    O|')!.labels;
  expect(er).toContain('CUSTOMER');
  expect(er).toContain('ORDER');
});

// The engine built by `cargo xtask wasm build`: its detectors decide what a header is.
initSync({ module: readFileSync(new URL('../../../target/wasm-pkg/zonks_wasm_bg.wasm', import.meta.url)) });
const detected = (header: string) => (detect(header) as { family: string } | null)?.family;

test('the headers are the ones the engine detects, each type offered and named', () => {
  const offered = new Set(HEADERS.map(([name]) => name));
  const types = new Set<string>();
  for (const [name] of HEADERS) {
    const type = detected(name);
    expect(DESCRIBED, name).toContain(type!);
    types.add(type!);
    // A header that also stands without its `-beta` is offered bare.
    const bare = name.replace(/-beta$/, '');
    if (detected(bare) === type) expect(offered, name).toContain(bare);
  }
  expect(offered.size).toBe(HEADERS.length);
  // Every named type has a header, but for the alias and the debugging one.
  expect(DESCRIBED.filter((type) => !types.has(type))).toEqual(['flowchart-elk', 'info']);
});

test('bare Mermaid 13 headers share the keywords of their -beta forms', () => {
  for (const name of ['architecture', 'radar', 'treemap', 'venn', 'wardley', 'swimlane', 'usecase', 'cynefin', 'treeView']) {
    expect(family(name), name).not.toBeNull();
    expect(family(name), name).toBe(family(`${name}-beta`));
  }
  expect(complete('architecture\n    ser|')!.labels).toContain('service');
  expect(complete('c4-beta\n    soft|')!.labels).toContain('softwareSystem');
  expect(complete('usecase\n    sys|')!.labels).toContain('systemBoundary');
  expect(family('yaml')).toBe('json');
});

test('an embedded block completes as its own diagram', () => {
  const host = 'flowchart LR\n    A --> flow\n    mermaid flow["Login {"] {\n';
  expect(complete('flowchart LR\n    mer|')!.labels).toContain('mermaid');
  expect(complete('stateDiagram-v2\n    mer|')!.labels).toContain('mermaid');
  expect(complete('agentflow\n    mer|')!.labels).not.toContain('mermaid');
  // Its first line is a header, whether or not the block is closed yet.
  expect(complete(`${host}        seq|`)!.labels).toContain('sequenceDiagram');
  expect(complete(`${host}        seq|\n    }`)!.labels).toContain('sequenceDiagram');
  expect(complete(`${host}        ---\n        ti|\n        ---\n    }`)).toBeNull();
  const inner = complete(`${host}        sequenceDiagram\n        Alice->>Bob: Hi\n        par|\n    }\n    A --> Later`)!.labels;
  expect(inner).toContain('participant');
  expect(inner).toContain('Alice');
  for (const word of ['subgraph', 'flow', 'Later']) expect(inner).not.toContain(word);
  // After the block, the host again, without the block's names.
  const after = complete(`${host}        stateDiagram-v2\n        state Deep {\n            In --> Out\n        }\n    }\n    sub|`)!.labels;
  expect(after).toContain('subgraph');
  expect(after).toContain('flow');
  for (const word of ['Deep', 'In', 'Out', 'fork']) expect(after).not.toContain(word);
});
