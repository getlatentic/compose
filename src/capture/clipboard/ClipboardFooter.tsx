import { keepTheSearchFocused } from "./keepSearchFocused";

interface ClipboardFooterProps {
  error: string | null;
  /** How many entries are picked. */
  pickedCount: number;
  confirmingClear: boolean;
  onClear: () => void;
  onKeep: () => void;
  onAskToClear: () => void;
  onTurnOff: () => void;
}

/** Below the list: what went wrong, or the clear question, or the keys; and the history's own buttons. */
export function ClipboardFooter({ error, pickedCount, confirmingClear, onClear, onKeep, onAskToClear, onTurnOff }: ClipboardFooterProps) {
  return (
    <footer className="quick-note__footer" onMouseDown={keepTheSearchFocused}>
      {error ? (
        <span role="alert" className="quick-note__error">
          {error}
        </span>
      ) : null}
      {confirmingClear ? (
        <span role="alert" className="quick-note__confirm">
          Forget every copy that is not pinned?
          <button type="button" className="quick-note__action quick-note__action--danger" onClick={onClear}>
            Clear
          </button>
          <button type="button" className="quick-note__action" onClick={onKeep}>
            Keep
          </button>
        </span>
      ) : (
        <span className="quick-note__hints">
          {pickedCount > 1 ? (
            <>
              <kbd>↩</kbd> Copy {pickedCount} together <kbd>⌘↩</kbd> Put them in the note <kbd>⌘N</kbd>{" "}
              New note from them
            </>
          ) : (
            <>
              <kbd>↩</kbd> Copy to paste anywhere <kbd>⌘↩</kbd> Into the note <kbd>⌘N</kbd> New note <kbd>⌘</kbd>-click
              for several
            </>
          )}
        </span>
      )}
      <span className="quick-note__spacer" />
      <button type="button" className="quick-note__action quick-note__action--quiet" onClick={onAskToClear}>
        Clear history
      </button>
      <button type="button" className="quick-note__action quick-note__action--quiet" onClick={onTurnOff}>
        Turn off
      </button>
    </footer>
  );
}
