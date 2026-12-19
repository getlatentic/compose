import type { MouseEvent } from "react";

/** A click on an entry or a button leaves the keyboard in the search box, where Return and the arrows work. */
export function keepTheSearchFocused(event: MouseEvent): void {
  event.preventDefault();
}
