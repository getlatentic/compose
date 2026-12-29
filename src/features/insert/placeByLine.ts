export interface LineOnScreen {
  readonly left: number;
  readonly top: number;
  readonly bottom: number;
}

interface Size {
  readonly width: number;
  readonly height: number;
}

const GAP = 6;
const EDGE = 8;

/** Where a box of `size` goes for a line of the note: under it, or over it
 *  where there is more room there, and always inside the window. */
export function placeByLine(line: LineOnScreen, size: Size, window: Size): { left: number; top: number } {
  const below = window.height - line.bottom - GAP;
  const above = line.top - GAP;
  const isUnder = below >= size.height + EDGE || below >= above;
  const top = isUnder ? line.bottom + GAP : line.top - GAP - size.height;
  const within = (value: number, most: number): number => Math.max(EDGE, Math.min(value, most - EDGE));
  return { left: within(line.left, window.width - size.width), top: within(top, window.height - size.height) };
}
