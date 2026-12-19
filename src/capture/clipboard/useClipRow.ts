import { useCallback, useEffect, useRef, type MouseEvent } from "react";

import type { ClipboardSummary } from "../captureApi";
import type { RowActions } from "./rowActions";

/** One entry's refs and handlers: the row scrolls to the keyboard, and each click reports what was meant. */
export function useClipRow(item: ClipboardSummary, current: boolean, rowActions: RowActions) {
  const row = useRef<HTMLLIElement>(null);
  useEffect(() => {
    if (current) row.current?.scrollIntoView({ block: "nearest" });
  }, [current]);
  const id = item.id;
  /** Plain picks this entry; ⌘ takes it in or out; ⇧ reaches back to where picking started. */
  const choose = useCallback(
    (event: MouseEvent) => {
      if (event.metaKey) rowActions.toggle(id);
      else if (event.shiftKey) rowActions.extendTo(id);
      else rowActions.select(id);
    },
    [rowActions, id],
  );
  const use = useCallback(() => rowActions.use([id]), [rowActions, id]);
  const insert = useCallback(
    (event: MouseEvent) => {
      event.stopPropagation();
      rowActions.insert([id]);
    },
    [rowActions, id],
  );
  const newNote = useCallback(
    (event: MouseEvent) => {
      event.stopPropagation();
      rowActions.newNote([id]);
    },
    [rowActions, id],
  );
  const copy = useCallback(
    (event: MouseEvent) => {
      event.stopPropagation();
      rowActions.use([id]);
    },
    [rowActions, id],
  );
  const pin = useCallback(
    (event: MouseEvent) => {
      event.stopPropagation();
      void rowActions.pin([id], !item.pinned);
    },
    [rowActions, id, item.pinned],
  );
  const forget = useCallback(
    (event: MouseEvent) => {
      event.stopPropagation();
      void rowActions.forget(id);
    },
    [rowActions, id],
  );
  return { row, choose, use, insert, newNote, copy, pin, forget };
}
