import { showErrorToast, showToast } from "../../features/toast/toastStore";
import { listVersions, restoreVersion } from "../../lib/ipc/historyClient";
import type { WorkspaceState, WorkspaceStoreGet } from "./types";

type UndoStore = Pick<WorkspaceState, "refreshWorkspaceTree" | "selectFile" | "activeWorkspace">;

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
    action: { label: "Undo", run: () => void undoDelete(get, workspaceId, relativePath) },
  });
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
    if (get().activeWorkspace()?.id === workspaceId) {
      await get().selectFile(relativePath);
    }
  } catch (error) {
    showErrorToast(error instanceof Error ? error.message : "Could not restore the note.", "Could not undo");
  }
}
