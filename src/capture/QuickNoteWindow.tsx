import type { CaptureApi } from "./captureApi";
import { ClipboardView } from "./clipboard/ClipboardView";
import { NotesView } from "./notes/NotesView";
import { QuickNoteBar } from "./QuickNoteBar";
import { useQuickNote } from "./useQuickNote";

/**
 * The quick-note window: the notes jotted in it, each kept until saved into the
 * workspace, and the clipboard history, whose entries paste again anywhere or
 * go into a note. Opens over any app on a shortcut; Esc puts it away.
 */
export function QuickNoteWindow({ api }: { api: CaptureApi }) {
  const quick = useQuickNote(api);
  return (
    <main className="quick-note">
      <QuickNoteBar
        view={quick.view}
        noteCount={quick.notes.notes.length}
        destination={quick.destination}
        onShowNotes={quick.showNotes}
        onShowClipboard={quick.showClipboard}
      />
      <div className="quick-note__view" hidden={quick.view !== "notes"}>
        <NotesView
          api={api}
          notes={quick.notes}
          saving={quick.saving}
          onView={quick.onView}
          onNewNote={quick.newNote}
          onSave={quick.save}
          onClose={quick.close}
        />
      </div>
      <div className="quick-note__view" hidden={quick.view !== "clipboard"}>
        <ClipboardView api={api} history={quick.history} actions={quick.actions} searchRef={quick.searchRef} />
      </div>
    </main>
  );
}
