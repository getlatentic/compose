import { ChevronDown } from "lucide-react";
import { createPortal } from "react-dom";

import { PickerList } from "./PickerList";
import type { PickerSection } from "./pickerTypes";
import { usePopupPicker } from "./usePopupPicker";

export type { PickerItem, PickerSection } from "./pickerTypes";

interface PopupPickerProps {
  /** Names the control for assistive technology. */
  readonly label: string;
  readonly selectedId: string;
  readonly sections: readonly PickerSection[];
  readonly onSelect: (id: string) => void;
  /** Shown above the list; filters items by label. */
  readonly searchPlaceholder?: string;
  /** Shown when the list is still being gathered (installed fonts). */
  readonly loadingNote?: string;
}

/**
 * A Mac pop-up button: the current choice, and a short list under it to
 * change it. Stays compact however many choices there are, with sections
 * and, for long lists, a search field. Arrow keys move, Return chooses,
 * Escape closes.
 */
export function PopupPicker({ label, selectedId, sections, onSelect, searchPlaceholder, loadingNote }: PopupPickerProps) {
  const picker = usePopupPicker({ sections, selectedId, onSelect });
  const { position, selected } = picker;
  const open = position !== null;

  return (
    <>
      <button
        ref={picker.buttonRef}
        type="button"
        className="popup-picker__button"
        aria-label={`${label}: ${selected?.label ?? ""}`}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? picker.listId : undefined}
        onClick={picker.toggle}
        onKeyDown={open ? picker.onKeyDown : undefined}
      >
        {selected?.leading}
        <span className="popup-picker__value" style={selected?.labelStyle}>
          {selected?.label ?? ""}
        </span>
        <ChevronDown size={14} className="popup-picker__chevron" aria-hidden />
      </button>
      {position
        ? createPortal(
            <div ref={picker.listRef} className="popup-picker__popover" style={position} onKeyDown={picker.onKeyDown}>
              {searchPlaceholder ? (
                <input
                  className="popup-picker__search"
                  type="search"
                  placeholder={searchPlaceholder}
                  aria-label={searchPlaceholder}
                  value={picker.query}
                  onChange={picker.onQueryChange}
                  autoFocus
                />
              ) : null}
              <PickerList
                id={picker.listId}
                label={label}
                sections={picker.visible}
                active={picker.active}
                selectedId={selectedId}
                focusable={!searchPlaceholder}
                emptyNote={loadingNote ?? "Nothing matches."}
                onChoose={picker.choose}
                onHover={picker.highlight}
              />
            </div>,
            document.body,
          )
        : null}
    </>
  );
}
