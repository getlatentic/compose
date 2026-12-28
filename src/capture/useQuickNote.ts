import { useCallback, useEffect, useState } from "react";

import type { CaptureApi, QuickNoteView } from "./captureApi";
import { useClipboardHistory } from "./clipboard/useClipboardHistory";
import { useQuickNotes } from "./notes/useQuickNotes";
import { useClipActions } from "./useClipActions";
import { useNoteEditor } from "./useNoteEditor";
import { useQuickNoteKeys } from "./useQuickNoteKeys";
import { useWindowShown } from "./useWindowShown";

/**
 * The quick-note window as a whole: the notes, the clipboard history, which
 * of the two is shown, and what saving, closing and the shortcuts do.
 */
export function useQuickNote(api: CaptureApi) {
  const [view, setView] = useState<QuickNoteView>("notes");
  const [saving, setSaving] = useState(false);
  const notes = useQuickNotes(api);
  const history = useClipboardHistory(api.clipboard);
  const editor = useNoteEditor(view);

  const { openOnNewest } = history;
  const { focusView } = editor;
  const show = useCallback(
    (shown: QuickNoteView) => {
      setView(shown);
      if (shown === "clipboard") openOnNewest();
      focusView(shown);
    },
    [focusView, openOnNewest],
  );
  const destination = useWindowShown(api, show);

  const keepNotes = notes.flush;
  useEffect(() => {
    const onBlur = () => void keepNotes();
    window.addEventListener("blur", onBlur);
    return () => window.removeEventListener("blur", onBlur);
  }, [keepNotes]);
  useEffect(() => {
    const stop = api.beforeQuit(keepNotes);
    return () => void stop.then((unlisten) => unlisten());
  }, [api, keepNotes]);

  const close = useCallback(async () => {
    await keepNotes();
    await api.close();
  }, [api, keepNotes]);

  const save = useCallback(async () => {
    const active = notes.active;
    if (!active || saving) return;
    setSaving(true);
    await notes.save(active.id);
    setSaving(false);
  }, [notes, saving]);

  const { inEditor } = editor;
  const newNote = useCallback(() => {
    inEditor(notes.create().id, (opened) => opened.focus());
  }, [inEditor, notes]);

  const actions = useClipActions({
    api,
    items: history.items,
    activeNote: notes.active,
    createNote: notes.create,
    close,
    show,
    inEditor,
    editorOf: editor.editorOf,
  });
  useQuickNoteKeys({ view, notes, history, actions, close, save, newNote, show });

  const showNotes = useCallback(() => show("notes"), [show]);
  const showClipboard = useCallback(() => show("clipboard"), [show]);

  return { view, destination, saving, notes, history, actions, searchRef: editor.searchRef, onView: editor.onView, newNote, save, close, showNotes, showClipboard };
}
