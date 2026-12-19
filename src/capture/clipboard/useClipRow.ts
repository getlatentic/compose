import { useCallback, useEffect, useRef, type MouseEvent } from "react";

import type { ClipboardSummary } from "../captureApi";
import type { ClipboardActions } from "./clipboardActions";
import type { ClipboardHistoryState } from "./useClipboardHistory";

/** One entry's refs and handlers: the row scrolls to the keyboard, and each click reports what was meant. */
export function useClipRow(item: ClipboardSummary, current: boolean, history: ClipboardHistoryState, actions: ClipboardActions) {
  const row = useRef<HTMLLIElement>(null);
  useEffect(() => {
    if (current) row.current?.scrollIntoView({ block: "nearest" });
  }, [current]);
  const id = item.id;
  /** Plain picks this entry; ⌘ takes it in or out; ⇧ reaches back to where picking started. */
  const choose = useCallback(
    (event: MouseEvent) => {
      if (event.metaKey) history.toggle(id);
      else if (event.shiftKey) history.extendTo(id);
      else history.select(id);
    },
    [history, id],
  );
  const use = useCallback(() => actions.use([id]), [actions, id]);
  const insert = useCallback(
    (event: MouseEvent) => {
      event.stopPropagation();
      actions.insert([id]);
    },
    [actions, id],
  );
  const newNote = useCallback(
    (event: MouseEvent) => {
      event.stopPropagation();
      actions.newNote([id]);
    },
    [actions, id],
  );
  const copy = useCallback(
    (event: MouseEvent) => {
      event.stopPropagation();
      actions.use([id]);
    },
    [actions, id],
  );
  const pin = useCallback(
    (event: MouseEvent) => {
      event.stopPropagation();
      void history.pin([id], !item.pinned);
    },
    [history, id, item.pinned],
  );
  const forget = useCallback(
    (event: MouseEvent) => {
      event.stopPropagation();
      void history.forget(id);
    },
    [history, id],
  );
  return { row, choose, use, insert, newNote, copy, pin, forget };
}
