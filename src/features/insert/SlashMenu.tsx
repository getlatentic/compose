import { useCallback, useEffect, useRef, type MouseEvent } from "react";
import { createPortal } from "react-dom";

import { IconMenuRowContent } from "../shared/IconMenu";
import type { InsertItem } from "./insertItems";
import { chooseSlashItem, takeSlashItem } from "./slashMenuKeys";
import { SLASH_LIST_ID, slashRowId, useSlashMenuStore, type OpenSlashMenu } from "./slashMenuStore";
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
  const choose = useCallback((item: InsertItem) => chooseSlashItem(view, item), [view]);
  return (
    <ul ref={ref} id={SLASH_LIST_ID} className="new-menu__panel slash-menu" role="listbox" aria-label="Insert" onMouseDown={keepCaret}>
      {items.map((item, at) => (
        <SlashMenuRow key={item.key} item={item} isChosen={at === index} onChoose={choose} onPick={pick} />
      ))}
    </ul>
  );
}

interface SlashMenuRowProps {
  readonly item: InsertItem;
  readonly isChosen: boolean;
  readonly onChoose: (item: InsertItem) => void;
  readonly onPick: (item: InsertItem) => void;
}

function SlashMenuRow({ item, isChosen, onChoose, onPick }: SlashMenuRowProps) {
  const ref = useRef<HTMLLIElement>(null);
  const click = useCallback(() => onPick(item), [item, onPick]);
  const point = useCallback(() => {
    if (!isChosen) onChoose(item);
  }, [isChosen, item, onChoose]);
  useEffect(() => {
    if (isChosen) ref.current?.scrollIntoView?.({ block: "nearest" });
  }, [isChosen]);
  return (
    <li ref={ref} id={slashRowId(item)} role="option" aria-selected={isChosen} className={`new-menu__item${isChosen ? " new-menu__item--chosen" : ""}`} onClick={click} onPointerMove={point}>
      <IconMenuRowContent item={item} />
    </li>
  );
}
