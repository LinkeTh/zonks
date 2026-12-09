// The source editor: CodeMirror 6 with Mermaid highlighting, search, undo
// history, four-space indentation, switchable line wrapping and render errors
// and warnings as diagnostics.

import { defaultKeymap, history, historyKeymap, indentLess, indentMore, isolateHistory, redo, redoDepth, undo, undoDepth } from "@codemirror/commands";
import { HighlightStyle, indentUnit, syntaxHighlighting } from "@codemirror/language";
import { lintGutter, setDiagnostics } from "@codemirror/lint";
import { closeSearchPanel, highlightSelectionMatches, openSearchPanel, search, searchKeymap, searchPanelOpen } from "@codemirror/search";
import { Compartment, EditorSelection, EditorState, type Extension } from "@codemirror/state";
import { drawSelection, EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { mermaidCompletion } from "./completion";
import { mermaid } from "./mermaid-language";

export interface EditorCallbacks {
  /** The document changed (typing, undo, replace). */
  onChange(text: string): void;
  /** The cursor moved; 1-based line and column. */
  onCursor(line: number, column: number): void;
  onState(state: { canUndo: boolean; canRedo: boolean; searchOpen: boolean }): void;
}

const highlight = HighlightStyle.define([
  { tag: tags.keyword, color: "var(--tok-keyword)" },
  { tag: [tags.variableName, tags.name], color: "var(--tok-name)" },
  { tag: tags.string, color: "var(--tok-string)" },
  { tag: tags.comment, color: "var(--tok-comment)", fontStyle: "italic" },
  { tag: tags.operator, color: "var(--tok-operator)" },
  { tag: tags.number, color: "var(--tok-number)" },
  { tag: tags.typeName, color: "var(--tok-type)" },
  { tag: tags.punctuation, color: "var(--tok-punctuation)" },
  { tag: [tags.meta, tags.propertyName], color: "var(--tok-meta)" },
]);

const theme = EditorView.theme({
  "&": { height: "100%", color: "var(--text)", backgroundColor: "transparent" },
  ".cm-content": { fontFamily: "var(--mono)", fontSize: "14px", padding: "10px 0", caretColor: "var(--text)" },
  ".cm-scroller": { fontFamily: "var(--mono)" },
  ".cm-gutters": { backgroundColor: "transparent", color: "var(--muted)", border: "none" },
  ".cm-activeLine": { backgroundColor: "var(--editor-active-line, var(--card))" },
  ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--text)" },
  "&.cm-focused .cm-cursor": { borderLeftColor: "var(--text)" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": { backgroundColor: "var(--selection) !important" },
  ".cm-searchMatch": { backgroundColor: "var(--search-match)" },
  ".cm-searchMatch-selected": { backgroundColor: "var(--warning)", color: "#000" },
  ".cm-selectionMatch": { backgroundColor: "var(--accent-soft)" },
  ".cm-panels": { backgroundColor: "var(--card)", color: "var(--text)", borderColor: "var(--border)" },
  ".cm-panel.cm-search": { padding: "8px 10px", fontFamily: "var(--sans)", fontSize: "12px" },
  ".cm-panel.cm-search input, .cm-panel.cm-search button": { fontSize: "12px" },
  ".cm-textfield": { background: "var(--background)", color: "var(--text)", border: "1px solid var(--border)", borderRadius: "6px", padding: "3px 6px" },
  ".cm-button": { background: "var(--editor-button, var(--buttons))", backgroundImage: "none", color: "var(--text)", border: "1px solid var(--border)", borderRadius: "6px" },
  ".cm-diagnostic-error": { borderLeftColor: "var(--danger)" },
  ".cm-lintRange-error": { backgroundImage: "none", textDecoration: "underline wavy var(--danger)", textUnderlineOffset: "3px" },
  ".cm-diagnostic-warning": { borderLeftColor: "var(--warning)" },
  ".cm-lintRange-warning": { backgroundImage: "none", textDecoration: "underline wavy var(--warning)", textUnderlineOffset: "3px" },
  ".cm-tooltip": { background: "var(--background)", color: "var(--text)", border: "1px solid var(--border)" },
  ".cm-tooltip.cm-tooltip-autocomplete > ul": { fontFamily: "var(--mono)", fontSize: "13px" },
  ".cm-tooltip-autocomplete ul li[aria-selected]": { background: "var(--accent-soft)", color: "var(--text)" },
  ".cm-completionDetail": { color: "var(--muted)", fontStyle: "normal", marginLeft: "1em" },
});

/** Tab inserts spaces to the next four-column stop; with a selection it indents lines. */
function tab(view: EditorView): boolean {
  const { state } = view;
  if (state.selection.ranges.some((range) => !range.empty)) return indentMore(view);
  view.dispatch(
    state.changeByRange((range) => {
      const line = state.doc.lineAt(range.head);
      const spaces = 4 - ((range.head - line.from) % 4);
      return {
        changes: { from: range.head, insert: " ".repeat(spaces) },
        range: EditorSelection.cursor(range.head + spaces),
      };
    }),
  );
  return true;
}

export class SourceEditor {
  readonly view: EditorView;
  private readonly extensions: Extension;
  /** Line wrapping, switched without rebuilding the state (undo history stays). */
  private readonly wrapping = new Compartment();
  private wrap: boolean;

  constructor(parent: HTMLElement, text: string, wrap: boolean, callbacks: EditorCallbacks) {
    this.wrap = wrap;
    this.extensions = [
          lineNumbers(),
          highlightActiveLineGutter(),
          highlightActiveLine(),
          drawSelection(),
          history(),
          indentUnit.of("    "),
          EditorState.tabSize.of(4),
          search({ top: true }),
          highlightSelectionMatches(),
          lintGutter(),
          mermaid,
          mermaidCompletion,
          syntaxHighlighting(highlight),
          theme,
          keymap.of([
            { key: "Tab", run: tab, shift: indentLess },
            ...searchKeymap,
            ...historyKeymap,
            ...defaultKeymap,
          ]),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) callbacks.onChange(update.state.doc.toString());
            if (update.docChanged || update.selectionSet) {
              const head = update.state.selection.main.head;
              const line = update.state.doc.lineAt(head);
              callbacks.onCursor(line.number, head - line.from + 1);
            }
            callbacks.onState({
              canUndo: undoDepth(update.state) > 0,
              canRedo: redoDepth(update.state) > 0,
              searchOpen: searchPanelOpen(update.state),
            });
          }),
    ];
    this.view = new EditorView({
      parent,
      // The split panel slots the editor's light DOM. Follow its actual root,
      // not the assigned slot into the split panel's shadow root.
      root: parent.getRootNode() as Document | ShadowRoot,
      state: this.state(text),
    });
  }

  get text(): string {
    return this.view.state.doc.toString();
  }

  destroy() {
    this.view.destroy();
  }

  /** Replaces the document and its undo history (New, Open, samples). */
  load(text: string) {
    this.view.setState(this.state(text));
  }

  private state(text: string): EditorState {
    return EditorState.create({ doc: text, extensions: [this.extensions, this.wrapping.of(this.wrap ? EditorView.lineWrapping : [])] });
  }

  /** Wraps long lines at the pane's width, or scrolls them sideways. */
  setWrap(wrap: boolean) {
    if (wrap === this.wrap) return;
    this.wrap = wrap;
    this.view.dispatch({ effects: this.wrapping.reconfigure(wrap ? EditorView.lineWrapping : []) });
  }

  get canUndo(): boolean {
    return undoDepth(this.view.state) > 0;
  }
  get canRedo(): boolean {
    return redoDepth(this.view.state) > 0;
  }
  undo() {
    undo(this.view);
  }
  redo() {
    redo(this.view);
  }

  /** Opens the search panel, or closes it if it is open. */
  toggleSearch(): boolean {
    if (searchPanelOpen(this.view.state)) {
      closeSearchPanel(this.view);
      this.view.focus();
      return false;
    }
    openSearchPanel(this.view);
    return true;
  }
  get searchOpen(): boolean {
    return searchPanelOpen(this.view.state);
  }

  /**
   * The document offset of a 1-based line and character column as zonks
   * reports them (characters are code points; the document uses UTF-16).
   */
  offsetAt(line: number, column: number): number | null {
    const doc = this.view.state.doc;
    if (line < 1 || line > doc.lines) return null;
    const text = doc.line(line);
    let offset = 0;
    let characters = 1;
    for (const ch of text.text) {
      if (characters >= column) break;
      offset += ch.length;
      characters += 1;
    }
    return text.from + offset;
  }

  /** Shows render errors and warnings at their source positions; an empty list clears them. */
  showDiagnostics(items: { message: string; line: number; column: number; severity: "error" | "warning" }[]) {
    const diagnostics = [];
    for (const item of items) {
      const from = this.offsetAt(item.line, item.column);
      if (from !== null) {
        const end = this.view.state.doc.lineAt(from).to;
        diagnostics.push({ from, to: Math.max(end, from), severity: item.severity, message: item.message });
      }
    }
    this.view.dispatch(setDiagnostics(this.view.state, diagnostics));
  }

  /** Places the caret at a source position and scrolls it into view. */
  goTo(line: number, column: number) {
    const offset = this.offsetAt(line, column);
    if (offset === null) return;
    this.view.dispatch({ selection: { anchor: offset }, scrollIntoView: true });
    this.view.focus();
  }

  /** Applies changes to the current text as one undoable step (the cursor
   * maps through them) and focuses the editor; `false` if the text is no longer `expected`. */
  applyChanges(expected: string, changes: { from: number; to: number; insert: string }[]): boolean {
    if (this.view.state.doc.toString() !== expected) return false;
    // Its own undo step, never joined with typing just before it.
    this.view.dispatch({ changes, scrollIntoView: true, userEvent: "format", annotations: isolateHistory.of("full") });
    this.view.focus();
    return true;
  }
}
