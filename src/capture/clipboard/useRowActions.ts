import { useMemo } from "react";

import type { ClipboardActions } from "./clipboardActions";
import type { RowActions } from "./rowActions";
import type { ClipboardHistoryState } from "./useClipboardHistory";

/** The row's actions as one object that stays the same while the callbacks in it do. */
export function useRowActions({ select, toggle, extendTo, pin, forget }: ClipboardHistoryState, { use, insert, newNote }: ClipboardActions): RowActions {
  return useMemo(() => ({ select, toggle, extendTo, pin, forget, use, insert, newNote }), [select, toggle, extendTo, pin, forget, use, insert, newNote]);
}
