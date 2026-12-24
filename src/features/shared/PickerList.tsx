import { Check } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef } from "react";

import { sectionStarts } from "./pickerModel";
import type { PickerItem, PickerSection } from "./pickerTypes";

interface PickerListProps {
  readonly id: string;
  readonly label: string;
  readonly sections: readonly PickerSection[];
  readonly active: number;
  readonly selectedId: string;
  /** The list takes focus itself when there is no search field to hold it. */
  readonly focusable: boolean;
  readonly emptyNote: string;
  readonly onChoose: (id: string) => void;
  readonly onHover: (index: number) => void;
}

/** The sections and their options; the highlighted one scrolls into view. */
export function PickerList({ id, label, sections, active, selectedId, focusable, emptyNote, onChoose, onHover }: PickerListProps) {
  const listRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    listRef.current?.querySelector<HTMLElement>(`[data-index="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);
  // WebKit does not focus a button on click, so keys reach the list only if it asks.
  useEffect(() => {
    if (focusable) listRef.current?.focus({ preventScroll: true });
  }, [focusable]);
  const starts = useMemo(() => sectionStarts(sections), [sections]);
  return (
    <div ref={listRef} id={id} className="popup-picker__list" role="listbox" aria-label={label} tabIndex={focusable ? 0 : -1}>
      {sections.map((section, sectionIndex) => (
        <div key={section.title ?? "items"} role="group" aria-label={section.title}>
          {section.title ? <p className="popup-picker__section">{section.title}</p> : null}
          {section.items.map((item, itemIndex) => {
            const index = starts[sectionIndex] + itemIndex;
            return (
              <PickerOption
                key={item.id}
                item={item}
                index={index}
                active={index === active}
                selected={item.id === selectedId}
                onChoose={onChoose}
                onHover={onHover}
              />
            );
          })}
        </div>
      ))}
      {sections.length === 0 ? <p className="popup-picker__note">{emptyNote}</p> : null}
    </div>
  );
}

interface PickerOptionProps {
  readonly item: PickerItem;
  readonly index: number;
  readonly active: boolean;
  readonly selected: boolean;
  readonly onChoose: (id: string) => void;
  readonly onHover: (index: number) => void;
}

function PickerOption({ item, index, active, selected, onChoose, onHover }: PickerOptionProps) {
  const handleClick = useCallback(() => onChoose(item.id), [onChoose, item.id]);
  const handleEnter = useCallback(() => onHover(index), [onHover, index]);
  return (
    <div
      role="option"
      aria-selected={selected}
      data-index={index}
      className={`popup-picker__option${active ? " popup-picker__option--active" : ""}`}
      onClick={handleClick}
      onPointerEnter={handleEnter}
    >
      <span className="popup-picker__check" aria-hidden>
        {selected ? <Check size={13} /> : null}
      </span>
      {item.leading}
      <span className="popup-picker__label" style={item.labelStyle}>
        {item.label}
      </span>
    </div>
  );
}
