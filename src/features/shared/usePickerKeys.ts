import { useCallback, type KeyboardEvent } from "react";

import { nextIndex, previousIndex } from "./pickerModel";
import type { PickerItem } from "./pickerTypes";

interface PickerKeysInput {
  items: readonly PickerItem[];
  active: number;
  setActive: (update: (index: number) => number) => void;
  choose: (id: string) => void;
  close: () => void;
}

/** Arrow keys move the highlight, Return chooses it, Escape closes. */
export function usePickerKeys({ items, active, setActive, choose, close }: PickerKeysInput) {
  return useCallback(
    (event: KeyboardEvent) => {
      const moves: Record<string, () => void> = {
        Escape: close,
        ArrowDown: () => setActive((index) => nextIndex(index, items.length)),
        ArrowUp: () => setActive(previousIndex),
        Enter: () => items[active] && choose(items[active].id),
      };
      const move = moves[event.key];
      if (!move) return;
      event.preventDefault();
      move();
    },
    [close, items, active, setActive, choose],
  );
}
