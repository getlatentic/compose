import type { EditorView } from "@codemirror/view";
import { create } from "zustand";

import type { InsertItem } from "./insertItems";
import type { LineOnScreen } from "./placeByLine";

export interface OpenSlashMenu {
  readonly view: EditorView;
  readonly items: readonly InsertItem[];
  readonly index: number;
  /** The line the menu stands under, on the screen. */
  readonly line: LineOnScreen;
}

export const useSlashMenuStore = create<{ readonly open: OpenSlashMenu | null }>(() => ({ open: null }));
