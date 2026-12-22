// Mermaid completion for CodeMirror: diagram headers on the first line, then
// the detected family's keywords, directions, flowchart shape names inside
// `@{ shape: … }` and the ids already in the diagram; inside an embedded
// `mermaid id {` block, those of the block's diagram. Line-based and
// tolerant of incomplete input, like the highlighter; it is not a parser.
// Never inside quoted strings, `%%` comments or the frontmatter.

import { acceptCompletion, autocompletion, closeCompletion, moveCompletionSelection, startCompletion, type Completion, type CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
import { type Extension, Prec, type Text } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import { HEADER_NAMES, HEADERS } from "./diagram-types";

const COMMON = ["title", "accTitle", "accDescr"];

/** Keywords by family (the header's family, see `family`). */
const KEYWORDS: Record<string, string[]> = {
  flowchart: ["subgraph", "end", "direction", "classDef", "class", "style", "linkStyle", "click", "callback", "href", "call", "mermaid"],
  sequence: ["participant", "actor", "as", "alt", "else", "opt", "loop", "par", "and", "critical", "break", "rect",
    "Note", "note", "over", "left", "right", "of", "activate", "deactivate", "autonumber", "box", "create", "destroy", "end", "link", "links"],
  class: ["class", "namespace", "direction", "classDef", "style", "cssClass", "click", "callback", "link", "note", "for", "<<interface>>", "<<abstract>>", "<<enumeration>>"],
  state: ["state", "direction", "note", "end", "left", "right", "of", "<<fork>>", "<<join>>", "<<choice>>", "classDef", "class", "style", "as", "[*]", "mermaid"],
  er: ["direction", "style", "classDef", "class", "PK", "FK", "UK"],
  gantt: ["dateFormat", "axisFormat", "tickInterval", "excludes", "includes", "todayMarker", "weekday", "section", "done", "active", "crit", "milestone", "after", "until"],
  gitGraph: ["commit", "branch", "checkout", "switch", "merge", "cherry-pick", "id:", "tag:", "type:", "order:", "NORMAL", "REVERSE", "HIGHLIGHT"],
  journey: ["section"],
  timeline: ["section"],
  pie: ["showData"],
  mindmap: ["root", "::icon("],
  kanban: [],
  requirement: ["requirement", "functionalRequirement", "interfaceRequirement", "performanceRequirement",
    "physicalRequirement", "designConstraint", "element", "id:", "text:", "risk:", "verifymethod:", "type:", "docref:",
    "satisfies", "traces", "contains", "derives", "verifies", "refines", "copies"],
  quadrant: ["x-axis", "y-axis", "quadrant-1", "quadrant-2", "quadrant-3", "quadrant-4"],
  xychart: ["x-axis", "y-axis", "bar", "line", "horizontal"],
  block: ["columns", "block", "end", "space", "classDef", "class", "style"],
  architecture: ["group", "service", "junction", "in"],
  c4: ["Person", "Person_Ext", "System", "System_Ext", "SystemDb", "SystemQueue", "Container", "ContainerDb", "Component",
    "Boundary", "System_Boundary", "Enterprise_Boundary", "Container_Boundary", "Rel", "BiRel", "Rel_U", "Rel_D", "Rel_L", "Rel_R",
    "UpdateElementStyle", "UpdateRelStyle", "UpdateLayoutConfig"],
  c4beta: ["person", "softwareSystem", "container", "component", "group", "deploymentNode", "infrastructureNode",
    "instances", "direction", "legend", "on", "off", "style"],
  usecase: ["actor", "systemBoundary", "end", "direction", "note", "for", "<<include>>", "<<extend>>", "classDef", "class", "style"],
  json: ["direction", "classDef", "class", "style"],
};

const DIRECTIONS = ["LR", "RL", "TB", "TD", "BT"];

/** Mermaid's flowchart shape names for `@{ shape: … }`, aliases included. */
const SHAPES = (
  "rect proc process rectangle rounded event stadium terminal pill fr-rect subprocess subproc framed-rectangle " +
  "subroutine cyl db database cylinder datastore data-store folder directory bucket console browser person circle circ " +
  "bang cloud diam decision diamond question hex hexagon prepare lean-r lean-right in-out lean-l lean-left out-in " +
  "trap-b priority trapezoid-bottom trapezoid trap-t manual trapezoid-top inv-trapezoid dbl-circ double-circle " +
  "doublecircle text notch-rect card notched-rectangle lin-rect lined-rectangle lined-process lin-proc shaded-process " +
  "sm-circ start small-circle fr-circ stop framed-circle fork join hourglass collate brace comment brace-l brace-r " +
  "braces bolt com-link lightning-bolt doc document delay half-rounded-rectangle h-cyl das horizontal-cylinder lin-cyl " +
  "disk lined-cylinder curv-trap curved-trapezoid display div-rect div-proc divided-rectangle divided-process tri " +
  "extract triangle win-pane internal-storage window-pane f-circ junction filled-circle notch-pent loop-limit " +
  "notched-pentagon flip-tri manual-file flipped-triangle sl-rect manual-input sloped-rectangle docs documents st-doc " +
  "stacked-document st-rect procs processes stacked-rectangle bow-rect stored-data bow-tie-rectangle cross-circ summary " +
  "crossed-circle tag-doc tagged-document tag-rect tagged-rectangle tag-proc tagged-process flag paper-tape lin-doc " +
  "lined-document icon image"
).split(" ");

const ALL_KEYWORDS = new Set([...HEADER_NAMES, ...COMMON, ...DIRECTIONS, ...Object.values(KEYWORDS).flat()]);

/** The family a header line names, or `null`. */
export function family(header: string): string | null {
  const word = /^\s*([\w-]+)/.exec(header)?.[1];
  if (!word) return null;
  const bare = word.replace(/-beta$/, "");
  if (["graph", "flowchart", "swimlane", "agentflow"].includes(bare)) return "flowchart";
  if (word === "c4-beta") return "c4beta";
  if (word.startsWith("C4")) return "c4";
  if (bare === "yaml") return "json";
  if (bare.startsWith("railroad")) return "railroad";
  const map: Record<string, string> = {
    sequenceDiagram: "sequence", classDiagram: "class", stateDiagram: "state", "stateDiagram-v2": "state",
    erDiagram: "er", gitGraph: "gitGraph", quadrantChart: "quadrant", requirementDiagram: "requirement",
  };
  return map[bare] ?? (HEADER_NAMES.has(word) ? bare : null);
}

/** The diagrams that may hold embedded ones (`mermaid id["Title"] {` … `}`). */
const HOST = /^\s*(flowchart|graph|swimlane(-beta)?|stateDiagram(-v2)?)\b/;
/** A block's opener line, as the engine reads it (`embed::opener`). */
const OPENER = /^[ \t]*mermaid[ \t]+[^\s{].*\{[ \t]*$/;

/** The line that closes the block opened on line `opener`, or one past the
 * last line (`embed::closing_line`): a line starting with `}` closes a
 * level, one ending in `{` outside a string opens one. */
function closingLine(doc: Text, opener: number): number {
  let depth = 1;
  for (let n = opener + 1; n <= doc.lines; n++) {
    const text = doc.line(n).text.trim();
    if (text.startsWith("%%")) continue;
    if (text.startsWith("}") && --depth === 0) return n;
    if (text.replace(/"[^"]*"?/g, " ").endsWith("{")) depth++;
  }
  return doc.lines + 1;
}

interface Scope {
  /** The number of the header line, or `null` if there is none before the
   * line looked for. */
  header: number | null;
  /** The line looked for is inside the frontmatter. */
  inFrontmatter: boolean;
  /** The line after the diagram's last. */
  end: number;
}

/** The innermost diagram line `upTo` (1-based) is in: the document's own, or
 * an embedded block's. It starts on line `start`. */
function scope(doc: Text, upTo: number, start = 1, end = doc.lines + 1): Scope {
  let frontmatter = false;
  for (let n = start; n < upTo; n++) {
    const text = doc.line(n).text;
    if (/^\s*---\s*$/.test(text) && (frontmatter || n === start)) { frontmatter = !frontmatter; continue; }
    if (frontmatter || /^\s*(%%.*)?$/.test(text)) continue;
    if (HOST.test(text) && doc.length <= SCAN_LIMIT) {
      for (let k = n + 1; k < upTo; k++) {
        if (!OPENER.test(doc.line(k).text)) continue;
        const close = closingLine(doc, k);
        if (close > upTo) return scope(doc, upTo, k + 1, close);
        k = close;
      }
    }
    return { header: n, inFrontmatter: false, end };
  }
  return { header: null, inFrontmatter: frontmatter, end };
}

/** Above this size the document's ids are not offered and embedded blocks
 * not looked for (the scans and the option list would lag on the big
 * diagrams). */
const SCAN_LIMIT = 256 * 1024;

/** Lines that name no new ids: styles, titles, sections and the like. */
const NO_IDS = /^\s*(classDef|style|linkStyle|click|title|accTitle|accDescr|section|dateFormat|axisFormat|excludes|includes|todayMarker|tickInterval|weekday)\b/;

/** The ids per document version and header line, computed once. */
const idCache = new WeakMap<Text, Map<number, string[]>>();

/** The ids in the diagram (not in the blocks embedded in it): its words
 * outside strings, comments, labels, `:` texts (messages, members, ER
 * labels), edge texts and `#` colours, minus keywords. */
function ids(doc: Text, header: number, end: number): string[] {
  const cache = idCache.get(doc) ?? new Map<number, string[]>();
  idCache.set(doc, cache);
  const cached = cache.get(header);
  if (cached) return cached;
  const host = HOST.test(doc.line(header).text);
  const found = new Set<string>();
  if (doc.length <= SCAN_LIMIT) {
    for (let n = header + 1; n < end; n++) {
      const raw = doc.line(n).text;
      if (host && OPENER.test(raw)) n = closingLine(doc, n);
      if (NO_IDS.test(raw)) continue;
      const text = raw.replace(/%%.*$/, "").replace(/"[^"]*"?/g, " ")
        // ER cardinalities (`||--o{`) before labels, whose openers they share.
        .replace(/[|o}][|o]?(--|\.\.)[|o][|o{]?/g, " -- ")
        .replace(/(\[|\(|\{|\|)[^\]\)\}\|]*[\]\)\}\|]?/g, " ")
        .replace(/(?<![:]):(?!:).*$/, " ")
        .replace(/(--|==)\s+[^-=>]*?\s+(?=[-=.]{2,})/g, " ")
        .replace(/#[\w]+/g, " ");
      // After a link too: `A---B`, `A-.-B`, `A--oB`.
      for (const match of text.matchAll(/(?<![\w.:]|\w-)[A-Za-z_][\w]*(?![\w(])/g)) {
        if (!ALL_KEYWORDS.has(match[0])) found.add(match[0]);
      }
    }
  }
  const list = [...found];
  cache.set(header, list);
  return list;
}

/** Inside an unquoted label (`[…`, `(…`, `|…|`, `{…`) on this line. */
const inLabel = (before: string) => /[[(|{][^\])|}]*$/.test(before.replace(/"[^"]*"/g, ""));

const options = (labels: string[], type: string, boost = 0): Completion[] =>
  labels.map((label) => ({ label, type, boost }));

/** The completion source: see the module comment. */
export function mermaidCompletions(context: CompletionContext): CompletionResult | null {
  const { state, pos } = context;
  const line = state.doc.lineAt(pos);
  const before = line.text.slice(0, pos - line.from);
  // Inside a comment, or an open quoted string.
  if (/%%/.test(before) || (before.match(/"/g)?.length ?? 0) % 2 === 1) return null;
  // The word being typed: `<<fork>>`, `[*]`, `id:` and `left of` count.
  const word = context.matchBefore(/<<\w*>{0,2}|\[\*?\]?|\w+(?:-\w+)*[-:]?/);
  if (!(word && /\w/.test(word.text)) && !context.explicit) return null;
  const from = word?.from ?? pos;

  const { header, inFrontmatter, end } = scope(state.doc, line.number);
  if (inFrontmatter) return null;
  if (header === null) {
    // This line is the header: the directions after `flowchart`/`graph`.
    if (/^\s*(flowchart|graph|swimlane(-beta)?)\s+\w*$/.test(before)) return { from, options: options(DIRECTIONS, "constant"), validFor: /^\w*$/ };
    if (/\S\s/.test(before.trimStart())) return null;
    return {
      from,
      options: HEADERS.map(([label, detail]) => ({ label, detail, type: "keyword" })),
      validFor: /^[\w-]*$/,
    };
  }

  const kind = family(state.doc.line(header).text);
  // `@{ shape: …`: the shape names.
  if (kind === "flowchart" && /@\{[^}]*\bshape\s*:\s*[\w-]*$/.test(before)) {
    const start = pos - (/[\w-]*$/.exec(before)?.[0].length ?? 0);
    return { from: start, options: options(SHAPES, "type"), validFor: /^[\w-]*$/ };
  }
  if (inLabel(before)) return null;
  // Message, member and relation texts after `:`.
  if (kind !== "flowchart" && kind !== "gitGraph" && kind !== "requirement" && /(?<!:):(?!:)/.test(before) && !/\w:$/.test(word?.text ?? "")) return null;
  if (/\bdirection\s+\w*$/.test(before)) return { from, options: options(DIRECTIONS, "constant"), validFor: /^\w*$/ };
  // The flowchart family's agentflow holds no blocks.
  const host = HOST.test(state.doc.line(header).text);
  const keywords = (KEYWORDS[kind ?? ""] ?? []).filter((word) => word !== "mermaid" || host);
  return {
    from,
    options: [
      ...options(keywords, "keyword", 1),
      ...options(COMMON, "keyword"),
      // Not the word as typed: Tab would only accept what is there.
      ...options(ids(state.doc, header, end).filter((id) => id !== word?.text), "variable", 2),
    ],
    validFor: /^\w*$/,
  };
}

/** Completion for the editor (Ctrl+Space opens it anywhere). Tab accepts
 * (and indents when no list is open); Enter always starts a new line, as
 * most Mermaid lines end in an id the list would otherwise replace. */
export const mermaidCompletion: Extension = [
  autocompletion({ override: [mermaidCompletions], defaultKeymap: false }),
  Prec.highest(keymap.of([
    { key: "Ctrl-Space", run: startCompletion },
    { key: "Escape", run: closeCompletion },
    { key: "ArrowDown", run: moveCompletionSelection(true) },
    { key: "ArrowUp", run: moveCompletionSelection(false) },
    { key: "PageDown", run: moveCompletionSelection(true, "page") },
    { key: "PageUp", run: moveCompletionSelection(false, "page") },
    { key: "Tab", run: acceptCompletion },
  ])),
];
