import { describe, expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { formatMermaid, whitespaceChanges } from "./format";

const lines = (...l: string[]) => l.join("\n") + "\n";

describe("formatMermaid", () => {
  test("flowchart: body and subgraphs, comments at their level", () => {
    expect(formatMermaid("flowchart LR\nA-->B\nsubgraph one\n  %% inside\nC\n  subgraph two\nD\n end\nend\nE")).toBe(lines(
      "flowchart LR",
      "    A-->B",
      "    subgraph one",
      "        %% inside",
      "        C",
      "        subgraph two",
      "            D",
      "        end",
      "    end",
      "    E",
    ));
  });

  test("bare Mermaid 13 headers format as their -beta forms", () => {
    for (const header of ["architecture", "architecture-beta", "radar", "radar-beta"]) {
      expect(formatMermaid(`${header}\ntitle x`)).toBe(lines(header, "    title x"));
    }
  });

  test("flowchart braces are shapes, not blocks", () => {
    expect(formatMermaid("graph TD\nA{Decide} --> B@{ shape: rect }\nB --> C")).toBe(lines(
      "graph TD", "    A{Decide} --> B@{ shape: rect }", "    B --> C",
    ));
  });

  test("sequence: blocks with else and and at their opener's level", () => {
    expect(formatMermaid("sequenceDiagram\nalt ok\nA->>B: hi\nelse no\nloop again\nB->>A: x\nend\nend\npar one\nA->>B: a\nand two\nB->>A: b\nend")).toBe(lines(
      "sequenceDiagram",
      "    alt ok",
      "        A->>B: hi",
      "    else no",
      "        loop again",
      "            B->>A: x",
      "        end",
      "    end",
      "    par one",
      "        A->>B: a",
      "    and two",
      "        B->>A: b",
      "    end",
    ));
  });

  test("state: braces, concurrency separators, multi-line notes kept", () => {
    expect(formatMermaid("stateDiagram-v2\nstate Busy {\n[*] --> A\n--\n[*] --> B\n}\nnote right of Busy\n  free text\n      kept\nend note\nBusy --> [*]")).toBe(lines(
      "stateDiagram-v2",
      "    state Busy {",
      "        [*] --> A",
      "    --",
      "        [*] --> B",
      "    }",
      "    note right of Busy",
      "  free text",
      "      kept",
      "    end note",
      "    Busy --> [*]",
    ));
  });

  test("class and ER: braces outside strings", () => {
    expect(formatMermaid("classDiagram\nclass A {\n+int x\n+go() bool\n}\nnamespace N {\nclass B[\"label {not a block\"]\n}")).toBe(lines(
      "classDiagram", "    class A {", "        +int x", "        +go() bool", "    }",
      "    namespace N {", "        class B[\"label {not a block\"]", "    }",
    ));
    expect(formatMermaid("erDiagram\nCUSTOMER {\nstring name \"the } name\"\n}\nCUSTOMER ||--o{ ORDER : places")).toBe(lines(
      "erDiagram", "    CUSTOMER {", "        string name \"the } name\"", "    }", "    CUSTOMER ||--o{ ORDER : places",
    ));
  });

  test("block diagrams nest blocks until end", () => {
    expect(formatMermaid("block-beta\ncolumns 2\nblock:group\nA B\nend\nC")).toBe(lines(
      "block-beta", "    columns 2", "    block:group", "        A B", "    end", "    C",
    ));
  });

  test("frontmatter and directives stay as they are", () => {
    const front = "---\ntitle:   Spaced  \nconfig:\n    theme: dark\n---\n";
    expect(formatMermaid(`${front}%%{init: {"theme":  "forest"}}%%\nflowchart LR\nA-->B`)).toBe(
      `${front}%%{init: {"theme":  "forest"}}%%\nflowchart LR\n    A-->B\n`,
    );
    expect(formatMermaid("%%{\n  init: {\n    \"theme\": \"dark\"}\n}%%\nflowchart LR\nA")).toBe(
      "%%{\n  init: {\n    \"theme\": \"dark\"}\n}%%\nflowchart LR\n    A\n",
    );
  });

  test("indentation-structured and unknown families keep their indentation", () => {
    for (const source of [
      "mindmap\n  root\n    child\n      grandchild\n",
      "treemap-beta\n\"A\"\n    \"B\": 1\n",
      "kanban\n  todo\n    [Task]\n",
      "ishikawa-beta\n  Problem\n    Cause\n",
      "timeline\n    title T\n    2024 : one\n         : two\n",
      "notADiagram\n   x\n",
    ]) {
      expect(formatMermaid(source)).toBe(source);
    }
    expect(formatMermaid("mindmap  \n  root\t \n\n\n    child")).toBe("mindmap\n  root\n\n    child\n");
  });

  test("a multi-line string is not touched until it closes", () => {
    const source = "flowchart LR\nA[\"`first\n      second  \n\n\n  third`\"] --> B\nB-->C\n";
    expect(formatMermaid(source)).toBe("flowchart LR\n    A[\"`first\n      second  \n\n\n  third`\"] --> B\n    B-->C\n");
  });

  test("whitespace: trailing trimmed, blank runs collapsed, one final newline, CRLF kept", () => {
    expect(formatMermaid("\n\nflowchart LR   \n\n\n\nA-->B   \n\n\n")).toBe("flowchart LR\n\n    A-->B\n");
    expect(formatMermaid("flowchart LR\r\nA-->B\r\n")).toBe("flowchart LR\r\n    A-->B\r\n");
    expect(formatMermaid("")).toBe("");
  });

  test("unbalanced closers never go below the body", () => {
    expect(formatMermaid("flowchart LR\nend\nA")).toBe("flowchart LR\n    end\n    A\n");
    expect(formatMermaid("classDiagram\n}\n}\nclass A")).toBe("classDiagram\n    }\n    }\n    class A\n");
  });

  test("ER cardinality markers are not braces", () => {
    expect(formatMermaid("erDiagram\nA ||--o{ B : has\nB }|--|{ C : holds\nC }o--o| D : x\nA {\nint id\n}\nD ||--|{ A : y")).toBe(lines(
      "erDiagram", "    A ||--o{ B : has", "    B }|--|{ C : holds", "    C }o--o| D : x",
      "    A {", "        int id", "    }", "    D ||--|{ A : y",
    ));
  });

  test("single-line texts hold no blocks", () => {
    expect(formatMermaid("stateDiagram-v2\naccTitle: a { title\naccDescr: closes }\nA : waits {\nB : done }\nstate C {\nD\n}")).toBe(lines(
      "stateDiagram-v2", "    accTitle: a { title", "    accDescr: closes }", "    A : waits {", "    B : done }",
      "    state C {", "        D", "    }",
    ));
    expect(formatMermaid("zenuml\nif(x) {\nA->B.go() // {\n} else {\nB->A: ok {\n}\nC")).toBe(lines(
      "zenuml", "    if(x) {", "        A->B.go() // {", "    } else {", "        B->A: ok {", "    }", "    C",
    ));
  });

  test("a multi-line accDescr opens no block", () => {
    expect(formatMermaid("classDiagram\naccDescr {\n  kept   as is\n}\nclass A {\nx\n}")).toBe(lines(
      "classDiagram", "    accDescr {", "  kept   as is", "    }", "    class A {", "        x", "    }",
    ));
  });

  test("only state notes span lines", () => {
    expect(formatMermaid("classDiagram\nnote for A \"hi\"\nnote \"plain\"\nclass A {\nx\n}\nend note")).toBe(lines(
      "classDiagram", "    note for A \"hi\"", "    note \"plain\"", "    class A {", "        x", "    }", "    end note",
    ));
  });

  test("a plain unbalanced quote stays on its line", () => {
    expect(formatMermaid("sequenceDiagram\nA->>B: say \"hi\nloop x\nA->>B: y\nend")).toBe(lines(
      "sequenceDiagram", "    A->>B: say \"hi", "    loop x", "        A->>B: y", "    end",
    ));
  });

  test("the line opening a multi-line string keeps its trailing whitespace", () => {
    expect(formatMermaid("flowchart LR\n  A[\"`hard break  \nnext`\"]")).toBe("flowchart LR\n    A[\"`hard break  \nnext`\"]\n");
    expect(formatMermaid("flowchart LR\n  A[\"plain label  \nnext\"]")).toBe("flowchart LR\n    A[\"plain label  \nnext\"]\n");
  });

  test("end closes only as the whole statement", () => {
    expect(formatMermaid("flowchart LR\nsubgraph S\nend-1 --> B\nend ; %% done\nC")).toBe(lines(
      "flowchart LR", "    subgraph S", "        end-1 --> B", "    end ; %% done", "    C",
    ));
  });

  test("a whitespace-only document formats to nothing", () => {
    expect(formatMermaid("  \n\t\n")).toBe("");
  });

  test("the ER and class samples' exact output", () => {
    const root = join(import.meta.dir, "../samples");
    const shop = formatMermaid(readFileSync(join(root, "er/shop.mmd"), "utf8"));
    const relations = shop.split("\n").filter((l) => /--/.test(l));
    expect(relations.length).toBeGreaterThan(2);
    for (const line of relations) expect(line, line).toMatch(/^ {4}\S/);
    for (const file of ["er/orders.mmd", "er/shop.mmd", "class/animals.mmd", "class/generics.mmd", "class/shop.mmd"]) {
      const source = readFileSync(join(root, file), "utf8");
      // These samples are indented as the formatter indents.
      expect(formatMermaid(source), file).toBe(source);
    }
  });

  test("every sample is formatted idempotently and keeps its non-whitespace text", () => {
    const root = join(import.meta.dir, "../samples");
    const files = readdirSync(root, { recursive: true }).map(String).filter((f) => f.endsWith(".mmd"));
    expect(files.length).toBe(83);
    for (const file of files) {
      const source = readFileSync(join(root, file), "utf8");
      const once = formatMermaid(source);
      expect(formatMermaid(once), file).toBe(once);
      expect(once.replace(/\s/g, ""), file).toBe(source.replace(/\s/g, ""));
    }
  });
});

describe("whitespaceChanges", () => {
  const apply = (text: string, changes: { from: number; to: number; insert: string }[]) =>
    [...changes].reverse().reduce((t, c) => t.slice(0, c.from) + c.insert + t.slice(c.to), text);

  test("only the whitespace runs that differ", () => {
    const before = "flowchart LR\nA-->B  \n\n\nC";
    const after = formatMermaid(before);
    const changes = whitespaceChanges(before, after)!;
    expect(apply(before, changes)).toBe(after);
    expect(changes.every((c) => /^\s*$/.test(c.insert) && /^\s*$/.test(before.slice(c.from, c.to)))).toBe(true);
    expect(whitespaceChanges("a b", "a b")).toEqual([]);
  });

  test("a cursor in a re-indented line keeps its line", () => {
    const before = "flowchart LR\nA-->B";
    const changes = whitespaceChanges(before, formatMermaid(before))!;
    // Only the indent is inserted, after the newline; nothing replaces it.
    expect(changes).toEqual([{ from: 13, to: 13, insert: "    " }, { from: 18, to: 18, insert: "\n" }]);
    expect(whitespaceChanges("a\n        b", "a\n    b")).toEqual([{ from: 6, to: 10, insert: "" }]);
  });

  test("other differences give null", () => {
    expect(whitespaceChanges("a b", "a c")).toBeNull();
    expect(whitespaceChanges("ab", "a b")).toEqual([{ from: 1, to: 1, insert: " " }]);
    expect(whitespaceChanges("ab", "abc")).toBeNull();
  });
});
