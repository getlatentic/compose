import { memo, useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { defaultKeymap, history, historyKeymap, indentLess, insertTab } from "@codemirror/commands";
import { EditorState, type Extension } from "@codemirror/state";
import { drawSelection, EditorView, keymap } from "@codemirror/view";
import { editorBaseTheme, type SharedDocument } from "@latentic/live-markdown";

/** Monospace, so text laid out in columns keeps its columns. */
const plainTextTheme = EditorView.theme({
  ".cm-content": {
    fontFamily: '"SF Mono", "JetBrains Mono", ui-monospace, Menlo, monospace',
    fontSize: "0.9375rem",
  },
});

const LOOK: Extension = [EditorView.lineWrapping, editorBaseTheme, plainTextTheme];

const editing = (): Extension[] => [
  history(),
  drawSelection(),
  keymap.of([{ key: "Tab", run: insertTab, shift: indentLess }, ...defaultKeymap, ...historyKeymap]),
  LOOK,
];

/** What {@link editing} gives never changes, so a file shown again keeps its undo. */
const EDITING_BUILD = {};

/** The text of a file whose live copy is not there yet. */
function paintedView(parent: HTMLElement, text: string, onChange: (text: string) => void): EditorView {
  const told = EditorView.updateListener.of(({ docChanged, state }) => {
    if (docChanged) onChange(state.doc.toString());
  });
  return new EditorView({ parent, state: EditorState.create({ doc: text, extensions: [editing(), told] }) });
}

function sharedView(parent: HTMLElement, document: SharedDocument): EditorView {
  const view = new EditorView({ parent, state: document.stateFor(EDITING_BUILD, editing) });
  document.shownIn(view);
  return view;
}

/** Puts the caret of the painted text, and the keyboard, in the live copy. */
function goOnIn(view: EditorView, painted: EditorView): void {
  const { anchor, head } = painted.state.selection.main;
  const within = (at: number) => Math.min(at, view.state.doc.length);
  view.dispatch({ selection: { anchor: within(anchor), head: within(head) } });
  if (painted.hasFocus) view.focus();
}

export interface PlainTextEditorProps {
  /** The live copy the user types in. */
  document?: SharedDocument;
  /** Shown while there is no {@link document}. */
  text: string;
  filePath?: string;
  /** What is typed in {@link text}. */
  onChange?: (text: string) => void;
  /** Receives the flush the store calls before it reads the text; `null` on unmount. */
  onFlushReady?: (flush: (() => void) | null) => void;
  onAfterContentSwap?: () => void;
  toolbar?: ReactNode;
}

/** All that is typed is in the document at once. */
const nothingHeld = () => {};

/**
 * A plain-text file, shown and saved exactly as written. Nothing here parses
 * Markdown — no shortcuts, no front matter, no pairing of `**` — so no keystroke
 * or save can change a character the user did not type.
 */
function PlainTextEditorInner({ document, text, filePath, onChange, onFlushReady, onAfterContentSwap, toolbar }: PlainTextEditorProps) {
  const hostRef = useRef<HTMLDivElement>(null);
  const latest = useRef({ text, onChange, onAfterContentSwap });
  const painted = useRef<{ view: EditorView; filePath?: string } | null>(null);
  useLayoutEffect(function syncLatest() {
    latest.current = { text, onChange, onAfterContentSwap };
  });

  useLayoutEffect(
    function showDocument() {
      if (!hostRef.current) return;
      const before = painted.current;
      const view = document
        ? sharedView(hostRef.current, document)
        : paintedView(hostRef.current, latest.current.text, (typed) => latest.current.onChange?.(typed));
      if (document && before?.filePath === filePath && before) goOnIn(view, before.view);
      before?.view.destroy();
      painted.current = document ? null : { view, filePath };
      requestAnimationFrame(() => latest.current.onAfterContentSwap?.());
      return function hideDocument() {
        // The painted one goes once the next has its caret.
        if (!document) return;
        document.hide(view);
        view.destroy();
      };
    },
    [document, filePath],
  );

  useEffect(() => () => painted.current?.view.destroy(), []);

  useEffect(
    function registerFlush() {
      onFlushReady?.(nothingHeld);
      return () => onFlushReady?.(null);
    },
    [onFlushReady],
  );

  return (
    <div className="tiptap-editor cm-editor-host plain-text-editor">
      {toolbar}
      <div className="tiptap-editor__scroll cm-editor-host__scroll" ref={hostRef} />
    </div>
  );
}

export const PlainTextEditor = memo(PlainTextEditorInner);
