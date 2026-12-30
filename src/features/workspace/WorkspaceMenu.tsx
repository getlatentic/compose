import { memo, useCallback } from "react";
import { createPortal } from "react-dom";
import { Add, Checkmark, ChevronDown, Close, Folder, Launch } from "@carbon/react/icons";

import { tildePath } from "../../lib/workspace/displayPath";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { useWorkspaceActions } from "./useWorkspaceActions";
import { useAnchoredPopover } from "../shared/useAnchoredPopover";

/**
 * The sidebar workspace switcher, pinned to the top of {@link WorkspaceSidebar}.
 * The trigger shows the active folder; the dropdown lists recent workspaces one
 * row each (folder + name + home-relative path), marks the active one with a
 * checkmark + accent bar, reveals the others' "new window" and remove (✕)
 * buttons on hover, and offers "Open a folder…", "Add a folder to this window…" and "Open in New Window". All open logic lives in {@link useWorkspaceActions}, shared
 * with the no-workspace welcome card.
 *
 * A hand-rolled popover (not Carbon's `OverflowMenu`) so each row can compose an
 * icon, name, path, and a per-row secondary action — structure `OverflowMenu`
 * couldn't express without a second "Remove from list" row per workspace. It is
 * portaled and fixed-positioned because the sidebar clips overflow and is short
 * (`overflow: hidden`, `max-block-size`), which would otherwise crop the menu.
 */
export interface WorkspaceMenuItem {
  id: string;
  name: string;
  /** Absolute path; rendered home-relative via {@link tildePath}. */
  path: string;
  /** Whether this window shows it. */
  isActive: boolean;
}

export interface WorkspaceMenuViewProps {
  /** The names of the folders shown here, and where they are. */
  activeName: string;
  activePath?: string;
  /** The folder of the note the user is in. */
  activeId?: string;
  items: WorkspaceMenuItem[];
  /** Browser preview only: offer the bundled sample workspace. */
  showSample: boolean;
  onOpenWorkspace: (id: string) => void;
  /** Absent where the app has no windows, as in the browser preview. */
  onOpenInNewWindow?: (id: string) => void;
  onRemove: (id: string) => void;
  onOpenFolder: () => void;
  /** Shows another folder beside those here. Absent where there is none, or no windows. */
  onAddFolder?: () => void;
  onOpenSample: () => void;
}

const ROW = ".ws-item__open";

export function WorkspaceMenuView({
  activeName,
  activePath,
  activeId,
  items,
  showSample,
  onOpenWorkspace,
  onOpenInNewWindow,
  onRemove,
  onOpenFolder,
  onAddFolder,
  onOpenSample,
}: WorkspaceMenuViewProps) {
  const { open, setOpen, coords, triggerRef, popoverRef } = useAnchoredPopover<
    HTMLButtonElement,
    HTMLDivElement
  >({
    placement: "below",
    // Land focus on the active row, else the first, once the dropdown mounts.
    getInitialFocus: (pop) =>
      pop.querySelector<HTMLButtonElement>(`${ROW}[data-active="true"]`) ??
      pop.querySelector<HTMLButtonElement>(ROW),
  });

  // Roving Up/Down between rows (Tab still reaches the per-row ✕ and footer).
  function onArrowKeys(event: React.KeyboardEvent) {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const rows = Array.from(popoverRef.current?.querySelectorAll<HTMLButtonElement>(ROW) ?? []);
    if (rows.length === 0) return;
    event.preventDefault();
    const current = rows.indexOf(document.activeElement as HTMLButtonElement);
    const delta = event.key === "ArrowDown" ? 1 : -1;
    rows[(current + delta + rows.length) % rows.length]?.focus();
  }

  function openHere(id: string) {
    onOpenWorkspace(id);
    setOpen(false);
  }

  function openInNewWindow(id: string) {
    setOpen(false);
    onOpenInNewWindow?.(id);
  }

  function pick(run: () => void) {
    setOpen(false);
    run();
  }

  return (
    <div className="workspace-switcher">
      <button
        ref={triggerRef}
        type="button"
        className="workspace-switcher__trigger"
        aria-haspopup="menu"
        aria-expanded={open}
        title={activePath}
        onClick={() => setOpen((value) => !value)}
      >
        <span className="workspace-switcher__trigger-icon">
          <Folder size={16} aria-hidden />
        </span>
        <span className="workspace-switcher__name truncate">{activeName}</span>
        <ChevronDown size={16} className="workspace-switcher__chevron" aria-hidden />
      </button>

      {open && coords
        ? createPortal(
            <div
              ref={popoverRef}
              className="workspace-switcher__popover"
              role="menu"
              aria-label="Switch workspace"
              style={{ top: coords.top, left: coords.left, inlineSize: coords.width }}
              onKeyDown={onArrowKeys}
            >
              {items.length > 0 ? (
                <ul className="workspace-switcher__list">
                  {items.map((item) => (
                    <WorkspaceRow
                      key={item.id}
                      item={item}
                      onOpen={openHere}
                      onOpenInNewWindow={onOpenInNewWindow && openInNewWindow}
                      onRemove={onRemove}
                    />
                  ))}
                </ul>
              ) : null}

              <div className="workspace-switcher__footer">
                <button
                  type="button"
                  role="menuitem"
                  className="ws-item__open ws-item__action"
                  onClick={() => {
                    setOpen(false);
                    onOpenFolder();
                  }}
                >
                  <Add size={16} className="ws-item__icon" aria-hidden />
                  <span className="ws-item__name">Open a folder…</span>
                </button>
                {onAddFolder ? <AddFolderItem onPick={pick} onAdd={onAddFolder} /> : null}
                {activeId && onOpenInNewWindow ? <NewWindowItem id={activeId} onOpen={openInNewWindow} /> : null}
                {showSample ? (
                  <button
                    type="button"
                    role="menuitem"
                    className="ws-item__open ws-item__action"
                    onClick={() => {
                      setOpen(false);
                      onOpenSample();
                    }}
                  >
                    <Folder size={16} className="ws-item__icon" aria-hidden />
                    <span className="ws-item__name">Use sample workspace</span>
                  </button>
                ) : null}
              </div>
            </div>,
            document.body,
          )
        : null}
    </div>
  );
}

