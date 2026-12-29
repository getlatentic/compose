import { useMemo, useCallback, useRef, useEffect, memo, type CSSProperties, type KeyboardEvent } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { removeFolderFromWindow } from "../../lib/ipc/workspaceClient";
import { errorMessage } from "../../app/store/internals";
import { distinctNames } from "../../app/workspace/folderNames";
import { basename } from "../../lib/workspace/displayPath";
import { showErrorToast } from "../toast/toastStore";
import { placeKey, rowKey, treeRows, type ShownFolder, type TreeRow } from "./shownRows";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { type RowMenuHandlers, useRowMenu, RowMenuList } from "./RowMenu";
import { useUiStore } from "../../app/store/uiStore";
import { remInPx } from "../../lib/zoom/zoom";
import { readTreeScroll, persistTreeScroll } from "./treeScroll";
import { useTreeActions } from "./useTreeActions";
import { useOpenFolders, useRevealRow, type Place } from "./useTreeExpansion";
import { FolderNameRow, FolderRow, FileRow, type MoveHere } from "./TreeRows";

/** A row's slot: `.file-row-wrapper`'s 2rem plus the 2px gap, in rem
 * (`_file-tree.scss`). The virtualizer places rows by it without measuring each. */
const ROW_HEIGHT_REM = 2.125;
/** The space over the name of every folder but the first. */
const FOLDER_GAP_REM = 0.625;

const rowHeightRem = (row: TreeRow, index: number) =>
  row.kind === "name" && index > 0 ? ROW_HEIGHT_REM + FOLDER_GAP_REM : ROW_HEIGHT_REM;

interface FileTreeProps {
  readonly shown: ShownFolder[];
  readonly activeFolderId: string;
  readonly activePath: string;
  readonly onDelete: (relativePath: string, folderId: string) => void;
  readonly onRename: (relativePath: string, folderId: string) => void;
  readonly onMoveFile: (fromPath: string, folderPath: string, folderId: string) => void;
  readonly onSelectFile: (relativePath: string, folderId: string) => void;
}

async function removeFromWindow(_path: string, folderId: string): Promise<void> {
  const { hydrateWorkspaces, saveAllDirtyBuffers } = useWorkspaceStore.getState();
  try {
    await saveAllDirtyBuffers();
    hydrateWorkspaces(await removeFolderFromWindow(folderId));
  } catch (error) {
    showErrorToast(errorMessage(error, "Could not remove the folder from this window"));
  }
}

