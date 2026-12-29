import { memo, useCallback } from "react";
import { InlineNotification } from "@carbon/react";
import { useNewItemActions } from "./useNewItemActions";
import { PanelLeft, Search, Settings } from "lucide-react";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { selectActiveWorkspace } from "../../app/store/activeWorkspace";
import { useUiStore } from "../../app/store/uiStore";
import { useWindowDrag } from "../../lib/runtime/useWindowDrag";
import { useRename } from "../dialogs/RenameProvider";
import { useConfirm } from "../dialogs/ConfirmProvider";
import { FileTree } from "../file-tree/FileTree";
import { useTreeFolders } from "../file-tree/useTreeFolders";
import { SidebarChatList } from "../chat/SidebarChatList";
import { ExternalFilesSection } from "./ExternalFilesSection";
import { PaneSplitter } from "./PaneSplitter";
import { NewMenu } from "./NewMenu";
import { WorkspaceMenu } from "./WorkspaceMenu";
import { isMarkdownPath } from "../../lib/documents/documentKind";

/**
 * Width reserved for the macOS traffic lights when `titleBarStyle: Overlay` is
 * enabled. 78px clears all three lights + their inner padding at the system
 * default size; smaller values clip the rightmost (Maximize) button on Sonoma+
 * Big Sur, which exposes a slightly larger hit target than the marker dots
 * would suggest. Both the sidebar titlebar (when expanded) and the editor tab
 * strip (when the sidebar is collapsed) reserve this space.
 */
export const MAC_TRAFFIC_LIGHTS_INSET = 78;

/**
 * The sidebar — first column of the workspace shell.
 *
 * Layout, top → bottom:
 *   1. **Titlebar row** (40px, drag region): traffic-light spacer + sidebar
 *      collapse toggle (PanelLeft) + back/forward chevrons (browser-style).
 *   2. **Workspace switcher** ({@link WorkspaceMenu}) and the "Search notes"
 *      field, which opens the search popover.
 *   3. **Notes/Chat tabs**.
 *   4. **Tab body** — the file tree (Notes) or the conversation list (Chat).
 *   5. **Footer** (pinned): "X notes" counter, Settings, and the + menu.
 *
 * When `sidebarCollapsed` is true, the whole sidebar is removed from the
 * layout (the editor's tab strip then owns the traffic-lights inset and shows
 * a re-open toggle). The state lives in the store so the editor can read it
 * symmetrically.
 */
