import type { QuickNoteView } from "./captureApi";

interface QuickNoteBarProps {
  view: QuickNoteView;
  noteCount: number;
  destination: string | null;
  onShowNotes: () => void;
  onShowClipboard: () => void;
}

/** The window's top: the two parts to switch between, and where notes are saved. */
export function QuickNoteBar({ view, noteCount, destination, onShowNotes, onShowClipboard }: QuickNoteBarProps) {
  return (
    <header className="quick-note__bar" data-tauri-drag-region>
      <div className="quick-note__tabs" role="tablist" aria-label="Quick note">
        <button type="button" role="tab" aria-selected={view === "notes"} className="quick-note__tab" onClick={onShowNotes}>
          Notes
          {noteCount > 1 ? <span className="quick-note__count">{noteCount}</span> : null}
        </button>
        <button type="button" role="tab" aria-selected={view === "clipboard"} className="quick-note__tab" onClick={onShowClipboard}>
          Clipboard
        </button>
      </div>
      <span className="quick-note__destination" data-tauri-drag-region>
        {destination ? `Saves to ${destination}` : "Open a workspace in Compose to save notes"}
      </span>
    </header>
  );
}