interface WorkspaceRowProps {
  item: WorkspaceMenuItem;
  onOpen: (id: string) => void;
  onOpenInNewWindow?: (id: string) => void;
  onRemove: (id: string) => void;
}

function WorkspaceRow({ item, onOpen, onOpenInNewWindow, onRemove }: WorkspaceRowProps) {
  const { id, name, path, isActive } = item;
  const open = useCallback(() => onOpen(id), [id, onOpen]);
  const openInNewWindow = useCallback(() => onOpenInNewWindow?.(id), [id, onOpenInNewWindow]);
  const remove = useCallback(() => onRemove(id), [id, onRemove]);
  return (
    <li className={`ws-item${isActive ? " ws-item--active" : ""}`}>
      <button type="button" role="menuitem" className="ws-item__open" data-active={isActive ? "true" : undefined} title={path} onClick={open}>
        <Folder size={16} className="ws-item__icon" aria-hidden />
        <span className="ws-item__name truncate">{name}</span>
        <span className="ws-item__path truncate">{tildePath(path)}</span>
        {isActive ? <Checkmark size={16} className="ws-item__check" aria-label="In this window" /> : null}
      </button>
      {isActive ? null : (
        <div className="ws-item__buttons">
          {onOpenInNewWindow ? (
            <button type="button" className="ws-item__button" aria-label={`Open ${name} in new window`} title="Open in new window" onClick={openInNewWindow}>
              <Launch size={16} aria-hidden />
            </button>
          ) : null}
          <button
            type="button"
            className="ws-item__button ws-item__remove"
            aria-label={`Remove ${name} from list`}
            title="Remove from list. Your files are not deleted."
            onClick={remove}
          >
            <Close size={16} aria-hidden />
          </button>
        </div>
      )}
    </li>
  );
}

/** Another folder, beside those shown here. */
function AddFolderItem({ onPick, onAdd }: { onPick: (run: () => void) => void; onAdd: () => void }) {
  const add = useCallback(() => onPick(onAdd), [onPick, onAdd]);
  return (
    <button type="button" role="menuitem" className="ws-item__open ws-item__action" onClick={add}>
      <Add size={16} className="ws-item__icon" aria-hidden />
      <span className="ws-item__name">Add a folder to this window…</span>
    </button>
  );
}

/** The folder of the note the user is in, in a window of its own. */
function NewWindowItem({ id, onOpen }: { id: string; onOpen: (id: string) => void }) {
  const open = useCallback(() => onOpen(id), [id, onOpen]);
  return (
    <button type="button" role="menuitem" className="ws-item__open ws-item__action" onClick={open}>
      <Launch size={16} className="ws-item__icon" aria-hidden />
      <span className="ws-item__name">Open in New Window</span>
    </button>
  );
}

function WorkspaceMenuInner() {
  const { recent, openFolder, addFolder, openSample, openWorkspace, openInWindow, removeRecent, canOpenNativeFolder } =
    useWorkspaceActions();
  // Narrow selector: just the active id (a workspace switch, not a note edit,
  // re-renders the switcher). Name/path come from `recent`, already subscribed.
  const activeWorkspaceId = useWorkspaceStore((state) => state.activeWorkspaceId);
  const folderIds = useWorkspaceStore((state) => state.folderIds);
  const shown = folderIds.flatMap((id) => recent.find((record) => record.id === id) ?? []);
  const items = recent.slice(0, 8).map((record) => ({
    id: record.id,
    name: record.name,
    path: record.path,
    isActive: folderIds.includes(record.id),
  }));

  return (
    <WorkspaceMenuView
      activeName={shown.map(({ name }) => name).join(", ") || "No folder open"}
      activePath={shown.map(({ path }) => path).join("\n") || undefined}
      activeId={activeWorkspaceId ?? undefined}
      items={items}
      showSample={!canOpenNativeFolder}
      onOpenWorkspace={openWorkspace}
      onOpenInNewWindow={canOpenNativeFolder ? openInWindow : undefined}
      onRemove={removeRecent}
      onOpenFolder={() => void openFolder()}
      onAddFolder={canOpenNativeFolder && shown.length > 0 ? () => void addFolder() : undefined}
      onOpenSample={() => void openSample()}
    />
  );
}

/**
 * Memoised — reads its name/path/recent via narrow selectors, so it
 * re-renders only when the workspace switcher's own data changes, not
 * on every note edit that re-renders the surrounding sidebar.
 */
export const WorkspaceMenu = memo(WorkspaceMenuInner);
