// Mermaid completion for CodeMirror: diagram headers on the first line, then
// the detected family's keywords, directions, flowchart shape names inside
// `@{ shape: … }` and the ids already in the document. Line-based and
// tolerant of incomplete input, like the highlighter; it is not a parser.
// Never inside quoted strings, `%%` comments or the frontmatter.

import { acceptCompletion, autocompletion, closeCompletion, moveCompletionSelection, startCompletion, type Completion, type CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
import { type Extension, Prec, type Text } from "@codemirror/state";
import { keymap } from "@codemirror/view";

/** Diagram headers and what they draw. */
const HEADERS: [string, string][] = [
  ["flowchart", "flowchart"], ["graph", "flowchart"], ["sequenceDiagram", "sequence"],
  ["classDiagram", "class"], ["stateDiagram-v2", "state"], ["stateDiagram", "state"],
  ["erDiagram", "entity relationship"], ["pie", "pie chart"], ["gantt", "Gantt chart"],
  ["mindmap", "mindmap"], ["timeline", "timeline"], ["journey", "user journey"],
  ["gitGraph", "Git graph"], ["quadrantChart", "quadrant chart"], ["xychart", "XY chart"],
  ["xychart-beta", "XY chart"], ["sankey", "Sankey"], ["sankey-beta", "Sankey"],
  ["block", "block"], ["block-beta", "block"], ["packet", "packet"], ["packet-beta", "packet"],
  ["architecture-beta", "architecture"], ["kanban", "kanban"], ["radar-beta", "radar"],
  ["treemap-beta", "treemap"], ["requirementDiagram", "requirement"],
  ["C4Context", "C4 context"], ["C4Container", "C4 container"], ["C4Component", "C4 component"],
  ["C4Dynamic", "C4 dynamic"], ["C4Deployment", "C4 deployment"], ["zenuml", "ZenUML"],
  ["swimlane-beta", "swimlane"], ["venn-beta", "Venn"], ["wardley-beta", "Wardley map"],
  ["ishikawa-beta", "Ishikawa"], ["cynefin-beta", "Cynefin"], ["treeView-beta", "tree view"],
  ["railroad-beta", "railroad"], ["eventmodeling", "event modeling"], ["agentflow", "agent flow"],
];

const COMMON = ["title", "accTitle", "accDescr"];

/** Keywords by family (the header's family, see `family`). */
const KEYWORDS: Record<string, string[]> = {
  flowchart: ["subgraph", "end", "direction", "classDef", "class", "style", "linkStyle", "click", "callback", "href", "call"],
  sequence: ["participant", "actor", "as", "alt", "else", "opt", "loop", "par", "and", "critical", "break", "rect",
    "Note", "note", "over", "left", "right", "of", "activate", "deactivate", "autonumber", "box", "create", "destroy", "end", "link", "links"],
  class: ["class", "namespace", "direction", "classDef", "style", "cssClass", "click", "callback", "link", "note", "for", "<<interface>>", "<<abstract>>", "<<enumeration>>"],
  state: ["state", "direction", "note", "end", "left", "right", "of", "<<fork>>", "<<join>>", "<<choice>>", "classDef", "class", "style", "as", "[*]"],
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

const HEADER_NAMES = new Set(HEADERS.map(([name]) => name));
const ALL_KEYWORDS = new Set([...HEADER_NAMES, ...COMMON, ...DIRECTIONS, ...Object.values(KEYWORDS).flat()]);

/** The family a header line names, or `null`. */
export function family(header: string): string | null {
  const word = /^\s*([\w-]+)/.exec(header)?.[1];
  if (!word) return null;
  if (word === "graph" || word === "flowchart" || word === "swimlane-beta" || word === "agentflow") return "flowchart";
  if (word.startsWith("C4")) return "c4";
  const map: Record<string, string> = {
    sequenceDiagram: "sequence", classDiagram: "class", stateDiagram: "state", "stateDiagram-v2": "state",
    erDiagram: "er", gitGraph: "gitGraph", quadrantChart: "quadrant", requirementDiagram: "requirement",
    "architecture-beta": "architecture", "block-beta": "block", "xychart-beta": "xychart",
  };
  return map[word] ?? (HEADER_NAMES.has(word) ? word.replace(/-beta$/, "") : null);
}

interface Lines {
  /** The 1-based number of the header line, or `null` if there is none before `upTo`. */
  header: number | null;
  /** Line `upTo` is inside the frontmatter. */
  inFrontmatter: boolean;
}

/** The header line and whether line `upTo` (1-based) is in the frontmatter. */
function scan(doc: Text, upTo: number): Lines {
  let frontmatter = false;
  for (let n = 1; n <= doc.lines; n++) {
    const text = doc.line(n).text;
    if (n === 1 && /^---\s*$/.test(text)) { frontmatter = true; if (n === upTo) return { header: null, inFrontmatter: true }; continue; }
    if (frontmatter) {
      if (/^---\s*$/.test(text)) frontmatter = false;
      if (n === upTo) return { header: null, inFrontmatter: true };
      continue;
    }
    if (n >= upTo) return { header: null, inFrontmatter: false };
    if (/^\s*(%%.*)?$/.test(text)) continue;
    return { header: n, inFrontmatter: false };
  }
  return { header: null, inFrontmatter: false };
}

/** Above this size the document's ids are not offered (the scan and the
 * option list would lag on the big diagrams). */
const ID_SCAN_LIMIT = 256 * 1024;

/** Lines that name no new ids: styles, titles, sections and the like. */
const NO_IDS = /^\s*(classDef|style|linkStyle|click|title|accTitle|accDescr|section|dateFormat|axisFormat|excludes|includes|todayMarker|tickInterval|weekday)\b/;

/** The ids per document, computed once for each version. */
const idCache = new WeakMap<Text, string[]>();

/** The ids in the document: its words outside strings, comments, labels,
 * `:` texts (messages, members, ER labels), edge texts and `#` colours,
 * minus keywords. */
function ids(doc: Text, header: number): string[] {
  const cached = idCache.get(doc);
  if (cached) return cached;
  const found = new Set<string>();
  if (doc.length <= ID_SCAN_LIMIT) {
    for (let n = header + 1; n <= doc.lines; n++) {
      const raw = doc.line(n).text;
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
  idCache.set(doc, list);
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

  const { header, inFrontmatter } = scan(state.doc, line.number);
  if (inFrontmatter) return null;
  if (header === null) {
    // This line is the header: the directions after `flowchart`/`graph`.
    if (/^\s*(flowchart|graph)\s+\w*$/.test(before)) return { from, options: options(DIRECTIONS, "constant"), validFor: /^\w*$/ };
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
  return {
    from,
    options: [
      ...options(KEYWORDS[kind ?? ""] ?? [], "keyword", 1),
      ...options(COMMON, "keyword"),
      // Not the word as typed: Tab would only accept what is there.
      ...options(ids(state.doc, header).filter((id) => id !== word?.text), "variable", 2),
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
