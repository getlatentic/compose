import { useCallback, type ChangeEvent, type KeyboardEvent } from "react";

import { searchKeyIntent } from "./searchKeys";
import type { ClipboardActions } from "./clipboardActions";
import type { ClipboardHistoryState } from "./useClipboardHistory";

/** The search box: typing narrows the list; the arrows and Return work the list from it. */
export function useClipboardSearch(history: ClipboardHistoryState, actions: ClipboardActions) {
  const { setQuery, move, extend, selectedIds } = history;
  const { use } = actions;
  const onChange = useCallback((event: ChangeEvent<HTMLInputElement>) => setQuery(event.target.value), [setQuery]);
  const onKeyDown = useCallback(
    (event: KeyboardEvent<HTMLInputElement>) => {
      const intent = searchKeyIntent(event, selectedIds.length);
      if (!intent) return;
      event.preventDefault();
      if (intent.kind === "use") use(selectedIds);
      else if (intent.extend) extend(intent.step);
      else move(intent.step);
    },
    [use, extend, move, selectedIds],
  );
  return { onChange, onKeyDown };
}
