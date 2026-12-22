// A Mermaid formatter that only re-indents: four spaces per block level
// (subgraph/end, sequence blocks, `{ }` blocks), the body one level under the
// diagram header, trailing whitespace trimmed, blank runs collapsed to one and
// one final newline. Line content is never changed. Frontmatter, `%%{ }%%`
// directives, multi-line strings, state notes and accDescr bodies stay as
// they are, and so does the indentation of families where it carries meaning
// (mindmap, treemap, kanban, …) or whose structure is not known here. The
// playground applies a result only if it renders the identical SVG
// (`AppController.format`).

const INDENT = "    ";

/** How a family's blocks nest. */
type Blocks =
  /** Openers close with `end`; `middles` sit at their opener's level. */
  | { kind: "end"; open: RegExp; middle: RegExp | null }
  /** A line ending in `{` opens, one starting with `}` closes (outside
   * strings, comments and single-line texts after `:`). */
  | { kind: "braces"; middle: RegExp | null; notes?: boolean; slashComments?: boolean }
  /** No blocks: only the body's level. */
  | { kind: "flat" };

const FAMILIES: [RegExp, Blocks][] = [
  [/^(flowchart|graph)\b/, { kind: "end", open: /^subgraph\b/, middle: null }],
  [/^sequenceDiagram\b/, { kind: "end", open: /^(alt|opt|loop|par|par_over|critical|break|rect|box)\b/, middle: /^(else|and|option)\b/ }],
  [/^block(-beta)?\b/, { kind: "end", open: /^block\b/, middle: null }],
  [/^stateDiagram(-v2)?\b/, { kind: "braces", middle: /^--$/, notes: true }],
  [/^zenuml\b/, { kind: "braces", middle: null, slashComments: true }],
  [/^(classDiagram(-v2)?|erDiagram|requirementDiagram|C4(Context|Container|Component|Dynamic|Deployment))\b/, { kind: "braces", middle: null }],
  [/^(gantt|pie|journey|quadrantChart|xychart(-beta)?|gitGraph|packet(-beta)?|architecture(-beta)?|radar(-beta)?)\b/, { kind: "flat" }],
];

/** `end` as the whole statement (comments are already blanked). */
const CLOSE_END = /^end\s*;?$/;
/** Lines whose text after the keyword is free text. */
const TEXT_LINE = /^(accTitle|accDescr|title)\s*:/;

/**
 * The line with strings and the `%%` comment blanked out, and whether a
 * string that may span lines is still open at its end. Strings that may span
 * lines are markdown strings (`"\``) and strings inside a label bracket; any
 * other `"` left open ends with its line.
 */
function scan(line: string, inString: boolean): { text: string; open: boolean } {
  let out = "";
  let open = inString;
  let multiline = inString;
  let brackets = 0;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (open) {
      if (ch === '"') open = false;
      out += " ";
    } else if (ch === '"') {
      open = true;
      multiline = line[i + 1] === "`" || brackets > 0;
      out += " ";
    } else if (ch === "%" && line[i + 1] === "%") {
      break;
    } else {
      if ("[({".includes(ch)) brackets++;
      else if ("])}".includes(ch)) brackets = Math.max(0, brackets - 1);
      out += ch;
    }
  }
  return { text: out, open: open && multiline };
}

