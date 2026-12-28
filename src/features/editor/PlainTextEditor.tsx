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

/** The file's live copy, or its text until that is there. */
function viewOf(parent: HTMLElement, document: SharedDocument | undefined, text: string): EditorView {
  if (!document) {
    return new EditorView({ parent, state: EditorState.create({ doc: text, extensions: [EditorState.readOnly.of(true), LOOK] }) });
  }
  const view = new EditorView({ parent, state: document.stateFor(EDITING_BUILD, editing) });
  document.shownIn(view);
  return view;
}

export interface PlainTextEditorProps {
  /** The live copy the user types in. */
  document?: SharedDocument;
  /** Shown read-only while there is no {@link document}. */
  text: string;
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
function PlainTextEditorInner({ document, text, onFlushReady, onAfterContentSwap, toolbar }: PlainTextEditorProps) {
  const hostRef = useRef<HTMLDivElement>(null);
  const latest = useRef({ text, onAfterContentSwap });
  useLayoutEffect(function syncLatest() {
    latest.current = { text, onAfterContentSwap };
  });

  useLayoutEffect(
    function showDocument() {
      if (!hostRef.current) return;
      const view = viewOf(hostRef.current, document, latest.current.text);
      requestAnimationFrame(() => latest.current.onAfterContentSwap?.());
      return function hideDocument() {
        document?.hide(view);
        view.destroy();
      };
    },
    [document],
  );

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