function FileTreeInner({
  shown,
  activeFolderId,
  activePath,
  onDelete,
  onRename,
  onMoveFile,
  onSelectFile,
}: FileTreeProps) {
  const active = useMemo<Place>(() => ({ folderId: activeFolderId, path: activePath }), [activeFolderId, activePath]);
  const { open, folded, toggleFolder, toggleFolded, showPlace } = useOpenFolders(shown, active);
  const rows = useMemo(() => treeRows(shown, open, folded), [shown, open, folded]);
  // The folder a plain "New note" lands in. A string that changes only on a
  // deliberate select, so subscribing here re-renders the tree (and the two
  // folder rows whose `selected` flips) without touching the editing hot path.
  const newNoteDir = useWorkspaceStore((state) => state.newNoteDir);
  const duplicatePath = useWorkspaceStore((state) => state.duplicatePath);
  const { copyPath, revealInFinder, activateFolder, newNoteHere, newFolderHere, handleDeleteFolder, selectFileTrackingDir } =
    useTreeActions({ toggleFolder, onSelectFile });

  const rowMenuHandlers = useMemo<RowMenuHandlers>(
    () => ({
      rename: onRename,
      duplicate: duplicatePath,
      copyPath,
      reveal: revealInFinder,
      deleteFile: onDelete,
      newNoteHere,
      newFolderHere,
      deleteFolder: handleDeleteFolder,
      removeFromWindow,
    }),
    [onRename, duplicatePath, copyPath, revealInFinder, onDelete, newNoteHere, newFolderHere, handleDeleteFolder],
  );
  const { openRowMenu, openMenu, closeRowMenu } = useRowMenu(rowMenuHandlers);
  const { moveHere, clickFile, clickFolder, onTreeKeyDown } = useTreeKeysAndMoves({
    onMoveFile,
    duplicatePath,
    selectFile: selectFileTrackingDir,
    activateFolder,
  });

  const { scrollRef, virtualizer } = useVisibleRows(rows, shown);
  useRevealRow(active, "file", rows, virtualizer, showPlace);
  // The folder a new note goes in, as when "New folder" has just made it.
  // Only the folders around it open: a folder click sets it, and opening the
  // folder itself would undo the click that closed it.
  const newNotePlace = useMemo<Place>(() => ({ folderId: activeFolderId, path: newNoteDir }), [activeFolderId, newNoteDir]);
  useRevealRow(newNotePlace, "folder", rows, virtualizer, showPlace);

  if (shown.length === 1 && shown[0].files.length === 0) {
    return <EmptyTree folder={shown[0]} />;
  }

  const names = distinctNames(shown);
  const drawRow = (row: TreeRow) => {
    const { id, path } = row.folder;
    if (row.kind === "name") {
      return (
        <FolderNameRow
          folderId={id}
          name={names[shown.indexOf(row.folder)]}
          path={path}
          open={!folded.has(id)}
          onToggle={toggleFolded}
          onNewNote={newNoteHere}
          onMenu={openRowMenu}
          onMoveHere={moveHere}
        />
      );
    }
    if (row.kind === "empty") return <EmptyFolder folder={row.folder} />;
    const { node } = row;
    return node.type === "folder" ? (
      <FolderRow
        path={node.path}
        folderId={id}
        name={node.name}
        depth={node.depth}
        open={open.has(placeKey(id, node.path))}
        selected={id === activeFolderId && node.path === newNoteDir}
        onActivate={clickFolder}
        onMenu={openRowMenu}
        onMoveHere={moveHere}
      />
    ) : (
      <FileRow
        path={node.path}
        folderId={id}
        name={node.name}
        depth={node.depth}
        active={id === activeFolderId && node.path === activePath}
        onSelect={clickFile}
        onMenu={openRowMenu}
        onMoveHere={moveHere}
      />
    );
  };

  return (
    // tabIndex -1: a click on a row focuses the tree (WebKit doesn't focus a
    // clicked button), so ⌘D reaches it only while the tree has focus.
    <nav ref={scrollRef} className="file-tree" aria-label="Files" tabIndex={-1} onKeyDown={onTreeKeyDown}>
      <div className="file-tree__sizer" style={{ blockSize: virtualizer.getTotalSize() }}>
        {virtualizer.getVirtualItems().map((item) => (
          <div key={item.key} className="file-tree__row" style={rowPlace(item.start, item.size)}>
            {drawRow(rows[item.index])}
          </div>
        ))}
      </div>
      {openMenu ? <RowMenuList menu={openMenu} onClose={closeRowMenu} /> : null}
    </nav>
  );
}

const rowPlace = (start: number, size: number): CSSProperties => ({ blockSize: size, transform: `translateY(${start}px)` });

/**
 * Window the (already collapse-flattened) rows: only ~a viewport-worth mount,
 * regardless of vault size. `rows` already excludes descendants of collapsed
 * folders, so the count is exactly the currently-visible rows. Known row
 * heights mean no per-row measurement.
 */
function useVisibleRows(rows: readonly TreeRow[], shown: readonly ShownFolder[]) {
  const scrollRef = useRef<HTMLElement>(null);
  const zoom = useUiStore((state) => state.zoom);
  // Read again when the zoom changes the root size.
  const rem = useMemo(() => remInPx(zoom), [zoom]);
  const scrollKey = shown.map(({ path }) => path).join("\n");
  const virtualizer = useVirtualizer<HTMLElement, Element>({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: (index) => rowHeightRem(rows[index], index) * rem,
    overscan: 12,
    getItemKey: (index) => rowKey(rows[index]),
    // Without an initial rect the first render sizes its window against a
    // height of zero and fills the rest in once the element is measured — rows
    // appearing under the reader a beat after the launch drew them. The tree
    // can never be taller than the window, so that is the estimate: too many
    // rows render below the fold for one frame, where nobody can see them, and
    // are trimmed on measurement.
    initialRect: { width: 0, height: typeof window === "undefined" ? 0 : window.innerHeight },
    // Start where the tree was left. The reveal scrolls to the open file
    // in a passive effect — after the paint — and that scroll is the sidebar
    // jump. Last session's offset already has that file in view, so restoring
    // it makes the first frame right and leaves the reveal nothing to do.
    initialOffset: () => readTreeScroll(scrollKey),
    onChange: (instance) => persistTreeScroll(scrollKey, instance.scrollOffset ?? 0),
  });
  // Rows are sized in rem, so zoom resizes them; the slots have to follow.
  useEffect(() => {
    virtualizer.measure();
  }, [virtualizer, rem]);
  return { scrollRef, virtualizer };
}