export function WorkspaceSidebar() {
  const newChat = useWorkspaceStore((state) => state.newChat);
  const deleteFile = useWorkspaceStore((state) => state.deleteFile);
  const renameFile = useWorkspaceStore((state) => state.renameFile);
  const selectFile = useWorkspaceStore((state) => state.selectFile);
  const sidebarTab = useUiStore((state) => state.sidebarTab);
  const setSidebarTab = useUiStore((state) => state.setSidebarTab);
  const sidebarCollapsed = useUiStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useUiStore((state) => state.toggleSidebar);
  const openSettings = useUiStore((state) => state.openSettings);
  const openSearch = useUiStore((state) => state.openSearch);
  const onTitlebarMouseDown = useWindowDrag();
  const requestRename = useRename();
  const confirm = useConfirm();
  // Narrow, churn-free reads: a boolean for "is a workspace open" + the footer
  // note count. Both are primitives, so editing/saving (which churns the
  // workspace object on every flush) never re-renders the sidebar shell. The
  // file list + dirty state are subscribed INSIDE FilesTab (self-subscribing).
  const hasWorkspace = useWorkspaceStore((state) =>
    state.workspaces.some((workspace) => workspace.id === state.activeWorkspaceId),
  );

  // Stable callbacks so FileTree's memo can short-circuit on
  // workspace store ticks that don't actually shift the file list
  // (chat tokens, autosaves, fs events).
  const handleRename = useCallback(
    async (relativePath: string, folderId: string) => {
      const target = await requestRename(relativePath);
      if (target && target !== relativePath) {
        await renameFile(relativePath, target, folderId);
      }
    },
    [renameFile, requestRename],
  );

  const handleDelete = useCallback(
    async (relativePath: string, folderId: string) => {
      const confirmed = await confirm({
        title: "Delete file",
        message: `Delete ${relativePath}? It moves to trash.`,
        confirmLabel: "Delete",
        danger: true,
      });
      if (!confirmed) {
        return;
      }
      await deleteFile(relativePath, folderId);
    },
    [deleteFile, confirm],
  );

  // FileTree's callbacks pass through to store actions. The wrapping arrows
  // would be new references every render — useCallback keeps FilesTab's (and
  // FileTree's) memo stable so the file list doesn't re-render on store ticks.
  const handleSelectFile = useCallback(
    (relativePath: string, folderId: string) => void selectFile(relativePath, folderId),
    [selectFile],
  );
  const handleDeleteAdapter = useCallback(
    (relativePath: string, folderId: string) => void handleDelete(relativePath, folderId),
    [handleDelete],
  );
  const handleRenameAdapter = useCallback(
    (relativePath: string, folderId: string) => void handleRename(relativePath, folderId),
    [handleRename],
  );
  // Moving a file into a folder is a rename into that folder, which carries
  // the open tab, chat context, comments and version history along.
  const handleMoveFile = useCallback(
    (from: string, folderPath: string, folderId: string) => {
      const slash = from.lastIndexOf("/");
      const base = slash >= 0 ? from.slice(slash + 1) : from;
      const dest = folderPath ? `${folderPath}/${base}` : base;
      if (dest === from) {
        return;
      }
      void renameFile(from, dest, folderId);
    },
    [renameFile],
  );

  // Shared with the File menu's ⌘N / ⌘⇧N, so the two cannot drift apart.
  const { newNote: handleNewNote, newFolder: handleNewFolder } = useNewItemActions();
  const handleNewChat = useCallback(() => void newChat(), [newChat]);
  const handleOpenSearch = useCallback(() => openSearch(), [openSearch]);

  if (sidebarCollapsed) {
    return null;
  }

  return (
    <aside className="sidebar">
      <PaneSplitter pane="sidebar" />
      <div
        className="sidebar-titlebar"
        // The row is the macOS title-bar drag zone. We wire `mousedown` to
        // Tauri's `window.startDragging()` rather than relying solely on
        // `data-tauri-drag-region`, which is flaky in WKWebView + Overlay
        // title-bar style. The button below is interactive — `useWindowDrag`
        // ignores clicks on `<button>` so it won't be hijacked.
        data-tauri-drag-region
        onMouseDown={onTitlebarMouseDown}
        style={{ ["--traffic-lights-inset" as never]: `${MAC_TRAFFIC_LIGHTS_INSET}px` }}
      >
        <button
          type="button"
          className="sidebar-titlebar__btn"
          data-tauri-drag-region="false"
          onClick={() => toggleSidebar()}
          aria-label="Collapse sidebar"
          title="Collapse sidebar"
        >
          <PanelLeft size={16} aria-hidden />
        </button>
      </div>

      <WorkspaceMenu />
      <button
        type="button"
        className="sidebar-search"
        onClick={handleOpenSearch}
        disabled={!hasWorkspace}
        aria-label="Search notes"
      >
        <Search size={16} strokeWidth={1.5} aria-hidden />
        <span className="sidebar-search__label">Search notes</span>
        <span className="sidebar-search__shortcut" aria-hidden>
          ⌘⇧F
        </span>
      </button>

      <div className="sidebar-tabs" role="tablist" aria-label="Sidebar">
        <button
          type="button"
          role="tab"
          aria-selected={sidebarTab === "files"}
          className={[
            "sidebar-tab",
            sidebarTab === "files" ? "sidebar-tab--active" : "",
          ]
            .filter(Boolean)
            .join(" ")}
          onClick={() => setSidebarTab("files")}
        >
          Notes
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={sidebarTab === "chat"}
          className={[
            "sidebar-tab",
            sidebarTab === "chat" ? "sidebar-tab--active" : "",
          ]
            .filter(Boolean)
            .join(" ")}
          onClick={() => setSidebarTab("chat")}
        >
          Chat
        </button>
      </div>

      {/* Both panes stay mounted; visibility flips via the `hidden` attribute.
          Switching tabs becomes a paint-only toggle — no `parseFrontmatter`
          on a large note, no FileTree rebuild, no SidebarChatList remount. */}
      <div hidden={sidebarTab !== "files"} className="sidebar-pane-wrap">
        <FilesTab
          onSelectFile={handleSelectFile}
          onRenameFile={handleRenameAdapter}
          onDeleteFile={handleDeleteAdapter}
          onMoveFile={handleMoveFile}
        />
      </div>
      <div hidden={sidebarTab !== "chat"} className="sidebar-pane-wrap">
        <div className="sidebar-pane sidebar-pane--chat">
          {hasWorkspace ? (
            <SidebarChatList />
          ) : (
            <div className="sidebar-chat__empty">
              <p>Open a folder to see its conversations.</p>
            </div>
          )}
        </div>
      </div>

      <div className="sidebar-footer">
        <NoteCount />
        <div className="sidebar-footer__actions">
          <button
            type="button"
            className="sidebar-footer__btn"
            onClick={() => openSettings()}
            aria-label="Open settings"
            title="Settings"
          >
            <Settings size={16} aria-hidden />
          </button>
          <NewMenu
            tab={sidebarTab}
            disabled={!hasWorkspace}
            onNewNote={handleNewNote}
            onNewFolder={handleNewFolder}
            onNewChat={handleNewChat}
          />
        </div>
      </div>
    </aside>
  );
}

