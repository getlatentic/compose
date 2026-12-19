import { useCallback, useMemo } from "react";
import type { EditorView } from "@codemirror/view";

import type { CaptureApi, ClipboardSummary, QuickNote } from "./captureApi";
import type { ClipboardActions } from "./clipboard/clipboardActions";
import { entryMarkdown } from "./clipboard/entryMarkdown";
import { gatherClips, inCopyOrder, textToInsert } from "./quickNoteModel";

interface ClipActionsInput {
  api: CaptureApi;
  items: readonly ClipboardSummary[];
  activeNote: QuickNote | null;
  createNote: () => QuickNote;
  close: () => Promise<void>;
  show: (view: "notes") => void;
  inEditor: (noteId: string, act: (view: EditorView) => void) => void;
  editorOf: (noteId: string) => EditorView | null;
}

/** What the clipboard's buttons do with the copies picked: paste them anywhere, or put them in a note. */
export function useClipActions({ api, items, activeNote, createNote, close, show, inEditor, editorOf }: ClipActionsInput): ClipboardActions {
  const insertInto = useCallback(
    async (noteId: string, entryIds: string[]) => {
      const gathered = await gatherClips(entryIds, {
        entry: (entryId) => api.clipboard.entry(entryId),
        toMarkdown: (entry) => entryMarkdown(entry, (relativePath, bytes) => api.keepImage(noteId, relativePath, bytes)),
      });
      const view = editorOf(noteId);
      if (gathered.parts.length === 0 || !view) return;
      const { from } = view.state.selection.main;
      view.dispatch(view.state.replaceSelection(textToInsert(gathered, from > view.state.doc.lineAt(from).from)));
      view.focus();
    },
    [api, editorOf],
  );

  return useMemo(
    () => ({
      use: (ids) =>
        void (async () => {
          await api.clipboard.copy(inCopyOrder(items, ids));
          await close();
        })(),
      insert: (ids) => {
        if (!activeNote) return;
        show("notes");
        void insertInto(activeNote.id, inCopyOrder(items, ids));
      },
      newNote: (ids) => {
        const note = createNote();
        show("notes");
        inEditor(note.id, () => void insertInto(note.id, inCopyOrder(items, ids)));
      },
    }),
    [api, items, activeNote, createNote, close, show, inEditor, insertInto],
  );
}