/** A dropped folder moves through the store, a dropped note through
 *  `onMoveFile`. ⌘D duplicates the row clicked last, while the tree has focus. */
function useTreeKeysAndMoves({
  onMoveFile,
  duplicatePath,
  selectFile,
  activateFolder,
}: {
  onMoveFile: FileTreeProps["onMoveFile"];
  duplicatePath: (relativePath: string, folderId: string) => Promise<void>;
  selectFile: (path: string, folderId: string) => void;
  activateFolder: (path: string, folderId: string) => void;
}) {
  const moveFolder = useWorkspaceStore((state) => state.moveFolder);
  const moveBetweenFolders = useWorkspaceStore((state) => state.moveBetweenFolders);
  const lastClicked = useRef<Place | null>(null);
  const moveHere = useCallback<MoveHere>(
    (row, folderPath, folderId) => {
      if (row.folderId !== folderId) {
        const name = basename(row.path);
        const path = folderPath ? `${folderPath}/${name}` : name;
        void moveBetweenFolders({ workspaceId: row.folderId, path: row.path }, { workspaceId: folderId, path });
      } else if (row.kind === "folder") {
        void moveFolder(row.path, folderPath, folderId);
      } else {
        onMoveFile(row.path, folderPath, folderId);
      }
    },
    [moveBetweenFolders, moveFolder, onMoveFile],
  );
  const clickFile = useCallback(
    (path: string, folderId: string) => {
      lastClicked.current = { folderId, path };
      selectFile(path, folderId);
    },
    [selectFile],
  );
  const clickFolder = useCallback(
    (path: string, folderId: string) => {
      lastClicked.current = { folderId, path };
      activateFolder(path, folderId);
    },
    [activateFolder],
  );
  const onTreeKeyDown = useCallback(
    (event: KeyboardEvent<HTMLElement>) => {
      const duplicateKey =
        event.metaKey && !event.shiftKey && !event.altKey && !event.ctrlKey && event.key.toLowerCase() === "d";
      if (duplicateKey && lastClicked.current !== null) {
        event.preventDefault();
        void duplicatePath(lastClicked.current.path, lastClicked.current.folderId);
      }
    },
    [duplicatePath],
  );
  return { moveHere, clickFile, clickFolder, onTreeKeyDown };
}

function useRetryScan(folderId: string): () => void {
  const loadWorkspaceFiles = useWorkspaceStore((state) => state.loadWorkspaceFiles);
  return useCallback(() => void loadWorkspaceFiles(folderId), [loadWorkspaceFiles, folderId]);
}

/** A folder with no rows, under its name: still being read, not readable, or empty. */
function EmptyFolder({ folder }: { readonly folder: ShownFolder }) {
  const retry = useRetryScan(folder.id);
  if (folder.scan === "scanning") return <p className="folder-empty">Loading notes…</p>;
  if (folder.scan === "done") return <p className="folder-empty">No notes yet</p>;
  return (
    <p className="folder-empty">
      Couldn't read this folder.{" "}
      <button type="button" className="link-button" onClick={retry}>
        Retry
      </button>
    </p>
  );
}

/** The window's one folder has no rows. A scan that FAILED (root unreadable —
 *  e.g. iCloud not materialized yet) is distinct from an empty vault: Retry is
 *  the escape hatch once the automatic retries give up. */
function EmptyTree({ folder }: { readonly folder: ShownFolder }) {
  const onRetry = useRetryScan(folder.id);
  return (
    <div className="file-tree file-tree--empty">
      {folder.scan === "scanning" ? (
        <p>Loading notes…</p>
      ) : folder.scan === "failed" ? (
        <>
          <p>Couldn't read your vault</p>
          <p>It may still be syncing (iCloud) — your notes are safe.</p>
          <button type="button" className="file-tree__retry" onClick={onRetry}>
            Retry
          </button>
        </>
      ) : (
        <>
          <p>No notes yet</p>
          <p>Create a note or open a folder to get started.</p>
        </>
      )}
    </div>
  );
}

/**
 * Memoized export. FileTree's incoming `files` array gets a
 * new reference every time the workspace store mutates (chat
 * tokens, fs events, autosaves), but the file LIST itself
 * rarely changes during those events. Memo means the tree
 * doesn't re-render unless its actual contents shift.
 */
export const FileTree = memo(FileTreeInner);
