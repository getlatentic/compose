import { useCallback } from "react";

import { useWorkspaceStore } from "../../app/workspaceStore";
import { countOtherFiles } from "../../lib/ipc/filesClient";
import { useConfirm } from "../dialogs/ConfirmProvider";
import { useTextPrompt } from "../dialogs/TextPromptProvider";
import { deleteFolderMessage } from "./deleteFolderMessage";

interface TreeActionsInput {
  readonly toggleFolder: (path: string, folderId: string) => void;
  readonly onSelectFile: (relativePath: string, folderId: string) => void;
}

const isActive = (folderId: string) => useWorkspaceStore.getState().activeWorkspaceId === folderId;

/** Where a path of a shown folder is on disk. */
function onDisk(relativePath: string, folderId: string): string {
  const root = useWorkspaceStore.getState().workspaces.find((item) => item.id === folderId)?.path;
  if (!root) return relativePath;
  return relativePath ? `${root.replace(/\/+$/, "")}/${relativePath}` : root;
}

/**
 * What the tree's rows and their right-click menu do: copy a note's path,
 * show it in Finder, make a note or folder in a folder, delete a folder, and
 * keep the folder a plain "New note" lands in following the selection. Each
 * is stable, so the memoised rows do not re-render because of them.
 */
export function useTreeActions({ toggleFolder, onSelectFile }: TreeActionsInput) {
  const promptText = useTextPrompt();
  const setNewNoteDir = useWorkspaceStore((state) => state.setNewNoteDir);
  const createNote = useWorkspaceStore((state) => state.createNote);
  const createFolder = useWorkspaceStore((state) => state.createFolder);
  const deleteFolder = useWorkspaceStore((state) => state.deleteFolder);
  const confirm = useConfirm();

  const copyPath = useCallback(
    (relativePath: string, folderId: string) => void navigator.clipboard?.writeText(onDisk(relativePath, folderId)),
    [],
  );
  const revealInFinder = useCallback(
    (relativePath: string, folderId: string) => {
      void import("@tauri-apps/plugin-opener")
        .then(({ revealItemInDir }) => revealItemInDir(onDisk(relativePath, folderId)))
        .catch(() => {});
    },
    [],
  );

  // Clicking a folder both toggles it and marks it as the new-note target;
  // clicking a file targets its parent folder — so the highlighted target
  // always tracks where the user is, and gives a way back to the root (open a
  // root-level note). New notes go in the active folder, so one of another is
  // only opened. Stable so the memoised rows don't churn.
  const activateFolder = useCallback(
    (path: string, folderId: string) => {
      toggleFolder(path, folderId);
      if (isActive(folderId)) setNewNoteDir(path);
    },
    [toggleFolder, setNewNoteDir],
  );
  const newNoteHere = useCallback(
    (path: string, folderId: string) => {
      if (isActive(folderId)) setNewNoteDir(path);
      void createNote({ dir: path, workspaceId: folderId });
    },
    [setNewNoteDir, createNote],
  );
  // "New folder here" creates a real empty directory. `path === ""` makes a
  // top-level folder.
  const newFolderHere = useCallback(
    (path: string, folderId: string) => {
      void (async () => {
        const name = await promptText({
          title: "New folder",
          label: "Folder name",
          submitLabel: "Create",
        });
        const trimmed = name?.trim();
        if (!trimmed) {
          return;
        }
        const dir = path ? `${path}/${trimmed}` : trimmed;
        await createFolder(dir, folderId);
      })();
    },
    [promptText, createFolder],
  );
  const handleDeleteFolder = useCallback(
    (path: string, folderId: string) => {
      void (async () => {
        const ws = useWorkspaceStore.getState().workspaces.find((item) => item.id === folderId);
        const notes = ws
          ? ws.files.filter(
              (entry) => entry.relativePath === path || entry.relativePath.startsWith(`${path}/`),
            ).length
          : 0;
        const otherFiles = ws ? await countOtherFiles(ws.id, path).catch(() => 0) : 0;
        const confirmed = await confirm({
          title: "Delete folder",
          message: deleteFolderMessage(path, notes, otherFiles),
          confirmLabel: "Delete",
          danger: true,
        });
        if (confirmed) {
          await deleteFolder(path, folderId);
        }
      })();
    },
    [confirm, deleteFolder],
  );
  const selectFileTrackingDir = useCallback(
    (relativePath: string, folderId: string) => {
      onSelectFile(relativePath, folderId);
      const slash = relativePath.lastIndexOf("/");
      setNewNoteDir(slash >= 0 ? relativePath.slice(0, slash) : "");
    },
    [onSelectFile, setNewNoteDir],
  );

  return { copyPath, revealInFinder, activateFolder, newNoteHere, newFolderHere, handleDeleteFolder, selectFileTrackingDir };
}
