import { useCallback, useMemo, useRef } from "react";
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
export function useClipActions(input: ClipActionsInput): ClipboardActions {
  // Read at the moment of use, so the actions can stay one object and the rows that hold them are not drawn again.
  const latest = useRef(input);
  latest.current = input;

  const insertInto = useCallback(
    async (noteId: string, entryIds: string[]) => {
      const { api, editorOf } = latest.current;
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
    [],
  );

  return useMemo(
    () => ({
      use: (ids) =>
        void (async () => {
          const { api, items, close } = latest.current;
          await api.clipboard.copy(inCopyOrder(items, ids));
          await close();
        })(),
      insert: (ids) => {
        const { items, activeNote, show } = latest.current;
        if (!activeNote) return;
        show("notes");
        void insertInto(activeNote.id, inCopyOrder(items, ids));
      },
      newNote: (ids) => {
        const { items, createNote, show, inEditor } = latest.current;
        const note = createNote();
        show("notes");
        inEditor(note.id, () => void insertInto(note.id, inCopyOrder(items, ids)));
      },
    }),
    [insertInto],
  );
}
