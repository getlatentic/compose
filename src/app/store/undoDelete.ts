import { showErrorToast, showToast } from "../../features/toast/toastStore";
import { restoreFolder } from "../../lib/ipc/filesClient";
import { listVersions, restoreVersion } from "../../lib/ipc/historyClient";
import type { WorkspaceState, WorkspaceStoreGet } from "./types";

/** Long enough to notice the toast and reach for Undo. */
const UNDO_TOAST_MS = 10_000;

type UndoStore = Pick<WorkspaceState, "refreshWorkspaceTree" | "selectFile" | "folderIds">;

/**
 * Offer to bring a just-deleted note back. Deleting snapshots the note's last
 * text into history, so the newest version of the missing path is the note as
 * the user left it; restoring it recreates the file.
 */
export function offerUndoDelete(get: WorkspaceStoreGet, workspaceId: string, relativePath: string): void {
  const name = relativePath.slice(relativePath.lastIndexOf("/") + 1);
  showToast({
    kind: "info",
    title: "Note deleted",
    message: name,
    timeoutMs: UNDO_TOAST_MS,
    action: { label: "Undo", run: () => void undoDelete(get, workspaceId, relativePath) },
  });
}

/** The same offer for a folder. A folder has no history, so Undo moves it
 *  back out of the trash under the name the delete reported. */
export function offerUndoDeleteFolder(
  get: WorkspaceStoreGet,
  workspaceId: string,
  folderPath: string,
  trashedName: string,
): void {
  showToast({
    kind: "info",
    title: "Folder deleted",
    message: folderPath.slice(folderPath.lastIndexOf("/") + 1),
    timeoutMs: UNDO_TOAST_MS,
    action: { label: "Undo", run: () => void undoFolderDelete(get, workspaceId, folderPath, trashedName) },
  });
}

async function undoFolderDelete(
  get: () => UndoStore,
  workspaceId: string,
  folderPath: string,
  trashedName: string,
): Promise<void> {
  try {
    await restoreFolder(workspaceId, folderPath, trashedName);
    await get().refreshWorkspaceTree(workspaceId);
  } catch (error) {
    showErrorToast(error instanceof Error ? error.message : "Could not restore the folder.", "Could not undo");
  }
}

async function undoDelete(get: () => UndoStore, workspaceId: string, relativePath: string): Promise<void> {
  try {
    const [latest] = await listVersions(workspaceId, relativePath, 1);
    if (!latest) {
      showErrorToast("No saved copy of this note was found.", "Could not undo");
      return;
    }
    await restoreVersion(workspaceId, relativePath, latest.revisionId);
    await get().refreshWorkspaceTree(workspaceId);
    if (get().folderIds.includes(workspaceId)) {
      await get().selectFile(relativePath, workspaceId);
    }
  } catch (error) {
    showErrorToast(error instanceof Error ? error.message : "Could not restore the note.", "Could not undo");
  }
}
