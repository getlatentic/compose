import type { EditorView } from "@codemirror/view";
import { caretToEditor } from "@latentic/live-markdown";
import { Plus } from "lucide-react";
import { useCallback, type MouseEvent } from "react";

import { firstMenuRow, IconMenu } from "../shared/IconMenu";
import { useAnchoredPopover } from "../shared/useAnchoredPopover";
import { INSERT_GROUPS, type InsertItem } from "./insertItems";

const MENU_WIDTH = 264;

const keepEditorSelection = (event: MouseEvent): void => event.preventDefault();

/** The toolbar's +: what can be put in the note where the caret is. */
export function InsertMenu({ view }: { readonly view: EditorView }) {
  const { open, setOpen, coords, triggerRef, popoverRef } = useAnchoredPopover<HTMLButtonElement, HTMLDivElement>({
    placement: "below",
    maxWidth: MENU_WIDTH,
    gap: 6,
    getInitialFocus: firstMenuRow,
  });
  const toggle = useCallback(() => {
    // The menu takes the focus, and a cell being typed in ends with that.
    caretToEditor(view);
    setOpen((value) => !value);
  }, [setOpen, view]);
  const pick = useCallback(
    (item: InsertItem) => {
      setOpen(false);
      item.run(view);
    },
    [setOpen, view],
  );

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        className="tiptap-toolbar__button insert-menu__trigger"
        aria-label="Insert"
        title="Insert a formula, a table and more"
        aria-haspopup="menu"
        aria-expanded={open}
        onMouseDown={keepEditorSelection}
        onClick={toggle}
      >
        <Plus size={16} strokeWidth={1.75} aria-hidden />
      </button>
      {open && coords ? <IconMenu label="Insert" menuRef={popoverRef} coords={coords} groups={INSERT_GROUPS} onPick={pick} /> : null}
    </>
  );
}
