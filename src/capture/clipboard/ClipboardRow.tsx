import { memo } from "react";

import type { CaptureApi, ClipboardSummary } from "../captureApi";
import { CopyIcon, IntoNoteIcon, NewNoteIcon, PinIcon, TrashIcon } from "../icons";
import { ClipIcon } from "./ClipIcon";
import type { ClipboardActions } from "./clipboardActions";
import { clipMeta, clipText } from "./clipText";
import type { ClipboardHistoryState } from "./useClipboardHistory";
import { useClipRow } from "./useClipRow";

interface ClipboardRowProps {
  api: CaptureApi;
  item: ClipboardSummary;
  selected: boolean;
  /** The one the keyboard is on, which the list scrolls to. */
  current: boolean;
  history: ClipboardHistoryState;
  actions: ClipboardActions;
}

export const ClipboardRow = memo(function ClipboardRow({ api, item, selected, current, history, actions }: ClipboardRowProps) {
  const clip = useClipRow(item, current, history, actions);
  return (
    <li
      ref={clip.row}
      role="option"
      aria-selected={selected}
      className="quick-note__clip"
      onClick={clip.choose}
      onDoubleClick={clip.use}
    >
      <span className="quick-note__clip-kind" aria-hidden>
        <ClipIcon api={api} item={item} />
      </span>
      <span className="quick-note__clip-body">
        <span className="quick-note__clip-text">{clipText(item)}</span>
        <span className="quick-note__clip-meta">{clipMeta(item)}</span>
      </span>
      <span className="quick-note__clip-actions">
        <button type="button" aria-label="Copy to paste anywhere" title="Copy to paste anywhere (↩)" onClick={clip.copy}>
          <CopyIcon />
        </button>
        <button type="button" aria-label="Put in the note" title="Put in the note (⌘↩)" onClick={clip.insert}>
          <IntoNoteIcon />
        </button>
        <button type="button" aria-label="New note from this" title="New note from this (⌘N)" onClick={clip.newNote}>
          <NewNoteIcon />
        </button>
        <button type="button" aria-label={item.pinned ? "Unpin" : "Pin"} title={item.pinned ? "Unpin (⌘P)" : "Pin, to keep it (⌘P)"} onClick={clip.pin}>
          <PinIcon filled={item.pinned} />
        </button>
        <button type="button" aria-label="Forget" title="Forget" onClick={clip.forget}>
          <TrashIcon />
        </button>
      </span>
    </li>
  );
});
