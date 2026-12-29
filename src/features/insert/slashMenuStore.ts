import type { EditorView } from "@codemirror/view";
import { create } from "zustand";

import type { InsertItem } from "./insertItems";
import type { LineOnScreen } from "./placeByLine";

/** The list and its rows, by which a screen reader follows the choice. */
export const SLASH_LIST_ID = "slash-menu";
export const slashRowId = (item: InsertItem): string => `${SLASH_LIST_ID}-${item.key}`;

export interface OpenSlashMenu {
  readonly view: EditorView;
  readonly items: readonly InsertItem[];
  readonly index: number;
  /** The line the menu stands under, on the screen. */
  readonly line: LineOnScreen;
}

export const useSlashMenuStore = create<{ readonly open: OpenSlashMenu | null }>(() => ({ open: null }));