const plural = (count: number, word: string) => `${count} ${word}${count === 1 ? "" : "s"}`;

/** How many notes the window's folders have, and how many folders when more than one. */
function NoteCount() {
  const folderCount = useWorkspaceStore((state) => state.folderIds.length);
  const noteCount = useWorkspaceStore((state) =>
    state.workspaces
      .filter(({ id }) => state.folderIds.includes(id))
      .reduce((sum, { files }) => sum + files.filter((entry) => isMarkdownPath(entry.relativePath)).length, 0),
  );
  const notes = plural(noteCount, "note");
  return (
    <span className="sidebar-footer__count">
      {folderCount === 0 ? "No folder" : folderCount === 1 ? notes : `${plural(folderCount, "folder")} · ${notes}`}
    </span>
  );
}

interface FilesTabProps {
  readonly onSelectFile: (path: string, folderId: string) => void;
  readonly onRenameFile: (path: string, folderId: string) => void;
  readonly onDeleteFile: (path: string, folderId: string) => void;
  readonly onMoveFile: (fromPath: string, folderPath: string, folderId: string) => void;
}

/**
 * The folders are read here, each the same until what the tree draws of it
 * changes, so a structural change re-renders this pane and not the sidebar, and
 * a keystroke or a save neither. Each row reads its own unsaved dot.
 */
const FilesTab = memo(function FilesTab({ onSelectFile, onRenameFile, onDeleteFile, onMoveFile }: FilesTabProps) {
  const shown = useTreeFolders();
  const activeFolderId = useWorkspaceStore((state) => state.activeWorkspaceId ?? "");
  // While an external file is focused the editor shows THAT document — the
  // tree drops its highlight so exactly one row ever reads as "open".
  const activeFilePath = useWorkspaceStore((state) =>
    state.focusedArea === "loose" ? "" : (selectActiveWorkspace(state)?.activeFilePath ?? ""),
  );

  return (
    <div className="sidebar-pane sidebar-pane--files">
      <ExternalFilesSection />
      {shown.length === 0 ? (
        <InlineNotification
          hideCloseButton
          kind="info"
          lowContrast
          subtitle="Open a folder to browse its files."
          title="No folder open"
        />
      ) : (
        <div className="sidebar-files">
          <FileTree
            shown={shown}
            activeFolderId={activeFolderId}
            activePath={activeFilePath}
            onDelete={onDeleteFile}
            onRename={onRenameFile}
            onMoveFile={onMoveFile}
            onSelectFile={onSelectFile}
          />
        </div>
      )}
    </div>
  );
});
