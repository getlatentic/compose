import { FilePlus, FolderPlus, MessageSquarePlus, Plus } from "lucide-react";
import { useCallback, useMemo } from "react";

import { firstMenuRow, IconMenu, type IconMenuItem } from "../shared/IconMenu";
import { useAnchoredPopover } from "../shared/useAnchoredPopover";

interface NewMenuItem extends IconMenuItem {
  readonly run: () => void;
}

interface NewMenuProps {
  /** Which tab is active — decides which create action the menu leads with. */
  tab: "files" | "chat";
  disabled: boolean;
  onNewNote: () => void;
  onNewFolder: () => void;
  onNewChat: () => void;
}

const MENU_WIDTH = 232;

type NewMenuHandlers = Pick<NewMenuProps, "onNewNote" | "onNewFolder" | "onNewChat">;

/** The rows, in groups, leading with the current tab's subject. */
function newMenuGroups(tab: NewMenuProps["tab"], { onNewNote, onNewFolder, onNewChat }: NewMenuHandlers): NewMenuItem[][] {
  const note: NewMenuItem = { key: "note", label: "New note", hint: "⌘N", Icon: FilePlus, run: onNewNote };
  const folder: NewMenuItem = { key: "folder", label: "New folder", hint: "⇧⌘N", Icon: FolderPlus, run: onNewFolder };
  const chat: NewMenuItem = { key: "chat", label: "New chat", Icon: MessageSquarePlus, run: onNewChat };
  return tab === "files" ? [[note, folder], [chat]] : [[chat], [note, folder]];
}

/**
 * The sidebar footer's +: a menu of what can be made, opening upward and
 * ending at the button's right edge so it stays over the sidebar. It leads
 * with the current tab's subject: New note on Notes, New chat on Chat.
 */
export function NewMenu({ tab, disabled, onNewNote, onNewFolder, onNewChat }: NewMenuProps) {
  const { open, setOpen, coords, triggerRef, popoverRef } = useAnchoredPopover<HTMLButtonElement, HTMLDivElement>({
    placement: "above",
    align: "end",
    maxWidth: MENU_WIDTH,
    gap: 8,
    getInitialFocus: firstMenuRow,
  });
  const groups = useMemo(() => newMenuGroups(tab, { onNewNote, onNewFolder, onNewChat }), [tab, onNewNote, onNewFolder, onNewChat]);
  const toggle = useCallback(() => setOpen((value) => !value), [setOpen]);
  const pick = useCallback(
    (item: NewMenuItem) => {
      setOpen(false);
      item.run();
    },
    [setOpen],
  );

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        className="sidebar-footer__btn new-menu__trigger"
        aria-label="New"
        title="New note, folder or chat"
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={disabled}
        onClick={toggle}
      >
        <Plus size={16} strokeWidth={1.75} aria-hidden />
      </button>
      {open && coords ? <IconMenu label="New" menuRef={popoverRef} coords={coords} groups={groups} onPick={pick} /> : null}
    </>
  );
}
