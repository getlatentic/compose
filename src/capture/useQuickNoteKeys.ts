import type { ClipboardActions } from "./clipboard/clipboardActions";
import type { ClipboardHistoryState } from "./clipboard/useClipboardHistory";
import type { QuickNotes } from "./notes/useQuickNotes";
import type { QuickNoteView } from "./captureApi";
import { neighbourNoteId, newNoteIntent, pinRequest } from "./quickNoteModel";
import { useWindowKeys } from "./useWindowKeys";

interface QuickNoteKeysInput {
  view: QuickNoteView;
  notes: QuickNotes;
  history: ClipboardHistoryState;
  actions: ClipboardActions;
  close: () => Promise<void>;
  save: () => Promise<void>;
  newNote: () => void;
  show: (view: QuickNoteView) => void;
}

/** Wires the window's shortcuts to what they do in the notes and the clipboard. */
export function useQuickNoteKeys({ view, notes, history, actions, close, save, newNote, show }: QuickNoteKeysInput): void {
  useWindowKeys({
    view,
    close: () => void close(),
    save: () => void save(),
    newNote: () => {
      const intent = newNoteIntent(view, history.selectedIds.length);
      if (intent === "fromClips") actions.newNote(history.selectedIds);
      else if (intent === "blank") newNote();
    },
    insertClip: () => {
      if (history.selectedIds.length > 0) actions.insert(history.selectedIds);
    },
    pinClip: () => {
      const request = pinRequest(history.items, history.selectedIds);
      if (request) void history.pin(request.ids, request.pinned);
    },
    switchView: () => show(view === "notes" ? "clipboard" : "notes"),
    stepNote: (step) => {
      const next = neighbourNoteId(notes.notes, notes.active?.id ?? null, step);
      if (next) notes.select(next);
    },
  });
}
