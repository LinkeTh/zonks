// The diagram types: the header words the editor offers and highlights, and
// the display name of each type the engine's detectors report. The unit test
// checks both against the engine (`detect`).

/** Diagram headers and what they draw: every bare word the detectors accept
 * (but the debugging `info` and `error`), the `-beta`/`-v2`
 * spellings older documents use. */
export const HEADERS: [string, string][] = [
  ["flowchart", "flowchart"], ["graph", "flowchart"], ["sequenceDiagram", "sequence"],
  ["classDiagram", "class"], ["stateDiagram", "state"], ["stateDiagram-v2", "state"],
  ["erDiagram", "entity relationship"], ["pie", "pie chart"], ["gantt", "Gantt chart"],
  ["mindmap", "mindmap"], ["timeline", "timeline"], ["journey", "user journey"],
  ["gitGraph", "Git graph"], ["quadrantChart", "quadrant chart"], ["xychart", "XY chart"],
  ["xychart-beta", "XY chart"], ["sankey", "Sankey"], ["sankey-beta", "Sankey"],
  ["block", "block"], ["block-beta", "block"], ["packet", "packet"], ["packet-beta", "packet"],
  ["architecture", "architecture"], ["architecture-beta", "architecture"], ["kanban", "kanban"],
  ["radar", "radar"], ["radar-beta", "radar"], ["treemap", "treemap"], ["treemap-beta", "treemap"],
  ["requirementDiagram", "requirement"], ["usecase", "use case"], ["usecase-beta", "use case"],
  ["C4Context", "C4 context"], ["C4Container", "C4 container"], ["C4Component", "C4 component"],
  ["C4Dynamic", "C4 dynamic"], ["C4Deployment", "C4 deployment"], ["c4-beta", "C4 (Mermaid 13)"],
  ["zenuml", "ZenUML"], ["swimlane", "swimlane"], ["swimlane-beta", "swimlane"],
  ["venn", "Venn"], ["venn-beta", "Venn"], ["wardley", "Wardley map"], ["wardley-beta", "Wardley map"],
  ["ishikawa", "Ishikawa"], ["ishikawa-beta", "Ishikawa"], ["cynefin", "Cynefin"], ["cynefin-beta", "Cynefin"],
  ["treeView", "tree view"], ["treeView-beta", "tree view"], ["railroad", "railroad"], ["railroad-beta", "railroad"],
  ["railroad-ebnf", "railroad, EBNF"], ["railroad-abnf", "railroad, ABNF"], ["railroad-peg", "railroad, PEG"],
  ["eventmodeling", "event modeling"], ["agentflow", "agent flow"],
  ["json", "JSON"], ["yaml", "YAML"],
];

export const HEADER_NAMES: ReadonlySet<string> = new Set(HEADERS.map(([name]) => name));

const NAMES: Record<string, string> = {
  "flowchart-v2": "Flowchart", "flowchart-elk": "Flowchart", sequence: "Sequence diagram",
  classDiagram: "Class diagram", stateDiagram: "State diagram", er: "Entity relationship diagram",
  journey: "User journey", gantt: "Gantt chart", pie: "Pie chart", quadrantChart: "Quadrant chart",
  requirement: "Requirement diagram", gitGraph: "Git graph", c4: "C4 diagram", c4beta: "C4 diagram", mindmap: "Mindmap",
  timeline: "Timeline", zenuml: "ZenUML", sankey: "Sankey diagram", xychart: "XY chart",
  block: "Block diagram", packet: "Packet diagram", kanban: "Kanban", architecture: "Architecture diagram",
  radar: "Radar chart", treemap: "Treemap", venn: "Venn diagram", ishikawa: "Ishikawa diagram",
  cynefin: "Cynefin framework", wardley: "Wardley map", treeView: "Tree view", eventmodeling: "Event model",
  swimlane: "Swimlane diagram", usecase: "Use case diagram", agentflow: "Agent flow", info: "Info",
  railroad: "Railroad diagram", railroadEbnf: "Railroad diagram", railroadAbnf: "Railroad diagram",
  railroadPeg: "Railroad diagram", json: "JSON", yaml: "YAML",
};

/** The diagram type Mermaid's detectors see, as a display name. */
export function describe(family: string | undefined): string | null {
  if (!family || family === "error") return null;
  return NAMES[family] ?? family;
}

/** The types `describe` names. */
export const DESCRIBED = Object.keys(NAMES);
