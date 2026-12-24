import { useCallback, useId, useMemo, useState, type ChangeEvent } from "react";

import { filterSections, itemsOf, startIndex } from "./pickerModel";
import type { PickerSection } from "./pickerTypes";
import { usePickerKeys } from "./usePickerKeys";
import { usePickerPopover } from "./usePickerPopover";

interface PopupPickerInput {
  sections: readonly PickerSection[];
  selectedId: string;
  onSelect: (id: string) => void;
}

/** A pop-up list's state: open or closed, what is typed to narrow it, and which row is highlighted. */
export function usePopupPicker({ sections, selectedId, onSelect }: PopupPickerInput) {
  const popover = usePickerPopover();
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const listId = useId();

  const selected = useMemo(() => itemsOf(sections).find((item) => item.id === selectedId), [sections, selectedId]);
  const visible = useMemo(() => filterSections(sections, query), [sections, query]);
  const items = useMemo(() => itemsOf(visible), [visible]);

  const { open: openPopover, close: closePopover, position } = popover;
  const close = useCallback(() => {
    setQuery("");
    closePopover();
  }, [closePopover]);
  const toggle = useCallback(() => {
    if (position) return close();
    setActive(startIndex(items, selectedId));
    openPopover();
  }, [position, close, openPopover, items, selectedId]);
  const choose = useCallback(
    (id: string) => {
      onSelect(id);
      close();
    },
    [onSelect, close],
  );
  const onKeyDown = usePickerKeys({ items, active, setActive, choose, close });
  const onQueryChange = useCallback((event: ChangeEvent<HTMLInputElement>) => {
    setQuery(event.target.value);
    setActive(0);
  }, []);

  return {
    buttonRef: popover.buttonRef,
    listRef: popover.listRef,
    position,
    listId,
    query,
    active,
    selected,
    visible,
    toggle,
    choose,
    onKeyDown,
    onQueryChange,
    highlight: setActive,
  };
}
