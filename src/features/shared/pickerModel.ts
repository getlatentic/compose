import type { PickerItem, PickerSection } from "./pickerTypes";

/** Rows drawn at once while searching a long list. */
export const MAX_ROWS = 120;
/** Room needed under the button to open the list downward. */
export const ROOM_BELOW_PX = 320;
/** Gap between the button and the list. */
const GAP_PX = 4;

/** The sections with only the items whose label holds `query`, at most {@link MAX_ROWS} in all. */
export function filterSections(sections: readonly PickerSection[], query: string): PickerSection[] {
  const needle = query.trim().toLowerCase();
  let budget = MAX_ROWS;
  return sections
    .map((section) => {
      const matching = needle ? section.items.filter((item) => item.label.toLowerCase().includes(needle)) : section.items;
      const items = matching.slice(0, budget);
      budget -= items.length;
      return { ...section, items };
    })
    .filter((section) => section.items.length > 0);
}

export const itemsOf = (sections: readonly PickerSection[]): PickerItem[] => sections.flatMap((section) => section.items);

/** Each section's first option's index in the whole list. */
export function sectionStarts(sections: readonly PickerSection[]): number[] {
  let next = 0;
  return sections.map((section) => {
    const start = next;
    next += section.items.length;
    return start;
  });
}

/** The index the highlight starts on when the list opens: the current choice, or the top. */
export function startIndex(items: readonly PickerItem[], selectedId: string): number {
  return Math.max(0, items.findIndex((item) => item.id === selectedId));
}

export const nextIndex = (index: number, count: number): number => Math.min(count - 1, index + 1);
export const previousIndex = (index: number): number => Math.max(0, index - 1);

/** The button's edges, as the browser measures them. */
export interface ButtonRect {
  readonly top: number;
  readonly bottom: number;
  readonly left: number;
  readonly width: number;
}

export type PopoverPosition =
  | { top: number; left: number; minInlineSize: number }
  | { bottom: number; left: number; minInlineSize: number };

/** Under the button, or above it when the window has too little room below. */
export function popoverPosition(rect: ButtonRect, windowHeight: number): PopoverPosition {
  const below = windowHeight - rect.bottom;
  return below > ROOM_BELOW_PX
    ? { top: rect.bottom + GAP_PX, left: rect.left, minInlineSize: rect.width }
    : { bottom: windowHeight - rect.top + GAP_PX, left: rect.left, minInlineSize: rect.width };
}
