import type { CaptureApi } from "../captureApi";
import { ClipboardFooter } from "./ClipboardFooter";
import { AccessNotice, HistoryOff } from "./ClipboardNotices";
import { ClipboardRow } from "./ClipboardRow";
import type { ClipboardActions } from "./clipboardActions";
import { clipMeta } from "./clipText";
import { keepTheSearchFocused } from "./keepSearchFocused";
import type { ClipboardHistoryState } from "./useClipboardHistory";
import { useClearConfirmation } from "./useClearConfirmation";
import { useClipboardSearch } from "./useClipboardSearch";
import { useHistoryControls } from "./useHistoryControls";
import { useRowActions } from "./useRowActions";

export type { ClipboardActions } from "./clipboardActions";

export interface ClipboardViewProps {
  api: CaptureApi;
  history: ClipboardHistoryState;
  actions: ClipboardActions;
  searchRef: React.RefObject<HTMLInputElement>;
}

/** What was copied lately, to find, paste again, or put into a note. */
export function ClipboardView({ api, history, actions, searchRef }: ClipboardViewProps) {
  const search = useClipboardSearch(history, actions);
  const clearing = useClearConfirmation(history.clear);
  const controls = useHistoryControls(history);
  const rowActions = useRowActions(history, actions);

  if (history.enabled === false) return <HistoryOff onTurnOn={controls.turnOn} />;

  const picked = new Set(history.selectedIds);

  return (
    <div className="quick-note__clipboard">
      <input
        ref={searchRef}
        className="quick-note__search"
        type="search"
        aria-label="Search what you copied"
        placeholder="Search what you copied"
        value={history.query}
        onChange={search.onChange}
        onKeyDown={search.onKeyDown}
      />
      {history.access === "allowed" ? null : <AccessNotice access={history.access} onOpenSettings={controls.openSettings} />}
      <ul
        className="quick-note__clips"
        role="listbox"
        aria-label="Copied lately"
        aria-multiselectable="true"
        onMouseDown={keepTheSearchFocused}
      >
        {history.items.map((item) => (
          <ClipboardRow
            key={item.id}
            api={api}
            item={item}
            selected={picked.has(item.id)}
            current={item.id === history.focusId}
            meta={clipMeta(item)}
            actions={rowActions}
          />
        ))}
        {history.items.length === 0 ? (
          <li className="quick-note__empty">{history.query ? "Nothing you copied matches." : "Copy something in any app and it appears here."}</li>
        ) : null}
      </ul>
      <ClipboardFooter
        error={history.error}
        pickedCount={history.selectedIds.length}
        confirmingClear={clearing.confirming}
        onClear={clearing.clear}
        onKeep={clearing.keep}
        onAskToClear={clearing.ask}
        onTurnOff={controls.turnOff}
      />
    </div>
  );
}
