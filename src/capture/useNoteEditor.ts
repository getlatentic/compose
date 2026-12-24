import { useCallback, useRef } from "react";
import type { EditorView } from "@codemirror/view";

import type { QuickNoteView } from "./captureApi";

/**
 * The editor of the note being written, and the search box of the clipboard:
 * which of them has the keyboard, and acting in a note's editor once it is open.
 */
export function useNoteEditor(view: QuickNoteView) {
  const showing = useRef(view);
  showing.current = view;
  const editor = useRef<{ view: EditorView; noteId: string } | null>(null);
  // Waits for a note's editor to open: a new note is only on screen a render later.
  const whenOpen = useRef<{ noteId: string; act(view: EditorView): void } | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  /** Whenever the note being written changes, typing goes on in it. */
  const onView = useCallback((next: EditorView | null, noteId: string) => {
    if (!next) {
      if (editor.current?.noteId === noteId) editor.current = null;
      return;
    }
    editor.current = { view: next, noteId };
    if (showing.current === "notes") next.focus();
    const waiting = whenOpen.current;
    if (waiting?.noteId !== noteId) return;
    whenOpen.current = null;
    waiting.act(next);
  }, []);

  /** Does `act` in a note's editor: now when it is open, else as soon as it opens. */
  const inEditor = useCallback((noteId: string, act: (view: EditorView) => void) => {
    const open = editor.current;
    if (open?.noteId === noteId) act(open.view);
    else whenOpen.current = { noteId, act };
  }, []);

  /** The editor of note `noteId`, when it is the one open. */
  const editorOf = useCallback((noteId: string): EditorView | null => {
    const open = editor.current;
    return open?.noteId === noteId ? open.view : null;
  }, []);

  /** Puts the keyboard where the shown part of the window takes it, once it is drawn. */
  const focusView = useCallback((shown: QuickNoteView) => {
    requestAnimationFrame(() => {
      if (shown === "clipboard") {
        searchRef.current?.focus();
        return;
      }
      editor.current?.view.requestMeasure();
      editor.current?.view.focus();
    });
  }, []);

  return { onView, inEditor, editorOf, focusView, searchRef };
}
