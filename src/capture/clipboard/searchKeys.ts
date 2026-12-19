/** What a key in the search box asks of the list. */
export type SearchKeyIntent =
  | { kind: "move"; step: 1 | -1; extend: boolean }
  | { kind: "use" };

interface KeyPress {
  key: string;
  shiftKey: boolean;
  metaKey: boolean;
}

/** The arrows move the keyboard's place, shift extends the pick; Return uses what is picked (⌘↩ is the window's). */
export function searchKeyIntent(press: KeyPress, pickedCount: number): SearchKeyIntent | null {
  if (press.key === "ArrowDown" || press.key === "ArrowUp") {
    return { kind: "move", step: press.key === "ArrowDown" ? 1 : -1, extend: press.shiftKey };
  }
  if (press.key === "Enter" && !press.metaKey && pickedCount > 0) return { kind: "use" };
  return null;
}
