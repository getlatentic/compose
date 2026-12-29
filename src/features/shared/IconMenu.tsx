import type { LucideIcon } from "lucide-react";
import { useCallback, type KeyboardEvent, type PointerEvent, type Ref } from "react";
import { createPortal } from "react-dom";

import type { AnchoredCoords } from "./useAnchoredPopover";

export interface IconMenuItem {
  readonly key: string;
  readonly label: string;
  /** What stands at the end of the row: its keys, or what to type for it. */
  readonly hint?: string;
  readonly Icon: LucideIcon;
}

interface IconMenuProps<Item extends IconMenuItem> {
  readonly label: string;
  readonly menuRef: Ref<HTMLDivElement>;
  readonly coords: AnchoredCoords;
  readonly groups: readonly (readonly Item[])[];
  readonly onPick: (item: Item) => void;
}

/** A menu of rows, each an icon, a label and a hint, in Compose's own surface.
 *  A native menu cannot draw icons this way. Up and Down move between rows. */
export function IconMenu<Item extends IconMenuItem>({ label, menuRef, coords, groups, onPick }: IconMenuProps<Item>) {
  const { top, bottom, left, width } = coords;
  return createPortal(
    <div
      ref={menuRef}
      className={`new-menu__panel${top === undefined ? "" : " new-menu__panel--below"}`}
      role="menu"
      aria-label={label}
      onKeyDown={moveFocus}
      style={{ top, bottom, left, inlineSize: width }}
    >
      {groups.map((group) => (
        <div className="new-menu__group" key={group[0].key} role="none">
          {group.map((item) => (
            <IconMenuRow key={item.key} item={item} onPick={onPick} />
          ))}
        </div>
      ))}
    </div>,
    document.body,
  );
}

function IconMenuRow<Item extends IconMenuItem>({ item, onPick }: { item: Item; onPick: (item: Item) => void }) {
  const click = useCallback(() => onPick(item), [onPick, item]);
  return (
    <button type="button" role="menuitem" className="new-menu__item" onClick={click} onPointerMove={focusRow}>
      <IconMenuRowContent item={item} />
    </button>
  );
}

export function IconMenuRowContent({ item: { Icon, label, hint } }: { item: IconMenuItem }) {
  return (
    <>
      <Icon size={18} strokeWidth={1.75} className="new-menu__item-icon" aria-hidden />
      <span className="new-menu__item-label">{label}</span>
      {hint ? <span className="new-menu__item-shortcut">{hint}</span> : null}
    </>
  );
}

/** The first row, which has the focus when a menu opens. */
export const firstMenuRow = (menu: HTMLElement): HTMLElement | null => menu.querySelector<HTMLElement>(".new-menu__item");

/** The row under the pointer has the focus, so that only one is lit. */
function focusRow({ currentTarget }: PointerEvent<HTMLButtonElement>): void {
  if (document.activeElement !== currentTarget) currentTarget.focus({ preventScroll: true });
}

/** Up and Down move between the rows, wrapping at the ends. */
function moveFocus(event: KeyboardEvent<HTMLDivElement>): void {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  event.preventDefault();
  const rows = [...event.currentTarget.querySelectorAll<HTMLButtonElement>(".new-menu__item")];
  const index = rows.indexOf(document.activeElement as HTMLButtonElement);
  const step = event.key === "ArrowDown" ? 1 : -1;
  rows[(index + step + rows.length) % rows.length]?.focus();
}
