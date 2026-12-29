import { useCallback, useEffect, useRef, type MouseEvent } from "react";
import { createPortal } from "react-dom";

import { IconMenuRowContent } from "../shared/IconMenu";
import type { InsertItem } from "./insertItems";
import { takeSlashItem } from "./slashMenuKeys";
import { useSlashMenuStore, type OpenSlashMenu } from "./slashMenuStore";
import { usePlaceByLine } from "./usePlaceByLine";

/** The menu under a line with a `/word` on it. The caret stays in the note,
 *  so the keys go to the editor and this only shows what they do. */
export function SlashMenu() {
  const open = useSlashMenuStore((state) => state.open);
  return open ? createPortal(<SlashMenuList menu={open} />, document.body) : null;
}

const keepCaret = (event: MouseEvent): void => event.preventDefault();

function SlashMenuList({ menu }: { readonly menu: OpenSlashMenu }) {
  const { view, items, index, line } = menu;
  const ref = usePlaceByLine<HTMLUListElement>(line);
  const pick = useCallback((item: InsertItem) => takeSlashItem(view, item), [view]);
  return (
    <ul ref={ref} className="new-menu__panel slash-menu" role="listbox" aria-label="Insert" onMouseDown={keepCaret}>
      {items.map((item, at) => (
        <SlashMenuRow key={item.key} item={item} isChosen={at === index} onPick={pick} />
      ))}
    </ul>
  );
}

interface SlashMenuRowProps {
  readonly item: InsertItem;
  readonly isChosen: boolean;
  readonly onPick: (item: InsertItem) => void;
}

function SlashMenuRow({ item, isChosen, onPick }: SlashMenuRowProps) {
  const ref = useRef<HTMLLIElement>(null);
  const click = useCallback(() => onPick(item), [item, onPick]);
  useEffect(() => {
    if (isChosen) ref.current?.scrollIntoView?.({ block: "nearest" });
  }, [isChosen]);
  return (
    <li ref={ref} role="option" aria-selected={isChosen} className={`new-menu__item${isChosen ? " new-menu__item--chosen" : ""}`} onClick={click}>
      <IconMenuRowContent item={item} />
    </li>
  );
}
