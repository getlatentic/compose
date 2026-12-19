import type { ClipboardActions } from "./clipboardActions";
import type { ClipboardHistoryState } from "./useClipboardHistory";

/** What a row can ask for: the history's picking and keeping, and the window's paste and insert. */
export type RowActions = Pick<ClipboardHistoryState, "select" | "toggle" | "extendTo" | "pin" | "forget"> & ClipboardActions;