export function formatMermaid(text: string): string {
  const eol = text.includes("\r\n") ? "\r\n" : "\n";
  const lines = text.split(/\r?\n/);
  const out: string[] = [];
  let i = 0;
  const push = (line: string) => out.push(line);
  const pushBlank = () => {
    if (out.length > 0 && out[out.length - 1] !== "") out.push("");
  };

  // Leading blank lines, then frontmatter as it is.
  while (i < lines.length && lines[i].trim() === "") i++;
  if (i < lines.length && lines[i].trim() === "---") {
    let end = i + 1;
    while (end < lines.length && lines[end].trim() !== "---") end++;
    if (end < lines.length) {
      for (let k = i; k <= end; k++) push(lines[k]);
      i = end + 1;
    }
  }

  let blocks: Blocks | null | undefined; // undefined: before the header; null: untouched family
  let depth = 0; // block depth below the body
  let inString = false;
  /** A region kept as it is, until a line matches `until`. */
  let verbatim: RegExp | null = null;

  for (; i < lines.length; i++) {
    const raw = lines[i];
    const trimmed = raw.trim();

    if (verbatim) {
      if (verbatim.test(trimmed)) {
        verbatim = null;
        // The closing line itself: `end note` and `}` take the block level.
        if (blocks && (/^end\s+note\b/.test(trimmed) || trimmed.startsWith("}"))) {
          push(INDENT.repeat(depth + 1) + trimmed);
          continue;
        }
      }
      push(raw);
      continue;
    }
    if (inString) {
      inString = scan(raw, true).open;
      push(raw);
      continue;
    }
    if (trimmed === "") {
      pushBlank();
      continue;
    }
    // Directives as they are (one or more lines).
    if (trimmed.startsWith("%%{")) {
      push(raw.trimEnd());
      if (!trimmed.includes("}%%")) verbatim = /\}%%/;
      continue;
    }
    if (trimmed.startsWith("%%")) {
      push(blocks === null ? raw.trimEnd() : (blocks === undefined ? "" : INDENT.repeat(depth + 1)) + trimmed);
      continue;
    }

    const { text: bare, open } = scan(trimmed, false);
    // A line ending inside a string keeps its trailing whitespace (markdown
    // hard breaks).
    const content = open ? raw.trimStart() : trimmed;
    inString = open;

    if (blocks === undefined) {
      blocks = FAMILIES.find(([header]) => header.test(trimmed))?.[1] ?? null;
      push(blocks === null ? (open ? raw : raw.trimEnd()) : content);
      continue;
    }
    if (blocks === null) {
      push(open ? raw : raw.trimEnd());
      continue;
    }

    let word = bare.trim();
    let level = depth;
    if (blocks.kind === "end") {
      if (CLOSE_END.test(word) && depth > 0) {
        depth -= 1;
        level = depth;
      } else if (blocks.middle?.test(word) && depth > 0) {
        level = depth - 1;
      } else if (blocks.open.test(word)) {
        depth += 1;
      }
    } else if (blocks.kind === "braces") {
      if (blocks.slashComments) word = word.replace(/\/\/.*$/, "").trim();
      // Free text after `:` (messages, descriptions, members) holds no block.
      // A multi-line accDescr's `{` opens no block (its body is kept as it is).
      if (TEXT_LINE.test(word) || /^accDescr\s*\{/.test(word)) word = "";
      else if (word.includes(":")) word = word.slice(0, word.indexOf(":")).trim();
      const leading = /^\}*/.exec(word)![0].length;
      const opens = word.endsWith("{") ? 1 : 0;
      level = Math.max(0, depth - leading);
      if (blocks.middle?.test(word) && depth > 0) level = depth - 1;
      depth = Math.max(0, depth - leading) + opens;
    }
    push(INDENT.repeat(level + 1) + content);

    if (open) continue;
    if (blocks.kind === "braces" && blocks.notes && /^note\b/.test(trimmed) && !trimmed.includes(":") && !trimmed.includes('"')) {
      verbatim = /^end\s+note\b/;
    } else if (/^accDescr\s*\{/.test(trimmed) && !bare.includes("}")) {
      verbatim = /\}/;
    }
  }

  while (out.length > 0 && out[out.length - 1] === "") out.pop();
  return out.length === 0 ? "" : out.join(eol) + eol;
}

export interface TextChange {
  from: number;
  to: number;
  insert: string;
}

/**
 * The changes that turn `before` into `after` when they differ only in
 * whitespace (as a format does): within each whitespace run that differs,
 * only the part between their common prefix and suffix, so a cursor keeps
 * its line. `null` when other characters differ.
 */
export function whitespaceChanges(before: string, after: string): TextChange[] | null {
  const changes: TextChange[] = [];
  const space = (s: string, k: number) => k < s.length && /\s/.test(s[k]);
  let i = 0;
  let j = 0;
  while (i < before.length || j < after.length) {
    if (i < before.length && j < after.length && before[i] === after[j] && !space(before, i)) {
      i++;
      j++;
      continue;
    }
    const from = i;
    const start = j;
    while (space(before, i)) i++;
    while (space(after, j)) j++;
    if (from === i && start === j) return null;
    let removed = before.slice(from, i);
    let inserted = after.slice(start, j);
    let head = 0;
    while (head < removed.length && head < inserted.length && removed[head] === inserted[head]) head++;
    let tail = 0;
    while (tail < removed.length - head && tail < inserted.length - head
      && removed[removed.length - 1 - tail] === inserted[inserted.length - 1 - tail]) tail++;
    removed = removed.slice(head, removed.length - tail);
    inserted = inserted.slice(head, inserted.length - tail);
    if (removed !== inserted) changes.push({ from: from + head, to: from + head + removed.length, insert: inserted });
  }
  return changes;
}
