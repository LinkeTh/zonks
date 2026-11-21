// Mermaid highlighting for CodeMirror, ported from the Iced version's lexer:
// diagram headers and keywords, names, quoted strings, bracket and edge
// labels, arrows, types, numbers and colors, comments and YAML frontmatter.
// Line-based and tolerant of incomplete input; it is not a parser.

import { StreamLanguage, type StringStream } from "@codemirror/language";

const KEYWORDS = new Set([
  "flowchart", "graph", "sequenceDiagram", "classDiagram", "stateDiagram", "stateDiagram-v2",
  "erDiagram", "pie", "gantt", "mindmap", "timeline", "journey", "gitGraph", "quadrantChart",
  "xychart-beta", "xychart", "sankey-beta", "sankey", "block-beta", "block", "packet-beta", "packet",
  "architecture-beta", "kanban", "radar-beta", "treemap-beta", "requirementDiagram", "C4Context",
  "C4Container", "C4Component", "C4Dynamic", "C4Deployment", "zenuml", "swimlane-beta",
  "venn-beta", "wardley-beta", "ishikawa-beta", "cynefin-beta", "treeView-beta", "railroad-beta",
  "eventmodeling", "agentflow",
  "subgraph", "end", "direction", "LR", "RL", "TD", "TB", "BT",
  "participant", "actor", "activate", "deactivate", "autonumber", "alt", "else", "opt", "loop",
  "par", "and", "critical", "break", "rect", "note", "Note", "over", "left", "right", "of", "as",
  "box", "create", "destroy",
  "classDef", "class", "style", "linkStyle", "click", "callback", "href", "call", "namespace",
  "state", "fork", "join", "choice",
  "section", "title", "dateFormat", "axisFormat", "excludes", "includes", "todayMarker",
  "accTitle", "accDescr", "commit", "branch", "checkout", "merge", "cherry-pick",
]);

// Longest first, so `-->>` wins over `-->`.
const ARROWS = [
  "<|--", "--|>", "<-->", "-->>", "-.->", "<..", "..>", "..|>", "<->", "->>", "-->", "==>", "---",
  "-.-", "--x", "--o", "*--", "o--", "..", "--", "->", "=>",
];

const CLOSING: Record<string, string> = { "[": "]", "(": ")", "{": "}", "|": "|", ">": "]" };

interface State {
  /** Inside the leading `---` frontmatter block. */
  frontmatter: boolean;
  /** A line with content has been seen (frontmatter can only open the document). */
  started: boolean;
  /** The closing character of the label being read, within the current line. */
  label: string | null;
}

function token(stream: StringStream, state: State): string | null {
  if (stream.sol()) {
    state.label = null;
    if (stream.match(/^---\s*$/)) {
      if (state.frontmatter) {
        state.frontmatter = false;
      } else if (!state.started) {
        state.frontmatter = true;
      }
      state.started = true;
      return "meta";
    }
  }
  if (state.frontmatter) {
    if (stream.eatSpace()) return null;
    if (stream.match(/^#.*/)) return "comment";
    if (stream.match(/^[\w.-]+(?=\s*:)/)) return "propertyName";
    if (stream.match(/^:/)) return "punctuation";
    if (stream.match(/^-?\d+(\.\d+)?\b/)) return "number";
    if (stream.match(/^(true|false|null)\b/)) return "keyword";
    if (stream.match(/^"(?:[^"\\]|\\.)*"?/) || stream.match(/^'[^']*'?/)) return "string";
    stream.skipToEnd();
    return "string";
  }
  if (stream.eatSpace()) return null;
  state.started = true;

  // Labels end with their line: an unbalanced bracket cannot color the rest
  // of the document.
  if (state.label) {
    const close = state.label;
    while (!stream.eol()) {
      if (stream.peek() === close) {
        state.label = null;
        if (stream.pos === stream.start) {
          stream.next();
          return "punctuation";
        }
        return "string";
      }
      if (stream.peek() === '"') {
        if (stream.pos > stream.start) return "string";
        stream.match(/^"(?:[^"\\]|\\.)*"?/);
        return "string";
      }
      stream.next();
    }
    return "string";
  }

  if (stream.match(/^%%\{.*?\}%%/)) return "meta";
  if (stream.match(/^%%.*/)) return "comment";
  if (stream.match(/^"(?:[^"\\]|\\.)*"?/)) return "string";
  if (stream.match(/^<<\w+>>/)) return "keyword";
  if (stream.match(/^:::[\w-]+/)) return "typeName";
  if (stream.match(/^#[0-9a-fA-F]{3,8}\b/)) return "number";
  if (stream.match(/^-?\d+(\.\d+)?(%|px|d|w|h)?\b/)) return "number";
  for (const arrow of ARROWS) {
    if (stream.match(arrow)) {
      // An edge label: `-->|text|`.
      if (stream.peek() === "|") {
        stream.next();
        state.label = "|";
      }
      return "operator";
    }
  }
  const ch = stream.peek() ?? "";
  if (ch in CLOSING && ch !== "|" && ch !== ">") {
    stream.next();
    // Shapes open with up to three brackets: `[(`, `((`, `{{`, `[[`.
    while (stream.peek() !== undefined && "[({".includes(stream.peek()!)) stream.next();
    const last = stream.current().slice(-1);
    state.label = CLOSING[last] ?? null;
    return "punctuation";
  }
  if (stream.match(/^[\])}]+/)) return "punctuation";
  if (stream.match(/^[A-Za-z_][\w-]*/)) {
    const word = stream.current();
    if (KEYWORDS.has(word)) return "keyword";
    // A message or description after `:` reads as text.
    return "variableName";
  }
  if (stream.match(/^:/)) {
    if (!stream.eol()) {
      stream.skipToEnd();
      return "string";
    }
    return "punctuation";
  }
  if (stream.match(/^[;,&@~=<>*+|]/)) return "punctuation";
  stream.next();
  return null;
}

export const mermaid = StreamLanguage.define<State>({
  name: "mermaid",
  startState: () => ({ frontmatter: false, started: false, label: null }),
  copyState: (state) => ({ ...state }),
  token,
  languageData: { commentTokens: { line: "%%" } },
});
